//! A volume cut in three planes, from below, from the front and from the side, one slice thick
//! or thicker; and seen through as a whole, turned about its height. What lies in a thickness,
//! or behind the body's face, shows by its brightest value, its darkest, or the mean of all.
use super::body::{Body, Store};
use crate::media::contrast::Window;
use image::GrayImage;

/// The widest picture made of a plane, each way.
const SIDE: usize = 1024;
/// The most steps each way of the smaller volume that is seen through.
const THROUGH: usize = 224;
/// The most threads one picture is made on.
const THREADS: usize = 8;

/// A plane through the body. Its picture shows as radiologists have it: the patient's right at
/// the left of the picture, the head at the top, seen from the feet, the front, or the left.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Plane {
    Axial,
    Coronal,
    Sagittal,
}

/// Every plane, as the window orders them.
pub const PLANES: [Plane; 3] = [Plane::Axial, Plane::Coronal, Plane::Sagittal];

/// The ways of the body: to the left, the back and the head.
const LEFT: usize = 0;
const BACK: usize = 1;
const HEAD: usize = 2;

impl Plane {
    /// The ways that run to the right of its picture, down it and through it.
    fn ways(self) -> [usize; 3] {
        match self {
            Self::Axial => [LEFT, BACK, HEAD],
            Self::Coronal => [LEFT, HEAD, BACK],
            Self::Sagittal => [BACK, HEAD, LEFT],
        }
    }

    /// Where a place of a body of `steps` steps lies in its picture, in shares of it from the
    /// left and from the top.
    pub fn shows(self, steps: [usize; 3], place: [usize; 3]) -> (f32, f32) {
        let [right, down, _] = self.ways();
        #[expect(
            clippy::cast_precision_loss,
            reason = "a place among a few thousand steps"
        )]
        let share = |way: usize| (place[way] as f32 + 0.5) / steps[way].max(1) as f32;
        let from_top = share(down);
        let from_top = if down == HEAD {
            1.0 - from_top
        } else {
            from_top
        };
        (share(right), from_top)
    }

    /// The place under a point of its picture, given in such shares, in the slice of `place`.
    pub fn pointed(
        self,
        steps: [usize; 3],
        mut place: [usize; 3],
        (across, down): (f32, f32),
    ) -> [usize; 3] {
        let [right, below, _] = self.ways();
        let down = if below == HEAD { 1.0 - down } else { down };
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            clippy::cast_precision_loss,
            reason = "a place among a few thousand steps, never below the first"
        )]
        let step = |way: usize, share: f32| {
            ((share.clamp(0.0, 1.0) * steps[way] as f32) as usize).min(steps[way].saturating_sub(1))
        };
        place[right] = step(right, across);
        place[below] = step(below, down);
        place
    }

    /// The sides of the body at the left, the right, the top and the bottom of its picture.
    pub fn sides(self) -> [&'static str; 4] {
        match self {
            Self::Axial => ["R", "L", "A", "P"],
            Self::Coronal => ["R", "L", "S", "I"],
            Self::Sagittal => ["A", "P", "S", "I"],
        }
    }

    /// The way through it, along which its slices follow one another.
    pub fn through(self) -> usize {
        self.ways()[2]
    }
}

/// How the values that lie behind one another come together.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum How {
    #[default]
    Brightest,
    Darkest,
    Mean,
}

impl How {
    /// The window's choice: 1 the brightest, 2 the darkest, 3 the mean; `None` for one slice.
    pub fn from_index(index: i32) -> Option<Self> {
        match index {
            1 => Some(Self::Brightest),
            2 => Some(Self::Darkest),
            3 => Some(Self::Mean),
            _ => None,
        }
    }

    /// The way that brings out what shows as this one says, where the lowest value is the
    /// `light`est.
    fn meant(self, light: bool) -> Self {
        match self {
            Self::Brightest if light => Self::Darkest,
            Self::Darkest if light => Self::Brightest,
            how => how,
        }
    }
}

