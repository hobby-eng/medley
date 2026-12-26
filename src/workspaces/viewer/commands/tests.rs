use super::view::{ALBUM_SORTS, GROUPS, SORTS};
use super::*;
use std::collections::HashSet;

/// The commands `ui/common/commands.slint` declares, as Rust names them.
fn declared() -> Vec<String> {
    let text = include_str!("../../../../ui/common/commands.slint");
    let body = text
        .split_once("export enum Command {")
        .and_then(|(_, rest)| rest.split_once('}'))
        .map(|(body, _)| body)
        .unwrap_or_default();
    body.lines()
        .map(|line| line.split("//").next().unwrap_or_default())
        .flat_map(|line| line.split(','))
        .map(str::trim)
        .filter(|word| !word.is_empty())
        .map(|kebab| {
            kebab
                .split('-')
                .map(|part| {
                    let mut chars = part.chars();
                    chars
                        .next()
                        .map(|first| first.to_uppercase().chain(chars).collect::<String>())
                        .unwrap_or_default()
                })
                .collect()
        })
        .collect()
}

fn titles(slot: Slot) -> Vec<&'static str> {
    rows_of(slot)
        .map(|(e, row, _)| row.title.unwrap_or(e.title))
        .collect()
}

#[test]
fn every_declared_command_has_exactly_one_entry() {
    let declared = declared();
    assert!(declared.len() > 100, "the command list was not read");
    let named: Vec<String> = entries().map(|e| format!("{:?}", e.command)).collect();
    let unique: HashSet<&String> = named.iter().collect();
    assert_eq!(unique.len(), named.len(), "a command has two entries");
    let declared: HashSet<&String> = declared.iter().collect();
    let missing: Vec<_> = declared.difference(&unique).collect();
    let unknown: Vec<_> = unique.difference(&declared).collect();
    assert!(missing.is_empty(), "declared without an entry: {missing:?}");
    assert!(
        unknown.is_empty(),
        "entries for undeclared commands: {unknown:?}"
    );
}

#[test]
fn every_built_command_has_a_text_for_the_manual() {
    let text_of = |command: Command| match entry(command).map(|e| e.help) {
        Some(Help::Text(text)) => text,
        _ => "",
    };
    for e in entries().filter(|e| e.ready()) {
        let text = match e.help {
            Help::Text(text) => text,
            Help::With(other) => text_of(other),
            Help::Missing => "",
        };
        assert!(
            !text.trim().is_empty(),
            "{:?} has no text for the manual",
            e.command
        );
    }
}

#[test]
fn every_submenu_has_rows_and_every_list_of_one_has_its_submenu() {
    for list in layout::LAYOUT {
        if let Slot::Sub(parent) = list.slot {
            assert_eq!(
                entry(parent).map(|p| p.kind),
                Some(Kind::Submenu),
                "{parent:?} has a list but opens no submenu"
            );
        }
    }
    for e in entries().filter(|e| e.kind == Kind::Submenu) {
        assert!(
            rows_of(Slot::Sub(e.command)).next().is_some(),
            "{:?} is empty",
            e.command
        );
    }
}

#[test]
fn every_list_shows_once_with_known_commands_each_once_and_no_two_commands_share_a_key() {
    let mut slots = Vec::new();
    for list in layout::LAYOUT {
        assert!(
            !slots.contains(&list.slot),
            "{:?} is laid out twice",
            list.slot
        );
        slots.push(list.slot);
        let mut seen = HashSet::new();
        for row in list.groups.iter().flat_map(|rows| rows.iter()) {
            assert!(
                entry(row.command).is_some(),
                "{:?} has no entry",
                row.command
            );
            let name = format!("{:?}", row.command);
            assert!(
                seen.insert(name),
                "{:?} shows twice in {:?}",
                row.command,
                list.slot
            );
        }
    }
    let mut chords = HashSet::new();
    for e in entries() {
        for chord in e.keys {
            assert!(
                chords.insert(*chord),
                "{:?} shares the key {}",
                e.command,
                chord.text()
            );
        }
    }
}

#[test]
fn the_file_menu_and_a_photos_menu_keep_their_rows_and_order() {
    assert_eq!(
        titles(Slot::Menu(Menu::File)),
        [
            "Open folder…",
            "Open file…",
            "Add photos…",
            "Recent",
            "Save",
            "Save a copy…",
            "Print…",
            "Send to",
            "Upload to",
            "Open with",
            "Open containing folder",
            "Move files to folder…",
            "Import from scanner…",
            "Import from hospital disc…",
            "Properties…",
            "Exit",
        ]
    );
    assert_eq!(
        titles(Slot::Photo),
        [
            "Open in preview",
            "Full screen",
            "Open with",
            "Open containing folder",
            "Edit photo…",
            "Rotate and flip",
            "Save",
            "Save frame as picture…",
            "Copy image",
            "Copy file",
            "Copy file path",
            "Add to favorites",
            "Add to album",
            "Remove from album",
            "Tags",
            "Send to",
            "Print…",
            "Set as desktop background",
            "Rename…",
            "Move to trash…",
            "Move files to folder…",
            "Copy to other side",
            "Move to other side",
            "Save a copy…",
            "Convert…",
            "Compress PDF…",
            "Save pages as pictures…",
            "Compare",
            "Join images…",
            "Make PDF from photos…",
            "Find photos with this face",
            "Hide in StegoCode…",
            "Clean metadata…",
            "Copy without patient data…",
            "Edit metadata…",
            "Properties…",
        ]
    );
    assert_eq!(
        titles(Slot::Sub(Command::Tags)),
        ["Add tag…", "Remove tags"],
        "a place words a row its own way"
    );
}

