//! The filters of the photo list beside the search text: a tag, a format, a shape, a range of
//! dates and a range of file sizes. They apply together; an empty field filters nothing.
use super::{Filters, Main, browse, catalogue::Item};
use crate::files;
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};

/// Bytes in a MiB, the unit of the file size column and of the filter bar.
const MIB: f64 = 1_048_576.0;

/// The formats the bar offers after "Any": every photo format Medley reads.
pub(super) fn show_formats(ui: &Main) {
    let mut offered: Vec<SharedString> = vec!["Any".into()];
    offered.extend(files::PHOTO_FORMATS.iter().map(|format| format.name.into()));
    ui.global::<Filters>()
        .set_formats(ModelRc::new(VecModel::from(offered)));
}

/// The shape a photo must have.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shape {
    Landscape,
    Portrait,
    Square,
}

/// What the filter bar holds, as text and choices.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Fields {
    /// The chosen tag; `None` for any.
    pub tag: Option<String>,
    /// 0 any, then the bar's formats from 1.
    pub format: i32,
    /// 0 any, 1 landscape, 2 portrait, 3 square.
    pub shape: i32,
    pub from: String,
    pub until: String,
    pub smallest: String,
    pub largest: String,
    /// Words of a scan's patient, study, series, kind or body part.
    pub scan: String,
}

/// The filter bar of the window, read as fields.
pub(super) fn fields(ui: &Main) -> Fields {
    let bar = ui.global::<Filters>();
    let tag = usize::try_from(bar.get_tag())
        .ok()
        .filter(|index| *index > 0)
        .and_then(|index| bar.get_tags().row_data(index))
        .map(|tag| tag.to_string());
    Fields {
        tag,
        format: bar.get_format(),
        shape: bar.get_shape(),
        from: bar.get_from().into(),
        until: bar.get_until().into(),
        smallest: bar.get_smallest().into(),
        largest: bar.get_largest().into(),
        scan: bar.get_scan().into(),
    }
}

/// Offers "Any" and the tags of the listed photos, and keeps the chosen tag chosen while it
/// exists.
pub(super) fn show_tags(ui: &Main, tags: &[String]) {
    let chosen = fields(ui).tag;
    let bar = ui.global::<Filters>();
    let mut offered: Vec<SharedString> = vec!["Any".into()];
    offered.extend(tags.iter().map(|tag| SharedString::from(tag.as_str())));
    // A tag that happens to be called "Any" is still a tag: the search starts after the choice.
    let index = chosen
        .and_then(|tag| {
            offered
                .iter()
                .skip(1)
                .position(|offer| offer.as_str() == tag)
        })
        .map_or(0, |position| position + 1);
    bar.set_tags(ModelRc::new(VecModel::from(offered)));
    bar.set_tag(i32::try_from(index).unwrap_or(0));
}

/// The filters in force.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Filter {
    tag: Option<String>,
    /// The chosen format.
    format: Option<&'static files::PhotoFormat>,
    shape: Option<Shape>,
    /// Date keys `YYYY`, `YYYY-MM` or `YYYY-MM-DD`: a photo's day must not come before `from`,
    /// and its year, month or day must not come after `until`.
    from: Option<String>,
    until: Option<String>,
    /// File sizes in bytes.
    smallest: Option<u64>,
    largest: Option<u64>,
    /// Lowercase words that what a scan belongs to must say.
    scan: Option<String>,
}

impl Filter {
    /// The filters the fields ask for, and what could not be read in them. A field that cannot be
    /// read filters nothing.
    pub fn read(fields: &Fields) -> (Self, Option<String>) {
        let (from, until) = (date_key(&fields.from), date_key(&fields.until));
        let (smallest, largest) = (bytes(&fields.smallest), bytes(&fields.largest));
        let mut problems = Vec::new();
        if from.is_err() || until.is_err() {
            problems.push("Dates read 2024, 2024-05 or 2024-05-31.");
        }
        if smallest.is_err() || largest.is_err() {
            problems.push("Sizes are numbers of MiB, such as 0.5 or 20.");
        }
        let filter = Self {
            tag: fields.tag.clone(),
            format: usize::try_from(fields.format)
                .ok()
                .and_then(|index| index.checked_sub(1))
                .and_then(|index| files::PHOTO_FORMATS.get(index)),
            shape: match fields.shape {
                1 => Some(Shape::Landscape),
                2 => Some(Shape::Portrait),
                3 => Some(Shape::Square),
                _ => None,
            },
            from: from.unwrap_or_default(),
            until: until.unwrap_or_default(),
            smallest: smallest.unwrap_or_default(),
            largest: largest.unwrap_or_default(),
            scan: Some(fields.scan.trim().to_lowercase()).filter(|words| !words.is_empty()),
        };
        (filter, (!problems.is_empty()).then(|| problems.join(" ")))
    }

