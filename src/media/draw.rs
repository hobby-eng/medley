//! Image → Draw: strokes of a pen, lines, arrows, rectangles and ellipses laid on the photo. A
//! stroke keeps its points in fractions of the photo and its width in thousandths of the
//! shorter side, so the full photo and its preview look alike. Each stroke is drawn with soft
//! edges: a pixel takes the share of it the stroke covers.
use image::{DynamicImage, GenericImage, GenericImageView, Rgba};

/// What a stroke draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// Freehand, through every point.
    Pen,
    /// From the first point to the last.
    Line,
    /// A line with a head at the last point.
    Arrow,
    /// The outline of the box between the first and last point.
    Rectangle,
    /// The outline of the ellipse inside that box.
    Ellipse,
}

impl Shape {
    /// The shape of the Draw tool's choice, 0 Pen to 4 Ellipse.
    pub fn from_index(index: i32) -> Option<Self> {
        [
            Self::Pen,
            Self::Line,
            Self::Arrow,
            Self::Rectangle,
            Self::Ellipse,
        ]
        .get(usize::try_from(index).ok()?)
        .copied()
    }
}

/// The most points one stroke keeps.
pub const MOST_POINTS: usize = 4096;

/// The points spread evenly down to `MOST_POINTS`, the first and last kept, so a long pen
/// stroke keeps its whole length.
pub fn thinned(points: Vec<(u32, u32)>) -> Vec<(u32, u32)> {
    if points.len() <= MOST_POINTS {
        return points;
    }
    let last = points.len() - 1;
    (0..MOST_POINTS)
        .map(|n| points[n * last / (MOST_POINTS - 1)])
        .collect()
}

/// One stroke.
#[derive(Clone, Debug, PartialEq)]
pub struct Stroke {
    pub shape: Shape,
    /// Points in fractions of the photo, 0 to 1.
    pub points: Vec<(f64, f64)>,
    /// The line's width in thousandths of the photo's shorter side, 1 to 100.
    pub width: u16,
    pub colour: [u8; 3],
    /// 1 to 100 percent.
    pub opacity: u8,
}

impl Stroke {
    /// A stroke from points in pixels of a `width` × `height` photo; `None` without two points,
    /// past `MOST_POINTS`, or with a point outside the photo.
    pub fn from_pixels(
        shape: Shape,
        points: &[(u32, u32)],
        (width, height): (u32, u32),
        line: u16,
        colour: [u8; 3],
        opacity: u8,
    ) -> Option<Self> {
        if width == 0 || height == 0 || points.len() < 2 || points.len() > MOST_POINTS {
            return None;
        }
        if points.iter().any(|&(x, y)| x > width || y > height) {
            return None;
        }
        let (w, h) = (f64::from(width), f64::from(height));
        Some(Self {
            shape,
            points: points
                .iter()
                .map(|&(x, y)| (f64::from(x) / w, f64::from(y) / h))
                .collect(),
            width: line.clamp(1, 100),
            colour,
            opacity: opacity.clamp(1, 100),
        })
    }
}

