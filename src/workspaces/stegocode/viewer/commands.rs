//! The editor's and the save dialogs' callbacks: they turn the window's numbers into requests for
//! the image worker. Crop geometry is computed here so that the window and the tests agree.
use super::{Library, Main, Request, session};
use crate::media::{
    clean::Keep,
    edit::{self, Adjust, Rect},
};
use crate::workspaces::stegocode::EditBox;
use slint::ComponentHandle;
use std::{cell::RefCell, rc::Rc, sync::atomic::Ordering};

/// Shows the edit's size, step count and undo state.
pub(super) fn show_status(ui: &Main, status: session::Status) {
    ui.set_edit_width(i32::try_from(status.width).unwrap_or(i32::MAX));
    ui.set_edit_height(i32::try_from(status.height).unwrap_or(i32::MAX));
    ui.set_edit_steps(i32::try_from(status.steps).unwrap_or(i32::MAX));
    ui.set_edit_can_undo(status.undo);
    ui.set_edit_can_redo(status.redo);
}

/// A new selection starts without edits; its size arrives with its preview.
pub(super) fn forget_edit(ui: &Main) {
    ui.set_edit_steps(0);
    ui.set_edit_can_undo(false);
    ui.set_edit_can_redo(false);
    ui.set_tone_brightness(0.0);
    ui.set_tone_contrast(0.0);
    ui.set_tone_saturation(0.0);
    ui.set_tone_gamma(100.0);
    ui.set_tone_sharpen(0.0);
}

fn send_change(ui: &Main, library: &Rc<RefCell<Library>>, change: session::Change) {
    let library = library.borrow();
    if library.selected.is_none() {
        return;
    }
    library.send(ui, Request::Edit(library.selection_id(), change));
}

pub(super) fn wire(ui: &Main, state: &Rc<RefCell<Library>>) {
    ui.set_app_version(env!("CARGO_PKG_VERSION").into());
    wire_steps(ui, state);
    wire_output(ui, state);
    wire_geometry(ui);
}

