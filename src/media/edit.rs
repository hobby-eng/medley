//! Pixel operations of the editor. Each one returns a new image and leaves its input unchanged.

use super::colour;
use image::{DynamicImage, imageops::FilterType};

/// The longest side a resize may produce.
pub const MAX_SIDE: u32 = 16_384;
/// The most pixels a resize may produce, about 128 MiB as RGBA.
pub const MAX_PIXELS: u64 = 32_000_000;

/// A quarter turn clockwise, a half turn or a quarter turn counter-clockwise.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    /// 90° clockwise.
    Right,
    /// 180°.
    Half,
    /// 90° counter-clockwise.
    Left,
}

/// The mirror direction of a flip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    /// Left and right change places.
    Horizontal,
    /// Top and bottom change places.
    Vertical,
}

/// A rectangle in pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rect {
    /// Left edge.
    pub x: u32,
    /// Top edge.
    pub y: u32,
    /// Width, at least 1 for a real area.
    pub w: u32,
    /// Height, at least 1 for a real area.
    pub h: u32,
}

/// A rectangle in fractions of the image it was drawn on. The same area then fits the full photo
/// and its reduced preview.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

impl Area {
    /// The area of a pixel rectangle on a `width` × `height` image; `None` when it is empty or
    /// reaches outside the image.
    pub fn from_pixels(rect: Rect, width: u32, height: u32) -> Option<Self> {
        if width == 0 || height == 0 || rect.w == 0 || rect.h == 0 {
            return None;
        }
        if rect.x.checked_add(rect.w)? > width || rect.y.checked_add(rect.h)? > height {
            return None;
        }
        let (width, height) = (f64::from(width), f64::from(height));
        Some(Self {
            x: f64::from(rect.x) / width,
            y: f64::from(rect.y) / height,
            w: f64::from(rect.w) / width,
            h: f64::from(rect.h) / height,
        })
    }

    /// The pixel rectangle on an image of the given size, always inside it and at least 1 × 1.
    pub fn pixels(&self, width: u32, height: u32) -> Rect {
        let (x, w) = span(self.x, self.w, width);
        let (y, h) = span(self.y, self.h, height);
        Rect { x, y, w, h }
    }
}

/// Start and length of one side of an area on `size` pixels.
fn span(start: f64, length: f64, size: u32) -> (u32, u32) {
    let size = f64::from(size.max(1));
    let first = (start * size).round().clamp(0.0, size - 1.0);
    let end = ((start + length) * size).round().clamp(first + 1.0, size);
    (first as u32, (end - first) as u32)
}

/// Turns the image by a quarter or a half turn.
pub fn turn(image: &DynamicImage, turn: Turn) -> DynamicImage {
    match turn {
        Turn::Right => image.rotate90(),
        Turn::Half => image.rotate180(),
        Turn::Left => image.rotate270(),
    }
}

/// Mirrors the image.
pub fn flip(image: &DynamicImage, axis: Axis) -> DynamicImage {
    match axis {
        Axis::Horizontal => image.fliph(),
        Axis::Vertical => image.flipv(),
    }
}

/// The largest straightening, in tenths of a degree either way.
pub const MAX_STRAIGHTEN: i16 = 450;

/// The size of a `width` × `height` photo turned by `tenths` of a degree and cut to the largest
/// area of the same shape that lies wholly inside it, so no corner is left empty.
pub fn straightened_size(width: u32, height: u32, tenths: i16) -> (u32, u32) {
    let angle = f64::from(tenths.clamp(-MAX_STRAIGHTEN, MAX_STRAIGHTEN))
        .abs()
        .to_radians()
        / 10.0;
    let (sin, cos) = angle.sin_cos();
    let (w, h) = (f64::from(width), f64::from(height));
    // The area's corners, turned back, must stay inside the photo on both axes.
    let scale = (w / (w * cos + h * sin))
        .min(h / (w * sin + h * cos))
        .min(1.0);
    let side = |length: f64| (length * scale).floor().max(1.0) as u32;
    (side(w), side(h))
}

/// Turns the photo by `tenths` of a degree, clockwise when positive, about its centre, and keeps
/// the largest area of the same shape inside the turned photo (`straightened_size`). Pixels are
/// read between their neighbours (bilinear); 16-bit photos stay 16-bit.
pub fn straighten(image: &DynamicImage, tenths: i16) -> DynamicImage {
    if tenths == 0 {
        return image.clone();
    }
    let (width, height) = straightened_size(image.width(), image.height(), tenths);
    let angle = f64::from(tenths.clamp(-MAX_STRAIGHTEN, MAX_STRAIGHTEN)).to_radians() / 10.0;
    let (sin, cos) = angle.sin_cos();
    let (cx, cy) = (
        f64::from(image.width()) / 2.0,
        f64::from(image.height()) / 2.0,
    );
    let (ox, oy) = (f64::from(width) / 2.0, f64::from(height) / 2.0);
    // Turned back by the angle, about both centres.
    remap(image, width, height, |x, y| {
        let (u, v) = (x - ox, y - oy);
        (cos * u + sin * v + cx, -sin * u + cos * v + cy)
    })
}

/// What shows where the photo does not reach: in the corners of a turn, or round the photo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Behind {
    Colour([u8; 3]),
    /// Nothing: a transparent part.
    Clear,
    /// The photo itself, larger and blurred.
    Blurred,
}

/// The most pixels of a picture made larger by a turn or by room round it.
const MOST_ROOM: u64 = 120_000_000;

/// Refuses a picture with room round the photo that would be too large.
pub(super) fn check_room((width, height): (u32, u32)) -> Result<(), String> {
    if width.max(height) > 2 * MAX_SIDE || u64::from(width) * u64::from(height) > MOST_ROOM {
        return Err(format!(
            "The picture would be {width} × {height} pixels, which is too large."
        ));
    }
    Ok(())
}

/// The size of a `width` × `height` photo turned by `tenths` of a degree with nothing cut off.
pub fn turned_size(width: u32, height: u32, tenths: i16) -> (u32, u32) {
    let (sin, cos) = (f64::from(tenths) / 10.0).to_radians().sin_cos();
    let (w, h) = (f64::from(width), f64::from(height));
    // A quarter turn is exact, whatever the last digit of its sine.
    let side = |length: f64| (length - 1e-6).ceil().max(1.0) as u32;
    (
        side(w * cos.abs() + h * sin.abs()),
        side(w * sin.abs() + h * cos.abs()),
    )
}

/// Turns the photo by `tenths` of a degree, clockwise when positive, with nothing cut off; the
/// corners show what is `behind`.
pub fn turn_whole(
    image: &DynamicImage,
    tenths: i16,
    behind: Behind,
) -> Result<DynamicImage, String> {
    if tenths % 3600 == 0 {
        return Ok(image.clone());
    }
    let (width, height) = turned_size(image.width(), image.height(), tenths);
    check_room((width, height))?;
    let (w, h) = (f64::from(image.width()), f64::from(image.height()));
    let (sin, cos) = (f64::from(tenths) / 10.0).to_radians().sin_cos();
    let (ox, oy) = (f64::from(width) / 2.0, f64::from(height) / 2.0);
    let map = |x: f64, y: f64| {
        let (u, v) = (x - ox, y - oy);
        (cos * u + sin * v + w / 2.0, -sin * u + cos * v + h / 2.0)
    };
    // How much of the pixel round a point lies in the photo.
    let inside = |x: f64, y: f64| (x.min(w - x).min(y).min(h - y) + 0.5).clamp(0.0, 1.0);
    let turned = if is_float(image) {
        DynamicImage::ImageRgba32F(read_through(
            &image.to_rgba32f(),
            width,
            height,
            &map,
            &inside,
        ))
    } else if is_deep(image) {
        DynamicImage::ImageRgba16(read_through(
            &image.to_rgba16(),
            width,
            height,
            &map,
            &inside,
        ))
    } else {
        DynamicImage::ImageRgba8(read_through(
            &image.to_rgba8(),
            width,
            height,
            &map,
            &inside,
        ))
    };
    Ok(match behind {
        Behind::Clear => turned,
        _ => {
            let mut whole = backdrop(image, width, height, behind);
            let own = image.color().has_alpha();
            laid_on(&mut whole, &turned, (0, 0));
            if own { whole } else { without_alpha(whole) }
        }
    })
}

/// The photo with room round it: `sides` pixels at its left, top, right and bottom, showing what
/// is `behind`.
pub fn pad(
    image: &DynamicImage,
    [left, top, right, bottom]: [u32; 4],
    behind: Behind,
) -> Result<DynamicImage, String> {
    if [left, top, right, bottom] == [0; 4] {
        return Ok(image.clone());
    }
    let side = |own: u32, a: u32, b: u32| own.saturating_add(a).saturating_add(b);
    let (width, height) = (
        side(image.width(), left, right),
        side(image.height(), top, bottom),
    );
    check_room((width, height))?;
    let own = image.color().has_alpha();
    let mut whole = backdrop(image, width, height, behind);
    // A photo with clear parts keeps them: it takes the place of what is behind it.
    let photo = if whole.color() == image.color() {
        std::borrow::Cow::Borrowed(image)
    } else {
        std::borrow::Cow::Owned(like(image, &whole))
    };
    put(&mut whole, &photo, (left, top));
    Ok(if own || behind == Behind::Clear {
        whole
    } else {
        without_alpha(whole)
    })
}