/// Values behind one another as they come together.
#[derive(Clone, Copy)]
struct Heap {
    value: f32,
    count: u32,
}

impl Heap {
    const EMPTY: Self = Self {
        value: f32::NAN,
        count: 0,
    };

    fn add(&mut self, value: f32, how: How) {
        if value.is_nan() {
            return;
        }
        if self.count == 0 {
            self.value = value;
        } else {
            match how {
                How::Brightest => self.value = self.value.max(value),
                How::Darkest => self.value = self.value.min(value),
                How::Mean => self.value += value,
            }
        }
        self.count += 1;
    }

    /// What they came to; no number where there was none.
    #[expect(clippy::cast_precision_loss, reason = "a count of slices")]
    fn come_to(self, how: How) -> f32 {
        if how == How::Mean && self.count > 0 {
            self.value / self.count as f32
        } else {
            self.value
        }
    }
}

/// A way of the body through the values as they are kept.
#[derive(Clone, Copy, Debug)]
struct Way {
    /// The steps along it, how far apart the values of one are kept, and how large it is.
    count: usize,
    stride: usize,
    against: bool,
    size: f64,
}

impl Way {
    /// How far into the values step `at` lies.
    fn at(&self, at: usize) -> usize {
        let at = at.min(self.count - 1);
        self.stride
            * if self.against {
                self.count - 1 - at
            } else {
                at
            }
    }
}

/// A picture's values, row after row.
struct Flat {
    width: usize,
    height: usize,
    values: Vec<f32>,
}

/// Makes `height` rows of `width` values, on as many threads as there are, by `row`, which
/// fills the row of a number.
fn rows(width: usize, height: usize, row: impl Fn(usize, &mut [f32]) + Sync) -> Flat {
    let mut values = vec![f32::NAN; width * height];
    let threads = std::thread::available_parallelism()
        .map_or(1, std::num::NonZero::get)
        .min(THREADS);
    let share = height.div_ceil(threads).max(1);
    if width > 0 {
        std::thread::scope(|scope| {
            for (part, values) in values.chunks_mut(width * share).enumerate() {
                let row = &row;
                scope.spawn(move || {
                    for (n, values) in values.chunks_mut(width).enumerate() {
                        row(part * share + n, values);
                    }
                });
            }
        });
    }
    Flat {
        width,
        height,
        values,
    }
}

impl Flat {
    /// The picture with its values as large each way, `(across, down)` being the size of one
    /// now, and no wider or higher than `SIDE`.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss,
        reason = "places in a picture of a few thousand values each way"
    )]
    fn squared(self, (across, down): (f64, f64)) -> Self {
        let (wide, high) = (self.width as f64 * across, self.height as f64 * down);
        let step = across.min(down).max(wide.max(high) / SIDE as f64);
        let width = ((wide / step).round() as usize).clamp(1, SIDE);
        let height = ((high / step).round() as usize).clamp(1, SIDE);
        if (width, height) == (self.width, self.height) {
            return self;
        }
        // Where the middle of a value of the picture made lies between two of this one.
        let between = |at: usize, made: usize, kept: usize| {
            let place =
                ((at as f64 + 0.5) * kept as f64 / made as f64 - 0.5).clamp(0.0, (kept - 1) as f64);
            let first = place.floor() as usize;
            (first, (first + 1).min(kept - 1), place.fract() as f32)
        };
        let columns: Vec<_> = (0..width)
            .map(|at| between(at, width, self.width))
            .collect();
        rows(width, height, |row, values| {
            let (top, bottom, down) = between(row, height, self.height);
            let line = |row: usize| &self.values[row * self.width..(row + 1) * self.width];
            let (top, bottom) = (line(top), line(bottom));
            for (value, &(left, right, across)) in values.iter_mut().zip(&columns) {
                let mix = |a: f32, b: f32, share: f32| {
                    // Beside no number, the number there is.
                    if a.is_nan() || share >= 1.0 {
                        b
                    } else if b.is_nan() {
                        a
                    } else {
                        a + (b - a) * share
                    }
                };
                *value = mix(
                    mix(top[left], top[right], across),
                    mix(bottom[left], bottom[right], across),
                    down,
                );
            }
        })
    }

    /// The picture, the values within `window` from black to white, or from white to black where
    /// the lowest is the `light`est, and no number black.
    fn shaded(&self, window: Window, light: bool) -> GrayImage {
        let (low, high) = window.ends();
        let shades = self
            .values
            .iter()
            .map(|&value| {
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "clamped to 0–255 first; no number becomes 0"
                )]
                let shade = ((f64::from(value) - low) / (high - low).max(f64::MIN_POSITIVE) * 255.0)
                    .clamp(0.0, 255.0)
                    .round() as u8;
                if light && !value.is_nan() {
                    255 - shade
                } else {
                    shade
                }
            })
            .collect();
        let side = |side: usize| u32::try_from(side).unwrap_or(0);
        GrayImage::from_raw(side(self.width), side(self.height), shades)
            .unwrap_or_else(|| GrayImage::new(1, 1))
    }
}

