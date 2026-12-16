//! The editor's effects: each a whole look, laid over the photo at a strength from 0 to 100.
//! Own code on the `image` crate; transparency stays as it was.
use super::colour;
use image::{DynamicImage, GrayImage, Rgba, RgbaImage, imageops};

/// One effect of Image → Effects…, in the order the tool shows them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    Warmer,
    Cooler,
    /// Darker edges.
    Vignette,
    /// Blurred edges around a sharp middle.
    BlurredEdges,
    /// Faded warm colours and soft dark corners, as an old print.
    Vintage,
    /// Strong contrast and colour with dark corners, as a toy camera.
    Lomo,
    /// Leaves and grass light, sky dark, as infrared film.
    Infrared,
    /// Film grain.
    Grain,
    /// Lifted blacks and softer colour.
    Fade,
    /// Shadows in deep blue, light in warm peach.
    Duotone,
    /// A pencil drawing.
    Sketch,
    /// Large square pixels.
    Pixelate,
    /// A sharp band across the middle and blur above and below, as a miniature.
    TiltShift,
    /// Round dots of each part's colour on white, larger where it is darker, as in print.
    Halftone,
    /// Edges fading to a deep blue instead of black.
    ColouredEdges,
}

/// The most pixels an effect works on: it holds three full copies of the photo, which at this
/// size come to about half a gigabyte.
pub const MAX_PIXELS: u64 = 50_000_000;

/// Whether an effect works on a photo of this size.
pub fn fits(width: u32, height: u32) -> bool {
    u64::from(width) * u64::from(height) <= MAX_PIXELS
}

/// Every effect, in the tool's order.
pub const ALL: [Effect; 15] = [
    Effect::Warmer,
    Effect::Cooler,
    Effect::Vignette,
    Effect::BlurredEdges,
    Effect::Vintage,
    Effect::Lomo,
    Effect::Infrared,
    Effect::Grain,
    Effect::Fade,
    Effect::Duotone,
    Effect::Sketch,
    Effect::Pixelate,
    Effect::TiltShift,
    Effect::Halftone,
    Effect::ColouredEdges,
];

impl Effect {
    /// The effect at the tool's index.
    pub fn from_index(index: i32) -> Option<Self> {
        ALL.get(usize::try_from(index).ok()?).copied()
    }

    /// The name the tool shows.
    pub fn name(self) -> &'static str {
        match self {
            Self::Warmer => "Warmer",
            Self::Cooler => "Cooler",
            Self::Vignette => "Darker edges",
            Self::BlurredEdges => "Blurred edges",
            Self::Vintage => "Vintage",
            Self::Lomo => "Lomo",
            Self::Infrared => "Infrared",
            Self::Grain => "Film grain",
            Self::Fade => "Fade",
            Self::Duotone => "Duotone",
            Self::Sketch => "Pencil sketch",
            Self::Pixelate => "Pixelate",
            Self::TiltShift => "Tilt-shift",
            Self::Halftone => "Halftone",
            Self::ColouredEdges => "Coloured edges",
        }
    }
}

/// The photo with `effect` laid over it at `strength`, 0 to 100; 0 changes nothing.
pub fn apply(image: &DynamicImage, effect: Effect, strength: u8) -> DynamicImage {
    let strength = f32::from(strength.min(100)) / 100.0;
    if strength == 0.0 {
        return image.clone();
    }
    let alpha = image.has_alpha();
    let original = image.to_rgba8();
    let mut done = whole(&original, effect);
    // Mixed into the effect's own copy, so two photos' worth of pixels are held, not three.
    for (pixel, before) in done.pixels_mut().zip(original.pixels()) {
        for channel in 0..3 {
            let (a, b) = (f32::from(before[channel]), f32::from(pixel[channel]));
            pixel[channel] = (a + (b - a) * strength).round().clamp(0.0, 255.0) as u8;
        }
    }
    drop(original);
    if alpha {
        DynamicImage::ImageRgba8(done)
    } else {
        DynamicImage::ImageRgb8(DynamicImage::ImageRgba8(done).to_rgb8())
    }
}