/// The photo with the stroke drawn on it. Only the pixels under the stroke change; on a photo of
/// more than eight bits a channel those are written at eight bits.
pub fn draw(image: &DynamicImage, stroke: &Stroke) -> DynamicImage {
    let (width, height) = (image.width(), image.height());
    if width == 0 || height == 0 {
        return image.clone();
    }
    let (w, h) = (f64::from(width), f64::from(height));
    let points: Vec<(f64, f64)> = stroke.points.iter().map(|&(x, y)| (x * w, y * h)).collect();
    let (Some(&first), Some(&last)) = (points.first(), points.last()) else {
        return image.clone();
    };
    let line = (w.min(h) * f64::from(stroke.width) / 1000.0).max(1.0);
    let segments: Vec<((f64, f64), (f64, f64))> = match stroke.shape {
        Shape::Pen => points.windows(2).map(|pair| (pair[0], pair[1])).collect(),
        Shape::Line => vec![(first, last)],
        Shape::Arrow => {
            let (dx, dy) = (last.0 - first.0, last.1 - first.1);
            let length = dx.hypot(dy).max(f64::EPSILON);
            let head = (line * 4.0).max(length * 0.15).min(length);
            let (ux, uy) = (dx / length, dy / length);
            // Two strokes back from the tip, 30 degrees off the line.
            let (cos, sin) = (30_f64.to_radians().cos(), 30_f64.to_radians().sin());
            let side = |turn: f64| {
                (
                    last.0 - head * (ux * cos - turn * uy * sin),
                    last.1 - head * (uy * cos + turn * ux * sin),
                )
            };
            vec![(first, last), (last, side(1.0)), (last, side(-1.0))]
        }
        Shape::Rectangle => {
            let (a, c) = (first, last);
            let (b, d) = ((c.0, a.1), (a.0, c.1));
            vec![(a, b), (b, c), (c, d), (d, a)]
        }
        Shape::Ellipse => {
            let centre = ((first.0 + last.0) / 2.0, (first.1 + last.1) / 2.0);
            let radii = (
                (last.0 - first.0).abs() / 2.0,
                (last.1 - first.1).abs() / 2.0,
            );
            // Sides short enough that the outline never strays a pixel from the curve.
            let sides = (radii.0.max(radii.1) / 2.0)
                .sqrt()
                .ceil()
                .clamp(32.0, 2048.0) as u32
                * 4;
            let around: Vec<(f64, f64)> = (0..=sides)
                .map(|step| {
                    let angle = f64::from(step) * std::f64::consts::TAU / f64::from(sides);
                    (
                        centre.0 + radii.0 * angle.cos(),
                        centre.1 + radii.1 * angle.sin(),
                    )
                })
                .collect();
            around.windows(2).map(|pair| (pair[0], pair[1])).collect()
        }
    };
    // How much of each pixel the stroke covers, over the stroke's own box only.
    let half = line / 2.0;
    let reach = half + 1.0;
    let (min_x, min_y, max_x, max_y) = segments.iter().fold(
        (f64::MAX, f64::MAX, f64::MIN, f64::MIN),
        |(a, b, c, d), &(p, q)| {
            (
                a.min(p.0).min(q.0),
                b.min(p.1).min(q.1),
                c.max(p.0).max(q.0),
                d.max(p.1).max(q.1),
            )
        },
    );
    let clamp_x = |v: f64| (v.floor().max(0.0) as u32).min(width);
    let clamp_y = |v: f64| (v.floor().max(0.0) as u32).min(height);
    let (left, top) = (clamp_x(min_x - reach), clamp_y(min_y - reach));
    let (right, bottom) = (clamp_x(max_x + reach + 1.0), clamp_y(max_y + reach + 1.0));
    if right <= left || bottom <= top {
        return image.clone();
    }
    let (box_w, box_h) = ((right - left) as usize, (bottom - top) as usize);
    let mut cover = vec![0_f32; box_w * box_h];
    for &(p, q) in &segments {
        let (sx0, sy0) = (clamp_x(p.0.min(q.0) - reach), clamp_y(p.1.min(q.1) - reach));
        let (sx1, sy1) = (
            clamp_x(p.0.max(q.0) + reach + 1.0),
            clamp_y(p.1.max(q.1) + reach + 1.0),
        );
        for y in sy0.max(top)..sy1.min(bottom) {
            for x in sx0.max(left)..sx1.min(right) {
                let distance = to_segment((f64::from(x) + 0.5, f64::from(y) + 0.5), p, q);
                let amount = (half - distance + 0.5).clamp(0.0, 1.0) as f32;
                let at = (y - top) as usize * box_w + (x - left) as usize;
                cover[at] = cover[at].max(amount);
            }
        }
    }
    let mut out = image.clone();
    let opacity = f32::from(stroke.opacity) / 100.0;
    for y in top..bottom {
        for x in left..right {
            let alpha = cover[(y - top) as usize * box_w + (x - left) as usize] * opacity;
            if alpha > 0.0 {
                let pixel = out.get_pixel(x, y);
                out.put_pixel(x, y, over(pixel, stroke.colour, alpha));
            }
        }
    }
    out
}

