//! Lays one photo over another of the same thing, taken from a little elsewhere: by three points
//! marked in both, or by itself, by turning, sizing and moving one until the two agree best.
//! What is compared is how each spot differs from what is around it, so another light or
//! another camera does not matter.
use image::{DynamicImage, GrayImage, Rgba, RgbaImage, imageops};

/// A point of a photo, in its pixels.
pub type Point = (f64, f64);

/// Where a point of the first photo lies in the second: x = `a`·x + `b`·y + `c`, and
/// y = `d`·x + `e`·y + `f`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fit {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub e: f64,
    pub f: f64,
}

/// How the photos after the first are laid over it.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Align {
    /// Each as it is.
    #[default]
    No,
    /// By what they show.
    Itself,
    /// By three points of the first and where they lie in the second, each as a share of its
    /// photo's width and height.
    Points([Point; 3], [Point; 3]),
}

/// The longest side, in pixels, of the photos compared, from the first look to the last.
const LEVELS: [u32; 4] = [48, 96, 192, 384];
/// The turns, in degrees, and the sizes tried at first.
const TURNS: [f64; 13] = [
    0.0, -4.0, 4.0, -8.0, 8.0, -12.0, 12.0, -16.0, 16.0, -20.0, 20.0, -25.0, 25.0,
];
const SIZES: [f64; 7] = [1.0, 0.9, 1.1, 0.8, 1.25, 0.67, 1.5];
/// How many of the first look's best places are looked at closer.
const TRIED: usize = 6;
/// How well the two must agree, from -1 to 1, for the place to be believed; and how well for it
/// not to matter in how many parts of the photo they do. Unlike photos come to 0.57 at most and
/// the same thing taken from elsewhere to 0.66 at least, in the pictures this was tried on.
const AGREED: f64 = 0.5;
const SURELY_AGREED: f64 = 0.75;
/// The least share of the first photo the second must cover.
const COVERED: f64 = 0.3;
/// The first photo is looked at in so many parts across and down; the two must agree so well in
/// so great a share of those that show something, and that many must.
const PARTS: usize = 4;
const PART_AGREED: f64 = 0.3;
const PARTS_AGREED: f64 = 0.6;
const FEWEST_PARTS: usize = 4;
/// How firmly what is seen must hold the place in each way it could slip, turn or grow, as a
/// share of how firmly it does on the whole.
const FIRM: f64 = 0.02;
/// The second photo is made smaller before it is laid over where it is this many times larger.
const LARGER: f64 = 1.25;

impl Fit {
    pub fn at(&self, (x, y): Point) -> Point {
        (
            self.a.mul_add(x, self.b.mul_add(y, self.c)),
            self.d.mul_add(x, self.e.mul_add(y, self.f)),
        )
    }

    /// The fit that lays the three points `from` of the first photo on the three `to` of the
    /// second; none where they lie nearly on a line.
    pub fn by_points(from: [Point; 3], to: [Point; 3]) -> Option<Self> {
        let flat = |[p, q, r]: [Point; 3]| {
            let (u, v) = ((q.0 - p.0, q.1 - p.1), (r.0 - p.0, r.1 - p.1));
            let longest =
                u.0.hypot(u.1)
                    .max(v.0.hypot(v.1))
                    .max((v.0 - u.0).hypot(v.1 - u.1));
            // The height over the longest side, as a share of that side.
            let area = (u.0 * v.1 - u.1 * v.0).abs();
            longest < 1.0 || area <= longest * longest * 0.02
        };
        if flat(from) || flat(to) {
            return None;
        }
        let [p, q, r] = from;
        let (u, v) = ((q.0 - p.0, q.1 - p.1), (r.0 - p.0, r.1 - p.1));
        let whole = u.0 * v.1 - u.1 * v.0;
        let row = |p2: f64, q2: f64, r2: f64| {
            let (s, t) = (q2 - p2, r2 - p2);
            let along = (s * v.1 - t * u.1) / whole;
            let down = (t * u.0 - s * v.0) / whole;
            (along, down, p2 - along * p.0 - down * p.1)
        };
        let (a, b, c) = row(to[0].0, to[1].0, to[2].0);
        let (d, e, f) = row(to[0].1, to[1].1, to[2].1);
        // A mirrored photo is no other view of the same thing.
        (a * e - b * d > 0.0).then_some(Self { a, b, c, d, e, f })
    }

