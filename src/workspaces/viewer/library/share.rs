//! The window's part of handing photos to the desktop: which system features show, the targets of
//! Send to, and the commands that send, copy or set the background.
use super::{Command, Library, Main, Request, System};
use crate::platform::{self, Target};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use std::{cell::RefCell, rc::Rc};

impl Library {
    /// Keeps the targets Send to found and lists their names.
    pub(super) fn show_targets(&mut self, ui: &Main, targets: Vec<Target>) {
        let names: Vec<SharedString> = targets
            .iter()
            .map(|target| target.name.as_str().into())
            .collect();
        let system = ui.global::<System>();
        system.set_targets(ModelRc::new(VecModel::from(names)));
        system.set_looking(false);
        self.targets = targets;
        crate::workspaces::viewer::commands::targets_changed(ui);
    }
}

/// Tells the menus which features this system offers and connects their commands.
pub(super) fn wire(ui: &Main, state: &Rc<RefCell<Library>>) {
    let features = platform::features();
    let system = ui.global::<System>();
    system.set_chooser(features.chooser);
    system.set_open_with(features.open_with);
    system.set_reveal(features.reveal);
    system.set_trash(features.trash);
    system.set_send(features.send);
    system.set_background(features.background);
    system.set_hex(features.hex);
    system.set_web(features.web);
    system.set_print(features.print);
    let (weak, library) = (ui.as_weak(), state.clone());
    system.on_targets_wanted(move || {
        if let Some(ui) = weak.upgrade() {
            ui.global::<System>().set_looking(true);
            library.borrow().send(&ui, Request::FindTargets);
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    system.on_hand_to(move |index| {
        let Some(ui) = weak.upgrade() else { return };
        let library = library.borrow();
        let target = usize::try_from(index)
            .ok()
            .and_then(|index| library.targets.get(index))
            .cloned();
        if let Some(target) = target {
            ui.set_browser_status(format!("Handing the photos to {}…", target.name).into());
            library.send(&ui, Request::Send(target, library.targets()));
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    system.on_act(move |command| {
        let Some(ui) = weak.upgrade() else { return };
        let library = library.borrow();
        let request = match command {
            Command::CopyImage => Request::CopyImage(library.selection_id()),
            Command::Print => Request::Print(library.selection_id()),
            Command::SplitScans => Request::SplitScans(library.selection_id()),
            Command::EditMetadata => match library.selected.clone() {
                Some(photo) => Request::ReadMeta(library.selection_id(), photo),
                None => return,
            },
            Command::SendFolder => Request::SendToFolder(library.targets()),
            Command::SetBackground => match library.selected.clone() {
                Some(photo) => Request::Background(photo),
                None => return,
            },
            Command::ReportBug => {
                let message = match platform::desktop::open_web(&crate::support::new_issue()) {
                    Ok(()) => {
                        "The browser opens the project's new-issue page with the version and \
                               the system filled in; nothing is sent until you submit it there."
                            .to_owned()
                    }
                    Err(error) => error,
                };
                ui.set_browser_status(message.into());
                return;
            }
            Command::OpenHex => {
                match library.selected.as_ref() {
                    Some(path) => open_hex(&ui, path),
                    None => ui.set_browser_status("Select a photo first.".into()),
                }
                return;
            }
            _ => return,
        };
        library.send(&ui, request);
    });
}

/// Opens a read-only copy of the photo's file in the hex editor installed, or says that there
/// is none. The editor never gets the original, so a save there cannot change it.
fn open_hex(ui: &Main, path: &std::path::Path) {
    let message = match platform::desktop::hex_editor() {
        Some(app) => match crate::files::handoff::copy(path)
            .and_then(|copy| platform::desktop::launch(&app, &copy))
        {
            Ok(()) => format!(
                "Started {} with a read-only copy of {}; the photo itself is not changed.",
                app.name,
                crate::files::label(path)
            ),
            Err(error) => error,
        },
        None => "No hex editor was found. GHex, Okteta, Bless or wxHexEditor can show the file's \
                 bytes."
            .into(),
    };
    ui.set_browser_status(message.into());
}
