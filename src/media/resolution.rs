//! The resolution a photo file records, in dots per inch, and the print sizes it gives. Only
//! what the file says: Medley never resamples for it.
use super::{container, exif};

/// The resolution the file records for the photo turned upright, horizontal and vertical, in
/// dots per inch: the EXIF resolution first (a TIFF file's own), then a JPEG's JFIF density or a
/// PNG's pHYs chunk; `None` when none is found or only an aspect is. An EXIF orientation that
/// turns the photo by a quarter swaps the two, as the viewer turns such a photo; a TIFF file's
/// own orientation is not applied when it is shown, so it swaps nothing either.
pub fn dpi(bytes: &[u8]) -> Option<(f64, f64)> {
    let tiff = is_tiff(bytes);
    let exif = if tiff {
        exif::parse(bytes)
    } else {
        container::exif_block(bytes).and_then(exif::parse)
    };
    let turned = !tiff
        && exif
            .as_ref()
            .and_then(|e| e.orientation)
            .is_some_and(|o| (5..=8).contains(&o));
    let stored = exif.and_then(|e| e.resolution).or_else(|| {
        if container::is_jpeg(bytes) {
            jfif(bytes)
        } else if container::is_png(bytes) {
            png(bytes)
        } else {
            None
        }
    })?;
    Some(if turned { (stored.1, stored.0) } else { stored })
}

/// Whether the bytes start as a TIFF file, in either byte order.
fn is_tiff(bytes: &[u8]) -> bool {
    bytes.starts_with(b"II*\0") || bytes.starts_with(b"MM\0*")
}

/// Whether a resolution can be meant: 1 to 100 000 dots per inch. Others print absurd sizes.
pub fn plausible(dpi: f64) -> bool {
    (1.0..=100_000.0).contains(&dpi)
}

/// The density of the first JFIF segment: units 1 per inch, 2 per centimetre.
fn jfif(bytes: &[u8]) -> Option<(f64, f64)> {
    let parts = container::jpeg_parts(bytes).ok()?;
    let payload = parts.iter().find_map(|part| match part {
        container::Part::Segment {
            marker: 0xE0,
            payload,
            ..
        } if payload.starts_with(b"JFIF\0") => Some(*payload),
        _ => None,
    })?;
    let unit = *payload.get(7)?;
    let x = u16::from_be_bytes([*payload.get(8)?, *payload.get(9)?]);
    let y = u16::from_be_bytes([*payload.get(10)?, *payload.get(11)?]);
    let scale = match unit {
        1 => 1.0,
        2 => 2.54,
        _ => return None,
    };
    positive(f64::from(x) * scale, f64::from(y) * scale)
}

/// The pHYs chunk: pixels per metre when its unit is 1.
fn png(bytes: &[u8]) -> Option<(f64, f64)> {
    let (chunks, _) = container::png_chunks(bytes).ok()?;
    let data = chunks.iter().find(|c| &c.kind == b"pHYs")?.data;
    if data.get(8) != Some(&1) {
        return None;
    }
    let x = u32::from_be_bytes(data.get(0..4)?.try_into().ok()?);
    let y = u32::from_be_bytes(data.get(4..8)?.try_into().ok()?);
    positive(f64::from(x) * 0.0254, f64::from(y) * 0.0254)
}

fn positive(x: f64, y: f64) -> Option<(f64, f64)> {
    (plausible(x) && plausible(y)).then_some((x, y))
}

