//! View → Toolbars and panels → Customize toolbar…: which buttons the toolbar shows and in
//! which order. The window draws a button by its number here (ui/viewer.slint); settings.txt
//! keeps the names, so a new button never takes the place of another.

use super::{Main, Panels, ToolbarRow};
use slint::{ComponentHandle, Model, ModelRc, VecModel};

/// Shows the layout: the toolbar's buttons and the dialog's rows, changed in place when the
/// dialog has them already, so the keyboard's place in it stays.
pub(super) fn show(ui: &Main, layout: &Layout) {
    ui.global::<Panels>()
        .set_buttons(ModelRc::new(VecModel::from(layout.shown())));
    let rows: Vec<ToolbarRow> = layout
        .0
        .iter()
        .map(|&(index, shown)| ToolbarRow {
            id: i32::try_from(index).unwrap_or(0),
            title: BUTTONS[index].1.into(),
            shown,
        })
        .collect();
    let shown = ui.get_toolbar_rows();
    if shown.row_count() == rows.len() {
        for (index, row) in rows.into_iter().enumerate() {
            if shown.row_data(index).as_ref() != Some(&row) {
                shown.set_row_data(index, row);
            }
        }
    } else {
        ui.set_toolbar_rows(ModelRc::new(VecModel::from(rows)));
    }
}

/// The layout the window holds: the dialog's rows when they name every button, else the
/// toolbar's buttons with the others after them.
pub(super) fn current(ui: &Main) -> Layout {
    let rows: Vec<(usize, bool)> = ui
        .get_toolbar_rows()
        .iter()
        .filter_map(|row| Some((usize::try_from(row.id).ok()?, row.shown)))
        .filter(|(index, _)| *index < BUTTONS.len())
        .collect();
    let mut seen: Vec<usize> = rows.iter().map(|(index, _)| *index).collect();
    seen.sort_unstable();
    seen.dedup();
    if seen.len() == BUTTONS.len() && rows.len() == BUTTONS.len() {
        return Layout(rows);
    }
    let names: Vec<&str> = ui
        .global::<Panels>()
        .get_buttons()
        .iter()
        .filter_map(|id| {
            BUTTONS
                .get(usize::try_from(id).ok()?)
                .map(|(name, _)| *name)
        })
        .collect();
    let text = if names.is_empty() {
        "none".to_owned()
    } else {
        names.join(" ")
    };
    Layout::parse(&text)
}

/// Connects the dialog's buttons: each change shows at once and is saved.
pub(super) fn wire(ui: &Main) {
    let change = |ui: &Main, apply: &dyn Fn(&mut Layout)| {
        let mut layout = current(ui);
        apply(&mut layout);
        show(ui, &layout);
        ui.invoke_preferences_changed();
    };
    let weak = ui.as_weak();
    ui.on_toolbar_move(move |row, up| {
        if let (Some(ui), Ok(row)) = (weak.upgrade(), usize::try_from(row)) {
            change(&ui, &|layout| layout.move_row(row, up));
        }
    });
    let weak = ui.as_weak();
    ui.on_toolbar_toggle(move |row| {
        if let (Some(ui), Ok(row)) = (weak.upgrade(), usize::try_from(row)) {
            change(&ui, &|layout| layout.toggle(row));
        }
    });
    let weak = ui.as_weak();
    ui.on_toolbar_reset(move || {
        if let Some(ui) = weak.upgrade() {
            change(&ui, &|layout| *layout = Layout::default());
        }
    });
}

/// Every button the toolbar can show: its name in settings.txt and its title.
pub(super) const BUTTONS: [(&str, &str); 18] = [
    ("grid", "Grid"),
    ("list", "List"),
    ("table", "Table"),
    ("preview", "Preview"),
    ("large", "Large"),
    ("space", "Space"),
    ("fit", "Fit"),
    ("actual-size", "100%"),
    ("zoom-out", "Zoom out"),
    ("zoom-in", "Zoom in"),
    ("full-screen", "Full screen"),
    ("slideshow", "Slideshow"),
    ("rotate-left", "Rotate left"),
    ("rotate-right", "Rotate right"),
    ("edit", "Edit"),
    ("copy-image", "Copy image"),
    ("print", "Print…"),
    ("properties", "Properties"),
];

/// The buttons a first run shows: the views, a space, the zoom and Slideshow.
const DEFAULT: usize = 12;

/// The buttons in the dialog's order, each with whether the toolbar shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Layout(pub Vec<(usize, bool)>);

impl Layout {
    /// The layout settings.txt names: the shown buttons in their order, then the others in the
    /// catalogue's order. Empty means the default, `none` no button; unknown and repeated names
    /// are skipped, and a line of unknown names alone gives the default.
    pub fn parse(text: &str) -> Self {
        let text = text.trim();
        let known = text
            .split_whitespace()
            .any(|name| BUTTONS.iter().any(|(button, _)| *button == name));
        if !known && text != "none" {
            return Self::default();
        }
        let mut order: Vec<(usize, bool)> = Vec::new();
        for name in text.split_whitespace() {
            if let Some(index) = BUTTONS.iter().position(|(known, _)| *known == name)
                && !order.iter().any(|(seen, _)| *seen == index)
            {
                order.push((index, true));
            }
        }
        for index in 0..BUTTONS.len() {
            if !order.iter().any(|(seen, _)| *seen == index) {
                order.push((index, false));
            }
        }
        Self(order)
    }

