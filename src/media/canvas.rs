//! Join images' canvas: photos laid on a sheet as layers, the first at the bottom, each with its
//! own place and size, crop, flips, quarter turns and opacity, and the sheet put together at full
//! size only when it is saved, one photo in memory at a time.
use super::edit::{MAX_PIXELS, MAX_SIDE};
use image::{DynamicImage, Rgba, RgbaImage, imageops};
use std::path::PathBuf;

/// The largest share of a side one crop edge takes, so something always stays.
pub const MOST_CROP: f32 = 0.45;
/// The most a photo is enlarged on the sheet, so that putting the sheet together stays within
/// the sheet's own size and a few of the photo's pixels on each side.
const MOST_ENLARGED: f64 = 16.0;

/// How a photo is shaped before it is laid: crop, then flips, then quarter turns.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shape {
    /// Left, top, right and bottom, each a share of the upright photo, 0 to `MOST_CROP`.
    pub crop: [f32; 4],
    pub flip_h: bool,
    pub flip_v: bool,
    /// Quarter turns clockwise, 0 to 3.
    pub turns: u8,
}

impl Shape {
    /// The crop kept within its bounds.
    fn crop(&self) -> [f32; 4] {
        self.crop.map(|c| {
            if c.is_finite() {
                c.clamp(0.0, MOST_CROP)
            } else {
                0.0
            }
        })
    }

    /// For each edge of the photo as it shows, left, top, right and bottom, the edge of the
    /// upright photo it is: the flips, then the turns, move them round.
    fn shown_edges(&self) -> [usize; 4] {
        let mut edges = [0, 1, 2, 3];
        if self.flip_h {
            edges.swap(0, 2);
        }
        if self.flip_v {
            edges.swap(1, 3);
        }
        // A quarter turn clockwise brings the bottom to the left.
        for _ in 0..self.turns % 4 {
            edges = [edges[3], edges[0], edges[1], edges[2]];
        }
        edges
    }

    /// The crop of each edge as the photo shows: left, top, right and bottom.
    pub fn shown_crop(&self) -> [f32; 4] {
        let crop = self.crop();
        self.shown_edges().map(|edge| crop[edge])
    }

    /// The shape with the crop of each edge as the photo shows: left, top, right and bottom.
    pub fn with_shown_crop(&self, shown: [f32; 4]) -> Self {
        let mut crop = self.crop;
        for (edge, share) in self.shown_edges().into_iter().zip(shown) {
            crop[edge] = share;
        }
        Self { crop, ..*self }
    }

    /// How many pixels the crop takes off each edge of the photo as it shows, left, top, right
    /// and bottom, for an upright photo of this size.
    fn shown_crop_pixels(&self, natural: (u32, u32)) -> [u32; 4] {
        let (left, top, w, h) = self.kept(natural);
        let upright = [
            left,
            top,
            natural.0.saturating_sub(left + w),
            natural.1.saturating_sub(top + h),
        ];
        self.shown_edges().map(|edge| upright[edge])
    }

    /// The pixels of an upright `width` × `height` photo the crop keeps: left, top, width and
    /// height, at least one pixel each way.
    pub fn kept(&self, (width, height): (u32, u32)) -> (u32, u32, u32, u32) {
        let [l, t, r, b] = self.crop();
        let edge = |share: f32, side: u32| (share * side as f32).round() as u32;
        let (left, top) = (edge(l, width), edge(t, height));
        let w = width.saturating_sub(left + edge(r, width)).max(1);
        let h = height.saturating_sub(top + edge(b, height)).max(1);
        (
            left.min(width.saturating_sub(1)),
            top.min(height.saturating_sub(1)),
            w,
            h,
        )
    }

    /// The size the shaped photo has, for an upright photo of this size.
    pub fn size(&self, natural: (u32, u32)) -> (u32, u32) {
        let (_, _, w, h) = self.kept(natural);
        if self.turns % 2 == 1 { (h, w) } else { (w, h) }
    }

