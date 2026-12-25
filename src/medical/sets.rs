//! Which slices of a series make one volume. A series holds more than one where the same place
//! was taken again: at another time, with another echo or weighting, or a little further on.
//! Slices of two volumes never go into one picture without a word about it.
use crate::media::dicom::place::Placed;
use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

/// Slices nearer than this share of how far apart they should lie are of two volumes.
const NEAR: f64 = 0.75;
/// The share of its places a volume put together of several passes must have.
const FILLED: f64 = 0.7;
/// Echo times nearer than this, in thousandths of a millisecond, are one written differently.
const SAME_ECHO: i64 = 50;
/// The most passes that are weighed against each other: slices taken in more follow no order.
const MOST_PASSES: usize = 64;

/// One slice: a frame of a file.
#[derive(Clone, Debug)]
pub(super) struct Slice {
    pub path: Arc<PathBuf>,
    pub placed: Placed,
}

impl Slice {
    pub fn is(&self, other: &Self) -> bool {
        self.path == other.path && self.placed.frame == other.placed.frame
    }

    /// Its time, its echo and its weighting: another of these is another volume.
    fn kind(&self) -> [i64; 3] {
        let [_, time, echo, weighting] = self.placed.kin;
        [time, echo, weighting]
    }
}

/// How two slices follow one another by their numbers, and those of one file by theirs in it.
pub(super) fn by_number(a: &Slice, b: &Slice) -> Ordering {
    a.placed
        .number
        .total_cmp(&b.placed.number)
        .then_with(|| by_name(a, b))
}

fn by_name(a: &Slice, b: &Slice) -> Ordering {
    a.path
        .cmp(&b.path)
        .then(a.placed.frame.cmp(&b.placed.frame))
}

fn by_acquisition_and_number(a: &Slice, b: &Slice) -> Ordering {
    a.placed.kin[0]
        .cmp(&b.placed.kin[0])
        .then_with(|| by_number(a, b))
}

/// A slice and how far along the way through them it lies.
#[derive(Clone, Debug)]
pub(super) struct Lying {
    pub slice: Slice,
    pub along: f64,
}

/// The slices of a kind in the order of their places, each at a numbered one.
struct Places {
    slices: Vec<Lying>,
    /// The number of each slice's place; those a rounding apart share one.
    at: Vec<usize>,
    /// How many slices lie at each place.
    counts: Vec<usize>,
}

impl Places {
    fn of(slices: Vec<Lying>, hair: f64) -> Self {
        Self::grouped(slices, hair, false)
    }

    /// Slices nearer than `hair` share a place: each to the first there, or, `chained`, to the
    /// one before it.
    fn grouped(mut slices: Vec<Lying>, hair: f64, chained: bool) -> Self {
        slices.sort_by(|a, b| {
            a.along
                .total_cmp(&b.along)
                .then_with(|| by_number(&a.slice, &b.slice))
        });
        let (mut at, mut counts) = (Vec::with_capacity(slices.len()), Vec::<usize>::new());
        let mut start = f64::MIN;
        for one in &slices {
            let apart = one.along - start >= hair;
            if apart {
                counts.push(0);
            }
            if apart || chained {
                start = one.along;
            }
            at.push(counts.len() - 1);
            if let Some(count) = counts.last_mut() {
                *count += 1;
            }
        }
        Self { slices, at, counts }
    }

    fn most(&self) -> usize {
        self.counts.iter().copied().max().unwrap_or(0)
    }

    fn number(&self, n: usize) -> f64 {
        self.slices[n].slice.placed.number
    }

    fn along(&self, n: usize) -> f64 {
        self.slices[n].along
    }

    fn acquisition(&self, n: usize) -> i64 {
        self.slices[n].slice.placed.kin[0]
    }

    /// The acquisitions that hold slices of several places, so that where one ends a pass
    /// does. One for each place or each slice says nothing of the volumes.
    fn wide(&self) -> HashSet<i64> {
        let mut first = HashMap::new();
        (0..self.slices.len())
            .filter(|&n| *first.entry(self.acquisition(n)).or_insert(self.at[n]) != self.at[n])
            .map(|n| self.acquisition(n))
            .collect()
    }

    fn numbered_once(&self) -> bool {
        let mut seen = HashSet::new();
        (0..self.slices.len()).all(|n| seen.insert(self.number(n).to_bits()))
    }