    /// Whether the photo passes every filter. A photo whose date, size or pixel size is not known
    /// yet passes no filter that needs it.
    pub fn admits(&self, item: &Item) -> bool {
        self.tag.as_ref().is_none_or(|tag| item.tags.contains(tag))
            && self
                .format
                .is_none_or(|format| files::photo_format(&item.row.format) == Some(format))
            && self.shape.is_none_or(|shape| fits(shape, item.pixels))
            && self.dates_admit(&item.date)
            && self.sizes_admit(item)
            && self
                .scan
                .as_deref()
                .is_none_or(|words| belongs(item, words))
    }

    fn dates_admit(&self, date: &str) -> bool {
        if self.from.is_none() && self.until.is_none() {
            return true;
        }
        let day = browse::day(date);
        day != browse::NO_DATE
            && self.from.as_deref().is_none_or(|from| day >= from)
            && self
                .until
                .as_deref()
                .is_none_or(|until| day.get(..until.len()).is_some_and(|start| start <= until))
    }

    fn sizes_admit(&self, item: &Item) -> bool {
        if self.smallest.is_none() && self.largest.is_none() {
            return true;
        }
        item.known
            && self
                .smallest
                .is_none_or(|smallest| item.size_bytes >= smallest)
            && self
                .largest
                .is_none_or(|largest| item.size_bytes <= largest)
    }

    /// Whether a filter needs facts that arrive after the listing.
    pub fn uses_facts(&self) -> bool {
        self.shape.is_some()
            || self.from.is_some()
            || self.until.is_some()
            || self.smallest.is_some()
            || self.largest.is_some()
            || self.scan.is_some()
    }

    /// Whether a filter needs the pixel size.
    pub fn uses_pixels(&self) -> bool {
        self.shape.is_some()
    }
}

#[cfg(feature = "medical")]
fn belongs(item: &Item, words: &str) -> bool {
    super::scans::says(item, words)
}
#[cfg(not(feature = "medical"))]
fn belongs(_: &Item, _: &str) -> bool {
    false
}

/// Whether a known, non-empty pixel size has the shape.
fn fits(shape: Shape, pixels: Option<(u32, u32)>) -> bool {
    let Some((width, height)) = pixels.filter(|(w, h)| *w > 0 && *h > 0) else {
        return false;
    };
    match shape {
        Shape::Landscape => width > height,
        Shape::Portrait => width < height,
        Shape::Square => width == height,
    }
}

/// A date field as a key: `2024`, `2024-05` or `2024-05-31`; dots and slashes may stand for the
/// dashes. Empty gives `None`.
fn date_key(text: &str) -> Result<Option<String>, ()> {
    let text = text.trim().replace(['.', '/'], "-");
    if text.is_empty() {
        return Ok(None);
    }
    let parts: Vec<&str> = text.split('-').collect();
    let number = |part: &str, digits: usize, range: std::ops::RangeInclusive<u32>| {
        (part.len() == digits && part.bytes().all(|b| b.is_ascii_digit()))
            .then(|| part.parse::<u32>().ok())
            .flatten()
            .filter(|value| range.contains(value))
            .ok_or(())
    };
    match parts.as_slice() {
        [year] => number(year, 4, 1..=9999).map(|_| ()),
        [year, month] => number(year, 4, 1..=9999)
            .and(number(month, 2, 1..=12))
            .map(|_| ()),
        [year, month, day] => number(year, 4, 1..=9999)
            .and(number(month, 2, 1..=12))
            .and(number(day, 2, 1..=31))
            .map(|_| ()),
        _ => Err(()),
    }?;
    Ok(Some(text))
}

