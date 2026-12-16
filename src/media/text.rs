//! Image → Add text… and Add watermark…: one line of text laid on the photo in a corner, an edge
//! or the middle, its size a share of the photo's shorter side so that the full photo and its
//! preview look alike. The font is the system's, handed in as its file's bytes.
use ab_glyph::{Font, FontRef, PxScale, ScaleFont};
use image::{DynamicImage, GenericImage, GenericImageView, Rgba};
use std::sync::Arc;

/// The longest text, in characters.
pub const LONGEST: usize = 200;

/// One line of text and how it shows.
#[derive(Clone, PartialEq, Eq)]
pub struct TextMark {
    pub text: String,
    /// The letters' height in thousandths of the photo's shorter side, 10 to 300.
    pub size: u16,
    pub colour: [u8; 3],
    /// 1 to 100 percent.
    pub opacity: u8,
    /// 0 top left, 1 top, 2 top right, 3 left, 4 middle, 5 right, 6 bottom left, 7 bottom,
    /// 8 bottom right.
    pub place: u8,
    /// A soft dark copy under the text, so it reads on light and dark parts alike.
    pub shadow: bool,
    /// The font file's bytes.
    pub font: Arc<Vec<u8>>,
}

impl std::fmt::Debug for TextMark {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TextMark")
            .field("text", &self.text)
            .field("size", &self.size)
            .field("colour", &self.colour)
            .field("opacity", &self.opacity)
            .field("place", &self.place)
            .field("shadow", &self.shadow)
            .field("font", &self.font.len())
            .finish()
    }
}

impl TextMark {
    /// The mark with its numbers in range, or why it cannot be drawn: no text, a line break, a
    /// text too long, or a font that does not read.
    pub fn checked(mut self) -> Result<Self, String> {
        self.text = self.text.trim().to_owned();
        if self.text.is_empty() {
            return Err("Type the text to add.".into());
        }
        if self.text.chars().any(char::is_control) {
            return Err("The text is one line, without control characters.".into());
        }
        if self.text.chars().count() > LONGEST {
            return Err(format!("The text is longer than {LONGEST} characters."));
        }
        FontRef::try_from_slice(&self.font).map_err(|_| "The font could not be read.")?;
        self.size = self.size.clamp(10, 300);
        self.opacity = self.opacity.clamp(1, 100);
        self.place = self.place.min(8);
        Ok(self)
    }
}

/// The photo with the text drawn on it. Only the pixels under the text change; on a photo of
/// more than eight bits a channel those are written at eight bits.
pub fn draw(image: &DynamicImage, mark: &TextMark) -> DynamicImage {
    let Ok(font) = FontRef::try_from_slice(&mark.font) else {
        return image.clone();
    };
    let (width, height) = (image.width(), image.height());
    let shorter = f32::from(u16::try_from(width.min(height).min(60_000)).unwrap_or(60_000));
    let margin = (shorter * 0.03).round();
    let mut px = (shorter * f32::from(mark.size) / 1000.0).max(4.0);
    // Narrowed until the line fits between the margins.
    let mut line = layout(&font, &mark.text, px);
    let room = (width as f32 - 2.0 * margin).max(1.0);
    if line.0 > room {
        px *= room / line.0;
        line = layout(&font, &mark.text, px);
    }
    let (line_w, line_h) = line;
    let column = f32::from(mark.place % 3);
    let row = f32::from(mark.place / 3);
    let x = margin + (width as f32 - 2.0 * margin - line_w) * column / 2.0;
    let y = margin + (height as f32 - 2.0 * margin - line_h) * row / 2.0;
    let mut out = image.clone();
    let opacity = f32::from(mark.opacity) / 100.0;
    if mark.shadow {
        let offset = (px / 18.0).max(1.0);
        paint(
            &mut out,
            &font,
            &mark.text,
            px,
            (x + offset, y + offset),
            [0, 0, 0],
            opacity * 0.6,
        );
    }
    paint(
        &mut out,
        &font,
        &mark.text,
        px,
        (x, y),
        mark.colour,
        opacity,
    );
    out
}

/// The width and height of a line at `px` pixels.
fn layout(font: &FontRef<'_>, text: &str, px: f32) -> (f32, f32) {
    let scaled = font.as_scaled(PxScale::from(px));
    let mut width = 0.0;
    let mut last = None;
    for c in text.chars() {
        let id = scaled.glyph_id(c);
        if let Some(before) = last {
            width += scaled.kern(before, id);
        }
        width += scaled.h_advance(id);
        last = Some(id);
    }
    (width, scaled.ascent() - scaled.descent())
}

