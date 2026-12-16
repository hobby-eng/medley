//! Tools → Create panorama: photos taken one after another along a row, each overlapping the
//! next, joined into one wide photo.
//!
//! Where each photo lies on the one before is found on small grey copies, over every overlap
//! from a sixth to nine tenths of the width and a few percent up or down, and refined on larger
//! copies to a fraction of their pixel. The comparison takes away each side's mean brightness,
//! so a shot a little brighter or darker than the one before still matches. From those places
//! the panorama's height is chosen so the result stays within Medley's limits, the photos are
//! brought to it, each seam is placed again to the pixel near its middle, and the two photos
//! fade into each other over a narrow band there. The result is cut to the strip every photo
//! covers. Only a shift is found: photos turned or tilted between shots, or taken close up with
//! a wide lens, do not line up, and the steps say how well each pair matched.
use super::edit::{MAX_PIXELS, MAX_SIDE};
use image::{DynamicImage, GrayImage, RgbaImage, imageops};

/// The most photos one panorama takes.
pub const MOST: usize = 24;
/// The height the overlap is first looked for at.
const COARSE: u32 = 96;
/// The height it is refined at.
const FINE: u32 = 384;
/// How far up or down a photo may lie on the one before, as a share of the height.
const DRIFT: f64 = 0.08;
/// The smallest overlap looked for, as a share of the photo before.
const LEAST_OVERLAP: f64 = 0.16;
/// The widest the fade at a seam gets, in pixels of the result.
const BAND: f64 = 64.0;
/// Under this mean difference of grey values, each side's mean taken away, two photos match
/// well.
pub const GOOD: f64 = 10.0;

/// A photo ready to join: its pixels at the most the panorama can use and its grey copies.
pub struct Photo {
    image: RgbaImage,
    coarse: GrayImage,
    fine: GrayImage,
}

impl Photo {
    /// The photo brought to `height`, unless it is lower, with its grey copies.
    pub fn new(image: &DynamicImage, height: u32) -> Self {
        let image = if image.height() > height {
            to_height(image, height)
        } else {
            image.to_rgba8()
        };
        let source = DynamicImage::ImageRgba8(image);
        let coarse = grey(&source, COARSE);
        let fine = grey(&source, FINE);
        let DynamicImage::ImageRgba8(image) = source else {
            unreachable!("made as RGBA above")
        };
        Self {
            image,
            coarse,
            fine,
        }
    }
}

/// A photo at `height`, its shape kept: a fast shrink first when it is far larger, then a
/// careful filter.
fn to_height(image: &DynamicImage, height: u32) -> RgbaImage {
    let height = height.max(1);
    let width = ((f64::from(image.width()) * f64::from(height) / f64::from(image.height())).round()
        as u32)
        .max(1);
    if image.width() > width.saturating_mul(3) && image.height() > height.saturating_mul(3) {
        image
            .thumbnail_exact(width * 2, height * 2)
            .resize_exact(width, height, imageops::FilterType::Lanczos3)
            .to_rgba8()
    } else {
        image
            .resize_exact(width, height, imageops::FilterType::Lanczos3)
            .to_rgba8()
    }
}

/// A grey copy `height` high.
fn grey(image: &DynamicImage, height: u32) -> GrayImage {
    let width = ((f64::from(image.width()) * f64::from(height) / f64::from(image.height())).round()
        as u32)
        .max(1);
    image
        .resize_exact(width, height, imageops::FilterType::Triangle)
        .to_luma8()
}

/// The height the photos are read at: the lowest photo's, made smaller until the photos side by
/// side stay within twice Medley's limits, which bounds the memory they take; the panorama's own
/// height is chosen later, from the overlaps.
pub fn common_height(sizes: &[(u32, u32)]) -> u32 {
    let lowest = sizes.iter().map(|s| s.1).min().unwrap_or(1).max(1);
    let width_at = |height: u32| -> f64 {
        sizes
            .iter()
            .map(|&(w, h)| f64::from(w) * f64::from(height) / f64::from(h.max(1)))
            .sum()
    };
    let mut height = lowest.min(MAX_SIDE);
    #[expect(clippy::cast_precision_loss, reason = "a pixel count far below 2^52")]
    let most = MAX_PIXELS as f64 * 2.0;
    while height > 64
        && (width_at(height) > f64::from(MAX_SIDE) * 2.0
            || width_at(height) * f64::from(height) > most)
    {
        height = height * 9 / 10;
    }
    height
}

