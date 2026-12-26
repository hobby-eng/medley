//! Image → Select and Cut out: an outline drawn on the photo, a rectangle, an ellipse, a freehand
//! lasso or a polygon, becomes a mask with smooth edges, softened by a feather and turned inside
//! out on request. Cut out keeps only what the mask covers, the rest transparent, and may trim
//! the photo to it; Fill lays a colour over it, and Hide blurs it or turns it into squares. The
//! outline keeps its points in fractions of the photo, so the full photo and its preview agree. A
//! subject found by a model is a mask in place of an outline, which outlines add to or take from.
use super::matte::{self, Edge};
use image::{DynamicImage, GenericImage, GenericImageView, GrayImage, Luma, Rgba};
use std::sync::Arc;

/// The most points an outline keeps; a longer lasso is thinned to this many.
pub const MOST_POINTS: usize = 4096;
/// The widest feather, in thousandths of the photo's shorter side.
pub const MOST_FEATHER: u16 = 100;
/// The most pixels of the copy a blur is made on: a blur has no detail a larger one would keep.
const MOST_BLURRED: f32 = 8e6;
/// Rows of each pixel sampled for the edge's smoothness.
const SUBROWS: u32 = 4;

/// What was drawn, in fractions of the photo, 0 to 1.
#[derive(Clone, Debug, PartialEq)]
pub enum Outline {
    /// A closed shape through these points: a rectangle's four corners, a lasso or a polygon.
    Polygon(Vec<(f64, f64)>),
    /// The ellipse inside the box from (left, top) to (right, bottom).
    Ellipse(f64, f64, f64, f64),
    /// The subject a model found, as the person mended it.
    #[cfg_attr(not(feature = "subject"), allow(dead_code))]
    Found(Arc<Found>),
}

/// How much of each point of a photo is chosen, where no outline says it, and the box, in
/// fractions of the photo, from (left, top) to (right, bottom), round what is.
#[derive(Debug, PartialEq)]
pub struct Found {
    mask: GrayImage,
    bounds: (f64, f64, f64, f64),
}

#[cfg_attr(not(feature = "subject"), allow(dead_code))]
impl Found {
    /// What `mask` chooses; `None` when that is nothing. A trace of a choice counts as none, and
    /// next to all as all, so no haze is left of what is taken away.
    pub fn new(mut mask: GrayImage) -> Option<Self> {
        const TRACE: u8 = 10;
        let mut bounds: Option<(u32, u32, u32, u32)> = None;
        for (x, y, Luma([part])) in mask.enumerate_pixels_mut() {
            if *part < TRACE {
                *part = 0;
                continue;
            }
            if *part > 255 - TRACE {
                *part = 255;
            }
            let (left, top, right, bottom) = bounds.unwrap_or((x, y, x, y));
            bounds = Some((left.min(x), top.min(y), right.max(x), bottom.max(y)));
        }
        let (left, top, right, bottom) = bounds?;
        let (w, h) = (f64::from(mask.width()), f64::from(mask.height()));
        Some(Self {
            mask,
            bounds: (
                f64::from(left) / w,
                f64::from(top) / h,
                f64::from(right + 1) / w,
                f64::from(bottom + 1) / h,
            ),
        })
    }

    /// The same with what `selection` chooses added, or taken away; `None` when nothing is left.
    pub fn mended(&self, selection: &Selection, add: bool) -> Option<Self> {
        let mut mask = self.mask.clone();
        let drawn = selection.mask(mask.width(), mask.height());
        for (part, drawn) in mask.iter_mut().zip(drawn.iter()) {
            *part = if add {
                (*part).max(*drawn)
            } else {
                (*part).min(255 - *drawn)
            };
        }
        Self::new(mask)
    }
}

/// How Hide makes a selection unreadable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hide {
    Blur,
    Squares,
}