#[test]
fn a_row_shows_its_own_keys_else_its_first_chord() {
    let in_menu = rows_of(Slot::Photo).find(|(e, _, _)| e.command == Command::ViewPreview);
    assert_eq!(in_menu.and_then(|(_, row, _)| row.keys), Some("Enter"));
    let keys = entry(Command::ViewPreview).map(|e| e.keys);
    assert_eq!(
        keys.and_then(|k| k.first()).map(Chord::text).as_deref(),
        Some("Ctrl+4")
    );
}

#[test]
fn the_menus_know_a_dicom_file_by_every_ending_it_has() {
    assert_eq!(DICOM, crate::media::dicom::EXTENSIONS);
}

#[test]
fn the_sort_orders_and_groupings_keep_the_numbers_the_library_uses() {
    // The numbers of `library::order::keys` and `groupings`, written out independently.
    let sort = |c| SORTS.iter().position(|s| *s == c);
    assert_eq!(sort(Command::SortName), Some(0));
    assert_eq!(sort(Command::SortDate), Some(1));
    assert_eq!(sort(Command::SortSize), Some(2));
    assert_eq!(sort(Command::SortFormat), Some(3));
    assert_eq!(sort(Command::SortPath), Some(4));
    assert_eq!(sort(Command::SortModified), Some(5));
    assert_eq!(sort(Command::SortPixels), Some(6));
    assert_eq!(sort(Command::SortOrientation), Some(7));
    assert_eq!(sort(Command::SortAspect), Some(8));
    assert_eq!(sort(Command::SortKind), Some(9));
    assert_eq!(sort(Command::SortPatient), Some(10));
    assert_eq!(sort(Command::SortBodyPart), Some(13));
    let group = |c| GROUPS.iter().position(|g| *g == c);
    assert_eq!(group(Command::GroupNone), Some(0));
    assert_eq!(group(Command::GroupYear), Some(1));
    assert_eq!(group(Command::GroupMonth), Some(2));
    assert_eq!(group(Command::GroupDay), Some(3));
    assert_eq!(group(Command::GroupFolder), Some(4));
    assert_eq!(group(Command::GroupModifiedYear), Some(5));
    assert_eq!(group(Command::GroupKind), Some(14));
    assert_eq!(group(Command::GroupPatient), Some(15));
    assert_eq!(group(Command::GroupBodyPart), Some(19));
    assert_eq!(ALBUM_SORTS.first(), Some(&Command::AlbumSortName));
    assert_eq!(
        titles(Slot::Choice(Command::GroupBy)),
        [
            "None",
            "Year taken",
            "Month taken",
            "Day taken",
            "Path",
            "Year modified",
            "Month modified",
            "Day modified",
            "File size",
            "File type",
            "Resolution",
            "Orientation",
            "Aspect ratio",
            "Name",
            "Kind",
            "Patient",
            "Study",
            "Series",
            "Scan type",
            "Body part"
        ],
        "the Group choice lists the groupings at their numbers"
    );
}

#[test]
fn every_key_of_the_registry_belongs_to_a_menu_for_the_shortcuts_list() {
    for e in entries().filter(|e| !e.keys.is_empty()) {
        assert!(home(e).is_some(), "{:?} has keys but no menu", e.command);
    }
}

#[test]
fn every_planned_command_names_its_item_and_shows_somewhere() {
    let planned: Vec<_> = entries().filter(|e| !e.ready()).collect();
    // The skeleton shrinks as commands are built; it holds some as long as any are planned.
    assert!(
        !planned.is_empty(),
        "the menu skeleton lists the planned commands"
    );
    for e in planned {
        assert!(matches!(e.status, Status::Planned(item) if (1..=200).contains(&item)));
        let shown = layout::LAYOUT.iter().any(|list| holds(list, e.command));
        assert!(shown, "{:?} shows nowhere", e.command);
    }
}

#[test]
fn every_menu_of_the_menu_bar_fits_a_window_of_the_usual_height() {
    // Rows of 28 px, rules of 9 px and 12 px of padding, below the title and the menu bar (96 px)
    // of a window 800 px high, Medley's preferred height.
    const ROOM: usize = 800 - 96;
    for menu in [
        Menu::File,
        Menu::Edit,
        Menu::View,
        Menu::Library,
        Menu::Image,
        Menu::Tools,
    ] {
        let rows: Vec<_> = rows_of(Slot::Menu(menu)).collect();
        let groups: std::collections::BTreeSet<_> = rows.iter().map(|(_, _, g)| *g).collect();
        let height = rows.len() * 28 + groups.len().saturating_sub(1) * 9 + 12;
        assert!(height <= ROOM, "{menu:?} is {height} px tall");
    }
}

