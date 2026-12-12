//! The order of the listed photos: the search, the sort and the headed groups.
use super::{PhotoGroup, browse, catalogue::Item};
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
    /// 0 name, 1 date taken, 2 file size, 3 format, 4 path, 5 date modified, 6 pixel size,
    /// 7 orientation, 8 aspect ratio.
    pub sort: i32,
    /// 0 no groups, 1 by month, 2 by folder.
    pub grouping: i32,
    /// When set, only these sets of identical files show, one group each.
    pub duplicates: Option<&'a [Vec<PathBuf>]>,
    /// A tag or a date chosen in the Browse lists.
    pub narrow: Option<&'a Narrow>,
}

/// A narrower photo list chosen in the Tags or Dates list of the Browse menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Narrow {
    /// Photos that carry this tag.
    Tag(String),
    /// Photos of a year, month or day: a key of `browse::dates`.
    Date(String),
}

impl Narrow {
    fn admits(&self, item: &Item) -> bool {
        match self {
            Self::Tag(tag) => item.tags.contains(tag),
            Self::Date(key) => browse::under(&item.date, key),
        }
    }

    /// What the list shows, for its heading.
    pub fn label(&self) -> String {
        match self {
            Self::Tag(tag) => format!("Tagged {tag}"),
            Self::Date(key) => format!("Photos of {}", browse::title(key)),
        }
    }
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
        .filter(|(_, item)| query.narrow.is_none_or(|narrow| narrow.admits(item)))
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

/// The English name of month `number`, 1 to 12.
pub(super) fn month_name(number: usize) -> Option<&'static str> {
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
    NAMES.get(number.checked_sub(1)?).copied()
}

/// The month of a `YYYY-MM-DD HH:MM` date as a sort key and a title such as `May 2026`. Photos
/// without a date come last.
fn month(date: &str) -> (String, String) {
    let year = date
        .get(0..4)
        .filter(|y| y.bytes().all(|b| b.is_ascii_digit()));
    let month = date.get(5..7).and_then(|m| m.parse::<usize>().ok());
    match (year, month.and_then(|m| Some((m, month_name(m)?)))) {
        (Some(year), Some((number, name))) => {
            (format!("{year}-{number:02}"), format!("{name} {year}"))
        }
        _ => ("~".into(), "No date".into()),
    }
}

/// Whether a sort order depends on facts that arrive after the listing, so that the order is
/// redone as they come.
pub(super) fn uses_facts(sort: i32) -> bool {
    matches!(sort, 1 | 2 | 5..=8)
}

/// Whether a sort order depends on the pixel size, which a thumbnail may bring late.
pub(super) fn uses_pixels(sort: i32) -> bool {
    matches!(sort, 6..=8)
}

/// The sort order inside a group; equal values fall back to the name. Photos whose pixel size is
/// not known yet come after the others.
fn compare(a: &Item, b: &Item, sort: i32) -> Ordering {
    let name = || a.key.cmp(&b.key);
    match sort {
        1 => a.date.cmp(&b.date).then_with(name),
        2 => a.size_bytes.cmp(&b.size_bytes).then_with(name),
        3 => a.row.format.cmp(&b.row.format).then_with(name),
        // The folder first, then the name as the name order compares it.
        4 => a.path().parent().cmp(&b.path().parent()).then_with(name),
        5 => a.modified.cmp(&b.modified).then_with(name),
        6 => {
            known_first(pixels(a), pixels(b), |(w, h)| u64::from(w) * u64::from(h)).then_with(name)
        }
        7 => known_first(pixels(a), pixels(b), orientation).then_with(name),
        8 => match (pixels(a), pixels(b)) {
            // Width over height, compared without division: w1 / h1 against w2 / h2. A zero side
            // never gets here, which keeps the comparison a total order.
            (Some((w1, h1)), Some((w2, h2))) => (u64::from(w1) * u64::from(h2))
                .cmp(&(u64::from(w2) * u64::from(h1)))
                .then_with(name),
            (a_pixels, b_pixels) => known_first(a_pixels, b_pixels, |_| 0).then_with(name),
        },
        _ => name(),
    }
}

