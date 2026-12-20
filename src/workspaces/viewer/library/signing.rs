//! Image → Signature…, Add signature and Sign page…: the signatures kept for this account, as
//! many as wanted, any of which can be chosen, changed, recoloured or deleted, and the pad to
//! draw one, its lines shown as a pen leaves them. Add signature lays the one chosen on the photo
//! as one stroke of Draw, chosen at once so that it can be moved and resized like any other;
//! Sign page… lays it on the page of the PDF open.
use super::commands::send_change;
use super::io::thumbnails;
use super::{InkRun, Library, Main, SignatureTile, session};
use crate::media::signature::{self, Ink, Run, Signature};
use slint::{Color, ComponentHandle, ModelRc, VecModel};
use std::{cell::RefCell, rc::Rc, sync::Arc};

/// The pad's size in the window: the dialog's width less its margins, and its height.
const PAD: (f64, f64) = (580.0, 220.0);

/// What the dialog is opened for.
const KEEP: i32 = 0;
const ADD: i32 = 1;
#[cfg(feature = "books")]
const SIGN: i32 = 2;

/// Why signatures cannot be read or kept now, if they cannot.
fn busy() -> Option<&'static str> {
    thumbnails::held()
        .then_some("Close StegoCode first: Medley reads and writes nothing meanwhile.")
}

/// The window's runs of a signature drawn as a pen leaves it.
fn runs_model(runs: Vec<Run>) -> ModelRc<InkRun> {
    let runs: Vec<InkRun> = runs
        .into_iter()
        .map(|run| InkRun {
            path: run.path.into(),
            #[expect(clippy::cast_possible_truncation, reason = "a width in the window")]
            width: run.width as f32,
        })
        .collect();
    ModelRc::new(VecModel::from(runs))
}

/// An ink's colour in the window.
fn colour(ink: Ink) -> Color {
    let [r, g, b] = ink.colour();
    Color::from_rgb_u8(r, g, b)
}

/// The signatures kept, as the list shows them.
fn show_list(ui: &Main, kept: &[Signature]) {
    let tiles: Vec<SignatureTile> = kept
        .iter()
        .map(|signature| SignatureTile {
            runs: runs_model(signature.runs_in(1000.0)),
            #[expect(clippy::cast_possible_truncation, reason = "a shape in the window")]
            aspect: signature.normalized().map_or(1.0, |(aspect, _)| aspect) as f32,
            ink: colour(signature.ink),
        })
        .collect();
    ui.set_signature_list(ModelRc::new(VecModel::from(tiles)));
}

/// Shows a signature on the pad as a pen leaves it, or an empty pad.
fn show_on_pad(ui: &Main, shown: Option<&Signature>) {
    let count = |n: usize| i32::try_from(n).unwrap_or(i32::MAX);
    let (points, lines) = shown.map_or((0, 0), Signature::counts);
    ui.set_signature_path(shown.map(|s| s.path(PAD)).unwrap_or_default().into());
    ui.set_signature_inked(runs_model(shown.map(|s| s.runs(PAD)).unwrap_or_default()));
    if let Some(shown) = shown {
        ui.set_signature_ink(shown.ink.index());
    }
    ui.set_signature_points(count(points));
    ui.set_signature_lines(count(lines));
}

/// Opens the dialog for `mode`, the first signature kept chosen, or the pad empty for a new one.
fn show(ui: &Main, mode: i32) {
    if let Some(why) = busy() {
        ui.set_browser_status(why.into());
        return;
    }
    let kept = signature::load_all();
    let inks: Vec<Color> = Ink::ALL.iter().map(|ink| colour(*ink)).collect();
    let names: Vec<slint::SharedString> = ["Black", "Blue", "Dark blue", "Red", "Green", "Violet"]
        .iter()
        .map(|name| (*name).into())
        .collect();
    ui.set_signature_inks(ModelRc::new(VecModel::from(inks)));
    ui.set_signature_ink_names(ModelRc::new(VecModel::from(names)));
    ui.set_signature_mode(mode);
    ui.set_signature_error("".into());
    show_list(ui, &kept);
    ui.set_signature_chosen(if kept.is_empty() { -1 } else { 0 });
    show_on_pad(ui, kept.first());
    ui.invoke_open_signature();
}

/// The pad's lines as a signature in the ink chosen; why not, when they cannot be one.
fn drawn(path: &str, ink: i32) -> Result<Signature, String> {
    if path.trim().is_empty() {
        return Err("Sign on the pad first.".into());
    }
    Signature::from_path(path, Ink::from_index(ink))
        .ok_or_else(|| "The signature is too long to keep: Clear and sign again.".into())
}