/// A picture of `width` × `height` with transparency, at the photo's depth, that shows only what
/// is `behind` it.
fn backdrop(image: &DynamicImage, width: u32, height: u32, behind: Behind) -> DynamicImage {
    let kind = if is_float(image) {
        image::ColorType::Rgba32F
    } else if is_deep(image) {
        image::ColorType::Rgba16
    } else {
        image::ColorType::Rgba8
    };
    let filled = |[r, g, b]: [u8; 3]| {
        let mut out = DynamicImage::new(width, height, kind);
        match &mut out {
            DynamicImage::ImageRgba8(pixels) => {
                pixels.pixels_mut().for_each(|p| p.0 = [r, g, b, 255]);
            }
            DynamicImage::ImageRgba16(pixels) => {
                let [r, g, b] = [r, g, b].map(|c| u16::from(c) * 257);
                pixels.pixels_mut().for_each(|p| p.0 = [r, g, b, u16::MAX]);
            }
            DynamicImage::ImageRgba32F(pixels) => {
                let [r, g, b] = [r, g, b].map(|c| f32::from(c) / 255.0);
                pixels.pixels_mut().for_each(|p| p.0 = [r, g, b, 1.0]);
            }
            _ => {}
        }
        out
    };
    match behind {
        Behind::Clear => DynamicImage::new(width, height, kind),
        Behind::Colour(colour) => filled(colour),
        Behind::Blurred => {
            // A blur has no detail: made small, then stretched.
            let shrink = 256.0 / f64::from(width.max(height));
            let side = |length: u32| ((f64::from(length) * shrink).round() as u32).clamp(1, 256);
            let small = DynamicImage::ImageRgb8(opaque_on(image, 256, [255; 3]))
                .resize_to_fill(side(width), side(height), FilterType::Triangle)
                .blur(10.0)
                .resize_exact(width, height, FilterType::Triangle);
            like(&small, &DynamicImage::new(0, 0, kind))
        }
    }
}

/// A copy of the photo no longer than `longest`, its clear parts on `colour`.
fn opaque_on(image: &DynamicImage, longest: u32, colour: [u8; 3]) -> image::RgbImage {
    let small = if image.width().max(image.height()) > longest {
        image.thumbnail(longest, longest)
    } else {
        image.clone()
    };
    flatten(&small, colour).to_rgb8()
}

/// `image` in the colour type of `like`.
fn like(image: &DynamicImage, like: &DynamicImage) -> DynamicImage {
    match like {
        DynamicImage::ImageRgba16(_) => DynamicImage::ImageRgba16(image.to_rgba16()),
        DynamicImage::ImageRgba32F(_) => DynamicImage::ImageRgba32F(image.to_rgba32f()),
        _ => DynamicImage::ImageRgba8(image.to_rgba8()),
    }
}

/// The picture without transparency, which it does not use, at its depth.
fn without_alpha(image: DynamicImage) -> DynamicImage {
    match image {
        DynamicImage::ImageRgba16(_) => DynamicImage::ImageRgb16(image.to_rgb16()),
        DynamicImage::ImageRgba32F(_) => DynamicImage::ImageRgb32F(image.to_rgb32f()),
        _ => DynamicImage::ImageRgb8(image.to_rgb8()),
    }
}

/// Puts `photo` in the place of what `whole` shows at (`x`, `y`); both have one colour type.
fn put(whole: &mut DynamicImage, photo: &DynamicImage, (x, y): (u32, u32)) {
    use image::imageops::replace;
    let (x, y) = (i64::from(x), i64::from(y));
    match (whole, photo) {
        (DynamicImage::ImageRgba8(whole), DynamicImage::ImageRgba8(photo)) => {
            replace(whole, photo, x, y);
        }
        (DynamicImage::ImageRgba16(whole), DynamicImage::ImageRgba16(photo)) => {
            replace(whole, photo, x, y);
        }
        (DynamicImage::ImageRgba32F(whole), DynamicImage::ImageRgba32F(photo)) => {
            replace(whole, photo, x, y);
        }
        _ => {}
    }
}

/// Lays `photo` over what `whole` shows at (`x`, `y`), which shines through its clear parts; both
/// have one colour type.
fn laid_on(whole: &mut DynamicImage, photo: &DynamicImage, (x, y): (u32, u32)) {
    use image::imageops::overlay;
    let (x, y) = (i64::from(x), i64::from(y));
    match (whole, photo) {
        (DynamicImage::ImageRgba8(whole), DynamicImage::ImageRgba8(photo)) => {
            overlay(whole, photo, x, y);
        }
        (DynamicImage::ImageRgba16(whole), DynamicImage::ImageRgba16(photo)) => {
            overlay(whole, photo, x, y);
        }
        (DynamicImage::ImageRgba32F(whole), DynamicImage::ImageRgba32F(photo)) => {
            overlay(whole, photo, x, y);
        }
        _ => {}
    }
}

/// A new `width` × `height` image whose pixel at a point (its centre, in pixels) is read from
/// `image` at the point `map` gives, between pixels (bilinear) with colour weighed by
/// transparency; 16-bit and floating-point photos keep their depth and the colour type stays.
pub(crate) fn remap(
    image: &DynamicImage,
    width: u32,
    height: u32,
    map: impl Fn(f64, f64) -> (f64, f64),
) -> DynamicImage {
    let all = |_: f64, _: f64| 1.0;
    let read = if is_float(image) {
        DynamicImage::ImageRgba32F(read_through(&image.to_rgba32f(), width, height, &map, &all))
    } else if is_deep(image) {
        DynamicImage::ImageRgba16(read_through(&image.to_rgba16(), width, height, &map, &all))
    } else {
        DynamicImage::ImageRgba8(read_through(&image.to_rgba8(), width, height, &map, &all))
    };
    same_kind(read, image)
}

/// Whether the photo holds floating-point values, which may pass 1.0.
fn is_float(image: &DynamicImage) -> bool {
    matches!(
        image,
        DynamicImage::ImageRgb32F(_) | DynamicImage::ImageRgba32F(_)
    )
}

/// Whether the photo has more than eight bits a channel.
fn is_deep(image: &DynamicImage) -> bool {
    !matches!(
        image,
        DynamicImage::ImageLuma8(_)
            | DynamicImage::ImageLumaA8(_)
            | DynamicImage::ImageRgb8(_)
            | DynamicImage::ImageRgba8(_)
    )
}

/// `image` in the colour type of `like`, so a turn adds no channel the photo did not have.
fn same_kind(image: DynamicImage, like: &DynamicImage) -> DynamicImage {
    match like {
        DynamicImage::ImageLuma8(_) => DynamicImage::ImageLuma8(image.to_luma8()),
        DynamicImage::ImageLumaA8(_) => DynamicImage::ImageLumaA8(image.to_luma_alpha8()),
        DynamicImage::ImageRgb8(_) => DynamicImage::ImageRgb8(image.to_rgb8()),
        DynamicImage::ImageLuma16(_) => DynamicImage::ImageLuma16(image.to_luma16()),
        DynamicImage::ImageLumaA16(_) => DynamicImage::ImageLumaA16(image.to_luma_alpha16()),
        DynamicImage::ImageRgb16(_) => DynamicImage::ImageRgb16(image.to_rgb16()),
        DynamicImage::ImageRgb32F(_) => DynamicImage::ImageRgb32F(image.to_rgb32f()),
        _ => image,
    }
}

/// A channel value that can be read between pixels.
trait Sample: Copy {
    fn value(self) -> f64;
    fn from_value(value: f64) -> Self;
}

impl Sample for u8 {
    fn value(self) -> f64 {
        f64::from(self)
    }
    fn from_value(value: f64) -> Self {
        value.round().clamp(0.0, 255.0) as u8
    }
}

impl Sample for f32 {
    fn value(self) -> f64 {
        f64::from(self)
    }
    fn from_value(value: f64) -> Self {
        value as f32
    }
}

impl Sample for u16 {
    fn value(self) -> f64 {
        f64::from(self)
    }
    fn from_value(value: f64) -> Self {
        value.round().clamp(0.0, 65535.0) as u16
    }
}

/// `remap` on one pixel type, each pixel as clear as `there` says of its point, from 0 to 1.
fn read_through<S: Sample>(
    source: &image::ImageBuffer<image::Rgba<S>, Vec<S>>,
    width: u32,
    height: u32,
    map: &impl Fn(f64, f64) -> (f64, f64),
    there: &impl Fn(f64, f64) -> f64,
) -> image::ImageBuffer<image::Rgba<S>, Vec<S>>
where
    image::Rgba<S>: image::Pixel<Subpixel = S>,
{
    let (sw, sh) = (source.width(), source.height());
    let at = |x: i64, y: i64| {
        let x = u32::try_from(x.clamp(0, i64::from(sw) - 1)).unwrap_or(0);
        let y = u32::try_from(y.clamp(0, i64::from(sh) - 1)).unwrap_or(0);
        source.get_pixel(x, y).0
    };
    image::ImageBuffer::from_fn(width, height, |x, y| {
        let (px, py) = map(f64::from(x) + 0.5, f64::from(y) + 0.5);
        let there = there(px, py);
        if there <= 0.0 {
            return image::Rgba([S::from_value(0.0); 4]);
        }
        // Into the source's grid of pixel centres.
        let (sx, sy) = (px - 0.5, py - 0.5);
        let (fx, fy) = (sx.floor(), sy.floor());
        let (dx, dy) = (sx - fx, sy - fy);
        let (x0, y0) = (fx as i64, fy as i64);
        let corners = [
            at(x0, y0),
            at(x0 + 1, y0),
            at(x0, y0 + 1),
            at(x0 + 1, y0 + 1),
        ];
        let weights = [
            (1.0 - dx) * (1.0 - dy),
            dx * (1.0 - dy),
            (1.0 - dx) * dy,
            dx * dy,
        ];
        // Colour weighed by its transparency, so a hidden colour under a clear pixel never
        // tints the edge beside it.
        let alpha: f64 = corners
            .iter()
            .zip(weights)
            .map(|(pixel, weight)| pixel[3].value() * weight)
            .sum();
        let mut out = [S::from_value(0.0); 4];
        for (channel, slot) in out.iter_mut().take(3).enumerate() {
            let sum: f64 = corners
                .iter()
                .zip(weights)
                .map(|(pixel, weight)| pixel[channel].value() * pixel[3].value() * weight)
                .sum();
            *slot = S::from_value(if alpha > 0.0 { sum / alpha } else { 0.0 });
        }
        out[3] = S::from_value(alpha * there);
        image::Rgba(out)
    })
}

/// Keeps only the area.
pub fn crop(image: &DynamicImage, area: Area) -> DynamicImage {
    let rect = area.pixels(image.width(), image.height());
    image.crop_imm(rect.x, rect.y, rect.w, rect.h)
}