impl Body {
    /// The way of the body with this number.
    fn way(&self, way: usize) -> Way {
        let (axis, against) = self.laid[way];
        Way {
            count: self.size[axis],
            stride: self.size[..axis].iter().product(),
            against,
            size: self.axes.steps[axis],
        }
    }

    /// The place the planes first meet at: the slice that was chosen, at its middle.
    pub fn start(&self) -> [usize; 3] {
        [LEFT, BACK, HEAD].map(|way| {
            let (axis, against) = self.laid[way];
            let last = self.size[axis] - 1;
            match (axis, against) {
                (2, false) => self.chosen.min(last),
                (2, true) => last - self.chosen.min(last),
                _ => self.size[axis] / 2,
            }
        })
    }

    /// The steps towards the left, the back and the head.
    pub fn steps(&self) -> [usize; 3] {
        [LEFT, BACK, HEAD].map(|way| self.way(way).count)
    }

    /// How large a step is towards the left, the back and the head.
    pub fn sizes(&self) -> [f64; 3] {
        [LEFT, BACK, HEAD].map(|way| self.way(way).size)
    }

    /// The value at a place given in steps to the left, the back and the head.
    pub fn value(&self, place: [usize; 3]) -> f32 {
        let at = place
            .iter()
            .enumerate()
            .map(|(way, &at)| self.way(way).at(at))
            .sum();
        self.store.get(at)
    }

    /// The slices around slice `at` of a plane that a thickness in millimetres takes in.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss,
        reason = "a number of slices"
    )]
    fn taken_in(&self, plane: Plane, at: usize, thickness: f64) -> std::ops::RangeInclusive<usize> {
        let way = self.way(plane.through());
        let at = at.min(way.count - 1);
        let around = (thickness / way.size / 2.0)
            .round()
            .clamp(0.0, way.count as f64) as usize;
        at.saturating_sub(around)..=(at + around).min(way.count - 1)
    }

    /// The picture of slice `at` of a plane, or of what lies within `thick`, a way to bring it
    /// together and its millimetres.
    pub fn plane(
        &self,
        plane: Plane,
        at: usize,
        thick: Option<(How, f64)>,
        window: Window,
    ) -> GrayImage {
        let [right, down, through] = plane.ways().map(|way| self.way(way));
        let (how, thickness) = thick.unwrap_or((How::Brightest, 0.0));
        let how = how.meant(self.light);
        let slices = self.taken_in(plane, at, thickness);
        let head_up = plane.ways()[1] == HEAD;
        let row_at = |row: usize| down.at(if head_up { down.count - 1 - row } else { row });
        let flat = rows(right.count, down.count, |row, values| {
            let mut heaps = vec![Heap::EMPTY; right.count];
            for slice in slices.clone() {
                let from = row_at(row) + through.at(slice);
                for (column, heap) in heaps.iter_mut().enumerate() {
                    heap.add(self.store.get(from + right.at(column)), how);
                }
            }
            for (value, heap) in values.iter_mut().zip(heaps) {
                *value = heap.come_to(how);
            }
        });
        flat.squared((right.size, down.size))
            .shaded(window, self.light)
    }
}

