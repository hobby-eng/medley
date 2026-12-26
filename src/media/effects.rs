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
    /// Flat strokes of paint that keep the edges, by a Kuwahara filter; Size sets the brush.
    OilPaint,
    /// Soft washes of lighter colour with darker rims where they meet, on paper.
    Watercolour,
    /// Coloured pencil strokes on white; Size sets the stroke.
    ColourPencil,
    /// Drops of water on the glass, each a small lens showing the photo behind it upside down,
    /// with a highlight; Size sets the drops and Amount how many.
    Raindrops,
}

/// The most pixels an effect works on: it holds three full copies of the photo, which at this
/// size come to about half a gigabyte, besides tables of a few tens of megabytes at most.
pub const MAX_PIXELS: u64 = 50_000_000;

/// Whether an effect works on a photo of this size.
pub fn fits(width: u32, height: u32) -> bool {
    u64::from(width) * u64::from(height) <= MAX_PIXELS
}

/// Every effect, in the tool's order.
pub const ALL: [Effect; 19] = [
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
    Effect::OilPaint,
    Effect::Watercolour,
    Effect::ColourPencil,
    Effect::Raindrops,
];

/// The size an effect works at when none is chosen, 1 to 100.
pub const SIZE: u8 = 50;

impl Effect {
    /// The effect at the tool's index.
    pub fn from_index(index: i32) -> Option<Self> {
        ALL.get(usize::try_from(index).ok()?).copied()
    }

    /// The name the tool shows.
    pub const fn name(self) -> &'static str {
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
            Self::OilPaint => "Oil paint",
            Self::Watercolour => "Watercolour",
            Self::ColourPencil => "Colour pencil",
            Self::Raindrops => "Raindrops",
        }
    }

    /// Whether the effect has a Size: the brush, the stroke or the drops.
    pub fn sized(self) -> bool {
        matches!(
            self,
            Self::OilPaint | Self::Watercolour | Self::ColourPencil | Self::Raindrops
        )
    }

    /// Whether the strength is an amount (how many drops) rather than a mix with the photo.
    pub fn counted(self) -> bool {
        self == Self::Raindrops
    }
}

/// The photo with `effect` laid over it, as `apply` lays it, where the photo is small enough for
/// effects (`fits`); else why not.
pub fn checked(
    image: &DynamicImage,
    effect: Effect,
    strength: u8,
    size: u8,
) -> Result<DynamicImage, String> {
    if !fits(image.width(), image.height()) {
        return Err(format!(
            "Effects work on photos of up to {} megapixels; resize the photo first.",
            MAX_PIXELS / 1_000_000
        ));
    }
    Ok(apply(image, effect, strength, size))
}

/// The photo with `effect` laid over it at `strength`, 0 to 100, and `size`, 1 to 100, for the
/// effects that have one; 0 changes nothing. An effect that counts (Raindrops) takes the strength
/// as its amount and is laid on whole.
pub fn apply(image: &DynamicImage, effect: Effect, strength: u8, size: u8) -> DynamicImage {
    let amount = strength.min(100);
    let strength = f32::from(amount) / 100.0;
    if strength == 0.0 {
        return image.clone();
    }
    let size = f32::from(size.clamp(1, 100)) / 100.0;
    let alpha = image.has_alpha();
    let original = image.to_rgba8();
    if effect.counted() {
        let done = raindrops(&original, size, strength);
        return if alpha {
            DynamicImage::ImageRgba8(done)
        } else {
            DynamicImage::ImageRgb8(DynamicImage::ImageRgba8(done).to_rgb8())
        };
    }
    let mut done = whole(&original, effect, size);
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

/// The effect at full strength; `size` from 0.01 to 1.
fn whole(image: &RgbaImage, effect: Effect, size: f32) -> RgbaImage {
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
        Effect::OilPaint => {
            let shorter = image.width().min(image.height()) as f32;
            kuwahara(image, brush(shorter * (0.002 + 0.010 * size)))
        }
        Effect::Watercolour => watercolour(image, size),
        Effect::ColourPencil => colour_pencil(image, size),
        // Drawn whole by `apply`; here for a full amount.
        Effect::Raindrops => raindrops(image, size, 1.0),
    }
}

/// A brush radius in pixels, in proportion to the photo: at least 1, at most `MAX_BRUSH`, which
/// a photo of up to 50 megapixels never reaches.
fn brush(pixels: f32) -> u32 {
    (pixels.round() as u32).clamp(1, MAX_BRUSH)
}

const MAX_BRUSH: u32 = 300;