/// How the difference of `b` laid at (`dx`, `dy`) on `a` reads, each side's mean over the
/// overlap taken away, within `columns` of `a` and with every `step`th row and column; `None`
/// without enough overlap.
fn difference(
    a: &GrayImage,
    b: &GrayImage,
    (dx, dy): (i64, i64),
    columns: (i64, i64),
    step: usize,
) -> Option<f64> {
    let (aw, ah) = (i64::from(a.width()), i64::from(a.height()));
    let (bw, bh) = (i64::from(b.width()), i64::from(b.height()));
    let (x0, x1) = (dx.max(0).max(columns.0), (dx + bw).min(aw).min(columns.1));
    let (y0, y1) = (dy.max(0), (dy + bh).min(ah));
    if x1 - x0 < 4 || y1 - y0 < 4 {
        return None;
    }
    let (mut sum_a, mut sum_b, mut count) = (0_i64, 0_i64, 0_i64);
    for y in (y0..y1).step_by(step) {
        for x in (x0..x1).step_by(step) {
            sum_a += i64::from(a.get_pixel(x as u32, y as u32).0[0]);
            sum_b += i64::from(b.get_pixel((x - dx) as u32, (y - dy) as u32).0[0]);
            count += 1;
        }
    }
    let shift = (sum_a - sum_b) as f64 / count as f64;
    let mut total = 0.0;
    for y in (y0..y1).step_by(step) {
        for x in (x0..x1).step_by(step) {
            let va = f64::from(a.get_pixel(x as u32, y as u32).0[0]);
            let vb = f64::from(b.get_pixel((x - dx) as u32, (y - dy) as u32).0[0]);
            total += (va - vb - shift).abs();
        }
    }
    Some(total / count as f64)
}

/// The best shift of `b` on `a` among these, with its difference.
fn best(
    a: &GrayImage,
    b: &GrayImage,
    xs: std::ops::RangeInclusive<i64>,
    ys: std::ops::RangeInclusive<i64>,
    columns: (i64, i64),
    step: usize,
) -> Option<((i64, i64), f64)> {
    let mut found: Option<((i64, i64), f64)> = None;
    for dy in ys {
        for dx in xs.clone() {
            if let Some(d) = difference(a, b, (dx, dy), columns, step)
                && found.is_none_or(|(_, best)| d < best)
            {
                found = Some(((dx, dy), d));
            }
        }
    }
    found
}

/// How much brighter `a` is than `b` laid at (`dx`, `dy`) on it, over their overlap, as a
/// factor from 0.5 to 2.
fn brightness(a: &GrayImage, b: &GrayImage, (dx, dy): (i64, i64)) -> f64 {
    let (aw, ah) = (i64::from(a.width()), i64::from(a.height()));
    let (bw, bh) = (i64::from(b.width()), i64::from(b.height()));
    let (x0, x1) = (dx.max(0), (dx + bw).min(aw));
    let (y0, y1) = (dy.max(0), (dy + bh).min(ah));
    let (mut sum_a, mut sum_b) = (1.0_f64, 1.0_f64);
    for y in y0..y1 {
        for x in x0..x1 {
            sum_a += f64::from(a.get_pixel(x as u32, y as u32).0[0]);
            sum_b += f64::from(b.get_pixel((x - dx) as u32, (y - dy) as u32).0[0]);
        }
    }
    (sum_a / sum_b).clamp(0.5, 2.0)
}

/// The place between whole pixels where a parabola through three differences is lowest.
fn between(before: Option<f64>, at: f64, after: Option<f64>) -> f64 {
    match (before, after) {
        (Some(l), Some(r)) => {
            let curve = l - 2.0 * at + r;
            if curve > f64::EPSILON {
                ((l - r) / (2.0 * curve)).clamp(-0.5, 0.5)
            } else {
                0.0
            }
        }
        _ => 0.0,
    }
}

