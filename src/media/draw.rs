//! Image → Draw: strokes of a pen, brush, pencil or marker, lines, arrows, boxes and ellipses
//! laid on the photo. A stroke keeps its points in fractions of the photo and its width in
//! thousandths of the shorter side, so the full photo and its preview look alike. Each stroke
//! is drawn with the edge its tip gives: a pixel takes the share of it the stroke covers. A
//! stroke stays an object until the photo is saved: it can be found under the pointer, moved,
//! fitted into another box or taken away.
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
    /// The box between the first and last point.
    Rectangle,
    /// The ellipse inside that box.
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

/// How a stroke lays its colour.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tip {
    /// Smooth and even, its edge a pixel soft.
    #[default]
    Pen,
    /// A soft edge that fades over half the width again.
    Brush,
    /// A hard edge: a pixel is in or out.
    Pencil,
    /// See-through, so what is under it shows: at most two fifths of the colour.
    Marker,
    /// A pen's ink as a signature is written: rounded, thinner where the hand was fast, tapering
    /// at both ends (`media::ink`). Laid by a signature, not offered by the tool.
    Ink,
}

impl Tip {
    /// The tip of the Draw tool's choice, 0 Pen to 3 Marker.
    pub fn from_index(index: i32) -> Self {
        match index {
            1 => Self::Brush,
            2 => Self::Pencil,
            3 => Self::Marker,
            _ => Self::Pen,
        }
    }
}

/// What a box or an ellipse shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Fill {
    #[default]
    Outline,
    /// The inside only, so what is under it is covered.
    Inside,
    Both,
}

impl Fill {
    /// The fill of the Draw tool's choice, 0 Outline, 1 Inside, 2 Both.
    pub fn from_index(index: i32) -> Self {
        match index {
            1 => Self::Inside,
            2 => Self::Both,
            _ => Self::Outline,
        }
    }
}

/// How a stroke looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    /// The line's width in thousandths of the photo's shorter side, 1 to 100.
    pub width: u16,
    pub colour: [u8; 3],
    /// 1 to 100 percent.
    pub opacity: u8,
    pub tip: Tip,
    pub fill: Fill,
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
    /// Where the pen was lifted in a freehand stroke, such as a signature: the places of the
    /// points that begin a new line, in order. A drawn stroke has none.
    pub lifts: Vec<usize>,
    pub look: Look,
}

/// A box in pixels of the photo: left, top, width and height.
pub type Bounds = (f64, f64, f64, f64);

