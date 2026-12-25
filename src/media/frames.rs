//! Pictures of many frames or pages in one file: a TIFF's pages, the frames of a GIF, an APNG or
//! an animated WebP, and a DICOM file's frames. `count` says how many from the file's own
//! structure, decoding nothing; `decode` gives one of them as Medley shows it, the first as any
//! other picture. A frame of an animation is shown whole, as the animation draws it by then.
pub mod play;

use super::contrast::{Contrast, Greys};
use image::codecs::{gif::GifDecoder, png::PngDecoder, webp::WebPDecoder};
use image::{AnimationDecoder, DynamicImage, ImageDecoder};
use std::io::Cursor;
use std::sync::Arc;

/// The most frames Medley counts and steps through in one file.
pub const MOST: usize = 10_000;

/// How many frames or pages the picture holds: 1 for any picture of one.
pub fn count(bytes: &[u8]) -> usize {
    let counted = if bytes.starts_with(b"GIF8") {
        gif_frames(bytes)
    } else if bytes.starts_with(&super::container::PNG_SIGNATURE) {
        apng_layout(bytes).0
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        webp_frames(bytes)
    } else if matches!(bytes.get(..4), Some(b"II*\0" | b"MM\0*")) {
        tiff_pages(bytes)
    } else if super::dicom::is_dicom(bytes) {
        super::dicom::frames(bytes)
    } else {
        1
    };
    counted.clamp(1, MOST)
}

/// The frame a file shows first when it is not its first: a medical volume's middle slice.
pub fn first(path: &std::path::Path) -> Option<usize> {
    #[cfg(feature = "medical")]
    return crate::medical::first(path);
    #[cfg(not(feature = "medical"))]
    {
        let _ = path;
        None
    }
}

/// Whether the file is a medical volume, unpacked slice by slice on request.
pub fn is_volume(path: &std::path::Path) -> bool {
    #[cfg(feature = "medical")]
    return crate::medical::is_volume(path);
    #[cfg(not(feature = "medical"))]
    {
        let _ = path;
        false
    }
}

/// The file that holds the values of the medical volume at `path`, where it is another one.
pub fn data_beside(path: &std::path::Path) -> Option<std::path::PathBuf> {
    #[cfg(feature = "medical")]
    return crate::medical::data_beside(path);
    #[cfg(not(feature = "medical"))]
    {
        let _ = path;
        None
    }
}

/// The frame shown first and how many there are, for the file at `path` read as `bytes`: a
/// medical volume's middle slice of all its slices, else the first of `count`.
pub fn layout(path: &std::path::Path, bytes: &[u8]) -> (usize, usize) {
    #[cfg(feature = "medical")]
    if crate::medical::is_volume(path) {
        return crate::medical::layout(path).unwrap_or((0, 1));
    }
    let _ = path;
    (0, count(bytes))
}

/// Whether the file is named as a scan, whose greys a window sets.
pub fn is_scan(path: &std::path::Path) -> bool {
    is_volume(path)
        || crate::files::extension_of(path)
            .is_some_and(|extension| super::dicom::EXTENSIONS.contains(&extension.as_str()))
}

/// A frame of a file as it is shown.
pub struct Frame {
    /// What it was decoded from: a medical volume's slice as PNG, else the file's own bytes.
    pub bytes: Arc<Vec<u8>>,
    pub image: DynamicImage,
    /// What a grey scan's window came to.
    pub greys: Option<Greys>,
}

/// Frame `frame` of the file at `path`, from 0, within `side` and `memory`, a scan's greys in
/// the window `contrast` asks for; `known` are the file's bytes where they were read before.
pub fn read(
    path: &std::path::Path,
    frame: usize,
    known: Option<Arc<Vec<u8>>>,
    limits: (u32, u64),
    contrast: &Contrast,
    still: &dyn Fn() -> bool,
) -> Result<Frame, String> {
    #[cfg(feature = "medical")]
    if crate::medical::is_volume(path) {
        let (image, greys) = crate::medical::slice(path, frame, contrast, still)?;
        return Ok(Frame {
            bytes: png_of(&image)?,
            image,
            greys,
        });
    }
    let bytes = match known {
        Some(bytes) => bytes,
        None => Arc::new(super::picture::read_frames(path)?),
    };
    let (image, greys) = decode(&bytes, frame, limits, contrast, still)?;
    Ok(Frame {
        bytes,
        image,
        greys,
    })
}