    /// Which volume each slice belongs to where they were taken place by place, every volume's
    /// slice of one and then of the next: the numbers of each place are a run of their own.
    fn by_turns(&self, number: &dyn Fn(usize) -> f64) -> Option<Vec<usize>> {
        let most = self.most();
        // A place that has them all shows where the runs begin.
        let whole = self.counts.iter().position(|&count| count == most)?;
        let from = (0..self.slices.len())
            .filter(|&n| self.at[n] == whole)
            .map(number)
            .fold(f64::MAX, f64::min);
        #[expect(clippy::cast_precision_loss, reason = "a few thousand slices")]
        let long = most as f64;
        let (mut runs, mut places) = (HashMap::new(), HashMap::new());
        let mut taken = HashSet::new();
        (0..self.slices.len())
            .map(|n| {
                let on = number(n) - from;
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "a number too large for it is one no other has"
                )]
                let (run, turn) = ((on / long).floor() as i64, on.rem_euclid(long) as usize);
                let place = self.at[n];
                let own = *runs.entry(run).or_insert(place) == place
                    && *places.entry(place).or_insert(run) == run;
                (own && turn < most && taken.insert((run, turn))).then_some(turn)
            })
            .collect()
    }

    /// As `by_turns`, also where the numbers leave some out but no slice is missing.
    fn turns(&self) -> Option<Vec<usize>> {
        self.by_turns(&|n| self.number(n)).or_else(|| {
            let ranks = self.ranks().filter(|_| self.numbered_once())?;
            self.by_turns(&|n| ranks[n])
        })
    }

    /// The place of each slice in the order of the numbers, where every place has as many
    /// slices and so none is missing.
    fn ranks(&self) -> Option<Vec<f64>> {
        if self.counts.iter().any(|&count| count != self.most()) {
            return None;
        }
        let order = self.taken();
        let mut ranks = vec![0.0; order.len()];
        for (rank, &n) in order.iter().enumerate() {
            #[expect(clippy::cast_precision_loss, reason = "a few thousand slices")]
            let rank = rank as f64;
            ranks[n] = rank;
        }
        Some(ranks)
    }

    /// The slices of each round where they were taken volume by volume: so many numbers
    /// after one another as there are places, each of them once, a few files missing at most.
    fn rounds(&self) -> Option<Vec<Vec<usize>>> {
        let rounds_by = |number: &dyn Fn(usize) -> f64, from: f64| {
            #[expect(clippy::cast_precision_loss, reason = "a few thousand slices")]
            let long = self.counts.len() as f64;
            let mut rounds = vec![Vec::new(); self.most()];
            let mut seen = HashSet::new();
            for (n, &place) in self.at.iter().enumerate() {
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "a number too large for it is of no round"
                )]
                let round = ((number(n) - from) / long).floor() as usize;
                rounds.get_mut(round)?.push(n);
                if !seen.insert((round, place)) {
                    return None;
                }
            }
            for round in &mut rounds {
                round.sort_by(|&a, &b| number(a).total_cmp(&number(b)));
            }
            Some(rounds)
        };
        if let Some(ranks) = self.ranks() {
            return rounds_by(&|n| ranks[n], 0.0);
        }
        let missing = self.most() * self.counts.len() - self.slices.len();
        if !self.numbered_once() || 4 * missing > self.counts.len().max(4) {
            return None;
        }
        let ends = (0..self.slices.len()).map(|n| self.number(n));
        let first = ends.clone().fold(f64::MAX, f64::min);
        let last = ends.fold(f64::MIN, f64::max);
        #[expect(clippy::cast_precision_loss, reason = "a few thousand slices")]
        let earliest = last + 1.0 - (self.most() * self.counts.len()) as f64;
        // Where the first or the last files may be missing, only numbers that begin with 1 say
        // which of them are.
        let from = if (first - earliest).abs() < 0.5 {
            first
        } else if earliest <= 1.0 && first >= 1.0 {
            1.0
        } else {
            return None;
        };
        rounds_by(&|n| self.number(n), from)
    }

    /// The slices in the order they were taken, cut where the way through them turns back,
    /// stops at a place, suddenly goes in smaller steps, or another of the acquisitions `wide`
    /// begins.
    fn passes(&self, order: &[usize], wide: &HashSet<i64>) -> Vec<Vec<usize>> {
        let apart = |a: usize, b: usize| {
            let (a, b) = (self.acquisition(a), self.acquisition(b));
            a != b && wide.contains(&a) && wide.contains(&b)
        };
        let mut passes: Vec<Vec<usize>> = Vec::new();
        let mut least = f64::MAX;
        for &n in order {
            let goes_on = passes.last().and_then(|own| {
                let (&first, &last) = own.first().zip(own.last())?;
                let step = self.along(n) - self.along(last);
                let way = self.along(last) - self.along(first);
                let on = self.at[n] != self.at[last]
                    && !apart(last, n)
                    && step * way >= 0.0
                    // One step alone may be long because a slice is missing.
                    && (own.len() < 3 || step.abs() >= NEAR * least);
                on.then_some(step.abs())
            });
            match (goes_on, passes.last_mut()) {
                (Some(step), Some(own)) => {
                    least = least.min(step);
                    own.push(n);
                }
                _ => {
                    least = f64::MAX;
                    passes.push(vec![n]);
                }
            }
        }
        // A slice taken once more by itself is no beginning of the pass after it, though the way
        // from it to the first slice there is one.
        for n in 1..passes.len() {
            let (before, after) = passes.split_at_mut(n);
            let (Some(alone), Some(next)) = (before.last_mut(), after.first_mut()) else {
                continue;
            };
            let (&[_, first], &[second, third, ..]) = (alone.as_slice(), next.as_slice()) else {
                continue;
            };
            let (on, further) = (
                self.along(second) - self.along(first),
                self.along(third) - self.along(second),
            );
            if on * further > 0.0 && on.abs() < 1.5 * further.abs() && !apart(first, second) {
                alone.pop();
                next.insert(0, first);
            }
        }
        // Up and then down: where the last slice of the way up is missing, the first of the way
        // down stands for it, but its number goes on with those after it.
        for n in 1..passes.len() {
            let (before, after) = passes.split_at_mut(n);
            let (Some(up), Some(down)) = (before.last_mut(), after.first_mut()) else {
                continue;
            };
            let (&[.., second, peak], &[first, next, ..]) = (up.as_slice(), down.as_slice()) else {
                continue;
            };
            let missing = self.number(peak) - self.number(second);
            let same_way = (self.along(first) - self.along(peak))
                * (self.along(next) - self.along(first))
                > 0.0;
            if same_way && missing > self.number(first) - self.number(peak) && !apart(peak, first) {
                up.pop();
                down.insert(0, peak);
            }
        }
        passes
    }

    /// The orders the slices may have been taken in: by number, by acquisition and number, by
    /// name. The one that makes the fewest passes is the one.
    fn in_order(&self) -> (Vec<usize>, Vec<Vec<usize>>) {
        let orders: [fn(&Slice, &Slice) -> Ordering; 3] =
            [by_number, by_acquisition_and_number, by_name];
        let wide = self.wide();
        orders
            .into_iter()
            .map(|follow| {
                let mut order: Vec<usize> = (0..self.slices.len()).collect();
                order.sort_by(|&a, &b| follow(&self.slices[a].slice, &self.slices[b].slice));
                let passes = self.passes(&order, &wide);
                (order, passes)
            })
            .min_by_key(|(_, passes)| passes.len())
            .unwrap_or_default()
    }

    /// How far each of `slices` lies, from the first to the last.
    fn alongs(&self, slices: &[usize]) -> Vec<f64> {
        let mut alongs: Vec<f64> = slices.iter().map(|&n| self.along(n)).collect();
        alongs.sort_by(f64::total_cmp);
        alongs
    }

    /// Whether passes with no place in common are one volume: the second goes on where the
    /// first ends, or each fills the gaps of the other. `apart` is how far apart the file says
    /// that slices lie, or how thick they are.
    fn fit(&self, a: &[usize], b: &[usize], apart: Option<f64>) -> bool {
        let (first, second) = (self.alongs(a), self.alongs(b));
        let ends = |own: &[f64]| own.first().copied().zip(own.last().copied());
        let (Some((low, high)), Some((other_low, other_high))) = (ends(&first), ends(&second))
        else {
            return false;
        };
        let ahead = (other_low - high).max(low - other_high);
        if ahead > 0.0 {
            let pitch = [apart, least_gap(&first), least_gap(&second)]
                .into_iter()
                .flatten()
                .fold(f64::MAX, f64::min);
            return pitch == f64::MAX || ahead >= NEAR * pitch;
        }
        let mut all = first;
        all.extend(second);
        all.sort_by(f64::total_cmp);
        even(&all, apart)
    }

    /// The volume of each acquisition, where there is one for each of the slices of a place.
    fn by_acquisition(&self) -> Option<Vec<Volume>> {
        let mut volumes: BTreeMap<i64, Vec<usize>> = BTreeMap::new();
        for (n, one) in self.slices.iter().enumerate() {
            volumes.entry(one.slice.placed.kin[0]).or_default().push(n);
        }
        let mut seen = HashSet::new();
        let once = volumes
            .iter()
            .all(|(own, slices)| slices.iter().all(|&n| seen.insert((*own, self.at[n]))));
        (once && volumes.len() == self.most()).then(|| {
            let volumes = volumes.into_values().map(Volume::of);
            volumes.map(Volume::told).collect()
        })
    }

    /// The volumes of slices that were taken volume by volume, each in the same number of them.
    fn by_rounds(&self, apart: Option<f64>) -> Option<Vec<Volume>> {
        let wide = self.wide();
        let rounds = self.rounds()?;
        // A slice taken once more may stand for one that is missing: not where no number is
        // left out unseen and every round goes the same way, there or back.
        let told = (self.ranks().is_none() || self.numbered_through())
            && rounds.iter().all(|round| self.same_way(&rounds[0], round));
        let volumes = rounds
            .into_iter()
            .filter(|round| !round.is_empty())
            .flat_map(|round| self.together(self.passes(&round, &wide), apart))
            .map(|volume| Volume { told, ..volume })
            .collect();
        Some(volumes)
    }

    /// Whether two rounds come to the places both have in the same order, or the other way
    /// round.
    fn same_way(&self, a: &[usize], b: &[usize]) -> bool {
        let way = |own: &[usize], other: &[usize]| -> Vec<usize> {
            let held: HashSet<usize> = other.iter().map(|&n| self.at[n]).collect();
            let places = own.iter().map(|&n| self.at[n]);
            places.filter(|place| held.contains(place)).collect()
        };
        let (there, mut back) = (way(a, b), way(b, a));
        there == back || {
            back.reverse();
            there == back
        }
    }

    /// Whether the numbers leave none out, within each acquisition where they begin anew.
    fn numbered_through(&self) -> bool {
        let steps: Vec<f64> = self
            .taken()
            .windows(2)
            .map(|pair| self.number(pair[1]) - self.number(pair[0]))
            .filter(|step| *step > 0.0)
            .collect();
        let least = steps.iter().copied().fold(f64::MAX, f64::min);
        steps.iter().all(|step| *step < 1.5 * least)
    }

    /// The volumes of slices of which some lie much nearer to one another than others, as
    /// those of a volume taken again a little further on do, where the files tell them apart
    /// once such slices count as lying at one place.
    fn by_near(&self, apart: Option<f64>) -> Option<Vec<Volume>> {
        let mut gaps: Vec<f64> = self
            .slices
            .windows(2)
            .map(|pair| pair[1].along - pair[0].along)
            .filter(|gap| *gap > 0.0)
            .collect();
        gaps.sort_by(f64::total_cmp);
        let (small, large) = gaps
            .windows(2)
            .map(|pair| (pair[0], pair[1]))
            .max_by(|a, b| (a.1 / a.0).total_cmp(&(b.1 / b.0)))?;
        if large < 2.0 * small || even(&self.alongs(&self.every()), None) {
            return None;
        }
        let near = Self::grouped(self.slices.clone(), (small * large).sqrt(), true);
        // Gaps where files are missing part no more than a few such places.
        let whole = near.counts.iter().filter(|&&count| count == near.most());
        if near.most() < 2 || near.counts.len() < 3 || 2 * whole.count() < near.counts.len() {
            return None;
        }
        near.turns()
            .map(|turns| volumes_by(&turns))
            .or_else(|| near.by_acquisition())
            .or_else(|| near.by_rounds(apart))
    }

    fn every(&self) -> Vec<usize> {
        (0..self.slices.len()).collect()
    }

    /// Every slice in the order of the acquisitions, and of the numbers within them.
    fn taken(&self) -> Vec<usize> {
        let mut order = self.every();
        order.sort_by(|&a, &b| {
            by_acquisition_and_number(&self.slices[a].slice, &self.slices[b].slice)
        });
        order
    }

    /// The volumes of slices that no turns tell apart, and whether anything does.
    fn volumes(&self, apart: Option<f64>) -> (Vec<Volume>, bool) {
        if let Some(volumes) = self.by_near(apart) {
            return (volumes, true);
        }
        let (volumes, sure) = self.by_passes(apart);
        let longest = |volumes: &[Volume]| volumes.iter().map(|own| own.slices.len()).max();
        match self.by_acquisition() {
            Some(own) if self.most() > 1 && longest(&own) >= longest(&volumes) => (own, true),
            _ => (volumes, sure),
        }
    }

    /// The volumes of slices that were taken pass by pass, and whether the files tell them
    /// apart.
    fn by_passes(&self, apart: Option<f64>) -> (Vec<Volume>, bool) {
        let (order, passes) = self.in_order();
        let repeated = self.most() > 1;
        // Numbers that say nothing of the places do not part slices that each have their own.
        if !repeated && passes.len() > 2 && 3 * passes.len() > self.slices.len() {
            let filling = !even(&self.alongs(&order), apart);
            let volume = Volume::of(order);
            return (vec![Volume { filling, ..volume }], true);
        }
        let usual = {
            let mut steps: Vec<f64> = order
                .windows(2)
                .map(|pair| self.number(pair[1]) - self.number(pair[0]))
                .collect();
            steps.sort_by(f64::total_cmp);
            steps.get(steps.len() / 2).copied().unwrap_or(1.0)
        };
        // Passes go together until one comes to a place again.
        let mut groups: Vec<Vec<Vec<usize>>> = Vec::new();
        let mut held: HashSet<usize> = HashSet::new();
        let mut again: Vec<Volume> = Vec::new();
        for pass in passes {
            let (twice, new): (Vec<usize>, Vec<usize>) =
                pass.iter().partition(|&&n| held.contains(&self.at[n]));
            if let Some(group) = groups.last_mut() {
                // A slice taken once more on the way does not end the volume, as its number
                // says.
                let follows = group
                    .last()
                    .and_then(|last| last.last())
                    .is_some_and(|&last| {
                        (self.number(pass[0]) - self.number(last) - usual).abs() < 0.5
                    });
                let retaken = follows
                    && !twice.is_empty()
                    && !new.is_empty()
                    && twice.len() < held.len()
                    && 4 * twice.len() <= held.len().min(pass.len()).max(4)
                    && self.fit(&group.concat(), &new, apart);
                if twice.is_empty() || retaken {
                    held.extend(new.iter().map(|&n| self.at[n]));
                    match group.last_mut() {
                        Some(last) if retaken => last.extend(new),
                        _ => group.push(new),
                    }
                    again.extend(twice.into_iter().map(|n| Volume::of(vec![n])));
                    continue;
                }
            }
            held = pass.iter().map(|&n| self.at[n]).collect();
            groups.push(vec![pass]);
        }
        // Where each volume is one pass, or an acquisition, nothing is guessed.
        let acquired = self.each_acquires(&groups);
        let whole = acquired || groups.iter().all(|group| group.len() == 1);
        if repeated
            && !acquired
            && let Some(volumes) = self.by_rounds(apart)
            && (!whole || volumes.iter().all(|volume| volume.told))
        {
            return (volumes, true);
        }
        let sure = !repeated || whole;
        let several = groups.len() > 1;
        if !sure && self.counts.iter().all(|&count| count == self.most()) {
            // The first at each place, the second, and so on.
            let mut before = vec![0; self.counts.len()];
            let mut volumes = vec![Vec::new(); self.most()];
            for n in order {
                volumes[before[self.at[n]]].push(n);
                before[self.at[n]] += 1;
            }
            return (volumes.into_iter().map(Volume::of).collect(), false);
        }
        let mut volumes: Vec<Volume> = groups
            .into_iter()
            .flat_map(|group| {
                let mut volumes = self.together(group, apart);
                if let [one] = volumes.as_mut_slice() {
                    one.told = acquired && several;
                }
                volumes
            })
            .collect();
        volumes.append(&mut again);
        (volumes, sure)
    }

    /// Whether each of the volumes `groups` is one acquisition that no other has slices of.
    fn each_acquires(&self, groups: &[Vec<Vec<usize>>]) -> bool {
        let mut seen = HashSet::new();
        groups.iter().all(|group| {
            let own: HashSet<i64> = group
                .iter()
                .flatten()
                .map(|&n| self.acquisition(n))
                .collect();
            own.len() == 1 && own.into_iter().all(|one| seen.insert(one))
        })
    }

    /// The volumes that passes with no place in common make: one, or as many as do not fit.
    fn together(&self, passes: Vec<Vec<usize>>, apart: Option<f64>) -> Vec<Volume> {
        if !(2..=MOST_PASSES).contains(&passes.len()) || even(&self.alongs(&passes.concat()), apart)
        {
            return vec![self.volume(&passes, apart)];
        }
        let mut volumes: Vec<Vec<Vec<usize>>> = Vec::new();
        for pass in passes {
            let longest = volumes
                .iter_mut()
                .filter(|volume| self.fit(&volume.concat(), &pass, apart))
                .max_by_key(|volume| volume.iter().map(Vec::len).sum::<usize>());
            match longest {
                Some(volume) => volume.push(pass),
                None => volumes.push(vec![pass]),
            }
        }
        volumes
            .into_iter()
            .map(|passes| self.volume(&passes, apart))
            .collect()
    }

    /// The volume of these passes. Where some lie among the slices of others it says so, but not
    /// where the file itself says that slices lie as near as they then do.
    fn volume(&self, passes: &[Vec<usize>], apart: Option<f64>) -> Volume {
        let slices = passes.concat();
        let said = least_gap(&self.alongs(&slices))
            .zip(apart)
            .is_some_and(|(step, apart)| (apart - step).abs() <= 0.25 * step);
        Volume {
            filling: passes.len() > 1 && !said && self.filling(passes),
            ..Volume::of(slices)
        }
    }

    /// Whether some passes lie among the slices of others.
    fn filling(&self, passes: &[Vec<usize>]) -> bool {
        let mut ends: Vec<(f64, f64)> = passes
            .iter()
            .filter_map(|pass| {
                let alongs = self.alongs(pass);
                alongs.first().copied().zip(alongs.last().copied())
            })
            .collect();
        ends.sort_by(|a, b| a.0.total_cmp(&b.0));
        ends.windows(2).any(|pair| pair[1].0 < pair[0].1)
    }
}

