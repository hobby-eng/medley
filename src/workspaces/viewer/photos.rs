//! The public inspector reads a file's structure without opening a private session: with
//! StegoCode built in through stego-core's `inspect`, which knows cameras' deviations, else
//! through Medley's own container reader. It says nothing about StegoCode: the viewer never hints
//! at it.
#[cfg(feature = "stegocode")]
use stego_core::inspect;

pub fn bytes_text(n: usize) -> String {
    match n {
        n if n >= 1 << 20 => format!("{:.1} MB", n as f64 / 1_048_576.0),
        n if n >= 1 << 10 => format!("{:.1} KB", n as f64 / 1024.0),
        n => format!("{n} B"),
    }
}

/// A DICOM file's structure: its own, whatever its first 128 bytes look like, which some
/// scanners fill with a TIFF header.
fn dicom(bytes: &[u8]) -> Option<Vec<(String, String)>> {
    if !crate::media::dicom::is_dicom(bytes) {
        return None;
    }
    let mut lines = vec![
        ("File".to_owned(), bytes_text(bytes.len())),
        ("Format".to_owned(), "DICOM".to_owned()),
    ];
    lines.extend(crate::media::dicom::details(bytes));
    Some(lines)
}

#[cfg(feature = "stegocode")]
pub fn details(bytes: &[u8]) -> Vec<(String, String)> {
    if let Some(lines) = dicom(bytes) {
        return lines;
    }
    let i = inspect(bytes);
    let mut lines = vec![
        ("File".to_owned(), bytes_text(i.file_bytes)),
        ("Format".to_owned(), i.format.name().to_owned()),
        ("Coding".to_owned(), format!("{:?}", i.coding)),
    ];
    if let Some(p) = &i.photo {
        lines.push((
            "Pixels".into(),
            format!(
                "{} × {}, {} components, {}",
                p.width, p.height, p.components, p.subsampling
            ),
        ));
        lines.push((
            "Quality".into(),
            p.quality
                .map_or_else(|| "not known".into(), |q| q.to_string()),
        ));
        lines.push((
            "Scans · restart".into(),
            format!("{} · {}", p.scans, p.restart_interval),
        ));
        lines.push((
            "After the image".into(),
            format!("{:?}, {} extra images", p.after_image, p.extra_images),
        ));
    }
    lines.extend(i.segments.iter().map(|s| {
        (
            format!("{:>9}  {}", s.offset, s.name),
            format!("{} · {}", bytes_text(s.bytes), s.label),
        )
    }));
    if i.trailing_bytes > 0 {
        lines.push(("After the end".into(), bytes_text(i.trailing_bytes)));
    }
    if i.truncated {
        lines.push(("Cut short".into(), "the file ends inside the image".into()));
    }
    lines
}

/// The structure as Medley's container reader sees it: a JPEG's segments, a PNG's chunks.
#[cfg(not(feature = "stegocode"))]
pub fn details(bytes: &[u8]) -> Vec<(String, String)> {
    use crate::media::container::{self, Part};
    if let Some(lines) = dicom(bytes) {
        return lines;
    }
    let mut lines = vec![("File".to_owned(), bytes_text(bytes.len()))];
    if container::is_jpeg(bytes) {
        lines.push(("Format".into(), "JPEG".into()));
        let Ok(parts) = container::jpeg_parts(bytes) else {
            lines.push(("Cut short".into(), "the segments do not read".into()));
            return lines;
        };
        let mut at = 2;
        lines.push((format!("{:>9}  SOI", 0), bytes_text(2)));
        for part in parts {
            let (name, size) = match part {
                Part::Segment { marker, raw, .. } => (marker_name(marker), raw.len()),
                Part::Scan(raw) => ("scan data".to_owned(), raw.len()),
                Part::Standalone(raw) => ("marker".to_owned(), raw.len()),
                Part::End(raw) => ("EOI".to_owned(), raw.len()),
                Part::Trailer(raw) => ("After the end".to_owned(), raw.len()),
            };
            lines.push((format!("{at:>9}  {name}"), bytes_text(size)));
            at += size;
        }
    } else if container::is_png(bytes) {
        lines.push(("Format".into(), "PNG".into()));
        if let Ok((chunks, rest)) = container::png_chunks(bytes) {
            let mut at = container::PNG_SIGNATURE.len();
            for chunk in chunks {
                let name = String::from_utf8_lossy(&chunk.kind).into_owned();
                lines.push((format!("{at:>9}  {name}"), bytes_text(chunk.raw.len())));
                at += chunk.raw.len();
            }
            if !rest.is_empty() {
                lines.push(("After the end".into(), bytes_text(rest.len())));
            }
        }
    }
    lines
}

/// The usual name of a JPEG marker.
#[cfg(not(feature = "stegocode"))]
fn marker_name(marker: u8) -> String {
    match marker {
        0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF => format!("SOF{}", marker - 0xC0),
        0xC4 => "DHT".into(),
        0xCC => "DAC".into(),
        0xDA => "SOS".into(),
        0xDB => "DQT".into(),
        0xDD => "DRI".into(),
        0xE0..=0xEF => format!("APP{}", marker - 0xE0),
        0xFE => "COM".into(),
        _ => format!("marker {marker:02X}"),
    }
}
