//! What is measured on a picture: a length, an angle, the angle between two lines and an area;
//! and what is pointed at or written there: an arrow and a note. Each is kept as points in the
//! picture's own pixels, so it stays in its place at every zoom, and may have words beside it.
//! Medley is not a medical device: a measurement is a help to look, never a diagnosis.
use super::scale::{Scale, Unit, area_text, length_text, short};
use super::values::{Stats, Values};

pub type Point = (f64, f64);

/// The kinds of figure, in the order of the window's tools.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A line between two points.
    Length,
    /// The angle at the second of three points.
    Angle,
    /// The angle between two lines apart from each other, as Cobb's is measured on a spine.
    Lines,
    /// The ellipse within the box between two points.
    Ellipse,
    /// An area drawn round by hand.
    Outline,
    /// An arrow from its first point to what it shows, its second.
    Arrow,
    /// Words at a place.
    Note,
}

impl Kind {
    /// The kind of the window's tool, 0 Length to 6 Note.
    pub fn from_index(index: i32) -> Option<Self> {
        [
            Self::Length,
            Self::Angle,
            Self::Lines,
            Self::Ellipse,
            Self::Outline,
            Self::Arrow,
            Self::Note,
        ]
        .get(usize::try_from(index).ok()?)
        .copied()
    }

    /// How many points finish the figure; an outline ends where the pointer is let go.
    pub fn points(self) -> Option<usize> {
        match self {
            Self::Note => Some(1),
            Self::Length | Self::Ellipse | Self::Arrow => Some(2),
            Self::Angle => Some(3),
            Self::Lines => Some(4),
            Self::Outline => None,
        }
    }

    pub fn is_area(self) -> bool {
        matches!(self, Self::Ellipse | Self::Outline)
    }

    /// Whether it says how large something is.
    pub fn measures(self) -> bool {
        !matches!(self, Self::Arrow | Self::Note)
    }
}

/// The most points an outline keeps.
pub const MOST_POINTS: usize = 2000;
/// The straight pieces an ellipse is drawn of.
const PIECES: u32 = 72;
/// The most letters in a line of what is written beside a figure.
const LINE: usize = 40;

/// One figure on a picture.
#[derive(Clone, Debug, PartialEq)]
pub struct Figure {
    pub kind: Kind,
    pub points: Vec<Point>,
    /// What the person wrote beside it, on one line.
    pub words: String,
    /// What the pixels within it come to, once it is finished.
    pub stats: Option<Stats>,
    /// An outline's area in pixels, once `settle` worked it out.
    area: f64,
}

fn apart(a: Point, b: Point) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

fn middle(a: Point, b: Point) -> Point {
    (f64::midpoint(a.0, b.0), f64::midpoint(a.1, b.1))
}

/// How far a point lies from the piece of line between `a` and `b`.
fn from_line(point: Point, a: Point, b: Point) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let long = dx * dx + dy * dy;
    let along = if long > 0.0 {
        (((point.0 - a.0) * dx + (point.1 - a.1) * dy) / long).clamp(0.0, 1.0)
    } else {
        0.0
    };
    apart(point, (a.0 + along * dx, a.1 + along * dy))
}

impl Figure {
    pub fn new(kind: Kind, points: Vec<Point>) -> Self {
        let mut figure = Self {
            kind,
            points,
            words: String::new(),
            stats: None,
            area: 0.0,
        };
        figure.settle();
        figure
    }