/// A selection: its outline, its soft edge and which side of it is chosen.
#[derive(Clone, Debug, PartialEq)]
pub struct Selection {
    pub outline: Outline,
    /// How far the edge fades, in thousandths of the photo's shorter side, 0 to `MOST_FEATHER`.
    pub feather: u16,
    /// Everything outside the outline is chosen instead.
    pub invert: bool,
}

/// The shape of the Select tool's choice: 0 rectangle, 1 ellipse, 2 lasso, 3 polygon.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Rectangle,
    Ellipse,
    Lasso,
    Polygon,
    /// The subject a model found, which no point draws.
    #[cfg(feature = "subject")]
    Found,
}

impl Kind {
    pub fn from_index(index: i32) -> Option<Self> {
        [Self::Rectangle, Self::Ellipse, Self::Lasso, Self::Polygon]
            .get(usize::try_from(index).ok()?)
            .copied()
    }
}

impl Selection {
    /// A selection from points in pixels of a `width` × `height` photo: the rectangle and the
    /// ellipse take the first and last point as opposite corners, a lasso and a polygon need
    /// three points. `None` for too few or too many points, a point outside the photo or an
    /// outline with no area.
    pub fn from_pixels(
        kind: Kind,
        points: &[(u32, u32)],
        (width, height): (u32, u32),
        feather: u16,
        invert: bool,
    ) -> Option<Self> {
        if width == 0 || height == 0 || points.len() > MOST_POINTS {
            return None;
        }
        if points.iter().any(|&(x, y)| x > width || y > height) {
            return None;
        }
        let (w, h) = (f64::from(width), f64::from(height));
        let at = |&(x, y): &(u32, u32)| (f64::from(x) / w, f64::from(y) / h);
        let outline = match kind {
            Kind::Rectangle | Kind::Ellipse => {
                let (a, b) = (at(points.first()?), at(points.last()?));
                let (left, right) = (a.0.min(b.0), a.0.max(b.0));
                let (top, bottom) = (a.1.min(b.1), a.1.max(b.1));
                // At least a pixel each way.
                if (right - left) * w < 1.0 || (bottom - top) * h < 1.0 {
                    return None;
                }
                if kind == Kind::Ellipse {
                    Outline::Ellipse(left, top, right, bottom)
                } else {
                    Outline::Polygon(vec![
                        (left, top),
                        (right, top),
                        (right, bottom),
                        (left, bottom),
                    ])
                }
            }
            Kind::Lasso | Kind::Polygon => {
                let corners: Vec<(f64, f64)> = points.iter().map(at).collect();
                if corners.len() < 3 || area(&corners) * w * h < 1.0 {
                    return None;
                }
                Outline::Polygon(corners)
            }
            #[cfg(feature = "subject")]
            Kind::Found => return None,
        };
        Some(Self {
            outline,
            feather: feather.min(MOST_FEATHER),
            invert,
        })
    }

    /// The feather's reach in pixels of a `width` × `height` photo: three box blurs of this
    /// radius each.
    fn radius(&self, width: u32, height: u32) -> u32 {
        (f64::from(width.min(height)) * f64::from(self.feather) / 1000.0 / 2.0).round() as u32
    }

    /// The box Cut out trims a `width` × `height` photo to: around the outline and as far as
    /// its feather fades, inside the photo; the whole photo for an inverted selection.
    pub fn trim_box(&self, width: u32, height: u32) -> (u32, u32, u32, u32) {
        if self.invert || width == 0 || height == 0 {
            return (0, 0, width, height);
        }
        let (left, top, right, bottom) = match &self.outline {
            Outline::Polygon(points) => points.iter().fold(
                (f64::MAX, f64::MAX, f64::MIN, f64::MIN),
                |(a, b, c, d), &(x, y)| (a.min(x), b.min(y), c.max(x), d.max(y)),
            ),
            &Outline::Ellipse(left, top, right, bottom) => (left, top, right, bottom),
            Outline::Found(found) => found.bounds,
        };
        let reach = f64::from(self.radius(width, height) * 3);
        let (w, h) = (f64::from(width), f64::from(height));
        let x0 = (left * w - reach).floor().clamp(0.0, w - 1.0) as u32;
        let y0 = (top * h - reach).floor().clamp(0.0, h - 1.0) as u32;
        let x1 = ((right * w + reach).ceil().clamp(1.0, w) as u32).max(x0 + 1);
        let y1 = ((bottom * h + reach).ceil().clamp(1.0, h) as u32).max(y0 + 1);
        (x0, y0, x1 - x0, y1 - y0)
    }