    /// The text settings.txt keeps: empty for the default, `none` for no button.
    pub fn text(&self) -> String {
        if *self == Self::default() {
            return String::new();
        }
        let names: Vec<&str> = self
            .0
            .iter()
            .filter(|(_, shown)| *shown)
            .map(|(index, _)| BUTTONS[*index].0)
            .collect();
        if names.is_empty() {
            "none".into()
        } else {
            names.join(" ")
        }
    }

    /// The numbers of the shown buttons, in order, as the window draws them.
    pub fn shown(&self) -> Vec<i32> {
        self.0
            .iter()
            .filter(|(_, shown)| *shown)
            .filter_map(|(index, _)| i32::try_from(*index).ok())
            .collect()
    }

    /// Moves the row at `row` one place up (`up`) or down; nothing at an end.
    pub fn move_row(&mut self, row: usize, up: bool) {
        let other = if up {
            row.checked_sub(1)
        } else {
            Some(row + 1)
        };
        if let Some(other) = other
            && row < self.0.len()
            && other < self.0.len()
        {
            self.0.swap(row, other);
        }
    }

    /// Shows or hides the button at `row`.
    pub fn toggle(&mut self, row: usize) {
        if let Some((_, shown)) = self.0.get_mut(row) {
            *shown = !*shown;
        }
    }
}

/// The button a first run lays out at `place`: the numbers of `BUTTONS`, with Large (4) before
/// Preview (3).
fn first_place(place: usize) -> usize {
    match place {
        3 => 4,
        4 => 3,
        other => other,
    }
}

impl Default for Layout {
    fn default() -> Self {
        Self(
            (0..BUTTONS.len())
                .map(first_place)
                .enumerate()
                .map(|(place, index)| (index, place < DEFAULT))
                .collect(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_layout_reads_back_what_it_writes_and_skips_strange_names() {
        assert_eq!(Layout::parse(""), Layout::default());
        assert_eq!(Layout::default().text(), "");
        assert_eq!(
            Layout::default().shown(),
            vec![0, 1, 2, 4, 3, 5, 6, 7, 8, 9, 10, 11]
        );
        let read = Layout::parse("slideshow grid unknown grid print");
        assert_eq!(read.shown(), vec![11, 0, 16]);
        assert_eq!(
            read.0.len(),
            BUTTONS.len(),
            "every button stays in the dialog"
        );
        assert_eq!(read.text(), "slideshow grid print");
        assert_eq!(Layout::parse(&read.text()), read);
        let mut none = Layout::default();
        for row in 0..BUTTONS.len() {
            if none.0[row].1 {
                none.toggle(row);
            }
        }
        assert_eq!(none.text(), "none");
        assert!(Layout::parse("none").shown().is_empty());
        assert_eq!(Layout::parse("foo bar"), Layout::default(), "nothing known");
    }

    #[test]
    fn the_window_draws_each_button_under_its_number() {
        let viewer = include_str!("../../../ui/viewer.slint");
        let panels = include_str!("../../../ui/common/panels.slint");
        for (index, (_, title)) in BUTTONS.iter().enumerate() {
            let line = viewer
                .lines()
                .find(|line| {
                    let line = line.trim_start();
                    line.starts_with(&format!("if id == {index}:"))
                        || line.starts_with(&format!("if id == {index} &&"))
                })
                .unwrap_or_else(|| panic!("no button {index}"));
            // A button's tip begins with its title.
            assert!(
                *title == "Space" || line.contains(&format!("\"{title}")),
                "{line}"
            );
        }
        let default: Vec<String> = Layout::default()
            .shown()
            .iter()
            .map(i32::to_string)
            .collect();
        assert!(panels.contains(&format!("buttons: [{}]", default.join(", "))));
    }

    #[test]
    fn rows_move_up_and_down_but_not_past_an_end() {
        let mut layout = Layout::default();
        layout.move_row(0, true);
        assert_eq!(layout, Layout::default(), "the first row stays first");
        layout.move_row(0, false);
        assert_eq!(&layout.shown()[..2], &[1, 0]);
        let last = BUTTONS.len() - 1;
        layout.move_row(last, false);
        assert_eq!(layout.0[last].0, last);
        layout.toggle(last);
        assert!(layout.shown().contains(&17));
        layout.toggle(99);
    }

    #[test]
    fn every_name_is_one_a_settings_line_takes() {
        for (name, title) in BUTTONS {
            assert!(
                name.chars().all(|c| c.is_ascii_lowercase() || c == '-'),
                "{name}"
            );
            assert!(!title.is_empty());
        }
    }
}