/// The body made small and as large each way, to be seen through from any side.
pub struct Through {
    how: How,
    /// Steps to the left, the back and the head.
    size: [usize; 3],
    store: Store,
    light: bool,
    /// The values seen from the front go from this one to that one, but for the few brightest
    /// and darkest.
    window: Window,
}

impl Through {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss,
        reason = "places among a few hundred steps each way"
    )]
    pub fn of(body: &Body, how: How) -> Self {
        let highest = how.meant(body.light);
        let ways = [LEFT, BACK, HEAD].map(|way| body.way(way));
        let long = ways.map(|way| way.count as f64 * way.size);
        let finest = ways.iter().map(|way| way.size).fold(f64::MAX, f64::min);
        let step = finest.max(long.iter().copied().fold(0.0, f64::max) / THROUGH as f64);
        let size = long.map(|long| ((long / step).round() as usize).clamp(1, THROUGH));
        // The steps of the body that each step of this one takes in.
        let taken = |way: usize, at: usize| {
            let share = ways[way].count as f64 / size[way] as f64;
            let from = (at as f64 * share).floor() as usize;
            let to = (((at + 1) as f64 * share).ceil() as usize).min(ways[way].count);
            from.min(to - 1)..to
        };
        let flat = rows(size[0], size[1] * size[2], |row, values| {
            let (back, head) = (row % size[1], row / size[1]);
            for (left, value) in values.iter_mut().enumerate() {
                let mut heap = Heap::EMPTY;
                for head in taken(HEAD, head) {
                    for back in taken(BACK, back) {
                        let from = ways[HEAD].at(head) + ways[BACK].at(back);
                        for left in taken(LEFT, left) {
                            heap.add(body.store.get(from + ways[LEFT].at(left)), highest);
                        }
                    }
                }
                *value = heap.come_to(highest);
            }
        });
        let mut through = Self {
            how,
            size,
            store: Store::Wide(flat.values),
            light: body.light,
            window: Window::between(0.0, 1.0),
        };
        let mut seen: Vec<f32> = through
            .seen(0.0)
            .values
            .into_iter()
            .filter(|value| value.is_finite())
            .collect();
        if !seen.is_empty() {
            let mut at = |share: f64| {
                let place = ((seen.len() - 1) as f64 * share).round() as usize;
                f64::from(*seen.select_nth_unstable_by(place, f32::total_cmp).1)
            };
            // What is empty around the body is most of the picture, and dark.
            through.window = Window::over(if body.light {
                (at(0.002), at(0.95))
            } else {
                (at(0.05), at(0.998))
            });
        }
        through
    }

    pub fn how(&self) -> How {
        self.how
    }

    /// What is seen from the front with the body turned by `angle` degrees about its height,
    /// its left side coming to the front.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss,
        reason = "places among a few hundred steps each way"
    )]
    fn seen(&self, angle: f64) -> Flat {
        let [wide, deep, high] = self.size;
        // As wide as the body is across at any angle, so it stays its size as it turns; and
        // odd or even with it, so from the front each line of sight goes through the middle of
        // the values, not between them.
        let width = ((wide * wide + deep * deep) as f64).sqrt().ceil() as usize;
        let width = width + (width + wide) % 2;
        let (sin, cos) = angle.to_radians().sin_cos();
        // Where each line of sight meets the body, the same at every height: the place among
        // the values of a slice and how much of each of four neighbours it takes.
        let meets = |column: usize| -> Vec<(usize, [f32; 4])> {
            let across = column as f64 + 0.5 - width as f64 / 2.0;
            // Two looks at each step, so a small bright thing is not missed between them.
            (0..=2 * width)
                .filter_map(|look| {
                    let ahead = (look as f64 - width as f64) / 2.0;
                    let left = across * cos - ahead * sin + wide as f64 / 2.0 - 0.5;
                    let back = across * sin + ahead * cos + deep as f64 / 2.0 - 0.5;
                    let within =
                        |place: f64, count: usize| place > -0.5 && place < count as f64 - 0.5;
                    if !(within(left, wide) && within(back, deep)) {
                        return None;
                    }
                    let split = |place: f64, count: usize| {
                        let place = place.clamp(0.0, (count - 1) as f64);
                        let first = (place.floor() as usize).min(count.saturating_sub(2));
                        (first, (place - first as f64) as f32)
                    };
                    let ((left, a), (back, b)) = (split(left, wide), split(back, deep));
                    Some((
                        back * wide + left,
                        [(1.0 - a) * (1.0 - b), a * (1.0 - b), (1.0 - a) * b, a * b],
                    ))
                })
                .collect()
        };
        let lines: Vec<_> = (0..width).map(meets).collect();
        let how = self.how.meant(self.light);
        // The places of the four neighbours, none past the last of a volume one step thin.
        let (right, below) = (usize::from(wide > 1), if deep > 1 { wide } else { 0 });
        rows(width, high, |row, values| {
            let slice = (high - 1 - row) * wide * deep;
            for (value, line) in values.iter_mut().zip(&lines) {
                let mut heap = Heap::EMPTY;
                for &(at, shares) in line {
                    let at = slice + at;
                    let mixed: f32 = [at, at + right, at + below, at + below + right]
                        .iter()
                        .zip(shares)
                        // A neighbour that takes no part may be no number.
                        .filter(|(_, share)| *share > 0.0)
                        .map(|(&at, share)| self.store.get(at) * share)
                        .sum();
                    heap.add(mixed, how);
                }
                *value = heap.come_to(how);
            }
        })
    }

    /// The picture of it turned by `angle` degrees, in the window `asked`, else in one of its
    /// own.
    pub fn picture(&self, angle: f64, asked: Option<Window>) -> GrayImage {
        self.seen(angle)
            .shaded(asked.unwrap_or(self.window), self.light)
    }
}

