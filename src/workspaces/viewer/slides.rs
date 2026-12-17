//! The slideshow's order: the list from the photo shown, or shuffled with it first, each photo
//! once a round; at the end of a round it starts again, or stops on the last photo. Previous
//! walks back the same way and stays on the first photo. Each window keeps its own round.
use super::Main;
use slint::ComponentHandle;
use std::{cell::RefCell, rc::Rc};

/// The round under way: the rows in the order they show, and where the show is.
#[derive(Default)]
struct Round {
    order: Vec<i32>,
    at: usize,
}

/// A shuffled `0..count`, with `first` first when it is a row; `seed` drives a small xorshift
/// generator, which is enough for the order of a slideshow.
fn shuffled(count: i32, first: i32, mut seed: u64) -> Vec<i32> {
    let mut order: Vec<i32> = (0..count).filter(|i| *i != first).collect();
    seed |= 1;
    for i in (1..order.len()).rev() {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        let j = usize::try_from(seed % (i as u64 + 1)).unwrap_or(0);
        order.swap(i, j);
    }
    if (0..count).contains(&first) {
        order.insert(0, first);
    }
    order
}

fn seed() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0x9E37_79B9_7F4A_7C15, |time| time.as_nanos() as u64)
}

impl Round {
    /// A new round from `first`: the list from there round to the row before it, or shuffled.
    fn start(&mut self, count: i32, first: i32, random: bool) {
        self.order = if random {
            shuffled(count, first, seed())
        } else {
            let from = if (0..count).contains(&first) {
                first
            } else {
                0
            };
            (from..count).chain(0..from).collect()
        };
        self.at = 0;
    }

    /// The row `delta` steps on, or −1 when the round ends and does not repeat. Before the
    /// first photo of a round the show stays where it is.
    fn step(&mut self, delta: i32, count: i32, selected: i32, random: bool, repeat: bool) -> i32 {
        let len = self.order.len();
        if len != usize::try_from(count).unwrap_or(0) || self.order.get(self.at) != Some(&selected)
        {
            // A list that changed under the show, or a photo picked by hand, starts a new round
            // from the photo shown; with none shown, the round's first photo comes next.
            self.start(count, selected, random);
            if !(0..count).contains(&selected) {
                return self.order.first().copied().unwrap_or(-1);
            }
        }
        let len = self.order.len();
        if len == 0 {
            return -1;
        }
        let next = self.at as i64 + i64::from(delta);
        if next < 0 && !repeat {
            return selected;
        }
        if (0..len as i64).contains(&next) {
            self.at = usize::try_from(next).unwrap_or(0);
        } else if !repeat {
            return -1;
        } else if next >= len as i64 {
            // A new round; a shuffled one does not start with the photo just shown when it can.
            if random {
                self.order = shuffled(count, -1, seed());
                if self.order.len() > 1 && self.order[0] == selected {
                    self.order.swap(0, 1);
                }
            }
            self.at = 0;
        } else {
            self.at = usize::try_from(next.rem_euclid(len as i64)).unwrap_or(0);
        }
        self.order.get(self.at).copied().unwrap_or(-1)
    }
}

fn rows(ui: &Main) -> i32 {
    i32::try_from(slint::Model::row_count(&ui.get_browser_rows())).unwrap_or(i32::MAX)
}

/// Connects the slideshow's start, steps and new round of this window.
pub(super) fn wire(ui: &Main) {
    let round = Rc::new(RefCell::new(Round::default()));
    let (weak, mine) = (ui.as_weak(), round.clone());
    ui.on_slide_begin(move |again| {
        let Some(ui) = weak.upgrade() else { return -1 };
        let mut round = mine.borrow_mut();
        let shown = ui.get_browser_selected();
        // Play after the end: a new round from the list's own start, or shuffled anew.
        let first = if again { -1 } else { shown };
        round.start(rows(&ui), first, ui.get_slide_random());
        // A new shuffle does not open on the photo already shown when it can.
        if again && ui.get_slide_random() && round.order.len() > 1 && round.order[0] == shown {
            round.order.swap(0, 1);
        }
        round.order.first().copied().unwrap_or(-1)
    });
    let weak = ui.as_weak();
    ui.on_slide_next(move |delta| {
        let Some(ui) = weak.upgrade() else { return -1 };
        let (count, selected) = (rows(&ui), ui.get_browser_selected());
        round.borrow_mut().step(
            delta,
            count,
            selected,
            ui.get_slide_random(),
            ui.get_slide_repeat(),
        )
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shuffle_holds_every_row_once_and_starts_with_the_one_shown() {
        let order = shuffled(50, 7, 12345);
        assert_eq!(order[0], 7);
        let mut sorted = order.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, (0..50).collect::<Vec<_>>());
        assert_ne!(order, shuffled(50, 7, 999), "another seed, another order");
    }

    /// The rows a show steps through from `first` until it ends.
    fn whole(round: &mut Round, count: i32, first: i32, random: bool) -> Vec<i32> {
        round.start(count, first, random);
        let mut seen = vec![first];
        let mut shown = first;
        loop {
            let next = round.step(1, count, shown, random, false);
            if next < 0 {
                return seen;
            }
            seen.push(next);
            shown = next;
        }
    }

    #[test]
    fn a_round_shows_every_photo_once_then_repeats_or_stops() {
        let mut round = Round::default();
        assert_eq!(whole(&mut round, 4, 2, false), [2, 3, 0, 1]);
        let mut seen = whole(&mut round, 5, 3, true);
        assert_eq!(seen[0], 3);
        seen.sort_unstable();
        assert_eq!(seen, [0, 1, 2, 3, 4]);
        round.start(3, 1, false);
        assert_eq!(round.step(1, 3, 1, false, true), 2);
        assert_eq!(round.step(1, 3, 2, false, true), 0);
        assert_eq!(round.step(1, 3, 0, false, true), 1, "the next round");
        assert_eq!(round.step(-1, 3, 1, false, true), 0);
    }

    #[test]
    fn previous_stays_on_the_first_photo_and_a_photo_picked_starts_anew() {
        let mut round = Round::default();
        round.start(3, 0, false);
        assert_eq!(round.step(-1, 3, 0, false, false), 0, "not the end");
        // The person picked row 2 by hand: a new round from there.
        assert_eq!(round.step(1, 3, 2, false, false), 0);
        // Nothing shown: the round's first photo comes first.
        assert_eq!(round.step(1, 3, -1, false, false), 0);
        assert_eq!(round.step(1, 0, -1, false, true), -1);
    }
}