    /// A turn by `degrees` and a size of `size` around the middle of the first photo, that then
    /// lies `by` off the middle of the second.
    fn around(degrees: f64, size: f64, middle: Point, other: Point, by: Point) -> Self {
        let (sin, cos) = degrees.to_radians().sin_cos();
        let (a, d) = (size * cos, size * sin);
        Self {
            a,
            b: -d,
            c: other.0 + by.0 - a * middle.0 + d * middle.1,
            d,
            e: a,
            f: other.1 + by.1 - d * middle.0 - a * middle.1,
        }
    }

    /// The same fit for photos `first` and `second` times as wide and high. A pixel's place is
    /// its middle, half a pixel from its corner at every size.
    pub fn scaled(&self, first: Point, second: Point) -> Self {
        let corner = self.at((0.5 / first.0 - 0.5, 0.5 / first.1 - 0.5));
        Self {
            a: self.a * second.0 / first.0,
            b: self.b * second.0 / first.1,
            c: second.0.mul_add(corner.0 + 0.5, -0.5),
            d: self.d * second.1 / first.0,
            e: self.e * second.1 / first.1,
            f: second.1.mul_add(corner.1 + 0.5, -0.5),
        }
    }

    /// How many times larger the second photo shows things than the first.
    fn size(&self) -> f64 {
        (self.a * self.e - self.b * self.d).abs().sqrt()
    }
}

/// A photo made ready to compare: each spot by how it differs from what is around it.
struct Look {
    width: usize,
    height: usize,
    values: Vec<f64>,
}

impl Look {
    /// The photo made ready with a longest side of at most `side`, and what share of its width
    /// and height is left.
    fn of(photo: &GrayImage, side: u32) -> (Self, Point) {
        let longest = photo.width().max(photo.height()).max(1);
        let share = f64::from(side.min(longest)) / f64::from(longest);
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "at most the photo's own size"
        )]
        let sized = |long: u32| ((f64::from(long) * share).round() as u32).max(1);
        let small = imageops::resize(
            photo,
            sized(photo.width()),
            sized(photo.height()),
            imageops::FilterType::Triangle,
        );
        let (width, height) = (small.width() as usize, small.height() as usize);
        let plain: Vec<f64> = small.as_raw().iter().map(|&v| f64::from(v)).collect();
        let reach = (width.max(height) / 12).max(2);
        let around = blurred(&plain, width, height, reach);
        let squares: Vec<f64> = plain.iter().map(|v| v * v).collect();
        let squares = blurred(&squares, width, height, reach);
        let values = plain
            .iter()
            .zip(&around)
            .zip(&squares)
            .map(|((value, mean), square)| {
                // An even patch says nothing: its grain is not made into a picture.
                (value - mean) / (square - mean * mean).max(0.0).sqrt().max(6.0)
            })
            .collect();
        (
            Self {
                width,
                height,
                values,
            },
            (
                f64::from(small.width()) / f64::from(photo.width().max(1)),
                f64::from(small.height()) / f64::from(photo.height().max(1)),
            ),
        )
    }

    fn middle(&self) -> Point {
        (half(self.width), half(self.height))
    }

    /// The value at a place between the pixels, and how it changes across and down there.
    fn at(&self, (x, y): Point) -> Option<(f64, f64, f64)> {
        if !(x >= 0.0 && y >= 0.0) {
            return None;
        }
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "not below zero, and checked against the size"
        )]
        let (left, top) = (x as usize, y as usize);
        if left + 1 >= self.width || top + 1 >= self.height {
            return None;
        }
        let (u, v) = (x.fract(), y.fract());
        let row = top * self.width + left;
        let (p, q) = (self.values[row], self.values[row + 1]);
        let (r, s) = (
            self.values[row + self.width],
            self.values[row + self.width + 1],
        );
        let upper = (q - p).mul_add(u, p);
        let lower = (s - r).mul_add(u, r);
        Some((
            (lower - upper).mul_add(v, upper),
            (q - p).mul_add(1.0 - v, (s - r) * v),
            lower - upper,
        ))
    }
}

#[expect(clippy::cast_precision_loss, reason = "a photo's side in pixels")]
fn half(side: usize) -> f64 {
    (side as f64 - 1.0) / 2.0
}