/// The effect at full strength.
fn whole(image: &RgbaImage, effect: Effect) -> RgbaImage {
    match effect {
        Effect::Warmer => recolour(image, |[r, g, b]| {
            [r * 1.12 + 10.0, g * 1.03 + 4.0, b * 0.85]
        }),
        Effect::Cooler => recolour(image, |[r, g, b]| [r * 0.88, g * 1.0, b * 1.12 + 10.0]),
        Effect::Vignette => shade(image, |d| 1.0 - 0.75 * ramp(d, 0.45, 1.0)),
        Effect::BlurredEdges => {
            let soft = blurred(image, 0.012);
            mask(image, &soft, |x, y| ramp(radius(x, y), 0.4, 0.95))
        }
        Effect::Vintage => {
            let toned = recolour(image, |[r, g, b]| {
                let grey = grey([r, g, b]);
                let warm = [grey * 1.07 + 18.0, grey * 0.98 + 10.0, grey * 0.8 + 4.0];
                [0, 1, 2]
                    .map(|i| 0.55 * warm[i] + 0.45 * [r, g, b][i])
                    .map(|c| 30.0 + c * 0.8)
            });
            shade(&toned, |d| 1.0 - 0.45 * ramp(d, 0.5, 1.0))
        }
        Effect::Lomo => {
            let punchy = recolour(image, |rgb| {
                let grey = grey(rgb);
                rgb.map(|c| {
                    let c = grey + (c - grey) * 1.4;
                    let x = c / 255.0;
                    255.0 * (x * x * (3.0 - 2.0 * x))
                })
            });
            shade(&punchy, |d| 1.0 - 0.8 * ramp(d, 0.35, 1.0))
        }
        Effect::Infrared => recolour(image, |[r, g, b]| {
            let ir = (-0.3 * r + 1.6 * g - 0.3 * b).clamp(0.0, 255.0);
            [ir, ir, ir * 0.95 + 8.0]
        }),
        Effect::Grain => {
            // Grains of a fixed share of the photo, so the reduced preview and the saved photo
            // look alike: one pixel up to 1600 pixels across, larger beyond.
            let cell = (image.width().max(image.height()) / 1600).max(1);
            let mut out = image.clone();
            for (x, y, pixel) in out.enumerate_pixels_mut() {
                let noise = (f32::from(noise(x / cell, y / cell)) - 127.5) * 0.12;
                for channel in 0..3 {
                    pixel[channel] = (f32::from(pixel[channel]) + noise)
                        .round()
                        .clamp(0.0, 255.0) as u8;
                }
            }
            out
        }
        Effect::Fade => recolour(image, |rgb| {
            let grey = grey(rgb);
            rgb.map(|c| 40.0 + (grey + (c - grey) * 0.7) * (200.0 / 255.0))
        }),
        Effect::Duotone => recolour(image, |[r, g, b]| {
            let t = grey([r, g, b]) / 255.0;
            let (dark, light) = ([20.0, 30.0, 80.0], [250.0, 220.0, 180.0]);
            [0, 1, 2].map(|i| dark[i] + (light[i] - dark[i]) * t)
        }),
        Effect::Sketch => sketch(image),
        Effect::Pixelate => pixelate(image),
        Effect::TiltShift => {
            let soft = blurred(image, 0.008);
            mask(image, &soft, |_, y| {
                let from_middle = (y - 0.5).abs() * 2.0;
                ramp(from_middle, 0.25, 0.75)
            })
        }
        Effect::Halftone => halftone(image),
        Effect::ColouredEdges => {
            let (width, height) = (image.width().max(1) as f32, image.height().max(1) as f32);
            let mut out = image.clone();
            for (x, y, pixel) in out.enumerate_pixels_mut() {
                let w = ramp(radius(x as f32 / width, y as f32 / height), 0.4, 1.05) * 0.85;
                for (channel, edge) in [20.0_f32, 40.0, 90.0].into_iter().enumerate() {
                    let value = f32::from(pixel[channel]);
                    pixel[channel] = (value + (edge - value) * w).round().clamp(0.0, 255.0) as u8;
                }
            }
            out
        }
    }
}