/// The file with its resolution set to `dpi`, horizontal and vertical, where the format records
/// one: a JPEG's JFIF density, a PNG's pHYs chunk (any other dropped). Other formats, and a JPEG
/// without a JFIF segment to hold it, come back as they were.
pub fn stamp(mut bytes: Vec<u8>, (x, y): (f64, f64)) -> Vec<u8> {
    if container::is_jpeg(&bytes) {
        // The encoder writes JFIF right after the start marker: FF D8 FF E0, its length, "JFIF\0",
        // the version, then units, x and y density.
        if bytes.get(2..4) == Some(&[0xFF, 0xE0]) && bytes.get(6..11) == Some(b"JFIF\0") {
            let density = |dpi: f64| (dpi.round().clamp(1.0, 65_535.0) as u16).to_be_bytes();
            if let Some(field) = bytes.get_mut(13..18) {
                field[0] = 1;
                field[1..3].copy_from_slice(&density(x));
                field[3..5].copy_from_slice(&density(y));
            }
        }
        return bytes;
    }
    if !container::is_png(&bytes) {
        return bytes;
    }
    let Ok((chunks, _)) = container::png_chunks(&bytes) else {
        return bytes;
    };
    let mut out = bytes[..8].to_vec();
    let per_metre =
        |dpi: f64| ((dpi / 0.0254).round().clamp(1.0, f64::from(u32::MAX)) as u32).to_be_bytes();
    for chunk in &chunks {
        if &chunk.kind == b"pHYs" {
            continue;
        }
        out.extend_from_slice(chunk.raw);
        if &chunk.kind == b"IHDR" {
            let mut body = b"pHYs".to_vec();
            body.extend(per_metre(x));
            body.extend(per_metre(y));
            body.push(1);
            out.extend(9_u32.to_be_bytes());
            out.extend(&body);
            out.extend(crc32(&body).to_be_bytes());
        }
    }
    out
}

/// The CRC-32 a PNG chunk ends with, over its type and data.
fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFF_u32;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

/// The print size of `pixels` at `dpi`, in centimetres and inches, as Properties writes it:
/// `34.1 × 25.6 cm (13.4 × 10.1 in)`.
pub fn print_size((width, height): (u32, u32), (x, y): (f64, f64)) -> String {
    let (w, h) = (f64::from(width) / x, f64::from(height) / y);
    format!(
        "{:.1} × {:.1} cm ({:.1} × {:.1} in)",
        w * 2.54,
        h * 2.54,
        w,
        h
    )
}

/// The resolution as Properties writes it: `300 DPI`, or `300 × 150 DPI`.
pub fn dpi_text((x, y): (f64, f64)) -> String {
    if (x - y).abs() < 0.5 {
        format!("{x:.0} DPI")
    } else {
        format!("{x:.0} × {y:.0} DPI")
    }
}

/// The usual aspects of photos and screens, landscape; a portrait photo matches one turned.
const ASPECTS: [(u32, u32); 10] = [
    (1, 1),
    (5, 4),
    (4, 3),
    (3, 2),
    (16, 10),
    (5, 3),
    (16, 9),
    (2, 1),
    (21, 9),
    (3, 1),
];