/// Pictures laid out in two rows of two on black, each in the middle of its place.
pub fn sheet(pictures: [&GrayImage; 4]) -> GrayImage {
    const GAP: u32 = 8;
    let sizes = pictures.map(GrayImage::dimensions);
    let columns = [sizes[0].0.max(sizes[2].0), sizes[1].0.max(sizes[3].0)];
    let rows = [sizes[0].1.max(sizes[1].1), sizes[2].1.max(sizes[3].1)];
    let mut sheet = GrayImage::new(columns[0] + GAP + columns[1], rows[0] + GAP + rows[1]);
    for (n, (picture, (width, height))) in pictures.into_iter().zip(sizes).enumerate() {
        let (column, row) = (n % 2, n / 2);
        let left = if column == 0 { 0 } else { columns[0] + GAP };
        let top = if row == 0 { 0 } else { rows[0] + GAP };
        image::imageops::replace(
            &mut sheet,
            picture,
            i64::from(left + (columns[column] - width) / 2),
            i64::from(top + (rows[row] - height) / 2),
        );
    }
    sheet
}

#[cfg(test)]
mod tests {
    use super::super::body::tests::of;
    use super::*;

    /// Values as they are: 0 black, 100 white.
    const WINDOW: Window = Window {
        centre: 50.0,
        width: 100.0,
    };