/// Slices, by their numbers in `Places`, that make one volume.
struct Volume {
    slices: Vec<usize>,
    /// They were taken in passes that lie among one another.
    filling: bool,
    /// The files tell them from the others by a rule that holds for all of them.
    told: bool,
}

impl Volume {
    fn of(slices: Vec<usize>) -> Self {
        Self {
            slices,
            filling: false,
            told: false,
        }
    }

    fn told(self) -> Self {
        Self { told: true, ..self }
    }
}

/// The least way from one to the next of places in their order.
fn least_gap(alongs: &[f64]) -> Option<f64> {
    alongs
        .windows(2)
        .map(|pair| pair[1] - pair[0])
        .reduce(f64::min)
}

/// Whether slices at these places, in their order, lie as those of one volume do: as far apart
/// as they should, each gap one step or, where a file is missing, a few whole ones.
fn even(alongs: &[f64], apart: Option<f64>) -> bool {
    let (Some(step), Some((first, last))) = (least_gap(alongs), alongs.first().zip(alongs.last()))
    else {
        return true;
    };
    let whole = alongs.windows(2).all(|pair| {
        let steps = (pair[1] - pair[0]) / step;
        (steps - steps.round()).abs() <= 0.25
    });
    #[expect(clippy::cast_precision_loss, reason = "a few thousand slices")]
    let filled = alongs.len() as f64 >= FILLED * ((last - first) / step + 1.0);
    whole && filled && apart.is_none_or(|apart| step >= NEAR * apart)
}