impl Stroke {
    /// A stroke from points in pixels of a `width` × `height` photo; `None` without two points,
    /// past `MOST_POINTS`, or with a point outside the photo.
    pub fn from_pixels(
        shape: Shape,
        points: &[(u32, u32)],
        (width, height): (u32, u32),
        look: Look,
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
            lifts: Vec::new(),
            // A tip is the freehand's, a fill a box's or an ellipse's: others draw as a pen.
            look: Look {
                width: look.width.clamp(1, 100),
                opacity: look.opacity.clamp(1, 100),
                tip: if shape == Shape::Pen {
                    look.tip
                } else {
                    Tip::Pen
                },
                fill: if matches!(shape, Shape::Rectangle | Shape::Ellipse) {
                    look.fill
                } else {
                    Fill::Outline
                },
                ..look
            },
        })
    }

    /// The line's width in pixels of a photo of this size.
    fn line(&self, (width, height): (u32, u32)) -> f64 {
        (f64::from(width.min(height)) * f64::from(self.look.width) / 1000.0).max(1.0)
    }

    /// The points in pixels of a photo of this size.
    fn pixels(&self, (width, height): (u32, u32)) -> Vec<(f64, f64)> {
        let (w, h) = (f64::from(width), f64::from(height));
        self.points.iter().map(|&(x, y)| (x * w, y * h)).collect()
    }

    /// Whether the inside of a box or an ellipse is painted.
    fn filled(&self) -> bool {
        matches!(self.shape, Shape::Rectangle | Shape::Ellipse) && self.look.fill != Fill::Outline
    }

    /// Whether the outline is painted.
    fn outlined(&self) -> bool {
        !(matches!(self.shape, Shape::Rectangle | Shape::Ellipse) && self.look.fill == Fill::Inside)
    }

    /// The segments the stroke's outline runs along, in pixels of a photo of this size.
    fn segments(&self, size: (u32, u32)) -> Vec<((f64, f64), (f64, f64))> {
        let points = self.pixels(size);
        let (Some(&first), Some(&last)) = (points.first(), points.last()) else {
            return Vec::new();
        };
        let line = self.line(size);
        match self.shape {
            // The pen goes from point to point, but not across a place it was lifted.
            Shape::Pen => points
                .windows(2)
                .enumerate()
                .filter(|(n, _)| self.lifts.binary_search(&(n + 1)).is_err())
                .map(|(_, pair)| (pair[0], pair[1]))
                .collect(),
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
                let (centre, radii) = ellipse(first, last);
                // Sides short enough that the outline never strays a pixel from the curve.
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "between 32 and 2048"
                )]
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
        }
    }

    /// The segments of a pen's ink in pixels of a photo of this size, each with the half widths
    /// at its two ends: each line, between the places the pen was lifted, traced as a pen
    /// leaves it.
    fn inked(&self, size: (u32, u32)) -> Vec<InkSegment> {
        let points = self.pixels(size);
        let half = self.line(size) / 2.0;
        let mut starts: Vec<usize> = std::iter::once(0)
            .chain(self.lifts.iter().copied())
            .collect();
        starts.push(points.len());
        let mut segments = Vec::new();
        for pair in starts.windows(2) {
            let Some(line) = points.get(pair[0]..pair[1]) else {
                continue;
            };
            let traced = super::ink::trace(line);
            for (ends, widths) in traced.points.windows(2).zip(traced.widths.windows(2)) {
                segments.push((ends[0], ends[1], half * widths[0], half * widths[1]));
            }
        }
        segments
    }

    /// How much of a pixel at `distance` from the outline the stroke covers.
    fn cover(&self, distance: f64, half: f64) -> f64 {
        match self.look.tip {
            Tip::Pencil => f64::from(u8::from(distance <= half)),
            Tip::Brush => {
                let reach = half * 1.5;
                let t = (distance / reach.max(f64::EPSILON)).min(1.0);
                (1.0 - t * t).powi(2)
            }
            Tip::Pen | Tip::Marker | Tip::Ink => (half - distance + 0.5).clamp(0.0, 1.0),
        }
    }

    /// How far beyond the line's middle a pixel can still be covered.
    fn reach(&self, half: f64) -> f64 {
        match self.look.tip {
            Tip::Brush => half * 1.5 + 1.0,
            // The curve may swing past its points at a sharp, fast turn: a width's margin more.
            Tip::Ink => half * super::ink::FULLEST * 2.0 + 2.0,
            _ => half + 1.0,
        }
    }

    /// The painted inside of a box or an ellipse on a photo of this size, worked out once.
    fn region(&self, size: (u32, u32)) -> Option<Region> {
        if !self.filled() {
            return None;
        }
        let points = self.pixels(size);
        let (first, last) = (*points.first()?, *points.last()?);
        Some(match self.shape {
            Shape::Ellipse => {
                let (centre, radii) = ellipse(first, last);
                Region::Ellipse(centre, radii)
            }
            _ => Region::Box(
                first.0.min(last.0),
                first.1.min(last.1),
                first.0.max(last.0),
                first.1.max(last.1),
            ),
        })
    }

    /// The box the stroke covers on a photo of this size, its width included.
    pub fn bounds(&self, size: (u32, u32)) -> Bounds {
        let half = self.reach(self.line(size) / 2.0);
        let points = self.pixels(size);
        let segments = self.segments(size);
        let (x0, y0, x1, y1) = extent(
            points
                .iter()
                .copied()
                .chain(segments.iter().flat_map(|&(p, q)| [p, q])),
        );
        (
            x0 - half,
            y0 - half,
            x1 - x0 + 2.0 * half,
            y1 - y0 + 2.0 * half,
        )
    }

    /// Whether the stroke paints within `slack` pixels of the point on a photo of this size.
    pub fn near(&self, size: (u32, u32), point: (f64, f64), slack: f64) -> bool {
        self.touched(size, &[point], slack)
    }

    /// Whether any point of a path comes within `slack` pixels of what the stroke paints on a
    /// photo of this size. The stroke's outline and box are worked out once, and points away
    /// from the box are passed by.
    pub fn touched(&self, size: (u32, u32), path: &[(f64, f64)], slack: f64) -> bool {
        let (bx, by, bw, bh) = self.bounds(size);
        let region = self.region(size);
        let half = self.line(size) / 2.0;
        let segments = if self.outlined() {
            self.segments(size)
        } else {
            Vec::new()
        };
        path.iter().any(|&point| {
            let near_box = point.0 >= bx - slack
                && point.0 <= bx + bw + slack
                && point.1 >= by - slack
                && point.1 <= by + bh + slack;
            near_box
                && (region.is_some_and(|region| region.depth(point) >= -slack)
                    || segments
                        .iter()
                        .any(|&(p, q)| to_segment(point, p, q) <= half + slack))
        })
    }

    /// The stroke moved by a share of the photo, kept on the photo.
    pub fn moved(&self, dx: f64, dy: f64) -> Self {
        let (left, top, width, height) = self.span();
        let dx = dx.clamp(-left, 1.0 - (left + width));
        let dy = dy.clamp(-top, 1.0 - (top + height));
        Self {
            points: self.points.iter().map(|&(x, y)| (x + dx, y + dy)).collect(),
            ..self.clone()
        }
    }

    /// The stroke's points taken from the box `from` into the box `to`, both in fractions of
    /// the photo as left, top, width and height, kept on the photo.
    pub fn fitted(&self, from: Bounds, to: Bounds) -> Self {
        let scale = |v: f64, a: f64, length: f64, b: f64, new: f64| {
            if length.abs() < f64::EPSILON {
                b + new / 2.0
            } else {
                b + (v - a) / length * new
            }
            .clamp(0.0, 1.0)
        };
        Self {
            points: self
                .points
                .iter()
                .map(|&(x, y)| {
                    (
                        scale(x, from.0, from.2, to.0, to.2),
                        scale(y, from.1, from.3, to.1, to.3),
                    )
                })
                .collect(),
            ..self.clone()
        }
    }

    /// The box the stroke's points span, in fractions of the photo.
    pub fn span(&self) -> Bounds {
        let (x0, y0, x1, y1) = extent(self.points.iter().copied());
        (x0, y0, x1 - x0, y1 - y0)
    }
}