/// Refuses sizes a resize may not produce.
pub fn check_size(width: u32, height: u32) -> Result<(), String> {
    if width == 0 || height == 0 || width > MAX_SIDE || height > MAX_SIDE {
        return Err(format!("Each side must be 1–{MAX_SIDE} pixels."));
    }
    if u64::from(width) * u64::from(height) > MAX_PIXELS {
        return Err("A photo the editor makes is limited to 32 megapixels.".into());
    }
    Ok(())
}

/// Scales the image to exactly `width` × `height`; a large photo made smaller may stay larger
/// than one the editor makes.
pub fn resize(image: &DynamicImage, width: u32, height: u32) -> Result<DynamicImage, String> {
    let smaller = width <= image.width() && height <= image.height();
    if !smaller || width == 0 || height == 0 {
        check_size(width, height)?;
    }
    Ok(image.resize_exact(width, height, FilterType::Lanczos3))
}

/// The other side for a new `side` that keeps the `side` : `other` ratio, at least 1.
pub fn keep_ratio(side: u32, other: u32, new_side: u32) -> u32 {
    if side == 0 {
        return 1;
    }
    let value = (f64::from(new_side) * f64::from(other) / f64::from(side)).round();
    value.clamp(1.0, f64::from(u32::MAX)) as u32
}

/// A length on a photo `full` pixels long as it is on a copy `copy` pixels long.
pub fn scaled_to(length: u32, full: u32, copy: u32) -> u32 {
    if full == copy || full == 0 {
        return length;
    }
    (f64::from(length) * f64::from(copy) / f64::from(full)).round() as u32
}

/// Both sides scaled by `percent`, each at least 1.
#[cfg(test)]
pub fn scaled(width: u32, height: u32, percent: u32) -> (u32, u32) {
    let side = |value: u32| {
        (f64::from(value) * f64::from(percent) / 100.0)
            .round()
            .clamp(1.0, f64::from(u32::MAX)) as u32
    };
    (side(width), side(height))
}

/// Colour and detail settings. Neutral values leave the image as it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Adjust {
    /// −100 to 100; 100 adds half the tonal range.
    pub brightness: i32,
    /// −100 to 100; −100 is flat grey, 100 is four times the contrast.
    pub contrast: i32,
    /// −100 to 100; −100 is greyscale, 100 doubles the colour.
    pub saturation: i32,
    /// Gamma in hundredths, 20 to 300; above 100 brightens the middle tones.
    pub gamma: i32,
    /// Unsharp mask strength, 0 to 100.
    pub sharpen: i32,
    /// Exposure in hundredths of a stop, −300 to 300: light multiplied by 2 to that power, so
    /// colours keep their ratios; brightened highlights roll off instead of clipping.
    pub exposure: i32,
    /// −100 to 100: below 0 recovers bright parts, above 0 brightens them.
    pub highlights: i32,
    /// −100 to 100: above 0 opens dark parts, below 0 deepens them.
    pub shadows: i32,
    /// −100 to 100: warmer (more red, less blue) above 0, cooler below.
    pub temperature: i32,
    /// −100 to 100: more magenta above 0, more green below.
    pub tint: i32,
    /// −100 to 100: saturation that changes dull colours most and vivid ones least.
    pub vibrance: i32,
}

impl Default for Adjust {
    fn default() -> Self {
        Self {
            brightness: 0,
            contrast: 0,
            saturation: 0,
            gamma: 100,
            sharpen: 0,
            exposure: 0,
            highlights: 0,
            shadows: 0,
            temperature: 0,
            tint: 0,
            vibrance: 0,
        }
    }
}

impl Adjust {
    /// The same settings, each within its range.
    pub fn clamped(self) -> Self {
        Self {
            brightness: self.brightness.clamp(-100, 100),
            contrast: self.contrast.clamp(-100, 100),
            saturation: self.saturation.clamp(-100, 100),
            gamma: self.gamma.clamp(20, 300),
            sharpen: self.sharpen.clamp(0, 100),
            exposure: self.exposure.clamp(-300, 300),
            highlights: self.highlights.clamp(-100, 100),
            shadows: self.shadows.clamp(-100, 100),
            temperature: self.temperature.clamp(-100, 100),
            tint: self.tint.clamp(-100, 100),
            vibrance: self.vibrance.clamp(-100, 100),
        }
    }

    /// Exposure and white balance as one table per channel: each value made linear, multiplied,
    /// rolled off above the knee when it brightens, and made sRGB again.
    fn light_tables(&self) -> [[u8; 256]; 3] {
        let gain = 2_f64.powf(f64::from(self.exposure) / 100.0);
        let warm = f64::from(self.temperature) / 100.0;
        let tint = f64::from(self.tint) / 100.0;
        let scales = [
            gain * (1.0 + 0.2 * warm) * (1.0 + 0.05 * tint),
            gain * (1.0 - 0.15 * tint),
            gain * (1.0 - 0.2 * warm) * (1.0 + 0.05 * tint),
        ];
        // How far the highlights roll off: not at all without added exposure, fully from one
        // stop up. The curve is scaled so that white stays white, which keeps every value at or
        // above where it was; white balance alone only clips, as a camera does.
        let shoulder = gain.log2().clamp(0.0, 1.0);
        let top = roll_off(gain.max(1.0));
        scales.map(|scale| {
            let mut table = [0_u8; 256];
            for (value, out) in (0_u8..=255).zip(table.iter_mut()) {
                *out = if (scale - 1.0).abs() < 1e-9 {
                    value
                } else {
                    let lit = linear(value) * scale;
                    let lit = (1.0 - shoulder) * lit.min(1.0) + shoulder * roll_off(lit) / top;
                    (encoded(lit) * 255.0).round().clamp(0.0, 255.0) as u8
                };
            }
            table
        })
    }

    /// True when the settings change nothing.
    pub fn is_neutral(&self) -> bool {
        self.clamped() == Self::default()
    }

    /// Brightness, contrast and gamma as one table per channel value.
    fn tone_table(&self) -> [u8; 256] {
        let lift = f64::from(self.brightness) / 200.0;
        let factor = ((100.0 + f64::from(self.contrast)) / 100.0).powi(2);
        let power = 100.0 / f64::from(self.gamma);
        let mut table = [0_u8; 256];
        for (value, out) in (0_u8..=255).zip(table.iter_mut()) {
            let x = (f64::from(value) / 255.0 + lift).clamp(0.0, 1.0);
            let x = ((x - 0.5) * factor + 0.5).clamp(0.0, 1.0);
            *out = (x.powf(power) * 255.0).round() as u8;
        }
        table
    }
}

/// An sRGB value as linear light, 0 to 1.
fn linear(value: u8) -> f64 {
    let v = f64::from(value) / 255.0;
    if v <= 0.040_45 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

/// Linear light, 0 to 1, as an sRGB value, 0 to 1.
fn encoded(light: f64) -> f64 {
    let light = light.clamp(0.0, 1.0);
    if light <= 0.003_130_8 {
        light * 12.92
    } else {
        1.055 * light.powf(1.0 / 2.4) - 0.055
    }
}

/// Light above 0.8 bends towards 1 instead of clipping, so brightened highlights keep detail.
fn roll_off(light: f64) -> f64 {
    const KNEE: f64 = 0.8;
    if light <= KNEE {
        light
    } else {
        KNEE + (1.0 - KNEE) * (1.0 - (-(light - KNEE) / (1.0 - KNEE)).exp())
    }
}

/// Applies exposure and white balance, highlights and shadows, brightness, contrast, gamma,
/// vibrance, saturation and sharpening, in that order.
pub fn adjust(image: &DynamicImage, settings: Adjust) -> DynamicImage {
    adjust_copy(image, settings, image.width())
}

/// As `adjust`, on a reduced copy of a photo `full` pixels wide: sharpening shows on it as strong
/// as it does on the photo seen at the copy's size.
pub fn adjust_copy(image: &DynamicImage, settings: Adjust, full: u32) -> DynamicImage {
    let settings = settings.clamped();
    if settings.is_neutral() {
        return image.clone();
    }
    let light = settings.light_tables();
    let table = settings.tone_table();
    let colour = 1.0 + f64::from(settings.saturation) / 100.0;
    let vibrance = f64::from(settings.vibrance) / 100.0;
    let (highs, shadows) = (
        f64::from(settings.highlights) / 100.0,
        f64::from(settings.shadows) / 100.0,
    );
    let luma = |rgb: [u8; 3]| colour::luma(rgb.map(f64::from));
    let toned = map_colour(image, |[r, g, b]| {
        let mut rgb = [
            light[0][r as usize],
            light[1][g as usize],
            light[2][b as usize],
        ];
        if highs != 0.0 || shadows != 0.0 {
            // Shadows move the darker half by how dark a pixel is, highlights the brighter half by
            // how bright; the middle grey stays. The pixel is scaled, so its hue stays too.
            let l = luma(rgb) / 255.0;
            let dark = (1.0 - l / 0.5).max(0.0).powi(2);
            let bright = ((l - 0.5) / 0.5).max(0.0).powi(2);
            let target = (l + 0.35 * (shadows * dark + highs * bright)).clamp(0.0, 1.0);
            // At most four times as bright by scaling, so a nearly black speck of colour does not
            // flare into a vivid one; the rest of the lift is added to all three alike.
            let ratio = if l > 0.0 { (target / l).min(4.0) } else { 1.0 };
            let rest = (target - l * ratio) * 255.0;
            rgb = rgb.map(|c| (f64::from(c) * ratio + rest).round().clamp(0.0, 255.0) as u8);
        }
        rgb = rgb.map(|c| table[c as usize]);
        let mut amount = colour;
        if vibrance != 0.0 {
            let (max, min) = (rgb.iter().max().copied(), rgb.iter().min().copied());
            let spread = f64::from(max.unwrap_or(0) - min.unwrap_or(0)) / 255.0;
            amount *= 1.0 + vibrance * (1.0 - spread);
        }
        if (amount - 1.0).abs() < f64::EPSILON {
            return rgb;
        }
        let grey = luma(rgb);
        rgb.map(|c| {
            (grey + (f64::from(c) - grey) * amount)
                .round()
                .clamp(0.0, 255.0) as u8
        })
    });
    if settings.sharpen == 0 {
        return toned;
    }
    let share = f64::from(image.width()) / f64::from(full.max(1));
    sharpen(&toned, settings.sharpen, share)
}

/// Unsharp mask: each pixel moves away from its blurred surroundings, a pixel of the photo wide,
/// of which `image` shows this share of the width.
fn sharpen(image: &DynamicImage, amount: i32, share: f64) -> DynamicImage {
    let strength = amount as f32 / 100.0 * 1.5;
    let blurred = image.blur(if share < 1.0 { narrow(share) } else { 1.0 });
    let mix = |c: u8, b: u8| {
        let (c, b) = (f32::from(c), f32::from(b));
        (c + strength * (c - b)).round().clamp(0.0, 255.0) as u8
    };
    match (image, &blurred) {
        (DynamicImage::ImageRgba8(sharp), DynamicImage::ImageRgba8(soft)) => {
            let mut out = sharp.clone();
            for (pixel, soft) in out.pixels_mut().zip(soft.pixels()) {
                for (channel, soft) in pixel.0.iter_mut().zip(soft.0).take(3) {
                    *channel = mix(*channel, soft);
                }
            }
            DynamicImage::ImageRgba8(out)
        }
        (DynamicImage::ImageRgb8(sharp), DynamicImage::ImageRgb8(soft)) => {
            let mut out = sharp.clone();
            for (pixel, soft) in out.pixels_mut().zip(soft.pixels()) {
                for (channel, soft) in pixel.0.iter_mut().zip(soft.0) {
                    *channel = mix(*channel, soft);
                }
            }
            DynamicImage::ImageRgb8(out)
        }
        _ => image.clone(),
    }
}

/// The width to blur by so that the finest detail of a picture fades as by a true blur of `width`,
/// which is less than a pixel: a blur weighs whole pixels, so one that narrow would do nothing.
fn narrow(width: f64) -> f32 {
    let finest = (-(std::f64::consts::PI * width).powi(2) / 2.0).exp();
    // Three pixels weighed w, 1 − 2w and w leave 1 − 4w of it.
    let beside = ((1.0 - finest) / 4.0).max(1e-6);
    let ratio = beside / (1.0 - 2.0 * beside);
    (-0.5 / ratio.ln()).sqrt() as f32
}

/// Runs `change` on every pixel's red, green and blue; alpha stays. The result is 8-bit RGB or
/// RGBA.
pub(super) fn map_colour(
    image: &DynamicImage,
    change: impl Fn([u8; 3]) -> [u8; 3],
) -> DynamicImage {
    if image.has_alpha() {
        let mut pixels = image.to_rgba8();
        for pixel in pixels.pixels_mut() {
            let [r, g, b] = change([pixel[0], pixel[1], pixel[2]]);
            pixel[0] = r;
            pixel[1] = g;
            pixel[2] = b;
        }
        DynamicImage::ImageRgba8(pixels)
    } else {
        let mut pixels = image.to_rgb8();
        for pixel in pixels.pixels_mut() {
            pixel.0 = change(pixel.0);
        }
        DynamicImage::ImageRgb8(pixels)
    }
}

/// A colour filter over the whole photo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filter {
    /// Black and white: the brightness of each pixel.
    Mono,
    /// Brown tones of old prints.
    Sepia,
    /// More red and yellow, less blue.
    Warm,
    /// More blue, less red.
    Cool,
    /// Every colour inverted.
    Negative,
}

