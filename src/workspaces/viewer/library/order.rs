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
    pub const KIND: i32 = 9;
    #[cfg(feature = "medical")]
    pub const PATIENT: i32 = 10;
    /// The order of studies and their series, which `scans::compare` falls back to.
    #[cfg(all(test, feature = "medical"))]
    pub const SERIES: i32 = 11;
    #[cfg(feature = "medical")]
    pub const MODALITY: i32 = 12;
    #[cfg(feature = "medical")]
    pub const BODY_PART: i32 = 13;
}

/// The groupings, as `Main.browser-group` numbers them; the command registry lists them in the
/// same order (`GROUPS` in src/workspaces/viewer/commands/view.rs).
pub(super) mod groupings {
    pub const YEAR: i32 = 1;
    pub const MONTH: i32 = 2;
    pub const DAY: i32 = 3;
    pub const FOLDER: i32 = 4;
    pub const MODIFIED_YEAR: i32 = 5;
    pub const MODIFIED_MONTH: i32 = 6;
    pub const MODIFIED_DAY: i32 = 7;
    pub const FILE_SIZE: i32 = 8;
    pub const FORMAT: i32 = 9;
    pub const PIXEL_SIZE: i32 = 10;
    pub const ORIENTATION: i32 = 11;
    pub const ASPECT: i32 = 12;
    pub const LETTER: i32 = 13;
    pub const KIND: i32 = 14;
    #[cfg(feature = "medical")]
    pub const PATIENT: i32 = 15;
    #[cfg(feature = "medical")]
    pub const STUDY: i32 = 16;
    #[cfg(feature = "medical")]
    pub const SERIES: i32 = 17;
    #[cfg(feature = "medical")]
    pub const MODALITY: i32 = 18;
    #[cfg(feature = "medical")]
    pub const BODY_PART: i32 = 19;
}

/// Whether a sort order compares what scans belong to.
#[cfg(feature = "medical")]
fn by_scan(key: i32) -> bool {
    (keys::PATIENT..=keys::BODY_PART).contains(&key)
}
#[cfg(not(feature = "medical"))]
fn by_scan(_: i32) -> bool {
    false
}

/// Whether a grouping groups scans by what they belong to.
#[cfg(feature = "medical")]
fn scan_grouping(grouping: i32) -> bool {
    super::scans::grouping(grouping)
}
#[cfg(not(feature = "medical"))]
fn scan_grouping(_: i32) -> bool {
    false
}

/// Whether a sort order compares pixel sizes.
fn by_size(key: i32) -> bool {
    matches!(key, keys::PIXEL_SIZE | keys::ORIENTATION | keys::ASPECT)
}

/// Whether a sort order compares dates.
fn by_date(key: i32) -> bool {
    matches!(key, keys::DATE_TAKEN | keys::DATE_MODIFIED)
}

/// Whether a grouping groups by dates: the date taken, or the day the file last changed.
fn date_grouping(grouping: i32) -> bool {
    matches!(
        grouping,
        groupings::YEAR
            | groupings::MONTH
            | groupings::DAY
            | groupings::MODIFIED_YEAR
            | groupings::MODIFIED_MONTH
            | groupings::MODIFIED_DAY
    )
}

/// Whether a grouping groups by the pixel size.
fn pixel_grouping(grouping: i32) -> bool {
    matches!(
        grouping,
        groupings::PIXEL_SIZE | groupings::ORIENTATION | groupings::ASPECT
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
    /// 0 no groups, else one of `groupings`.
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
        self.sorts().any(|sort| {
            by_date(sort.key)
                || by_size(sort.key)
                || by_scan(sort.key)
                || sort.key == keys::FILE_SIZE
        }) || date_grouping(self.grouping)
            || scan_grouping(self.grouping)
            || pixel_grouping(self.grouping)
            || self.grouping == groupings::FILE_SIZE
            || self.filter.uses_facts()
    }

    /// Whether they depend on the pixel size, which a thumbnail may bring late.
    pub fn uses_pixels(&self) -> bool {
        self.sorts().any(|sort| by_size(sort.key))
            || pixel_grouping(self.grouping)
            || self.filter.uses_pixels()
    }
}

/// What decides which photos show and in which order.
pub(super) struct Query<'a> {
    pub settings: &'a Settings,
    /// When set, only these sets of identical files show, one group each.
    pub duplicates: Option<&'a [Vec<PathBuf>]>,
    /// A tag or a date chosen in the Browse lists.
    pub narrow: Option<&'a Narrow>,
    /// The groups folded under their heading, by `fold_key`.
    pub folded: Option<&'a std::collections::HashSet<String>>,
    /// The folder open, whose subfolders the folder groups name from it.
    pub root: Option<&'a Path>,
    /// The names of the people on each photo, lowercase, which the search text may name.
    pub names: Option<&'a HashMap<PathBuf, String>>,
}

