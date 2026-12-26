//! A photo put in place of its own file: what such a save refuses, what it keeps, and the file as
//! it was going to the trash. The editor's Save and the batch's go this one way.
use crate::files;
use crate::media::container;
use crate::workspaces::viewer::library::io::{Stamp, stamp_of, thumbnails};
use image::DynamicImage;
use std::path::Path;

/// Why `image`, made of the file at `path` whose bytes were `bytes`, cannot take the file's place,
/// or `None`: only a JPEG or a PNG, whose camera data a save keeps, a still one of 8 bits a
/// channel, and a JPEG only while nothing in it was made see-through, which JPEG cannot hold.
/// Each says how it is saved instead: `instead` is that button's name.
pub(in super::super) fn refuses(
    path: &Path,
    bytes: &[u8],
    image: &DynamicImage,
    instead: &str,
) -> Option<String> {
    let name = files::label(path);
    let extension = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let jpeg = files::same_type("jpg").contains(&extension.as_str()) && container::is_jpeg(bytes);
    let png = extension == "png" && container::is_png(bytes);
    if !jpeg && !png {
        return Some(format!(
            "Save writes over JPEG and PNG photos, whose camera data it keeps; {name} is \
             neither, so {instead} writes it as a new file."
        ));
    }
    if png {
        let Ok((chunks, _)) = container::png_chunks(bytes) else {
            return Some(format!(
                "{name} does not read whole as a PNG, so it was not replaced."
            ));
        };
        if chunks.iter().any(|c| &c.kind == b"acTL") {
            return Some(format!(
                "{name} is animated; Save would keep only its first frame, so {instead} writes \
                 it as a new file."
            ));
        }
        if chunks
            .first()
            .is_some_and(|c| &c.kind == b"IHDR" && c.data.get(8) == Some(&16))
        {
            return Some(format!(
                "{name} keeps 16 bits a channel, more than Save writes, so {instead} writes it \
                 as a new file."
            ));
        }
    }
    (jpeg && see_through(image)).then(|| {
        format!(
            "Part of {name} is now see-through, which a JPEG cannot hold; {instead} writes it as \
             a PNG."
        )
    })
}

/// Whether any of the picture is not opaque.
pub(in super::super) fn see_through(image: &DynamicImage) -> bool {
    image.color().has_alpha() && image.to_rgba8().pixels().any(|p| p.0[3] < 255)
}

/// Puts `bytes` in the place of the photo at `path`, the photo itself going away by `trash`, unless
/// it changed on disk since it was read, when it was as `stamp` says. Nothing is written while
/// StegoCode is open, and `still` may refuse once it is closed.
pub(in super::super) fn replace(
    path: &Path,
    stamp: Option<&Stamp>,
    bytes: &[u8],
    trash: fn(&Path) -> Result<(), String>,
    still: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    // Of a camera raw file, a HEIF or a font the bytes here are a picture made of it.
    if !crate::media::picture::is_own(path) {
        return Err(format!(
            "{} is not a file Medley can write in place; save a copy instead.",
            files::label(path)
        ));
    }
    thumbnails::wait_while_held();
    still()?;
    if stamp.is_none() || stamp_of(path).as_ref() != stamp {
        return Err(format!(
            "{} changed on disk since it was opened, so it was not replaced; open it again, or \
             save a copy.",
            files::label(path)
        ));
    }
    files::replace_via_trash(path, bytes, trash)
}

/// The namespaces of XMP that describe data a save does not keep, or edits it would make
/// again: a phone's motion photo and its container, an HDR gain map, Camera Raw's settings and
/// an extended packet in further segments.
const STALE_XMP: [&str; 5] = [
    "http://ns.google.com/photos/1.0/camera/",
    "http://ns.google.com/photos/1.0/container/",
    "http://ns.adobe.com/hdr-gain-map/",
    "http://ns.adobe.com/camera-raw-settings/",
    "HasExtendedXMP",
];

/// The XMP of the file whose bytes these are, as Save keeps it (`kept`).
pub(in super::super) fn own_xmp(bytes: &[u8]) -> Option<String> {
    crate::media::annotate::own_xmp(bytes).and_then(|packet| kept(&packet))
}

/// A file's own XMP as Save keeps it: its orientation, if it names one, set upright; none when it
/// describes data the save drops, or when its form is not one Medley follows, so the orientation
/// could not be set.
pub(super) fn kept(packet: &str) -> Option<String> {
    if STALE_XMP.iter().any(|name| packet.contains(name)) {
        return None;
    }
    let turned: Vec<_> = crate::media::xmp_list::properties(packet)?
        .into_iter()
        .filter(|p| p.path.ends_with("tiff:Orientation") && p.value != "1")
        .map(|p| (p.at, "1".to_owned()))
        .collect();
    Some(crate::media::xmp_list::with_values(packet, &turned))
}