/// A frame drawn already, `image` upright as it shows, for work on that very one; `known` are the
/// file's bytes where they were read before.
pub fn drawn_before(
    path: &std::path::Path,
    known: Option<Arc<Vec<u8>>>,
    image: DynamicImage,
    greys: Option<Greys>,
) -> Result<Frame, String> {
    let bytes = if is_volume(path) {
        png_of(&image)?
    } else {
        match known {
            Some(bytes) => bytes,
            None => Arc::new(super::picture::read_frames(path)?),
        }
    };
    Ok(Frame {
        bytes,
        image,
        greys,
    })
}

/// A medical volume's slice as the bytes of a picture, for all that looks at a photo's.
fn png_of(image: &DynamicImage) -> Result<Arc<Vec<u8>>, String> {
    let mut png = Vec::new();
    image
        .write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok(Arc::new(png))
}

/// The most pixels the frames before one may cost to draw, so that a crafted animation of
/// thousands of frames on a large canvas never holds the window up for long.
const MOST_WORK: u64 = 1 << 31;

/// Frame `frame` of the picture, from 0, at most `side` pixels each way and `memory` bytes while
/// decoding, a DICOM file's in the window `contrast` asks for; `still` is asked before each frame
/// drawn and stops the drawing when it says no.
pub fn decode(
    bytes: &[u8],
    frame: usize,
    (side, memory): (u32, u64),
    contrast: &Contrast,
    still: &dyn Fn() -> bool,
) -> Result<(DynamicImage, Option<Greys>), String> {
    if super::dicom::is_dicom(bytes) {
        return super::dicom::decode_frame(bytes, frame, (side, memory), contrast);
    }
    drawn(bytes, frame, side, memory, still).map(|image| (image, None))
}

/// Frame `frame` of an animation or a page of a document.
fn drawn(
    bytes: &[u8],
    frame: usize,
    side: u32,
    memory: u64,
    still: &dyn Fn() -> bool,
) -> Result<DynamicImage, String> {
    let error = |e: image::ImageError| e.to_string();
    let limits = || {
        let mut limits = image::Limits::default();
        limits.max_alloc = Some(memory);
        limits.max_image_width = Some(side);
        limits.max_image_height = Some(side);
        limits
    };
    // An animation's frame as it shows by then, the frames before it drawn first, within the
    // work and memory allowed.
    let nth = |frames: image::Frames<'_>, (width, height): (u32, u32), wanted: usize| {
        let canvas = u64::from(width) * u64::from(height);
        // The canvas, the frame drawn, its copy and the picture made.
        if canvas.saturating_mul(16) > memory {
            return Err("The animation needs more memory than Medley gives one photo.".to_owned());
        }
        if canvas.saturating_mul(wanted as u64 + 1) > MOST_WORK {
            return Err("Drawing that frame would draw too many before it.".to_owned());
        }
        for (at, picture) in frames.enumerate() {
            if !still() {
                return Err("Another photo was chosen.".to_owned());
            }
            let picture = picture.map_err(error)?;
            if at == wanted {
                return Ok(DynamicImage::ImageRgba8(picture.into_buffer()));
            }
        }
        Err("The picture has no such frame.".to_owned())
    };
    if bytes.starts_with(b"GIF8") {
        let mut decoder = GifDecoder::new(Cursor::new(bytes)).map_err(error)?;
        decoder.set_limits(limits()).map_err(error)?;
        let size = decoder.dimensions();
        return nth(decoder.into_frames(), size, frame);
    }
    if bytes.starts_with(&super::container::PNG_SIGNATURE) {
        // The default picture is frame 0 when it is no frame of the animation.
        let (_, apart) = apng_layout(bytes);
        if frame < apart {
            return super::picture::decode(bytes, side, memory);
        }
        let mut decoder = PngDecoder::new(Cursor::new(bytes)).map_err(error)?;
        decoder.set_limits(limits()).map_err(error)?;
        let size = decoder.dimensions();
        return nth(
            decoder.apng().map_err(error)?.into_frames(),
            size,
            frame - apart,
        );
    }
    if bytes.starts_with(b"RIFF") {
        let decoder = WebPDecoder::new(Cursor::new(bytes)).map_err(error)?;
        let size = decoder.dimensions();
        if size.0 > side || size.1 > side {
            return Err(format!(
                "The picture is {} × {} pixels; Medley shows up to {side}.",
                size.0, size.1
            ));
        }
        return nth(decoder.into_frames(), size, frame);
    }
    if frame == 0 {
        return super::picture::decode(bytes, side, memory);
    }
    if matches!(bytes.get(..4), Some(b"II*\0" | b"MM\0*")) {
        return tiff_page(bytes, frame, side, memory);
    }
    Err("The picture has one frame.".into())
}