    #[test]
    fn what_shows_brightest_is_the_lowest_where_that_is_the_lightest() {
        // One low value in the middle of high ones, which is white in such a file.
        let mut body = of([9, 9, 9], [1.0; 3], |x, y, z| {
            if (x, y, z) == (4, 4, 4) { 0 } else { 1000 }
        });
        body.light = true;
        let through = Through::of(&body, How::Brightest);
        let flat = through.seen(0.0);
        let lowest = flat.values.iter().copied().fold(f32::MAX, f32::min);
        assert_eq!(lowest, 0.0, "seen through");
        let all = Some((How::Brightest, 100.0));
        let window = Window::between(0.0, 1000.0);
        let shades = body.plane(Plane::Axial, 4, all, window);
        assert_eq!(shades.pixels().map(|p| p.0[0]).max(), Some(255));
        let dark = body.plane(Plane::Axial, 4, Some((How::Darkest, 100.0)), window);
        assert_eq!(dark.pixels().map(|p| p.0[0]).max(), Some(0));
    }

    #[test]
    fn each_plane_shows_its_side_of_the_body() {
        // One bright value near the left, the front and the head of 4 × 3 × 5 values.
        let body = of([4, 3, 5], [1.0; 3], |x, y, z| {
            if (x, y, z) == (3, 0, 4) { 100 } else { 0 }
        });
        assert_eq!(body.steps(), [4, 3, 5]);
        let bright = |plane: Plane, at: usize| {
            let picture = body.plane(plane, at, None, WINDOW);
            let found = picture
                .enumerate_pixels()
                .find(|(_, _, pixel)| pixel.0 == [255])
                .map(|(x, y, _)| (x, y));
            (picture.dimensions(), found)
        };
        // The patient's left at the right of the picture, the front at the top.
        assert_eq!(bright(Plane::Axial, 4), ((4, 3), Some((3, 0))));
        assert_eq!(bright(Plane::Axial, 3), ((4, 3), None));
        // The head at the top.
        assert_eq!(bright(Plane::Coronal, 0), ((4, 5), Some((3, 0))));
        // The front at the left of the picture.
        assert_eq!(bright(Plane::Sagittal, 3), ((3, 5), Some((0, 0))));
        assert_eq!(body.value([3, 0, 4]), 100.0);
        assert_eq!(body.value([0, 0, 4]), 0.0);
    }

    #[test]
    fn a_point_of_a_picture_is_the_place_it_shows() {
        let steps = [4, 3, 5];
        for plane in PLANES {
            for place in [[0, 0, 0], [3, 0, 4], [1, 2, 3]] {
                let shown = plane.shows(steps, place);
                assert_eq!(plane.pointed(steps, place, shown), place, "{plane:?}");
            }
        }
        // The head is at the top; past an edge is the edge.
        let (across, down) = Plane::Coronal.shows(steps, [0, 0, 4]);
        assert!((across - 0.125).abs() < 1e-6 && (down - 0.1).abs() < 1e-6);
        assert_eq!(
            Plane::Sagittal.pointed(steps, [2, 0, 0], (7.0, -1.0)),
            [2, 2, 4]
        );
    }

    #[test]
    fn the_planes_meet_at_the_slice_chosen() {
        let mut body = of([4, 3, 5], [1.0; 3], |_, _, _| 0);
        body.chosen = 1;
        assert_eq!(body.start(), [2, 1, 1]);
        // Slices from the front to the back, kept from the back on.
        body.laid = [(0, false), (2, true), (1, false)];
        assert_eq!(body.start(), [2, 3, 1]);
    }

    #[test]
    fn four_pictures_make_one_sheet() {
        let of = |width, height, shade| GrayImage::from_pixel(width, height, image::Luma([shade]));
        let made = sheet([&of(4, 2, 1), &of(2, 2, 2), &of(2, 6, 3), &of(2, 4, 4)]);
        assert_eq!(made.dimensions(), (4 + 8 + 2, 2 + 8 + 6));
        let at = |x, y| made.get_pixel(x, y).0[0];
        assert_eq!((at(0, 0), at(12, 0)), (1, 2));
        assert_eq!((at(0, 10), at(1, 10), at(12, 10), at(12, 11)), (0, 3, 0, 4));
    }