/// The brightness of a colour given as floats, by the weights every tool uses.
fn grey(rgb: [f32; 3]) -> f32 {
    // Back to f32 from values within 0..=255.
    colour::luma(rgb.map(f64::from)) as f32
}

/// Changes each pixel's red, green and blue, 0 to 255 as floats.
fn recolour(image: &RgbaImage, change: impl Fn([f32; 3]) -> [f32; 3]) -> RgbaImage {
    let mut out = image.clone();
    for pixel in out.pixels_mut() {
        let rgb = change([0, 1, 2].map(|i| f32::from(pixel[i])));
        for (channel, value) in rgb.into_iter().enumerate() {
            pixel[channel] = value.round().clamp(0.0, 255.0) as u8;
        }
    }
    out
}

/// Darkens each pixel by `factor` of its distance from the middle, 0 there and 1 at a corner.
fn shade(image: &RgbaImage, factor: impl Fn(f32) -> f32) -> RgbaImage {
    let (width, height) = (image.width().max(1) as f32, image.height().max(1) as f32);
    let mut out = image.clone();
    for (x, y, pixel) in out.enumerate_pixels_mut() {
        let d = radius(x as f32 / width, y as f32 / height);
        let f = factor(d);
        for channel in 0..3 {
            pixel[channel] = (f32::from(pixel[channel]) * f).round().clamp(0.0, 255.0) as u8;
        }
    }
    out
}

/// Distance from the middle for a position given as fractions of the width and height: 0 in the
/// middle, 1 in a corner.
fn radius(fx: f32, fy: f32) -> f32 {
    let (dx, dy) = (fx - 0.5, fy - 0.5);
    ((dx * dx + dy * dy) * 2.0).sqrt()
}

