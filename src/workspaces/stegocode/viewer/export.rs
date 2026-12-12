//! New files in any supported format. A JPEG size target is an upper bound on bytes, never a
//! prediction; the other formats keep every pixel and only pick how hard they compress.
use image::{
    DynamicImage, ImageEncoder, Rgb, RgbImage,
    codecs::{
        bmp::BmpEncoder,
        gif::GifEncoder,
        jpeg::JpegEncoder,
        png::{self, PngEncoder},
        tiff::TiffEncoder,
        webp::WebPEncoder,
    },
    imageops::FilterType,
};
use std::io::Cursor;

/// The formats Medley writes, in the order the save dialog lists them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Format {
    Jpeg,
    Png,
    WebP,
    Tiff,
    Gif,
    Bmp,
}

impl Format {
    /// The format at the dialog's index; JPEG for anything else.
    pub fn from_index(index: i32) -> Self {
        match index {
            1 => Self::Png,
            2 => Self::WebP,
            3 => Self::Tiff,
            4 => Self::Gif,
            5 => Self::Bmp,
            _ => Self::Jpeg,
        }
    }

    /// The file name extension of a new file.
    pub fn extension(self) -> &'static str {
        match self {
            Self::Jpeg => "jpg",
            Self::Png => "png",
            Self::WebP => "webp",
            Self::Tiff => "tif",
            Self::Gif => "gif",
            Self::Bmp => "bmp",
        }
    }

    /// Whether the format can carry an ICC colour profile.
    pub fn keeps_profile(self) -> bool {
        matches!(self, Self::Jpeg | Self::Png | Self::WebP | Self::Tiff)
    }
}

/// How a JPEG is encoded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Quality {
    /// A fixed quality, 1 to 100.
    Fixed(u8),
    /// The best quality that stays within this many bytes.
    MaxBytes(u64),
}

/// How hard PNG compresses: 0 fast, 1 balanced, 2 smallest.
fn png_compression(level: i32) -> png::CompressionType {
    match level {
        0 => png::CompressionType::Fast,
        2 => png::CompressionType::Best,
        _ => png::CompressionType::Default,
    }
}

/// Everything the save dialog decides about a new file.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Output {
    pub format: Format,
    pub quality: Quality,
    /// 0 fast, 1 balanced, 2 smallest; PNG only.
    pub compression: i32,
    pub size: PixelSize,
    /// An ICC profile to embed, when the format can carry one.
    pub profile: Option<Vec<u8>>,
}

/// The pixel size of the new file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PixelSize {
    Original,
    /// The longest side in pixels, when the photo is larger.
    LongestSide(u32),
    /// A percentage of each side, 1 to 400.
    Percent(u32),
}

impl PixelSize {
    /// The image at this size; never larger than 16384 pixels a side.
    pub fn apply(self, image: DynamicImage) -> Result<DynamicImage, String> {
        match self {
            Self::Original => Ok(image),
            Self::LongestSide(side) if image.width() > side || image.height() > side => {
                Ok(image.resize(side, side, FilterType::Lanczos3))
            }
            Self::LongestSide(_) => Ok(image),
            Self::Percent(100) => Ok(image),
            Self::Percent(percent) => {
                let scale = |value: u32| (u64::from(value) * u64::from(percent) / 100).max(1);
                let (w, h) = (scale(image.width()), scale(image.height()));
                let (w, h) = (
                    u32::try_from(w).map_err(|_| "The new size is too large.")?,
                    u32::try_from(h).map_err(|_| "The new size is too large.")?,
                );
                crate::media::edit::resize(&image, w, h)
            }
        }
    }
}

/// The JPEG quality for the dialog's mode: 0 quality, 1 size limit in KB or MB, 2 percent smaller
/// than the original file of `source` bytes.
pub(super) fn quality(
    mode: i32,
    value: i32,
    megabytes: bool,
    source: u64,
) -> Result<Quality, String> {
    match mode {
        0 => u8::try_from(value)
            .ok()
            .filter(|q| (1..=100).contains(q))
            .map(Quality::Fixed)
            .ok_or_else(|| "Choose a quality from 1 to 100.".into()),
        1 if (1..=65536).contains(&value) => {
            let unit: u64 = if megabytes { 1024 * 1024 } else { 1024 };
            Ok(Quality::MaxBytes(u64::from(value.unsigned_abs()) * unit))
        }
        2 if (1..=99).contains(&value) => {
            if source == 0 {
                return Err("The original file size is unknown.".into());
            }
            Ok(Quality::MaxBytes(
                source.saturating_mul(u64::from((100 - value).unsigned_abs())) / 100,
            ))
        }
        _ => Err("Choose a size from 1 to 65536 or a reduction from 1 to 99 %.".into()),
    }
}

