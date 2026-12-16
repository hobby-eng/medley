//! The lists the Browse menu shows besides albums and collections: the tags of the listed photos,
//! and their dates as a tree of years, months and days. Each row stands for a filter of the
//! photo list.
use std::collections::{BTreeMap, BTreeSet};

/// The key of photos without a date; it sorts after every year.
pub(super) const NO_DATE: &str = "~";

/// One row of the Tags or Dates list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Count {
    /// The tag, or the date as `YYYY`, `YYYY-MM`, `YYYY-MM-DD` or [`NO_DATE`].
    pub key: String,
    pub name: String,
    pub count: usize,
    /// 0 a year or a tag, 1 a month, 2 a day.
    pub depth: usize,
    /// The row has rows under it that it can show.
    pub branch: bool,
    pub open: bool,
}

/// Every tag of the photos with how many photos carry it, in alphabetical order.
pub(super) fn tags<'a>(photos: impl Iterator<Item = &'a [String]>) -> Vec<Count> {
    let mut counts: BTreeMap<(String, String), usize> = BTreeMap::new();
    for tags in photos {
        let unique: BTreeSet<&String> = tags.iter().collect();
        for tag in unique {
            *counts.entry((tag.to_lowercase(), tag.clone())).or_default() += 1;
        }
    }
    counts
        .into_iter()
        .map(|((_, tag), count)| Count {
            key: tag.clone(),
            name: tag,
            count,
            depth: 0,
            branch: false,
            open: false,
        })
        .collect()
}

/// The date key of a photo's `YYYY-MM-DD HH:MM` date down to the day; [`NO_DATE`] when it has
/// none, or a date no calendar has, such as the `0000:00:00` some cameras write.
pub(super) fn day(date: &str) -> &str {
    let shaped = date.len() >= 10
        && date.bytes().take(10).enumerate().all(|(i, b)| {
            if i == 4 || i == 7 {
                b == b'-'
            } else {
                b.is_ascii_digit()
            }
        });
    let number = |range: std::ops::Range<usize>| date[range].parse::<u32>().unwrap_or(0);
    let valid = shaped
        && number(0..4) >= 1
        && (1..=12).contains(&number(5..7))
        && (1..=31).contains(&number(8..10));
    if valid { &date[..10] } else { NO_DATE }
}

/// Whether a photo's date falls under a key of the Dates list.
pub(super) fn under(date: &str, key: &str) -> bool {
    let day = day(date);
    if key == NO_DATE {
        day == NO_DATE
    } else {
        day.starts_with(key)
    }
}

/// Years with their photo counts; the months of open years and the days of open months follow
/// their parents. Photos without a date come last.
pub(super) fn dates<'a>(
    dates: impl Iterator<Item = &'a str>,
    open: &BTreeSet<String>,
) -> Vec<Count> {
    let mut days: BTreeMap<&str, usize> = BTreeMap::new();
    for date in dates {
        *days.entry(day(date)).or_default() += 1;
    }
    let mut levels: BTreeMap<String, usize> = BTreeMap::new();
    for (key, count) in &days {
        if *key == NO_DATE {
            continue;
        }
        for length in [4, 7, 10] {
            *levels.entry(key[..length].to_owned()).or_default() += count;
        }
    }
    let mut rows = Vec::new();
    for (key, count) in &levels {
        let depth = match key.len() {
            4 => 0,
            7 => 1,
            _ => 2,
        };
        let parent_open = match depth {
            0 => true,
            1 => open.contains(&key[..4]),
            _ => open.contains(&key[..4]) && open.contains(&key[..7]),
        };
        if parent_open {
            rows.push(Count {
                key: key.clone(),
                name: title(key),
                count: *count,
                depth,
                branch: depth < 2,
                open: open.contains(key),
            });
        }
    }
    if let Some(count) = days.get(NO_DATE) {
        rows.push(Count {
            key: NO_DATE.into(),
            name: title(NO_DATE),
            count: *count,
            depth: 0,
            branch: false,
            open: false,
        });
    }
    rows
}

/// How a date key reads: `2026`, `May 2026`, `3 May 2026`, `No date`.
pub(super) fn title(key: &str) -> String {
    let month = key
        .get(5..7)
        .and_then(|m| m.parse::<usize>().ok())
        .and_then(super::order::month_name);
    match (key.len(), month) {
        (4, _) => key.to_owned(),
        (7, Some(month)) => format!("{month} {}", &key[..4]),
        (10, Some(month)) => {
            let day = key[8..10].trim_start_matches('0');
            format!("{day} {month} {}", &key[..4])
        }
        _ => "No date".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_open_from_years_to_days() {
        let dates = [
            "2026-05-03 10:00",
            "2026-05-03 11:00",
            "2026-06-01 09:00",
            "2025-12-31 23:59",
            "",
            "junk",
        ];
        let shown = |open: &[&str]| {
            let open = open.iter().map(|k| (*k).to_owned()).collect();
            super::dates(dates.iter().copied(), &open)
                .into_iter()
                .map(|r| (r.name, r.count, r.depth))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            shown(&[]),
            [
                ("2025".into(), 1, 0),
                ("2026".into(), 3, 0),
                ("No date".into(), 2, 0)
            ]
        );
        assert_eq!(
            shown(&["2026", "2026-05"]),
            [
                ("2025".into(), 1, 0),
                ("2026".into(), 3, 0),
                ("May 2026".into(), 2, 1),
                ("3 May 2026".into(), 2, 2),
                ("June 2026".into(), 1, 1),
                ("No date".into(), 2, 0)
            ]
        );
        assert_eq!(
            shown(&["2026-05"]).len(),
            3,
            "a closed year hides its open months"
        );
        assert!(under("2026-05-03 10:00", "2026-05"));
        assert!(!under("2026-05-03 10:00", "2026-06"));
        assert!(under("junk", NO_DATE) && !under("2026-05-03 10:00", NO_DATE));
        assert_eq!(
            day("0000-00-00 00:00"),
            NO_DATE,
            "a camera's empty date is no date"
        );
        assert_eq!(day("2026-13-01 10:00"), NO_DATE);
        assert_eq!(
            day("2026-02-31 10:00"),
            "2026-02-31",
            "the day is not checked per month"
        );
    }

    #[test]
    fn tags_count_each_photo_once() {
        let photos = [
            vec!["Sea".to_owned(), "Sea".into(), "beach".into()],
            vec!["Sea".into()],
        ];
        let rows = tags(photos.iter().map(Vec::as_slice));
        let found: Vec<_> = rows.iter().map(|r| (r.name.as_str(), r.count)).collect();
        assert_eq!(found, [("beach", 1), ("Sea", 2)]);
    }
}