/// The Kuwahara filter: each pixel takes the mean colour of whichever of the four squares of
/// side `r + 1` meeting at it has the least varied brightness, so flat areas smooth into
/// strokes while edges stay sharp. Summed tables make each pixel cost the same whatever the
/// brush; they are built for tiles of the photo with a border of `r`, one table reused, so the
/// memory stays small however wide the photo.
fn kuwahara(image: &RgbaImage, r: u32) -> RgbaImage {
    // A tile grows with the brush, so its border stays a small share of the work.
    let tile = (4 * r).max(256);
    let (width, height) = image.dimensions();
    let mut out = image.clone();
    let mut table: Vec<[f64; 5]> = Vec::new();
    for top in (0..height).step_by(tile as usize) {
        let bottom = (top + tile).min(height);
        let (from, to) = (top.saturating_sub(r), (bottom + r).min(height));
        for left in (0..width).step_by(tile as usize) {
            let right = (left + tile).min(width);
            let (start, end) = (left.saturating_sub(r), (right + r).min(width));
            let (rows, columns) = ((to - from) as usize, (end - start) as usize);
            let stride = columns + 1;
            // Sums of red, green, blue, brightness and brightness squared over the tile and its
            // border; whole numbers far below 2^53, so exact in f64.
            table.clear();
            table.resize(stride * (rows + 1), [0.0; 5]);
            for y in 0..rows {
                let mut line = [0.0_f64; 5];
                for x in 0..columns {
                    let p = image.get_pixel(start + x as u32, from + y as u32);
                    let l = f64::from(colour::luma8([p[0], p[1], p[2]]));
                    let values = [f64::from(p[0]), f64::from(p[1]), f64::from(p[2]), l, l * l];
                    for k in 0..5 {
                        line[k] += values[k];
                        table[(y + 1) * stride + x + 1][k] = table[y * stride + x + 1][k] + line[k];
                    }
                }
            }
            // The sums over columns x0..x1 and rows y0..y1 of the photo, ends excluded.
            let sum = |x0: u32, y0: u32, x1: u32, y1: u32| -> [f64; 5] {
                let (y0, y1) = ((y0 - from) as usize, (y1 - from) as usize);
                let (x0, x1) = ((x0 - start) as usize, (x1 - start) as usize);
                let mut s = [0.0; 5];
                for (k, v) in s.iter_mut().enumerate() {
                    *v = table[y1 * stride + x1][k]
                        - table[y0 * stride + x1][k]
                        - table[y1 * stride + x0][k]
                        + table[y0 * stride + x0][k];
                }
                s
            };
            for y in top..bottom {
                let (up, down) = (y.saturating_sub(r), (y + r + 1).min(height));
                for x in left..right {
                    let (west, east) = (x.saturating_sub(r), (x + r + 1).min(width));
                    let mut best = (f64::MAX, [0.0; 3]);
                    for (x0, x1, y0, y1) in [
                        (west, x + 1, up, y + 1),
                        (x, east, up, y + 1),
                        (west, x + 1, y, down),
                        (x, east, y, down),
                    ] {
                        let n = f64::from((x1 - x0) * (y1 - y0));
                        let s = sum(x0, y0, x1, y1);
                        let mean = s[3] / n;
                        let variance = s[4] / n - mean * mean;
                        if variance < best.0 {
                            best = (variance, [s[0] / n, s[1] / n, s[2] / n]);
                        }
                    }
                    let pixel = out.get_pixel_mut(x, y);
                    for c in 0..3 {
                        pixel[c] = best.1[c].round().clamp(0.0, 255.0) as u8;
                    }
                }
            }
        }
    }
    out
}

/// The scale of texture, hatching and grain: in proportion to the longer side, a unit at 1600
/// pixels and never below half of one, so the reduced preview (1600 or, upright, 1200 pixels
/// long) and the saved photo look alike.
fn unit(image: &RgbaImage) -> f32 {
    (image.width().max(image.height()) as f32 / 1600.0).max(0.5)
}

/// A repeatable value from 0 to 1 for a pixel at `unit` scale.
fn speck(x: u32, y: u32, unit: f32) -> f32 {
    f32::from(noise((x as f32 / unit) as u32, (y as f32 / unit) as u32)) / 255.0
}