impl Filter {
    /// The filter at the window's index: 0 black and white, 1 sepia, 2 warm, 3 cool, 4 negative.
    pub fn from_index(index: i32) -> Option<Self> {
        Some(match index {
            0 => Self::Mono,
            1 => Self::Sepia,
            2 => Self::Warm,
            3 => Self::Cool,
            4 => Self::Negative,
            _ => return None,
        })
    }
}

/// Levels: the input range that becomes the output range, with a gamma between, for every colour
/// channel or one of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Levels {
    /// 0 red, green and blue together; 1 red, 2 green, 3 blue alone.
    pub channel: u8,
    /// The input value that becomes the output black, 0 to 254.
    pub black: u8,
    /// The input value that becomes the output white, above `black`.
    pub white: u8,
    /// The middle tones' gamma in hundredths, 10 to 500, as the slider offers; above 100
    /// brightens them.
    pub gamma: u16,
    /// The darkest and lightest output values.
    pub out_black: u8,
    pub out_white: u8,
}

impl Default for Levels {
    fn default() -> Self {
        Self {
            channel: 0,
            black: 0,
            white: 255,
            gamma: 100,
            out_black: 0,
            out_white: 255,
        }
    }
}

impl Levels {
    /// The same levels with every value in its range and white above black.
    pub fn clamped(self) -> Self {
        let black = self.black.min(254);
        Self {
            channel: self.channel.min(3),
            black,
            white: self.white.max(black + 1),
            gamma: self.gamma.clamp(10, 500),
            out_black: self.out_black,
            out_white: self.out_white,
        }
    }

    /// True when the levels change nothing, whatever channel they name.
    pub fn is_neutral(&self) -> bool {
        Self {
            channel: 0,
            ..self.clamped()
        } == Self::default()
    }

    /// The table every value of the named channels goes through.
    fn table(&self) -> [u8; 256] {
        let (black, white) = (f64::from(self.black), f64::from(self.white));
        let power = 100.0 / f64::from(self.gamma);
        let (low, high) = (f64::from(self.out_black), f64::from(self.out_white));
        let mut table = [0_u8; 256];
        for (value, out) in (0_u8..=255).zip(table.iter_mut()) {
            let x = ((f64::from(value) - black) / (white - black)).clamp(0.0, 1.0);
            *out = (low + (high - low) * x.powf(power))
                .round()
                .clamp(0.0, 255.0) as u8;
        }
        table
    }
}

/// The area inside an even border around the photo, as a scan on a lid or a frame leaves one:
/// rows and columns are taken off each side while nearly all their pixels are within
/// `tolerance` (0 to 255) of the corner's colour. `None` when there is no border, or when it
/// would take the whole photo.
pub fn inside_border(image: &DynamicImage, tolerance: u8) -> Option<Rect> {
    let pixels = image.to_rgb8();
    let (width, height) = pixels.dimensions();
    if width < 3 || height < 3 {
        return None;
    }
    let corner = border_colour(&pixels);
    let near = |x: u32, y: u32| {
        let p = pixels.get_pixel(x, y).0;
        (0..3).all(|i| p[i].abs_diff(corner[i]) <= tolerance)
    };
    // A line counts as border when no more than one pixel in fifty differs: dust and noise.
    let even = |count: u32, differs: u32| differs * 50 <= count;
    let row = |y: u32| even(width, (0..width).filter(|&x| !near(x, y)).count() as u32);
    let column = |x: u32, top: u32, bottom: u32| {
        even(
            bottom - top,
            (top..bottom).filter(|&y| !near(x, y)).count() as u32,
        )
    };
    let top = (0..height).find(|&y| !row(y))?;
    let bottom = (top..height).rev().find(|&y| !row(y))? + 1;
    let left = (0..width).find(|&x| !column(x, top, bottom))?;
    let right = (left..width).rev().find(|&x| !column(x, top, bottom))? + 1;
    let found = Rect {
        x: left,
        y: top,
        w: right - left,
        h: bottom - top,
    };
    (found.w < width || found.h < height).then_some(found)
}

/// The colour of an even border or a scanner's lid around a photo: of the four corners, per
/// channel the middle two's mean, so one corner with dust or the photo itself in it does not
/// decide. The image is at least 1 × 1.
pub(crate) fn border_colour(pixels: &image::RgbImage) -> [u8; 3] {
    let (width, height) = pixels.dimensions();
    let (right, bottom) = (width.saturating_sub(1), height.saturating_sub(1));
    let corners = [
        pixels.get_pixel(0, 0).0,
        pixels.get_pixel(right, 0).0,
        pixels.get_pixel(0, bottom).0,
        pixels.get_pixel(right, bottom).0,
    ];
    [0, 1, 2].map(|i| {
        let mut values = corners.map(|c| u16::from(c[i]));
        values.sort_unstable();
        // The mean of two bytes is a byte.
        u8::try_from((values[1] + values[2]) / 2).unwrap_or(u8::MAX)
    })
}

/// Applies levels to the channels they name; transparency stays.
pub fn levels(image: &DynamicImage, levels: Levels) -> DynamicImage {
    let levels = levels.clamped();
    if levels.is_neutral() {
        return image.clone();
    }
    let table = levels.table();
    let pick = |index: u8| levels.channel == 0 || levels.channel == index + 1;
    map_colour(image, |rgb| {
        let mut out = rgb;
        for (index, value) in out.iter_mut().enumerate() {
            if pick(index as u8) {
                *value = table[usize::from(*value)];
            }
        }
        out
    })
}

/// How many pixels have each value, 256 counts: of the brightness for `channel` 0, else of red,
/// green or blue.
pub fn histogram(image: &DynamicImage, channel: u8) -> [u32; 256] {
    let mut counts = [0_u32; 256];
    let pixels = image.to_rgb8();
    for pixel in pixels.pixels() {
        let [r, g, b] = pixel.0;
        let value = match channel {
            1 => r,
            2 => g,
            3 => b,
            // Rounded and at most 255: the weights add up to 1.
            _ => colour::luma8([r, g, b]),
        };
        counts[usize::from(value)] = counts[usize::from(value)].saturating_add(1);
    }
    counts
}

/// A new order of the red, green and blue channels, named by what each place takes: `Bgr` puts
/// blue where red was, green stays, red goes where blue was.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    Rbg,
    Bgr,
    Brg,
    Grb,
    Gbr,
}

impl Order {
    /// The order at the window's index: 0 RBG, 1 BGR, 2 BRG, 3 GRB, 4 GBR.
    pub fn from_index(index: i32) -> Option<Self> {
        Some(match index {
            0 => Self::Rbg,
            1 => Self::Bgr,
            2 => Self::Brg,
            3 => Self::Grb,
            4 => Self::Gbr,
            _ => return None,
        })
    }
}

/// Puts the colour channels in a new order; transparency stays as it was.
pub fn swap(image: &DynamicImage, order: Order) -> DynamicImage {
    map_colour(image, |[r, g, b]| match order {
        Order::Rbg => [r, b, g],
        Order::Bgr => [b, g, r],
        Order::Brg => [b, r, g],
        Order::Grb => [g, r, b],
        Order::Gbr => [g, b, r],
    })
}

