//! Metadata removal that copies the image data unchanged, so the photo loses no quality. A JPEG
//! keeps its tables, frame and scans; a PNG keeps its image chunks.

use super::container::{self, Part};
use super::exif;

/// What a file holds besides its pixels.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Survey {
    /// Descriptions with sizes, one per kind, in the order first found.
    pub found: Vec<String>,
    /// The EXIF orientation when it turns or mirrors the photo.
    pub orientation: Option<u16>,
    /// True when the file has a colour profile.
    pub profile: bool,
}

/// What cleaning keeps.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Keep {
    /// The ICC colour profile, so colours stay as they were.
    pub profile: bool,
    /// The orientation tag alone, so the photo stays upright.
    pub orientation: bool,
}

/// Kinds of metadata, with the label the window shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Image,
    Jfif,
    Exif,
    Xmp,
    Profile,
    Pictures,
    Photoshop,
    Adobe,
    Comment,
    Text,
    Time,
    Other,
    Trailer,
}

impl Kind {
    fn label(self) -> Option<&'static str> {
        Some(match self {
            Kind::Exif => "Camera data (EXIF)",
            Kind::Xmp => "Editing and description data (XMP)",
            Kind::Profile => "Colour profile (ICC)",
            Kind::Pictures => "Multi-picture index (MPF)",
            Kind::Photoshop => "Photoshop and IPTC data",
            Kind::Comment => "Comment",
            Kind::Text => "Text notes",
            Kind::Time => "Last-changed time",
            Kind::Other => "Other application data",
            Kind::Trailer => "Data after the end of the image",
            Kind::Jfif => "Thumbnail in the JFIF header",
            Kind::Image | Kind::Adobe => return None,
        })
    }
}

/// The kind of a JPEG marker segment.
fn jpeg_kind(marker: u8, payload: &[u8]) -> Kind {
    match marker {
        0xE0 if payload.starts_with(b"JFIF\0") => Kind::Jfif,
        0xE1 if payload.starts_with(b"Exif\0\0") => Kind::Exif,
        0xE1 if payload.starts_with(b"http://ns.adobe.com/x") => Kind::Xmp,
        0xE2 if payload.starts_with(b"ICC_PROFILE\0") => Kind::Profile,
        0xE2 if payload.starts_with(b"MPF\0") => Kind::Pictures,
        0xED if payload.starts_with(b"Photoshop 3.0\0") => Kind::Photoshop,
        0xEE if payload.starts_with(b"Adobe") => Kind::Adobe,
        0xE0..=0xEF => Kind::Other,
        0xFE => Kind::Comment,
        _ => Kind::Image,
    }
}

/// The kind of a PNG chunk; image and display chunks count as image.
fn png_kind(kind: &[u8; 4]) -> Kind {
    match kind {
        b"IHDR" | b"PLTE" | b"IDAT" | b"IEND" | b"tRNS" | b"gAMA" | b"cHRM" | b"sRGB" | b"sBIT"
        | b"pHYs" | b"bKGD" | b"cICP" | b"mDCv" | b"cLLi" | b"acTL" | b"fcTL" | b"fdAT" => {
            Kind::Image
        }
        b"iCCP" => Kind::Profile,
        b"eXIf" => Kind::Exif,
        b"tEXt" | b"zTXt" | b"iTXt" => Kind::Text,
        b"tIME" => Kind::Time,
        _ => Kind::Other,
    }
}

/// True when a JFIF header carries a thumbnail after its 14 fixed bytes.
fn jfif_thumbnail(payload: &[u8]) -> bool {
    payload.len() > 14
}

/// Lists the metadata of a JPEG or PNG file.
pub fn survey(bytes: &[u8]) -> Result<Survey, String> {
    let mut found: Vec<(Kind, usize)> = Vec::new();
    let mut note = |kind: Kind, size: usize| match found.iter_mut().find(|(k, _)| *k == kind) {
        Some((_, total)) => *total += size,
        None => found.push((kind, size)),
    };
    if container::is_jpeg(bytes) {
        for part in container::jpeg_parts(bytes)? {
            match part {
                Part::Segment {
                    marker,
                    payload,
                    raw,
                } => match jpeg_kind(marker, payload) {
                    Kind::Jfif if !jfif_thumbnail(payload) => {}
                    kind => note(kind, raw.len()),
                },
                Part::Trailer(rest) => note(Kind::Trailer, rest.len()),
                _ => {}
            }
        }
    } else if container::is_png(bytes) {
        let (chunks, rest) = container::png_chunks(bytes)?;
        for chunk in chunks {
            note(png_kind(&chunk.kind), chunk.raw.len());
        }
        if !rest.is_empty() {
            note(Kind::Trailer, rest.len());
        }
    } else {
        return Err("Metadata can be removed from JPEG and PNG files only.".into());
    }
    let exif = container::exif_block(bytes).and_then(exif::parse);
    let mut lines = Vec::new();
    for (kind, size) in &found {
        if let Some(label) = kind.label() {
            lines.push(format!("{label} · {}", size_text(*size)));
        }
        if *kind == Kind::Exif && exif.as_ref().is_some_and(|e| e.gps) {
            lines.push("GPS position, inside the camera data".into());
        }
    }
    Ok(Survey {
        found: lines,
        orientation: exif.and_then(|e| e.orientation).filter(|value| *value != 1),
        profile: found.iter().any(|(kind, _)| *kind == Kind::Profile),
    })
}

