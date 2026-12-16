//! Tools: StegoCode, metadata and file structure, the commands for many photos, duplicates and
//! Settings.
use super::image::TOOL_CLEAN;
use super::keys::{Key, ctrl};
use super::{Command, Entry, Help, Menu, Needs, Place, Situation, Slot, with_photo};

const TOOLS: Slot = Slot::Menu(Menu::Tools);
const PHOTO: Slot = Slot::Photo;

fn some_photos(s: &Situation) -> bool {
    s.viewer() && s.state.photos > 0
}

pub(super) const ENTRIES: &[Entry] = &[
    Entry {
        places: &[Place::at(TOOLS, 0, 0)],
        run: |ui, _| ui.invoke_open_stegocode(),
        help: Help::Text(
            "Tools, StegoCode… opens the StegoCode workspace, which hides text or files in JPEG \
             photos and recovers them. Its key sequence is Ctrl+F5 unless Settings records \
             another one. Closing it returns to the photos as they were.",
        ),
        ..Entry::new(Command::Stegocode, "StegoCode…")
    },
    Entry {
        places: &[Place::at(TOOLS, 1, 0), Place::at(PHOTO, 3, 3)],
        needs: Needs::CHOOSER,
        enabled: with_photo,
        run: |ui, _| ui.invoke_open_editor(TOOL_CLEAN),
        help: Help::Text(
            "Tools, Clean metadata… lists what the photo carries besides its pixels (camera data, \
             place, previews, comments) and saves a copy without it. JPEG and PNG keep their image \
             data byte for byte, so the quality stays the same; the colour profile and the \
             orientation stay if you choose.",
        ),
        ..Entry::new(Command::Clean, "Clean metadata…")
    },
    Entry {
        places: &[Place::at(TOOLS, 1, 1)],
        enabled: with_photo,
        run: |ui, _| ui.invoke_show_structure(),
        help: Help::Text(
            "Tools, File structure… lists the parts of the photo's file in order, such as the \
             JPEG segments, with their offsets and sizes; the text copies with one click.",
        ),
        ..Entry::new(Command::FileStructure, "File structure…")
    },
    Entry {
        places: &[Place::at(TOOLS, 2, 0)],
        needs: Needs::CHOOSER,
        enabled: some_photos,
        run: |ui, _| ui.invoke_show_save(2),
        help: Help::Text(
            "Tools, Convert photos… saves the selected photos, else every listed one, in another \
             format into a folder you choose, with the same choices as Save a copy.",
        ),
        ..Entry::new(Command::ConvertAll, "Convert photos…")
    },
    Entry {
        places: &[Place::at(TOOLS, 2, 1)],
        enabled: some_photos,
        run: |ui, _| ui.invoke_show_rename_all(),
        help: Help::Text(
            "Tools, Rename photos… renames the selected photos, else every listed one, by a \
             pattern with {name}, {n}, {date} and {folder}, after a preview of every new name; no \
             file is ever replaced.",
        ),
        ..Entry::new(Command::RenameAll, "Rename photos…")
    },
    Entry {
        places: &[Place::at(TOOLS, 2, 2)],
        enabled: |s| s.viewer() && s.state.photos > 1,
        run: |ui, _| ui.invoke_find_duplicates(),
        help: Help::Text(
            "Tools, Find exact duplicates shows the listed photos whose files are identical, in \
             sets. Move extra copies to trash… then keeps the copy with the shortest name of each \
             set and moves the others to the system trash, after a confirmation.",
        ),
        ..Entry::new(Command::Duplicates, "Find exact duplicates")
    },
    Entry {
        places: &[Place::at(TOOLS, 2, 3)],
        needs: Needs {
            trash: true,
            ..Needs::NOTHING
        },
        enabled: |s| s.viewer() && s.state.extra_copies > 0,
        run: |ui, _| ui.invoke_show_trash(),
        help: Help::With(Command::Duplicates),
        ..Entry::new(Command::TrashCopies, "Move extra copies to trash…")
    },
    Entry {
        places: &[Place::at(TOOLS, 3, 0)],
        keys: &[ctrl(Key::Symbol(','))],
        run: |ui, _| ui.invoke_show_settings(),
        help: Help::Text(
            "Tools, Settings… sets the theme, the detail level, the seconds of the slideshow, the \
             shared thumbnail cache and the key sequence that opens StegoCode.",
        ),
        ..Entry::new(Command::Settings, "Settings…")
    },
];