/// A size field in MiB as bytes; a comma may stand for the decimal point. Empty gives `None`.
fn bytes(text: &str) -> Result<Option<u64>, ()> {
    let text = text.trim().replace(',', ".");
    if text.is_empty() {
        return Ok(None);
    }
    let value: f64 = text.parse().map_err(|_| ())?;
    if !value.is_finite() || value < 0.0 {
        return Err(());
    }
    // Sizes beyond any file still compare correctly as the largest number.
    Ok(Some((value * MIB).round().min(u64::MAX as f64) as u64))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn photo(name: &str, date: &str, bytes: u64, pixels: Option<(u32, u32)>) -> Item {
        let mut item = Item::new(name.into());
        item.date = date.into();
        item.size_bytes = bytes;
        item.pixels = pixels;
        item.known = true;
        item
    }

    fn filter(fields: Fields) -> Filter {
        let (filter, problem) = Filter::read(&fields);
        assert_eq!(problem, None);
        filter
    }

    #[test]
    fn every_filter_narrows_and_they_combine() {
        let mut beach = photo(
            "/p/beach.jpg",
            "2024-05-31 10:00",
            3 << 20,
            Some((400, 300)),
        );
        beach.tags = vec!["Sea".into()];
        let hill = photo("/p/hill.PNG", "2025-01-02 09:00", 1 << 20, Some((300, 400)));
        let none = photo("/p/none.webp", "", 10 << 20, Some((200, 200)));
        assert!(
            Filter::default().admits(&beach),
            "no filter admits every photo"
        );
        let tagged = filter(Fields {
            tag: Some("Sea".into()),
            ..Fields::default()
        });
        assert!(tagged.admits(&beach) && !tagged.admits(&hill));
        let png = filter(Fields {
            format: 2,
            ..Fields::default()
        });
        assert!(png.admits(&hill) && !png.admits(&beach));
        let square = filter(Fields {
            shape: 3,
            ..Fields::default()
        });
        assert!(square.admits(&none) && !square.admits(&hill));
        let spring = filter(Fields {
            from: "2024-05".into(),
            until: "2024".into(),
            ..Fields::default()
        });
        assert!(spring.admits(&beach), "the whole of May and of 2024 count");
        assert!(
            !spring.admits(&hill) && !spring.admits(&none),
            "no date passes no date filter"
        );
        let sizes = filter(Fields {
            smallest: "2".into(),
            largest: "5,5".into(),
            ..Fields::default()
        });
        assert!(sizes.admits(&beach) && !sizes.admits(&hill) && !sizes.admits(&none));
        let both = filter(Fields {
            format: 1,
            smallest: "4".into(),
            ..Fields::default()
        });
        assert!(!both.admits(&beach), "filters apply together");
        assert!(sizes.uses_facts() && !sizes.uses_pixels() && square.uses_pixels());
        assert!(!tagged.uses_facts() && !png.uses_facts());
    }

    #[test]
    fn facts_still_to_come_pass_no_filter_that_needs_them() {
        let mut waiting = Item::new("/p/new.jpg".into());
        assert!(!waiting.known);
        let sizes = filter(Fields {
            largest: "100".into(),
            ..Fields::default()
        });
        assert!(!sizes.admits(&waiting));
        waiting.pixels = Some((0, 10));
        let landscape = filter(Fields {
            shape: 1,
            ..Fields::default()
        });
        assert!(!landscape.admits(&waiting), "a zero side is no size");
    }

    #[test]
    fn fields_that_cannot_be_read_filter_nothing_and_say_why() {
        let (odd, problem) = Filter::read(&Fields {
            from: "May".into(),
            until: "2024-13".into(),
            smallest: "-1".into(),
            ..Fields::default()
        });
        assert_eq!(odd, Filter::default());
        assert_eq!(
            problem.as_deref(),
            Some(
                "Dates read 2024, 2024-05 or 2024-05-31. Sizes are numbers of MiB, such as 0.5 or 20."
            )
        );
        let reads = |fields: Fields| Filter::read(&fields).1.is_none();
        let date = |text: &str| Fields {
            from: text.into(),
            ..Fields::default()
        };
        let size = |text: &str| Fields {
            largest: text.into(),
            ..Fields::default()
        };
        assert!(reads(date("2024/05/31")) && reads(date(" 2024.05 ")));
        assert!(!reads(date("24-05")) && !reads(date("2024-05-32")));
        assert!(reads(size("0.5")) && reads(size("")) && !reads(size("inf")));
        let day = photo("/p/a.jpg", "2024-05-30 10:00", 1, None);
        assert!(
            !filter(date("2024/05/31")).admits(&day),
            "slashes stand for dashes"
        );
        let half = photo("/p/b.jpg", "", 524_288, None);
        assert!(filter(size("0,5")).admits(&half) && !filter(size("0.4")).admits(&half));
    }
}
