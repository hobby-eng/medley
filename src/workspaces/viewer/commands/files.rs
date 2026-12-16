//! File: opening, saving, renaming and handing photos to the desktop, with their rows in a
//! photo's menu.
use super::keys::{Key, alt, ctrl, ctrl_shift, plain};
use super::{
    Command, Entry, Fill, Help, Kind, Menu, Needs, Place, Slot, System, in_viewer, viewer_photo,
    with_photo,
};
use slint::ComponentHandle;

const FILE: Slot = Slot::Menu(Menu::File);
const PHOTO: Slot = Slot::Photo;

// The purposes of `Main.show-save`: 0 a copy, 1 a smaller copy, 2 converting the list, 3
// converting one photo.
pub(super) const ENTRIES: &[Entry] = &[
    Entry {
        places: &[Place::at(FILE, 0, 0)],
        keys: &[ctrl(Key::Letter('o'))],
        needs: Needs::CHOOSER,
        enabled: in_viewer,
        run: |ui, _| ui.invoke_open_folder(),
        help: Help::Text(
            "File, Open folder… shows the photos of a folder; the folder tree on the left opens \
             any folder too. Medley reads JPEG, PNG, WebP, TIFF, GIF and BMP.",
        ),
        ..Entry::new(Command::OpenFolder, "Open folder…")
    },
    Entry {
        places: &[Place::at(FILE, 0, 1)],
        keys: &[ctrl_shift(Key::Letter('o'))],
        needs: Needs::CHOOSER,
        enabled: in_viewer,
        run: |ui, _| ui.invoke_open_photo(),
        help: Help::Text(
            "File, Open photo… shows one photo in a window of its own, which closes without \
             changing the folder or collection the main window shows.",
        ),
        ..Entry::new(Command::OpenPhoto, "Open photo…")
    },
    Entry {
        places: &[Place::at(FILE, 0, 2)],
        keys: &[ctrl_shift(Key::Letter('a'))],
        needs: Needs::CHOOSER,
        enabled: in_viewer,
        run: |ui, _| ui.invoke_browser_add(),
        help: Help::Text("File, Add photos… adds chosen photos to the list that shows."),
        ..Entry::new(Command::AddPhotos, "Add photos…")
    },
    Entry {
        places: &[Place::at(FILE, 1, 0), Place::at(PHOTO, 3, 0)],
        keys: &[ctrl(Key::Letter('s'))],
        needs: Needs::CHOOSER,
        enabled: with_photo,
        run: |ui, _| ui.invoke_show_save(0),
        help: Help::Text(
            "File, Save a copy… writes the photo with its edits as a new file in JPEG, PNG, WebP, \
             TIFF, GIF or BMP, with the format's quality, a pixel size and the colour profile \
             kept or not. The original is never changed, and no file is replaced.",
        ),
        ..Entry::new(Command::SaveCopy, "Save a copy…")
    },
    Entry {
        places: &[Place::at(FILE, 1, 1), Place::at(PHOTO, 3, 1)],
        keys: &[ctrl_shift(Key::Letter('s'))],
        needs: Needs::CHOOSER,
        enabled: with_photo,
        run: |ui, _| ui.invoke_show_save(1),
        help: Help::Text(
            "File, Save a smaller copy… saves a copy under a size in KB or MB or a percentage \
             smaller: JPEG finds the best quality under the limit; the lossless formats compress \
             harder, then shrink the pixel size until the file fits.",
        ),
        ..Entry::new(Command::SaveSmaller, "Save a smaller copy…")
    },
    Entry {
        places: &[Place::at(PHOTO, 3, 2)],
        needs: Needs::CHOOSER,
        enabled: with_photo,
        run: |ui, s| ui.invoke_show_save(if s.state.marked > 0 { 2 } else { 3 }),
        help: Help::Text(
            "A photo's menu, Convert… saves it, or the selected photos, in another format beside \
             the originals.",
        ),
        ..Entry::new(Command::ConvertOne, "Convert…")
    },
    Entry {
        places: &[Place::at(FILE, 2, 0), Place::at(PHOTO, 2, 0)],
        keys: &[plain(Key::F(2))],
        enabled: viewer_photo,
        run: |ui, s| {
            // One photo keeps the plain Rename dialog, also while it is the only one marked.
            if s.state.marked > 1 {
                ui.invoke_show_rename_all();
            } else {
                ui.invoke_show_rename();
            }
        },
        help: Help::Text(
            "File, Rename… gives the photo a new name; with several photos selected it renames \
             them by a pattern. A name another file has is refused, never replaced.",
        ),
        ..Entry::new(Command::Rename, "Rename…")
    },
    Entry {
        places: &[Place::at(FILE, 2, 1), Place::at(PHOTO, 2, 7)],
        keys: &[ctrl_shift(Key::Letter('c'))],
        enabled: with_photo,
        run: |ui, _| ui.invoke_copy_path(),
        help: Help::Text("File, Copy file path puts the photo's full path on the clipboard."),
        ..Entry::new(Command::CopyPath, "Copy file path")
    },
    Entry {
        kind: Kind::Filled(Fill::OpenWith),
        places: &[Place::at(FILE, 2, 2), Place::at(PHOTO, 0, 2)],
        needs: Needs {
            open_with: true,
            ..Needs::NOTHING
        },
        enabled: with_photo,
        help: Help::Text(
            "File or a photo's menu, Open with lists the programs this computer offers for the \
             photo's type, its default program first, and opens the photo in the one you \
             choose.",
        ),
        ..Entry::new(Command::OpenWith, "Open with")
    },
    Entry {
        places: &[Place::at(FILE, 2, 3), Place::at(PHOTO, 0, 3)],
        needs: Needs {
            reveal: true,
            ..Needs::NOTHING
        },
        enabled: with_photo,
        run: |ui, _| ui.invoke_show_in_folder(),
        help: Help::Text(
            "File, Open containing folder shows the photo's folder in the file manager, with the \
             photo selected where the file manager can.",
        ),
        ..Entry::new(Command::ShowInFolder, "Open containing folder")
    },
    Entry {
        kind: Kind::Filled(Fill::SendTo),
        places: &[Place::at(FILE, 2, 4), Place::at(PHOTO, 0, 4)],
        needs: Needs {
            send: true,
            ..Needs::NOTHING
        },
        enabled: with_photo,
        help: Help::Text(
            "File or a photo's menu, Send to hands the selected photos, else the current one, to \
             a program or place found on this computer: e-mail, Telegram, a Bluetooth device, a \
             phone through KDE Connect or GSConnect, a Dropbox or Google Drive folder, or a \
             removable drive. Another folder… copies them anywhere. Medley itself sends nothing \
             over the network and replaces no file.",
        ),
        ..Entry::new(Command::SendTo, "Send to")
    },
    Entry {
        needs: Needs {
            send: true,
            chooser: true,
            ..Needs::NOTHING
        },
        enabled: with_photo,
        run: |ui, _| ui.global::<System>().invoke_act(Command::SendFolder),
        help: Help::With(Command::SendTo),
        ..Entry::new(Command::SendFolder, "Another folder…")
    },
    Entry {
        places: &[Place::at(FILE, 2, 6), Place::at(PHOTO, 4, 0)],
        keys: &[alt(Key::Enter)],
        enabled: |s| s.viewer() && s.photo() && !s.state.full,
        run: |ui, _| ui.invoke_show_properties(),
        help: Help::Text(
            "File or a photo's menu, Properties (Alt+Enter) shows every fact of the photo in \
             one window: name, folder, size, dates, permissions and owner; the pixel size, \
             format, coding and colour profile; the camera and exposure; the place; the author, \
             copyright, software and comments; and the file structure. A click on a value \
             copies it.",
        ),
        ..Entry::new(Command::Properties, "Properties…")
    },
    Entry {
        places: &[Place::at(FILE, 3, 0)],
        keys: &[ctrl(Key::Letter('q'))],
        run: |ui, _| ui.invoke_request_exit(),
        help: Help::Text("File, Exit closes Medley; unsaved edits ask first."),
        ..Entry::new(Command::Exit, "Exit")
    },
];
