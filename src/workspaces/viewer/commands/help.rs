//! Help: the keyboard shortcuts and About.
use super::keys::{Key, plain};
use super::{Command, Entry, Help};

pub(super) const ENTRIES: &[Entry] = &[
    Entry {
        keys: &[plain(Key::F(1))],
        run: |ui, _| ui.invoke_show_shortcuts(),
        help: Help::Text("Help, Keyboard shortcuts (F1) lists the keys of Medley's commands."),
        ..Entry::new(Command::Shortcuts, "Keyboard shortcuts")
    },
    Entry {
        run: |ui, _| ui.invoke_show_about(),
        help: Help::Text(
            "Help, About Medley shows the version and the licence, with a button that copies the \
             project's address.",
        ),
        ..Entry::new(Command::About, "About Medley")
    },
];
