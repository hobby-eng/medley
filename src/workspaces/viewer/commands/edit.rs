//! Edit: undo and redo of the editor, tags, the image on the clipboard, the selection and Find.
use super::keys::{Key, ctrl, ctrl_shift, plain};
use super::{
    Command, Entry, Help, Menu, Place, Situation, Slot, System, in_viewer, viewer_photo, with_photo,
};
use slint::ComponentHandle;

const EDIT: Slot = Slot::Menu(Menu::Edit);
const PHOTO: Slot = Slot::Photo;
const TAGS: Slot = Slot::Sub(Command::Tags);

fn editing(s: &Situation) -> bool {
    !s.viewer()
}
fn some_photos(s: &Situation) -> bool {
    s.viewer() && s.state.photos > 0
}

pub(super) const ENTRIES: &[Entry] = &[
    Entry {
        places: &[Place::at(EDIT, 0, 0)],
        keys: &[ctrl(Key::Letter('z'))],
        enabled: |s| editing(s) && s.state.can_undo,
        run: |ui, _| ui.invoke_edit_undo(),
        help: Help::Text(
            "Edit, Undo and Redo take back the last step of the editor or do it again; Reset \
             edits drops every step of the photo. Edits change only what you save as a copy.",
        ),
        ..Entry::new(Command::Undo, "Undo")
    },
    Entry {
        places: &[Place::at(EDIT, 0, 1)],
        keys: &[ctrl(Key::Letter('y')), ctrl_shift(Key::Letter('z'))],
        enabled: |s| editing(s) && s.state.can_redo,
        run: |ui, _| ui.invoke_edit_redo(),
        help: Help::With(Command::Undo),
        ..Entry::new(Command::Redo, "Redo")
    },
    Entry {
        places: &[Place::at(EDIT, 0, 2)],
        enabled: |s| editing(s) && s.state.pending,
        run: |ui, _| ui.invoke_reset_edits(),
        help: Help::With(Command::Undo),
        ..Entry::new(Command::ResetEdits, "Reset edits")
    },
    Entry {
        places: &[Place::at(EDIT, 1, 0), Place::at(PHOTO, 1, 0)],
        keys: &[ctrl(Key::Letter('e'))],
        enabled: viewer_photo,
        run: |ui, _| ui.invoke_open_editor(ui.get_edit_tool()),
        help: Help::Text(
            "Edit, Edit photo… opens the editor: crop, turns and flips, resize, colours, filters, \
             red eye and metadata cleaning, each step undoable. The original never changes; Save \
             a copy writes the result.",
        ),
        ..Entry::new(Command::EditPhoto, "Edit photo…")
    },
    Entry {
        kind: super::Kind::Submenu,
        places: &[Place::at(PHOTO, 2, 1)],
        help: Help::With(Command::EditTags),
        ..Entry::new(Command::Tags, "Tags")
    },
    Entry {
        places: &[
            Place::at(EDIT, 1, 1),
            Place::at(TAGS, 0, 0).titled("Add tag…"),
        ],
        keys: &[ctrl(Key::Letter('t'))],
        enabled: with_photo,
        run: |ui, _| ui.invoke_show_tags(),
        help: Help::Text(
            "Edit, Edit tags… gives the photo words to find it by, or adds them to every selected \
             photo; Remove tags in a photo's menu takes them off. Search and Browse, Tags find \
             photos by them. Tags stay in Medley for the session.",
        ),
        ..Entry::new(Command::EditTags, "Edit tags…")
    },
    Entry {
        places: &[Place::at(TAGS, 0, 1)],
        enabled: with_photo,
        run: |ui, _| ui.invoke_remove_tags(),
        help: Help::With(Command::EditTags),
        ..Entry::new(Command::RemoveTags, "Remove tags")
    },
    Entry {
        places: &[Place::at(EDIT, 1, 2), Place::at(PHOTO, 2, 6)],
        keys: &[ctrl(Key::Letter('c'))],
        enabled: with_photo,
        run: |ui, _| ui.global::<System>().invoke_act(Command::CopyImage),
        help: Help::Text(
            "Edit or a photo's menu, Copy image (Ctrl+C) puts the photo itself on the \
             clipboard, with the edits made in the editor, so that other programs can paste it. \
             Copy file path (Ctrl+Shift+C) copies its path instead.",
        ),
        ..Entry::new(Command::CopyImage, "Copy image")
    },
    Entry {
        places: &[Place::at(EDIT, 2, 0)],
        keys: &[ctrl(Key::Letter('a'))],
        enabled: some_photos,
        run: |ui, _| ui.invoke_select_all(),
        help: Help::Text(
            "Edit, Select all, Select none and Invert selection mark photos for the commands that \
             act on several at once; Ctrl+click adds or takes out one photo, Shift+click a run.",
        ),
        ..Entry::new(Command::SelectAll, "Select all")
    },
    Entry {
        places: &[Place::at(EDIT, 2, 1)],
        keys: &[plain(Key::Escape)],
        enabled: |s| s.viewer() && s.state.marked > 0,
        run: |ui, _| ui.invoke_select_none(),
        help: Help::With(Command::SelectAll),
        ..Entry::new(Command::SelectNone, "Select none")
    },
    Entry {
        places: &[Place::at(EDIT, 2, 2)],
        keys: &[ctrl_shift(Key::Letter('i'))],
        enabled: some_photos,
        run: |ui, _| ui.invoke_invert_selection(),
        help: Help::With(Command::SelectAll),
        ..Entry::new(Command::InvertSelection, "Invert selection")
    },
    Entry {
        places: &[Place::at(EDIT, 3, 0)],
        keys: &[ctrl(Key::Letter('f'))],
        enabled: in_viewer,
        run: |ui, _| ui.invoke_find(),
        help: Help::Text(
            "Edit, Find moves the keyboard to the search field above the photos, showing it if it \
             was hidden; the search matches names and tags.",
        ),
        ..Entry::new(Command::Find, "Find")
    },
];