/// The ICC colour profile a JPEG, PNG, WebP or TIFF file carries, read from its header only.
pub(super) fn icc_profile(bytes: &[u8]) -> Option<Vec<u8>> {
    use image::ImageDecoder;
    let mut decoder = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?
        .into_decoder()
        .ok()?;
    decoder.icc_profile().ok().flatten()
}

/// Pixels without transparency: transparent areas are laid over white.
fn opaque(image: &DynamicImage) -> DynamicImage {
    if !image.has_alpha() {
        return DynamicImage::ImageRgb8(image.to_rgb8());
    }
    let rgba = image.to_rgba8();
    let flat = RgbImage::from_fn(rgba.width(), rgba.height(), |x, y| {
        let p = rgba.get_pixel(x, y);
        let alpha = u16::from(p[3]);
        let blend = |c: u8| ((u16::from(c) * alpha + 255 * (255 - alpha) + 127) / 255) as u8;
        Rgb([blend(p[0]), blend(p[1]), blend(p[2])])
    });
    DynamicImage::ImageRgb8(flat)
}

/// Eight bits a channel, with alpha only when the image has it.
fn eight_bit(image: &DynamicImage) -> DynamicImage {
    if image.has_alpha() {
        DynamicImage::ImageRgba8(image.to_rgba8())
    } else {
        DynamicImage::ImageRgb8(image.to_rgb8())
    }
}

fn jpeg_bytes(
    image: &DynamicImage,
    quality: u8,
    profile: Option<&[u8]>,
) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    let mut encoder = JpegEncoder::new_with_quality(&mut bytes, quality);
    if let Some(profile) = profile {
        encoder
            .set_icc_profile(profile.to_vec())
            .map_err(|e| e.to_string())?;
    }
    encoder.encode_image(image).map_err(|e| e.to_string())?;
    Ok(bytes)
}

/// A JPEG at a fixed quality, or the best quality within a byte limit.
fn jpeg(image: &DynamicImage, quality: Quality, profile: Option<&[u8]>) -> Result<Vec<u8>, String> {
    let image = opaque(image);
    let target = match quality {
        Quality::Fixed(quality) => return jpeg_bytes(&image, quality, profile),
        Quality::MaxBytes(target) => target,
    };
    let mut best = jpeg_bytes(&image, 10, profile)?;
    if best.len() as u64 > target {
        return Err("The size limit is too small for this many pixels. Make the photo smaller or allow a larger file.".into());
    }
    let (mut low, mut high) = (11_u8, 95_u8);
    while low <= high {
        let quality = low + (high - low) / 2;
        let candidate = jpeg_bytes(&image, quality, profile)?;
        if candidate.len() as u64 <= target {
            best = candidate;
            low = quality + 1;
        } else {
            high = quality - 1;
        }
    }
    Ok(best)
}