/// The smallest box holding every point: left, top, right and bottom.
pub(crate) fn extent(points: impl Iterator<Item = (f64, f64)>) -> (f64, f64, f64, f64) {
    points.fold(
        (f64::MAX, f64::MAX, f64::MIN, f64::MIN),
        |(a, b, c, d), p| (a.min(p.0), b.min(p.1), c.max(p.0), d.max(p.1)),
    )
}

/// The painted inside of a box (left, top, right, bottom) or an ellipse (centre and radii), in
/// pixels of the photo.
#[derive(Clone, Copy, Debug)]
enum Region {
    Box(f64, f64, f64, f64),
    Ellipse((f64, f64), (f64, f64)),
}

impl Region {
    /// How far inside the edge the point is, in pixels; negative outside.
    fn depth(self, (x, y): (f64, f64)) -> f64 {
        match self {
            Region::Box(left, top, right, bottom) => {
                (x - left).min(right - x).min(y - top).min(bottom - y)
            }
            Region::Ellipse(centre, radii) => {
                if radii.0 <= 0.0 || radii.1 <= 0.0 {
                    return f64::MIN;
                }
                let (u, v) = ((x - centre.0) / radii.0, (y - centre.1) / radii.1);
                let r = u.hypot(v);
                let slope = (u / radii.0).hypot(v / radii.1);
                if r < 1e-9 || slope < 1e-12 {
                    return radii.0.min(radii.1);
                }
                // The distance to the edge along the steepest way, near it: a pixel's soft
                // edge all round, at the tips of a thin ellipse too.
                (1.0 - r) * r / slope
            }
        }
    }

    /// How much of a pixel centred at the point the inside covers: a pixel soft at its edge.
    fn cover(self, point: (f64, f64)) -> f64 {
        (self.depth(point) + 0.5).clamp(0.0, 1.0)
    }
}

/// The centre and radii of the ellipse inside the box from `a` to `b`.
fn ellipse(a: (f64, f64), b: (f64, f64)) -> ((f64, f64), (f64, f64)) {
    (
        ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0),
        ((b.0 - a.0).abs() / 2.0, (b.1 - a.1).abs() / 2.0),
    )
}