    #[test]
    fn a_volume_kept_the_other_way_round_shows_the_same() {
        // The same body with its rows to the right and its slices to the feet.
        let mut body = of([4, 3, 5], [1.0; 3], |x, y, z| {
            if (x, y, z) == (0, 0, 0) { 100 } else { 0 }
        });
        body.laid = [(0, true), (1, false), (2, true)];
        let picture = body.plane(Plane::Coronal, 0, None, WINDOW);
        assert_eq!(picture.get_pixel(3, 0).0, [255]);
        assert_eq!(body.value([3, 0, 4]), 100.0);
    }

    #[test]
    fn slices_far_apart_are_shown_to_scale() {
        let body = of([4, 4, 3], [0.5, 0.5, 2.0], |_, _, z| {
            i16::try_from(z * 50).unwrap()
        });
        let picture = body.plane(Plane::Sagittal, 1, None, WINDOW);
        assert_eq!(picture.dimensions(), (4, 12), "2 mm by 6 mm");
        let column: Vec<u8> = (0..12).map(|y| picture.get_pixel(0, y).0[0]).collect();
        assert!(column.is_sorted_by(|a, b| a >= b), "{column:?}");
        assert_eq!((column[0], column[11]), (255, 0));
        assert!(column[4] > 128 && column[4] < 255, "between two slices");
    }

    #[test]
    fn a_thickness_brings_slices_together() {
        let body = of([2, 2, 5], [1.0; 3], |_, _, z| [10, 20, 90, 30, 40][z]);
        let shade = |thick| body.plane(Plane::Axial, 2, thick, WINDOW).get_pixel(0, 0).0[0];
        let level = |value: f64| {
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "0 to 255"
            )]
            let level = (value / 100.0 * 255.0).round() as u8;
            level
        };
        assert_eq!(shade(None), level(90.0));
        assert_eq!(shade(Some((How::Darkest, 2.0))), level(20.0));
        assert_eq!(shade(Some((How::Darkest, 1000.0))), level(10.0));
        assert_eq!(shade(Some((How::Mean, 1000.0))), level(38.0));
        assert_eq!(shade(Some((How::Brightest, 1000.0))), level(90.0));
    }

    #[test]
    fn the_whole_body_is_seen_through_from_any_side() {
        // A bright rod at the left, in the middle from front to back, the whole height.
        let body = of([21, 21, 6], [1.0, 1.0, 2.0], |x, y, _| {
            if (x, y) == (18, 10) { 100 } else { 0 }
        });
        let through = Through::of(&body, How::Brightest);
        assert_eq!(through.size, [21, 21, 12]);
        let brightest = |angle: f64| {
            let picture = through.picture(angle, Some(WINDOW));
            assert_eq!(picture.dimensions(), (31, 12));
            (0..31)
                .max_by_key(|&x| picture.get_pixel(x, 5).0[0])
                .map(|x| (x, picture.get_pixel(x, 5).0[0]))
                .unwrap()
        };
        // Eight steps left of the middle: at the right of the picture from the front, at the
        // left from behind, and in the middle from either side.
        assert_eq!(brightest(0.0), (23, 255));
        assert_eq!(brightest(180.0).0, 7);
        assert_eq!(brightest(90.0).0, 15);
        assert_eq!(brightest(270.0).0, 15);
        assert!(
            brightest(33.0).1 > 100,
            "blurred between a few values at most"
        );
        let dark = Through::of(&body, How::Darkest);
        assert!(
            dark.picture(0.0, Some(WINDOW))
                .pixels()
                .all(|pixel| pixel.0 == [0])
        );
        // One step thin either way still shows.
        let thin = of([2, 2, 2], [1.0, 100.0, 1.0], |_, _, _| 100);
        for angle in [0.0, 33.0, 90.0] {
            Through::of(&thin, How::Mean).picture(angle, None);
        }
    }
}