#[test]
fn every_built_command_has_a_row_unless_a_filled_menu_or_a_button_runs_it() {
    // Another folder… closes Send to's filled rows; New album… closes Add to album's; New
    // collection… is the Collections list's button.
    let mut elsewhere = vec![
        Command::SendFolder,
        Command::ClearRecent,
        Command::NewAlbum,
        Command::NewCollection,
    ];
    // A build without StegoCode shows no row for it.
    if cfg!(not(feature = "stegocode")) {
        elsewhere.push(Command::Stegocode);
    }
    for e in entries().filter(|e| e.ready() && !elsewhere.contains(&e.command)) {
        let listed = layout::LAYOUT.iter().any(|list| holds(list, e.command));
        assert!(listed, "{:?} has no row", e.command);
    }
}

/// Whether a row of `command` can open: in a menu, or in a submenu whose own row is built and
/// can open in turn.
fn reachable(command: Command, depth: usize) -> bool {
    depth < 8
        && layout::LAYOUT
            .iter()
            .filter(|list| holds(list, command))
            .any(|list| match list.slot {
                Slot::Sub(parent) => {
                    entry(parent).is_some_and(Entry::ready) && reachable(parent, depth + 1)
                }
                _ => true,
            })
}

#[test]
fn every_built_row_sits_where_it_can_be_opened() {
    for e in entries().filter(|e| e.ready()) {
        let listed = layout::LAYOUT.iter().any(|list| holds(list, e.command));
        assert!(
            !listed || reachable(e.command, 0),
            "{:?} shows only inside a planned submenu",
            e.command
        );
    }
}

/// docs/FEATURES.md is the manual the registry gives; `MEDLEY_WRITE_FEATURES=1` writes it, which
/// `cargo xtask features` sets. It describes the default build, with StegoCode.
#[cfg(feature = "stegocode")]
#[test]
fn the_features_file_is_current() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/FEATURES.md");
    let text = super::manual::features();
    // Never on a build server, where a stale file must fail rather than be written over.
    if std::env::var_os("MEDLEY_WRITE_FEATURES").is_some() && std::env::var_os("CI").is_none() {
        std::fs::write(&path, &text).expect("docs/FEATURES.md is writable");
        return;
    }
    let written = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(
        written == text,
        "docs/FEATURES.md is stale: run `cargo xtask features`"
    );
}

/// Every built command is in the manual: a text of its own under its own heading, else named in
/// the "Also shown as" line of the entry whose text covers it.
#[test]
fn the_manual_names_every_built_command() {
    let text = super::manual::features();
    for e in entries().filter(|e| e.ready()) {
        match e.help {
            Help::Text(body) => {
                assert!(!body.trim().is_empty(), "{:?} has an empty text", e.command);
                let heading = format!("\n### {}\n", super::manual::heading(e));
                assert!(text.contains(&heading), "{:?} has no heading", e.command);
            }
            Help::With(parent) => {
                let owner = entry(parent).expect("the covering entry exists");
                assert!(
                    owner.ready() && matches!(owner.help, Help::Text(_)),
                    "{:?} is covered by {parent:?}, which has no text",
                    e.command
                );
                let section = text
                    .split("\n### ")
                    .find(|part| part.starts_with(&format!("{}\n", super::manual::heading(owner))))
                    .expect("the covering entry has a heading");
                let also = section
                    .lines()
                    .find_map(|line| line.strip_prefix("Also shown as: "))
                    .unwrap_or_default();
                let names: Vec<&str> = also.trim_end_matches('.').split("; ").collect();
                assert!(
                    names.contains(&e.title),
                    "{:?} is not under {parent:?}",
                    e.command
                );
            }
            Help::Missing => panic!("{:?} is built without a text", e.command),
        }
    }
}

/// Help → Manual shows the manual's parts, commands and texts, without its table of contents.
#[test]
fn the_manual_window_shows_parts_commands_and_texts() {
    let rows = super::manual::rows();
    assert!(
        rows[0].1.starts_with("Every command"),
        "it starts with what it holds"
    );
    assert_eq!(rows[1].0, 2, "then the first part");
    assert!(
        rows.iter()
            .any(|(level, text)| *level == 3 && text == "Manual")
    );
    assert!(
        !rows
            .iter()
            .any(|(_, text)| text.starts_with("- [") || text.contains("<!--"))
    );
    let places = rows
        .iter()
        .position(|(level, _)| *level == 1)
        .expect("a places line");
    assert_eq!(rows[places - 1].0, 3, "places follow their command");
    assert!(!rows[places].1.contains('`'), "keys read plain");
}

#[test]
fn every_built_command_that_runs_has_something_to_run() {
    let idle_rows: Vec<_> = entries()
        .filter(|e| e.ready() && e.kind == Kind::Run)
        .filter(|e| std::ptr::fn_addr_eq(e.run, idle as Action))
        .map(|e| e.command)
        .collect();
    assert!(
        idle_rows.is_empty(),
        "built rows that run nothing: {idle_rows:?}"
    );
}
