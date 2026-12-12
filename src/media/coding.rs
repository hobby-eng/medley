//! How a photo file is coded, for Properties: the JPEG frame type, bit depth, colour components and
//! chroma subsampling, the PNG colour type and interlacing, WebP's lossless or lossy coding and
//! the GIF version. Only headers are read; every length is checked by `container`.
use super::container::{self, Part};

/// Label and value pairs that describe the coding; empty for a file Medley cannot describe.
pub fn describe(bytes: &[u8]) -> Vec<(String, String)> {
    if container::is_jpeg(bytes) {
        jpeg(bytes)
    } else if container::is_png(bytes) {
        png(bytes)
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        webp(bytes)
    } else if let Some(version @ (b"GIF87a" | b"GIF89a")) = bytes.get(..6) {
        vec![(
            "Coding".into(),
            format!("GIF {}", String::from_utf8_lossy(&version[3..])),
        )]
    } else {
        Vec::new()
    }
}

/// The JPEG frame's coding, precision, components and subsampling, and the JFIF version. Only
/// the first JFIF and Adobe segments count, and reading stops at the first frame, so that a
/// file of many segments gives a few lines.
fn jpeg(bytes: &[u8]) -> Vec<(String, String)> {
    let Ok(parts) = container::jpeg_parts(bytes) else {
        return Vec::new();
    };
    let mut facts = Vec::new();
    let mut adobe: Option<bool> = None;
    for part in &parts {
        let Part::Segment {
            marker, payload, ..
        } = part
        else {
            continue;
        };
        match marker {
            0xE0 if facts.is_empty() && payload.starts_with(b"JFIF\0") && payload.len() >= 7 => {
                facts.push(("JFIF".into(), format!("{}.{:02}", payload[5], payload[6])));
            }
            // An Adobe segment with transform 0 says three components are RGB, not YCbCr.
            0xEE if adobe.is_none() && payload.starts_with(b"Adobe") && payload.len() >= 12 => {
                adobe = Some(payload[11] == 0);
            }
            0xC0..=0xCF if !matches!(marker, 0xC4 | 0xC8 | 0xCC) => {
                facts.extend(frame(*marker, payload, adobe.unwrap_or(false)));
                break;
            }
            _ => {}
        }
    }
    facts
}

/// The facts of a start-of-frame segment.
fn frame(marker: u8, payload: &[u8], adobe_rgb: bool) -> Vec<(String, String)> {
    let coding = match marker {
        0xC0 => "Baseline DCT, Huffman",
        0xC1 => "Extended DCT, Huffman",
        0xC2 => "Progressive DCT, Huffman",
        0xC3 => "Lossless, Huffman",
        0xC9 => "Extended DCT, arithmetic",
        0xCA => "Progressive DCT, arithmetic",
        0xCB => "Lossless, arithmetic",
        _ => "Hierarchical",
    };
    let mut facts = vec![("Coding".to_owned(), coding.to_owned())];
    let (Some(&precision), Some(&count)) = (payload.first(), payload.get(5)) else {
        return facts;
    };
    facts.push(("Bits per sample".into(), precision.to_string()));
    let colour = match count {
        1 => "Greyscale",
        3 if adobe_rgb => "RGB",
        3 => "YCbCr",
        4 => "CMYK",
        _ => "Other",
    };
    facts.push((
        "Colour".into(),
        format!(
            "{colour}, {count} component{}",
            if count == 1 { "" } else { "s" }
        ),
    ));
    let sampling = |index: usize| {
        payload
            .get(6 + index * 3 + 1)
            .map(|factors| (factors >> 4, factors & 0x0F))
    };
    if count == 3
        && !adobe_rgb
        && let (Some(luma), Some(blue), Some(red)) = (sampling(0), sampling(1), sampling(2))
        && blue == red
    {
        facts.push(("Chroma subsampling".into(), subsampling(luma, blue)));
    }
    facts
}

/// The usual name of a luma and chroma sampling pair, such as 4:2:0.
fn subsampling(luma: (u8, u8), chroma: (u8, u8)) -> String {
    if chroma.0 == 0 || chroma.1 == 0 {
        return "Unknown".into();
    }
    match (luma.0 / chroma.0, luma.1 / chroma.1) {
        (1, 1) => "4:4:4 (none)".into(),
        (2, 1) => "4:2:2".into(),
        (2, 2) => "4:2:0".into(),
        (1, 2) => "4:4:0".into(),
        (4, 1) => "4:1:1".into(),
        (h, v) => format!("{h}×{v}"),
    }
}

/// The PNG header's bit depth, colour type and interlacing.
fn png(bytes: &[u8]) -> Vec<(String, String)> {
    let Ok((chunks, _)) = container::png_chunks(bytes) else {
        return Vec::new();
    };
    let Some(header) = chunks.iter().find(|c| &c.kind == b"IHDR") else {
        return Vec::new();
    };
    let (Some(&depth), Some(&colour), Some(&interlace)) =
        (header.data.get(8), header.data.get(9), header.data.get(12))
    else {
        return Vec::new();
    };
    let colour = match colour {
        0 => "Greyscale",
        2 => "RGB",
        3 => "Palette",
        4 => "Greyscale with alpha",
        6 => "RGB with alpha",
        _ => "Other",
    };
    vec![
        ("Colour".into(), colour.into()),
        ("Bits per sample".into(), depth.to_string()),
        (
            "Interlacing".into(),
            if interlace == 1 { "Adam7" } else { "None" }.into(),
        ),
    ]
}

