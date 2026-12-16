//! The user manual, `docs/FEATURES.md`, written from the registry: each built command with its
//! places in the menus, its keys, the systems it needs and its text, menu by menu. A test fails
//! when the file differs from what the registry gives; `MEDLEY_WRITE_FEATURES=1 cargo test
//! features_file` writes it anew.
use super::{Command, Entry, Help, KEY_SECTIONS, Needs, Slot, entries, entry, home, layout};

/// The manual as the window shows it: each line with its level, 2 for a part, 3 for a command,
/// 1 for the line of places and keys under it, 0 for the text; the table of contents and the
/// note on how the file is written are left out.
pub(super) fn rows() -> Vec<(i32, String)> {
    let text = features();
    let mut rows = Vec::new();
    for line in text.lines() {
        let line = line.trim_end();
        if line.is_empty() || line.starts_with("- [") || line.starts_with("<!--") {
            continue;
        }
        if let Some(part) = line.strip_prefix("## ") {
            rows.push((2, part.to_owned()));
        } else if let Some(command) = line.strip_prefix("### ") {
            rows.push((3, command.to_owned()));
        } else if line.starts_with("# ") {
            continue;
        } else if rows.last().is_some_and(|(level, _)| *level == 3) {
            rows.push((1, line.replace('`', "")));
        } else {
            rows.push((0, line.to_owned()));
        }
    }
    rows
}

/// The whole file.
pub(super) fn features() -> String {
    let mut text = String::from(
        "# Features\n\n<!-- Written from the command registry (src/workspaces/viewer/commands); \
         `MEDLEY_WRITE_FEATURES=1 cargo test features_file` writes it anew. Edit the registry, \
         not this file. -->\n\nEvery command of Medley's viewer and editor: where it is, its \
         keys, the systems it needs, and what it does.\n\n",
    );
    let mut sections: Vec<(Slot, &str, Vec<&Entry>)> = KEY_SECTIONS
        .iter()
        .map(|&(slot, name)| (slot, name, in_order(slot)))
        .filter(|(_, _, list)| !list.is_empty())
        .collect();
    // Commands with a text of their own that no part above holds, such as New album….
    let rest: Vec<&Entry> = entries()
        .filter(|e| e.ready() && matches!(e.help, Help::Text(_)))
        .filter(|e| {
            !sections
                .iter()
                .any(|(_, _, list)| list.iter().any(|known| known.command == e.command))
        })
        .collect();
    if !rest.is_empty() {
        sections.push((Slot::Title, "Other commands", rest));
    }
    for (_, name, _) in &sections {
        text.push_str(&format!("- [{name}](#{})\n", anchor(name)));
    }
    for (_, name, list) in &sections {
        text.push_str(&format!("\n## {name}\n"));
        for e in list {
            text.push_str(&section(e));
        }
    }
    text
}

/// The built commands with a text of their own whose part is `slot`, in the order the rows show
/// there, each submenu's rows after its own.
fn in_order(slot: Slot) -> Vec<&'static Entry> {
    let mut seen = Vec::new();
    walk(slot, &mut seen);
    seen.retain(|e| e.ready() && matches!(e.help, Help::Text(_)) && home(e) == Some(slot));
    seen
}

fn walk(slot: Slot, seen: &mut Vec<&'static Entry>) {
    let rows = layout::LAYOUT
        .iter()
        .filter(|list| list.slot == slot)
        .flat_map(|list| list.groups.iter())
        .flat_map(|rows| rows.iter());
    for row in rows {
        let Some(e) = entry(row.command) else {
            continue;
        };
        if seen.iter().any(|known| known.command == e.command) {
            continue;
        }
        seen.push(e);
        walk(Slot::Sub(e.command), seen);
    }
}

