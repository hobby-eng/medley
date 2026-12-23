//! Camera raw files, shown by the preview the camera keeps inside them: the largest whole JPEG
//! picture in the file's first part, turned upright as the raw file says. Medley does not develop
//! the sensor's own data; the preview is the picture the camera made of it, at full size on most
//! cameras and smaller on some.
use super::picture::Facts;
use super::{container, exif};
use std::path::Path;

/// File name extensions of camera raw files, in lowercase, and the MIME type of each, in the
/// same order: the desktop's own name for the camera's raw files, or its name for raw files of
/// any camera where it has none.
pub const EXTENSIONS: &[&str] = &[
    "3fr", "arw", "cr2", "cr3", "dcr", "dng", "erf", "iiq", "kdc", "mos", "mrw", "nef", "nrw",
    "orf", "pef", "raf", "rw2", "rwl", "sr2", "srf", "srw", "x3f",
];
pub const TYPES: &[&str] = &[
    "image/x-dcraw",
    "image/x-sony-arw",
    "image/x-canon-cr2",
    "image/x-canon-cr3",
    "image/x-kodak-dcr",
    "image/x-adobe-dng",
    "image/x-dcraw",
    "image/x-dcraw",
    "image/x-kodak-kdc",
    "image/x-dcraw",
    "image/x-minolta-mrw",
    "image/x-nikon-nef",
    "image/x-nikon-nrw",
    "image/x-olympus-orf",
    "image/x-pentax-pef",
    "image/x-fuji-raf",
    "image/x-panasonic-rw2",
    "image/x-dcraw",
    "image/x-sony-sr2",
    "image/x-sony-srf",
    "image/x-dcraw",
    "image/x-sigma-x3f",
];

/// Whether the path names a camera raw file.
pub fn is_raw(path: &Path) -> bool {
    crate::files::extension_of(path)
        .is_some_and(|extension| EXTENSIONS.contains(&extension.as_str()))
}

/// How much of a raw file is read for its preview: cameras keep it before the sensor's data.
const HEAD: u64 = 32 * 1024 * 1024;
/// How much is read for the camera's facts, which come first.
const FACTS: u64 = 256 * 1024;

/// The facts of the raw file at `path`, read from its start: the camera's, and the pixel size of
/// the largest preview whose start lies near the file's.
pub fn facts(path: &Path) -> Facts {
    let Ok(head) = crate::files::read_head(path, FACTS) else {
        return Facts::default();
    };
    let size = jpegs(&head, false)
        .into_iter()
        .max_by_key(Found::pixels)
        .map(|picture| picture.size);
    Facts {
        exif: exif_in(&head),
        size,
    }
}

/// The raw file's own camera data as one TIFF block, where it keeps it as one: every form but
/// Canon's CR3 and Fujifilm's RAF.
pub fn exif_block(path: &Path) -> Option<Vec<u8>> {
    let mut head = crate::files::read_head(path, FACTS).ok()?;
    let number = tiff_number(&head)?;
    head[2..4].copy_from_slice(&number);
    Some(head)
}

/// The camera's preview of a raw file, as a JPEG that carries the raw file's orientation.
pub fn preview(path: &Path) -> Result<Vec<u8>, String> {
    let head = crate::files::read_head(path, HEAD)?;
    let jpeg = largest_jpeg(&head).ok_or_else(|| {
        format!(
            "{} holds no preview Medley can show; Medley does not develop raw data.",
            crate::files::label(path)
        )
    })?;
    Ok(upright(
        jpeg,
        exif_in(&head).and_then(|exif| exif.orientation),
    ))
}

/// A JPEG picture found in a raw file: where it starts, where it ends when it was followed to its
/// end, and its width and height.
struct Found {
    start: usize,
    end: Option<usize>,
    size: (u32, u32),
}

impl Found {
    fn pixels(&self) -> u64 {
        u64::from(self.size.0) * u64::from(self.size.1)
    }
}

/// The most segments a picture may have; a preview has a few dozen.
const MAX_SEGMENTS: usize = 1024;

/// Takes `bytes` from the work left, or spends it all and says so.
fn spend(work: &mut usize, bytes: usize) -> Option<()> {
    match work.checked_sub(bytes) {
        Some(left) => {
            *work = left;
            Some(())
        }
        None => {
            *work = 0;
            None
        }
    }
}

