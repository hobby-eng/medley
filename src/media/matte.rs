//! The soft edge of a mask: the mean over a square, which draws a mask along the photo's edges,
//! and the colour of what is in front, told apart from the colour behind that shines through hair
//! and blurred outlines, so that a part cut out carries no rim of its old background.
use image::{DynamicImage, GenericImageView, GrayImage, Rgb32FImage, Rgba, imageops::FilterType};

/// The longest side of the small copy the colours are gathered on.
const SMALL: u32 = 1024;
/// How far round a point its colours are gathered, as a share of the shorter side.
const AROUND: f32 = 0.02;
/// Less of a side than this near a point, and its colour there is not known.
const LEAST: f32 = 0.004;

/// The mean of the square of `radius` pixels each way round each pixel of `w` × `h` values, cut
/// at the borders.
pub(super) fn boxed(values: &[f32], w: usize, h: usize, radius: usize) -> Vec<f32> {
    let along = |line: &[f32], out: &mut [f32]| {
        let last = line.len().saturating_sub(1);
        let mut sum: f64 = line.iter().take(radius).map(|&v| f64::from(v)).sum();
        for (i, out) in out.iter_mut().enumerate() {
            if let Some(&next) = line.get(i + radius) {
                sum += f64::from(next);
            }
            if i > radius {
                sum -= f64::from(line[i - radius - 1]);
            }
            let count = (i + radius).min(last) + 1 - i.saturating_sub(radius);
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_precision_loss,
                reason = "a mean of a few pixels"
            )]
            {
                *out = (sum / count as f64) as f32;
            }
        }
    };
    if w == 0 || h == 0 {
        return Vec::new();
    }
    let mut across = vec![0.0; values.len()];
    for (line, out) in values.chunks_exact(w).zip(across.chunks_exact_mut(w)) {
        along(line, out);
    }
    let mut done = vec![0.0; across.len()];
    let (mut column, mut out) = (vec![0.0; h], vec![0.0; h]);
    for x in 0..w {
        for (y, cell) in column.iter_mut().enumerate() {
            *cell = across[y * w + x];
        }
        along(&column, &mut out);
        for (y, &value) in out.iter().enumerate() {
            done[y * w + x] = value;
        }
    }
    done
}

/// The colours round each point of a photo: those of what a mask keeps, and those of the rest.
pub(super) struct Edge {
    front: Rgb32FImage,
    behind: Rgb32FImage,
}

impl Edge {
    /// Gathers both colours round every point, on a small copy of the photo.
    pub fn of(image: &DynamicImage, mask: &GrayImage) -> Self {
        let scale = image.width().max(image.height()) as f32 / SMALL as f32;
        let (width, height) = shrunk(image, scale);
        let (small, there) = reduced(image, width, height, |_, _| 1.0);
        let mask = image::imageops::resize(mask, width, height, FilterType::Triangle);
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            clippy::cast_precision_loss,
            reason = "a few pixels"
        )]
        let radius = (width.min(height) as f32 * AROUND).round().max(2.0) as usize;
        // The surer a pixel is of one side, the more its colour counts there: one half in front
        // shows both colours.
        let sure = |part: fn(f32) -> f32| -> Vec<f32> {
            mask.pixels()
                .zip(&there)
                .map(|(p, there)| part(f32::from(p.0[0]) / 255.0).powi(2) * there)
                .collect()
        };
        Self {
            front: gathered(&small, &sure(|part| part), radius),
            behind: gathered(&small, &sure(|part| 1.0 - part), radius),
        }
    }

    /// The colour in front at the point (`x`, `y`), in fractions of the photo, where the photo
    /// shows `seen` and the mask keeps `part` of it: what is left once the colour behind is
    /// taken out (Forté's blur fusion).
    pub fn front(&self, (x, y): (f32, f32), seen: [f32; 3], part: f32) -> [f32; 3] {
        let (front, behind) = (at(&self.front, x, y), at(&self.behind, x, y));
        std::array::from_fn(|c| {
            let expected = part * front[c] + (1.0 - part) * behind[c];
            (front[c] + part * (seen[c] - expected)).clamp(0.0, 1.0)
        })
    }
}

/// The size of `image` with its sides `by` times shorter, never larger than it is.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "a side of a photo, made shorter"
)]
pub(super) fn shrunk(image: &DynamicImage, by: f32) -> (u32, u32) {
    let side = |length: u32| ((length as f32 / by.max(1.0)).round() as u32).max(1);
    (side(image.width()), side(image.height()))
}

/// A copy of the photo `width` × `height` small, and how much of each of its pixels counts, from
/// nothing to one. Each pixel of the photo counts as much as it covers and as `weight` says, so that neither
/// a clear pixel's colour nor one that counts for nothing shines in.
pub(super) fn reduced(
    image: &DynamicImage,
    width: u32,
    height: u32,
    weight: impl Fn(u32, u32) -> f32,
) -> (Rgb32FImage, Vec<f32>) {
    /// What a pixel that counts for nothing gives, for a place where none counts.
    const FAINT: f32 = 1e-5;
    let (w, h) = (u64::from(image.width()), u64::from(image.height()));
    let across = width as usize;
    let mut small = Rgb32FImage::new(width, height);
    let mut cells = vec![[0.0_f32; 3]; across * height as usize];
    for (x, y, Rgba([r, g, b, a])) in image.pixels() {
        let column = u64::from(x) * u64::from(width) / w;
        let row = u64::from(y) * u64::from(height) / h;
        #[expect(clippy::cast_possible_truncation, reason = "within the small copy")]
        let at = row as usize * across + column as usize;
        let there = f32::from(a) / 255.0;
        let counts = weight(x, y) * there;
        let shows = counts + FAINT * there + FAINT * FAINT;
        let [all, count, pixels] = &mut cells[at];
        *all += shows;
        *count += counts;
        *pixels += 1.0;
        for (sum, colour) in small.as_mut()[at * 3..at * 3 + 3].iter_mut().zip([r, g, b]) {
            *sum += f32::from(colour) / 255.0 * shows;
        }
    }
    let counted = cells
        .iter()
        .zip(small.pixels_mut())
        .map(|([all, count, pixels], pixel)| {
            pixel.0 = pixel.0.map(|sum| sum / all.max(f32::MIN_POSITIVE));
            count / pixels.max(1.0)
        })
        .collect();
    (small, counted)
}

