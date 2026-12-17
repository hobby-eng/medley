//! The camera data a saved copy keeps from its photo: the dates, the camera and lens and the
//! exposure; the author and copyright, and the place, each only when asked. Tags that describe
//! the old pixels (orientation, pixel size, resolution, colour space, the preview, the focal
//! plane's resolution), free texts, maker notes, unique IDs and serial numbers never pass. The
//! kept tags go into a JPEG's APP1 segment or a PNG's eXIf chunk; other formats come back as they
//! were. Only a JPEG's or PNG's camera data is read.
use super::container::{self, Part};
use super::exif::{self, Dir};

/// Tags of the first directory that pass with the camera: make, model, date and time.
const MAIN: [u16; 3] = [0x010F, 0x0110, 0x0132];

/// Tags of the first directory that pass with the author: artist and copyright.
const AUTHOR: [u16; 2] = [0x013B, 0x8298];

/// Tags of the Exif directory that pass with the camera: exposure time, aperture, programme,
/// ISO with its sensitivity type and recommended index, the Exif version, the dates with their
/// zones and fractions, the APEX shutter, aperture and brightness, bias, largest aperture,
/// metering, light, flash, focal length, exposure mode, white balance, digital zoom, the 35 mm
/// focal length, scene capture type, and the lens's range, make and model.
const EXIF: [u16; 32] = [
    0x829A, 0x829D, 0x8822, 0x8827, 0x8830, 0x8832, 0x9000, 0x9003, 0x9004, 0x9010, 0x9011, 0x9012,
    0x9201, 0x9202, 0x9203, 0x9204, 0x9205, 0x9207, 0x9208, 0x9209, 0x920A, 0x9290, 0x9291, 0x9292,
    0xA402, 0xA403, 0xA404, 0xA405, 0xA406, 0xA432, 0xA433, 0xA434,
];

/// What a copy keeps.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Keep {
    /// Dates, camera, lens and exposure.
    pub camera: bool,
    /// Artist and copyright.
    pub author: bool,
    /// The tags and caption of the photo's sidecar, written as XMP.
    pub tags: bool,
    /// The GPS directory.
    pub place: bool,
}

/// The kept part of `original`'s camera data, or `None` when there is nothing to keep or the
/// block cannot be followed whole.
pub fn block(original: &[u8], keep: Keep) -> Option<Vec<u8>> {
    if !keep.camera && !keep.author && !keep.place {
        return None;
    }
    let old = container::exif_block(original)?;
    exif::rebuild(old, |dir, tag| match dir {
        Dir::Main => (keep.camera && MAIN.contains(&tag)) || (keep.author && AUTHOR.contains(&tag)),
        Dir::Exif => keep.camera && EXIF.contains(&tag),
        Dir::Gps => keep.place,
        Dir::Interop | Dir::Thumbnail => false,
    })
}

/// `copy` with `block` as its camera data: a JPEG gets an APP1 segment after its JFIF one, a PNG
/// an eXIf chunk after IHDR; any camera data the encoder wrote is replaced. Other formats, and a
/// block too long for one JPEG segment, leave `copy` as it was (`None`).
pub fn into(copy: &[u8], block: &[u8]) -> Option<Vec<u8>> {
    if container::is_jpeg(copy) {
        let length = u16::try_from(block.len() + 8).ok()?;
        let mut segment = vec![0xFF, 0xE1];
        segment.extend_from_slice(&length.to_be_bytes());
        segment.extend_from_slice(b"Exif\0\0");
        segment.extend_from_slice(block);
        let mut out = Vec::with_capacity(copy.len() + segment.len());
        out.extend_from_slice(&[0xFF, 0xD8]);
        let mut placed = false;
        for part in container::jpeg_parts(copy).ok()? {
            match part {
                Part::Segment {
                    marker: 0xE0,
                    payload,
                    raw,
                } if payload.starts_with(b"JFIF\0") && !placed => out.extend_from_slice(raw),
                Part::Segment {
                    marker: 0xE1,
                    payload,
                    ..
                } if payload.starts_with(b"Exif\0\0") => {}
                Part::Segment { raw, .. }
                | Part::Scan(raw)
                | Part::Standalone(raw)
                | Part::End(raw)
                | Part::Trailer(raw) => {
                    if !placed {
                        out.extend_from_slice(&segment);
                        placed = true;
                    }
                    out.extend_from_slice(raw);
                }
            }
        }
        return Some(out);
    }
    if container::is_png(copy) {
        let (chunks, rest) = container::png_chunks(copy).ok()?;
        let chunk = container::png_chunk(b"eXIf", block).ok()?;
        let mut out = copy[..8].to_vec();
        for part in chunks {
            if &part.kind == b"eXIf" {
                continue;
            }
            out.extend_from_slice(part.raw);
            if &part.kind == b"IHDR" {
                out.extend_from_slice(&chunk);
            }
        }
        out.extend_from_slice(rest);
        return Some(out);
    }
    None
}

/// The header of a JPEG's XMP segment.
const XMP_HEADER: &[u8] = b"http://ns.adobe.com/xap/1.0/\0";