/// Watercolour: flat washes from a small Kuwahara pass, lightened as thin paint is and its
/// shades gathered, softened, with darker rims where the washes meet and the grain of the paper.
/// The rims are measured across the softening's own width, so they come out the same on the
/// reduced preview and on the photo.
fn watercolour(image: &RgbaImage, size: f32) -> RgbaImage {
    let (width, height) = image.dimensions();
    let shorter = width.min(height) as f32;
    let washes = kuwahara(image, brush(shorter * (0.003 + 0.008 * size)));
    let sigma = (width.max(height) as f32 * 0.0006).max(1.0);
    let soft = blurred(&washes, 0.0006);
    drop(washes);
    let reach = sigma.round().max(1.0) as u32;
    let light = |p: &Rgba<u8>| f32::from(colour::luma8([p[0], p[1], p[2]]));
    let unit = unit(image);
    let mut out = soft.clone();
    for (x, y, pixel) in out.enumerate_pixels_mut() {
        // Where the brightness changes, a pigment rim: the stronger the change, the darker.
        let (l, r) = (
            soft.get_pixel(x.saturating_sub(reach), y),
            soft.get_pixel((x + reach).min(width - 1), y),
        );
        let (u, d) = (
            soft.get_pixel(x, y.saturating_sub(reach)),
            soft.get_pixel(x, (y + reach).min(height - 1)),
        );
        let edge = ((light(r) - light(l)).abs() + (light(d) - light(u)).abs()) / 255.0 / 2.0;
        let rim = 1.0 - (edge * 4.0).min(0.45);
        let paper = 1.0 + (speck(x, y, unit) - 0.5) * 0.07;
        for channel in 0..3 {
            let value = f32::from(pixel[channel]);
            // Thin paint: lighter, and its shades gathered into fewer washes.
            let washed = 255.0 - (255.0 - value) * 0.85;
            let washed = (washed / 24.0).round() * 24.0 * 0.6 + washed * 0.4;
            pixel[channel] = (washed * rim * paper).round().clamp(0.0, 255.0) as u8;
        }
    }
    out
}

/// Coloured pencil: the photo's colours, lighter, drawn in the strokes of the pencil sketch,
/// with fine diagonal hatching where the paper shows through.
fn colour_pencil(image: &RgbaImage, size: f32) -> RgbaImage {
    let strokes = sketch_at(image, 0.004 + 0.012 * size);
    let unit = unit(image);
    let mut out = image.clone();
    for (x, y, pixel) in out.enumerate_pixels_mut() {
        let line = f32::from(strokes.get_pixel(x, y)[0]) / 255.0;
        // Hatching along one diagonal: lines a few pixels apart, a little uneven.
        let along = ((x + y) as f32 / unit) % 5.0;
        let hatch = if along < 1.0 { 0.82 } else { 1.0 };
        let grain = 1.0 + (speck(x, y, unit) - 0.5) * 0.08;
        for channel in 0..3 {
            // Pale colour laid on white paper; the strokes carry the dark.
            let tint = 255.0 - (255.0 - f32::from(pixel[channel])) * 0.5;
            pixel[channel] = (tint * line * hatch * grain).round().clamp(0.0, 255.0) as u8;
        }
    }
    out
}

/// Raindrops on the glass: round drops of a radius set by `size`, as many as `amount` (0 to 1)
/// asks, placed the same on every render. Each drop magnifies and turns over what lies behind
/// it, is darker at its lower rim and has a highlight at its upper left.
fn raindrops(image: &RgbaImage, size: f32, amount: f32) -> RgbaImage {
    let (width, height) = image.dimensions();
    let shorter = width.min(height) as f32;
    let radius = (shorter * (0.008 + 0.045 * size)).max(2.0);
    // Drops covering up to about a third of the photo at full amount.
    let area = width as f32 * height as f32;
    let count = ((area * 0.35 * amount) / (std::f32::consts::PI * radius * radius)).round();
    let count = (count as u32).clamp(1, 4000);
    let mut out = image.clone();
    for i in 0..count {
        let pick = |salt: u32| pick(i, salt);
        let cx = pick(0x1234) * width as f32;
        let cy = pick(0xBEEF) * height as f32;
        // Drops vary from half to the full radius, and are a little taller than wide.
        let rx = radius * (0.5 + 0.5 * pick(0x0F0F));
        let ry = rx * 1.15;
        let (x0, x1) = (
            (cx - rx).max(0.0) as u32,
            ((cx + rx).ceil() as u32).min(width),
        );
        let (y0, y1) = (
            (cy - ry).max(0.0) as u32,
            ((cy + ry).ceil() as u32).min(height),
        );
        for y in y0..y1 {
            for x in x0..x1 {
                let (dx, dy) = ((x as f32 + 0.5 - cx) / rx, (y as f32 + 0.5 - cy) / ry);
                let d = dx * dx + dy * dy;
                if d > 1.0 {
                    continue;
                }
                // A lens: the scene behind turned over and drawn from a wider circle.
                let reach = 1.5;
                let sx = (cx - dx * rx * reach).clamp(0.0, width as f32 - 1.0) as u32;
                let sy = (cy - dy * ry * reach).clamp(0.0, height as f32 - 1.0) as u32;
                // Water lifts the dark of what it shows a little.
                let mut seen = *image.get_pixel(sx, sy);
                for channel in 0..3 {
                    seen[channel] = (f32::from(seen[channel]) * 0.85 + 30.0).min(255.0) as u8;
                }
                let rim = 1.0 - 0.45 * ramp(d, 0.55, 1.0) * (0.5 + 0.5 * dy.max(0.0));
                let shine = (1.0 - ((dx + 0.35).powi(2) + (dy + 0.4).powi(2)) / 0.04).max(0.0);
                let pixel = out.get_pixel_mut(x, y);
                for channel in 0..3 {
                    let value = f32::from(seen[channel]) * rim;
                    pixel[channel] = (value + (255.0 - value) * shine * 0.85)
                        .round()
                        .clamp(0.0, 255.0) as u8;
                }
            }
        }
    }
    out
}

