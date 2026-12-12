//! A photo in the window's lists: what the core says of it, its thumbnail and preview, and its
//! SHA-256, by which the same file added twice counts once. Photos are public; nothing here holds
//! a secret.

use sha2::{Digest as _, Sha256};
use slint::{Rgba8Pixel, SharedPixelBuffer};
use stego_core::{Cover, Settings, inspect};

const THUMB: (u32, u32) = (180, 140);
const PREVIEW: (u32, u32) = (1100, 520);

/// What the window shows of a photo, as text.
#[derive(Clone, Debug, Default)]
pub struct Facts {
    /// The name it is listed and saved under.
    pub name: String,
    /// Width × height.
    pub dims: String,
    /// The JPEG coding and subsampling.
    pub format: String,
    /// The file's size.
    pub size: String,
    /// Coding, quality and scans.
    pub container: String,
    /// The non-zero AC coefficients, which the rate counts in.
    pub coefficients: String,
    /// The restart markers.
    pub restart: String,
    /// What follows the image.
    pub after: String,
    /// "ready", or why the core does not take it.
    pub status: String,
    /// Whether the core takes it.
    pub ok: bool,
    /// The memory a job with it takes, in bytes.
    pub memory: u64,
}

/// A photo read into the window.
pub struct Photo {
    /// What the window shows of it.
    pub facts: Facts,
    /// Its thumbnail.
    pub thumb: Option<SharedPixelBuffer<Rgba8Pixel>>,
    /// Its large preview.
    pub preview: Option<SharedPixelBuffer<Rgba8Pixel>>,
    /// The file's bytes.
    pub bytes: Vec<u8>,
    /// The file's SHA-256.
    pub hash: [u8; 32],
}

/// The SHA-256 of a file.
#[must_use]
pub fn sha256(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

/// A size in bytes as people read it.
#[must_use]
pub fn bytes_text(n: usize) -> String {
    match n {
        n if n >= 1 << 20 => format!("{:.1} MB", n as f64 / 1_048_576.0),
        n if n >= 1 << 10 => format!("{:.1} KB", n as f64 / 1024.0),
        n => format!("{n} B"),
    }
}

/// Reads a photo: the core's answer for it, a thumbnail and a preview.
#[must_use]
pub fn load(name: String, bytes: Vec<u8>) -> Photo {
    let mut facts = Facts {
        name,
        size: bytes_text(bytes.len()),
        format: "—".into(),
        ..Facts::default()
    };
    match Cover::new(bytes.clone()) {
        Ok(cover) => describe(&cover, &mut facts),
        Err(e) => facts.status = short(&format!("{e:?}")),
    }
    let (mut thumb, mut preview) = (None, None);
    if let Ok(image) = image::load_from_memory(&bytes) {
        if facts.dims.is_empty() {
            facts.dims = format!("{} × {}", image.width(), image.height());
        }
        thumb = Some(pixels(&image, THUMB));
        preview = Some(pixels(&image, PREVIEW));
    }
    let hash = sha256(&bytes);
    Photo {
        facts,
        thumb,
        preview,
        bytes,
        hash,
    }
}

fn describe(cover: &Cover, facts: &mut Facts) {
    let info = cover.info();
    let capacity = cover.capacity(&Settings::default());
    facts.dims = format!("{} × {}", info.width, info.height);
    facts.format = format!("Baseline {}", info.subsampling);
    facts.memory = capacity.memory_bytes;
    facts.container = format!(
        "Baseline {} · Q {} · {} scan{}",
        info.subsampling,
        info.quality
            .map_or_else(|| "?".to_owned(), |q| q.to_string()),
        info.scans,
        if info.scans == 1 { "" } else { "s" }
    );
    facts.coefficients = format!("{:.2} M nonzero AC", info.nonzero_ac as f64 / 1e6);
    facts.restart = if info.restart_interval == 0 {
        "None".into()
    } else {
        format!("Every {} MCUs", info.restart_interval)
    };
    let extra = if info.extra_images > 0 {
        format!(" · {} extra images", info.extra_images)
    } else {
        String::new()
    };
    let memory = if info.camera_memory {
        " · camera memory"
    } else {
        ""
    };
    facts.after = format!("{:?}{extra}{memory}", info.after_image);
    (facts.status, facts.ok) = match cover.writable() {
        Ok(()) => ("ready".into(), true),
        Err(e) => (short(&format!("{e:?}")), false),
    };
}

/// An error's name, short enough for the status column.
fn short(text: &str) -> String {
    text.split(['(', ' ', '{'])
        .next()
        .unwrap_or(text)
        .to_owned()
}

fn pixels(
    image: &image::DynamicImage,
    (width, height): (u32, u32),
) -> SharedPixelBuffer<Rgba8Pixel> {
    let small = image.thumbnail(width, height).to_rgba8();
    SharedPixelBuffer::clone_from_slice(small.as_raw(), small.width(), small.height())
}

/// What the core says of one photo under some settings: its room, its job's memory and the
/// notices the person would get.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Answer {
    /// The job's memory.
    pub memory: String,
    /// The notices, or "None".
    pub notices: String,
}

/// The core's answer for one photo.
#[must_use]
pub fn answer(bytes: &[u8], settings: &Settings) -> Answer {
    match Cover::new(bytes.to_vec()) {
        Ok(cover) => {
            let c = cover.capacity(settings);
            let notices = cover.notices(settings);
            Answer {
                memory: format!("about {:.1} GB", c.memory_bytes as f64 / 1e9),
                notices: if notices.is_empty() {
                    "None".into()
                } else {
                    notices
                        .iter()
                        .map(|n| format!("{n:?}"))
                        .collect::<Vec<_>>()
                        .join(", ")
                },
            }
        }
        Err(e) => Answer {
            memory: "—".into(),
            notices: format!("{e:?}"),
        },
    }
}

/// Everything known of a file, for the details window: format, coding, the core's verdict and
/// every segment.
#[must_use]
#[allow(dead_code, reason = "the photo's details window is the next step")]
pub fn details(bytes: &[u8]) -> Vec<(String, String)> {
    let i = inspect(bytes);
    let mut lines = vec![
        ("File".to_owned(), bytes_text(i.file_bytes)),
        ("Format".to_owned(), i.format.name().to_owned()),
        ("Coding".to_owned(), format!("{:?}", i.coding)),
        (
            "Usable".to_owned(),
            match &i.usable {
                Ok(()) => "yes".to_owned(),
                Err(e) => format!("no: {e:?}"),
            },
        ),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_read_as_people_read_them() {
        assert_eq!(bytes_text(900), "900 B");
        assert_eq!(bytes_text(2048), "2.0 KB");
        assert_eq!(bytes_text(3 << 20), "3.0 MB");
    }

    #[test]
    fn a_file_that_is_no_photo_is_refused_and_described() {
        let p = load("notes.txt".into(), b"not a photo".to_vec());
        assert!(!p.facts.ok);
        assert!(!details(&p.bytes).is_empty());
    }

    #[test]
    fn errors_shorten_to_their_name() {
        assert_eq!(short("Damaged(LeftOver)"), "Damaged");
        assert_eq!(short("NotJpeg"), "NotJpeg");
    }
}
