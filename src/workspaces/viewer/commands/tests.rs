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
        .map(|(e, place)| place.title.unwrap_or(e.title))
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
    assert_eq!(unique, declared);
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
fn every_submenu_has_rows_and_every_row_of_one_has_its_submenu() {
    for e in entries() {
        for place in e.places {
            if let Slot::Sub(parent) = place.slot {
                assert_eq!(
                    entry(parent).map(|p| p.kind),
                    Some(Kind::Submenu),
                    "{:?} sits in {parent:?}, which opens no submenu",
                    e.command
                );
            }
        }
        if e.kind == Kind::Submenu {
            assert!(
                rows_of(Slot::Sub(e.command)).next().is_some(),
                "{:?} is empty",
                e.command
            );
        }
    }
}

#[test]
fn no_two_rows_share_a_place_and_no_two_commands_share_a_key() {
    let mut places = HashSet::new();
    let mut chords = HashSet::new();
    for e in entries() {
        for place in e.places {
            let at = format!("{:?} {} {}", place.slot, place.group, place.order);
            assert!(
                places.insert(at.clone()),
                "{:?} and another row share {at}",
                e.command
            );
        }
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
            "Open photo…",
            "Add photos…",
            "Save a copy…",
            "Save a smaller copy…",
            "Rename…",
            "Copy file path",
            "Open with",
            "Open containing folder",
            "Send to",
            "Move files to folder…",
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
            "Send to",
            "Set as desktop background",
            "Edit photo…",
            "Rotate",
            "Rename…",
            "Tags",
            "Add to favorites",
            "Add to album",
            "Remove from album",
            "Move files to folder…",
            "Copy image",
            "Copy file path",
            "Save a copy…",
            "Save a smaller copy…",
            "Convert…",
            "Clean metadata…",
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
fn a_row_shows_its_place_keys_else_its_first_chord() {
    let preview = entry(Command::ViewPreview).map(|e| (e.places, e.keys));
    let Some((places, keys)) = preview else {
        panic!("Preview has no entry");
    };
    assert_eq!(places.iter().find_map(|p| p.keys), Some("Enter"));
    assert_eq!(keys.first().map(Chord::text).as_deref(), Some("Ctrl+4"));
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
    let group = |c| GROUPS.iter().position(|g| *g == c);
    assert_eq!(group(Command::GroupNone), Some(0));
    assert_eq!(group(Command::GroupYear), Some(1));
    assert_eq!(group(Command::GroupMonth), Some(2));
    assert_eq!(group(Command::GroupDay), Some(3));
    assert_eq!(group(Command::GroupFolder), Some(4));
    assert_eq!(ALBUM_SORTS.first(), Some(&Command::AlbumSortName));
    assert_eq!(
        titles(Slot::Choice(Command::GroupBy)),
        ["None", "Year", "Month", "Day", "Folder"],
        "the Group choice lists the groupings at their numbers"
    );
}

#[test]
fn every_key_of_the_registry_belongs_to_a_menu_for_the_shortcuts_list() {
    for e in entries().filter(|e| !e.keys.is_empty()) {
        assert!(home(e).is_some(), "{:?} has keys but no menu", e.command);
    }
}