/// The aspect as Properties writes it: the width over the height to two places, after a usual
/// aspect within one percent of it (`4:3 (1.33)`, `3:4 (0.75)`).
pub fn aspect((width, height): (u32, u32)) -> String {
    if width == 0 || height == 0 {
        return String::new();
    }
    let value = f64::from(width) / f64::from(height);
    let ratio = ASPECTS.iter().find_map(|&(long, short)| {
        let (top, bottom) = if width >= height {
            (long, short)
        } else {
            (short, long)
        };
        let usual = f64::from(top) / f64::from(bottom);
        ((usual - value).abs() < 0.01 * value).then(|| format!("{top}:{bottom}"))
    });
    match ratio {
        Some(ratio) => format!("{ratio} ({value:.2})"),
        None => format!("{value:.2}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stamp_writes_the_resolution_that_dpi_reads_back() {
        let mut jpeg = std::io::Cursor::new(Vec::new());
        image::DynamicImage::new_rgb8(4, 3)
            .write_to(&mut jpeg, image::ImageFormat::Jpeg)
            .unwrap();
        let stamped = stamp(jpeg.into_inner(), (300.0, 300.0));
        assert_eq!(dpi(&stamped), Some((300.0, 300.0)));
        assert!(image::load_from_memory(&stamped).is_ok());
        let mut png = std::io::Cursor::new(Vec::new());
        image::DynamicImage::new_rgb8(4, 3)
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        let stamped = stamp(png.into_inner(), (72.0, 72.0));
        let (x, _) = dpi(&stamped).unwrap();
        assert!((x - 72.0).abs() < 0.01, "{x}");
        assert!(
            image::load_from_memory(&stamped).is_ok(),
            "the chunk's checksum is right"
        );
        let twice = stamp(stamped.clone(), (150.0, 150.0));
        assert_eq!(
            twice.windows(4).filter(|w| *w == b"pHYs").count(),
            1,
            "one pHYs only"
        );
        let gif = b"GIF89a....".to_vec();
        assert_eq!(stamp(gif.clone(), (300.0, 300.0)), gif);
    }

    #[test]
    fn resolutions_read_from_jfif_and_png() {
        let mut jpeg = vec![0xFF, 0xD8, 0xFF, 0xE0, 0, 16];
        jpeg.extend(b"JFIF\0\x01\x02");
        jpeg.extend([2, 0, 118, 0, 118, 0, 0]);
        jpeg.extend([0xFF, 0xD9]);
        let (x, y) = dpi(&jpeg).unwrap();
        assert!(
            (x - 299.72).abs() < 0.01 && (y - 299.72).abs() < 0.01,
            "{x}"
        );
        jpeg[13] = 0;
        assert_eq!(dpi(&jpeg), None, "an aspect only");
        let mut png = std::io::Cursor::new(Vec::new());
        image::DynamicImage::new_rgb8(2, 2)
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        let mut bytes = png.into_inner();
        assert_eq!(dpi(&bytes), None);
        // A pHYs chunk of 11811 pixels per metre, 300 DPI, after IHDR.
        let mut chunk = 9_u32.to_be_bytes().to_vec();
        let mut body = b"pHYs".to_vec();
        body.extend(11_811_u32.to_be_bytes());
        body.extend(11_811_u32.to_be_bytes());
        body.push(1);
        chunk.extend(&body);
        chunk.extend(crc32(&body).to_be_bytes());
        bytes.splice(33..33, chunk);
        let (x, _) = dpi(&bytes).unwrap();
        assert!((x - 300.0).abs() < 0.01, "{x}");
        // One pixel per metre is no resolution anyone meant.
        let at = bytes.windows(4).position(|w| w == b"pHYs").unwrap() + 4;
        bytes[at..at + 8].copy_from_slice(&[0, 0, 0, 1, 0, 0, 0, 1]);
        assert_eq!(dpi(&bytes), None);
    }

    #[test]
    fn a_tiff_file_and_a_turned_photo_read_right() {
        use crate::media::exif::tests::{Value, short, tiff};
        let rational = |top: u32| {
            let mut bytes = top.to_be_bytes().to_vec();
            bytes.extend(1_u32.to_be_bytes());
            Value::Bytes(5, 1, bytes)
        };
        let file = tiff(&[vec![
            (0x0112, short(6)),
            (0x011A, rational(300)),
            (0x011B, rational(150)),
        ]]);
        assert_eq!(
            dpi(&file),
            Some((300.0, 150.0)),
            "a TIFF is shown as stored"
        );
        // The same block in a JPEG, which the viewer turns upright.
        let mut jpeg = vec![0xFF, 0xD8, 0xFF, 0xE1];
        let length = u16::try_from(file.len() + 8).unwrap();
        jpeg.extend(length.to_be_bytes());
        jpeg.extend(b"Exif\0\0");
        jpeg.extend(&file);
        jpeg.extend([0xFF, 0xD9]);
        assert_eq!(
            dpi(&jpeg),
            Some((150.0, 300.0)),
            "a quarter turn swaps x and y"
        );
        let signed = tiff(&[vec![
            (
                0x011A,
                Value::Bytes(
                    10,
                    1,
                    [(-300_i32).to_be_bytes(), 1_i32.to_be_bytes()].concat(),
                ),
            ),
            (0x011B, rational(300)),
        ]]);
        assert_eq!(dpi(&signed), None, "a signed value is refused");
        let tiny = tiff(&[vec![(0x011A, rational(0)), (0x011B, rational(300))]]);
        assert_eq!(dpi(&tiny), None);
    }

    #[test]
    fn sizes_and_aspects_read_well() {
        assert_eq!(
            print_size((4032, 3024), (300.0, 300.0)),
            "34.1 × 25.6 cm (13.4 × 10.1 in)"
        );
        assert_eq!(dpi_text((300.0, 300.2)), "300 DPI");
        assert_eq!(dpi_text((300.0, 150.0)), "300 × 150 DPI");
        assert_eq!(aspect((4032, 3024)), "4:3 (1.33)");
        assert_eq!(aspect((3024, 4032)), "3:4 (0.75)");
        assert_eq!(aspect((1920, 1080)), "16:9 (1.78)");
        assert_eq!(aspect((1000, 1000)), "1:1 (1.00)");
        assert_eq!(aspect((1234, 1000)), "1.23");
        assert_eq!(aspect((0, 10)), "");
    }
}
