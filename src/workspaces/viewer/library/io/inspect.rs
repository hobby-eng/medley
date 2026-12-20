//! The facts of listed photos read from their headers, and the facts the details panel shows
//! for the selected photo.
use super::Inspection;
use crate::media::{clean, container};
use std::path::Path;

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
    let mut facts = crate::media::listing::camera_facts(path, bytes);
    let survey = clean::survey(bytes).unwrap_or_default();
    let properties = super::properties::lines(path, bytes, pixels, &facts, survey.profile);
    if let Some(changed) = crate::media::listing::modified(path) {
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