/// Slices that make one volume.
struct Set {
    slices: Vec<Lying>,
    filling: bool,
    told: bool,
}

/// The slices of `places` as the volumes `volumes` of them.
fn sets_of(places: Places, volumes: Vec<Volume>) -> Vec<Set> {
    let mut slices: Vec<Option<Lying>> = places.slices.into_iter().map(Some).collect();
    volumes
        .into_iter()
        .map(|volume| Set {
            slices: volume
                .slices
                .into_iter()
                .filter_map(|n| slices.get_mut(n)?.take())
                .collect(),
            filling: volume.filling,
            told: volume.told,
        })
        .collect()
}

/// The slices of each turn, from which volume each is.
fn volumes_by(turns: &[usize]) -> Vec<Volume> {
    let mut volumes: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (n, turn) in turns.iter().enumerate() {
        volumes.entry(*turn).or_default().push(n);
    }
    let volumes = volumes.into_values().map(Volume::of);
    volumes.map(Volume::told).collect()
}

/// Whether the numbers of the slices of a volume say that it is none: they leave out more of
/// them than places, but for those of `others`, or some are there twice. None where they do not
/// go one way through it, and so tell nothing.
fn skips(slices: &[Lying], others: &[f64]) -> Option<bool> {
    let mut taken: Vec<(f64, f64)> = slices
        .iter()
        .map(|one| (one.slice.placed.number, one.along))
        .collect();
    taken.sort_by(|a, b| a.0.total_cmp(&b.0));
    let median = |mut steps: Vec<f64>| {
        steps.sort_by(f64::total_cmp);
        steps.get(steps.len() / 2).copied().unwrap_or(1.0)
    };
    let pairs = || taken.windows(2).map(|pair| (pair[0], pair[1]));
    let mut numbers: Vec<f64> = taken.iter().map(|one| one.0).collect();
    numbers.extend(others);
    numbers.sort_by(f64::total_cmp);
    let usual = numbers
        .windows(2)
        .map(|pair| pair[1] - pair[0])
        .filter(|step| *step > 0.0)
        .fold(f64::MAX, f64::min);
    let step = median(pairs().map(|(a, b)| (b.1 - a.1).abs()).collect());
    let up = pairs().filter(|(a, b)| b.1 > a.1).count();
    if !pairs().all(|(a, b)| b.0 > a.0) {
        // Those of each acquisition may begin anew, and files without any have one for all.
        let own: HashSet<(i64, u64)> = slices
            .iter()
            .map(|one| &one.slice.placed)
            .map(|placed| (placed.kin[0], placed.number.to_bits()))
            .collect();
        let any = pairs().any(|(a, b)| b.0 > a.0);
        return (any && own.len() < slices.len()).then_some(true);
    }
    if up != 0 && up + 1 != taken.len() {
        return None;
    }
    Some(pairs().any(|(a, b)| {
        let from = others.partition_point(|&other| other <= a.0);
        let to = others.partition_point(|&other| other < b.0);
        #[expect(clippy::cast_precision_loss, reason = "a few thousand slices")]
        let between = to.saturating_sub(from) as f64;
        let missing = (b.0 - a.0) / usual - 1.0 - between;
        missing > (b.1 - a.1).abs() / step - 0.5
    }))
}

