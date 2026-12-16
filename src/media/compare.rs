//! View → Compare: where two photos differ. The second photo is scaled to the first one's size,
//! so a resized or recompressed copy lines up with its original; each pixel of the result is the
//! difference of the two, brightened so small changes show.
use image::{RgbaImage, imageops};

/// A channel must differ by more than this, of 255, for a pixel to count as changed: JPEG noise
/// of a recompressed copy stays below it.
const NOTICEABLE: u8 = 12;
/// How much the difference image brightens each difference.
const GAIN: u16 = 4;

/// The difference of two photos and the share of their pixels that changed.
pub struct Difference {
    /// Black where the photos agree, brighter where they differ.
    pub image: RgbaImage,
    /// The share of pixels where a channel differs noticeably, 0 to 1.
    pub changed: f64,
}

/// Compares `b` with `a`, at `a`'s size. Transparent parts count as black on both.
pub fn difference(a: &RgbaImage, b: &RgbaImage) -> Difference {
    let (width, height) = a.dimensions();
    let scaled;
    let b = if b.dimensions() == (width, height) {
        b
    } else {
        scaled = imageops::resize(b, width, height, imageops::FilterType::Triangle);
        &scaled
    };
    let mut image = RgbaImage::new(width, height);
    let mut changed = 0u64;
    for ((out, pa), pb) in image.pixels_mut().zip(a.pixels()).zip(b.pixels()) {
        let mut noticed = false;
        for c in 0..3 {
            let va = premultiplied(pa.0[c], pa.0[3]);
            let vb = premultiplied(pb.0[c], pb.0[3]);
            let delta = va.abs_diff(vb);
            noticed |= delta > NOTICEABLE;
            out.0[c] = u8::try_from((u16::from(delta) * GAIN).min(255)).unwrap_or(u8::MAX);
        }
        out.0[3] = 255;
        changed += u64::from(noticed);
    }
    let pixels = u64::from(width) * u64::from(height);
    #[expect(
        clippy::cast_precision_loss,
        reason = "a share for a percentage; the counts stay far below 2^52"
    )]
    let changed = if pixels == 0 {
        0.0
    } else {
        changed as f64 / pixels as f64
    };
    Difference { image, changed }
}

/// A channel over black, as the photo shows on a dark background.
fn premultiplied(value: u8, alpha: u8) -> u8 {
    u8::try_from((u16::from(value) * u16::from(alpha) + 127) / 255).unwrap_or(u8::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    #[test]
    fn the_same_photo_differs_nowhere() {
        let a = RgbaImage::from_fn(8, 6, |x, y| Rgba([(x * 30) as u8, (y * 40) as u8, 90, 255]));
        let result = difference(&a, &a);
        assert!(result.image.pixels().all(|p| p.0 == [0, 0, 0, 255]));
        assert!(result.changed.abs() < f64::EPSILON);
    }

    #[test]
    fn a_changed_corner_shows_brightened_and_counts() {
        let a = RgbaImage::from_pixel(10, 10, Rgba([100, 100, 100, 255]));
        let mut b = a.clone();
        for y in 0..5 {
            for x in 0..5 {
                b.put_pixel(x, y, Rgba([130, 100, 100, 255]));
            }
        }
        // A difference below the threshold shows but does not count.
        b.put_pixel(9, 9, Rgba([105, 100, 100, 255]));
        let result = difference(&a, &b);
        assert_eq!(result.image.get_pixel(0, 0).0, [120, 0, 0, 255]);
        assert_eq!(result.image.get_pixel(9, 9).0, [20, 0, 0, 255]);
        assert!((result.changed - 0.25).abs() < 1e-9);
    }

    #[test]
    fn a_smaller_copy_is_scaled_to_the_first_photo() {
        let a = RgbaImage::from_pixel(40, 20, Rgba([200, 50, 10, 255]));
        let b = RgbaImage::from_pixel(20, 10, Rgba([200, 50, 10, 255]));
        let result = difference(&a, &b);
        assert_eq!(result.image.dimensions(), (40, 20));
        assert!(result.changed.abs() < f64::EPSILON);
    }

    #[test]
    fn transparent_parts_compare_as_black() {
        let a = RgbaImage::from_pixel(2, 2, Rgba([255, 255, 255, 0]));
        let b = RgbaImage::from_pixel(2, 2, Rgba([0, 0, 0, 255]));
        let result = difference(&a, &b);
        assert!(result.changed.abs() < f64::EPSILON);
    }
}