/// Keeps the pad's lines as the signature chosen, or as a new one at the end; gives its place.
fn keep(ui: &Main, path: &str, ink: i32) -> Result<usize, String> {
    if let Some(why) = busy() {
        return Err(why.into());
    }
    let signature = drawn(path, ink)?;
    let mut kept = signature::load_all();
    let place = match usize::try_from(ui.get_signature_chosen()) {
        Ok(at) if at < kept.len() => {
            kept[at] = signature;
            at
        }
        _ => {
            if kept.len() >= signature::MOST {
                return Err(format!(
                    "Medley keeps at most {} signatures: delete one first.",
                    signature::MOST
                ));
            }
            kept.push(signature);
            kept.len() - 1
        }
    };
    signature::save_all(&kept).map_err(|error| format!("The signature was not kept: {error}"))?;
    show_list(ui, &kept);
    ui.set_signature_chosen(i32::try_from(place).unwrap_or(-1));
    Ok(place)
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

/// Sign page…: the list opens to choose the signature, or the pad to draw one, and Sign with it
/// lays it on the page.
#[cfg(feature = "books")]
pub(super) fn choose_for_page(ui: &Main) {
    show(ui, SIGN);
}

pub(super) fn wire(ui: &Main, state: &Rc<RefCell<Library>>) {
    let weak = ui.as_weak();
    ui.on_show_signature(move |mode| {
        if let Some(ui) = weak.upgrade() {
            show(&ui, mode);
        }
    });
    let weak = ui.as_weak();
    ui.on_add_signature(move || {
        if let Some(ui) = weak.upgrade() {
            show(&ui, ADD);
        }
    });
    let weak = ui.as_weak();
    ui.on_signature_choose(move |place| {
        let Some(ui) = weak.upgrade() else { return };
        let kept = signature::load_all();
        let chosen = usize::try_from(place).ok().and_then(|at| kept.get(at));
        ui.set_signature_chosen(if chosen.is_some() { place } else { -1 });
        ui.set_signature_error("".into());
        show_on_pad(&ui, chosen);
    });
    let weak = ui.as_weak();
    ui.on_signature_lifted(move |path, ink| {
        let Some(ui) = weak.upgrade() else { return };
        let runs = Signature::from_path(&path, Ink::from_index(ink))
            .map(|drawn| drawn.runs_as_drawn())
            .unwrap_or_default();
        ui.set_signature_inked(runs_model(runs));
    });
    let weak = ui.as_weak();
    ui.on_signature_keep(move |path, ink| {
        let Some(ui) = weak.upgrade() else {
            return "".into();
        };
        match keep(&ui, &path, ink) {
            Ok(_) => {
                ui.set_browser_status("Signature kept.".into());
                "".into()
            }
            Err(error) => error.into(),
        }
    });
    let weak = ui.as_weak();
    ui.on_signature_delete(move |place| {
        let Some(ui) = weak.upgrade() else { return };
        if let Some(why) = busy() {
            ui.set_signature_error(why.into());
            return;
        }
        let mut kept = signature::load_all();
        let Some(at) = usize::try_from(place).ok().filter(|at| *at < kept.len()) else {
            return;
        };
        kept.remove(at);
        match signature::save_all(&kept) {
            Ok(()) => {
                show_list(&ui, &kept);
                let next = at.min(kept.len().saturating_sub(1));
                ui.set_signature_chosen(if kept.is_empty() {
                    -1
                } else {
                    i32::try_from(next).unwrap_or(-1)
                });
                show_on_pad(&ui, kept.get(next));
                ui.set_signature_error("".into());
                ui.set_browser_status("The signature is deleted.".into());
            }
            Err(error) => ui.set_signature_error(format!("The signature stays: {error}").into()),
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_signature_use(move |path, ink| {
        let Some(ui) = weak.upgrade() else {
            return "".into();
        };
        // What the pad shows is kept first, as the chosen signature or a new one.
        let place = match keep(&ui, &path, ink) {
            Ok(place) => place,
            Err(error) => return error.into(),
        };
        let Some(chosen) = signature::load_all().into_iter().nth(place) else {
            return "The signature could not be read back.".into();
        };
        match ui.get_signature_mode() {
            ADD => add(&ui, &library, chosen),
            #[cfg(feature = "books")]
            SIGN => library.borrow_mut().begin_signing(&ui, chosen),
            _ => {}
        }
        "".into()
    });
    let _ = KEEP;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pads_lines_become_a_signature_in_the_ink_chosen() {
        assert!(drawn("", 0).is_err(), "nothing drawn");
        let red = drawn("M 1 1 L 20 9", 3).unwrap();
        assert_eq!(red.ink, Ink::Red);
        assert!(drawn("M 1", 0).is_err());
        assert!(slint::Model::row_count(&runs_model(red.runs_in(1000.0))) > 0);
    }
}