/// One channel of a photo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    Red,
    Green,
    Blue,
    /// Transparency: fully opaque where the photo has none.
    Alpha,
}

impl Channel {
    /// The channel at the window's index: 0 red, 1 green, 2 blue, 3 alpha.
    pub fn from_index(index: i32) -> Option<Self> {
        Some(match index {
            0 => Self::Red,
            1 => Self::Green,
            2 => Self::Blue,
            3 => Self::Alpha,
            _ => return None,
        })
    }
}

/// One channel as a grey image: each pixel as bright as that channel was.
pub fn extract(image: &DynamicImage, channel: Channel) -> DynamicImage {
    let pixels = image.to_rgba8();
    let index = match channel {
        Channel::Red => 0,
        Channel::Green => 1,
        Channel::Blue => 2,
        Channel::Alpha => 3,
    };
    let grey = image::GrayImage::from_fn(pixels.width(), pixels.height(), |x, y| {
        image::Luma([pixels.get_pixel(x, y)[index]])
    });
    DynamicImage::ImageLuma8(grey)
}

/// The photo without transparency, laid on `background`: each pixel mixed with it as far as it
/// was transparent. A photo without transparency comes back as it was.
pub fn flatten(image: &DynamicImage, background: [u8; 3]) -> DynamicImage {
    if !image.has_alpha() {
        return image.clone();
    }
    let pixels = image.to_rgba8();
    let flat = image::RgbImage::from_fn(pixels.width(), pixels.height(), |x, y| {
        let [r, g, b, a] = pixels.get_pixel(x, y).0;
        let mix = |front: u8, back: u8| {
            let (front, back, a) = (u32::from(front), u32::from(back), u32::from(a));
            // Rounded, and at most 255: (255 · 255 + 127) / 255 is 255.
            u8::try_from((front * a + back * (255 - a) + 127) / 255).unwrap_or(u8::MAX)
        };
        image::Rgb([
            mix(r, background[0]),
            mix(g, background[1]),
            mix(b, background[2]),
        ])
    });
    DynamicImage::ImageRgb8(flat)
}

/// Applies a colour filter; transparency stays as it was.
pub fn filter(image: &DynamicImage, filter: Filter) -> DynamicImage {
    let clamp = |value: f64| value.round().clamp(0.0, 255.0) as u8;
    map_colour(image, |[r, g, b]| {
        let (r, g, b) = (f64::from(r), f64::from(g), f64::from(b));
        match filter {
            Filter::Mono => {
                let luma = clamp(colour::luma([r, g, b]));
                [luma, luma, luma]
            }
            Filter::Sepia => [
                clamp(0.393 * r + 0.769 * g + 0.189 * b),
                clamp(0.349 * r + 0.686 * g + 0.168 * b),
                clamp(0.272 * r + 0.534 * g + 0.131 * b),
            ],
            Filter::Warm => [clamp(r * 1.08 + 8.0), clamp(g * 1.02), clamp(b * 0.88)],
            Filter::Cool => [clamp(r * 0.9), clamp(g * 1.0), clamp(b * 1.1 + 8.0)],
            Filter::Negative => [clamp(255.0 - r), clamp(255.0 - g), clamp(255.0 - b)],
        }
    })
}

/// Darkens strongly red pixels inside the area to a neutral grey; other pixels stay.
pub fn red_eye(image: &DynamicImage, area: Area) -> DynamicImage {
    let rect = area.pixels(image.width(), image.height());
    let inside =
        |x: u32, y: u32| x >= rect.x && x < rect.x + rect.w && y >= rect.y && y < rect.y + rect.h;
    let mut out = if image.has_alpha() {
        DynamicImage::ImageRgba8(image.to_rgba8())
    } else {
        DynamicImage::ImageRgb8(image.to_rgb8())
    };
    match &mut out {
        DynamicImage::ImageRgba8(pixels) => {
            for (x, y, pixel) in pixels.enumerate_pixels_mut() {
                if inside(x, y)
                    && let Some(grey) = neutral_eye([pixel[0], pixel[1], pixel[2]])
                {
                    pixel[0] = grey;
                    pixel[1] = grey;
                    pixel[2] = grey;
                }
            }
        }
        DynamicImage::ImageRgb8(pixels) => {
            for (x, y, pixel) in pixels.enumerate_pixels_mut() {
                if inside(x, y)
                    && let Some(grey) = neutral_eye(pixel.0)
                {
                    pixel.0 = [grey; 3];
                }
            }
        }
        _ => {}
    }
    out
}

/// The grey for a red-eye pixel: red clearly above both other channels.
fn neutral_eye([r, g, b]: [u8; 3]) -> Option<u8> {
    let (r, g, b) = (u32::from(r), u32::from(g), u32::from(b));
    if r < 60 || r * 100 <= g.max(b) * 160 {
        return None;
    }
    u8::try_from((g + b) / 2 * 4 / 5).ok()
}

/// Stretches each colour channel so its darkest and brightest 0.5 % reach black and white.
pub fn auto_level(image: &DynamicImage) -> DynamicImage {
    let mut counts = [[0_u64; 256]; 3];
    let mut count = |[r, g, b]: [u8; 3]| {
        counts[0][r as usize] += 1;
        counts[1][g as usize] += 1;
        counts[2][b as usize] += 1;
    };
    match image {
        DynamicImage::ImageRgb8(pixels) => pixels.pixels().for_each(|p| count(p.0)),
        DynamicImage::ImageRgba8(pixels) => {
            pixels.pixels().for_each(|p| count([p[0], p[1], p[2]]));
        }
        other => other.to_rgb8().pixels().for_each(|p| count(p.0)),
    }
    let total = u64::from(image.width()) * u64::from(image.height());
    let tables = counts.map(|histogram| level_table(&histogram, total));
    map_colour(image, |[r, g, b]| {
        [
            tables[0][r as usize],
            tables[1][g as usize],
            tables[2][b as usize],
        ]
    })
}

/// The stretch for one channel; a nearly flat channel stays as it is.
fn level_table(histogram: &[u64; 256], total: u64) -> [u8; 256] {
    let clip = total / 200;
    let mut seen = 0;
    let low = histogram
        .iter()
        .position(|n| {
            seen += n;
            seen > clip
        })
        .unwrap_or(0);
    seen = 0;
    let high = 255
        - histogram
            .iter()
            .rev()
            .position(|n| {
                seen += n;
                seen > clip
            })
            .unwrap_or(0);
    let mut table = [0_u8; 256];
    for (value, out) in table.iter_mut().enumerate() {
        *out = if high <= low + 8 {
            value as u8
        } else {
            let stretched = (value as f64 - low as f64) * 255.0 / (high - low) as f64;
            stretched.round().clamp(0.0, 255.0) as u8
        };
    }
    table
}

/// Width and height of a crop preset: 0 free, 1 square, 2 is 4:3, 3 is 3:2, 4 is 16:9. Portrait
/// swaps the sides.
pub fn ratio(preset: i32, portrait: bool) -> Option<(u32, u32)> {
    let (w, h) = match preset {
        1 => (1, 1),
        2 => (4, 3),
        3 => (3, 2),
        4 => (16, 9),
        _ => return None,
    };
    Some(if portrait { (h, w) } else { (w, h) })
}

/// The largest box of the ratio inside `room_w` × `room_h`, each side at least 1.
fn fit_ratio((rw, rh): (u32, u32), room_w: u32, room_h: u32) -> (u32, u32) {
    let (room_w, room_h) = (room_w.max(1), room_h.max(1));
    if u64::from(room_w) * u64::from(rh) <= u64::from(room_h) * u64::from(rw) {
        (room_w, keep_ratio(rw, rh, room_w).min(room_h))
    } else {
        (keep_ratio(rh, rw, room_h).min(room_w), room_h)
    }
}

/// The largest centred box of the preset; the whole image when the preset is free.
pub fn initial_box(preset: i32, portrait: bool, width: u32, height: u32) -> Rect {
    let (width, height) = (width.max(1), height.max(1));
    let (w, h) = match ratio(preset, portrait) {
        Some(ratio) => fit_ratio(ratio, width, height),
        None => (width, height),
    };
    Rect {
        x: (width - w) / 2,
        y: (height - h) / 2,
        w,
        h,
    }
}

/// The box spanned by a drag from `from` to `to`, kept to the preset and inside the image.
pub fn drag_box(
    from: (u32, u32),
    to: (u32, u32),
    preset: i32,
    portrait: bool,
    width: u32,
    height: u32,
) -> Rect {
    let (width, height) = (width.max(1), height.max(1));
    let (ax, ay) = (from.0.min(width), from.1.min(height));
    let (bx, by) = (to.0.min(width), to.1.min(height));
    let (right, down) = (bx >= ax, by >= ay);
    let room_w = if right { width - ax } else { ax };
    let room_h = if down { height - ay } else { ay };
    let (mut w, mut h) = (ax.abs_diff(bx), ay.abs_diff(by));
    if let Some((rw, rh)) = ratio(preset, portrait) {
        // The side that is longer in ratio units leads; the other follows it.
        (w, h) = if u64::from(w) * u64::from(rh) >= u64::from(h) * u64::from(rw) {
            (w, keep_ratio(rw, rh, w))
        } else {
            (keep_ratio(rh, rw, h), h)
        };
        if w > room_w || h > room_h {
            (w, h) = fit_ratio((rw, rh), w.min(room_w), h.min(room_h));
        }
    }
    let (w, h) = (w.clamp(1, width), h.clamp(1, height));
    let x = if right { ax } else { ax.saturating_sub(w) };
    let y = if down { ay } else { ay.saturating_sub(h) };
    Rect {
        x: x.min(width - w),
        y: y.min(height - h),
        w,
        h,
    }
}