/// Where `needle` first appears in `bytes` from `at`, looking at no more than the work left;
/// what is looked at is spent.
fn seek(bytes: &[u8], at: usize, needle: &[u8], work: &mut usize) -> Option<usize> {
    let rest = bytes.get(at..)?;
    let within = &rest[..rest.len().min(*work)];
    match find(within, needle) {
        Some(found) => {
            spend(work, found + needle.len())?;
            Some(at + found)
        }
        None => {
            spend(work, within.len());
            // Past what the work allows, the search ends.
            if within.len() < rest.len() {
                *work = 0;
            }
            None
        }
    }
}

/// The JPEG at `start`, if the image decoder reads it: its segments up to its frame, which must
/// be baseline or progressive at 8 bits, and where `whole` on to its end. `work` counts every
/// byte looked at, so that no file can make the search long.
fn walk(bytes: &[u8], start: usize, whole: bool, work: &mut usize) -> Option<Found> {
    let mut at = start.checked_add(2)?;
    let mut size = None;
    for _ in 0..MAX_SEGMENTS {
        if *bytes.get(at)? != 0xFF {
            return None;
        }
        while bytes.get(at) == Some(&0xFF) {
            at += 1;
            spend(work, 1)?;
        }
        let marker = *bytes.get(at)?;
        at += 1;
        match marker {
            0xD9 => {
                return size.map(|size| Found {
                    start,
                    end: Some(at),
                    size,
                });
            }
            0x01 | 0xD0..=0xD7 => continue,
            0x00 | 0xD8 => return None,
            _ => {}
        }
        let length = usize::from(u16::from_be_bytes([*bytes.get(at)?, *bytes.get(at + 1)?]));
        let payload = bytes.get(at + 2..at.checked_add(length)?)?;
        spend(work, length)?;
        match marker {
            0xC0..=0xC2 => {
                // Eight bits a sample, and a size.
                let [8, h1, h2, w1, w2, ..] = *payload else {
                    return None;
                };
                let (height, width) = (u16::from_be_bytes([h1, h2]), u16::from_be_bytes([w1, w2]));
                if width == 0 || height == 0 {
                    return None;
                }
                let found = (u32::from(width), u32::from(height));
                if !whole {
                    return Some(Found {
                        start,
                        end: None,
                        size: found,
                    });
                }
                size = Some(found);
            }
            // Any other frame, lossless as sensor data is kept or arithmetic, is not decoded.
            0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF => return None,
            _ => {}
        }
        at += length;
        if marker == 0xDA {
            size?;
            // The coded data runs to the next marker that is not a stuffed zero or a restart.
            loop {
                // `seek` gives where the marker's 0xFF is.
                at = seek(bytes, at, &[0xFF], work)?;
                match *bytes.get(at + 1)? {
                    0x00 | 0xD0..=0xD7 => at += 2,
                    0xFF => at += 1,
                    _ => break,
                }
            }
        }
    }
    None
}

/// The JPEG pictures in `bytes` that the image decoder reads, each followed to its end where
/// `whole`, else to its frame; the search looks at no more than four times the bytes in all.
fn jpegs(bytes: &[u8], whole: bool) -> Vec<Found> {
    let mut work = bytes.len().saturating_mul(4);
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(start) = seek(bytes, at, &[0xFF, 0xD8, 0xFF], &mut work) {
        match walk(bytes, start, whole, &mut work) {
            Some(picture) => {
                // A picture's own thumbnail lies inside it.
                at = picture.end.unwrap_or(start + 3);
                found.push(picture);
            }
            None if work == 0 => break,
            None => at = start + 1,
        }
    }
    found
}

/// The largest whole picture `jpegs` finds; of two the same size, the first.
fn largest_jpeg(bytes: &[u8]) -> Option<&[u8]> {
    let mut best: Option<&Found> = None;
    let found = jpegs(bytes, true);
    for picture in &found {
        if best.is_none_or(|most| picture.pixels() > most.pixels()) {
            best = Some(picture);
        }
    }
    best.and_then(|picture| bytes.get(picture.start..picture.end?))
}

/// Where `needle` first appears in `haystack`.
fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