/// The photo's colours, each counted as much as `weight` says, gathered from `radius` pixels
/// round each point; where nothing counts, the photo's own.
pub(super) fn gathered(photo: &Rgb32FImage, weight: &[f32], radius: usize) -> Rgb32FImage {
    let (w, h) = (photo.width() as usize, photo.height() as usize);
    let total = boxed(weight, w, h, radius);
    let mut out = photo.clone();
    for c in 0..3 {
        let weighted: Vec<f32> = photo
            .pixels()
            .zip(weight)
            .map(|(p, weight)| p[c] * weight)
            .collect();
        let sums = boxed(&weighted, w, h, radius);
        for ((pixel, sum), total) in out.pixels_mut().zip(sums).zip(&total) {
            if *total > LEAST {
                pixel[c] = sum / total;
            }
        }
    }
    out
}

/// The colour at a point in fractions of the picture, between its nearest pixels.
pub(super) fn at(picture: &Rgb32FImage, x: f32, y: f32) -> [f32; 3] {
    image::imageops::sample_bilinear(picture, x.clamp(0.0, 1.0), y.clamp(0.0, 1.0))
        .map_or([0.0; 3], |p| p.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Luma, Rgb};

    #[test]
    fn a_mean_of_a_square_is_cut_at_the_borders() {
        let values = [0.0, 3.0, 6.0, 9.0];
        assert_eq!(boxed(&values, 4, 1, 1), [1.5, 3.0, 6.0, 7.5]);
        assert_eq!(boxed(&values, 1, 4, 9), [4.5; 4]);
        assert!(boxed(&[], 0, 3, 1).is_empty());
    }

    #[test]
    fn a_small_copy_takes_nothing_from_what_does_not_count() {
        // Red, clear black, and green that does not count, four pixels of each.
        let photo = DynamicImage::ImageRgba8(image::RgbaImage::from_fn(12, 4, |x, _| match x {
            0..=3 => Rgba([255, 0, 0, 255]),
            4..=7 => Rgba([0, 0, 0, 0]),
            _ => Rgba([0, 255, 0, 255]),
        }));
        let (small, counted) = reduced(&photo, 1, 1, |x, _| if x < 8 { 1.0 } else { 0.0 });
        let [r, g, b] = small.get_pixel(0, 0).0;
        assert!(r > 0.999 && g < 0.001 && b < 0.001, "{r} {g} {b}");
        assert!((counted[0] - 1.0 / 3.0).abs() < 1e-6);
        // Where nothing counts, what is there shows.
        let (small, counted) = reduced(&photo, 3, 1, |_, _| 0.0);
        assert!(small.get_pixel(2, 0).0[1] > 0.99);
        assert!(counted.iter().all(|count| *count < 1e-6));
    }

    #[test]
    fn an_edge_that_is_already_clear_keeps_its_colour() {
        // Red with a soft edge to clear black, as after a first Cut out.
        let part = |x: u32| [255, 255, 255, 170, 85, 0, 0, 0][(x / 4) as usize];
        let photo = DynamicImage::ImageRgba8(image::RgbaImage::from_fn(32, 32, |x, _| {
            Rgba([if part(x) == 0 { 0 } else { 200 }, 0, 0, part(x)])
        }));
        let mask = GrayImage::from_fn(32, 32, |x, _| Luma([part(x)]));
        let seen = 200.0 / 255.0;
        let [r, ..] = Edge::of(&photo, &mask).front((0.45, 0.5), [seen, 0.0, 0.0], 0.6);
        assert!((r - seen).abs() < 0.01, "{r}");
    }

    #[test]
    fn the_colour_behind_is_taken_out_of_a_soft_edge() {
        // Red in front of green, half of each in a band between them.
        let part = |x: u32| match x {
            0..=97 => 1.0,
            98..=101 => 0.5,
            _ => 0.0_f32,
        };
        let photo = DynamicImage::ImageRgb32F(Rgb32FImage::from_fn(200, 200, |x, _| {
            Rgb([part(x), 1.0 - part(x), 0.0])
        }));
        let mask = GrayImage::from_fn(200, 200, |x, _| Luma([(part(x) * 255.0).round() as u8]));
        let edge = Edge::of(&photo, &mask);
        let [r, g, _] = edge.front((0.5, 0.5), [0.5, 0.5, 0.0], 0.5);
        assert!(r > 0.8 && g < 0.2, "{r} {g}");
        // What is wholly in front stays as it is.
        let same = edge.front((0.1, 0.5), [0.9, 0.1, 0.0], 1.0);
        assert!(
            same.iter()
                .zip([0.9, 0.1, 0.0])
                .all(|(a, b)| (a - b).abs() < 1e-5)
        );
    }
}
