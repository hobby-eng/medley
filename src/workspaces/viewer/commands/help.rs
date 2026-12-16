//! Help: the keyboard shortcuts and About.
use super::keys::{Key, plain};
use super::{Command, Entry, Help, Menu, Place, Slot};

const HELP: Slot = Slot::Menu(Menu::Help);

pub(super) const ENTRIES: &[Entry] = &[
    Entry {
        places: &[Place::at(HELP, 0, 0)],
        keys: &[plain(Key::F(1))],
        run: |ui, _| ui.invoke_show_shortcuts(),
        help: Help::Text("Help, Keyboard shortcuts (F1) lists the keys of Medley's commands."),
        ..Entry::new(Command::Shortcuts, "Keyboard shortcuts")
    },
    Entry {
        places: &[Place::at(HELP, 0, 1)],
        run: |ui, _| ui.invoke_show_about(),
        help: Help::Text(
            "Help, About Medley shows the version and the licence, with a button that copies the \
             project's address.",
        ),
        ..Entry::new(Command::About, "About Medley")
    },
];