/// The images a GIF holds: its image descriptors, its extensions and their blocks passed over.
fn gif_frames(bytes: &[u8]) -> usize {
    let byte = |at: usize| bytes.get(at).copied();
    // The colour table that follows a descriptor whose flags say it has one.
    let table = |flags: u8| {
        if flags & 0x80 != 0 {
            3 << ((flags & 7) + 1)
        } else {
            0
        }
    };
    // Sub-blocks: a length, then that many bytes, until a length of 0.
    let blocks = |mut at: usize| -> Option<usize> {
        loop {
            let length = usize::from(byte(at)?);
            at += 1 + length;
            if length == 0 {
                return Some(at);
            }
        }
    };
    let Some(screen) = byte(10) else { return 1 };
    let mut at = 13 + table(screen);
    let mut frames = 0;
    while frames < MOST {
        match byte(at) {
            Some(0x2C) => {
                let Some(flags) = byte(at + 9) else { break };
                // Past the descriptor, its table and its code size, to its data.
                match blocks(at + 10 + table(flags) + 1) {
                    Some(next) => at = next,
                    None => break,
                }
                frames += 1;
            }
            Some(0x21) => match blocks(at + 2) {
                Some(next) => at = next,
                None => break,
            },
            _ => break,
        }
    }
    frames.max(1)
}

/// How many pictures an APNG shows: its animation's frames, and its default picture before them
/// where that is no frame of the animation (`1`, else `0`).
fn apng_layout(bytes: &[u8]) -> (usize, usize) {
    let Ok((chunks, _)) = super::container::png_chunks(bytes) else {
        return (1, 0);
    };
    let Some(frames) = chunks
        .iter()
        .find(|chunk| &chunk.kind == b"acTL")
        .and_then(|chunk| chunk.data.get(..4))
        .and_then(|count| usize::try_from(u32::from_be_bytes(count.try_into().ok()?)).ok())
    else {
        return (1, 0);
    };
    // A frame control before the picture data makes the default picture the first frame.
    let first = |kind: &[u8; 4]| chunks.iter().position(|chunk| &chunk.kind == kind);
    let apart = match (first(b"fcTL"), first(b"IDAT")) {
        (Some(control), Some(data)) if control < data => 0,
        _ => 1,
    };
    (frames.saturating_add(apart), apart)
}

/// The frames an animated WebP holds: its ANMF chunks.
fn webp_frames(bytes: &[u8]) -> usize {
    // What follows the length the file states for itself is no part of the picture.
    let stated = bytes
        .get(4..8)
        .and_then(|length| length.try_into().ok())
        .and_then(|length| usize::try_from(u32::from_le_bytes(length)).ok())
        .map_or(bytes.len(), |length| length.saturating_add(8));
    let bytes = &bytes[..stated.min(bytes.len())];
    let mut at = 12;
    let mut frames = 0;
    while let Some(header) = bytes.get(at..at + 8) {
        let length = u32::from_le_bytes([header[4], header[5], header[6], header[7]]);
        if &header[..4] == b"ANMF" {
            frames += 1;
            if frames >= MOST {
                break;
            }
        }
        // A chunk of odd length has a padding byte.
        let Some(next) = usize::try_from(length)
            .ok()
            .and_then(|length| length.checked_add(8 + (length & 1)))
            .and_then(|length| at.checked_add(length))
        else {
            break;
        };
        at = next;
    }
    frames.max(1)
}

/// The pages a TIFF holds: its chain of directories, a loop in it ending the count.
fn tiff_pages(bytes: &[u8]) -> usize {
    let little = bytes.starts_with(b"II");
    let u16_at = |at: usize| {
        let pair: [u8; 2] = bytes.get(at..at + 2)?.try_into().ok()?;
        Some(if little {
            u16::from_le_bytes(pair)
        } else {
            u16::from_be_bytes(pair)
        })
    };
    let u32_at = |at: usize| {
        let four: [u8; 4] = bytes.get(at..at + 4)?.try_into().ok()?;
        usize::try_from(if little {
            u32::from_le_bytes(four)
        } else {
            u32::from_be_bytes(four)
        })
        .ok()
    };
    let mut seen = std::collections::HashSet::new();
    let mut next = u32_at(4);
    while let Some(offset) = next.filter(|&offset| offset != 0) {
        if !seen.insert(offset) || seen.len() > MOST {
            break;
        }
        let Some(entries) = u16_at(offset) else { break };
        next = u32_at(offset + 2 + usize::from(entries) * 12);
    }
    seen.len().max(1)
}