/// The photo with the stroke drawn on it. Only the pixels under the stroke change; on a photo of
/// more than eight bits a channel those are written at eight bits.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "pixel places within the photo"
)]
pub fn draw(image: &DynamicImage, stroke: &Stroke) -> DynamicImage {
    let (width, height) = (image.width(), image.height());
    if width == 0 || height == 0 || stroke.points.len() < 2 {
        return image.clone();
    }
    let size = (width, height);
    let half = stroke.line(size) / 2.0;
    let reach = stroke.reach(half);
    let segments = if stroke.outlined() {
        stroke.segments(size)
    } else {
        Vec::new()
    };
    let (bx, by, bw, bh) = stroke.bounds(size);
    let clamp_x = |v: f64| (v.floor().max(0.0) as u32).min(width);
    let clamp_y = |v: f64| (v.floor().max(0.0) as u32).min(height);
    let (left, top) = (clamp_x(bx - 1.0), clamp_y(by - 1.0));
    let (right, bottom) = (clamp_x(bx + bw + 2.0), clamp_y(by + bh + 2.0));
    if right <= left || bottom <= top {
        return image.clone();
    }
    let (box_w, box_h) = ((right - left) as usize, (bottom - top) as usize);
    let mut cover = vec![0_f32; box_w * box_h];
    if let Some(region) = stroke.region(size) {
        for y in top..bottom {
            for x in left..right {
                let amount = region.cover((f64::from(x) + 0.5, f64::from(y) + 0.5)) as f32;
                cover[(y - top) as usize * box_w + (x - left) as usize] = amount;
            }
        }
    }
    // A pen's ink: each segment as wide at each point as the hand's speed made it there.
    if stroke.look.tip == Tip::Ink && stroke.shape == Shape::Pen {
        for (p, q, from, to) in stroke.inked(size) {
            let widest = from.max(to) + 1.0;
            let (sx0, sy0) = (
                clamp_x(p.0.min(q.0) - widest),
                clamp_y(p.1.min(q.1) - widest),
            );
            let (sx1, sy1) = (
                clamp_x(p.0.max(q.0) + widest + 1.0),
                clamp_y(p.1.max(q.1) + widest + 1.0),
            );
            for y in sy0.max(top)..sy1.min(bottom) {
                for x in sx0.max(left)..sx1.min(right) {
                    let (distance, t) =
                        to_segment_at((f64::from(x) + 0.5, f64::from(y) + 0.5), p, q);
                    let half = from + (to - from) * t;
                    let amount = stroke.cover(distance, half) as f32;
                    let at = (y - top) as usize * box_w + (x - left) as usize;
                    cover[at] = cover[at].max(amount);
                }
            }
        }
    }
    let segments = if stroke.look.tip == Tip::Ink && stroke.shape == Shape::Pen {
        Vec::new()
    } else {
        segments
    };
    for &(p, q) in &segments {
        let (sx0, sy0) = (clamp_x(p.0.min(q.0) - reach), clamp_y(p.1.min(q.1) - reach));
        let (sx1, sy1) = (
            clamp_x(p.0.max(q.0) + reach + 1.0),
            clamp_y(p.1.max(q.1) + reach + 1.0),
        );
        for y in sy0.max(top)..sy1.min(bottom) {
            for x in sx0.max(left)..sx1.min(right) {
                let distance = to_segment((f64::from(x) + 0.5, f64::from(y) + 0.5), p, q);
                let amount = stroke.cover(distance, half) as f32;
                let at = (y - top) as usize * box_w + (x - left) as usize;
                cover[at] = cover[at].max(amount);
            }
        }
    }
    let mut out = image.clone();
    let mut opacity = f32::from(stroke.look.opacity) / 100.0;
    if stroke.look.tip == Tip::Marker {
        opacity *= 0.4;
    }
    for y in top..bottom {
        for x in left..right {
            let alpha = cover[(y - top) as usize * box_w + (x - left) as usize] * opacity;
            if alpha > 0.0 {
                let pixel = out.get_pixel(x, y);
                out.put_pixel(x, y, over(pixel, stroke.look.colour, alpha));
            }
        }
    }
    out
}

/// A segment of a pen's ink: its two ends and the half widths there.
type InkSegment = ((f64, f64), (f64, f64), f64, f64);