    /// Works out an outline's area, once it is drawn: all that lies within any of its loops, so
    /// one drawn a little more than once round, or across itself, counts what its pixels do.
    pub fn settle(&mut self) {
        if self.kind != Kind::Outline {
            return;
        }
        let mut heights: Vec<f64> = self.points.iter().map(|p| p.1).collect();
        heights.sort_unstable_by(f64::total_cmp);
        let whole = heights.last().unwrap_or(&0.0) - heights.first().unwrap_or(&0.0);
        let mut area = 0.0;
        for pair in heights.windows(2).filter(|pair| pair[1] > pair[0]) {
            // Between two corners the width grows evenly, so its middle gives the area exactly;
            // finer strips keep the error small where lines cross.
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "held to 1 to 4096"
            )]
            let strips = (4096.0 * (pair[1] - pair[0]) / whole)
                .ceil()
                .clamp(1.0, 4096.0) as u32;
            let high = (pair[1] - pair[0]) / f64::from(strips);
            for n in 0..strips {
                let y = pair[0] + high * (f64::from(n) + 0.5);
                area += high
                    * self
                        .spans(y)
                        .iter()
                        .map(|(from, to)| to - from)
                        .sum::<f64>();
            }
        }
        self.area = area;
    }

    /// The parts of the level line at `y` that lie within an outline, from the left.
    fn spans(&self, y: f64) -> Vec<(f64, f64)> {
        let next = self.points.iter().cycle().skip(1);
        let mut crossings: Vec<(f64, i32)> = self
            .points
            .iter()
            .zip(next)
            .filter(|(a, b)| (a.1 <= y) != (b.1 <= y))
            .map(|(a, b)| {
                let x = a.0 + (y - a.1) / (b.1 - a.1) * (b.0 - a.0);
                (x, if b.1 > a.1 { 1 } else { -1 })
            })
            .collect();
        crossings.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        // Within, the lines passed so far do not cancel out.
        let (mut round, mut from) = (0, 0.0);
        let mut spans = Vec::new();
        for (x, way) in crossings {
            if round == 0 {
                from = x;
            }
            round += way;
            if round == 0 {
                spans.push((from, x));
            }
        }
        spans
    }

    /// Whether it has every point it needs, and a size.
    pub fn whole(&self) -> bool {
        let distinct = |pairs: &[(usize, usize)]| {
            pairs
                .iter()
                .all(|&(a, b)| apart(self.points[a], self.points[b]) > 1e-6)
        };
        match self.kind.points() {
            Some(count) if self.points.len() != count => false,
            None => self.points.len() > 2 && self.pixels() > 0.5,
            _ => match self.kind {
                Kind::Length | Kind::Arrow => distinct(&[(0, 1)]),
                Kind::Note => true,
                Kind::Angle => distinct(&[(0, 1), (1, 2)]),
                Kind::Lines => distinct(&[(0, 1), (2, 3)]),
                _ => self.pixels() > 0.5,
            },
        }
    }

    /// Its area in pixels.
    fn pixels(&self) -> f64 {
        match self.kind {
            Kind::Ellipse => {
                let (_, (a, b)) = self.oval();
                std::f64::consts::PI * a * b
            }
            Kind::Outline => self.area,
            _ => 0.0,
        }
    }

    /// An ellipse's centre and its half width and height.
    fn oval(&self) -> (Point, Point) {
        let (a, b) = (self.points[0], self.points[1]);
        (
            middle(a, b),
            ((a.0 - b.0).abs() / 2.0, (a.1 - b.1).abs() / 2.0),
        )
    }

    /// The lines it is drawn of; an area's come back to where they started.
    pub fn lines(&self) -> Vec<Vec<Point>> {
        let p = &self.points;
        match (self.kind, p.len()) {
            (_, 0 | 1) => Vec::new(),
            (Kind::Ellipse, _) => {
                let ((x, y), (a, b)) = self.oval();
                vec![
                    (0..=PIECES)
                        .map(|n| {
                            let turn = std::f64::consts::TAU * f64::from(n) / f64::from(PIECES);
                            (x + a * turn.cos(), y + b * turn.sin())
                        })
                        .collect(),
                ]
            }
            (Kind::Outline, _) => {
                let mut round = p.clone();
                round.push(p[0]);
                vec![round]
            }
            (Kind::Angle, 3) => {
                let mut lines = vec![p.clone()];
                lines.extend(self.arc());
                lines
            }
            (Kind::Arrow, 2) => {
                let mut lines = vec![p.clone()];
                lines.extend(barbs(p[0], p[1]));
                lines
            }
            (Kind::Lines, 3..) => {
                let mut lines = vec![p[..2].to_vec(), p[2..].to_vec()];
                if p.len() == 4 {
                    lines.extend(dashes(middle(p[0], p[1]), middle(p[2], p[3])));
                }
                lines
            }
            _ => vec![p.clone()],
        }
    }

    /// The arc between an angle's arms, a quarter of the shorter one from its corner.
    fn arc(&self) -> Option<Vec<Point>> {
        let [a, corner, b] = self.points[..] else {
            return None;
        };
        let radius = apart(a, corner).min(apart(b, corner)) / 4.0;
        if radius < 1e-6 {
            return None;
        }
        let from = (a.1 - corner.1).atan2(a.0 - corner.0);
        let to = (b.1 - corner.1).atan2(b.0 - corner.0);
        // The shorter way round.
        let turn = (to - from + 3.0 * std::f64::consts::PI).rem_euclid(std::f64::consts::TAU)
            - std::f64::consts::PI;
        Some(
            (0..=24)
                .map(|n| {
                    let angle = from + turn * f64::from(n) / 24.0;
                    (
                        corner.0 + radius * angle.cos(),
                        corner.1 + radius * angle.sin(),
                    )
                })
                .collect(),
        )
    }

    /// The points a hand can take hold of: an ellipse's are the corners of its box, an outline
    /// has none and moves as a whole.
    pub fn handles(&self) -> Vec<Point> {
        match (self.kind, self.points.as_slice()) {
            (Kind::Outline, _) => Vec::new(),
            (Kind::Ellipse, &[a, b]) => vec![a, (b.0, a.1), b, (a.0, b.1)],
            (_, points) => points.to_vec(),
        }
    }

    /// Puts handle `n` at `to`; an ellipse's box follows with the corner across staying.
    pub fn put(&mut self, n: usize, to: Point) {
        if self.kind == Kind::Ellipse && self.points.len() == 2 {
            match n {
                0 => self.points[0] = to,
                1 => {
                    self.points[1].0 = to.0;
                    self.points[0].1 = to.1;
                }
                2 => self.points[1] = to,
                _ => {
                    self.points[0].0 = to.0;
                    self.points[1].1 = to.1;
                }
            }
        } else if let Some(point) = self.points.get_mut(n) {
            *point = to;
        }
        self.stats = None;
    }

    /// The point across from handle `n`, which a straight line from it starts at.
    pub fn across(&self, n: usize) -> Option<Point> {
        let other = match (self.kind, n) {
            (Kind::Length | Kind::Lines | Kind::Arrow, 0) | (Kind::Angle, 0 | 2) => 1,
            (Kind::Length | Kind::Lines | Kind::Arrow, 1) => 0,
            (Kind::Lines, 2) => 3,
            (Kind::Lines, 3) => 2,
            _ => return None,
        };
        self.points.get(other).copied()
    }

    /// Moves the whole figure, held within a picture of `size`.
    pub fn shift(&mut self, (dx, dy): (f64, f64), (width, height): (f64, f64)) {
        let span = |of: fn(&Point) -> f64| {
            self.points
                .iter()
                .map(of)
                .fold((f64::MAX, f64::MIN), |(low, high), v| {
                    (low.min(v), high.max(v))
                })
        };
        let ((left, right), (top, bottom)) = (span(|p| p.0), span(|p| p.1));
        let dx = dx.clamp((-left).min(0.0), (width - right).max(0.0));
        let dy = dy.clamp((-top).min(0.0), (height - bottom).max(0.0));
        for (x, y) in &mut self.points {
            *x += dx;
            *y += dy;
        }
        self.stats = None;
    }

    /// Whether `point` is on it: within `slack` of one of its lines.
    pub fn touches(&self, point: Point, slack: f64) -> bool {
        self.lines().iter().any(|line| {
            line.windows(2)
                .any(|pair| from_line(point, pair[0], pair[1]) <= slack)
        })
    }

    /// The runs of pixels whose centres lie within it, in a picture `height` rows high: each a
    /// row, and its columns from one up to another.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped to the picture's rows and columns first"
    )]
    fn runs(&self, height: usize) -> Vec<(usize, usize, usize)> {
        // The columns whose centres lie between two places of a row.
        let columns = |from: f64, to: f64| {
            (
                (from - 0.5).ceil().max(0.0) as usize,
                ((to - 0.5).floor() + 1.0).max(0.0) as usize,
            )
        };
        let (top, bottom) = self
            .lines()
            .iter()
            .flatten()
            .fold((f64::MAX, 0.0_f64), |(top, bottom), p| {
                (top.min(p.1), bottom.max(p.1))
            });
        let rows = (top.max(0.0).floor() as usize)..((bottom.ceil() as usize).min(height));
        let mut runs = Vec::new();
        for row in rows {
            #[expect(clippy::cast_precision_loss, reason = "a row of a picture")]
            let y = row as f64 + 0.5;
            if self.kind == Kind::Ellipse {
                let ((cx, cy), (a, b)) = self.oval();
                let off = (y - cy) / b;
                if off.abs() < 1.0 {
                    let half = a * (1.0 - off * off).sqrt();
                    let (from, to) = columns(cx - half, cx + half);
                    runs.push((row, from, to));
                }
                continue;
            }
            for (left, right) in self.spans(y) {
                let (from, to) = columns(left, right);
                runs.push((row, from, to));
            }
        }
        runs.retain(|(_, from, to)| from < to);
        runs
    }

    /// Reads the values within it, where it is an area.
    pub fn read(&mut self, values: &Values, height: usize) {
        self.stats = (self.kind.is_area() && self.whole())
            .then(|| values.stats(self.runs(height).into_iter()))
            .flatten();
    }

    /// The angle it shows, in degrees, as the body has it where pixels are not square.
    fn degrees(&self, scale: &Scale) -> Option<f64> {
        let step = scale.at(&self.points);
        let way = |a: Point, b: Point| ((b.0 - a.0) * step.x, (b.1 - a.1) * step.y);
        let (u, v) = match (self.kind, self.points.as_slice()) {
            (Kind::Angle, &[a, corner, b]) => (way(corner, a), way(corner, b)),
            (Kind::Lines, &[a, b, c, d]) => (way(a, b), way(c, d)),
            _ => return None,
        };
        let cross = u.0 * v.1 - u.1 * v.0;
        let dot = u.0 * v.0 + u.1 * v.1;
        let angle = cross.abs().atan2(dot).to_degrees();
        // Two lines have no direction: the angle between them is the smaller one.
        Some(if self.kind == Kind::Lines {
            angle.min(180.0 - angle)
        } else {
            angle
        })
    }

    /// What stands beside it: the person's words, then what it measures.
    pub fn label(&self, scale: &Scale, unit: Unit, values: &str) -> String {
        let size = self.size_text(scale, unit, values);
        let words = wrapped(&self.words, LINE);
        match (words.is_empty(), size.is_empty()) {
            (true, _) => size,
            (_, true) => words,
            _ => format!("{words}\n{size}"),
        }
    }

    /// What it measures, in a line or two: the size, then what the pixels within come to.
    fn size_text(&self, scale: &Scale, unit: Unit, values: &str) -> String {
        let step = scale.at(&self.lines().concat());
        match self.kind {
            Kind::Arrow | Kind::Note => String::new(),
            Kind::Length => match self.points[..] {
                [a, b] => {
                    let length = ((b.0 - a.0) * step.x).hypot((b.1 - a.1) * step.y);
                    length_text(length, step.real, unit)
                }
                _ => String::new(),
            },
            Kind::Angle | Kind::Lines => self
                .degrees(scale)
                .map(|angle| format!("{angle:.1}°"))
                .unwrap_or_default(),
            Kind::Ellipse if self.points.len() < 2 => String::new(),
            // Its area comes once it is closed.
            Kind::Outline if self.area <= 0.0 => String::new(),
            Kind::Ellipse | Kind::Outline => {
                let mut text = area_text(self.pixels() * step.x * step.y, step.real, unit);
                if self.kind == Kind::Ellipse {
                    let (_, (a, b)) = self.oval();
                    text.push_str(&format!(
                        " ({} × {})",
                        length_text(2.0 * a * step.x, step.real, unit),
                        length_text(2.0 * b * step.y, step.real, unit)
                    ));
                }
                if let Some(stats) = self.stats {
                    let unit = if values.is_empty() {
                        String::new()
                    } else {
                        format!(" {values}")
                    };
                    text.push_str(&format!(
                        "\nMean {}{unit} ± {}, {} to {}",
                        short(stats.mean),
                        short(stats.spread),
                        short(stats.least),
                        short(stats.most)
                    ));
                }
                text
            }
        }
    }

    /// Its line in the text copied: what it is, then what it measures.
    pub fn sentence(&self, scale: &Scale, unit: Unit, values: &str) -> String {
        let what = match self.kind {
            Kind::Length => "Length",
            Kind::Angle => "Angle",
            Kind::Lines => "Angle between two lines",
            Kind::Ellipse | Kind::Outline => "Area",
            Kind::Arrow => "Arrow",
            Kind::Note => "Note",
        };
        let size = self.size_text(scale, unit, values).replace('\n', "; ");
        [what, &self.words, &size]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(": ")
    }

    /// Where its label goes: beside its last point, or under an area.
    pub fn label_place(&self) -> Option<Point> {
        let last = *self.points.last()?;
        Some(match self.kind {
            Kind::Arrow => self.points[0],
            Kind::Length => {
                // Beside the end further right, so the text runs away from the line.
                let first = self.points[0];
                if first.0 > last.0 { first } else { last }
            }
            Kind::Angle => *self.points.get(1).unwrap_or(&last),
            Kind::Lines if self.points.len() == 4 => middle(
                middle(self.points[0], self.points[1]),
                middle(self.points[2], self.points[3]),
            ),
            Kind::Lines | Kind::Note => last,
            Kind::Ellipse | Kind::Outline => {
                let bottom = self.points.iter().map(|p| p.1).fold(f64::MIN, f64::max);
                let left = self.points.iter().map(|p| p.0).fold(f64::MAX, f64::min);
                (left, bottom)
            }
        })
    }
}