/// Page `page` of a TIFF, from its own directory.
fn tiff_page(bytes: &[u8], page: usize, side: u32, memory: u64) -> Result<DynamicImage, String> {
    use tiff::ColorType;
    use tiff::decoder::{Decoder, DecodingResult, Limits};
    let error = |e: tiff::TiffError| e.to_string();
    let mut limits = Limits::default();
    limits.decoding_buffer_size = usize::try_from(memory).unwrap_or(usize::MAX);
    let mut decoder = Decoder::new(Cursor::new(bytes))
        .map_err(error)?
        .with_limits(limits);
    decoder.seek_to_image(page).map_err(error)?;
    let (width, height) = decoder.dimensions().map_err(error)?;
    if width == 0 || height == 0 || width > side || height > side {
        return Err(format!(
            "The page is {width} × {height} pixels; Medley shows up to {side}."
        ));
    }
    let colour = decoder.colortype().map_err(error)?;
    // The tiff crate turns grey kept with 0 as white, as faxes keep it, the right way round.
    let made = match (colour, decoder.read_image().map_err(error)?) {
        (ColorType::Gray(1), DecodingResult::U8(data)) => {
            // Rows of bits, each row whole bytes.
            let row = (width as usize).div_ceil(8);
            Some(DynamicImage::ImageLuma8(image::GrayImage::from_fn(
                width,
                height,
                |x, y| {
                    let byte = data
                        .get(y as usize * row + x as usize / 8)
                        .copied()
                        .unwrap_or(0);
                    image::Luma([if byte >> (7 - x % 8) & 1 == 1 { 255 } else { 0 }])
                },
            )))
        }
        (ColorType::Gray(8), DecodingResult::U8(data)) => {
            image::GrayImage::from_raw(width, height, data).map(DynamicImage::ImageLuma8)
        }
        (ColorType::CMYK(8), DecodingResult::U8(data)) => {
            // Ink as it is printed: what the colour and the black leave of white.
            let rgb = data
                .as_chunks::<4>()
                .0
                .iter()
                .flat_map(|&[c, m, y, k]| {
                    let part = |ink: u8| {
                        u8::try_from(u16::from(255 - ink) * u16::from(255 - k) / 255).unwrap_or(0)
                    };
                    [part(c), part(m), part(y)]
                })
                .collect();
            image::RgbImage::from_raw(width, height, rgb).map(DynamicImage::ImageRgb8)
        }
        (ColorType::Gray(16), DecodingResult::U16(data)) => {
            image::ImageBuffer::from_raw(width, height, data).map(DynamicImage::ImageLuma16)
        }
        (ColorType::GrayA(8), DecodingResult::U8(data)) => {
            image::GrayAlphaImage::from_raw(width, height, data).map(DynamicImage::ImageLumaA8)
        }
        (ColorType::RGB(8), DecodingResult::U8(data)) => {
            image::RgbImage::from_raw(width, height, data).map(DynamicImage::ImageRgb8)
        }
        (ColorType::RGB(16), DecodingResult::U16(data)) => {
            image::ImageBuffer::from_raw(width, height, data).map(DynamicImage::ImageRgb16)
        }
        (ColorType::RGBA(8), DecodingResult::U8(data)) => {
            image::RgbaImage::from_raw(width, height, data).map(DynamicImage::ImageRgba8)
        }
        (ColorType::RGBA(16), DecodingResult::U16(data)) => {
            image::ImageBuffer::from_raw(width, height, data).map(DynamicImage::ImageRgba16)
        }
        _ => None,
    };
    made.ok_or_else(|| {
        format!(
            "Page {} of this TIFF is kept in a way Medley does not read.",
            page + 1
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Delay, Frame, RgbaImage};

    fn colour(value: u8) -> RgbaImage {
        RgbaImage::from_pixel(4, 3, image::Rgba([value, 255 - value, 0, 255]))
    }

    #[test]
    fn a_gif_counts_and_gives_its_frames() -> Result<(), String> {
        let mut bytes = Vec::new();
        {
            let mut encoder = image::codecs::gif::GifEncoder::new(&mut bytes);
            for value in [10_u8, 120, 240] {
                encoder
                    .encode_frame(Frame::from_parts(
                        colour(value),
                        0,
                        0,
                        Delay::from_numer_denom_ms(100, 1),
                    ))
                    .map_err(|e| e.to_string())?;
            }
        }
        assert_eq!(count(&bytes), 3);
        let third = drawn(&bytes, 2, 100, 1 << 20, &|| true)?.to_rgba8();
        assert!(
            third.get_pixel(0, 0).0[0] > 200,
            "{:?}",
            third.get_pixel(0, 0)
        );
        assert!(drawn(&bytes, 5, 100, 1 << 20, &|| true).is_err());
        assert!(
            drawn(&bytes, 1, 100, 1 << 20, &|| false).is_err(),
            "stopped"
        );
        Ok(())
    }

    #[test]
    fn a_tiff_counts_and_gives_its_pages() -> Result<(), String> {
        let mut bytes = Vec::new();
        {
            let mut encoder = tiff::encoder::TiffEncoder::new(Cursor::new(&mut bytes))
                .map_err(|e| e.to_string())?;
            for value in [30_u8, 200] {
                let page = vec![value; 4 * 3 * 3];
                encoder
                    .write_image::<tiff::encoder::colortype::RGB8>(4, 3, &page)
                    .map_err(|e| e.to_string())?;
            }
        }
        assert_eq!(count(&bytes), 2);
        assert_eq!(
            drawn(&bytes, 1, 100, 1 << 20, &|| true)?
                .to_rgb8()
                .get_pixel(0, 0)
                .0,
            [200; 3]
        );
        assert_eq!(
            drawn(&bytes, 0, 100, 1 << 20, &|| true)?
                .to_rgb8()
                .get_pixel(0, 0)
                .0,
            [30; 3]
        );
        // A directory that points back at itself counts once.
        let mut looped = bytes.clone();
        let first = usize::try_from(u32::from_le_bytes(looped[4..8].try_into().unwrap())).unwrap();
        let entries = usize::from(u16::from_le_bytes(
            looped[first..first + 2].try_into().unwrap(),
        ));
        let next = first + 2 + entries * 12;
        looped[next..next + 4].copy_from_slice(&u32::try_from(first).unwrap().to_le_bytes());
        assert_eq!(count(&looped), 1);
        Ok(())
    }

    /// A TIFF of two pages of 8 by 1 pixels at one bit, kept as faxes keep them, 0 for white:
    /// the first pixel of each black, the rest white.
    fn fax_pages() -> Vec<u8> {
        let mut bytes = b"II*\0".to_vec();
        bytes.extend(8_u32.to_le_bytes());
        // Each page: a directory of 9 entries, then its next directory's place, then its one
        // byte of picture.
        let directory = 2 + 9 * 12 + 4;
        for page in 0..2_u32 {
            let start = 8 + page * (directory + 2);
            let data = start + directory;
            let next = if page == 0 { start + directory + 2 } else { 0 };
            bytes.extend(9_u16.to_le_bytes());
            for (tag, value) in [
                (256_u16, 8_u32),
                (257, 1),
                (258, 1),
                (259, 1),
                (262, 0),
                (273, data),
                (277, 1),
                (278, 1),
                (279, 1),
            ] {
                bytes.extend(tag.to_le_bytes());
                let kind: u16 = if matches!(tag, 256 | 257 | 273 | 278 | 279) {
                    4
                } else {
                    3
                };
                bytes.extend(kind.to_le_bytes());
                bytes.extend(1_u32.to_le_bytes());
                bytes.extend(value.to_le_bytes());
            }
            bytes.extend(next.to_le_bytes());
            bytes.extend([0b1000_0000, 0]);
        }
        bytes
    }

    #[test]
    fn a_fax_page_shows_black_on_white() -> Result<(), String> {
        let bytes = fax_pages();
        assert_eq!(count(&bytes), 2);
        let second = drawn(&bytes, 1, 100, 1 << 20, &|| true)?.to_luma8();
        assert_eq!(
            (second.get_pixel(0, 0).0, second.get_pixel(1, 0).0),
            ([0], [255])
        );
        let first = drawn(&bytes, 0, 100, 1 << 20, &|| true)?.to_luma8();
        assert_eq!(first.as_raw(), second.as_raw(), "every page alike");
        Ok(())
    }

    #[test]
    fn a_picture_of_one_frame_counts_one() -> Result<(), String> {
        let mut png = Vec::new();
        DynamicImage::ImageRgba8(colour(5))
            .write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
            .map_err(|e| e.to_string())?;
        assert_eq!(count(&png), 1);
        assert_eq!(count(b"GIF89a"), 1);
        assert_eq!(count(b"nothing"), 1);
        // Frames past the end a WebP states are none of its own.
        let frame = [&b"ANMF"[..], &2_u32.to_le_bytes(), &[0; 2]].concat();
        let animated = [
            &b"RIFF"[..],
            &24_u32.to_le_bytes(),
            b"WEBP",
            &frame,
            &frame,
            &frame,
        ]
        .concat();
        assert_eq!(count(&animated), 2);
        Ok(())
    }
}
