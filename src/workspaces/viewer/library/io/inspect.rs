//! The facts of listed photos read from their headers, and the facts the details panel shows
//! for the selected photo.
use super::{Facts, Inspection};
use crate::files;
use crate::media::{clean, container, exif, header};
use std::{
    io::{BufReader, Seek, SeekFrom},
    path::{Path, PathBuf},
};

/// What the list shows and sorts by, read without decoding: the file size, the date taken (else
/// the last change), the last change and the upright pixel size. A file that cannot be read gives
/// what is known.
pub(super) fn facts(path: PathBuf) -> Facts {
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    // A FIFO named like a photo must not block the facts thread.
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_CLOEXEC | libc::O_NONBLOCK);
    }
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
            position: None,
            labels: None,
        };
    };
    let bytes = file.metadata().ok().map(|info| info.len());
    let mut reader = BufReader::new(file);
    // A camera raw file's or a HEIF picture's facts come from the file itself.
    let (camera, size) = if let Some(facts) = crate::media::picture::facts(&path) {
        (facts.exif, facts.size)
    } else {
        let found = header::read(&mut reader);
        (
            found.exif.as_deref().and_then(exif::parse),
            found.size.or_else(|| other_size(reader)),
        )
    };
    let turned = camera
        .as_ref()
        .and_then(|e| e.orientation)
        .is_some_and(|o| (5..=8).contains(&o));
    Facts {
        position: camera.as_ref().and_then(|e| e.position),
        date: camera
            .and_then(|e| e.taken)
            .map(|taken| exif::date(&taken))
            .unwrap_or_else(|| changed.clone()),
        modified: changed,
        dims: size.map(|(w, h)| if turned { (h, w) } else { (w, h) }),
        bytes,
        labels: crate::media::xmp::read_found(&path),
        path,
    }
}

/// The pixel size of a photo other than a JPEG from its header. JPEG is left out: the image
/// crate reads a whole JPEG file before it reports the size.
fn other_size(mut reader: BufReader<std::fs::File>) -> Option<(u32, u32)> {
    reader.seek(SeekFrom::Start(0)).ok()?;
    // Photoshop's size stands in its first bytes.
    if let Some(size) = std::io::BufRead::fill_buf(&mut reader)
        .ok()
        .and_then(crate::media::psd::size)
    {
        return Some(size);
    }
    let reader = crate::media::picture::reader(reader).ok()?;
    if reader.format() == Some(image::ImageFormat::Jpeg) {
        return None;
    }
    reader.into_dimensions().ok()
}

/// The file's last change in UTC: `YYYY-MM-DD HH:MM`.
fn modified(path: &Path) -> Option<String> {
    let time = std::fs::metadata(path).ok()?.modified().ok()?;
    files::utc_text(time)
}

/// The facts Photo details always shows, the place among them, as it matters before a photo is
/// shared; the camera's settings and the rest fold away.
const FIRST: [&str; 10] = [
    "Taken",
    "Camera make",
    "Camera model",
    "GPS latitude",
    "GPS longitude",
    "GPS",
    "Artist",
    "Copyright",
    "Comment",
    "Modified",
];

/// Camera facts, the file's last change, the metadata the clean dialog lists and every fact of
/// Properties, for the photo at `path` with its bytes and its decoded pixel size.
pub(super) fn inspect(path: &Path, bytes: &[u8], pixels: (u32, u32)) -> Inspection {
    // A camera raw file shows its preview, a HEIF picture what FFmpeg made of it: the camera's
    // facts come from the file, and its metadata is not cleaned.
    let own = crate::media::picture::is_own(path);
    let exif = match crate::media::picture::facts(path) {
        Some(facts) => facts.exif,
        None => container::exif_block(bytes).and_then(exif::parse),
    };
    let comment = container::jpeg_comment(bytes);
    let mut facts = exif
        .as_ref()
        .map(|e| e.facts(comment.as_deref()))
        .unwrap_or_default();
    if exif.is_none()
        && let Some(comment) = &comment
    {
        facts.push(("Comment".into(), comment.clone()));
    }
    let survey = clean::survey(bytes).unwrap_or_default();
    let properties = super::properties::lines(path, bytes, pixels, &facts, survey.profile);
    if let Some(changed) = modified(path) {
        facts.push(("Modified".into(), format!("{changed} UTC")));
    }
    let (facts, more) = facts
        .into_iter()
        .partition(|(label, _)| FIRST.contains(&label.as_str()));
    Inspection {
        facts,
        more,
        survey,
        cleanable: own && (container::is_jpeg(bytes) || container::is_png(bytes)),
        jpeg: own && container::is_jpeg(bytes),
        properties,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_facts_are_names_the_camera_data_gives() {
        // Each name of `FIRST` is one that `exif` or `inspect` writes, so a renamed fact cannot
        // fold away unseen.
        let known = include_str!("../../../../media/exif.rs");
        for name in FIRST {
            assert!(
                known.contains(&format!("\"{name}\"")) || ["Comment", "Modified"].contains(&name),
                "{name} is no fact's name"
            );
        }
    }
}
