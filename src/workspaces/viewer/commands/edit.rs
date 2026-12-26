//! Edit: undo and redo of the editor, tags, the image on the clipboard, the selection and Find.
use super::keys::{Key, ctrl, ctrl_shift, plain};
use super::{Command, Entry, Help, Situation, System, in_viewer, viewer_photo, with_photo};
use slint::ComponentHandle;

fn editing(s: &Situation) -> bool {
    s.state.workspace == 1
}
fn some_photos(s: &Situation) -> bool {
    s.viewer() && s.state.photos > 0
}

pub(super) const ENTRIES: &[Entry] = &[
    Entry {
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
        keys: &[ctrl(Key::Letter('y')), ctrl_shift(Key::Letter('z'))],
        enabled: |s| editing(s) && s.state.can_redo,
        run: |ui, _| ui.invoke_edit_redo(),
        help: Help::With(Command::Undo),
        ..Entry::new(Command::Redo, "Redo")
    },
    Entry {
        enabled: |s| editing(s) && s.state.pending,
        run: |ui, _| ui.invoke_reset_edits(),
        help: Help::With(Command::Undo),
        ..Entry::new(Command::ResetEdits, "Reset edits")
    },
    Entry {
        keys: &[ctrl(Key::Letter('e'))],
        enabled: viewer_photo,
        run: |ui, _| ui.invoke_open_editor(ui.get_edit_tool()),
        help: Help::Text(
            "Image, Edit photo… opens the editor: crop, turns and flips, resize, colours, filters, \
             effects, red eye and metadata cleaning, each step undoable. It shows the photo before \
             editing beside the result, or one above the other where that shows both larger, or \
             as Side or Stacked chooses; the line between them drags either way to give one more \
             room. Before and after switches to the result alone, where Show original compares, and \
             holding \\ shows the photo before editing over the result until it is let go, the \
             tool in use left as it is. Ctrl and the mouse wheel zoom at the pointer, and the \
             buttons at the lower right zoom out, back to the whole photo and in; a large photo \
             zooms as far as the reduced copy the editor works on shows sharply, a smaller one \
             up to 16 times. Zoomed, the wheel, the middle button or a drag where no tool draws \
             moves the photo, and the photo before editing follows; a double click where no tool \
             draws fits it again. The original changes only on Save, which moves it to the trash \
             first; Save a copy writes the result at full size.",
        ),
        ..Entry::new(Command::EditPhoto, "Edit photo…")
    },
    Entry {
        kind: super::Kind::Submenu,
        help: Help::With(Command::EditTags),
        ..Entry::new(Command::Tags, "Tags")
    },
    Entry {
        keys: &[ctrl(Key::Letter('t'))],
        enabled: with_photo,
        run: |ui, _| ui.invoke_show_tags(),
        help: Help::Text(
            "Edit, Edit tags… gives the photo words to find it by and a caption, or adds the words \
             to every selected photo; Remove tags in a photo's menu takes them off. Search and \
             Library, Go to, Tags find photos by them. They are kept beside each photo in a sidecar file, \
             photo.jpg.xmp, which digiKam and darktable read as well, and read back when the \
             folder opens; the photo itself never changes. Tags added to many photos join the \
             ones each has. A sidecar another program wrote or added to is read but left as it \
             is. Renaming, moving or trashing a photo in Medley takes its sidecar along; Save a \
             copy puts the tags and caption into the copy's XMP when Tags is ticked.",
        ),
        ..Entry::new(Command::EditTags, "Edit tags…")
    },
    Entry {
        enabled: with_photo,
        run: |ui, _| ui.invoke_remove_tags(),
        help: Help::With(Command::EditTags),
        ..Entry::new(Command::RemoveTags, "Remove tags")
    },
    Entry {
        keys: &[ctrl(Key::Letter('c'))],
        enabled: super::copied,
        run: |ui, _| ui.global::<System>().invoke_act(Command::CopyImage),
        help: Help::Text(
            "Edit or a photo's menu, Copy image (Ctrl+C) puts the photo itself on the \
             clipboard, with the edits made in the editor, so that other programs can paste it; \
             Copy file puts the file there instead, to paste it in a folder. For a video, a \
             track, a book or several files chosen, Ctrl+C copies the files, and the row reads \
             Copy video, Copy track, Copy book or Copy files. Copy file path (Ctrl+Shift+C) \
             copies the path as text.",
        ),
        ..Entry::new(Command::CopyImage, "Copy image")
    },
    Entry {
        enabled: super::copied,
        run: |ui, _| ui.global::<System>().invoke_act(Command::CopyFile),
        help: Help::With(Command::CopyImage),
        ..Entry::new(Command::CopyFile, "Copy file")
    },
    Entry {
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
        keys: &[plain(Key::Escape)],
        enabled: |s| s.viewer() && s.state.marked > 0,
        run: |ui, _| ui.invoke_select_none(),
        help: Help::With(Command::SelectAll),
        ..Entry::new(Command::SelectNone, "Select none")
    },
    Entry {
        keys: &[ctrl_shift(Key::Letter('i'))],
        enabled: some_photos,
        run: |ui, _| ui.invoke_invert_selection(),
        help: Help::With(Command::SelectAll),
        ..Entry::new(Command::InvertSelection, "Invert selection")
    },
    Entry {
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