/// Where each photo lies on the one before it, in pixels of the photos as read.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Step {
    pub dx: f64,
    pub dy: f64,
    /// The mean difference of grey values over the overlap, each side's mean taken away, 0 to
    /// 255; under `GOOD` the photos match well.
    pub difference: f64,
    /// How much brighter the photo before is over the overlap, as a factor, 0.5 to 2.
    pub gain: f64,
}

/// Where `b` lies on `a`, in pixels of `a` as read.
fn align(a: &Photo, b: &Photo) -> Option<Step> {
    let everything = (i64::MIN / 4, i64::MAX / 4);
    let w = i64::from(a.coarse.width());
    let drift = (f64::from(COARSE) * DRIFT).ceil() as i64;
    let least = (f64::from(a.coarse.width()) * LEAST_OVERLAP).ceil() as i64;
    // The next photo reaches past this one's right edge by the least overlap at least, so a
    // narrower photo never lands inside a wider one.
    let reach_past = w - i64::from(b.coarse.width()) + least;
    let ((cx, cy), _) = best(
        &a.coarse,
        &b.coarse,
        (w / 10).max(reach_past)..=(w - least),
        -drift..=drift,
        everything,
        1,
    )?;
    // Coarse pixels in fine ones, across by the copies' own widths.
    let kx = f64::from(a.fine.width()) / f64::from(a.coarse.width());
    let ky = f64::from(FINE) / f64::from(COARSE);
    let (gx, gy) = (
        (cx as f64 * kx).round() as i64,
        (cy as f64 * ky).round() as i64,
    );
    let reach = kx.max(ky).ceil() as i64 * 2;
    let ((fx, fy), d) = best(
        &a.fine,
        &b.fine,
        (gx - reach)..=(gx + reach),
        (gy - reach)..=(gy + reach),
        everything,
        1,
    )?;
    let near = |x: i64, y: i64| difference(&a.fine, &b.fine, (x, y), everything, 1);
    let sx = fx as f64 + between(near(fx - 1, fy), d, near(fx + 1, fy));
    let sy = fy as f64 + between(near(fx, fy - 1), d, near(fx, fy + 1));
    Some(Step {
        dx: sx * f64::from(a.image.width()) / f64::from(a.fine.width()),
        dy: sy * f64::from(a.image.height()) / f64::from(FINE),
        difference: d,
        gain: brightness(&a.fine, &b.fine, (fx, fy)),
    })
}

