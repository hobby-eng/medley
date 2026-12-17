//! The order of the listed photos: the search, the filters, the sort with its second order, and
//! the headed groups.
use super::{Main, PhotoGroup, browse, catalogue::Item, filters::Filter};
use crate::files;
use std::{
    cmp::Ordering,
    collections::HashMap,
    path::{Path, PathBuf},
};

/// The sort orders, as `Main.browser-sort` numbers them; the command registry lists them in the
/// same order (`SORTS` in src/workspaces/viewer/commands/view.rs).
pub(super) mod keys {
    /// The name order, which `by` falls back to for any order it does not know.
    #[cfg(test)]
    pub const NAME: i32 = 0;
    pub const DATE_TAKEN: i32 = 1;
    pub const FILE_SIZE: i32 = 2;
    pub const FORMAT: i32 = 3;
    pub const PATH: i32 = 4;
    pub const DATE_MODIFIED: i32 = 5;
    pub const PIXEL_SIZE: i32 = 6;
    pub const ORIENTATION: i32 = 7;
    pub const ASPECT: i32 = 8;
}

/// The groupings, as `Main.browser-group` numbers them; the command registry lists them in the
/// same order (`GROUPS` in src/workspaces/viewer/commands/view.rs).
pub(super) mod groupings {
    pub const YEAR: i32 = 1;
    pub const MONTH: i32 = 2;
    pub const DAY: i32 = 3;
    pub const FOLDER: i32 = 4;
}

/// Whether a sort order compares pixel sizes.
fn by_size(key: i32) -> bool {
    matches!(key, keys::PIXEL_SIZE | keys::ORIENTATION | keys::ASPECT)
}

/// Whether a sort order compares dates.
fn by_date(key: i32) -> bool {
    matches!(key, keys::DATE_TAKEN | keys::DATE_MODIFIED)
}

/// Whether a grouping groups by dates.
fn date_grouping(grouping: i32) -> bool {
    matches!(
        grouping,
        groupings::YEAR | groupings::MONTH | groupings::DAY
    )
}

/// One sort order and its direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Sort {
    /// 0 name, 1 date taken, 2 file size, 3 format, 4 path, 5 date modified, 6 pixel size,
    /// 7 orientation, 8 aspect ratio.
    pub key: i32,
    /// From the highest value to the lowest.
    pub descending: bool,
}

#[cfg(test)]
impl Sort {
    /// An order from the lowest value up.
    pub fn up(key: i32) -> Self {
        Self {
            key,
            descending: false,
        }
    }
}

/// How the window searches, filters, sorts and groups the photos.
pub(super) struct Settings {
    /// Lowercase text that a name or a tag must contain.
    pub text: String,
    pub sort: Sort,
    /// The order of photos equal in the first one.
    pub then: Option<Sort>,
    /// 0 no groups, 1 by year, 2 by month, 3 by day, 4 by folder.
    pub grouping: i32,
    pub filter: Filter,
}

impl Settings {
    /// The settings the window shows, and what the filter bar holds that cannot be read.
    pub fn read(ui: &Main) -> (Self, Option<String>) {
        let (filter, problem) = Filter::read(&super::filters::fields(ui));
        let then = ui.get_browser_then();
        let settings = Self {
            text: ui.get_query().to_lowercase(),
            sort: Sort {
                key: ui.get_browser_sort(),
                descending: ui.get_browser_descending(),
            },
            then: (then >= 0).then(|| Sort {
                key: then,
                descending: ui.get_browser_then_descending(),
            }),
            grouping: ui.get_browser_group(),
            filter,
        };
        (settings, problem)
    }

    /// The sort orders in force, the first one first.
    fn sorts(&self) -> impl Iterator<Item = Sort> {
        std::iter::once(self.sort).chain(self.then)
    }

    /// Whether the order, the groups or the filters depend on facts that arrive after the
    /// listing (dates, file sizes, pixel sizes), so that the list is redone as they come.
    pub fn uses_facts(&self) -> bool {
        self.sorts()
            .any(|sort| by_date(sort.key) || by_size(sort.key) || sort.key == keys::FILE_SIZE)
            || date_grouping(self.grouping)
            || self.filter.uses_facts()
    }

    /// Whether they depend on the pixel size, which a thumbnail may bring late.
    pub fn uses_pixels(&self) -> bool {
        self.sorts().any(|sort| by_size(sort.key)) || self.filter.uses_pixels()
    }
}