/// The pixel size to sort by; a file that claims a zero side counts as unknown.
fn pixels(item: &Item) -> Option<(u32, u32)> {
    item.pixels
        .filter(|(width, height)| *width > 0 && *height > 0)
}

/// Compares two optional values by `key`; an unknown value comes last.
fn known_first<T, K: Ord>(a: Option<T>, b: Option<T>, key: impl Fn(T) -> K) -> Ordering {
    match (a, b) {
        (Some(a), Some(b)) => key(a).cmp(&key(b)),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    }
}

/// Landscape photos first, then square ones, then portraits.
fn orientation((width, height): (u32, u32)) -> u8 {
    match width.cmp(&height) {
        Ordering::Greater => 0,
        Ordering::Equal => 1,
        Ordering::Less => 2,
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
            narrow: None,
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
    fn photos_sort_by_path_change_pixels_orientation_and_aspect() {
        let photo = |path: &str, modified: &str, pixels: Option<(u32, u32)>| {
            let mut item = item(path, "", 0);
            item.modified = modified.into();
            item.pixels = pixels;
            item
        };
        let items = [
            photo("/b/wide.jpg", "2026-01-03 10:00", Some((300, 100))),
            photo("/a/tall.jpg", "2026-01-01 10:00", Some((100, 400))),
            photo("/a/square.jpg", "2026-01-02 10:00", Some((200, 200))),
            photo("/a/unknown.jpg", "", None),
            photo("/a/photo.jpg", "2025-12-31 10:00", Some((400, 300))),
            photo("/a/zero.jpg", "", Some((0, 0))),
        ];
        let sorted = |sort: i32| {
            let query = Query {
                text: "",
                sort,
                grouping: 0,
                duplicates: None,
                narrow: None,
            };
            order(items.iter(), &query).0
        };
        assert_eq!(
            sorted(4),
            vec![4, 2, 1, 3, 5, 0],
            "the folder, then the name"
        );
        assert_eq!(
            sorted(5),
            vec![3, 5, 4, 1, 2, 0],
            "no date first, as text sorts"
        );
        assert_eq!(
            sorted(6),
            vec![0, 2, 1, 4, 3, 5],
            "unknown and zero sizes last"
        );
        assert_eq!(
            sorted(7),
            vec![4, 0, 2, 1, 3, 5],
            "landscape, square, portrait"
        );
        assert_eq!(sorted(8), vec![1, 2, 4, 0, 3, 5], "tall to wide");
        assert!(uses_facts(6) && !uses_facts(4));
        assert!(uses_pixels(8) && !uses_pixels(5));
    }

    #[test]
    fn a_tag_or_a_date_narrows_the_list() {
        let mut beach = item("/a/beach.jpg", "2026-05-03 10:00", 1);
        beach.tags = vec!["Sea".into()];
        let items = [
            beach,
            item("/a/hill.jpg", "2026-06-01 10:00", 1),
            item("/a/old.jpg", "", 1),
        ];
        let shown = |narrow: Narrow| {
            let query = Query {
                text: "",
                sort: 0,
                grouping: 0,
                duplicates: None,
                narrow: Some(&narrow),
            };
            order(items.iter(), &query).0
        };
        assert_eq!(shown(Narrow::Tag("Sea".into())), vec![0]);
        assert!(
            shown(Narrow::Tag("sea".into())).is_empty(),
            "tags match exactly"
        );
        assert_eq!(shown(Narrow::Date("2026".into())), vec![0, 1]);
        assert_eq!(shown(Narrow::Date("2026-06-01".into())), vec![1]);
        assert_eq!(shown(Narrow::Date(browse::NO_DATE.into())), vec![2]);
        assert_eq!(Narrow::Date("2026-05".into()).label(), "Photos of May 2026");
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
            narrow: None,
        };
        let (shown, groups) = order(items.iter(), &query);
        assert_eq!(shown, vec![0, 1]);
        assert_eq!(titles(&groups), vec![("Identical to one.jpg".into(), 0, 2)]);
        assert_eq!(month("2026-13-01").1, "No date");
    }
}