/// The camera's facts in the start of a raw file: a TIFF directory of its own in most raw files
/// (Olympus and Panasonic mark theirs with another number); Canon's CR3 keeps its directories
/// in boxes, CMT1 the camera's, CMT2 the picture's and CMT4 the place's; Fujifilm's and others
/// leave them to their preview's own EXIF block.
fn exif_in(head: &[u8]) -> Option<exif::Exif> {
    let start = head.get(..head.len().min(FACTS as usize))?;
    let boxed = |name: &[u8]| find(start, name).and_then(|at| start.get(at + 4..));
    match tiff_number(head) {
        Some(number) if head[2..4] == number => exif::parse(head),
        Some(number) => {
            // The same directory under TIFF's own number, so the EXIF reader takes it.
            let mut start = start.to_vec();
            start[2..4].copy_from_slice(&number);
            exif::parse(&start)
        }
        None => match boxed(b"CMT1") {
            Some(camera) => exif::parse_parts(camera, boxed(b"CMT2"), boxed(b"CMT4")),
            None => exif::find_in(start),
        },
    }
}

/// TIFF's own number, in the byte order of a file laid out as a TIFF, whatever number the
/// camera's maker gave it; `None` for a file of another form.
fn tiff_number(head: &[u8]) -> Option<[u8; 2]> {
    match head.get(..4)? {
        [b'I', b'I', b'*', 0] | [b'I', b'I', b'R', b'O' | b'S'] | [b'I', b'I', b'U', 0] => {
            Some([b'*', 0])
        }
        [b'M', b'M', 0, b'*'] | [b'M', b'M', b'O', b'R'] => Some([0, b'*']),
        _ => None,
    }
}

