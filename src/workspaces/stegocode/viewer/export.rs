//! Bounded JPEG export. A target is an upper bound on bytes, never a prediction.
use image::DynamicImage;

pub(super) fn target(mode: i32, value: i32, source: Option<u64>) -> Result<Option<u64>, String> {
    match mode {
        0 => Ok(None),
        1 if (1..=65536).contains(&value) => Ok(Some(value as u64 * 1024)),
        2 if (1..=99).contains(&value) => {
            let size = source.ok_or("Original file size is unavailable.")?;
            Ok(Some(size.saturating_mul((100 - value) as u64) / 100))
        }
        _ => Err("Choose a size from 1–65536 KiB or a reduction from 1–99%.".into()),
    }
}
fn encode(image: &DynamicImage, quality: u8) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, quality)
        .encode_image(image)
        .map_err(|e| e.to_string())?;
    Ok(bytes)
}
pub(super) fn jpeg(image: &DynamicImage, target: Option<u64>) -> Result<Vec<u8>, String> {
    let Some(target) = target else {
        return encode(image, 95);
    };
    let mut best = encode(image, 10)?;
    if best.len() as u64 > target {
        return Err("The target is too small at this resolution. Reduce pixel dimensions or increase the size limit.".into());
    }
    let (mut low, mut high) = (11_u8, 95_u8);
    while low <= high {
        let quality = low + (high - low) / 2;
        let candidate = encode(image, quality)?;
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
        assert!(jpeg(&image, Some(limit))?.len() as u64 <= limit);
        assert!(jpeg(&image, Some(1)).is_err());
        assert_eq!(target(2, 75, Some(10000))?, Some(2500));
        assert_eq!(target(1, 1024, None)?, Some(1048576));
        assert!(target(2, 100, Some(10000)).is_err());
        Ok(())
    }
}