/// The distance from a point to a segment, and where along it, 0 to 1, the nearest point is.
fn to_segment_at(point: (f64, f64), a: (f64, f64), b: (f64, f64)) -> (f64, f64) {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let length = dx * dx + dy * dy;
    let t = if length > 0.0 {
        (((point.0 - a.0) * dx + (point.1 - a.1) * dy) / length).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let (x, y) = (a.0 + t * dx, a.1 + t * dy);
    ((point.0 - x).hypot(point.1 - y), t)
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

    fn look() -> Look {
        Look {
            width: 20,
            colour: [255, 0, 0],
            opacity: 100,
            tip: Tip::Pen,
            fill: Fill::Outline,
        }
    }

    fn stroke(shape: Shape, points: &[(u32, u32)]) -> Stroke {
        Stroke::from_pixels(shape, points, (200, 100), look()).unwrap()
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
    fn a_filled_box_covers_what_is_under_it() {
        let filled = |fill| {
            let look = Look { fill, ..look() };
            lit(&draw(
                &black(200, 100),
                &Stroke::from_pixels(Shape::Rectangle, &[(40, 20), (160, 80)], (200, 100), look)
                    .unwrap(),
            ))
        };
        let inside = filled(Fill::Inside);
        assert!(inside.contains(&(100, 50)));
        let both = filled(Fill::Both);
        assert!(both.contains(&(100, 50)) && both.contains(&(39, 50)));
        assert!(!inside.contains(&(39, 50)), "no outline beyond the box");
    }

    #[test]
    fn tips_lay_their_colour_as_they_should() {
        let red = |tip| {
            let look = Look {
                tip,
                width: 60,
                ..look()
            };
            draw(
                &black(200, 100),
                &Stroke::from_pixels(Shape::Pen, &[(20, 50), (180, 50)], (200, 100), look).unwrap(),
            )
            .to_rgb8()
            .get_pixel(100, 50)
            .0[0]
        };
        assert_eq!(red(Tip::Pen), 255);
        assert_eq!(red(Tip::Pencil), 255);
        assert!(red(Tip::Marker) < 120, "see-through");
        let edge = |tip| {
            let look = Look {
                tip,
                width: 60,
                ..look()
            };
            draw(
                &black(200, 100),
                &Stroke::from_pixels(Shape::Pen, &[(20, 50), (180, 50)], (200, 100), look).unwrap(),
            )
            .to_rgb8()
            .get_pixel(100, 52)
            .0[0]
        };
        assert!(
            edge(Tip::Brush) < edge(Tip::Pencil),
            "the brush's edge is soft"
        );
    }

    #[test]
    fn a_stroke_is_found_moved_and_fitted() {
        let line = stroke(Shape::Line, &[(20, 50), (180, 50)]);
        assert!(line.near((200, 100), (100.0, 51.0), 2.0));
        assert!(!line.near((200, 100), (100.0, 80.0), 2.0));
        let moved = line.moved(0.5, 0.0);
        assert!(moved.points.iter().all(|p| p.0 <= 1.0), "kept on the photo");
        let fitted = line.fitted(line.span(), (0.0, 0.0, 0.5, 0.0));
        assert!((fitted.points[1].0 - 0.5).abs() < 1e-9);
        let filled = Stroke::from_pixels(
            Shape::Ellipse,
            &[(40, 20), (160, 80)],
            (200, 100),
            Look {
                fill: Fill::Inside,
                ..look()
            },
        )
        .unwrap();
        assert!(filled.near((200, 100), (100.0, 50.0), 0.0), "found inside");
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
        assert!(Stroke::from_pixels(Shape::Line, &[(1, 1)], (10, 10), look()).is_none());
        assert!(Stroke::from_pixels(Shape::Line, &[(1, 1), (11, 1)], (10, 10), look()).is_none());
        let wild = Stroke::from_pixels(
            Shape::Line,
            &[(1, 1), (9, 9)],
            (10, 10),
            Look {
                width: 500,
                opacity: 0,
                ..look()
            },
        )
        .unwrap();
        assert_eq!((wild.look.width, wild.look.opacity), (100, 1));
        assert_eq!(Shape::from_index(4), Some(Shape::Ellipse));
        assert_eq!(Shape::from_index(5), None);
    }
}
