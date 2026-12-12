//! The order of the listed photos: the search, the sort and the headed groups.
use super::{PhotoGroup, catalogue::Item};
use crate::files;
use std::{
    cmp::Ordering,
    collections::HashMap,
    path::{Path, PathBuf},
};

/// What decides which photos show and in which order.
pub(super) struct Query<'a> {
    /// Lowercase text that a name or a tag must contain.
    pub text: &'a str,
    /// 0 name, 1 date, 2 file size, 3 format.
    pub sort: i32,
    /// 0 no groups, 1 by month, 2 by folder.
    pub grouping: i32,
    /// When set, only these sets of identical files show, one group each.
    pub duplicates: Option<&'a [Vec<PathBuf>]>,
}

/// The indices of the items to show, in order, and the groups they fall into. Without grouping,
/// all shown items form one group without a title.
pub(super) fn order<'a>(
    items: impl Iterator<Item = &'a Item>,
    query: &Query<'_>,
) -> (Vec<usize>, Vec<PhotoGroup>) {
    let items: Vec<&Item> = items.collect();
    // Each photo's duplicate set, looked up once instead of searched for every photo.
    let sets: HashMap<&Path, usize> = query
        .duplicates
        .unwrap_or_default()
        .iter()
        .enumerate()
        .flat_map(|(n, set)| set.iter().map(move |path| (path.as_path(), n)))
        .collect();
    let mut keyed: Vec<(usize, String, String)> = items
        .iter()
        .enumerate()
        .filter(|(_, item)| matches(item, query.text))
        .filter_map(|(i, item)| group(item, query, &sets).map(|(key, title)| (i, key, title)))
        .collect();
    keyed.sort_by(|a, b| {
        a.1.cmp(&b.1)
            .then_with(|| compare(items[a.0], items[b.0], query.sort))
    });
    let mut groups: Vec<PhotoGroup> = Vec::new();
    for (n, (_, key, title)) in keyed.iter().enumerate() {
        let first = i32::try_from(n).unwrap_or(i32::MAX);
        let same = n > 0 && keyed.get(n - 1).is_some_and(|previous| previous.1 == *key);
        match groups.last_mut() {
            Some(last) if same => last.count += 1,
            _ => groups.push(PhotoGroup {
                title: title.as_str().into(),
                first,
                count: 1,
            }),
        }
    }
    (keyed.into_iter().map(|(i, _, _)| i).collect(), groups)
}

/// Whether the name or a tag contains the lowercase search text.
pub(super) fn matches(item: &Item, text: &str) -> bool {
    item.key.contains(text) || item.tags.iter().any(|t| t.to_lowercase().contains(text))
}

/// The group of an item: a key that orders the groups and the title shown above it. `None` when a
/// duplicate search is shown and the item has no identical copy.
fn group(item: &Item, query: &Query<'_>, sets: &HashMap<&Path, usize>) -> Option<(String, String)> {
    if let Some(all) = query.duplicates {
        let set = *sets.get(item.path())?;
        let first = all
            .get(set)
            .and_then(|s| s.first())
            .map(|p| files::label(p))
            .unwrap_or_default();
        return Some((format!("{set:06}"), format!("Identical to {first}")));
    }
    Some(match query.grouping {
        1 => month(&item.date),
        2 => match item.path().parent() {
            Some(parent) => (parent.to_string_lossy().into_owned(), files::label(parent)),
            None => (String::new(), "No folder".into()),
        },
        _ => (String::new(), String::new()),
    })
}

/// The month of a `YYYY-MM-DD HH:MM` date as a sort key and a title such as `May 2026`. Photos
/// without a date come last.
fn month(date: &str) -> (String, String) {
    const NAMES: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    let year = date
        .get(0..4)
        .filter(|y| y.bytes().all(|b| b.is_ascii_digit()));
    let month = date.get(5..7).and_then(|m| m.parse::<usize>().ok());
    match (
        year,
        month.and_then(|m| Some((m, NAMES.get(m.checked_sub(1)?)?))),
    ) {
        (Some(year), Some((number, name))) => {
            (format!("{year}-{number:02}"), format!("{name} {year}"))
        }
        _ => ("~".into(), "No date".into()),
    }
}

/// The sort order inside a group; equal values fall back to the name.
fn compare(a: &Item, b: &Item, sort: i32) -> Ordering {
    let name = || a.key.cmp(&b.key);
    match sort {
        1 => a.date.cmp(&b.date).then_with(name),
        2 => a.size_bytes.cmp(&b.size_bytes).then_with(name),
        3 => a.row.format.cmp(&b.row.format).then_with(name),
        _ => name(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(path: &str, date: &str, size_bytes: u64) -> Item {
        let mut item = Item::new(path.into());
        item.tags = vec!["Travel".into()];
        item.size_bytes = size_bytes;
        item.date = date.into();
        item
    }

    fn titles(groups: &[PhotoGroup]) -> Vec<(String, i32, i32)> {
        groups
            .iter()
            .map(|g| (g.title.to_string(), g.first, g.count))
            .collect()
    }

    #[test]
    fn photos_group_by_month_and_folder_and_sort_inside_groups() {
        let items = [
            item("/a/zebra.jpg", "2025-05-02 10:00", 30),
            item("/b/apple.jpg", "2025-05-01 09:00", 10),
            item("/a/mango.jpg", "2024-12-31 23:59", 20),
            item("/b/nodate.png", "", 5),
        ];
        let mut query = Query {
            text: "",
            sort: 0,
            grouping: 1,
            duplicates: None,
        };
        let (shown, groups) = order(items.iter(), &query);
        assert_eq!(shown, vec![2, 1, 0, 3]);
        assert_eq!(
            titles(&groups),
            vec![
                ("December 2024".into(), 0, 1),
                ("May 2025".into(), 1, 2),
                ("No date".into(), 3, 1)
            ]
        );
        query.grouping = 2;
        query.sort = 2;
        let (shown, groups) = order(items.iter(), &query);
        assert_eq!(shown, vec![2, 0, 3, 1]);
        assert_eq!(
            titles(&groups),
            vec![("a".into(), 0, 2), ("b".into(), 2, 2)]
        );
        query.grouping = 0;
        query.text = "travel";
        let (shown, groups) = order(items.iter(), &query);
        assert_eq!(shown.len(), 4);
        assert_eq!(titles(&groups), vec![(String::new(), 0, 4)]);
        query.text = "zeb";
        assert_eq!(order(items.iter(), &query).0, vec![0]);
    }

    #[test]
    fn a_duplicate_search_shows_only_identical_sets() {
        let items = [
            item("/a/one.jpg", "", 1),
            item("/a/two.jpg", "", 1),
            item("/a/three.jpg", "", 2),
        ];
        let sets = vec![vec![
            PathBuf::from("/a/one.jpg"),
            PathBuf::from("/a/two.jpg"),
        ]];
        let query = Query {
            text: "",
            sort: 0,
            grouping: 1,
            duplicates: Some(&sets),
        };
        let (shown, groups) = order(items.iter(), &query);
        assert_eq!(shown, vec![0, 1]);
        assert_eq!(titles(&groups), vec![("Identical to one.jpg".into(), 0, 2)]);
        assert_eq!(month("2026-13-01").1, "No date");
    }
}