/// A box typed into the number fields, kept to the preset and inside the image. The width leads
/// unless `height_leads`.
pub fn typed_box(
    rect: Rect,
    preset: i32,
    portrait: bool,
    width: u32,
    height: u32,
    height_leads: bool,
) -> Rect {
    let (width, height) = (width.max(1), height.max(1));
    let (mut w, mut h) = (rect.w.clamp(1, width), rect.h.clamp(1, height));
    if let Some((rw, rh)) = ratio(preset, portrait) {
        if height_leads {
            w = keep_ratio(rh, rw, h);
        } else {
            h = keep_ratio(rw, rh, w);
        }
        (w, h) = fit_ratio((rw, rh), w.min(width), h.min(height));
    }
    Rect {
        x: rect.x.min(width - w),
        y: rect.y.min(height - h),
        w,
        h,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{GenericImageView, Rgb, RgbImage};

    #[test]
    fn a_whole_turn_keeps_every_corner_and_shows_what_is_behind() {
        let photo = DynamicImage::ImageRgb8(RgbImage::from_pixel(60, 40, Rgb([10, 200, 30])));
        assert_eq!(turned_size(60, 40, 900), (40, 60));
        assert_eq!(turned_size(60, 40, 0), (60, 40));
        let turned = turn_whole(&photo, 450, Behind::Colour([255, 0, 0])).unwrap();
        assert_eq!((turned.width(), turned.height()), turned_size(60, 40, 450));
        assert_eq!(turned.color(), image::ColorType::Rgb8);
        let pixels = turned.to_rgb8();
        assert_eq!(pixels.get_pixel(0, 0).0, [255, 0, 0]);
        let middle = pixels.get_pixel(turned.width() / 2, turned.height() / 2);
        assert_eq!(middle.0, [10, 200, 30]);
        let clear = turn_whole(&photo, -300, Behind::Clear).unwrap().to_rgba8();
        assert_eq!(clear.get_pixel(0, 0).0, [0; 4]);
        // As much of the photo is there as there was.
        let there: f64 = clear.pixels().map(|p| f64::from(p.0[3]) / 255.0).sum();
        assert!((there - 2400.0).abs() < 30.0, "{there}");
        let half = turn_whole(&photo, 1800, Behind::Clear).unwrap();
        assert_eq!((half.width(), half.height()), (60, 40));
    }

    #[test]
    fn room_round_a_photo_shows_what_is_behind_and_keeps_its_depth() {
        let photo = DynamicImage::ImageRgb16(image::ImageBuffer::from_pixel(
            4,
            2,
            Rgb([1000_u16, 2000, 3000]),
        ));
        let framed = pad(&photo, [1, 2, 3, 4], Behind::Colour([255, 255, 255])).unwrap();
        assert_eq!((framed.width(), framed.height()), (8, 8));
        let DynamicImage::ImageRgb16(pixels) = &framed else {
            panic!("another depth: {:?}", framed.color())
        };
        assert_eq!(pixels.get_pixel(0, 0).0, [u16::MAX; 3]);
        assert_eq!(pixels.get_pixel(1, 2).0, [1000, 2000, 3000]);
        assert_eq!(pixels.get_pixel(5, 2).0, [u16::MAX; 3]);
        let clear = pad(&photo, [1; 4], Behind::Clear).unwrap();
        assert_eq!(clear.to_rgba8().get_pixel(0, 0).0, [0; 4]);
        let blurred = pad(&photo, [40, 0, 40, 0], Behind::Blurred).unwrap();
        assert_eq!((blurred.width(), blurred.height()), (84, 2));
        let [r, g, b] = blurred.to_rgb8().get_pixel(0, 0).0;
        assert!(
            r.abs_diff(4) < 3 && g.abs_diff(8) < 3 && b.abs_diff(12) < 3,
            "{r} {g} {b}"
        );
        assert!(pad(&photo, [60_000, 0, 0, 0], Behind::Clear).is_err());
    }

    #[test]
    fn straightening_turns_clockwise_and_leaves_no_empty_corner() {
        assert_eq!(straightened_size(100, 100, 0), (100, 100));
        assert_eq!(straightened_size(100, 100, 450), (70, 70));
        assert_eq!(straightened_size(100, 100, -450), (70, 70));
        let red = image::RgbImage::from_pixel(300, 200, image::Rgb([200, 10, 10]));
        let turned = straighten(&DynamicImage::ImageRgb8(red), 100);
        assert!(
            matches!(turned, DynamicImage::ImageRgb8(_)),
            "no channel added"
        );
        assert_eq!(
            (turned.width(), turned.height()),
            straightened_size(300, 200, 100)
        );
        assert!(
            turned.to_rgb8().pixels().all(|p| p.0 == [200, 10, 10]),
            "only the photo inside, no empty corner"
        );
        // A vertical band right of the middle leans right at the top after a clockwise turn.
        let mut band = image::RgbImage::new(200, 200);
        for y in 0..200 {
            for x in 140..150 {
                band.put_pixel(x, y, image::Rgb([255, 255, 255]));
            }
        }
        let turned = straighten(&DynamicImage::ImageRgb8(band), 100).to_rgb8();
        let middle_of = |y: u32| {
            let lit: Vec<u32> = (0..turned.width())
                .filter(|&x| turned.get_pixel(x, y).0[0] > 127)
                .collect();
            lit.iter().sum::<u32>() / u32::try_from(lit.len().max(1)).unwrap()
        };
        assert!(middle_of(5) > middle_of(turned.height() - 6));
        let deep = DynamicImage::ImageRgb16(image::ImageBuffer::from_pixel(
            40,
            30,
            image::Rgb([300, 40000, 7]),
        ));
        let turned = straighten(&deep, -30);
        assert!(
            matches!(turned, DynamicImage::ImageRgb16(_)),
            "16 bits stay"
        );
        assert!(turned.to_rgb16().pixels().all(|p| p.0 == [300, 40000, 7]));
        let bright = DynamicImage::ImageRgba32F(image::ImageBuffer::from_pixel(
            40,
            30,
            image::Rgba([2.5, 0.5, 0.0, 0.75]),
        ));
        let turned = straighten(&bright, 70);
        assert!(
            matches!(turned, DynamicImage::ImageRgba32F(_)),
            "floats and alpha stay"
        );
        assert!(
            turned
                .to_rgba32f()
                .pixels()
                .all(|p| (p.0[0] - 2.5).abs() < 1e-4 && (p.0[3] - 0.75).abs() < 1e-4)
        );
        // A clear half whose hidden colour is blue leaves no blue on the red half's edge.
        let mut half = image::RgbaImage::from_pixel(60, 60, image::Rgba([0, 0, 255, 0]));
        for y in 0..60 {
            for x in 0..30 {
                half.put_pixel(x, y, image::Rgba([255, 0, 0, 255]));
            }
        }
        let turned = straighten(&DynamicImage::ImageRgba8(half), 120).to_rgba8();
        assert!(
            turned.pixels().filter(|p| p.0[3] > 0).all(|p| p.0[2] == 0),
            "no fringe from a hidden colour"
        );
    }

    #[test]
    fn an_even_border_is_found_and_dust_does_not_stop_it() {
        let mut page = image::RgbImage::from_pixel(100, 80, image::Rgb([250, 250, 250]));
        for y in 20..60 {
            for x in 10..90 {
                page.put_pixel(x, y, image::Rgb([90, 60, 30]));
            }
        }
        page.put_pixel(50, 5, image::Rgb([0, 0, 0]));
        let found = inside_border(&DynamicImage::ImageRgb8(page.clone()), 24).unwrap();
        assert_eq!((found.x, found.y, found.w, found.h), (10, 20, 80, 40));
        page.put_pixel(0, 0, image::Rgb([0, 0, 0]));
        let dusty = inside_border(&DynamicImage::ImageRgb8(page.clone()), 24).unwrap();
        assert_eq!(
            (dusty.x, dusty.y, dusty.w, dusty.h),
            (10, 20, 80, 40),
            "dust in a corner"
        );
        let plain = image::RgbImage::from_pixel(50, 40, image::Rgb([90, 60, 30]));
        assert_eq!(
            inside_border(&DynamicImage::ImageRgb8(plain), 24),
            None,
            "all one colour"
        );
        let mut framed = image::RgbImage::from_pixel(50, 40, image::Rgb([90, 60, 30]));
        framed.put_pixel(0, 0, image::Rgb([255, 255, 255]));
        assert_eq!(
            inside_border(&DynamicImage::ImageRgb8(framed), 24),
            None,
            "no border"
        );
    }

    #[test]
    fn levels_stretch_and_count_the_named_channels() {
        let grey = |v: u8| {
            DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
                1,
                1,
                image::Rgb([v, v / 2, 200]),
            ))
        };
        let value = |image: DynamicImage| image.to_rgb8().get_pixel(0, 0).0;
        let stretch = Levels {
            black: 50,
            white: 150,
            ..Levels::default()
        };
        assert_eq!(
            value(levels(&grey(100), stretch))[0],
            128,
            "the middle of 50..150 is the middle"
        );
        assert_eq!(
            value(levels(&grey(40), stretch))[0],
            0,
            "below black is black"
        );
        assert_eq!(
            value(levels(&grey(160), stretch))[0],
            255,
            "above white is white"
        );
        let red = Levels {
            channel: 1,
            black: 50,
            white: 150,
            ..Levels::default()
        };
        assert_eq!(
            value(levels(&grey(100), red)),
            [128, 50, 200],
            "only red changes"
        );
        let out = Levels {
            out_black: 20,
            out_white: 220,
            ..Levels::default()
        };
        assert_eq!(value(levels(&grey(0), out))[0], 20);
        let brighter = Levels {
            gamma: 200,
            ..Levels::default()
        };
        assert!(value(levels(&grey(64), brighter))[0] > 64);
        assert!(
            Levels {
                channel: 2,
                ..Levels::default()
            }
            .is_neutral()
        );
        let odd = Levels {
            black: 255,
            white: 3,
            gamma: 0,
            ..Levels::default()
        }
        .clamped();
        assert!(odd.white > odd.black && odd.gamma == 10);
        let counts = histogram(&grey(100), 0);
        assert_eq!(counts.iter().sum::<u32>(), 1);
        assert_eq!(histogram(&grey(100), 3)[200], 1, "the blue channel's count");
    }

    #[test]
    fn exposure_white_balance_shadows_and_vibrance_move_the_right_way() {
        let grey = DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
            1,
            1,
            image::Rgb([100, 100, 100]),
        ));
        let pixel = |settings: Adjust| adjust(&grey, settings).to_rgb8().get_pixel(0, 0).0;
        let brighter = pixel(Adjust {
            exposure: 100,
            ..Adjust::default()
        });
        assert!(
            brighter[0] > 125 && brighter[0] < 145,
            "one stop: twice the light, {brighter:?}"
        );
        assert!(
            brighter[0] == brighter[1] && brighter[1] == brighter[2],
            "grey stays grey"
        );
        let white = DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
            1,
            1,
            image::Rgb([240, 240, 240]),
        ));
        let up = adjust(
            &white,
            Adjust {
                exposure: 300,
                ..Adjust::default()
            },
        )
        .to_rgb8()
        .get_pixel(0, 0)
        .0;
        assert!(up[0] >= 250, "highlights roll off towards white, {up:?}");
        let warm = pixel(Adjust {
            temperature: 100,
            ..Adjust::default()
        });
        assert!(
            warm[0] > warm[1] && warm[1] > warm[2],
            "warmer: red up, blue down, {warm:?}"
        );
        let magenta = pixel(Adjust {
            tint: 100,
            ..Adjust::default()
        });
        assert!(
            magenta[1] < magenta[0] && magenta[1] < magenta[2],
            "{magenta:?}"
        );
        let dark =
            DynamicImage::ImageRgb8(image::RgbImage::from_pixel(1, 1, image::Rgb([30, 30, 30])));
        let opened = adjust(
            &dark,
            Adjust {
                shadows: 100,
                ..Adjust::default()
            },
        )
        .to_rgb8()
        .get_pixel(0, 0)
        .0;
        assert!(opened[0] > 60, "shadows open dark parts, {opened:?}");
        let one = |image: &DynamicImage, settings: Adjust| {
            adjust(image, settings).to_rgb8().get_pixel(0, 0).0
        };
        let flat =
            |v: [u8; 3]| DynamicImage::ImageRgb8(image::RgbImage::from_pixel(1, 1, image::Rgb(v)));
        let both = Adjust {
            highlights: -100,
            shadows: 100,
            ..Adjust::default()
        };
        assert_eq!(
            one(&flat([128; 3]), both),
            [128; 3],
            "the middle grey stays"
        );
        let down = one(
            &flat([255, 160, 40]),
            Adjust {
                highlights: -100,
                ..Adjust::default()
            },
        );
        assert!(down[0] < 255, "a bright colour comes down, {down:?}");
        let ratio = f64::from(down[0]) / f64::from(down[1]);
        assert!(
            (ratio - 255.0 / 160.0).abs() < 0.05,
            "and keeps its hue, {down:?}"
        );
        let speck = one(
            &flat([1, 0, 0]),
            Adjust {
                shadows: 100,
                ..Adjust::default()
            },
        );
        assert!(
            speck[0] < 120 && speck[1] > 50,
            "a dark speck opens to grey, {speck:?}"
        );
        // A little exposure never darkens anything, and white balance alone keeps white white.
        for value in [0_u8, 64, 128, 200, 231, 240, 250, 255] {
            for exposure in [1, 10, 50, 100, 300] {
                let out = one(
                    &flat([value; 3]),
                    Adjust {
                        exposure,
                        ..Adjust::default()
                    },
                );
                assert!(out[0] >= value, "{value} at {exposure}: {out:?}");
            }
        }
        let warm = one(
            &flat([255; 3]),
            Adjust {
                temperature: 1,
                ..Adjust::default()
            },
        );
        assert_eq!(warm[..2], [255, 255], "red and green stay full, {warm:?}");
        let dull = DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
            1,
            1,
            image::Rgb([120, 100, 100]),
        ));
        let vivid =
            DynamicImage::ImageRgb8(image::RgbImage::from_pixel(1, 1, image::Rgb([250, 10, 10])));
        let more = Adjust {
            vibrance: 100,
            ..Adjust::default()
        };
        let d = adjust(&dull, more).to_rgb8().get_pixel(0, 0).0;
        let v = adjust(&vivid, more).to_rgb8().get_pixel(0, 0).0;
        assert!(
            i32::from(d[0]) - i32::from(d[1]) > 30,
            "a dull colour gains most, {d:?}"
        );
        assert!(v[0] >= 250 && v[1] <= 10, "a vivid one stays, {v:?}");
        assert!(
            Adjust {
                exposure: 400,
                ..Adjust::default()
            }
            .clamped()
            .exposure
                == 300
        );
    }

    #[test]
    fn channels_swap_split_and_flatten() {
        let mut pixels = image::RgbaImage::new(2, 1);
        pixels.put_pixel(0, 0, image::Rgba([10, 20, 30, 255]));
        pixels.put_pixel(1, 0, image::Rgba([200, 100, 0, 0]));
        let photo = DynamicImage::ImageRgba8(pixels);
        let swapped = swap(&photo, Order::Bgr).to_rgba8();
        assert_eq!(swapped.get_pixel(0, 0).0, [30, 20, 10, 255]);
        let swapped = swap(&photo, Order::Gbr).to_rgba8();
        assert_eq!(swapped.get_pixel(0, 0).0, [20, 30, 10, 255]);
        for (index, order) in [Order::Rbg, Order::Bgr, Order::Brg, Order::Grb, Order::Gbr]
            .into_iter()
            .enumerate()
        {
            assert_eq!(
                Order::from_index(i32::try_from(index).unwrap()),
                Some(order)
            );
        }
        assert_eq!(Order::from_index(5), None);
        let green = extract(&photo, Channel::Green).to_luma8();
        assert_eq!(green.as_raw(), &[20, 100]);
        let alpha = extract(&photo, Channel::Alpha).to_luma8();
        assert_eq!(alpha.as_raw(), &[255, 0]);
        let opaque = DynamicImage::ImageRgb8(image::RgbImage::new(1, 1));
        assert_eq!(extract(&opaque, Channel::Alpha).to_luma8().as_raw(), &[255]);
        let flat = flatten(&photo, [255, 255, 255]);
        assert!(!flat.has_alpha());
        let flat = flat.to_rgb8();
        assert_eq!(
            flat.get_pixel(0, 0).0,
            [10, 20, 30],
            "an opaque pixel stays"
        );
        assert_eq!(
            flat.get_pixel(1, 0).0,
            [255, 255, 255],
            "a clear one takes the background"
        );
        let half = DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
            1,
            1,
            image::Rgba([0, 0, 0, 128]),
        ));
        assert_eq!(
            flatten(&half, [255, 255, 255]).to_rgb8().get_pixel(0, 0).0,
            [127, 127, 127]
        );
        assert_eq!(flatten(&opaque, [9, 9, 9]), opaque, "nothing to flatten");
    }

    fn size(image: &DynamicImage) -> (u32, u32) {
        image.dimensions()
    }
    fn solid(width: u32, height: u32, colour: [u8; 3]) -> DynamicImage {
        DynamicImage::ImageRgb8(RgbImage::from_pixel(width, height, Rgb(colour)))
    }
    fn pixel(image: &DynamicImage, x: u32, y: u32) -> [u8; 3] {
        let p = image.get_pixel(x, y);
        [p[0], p[1], p[2]]
    }

    #[test]
    fn areas_round_trip_and_stay_inside_the_image() {
        let rect = Rect {
            x: 10,
            y: 20,
            w: 30,
            h: 40,
        };
        let area = Area::from_pixels(rect, 120, 80).unwrap();
        assert_eq!(area.pixels(120, 80), rect);
        assert_eq!(
            area.pixels(60, 40),
            Rect {
                x: 5,
                y: 10,
                w: 15,
                h: 20
            }
        );
        let tiny = area.pixels(1, 1);
        assert_eq!((tiny.x, tiny.y, tiny.w, tiny.h), (0, 0, 1, 1));
        assert!(
            Area::from_pixels(
                Rect {
                    x: 100,
                    y: 0,
                    w: 30,
                    h: 1
                },
                120,
                80
            )
            .is_none()
        );
        assert!(
            Area::from_pixels(
                Rect {
                    x: 0,
                    y: 0,
                    w: 0,
                    h: 1
                },
                120,
                80
            )
            .is_none()
        );
        let cropped = crop(&solid(120, 80, [1, 2, 3]), area);
        assert_eq!(size(&cropped), (30, 40));
    }

    #[test]
    fn turns_and_flips_move_known_pixels() {
        let mut image = RgbImage::from_pixel(3, 2, Rgb([0, 0, 0]));
        image.put_pixel(0, 0, Rgb([255, 0, 0]));
        let image = DynamicImage::ImageRgb8(image);
        let right = turn(&image, Turn::Right);
        assert_eq!(size(&right), (2, 3));
        assert_eq!(pixel(&right, 1, 0), [255, 0, 0]);
        let left = turn(&image, Turn::Left);
        assert_eq!(pixel(&left, 0, 2), [255, 0, 0]);
        let half = turn(&image, Turn::Half);
        assert_eq!(size(&half), (3, 2));
        assert_eq!(pixel(&half, 2, 1), [255, 0, 0]);
        assert_eq!(pixel(&flip(&image, Axis::Horizontal), 2, 0), [255, 0, 0]);
        assert_eq!(pixel(&flip(&image, Axis::Vertical), 0, 1), [255, 0, 0]);
    }

    #[test]
    fn resize_keeps_ratios_and_refuses_oversized_results() {
        assert_eq!(keep_ratio(4000, 3000, 1000), 750);
        assert_eq!(keep_ratio(3000, 4000, 750), 1000);
        assert_eq!(keep_ratio(1000, 1, 10), 1);
        assert_eq!(scaled(4000, 3000, 25), (1000, 750));
        assert_eq!(scaled(3, 3, 1), (1, 1));
        let image = solid(120, 80, [9, 9, 9]);
        assert_eq!(size(&resize(&image, 60, 40).unwrap()), (60, 40));
        assert!(resize(&image, 0, 40).is_err());
        assert!(resize(&image, MAX_SIDE + 1, 40).is_err());
        assert!(resize(&image, 8000, 8000).is_err());
    }

    #[test]
    fn colour_settings_change_known_pixels() {
        let grey = |v| solid(1, 1, [v, v, v]);
        let set = |brightness, contrast, gamma| Adjust {
            brightness,
            contrast,
            gamma,
            ..Adjust::default()
        };
        assert_eq!(pixel(&adjust(&grey(0), set(100, 0, 100)), 0, 0), [128; 3]);
        assert_eq!(pixel(&adjust(&grey(128), set(100, 0, 100)), 0, 0), [255; 3]);
        assert_eq!(
            pixel(&adjust(&grey(255), set(-100, 0, 100)), 0, 0),
            [128; 3]
        );
        assert_eq!(pixel(&adjust(&grey(64), set(0, 100, 100)), 0, 0), [0; 3]);
        assert_eq!(pixel(&adjust(&grey(192), set(0, 100, 100)), 0, 0), [255; 3]);
        assert_eq!(pixel(&adjust(&grey(30), set(0, -100, 100)), 0, 0), [128; 3]);
        assert_eq!(pixel(&adjust(&grey(64), set(0, 0, 200)), 0, 0), [128; 3]);
        let colour = solid(1, 1, [200, 100, 50]);
        let grey_out = Adjust {
            saturation: -100,
            ..Adjust::default()
        };
        assert_eq!(pixel(&adjust(&colour, grey_out), 0, 0), [124; 3]);
        let vivid = Adjust {
            saturation: 100,
            ..Adjust::default()
        };
        assert_eq!(pixel(&adjust(&colour, vivid), 0, 0), [255, 76, 0]);
        assert_eq!(adjust(&colour, Adjust::default()), colour);
        assert!(
            Adjust {
                gamma: 1000,
                ..Adjust::default()
            }
            .clamped()
            .gamma
                == 300
        );
    }

    #[test]
    fn sharpening_raises_edge_contrast_only() {
        let mut image = RgbImage::from_pixel(8, 8, Rgb([60, 60, 60]));
        for y in 0..8 {
            for x in 4..8 {
                image.put_pixel(x, y, Rgb([180, 180, 180]));
            }
        }
        let image = DynamicImage::ImageRgb8(image);
        let sharp = adjust(
            &image,
            Adjust {
                sharpen: 100,
                ..Adjust::default()
            },
        );
        assert!(pixel(&sharp, 3, 4)[0] < 60);
        assert!(pixel(&sharp, 4, 4)[0] > 180);
        assert_eq!(pixel(&sharp, 0, 4), [60; 3]);
    }

    #[test]
    fn a_reduced_copy_is_sharpened_as_much_as_the_photo_seen_that_small() {
        let photo = RgbImage::from_fn(600, 400, |x, y| {
            // Edges and detail of many sizes.
            let wave = |at: u32, by: f64| (f64::from(at) / by).sin();
            let value = 128.0
                + 40.0 * wave(x, 9.0) * wave(y, 7.0)
                + 30.0 * wave(x + y, 3.0)
                + if (x / 40 + y / 40) % 2 == 0 {
                    25.0
                } else {
                    -25.0
                };
            Rgb([value.clamp(0.0, 255.0) as u8; 3])
        });
        let photo = DynamicImage::ImageRgb8(photo);
        let settings = Adjust {
            sharpen: 100,
            ..Adjust::default()
        };
        let copy = photo.thumbnail(150, 100);
        let file = adjust(&photo, settings).thumbnail(150, 100).to_rgb8();
        let apart = |seen: DynamicImage| {
            let seen = seen.to_rgb8();
            let sum: u32 = (seen.as_raw().iter().zip(file.as_raw()))
                .map(|(a, b)| u32::from(a.abs_diff(*b)))
                .sum();
            f64::from(sum) / file.as_raw().len() as f64
        };
        let (alike, as_a_photo) = (
            apart(adjust_copy(&copy, settings, 600)),
            apart(adjust(&copy, settings)),
        );
        assert!(alike < as_a_photo / 3.0, "{alike} against {as_a_photo}");
    }

    #[test]
    fn red_eye_neutralises_a_red_disc_and_nothing_else() {
        let skin = [200, 150, 120];
        let mut image = RgbImage::from_pixel(40, 40, Rgb(skin));
        for (x, y, pixel) in image.enumerate_pixels_mut() {
            let (dx, dy) = (x as i32 - 20, y as i32 - 20);
            if dx * dx + dy * dy <= 36 {
                *pixel = Rgb([220, 30, 40]);
            }
        }
        let image = DynamicImage::ImageRgb8(image);
        let area = Area::from_pixels(
            Rect {
                x: 12,
                y: 12,
                w: 16,
                h: 16,
            },
            40,
            40,
        )
        .unwrap();
        let fixed = red_eye(&image, area);
        let centre = pixel(&fixed, 20, 20);
        assert!(centre[0] == centre[1] && centre[1] == centre[2] && centre[0] <= 40);
        assert_eq!(pixel(&fixed, 13, 13), skin);
        assert_eq!(pixel(&fixed, 2, 2), skin);
        let outside = Area::from_pixels(
            Rect {
                x: 0,
                y: 0,
                w: 8,
                h: 8,
            },
            40,
            40,
        )
        .unwrap();
        assert_eq!(pixel(&red_eye(&image, outside), 20, 20), [220, 30, 40]);
    }

    #[test]
    fn auto_level_stretches_each_channel_and_keeps_flat_images() {
        let image = DynamicImage::ImageRgb8(RgbImage::from_fn(100, 1, |x, _| {
            let v = 50 + x as u8;
            Rgb([v, v / 2 + 20, 90])
        }));
        let levelled = auto_level(&image);
        assert_eq!(pixel(&levelled, 0, 0)[0], 0);
        assert_eq!(pixel(&levelled, 99, 0)[0], 255);
        assert_eq!(pixel(&levelled, 99, 0)[1], 255);
        assert_eq!(pixel(&levelled, 50, 0)[2], 90);
        assert_eq!(auto_level(&solid(4, 4, [7, 8, 9])), solid(4, 4, [7, 8, 9]));
    }

    #[test]
    fn crop_boxes_keep_the_ratio_and_stay_inside() {
        assert_eq!(
            initial_box(0, false, 400, 300),
            Rect {
                x: 0,
                y: 0,
                w: 400,
                h: 300
            }
        );
        assert_eq!(
            initial_box(1, false, 400, 300),
            Rect {
                x: 50,
                y: 0,
                w: 300,
                h: 300
            }
        );
        assert_eq!(
            initial_box(4, false, 400, 300),
            Rect {
                x: 0,
                y: 37,
                w: 400,
                h: 225
            }
        );
        assert_eq!(
            initial_box(2, true, 400, 300),
            Rect {
                x: 87,
                y: 0,
                w: 225,
                h: 300
            }
        );
        assert_eq!(
            drag_box((10, 10), (110, 60), 0, false, 400, 300),
            Rect {
                x: 10,
                y: 10,
                w: 100,
                h: 50
            }
        );
        assert_eq!(
            drag_box((110, 60), (10, 10), 0, false, 400, 300),
            Rect {
                x: 10,
                y: 10,
                w: 100,
                h: 50
            }
        );
        let square = drag_box((350, 250), (500, 500), 1, false, 400, 300);
        assert_eq!(
            square,
            Rect {
                x: 350,
                y: 250,
                w: 50,
                h: 50
            }
        );
        for (from, to) in [
            ((0, 0), (400, 300)),
            ((200, 150), (0, 0)),
            ((399, 1), (0, 299)),
        ] {
            for preset in 1..=4 {
                let rect = drag_box(from, to, preset, false, 400, 300);
                assert!(rect.x + rect.w <= 400 && rect.y + rect.h <= 300);
                let (rw, rh) = ratio(preset, false).unwrap();
                let expected = f64::from(rect.w) * f64::from(rh) / f64::from(rw);
                assert!(
                    (expected - f64::from(rect.h)).abs() <= 1.0,
                    "{preset}: {rect:?}"
                );
            }
        }
        assert_eq!(
            drag_box((5, 5), (5, 5), 0, false, 400, 300),
            Rect {
                x: 5,
                y: 5,
                w: 1,
                h: 1
            }
        );
        assert_eq!(
            drag_box((400, 300), (500, 400), 0, false, 400, 300),
            Rect {
                x: 399,
                y: 299,
                w: 1,
                h: 1
            }
        );
        let typed = typed_box(
            Rect {
                x: 300,
                y: 250,
                w: 200,
                h: 10,
            },
            2,
            false,
            400,
            300,
            false,
        );
        assert_eq!(
            typed,
            Rect {
                x: 200,
                y: 150,
                w: 200,
                h: 150
            }
        );
        let tall = typed_box(
            Rect {
                x: 0,
                y: 0,
                w: 10,
                h: 600,
            },
            3,
            false,
            400,
            300,
            true,
        );
        assert_eq!(
            tall,
            Rect {
                x: 0,
                y: 0,
                w: 400,
                h: 267
            }
        );
        let free = typed_box(
            Rect {
                x: 390,
                y: 0,
                w: 50,
                h: 50,
            },
            0,
            false,
            400,
            300,
            false,
        );
        assert_eq!(
            free,
            Rect {
                x: 350,
                y: 0,
                w: 50,
                h: 50
            }
        );
    }

    #[test]
    fn filters_change_known_colours() {
        let image = DynamicImage::ImageRgb8(image::RgbImage::from_fn(2, 1, |x, _| {
            if x == 0 {
                image::Rgb([200, 40, 10])
            } else {
                image::Rgb([0, 0, 0])
            }
        }));
        let mono = filter(&image, Filter::Mono).to_rgb8();
        let p = mono.get_pixel(0, 0);
        assert!(p[0] == p[1] && p[1] == p[2]);
        let negative = filter(&image, Filter::Negative).to_rgb8();
        assert_eq!(negative.get_pixel(1, 0).0, [255, 255, 255]);
        let sepia = filter(&image, Filter::Sepia).to_rgb8();
        let s = sepia.get_pixel(0, 0);
        assert!(s[0] >= s[1] && s[1] >= s[2], "sepia is warm brown");
        assert!(filter(&image, Filter::Warm).to_rgb8().get_pixel(0, 0)[2] < 10);
        assert!(filter(&image, Filter::Cool).to_rgb8().get_pixel(0, 0)[0] < 200);
        assert_eq!(Filter::from_index(5), None);
    }
}