/// 0 below `from`, 1 above `to`, smooth between.
fn ramp(value: f32, from: f32, to: f32) -> f32 {
    let t = ((value - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The photo blurred by `share` of its longer side. A wide blur is made on a reduced copy and
/// enlarged again, which looks the same and costs a small part of the time on a large photo.
fn blurred(image: &RgbaImage, share: f32) -> RgbaImage {
    const WIDEST: f32 = 3.0;
    let (width, height) = image.dimensions();
    let sigma = (width.max(height) as f32 * share).max(1.0);
    if sigma <= WIDEST {
        return imageops::blur(image, sigma);
    }
    let factor = sigma / WIDEST;
    // Whole pixels of at least one: the reduced size is a positive fraction of the photo's.
    let side = |length: u32| ((length as f32 / factor).round() as u32).max(1);
    let small = imageops::resize(
        image,
        side(width),
        side(height),
        imageops::FilterType::Triangle,
    );
    let soft = imageops::blur(&small, WIDEST);
    imageops::resize(&soft, width, height, imageops::FilterType::Triangle)
}

/// `soft` where `weight` (of x and y as fractions of the width and height) is 1, the photo where
/// it is 0.
fn mask(image: &RgbaImage, soft: &RgbaImage, weight: impl Fn(f32, f32) -> f32) -> RgbaImage {
    let (width, height) = (image.width().max(1) as f32, image.height().max(1) as f32);
    let mut out = image.clone();
    for (x, y, pixel) in out.enumerate_pixels_mut() {
        let w = weight(x as f32 / width, y as f32 / height);
        let w = if w.is_finite() { w } else { 0.0 };
        let blur = soft.get_pixel(x, y);
        for channel in 0..3 {
            let (a, b) = (f32::from(pixel[channel]), f32::from(blur[channel]));
            pixel[channel] = (a + (b - a) * w).round().clamp(0.0, 255.0) as u8;
        }
    }
    out
}

/// A repeatable noise value for a pixel, the same on every render.
fn noise(x: u32, y: u32) -> u8 {
    let mut h = x.wrapping_mul(0x9E37_79B1) ^ y.wrapping_mul(0x85EB_CA77);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h.to_le_bytes()[0]
}

/// A pencil drawing: the grey photo divided by its blurred negative (a colour dodge).
fn sketch(image: &RgbaImage) -> RgbaImage {
    let grey = GrayImage::from_fn(image.width(), image.height(), |x, y| {
        let p = image.get_pixel(x, y);
        image::Luma([colour::luma8([p[0], p[1], p[2]])])
    });
    let negative = RgbaImage::from_fn(grey.width(), grey.height(), |x, y| {
        let v = 255 - grey.get_pixel(x, y)[0];
        Rgba([v, v, v, 255])
    });
    let soft = blurred(&negative, 0.01);
    drop(negative);
    let mut out = image.clone();
    for (x, y, pixel) in out.enumerate_pixels_mut() {
        let base = f32::from(grey.get_pixel(x, y)[0]);
        let blur = soft.get_pixel(x, y)[0];
        let value = if blur == 255 {
            255.0
        } else {
            (base * 255.0 / (255.0 - f32::from(blur))).min(255.0)
        };
        // Squared, so the strokes read darker than a plain dodge draws them.
        let value = (255.0 * (value / 255.0).powi(2)).round() as u8;
        *pixel = Rgba([value, value, value, pixel[3]]);
    }
    out
}

/// The side of the squares Pixelate and Halftone work in: about a fortieth of the shorter side.
fn block(image: &RgbaImage) -> u32 {
    (image.width().min(image.height()) / 40).max(2)
}

/// The average colour of each square of `block` pixels, row by row, and how many squares make
/// a row.
fn means(image: &RgbaImage, block: u32) -> (Vec<[u8; 3]>, u32) {
    let (width, height) = image.dimensions();
    let across = width.div_ceil(block);
    let mut out = Vec::new();
    for top in (0..height).step_by(block as usize) {
        for left in (0..width).step_by(block as usize) {
            let (right, bottom) = ((left + block).min(width), (top + block).min(height));
            let mut sum = [0_u64; 3];
            let mut count = 0_u64;
            for y in top..bottom {
                for x in left..right {
                    let p = image.get_pixel(x, y);
                    for c in 0..3 {
                        sum[c] += u64::from(p[c]);
                    }
                    count += 1;
                }
            }
            out.push(sum.map(|s| u8::try_from(s / count.max(1)).unwrap_or(u8::MAX)));
        }
    }
    (out, across)
}

/// Squares, each the average of its pixels.
fn pixelate(image: &RgbaImage) -> RgbaImage {
    let block = block(image);
    let (means, across) = means(image, block);
    let mut out = image.clone();
    for (x, y, pixel) in out.enumerate_pixels_mut() {
        let mean = means[((y / block) * across + x / block) as usize];
        pixel[0] = mean[0];
        pixel[1] = mean[1];
        pixel[2] = mean[2];
    }
    out
}

/// A dot in each square, of its average colour, on white: the darker the square, the larger
/// its dot, up to touching the square's corners.
fn halftone(image: &RgbaImage) -> RgbaImage {
    let block = block(image);
    let (means, across) = means(image, block);
    let half = block as f32 / 2.0;
    let mut out = image.clone();
    for (x, y, pixel) in out.enumerate_pixels_mut() {
        let mean = means[((y / block) * across + x / block) as usize];
        let darkness = 1.0 - f32::from(colour::luma8(mean)) / 255.0;
        // Area follows darkness; a full square's dot reaches the corners at √2 · half.
        let reach = half * std::f32::consts::SQRT_2 * darkness.sqrt();
        let (dx, dy) = (
            (x % block) as f32 + 0.5 - half,
            (y % block) as f32 + 0.5 - half,
        );
        let ink = if dx.hypot(dy) <= reach {
            mean
        } else {
            [255, 255, 255]
        };
        pixel[0] = ink[0];
        pixel[1] = ink[1];
        pixel[2] = ink[2];
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effects_take_photos_up_to_fifty_megapixels() {
        assert!(fits(10_000, 5_000), "exactly 50 MP");
        assert!(!fits(10_000, 5_001));
        assert!(fits(u32::MAX, 0));
    }

    fn photo() -> DynamicImage {
        DynamicImage::ImageRgb8(image::RgbImage::from_fn(64, 48, |x, y| {
            image::Rgb([(x * 4) as u8, (y * 5) as u8, 128])
        }))
    }

    #[test]
    fn every_effect_changes_the_photo_and_strength_zero_changes_nothing() {
        let photo = photo();
        for effect in ALL {
            assert_eq!(apply(&photo, effect, 0), photo, "{effect:?} at 0");
            let done = apply(&photo, effect, 100);
            assert_eq!(
                (done.width(), done.height()),
                (photo.width(), photo.height())
            );
            assert!(
                !done.has_alpha(),
                "{effect:?} keeps the photo without transparency"
            );
            assert_ne!(done, photo, "{effect:?} changes something");
        }
        for (index, effect) in ALL.iter().enumerate() {
            assert_eq!(
                Effect::from_index(i32::try_from(index).unwrap()),
                Some(*effect)
            );
        }
        assert_eq!(Effect::from_index(15), None);
        assert_eq!(Effect::from_index(-1), None);
    }

    #[test]
    fn effects_read_as_their_names_say() {
        let grey = DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
            40,
            40,
            image::Rgb([120, 120, 120]),
        ));
        let at = |image: &DynamicImage, x, y| image.to_rgb8().get_pixel(x, y).0;
        let warm = apply(&grey, Effect::Warmer, 100);
        assert!(at(&warm, 20, 20)[0] > at(&warm, 20, 20)[2]);
        let dark = apply(&grey, Effect::Vignette, 100);
        assert!(
            at(&dark, 0, 0)[0] < at(&dark, 20, 20)[0],
            "corners darker than the middle"
        );
        let half = apply(&grey, Effect::Vignette, 50);
        assert!(
            at(&half, 0, 0)[0] > at(&dark, 0, 0)[0],
            "half strength is lighter"
        );
        let faded = apply(
            &DynamicImage::ImageRgb8(image::RgbImage::new(2, 2)),
            Effect::Fade,
            100,
        );
        assert_eq!(at(&faded, 0, 0), [40; 3], "black is lifted");
        let soft = apply(&photo(), Effect::BlurredEdges, 100);
        assert_eq!(
            at(&soft, 32, 24),
            at(&photo(), 32, 24),
            "the middle stays sharp"
        );
        let checks = DynamicImage::ImageRgb8(image::RgbImage::from_fn(64, 48, |x, y| {
            let v = if (x / 2 + y / 2) % 2 == 0 { 0 } else { 255 };
            image::Rgb([v, v, v])
        }));
        let band = apply(&checks, Effect::TiltShift, 100);
        assert_eq!(
            at(&band, 10, 24),
            at(&checks, 10, 24),
            "the middle band stays sharp"
        );
        assert_ne!(at(&band, 10, 1), at(&checks, 10, 1), "the top is blurred");
        let wide = DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
            400,
            400,
            image::Rgb([120, 120, 120]),
        ));
        let dots = apply(&wide, Effect::Halftone, 100).to_rgb8();
        assert_eq!(
            dots.get_pixel(0, 0).0,
            [255; 3],
            "paper shows at a square's corner"
        );
        assert_eq!(dots.get_pixel(5, 5).0, [120; 3], "ink at its middle");
        let blue = apply(&grey, Effect::ColouredEdges, 100);
        assert!(
            at(&blue, 0, 0)[2] < 120 && at(&blue, 0, 0)[2] > at(&blue, 0, 0)[0],
            "corners turn blue"
        );
        let pixels = apply(&photo(), Effect::Pixelate, 100).to_rgb8();
        assert_eq!(
            pixels.get_pixel(0, 0),
            pixels.get_pixel(1, 1),
            "squares of one colour"
        );
        let mut with_alpha = RgbaImage::from_pixel(4, 4, Rgba([200, 100, 50, 77]));
        with_alpha.put_pixel(0, 0, Rgba([0, 0, 0, 0]));
        let kept = apply(&DynamicImage::ImageRgba8(with_alpha), Effect::Sketch, 100).to_rgba8();
        assert_eq!(kept.get_pixel(1, 1)[3], 77, "transparency stays");
    }
}