/// The bytes an XMP packet adds to a JPEG (its segment) or a PNG (its iTXt chunk).
pub fn xmp_cost(packet: &str, png: bool) -> u64 {
    packet.len() as u64
        + if png {
            12 + b"XML:com.adobe.xmp\0\0\0\0\0".len() as u64
        } else {
            4 + XMP_HEADER.len() as u64
        }
}

/// `copy` with an XMP packet: a JPEG gets its XMP segment after the camera data (or JFIF), a PNG
/// an iTXt chunk `XML:com.adobe.xmp` after IHDR and any eXIf; XMP the encoder wrote is replaced.
/// Other formats, and a packet too long for one JPEG segment, leave `copy` as it was (`None`).
pub fn xmp_into(copy: &[u8], packet: &str) -> Option<Vec<u8>> {
    if container::is_jpeg(copy) {
        let length = u16::try_from(packet.len() + XMP_HEADER.len() + 2).ok()?;
        let mut segment = vec![0xFF, 0xE1];
        segment.extend_from_slice(&length.to_be_bytes());
        segment.extend_from_slice(XMP_HEADER);
        segment.extend_from_slice(packet.as_bytes());
        let mut out = Vec::with_capacity(copy.len() + segment.len());
        out.extend_from_slice(&[0xFF, 0xD8]);
        let mut placed = false;
        for part in container::jpeg_parts(copy).ok()? {
            match part {
                Part::Segment {
                    marker: 0xE0 | 0xE1,
                    payload,
                    raw,
                } if !placed
                    && (payload.starts_with(b"JFIF\0") || payload.starts_with(b"Exif\0\0")) =>
                {
                    out.extend_from_slice(raw);
                }
                Part::Segment {
                    marker: 0xE1,
                    payload,
                    ..
                } if payload.starts_with(XMP_HEADER) => {}
                Part::Segment { raw, .. }
                | Part::Scan(raw)
                | Part::Standalone(raw)
                | Part::End(raw)
                | Part::Trailer(raw) => {
                    if !placed {
                        out.extend_from_slice(&segment);
                        placed = true;
                    }
                    out.extend_from_slice(raw);
                }
            }
        }
        return Some(out);
    }
    if container::is_png(copy) {
        let (chunks, rest) = container::png_chunks(copy).ok()?;
        let mut body = b"XML:com.adobe.xmp\0\0\0\0\0".to_vec();
        body.extend_from_slice(packet.as_bytes());
        let chunk = container::png_chunk(b"iTXt", &body).ok()?;
        let is_xmp = |data: &[u8]| data.starts_with(b"XML:com.adobe.xmp\0");
        let mut out = copy[..8].to_vec();
        let mut placed = false;
        for part in chunks {
            if &part.kind == b"iTXt" && is_xmp(part.data) {
                continue;
            }
            // After IHDR and any eXIf, before the rest.
            if !placed && &part.kind != b"IHDR" && &part.kind != b"eXIf" {
                out.extend_from_slice(&chunk);
                placed = true;
            }
            out.extend_from_slice(part.raw);
        }
        out.extend_from_slice(rest);
        return Some(out);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A big-endian block: Make "Cam", Orientation 6, a pointer to an Exif directory with
    /// DateTimeOriginal and a maker note, and a pointer to a GPS directory with one tag.
    fn sample() -> Vec<u8> {
        let mut b = b"MM\0\x2A\0\0\0\x08".to_vec();
        // IFD0 at 8: four entries.
        b.extend(4_u16.to_be_bytes());
        let entry = |b: &mut Vec<u8>, tag: u16, kind: u16, count: u32, value: u32| {
            b.extend(tag.to_be_bytes());
            b.extend(kind.to_be_bytes());
            b.extend(count.to_be_bytes());
            b.extend(value.to_be_bytes());
        };
        // IFD0 is 2 + 4 * 12 + 4 = 54 bytes: ends at 62.
        entry(&mut b, 0x010F, 2, 4, u32::from_be_bytes(*b"Cam\0"));
        entry(&mut b, 0x0112, 3, 1, 6 << 16);
        entry(&mut b, 0x8769, 4, 1, 62);
        entry(&mut b, 0x8825, 4, 1, 62 + 30 + 20);
        b.extend(0_u32.to_be_bytes());
        // Exif IFD at 62: two entries, 2 + 24 + 4 = 30 bytes, then the 20-byte date.
        b.extend(2_u16.to_be_bytes());
        entry(&mut b, 0x9003, 2, 20, 62 + 30);
        entry(&mut b, 0x927C, 7, 4, 0x0102_0304);
        b.extend(0_u32.to_be_bytes());
        b.extend(b"2020:01:02 03:04:05\0");
        // GPS IFD at 112: one entry.
        b.extend(1_u16.to_be_bytes());
        entry(&mut b, 0x0001, 2, 2, u32::from_be_bytes(*b"N\0\0\0"));
        b.extend(0_u32.to_be_bytes());
        b
    }

    fn jpeg_with(block: &[u8]) -> Vec<u8> {
        let mut jpeg = vec![0xFF, 0xD8];
        jpeg.extend(into(&[0xFF, 0xD8, 0xFF, 0xD9], block).unwrap_or_default()[2..].iter());
        jpeg
    }

    #[test]
    fn the_camera_passes_and_the_old_pixels_facts_do_not() -> Result<(), String> {
        let original = jpeg_with(&sample());
        let kept = block(
            &original,
            Keep {
                camera: true,
                author: false,
                tags: false,
                place: false,
            },
        )
        .ok_or("nothing kept")?;
        let tags = exif::tags(&kept);
        assert!(tags.contains(&(Dir::Main, 0x010F)), "{tags:?}");
        assert!(tags.contains(&(Dir::Exif, 0x9003)), "{tags:?}");
        assert!(!tags.contains(&(Dir::Main, 0x0112)), "{tags:?}");
        assert!(!tags.contains(&(Dir::Exif, 0x927C)), "{tags:?}");
        assert!(!tags.iter().any(|(dir, _)| *dir == Dir::Gps), "{tags:?}");
        let placed = block(
            &original,
            Keep {
                camera: false,
                author: false,
                tags: false,
                place: true,
            },
        )
        .ok_or("no place")?;
        assert_eq!(exif::tags(&placed), [(Dir::Gps, 0x0001)]);
        assert_eq!(block(&original, Keep::default()), None);
        Ok(())
    }

    #[test]
    fn the_block_goes_into_jpeg_and_png_copies() -> Result<(), String> {
        let kept = sample();
        let jpeg = into(&[0xFF, 0xD8, 0xFF, 0xD9], &kept).ok_or("jpeg")?;
        assert_eq!(container::exif_block(&jpeg), Some(kept.as_slice()));
        let image = image::RgbImage::new(2, 2);
        let mut png = Vec::new();
        image::DynamicImage::ImageRgb8(image)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .map_err(|e| e.to_string())?;
        let png = into(&png, &kept).ok_or("png")?;
        assert_eq!(container::exif_block(&png), Some(kept.as_slice()));
        assert!(image::load_from_memory(&png).is_ok());
        assert_eq!(into(b"GIF89a", &kept), None);
        Ok(())
    }

    #[test]
    fn xmp_goes_into_jpeg_and_png_copies_after_the_camera_data() -> Result<(), String> {
        let packet = crate::media::xmp::packet(&crate::media::xmp::Labels {
            tags: vec!["Sea".into()],
            caption: "Pier".into(),
            ..Default::default()
        });
        let kept = sample();
        let jpeg = into(&[0xFF, 0xD8, 0xFF, 0xD9], &kept).ok_or("jpeg")?;
        let both = xmp_into(&jpeg, &packet).ok_or("xmp")?;
        assert_eq!(container::exif_block(&both), Some(kept.as_slice()));
        let at = |needle: &[u8]| both.windows(needle.len()).position(|w| w == needle);
        assert!(at(b"Exif\0\0") < at(XMP_HEADER), "camera data first");
        assert_eq!(
            both.len() as u64,
            jpeg.len() as u64 + xmp_cost(&packet, false)
        );
        let mut png = Vec::new();
        image::DynamicImage::ImageRgb8(image::RgbImage::new(2, 2))
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .map_err(|e| e.to_string())?;
        let tagged = xmp_into(&into(&png, &kept).ok_or("png")?, &packet).ok_or("png xmp")?;
        assert!(image::load_from_memory(&tagged).is_ok());
        let (chunks, _) = container::png_chunks(&tagged)?;
        let kinds: Vec<&[u8]> = chunks.iter().map(|c| &c.kind[..]).collect();
        assert_eq!(&kinds[..3], [&b"IHDR"[..], b"eXIf", b"iTXt"]);
        let text = String::from_utf8_lossy(chunks[2].data);
        assert_eq!(crate::media::xmp::read(&text).tags, ["Sea"]);
        Ok(())
    }
}

#[cfg(test)]
mod by_hand {
    use super::*;

    /// Prints the tags a copy of `MEDLEY_PHOTO` keeps.
    #[test]
    #[ignore = "needs a photo with camera data in MEDLEY_PHOTO; start it by hand"]
    fn a_real_photo_keeps_its_camera() -> Result<(), String> {
        let path = std::env::var("MEDLEY_PHOTO").map_err(|e| e.to_string())?;
        let original = std::fs::read(path).map_err(|e| e.to_string())?;
        let before = exif::tags(container::exif_block(&original).ok_or("no camera data")?);
        let kept = block(
            &original,
            Keep {
                camera: true,
                author: true,
                tags: false,
                place: true,
            },
        )
        .ok_or("nothing kept")?;
        let after = exif::tags(&kept);
        println!(
            "before {} tags: {before:x?}\nafter {} tags: {after:x?}",
            before.len(),
            after.len()
        );
        let parsed = exif::parse(&kept).ok_or("unreadable")?;
        println!("{:?}", parsed.facts(None));
        Ok(())
    }
}
