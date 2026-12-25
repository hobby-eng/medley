//! View → Scan contrast: which values of a grey scan show as black and which as white, as the
//! file says, in the window of a tissue, over the whole range, or turned by dragging over the
//! photo. A tissue's window stays for every CT looked at until another is chosen.
use super::io::Request;
use super::{Library, Main};
use crate::media::contrast::{Contrast, Greys, Units, Window};
use crate::medical::windows::{TISSUES, dragged};
use crate::workspaces::viewer::ScanContrast;
use slint::ComponentHandle;
use std::{cell::RefCell, rc::Rc};

/// How the window shows scans.
#[derive(Default)]
pub(super) struct State {
    pub asked: Contrast,
    /// What that came to for the frame that shows, where it is a grey scan's.
    pub greys: Option<Greys>,
    /// The same as the drag under way began.
    held: Option<Greys>,
}

/// The number a choice of the menu has, or -1 for a window set by hand.
fn number_of(asked: &Contrast) -> i32 {
    match asked {
        Contrast::File => 0,
        Contrast::Whole => 1,
        Contrast::Tissue(window) | Contrast::Own(window, _) => TISSUES
            .iter()
            .position(|(_, tissue)| tissue == window)
            .and_then(|at| i32::try_from(at + 2).ok())
            .unwrap_or(-1),
    }
}

/// The choice with this number.
fn choice(number: i32) -> Contrast {
    match usize::try_from(number) {
        Ok(1) => Contrast::Whole,
        Ok(n) if n >= 2 => TISSUES
            .get(n - 2)
            .map_or(Contrast::File, |(_, window)| Contrast::Tissue(*window)),
        _ => Contrast::File,
    }
}

/// A window's numbers as short as they mean something.
fn numbers(window: Window) -> String {
    let short = |value: f64| {
        let digits = if window.width >= 20.0 {
            0
        } else if window.width >= 0.2 {
            2
        } else {
            4
        };
        // Never "-0".
        format!("{:.digits$}", if value.abs() < 1e-9 { 0.0 } else { value })
    };
    format!("{} / {}", short(window.centre), short(window.width))
}

impl State {
    /// The choice that shapes the frame shown: one meant for other scans leaves the file's.
    fn shaping(&self, greys: &Greys) -> i32 {
        if self
            .asked
            .window(greys.units, &greys.series, greys.range)
            .is_some()
        {
            number_of(&self.asked)
        } else {
            0
        }
    }
}

impl Library {
    /// Shows what the window of the frame that shows came to, or hides it where there is none.
    pub(super) fn show_contrast(&mut self, ui: &Main, greys: Option<Greys>) {
        // While the three planes are open it is theirs; the photo's comes back after them.
        if let Some(open) = &mut self.planes {
            open.greys = greys;
        } else {
            self.put_contrast(ui, greys);
        }
    }

    /// Shows what the window of `greys` is, of the photo's or of the three planes'.
    pub(super) fn put_contrast(&mut self, ui: &Main, greys: Option<Greys>) {
        let global = ui.global::<ScanContrast>();
        global.set_available(greys.is_some());
        if let Some(greys) = &greys {
            let chosen = self.contrast.shaping(greys);
            let name = match usize::try_from(chosen) {
                Err(_) => "By hand",
                Ok(0) if greys.named => "File",
                Ok(0) => "Automatic",
                Ok(1) => "Whole range",
                Ok(n) => TISSUES[n - 2].0,
            };
            global.set_hounsfield(greys.units != Units::Other);
            global.set_chosen(chosen);
            global.set_shown(format!("{name}  {}", numbers(greys.window)).into());
        }
        self.contrast.greys = greys;
    }

    /// Shows this scan, and the ones it is meant for, in the window `asked`.
    pub(super) fn ask_contrast(&mut self, ui: &Main, asked: Contrast) {
        if self.planes.is_some() {
            self.planes_contrast(ui, asked);
            return;
        }
        if self.contrast.greys.is_none() || self.keeps_edits(ui) {
            return;
        }
        self.stop_frames(ui);
        self.contrast.asked = asked.clone();
        self.send(ui, Request::Contrast(asked));
        self.ask_frame(ui, self.frames.0, None);
    }

    /// The pointer pulls the window `across` and `down`, in shares of the photo, from where it
    /// was pressed.
    fn pull_contrast(&mut self, ui: &Main, across: f32, down: f32) {
        let Some(from) = self.contrast.held.clone() else {
            return;
        };
        let window = dragged(&from, f64::from(across), f64::from(down));
        self.ask_contrast(ui, Contrast::Own(window, from.series));
    }
}

pub(super) fn wire(ui: &Main, state: &Rc<RefCell<Library>>) {
    let global = ui.global::<ScanContrast>();
    let (weak, library) = (ui.as_weak(), state.clone());
    global.on_choose(move |number| {
        if let Some(ui) = weak.upgrade() {
            let mut library = library.borrow_mut();
            let asked = match (choice(number), &library.contrast.greys) {
                // Where the file does not say what its values count, the choice is for it alone.
                (Contrast::Tissue(window), Some(greys)) if greys.units == Units::Unsaid => {
                    Contrast::Own(window, greys.series.clone())
                }
                (asked, _) => asked,
            };
            library.ask_contrast(&ui, asked);
        }
    });
    let library = state.clone();
    global.on_pressed(move || {
        let mut library = library.borrow_mut();
        library.contrast.held = library.contrast.greys.clone();
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    global.on_pulled(move |across, down| {
        if let Some(ui) = weak.upgrade() {
            library.borrow_mut().pull_contrast(&ui, across, down);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_s_numbers_and_the_choices_agree() {
        for number in 0..=5 {
            assert_eq!(number_of(&choice(number)), number);
        }
        assert_eq!(choice(6), Contrast::File, "no such tissue");
        let own = Window {
            centre: 1.0,
            width: 2.0,
        };
        assert_eq!(number_of(&Contrast::Own(own, String::new())), -1);
        // A tissue chosen for one scan alone still has its name.
        let bone = Contrast::Own(TISSUES[0].1, "a scan".into());
        assert_eq!(number_of(&bone), 2);
    }

    #[test]
    fn a_tissue_s_window_shapes_a_ct_and_leaves_an_mri() {
        let greys = |units| Greys {
            window: TISSUES[2].1,
            range: (-1000.0, 2000.0),
            units,
            series: "1.2".into(),
            named: true,
        };
        let state = State {
            asked: choice(4),
            ..State::default()
        };
        assert_eq!(state.shaping(&greys(Units::Hounsfield)), 4);
        assert_eq!(state.shaping(&greys(Units::Other)), 0);
    }

    #[test]
    fn a_window_s_numbers_are_short() {
        let of = |centre, width| numbers(Window { centre, width });
        assert_eq!(of(40.0, 80.0), "40 / 80");
        assert_eq!(of(-600.4, 1500.2), "-600 / 1500");
        assert_eq!(of(0.5, 1.25), "0.50 / 1.25");
        assert_eq!(of(0.012, 0.05), "0.0120 / 0.0500");
        assert_eq!(of(-0.000_000_000_1, 100.0), "0 / 100");
    }
}