/// One command's part of the manual.
fn section(e: &Entry) -> String {
    let Help::Text(body) = e.help else {
        return String::new();
    };
    let mut facts = vec![places(e.command)];
    if !e.keys.is_empty() {
        let keys: Vec<String> = e
            .keys
            .iter()
            .map(|chord| format!("`{}`", chord.text()))
            .collect();
        facts.push(format!("keys {}", keys.join(", ")));
    }
    if let Some(systems) = systems(e.needs) {
        facts.push(systems);
    }
    let line = facts.join(" · ");
    let mut first = line.chars();
    let line = first
        .next()
        .map(|c| c.to_uppercase().chain(first).collect::<String>())
        .unwrap_or_default();
    let mut text = format!("\n### {}\n\n{line}\n\n{body}\n", heading(e));
    let mut also: Vec<&str> = Vec::new();
    for other in entries().filter(|other| other.ready() && other.help == Help::With(e.command)) {
        if !also.contains(&other.title) {
            also.push(other.title);
        }
    }
    if !also.is_empty() {
        let list = also.join(", ");
        let stop = if list.ends_with('…') { "" } else { "." };
        text.push_str(&format!("\nAlso shown as: {list}{stop}\n"));
    }
    text
}

/// The heading of a command: its title, with its first place where another command with a text
/// of its own has the same title (Convert… of one photo and of many).
pub(super) fn heading(e: &Entry) -> String {
    let twin = entries().any(|other| {
        other.command != e.command
            && other.ready()
            && other.title == e.title
            && matches!(other.help, Help::Text(_))
    });
    if twin {
        let place = places(e.command);
        let first = place.split(", ").next().unwrap_or_default();
        format!("{} ({first})", e.title)
    } else {
        e.title.to_owned()
    }
}

/// The systems a command needs, when it needs a feature of the system.
fn systems(needs: Needs) -> Option<String> {
    let mut what = Vec::new();
    if needs.chooser {
        what.push("the file chooser");
    }
    if needs.open_with {
        what.push("the programs the desktop offers");
    }
    if needs.reveal {
        what.push("the file manager");
    }
    if needs.trash {
        what.push("the trash");
    }
    if needs.send {
        what.push("the programs and places found");
    }
    if needs.background {
        what.push("a GNOME or KDE desktop");
    }
    if needs.hex {
        what.push("an installed hex editor");
    }
    (!what.is_empty()).then(|| format!("Linux, with {}", what.join(" and ")))
}

/// The submenus filled from the window's lists, which `layout` does not hold, and the commands
/// they offer.
const FILLED: [(Command, Command); 3] = [
    (Command::NewAlbum, Command::AddToAlbum),
    (Command::ClearRecent, Command::Recent),
    (Command::SendFolder, Command::SendTo),
];

/// Where the command's rows are: the menus and submenus that list it.
fn places(command: Command) -> String {
    let mut names: Vec<String> = Vec::new();
    for list in layout::LAYOUT
        .iter()
        .filter(|list| super::holds(list, command))
    {
        let name = match list.slot {
            Slot::Menu(_) => KEY_SECTIONS
                .iter()
                .find(|(slot, _)| *slot == list.slot)
                .map(|(_, name)| format!("{name} menu")),
            Slot::Sub(parent) => entry(parent).map(|p| format!("{} submenu", p.title)),
            Slot::Photo => Some("a photo's menu".into()),
            Slot::Album => Some("an album's menu".into()),
            Slot::Collection => Some("a collection's menu".into()),
            Slot::Title => Some("the title's menu".into()),
            Slot::Choice(_) => None,
        };
        if let Some(name) = name
            && !names.contains(&name)
        {
            names.push(name);
        }
    }
    for (offered, parent) in FILLED {
        if offered == command
            && let Some(p) = entry(parent)
        {
            names.push(format!("{} submenu", p.title));
        }
    }
    if names.is_empty() {
        "The window's own buttons and lists".into()
    } else {
        names.join(", ")
    }
}

/// The link anchor a heading gets: lower case, spaces as dashes, other punctuation gone.
fn anchor(heading: &str) -> String {
    heading
        .to_lowercase()
        .chars()
        .filter_map(|c| match c {
            ' ' => Some('-'),
            c if c.is_alphanumeric() || c == '-' => Some(c),
            _ => None,
        })
        .collect()
}