fn wire_steps(ui: &Main, state: &Rc<RefCell<Library>>) {
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_edit_step(move |kind, a, b, c, d| {
        if let Some(ui) = weak.upgrade() {
            send_change(&ui, &library, session::Change::Step(kind, [a, b, c, d]));
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_edit_tone(move |brightness, contrast, saturation, gamma, sharpen| {
        if let Some(ui) = weak.upgrade() {
            let serial = library
                .borrow()
                .counters
                .tone
                .fetch_add(1, Ordering::Relaxed)
                + 1;
            let tone = Adjust {
                brightness,
                contrast,
                saturation,
                gamma,
                sharpen,
            };
            send_change(&ui, &library, session::Change::Tone(serial, tone));
        }
    });
    ui.on_edit_apply_tone(on_change(ui, state, session::Change::ApplyTone));
    ui.on_edit_undo(on_change(ui, state, session::Change::Undo));
    ui.on_edit_redo(on_change(ui, state, session::Change::Redo));
    ui.on_edit_reset(on_change(ui, state, session::Change::Reset));
    ui.on_edit_discard(on_change(ui, state, session::Change::Discard));
}

/// A callback that sends one fixed change.
fn on_change(
    ui: &Main,
    state: &Rc<RefCell<Library>>,
    change: session::Change,
) -> impl FnMut() + 'static {
    let (weak, library) = (ui.as_weak(), state.clone());
    move || {
        if let Some(ui) = weak.upgrade() {
            send_change(&ui, &library, change);
        }
    }
}

fn wire_output(ui: &Main, state: &Rc<RefCell<Library>>) {
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_edit_save(move || {
        let Some(ui) = weak.upgrade() else { return };
        let purpose = ui.get_save_purpose();
        let request = session::SaveRequest {
            format: ui.get_export_format(),
            mode: ui.get_export_mode(),
            value: ui.get_export_value(),
            megabytes: ui.get_export_megabytes(),
            compression: ui.get_export_compression(),
            resize: ui.get_export_resize(),
            side: ui.get_export_side(),
            percent: ui.get_export_percent(),
            keep_profile: ui.get_export_keep_profile(),
            smaller: purpose == 1,
        };
        let library = library.borrow();
        if purpose == 2 {
            let paths = library
                .batch_items()
                .iter()
                .map(|i| library.items[*i].path().to_path_buf())
                .collect::<Vec<_>>();
            ui.set_browser_status("Choose the folder for the converted photos…".into());
            library.send(&ui, Request::Convert(library.scan_id(), paths, request));
        } else if library.selected.is_some() {
            ui.set_browser_status("Choose a name for the new file…".into());
            library.send(&ui, Request::Save(library.selection_id(), request));
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_clean_metadata(move || {
        let Some(ui) = weak.upgrade() else { return };
        let keep = Keep {
            profile: ui.get_keep_profile(),
            orientation: ui.get_keep_orientation(),
        };
        let library = library.borrow();
        if library.selected.is_some() {
            ui.set_browser_status("Choose a name for the cleaned copy…".into());
            library.send(&ui, Request::Clean(library.selection_id(), keep));
        }
    });
}

fn number(value: i32) -> u32 {
    u32::try_from(value).unwrap_or(0)
}

fn shown(rect: Rect) -> EditBox {
    let int = |value: u32| i32::try_from(value).unwrap_or(i32::MAX);
    EditBox {
        x: int(rect.x),
        y: int(rect.y),
        w: int(rect.w),
        h: int(rect.h),
    }
}

fn wire_geometry(ui: &Main) {
    ui.on_crop_drag(|ax, ay, bx, by, preset, portrait, width, height| {
        shown(edit::drag_box(
            (number(ax), number(ay)),
            (number(bx), number(by)),
            preset,
            portrait,
            number(width),
            number(height),
        ))
    });
    ui.on_crop_typed(|b, preset, portrait, width, height, height_leads| {
        let rect = Rect {
            x: number(b.x),
            y: number(b.y),
            w: number(b.w),
            h: number(b.h),
        };
        shown(edit::typed_box(
            rect,
            preset,
            portrait,
            number(width),
            number(height),
            height_leads,
        ))
    });
    ui.on_crop_initial(|preset, portrait, width, height| {
        shown(edit::initial_box(
            preset,
            portrait,
            number(width),
            number(height),
        ))
    });
    ui.on_key_letter(|text| latin(text.as_str()).into());
}

/// The Latin letter on the same key of a Russian layout, so Ctrl+S works there too.
pub(in crate::workspaces::stegocode) fn latin(text: &str) -> String {
    const PAIRS: [(char, char); 33] = [
        ('й', 'q'),
        ('ц', 'w'),
        ('у', 'e'),
        ('к', 'r'),
        ('е', 't'),
        ('н', 'y'),
        ('г', 'u'),
        ('ш', 'i'),
        ('щ', 'o'),
        ('з', 'p'),
        ('х', '['),
        ('ъ', ']'),
        ('ф', 'a'),
        ('ы', 's'),
        ('в', 'd'),
        ('а', 'f'),
        ('п', 'g'),
        ('р', 'h'),
        ('о', 'j'),
        ('л', 'k'),
        ('д', 'l'),
        ('ж', ';'),
        ('э', '\''),
        ('я', 'z'),
        ('ч', 'x'),
        ('с', 'c'),
        ('м', 'v'),
        ('и', 'b'),
        ('т', 'n'),
        ('ь', 'm'),
        ('б', ','),
        ('ю', '.'),
        ('ё', '`'),
    ];
    let lower = text.to_lowercase();
    let mut chars = lower.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) => PAIRS
            .iter()
            .find(|(cyrillic, _)| *cyrillic == c)
            .map_or(c, |(_, l)| *l)
            .to_string(),
        _ => lower,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shortcut_letters_match_on_latin_and_russian_layouts() {
        assert_eq!(latin("S"), "s");
        assert_eq!(latin("ы"), "s");
        assert_eq!(latin("Щ"), "o");
        assert_eq!(latin("я"), "z");
        assert_eq!(latin("1"), "1");
        assert_eq!(latin(""), "");
        assert_eq!(number(-5), 0);
    }
}