/// The two short lines of an arrow's head at `tip`.
fn barbs(tail: Point, tip: Point) -> [Vec<Point>; 2] {
    let long = apart(tail, tip);
    let barb = (long * 0.06 + 6.0).min(long * 0.3);
    let back = (tail.1 - tip.1).atan2(tail.0 - tip.0);
    [-0.45_f64, 0.45].map(|aside| {
        let way = back + aside;
        vec![tip, (tip.0 + barb * way.cos(), tip.1 + barb * way.sin())]
    })
}

/// `text` in lines of at most `most` letters, broken between words.
pub(super) fn wrapped(text: &str, most: usize) -> String {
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

/// A dashed line, as the pieces it is drawn of.
fn dashes(a: Point, b: Point) -> Vec<Vec<Point>> {
    const DASHES: u32 = 12;
    let at = |n: u32| {
        let share = f64::from(n) / f64::from(2 * DASHES - 1);
        (a.0 + (b.0 - a.0) * share, a.1 + (b.1 - a.1) * share)
    };
    (0..DASHES)
        .map(|n| vec![at(2 * n), at(2 * n + 1)])
        .collect()
}

/// The last place on the way from `from`, within a picture of `size`, to `to` that is within it
/// too, so a line drawn straight stays straight at the edge.
pub fn held_within(from: Point, to: Point, (width, height): (f64, f64)) -> Point {
    // A line along the very edge lies a rounding beyond it, which the last step takes back.
    const ROUNDING: f64 = 1e-6;
    let share = |from: f64, to: f64, most: f64| {
        if (-ROUNDING..=most + ROUNDING).contains(&to) {
            1.0
        } else if to > most {
            (most - from) / (to - from)
        } else {
            from / (from - to)
        }
    };
    let by = share(from.0, to.0, width)
        .min(share(from.1, to.1, height))
        .clamp(0.0, 1.0);
    (
        (from.0 + (to.0 - from.0) * by).clamp(0.0, width),
        (from.1 + (to.1 - from.1) * by).clamp(0.0, height),
    )
}

/// `to` turned about `from` onto the nearest of the straight ways, across, down and the two
/// between, as far from it as it was along that way.
pub fn straight(from: Point, to: Point) -> Point {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let eighth = std::f64::consts::FRAC_PI_4;
    let way = (dy.atan2(dx) / eighth).round() * eighth;
    let along = dx * way.cos() + dy * way.sin();
    (from.0 + along * way.cos(), from.1 + along * way.sin())
}

#[cfg(test)]
mod tests {
    use super::super::scale::Source;
    use super::*;

    fn scale(x: f64, y: f64) -> Scale {
        Scale::whole((x, y), Source::File).unwrap()
    }

    #[test]
    fn an_arrow_and_a_note_say_what_was_written() {
        let mut arrow = Figure::new(Kind::Arrow, vec![(0.0, 0.0), (100.0, 0.0)]);
        assert!(arrow.whole() && !arrow.kind.measures());
        assert_eq!(arrow.label(&scale(1.0, 1.0), Unit::Millimetres, ""), "");
        let lines = arrow.lines();
        assert_eq!(lines.len(), 3, "the line and the two of its head");
        for barb in &lines[1..] {
            assert_eq!(barb[0], (100.0, 0.0));
            assert!(barb[1].0 < 100.0 && apart(barb[0], barb[1]) < 30.0);
        }
        assert_eq!(arrow.label_place(), Some((0.0, 0.0)));
        arrow.words = "a small shadow".into();
        let said = arrow.sentence(&scale(1.0, 1.0), Unit::Millimetres, "");
        assert_eq!(said, "Arrow: a small shadow");

        let mut line = Figure::new(Kind::Length, vec![(0.0, 0.0), (30.0, 40.0)]);
        line.words = "widest".into();
        let one = scale(1.0, 1.0);
        assert_eq!(line.label(&one, Unit::Millimetres, ""), "widest\n50.0 mm");
        let said = line.sentence(&one, Unit::Millimetres, "");
        assert_eq!(said, "Length: widest: 50.0 mm");

        let note = Figure::new(Kind::Note, vec![(5.0, 5.0)]);
        assert!(note.whole() && note.lines().is_empty());
        assert_eq!(note.handles(), [(5.0, 5.0)]);
        assert_eq!(wrapped("one two three", 7), "one two\nthree");
    }

    #[test]
    fn a_length_and_an_angle_follow_the_pixels_size() {
        let line = Figure::new(Kind::Length, vec![(0.0, 0.0), (30.0, 40.0)]);
        assert!(line.whole());
        assert_eq!(
            line.label(&scale(0.5, 0.5), Unit::Millimetres, ""),
            "25.0 mm"
        );
        // Pixels twice as high as wide: 30 across, 80 down.
        assert_eq!(
            line.label(&scale(1.0, 2.0), Unit::Centimetres, ""),
            "8.54 cm"
        );
        assert_eq!(
            line.label(&Scale::default(), Unit::Millimetres, ""),
            "50 px"
        );
        let corner = Figure::new(Kind::Angle, vec![(10.0, 0.0), (0.0, 0.0), (10.0, 10.0)]);
        assert_eq!(
            corner.label(&Scale::default(), Unit::Millimetres, ""),
            "45.0°"
        );
        assert_eq!(
            corner.label(&scale(1.0, 2.0), Unit::Millimetres, ""),
            "63.4°"
        );
        let wide = Figure::new(Kind::Angle, vec![(-10.0, 1.0), (0.0, 0.0), (10.0, 1.0)]);
        assert_eq!(
            wide.label(&Scale::default(), Unit::Millimetres, ""),
            "168.6°"
        );
    }

    #[test]
    fn two_lines_meet_at_the_smaller_angle_whichever_way_they_were_drawn() {
        let one = vec![(0.0, 0.0), (10.0, 0.0), (0.0, 20.0), (10.0, 25.0)];
        let mut other = one.clone();
        other.swap(2, 3);
        for points in [one, other] {
            let lines = Figure::new(Kind::Lines, points);
            assert_eq!(
                lines.label(&Scale::default(), Unit::Millimetres, ""),
                "26.6°"
            );
            assert!(lines.whole());
        }
        assert!(!Figure::new(Kind::Lines, vec![(0.0, 0.0), (10.0, 0.0)]).whole());
    }

    #[test]
    fn an_area_counts_its_pixels_and_their_values() {
        let mut square = Figure::new(
            Kind::Outline,
            vec![(1.0, 1.0), (5.0, 1.0), (5.0, 4.0), (1.0, 4.0)],
        );
        assert!(square.whole());
        // A frame of 8 by 6 pixels, each holding its column.
        let values = Values::wide(
            8,
            (0..48_u8).map(|n| f32::from(n % 8)).collect(),
            "HU".into(),
        );
        square.read(&values, 6);
        let stats = square.stats.unwrap();
        assert_eq!(stats.count, 12);
        assert!((stats.mean - 2.5).abs() < 1e-9);
        assert_eq!(
            square.label(&scale(2.0, 2.0), Unit::Millimetres, "HU"),
            "48.0 mm²\nMean 2.5 HU ± 1.12, 1 to 4"
        );
        assert_eq!(
            square.sentence(&scale(2.0, 2.0), Unit::Centimetres, "HU"),
            "Area: 0.48 cm²; Mean 2.5 HU ± 1.12, 1 to 4"
        );
        let mut oval = Figure::new(Kind::Ellipse, vec![(0.0, 0.0), (4.0, 4.0)]);
        oval.read(&values, 6);
        assert_eq!(oval.stats.unwrap().count, 12, "the corners stay out");
        assert_eq!(
            oval.label(&Scale::default(), Unit::Millimetres, "")
                .lines()
                .next(),
            Some("13 px² (4 px × 4 px)")
        );
        // Moving it takes the old values away.
        oval.shift((1.0, 1.0), (8.0, 6.0));
        assert_eq!(oval.stats, None);
    }

    #[test]
    fn an_outline_that_turns_back_counts_only_what_it_goes_round() {
        // A U: two arms with a gap between them.
        let u = Figure::new(
            Kind::Outline,
            vec![
                (0.0, 0.0),
                (2.0, 0.0),
                (2.0, 3.0),
                (4.0, 3.0),
                (4.0, 0.0),
                (6.0, 0.0),
                (6.0, 5.0),
                (0.0, 5.0),
            ],
        );
        assert_eq!(
            u.runs(10),
            vec![
                (0, 0, 2),
                (0, 4, 6),
                (1, 0, 2),
                (1, 4, 6),
                (2, 0, 2),
                (2, 4, 6),
                (3, 0, 6),
                (4, 0, 6)
            ]
        );
        assert_eq!(u.runs(1).len(), 2, "no row past the picture");
    }

    #[test]
    fn a_figure_moves_within_the_picture_and_its_corners_follow() {
        let mut oval = Figure::new(Kind::Ellipse, vec![(2.0, 2.0), (6.0, 4.0)]);
        assert_eq!(oval.handles()[1], (6.0, 2.0));
        oval.put(1, (8.0, 1.0));
        assert_eq!(oval.points, vec![(2.0, 1.0), (8.0, 4.0)]);
        oval.put(3, (0.0, 5.0));
        assert_eq!(oval.points, vec![(0.0, 1.0), (8.0, 5.0)]);
        oval.shift((50.0, -50.0), (10.0, 10.0));
        assert_eq!(oval.points, vec![(2.0, 0.0), (10.0, 4.0)]);
        let line = Figure::new(Kind::Length, vec![(0.0, 0.0), (10.0, 0.0)]);
        assert!(line.touches((5.0, 1.0), 2.0) && !line.touches((5.0, 3.0), 2.0));
        assert_eq!(line.across(1), Some((0.0, 0.0)));
    }

    #[test]
    fn an_outline_across_itself_counts_all_within_it_once() {
        // A circle of radius 30 drawn one and a quarter times round.
        let ring: Vec<Point> = (0..250)
            .map(|n| {
                let angle = f64::from(n) * std::f64::consts::TAU / 200.0;
                (50.0 + 30.0 * angle.cos(), 50.0 + 30.0 * angle.sin())
            })
            .collect();
        // Two triangles with one corner in common, drawn the opposite ways round.
        let eight = vec![(0.2, 0.0), (40.2, 40.0), (40.2, 0.0), (0.2, 40.0)];
        for (points, area) in [(ring, 2827.0), (eight, 800.0)] {
            let mut figure = Figure::new(Kind::Outline, points);
            assert!((figure.pixels() - area).abs() < 3.0, "{}", figure.pixels());
            assert!(figure.whole());
            figure.read(&Values::wide(100, vec![1.0; 10_000], String::new()), 100);
            #[expect(clippy::cast_precision_loss, reason = "a few thousand pixels")]
            let counted = figure.stats.unwrap().count as f64;
            assert!((counted - area).abs() < area * 0.03, "{counted}");
        }
    }

    #[test]
    fn a_straight_line_ends_at_the_picture_s_edge() {
        let size = (200.0, 70.0);
        let end = |to| held_within((0.0, 0.0), to, size);
        assert_eq!(end((80.0, 80.0)), (70.0, 70.0));
        assert_eq!(end((50.0, 0.0)), (50.0, 0.0));
        assert_eq!(held_within((10.0, 10.0), (-10.0, 30.0), size), (0.0, 20.0));
        assert_eq!(held_within((0.0, 5.0), (-9.0, 5.0), size), (0.0, 5.0));
        // Along the edge itself, which rounding puts a hair beyond it.
        let from = (180.0, 70.0);
        let along = held_within(from, straight(from, (20.0, 69.0)), size);
        assert!((along.0 - 20.0).abs() < 0.1 && along.1 <= 70.0, "{along:?}");
    }

    #[test]
    fn shift_draws_straight() {
        let near = |a: Point, b: Point| apart(a, b) < 1e-9;
        assert!(near(straight((0.0, 0.0), (10.0, 1.0)), (10.0, 0.0)));
        assert!(near(straight((0.0, 0.0), (-1.0, -9.0)), (0.0, -9.0)));
        assert!(near(straight((1.0, 1.0), (11.0, 9.0)), (10.0, 10.0)));
    }

    #[test]
    fn unfinished_figures_draw_and_label_without_a_panic() {
        for index in 0..7 {
            let kind = Kind::from_index(index).unwrap();
            for count in 0..5 {
                let points: Vec<Point> = (0..count)
                    .map(|n| (f64::from(n) * 3.0, f64::from(n * n)))
                    .collect();
                if kind.points().is_some_and(|most| points.len() > most) {
                    continue;
                }
                let mut figure = Figure::new(kind, points);
                figure.lines();
                figure.handles();
                figure.label_place();
                figure.label(&Scale::default(), Unit::Millimetres, "");
                figure.touches((1.0, 1.0), 1.0);
                figure.put(4, (0.0, 0.0));
                if figure.whole() {
                    figure.read(&Values::wide(4, vec![0.0; 16], String::new()), 4);
                }
            }
        }
        assert_eq!(Kind::from_index(7), None);
    }
}