/// A repeatable value from 0 to 1 for drop `i` and `salt`, from two noise bytes, so the drops
/// fall anywhere, not on a grid of 256 places.
fn pick(i: u32, salt: u32) -> f32 {
    let high = u32::from(noise(i.wrapping_mul(7919) ^ salt, i ^ salt.rotate_left(7)));
    let low = u32::from(noise(
        i ^ salt.rotate_left(13),
        i.wrapping_mul(104_729) ^ salt,
    ));
    ((high << 8) | low) as f32 / 65_535.0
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
    sketch_at(image, 0.01)
}

/// `sketch` with strokes blurred by `share` of the longer side.
fn sketch_at(image: &RgbaImage, share: f32) -> RgbaImage {
    let grey = GrayImage::from_fn(image.width(), image.height(), |x, y| {
        let p = image.get_pixel(x, y);
        image::Luma([colour::luma8([p[0], p[1], p[2]])])
    });
    let negative = RgbaImage::from_fn(grey.width(), grey.height(), |x, y| {
        let v = 255 - grey.get_pixel(x, y)[0];
        Rgba([v, v, v, 255])
    });
    let soft = blurred(&negative, share);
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
/// a row. A pixel counts as much as it covers, so a clear one's colour does not show.
pub(super) fn means(image: &RgbaImage, block: u32) -> (Vec<[u8; 3]>, u32) {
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
                    let there = u64::from(p[3]);
                    for c in 0..3 {
                        sum[c] += u64::from(p[c]) * there;
                    }
                    count += there;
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
            assert_eq!(apply(&photo, effect, 0, SIZE), photo, "{effect:?} at 0");
            let done = apply(&photo, effect, 100, SIZE);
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
        assert_eq!(Effect::from_index(19), None);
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
        let warm = apply(&grey, Effect::Warmer, 100, SIZE);
        assert!(at(&warm, 20, 20)[0] > at(&warm, 20, 20)[2]);
        let dark = apply(&grey, Effect::Vignette, 100, SIZE);
        assert!(
            at(&dark, 0, 0)[0] < at(&dark, 20, 20)[0],
            "corners darker than the middle"
        );
        let half = apply(&grey, Effect::Vignette, 50, SIZE);
        assert!(
            at(&half, 0, 0)[0] > at(&dark, 0, 0)[0],
            "half strength is lighter"
        );
        let faded = apply(
            &DynamicImage::ImageRgb8(image::RgbImage::new(2, 2)),
            Effect::Fade,
            100,
            SIZE,
        );
        assert_eq!(at(&faded, 0, 0), [40; 3], "black is lifted");
        let soft = apply(&photo(), Effect::BlurredEdges, 100, SIZE);
        assert_eq!(
            at(&soft, 32, 24),
            at(&photo(), 32, 24),
            "the middle stays sharp"
        );
        let checks = DynamicImage::ImageRgb8(image::RgbImage::from_fn(64, 48, |x, y| {
            let v = if (x / 2 + y / 2) % 2 == 0 { 0 } else { 255 };
            image::Rgb([v, v, v])
        }));
        let band = apply(&checks, Effect::TiltShift, 100, SIZE);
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
        let dots = apply(&wide, Effect::Halftone, 100, SIZE).to_rgb8();
        assert_eq!(
            dots.get_pixel(0, 0).0,
            [255; 3],
            "paper shows at a square's corner"
        );
        assert_eq!(dots.get_pixel(5, 5).0, [120; 3], "ink at its middle");
        let blue = apply(&grey, Effect::ColouredEdges, 100, SIZE);
        assert!(
            at(&blue, 0, 0)[2] < 120 && at(&blue, 0, 0)[2] > at(&blue, 0, 0)[0],
            "corners turn blue"
        );
        let pixels = apply(&photo(), Effect::Pixelate, 100, SIZE).to_rgb8();
        assert_eq!(
            pixels.get_pixel(0, 0),
            pixels.get_pixel(1, 1),
            "squares of one colour"
        );
        let mut with_alpha = RgbaImage::from_pixel(4, 4, Rgba([200, 100, 50, 77]));
        with_alpha.put_pixel(0, 0, Rgba([0, 0, 0, 0]));
        let kept = apply(
            &DynamicImage::ImageRgba8(with_alpha),
            Effect::Sketch,
            100,
            SIZE,
        )
        .to_rgba8();
        assert_eq!(kept.get_pixel(1, 1)[3], 77, "transparency stays");
    }
}

