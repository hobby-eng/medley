//! Colour arithmetic every tool shares, so that one photo has one grey and one hue wherever
//! Medley measures it: brightness by the Rec. 601 weights, and hue, saturation and lightness.

/// The brightness of a colour, 0 to 255, by the Rec. 601 weights the filters, the histogram,
/// the effects and the colour sliders all use.
pub fn luma([r, g, b]: [f64; 3]) -> f64 {
    0.299 * r + 0.587 * g + 0.114 * b
}

/// The brightness of an 8-bit colour, rounded.
pub fn luma8(rgb: [u8; 3]) -> u8 {
    // Within 0..=255: the weights add up to 1.
    luma(rgb.map(f64::from)).round().clamp(0.0, 255.0) as u8
}

/// Hue 0 to 360 (0 for a grey), saturation and lightness 0 to 1.
pub fn hsl([r, g, b]: [u8; 3]) -> (f64, f64, f64) {
    let (r, g, b) = (
        f64::from(r) / 255.0,
        f64::from(g) / 255.0,
        f64::from(b) / 255.0,
    );
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let light = (max + min) / 2.0;
    let delta = max - min;
    if delta == 0.0 {
        return (0.0, 0.0, light);
    }
    let saturation = delta / (1.0 - (2.0 * light - 1.0).abs());
    let hue = if max == r {
        60.0 * ((g - b) / delta).rem_euclid(6.0)
    } else if max == g {
        60.0 * ((b - r) / delta + 2.0)
    } else {
        60.0 * ((r - g) / delta + 4.0)
    };
    (hue, saturation, light)
}

/// A colour in CIELAB under daylight (D65): lightness 0 to 100 and the two colour axes, so
/// distances follow how far apart colours look.
pub fn lab([r, g, b]: [u8; 3]) -> (f64, f64, f64) {
    let linear = |c: u8| {
        let c = f64::from(c) / 255.0;
        if c <= 0.040_45 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    let (r, g, b) = (linear(r), linear(g), linear(b));
    let x = (0.4124 * r + 0.3576 * g + 0.1805 * b) / 0.950_47;
    let y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    let z = (0.0193 * r + 0.1192 * g + 0.9505 * b) / 1.088_83;
    let f = |t: f64| {
        if t > 0.008_856 {
            t.cbrt()
        } else {
            7.787 * t + 16.0 / 116.0
        }
    };
    let (fx, fy, fz) = (f(x), f(y), f(z));
    (116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz))
}

/// The 8-bit colour of a hue, saturation and lightness.
pub fn from_hsl(hue: f64, saturation: f64, light: f64) -> [u8; 3] {
    let chroma = (1.0 - (2.0 * light - 1.0).abs()) * saturation;
    let part = hue.rem_euclid(360.0) / 60.0;
    let x = chroma * (1.0 - (part.rem_euclid(2.0) - 1.0).abs());
    // The sixth of the colour circle the hue falls in, 0 to 5.
    let (r, g, b) = match part as u32 {
        0 => (chroma, x, 0.0),
        1 => (x, chroma, 0.0),
        2 => (0.0, chroma, x),
        3 => (0.0, x, chroma),
        4 => (x, 0.0, chroma),
        _ => (chroma, 0.0, x),
    };
    let m = light - chroma / 2.0;
    [r, g, b].map(|c| ((c + m) * 255.0).round().clamp(0.0, 255.0) as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hsl_reads_and_writes_back_and_luma_weighs_green_most() {
        assert_eq!(hsl([255, 0, 0]), (0.0, 1.0, 0.5));
        assert_eq!(hsl([128, 128, 128]).1, 0.0);
        for colour in [
            [0, 0, 0],
            [255, 255, 255],
            [161, 178, 195],
            [12, 200, 90],
            [250, 10, 200],
        ] {
            let (h, s, l) = hsl(colour);
            let back = from_hsl(h, s, l);
            for i in 0..3 {
                assert!(
                    (i32::from(back[i]) - i32::from(colour[i])).abs() <= 1,
                    "{colour:?} → {back:?}"
                );
            }
        }
        assert_eq!(luma8([255, 255, 255]), 255);
        assert!(luma8([0, 255, 0]) > luma8([255, 0, 0]) && luma8([255, 0, 0]) > luma8([0, 0, 255]));
    }
}
