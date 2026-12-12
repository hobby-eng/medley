//! Bounded JPEG export. A size target is an upper bound on bytes, never a prediction.
use image::{DynamicImage, Rgb, RgbImage};

/// How the new JPEG is encoded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Output {
    /// A fixed quality, 1 to 100.
    Quality(u8),
    /// The best quality that stays within this many bytes.
    MaxBytes(u64),
}

/// The output for the save dialog's mode: 0 quality, 1 size limit in KiB, 2 percent smaller than
/// the original file of `source` bytes.
pub(super) fn output(mode: i32, value: i32, source: u64) -> Result<Output, String> {
    match mode {
        0 => u8::try_from(value)
            .ok()
            .filter(|q| (1..=100).contains(q))
            .map(Output::Quality)
            .ok_or_else(|| "Choose a quality from 1 to 100.".into()),
        1 if (1..=65536).contains(&value) => Ok(Output::MaxBytes(value as u64 * 1024)),
        2 if (1..=99).contains(&value) => {
            if source == 0 {
                return Err("The original file size is unknown.".into());
            }
            Ok(Output::MaxBytes(
                source.saturating_mul((100 - value) as u64) / 100,
            ))
        }
        _ => Err("Choose a size from 1–65536 KiB or a reduction from 1–99%.".into()),
    }
}

/// Pixels a JPEG can hold: transparent areas are laid over white.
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

fn encode(image: &DynamicImage, quality: u8) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, quality)
        .encode_image(image)
        .map_err(|e| e.to_string())?;
    Ok(bytes)
}

/// Encodes the image as a new JPEG file.
pub(super) fn jpeg(image: &DynamicImage, output: Output) -> Result<Vec<u8>, String> {
    let image = opaque(image);
    let target = match output {
        Output::Quality(quality) => return encode(&image, quality),
        Output::MaxBytes(target) => target,
    };
    let mut best = encode(&image, 10)?;
    if best.len() as u64 > target {
        return Err("The size limit is too small for this many pixels. Limit the longest side or allow a larger file.".into());
    }
    let (mut low, mut high) = (11_u8, 95_u8);
    while low <= high {
        let quality = low + (high - low) / 2;
        let candidate = encode(&image, quality)?;
        if candidate.len() as u64 <= target {
            best = candidate;
            low = quality + 1;
        } else {
            high = quality - 1;
        }
    }
    Ok(best)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn requested_byte_limit_is_obeyed_or_refused() -> Result<(), String> {
        let image = DynamicImage::ImageRgb8(image::RgbImage::from_fn(64, 64, |x, y| {
            image::Rgb([(x * 19) as u8, (y * 23) as u8, (x * y) as u8])
        }));
        let small = encode(&image, 10)?;
        let large = encode(&image, 95)?;
        let limit = ((small.len() + large.len()) / 2) as u64;
        assert!(jpeg(&image, Output::MaxBytes(limit))?.len() as u64 <= limit);
        assert!(jpeg(&image, Output::MaxBytes(1)).is_err());
        assert_eq!(jpeg(&image, Output::Quality(95))?, large);
        assert_eq!(output(2, 75, 10000)?, Output::MaxBytes(2500));
        assert_eq!(output(1, 1024, 0)?, Output::MaxBytes(1048576));
        assert_eq!(output(0, 80, 0)?, Output::Quality(80));
        assert!(output(0, 0, 0).is_err() && output(0, 101, 0).is_err());
        assert!(output(2, 100, 10000).is_err());
        assert!(output(2, 50, 0).is_err());
        Ok(())
    }

    #[test]
    fn transparent_pixels_are_laid_over_white() -> Result<(), String> {
        let image = DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
            8,
            8,
            image::Rgba([0, 0, 0, 0]),
        ));
        let decoded = image::load_from_memory(&jpeg(&image, Output::Quality(95))?)
            .map_err(|e| e.to_string())?
            .to_rgb8();
        assert!(decoded.get_pixel(4, 4)[0] > 245);
        Ok(())
    }
}
