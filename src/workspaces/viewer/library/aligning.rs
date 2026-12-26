//! Compare's Align: the photos after the first laid over it, by what they show or by three points
//! marked in two of them, and the second saved so.
use super::{Library, Main, Request};
use crate::media::align::{Align, Fit, Point};
use crate::workspaces::viewer::{AlignMark, Aligning};
use slint::{ComponentHandle, ModelRc, VecModel};
use std::cell::RefCell;
use std::rc::Rc;

/// How near a mark a click takes it away, as a share of the photo.
const NEAR: f64 = 0.012;

/// What of Compare is laid over what.
#[derive(Default)]
pub(super) struct State {
    /// How the photos that show, or are being read, are laid.
    pub how: Align,
    /// Where the first's points lie in each, as they show.
    pub fits: Vec<Option<Fit>>,
    /// The points marked in the first and in the second photo, each at its number.
    marks: [[Option<Point>; 3]; 2],
}

impl State {
    /// Marks a point of one of the two photos, or takes the one there away; gives them all once
    /// each has three.
    fn mark(&mut self, photo: usize, (x, y): Point) -> Option<Align> {
        let marks = self.marks.get_mut(photo)?;
        let near =
            |mark: &Option<Point>| mark.is_some_and(|mark| (mark.0 - x).hypot(mark.1 - y) < NEAR);
        if let Some(near) = marks.iter_mut().find(|mark| near(mark)) {
            *near = None;
        } else if let Some(free) = marks.iter_mut().find(|mark| mark.is_none()) {
            // One taken away and marked anew keeps its number, and so the other photo's point.
            *free = Some((x, y));
        }
        match self.marks {
            [[Some(a), Some(b), Some(c)], [Some(d), Some(e), Some(f)]] => {
                Some(Align::Points([a, b, c], [d, e, f]))
            }
            _ => None,
        }
    }

    #[expect(clippy::cast_possible_truncation, reason = "a share of the photo")]
    fn show(&self, ui: &Main) {
        let rows: Vec<AlignMark> = (0..)
            .zip(&self.marks)
            .flat_map(|(photo, marks)| {
                (1..).zip(marks).filter_map(move |(number, mark)| {
                    let (x, y) = (*mark)?;
                    Some(AlignMark {
                        photo,
                        number,
                        x: x as f32,
                        y: y as f32,
                    })
                })
            })
            .collect();
        ui.global::<Aligning>()
            .set_marks(ModelRc::new(VecModel::from(rows)));
    }
}

impl Library {
    /// Forgets what was laid over what, as other photos are compared; those laid by what they
    /// show stay so.
    pub(super) fn align_anew(&self, ui: &Main, all: bool) {
        let mut state = self.aligning.borrow_mut();
        state.marks = Default::default();
        state.show(ui);
        if all || state.how != Align::Itself {
            state.how = Align::No;
        }
        ui.global::<Aligning>().set_marking(false);
    }

    /// Shows how the photos read came to lie.
    pub(super) fn show_aligned(&self, ui: &Main, fits: Vec<Option<Fit>>) {
        let aligning = ui.global::<Aligning>();
        let laid = fits.iter().any(Option::is_some);
        aligning.set_aligned(laid);
        aligning.set_second(fits.get(1).is_some_and(Option::is_some));
        let mut state = self.aligning.borrow_mut();
        state.fits = fits;
        if laid {
            aligning.set_marking(false);
        } else {
            state.how = Align::No;
        }
    }
}

pub(super) fn wire(ui: &Main, state: &Rc<RefCell<Library>>) {
    let aligning = ui.global::<Aligning>();
    let (weak, library) = (ui.as_weak(), state.clone());
    aligning.on_align(move |by_itself| {
        let Some(ui) = weak.upgrade() else { return };
        let library = library.borrow();
        library.align_anew(&ui, true);
        library.aligning.borrow_mut().how = if by_itself { Align::Itself } else { Align::No };
        library.compare_again(&ui);
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    aligning.on_begin(move |marking| {
        let Some(ui) = weak.upgrade() else { return };
        let library = library.borrow();
        let laid = library.aligning.borrow().how != Align::No;
        library.align_anew(&ui, true);
        ui.global::<Aligning>().set_marking(marking);
        // The points are marked in the photos as they are.
        if laid {
            library.compare_again(&ui);
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    aligning.on_mark(move |photo, x, y| {
        let Some(ui) = weak.upgrade() else { return };
        let library = library.borrow();
        let Ok(photo) = usize::try_from(photo) else {
            return;
        };
        let point = (f64::from(x), f64::from(y));
        let whole = {
            let mut state = library.aligning.borrow_mut();
            let whole = state.mark(photo, point);
            state.show(&ui);
            whole
        };
        if let Some(how) = whole {
            library.aligning.borrow_mut().how = how;
            library.compare_again(&ui);
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    aligning.on_save(move || {
        let Some(ui) = weak.upgrade() else { return };
        let library = library.borrow();
        let fit = library.aligning.borrow().fits.get(1).copied().flatten();
        let paths = library.compared.borrow().clone();
        if let ([first, second, ..], Some(fit)) = (paths.as_slice(), fit) {
            ui.set_browser_status("Laying the photo over the first at its full size…".into());
            library.send(
                &ui,
                Request::SaveAligned(first.clone(), second.clone(), fit),
            );
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_points_in_each_photo_are_enough() {
        let mut state = State::default();
        for point in [(0.1, 0.1), (0.9, 0.1), (0.5, 0.9)] {
            assert_eq!(state.mark(0, point), None);
        }
        assert_eq!(state.mark(0, (0.3, 0.3)), None, "a fourth is not taken");
        assert!(state.marks[0].iter().all(Option::is_some));
        assert_eq!(state.mark(0, (0.101, 0.1)), None, "one is taken away");
        assert_eq!(state.marks[0][0], None);
        assert_eq!(state.mark(0, (0.2, 0.1)), None);
        assert_eq!(state.mark(1, (0.1, 0.2)), None);
        assert_eq!(state.mark(1, (0.9, 0.2)), None);
        let whole = state.mark(1, (0.5, 1.0));
        assert_eq!(
            whole,
            Some(Align::Points(
                [(0.2, 0.1), (0.9, 0.1), (0.5, 0.9)],
                [(0.1, 0.2), (0.9, 0.2), (0.5, 1.0)]
            )),
            "the point marked anew is still the first"
        );
        assert_eq!(state.mark(1, (0.9, 0.2)), None);
        assert_eq!(
            state.mark(1, (0.9, 0.25)),
            Some(Align::Points(
                [(0.2, 0.1), (0.9, 0.1), (0.5, 0.9)],
                [(0.1, 0.2), (0.9, 0.25), (0.5, 1.0)]
            ))
        );
        assert_eq!(state.mark(2, (0.0, 0.0)), None, "there is no third side");
    }
}
