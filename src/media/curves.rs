//! Curves: a tone curve through up to sixteen points, smooth and without overshoot (a monotone
//! cubic, after Fritsch and Carlson), for red, green and blue together or one of them.
use image::DynamicImage;

/// The most points a curve holds, its two ends included.
pub const MAX_POINTS: usize = 16;

/// A curve: input value to output value at each point, in order of input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Curve {
    /// 0 red, green and blue together; 1 red, 2 green, 3 blue alone.
    pub channel: u8,
    points: [(u8, u8); MAX_POINTS],
    count: u8,
}

impl Default for Curve {
    fn default() -> Self {
        let mut points = [(0, 0); MAX_POINTS];
        points[1] = (255, 255);
        Self {
            channel: 0,
            points,
            count: 2,
        }
    }
}

impl Curve {
    /// A curve through `points`, sorted by input; of points with the same input the last
    /// counts; the `MAX_POINTS` lowest inputs are kept; two at least (the straight line
    /// otherwise).
    pub fn new(channel: u8, points: &[(u8, u8)]) -> Self {
        let mut sorted: Vec<(u8, u8)> = Vec::with_capacity(points.len());
        for &(x, y) in points {
            match sorted.iter_mut().find(|(px, _)| *px == x) {
                Some(point) => point.1 = y,
                None => sorted.push((x, y)),
            }
        }
        sorted.sort_by_key(|(x, _)| *x);
        sorted.truncate(MAX_POINTS);
        if sorted.len() < 2 {
            return Self {
                channel: channel.min(3),
                ..Self::default()
            };
        }
        let mut out = [(0, 0); MAX_POINTS];
        out[..sorted.len()].copy_from_slice(&sorted);
        Self {
            channel: channel.min(3),
            points: out,
            // At most MAX_POINTS, 16.
            count: sorted.len() as u8,
        }
    }

    /// The points in order of input.
    pub fn points(&self) -> &[(u8, u8)] {
        &self.points[..usize::from(self.count)]
    }

    /// True when the curve changes nothing.
    pub fn is_neutral(&self) -> bool {
        self.table()
            .iter()
            .enumerate()
            .all(|(x, &y)| usize::from(y) == x)
    }

    /// The output of every input value: flat before the first point and after the last, a
    /// monotone cubic between, so the curve never swings past its points.
    pub fn table(&self) -> [u8; 256] {
        let points: Vec<(f64, f64)> = self
            .points()
            .iter()
            .map(|&(x, y)| (f64::from(x), f64::from(y)))
            .collect();
        let n = points.len();
        let slopes: Vec<f64> = points
            .windows(2)
            .map(|w| (w[1].1 - w[0].1) / (w[1].0 - w[0].0).max(1e-9))
            .collect();
        let mut tangents = vec![0.0; n];
        tangents[0] = slopes[0];
        tangents[n - 1] = slopes[n - 2];
        for i in 1..n - 1 {
            tangents[i] = if slopes[i - 1] * slopes[i] <= 0.0 {
                0.0
            } else {
                (slopes[i - 1] + slopes[i]) / 2.0
            };
        }
        for (i, &slope) in slopes.iter().enumerate() {
            if slope == 0.0 {
                tangents[i] = 0.0;
                tangents[i + 1] = 0.0;
                continue;
            }
            let (a, b) = (tangents[i] / slope, tangents[i + 1] / slope);
            let length = a.hypot(b);
            if length > 3.0 {
                let t = 3.0 / length;
                tangents[i] = t * a * slope;
                tangents[i + 1] = t * b * slope;
            }
        }
        let mut table = [0_u8; 256];
        for (value, out) in table.iter_mut().enumerate() {
            let x = value as f64;
            let y = if x <= points[0].0 {
                points[0].1
            } else if x >= points[n - 1].0 {
                points[n - 1].1
            } else {
                let i = points.windows(2).position(|w| x <= w[1].0).unwrap_or(n - 2);
                let ((x0, y0), (x1, y1)) = (points[i], points[i + 1]);
                let h = x1 - x0;
                let t = (x - x0) / h;
                let (t2, t3) = (t * t, t * t * t);
                (2.0 * t3 - 3.0 * t2 + 1.0) * y0
                    + (t3 - 2.0 * t2 + t) * h * tangents[i]
                    + (-2.0 * t3 + 3.0 * t2) * y1
                    + (t3 - t2) * h * tangents[i + 1]
            };
            *out = y.round().clamp(0.0, 255.0) as u8;
        }
        table
    }

    /// The curve as an SVG path over a 256 by 256 square, y upwards, for the window to draw.
    pub fn path(&self) -> String {
        let table = self.table();
        let mut path = String::new();
        for (x, &y) in table
            .iter()
            .enumerate()
            .step_by(2)
            .chain(std::iter::once((255, &table[255])))
        {
            let command = if path.is_empty() { 'M' } else { 'L' };
            path.push_str(&format!("{command} {x} {} ", 255 - u16::from(y)));
        }
        path.trim_end().to_owned()
    }
}

/// Applies the curve to the channels it names; transparency stays.
pub fn curves(image: &DynamicImage, curve: Curve) -> DynamicImage {
    if curve.is_neutral() {
        return image.clone();
    }
    let table = curve.table();
    let named = |index: usize| curve.channel == 0 || usize::from(curve.channel) == index + 1;
    super::edit::map_colour(image, |rgb| {
        let mut out = rgb;
        for (index, value) in out.iter_mut().enumerate() {
            if named(index) {
                *value = table[usize::from(*value)];
            }
        }
        out
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_curve_passes_its_points_and_never_overshoots() {
        assert!(Curve::default().is_neutral());
        let lift = Curve::new(0, &[(0, 0), (128, 170), (255, 255)]);
        let table = lift.table();
        assert_eq!(table[128], 170);
        assert_eq!((table[0], table[255]), (0, 255));
        assert!(
            table.windows(2).all(|w| w[0] <= w[1]),
            "a rising curve keeps rising"
        );
        let s = Curve::new(0, &[(0, 0), (64, 40), (192, 215), (255, 255)]);
        assert!(s.table().windows(2).all(|w| w[0] <= w[1]));
        let flat_ends = Curve::new(0, &[(50, 20), (200, 230)]);
        assert_eq!((flat_ends.table()[0], flat_ends.table()[255]), (20, 230));
        let messy = Curve::new(9, &[(255, 255), (10, 10), (10, 30), (0, 0)]);
        assert_eq!(messy.channel, 3);
        assert_eq!(messy.points(), [(0, 0), (10, 30), (255, 255)]);
        let many: Vec<(u8, u8)> = (0..40).map(|i| (i * 6, i * 6)).collect();
        assert_eq!(Curve::new(0, &many).points().len(), MAX_POINTS);
        assert_eq!(Curve::new(0, &[(5, 5)]), Curve::default());
        assert!(lift.path().starts_with("M 0 255 L 2 "));
    }

    #[test]
    fn curves_change_the_named_channels() {
        let photo = DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
            1,
            1,
            image::Rgb([128, 128, 128]),
        ));
        let red = Curve::new(1, &[(0, 0), (128, 200), (255, 255)]);
        let done = curves(&photo, red).to_rgb8().get_pixel(0, 0).0;
        assert_eq!(done, [200, 128, 128]);
        assert_eq!(curves(&photo, Curve::default()), photo);
    }
}