/// Encodes `image` as a new file in the output's format.
pub(super) fn encode(image: &DynamicImage, output: &Output) -> Result<Vec<u8>, String> {
    let profile = output
        .profile
        .as_deref()
        .filter(|_| output.format.keeps_profile());
    if output.format == Format::Jpeg {
        return jpeg(image, output.quality, profile);
    }
    let pixels = if output.format == Format::Bmp {
        opaque(image)
    } else {
        eight_bit(image)
    };
    let (width, height, colour) = (pixels.width(), pixels.height(), pixels.color().into());
    let mut bytes = Cursor::new(Vec::new());
    let fail = |e: image::ImageError| e.to_string();
    let icc = |encoder: &mut dyn FnMut(Vec<u8>) -> Result<(), image::error::UnsupportedError>| -> Result<(), String> {
        match profile {
            Some(profile) => encoder(profile.to_vec()).map_err(|e| e.to_string()),
            None => Ok(()),
        }
    };
    match output.format {
        Format::Png => {
            let mut encoder = PngEncoder::new_with_quality(
                &mut bytes,
                png_compression(output.compression),
                png::FilterType::Adaptive,
            );
            icc(&mut |p| encoder.set_icc_profile(p))?;
            encoder
                .write_image(pixels.as_bytes(), width, height, colour)
                .map_err(fail)?;
        }
        Format::WebP => {
            let mut encoder = WebPEncoder::new_lossless(&mut bytes);
            icc(&mut |p| encoder.set_icc_profile(p))?;
            encoder
                .write_image(pixels.as_bytes(), width, height, colour)
                .map_err(fail)?;
        }
        Format::Tiff => {
            let mut encoder = TiffEncoder::new(&mut bytes);
            icc(&mut |p| encoder.set_icc_profile(p))?;
            encoder
                .write_image(pixels.as_bytes(), width, height, colour)
                .map_err(fail)?;
        }
        Format::Gif => {
            let frame = image::Frame::new(pixels.to_rgba8());
            GifEncoder::new(&mut bytes)
                .encode_frames([frame])
                .map_err(fail)?;
        }
        Format::Bmp => {
            BmpEncoder::new(&mut bytes)
                .write_image(pixels.as_bytes(), width, height, colour)
                .map_err(fail)?;
        }
        Format::Jpeg => {}
    }
    Ok(bytes.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> DynamicImage {
        DynamicImage::ImageRgb8(RgbImage::from_fn(64, 48, |x, y| {
            Rgb([(x * 19) as u8, (y * 23) as u8, (x * y) as u8])
        }))
    }

    fn output(format: Format) -> Output {
        Output {
            format,
            quality: Quality::Fixed(90),
            compression: 1,
            size: PixelSize::Original,
            profile: None,
        }
    }

    #[test]
    fn a_jpeg_byte_limit_is_obeyed_or_refused() -> Result<(), String> {
        let image = sample();
        let small = jpeg_bytes(&opaque(&image), 10, None)?;
        let large = jpeg_bytes(&opaque(&image), 95, None)?;
        let limit = ((small.len() + large.len()) / 2) as u64;
        assert!(jpeg(&image, Quality::MaxBytes(limit), None)?.len() as u64 <= limit);
        assert!(jpeg(&image, Quality::MaxBytes(1), None).is_err());
        assert_eq!(jpeg(&image, Quality::Fixed(95), None)?, large);
        assert_eq!(quality(2, 75, false, 10000)?, Quality::MaxBytes(2500));
        assert_eq!(quality(1, 2, true, 0)?, Quality::MaxBytes(2 * 1024 * 1024));
        assert_eq!(quality(1, 300, false, 0)?, Quality::MaxBytes(300 * 1024));
        assert_eq!(quality(0, 80, false, 0)?, Quality::Fixed(80));
        assert!(quality(0, 0, false, 0).is_err() && quality(0, 101, false, 0).is_err());
        assert!(quality(2, 100, false, 10000).is_err() && quality(2, 50, false, 0).is_err());
        Ok(())
    }

    #[test]
    fn every_format_reads_back_with_its_size() -> Result<(), String> {
        for (index, expected) in [
            (0, image::ImageFormat::Jpeg),
            (1, image::ImageFormat::Png),
            (2, image::ImageFormat::WebP),
            (3, image::ImageFormat::Tiff),
            (4, image::ImageFormat::Gif),
            (5, image::ImageFormat::Bmp),
        ] {
            let format = Format::from_index(index);
            let bytes = encode(&sample(), &output(format))?;
            assert_eq!(
                image::guess_format(&bytes).map_err(|e| e.to_string())?,
                expected
            );
            let decoded = image::load_from_memory(&bytes).map_err(|e| e.to_string())?;
            assert_eq!((decoded.width(), decoded.height()), (64, 48), "{format:?}");
        }
        let lossless = image::load_from_memory(&encode(&sample(), &output(Format::WebP))?)
            .map_err(|e| e.to_string())?
            .to_rgb8();
        assert_eq!(lossless, sample().to_rgb8(), "WebP keeps every pixel");
        Ok(())
    }

    #[test]
    fn transparent_pixels_turn_white_only_where_a_format_has_no_alpha() -> Result<(), String> {
        let clear = DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
            8,
            8,
            image::Rgba([0, 0, 0, 0]),
        ));
        let jpeg = image::load_from_memory(&encode(&clear, &output(Format::Jpeg))?)
            .map_err(|e| e.to_string())?
            .to_rgb8();
        assert!(jpeg.get_pixel(4, 4)[0] > 245);
        let png = image::load_from_memory(&encode(&clear, &output(Format::Png))?)
            .map_err(|e| e.to_string())?
            .to_rgba8();
        assert_eq!(png.get_pixel(4, 4)[3], 0);
        Ok(())
    }

    #[test]
    fn pixel_sizes_shrink_or_keep_the_photo() -> Result<(), String> {
        let resized = PixelSize::LongestSide(32).apply(sample())?;
        assert_eq!((resized.width(), resized.height()), (32, 24));
        let kept = PixelSize::LongestSide(500).apply(sample())?;
        assert_eq!(kept.width(), 64);
        let half = PixelSize::Percent(50).apply(sample())?;
        assert_eq!((half.width(), half.height()), (32, 24));
        assert_eq!(Format::from_index(9), Format::Jpeg);
        assert_eq!(Format::Tiff.extension(), "tif");
        assert!(!Format::Gif.keeps_profile());
        Ok(())
    }
}