/// What names a group for folding: the grouping and the group's key, so that a group folded
/// under one grouping is folded again when the person comes back to it.
pub(super) fn fold_key(grouping: i32, key: &str) -> String {
    format!("{grouping}:{key}")
}

/// The name of group `key` for folding; a set of identical files goes by its first file, since
/// the sets are numbered anew when extra copies leave.
fn fold_name(query: &Query<'_>, key: &str) -> String {
    let first = query.duplicates.and_then(|all| {
        key.parse::<usize>()
            .ok()
            .and_then(|set| all.get(set))
            .and_then(|set| set.first())
    });
    first.map_or_else(
        || fold_key(query.settings.grouping, key),
        |path| format!("identical:{}", path.display()),
    )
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
    /// The groups they fall into; without grouping, all form one group without a title. A
    /// folded group counts its photos but shows none.
    pub groups: Vec<PhotoGroup>,
    /// Each group's `fold_key`.
    pub keys: Vec<String>,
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
        .filter(|(i, _)| {
            let item = items[*i];
            (matches(item, &settings.text) || named(item, &settings.text, query.names))
                && settings.filter.admits(item)
        })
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
    let mut keys: Vec<String> = Vec::new();
    let mut shown: Vec<usize> = Vec::new();
    for (n, (i, key)) in keyed.iter().enumerate() {
        let same = n > 0 && keyed.get(n - 1).is_some_and(|previous| previous.1 == *key);
        if !same {
            // The title comes from the group's first photo, once per group.
            let folded_as = fold_name(query, key);
            groups.push(PhotoGroup {
                title: title(items[*i], key, query).into(),
                first: i32::try_from(shown.len()).unwrap_or(i32::MAX),
                count: 0,
                folded: query
                    .folded
                    .is_some_and(|folded| folded.contains(&folded_as)),
            });
            keys.push(folded_as);
        }
        if let Some(group) = groups.last_mut() {
            group.count += 1;
            if !group.folded {
                shown.push(*i);
            }
        }
    }
    Ordered {
        shown,
        groups,
        keys,
        considered: count,
    }
}

/// Whether a person on the photo has a name that contains the lowercase search text.
fn named(item: &Item, text: &str, names: Option<&HashMap<PathBuf, String>>) -> bool {
    !text.is_empty()
        && names
            .and_then(|names| names.get(item.path()))
            .is_some_and(|names| names.contains(text))
}

/// Whether the name, a tag or what a scan belongs to contains the lowercase search text.
pub(super) fn matches(item: &Item, text: &str) -> bool {
    #[cfg(feature = "medical")]
    if !text.is_empty() && super::scans::says(item, text) {
        return true;
    }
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
        groupings::MODIFIED_YEAR => date_key(&item.modified, 4),
        groupings::MODIFIED_MONTH => date_key(&item.modified, 7),
        groupings::MODIFIED_DAY => date_key(&item.modified, 10),
        groupings::FOLDER => item
            .path()
            .parent()
            .map(|parent| parent.to_string_lossy().into_owned())
            .unwrap_or_default(),
        groupings::FORMAT if item.row.format.is_empty() => UNKNOWN.into(),
        groupings::FORMAT => item.row.format.to_uppercase(),
        groupings::LETTER => letter(&item.key),
        groupings::KIND => kind_group(item.kind).0.into(),
        #[cfg(feature = "medical")]
        grouping if scan_grouping(grouping) => super::scans::group(item, grouping),
        grouping => band(item, grouping).map_or_else(|| UNKNOWN.into(), |band| band.to_string()),
    })
}

/// The key of a group whose fact is not known yet; it sorts after every other key, of names in
/// any language.
pub(super) const UNKNOWN: &str = "\u{10ffff}";

/// The band of a photo's file size or pixel size, for the groupings by them: its place in
/// `BANDS`. `None` while the fact is not known, and for a grouping without bands.
fn band(item: &Item, grouping: i32) -> Option<usize> {
    let below =
        |value: u64, limits: &[u64]| limits.iter().take_while(|limit| value >= **limit).count();
    match grouping {
        groupings::FILE_SIZE => item.known.then(|| {
            below(
                item.size_bytes,
                &[100_000, 1_000_000, 10_000_000, 100_000_000],
            )
        }),
        groupings::PIXEL_SIZE => pixels(item).map(|(width, height)| {
            below(
                u64::from(width) * u64::from(height),
                &[1_000_000, 4_000_000, 12_000_000, 24_000_000],
            )
        }),
        groupings::ORIENTATION => pixels(item).map(|size| usize::from(orientation(size))),
        // The long side over the short one, in hundredths: square, 5:4, 4:3, 3:2, 16:9, wider.
        groupings::ASPECT => pixels(item).map(|(width, height)| {
            let (long, short) = (width.max(height), width.min(height));
            below(
                u64::from(long) * 100 / u64::from(short),
                &[106, 130, 143, 161, 186],
            )
        }),
        _ => None,
    }
}