/// The mean around each value, `reach` each way, by running sums.
fn blurred(values: &[f64], width: usize, height: usize, reach: usize) -> Vec<f64> {
    let mut across = vec![0.0; values.len()];
    let mut out = vec![0.0; values.len()];
    run(values, &mut across, (width, 1), (height, width), reach);
    run(&across, &mut out, (height, width), (width, 1), reach);
    out
}

/// The running mean along `count` values `step` apart, for each of `lines` lines `apart`.
#[expect(clippy::cast_precision_loss, reason = "a photo's side in pixels")]
fn run(
    from: &[f64],
    to: &mut [f64],
    (count, step): (usize, usize),
    (lines, apart): (usize, usize),
    reach: usize,
) {
    for line in 0..lines {
        let start = line * apart;
        let mut sum: f64 = (0..reach.min(count)).map(|n| from[start + n * step]).sum();
        let mut held = reach.min(count);
        for n in 0..count {
            if n + reach < count {
                sum += from[start + (n + reach) * step];
                held += 1;
            }
            if n > reach {
                sum -= from[start + (n - reach - 1) * step];
                held -= 1;
            }
            to[start + n * step] = sum / held.max(1) as f64;
        }
    }
}

/// What two looks have in common over some of their pixels.
#[derive(Clone, Copy, Default)]
struct Common {
    n: f64,
    a: f64,
    b: f64,
    aa: f64,
    bb: f64,
    ab: f64,
}

impl Common {
    fn add(&mut self, here: f64, there: f64) {
        self.n += 1.0;
        self.a += here;
        self.b += there;
        self.aa += here * here;
        self.bb += there * there;
        self.ab += here * there;
    }

    /// How much each of the two varies.
    fn varies(&self) -> (f64, f64) {
        let n = self.n.max(1.0);
        (
            self.aa / n - (self.a / n).powi(2),
            self.bb / n - (self.b / n).powi(2),
        )
    }

    /// How well they agree, from -1 to 1; none where one is even.
    fn agreed(&self) -> Option<f64> {
        let (first, second) = self.varies();
        let both = self.ab / self.n.max(1.0) - self.a * self.b / self.n.max(1.0).powi(2);
        (first > 1e-9 && second > 1e-9).then(|| both / (first * second).sqrt())
    }
}

/// How well the second look agrees with the first under `fit`, from -1 to 1, reading every
/// `step`th pixel; none where too little of the first is covered.
fn agreement(first: &Look, second: &Look, fit: &Fit, step: usize) -> Option<f64> {
    let mut of = 0.0;
    let mut common = Common::default();
    for y in (0..first.height).step_by(step) {
        for x in (0..first.width).step_by(step) {
            of += 1.0;
            #[expect(clippy::cast_precision_loss, reason = "a photo's side in pixels")]
            let Some((there, ..)) = second.at(fit.at((x as f64, y as f64))) else {
                continue;
            };
            common.add(first.values[y * first.width + x], there);
        }
    }
    if common.n < of * COVERED || common.n < 16.0 {
        return None;
    }
    common.agreed()
}

/// Whether the two looks agree under `fit` all over what both show, and not by one edge or spot
/// that many photos have.
fn all_over(first: &Look, second: &Look, fit: &Fit) -> bool {
    let mut parts = [Common::default(); PARTS * PARTS];
    for y in 0..first.height {
        for x in 0..first.width {
            #[expect(clippy::cast_precision_loss, reason = "a photo's side in pixels")]
            if let Some((there, ..)) = second.at(fit.at((x as f64, y as f64))) {
                let part = y * PARTS / first.height * PARTS + x * PARTS / first.width;
                parts[part].add(first.values[y * first.width + x], there);
            }
        }
    }
    #[expect(clippy::cast_precision_loss, reason = "a photo's side in pixels")]
    let whole = (first.width * first.height) as f64 / parts.len() as f64;
    let mut agreed = Vec::new();
    for part in parts.iter().filter(|part| part.n > whole / 2.0) {
        let (here, there) = part.varies();
        // A part that is even in both says nothing for or against.
        if here.max(there) > 0.1 {
            agreed.push(part.agreed().is_some_and(|agreed| agreed >= PART_AGREED));
        }
    }
    let good = agreed.iter().filter(|good| **good).count();
    #[expect(clippy::cast_precision_loss, reason = "at most the parts")]
    let share = good as f64 / agreed.len().max(1) as f64;
    good >= FEWEST_PARTS && share >= PARTS_AGREED
}