    /// How much each pixel of a `width` × `height` photo is chosen, 0 to 255.
    pub fn mask(&self, width: u32, height: u32) -> GrayImage {
        if width == 0 || height == 0 {
            return GrayImage::new(width, height);
        }
        let mut mask = match &self.outline {
            Outline::Found(found) if found.mask.dimensions() == (width, height) => {
                found.mask.clone()
            }
            Outline::Found(found) => image::imageops::resize(
                &found.mask,
                width,
                height,
                image::imageops::FilterType::Triangle,
            ),
            outline => outline.drawn(width, height),
        };
        let radius = self.radius(width, height);
        if radius > 0 {
            // Three box blurs come close to a Gaussian.
            for _ in 0..3 {
                blur(&mut mask, radius);
            }
        }
        if self.invert {
            for pixel in mask.pixels_mut() {
                pixel.0[0] = 255 - pixel.0[0];
            }
        }
        mask
    }
}

impl Outline {
    /// How much of each pixel of a `width` × `height` photo a drawn outline covers.
    fn drawn(&self, width: u32, height: u32) -> GrayImage {
        let mut mask = GrayImage::new(width, height);
        let (w, h) = (f64::from(width), f64::from(height));
        let mut cover = vec![0_f32; width as usize];
        let mut spans = Vec::new();
        // Rows above and below the outline stay empty.
        let (top, bottom) = match self {
            Outline::Polygon(points) => points
                .iter()
                .fold((f64::MAX, f64::MIN), |(t, b), &(_, y)| (t.min(y), b.max(y))),
            &Outline::Ellipse(_, top, _, bottom) => (top, bottom),
            Outline::Found(_) => return mask,
        };
        let first = ((top * h).floor().max(0.0) as u32).min(height);
        let last = ((bottom * h).ceil().max(0.0) as u32).min(height);
        for y in first..last {
            cover.fill(0.0);
            for sub in 0..SUBROWS {
                let row = f64::from(y) + (f64::from(sub) + 0.5) / f64::from(SUBROWS);
                spans.clear();
                match self {
                    Outline::Found(_) => {}
                    Outline::Polygon(points) => crossings(points, w, h, row, &mut spans),
                    &Outline::Ellipse(left, top, right, bottom) => {
                        let (cx, cy) = ((left + right) / 2.0 * w, (top + bottom) / 2.0 * h);
                        let (rx, ry) = ((right - left) / 2.0 * w, (bottom - top) / 2.0 * h);
                        let t = (row - cy) / ry;
                        if t.abs() < 1.0 {
                            let half = rx * (1.0 - t * t).sqrt();
                            spans.extend([cx - half, cx + half]);
                        }
                    }
                }
                for &[from, to] in spans.as_chunks::<2>().0 {
                    add_span(&mut cover, from, to, 1.0 / SUBROWS as f32);
                }
            }
            for (x, amount) in cover.iter().enumerate() {
                let value = (amount.clamp(0.0, 1.0) * 255.0).round() as u8;
                mask.put_pixel(x as u32, y, Luma([value]));
            }
        }
        mask
    }
}

/// The area of a closed outline, by the shoelace formula.
fn area(points: &[(f64, f64)]) -> f64 {
    let n = points.len();
    (0..n)
        .map(|i| {
            let (a, b) = (points[i], points[(i + 1) % n]);
            a.0 * b.1 - b.0 * a.1
        })
        .sum::<f64>()
        .abs()
        / 2.0
}