/// Whether a WebP file is lossless or lossy, from its first chunk; an extended file names the
/// coding of its image chunk.
fn webp(bytes: &[u8]) -> Vec<(String, String)> {
    let coding = match bytes.get(12..16) {
        Some(b"VP8L") => "Lossless (VP8L)",
        Some(b"VP8 ") => "Lossy (VP8)",
        Some(b"VP8X") => {
            let mut at = 12;
            let mut found = "Extended";
            while let Some(kind) = bytes.get(at..at + 4) {
                let Some(size) = bytes
                    .get(at + 4..at + 8)
                    .and_then(|s| s.try_into().ok())
                    .map(u32::from_le_bytes)
                else {
                    break;
                };
                if kind == b"VP8L" {
                    found = "Extended, lossless (VP8L)";
                    break;
                }
                if kind == b"VP8 " {
                    found = "Extended, lossy (VP8)";
                    break;
                }
                // Chunks are padded to an even length.
                let Some(next) = usize::try_from(size)
                    .ok()
                    .and_then(|s| s.checked_add(s & 1))
                    .and_then(|s| s.checked_add(8))
                    .and_then(|s| at.checked_add(s))
                else {
                    break;
                };
                at = next;
            }
            found
        }
        _ => return Vec::new(),
    };
    vec![("Coding".into(), coding.into())]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_jpeg_frame_gives_its_coding_depth_and_subsampling() {
        let mut bytes = vec![0xFF, 0xD8];
        bytes.extend([0xFF, 0xE0, 0, 16]);
        bytes.extend(b"JFIF\0\x01\x02\0\0\x01\0\x01\0\0");
        // SOF2: precision 8, 16 × 8 pixels, three components, luma 2×2, chroma 1×1.
        bytes.extend([
            0xFF, 0xC2, 0, 17, 8, 0, 8, 0, 16, 3, 1, 0x22, 0, 2, 0x11, 1, 3, 0x11, 1,
        ]);
        bytes.extend([0xFF, 0xD9]);
        let facts = describe(&bytes);
        let value = |label: &str| {
            facts
                .iter()
                .find(|(l, _)| l == label)
                .map(|(_, v)| v.as_str())
        };
        assert_eq!(value("Coding"), Some("Progressive DCT, Huffman"));
        assert_eq!(value("Bits per sample"), Some("8"));
        assert_eq!(value("Colour"), Some("YCbCr, 3 components"));
        assert_eq!(value("Chroma subsampling"), Some("4:2:0"));
        assert_eq!(value("JFIF"), Some("1.02"));
    }

    #[test]
    fn png_webp_and_gif_headers_are_described_and_others_give_nothing() {
        let image = image::RgbaImage::new(4, 3);
        let mut png = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(image)
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        let facts = describe(png.get_ref());
        assert!(facts.contains(&("Colour".into(), "RGB with alpha".into())));
        assert!(facts.contains(&("Interlacing".into(), "None".into())));
        let mut webp = b"RIFF\0\0\0\0WEBPVP8X\x0a\0\0\0".to_vec();
        webp.extend([0; 10]);
        webp.extend(b"VP8L\x05\0\0\0abcde\0");
        assert_eq!(
            describe(&webp),
            [("Coding".into(), "Extended, lossless (VP8L)".into())]
        );
        assert_eq!(
            describe(b"GIF89a...."),
            [("Coding".into(), "GIF 89a".into())]
        );
        assert!(describe(b"BM....").is_empty());
        assert!(
            describe(&[0xFF, 0xD8, 0xFF]).is_empty(),
            "a broken JPEG gives nothing"
        );
    }

    /// A JPEG of the given segments, each a marker and its payload, between SOI and EOI.
    fn jpeg_of(segments: &[(u8, Vec<u8>)]) -> Vec<u8> {
        let mut bytes = vec![0xFF, 0xD8];
        for (marker, payload) in segments {
            bytes.extend([0xFF, *marker]);
            bytes.extend(u16::try_from(payload.len() + 2).unwrap_or(0).to_be_bytes());
            bytes.extend(payload);
        }
        bytes.extend([0xFF, 0xD9]);
        bytes
    }

    #[test]
    fn many_or_short_segments_give_a_few_lines() {
        let jfif = (0xE0, b"JFIF\0\x01\x02\0\0\x01\0\x01\0\0".to_vec());
        let mut segments = vec![jfif; 500];
        segments.push((0xC0, vec![8, 0, 8]));
        segments.push((0xC2, vec![8, 0, 8, 0, 8, 3]));
        let facts = describe(&jpeg_of(&segments));
        assert_eq!(
            facts,
            [
                ("JFIF".to_owned(), "1.02".to_owned()),
                ("Coding".to_owned(), "Baseline DCT, Huffman".to_owned())
            ],
            "one JFIF line, and the first frame only, which is too short for more"
        );
        let wide = jpeg_of(&[(
            0xC0,
            vec![8, 0, 8, 0, 16, 3, 1, 0x21, 0, 2, 0x11, 1, 3, 0x11, 1],
        )]);
        assert!(describe(&wide).contains(&("Chroma subsampling".into(), "4:2:2".into())));
        let mut huge = b"RIFF\0\0\0\0WEBPVP8X\x0a\0\0\0".to_vec();
        huge.extend([0; 10]);
        huge.extend(b"ICCP\xf8\xff\xff\xff");
        assert_eq!(describe(&huge), [("Coding".into(), "Extended".into())]);
    }
}
