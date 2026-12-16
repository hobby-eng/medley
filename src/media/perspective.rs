//! Image → Scans → Correct perspective…: a page or a picture shot at a slant, marked by its four
//! corners, becomes a straight rectangle. The corners are kept in fractions of the photo they
//! were marked on, so the same step fits the full photo and its reduced preview.
use super::edit::{self, MAX_SIDE};
use image::DynamicImage;

/// Four corners, top left, top right, bottom right and bottom left, in fractions of the photo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quad {
    corners: [(f64, f64); 4],
}

impl Quad {
    /// The corners marked in pixels of a `width` × `height` photo; `None` when one lies outside
    /// it or they do not make a shape with four corners going round clockwise, so no side
    /// crosses another.
    pub fn from_pixels(points: [(u32, u32); 4], width: u32, height: u32) -> Option<Self> {
        if width == 0 || height == 0 || points.iter().any(|&(x, y)| x > width || y > height) {
            return None;
        }
        let (w, h) = (f64::from(width), f64::from(height));
        let corners = points.map(|(x, y)| (f64::from(x) / w, f64::from(y) / h));
        // Each turn at a corner goes the same way (clockwise on screen) and is not straight.
        let turns = (0..4).map(|i| {
            let (a, b, c) = (corners[i], corners[(i + 1) % 4], corners[(i + 2) % 4]);
            (b.0 - a.0) * (c.1 - b.1) - (b.1 - a.1) * (c.0 - b.0)
        });
        let convex = turns.into_iter().all(|turn| turn > 1e-6);
        convex.then_some(Self { corners })
    }

    /// The corners in pixels of a `width` × `height` photo.
    fn pixels(&self, width: u32, height: u32) -> [(f64, f64); 4] {
        self.corners
            .map(|(x, y)| (x * f64::from(width), y * f64::from(height)))
    }

    /// The size of the result for a `width` × `height` photo: the longer of each pair of
    /// opposite sides.
    pub fn size(&self, width: u32, height: u32) -> (u32, u32) {
        let [a, b, c, d] = self.pixels(width, height);
        let length = |p: (f64, f64), q: (f64, f64)| (p.0 - q.0).hypot(p.1 - q.1);
        let side =
            |one: f64, other: f64| one.max(other).round().clamp(1.0, f64::from(MAX_SIDE)) as u32;
        (
            side(length(a, b), length(d, c)),
            side(length(a, d), length(b, c)),
        )
    }
}

/// The marked shape of the photo stretched into a straight rectangle (`Quad::size`).
pub fn correct(image: &DynamicImage, quad: Quad) -> DynamicImage {
    let (width, height) = quad.size(image.width(), image.height());
    let to_photo = square_to_quad(quad.pixels(image.width(), image.height()));
    let (w, h) = (f64::from(width), f64::from(height));
    edit::remap(image, width, height, |x, y| to_photo(x / w, y / h))
}

/// The projective map from the unit square (0,0), (1,0), (1,1), (0,1) to the four corners in
/// that order (Heckbert's square-to-quadrilateral).
fn square_to_quad(corners: [(f64, f64); 4]) -> impl Fn(f64, f64) -> (f64, f64) {
    let [(x0, y0), (x1, y1), (x2, y2), (x3, y3)] = corners;
    let (dx1, dx2, dx3) = (x1 - x2, x3 - x2, x0 - x1 + x2 - x3);
    let (dy1, dy2, dy3) = (y1 - y2, y3 - y2, y0 - y1 + y2 - y3);
    let det = dx1 * dy2 - dx2 * dy1;
    let (g, h) = if det.abs() < 1e-12 || (dx3.abs() < 1e-12 && dy3.abs() < 1e-12) {
        (0.0, 0.0)
    } else {
        ((dx3 * dy2 - dx2 * dy3) / det, (dx1 * dy3 - dx3 * dy1) / det)
    };
    let (a, b, c) = (x1 - x0 + g * x1, x3 - x0 + h * x3, x0);
    let (d, e, f) = (y1 - y0 + g * y1, y3 - y0 + h * y3, y0);
    move |u, v| {
        let w = (g * u + h * v + 1.0).max(1e-9);
        ((a * u + b * v + c) / w, (d * u + e * v + f) / w)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_map_sends_the_square_s_corners_to_the_marked_ones() {
        let corners = [(10.0, 20.0), (90.0, 5.0), (100.0, 80.0), (0.0, 70.0)];
        let map = square_to_quad(corners);
        for ((u, v), (x, y)) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)]
            .iter()
            .zip(corners)
        {
            let (px, py) = map(*u, *v);
            assert!((px - x).abs() < 1e-9 && (py - y).abs() < 1e-9, "{u},{v}");
        }
    }

    #[test]
    fn only_four_corners_going_round_inside_the_photo_count() {
        let page = [(10, 10), (90, 5), (95, 70), (5, 75)];
        assert!(Quad::from_pixels(page, 100, 80).is_some());
        let crossed = [(10, 10), (95, 70), (90, 5), (5, 75)];
        assert!(Quad::from_pixels(crossed, 100, 80).is_none());
        let backwards = [(5, 75), (95, 70), (90, 5), (10, 10)];
        assert!(Quad::from_pixels(backwards, 100, 80).is_none());
        assert!(Quad::from_pixels([(0, 0), (101, 0), (100, 80), (0, 80)], 100, 80).is_none());
        let flat = [(0, 0), (50, 0), (100, 0), (0, 80)];
        assert!(
            Quad::from_pixels(flat, 100, 80).is_none(),
            "three in a line"
        );
    }

    #[test]
    fn a_slanted_page_comes_out_straight() {
        // A white page on black, its corners pulled in on the right as a photo at a slant.
        let corners = [(20, 10), (170, 30), (170, 90), (20, 110)];
        let photo = image::RgbImage::from_fn(200, 120, |x, y| {
            let inside = {
                let (x, y) = (f64::from(x) + 0.5, f64::from(y) + 0.5);
                let top = 10.0 + (x - 20.0) * 20.0 / 150.0;
                let bottom = 110.0 - (x - 20.0) * 20.0 / 150.0;
                (20.0..170.0).contains(&x) && y > top && y < bottom
            };
            image::Rgb(if inside { [255, 255, 255] } else { [0, 0, 0] })
        });
        let quad = Quad::from_pixels(corners, 200, 120).unwrap();
        let (width, height) = quad.size(200, 120);
        assert_eq!((width, height), (151, 100));
        let straight = correct(&DynamicImage::ImageRgb8(photo), quad).to_rgb8();
        assert_eq!((straight.width(), straight.height()), (width, height));
        // Away from the edges, all of it is page.
        for y in 3..height - 3 {
            for x in 3..width - 3 {
                assert!(straight.get_pixel(x, y).0[0] > 200, "{x},{y}");
            }
        }
        // The same step fits a half-size preview in proportion.
        assert_eq!(quad.size(100, 60), (76, 50));
    }
}
