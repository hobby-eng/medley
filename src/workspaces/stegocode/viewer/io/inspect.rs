//! The facts of listed photos read from their headers, and the facts the details panel shows
//! for the selected photo.
use super::{Facts, Inspection};
use crate::media::{clean, container, exif, header};
use std::{
    io::{BufReader, Seek, SeekFrom},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

/// What the list shows and sorts by, read without decoding: the file size, the date taken (else
/// the last change), the last change and the upright pixel size. A file that cannot be read gives
/// what is known.
pub(super) fn facts(path: PathBuf) -> Facts {
    let mut options = std::fs::OpenOptions::new();
    options
        .read(true)
        .custom_flags(libc::O_CLOEXEC | libc::O_NONBLOCK);
    let file = options
        .open(&path)
        .ok()
        .filter(|file| file.metadata().is_ok_and(|info| info.is_file()));
    let changed = modified(&path).unwrap_or_default();
    let Some(file) = file else {
        return Facts {
            date: changed.clone(),
            modified: changed,
            path,
            bytes: None,
            dims: None,
        };
    };
    let bytes = file.metadata().ok().map(|info| info.len());
    let mut reader = BufReader::new(file);
    let found = header::read(&mut reader);
    let camera = found.exif.as_deref().and_then(exif::parse);
    let size = found.size.or_else(|| other_size(reader));
    let turned = camera
        .as_ref()
        .and_then(|e| e.orientation)
        .is_some_and(|o| (5..=8).contains(&o));
    Facts {
        date: camera
            .and_then(|e| e.taken)
            .map(|taken| exif::date(&taken))
            .unwrap_or_else(|| changed.clone()),
        modified: changed,
        dims: size.map(|(w, h)| if turned { (h, w) } else { (w, h) }),
        bytes,
        path,
    }
}

/// The pixel size of a WebP, GIF, BMP or TIFF file from its header. JPEG is left out: the image
/// crate reads a whole JPEG file before it reports the size.
fn other_size(mut reader: BufReader<std::fs::File>) -> Option<(u32, u32)> {
    reader.seek(SeekFrom::Start(0)).ok()?;
    let reader = image::ImageReader::new(reader).with_guessed_format().ok()?;
    if reader.format() == Some(image::ImageFormat::Jpeg) {
        return None;
    }
    reader.into_dimensions().ok()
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