/// The titles of the bands `band` gives, by grouping.
fn band_titles(grouping: i32) -> &'static [&'static str] {
    match grouping {
        groupings::FILE_SIZE => &[
            "Under 100 KB",
            "100 KB to 1 MB",
            "1 to 10 MB",
            "10 to 100 MB",
            "100 MB and more",
        ],
        groupings::PIXEL_SIZE => &[
            "Under 1 megapixel",
            "1 to 4 megapixels",
            "4 to 12 megapixels",
            "12 to 24 megapixels",
            "24 megapixels and more",
        ],
        groupings::ORIENTATION => &["Landscape", "Square", "Portrait"],
        groupings::ASPECT => &["1:1", "5:4", "4:3", "3:2", "16:9", "Wider than 16:9"],
        _ => &[],
    }
}

/// A kind's key among the kinds, photos then books, music and video, and its group's title.
fn kind_group(kind: files::FileKind) -> (&'static str, &'static str) {
    match kind {
        files::FileKind::Photo => ("0", "Photos"),
        files::FileKind::Book => ("1", "Books"),
        files::FileKind::Music => ("2", "Music"),
        files::FileKind::Video => ("3", "Video"),
    }
}

/// The group of a name by its first character: digits first (`0`), then each letter (`1` and
/// the letter), then the rest (`2`).
fn letter(name: &str) -> String {
    match name.chars().next() {
        Some(c) if c.is_ascii_digit() => "0".into(),
        Some(c) if c.is_alphabetic() => format!("1{}", c.to_uppercase()),
        _ => "2".into(),
    }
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
    let grouping = query.settings.grouping;
    match grouping {
        grouping if date_grouping(grouping) => browse::title(key),
        groupings::FOLDER => first.path().parent().map_or_else(
            || "No folder".into(),
            |folder| folder_title(folder, query.root),
        ),
        groupings::FORMAT if key == UNKNOWN => "No format".into(),
        groupings::FORMAT => key.to_owned(),
        groupings::LETTER => match key {
            "0" => "0–9".into(),
            "2" => "Other".into(),
            letter => letter.get(1..).unwrap_or_default().to_owned(),
        },
        groupings::KIND => kind_group(first.kind).1.into(),
        #[cfg(feature = "medical")]
        grouping if scan_grouping(grouping) => super::scans::title(first, key, grouping),
        groupings::FILE_SIZE if key == UNKNOWN => "Size not read yet".into(),
        grouping if key == UNKNOWN && pixel_grouping(grouping) => "Pixel size not known".into(),
        grouping => key
            .parse::<usize>()
            .ok()
            .and_then(|band| band_titles(grouping).get(band))
            .map_or_else(String::new, |title| (*title).to_owned()),
    }
}