/// A size as people read it.
fn size_text(bytes: usize) -> String {
    if bytes >= 1 << 20 {
        format!("{:.1} MiB", bytes as f64 / 1_048_576.0)
    } else if bytes >= 1024 {
        format!("{:.1} KiB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

/// A copy of the file without its metadata. Image data is copied byte for byte.
pub fn clean(bytes: &[u8], keep: Keep) -> Result<Vec<u8>, String> {
    let orientation = if keep.orientation {
        container::exif_block(bytes)
            .and_then(exif::parse)
            .and_then(|e| e.orientation)
            .filter(|value| *value != 1)
    } else {
        None
    };
    if container::is_jpeg(bytes) {
        clean_jpeg(bytes, keep, orientation)
    } else if container::is_png(bytes) {
        clean_png(bytes, keep, orientation)
    } else {
        Err("Metadata can be removed from JPEG and PNG files only.".into())
    }
}

fn clean_jpeg(bytes: &[u8], keep: Keep, orientation: Option<u16>) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(bytes.len());
    out.extend_from_slice(&[0xFF, 0xD8]);
    let mut tag = orientation.map(orientation_segment);
    for part in container::jpeg_parts(bytes)? {
        match part {
            Part::Segment {
                marker,
                payload,
                raw,
            } => match jpeg_kind(marker, payload) {
                Kind::Jfif => {
                    out.extend_from_slice(&[0xFF, 0xE0, 0x00, 0x10]);
                    out.extend_from_slice(payload.get(..12).ok_or("A JFIF header is too short.")?);
                    out.extend_from_slice(&[0, 0]);
                    // The orientation tag goes straight after the JFIF header.
                    if let Some(segment) = tag.take() {
                        out.extend(segment);
                    }
                }
                Kind::Image | Kind::Adobe => {
                    if let Some(segment) = tag.take() {
                        out.extend(segment);
                    }
                    out.extend_from_slice(raw);
                }
                Kind::Profile if keep.profile => out.extend_from_slice(raw),
                _ => {}
            },
            Part::Scan(raw) | Part::Standalone(raw) | Part::End(raw) => out.extend_from_slice(raw),
            Part::Trailer(_) => {}
        }
    }
    Ok(out)
}

fn clean_png(bytes: &[u8], keep: Keep, orientation: Option<u16>) -> Result<Vec<u8>, String> {
    let (chunks, _) = container::png_chunks(bytes)?;
    let mut out = Vec::with_capacity(bytes.len());
    out.extend_from_slice(&container::PNG_SIGNATURE);
    let mut tag = match orientation {
        Some(value) => Some(container::png_chunk(b"eXIf", &orientation_tiff(value))?),
        None => None,
    };
    for chunk in chunks {
        if &chunk.kind == b"IDAT"
            && let Some(extra) = tag.take()
        {
            out.extend(extra);
        }
        match png_kind(&chunk.kind) {
            Kind::Image => out.extend_from_slice(chunk.raw),
            Kind::Profile if keep.profile => out.extend_from_slice(chunk.raw),
            _ => {}
        }
    }
    Ok(out)
}

/// A TIFF block with one tag: the orientation.
fn orientation_tiff(value: u16) -> Vec<u8> {
    let mut tiff = b"MM\0\x2A\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01".to_vec();
    tiff.extend_from_slice(&value.to_be_bytes());
    tiff.extend_from_slice(&[0, 0, 0, 0, 0, 0]);
    tiff
}

/// A JPEG APP1 segment with only the orientation tag.
fn orientation_segment(value: u16) -> Vec<u8> {
    let tiff = orientation_tiff(value);
    let length = u16::try_from(tiff.len() + 8).unwrap_or(u16::MAX);
    let mut segment = vec![0xFF, 0xE1];
    segment.extend_from_slice(&length.to_be_bytes());
    segment.extend_from_slice(b"Exif\0\0");
    segment.extend(tiff);
    segment
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::exif::tests::{Value, short, text, tiff};
    use image::{DynamicImage, ImageFormat, Rgb, RgbImage};
    use std::io::Cursor;

    fn encoded(format: ImageFormat) -> Vec<u8> {
        let image = DynamicImage::ImageRgb8(RgbImage::from_fn(32, 16, |x, y| {
            Rgb([(x * 8) as u8, (y * 16) as u8, 77])
        }));
        let mut bytes = Cursor::new(Vec::new());
        image.write_to(&mut bytes, format).unwrap();
        bytes.into_inner()
    }

    fn segment(marker: u8, payload: &[u8]) -> Vec<u8> {
        let mut out = vec![0xFF, marker];
        out.extend(((payload.len() + 2) as u16).to_be_bytes());
        out.extend(payload);
        out
    }

    /// A JPEG with camera data, GPS, a profile, a comment and a trailer added after SOI.
    fn tagged_jpeg() -> Vec<u8> {
        let plain = encoded(ImageFormat::Jpeg);
        let exif = tiff(&[
            vec![
                (0x010F, text("Maker")),
                (0x0112, short(6)),
                (0x8825, Value::Link(1)),
            ],
            vec![(1, text("N"))],
        ]);
        let mut file = plain[..2].to_vec();
        file.extend(segment(0xE1, &[b"Exif\0\0".as_slice(), &exif].concat()));
        file.extend(segment(0xE2, b"ICC_PROFILE\0\x01\x01profile"));
        file.extend(segment(0xFE, b"a private comment"));
        file.extend(&plain[2..]);
        file.extend(b"trailing video");
        file
    }

    fn scans(bytes: &[u8]) -> Vec<Vec<u8>> {
        container::jpeg_parts(bytes)
            .unwrap()
            .into_iter()
            .filter_map(|part| match part {
                Part::Scan(raw) => Some(raw.to_vec()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn jpeg_metadata_goes_and_image_data_stays() {
        let file = tagged_jpeg();
        let survey = survey(&file).unwrap();
        assert_eq!(survey.orientation, Some(6));
        assert!(survey.profile);
        let found = survey.found.join("\n");
        for label in [
            "Camera data",
            "GPS position",
            "Colour profile",
            "Comment",
            "after the end",
        ] {
            assert!(found.contains(label), "{label} missing from {found}");
        }
        let cleaned = clean(&file, Keep::default()).unwrap();
        assert_eq!(scans(&cleaned), scans(&file));
        let left = super::survey(&cleaned).unwrap();
        assert!(left.found.is_empty(), "{:?}", left.found);
        assert_eq!(left.orientation, None);
        let original = image::load_from_memory(&file).unwrap();
        assert_eq!(image::load_from_memory(&cleaned).unwrap(), original);
        let kept = clean(
            &file,
            Keep {
                profile: true,
                orientation: true,
            },
        )
        .unwrap();
        let left = super::survey(&kept).unwrap();
        assert_eq!(left.orientation, Some(6));
        assert!(left.profile);
        let exif = container::exif_block(&kept).and_then(exif::parse).unwrap();
        assert_eq!((exif.make, exif.gps), (None, false));
    }

    #[test]
    fn png_text_and_exif_go_and_image_chunks_stay() {
        let plain = encoded(ImageFormat::Png);
        let (chunks, _) = container::png_chunks(&plain).unwrap();
        let mut file = container::PNG_SIGNATURE.to_vec();
        file.extend_from_slice(chunks[0].raw);
        file.extend(container::png_chunk(b"tEXt", b"Author\0Someone").unwrap());
        file.extend(container::png_chunk(b"eXIf", &orientation_tiff(8)).unwrap());
        for chunk in &chunks[1..] {
            file.extend_from_slice(chunk.raw);
        }
        let found = survey(&file).unwrap();
        assert_eq!(found.orientation, Some(8));
        assert!(
            found
                .found
                .iter()
                .any(|line| line.starts_with("Text notes"))
        );
        let cleaned = clean(&file, Keep::default()).unwrap();
        assert!(survey(&cleaned).unwrap().found.is_empty());
        assert_eq!(
            image::load_from_memory(&cleaned).unwrap(),
            image::load_from_memory(&plain).unwrap()
        );
        let upright = clean(
            &file,
            Keep {
                profile: false,
                orientation: true,
            },
        )
        .unwrap();
        assert_eq!(survey(&upright).unwrap().orientation, Some(8));
        assert!(clean(b"GIF89a", Keep::default()).is_err());
    }
}