/// How the size, the turn and the two shifts of `fit` each change what is seen, against how far
/// off it is: four equations for what to change them by.
fn equations(first: &Look, second: &Look, fit: &Fit) -> [[f64; 5]; 4] {
    let middle = first.middle();
    let mut sums = [[0.0; 5]; 4];
    for y in 0..first.height {
        for x in 0..first.width {
            #[expect(clippy::cast_precision_loss, reason = "a photo's side in pixels")]
            let place = (x as f64, y as f64);
            let Some((there, across, down)) = second.at(fit.at(place)) else {
                continue;
            };
            let off = first.values[y * first.width + x] - there;
            let (u, v) = (place.0 - middle.0, place.1 - middle.1);
            let by = [
                across.mul_add(u, down * v),
                down.mul_add(u, -(across * v)),
                across,
                down,
            ];
            for (row, one) in sums.iter_mut().zip(by) {
                for (cell, other) in row.iter_mut().zip(by.into_iter().chain([off])) {
                    *cell += one * other;
                }
            }
        }
    }
    sums
}

/// How firmly what is seen holds `fit`, from 0 to 1, in the way it does least: along a horizon a
/// photo slips and on one round thing it turns without anything looking different.
fn firmness(first: &Look, second: &Look, fit: &Fit) -> f64 {
    let mut sums = equations(first, second, fit);
    // A turn or a size moves what lies halfway out as far as a shift of one pixel does.
    let middle = first.middle();
    let out = middle.0.hypot(middle.1).max(1.0) / 2.0;
    for (n, row) in sums.iter_mut().enumerate() {
        for (m, cell) in row.iter_mut().enumerate() {
            *cell /= [out, out, 1.0, 1.0][n] * [out, out, 1.0, 1.0, 1.0][m];
        }
    }
    let whole = (0..4).map(|n| sums[n][n]).sum::<f64>() / 4.0;
    let mut least = 1.0_f64;
    for n in 0..4 {
        // What is left of this one once the other three did all they can.
        for (m, row) in sums.iter_mut().enumerate() {
            row[4] = if m == n { 1.0 } else { 0.0 };
        }
        match solved(sums) {
            Some(alone) if alone[n] > 0.0 => least = least.min(1.0 / alone[n] / whole),
            _ => return 0.0,
        }
    }
    least
}

/// Moves `fit` step by step to where the two looks agree best nearby.
fn settle(first: &Look, second: &Look, mut fit: Fit) -> Fit {
    let middle = first.middle();
    let mut best = agreement(first, second, &fit, 1).unwrap_or(-1.0);
    for _ in 0..30 {
        let Some([size, turn, right, down]) = solved(equations(first, second, &fit)) else {
            break;
        };
        let next = Fit {
            a: fit.a + size,
            b: fit.b - turn,
            c: fit.c + right - size * middle.0 + turn * middle.1,
            d: fit.d + turn,
            e: fit.e + size,
            f: fit.f + down - turn * middle.0 - size * middle.1,
        };
        let Some(now) = agreement(first, second, &next, 1) else {
            break;
        };
        if now <= best + 1e-6 {
            break;
        }
        (fit, best) = (next, now);
    }
    fit
}

/// Four equations of four unknowns, each with what it comes to; none where they say too little.
fn solved(mut rows: [[f64; 5]; 4]) -> Option<[f64; 4]> {
    let largest = rows.iter().flatten().fold(0.0_f64, |m, v| m.max(v.abs()));
    for at in 0..4 {
        let best = (at..4).max_by(|&i, &j| rows[i][at].abs().total_cmp(&rows[j][at].abs()))?;
        rows.swap(at, best);
        let head = rows[at];
        if head[at].abs() <= largest * 1e-12 {
            return None;
        }
        for (n, row) in rows.iter_mut().enumerate() {
            if n != at {
                let times = row[at] / head[at];
                for (cell, above) in row.iter_mut().zip(head) {
                    *cell -= times * above;
                }
            }
        }
    }
    let mut out = [0.0; 4];
    for (n, value) in out.iter_mut().enumerate() {
        *value = rows[n][4] / rows[n][n];
    }
    out.iter().all(|value| value.is_finite()).then_some(out)
}