/// The distance from a point to a segment.
fn to_segment(point: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let length = dx * dx + dy * dy;
    let t = if length > 0.0 {
        (((point.0 - a.0) * dx + (point.1 - a.1) * dy) / length).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (point.0 - (a.0 + t * dx)).hypot(point.1 - (a.1 + t * dy))
}

/// `colour` at `alpha` laid over a pixel, so a clear pixel takes the colour.
pub(crate) fn over(Rgba([r, g, b, a]): Rgba<u8>, colour: [u8; 3], alpha: f32) -> Rgba<u8> {
    let alpha = alpha.clamp(0.0, 1.0);
    let under = f32::from(a) / 255.0;
    let out = alpha + under * (1.0 - alpha);
    let mix = |below: u8, over: u8| {
        let value = (f32::from(over) * alpha + f32::from(below) * under * (1.0 - alpha))
            / out.max(f32::EPSILON);
        value.round().clamp(0.0, 255.0) as u8
    };
    Rgba([
        mix(r, colour[0]),
        mix(g, colour[1]),
        mix(b, colour[2]),
        (out * 255.0).round().clamp(0.0, 255.0) as u8,
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn black(width: u32, height: u32) -> DynamicImage {
        DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
            width,
            height,
            image::Rgb([0, 0, 0]),
        ))
    }

    fn lit(image: &DynamicImage) -> Vec<(u32, u32)> {
        image
            .to_rgb8()
            .enumerate_pixels()
            .filter(|(_, _, p)| p.0[0] > 127)
            .map(|(x, y, _)| (x, y))
            .collect()
    }

    fn stroke(shape: Shape, points: &[(u32, u32)]) -> Stroke {
        Stroke::from_pixels(shape, points, (200, 100), 20, [255, 0, 0], 100).unwrap()
    }

    #[test]
    fn a_line_covers_its_width_along_it_and_nothing_else() {
        let drawn = draw(
            &black(200, 100),
            &stroke(Shape::Line, &[(20, 50), (180, 50)]),
        );
        assert!(
            matches!(drawn, DynamicImage::ImageRgb8(_)),
            "no channel added"
        );
        let points = lit(&drawn);
        // Two pixels wide: 20 thousandths of 100.
        assert!(
            points
                .iter()
                .all(|&(x, y)| (18..=182).contains(&x) && (48..=51).contains(&y))
        );
        assert!(points.len() >= 300, "{}", points.len());
    }

    #[test]
    fn shapes_land_where_they_are_drawn() {
        let rectangle = lit(&draw(
            &black(200, 100),
            &stroke(Shape::Rectangle, &[(40, 20), (160, 80)]),
        ));
        assert!(rectangle.contains(&(100, 20)) && rectangle.contains(&(40, 50)));
        assert!(!rectangle.contains(&(100, 50)), "an outline, not filled");
        let ellipse = lit(&draw(
            &black(200, 100),
            &stroke(Shape::Ellipse, &[(40, 20), (160, 80)]),
        ));
        assert!(ellipse.contains(&(100, 20)) || ellipse.contains(&(100, 21)));
        assert!(!ellipse.contains(&(40, 20)), "not the box's corner");
        let arrow = lit(&draw(
            &black(200, 100),
            &stroke(Shape::Arrow, &[(20, 50), (180, 50)]),
        ));
        assert!(
            arrow.iter().any(|&(x, y)| x > 150 && y < 45),
            "a head at the tip"
        );
        let pen = lit(&draw(
            &black(200, 100),
            &stroke(Shape::Pen, &[(10, 10), (50, 90), (90, 10)]),
        ));
        assert!(pen.contains(&(50, 89)) || pen.contains(&(50, 88)));
    }

    #[test]
    fn a_long_stroke_is_thinned_and_keeps_its_ends() {
        let long: Vec<(u32, u32)> = (0..10_000).map(|x| (x, 1)).collect();
        let thin = thinned(long);
        assert_eq!(thin.len(), MOST_POINTS);
        assert_eq!((thin[0], *thin.last().unwrap()), ((0, 1), (9_999, 1)));
    }

    #[test]
    fn only_strokes_inside_the_photo_are_made() {
        assert!(Stroke::from_pixels(Shape::Line, &[(1, 1)], (10, 10), 10, [0; 3], 50).is_none());
        assert!(
            Stroke::from_pixels(Shape::Line, &[(1, 1), (11, 1)], (10, 10), 10, [0; 3], 50)
                .is_none()
        );
        let wild =
            Stroke::from_pixels(Shape::Line, &[(1, 1), (9, 9)], (10, 10), 500, [0; 3], 0).unwrap();
        assert_eq!((wild.width, wild.opacity), (100, 1));
        assert_eq!(Shape::from_index(4), Some(Shape::Ellipse));
        assert_eq!(Shape::from_index(5), None);
    }
}