    /// The photo cropped, flipped and turned.
    pub fn apply(&self, image: &DynamicImage) -> DynamicImage {
        let (x, y, w, h) = self.kept((image.width(), image.height()));
        let w = w.min(image.width() - x);
        let h = h.min(image.height() - y);
        let mut shaped = image.crop_imm(x, y, w, h);
        if self.flip_h {
            shaped = shaped.fliph();
        }
        if self.flip_v {
            shaped = shaped.flipv();
        }
        match self.turns % 4 {
            1 => shaped.rotate90(),
            2 => shaped.rotate180(),
            3 => shaped.rotate270(),
            _ => shaped,
        }
    }
}

/// One photo on the canvas.
#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    pub path: PathBuf,
    /// Its upright size in pixels when it was read.
    pub natural: (u32, u32),
    pub shape: Shape,
    /// Its place and size on the sheet, in the sheet's pixels; it may reach past the edges.
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    /// 0 to 1.
    pub opacity: f32,
}

/// The sheet: its size in pixels and its background, red, green, blue and alpha.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sheet {
    pub width: u32,
    pub height: u32,
    pub background: [u8; 4],
}

/// Whether a sheet of this size can be made: within the editor's limits.
pub fn fits(width: u32, height: u32) -> bool {
    width >= 1
        && height >= 1
        && width <= MAX_SIDE
        && height <= MAX_SIDE
        && u64::from(width) * u64::from(height) <= MAX_PIXELS
}

/// A photo brought to exactly `w` × `h` pixels: one much larger is first shrunk fast to twice
/// that, then the careful filter works on what is left.
pub fn scaled(image: &DynamicImage, w: u32, h: u32) -> RgbaImage {
    if (w, h) == (image.width(), image.height()) {
        image.to_rgba8()
    } else if image.width() > w.saturating_mul(3) && image.height() > h.saturating_mul(3) {
        image
            .thumbnail_exact(w * 2, h * 2)
            .resize_exact(w, h, imageops::FilterType::Lanczos3)
            .to_rgba8()
    } else {
        image
            .resize_exact(w, h, imageops::FilterType::Lanczos3)
            .to_rgba8()
    }
}

/// The sheet put together: each layer, bottom first, that shows on the sheet is read by `load`
/// at full size, shaped, and only the part of it that shows is brought to its size on the sheet
/// and laid there with its opacity; one that does not show is not read. A sheet past the
/// limits, or a photo `load` refuses, stops it.
pub fn render(
    sheet: Sheet,
    layers: &[Layer],
    mut load: impl FnMut(&Layer) -> Result<DynamicImage, String>,
) -> Result<RgbaImage, String> {
    if !fits(sheet.width, sheet.height) {
        return Err(format!(
            "The canvas may be at most {MAX_SIDE} pixels a side and {} megapixels.",
            MAX_PIXELS / 1_000_000
        ));
    }
    let mut out = RgbaImage::from_pixel(sheet.width, sheet.height, Rgba(sheet.background));
    let (sheet_w, sheet_h) = (f64::from(sheet.width), f64::from(sheet.height));
    for layer in layers {
        // What of the layer shows on the sheet, in the sheet's pixels.
        let (left, top) = (layer.x.max(0.0), layer.y.max(0.0));
        let (right, bottom) = (
            (layer.x + layer.w).min(sheet_w),
            (layer.y + layer.h).min(sheet_h),
        );
        let finite = [layer.x, layer.y, layer.w, layer.h]
            .iter()
            .all(|v| v.is_finite());
        if !finite || right - left < 0.5 || bottom - top < 0.5 {
            continue;
        }
        let shaped = layer.shape.apply(&load(layer)?);
        let (shaped_w, shaped_h) = (f64::from(shaped.width()), f64::from(shaped.height()));
        let (scale_x, scale_y) = (layer.w / shaped_w, layer.h / shaped_h);
        // The photo's pixels under that part, with a margin for the filter, kept in the photo.
        let margin = 2.0;
        let pick = |from: f64, to: f64, at: f64, scale: f64, side: f64| {
            let start = ((from - at) / scale - margin)
                .floor()
                .clamp(0.0, side - 1.0);
            let end = ((to - at) / scale + margin).ceil().clamp(start + 1.0, side);
            (start, end)
        };
        let (x0, x1) = pick(left, right, layer.x, scale_x, shaped_w);
        let (y0, y1) = pick(top, bottom, layer.y, scale_y, shaped_h);
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "within the photo and the sheet"
        )]
        let (part, size, place) = {
            // Both ends rounded on the sheet, so that layers that touch meet without a seam.
            let ends = |at: f64, from: f64, to: f64, scale: f64| {
                let (start, end) = ((at + from * scale).round(), (at + to * scale).round());
                (start as i64, (end - start).max(1.0) as u32)
            };
            let (left, width) = ends(layer.x, x0, x1, scale_x);
            let (top, height) = ends(layer.y, y0, y1, scale_y);
            (
                shaped.crop_imm(x0 as u32, y0 as u32, (x1 - x0) as u32, (y1 - y0) as u32),
                (width, height),
                (left, top),
            )
        };
        drop(shaped);
        let mut piece = scaled(&part, size.0, size.1);
        let opacity = if layer.opacity.is_finite() {
            layer.opacity.clamp(0.0, 1.0)
        } else {
            1.0
        };
        if opacity < 1.0 {
            for pixel in piece.pixels_mut() {
                pixel[3] = (f32::from(pixel[3]) * opacity).round() as u8;
            }
        }
        imageops::overlay(&mut out, &piece, place.0, place.1);
    }
    Ok(out)
}