/// Finds by itself where the first photo's points lie in the second; `go_on` is asked between
/// the steps. `None` where the two do not agree well enough anywhere to be believed.
pub fn found(first: &DynamicImage, second: &DynamicImage, go_on: &dyn Fn() -> bool) -> Option<Fit> {
    let (first, second) = (first.to_luma8(), second.to_luma8());
    let look = |side| (Look::of(&first, side), Look::of(&second, side));
    let ((one, share), (two, other)) = look(LEVELS[0]);
    let mut places: Vec<(f64, Fit)> = Vec::new();
    #[expect(clippy::cast_possible_truncation, reason = "a third of 48 pixels")]
    let reach = (half(two.width.max(two.height)) * 0.6) as i32;
    // The second may show things as large as the first does in its own pixels, as a part cut out
    // of it, or as a share of the whole, as a smaller copy.
    let own = (other.0 / share.0 + other.1 / share.1) / 2.0;
    let mut sizes = SIZES.to_vec();
    for size in SIZES.map(|size| size * own) {
        if sizes.iter().all(|known| (known / size - 1.0).abs() > 0.04) {
            sizes.push(size);
        }
    }
    for size in sizes {
        for turn in TURNS {
            if !go_on() {
                return None;
            }
            // The best place of each turn and size: those beside it are the same one.
            let mut best: Option<(f64, Fit)> = None;
            for down in (-reach..=reach).step_by(2) {
                for right in (-reach..=reach).step_by(2) {
                    let by = (f64::from(right), f64::from(down));
                    let fit = Fit::around(turn, size, one.middle(), two.middle(), by);
                    if let Some(agreed) = agreement(&one, &two, &fit, 2)
                        && best.is_none_or(|(so_far, _)| agreed > so_far)
                    {
                        best = Some((agreed, fit));
                    }
                }
            }
            places.extend(best);
        }
    }
    places.sort_by(|a, b| b.0.total_cmp(&a.0));
    places.truncate(TRIED);
    let mut before = (share, other);
    let mut fits: Vec<Fit> = places
        .into_iter()
        .map(|(_, fit)| settle(&one, &two, fit))
        .collect();
    let (mut sure, mut firm) = (false, 1.0_f64);
    for side in &LEVELS[1..] {
        if !go_on() {
            return None;
        }
        let ((one, share), (two, other)) = look(*side);
        let mut closer: Vec<(f64, Fit)> = fits
            .iter()
            .map(|fit| fit.scaled(over(share, before.0), over(other, before.1)))
            .map(|fit| settle(&one, &two, fit))
            .filter_map(|fit| Some((agreement(&one, &two, &fit, 1)?, fit)))
            .collect();
        closer.sort_by(|a, b| b.0.total_cmp(&a.0));
        closer.truncate(2);
        let (agreed, fit) = closer.first()?;
        // Held at every size: the grain of a plain wall says no more than the wall.
        firm = firm.min(firmness(&one, &two, fit));
        sure = *agreed >= AGREED
            && firm >= FIRM
            && (*agreed >= SURELY_AGREED || all_over(&one, &two, fit));
        fits = closer.into_iter().map(|(_, fit)| fit).collect();
        before = (share, other);
    }
    let whole = (1.0, 1.0);
    sure.then(|| fits[0].scaled(over(whole, before.0), over(whole, before.1)))
}

/// How many times `one` is `other`, across and down.
fn over(one: Point, other: Point) -> Point {
    (one.0 / other.0, one.1 / other.1)
}

/// The second photo laid over the first, of the first's size: clear where it does not reach.
pub fn laid(second: &DynamicImage, fit: &Fit, (width, height): (u32, u32)) -> RgbaImage {
    let larger = fit.size();
    if larger > LARGER && second.width() > 1 && second.height() > 1 {
        // Picking single pixels of a much larger photo would make fine lines into patterns.
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "smaller than the photo"
        )]
        let less = |side: u32| ((f64::from(side) / larger).round() as u32).max(1);
        let (wide, high) = (less(second.width()), less(second.height()));
        let small = second.resize_exact(wide, high, imageops::FilterType::Triangle);
        let share = (
            f64::from(wide) / f64::from(second.width()),
            f64::from(high) / f64::from(second.height()),
        );
        return laid_as_large(&small, &fit.scaled((1.0, 1.0), share), (width, height));
    }
    laid_as_large(second, fit, (width, height))
}