/// What decides which photos show and in which order.
pub(super) struct Query<'a> {
    pub settings: &'a Settings,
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
    /// The photos of a person, or with a face, under a name for the heading.
    #[cfg(feature = "faces")]
    Person(String, std::collections::BTreeSet<std::path::PathBuf>),
    /// The photos of one mark of the map.
    Place(std::collections::BTreeSet<std::path::PathBuf>),
}

impl Narrow {
    fn admits(&self, item: &Item) -> bool {
        match self {
            Self::Tag(tag) => item.tags.contains(tag),
            Self::Date(key) => browse::under(&item.date, key),
            #[cfg(feature = "faces")]
            Self::Person(_, photos) => photos.contains(item.path()),
            Self::Place(photos) => photos.contains(item.path()),
        }
    }

    /// What the list shows, for its heading.
    pub fn label(&self) -> String {
        match self {
            Self::Tag(tag) => format!("Tagged {tag}"),
            Self::Date(key) => format!("Photos of {}", browse::title(key)),
            #[cfg(feature = "faces")]
            Self::Person(name, _) => name.clone(),
            Self::Place(_) => "Photos taken at this place".into(),
        }
    }
}

/// The photos a query shows.
pub(super) struct Ordered {
    /// The indices of the items to show, in order.
    pub shown: Vec<usize>,
    /// The groups they fall into; without grouping, all form one group without a title.
    pub groups: Vec<PhotoGroup>,
    /// How many photos the list holds before the search text and the filters.
    pub considered: usize,
}

/// The photos a query shows, in order and under their group headings.
pub(super) fn order<'a>(items: impl Iterator<Item = &'a Item>, query: &Query<'_>) -> Ordered {
    let items: Vec<&Item> = items.collect();
    let settings = query.settings;
    // Each photo's duplicate set, looked up once instead of searched for every photo.
    let sets: HashMap<&Path, usize> = query
        .duplicates
        .unwrap_or_default()
        .iter()
        .enumerate()
        .flat_map(|(n, set)| set.iter().map(move |path| (path.as_path(), n)))
        .collect();
    let considered: Vec<(usize, String)> = items
        .iter()
        .enumerate()
        .filter(|(_, item)| query.narrow.is_none_or(|narrow| narrow.admits(item)))
        .filter_map(|(i, item)| group(item, query, &sets).map(|key| (i, key)))
        .collect();
    let count = considered.len();
    let mut keyed: Vec<(usize, String)> = considered
        .into_iter()
        .filter(|(i, _)| matches(items[*i], &settings.text) && settings.filter.admits(items[*i]))
        .collect();
    // Date groups follow a date order from the newest; other groups keep their own order.
    let newest_first = query.duplicates.is_none()
        && date_grouping(settings.grouping)
        && by_date(settings.sort.key)
        && settings.sort.descending;
    keyed.sort_by(|a, b| {
        group_order(&a.1, &b.1, newest_first)
            .then_with(|| compare(items[a.0], items[b.0], settings))
    });
    let mut groups: Vec<PhotoGroup> = Vec::new();
    for (n, (i, key)) in keyed.iter().enumerate() {
        let first = i32::try_from(n).unwrap_or(i32::MAX);
        let same = n > 0 && keyed.get(n - 1).is_some_and(|previous| previous.1 == *key);
        match groups.last_mut() {
            Some(last) if same => last.count += 1,
            // The title comes from the group's first photo, once per group.
            _ => groups.push(PhotoGroup {
                title: title(items[*i], key, query).into(),
                first,
                count: 1,
            }),
        }
    }
    Ordered {
        shown: keyed.into_iter().map(|(i, _)| i).collect(),
        groups,
        considered: count,
    }
}

/// Whether the name or a tag contains the lowercase search text.
pub(super) fn matches(item: &Item, text: &str) -> bool {
    item.key.contains(text) || item.tags.iter().any(|t| t.to_lowercase().contains(text))
}

/// The order of two group keys; photos without a date stay last either way.
fn group_order(a: &str, b: &str, newest_first: bool) -> Ordering {
    match (a == browse::NO_DATE, b == browse::NO_DATE) {
        (false, false) if newest_first => b.cmp(a),
        _ => a.cmp(b),
    }
}