/// Blends the line's letters into the image with its top left at `at`.
fn paint(
    image: &mut DynamicImage,
    font: &FontRef<'_>,
    text: &str,
    px: f32,
    at: (f32, f32),
    colour: [u8; 3],
    opacity: f32,
) {
    let scaled = font.as_scaled(PxScale::from(px));
    let (width, height) = (image.width(), image.height());
    let mut caret = at.0;
    let mut last = None;
    for c in text.chars() {
        let id = scaled.glyph_id(c);
        if let Some(before) = last {
            caret += scaled.kern(before, id);
        }
        let glyph = id.with_scale_and_position(px, ab_glyph::point(caret, at.1 + scaled.ascent()));
        caret += scaled.h_advance(id);
        last = Some(id);
        let Some(outline) = font.outline_glyph(glyph) else {
            continue;
        };
        let bounds = outline.px_bounds();
        // A letter wholly outside the photo is not drawn at all.
        if bounds.max.x < 0.0
            || bounds.max.y < 0.0
            || bounds.min.x > width as f32
            || bounds.min.y > height as f32
        {
            continue;
        }
        outline.draw(|gx, gy, coverage| {
            let x = bounds.min.x as i64 + i64::from(gx);
            let y = bounds.min.y as i64 + i64::from(gy);
            let (Ok(x), Ok(y)) = (u32::try_from(x), u32::try_from(y)) else {
                return;
            };
            if x >= width || y >= height {
                return;
            }
            let alpha = (coverage * opacity).clamp(0.0, 1.0);
            if alpha <= 0.0 {
                return;
            }
            // The text laid over the pixel ("over"), so a clear pixel takes the text's colour.
            let Rgba([r, g, b, a]) = image.get_pixel(x, y);
            let under = f32::from(a) / 255.0;
            let out = alpha + under * (1.0 - alpha);
            let mix = |below: u8, over: u8| {
                let value = (f32::from(over) * alpha + f32::from(below) * under * (1.0 - alpha))
                    / out.max(f32::EPSILON);
                value.round().clamp(0.0, 255.0) as u8
            };
            image.put_pixel(
                x,
                y,
                Rgba([
                    mix(r, colour[0]),
                    mix(g, colour[1]),
                    mix(b, colour[2]),
                    (out * 255.0).round().clamp(0.0, 255.0) as u8,
                ]),
            );
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A font of the system for the tests, when one of the usual ones is there.
    fn font() -> Option<Arc<Vec<u8>>> {
        [
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
            "/usr/share/fonts/TTF/DejaVuSans.ttf",
            "/usr/share/fonts/dejavu/DejaVuSans.ttf",
        ]
        .iter()
        .find_map(|path| std::fs::read(path).ok())
        .map(Arc::new)
    }

    fn mark(font: Arc<Vec<u8>>, place: u8) -> TextMark {
        TextMark {
            text: "Medley".into(),
            size: 100,
            colour: [255, 255, 255],
            opacity: 100,
            place,
            shadow: false,
            font,
        }
    }

    #[test]
    fn the_text_lands_where_it_is_placed_and_nowhere_else() {
        let Some(font) = font() else {
            return;
        };
        let photo =
            DynamicImage::ImageRgb8(image::RgbImage::from_pixel(400, 300, image::Rgb([0, 0, 0])));
        let lit = |image: &DynamicImage| -> Vec<(u32, u32)> {
            image
                .to_rgb8()
                .enumerate_pixels()
                .filter(|(_, _, p)| p.0[0] > 100)
                .map(|(x, y, _)| (x, y))
                .collect()
        };
        let corner = draw(&photo, &mark(font.clone(), 8));
        assert!(
            matches!(corner, DynamicImage::ImageRgb8(_)),
            "no channel added"
        );
        let points = lit(&corner);
        assert!(!points.is_empty());
        assert!(
            points.iter().all(|&(x, y)| x > 200 && y > 200),
            "bottom right"
        );
        let top_left = lit(&draw(&photo, &mark(font.clone(), 0)));
        assert!(
            top_left.iter().all(|&(x, y)| x < 200 && y < 100),
            "top left"
        );
        // A long line is narrowed to fit between the margins.
        let long = TextMark {
            text: "A rather long line of text that would not fit".into(),
            size: 300,
            ..mark(font, 4)
        };
        let points = lit(&draw(&photo, &long));
        let left = points.iter().map(|p| p.0).min().unwrap();
        let right = points.iter().map(|p| p.0).max().unwrap();
        assert!(
            left >= 6 && right < 394,
            "within the margins: {left}..{right}"
        );
    }

    #[test]
    fn text_on_a_clear_photo_keeps_its_colour() {
        let Some(font) = font() else {
            return;
        };
        let clear =
            DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(300, 200, Rgba([0, 0, 0, 0])));
        let faint = TextMark {
            opacity: 40,
            ..mark(font, 4)
        };
        let drawn = draw(&clear, &faint).to_rgba8();
        let solid: Vec<_> = drawn.pixels().filter(|p| p.0[3] >= 100).collect();
        assert!(!solid.is_empty());
        assert!(
            solid.iter().all(|p| p.0[..3] == [255, 255, 255]),
            "white, not grey"
        );
    }

    #[test]
    fn a_mark_is_checked_before_it_is_drawn() {
        let Some(font) = font() else {
            return;
        };
        assert!(mark(font.clone(), 0).checked().is_ok());
        let empty = TextMark {
            text: "  ".into(),
            ..mark(font.clone(), 0)
        };
        assert!(empty.checked().is_err());
        let broken = TextMark {
            text: "a\nb".into(),
            ..mark(font.clone(), 0)
        };
        assert!(broken.checked().is_err());
        let wild = TextMark {
            size: 9000,
            opacity: 0,
            place: 40,
            ..mark(font, 0)
        }
        .checked()
        .unwrap();
        assert_eq!((wild.size, wild.opacity, wild.place), (300, 1, 8));
        let no_font = TextMark {
            font: Arc::new(vec![1, 2, 3]),
            ..mark(Arc::new(Vec::new()), 0)
        };
        assert!(no_font.checked().is_err());
    }
}