/// The photos, in order from left to right, joined into one panorama, with how well each
/// joined the one before; an error without two photos, past `MOST`, when two photos do not
/// overlap, or without a strip they share. `said` hears how the work goes.
pub fn stitch(photos: Vec<Photo>, said: &dyn Fn(String)) -> Result<(RgbaImage, Vec<Step>), String> {
    if photos.len() < 2 || photos.len() > MOST {
        return Err(format!("A panorama takes 2 to {MOST} photos."));
    }
    let height = photos[0].image.height();
    if photos
        .iter()
        .any(|p| p.image.width() == 0 || p.image.height() != height)
    {
        return Err("The photos must be read at one height.".into());
    }
    said("Finding where the photos overlap…".into());
    let mut steps = Vec::with_capacity(photos.len() - 1);
    for (i, pair) in photos.windows(2).enumerate() {
        let step = align(&pair[0], &pair[1])
            .filter(|step| step.difference <= GOOD * 3.0)
            .ok_or_else(|| {
                format!(
                    "Photos {} and {} do not seem to overlap; nothing was written.",
                    i + 1,
                    i + 2
                )
            })?;
        steps.push(step);
    }
    // The places at the height the photos were read at.
    let mut places = vec![(0.0_f64, 0.0_f64)];
    for step in &steps {
        let &(x, y) = places.last().unwrap_or(&(0.0, 0.0));
        places.push((x + step.dx, y + step.dy));
    }
    let h = f64::from(height);
    let top = places.iter().map(|p| p.1).fold(f64::MIN, f64::max);
    let bottom = places.iter().map(|p| p.1).fold(f64::MAX, f64::min) + h;
    let right = places
        .iter()
        .zip(&photos)
        .map(|(p, photo)| p.0 + f64::from(photo.image.width()))
        .fold(0.0, f64::max);
    let strip = bottom - top;
    if strip < h * 0.5 {
        return Err(
            "The photos do not share enough of their height; were they taken along a row?".into(),
        );
    }
    // The scale that brings the panorama within the limits.
    #[expect(clippy::cast_precision_loss, reason = "a pixel count far below 2^52")]
    let most = MAX_PIXELS as f64;
    let side = f64::from(MAX_SIDE);
    let scale = (side / right)
        .min(side / strip)
        .min((most / (right * strip)).sqrt())
        .min(1.0)
        * 0.995;
    let photos: Vec<RgbaImage> = if scale < 0.995 {
        said("Bringing the photos to the panorama's size…".into());
        let target = (h * scale).floor().max(16.0) as u32;
        photos
            .into_iter()
            .map(|p| to_height(&DynamicImage::ImageRgba8(p.image), target))
            .collect()
    } else {
        photos.into_iter().map(|p| p.image).collect()
    };
    let k = f64::from(photos[0].height()) / h;
    let mut places: Vec<(i64, i64)> = places
        .iter()
        .map(|&(x, y)| ((x * k).round() as i64, (y * k).round() as i64))
        .collect();
    // Each seam placed again to the pixel near its middle, on the photos at their final size.
    said("Placing the seams…".into());
    let reach = (k * h / f64::from(FINE)).ceil() as i64 + 2;
    for i in 0..photos.len() - 1 {
        let (a, b) = (grey_of(&photos[i]), grey_of(&photos[i + 1]));
        let (dx, dy) = (places[i + 1].0 - places[i].0, places[i + 1].1 - places[i].1);
        let middle = (dx + i64::from(a.width())) / 2;
        let band = (middle - 48, middle + 48);
        if let Some(((rx, ry), _)) = best(
            &a,
            &b,
            (dx - reach)..=(dx + reach),
            (dy - reach)..=(dy + reach),
            band,
            2,
        ) {
            let (moved_x, moved_y) = (rx - dx, ry - dy);
            for place in &mut places[i + 1..] {
                place.0 += moved_x;
                place.1 += moved_y;
            }
        }
    }
    // Each photo brought to the first one's brightness, along the row.
    let mut gains = vec![1.0_f32];
    for step in &steps {
        let last = gains.last().copied().unwrap_or(1.0);
        gains.push(last * step.gain as f32);
    }
    said("Joining the photos…".into());
    blend(&photos, &places, &gains)
        .map(|image| (image, steps))
        .ok_or_else(|| "The photos do not share a strip.".into())
}

fn grey_of(image: &RgbaImage) -> GrayImage {
    imageops::grayscale(image)
}