/// What tells the kinds of the slices: not what counts up from place to place, which would
/// leave each by itself.
fn telling(all: &Places) -> [bool; 3] {
    std::array::from_fn(|which| {
        let mut places: HashMap<i64, usize> = HashMap::new();
        let mut several = false;
        for (one, &at) in all.slices.iter().zip(&all.at) {
            let kind = one.slice.kind()[which];
            several |= *places.entry(kind).or_insert(at) != at;
        }
        several
    })
}

/// What each echo time stands for: the first of those that differ only in how they are written.
fn echoes(all: &Places) -> HashMap<i64, i64> {
    let mut times: Vec<i64> = all.slices.iter().map(|one| one.slice.kind()[1]).collect();
    times.sort_unstable();
    times.dedup();
    let mut stands = (i64::MIN, i64::MIN);
    times
        .into_iter()
        .map(|time| {
            if time.saturating_sub(stands.1) > SAME_ECHO {
                stands.0 = time;
            }
            stands.1 = time;
            (time, stands.0)
        })
        .collect()
}

/// How many acquisitions the slices shown are of, where that may be as many volumes: they lie
/// among one another, others are left out, or files between them are missing.
fn acquisitions(slices: &[Lying], others: bool) -> Option<usize> {
    let mut own: BTreeMap<i64, Vec<(f64, f64)>> = BTreeMap::new();
    for one in slices {
        let placed = &one.slice.placed;
        own.entry(placed.kin[0])
            .or_default()
            .push((one.along, placed.number));
    }
    if own.values().filter(|slices| slices.len() > 1).count() < 2 {
        return None;
    }
    let ends = |slices: &[(f64, f64)], which: fn(&(f64, f64)) -> f64| {
        slices
            .iter()
            .map(which)
            .fold((f64::MAX, f64::MIN), |ends, n| {
                (ends.0.min(n), ends.1.max(n))
            })
    };
    let mut lie: Vec<(f64, f64)> = own.values().map(|own| ends(own, |one| one.0)).collect();
    lie.sort_by(|a, b| a.0.total_cmp(&b.0));
    let among = lie.windows(2).any(|pair| pair[1].0 < pair[0].1);
    let mut numbers: Vec<(f64, f64)> = own.values().map(|own| ends(own, |one| one.1)).collect();
    numbers.sort_by(|a, b| a.0.total_cmp(&b.0));
    // Numbers that begin anew with each acquisition leave no gap to be seen.
    let missing = numbers.windows(2).any(|pair| pair[1].0 - pair[0].1 > 1.5);
    (others || among || missing).then_some(own.len())
}

