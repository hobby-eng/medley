//! Pictures made that are no files yet, in the real window: each waits its turn and until no other
//! dialog is open, none is lost by one, and Medley closes only once all are saved or discarded.
use super::super::{MadePicture, MadeRow, Main};
use super::{Headless, Outcome, wait};
use slint::{ComponentHandle, Image, Model, Rgba8Pixel, SharedPixelBuffer, VecModel};
use std::{cell::Cell, rc::Rc};

fn make(ui: &Main, title: &str, png: bool) {
    let picture = Image::from_rgba8(SharedPixelBuffer::<Rgba8Pixel>::new(4, 4));
    let waiting = ui.global::<MadePicture>().get_waiting();
    if let Some(waiting) = waiting.as_any().downcast_ref::<VecModel<MadeRow>>() {
        waiting.push(MadeRow {
            title: title.into(),
            shown: picture.clone(),
            whole: picture,
            png,
            ..MadeRow::default()
        });
    }
}

fn shows(ui: &Main) -> bool {
    ui.get_made_shows()
}

#[test]
fn a_picture_made_waits_for_the_other_dialogs_and_before_medley_closes() -> Outcome {
    match slint::platform::set_platform(Box::new(Headless)) {
        Ok(()) | Err(slint::platform::SetPlatformError::AlreadySet) => {}
        Err(error) => return Err(error.into()),
    }
    let (ui, _viewer) = super::wired(None, Some(slint::PhysicalSize::new(1280, 900)))?;
    let closed = Rc::new(Cell::new(false));
    let told = closed.clone();
    ui.on_quit_viewer(move || told.set(true));
    let dialog = ui.global::<MadePicture>();
    // A dialog that is open stays, whatever is typed there; the picture comes after it.
    ui.invoke_show_compress_pdf();
    make(&ui, "one", true);
    wait(&ui, "the dialog's frame", |ui| ui.get_dialog_open())?;
    super::render(&ui)?;
    slint::platform::update_timers_and_animations();
    assert!(!shows(&ui) && ui.get_dialog_open());
    ui.invoke_close_tools();
    wait(&ui, "the picture", shows)?;
    // Another dialog takes its place, and it comes back after that.
    ui.invoke_show_compress_pdf();
    wait(&ui, "the other dialog", |ui| !shows(ui))?;
    ui.invoke_close_tools();
    wait(&ui, "the picture again", shows)?;
    make(&ui, "two", false);
    assert_eq!(dialog.get_waiting().row_count(), 2);
    ui.invoke_request_exit();
    assert!(dialog.get_leaving() && !closed.get());
    dialog.invoke_discard();
    slint::platform::update_timers_and_animations();
    assert!(shows(&ui) && !closed.get());
    assert_eq!(dialog.get_format(), 0, "as the second was made");
    let left = dialog.get_waiting().row_data(0);
    assert_eq!(left.map(|row| row.title), Some("two".into()));
    dialog.invoke_discard();
    slint::platform::update_timers_and_animations();
    assert!(!shows(&ui) && closed.get());
    assert!(!dialog.get_leaving());
    Ok(())
}

/// A dialog that is not in the list would be closed by a picture made, with what was typed there.
#[test]
fn the_window_knows_every_dialog_a_picture_made_waits_for() {
    let window = include_str!("../../../../ui/app.slint");
    let listed = window
        .split_once("property <bool> dialog-open:")
        .and_then(|(_, rest)| rest.split_once(';'))
        .map_or("", |(listed, _)| listed);
    let dialogs: Vec<&str> = window
        .lines()
        .filter_map(|line| line.split_once(" := PopupWindow"))
        .map(|(name, _)| name.trim())
        .filter(|name| *name != "made-popup")
        .collect();
    assert!(dialogs.len() > 30, "the dialogs were read: {dialogs:?}");
    for name in dialogs {
        assert!(
            listed
                .split_whitespace()
                .any(|one| one == format!("{name}.is-open")),
            "{name} is not in dialog-open"
        );
    }
}