/// The photos laid at their places, each brightened by its gain, each seam in the middle of its
/// overlap and faded over a narrow band, cut to the rows every photo covers and to Medley's
/// limits.
fn blend(photos: &[RgbaImage], places: &[(i64, i64)], gains: &[f32]) -> Option<RgbaImage> {
    let height = i64::from(photos[0].height());
    let top = places.iter().map(|p| p.1).max()?;
    let bottom = places.iter().map(|p| p.1).min()? + height;
    let right = places
        .iter()
        .zip(photos)
        .map(|(p, photo)| p.0 + i64::from(photo.width()))
        .max()?;
    if bottom <= top || right <= 0 {
        return None;
    }
    // Placing the seams again may have moved the photos a few pixels past the limits.
    let out_h = u32::try_from(bottom - top).ok()?.min(MAX_SIDE);
    let widest = (MAX_PIXELS / u64::from(out_h.max(1))).min(u64::from(MAX_SIDE));
    let out_w = u32::try_from(u64::try_from(right).ok()?.min(widest)).ok()?;
    let right = i64::from(out_w);
    // Each seam, between photo i and i + 1: its middle and the band it fades over.
    let seams: Vec<(f64, f64)> = (0..photos.len() - 1)
        .map(|i| {
            let start = places[i + 1].0 as f64;
            let end = (places[i].0 + i64::from(photos[i].width()))
                .min(places[i + 1].0 + i64::from(photos[i + 1].width()))
                as f64;
            let overlap = (end - start).max(1.0);
            ((start + end) / 2.0, (overlap / 4.0).clamp(1.0, BAND))
        })
        .collect();
    // How much photo `i` counts at column `x`: rising over the seam on its left, falling over
    // the one on its right, so two photos always add up to one.
    let weight = |i: usize, x: f64| -> f32 {
        let mut w = 1.0_f64;
        if i > 0 {
            let (middle, band) = seams[i - 1];
            w *= ((x - (middle - band / 2.0)) / band).clamp(0.0, 1.0);
        }
        if i + 1 < photos.len() {
            let (middle, band) = seams[i];
            w *= (((middle + band / 2.0) - x) / band).clamp(0.0, 1.0);
        }
        w as f32
    };
    let mut out = RgbaImage::new(out_w, out_h);
    // Each cell keeps its colour and the weights that made it, so where weights do not add up
    // to one the colour is still right.
    let mut row = vec![[0_f32; 5]; out_w as usize];
    for y in 0..out_h {
        row.fill([0.0; 5]);
        for (i, (photo, &(px, py))) in photos.iter().zip(places).enumerate() {
            let sy = i64::from(y) + top - py;
            if sy < 0 || sy >= i64::from(photo.height()) {
                continue;
            }
            for sx in 0..photo.width() {
                let x = px + i64::from(sx);
                if x < 0 || x >= right {
                    continue;
                }
                let w = weight(i, x as f64 + 0.5);
                if w <= 0.0 {
                    continue;
                }
                let pixel = photo.get_pixel(sx, sy as u32).0;
                let gain = gains.get(i).copied().unwrap_or(1.0);
                let cell = &mut row[x as usize];
                for c in 0..3 {
                    cell[c] += (f32::from(pixel[c]) * gain).min(255.0) * w;
                }
                cell[3] += f32::from(pixel[3]) * w;
                cell[4] += w;
            }
        }
        for (x, cell) in row.iter().enumerate() {
            let total = cell[4].max(f32::EPSILON);
            let value = |c: usize| (cell[c] / total).round().clamp(0.0, 255.0) as u8;
            out.put_pixel(
                x as u32,
                y,
                image::Rgba([value(0), value(1), value(2), value(3)]),
            );
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A value from a fixed hash of a grid point, 0 to 1.
    fn hash(x: i64, y: i64, seed: u64) -> f64 {
        let mut v = (x as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
            ^ (y as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)
            ^ seed;
        v ^= v >> 31;
        v = v.wrapping_mul(0xBF58_476D_1CE4_E5B9);
        v ^= v >> 29;
        (v % 10_000) as f64 / 10_000.0
    }

    /// Smooth noise with points every `cell` pixels.
    fn noise(x: f64, y: f64, cell: f64, seed: u64) -> f64 {
        let (gx, gy) = (x / cell, y / cell);
        let (x0, y0) = (gx.floor() as i64, gy.floor() as i64);
        let (tx, ty) = (gx - gx.floor(), gy - gy.floor());
        let (sx, sy) = (tx * tx * (3.0 - 2.0 * tx), ty * ty * (3.0 - 2.0 * ty));
        let top = hash(x0, y0, seed) * (1.0 - sx) + hash(x0 + 1, y0, seed) * sx;
        let bottom = hash(x0, y0 + 1, seed) * (1.0 - sx) + hash(x0 + 1, y0 + 1, seed) * sx;
        top * (1.0 - sy) + bottom * sy
    }

    /// A wide scene of soft shapes that never repeat, `width` × `height`.
    fn scene(width: u32, height: u32) -> image::RgbImage {
        image::RgbImage::from_fn(width, height, |x, y| {
            let (fx, fy) = (f64::from(x), f64::from(y));
            let v = 255.0
                * (0.5 * noise(fx, fy, 97.0, 1)
                    + 0.3 * noise(fx, fy, 31.0, 2)
                    + 0.2 * noise(fx, fy, 9.0, 3));
            let u = 255.0 * noise(fx, fy, 61.0, 4);
            let v = v.clamp(0.0, 255.0) as u8;
            image::Rgb([v, u.clamp(0.0, 255.0) as u8, 255 - v])
        })
    }

    /// A view of the scene, brightened by `lift`.
    fn view(
        scene: &image::RgbImage,
        (left, top, width, height): (u32, u32, u32, u32),
        lift: u8,
    ) -> Photo {
        let mut part = imageops::crop_imm(scene, left, top, width, height).to_image();
        for pixel in part.pixels_mut() {
            pixel.0 = pixel.0.map(|v| v.saturating_add(lift));
        }
        Photo::new(&DynamicImage::ImageRgb8(part), height)
    }

    #[test]
    fn shifted_views_of_one_scene_are_found_and_joined() {
        let scene = scene(1200, 300);
        let photos = vec![
            view(&scene, (0, 10, 500, 280), 0),
            view(&scene, (350, 14, 500, 280), 12),
            view(&scene, (680, 8, 500, 280), 0),
        ];
        assert_eq!(common_height(&[(500, 280); 3]), 280);
        let (pano, steps) = stitch(photos, &|_| {}).unwrap();
        assert!((steps[0].dx - 350.0).abs() <= 1.0, "{:?}", steps[0]);
        assert!((steps[0].dy - 4.0).abs() <= 1.0, "{:?}", steps[0]);
        assert!((steps[1].dx - 330.0).abs() <= 1.0, "{:?}", steps[1]);
        assert!(
            steps.iter().all(|s| s.difference < GOOD),
            "a brighter shot still matches: {steps:?}"
        );
        assert!(
            (i64::from(pano.width()) - 1180).abs() <= 2,
            "{}",
            pano.width()
        );
        // The shared strip: rows 14 to 288 of the scene.
        assert!(
            (i64::from(pano.height()) - 274).abs() <= 2,
            "{}",
            pano.height()
        );
    }

    #[test]
    fn large_photos_line_up_to_the_pixel() {
        let scene = scene(2600, 1300);
        let photos = vec![
            view(&scene, (0, 20, 1000, 1200), 0),
            view(&scene, (713, 31, 1000, 1200), 0),
            view(&scene, (1437, 12, 1000, 1200), 0),
        ];
        let (pano, steps) = stitch(photos, &|_| {}).unwrap();
        assert!((steps[0].dx - 713.0).abs() <= 1.5, "{:?}", steps[0]);
        assert!((steps[1].dx - 724.0).abs() <= 1.5, "{:?}", steps[1]);
        assert!((steps[1].dy + 19.0).abs() <= 1.5, "{:?}", steps[1]);
        // After the seams are placed again the panorama is exact: the strip starts at row 31
        // of the scene, and a column at the second seam shows the scene.
        let x = 1437 + 150;
        for y in [0, 300, 900] {
            let expected = scene.get_pixel(x, 31 + y);
            let got = pano.get_pixel(x, y);
            let off = (0..3)
                .map(|c| expected.0[c].abs_diff(got.0[c]))
                .max()
                .unwrap_or(0);
            assert!(off <= 3, "row {y}: {expected:?} against {got:?}");
        }
    }

    #[test]
    fn a_narrow_photo_among_wide_ones_leaves_no_dark_band() {
        let scene = scene(2000, 500);
        let photos = vec![
            view(&scene, (0, 0, 900, 450), 0),
            view(&scene, (600, 0, 300 + 250, 450), 0),
            view(&scene, (1000, 0, 900, 450), 0),
        ];
        let (pano, _) = stitch(photos, &|_| {}).unwrap();
        for x in (0..pano.width()).step_by(7) {
            let expected = scene.get_pixel(x, 0);
            let got = pano.get_pixel(x, 0);
            let off = (0..3)
                .map(|c| expected.0[c].abs_diff(got.0[c]))
                .max()
                .unwrap_or(0);
            assert!(off <= 4, "column {x}: {expected:?} against {got:?}");
        }
    }

    #[test]
    fn photos_that_do_not_overlap_are_refused_or_flagged() {
        let scene = scene(1200, 300);
        assert!(stitch(vec![view(&scene, (0, 0, 100, 100), 0)], &|_| {}).is_err());
        let left = view(&scene, (0, 0, 300, 300), 0);
        let other = view(&scene, (900, 0, 300, 300), 0);
        let joined = stitch(vec![left, other], &|_| {});
        assert!(joined.is_err() || joined.unwrap().1[0].difference >= GOOD);
    }
}