impl Layer {
    /// A photo of upright size `natural` laid unshaped at this place and size.
    pub fn new(path: PathBuf, natural: (u32, u32), (x, y, w, h): (u32, u32, u32, u32)) -> Self {
        Self {
            path,
            natural,
            shape: Shape::default(),
            x: f64::from(x),
            y: f64::from(y),
            w: f64::from(w),
            h: f64::from(h),
            opacity: 1.0,
        }
    }

    /// Its height over its width as shaped.
    fn tallness(&self) -> f64 {
        let (w, h) = self.shape.size(self.natural);
        f64::from(h) / f64::from(w.max(1))
    }

    /// The layer at a new place and width, its shape kept; at least a pixel wide and at most
    /// twice the editor's largest side.
    pub fn placed(&self, x: f64, y: f64, w: f64) -> Self {
        let tallness = self.tallness();
        let w = self.bounded(if w.is_finite() { w } else { self.w });
        let keep = |v: f64, old: f64| if v.is_finite() { v } else { old };
        Self {
            x: keep(x, self.x),
            y: keep(y, self.y),
            w,
            h: (w * tallness).max(1.0),
            ..self.clone()
        }
    }

    /// A width the layer may take as shaped: at least a pixel, at most `MOST_ENLARGED` times
    /// the photo's own and twice the editor's largest side either way.
    fn bounded(&self, w: f64) -> f64 {
        let most = f64::from(MAX_SIDE) * 2.0;
        let (shaped_w, _) = self.shape.size(self.natural);
        w.min(f64::from(shaped_w) * MOST_ENLARGED)
            .min(most)
            .min(most / self.tallness().max(f64::MIN_POSITIVE))
            .max(1.0)
    }

    /// The layer cropped anew, edge by edge as it shows: the pixels it keeps stay where they
    /// were, as large as before, within the bounds a layer keeps.
    pub fn cropped(&self, shown: [f32; 4]) -> Self {
        let shape = self.shape.with_shown_crop(shown);
        let (old_w, _) = self.shape.size(self.natural);
        let scale = self.w / f64::from(old_w.max(1));
        let (before, after) = (
            self.shape.shown_crop_pixels(self.natural),
            shape.shown_crop_pixels(self.natural),
        );
        let shift = |edge: usize| (f64::from(after[edge]) - f64::from(before[edge])) * scale;
        let (new_w, _) = shape.size(self.natural);
        let moved = Self {
            shape,
            x: self.x + shift(0),
            y: self.y + shift(1),
            ..self.clone()
        };
        moved.placed(moved.x, moved.y, f64::from(new_w) * scale)
    }

