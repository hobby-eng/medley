//! Image → Signature… and Add signature: a signature drawn once on the pad, kept for this
//! account alone, and laid on the photo as one stroke of Draw, chosen at once so that it can be
//! moved and resized like any other.
use super::commands::send_change;
use super::io::thumbnails;
use super::{Library, Main, session};
use crate::media::signature::{self, Ink, Signature};
use slint::ComponentHandle;
use std::{cell::RefCell, rc::Rc, sync::Arc};

/// The pad's size in the window: the dialog's width less its margins, and its height.
const PAD: (f64, f64) = (520.0, 220.0);

/// Why the signature cannot be read or kept now, if it cannot.
fn busy() -> Option<&'static str> {
    thumbnails::held()
        .then_some("Close StegoCode first: Medley reads and writes nothing meanwhile.")
}

/// Shows the pad with the kept signature, if any; `then_add` lays it on the photo once kept.
fn show_pad(ui: &Main, then_add: bool) {
    if let Some(why) = busy() {
        ui.set_browser_status(why.into());
        return;
    }
    let kept = signature::load();
    ui.set_signature_kept(kept.is_some());
    ui.set_signature_then_add(then_add);
    ui.set_signature_error("".into());
    show_on_pad(ui, kept.as_ref());
    ui.invoke_open_signature();
}

/// Shows a signature on the pad, or an empty pad.
fn show_on_pad(ui: &Main, shown: Option<&Signature>) {
    let count = |n: usize| i32::try_from(n).unwrap_or(i32::MAX);
    let (points, lines) = shown.map_or((0, 0), Signature::counts);
    ui.set_signature_path(shown.map(|s| s.path(PAD)).unwrap_or_default().into());
    ui.set_signature_ink(shown.map_or(0, |s| s.ink.index()));
    ui.set_signature_points(count(points));
    ui.set_signature_lines(count(lines));
}

/// The kept signature; with none, the pad opens to draw one, and while StegoCode is open,
/// nothing is read.
#[cfg(feature = "books")]
pub(super) fn kept_or_pad(ui: &Main) -> Option<Signature> {
    if let Some(why) = busy() {
        ui.set_browser_status(why.into());
        return None;
    }
    let kept = signature::load();
    if kept.is_none() {
        show_pad(ui, false);
        ui.set_browser_status("Sign once on the pad and keep it; then sign the page.".into());
    }
    kept
}

/// Lays the signature on the photo in the editor's Draw tool, chosen to be moved.
fn add(ui: &Main, library: &Rc<RefCell<Library>>, kept: Signature) {
    ui.invoke_open_editor(crate::workspaces::viewer::commands::TOOL_DRAW);
    let mut draw = ui.get_draw_settings();
    draw.mode = 1;
    ui.set_draw_settings(draw);
    send_change(ui, library, session::Change::Sign(Arc::new(kept)));
    // The session made the live colour settings steps before the signature and let go of a
    // live turn or effect of another tool, as the window now shows.
    ui.invoke_reset_live();
}

pub(super) fn wire(ui: &Main, state: &Rc<RefCell<Library>>) {
    let weak = ui.as_weak();
    ui.on_show_signature(move |then_add| {
        if let Some(ui) = weak.upgrade() {
            show_pad(&ui, then_add);
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_add_signature(move || {
        let Some(ui) = weak.upgrade() else {
            return;
        };
        if let Some(why) = busy() {
            ui.set_browser_status(why.into());
            return;
        }
        match signature::load() {
            Some(kept) => add(&ui, &library, kept),
            None => show_pad(&ui, true),
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_signature_keep(move |path, ink| {
        let Some(ui) = weak.upgrade() else {
            return "".into();
        };
        if let Some(why) = busy() {
            return why.into();
        }
        if path.trim().is_empty() {
            return "Sign on the pad first.".into();
        }
        let Some(drawn) = Signature::from_path(&path, Ink::from_index(ink)) else {
            return "The signature is too long to keep: Clear and sign again.".into();
        };
        if let Err(error) = signature::save(&drawn) {
            return format!("The signature was not kept: {error}").into();
        }
        ui.set_signature_kept(true);
        if ui.get_signature_then_add() {
            add(&ui, &library, drawn);
        } else {
            ui.set_browser_status("Signature kept: Add signature lays it on a photo.".into());
        }
        "".into()
    });
    let weak = ui.as_weak();
    ui.on_signature_forget(move || {
        let Some(ui) = weak.upgrade() else {
            return;
        };
        match busy().map_or_else(signature::forget, |why| Err(why.into())) {
            Ok(()) => {
                ui.set_signature_kept(false);
                show_on_pad(&ui, None);
                ui.set_signature_error("".into());
                ui.set_browser_status("The kept signature is gone.".into());
            }
            Err(error) => ui.set_signature_error(error.into()),
        }
    });
}