/// The spans inside the outline along the row at height `row`, as pairs of from and to, by the
/// nonzero rule: a lasso that crosses itself stays filled where its loops overlap.
fn crossings(points: &[(f64, f64)], w: f64, h: f64, row: f64, out: &mut Vec<f64>) {
    let n = points.len();
    let mut edges: Vec<(f64, i32)> = Vec::new();
    for i in 0..n {
        let (a, b) = (points[i], points[(i + 1) % n]);
        let (ax, ay, bx, by) = (a.0 * w, a.1 * h, b.0 * w, b.1 * h);
        if (ay <= row) != (by <= row) {
            let x = ax + (row - ay) / (by - ay) * (bx - ax);
            edges.push((x, if by > ay { 1 } else { -1 }));
        }
    }
    edges.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut winding = 0;
    for (x, direction) in edges {
        let before = winding;
        winding += direction;
        // A span starts where the outline is entered and ends where it is left.
        if (before == 0) != (winding == 0) {
            out.push(x);
        }
    }
}

/// Adds `weight` times the share of each pixel the span from `from` to `to` covers.
fn add_span(cover: &mut [f32], from: f64, to: f64, weight: f32) {
    let width = cover.len() as f64;
    let (from, to) = (from.clamp(0.0, width), to.clamp(0.0, width));
    if to <= from {
        return;
    }
    let (first, last) = (from.floor() as usize, (to.ceil() as usize).min(cover.len()));
    for (x, cell) in cover.iter_mut().enumerate().take(last).skip(first) {
        let left = (x as f64).max(from);
        let right = (x as f64 + 1.0).min(to);
        if right > left {
            *cell += (right - left) as f32 * weight;
        }
    }
}

/// A box blur of `radius` pixels each way, across and then down; the edges repeat.
fn blur(mask: &mut GrayImage, radius: u32) {
    let width = mask.width() as usize;
    let raw: &mut [u8] = mask.as_mut();
    if width == 0 {
        return;
    }
    for row in raw.chunks_exact_mut(width) {
        let smoothed = smooth(row, radius);
        row.copy_from_slice(&smoothed);
    }
    let height = raw.len() / width;
    let mut column = vec![0_u8; height];
    for x in 0..width {
        for (y, cell) in column.iter_mut().enumerate() {
            *cell = raw[y * width + x];
        }
        for (y, value) in smooth(&column, radius).into_iter().enumerate() {
            raw[y * width + x] = value;
        }
    }
}

/// A running mean of `2 × radius + 1` values.
fn smooth(values: &[u8], radius: u32) -> Vec<u8> {
    let n = values.len() as i64;
    let r = i64::from(radius);
    let at = |i: i64| u32::from(values[i.clamp(0, n - 1) as usize]);
    let span = 2 * radius + 1;
    let mut sum: u32 = (-r..=r).map(at).sum();
    let mut out = Vec::with_capacity(values.len());
    for i in 0..n {
        out.push(((sum + span / 2) / span) as u8);
        sum = sum + at(i + r + 1) - at(i - r);
    }
    out
}

