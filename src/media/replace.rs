//! Image → Replace colour…: every pixel near one colour moves to another, fully near the colour
//! itself and less towards the edge of the tolerance, so the change has no hard border.
use super::colour;
use image::DynamicImage;

/// What to replace with what, and how.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Replace {
    pub from: [u8; 3],
    pub to: [u8; 3],
    /// How far a colour may be from `from` and still change, 0 (that colour alone) to 100.
    pub tolerance: u8,
    /// Keep each pixel's own shading: its hue and saturation move to the new colour's and its
    /// lightness moves by as much as the two colours differ. Otherwise the new colour is painted
    /// flat.
    pub keep_shading: bool,
}

/// How far a tolerance of 100 reaches in `difference`: about as far as a colour looks from its
/// neighbours on the colour wheel.
const WIDEST: f32 = 0.6;

/// Replaces the colour; transparency stays.
pub fn replace(image: &DynamicImage, settings: Replace) -> DynamicImage {
    let reach = reach(settings.tolerance);
    let from_lab = colour::lab(settings.from);
    let from_hsl = colour::hsl(settings.from);
    let to_hsl = colour::hsl(settings.to);
    let change = |rgb: [u8; 3]| -> [u8; 3] {
        let d = difference(rgb, from_lab);
        // At the colour itself fully; within the reach less and less; beyond it not at all.
        if d >= reach {
            return rgb;
        }
        let weight = weight(d, reach);
        let target = if settings.keep_shading {
            let (_, _, l) = colour::hsl(rgb);
            let light = (l + (to_hsl.2 - from_hsl.2)).clamp(0.0, 1.0);
            colour::from_hsl(to_hsl.0, to_hsl.1, light)
        } else {
            settings.to
        };
        [0, 1, 2].map(|i| {
            let (a, b) = (f32::from(rgb[i]), f32::from(target[i]));
            (a + (b - a) * weight).round().clamp(0.0, 255.0) as u8
        })
    };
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

/// How much of the change a colour `d` from the one replaced takes: all of it up to `CORE` of
/// the reach, so near shades change whole, then less and less to nothing at the reach, so the
/// change has no hard border.
fn weight(d: f32, reach: f32) -> f32 {
    let core = reach * CORE;
    if d <= core {
        1.0
    } else {
        (1.0 - (d - core) / (reach - core)).clamp(0.0, 1.0)
    }
}

/// The share of the reach that changes fully.
const CORE: f32 = 0.6;

/// The pixels the replacement changes, for the preview's highlight: those within the reach in
/// a strong pink, the rest as they are.
pub fn highlight(image: &DynamicImage, settings: Replace) -> DynamicImage {
    let reach = reach(settings.tolerance);
    let from_lab = colour::lab(settings.from);
    let mut pixels = image.to_rgba8();
    for pixel in pixels.pixels_mut() {
        let d = difference([pixel[0], pixel[1], pixel[2]], from_lab);
        if d < reach {
            pixel[0] = 255;
            pixel[1] = 0;
            pixel[2] = 160;
        }
    }
    if image.has_alpha() {
        DynamicImage::ImageRgba8(pixels)
    } else {
        DynamicImage::ImageRgb8(DynamicImage::ImageRgba8(pixels).to_rgb8())
    }
}

/// The least reach, at a tolerance of 0: that colour and shades too close to tell apart, which a
/// reduced preview or a saved file's rounding may have made of it.
const NEAREST: f32 = 0.03;

/// How far a tolerance from 0 to 100 reaches.
fn reach(tolerance: u8) -> f32 {
    NEAREST + f32::from(tolerance.min(100)) / 100.0 * (WIDEST - NEAREST)
}

/// How different a colour `a` looks from the colour to replace, `b` in CIELAB, 0 alike, as
/// people tell a colour apart: by its hue first; a colour with little colour of its own (a grey, a
/// white) has no hue to share, so it stays apart; the same hue with less colour, as in shadow or
/// mist, stays near; lightness counts little. A grey or near-grey `b` is matched by its whole
/// CIELAB distance instead, so it takes its own shades of grey and no others.
fn difference(a: [u8; 3], (lb, ab, bb): (f64, f64, f64)) -> f32 {
    let (la, aa, ba) = colour::lab(a);
    let (ca, cb) = (aa.hypot(ba), ab.hypot(bb));
    let distance = if cb < 10.0 {
        ((la - lb).powi(2) + (aa - ab).powi(2) + (ba - bb).powi(2)).sqrt() / 100.0
    } else {
        let turn = (ba.atan2(aa) - bb.atan2(ab)).abs().to_degrees() % 360.0;
        let turn = turn.min(360.0 - turn) / 180.0;
        // A colour with little colour of its own counts as far in hue.
        let coloured = (ca / 15.0).min(1.0);
        let hue = turn * coloured + (1.0 - coloured);
        let ratio = if ca > 0.0 { ca / cb } else { 0.0 };
        let chroma = (1.0 - ratio.min(1.0 / ratio.max(f64::MIN_POSITIVE))) * 0.5;
        let light = (la - lb).abs() / 100.0 * 0.3;
        (hue * hue + chroma * chroma + light * light).sqrt()
    };
    // Within 0..~2, well inside f32.
    distance as f32
}

/// A colour typed as `#RRGGBB`, `RRGGBB`, `#RGB` or three numbers 0 to 255 such as
/// `161, 178, 195` or `rgb(161 178 195)`; `None` for anything else.
pub fn parse(text: &str) -> Option<[u8; 3]> {
    let text = text.trim();
    let hex = text.strip_prefix('#').unwrap_or(text);
    if hex.chars().all(|c| c.is_ascii_hexdigit()) {
        let nibble = |c: char| c.to_digit(16).and_then(|d| u8::try_from(d).ok());
        let digits: Vec<u8> = hex.chars().filter_map(nibble).collect();
        return match digits.len() {
            6 => Some([0, 1, 2].map(|i| digits[2 * i] * 16 + digits[2 * i + 1])),
            3 => Some([0, 1, 2].map(|i| digits[i] * 17)),
            _ => None,
        };
    }
    let lower = text.to_ascii_lowercase();
    let inner = match lower.strip_prefix("rgb") {
        Some(rest) => {
            let rest = rest.trim();
            match rest.strip_prefix('(') {
                Some(inside) => inside.strip_suffix(')')?,
                None => rest,
            }
        }
        None => &lower,
    };
    let numbers: Vec<u8> = inner
        .split(|c: char| c == ',' || c.is_whitespace())
        .filter(|part| !part.is_empty())
        .map(|part| {
            // Digits only: no sign, so "+1" and "-1" are refused alike.
            if part.bytes().all(|b| b.is_ascii_digit()) {
                part.parse().ok()
            } else {
                None
            }
        })
        .collect::<Option<_>>()?;
    <[u8; 3]>::try_from(numbers).ok()
}

/// A colour as `#RRGGBB`.
pub fn hex([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(colours: &[[u8; 3]]) -> DynamicImage {
        let width = u32::try_from(colours.len()).unwrap();
        DynamicImage::ImageRgb8(image::RgbImage::from_fn(width, 1, |x, _| {
            image::Rgb(colours[x as usize])
        }))
    }

    fn pixels(image: &DynamicImage) -> Vec<[u8; 3]> {
        image.to_rgb8().pixels().map(|p| p.0).collect()
    }

    #[test]
    fn the_colour_and_its_near_shades_change_and_others_stay() {
        let red = [200, 30, 30];
        let photo = row(&[red, [190, 40, 35], [200, 70, 30], [20, 120, 200]]);
        let flat = Replace {
            from: red,
            to: [30, 160, 60],
            tolerance: 10,
            keep_shading: false,
        };
        let done = pixels(&replace(&photo, flat));
        assert_eq!(
            done[0],
            [30, 160, 60],
            "the colour itself becomes the new one"
        );
        assert_eq!(
            done[1],
            [30, 160, 60],
            "a near shade changes as the colour does"
        );
        assert_ne!(done[2], [200, 70, 30], "a shade at the edge moves");
        assert_ne!(done[2], [30, 160, 60], "but not all the way");
        assert_eq!(done[3], [20, 120, 200], "a far colour stays");
        let exact = Replace {
            tolerance: 0,
            ..flat
        };
        let done = pixels(&replace(&photo, exact));
        assert_eq!(
            done[1],
            [190, 40, 35],
            "a tolerance of 0 changes that colour alone"
        );
    }

    #[test]
    fn a_pink_takes_pink_letters_and_leaves_skin_and_wood() {
        let (pink, letters, skin, wood) = (
            [0xB0, 0x3F, 0x79],
            [160, 48, 112],
            [222, 172, 146],
            [196, 158, 110],
        );
        let photo = row(&[letters, skin, wood]);
        let settings = Replace {
            from: pink,
            to: [0x4F, 0x58, 0x7F],
            tolerance: 45,
            keep_shading: false,
        };
        let out = pixels(&replace(&photo, settings));
        assert_ne!(out[0], letters, "the letters change");
        assert_eq!(out[1], skin, "skin stays");
        assert_eq!(out[2], wood, "wood stays");
    }

    #[test]
    fn keeping_the_shading_keeps_light_and_dark_apart() {
        let photo = row(&[[200, 30, 30], [120, 18, 18]]);
        let shaded = Replace {
            from: [200, 30, 30],
            to: [30, 60, 200],
            tolerance: 40,
            keep_shading: true,
        };
        let done = pixels(&replace(&photo, shaded));
        let light = |c: [u8; 3]| u32::from(c[0]) + u32::from(c[1]) + u32::from(c[2]);
        assert!(
            done[0][2] > done[0][0] && done[1][2] > done[1][0],
            "both turn blue: {done:?}"
        );
        assert!(
            light(done[0]) > light(done[1]),
            "the darker red stays darker: {done:?}"
        );
    }

    #[test]
    fn the_highlight_marks_what_would_change() {
        let photo = row(&[[200, 30, 30], [20, 120, 200]]);
        let marked = pixels(&highlight(
            &photo,
            Replace {
                from: [200, 30, 30],
                to: [0; 3],
                tolerance: 10,
                keep_shading: false,
            },
        ));
        assert_eq!(marked[0], [255, 0, 160]);
        assert_eq!(marked[1], [20, 120, 200]);
    }

    #[test]
    fn colours_read_as_the_eyedropper_writes_them() {
        assert_eq!(parse("#A1B2C3"), Some([161, 178, 195]));
        assert_eq!(parse("a1b2c3"), Some([161, 178, 195]));
        assert_eq!(parse("#fff"), Some([255, 255, 255]));
        assert_eq!(parse("161, 178, 195"), Some([161, 178, 195]));
        assert_eq!(parse("rgb(161 178 195)"), Some([161, 178, 195]));
        assert_eq!(parse("RGB 161 178 195"), Some([161, 178, 195]));
        assert_eq!(parse("RGB(1,2,3)"), Some([1, 2, 3]));
        assert_eq!(parse("rgb 1 2 3"), Some([1, 2, 3]));
        assert_eq!(parse("1,2,3"), Some([1, 2, 3]));
        for bad in [
            "",
            "#",
            "#ffff",
            "#12345",
            "300, 1, 1",
            "1, 2",
            "red",
            "#GGGGGG",
            "+1,2,3",
            "rgbrgb 1 2 3",
        ] {
            assert_eq!(parse(bad), None, "{bad:?}");
        }
        assert_eq!(hex([161, 178, 195]), "#A1B2C3");
    }
}