/// The volumes the slices make, and whether the files tell them all apart.
fn told_apart(all: Vec<Lying>, apart: Option<f64>, hair: f64) -> (Vec<Set>, bool) {
    let all = Places::of(all, hair);
    let telling = telling(&all);
    let echoes = echoes(&all);
    let kind = |one: &Slice| {
        let mut kind = one.kind();
        kind[1] = echoes.get(&kind[1]).copied().unwrap_or(kind[1]);
        for (value, tells) in kind.iter_mut().zip(telling) {
            if !tells {
                *value = 0;
            }
        }
        kind
    };
    // Those of all kinds may have been taken place by place together.
    if all.most() > 1
        && let Some(turns) = all.turns()
    {
        let mut kinds = HashMap::new();
        let one_kind = all.slices.iter().zip(&turns).all(|(one, turn)| {
            let kind = kind(&one.slice);
            *kinds.entry(*turn).or_insert(kind) == kind
        });
        if one_kind {
            let volumes = volumes_by(&turns);
            return (sets_of(all, volumes), true);
        }
    }
    let mut kinds: BTreeMap<[i64; 3], Vec<Lying>> = BTreeMap::new();
    for one in all.slices {
        kinds.entry(kind(&one.slice)).or_default().push(one);
    }
    let (mut sets, mut sure) = (Vec::new(), true);
    let several = kinds.len() > 1;
    for slices in kinds.into_values() {
        let places = Places::of(slices, hair);
        let turns = (places.most() > 1).then(|| places.turns()).flatten();
        let volumes = match turns {
            Some(turns) => volumes_by(&turns),
            None => {
                let (mut volumes, told) = places.volumes(apart);
                sure &= told;
                if let [one] = volumes.as_mut_slice() {
                    one.told |= several;
                }
                volumes
            }
        };
        sets.extend(sets_of(places, volumes));
    }
    (sets, sure)
}

