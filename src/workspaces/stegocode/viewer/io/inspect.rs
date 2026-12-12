//! Thumbnails with their dates, and the facts the details panel shows for the selected photo.
use super::{
    AtomicU64, Event, Inspection, MAX_IMAGES, Ordering, Thumb, decode_bytes, mpsc, pixels, send,
};
use crate::files;
use crate::media::{clean, container, exif};
use std::{
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

pub(super) fn load_files(
    g: u64,
    paths: Vec<PathBuf>,
    events: &mpsc::Sender<Event>,
    scan: &AtomicU64,
) -> Result<(), String> {
    for path in paths.into_iter().take(MAX_IMAGES) {
        if scan.load(Ordering::Relaxed) != g {
            break;
        }
        let result = files::read_preview(&path).and_then(|bytes| {
            let image = decode_bytes(&bytes)?;
            let format = path
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("Image")
                .to_uppercase();
            let thumb = Thumb {
                dims: format!("{} × {}", image.width(), image.height()),
                size: files::size_text(bytes.len() as u64),
                format,
                pixels: pixels(&image, 480, 300),
                size_bytes: bytes.len() as u64,
                date: date(&path, &bytes),
                path: path.clone(),
            };
            send(events, Event::Photo(g, Box::new(thumb)))
        });
        if let Err(error) = result {
            send(events, Event::Failed(g, path, error))?;
        }
    }
    Ok(())
}

/// When the photo was taken, else when the file last changed.
fn date(path: &Path, bytes: &[u8]) -> String {
    container::exif_block(bytes)
        .and_then(exif::parse)
        .and_then(|e| e.taken)
        .map(|taken| exif::date(&taken))
        .or_else(|| modified(path))
        .unwrap_or_default()
}

/// The file's last change in UTC: `YYYY-MM-DD HH:MM`.
fn modified(path: &Path) -> Option<String> {
    let time = std::fs::metadata(path).ok()?.modified().ok()?;
    utc_text(time)
}

/// A moment as UTC date and time.
fn utc_text(time: SystemTime) -> Option<String> {
    let seconds = time.duration_since(UNIX_EPOCH).ok()?.as_secs();
    let days = i64::try_from(seconds / 86_400).ok()?;
    let (year, month, day) = civil(days);
    let minutes = seconds % 86_400 / 60;
    Some(format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}",
        minutes / 60,
        minutes % 60
    ))
}

/// Year, month and day of a day count since 1970-01-01, in the proleptic Gregorian calendar.
fn civil(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted + 2) / 5 + 1;
    let month = if shifted < 10 {
        shifted + 3
    } else {
        shifted - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// Camera facts, the file's last change and the metadata the clean dialog lists.
pub(super) fn inspect(path: &Path, bytes: &[u8]) -> Inspection {
    let mut facts = container::exif_block(bytes)
        .and_then(exif::parse)
        .map(|e| e.facts())
        .unwrap_or_default();
    if let Some(changed) = modified(path) {
        facts.push(("Modified".into(), format!("{changed} UTC")));
    }
    Inspection {
        facts,
        survey: clean::survey(bytes).unwrap_or_default(),
        cleanable: container::is_jpeg(bytes) || container::is_png(bytes),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn dates_follow_the_calendar() {
        assert_eq!(civil(0), (1970, 1, 1));
        assert_eq!(civil(19_723), (2024, 1, 1));
        assert_eq!(civil(19_782), (2024, 2, 29));
        assert_eq!(civil(-1), (1969, 12, 31));
        let moment = UNIX_EPOCH + Duration::from_secs(19_723 * 86_400 + 14 * 3600 + 3 * 60 + 59);
        assert_eq!(utc_text(moment).as_deref(), Some("2024-01-01 14:03"));
    }
}