/// A folder group's title: a subfolder of the folder open by its path below it, any other
/// folder by its name.
fn folder_title(folder: &Path, root: Option<&Path>) -> String {
    match root.and_then(|root| folder.strip_prefix(root).ok()) {
        Some(below) if !below.as_os_str().is_empty() => below.to_string_lossy().into_owned(),
        _ => files::label(folder),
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
        keys::KIND => kind_group(a.kind).0.cmp(kind_group(b.kind).0),
        // The folder, then the name, so that the reverse order reverses both.
        keys::PATH => (a.path().parent(), &a.key).cmp(&(b.path().parent(), &b.key)),
        keys::DATE_MODIFIED => a.modified.cmp(&b.modified),
        #[cfg(feature = "medical")]
        key if by_scan(key) => return super::scans::compare(a, b, key, sort.descending),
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
                keys::KIND,
            ],
            [0, 1, 2, 3, 4, 5, 6, 7, 8, 9]
        );
        assert_eq!(
            [
                groupings::YEAR,
                groupings::MONTH,
                groupings::DAY,
                groupings::FOLDER,
                groupings::MODIFIED_YEAR,
                groupings::MODIFIED_MONTH,
                groupings::MODIFIED_DAY,
                groupings::FILE_SIZE,
                groupings::FORMAT,
                groupings::PIXEL_SIZE,
                groupings::ORIENTATION,
                groupings::ASPECT,
                groupings::LETTER,
                groupings::KIND,
            ],
            [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14]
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
            folded: None,
            root: None,
            names: None,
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
    fn the_new_groupings_name_their_groups_and_put_the_unknown_last() {
        let mut items = [
            item("/p/apple.jpg", "2025-03-01 10:00", 50_000),
            item("/p/Berry.png", "2025-03-01 10:00", 3_000_000),
            item("/p/7.jpg", "2025-03-01 10:00", 500_000),
        ];
        items[0].row.format = "JPEG".into();
        items[1].row.format = "PNG".into();
        items[2].row.format = "JPEG".into();
        items[0].pixels = Some((4000, 3000));
        items[1].pixels = Some((1000, 1000));
        items[0].modified = "2026-01-02 08:00".into();
        for item in &mut items {
            item.known = true;
        }
        let names = |items: &[Item], grouping| -> Vec<String> {
            titles(&shown(items, &settings(keys::NAME, grouping)).groups)
                .into_iter()
                .map(|g| g.0)
                .collect()
        };
        assert_eq!(
            names(&items, groupings::FILE_SIZE),
            ["Under 100 KB", "100 KB to 1 MB", "1 to 10 MB"]
        );
        assert_eq!(names(&items, groupings::FORMAT), ["JPEG", "PNG"]);
        assert_eq!(names(&items, groupings::LETTER), ["0–9", "A", "B"]);
        assert_eq!(names(&items, groupings::KIND), ["Photos"]);
        assert_eq!(
            names(&items, groupings::PIXEL_SIZE),
            [
                "1 to 4 megapixels",
                "12 to 24 megapixels",
                "Pixel size not known"
            ]
        );
        assert_eq!(
            names(&items, groupings::ORIENTATION),
            ["Landscape", "Square", "Pixel size not known"]
        );
        assert_eq!(
            names(&items, groupings::ASPECT),
            ["1:1", "4:3", "Pixel size not known"]
        );
        assert_eq!(names(&items, groupings::MODIFIED_YEAR), ["2026", "No date"]);
        // A size not read yet has a group of its own, last.
        items[2].known = false;
        assert_eq!(
            names(&items, groupings::FILE_SIZE)
                .last()
                .map(String::as_str),
            Some("Size not read yet")
        );
    }

    #[test]
    fn a_subfolder_is_named_from_the_folder_open() {
        let root = Path::new("/photos");
        assert_eq!(
            folder_title(Path::new("/photos/trip/day 2"), Some(root)),
            "trip/day 2"
        );
        assert_eq!(folder_title(Path::new("/photos"), Some(root)), "photos");
        assert_eq!(folder_title(Path::new("/elsewhere/x"), Some(root)), "x");
        assert_eq!(folder_title(Path::new("/photos/trip"), None), "trip");
    }

    #[test]
    fn the_search_finds_a_photo_by_the_name_of_a_person_on_it() {
        let items = [item("/p/a.jpg", "", 1), item("/p/b.jpg", "", 1)];
        let mut settings = settings(keys::NAME, 0);
        settings.text = "ann".into();
        let names: HashMap<PathBuf, String> = [(PathBuf::from("/p/b.jpg"), "\nann lee".to_owned())]
            .into_iter()
            .collect();
        let query = Query {
            settings: &settings,
            duplicates: None,
            narrow: None,
            folded: None,
            root: None,
            names: Some(&names),
        };
        assert_eq!(order(items.iter(), &query).shown, vec![1]);
    }

    #[test]
    fn a_folded_group_counts_its_photos_but_shows_none() {
        let items = [
            item("/p/a.jpg", "2025-03-01 10:00", 1),
            item("/p/b.jpg", "2025-03-02 10:00", 1),
            item("/p/c.jpg", "2026-01-01 10:00", 1),
        ];
        let settings = settings(keys::NAME, groupings::YEAR);
        let folded: std::collections::HashSet<String> =
            [fold_key(groupings::YEAR, "2025")].into_iter().collect();
        let query = Query {
            settings: &settings,
            duplicates: None,
            narrow: None,
            folded: Some(&folded),
            root: None,
            names: None,
        };
        let ordered = order(items.iter(), &query);
        assert_eq!(ordered.shown, vec![2], "only 2026's photo shows");
        assert_eq!(
            titles(&ordered.groups),
            [("2025".into(), 0, 2), ("2026".into(), 0, 1)]
        );
        assert!(ordered.groups[0].folded && !ordered.groups[1].folded);
        assert_eq!(ordered.keys, ["1:2025", "1:2026"]);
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
                folded: None,
                root: None,
                names: None,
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
            folded: None,
            root: None,
            names: None,
        };
        let ordered = order(items.iter(), &query);
        assert_eq!(ordered.shown, vec![0, 1]);
        assert_eq!(
            titles(&ordered.groups),
            vec![("Identical to one.jpg".into(), 0, 2)]
        );
    }
}