/// Of the slices of a series, those of the volume the slice chosen belongs to, in their order,
/// and what to say of the others.
pub(super) fn of_the_chosen(
    all: Vec<Lying>,
    chosen: &Slice,
    hair: f64,
) -> (Vec<Lying>, Vec<String>) {
    let total = all.len();
    let (mut sets, sure) = told_apart(all, chosen.placed.apart, hair);
    let own = sets
        .iter()
        .position(|set| set.slices.iter().any(|one| one.slice.is(chosen)))
        .unwrap_or(0);
    let every = sets.first().map_or(0, |set| set.slices.len());
    let even = every > 1 && sets.len() > 1 && sets.iter().all(|set| set.slices.len() == every);
    let count = sets.len();
    let mut notes = Vec::new();
    let Set {
        mut slices,
        filling,
        told,
    } = sets.swap_remove(own);
    let sure = sure
        && (told || {
            let mut others: Vec<f64> = sets
                .iter()
                .flat_map(|set| &set.slices)
                .map(|one| one.slice.placed.number)
                .collect();
            others.sort_by(f64::total_cmp);
            // Numbers in no order leave a volume in doubt only where there are others.
            !skips(&slices, &others).unwrap_or(!sets.is_empty())
        });
    let mut alone = false;
    // A slice taken once more by itself is looked at among those of another volume.
    if let [one] = slices.as_slice()
        && let Some(around) = sets
            .into_iter()
            .filter(|set| set.slices.len() > 1)
            .max_by_key(|set| {
                (
                    set.slices[0].slice.kind() == chosen.kind(),
                    set.slices.len(),
                )
            })
    {
        alone = true;
        let one = one.clone();
        slices = around.slices;
        slices.retain(|other| (other.along - one.along).abs() >= hair);
        slices.push(one);
    }
    slices.sort_by(|a, b| a.along.total_cmp(&b.along));
    let left = total - slices.len();
    if alone {
        notes.push(
            "The slice chosen was taken by itself: it is shown among the slices of another \
             volume of its series."
                .into(),
        );
    } else if even {
        notes.push(format!(
            "The series holds {count} volumes, as one taken several times does: number {}, that \
             of the slice chosen, is shown.",
            own + 1
        ));
    } else if left == 1 {
        notes.push("1 more slice of the series belongs to another volume and is left out.".into());
    } else if left > 1 {
        notes.push(format!(
            "{left} more slices of the series belong to other volumes, taken at another time or \
             in another way, and are left out."
        ));
    }
    if let Some(count) = acquisitions(&slices, left > 0).filter(|_| sure) {
        notes.push(format!(
            "The slices shown are of {count} acquisitions, which may be volumes of their own."
        ));
    } else if filling {
        notes.push(
            "The slices were taken in passes that lie among one another, which may be volumes \
             of their own."
                .into(),
        );
    }
    if !sure {
        notes.push(
            "The files do not tell for certain which slices belong together: what is shown may \
             be mixed of several volumes."
                .into(),
        );
    }
    (slices, notes)
}

#[cfg(test)]
mod tests;
