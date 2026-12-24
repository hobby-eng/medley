//! Measurements drawn on a picture for good, as the window shows them: the lines light over
//! dark, beside each figure what it measures, and below what the scale rests on where a length
//! read without that would mislead.
use super::figures::Point;
use crate::media::draw::{Fill, Look, Shape, Stroke, Tip};
use crate::media::text::{FontFace, Style, TextMark, bounds, draw_onto};
use image::{DynamicImage, GenericImageView};

/// A figure as it is drawn: its lines in the picture's pixels, what it says and where.
#[derive(Clone, Debug, PartialEq)]
pub struct Drawn {
    pub lines: Vec<Vec<Point>>,
    pub label: String,
    pub place: Point,
}

const INK: [u8; 3] = [255, 213, 74];
const DARK: [u8; 3] = [0, 0, 0];
/// A picture whose shorter side is smaller than this many pixels is made larger first, so the
/// text beside a measurement can be read: a scan is often 256 or 512 pixels wide.
const READABLE: u32 = 900;

/// How many times larger a picture of this size is drawn.
fn times((width, height): (u32, u32)) -> u32 {
    READABLE.div_ceil(width.min(height).max(1)).clamp(1, 8)
}

/// `text` in lines of at most `most` letters, broken between words.
fn wrapped(text: &str, most: usize) -> String {
    let mut out = String::new();
    let mut line = 0;
    for word in text.split_whitespace() {
        let long = word.chars().count();
        if line > 0 {
            let fits = line + 1 + long <= most;
            out.push(if fits { ' ' } else { '\n' });
            line = if fits { line + 1 } else { 0 };
        }
        out.push_str(word);
        line += long;
    }
    out
}

/// `picture` with the figures and `note`, what their scale rests on, drawn on it, made larger
/// where it is small.
pub fn draw(
    picture: &DynamicImage,
    figures: &[Drawn],
    note: Option<&str>,
    (font, face): &FontFace,
) -> DynamicImage {
    let (width, height) = picture.dimensions();
    let times = times((width, height));
    let picture = if picture.color().has_alpha() {
        DynamicImage::ImageRgba8(picture.to_rgba8())
    } else {
        DynamicImage::ImageRgb8(picture.to_rgb8())
    };
    let mut out = if times > 1 {
        picture.resize_exact(
            width * times,
            height * times,
            image::imageops::FilterType::Triangle,
        )
    } else {
        picture
    };
    let (w, h) = (f64::from(width.max(1)), f64::from(height.max(1)));
    let mut points = Vec::new();
    let mut lifts = Vec::new();
    for line in figures.iter().flat_map(|figure| &figure.lines) {
        if !points.is_empty() {
            lifts.push(points.len());
        }
        points.extend(line.iter().map(|&(x, y)| (x / w, y / h)));
    }
    for (width, colour) in [(5, DARK), (2, INK)] {
        let stroke = Stroke {
            shape: Shape::Pen,
            points: points.clone(),
            lifts: lifts.clone(),
            look: Look {
                width,
                colour,
                opacity: 100,
                tip: Tip::Pen,
                fill: Fill::Outline,
            },
        };
        out = crate::media::draw::draw(&out, &stroke);
    }
    let size = out.dimensions();
    let (wide, high) = (f64::from(size.0), f64::from(size.1));
    let gap = f64::from(size.0.min(size.1)) * 0.012;
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a share of the picture, 0 to 1, in millionths"
    )]
    let millionths = |share: f64| (share.clamp(0.0, 1.0) * 1_000_000.0) as u32;
    // Each text, where it goes in the picture drawn, and its size.
    let labels = figures
        .iter()
        .filter(|figure| !figure.label.is_empty())
        .map(|figure| {
            let at = (figure.place.0 / w * wide, figure.place.1 / h * high);
            (figure.label.clone(), at, 26_000)
        });
    let note = note.map(|note| (wrapped(note, 64), (0.0, high), 20_000));
    for (text, place, letters) in labels.chain(note) {
        let mut mark = TextMark {
            text,
            size: letters,
            colour: INK,
            opacity: 100,
            place: 0,
            at: Some((0, 0)),
            shadow: true,
            style: Style::default(),
            font: font.clone(),
            face: *face,
        };
        // Beside its place, within the picture where it has the room.
        let Some((_, _, text_w, text_h)) = bounds(&mark, size) else {
            continue;
        };
        let left = (place.0 + gap).min(wide - f64::from(text_w) - gap).max(0.0);
        let top = (place.1 + gap).min(high - f64::from(text_h) - gap).max(0.0);
        mark.at = Some((millionths(left / wide), millionths(top / high)));
        if let Ok(mark) = mark.checked() {
            draw_onto(&mut out, &mark);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measurements_are_drawn_on_a_picture_made_large_enough_to_read() {
        let Some(font) = crate::media::text::usual_font() else {
            return;
        };
        let font = (std::sync::Arc::new(std::fs::read(font).unwrap()), 0);
        let picture = DynamicImage::new_luma8(256, 300);
        let drawn = draw(
            &picture,
            &[
                Drawn {
                    lines: vec![vec![(10.0, 100.0), (200.0, 100.0)]],
                    label: "42.3 mm".into(),
                    // At the very edge: the text moves back into the picture.
                    place: (255.0, 299.0),
                },
                Drawn {
                    lines: vec![vec![(10.0, 200.0), (200.0, 200.0)]],
                    label: String::new(),
                    place: (0.0, 0.0),
                },
            ],
            Some("1 pixel = 0.2 mm at the detector"),
            &font,
        );
        assert_eq!(drawn.dimensions(), (1024, 1200), "four times as large");
        let drawn = drawn.to_rgb8();
        assert_eq!(drawn.get_pixel(400, 400).0, INK, "the first line");
        assert_eq!(drawn.get_pixel(400, 800).0, INK, "the second");
        assert_eq!(drawn.get_pixel(400, 600).0, [0; 3], "nothing between them");
        assert!(
            (600..1024).any(|x| (1050..1200).any(|y| drawn.get_pixel(x, y).0[0] > 200)),
            "the text shows in the corner"
        );
        assert!(
            (0..300).any(|x| (1150..1200).any(|y| drawn.get_pixel(x, y).0[0] > 200)),
            "what the scale rests on shows below"
        );
        assert_eq!(wrapped("one two three", 7), "one two\nthree");
        // What is clear stays clear.
        let clear = image::RgbaImage::from_pixel(1000, 900, image::Rgba([200, 0, 0, 0]));
        let kept = draw(&clear.into(), &[], None, &font).to_rgba8();
        assert_eq!(kept.get_pixel(5, 5).0[3], 0);
        // A large photo keeps its size, and nothing to draw is no trouble.
        let large = DynamicImage::new_rgb8(1000, 1200);
        assert_eq!(draw(&large, &[], None, &font).dimensions(), (1000, 1200));
    }
}
