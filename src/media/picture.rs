//! A picture decoded from bytes by its content, within limits on its size and memory, so a
//! hostile file cannot take the machine's memory. Photos, book pages and covers all go through
//! here.
use image::{DynamicImage, ImageReader, Limits};
use std::io::Cursor;

/// The width and height a picture's header gives, without decoding it: Photoshop's, or what the
/// image crate reads.
pub fn size(bytes: &[u8]) -> Option<(u32, u32)> {
    super::svg::size(bytes)
        .or_else(|| super::psd::size(bytes))
        .or_else(|| super::dicom::size(bytes))
        .or_else(|| reader(Cursor::new(bytes)).ok()?.into_dimensions().ok())
}

/// Whether the first bytes look like a TGA file's header, which carries no mark of its own: no
/// colour map or one, and a kind of picture TGA knows.
fn looks_like_tga(head: &[u8]) -> bool {
    matches!(head, [_, 0 | 1, 1 | 2 | 3 | 9 | 10 | 11, ..])
}

/// A reader of the picture `source` holds, its format known from its first bytes; a TGA file's
/// from the shape of its header. A picture of no format Medley reads gets a reader that says
/// so when it decodes.
pub fn reader<R: std::io::BufRead + std::io::Seek>(source: R) -> std::io::Result<ImageReader<R>> {
    let reader = ImageReader::new(source).with_guessed_format()?;
    if reader.format().is_some() {
        return Ok(reader);
    }
    let mut source = reader.into_inner();
    let tga = looks_like_tga(source.fill_buf()?);
    let mut reader = ImageReader::new(source);
    if tga {
        reader.set_format(image::ImageFormat::Tga);
    }
    Ok(reader)
}

/// What a photo's file says of itself where the bytes Medley decodes are not the file's own: the
/// camera's facts and the picture's pixel size, as stored.
#[derive(Default)]
pub struct Facts {
    pub exif: Option<super::exif::Exif>,
    pub size: Option<(u32, u32)>,
}

/// The bytes Medley decodes for the photo at `path`: a camera raw file's own preview, a HEIF or
/// AVIF picture as PNG through FFmpeg, a font's sheet of letters as PNG, else the file itself.
pub fn read(path: &std::path::Path) -> Result<Vec<u8>, String> {
    if super::font::is_font(path) {
        return super::font::preview(path);
    }
    if super::raw::is_raw(path) {
        return super::raw::preview(path);
    }
    if super::heif::is_heif(path) {
        return crate::platform::video::still(path, &super::heif::transforms(path));
    }
    #[cfg(feature = "medical")]
    if crate::medical::is_volume(path) {
        return crate::medical::preview(path);
    }
    // A DICOM file of many frames may be large: its start holds the first.
    if is_dicom_name(path) {
        return crate::files::read_head(path, 64 * 1024 * 1024);
    }
    crate::files::read_preview(path)
}

/// How much of a DICOM file of many frames is read for all of them.
pub const MOST_OF_FRAMES: u64 = 512 * 1024 * 1024;

/// The bytes `read` gives, and of a DICOM file those of all its frames, where it is looked at
/// closer than for the first of them.
pub fn read_frames(path: &std::path::Path) -> Result<Vec<u8>, String> {
    if is_dicom_name(path) {
        return crate::files::read_head(path, MOST_OF_FRAMES);
    }
    read(path)
}

/// Whether the path names a DICOM file.
pub fn is_dicom_name(path: &std::path::Path) -> bool {
    crate::files::extension_of(path)
        .is_some_and(|extension| super::dicom::EXTENSIONS.contains(&extension.as_str()))
}

/// Whether the bytes `read` gives are the whole file as it is: not for a camera raw file, a HEIF
/// picture, a font or a DICOM file (read only as far as its first frame), whose metadata and hash
/// are the file's, not those bytes'.
pub fn is_own(path: &std::path::Path) -> bool {
    #[cfg(feature = "medical")]
    if crate::medical::is_volume(path) {
        return false;
    }
    !super::raw::is_raw(path)
        && !super::heif::is_heif(path)
        && !super::font::is_font(path)
        && !is_dicom_name(path)
}

/// The facts of a photo whose decoded bytes are not its file's own, from the file.
pub fn facts(path: &std::path::Path) -> Option<Facts> {
    if super::raw::is_raw(path) {
        Some(super::raw::facts(path))
    } else if super::heif::is_heif(path) {
        Some(super::heif::facts(path))
    } else if super::font::is_font(path) {
        Some(Facts {
            exif: None,
            size: Some(super::font::SIZE),
        })
    } else if is_dicom_name(path) {
        let head = crate::files::read_head(path, super::dicom::FACTS).ok()?;
        Some(Facts {
            exif: super::dicom::exif(&head),
            size: super::dicom::size(&head),
        })
    } else {
        None
    }
}

/// The bytes decoded as whatever picture they hold, at most `side` pixels each way and
/// `memory` bytes while decoding.
pub fn decode(bytes: &[u8], side: u32, memory: u64) -> Result<DynamicImage, String> {
    if super::svg::is_svg(bytes) {
        return super::svg::decode(bytes, side, memory);
    }
    if super::psd::is_psd(bytes) {
        return super::psd::decode(bytes, side, memory);
    }
    if super::dicom::is_dicom(bytes) {
        return super::dicom::decode(bytes, side, memory);
    }
    let mut reader = reader(Cursor::new(bytes)).map_err(|e| e.to_string())?;
    reader.limits(limits(side, memory));
    reader.decode().map_err(|e| e.to_string())
}

/// The bytes decoded as a picture of `format` and nothing else, within the same limits.
pub fn decode_as(
    bytes: &[u8],
    format: image::ImageFormat,
    side: u32,
    memory: u64,
) -> Result<DynamicImage, String> {
    let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
    reader.limits(limits(side, memory));
    reader.decode().map_err(|e| e.to_string())
}

/// At most `side` pixels each way and `memory` bytes while decoding.
fn limits(side: u32, memory: u64) -> Limits {
    let mut limits = Limits::default();
    limits.max_alloc = Some(memory);
    limits.max_image_width = Some(side);
    limits.max_image_height = Some(side);
    limits
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icons_and_targa_pictures_are_read() -> Result<(), String> {
        let picture = DynamicImage::ImageRgba8(image::RgbaImage::from_fn(5, 3, |x, y| {
            image::Rgba([
                u8::try_from(x * 50).unwrap_or(0),
                u8::try_from(y * 80).unwrap_or(0),
                9,
                255,
            ])
        }));
        for format in [image::ImageFormat::Tga, image::ImageFormat::Ico] {
            let mut bytes = Vec::new();
            picture
                .write_to(&mut Cursor::new(&mut bytes), format)
                .map_err(|e| e.to_string())?;
            let read = decode(&bytes, 100, 1 << 20)?;
            assert_eq!(read.to_rgba8(), picture.to_rgba8(), "{format:?}");
        }
        assert!(decode(b"not a picture at all", 100, 1 << 20).is_err());
        assert!(!looks_like_tga(b"no"), "too short");
        assert!(!looks_like_tga(&[0, 7, 2]), "no such colour map");
        Ok(())
    }
}