/// The preview with the raw file's orientation where the preview names none of its own: an
/// EXIF block of one entry put first, which every reader of the photo then follows.
fn upright(jpeg: &[u8], orientation: Option<u16>) -> Vec<u8> {
    let own = container::exif_block(jpeg)
        .and_then(exif::parse)
        .and_then(|exif| exif.orientation);
    let Some(orientation) = orientation.filter(|&o| (2..=8).contains(&o) && own.is_none()) else {
        return jpeg.to_vec();
    };
    // "Exif\0\0", a little-endian TIFF header, one directory of one entry and no next one.
    let mut block = b"Exif\0\0II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0".to_vec();
    block.extend_from_slice(&orientation.to_le_bytes());
    block.extend_from_slice(&[0, 0, 0, 0, 0, 0]);
    let length = u16::try_from(block.len() + 2).unwrap_or(u16::MAX);
    let mut out = Vec::with_capacity(jpeg.len() + block.len() + 4);
    out.extend_from_slice(&jpeg[..2]);
    out.extend_from_slice(&[0xFF, 0xE1]);
    out.extend_from_slice(&length.to_be_bytes());
    out.extend_from_slice(&block);
    out.extend_from_slice(&jpeg[2..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A JPEG of `width` by `height` grey pixels.
    fn jpeg(width: u32, height: u32) -> Vec<u8> {
        let mut bytes = Vec::new();
        image::DynamicImage::ImageLuma8(image::GrayImage::from_pixel(
            width,
            height,
            image::Luma([90]),
        ))
        .write_to(
            &mut std::io::Cursor::new(&mut bytes),
            image::ImageFormat::Jpeg,
        )
        .unwrap();
        bytes
    }

    /// A raw file as cameras lay one out: a TIFF directory naming the orientation, a small
    /// preview, a large one, and noise where the sensor's data would be.
    fn raw(orientation: u16) -> (Vec<u8>, Vec<u8>) {
        let mut bytes = b"II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0".to_vec();
        bytes.extend_from_slice(&orientation.to_le_bytes());
        bytes.extend_from_slice(&[0, 0, 0, 0, 0, 0]);
        bytes.extend_from_slice(&jpeg(16, 12));
        let large = jpeg(64, 48);
        bytes.extend_from_slice(&large);
        bytes.extend((0..4000_u32).map(|i| u8::try_from(i * 7919 % 251).unwrap_or(0)));
        (bytes, large)
    }

    #[test]
    fn the_largest_preview_is_shown_upright() {
        let (bytes, large) = raw(6);
        assert_eq!(largest_jpeg(&bytes), Some(&large[..]));
        let size = jpegs(&bytes, false)
            .into_iter()
            .max_by_key(Found::pixels)
            .map(|picture| picture.size);
        assert_eq!(size, Some((64, 48)), "the size without the whole picture");
        assert_eq!(exif_in(&bytes).and_then(|exif| exif.orientation), Some(6));
        let shown = upright(&large, Some(6));
        let block = container::exif_block(&shown).expect("an EXIF block");
        assert_eq!(
            exif::parse(block).and_then(|exif| exif.orientation),
            Some(6)
        );
        assert!(image::load_from_memory(&shown).is_ok());
        assert_eq!(upright(&large, Some(1)), large, "upright already");
        assert_eq!(upright(&large, None), large);
    }

    #[test]
    fn a_raw_file_is_read_as_its_preview() -> Result<(), String> {
        let base = crate::files::scratch_folder("raw");
        let result = (|| {
            let (bytes, large) = raw(8);
            let path = base.join("shot.NEF");
            std::fs::write(&path, &bytes).map_err(|e| e.to_string())?;
            assert!(is_raw(&path) && !is_raw(&base.join("shot.jpg")));
            let facts = facts(&path);
            assert_eq!(facts.exif.and_then(|exif| exif.orientation), Some(8));
            assert_eq!(facts.size, Some((64, 48)));
            let read = crate::media::picture::read(&path)?;
            assert_eq!(read, upright(&large, Some(8)));
            let empty = base.join("empty.dng");
            std::fs::write(&empty, b"II*\0\x08\0\0\0\0\0").map_err(|e| e.to_string())?;
            assert!(preview(&empty).is_err(), "no preview, no picture");
            Ok(())
        })();
        std::fs::remove_dir_all(&base).map_err(|e| e.to_string())?;
        result
    }

    #[test]
    fn lossless_sensor_data_and_broken_pictures_are_passed_over() {
        // A lossless frame (SOF3) as Canon and DNG keep sensor data in.
        let mut lossless = vec![
            0xFF, 0xD8, 0xFF, 0xC3, 0x00, 0x0B, 8, 0x10, 0x00, 0x10, 0x00, 1, 1, 0x11, 0,
        ];
        lossless.extend_from_slice(&[0xFF, 0xD9]);
        let small = jpeg(8, 8);
        let mut bytes = lossless.clone();
        bytes.extend_from_slice(&small);
        bytes.extend_from_slice(&jpeg(32, 32)[..100]);
        assert_eq!(largest_jpeg(&bytes), Some(&small[..]));
        assert_eq!(largest_jpeg(&lossless), None);
        assert_eq!(largest_jpeg(b"no pictures here"), None);
        // Starts that each lead a long way and fail cost no more than the work allowed.
        let mut crafted = vec![0xFF, 0xD8, 0xFF];
        for _ in 0..200_000 {
            crafted.extend_from_slice(&[0xFF, 0xE0, 0x00, 0x05, 0xFF, 0xD8, 0xFF]);
        }
        let started = std::time::Instant::now();
        assert_eq!(largest_jpeg(&crafted), None);
        assert!(
            started.elapsed() < std::time::Duration::from_secs(5),
            "{:?}",
            started.elapsed()
        );
        // A frame and a scan that run on into data with no marker cost no more either.
        let mut long = vec![0xFF, 0xD8, 0xFF];
        for _ in 0..1000 {
            long.extend_from_slice(&[0xFF, 0xE0, 0x00, 0x05, 0xFF, 0xD8, 0xFF]);
        }
        long.extend_from_slice(&[0xFF, 0xC0, 0, 11, 8, 0, 8, 0, 8, 1, 1, 0x11, 0]);
        long.extend_from_slice(&[0xFF, 0xDA, 0, 8, 1, 1, 0, 0, 63, 0]);
        long.resize(long.len() + 4 * 1024 * 1024, 0);
        let started = std::time::Instant::now();
        assert_eq!(largest_jpeg(&long), None);
        assert!(
            started.elapsed() < std::time::Duration::from_secs(5),
            "{:?}",
            started.elapsed()
        );
        // A 12-bit frame is not one the decoder reads.
        let mut twelve = jpeg(8, 8);
        let at = twelve.windows(2).position(|w| w == [0xFF, 0xC0]).unwrap();
        twelve[at + 4] = 12;
        assert_eq!(largest_jpeg(&twelve), None);
    }
}