    /// The layer shaped anew, as large for each of the photo's pixels as before and about the
    /// same middle.
    pub fn reshaped(&self, shape: Shape) -> Self {
        let (old_w, _) = self.shape.size(self.natural);
        let scale = self.w / f64::from(old_w.max(1));
        let (new_w, new_h) = shape.size(self.natural);
        let (w, h) = (f64::from(new_w) * scale, f64::from(new_h) * scale);
        let (cx, cy) = (self.x + self.w / 2.0, self.y + self.h / 2.0);
        Self {
            shape,
            x: cx - w / 2.0,
            y: cy - h / 2.0,
            w,
            h,
            ..self.clone()
        }
    }
}

/// The box the layers cover, left, top, width and height in the sheet's pixels; `None` without
/// layers.
pub fn covered(layers: &[Layer]) -> Option<(f64, f64, f64, f64)> {
    let left = layers.iter().map(|l| l.x).reduce(f64::min)?;
    let top = layers.iter().map(|l| l.y).reduce(f64::min)?;
    let right = layers.iter().map(|l| l.x + l.w).reduce(f64::max)?;
    let bottom = layers.iter().map(|l| l.y + l.h).reduce(f64::max)?;
    Some((left, top, right - left, bottom - top))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn photo(w: u32, h: u32, colour: [u8; 3]) -> DynamicImage {
        DynamicImage::ImageRgb8(image::RgbImage::from_pixel(w, h, image::Rgb(colour)))
    }

    #[test]
    fn a_shape_crops_then_flips_then_turns() {
        let shape = Shape {
            crop: [0.25, 0.0, 0.0, 0.25],
            turns: 1,
            ..Shape::default()
        };
        assert_eq!(shape.kept((100, 40)), (25, 0, 75, 30));
        assert_eq!(shape.size((100, 40)), (30, 75));
        let image = DynamicImage::ImageRgb8(image::RgbImage::from_fn(100, 40, |x, y| {
            image::Rgb([x as u8, y as u8, 0])
        }));
        let shaped = shape.apply(&image);
        assert_eq!((shaped.width(), shaped.height()), (30, 75));
        // A crop past its bound keeps something.
        let wild = Shape {
            crop: [0.9, 0.9, 0.9, f32::NAN],
            ..Shape::default()
        };
        let (_, _, w, h) = wild.kept((100, 100));
        assert!(w >= 1 && h >= 1);
    }

    #[test]
    fn layers_are_laid_bottom_first_with_their_opacity() -> Result<(), String> {
        let layer = |path: &str, x: f64, opacity: f32| Layer {
            path: PathBuf::from(path),
            natural: (10, 10),
            shape: Shape::default(),
            x,
            y: 0.0,
            w: 20.0,
            h: 20.0,
            opacity,
        };
        let sheet = Sheet {
            width: 40,
            height: 20,
            background: [255, 255, 255, 255],
        };
        let layers = [layer("red", 0.0, 1.0), layer("blue", 10.0, 0.5)];
        let out = render(sheet, &layers, |layer| {
            Ok(if layer.path == Path::new("red") {
                photo(10, 10, [255, 0, 0])
            } else {
                photo(10, 10, [0, 0, 255])
            })
        })?;
        assert_eq!(out.get_pixel(5, 5).0, [255, 0, 0, 255], "red alone");
        let both = out.get_pixel(15, 5).0;
        assert!(
            both[0] > 100 && both[2] > 100,
            "blue at half over red: {both:?}"
        );
        let blue = out.get_pixel(25, 5).0;
        assert!(
            blue[2] > 200 && blue[0] > 100,
            "blue at half over white: {blue:?}"
        );
        assert_eq!(out.get_pixel(35, 5).0, [255, 255, 255, 255], "background");
        // A photo the loader refuses stops it; one off the sheet is not read at all.
        assert!(render(sheet, &layers, |_| Err("changed".into())).is_err());
        let away = [layer("red", 100.0, 1.0)];
        assert!(render(sheet, &away, |_| Err("read".into())).is_ok());
        assert!(!fits(20_000, 10) && !fits(0, 10) && fits(4000, 3000));
        Ok(())
    }

    #[test]
    fn a_layer_keeps_its_shape_and_middle() {
        let layer = Layer::new(PathBuf::from("a"), (200, 100), (10, 20, 100, 50));
        let moved = layer.placed(0.0, 0.0, 40.0);
        assert_eq!((moved.x, moved.y, moved.w, moved.h), (0.0, 0.0, 40.0, 20.0));
        let turned = layer.reshaped(Shape {
            turns: 1,
            ..Shape::default()
        });
        assert_eq!(
            (turned.w, turned.h),
            (50.0, 100.0),
            "turned about its middle"
        );
        assert_eq!((turned.x + 25.0, turned.y + 50.0), (60.0, 45.0));
        let cropped = layer.reshaped(Shape {
            crop: [0.25, 0.0, 0.25, 0.0],
            ..Shape::default()
        });
        assert_eq!(
            (cropped.w, cropped.h),
            (50.0, 50.0),
            "as large a pixel as before"
        );
        assert_eq!(
            covered(&[layer.clone(), moved]),
            Some((0.0, 0.0, 110.0, 70.0))
        );
        assert!(layer.placed(f64::NAN, 0.0, f64::INFINITY).w.is_finite());
    }

    #[test]
    fn a_crop_goes_on_the_edge_as_it_shows_and_keeps_the_pixels_in_place() {
        let turned = Shape {
            turns: 1,
            ..Shape::default()
        };
        // Turned clockwise, the left as it shows is the upright bottom.
        let cropped = turned.with_shown_crop([0.2, 0.0, 0.0, 0.0]);
        assert_eq!(cropped.crop, [0.0, 0.0, 0.0, 0.2]);
        assert_eq!(cropped.shown_crop(), [0.2, 0.0, 0.0, 0.0]);
        let flipped = Shape {
            flip_h: true,
            ..Shape::default()
        };
        assert_eq!(
            flipped.with_shown_crop([0.1, 0.0, 0.0, 0.0]).crop,
            [0.0, 0.0, 0.1, 0.0]
        );
        // Cropping the left keeps the right edge where it was.
        let layer = Layer::new(PathBuf::from("a"), (200, 100), (0, 0, 200, 100));
        let less = layer.cropped([0.25, 0.0, 0.0, 0.0]);
        assert_eq!((less.x, less.w, less.x + less.w), (50.0, 150.0, 200.0));
    }

    #[test]
    fn only_what_shows_of_a_large_layer_is_scaled() -> Result<(), String> {
        let sheet = Sheet {
            width: 10,
            height: 10,
            background: [0, 0, 0, 255],
        };
        // A photo laid a hundred times larger than the sheet, its top left on it.
        let huge = Layer::new(PathBuf::from("big"), (100, 100), (0, 0, 10_000, 10_000));
        let out = render(sheet, &[huge], |_| {
            Ok(DynamicImage::ImageRgb8(image::RgbImage::from_fn(
                100,
                100,
                |x, _| image::Rgb([if x == 0 { 255 } else { 0 }, 0, 0]),
            )))
        })?;
        // The photo's first column, a hundred sheet pixels wide, covers the whole sheet.
        assert!(
            out.pixels().all(|p| p.0[0] > 200),
            "{:?}",
            out.get_pixel(9, 9)
        );
        Ok(())
    }

    #[test]
    fn a_layer_is_enlarged_at_most_sixteen_times() {
        let layer = Layer::new(PathBuf::from("a"), (10, 10), (0, 0, 10, 10));
        assert_eq!(layer.placed(0.0, 0.0, 30_000.0).w, 160.0);
        // Cropped small, enlarged, then uncropped: still within the bound.
        let small = layer.cropped([0.4, 0.4, 0.4, 0.4]);
        let large = small.placed(0.0, 0.0, 10_000.0);
        let whole = large.cropped([0.0; 4]);
        assert!(whole.w <= 160.0, "{}", whole.w);
    }
}