/// The photo with only the selection kept, the rest transparent, trimmed to the chosen pixels on
/// request. A pixel nothing is kept of turns black as well as clear, so what was cut away is not
/// in the file under its transparency. The photo keeps its depth: eight bits, sixteen or
/// floating point. The soft edge of a subject a model found is freed of the colour behind it.
pub fn cut_out(image: &DynamicImage, selection: &Selection, trim: bool) -> DynamicImage {
    let mask = selection.mask(image.width(), image.height());
    let edge = matches!(selection.outline, Outline::Found(_)).then(|| Edge::of(image, &mask));
    let size = (image.width().max(1) as f32, image.height().max(1) as f32);
    // The colour in front of a pixel, its colours from 0 to `white`, or `None` where the photo's
    // own stands.
    let front = |x: u32, y: u32, seen: [f32; 3], white: f32, part: u8| {
        let edge = edge.as_ref().filter(|_| (1..255).contains(&part))?;
        let place = ((x as f32 + 0.5) / size.0, (y as f32 + 0.5) / size.1);
        let seen = seen.map(|value| value / white);
        Some(
            edge.front(place, seen, f32::from(part) / 255.0)
                .map(|value| value * white),
        )
    };
    let mut out = match image {
        DynamicImage::ImageRgb16(_)
        | DynamicImage::ImageRgba16(_)
        | DynamicImage::ImageLuma16(_)
        | DynamicImage::ImageLumaA16(_) => {
            let mut pixels = image.to_rgba16();
            for ((x, y, pixel), m) in pixels.enumerate_pixels_mut().zip(mask.pixels()) {
                let [r, g, b, a] = pixel.0;
                if let Some(rgb) = front(x, y, [r, g, b].map(f32::from), 65_535.0, m.0[0]) {
                    let [r, g, b] = rgb.map(|value| value.round() as u16);
                    pixel.0 = [r, g, b, a];
                }
                pixel.0[3] = scale_u16(pixel.0[3], m.0[0]);
                if pixel.0[3] == 0 {
                    pixel.0 = [0; 4];
                }
            }
            DynamicImage::ImageRgba16(pixels)
        }
        DynamicImage::ImageRgb32F(_) | DynamicImage::ImageRgba32F(_) => {
            let mut pixels = image.to_rgba32f();
            for (pixel, m) in pixels.pixels_mut().zip(mask.pixels()) {
                pixel.0[3] *= f32::from(m.0[0]) / 255.0;
                if pixel.0[3] <= 0.0 {
                    pixel.0 = [0.0; 4];
                }
            }
            DynamicImage::ImageRgba32F(pixels)
        }
        _ => {
            let mut pixels = image.to_rgba8();
            for ((x, y, pixel), m) in pixels.enumerate_pixels_mut().zip(mask.pixels()) {
                let [r, g, b, a] = pixel.0;
                if let Some(rgb) = front(x, y, [r, g, b].map(f32::from), 255.0, m.0[0]) {
                    let [r, g, b] = rgb.map(|value| value.round() as u8);
                    pixel.0 = [r, g, b, a];
                }
                pixel.0[3] = scale_u8(pixel.0[3], m.0[0]);
                if pixel.0[3] == 0 {
                    pixel.0 = [0; 4];
                }
            }
            DynamicImage::ImageRgba8(pixels)
        }
    };
    if trim {
        let (x, y, w, h) = selection.trim_box(image.width(), image.height());
        out = out.crop_imm(x, y, w, h);
    }
    out
}

/// The photo with `colour` laid over the selection; at the selection's soft edge the colour
/// fades. A clear pixel takes the colour.
pub fn fill(image: &DynamicImage, selection: &Selection, colour: [u8; 3]) -> DynamicImage {
    let mask = selection.mask(image.width(), image.height());
    each(image, &mask, |pixel, _, amount| {
        super::draw::over(pixel, colour, amount)
    })
}

