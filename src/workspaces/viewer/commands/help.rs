//! Help: the manual, the keyboard shortcuts, Support and About.
use super::keys::{Key, ctrl, plain};
use super::{Command, Entry, Help, Needs, System};
use slint::ComponentHandle;

pub(super) const ENTRIES: &[Entry] = &[
    Entry {
        keys: &[plain(Key::F(1))],
        run: |ui, _| ui.invoke_show_manual(),
        help: Help::Text(
            "Help, Manual (F1) shows every command with where it is, its keys and what it does, \
             menu by menu.",
        ),
        ..Entry::new(Command::Manual, "Manual")
    },
    Entry {
        keys: &[ctrl(Key::F(1))],
        run: |ui, _| ui.invoke_show_shortcuts(),
        help: Help::Text("Help, Keyboard shortcuts (Ctrl+F1) lists the keys of Medley's commands."),
        ..Entry::new(Command::Shortcuts, "Keyboard shortcuts")
    },
    Entry {
        run: |ui, _| ui.invoke_show_support(),
        help: Help::Text(
            "Help, Support… tells how to report a problem: it shows the project's issue page and \
             the facts a report needs (Medley's version, the system's name and the desktop), \
             each with a button that copies it. Medley sends nothing.",
        ),
        ..Entry::new(Command::Support, "Support…")
    },
    Entry {
        needs: Needs {
            web: true,
            ..Needs::NOTHING
        },
        run: |ui, _| ui.global::<System>().invoke_act(Command::ReportBug),
        help: Help::Text(
            "Help, Report a bug… opens the project's new-issue page in the browser, only on this \
             click, with a short outline and the facts of Support… filled in: Medley's version, \
             the system's name and the desktop, no path or name of yours. Nothing is sent until \
             you submit the issue there.",
        ),
        ..Entry::new(Command::ReportBug, "Report a bug…")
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