/// Lays over a photo that shows things about as large as the first does.
fn laid_as_large(second: &DynamicImage, fit: &Fit, (width, height): (u32, u32)) -> RgbaImage {
    let from = second.to_rgba8();
    let (wide, high) = (f64::from(from.width()), f64::from(from.height()));
    RgbaImage::from_fn(width, height, |x, y| {
        let (u, v) = fit.at((f64::from(x), f64::from(y)));
        if u < -0.5 || v < -0.5 || u > wide - 0.5 || v > high - 0.5 {
            return Rgba([0; 4]);
        }
        let (u, v) = (u.clamp(0.0, wide - 1.0), v.clamp(0.0, high - 1.0));
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "held within the photo"
        )]
        let (left, top) = (u as u32, v as u32);
        let (right, below) = (
            (left + 1).min(from.width() - 1),
            (top + 1).min(from.height() - 1),
        );
        let (s, t) = (u.fract(), v.fract());
        let corners = [
            (from.get_pixel(left, top).0, (1.0 - s) * (1.0 - t)),
            (from.get_pixel(right, top).0, s * (1.0 - t)),
            (from.get_pixel(left, below).0, (1.0 - s) * t),
            (from.get_pixel(right, below).0, s * t),
        ];
        // Weighed by how solid each is, so a clear neighbour lends no colour.
        let solid: f64 = corners.iter().map(|(c, w)| f64::from(c[3]) * w).sum();
        let mut out = [0; 4];
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a mean of values of 0 to 255"
        )]
        {
            for (n, value) in out.iter_mut().enumerate().take(3) {
                let sum: f64 = corners
                    .iter()
                    .map(|(c, w)| f64::from(c[n]) * f64::from(c[3]) * w)
                    .sum();
                *value = (sum / solid.max(1e-9)).round() as u8;
            }
            out[3] = solid.round() as u8;
        }
        Rgba(out)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgb, RgbImage};

    /// Many discs of many colours, the same each time.
    fn scene(width: u32, height: u32) -> RgbImage {
        let mut seed = 12_345_u32;
        let mut next = |below: u32| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed % below
        };
        let mut picture = RgbImage::from_pixel(width, height, Rgb([120, 110, 100]));
        for _ in 0..60 {
            let (x, y, reach) = (next(width), next(height), 5 + next(width / 12));
            let colour = Rgb([next(256), next(256), next(256)].map(|v| u8::try_from(v).unwrap()));
            for at_y in y.saturating_sub(reach)..(y + reach).min(height) {
                for at_x in x.saturating_sub(reach)..(x + reach).min(width) {
                    let (dx, dy) = (at_x.abs_diff(x), at_y.abs_diff(y));
                    if dx * dx + dy * dy < reach * reach {
                        picture.put_pixel(at_x, at_y, colour);
                    }
                }
            }
        }
        picture
    }

    fn turned_back(fit: &Fit) -> Fit {
        let whole = fit.a * fit.e - fit.b * fit.d;
        Fit {
            a: fit.e / whole,
            b: -fit.b / whole,
            c: (fit.b * fit.f - fit.e * fit.c) / whole,
            d: -fit.d / whole,
            e: fit.a / whole,
            f: (fit.d * fit.c - fit.a * fit.f) / whole,
        }
    }

    /// The photo as another one shows it that `fit` leads to, in another light.
    fn seen(first: &RgbImage, fit: &Fit, size: (u32, u32)) -> DynamicImage {
        let mut second = laid(&first.clone().into(), &turned_back(fit), size);
        for (x, _, pixel) in second.enumerate_pixels_mut() {
            let light = 0.7 + 0.3 * f64::from(x) / f64::from(size.0);
            for value in &mut pixel.0[..3] {
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "at most 255"
                )]
                let lit = (f64::from(*value).mul_add(0.7, 30.0) * light) as u8;
                *value = lit;
            }
            pixel.0[3] = 255;
        }
        second.into()
    }

    #[test]
    fn a_photo_turned_sized_and_moved_is_found() {
        let first = scene(400, 300);
        let shown: DynamicImage = first.clone().into();
        for (degrees, size, by) in [
            (0.0, 1.0, (0.0, 0.0)),
            (7.0, 1.12, (20.0, -12.0)),
            (-13.0, 0.85, (-30.0, 15.0)),
        ] {
            let truth = Fit::around(degrees, size, (199.5, 149.5), (199.5, 149.5), by);
            let second = seen(&first, &truth, (400, 300));
            let fit = found(&shown, &second, &|| true).expect("they show the same");
            for point in [(100.0, 80.0), (300.0, 80.0), (200.0, 220.0)] {
                let (there, wanted) = (fit.at(point), truth.at(point));
                let off = (there.0 - wanted.0).hypot(there.1 - wanted.1);
                assert!(off < 1.5, "{degrees} degrees: {off} pixels off");
            }
        }
        let mut other = first;
        imageops::rotate180_in_place(&mut other);
        assert_eq!(
            found(&shown, &other.into(), &|| true),
            None,
            "another scene"
        );
        assert_eq!(found(&shown, &shown, &|| false), None, "stopped");
    }

    #[test]
    fn a_smaller_copy_is_found_and_plain_pictures_are_not() {
        let large = scene(800, 600);
        let small = imageops::resize(&large, 200, 150, imageops::FilterType::Triangle);
        let (large, small): (DynamicImage, DynamicImage) = (large.into(), small.into());
        for (first, second, times) in [(&large, &small, 0.25), (&small, &large, 4.0)] {
            let fit = found(first, second, &|| true).expect("they show the same");
            let point = (
                f64::from(first.width()) * 0.8,
                f64::from(first.height()) * 0.2,
            );
            let (there, wanted) = (
                fit.at(point),
                ((point.0 + 0.5) * times, (point.1 + 0.5) * times),
            );
            let off = (there.0 + 0.5 - wanted.0).hypot(there.1 + 0.5 - wanted.1);
            assert!(off < 1.0, "{times} times: {off} pixels off");
        }
        // One horizon agrees with every other, wherever along it.
        let horizon = |high: u32| -> DynamicImage {
            RgbImage::from_fn(400, 300, |x, y| {
                let grain = u8::try_from((x * 7 + y * 13) % 9).unwrap();
                Rgb(if y < high {
                    [200, 215, 240]
                } else {
                    [60, 90, 40 + grain]
                })
            })
            .into()
        };
        assert_eq!(found(&horizon(130), &horizon(170), &|| true), None);
    }

    #[test]
    fn a_much_larger_photo_is_made_smaller_before_it_is_laid() {
        let stripes = RgbImage::from_fn(800, 80, |x, _| Rgb([if x % 2 == 0 { 0 } else { 255 }; 3]));
        // Not a whole number of stripes to a pixel, which would hide it.
        let fit = Fit {
            a: 7.7,
            b: 0.0,
            c: 3.0,
            d: 0.0,
            e: 7.7,
            f: 3.0,
        };
        let over = laid(&stripes.into(), &fit, (100, 10));
        for x in 5..95 {
            let value = over.get_pixel(x, 5).0[0];
            assert!((96..=160).contains(&value), "{value} at {x}");
        }
    }

    #[test]
    fn three_points_lay_one_photo_over_the_other() {
        let from = [(0.0, 0.0), (10.0, 0.0), (0.0, 10.0)];
        let to = [(5.0, 5.0), (15.0, 6.0), (4.0, 15.0)];
        let fit = Fit::by_points(from, to).unwrap();
        for (from, to) in from.into_iter().zip(to) {
            let at = fit.at(from);
            assert!((at.0 - to.0).hypot(at.1 - to.1) < 1e-9);
        }
        let line = [(0.0, 0.0), (10.0, 0.0), (20.0, 0.1)];
        assert_eq!(Fit::by_points(line, to), None);
        let mirrored = [(5.0, 5.0), (4.0, 15.0), (15.0, 6.0)];
        assert_eq!(Fit::by_points(from, mirrored), None);
        // Photos twice as large meet at the same spots: the middle of pixel 10 is at 20.5.
        let large = fit.scaled((2.0, 2.0), (2.0, 2.0));
        let at = large.at((20.5, 0.5));
        assert!((at.0 - 30.5).hypot(at.1 - 12.5) < 1e-9);
    }

    #[test]
    fn a_photo_laid_over_another_is_clear_where_it_does_not_reach() {
        let second: DynamicImage = RgbImage::from_pixel(4, 4, Rgb([9, 8, 7])).into();
        let fit = Fit {
            a: 1.0,
            b: 0.0,
            c: -2.0,
            d: 0.0,
            e: 1.0,
            f: 0.0,
        };
        let over = laid(&second, &fit, (6, 4));
        assert_eq!(over.get_pixel(0, 0).0, [0; 4]);
        assert_eq!(over.get_pixel(3, 2).0, [9, 8, 7, 255]);
    }
}