/// The photo with the selection blurred or turned into squares of one colour each, by `strength`
/// from 1 to 100. The blur takes its colours from the selection alone, so nothing beside it
/// shines in, and nothing of what was there is left to read at the wider strengths.
pub fn hide(image: &DynamicImage, selection: &Selection, how: Hide, strength: u8) -> DynamicImage {
    let (width, height) = image.dimensions();
    let mask = selection.mask(width, height);
    if width == 0 || height == 0 {
        return image.clone();
    }
    let shorter = width.min(height) as f32;
    let share = f32::from(strength.clamp(1, 100)) / 100.0;
    match how {
        Hide::Squares => {
            // From a hundredth to an eighth of the shorter side.
            let side = ((shorter * (0.01 + 0.115 * share)).round() as u32).max(2);
            let pixels = image.to_rgba8();
            let (means, across) = super::effects::means(&pixels, side);
            covered(image, &mask, |x, y| {
                means[((y / side) * across + x / side) as usize]
            })
        }
        Hide::Blur => {
            // Up to a twelfth of the shorter side, made on a copy just large enough for it.
            let radius = (shorter * share / 12.0).max(1.0);
            let most = (width as f32 * height as f32 / MOST_BLURRED).sqrt();
            let by = (radius / 6.0).max(most).max(1.0);
            let (w, h) = matte::shrunk(image, by);
            let (small, part) = matte::reduced(image, w, h, |x, y| {
                f32::from(mask.get_pixel(x, y).0[0]) / 255.0
            });
            let radius = (radius / by).round().max(1.0) as usize;
            // Twice over a square is a smooth blur; the second goes over the colours alone.
            let once = matte::gathered(&small, &part, radius);
            let soft = matte::gathered(&once, &part, radius);
            let (fw, fh) = (width as f32, height as f32);
            covered(image, &mask, |x, y| {
                matte::at(&soft, (x as f32 + 0.5) / fw, (y as f32 + 0.5) / fh)
                    .map(|value| (value.clamp(0.0, 1.0) * 255.0).round() as u8)
            })
        }
    }
}

/// The photo with each pixel `mask` chooses made anew from what it was, its place and how much
/// of it is chosen, from 0 to 1.
fn each(
    image: &DynamicImage,
    mask: &GrayImage,
    make: impl Fn(Rgba<u8>, (u32, u32), f32) -> Rgba<u8>,
) -> DynamicImage {
    let mut out = image.clone();
    let alpha = out.color().has_alpha();
    for (x, y, m) in mask.enumerate_pixels() {
        let amount = f32::from(m.0[0]) / 255.0;
        if amount > 0.0 {
            let Rgba([r, g, b, a]) = out.get_pixel(x, y);
            let pixel = Rgba([r, g, b, if alpha { a } else { 255 }]);
            out.put_pixel(x, y, make(pixel, (x, y), amount));
        }
    }
    out
}

/// The photo with a colour for each pixel in place of its own as far as `mask` says. A pixel
/// stays as clear as it was; a wholly clear one turns black, as what is under it is hidden too.
fn covered(
    image: &DynamicImage,
    mask: &GrayImage,
    colour: impl Fn(u32, u32) -> [u8; 3],
) -> DynamicImage {
    each(image, mask, |Rgba([r, g, b, a]), (x, y), amount| {
        if a == 0 {
            return Rgba([0; 4]);
        }
        let Rgba([r, g, b, _]) = super::draw::over(Rgba([r, g, b, 255]), colour(x, y), amount);
        Rgba([r, g, b, a])
    })
}

fn scale_u8(value: u8, by: u8) -> u8 {
    ((u32::from(value) * u32::from(by) + 127) / 255) as u8
}