/// The key of an item's group, which orders the groups. `None` when a duplicate search is shown
/// and the item has no identical copy.
fn group(item: &Item, query: &Query<'_>, sets: &HashMap<&Path, usize>) -> Option<String> {
    if query.duplicates.is_some() {
        return sets.get(item.path()).map(|set| format!("{set:06}"));
    }
    Some(match query.settings.grouping {
        groupings::YEAR => date_key(&item.date, 4),
        groupings::MONTH => date_key(&item.date, 7),
        groupings::DAY => date_key(&item.date, 10),
        groupings::FOLDER => item
            .path()
            .parent()
            .map(|parent| parent.to_string_lossy().into_owned())
            .unwrap_or_default(),
        _ => String::new(),
    })
}

/// The title above a group, from its key and its first photo.
fn title(first: &Item, key: &str, query: &Query<'_>) -> String {
    if let Some(all) = query.duplicates {
        let shown = key
            .parse::<usize>()
            .ok()
            .and_then(|set| all.get(set))
            .and_then(|set| set.first())
            .map(|path| files::label(path))
            .unwrap_or_default();
        return format!("Identical to {shown}");
    }
    match query.settings.grouping {
        groupings::YEAR | groupings::MONTH | groupings::DAY => browse::title(key),
        groupings::FOLDER => first
            .path()
            .parent()
            .map_or_else(|| "No folder".into(), files::label),
        _ => String::new(),
    }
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

/// The year (`length` 4), month (7) or day (10) of a `YYYY-MM-DD HH:MM` date as a group key.
/// Photos without a date share the key that sorts last.
fn date_key(date: &str, length: usize) -> String {
    browse::day(date)
        .get(..length)
        .unwrap_or(browse::NO_DATE)
        .to_owned()
}

/// The order of two photos: the first sort, then the second, then the name.
fn compare(a: &Item, b: &Item, settings: &Settings) -> Ordering {
    settings
        .sorts()
        .fold(Ordering::Equal, |order, sort| {
            order.then_with(|| by(a, b, sort))
        })
        .then_with(|| a.key.cmp(&b.key))
}

/// One sort order between two photos. Photos whose pixel size is not known yet come after the
/// others in both directions.
fn by(a: &Item, b: &Item, sort: Sort) -> Ordering {
    let order = match sort.key {
        keys::DATE_TAKEN => a.date.cmp(&b.date),
        keys::FILE_SIZE => a.size_bytes.cmp(&b.size_bytes),
        keys::FORMAT => a.row.format.cmp(&b.row.format),
        // The folder, then the name, so that the reverse order reverses both.
        keys::PATH => (a.path().parent(), &a.key).cmp(&(b.path().parent(), &b.key)),
        keys::DATE_MODIFIED => a.modified.cmp(&b.modified),
        key if by_size(key) => {
            return match (pixels(a), pixels(b)) {
                (Some(first), Some(second)) => {
                    let order = by_pixels(first, second, sort.key);
                    if sort.descending {
                        order.reverse()
                    } else {
                        order
                    }
                }
                (Some(_), None) => Ordering::Less,
                (None, Some(_)) => Ordering::Greater,
                (None, None) => Ordering::Equal,
            };
        }
        _ => a.key.cmp(&b.key),
    };
    if sort.descending {
        order.reverse()
    } else {
        order
    }
}

/// Two known pixel sizes by area, orientation or aspect ratio.
fn by_pixels((w1, h1): (u32, u32), (w2, h2): (u32, u32), key: i32) -> Ordering {
    match key {
        keys::PIXEL_SIZE => (u64::from(w1) * u64::from(h1)).cmp(&(u64::from(w2) * u64::from(h2))),
        keys::ORIENTATION => orientation((w1, h1)).cmp(&orientation((w2, h2))),
        // Width over height, compared without division: w1 / h1 against w2 / h2. A zero side
        // never gets here, which keeps the comparison a total order.
        _ => (u64::from(w1) * u64::from(h2)).cmp(&(u64::from(w2) * u64::from(h1))),
    }
}

/// The pixel size to sort by; a file that claims a zero side counts as unknown.
fn pixels(item: &Item) -> Option<(u32, u32)> {
    item.pixels
        .filter(|(width, height)| *width > 0 && *height > 0)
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

    #[test]
    fn the_sort_orders_and_groupings_keep_the_numbers_the_menus_send() {
        // The numbers the command registry sends (`SORTS` and `GROUPS` in commands/view.rs).
        assert_eq!(
            [
                keys::NAME,
                keys::DATE_TAKEN,
                keys::FILE_SIZE,
                keys::FORMAT,
                keys::PATH,
                keys::DATE_MODIFIED,
                keys::PIXEL_SIZE,
                keys::ORIENTATION,
                keys::ASPECT,
            ],
            [0, 1, 2, 3, 4, 5, 6, 7, 8]
        );
        assert_eq!(
            [
                groupings::YEAR,
                groupings::MONTH,
                groupings::DAY,
                groupings::FOLDER
            ],
            [1, 2, 3, 4]
        );
    }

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

    fn settings(key: i32, grouping: i32) -> Settings {
        Settings {
            text: String::new(),
            sort: Sort::up(key),
            then: None,
            grouping,
            filter: Filter::default(),
        }
    }

    fn shown(items: &[Item], settings: &Settings) -> Ordered {
        let query = Query {
            settings,
            duplicates: None,
            narrow: None,
        };
        order(items.iter(), &query)
    }

    #[test]
    fn photos_group_by_year_month_day_and_folder_and_sort_inside_groups() {
        let items = [
            item("/a/zebra.jpg", "2025-05-02 10:00", 30),
            item("/b/apple.jpg", "2025-05-01 09:00", 10),
            item("/a/mango.jpg", "2024-12-31 23:59", 20),
            item("/b/nodate.png", "", 5),
        ];
        let mut query = settings(0, 2);
        let months = shown(&items, &query);
        assert_eq!(months.shown, vec![2, 1, 0, 3]);
        assert_eq!(
            titles(&months.groups),
            vec![
                ("December 2024".into(), 0, 1),
                ("May 2025".into(), 1, 2),
                ("No date".into(), 3, 1)
            ]
        );
        query.grouping = 1;
        let years = titles(&shown(&items, &query).groups);
        assert_eq!(
            years,
            vec![
                ("2024".into(), 0, 1),
                ("2025".into(), 1, 2),
                ("No date".into(), 3, 1)
            ]
        );
        query.grouping = 3;
        let days = titles(&shown(&items, &query).groups);
        assert_eq!(days[0].0, "31 December 2024");
        assert_eq!(days.len(), 4, "two days of May and no date");
        query.grouping = 4;
        query.sort = Sort::up(2);
        let folders = shown(&items, &query);
        assert_eq!(folders.shown, vec![2, 0, 3, 1]);
        assert_eq!(
            titles(&folders.groups),
            vec![("a".into(), 0, 2), ("b".into(), 2, 2)]
        );
        query.grouping = 0;
        query.text = "travel".into();
        let all = shown(&items, &query);
        assert_eq!((all.shown.len(), all.considered), (4, 4));
        assert_eq!(titles(&all.groups), vec![(String::new(), 0, 4)]);
        query.text = "zeb".into();
        let one = shown(&items, &query);
        assert_eq!(
            (one.shown, one.considered),
            (vec![0], 4),
            "the search counts out of all"
        );
        assert_eq!(date_key("2026-13-01 10:00", 7), browse::NO_DATE);
    }

    #[test]
    fn a_date_order_from_the_newest_puts_new_groups_first_and_no_date_last() {
        let items = [
            item("/a/old.jpg", "2024-03-01 10:00", 1),
            item("/a/new.jpg", "2026-01-01 10:00", 1),
            item("/a/none.jpg", "", 1),
        ];
        let mut query = settings(1, 1);
        query.sort.descending = true;
        let ordered = shown(&items, &query);
        assert_eq!(ordered.shown, vec![1, 0, 2]);
        assert_eq!(titles(&ordered.groups)[2].0, "No date");
        query.grouping = groupings::MONTH;
        query.sort = Sort {
            key: keys::DATE_MODIFIED,
            descending: true,
        };
        assert_eq!(titles(&shown(&items, &query).groups)[0].0, "January 2026");
        query.sort = Sort {
            key: keys::NAME,
            descending: true,
        };
        assert_eq!(
            shown(&items, &query).shown,
            vec![0, 1, 2],
            "a name order keeps the months rising"
        );
    }

    #[test]
    fn the_search_and_the_filters_narrow_together_and_the_count_excludes_them() {
        use super::super::filters::Fields;
        let mut items = [
            item("/a/beach.jpg", "2026-01-01 10:00", 1),
            item("/a/beach.png", "2026-01-01 10:00", 1),
            item("/a/hill.jpg", "2026-01-01 10:00", 1),
        ];
        items[2].tags = vec!["Hills".into()];
        let mut query = settings(keys::NAME, 0);
        query.text = "beach".into();
        query.filter = Filter::read(&Fields {
            format: 1,
            ..Fields::default()
        })
        .0;
        let narrowed = shown(&items, &query);
        assert_eq!((narrowed.shown, narrowed.considered), (vec![0], 3));
        query.filter = Filter::read(&Fields {
            tag: Some("Hills".into()),
            ..Fields::default()
        })
        .0;
        assert!(
            shown(&items, &query).shown.is_empty(),
            "the tag and the search both apply"
        );
    }

    #[test]
    fn a_second_order_sorts_equal_photos_in_either_direction() {
        let items = [
            item("/a/b.jpg", "2026-01-01 10:00", 20),
            item("/a/a.jpg", "2026-01-01 10:00", 10),
            item("/a/c.jpg", "2025-01-01 10:00", 30),
        ];
        let mut query = settings(1, 0);
        assert_eq!(
            shown(&items, &query).shown,
            vec![2, 1, 0],
            "equal dates follow the name"
        );
        query.then = Some(Sort {
            key: 2,
            descending: true,
        });
        assert_eq!(
            shown(&items, &query).shown,
            vec![2, 0, 1],
            "then the largest file first"
        );
        query.sort.descending = true;
        assert_eq!(shown(&items, &query).shown, vec![0, 1, 2]);
        assert!(query.uses_facts() && !query.uses_pixels());
        query.then = Some(Sort::up(7));
        assert!(query.uses_pixels());
        assert!(!settings(0, 4).uses_facts() && settings(0, 3).uses_facts());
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
        let sorted = |key: i32, descending: bool| {
            let mut query = settings(key, 0);
            query.sort.descending = descending;
            shown(&items, &query).shown
        };
        assert_eq!(
            sorted(4, false),
            vec![4, 2, 1, 3, 5, 0],
            "the folder, then the name"
        );
        assert_eq!(sorted(4, true), vec![0, 5, 3, 1, 2, 4], "both from the end");
        assert_eq!(
            sorted(5, false),
            vec![3, 5, 4, 1, 2, 0],
            "no date first, as text sorts"
        );
        assert_eq!(
            sorted(6, false),
            vec![0, 2, 1, 4, 3, 5],
            "unknown and zero sizes last"
        );
        assert_eq!(
            sorted(6, true),
            vec![4, 2, 1, 0, 3, 5],
            "and last from the largest too"
        );
        assert_eq!(
            sorted(7, false),
            vec![4, 0, 2, 1, 3, 5],
            "landscape, square, portrait"
        );
        assert_eq!(sorted(8, false), vec![1, 2, 4, 0, 3, 5], "tall to wide");
        assert_eq!(
            sorted(0, true),
            vec![5, 0, 3, 1, 2, 4],
            "names from the end"
        );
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
        let plain = settings(0, 0);
        let narrowed = |narrow: Narrow| {
            let query = Query {
                settings: &plain,
                duplicates: None,
                narrow: Some(&narrow),
            };
            let ordered = order(items.iter(), &query);
            assert_eq!(ordered.considered, ordered.shown.len());
            ordered.shown
        };
        assert_eq!(narrowed(Narrow::Tag("Sea".into())), vec![0]);
        assert!(
            narrowed(Narrow::Tag("sea".into())).is_empty(),
            "tags match exactly"
        );
        assert_eq!(narrowed(Narrow::Date("2026".into())), vec![0, 1]);
        assert_eq!(narrowed(Narrow::Date("2026-06-01".into())), vec![1]);
        assert_eq!(narrowed(Narrow::Date(browse::NO_DATE.into())), vec![2]);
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
        let grouped = settings(0, 2);
        let query = Query {
            settings: &grouped,
            duplicates: Some(&sets),
            narrow: None,
        };
        let ordered = order(items.iter(), &query);
        assert_eq!(ordered.shown, vec![0, 1]);
        assert_eq!(
            titles(&ordered.groups),
            vec![("Identical to one.jpg".into(), 0, 2)]
        );
    }
}