#[cfg(test)]
mod painted {
    use super::*;

    /// Kuwahara by its definition, one pixel at a time, to check the tiled tables against.
    fn plain_kuwahara(image: &RgbaImage, r: u32) -> RgbaImage {
        let (width, height) = image.dimensions();
        RgbaImage::from_fn(width, height, |x, y| {
            let (west, east) = (x.saturating_sub(r), (x + r + 1).min(width));
            let (up, down) = (y.saturating_sub(r), (y + r + 1).min(height));
            let mut best = (f64::MAX, [0.0; 3]);
            for (x0, x1, y0, y1) in [
                (west, x + 1, up, y + 1),
                (x, east, up, y + 1),
                (west, x + 1, y, down),
                (x, east, y, down),
            ] {
                let mut s = [0.0_f64; 5];
                for yy in y0..y1 {
                    for xx in x0..x1 {
                        let p = image.get_pixel(xx, yy);
                        let l = f64::from(colour::luma8([p[0], p[1], p[2]]));
                        for (k, v) in [f64::from(p[0]), f64::from(p[1]), f64::from(p[2]), l, l * l]
                            .into_iter()
                            .enumerate()
                        {
                            s[k] += v;
                        }
                    }
                }
                let n = f64::from((x1 - x0) * (y1 - y0));
                let variance = s[4] / n - (s[3] / n).powi(2);
                if variance < best.0 {
                    best = (variance, [s[0] / n, s[1] / n, s[2] / n]);
                }
            }
            let p = image.get_pixel(x, y);
            let [r, g, b] = best.1.map(|v| v.round() as u8);
            Rgba([r, g, b, p[3]])
        })
    }

    #[test]
    fn the_tiles_match_the_filter_across_their_seams() {
        let image = RgbaImage::from_fn(300, 270, |x, y| {
            Rgba([noise(x, y), noise(y, x), (x * 7 + y * 3) as u8, 255])
        });
        assert_eq!(kuwahara(&image, 3), plain_kuwahara(&image, 3));
    }

    #[test]
    fn drops_fall_off_any_grid() {
        let places: std::collections::HashSet<u32> = (0..4000)
            .map(|i| (pick(i, 0x1234) * 65_535.0) as u32)
            .collect();
        // Far more than the 256 places one noise byte gives.
        assert!(places.len() > 3000, "{}", places.len());
    }
}

#[cfg(test)]
mod by_hand {
    use super::*;

    /// Writes the painted effects of `MEDLEY_PHOTO` into the folder `MEDLEY_OUT`, with times.
    #[test]
    #[ignore = "needs MEDLEY_PHOTO and MEDLEY_OUT; start it by hand"]
    fn the_painted_effects_on_a_real_photo() -> Result<(), String> {
        let photo = std::env::var("MEDLEY_PHOTO").map_err(|e| e.to_string())?;
        let out = std::path::PathBuf::from(std::env::var("MEDLEY_OUT").map_err(|e| e.to_string())?);
        let image = image::open(photo).map_err(|e| e.to_string())?;
        for (effect, strength, size) in [
            (Effect::OilPaint, 100, 50),
            (Effect::OilPaint, 100, 100),
            (Effect::Watercolour, 100, 50),
            (Effect::ColourPencil, 100, 50),
            (Effect::Raindrops, 40, 30),
            (Effect::Raindrops, 100, 80),
        ] {
            let start = std::time::Instant::now();
            let done = apply(&image, effect, strength, size);
            println!("{} {strength} {size}: {:?}", effect.name(), start.elapsed());
            done.save(out.join(format!("{}-{strength}-{size}.jpg", effect.name())))
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}