fn scale_u16(value: u16, by: u8) -> u16 {
    ((u32::from(value) * u32::from(by) + 127) / 255) as u16
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hiding_a_part_leaves_what_is_clear_clear() {
        // Red cut out before: clear black beside it, and green hidden under clear pixels.
        let photo =
            DynamicImage::ImageRgba8(image::RgbaImage::from_fn(120, 90, |x, y| match (x, y) {
                (0..=39, _) => Rgba([200, 0, 0, 255]),
                (40..=79, _) => Rgba([0, 0, 0, 0]),
                _ => Rgba([0, 255, 0, 0]),
            }));
        let all = Selection {
            outline: Outline::Polygon(vec![(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)]),
            feather: 0,
            invert: false,
        };
        for how in [Hide::Blur, Hide::Squares] {
            let hidden = hide(&photo, &all, how, 60).to_rgba8();
            for (x, y, pixel) in hidden.enumerate_pixels() {
                // Nothing black bleeds into the red, and the hidden green is gone.
                if x < 40 {
                    assert!(
                        pixel[0] >= 198 && pixel[1] < 3,
                        "{how:?} at {x}, {y}: {pixel:?}"
                    );
                    assert_eq!(pixel[3], 255, "{how:?} at {x}, {y}");
                } else {
                    assert_eq!(*pixel, Rgba([0; 4]), "{how:?} at {x}, {y}");
                }
            }
        }
    }

    /// The box around the chosen pixels, as left, top, width and height; `None` when none is.
    fn bounds(mask: &GrayImage) -> Option<(u32, u32, u32, u32)> {
        let (mut left, mut top, mut right, mut bottom) = (u32::MAX, u32::MAX, 0, 0);
        for (x, y, pixel) in mask.enumerate_pixels() {
            if pixel.0[0] > 0 {
                left = left.min(x);
                top = top.min(y);
                right = right.max(x);
                bottom = bottom.max(y);
            }
        }
        (left <= right).then(|| (left, top, right - left + 1, bottom - top + 1))
    }

    fn rect(points: &[(u32, u32)], size: (u32, u32)) -> Selection {
        Selection::from_pixels(Kind::Rectangle, points, size, 0, false).unwrap()
    }

    #[test]
    fn a_rectangle_chooses_its_pixels_exactly() {
        let mask = rect(&[(2, 1), (6, 4)], (10, 8)).mask(10, 8);
        for (x, y, pixel) in mask.enumerate_pixels() {
            let inside = (2..6).contains(&x) && (1..4).contains(&y);
            assert_eq!(pixel.0[0], if inside { 255 } else { 0 }, "{x},{y}");
        }
        assert_eq!(bounds(&mask), Some((2, 1, 4, 3)));
        assert_eq!(
            rect(&[(2, 1), (6, 4)], (10, 8)).trim_box(10, 8),
            (2, 1, 4, 3)
        );
    }

    #[test]
    fn corners_drawn_either_way_make_the_same_rectangle() {
        assert_eq!(
            rect(&[(6, 4), (2, 1)], (10, 8)),
            rect(&[(2, 1), (6, 4)], (10, 8))
        );
    }

    #[test]
    fn an_ellipse_covers_about_its_area_with_soft_edges() {
        let selection =
            Selection::from_pixels(Kind::Ellipse, &[(0, 0), (100, 60)], (100, 60), 0, false)
                .unwrap();
        let mask = selection.mask(100, 60);
        let covered: f64 = mask.pixels().map(|p| f64::from(p.0[0]) / 255.0).sum();
        let expected = std::f64::consts::PI * 50.0 * 30.0;
        assert!(
            (covered - expected).abs() / expected < 0.01,
            "{covered} vs {expected}"
        );
        assert!(
            mask.pixels().any(|p| p.0[0] > 0 && p.0[0] < 255),
            "edges are smooth"
        );
        assert_eq!(mask.get_pixel(0, 0).0[0], 0);
        assert_eq!(mask.get_pixel(50, 30).0[0], 255);
    }

    #[test]
    fn a_polygon_follows_its_points() {
        // A triangle: the right angle at the bottom left.
        let selection = Selection::from_pixels(
            Kind::Polygon,
            &[(0, 0), (0, 40), (40, 40)],
            (40, 40),
            0,
            false,
        )
        .unwrap();
        let mask = selection.mask(40, 40);
        assert_eq!(mask.get_pixel(5, 35).0[0], 255);
        assert_eq!(mask.get_pixel(35, 5).0[0], 0);
        let covered: f64 = mask.pixels().map(|p| f64::from(p.0[0]) / 255.0).sum();
        assert!((covered - 800.0).abs() < 8.0, "{covered}");
    }

    #[test]
    fn a_lasso_crossing_itself_stays_filled_where_it_overlaps() {
        // A square drawn round twice, the second time a little inside: by the even-odd rule
        // the inner square, inside both rounds, would be a hole.
        let points = [
            (10, 10),
            (90, 10),
            (90, 90),
            (10, 90),
            (10, 12),
            (88, 12),
            (88, 88),
            (12, 88),
            (12, 10),
        ];
        let selection = Selection::from_pixels(Kind::Lasso, &points, (100, 100), 0, false).unwrap();
        let mask = selection.mask(100, 100);
        assert_eq!(mask.get_pixel(50, 50).0[0], 255);
        assert_eq!(mask.get_pixel(5, 5).0[0], 0);
    }

    #[test]
    fn too_few_points_or_points_outside_make_no_selection() {
        assert!(
            Selection::from_pixels(Kind::Lasso, &[(0, 0), (5, 5)], (10, 10), 0, false).is_none()
        );
        assert!(
            Selection::from_pixels(Kind::Rectangle, &[(1, 1), (11, 5)], (10, 10), 0, false)
                .is_none()
        );
        assert!(
            Selection::from_pixels(Kind::Rectangle, &[(1, 1), (1, 5)], (10, 10), 0, false)
                .is_none()
        );
        // Three points on one line enclose nothing.
        assert!(
            Selection::from_pixels(Kind::Polygon, &[(0, 0), (5, 5), (9, 9)], (10, 10), 0, false)
                .is_none()
        );
        assert_eq!(Kind::from_index(3), Some(Kind::Polygon));
        assert_eq!(Kind::from_index(4), None);
    }

    #[test]
    fn feather_softens_the_edge_and_invert_turns_it_round() {
        let mut selection = rect(&[(20, 20), (80, 80)], (100, 100));
        selection.feather = 100;
        let mask = selection.mask(100, 100);
        assert_eq!(mask.get_pixel(50, 50).0[0], 255);
        let edge = mask.get_pixel(20, 50).0[0];
        assert!(edge > 60 && edge < 200, "{edge}");
        // The trim keeps the whole fade: three blurs of five pixels.
        assert_eq!(selection.trim_box(100, 100), (5, 5, 90, 90));
        selection.invert = true;
        assert_eq!(selection.trim_box(100, 100), (0, 0, 100, 100));
        let inverted = selection.mask(100, 100);
        assert_eq!(inverted.get_pixel(50, 50).0[0], 0);
        assert_eq!(inverted.get_pixel(0, 0).0[0], 255);
    }

    #[test]
    fn cut_out_makes_the_rest_clear_and_trims() {
        let photo =
            DynamicImage::ImageRgb8(image::RgbImage::from_pixel(10, 8, image::Rgb([9, 8, 7])));
        let selection = rect(&[(2, 1), (6, 4)], (10, 8));
        let kept = cut_out(&photo, &selection, false).to_rgba8();
        assert_eq!(kept.dimensions(), (10, 8));
        assert_eq!(kept.get_pixel(3, 2).0, [9, 8, 7, 255]);
        assert_eq!(
            kept.get_pixel(0, 0).0,
            [0; 4],
            "nothing of what was cut away stays under the transparency"
        );
        let trimmed = cut_out(&photo, &selection, true);
        assert_eq!((trimmed.width(), trimmed.height()), (4, 3));
        assert!(trimmed.to_rgba8().pixels().all(|p| p.0[3] == 255));
        let deep = DynamicImage::ImageRgb16(image::ImageBuffer::from_pixel(
            10,
            8,
            image::Rgb([1000_u16, 2, 3]),
        ));
        assert!(matches!(
            cut_out(&deep, &selection, true),
            DynamicImage::ImageRgba16(_)
        ));
    }

    #[test]
    fn fill_colours_only_the_selection() {
        let photo =
            DynamicImage::ImageRgb8(image::RgbImage::from_pixel(10, 8, image::Rgb([0, 0, 0])));
        let filled = fill(&photo, &rect(&[(2, 1), (6, 4)], (10, 8)), [255, 0, 0]).to_rgb8();
        assert_eq!(filled.get_pixel(3, 2).0, [255, 0, 0]);
        assert_eq!(filled.get_pixel(0, 0).0, [0, 0, 0]);
    }
}
