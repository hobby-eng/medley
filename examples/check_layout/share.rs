//! Screens of handing photos to the desktop: the Send to list, and the File menu of a system
//! without backends, whose rows are hidden.
use super::{Main, Screen, System, viewing::click};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

/// The File menu's Send to row: below nine rows and two rules of a menu that opens under the
/// window's title (64) and menu bar (32), with 6 pixels of padding.
fn open_send_to(ui: &Main) {
    ui.set_open_menu(1);
    slint::platform::update_timers_and_animations();
    click(ui, 120.0, 96.0 + 6.0 + 9.0 * 28.0 + 2.0 * 9.0 + 14.0);
}

pub(super) const SCREENS: &[Screen] = &[
    Screen {
        name: "menu-send-to",
        setup: |ui| {
            let targets: Vec<SharedString> = [
                "Email",
                "Telegram",
                "Bluetooth device",
                "Pixel 8 (KDE Connect)",
                "Dropbox",
                "BACKUP (drive)",
            ]
            .into_iter()
            .map(SharedString::from)
            .collect();
            ui.global::<System>()
                .set_targets(ModelRc::new(VecModel::from(targets)));
            open_send_to(ui);
        },
    },
    Screen {
        name: "menu-file-without-backends",
        setup: |ui| {
            let system = ui.global::<System>();
            system.set_chooser(false);
            system.set_open_with(false);
            system.set_reveal(false);
            system.set_send(false);
            system.set_background(false);
            ui.set_open_menu(1);
        },
    },
    Screen {
        name: "menu-context-share",
        setup: |ui| {
            use slint::platform::{PointerEventButton, WindowEvent};
            let position = slint::LogicalPosition::new(330.0, 300.0);
            let button = PointerEventButton::Right;
            ui.window()
                .dispatch_event(WindowEvent::PointerPressed { position, button });
            ui.window()
                .dispatch_event(WindowEvent::PointerReleased { position, button });
        },
    },
];
