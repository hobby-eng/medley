//! Compare's view saved as it shows: each photo cut and scaled to its pane as its zoom and place
//! show it, the panes side by side or one above the other with the gap between them, or the
//! slider's two parts with its line, at the detail of the pane that shows the most of its photo,
//! within `MOST` pixels in all.
use image::{DynamicImage, Rgba, RgbaImage, imageops};

/// How one photo shows: its pane's size on screen, and the zoom over the fitted size around the
/// photo's point `cx`, `cy` (fractions of the photo), which sits at the pane's centre.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pane {
    pub width: f64,
    pub height: f64,
    pub zoom: f64,
    pub cx: f64,
    pub cy: f64,
}

/// How the panes lie: in a row or a column with a gap in screen pixels between them, or the
/// first two under one pane, divided at `split` (a fraction of the width) by a line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Layout {
    Row { gap: f64 },
    Column { gap: f64 },
    Slider { split: f64 },
}

/// The height of a pane's caption row with the space above it, which Compare shows below each
/// photo and a saved view leaves out: 20 and 6 pixels in `ui/compare.slint`, kept alike.
pub const CAPTION: f64 = 26.0;

/// The panes of Compare's `mode` (0 side by side, 1 one above the other, 2 the slider) for
/// `views.len()` photos in a room of `width` × `height` screen pixels, as compare.slint lays them
/// out: two photos share the room at `share`, more take equal parts, `gap` pixels apart; each
/// pane's photo area leaves out its caption row. The views give each photo's zoom and point.
pub fn panes(
    mode: i32,
    (width, height): (f64, f64),
    share: f64,
    gap: f64,
    split: f64,
    views: &[(f64, f64, f64)],
) -> (Vec<Pane>, Layout) {
    let count = views.len();
    let between = f64::from(u32::try_from(count.saturating_sub(1)).unwrap_or(0));
    let parts = f64::from(u32::try_from(count.max(1)).unwrap_or(1));
    let long = if mode == 0 { width } else { height };
    let free = (long - gap * between).max(1.0);
    let size = |i: usize| match count {
        2 if i == 0 => free * share,
        2 => free * (1.0 - share),
        _ => free / parts,
    };
    let pane = |i: usize, w: f64, h: f64| {
        let (zoom, cx, cy) = views[i];
        Pane {
            width: w.max(1.0),
            height: (h - CAPTION).max(1.0),
            zoom,
            cx,
            cy,
        }
    };
    match mode {
        0 => (
            (0..count).map(|i| pane(i, size(i), height)).collect(),
            Layout::Row { gap },
        ),
        1 => (
            (0..count).map(|i| pane(i, width, size(i))).collect(),
            Layout::Column { gap },
        ),
        _ => (
            (0..count.min(2)).map(|i| pane(i, width, height)).collect(),
            Layout::Slider { split },
        ),
    }
}

/// The most pixels a saved view holds.
const MOST: f64 = 40_000_000.0;
/// What lies around photos that do not fill their pane.
const BACKGROUND: Rgba<u8> = Rgba([255, 255, 255, 255]);
/// The slider's line, two screen pixels wide.
const LINE: Rgba<u8> = Rgba([255, 255, 255, 255]);

/// Screen pixels per photo pixel in a pane, for a photo of `size`.
fn screen_per_pixel((w, h): (u32, u32), pane: &Pane) -> f64 {
    let fit = (pane.width / f64::from(w.max(1))).min(pane.height / f64::from(h.max(1)));
    fit * pane.zoom.max(1.0)
}

/// Output pixels per photo pixel past which a photo is drawn as square pixels, as the screen
/// shows a photo zoomed past twice its size; below it the photo is scaled smoothly.
const SQUARE: f64 = 2.0;

/// How a photo goes into its pane at a scale: the part of it inside the pane, in its own
/// pixels, the output pixels per photo pixel, and where that part's corner lies in the pane's
/// output pixels.
#[derive(Debug, PartialEq)]
struct Plan {
    part: (u32, u32, u32, u32),
    step: f64,
    corner: (f64, f64),
}

impl Plan {
    fn new((w, h): (u32, u32), pane: &Pane, scale: f64) -> Option<Self> {
        let k = screen_per_pixel((w, h), pane);
        let (w, h) = (f64::from(w), f64::from(h));
        let x0 = pane.width / 2.0 - pane.cx.clamp(0.0, 1.0) * w * k;
        let y0 = pane.height / 2.0 - pane.cy.clamp(0.0, 1.0) * h * k;
        let sx0 = ((-x0).max(0.0) / k).floor().clamp(0.0, w);
        let sy0 = ((-y0).max(0.0) / k).floor().clamp(0.0, h);
        let sx1 = ((pane.width - x0) / k).ceil().clamp(0.0, w);
        let sy1 = ((pane.height - y0) / k).ceil().clamp(0.0, h);
        (sx1 > sx0 && sy1 > sy0).then(|| Self {
            part: (pixels(sx0), pixels(sy0), pixels(sx1), pixels(sy1)),
            step: k * scale,
            corner: ((x0 + sx0 * k) * scale, (y0 + sy0 * k) * scale),
        })
    }

    /// The size the part is scaled to when it is scaled smoothly.
    fn scaled(&self) -> (u32, u32) {
        let (x0, y0, x1, y1) = self.part;
        (
            pixels(f64::from(x1 - x0) * self.step).max(1),
            pixels(f64::from(y1 - y0) * self.step).max(1),
        )
    }
}

/// The pane drawn at `scale` output pixels per screen pixel, on white. Only the part of the
/// photo inside the pane is copied: scaled smoothly up to twice its size, beyond that sampled
/// pixel by pixel as the screen shows it, so the work never exceeds the pane by much.
fn draw(photo: &DynamicImage, pane: &Pane, scale: f64) -> RgbaImage {
    let mut canvas = RgbaImage::from_pixel(
        pixels(pane.width * scale),
        pixels(pane.height * scale),
        BACKGROUND,
    );
    let Some(plan) = Plan::new((photo.width(), photo.height()), pane, scale) else {
        return canvas;
    };
    let (x0, y0, x1, y1) = plan.part;
    let part = photo.crop_imm(x0, y0, x1 - x0, y1 - y0);
    if plan.step > SQUARE {
        let part = part.to_rgba8();
        let (width, height) = (f64::from(part.width()), f64::from(part.height()));
        let (left, top) = plan.corner;
        for (x, y, pixel) in canvas.enumerate_pixels_mut() {
            let u = (f64::from(x) + 0.5 - left) / plan.step;
            let v = (f64::from(y) + 0.5 - top) / plan.step;
            if u >= 0.0 && v >= 0.0 && u < width && v < height {
                image::Pixel::blend(pixel, part.get_pixel(pixels(u.floor()), pixels(v.floor())));
            }
        }
        return canvas;
    }
    let (width, height) = plan.scaled();
    let sized = part.resize_exact(width, height, image::imageops::FilterType::Triangle);
    imageops::overlay(
        &mut canvas,
        &sized.to_rgba8(),
        whole(plan.corner.0),
        whole(plan.corner.1),
    );
    canvas
}

/// A length as a count of pixels, at least none.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "lengths of a view of at most MOST pixels"
)]
fn pixels(length: f64) -> u32 {
    length.round().clamp(0.0, f64::from(u32::MAX)) as u32
}

/// A position in pixels, which may lie before the canvas.
#[expect(
    clippy::cast_possible_truncation,
    reason = "positions within a view of at most MOST pixels"
)]
fn whole(position: f64) -> i64 {
    position.round() as i64
}

/// The view of the photos of `sizes` in `panes`, laid out as `layout` says, at the detail of the
/// pane that shows the most of its photo, within `MOST` pixels. `load` reads photo `i` when its
/// pane is drawn, so one photo is held at a time.
pub fn render(
    sizes: &[(u32, u32)],
    panes: &[Pane],
    layout: Layout,
    mut load: impl FnMut(usize) -> Result<DynamicImage, String>,
) -> Result<RgbaImage, String> {
    if sizes.len() != panes.len() || sizes.len() < 2 {
        return Err("A view takes two to four photos, each with its pane.".into());
    }
    if panes.iter().any(|p| {
        !(p.width >= 1.0 && p.height >= 1.0 && p.width.is_finite() && p.height.is_finite())
    }) {
        return Err("The view's panes have no size.".into());
    }
    let between = f64::from(u32::try_from(panes.len() - 1).unwrap_or(0));
    let (screen_w, screen_h) = match layout {
        Layout::Row { gap } => (
            panes.iter().map(|p| p.width).sum::<f64>() + gap * between,
            panes.iter().map(|p| p.height).fold(0.0, f64::max),
        ),
        Layout::Column { gap } => (
            panes.iter().map(|p| p.width).fold(0.0, f64::max),
            panes.iter().map(|p| p.height).sum::<f64>() + gap * between,
        ),
        Layout::Slider { .. } => (panes[0].width, panes[0].height),
    };
    let detail = sizes
        .iter()
        .zip(panes)
        .map(|(&size, pane)| 1.0 / screen_per_pixel(size, pane))
        .fold(1.0, f64::max);
    let scale = detail.min((MOST / (screen_w * screen_h)).sqrt()).max(0.01);
    let mut canvas = RgbaImage::from_pixel(
        pixels(screen_w * scale),
        pixels(screen_h * scale),
        BACKGROUND,
    );
    let across = matches!(layout, Layout::Row { .. });
    match layout {
        Layout::Row { gap } | Layout::Column { gap } => {
            let mut at = 0.0;
            for (i, pane) in panes.iter().enumerate() {
                let drawn = draw(&load(i)?, pane, scale);
                let (x, y) = if across { (at, 0.0) } else { (0.0, at) };
                imageops::overlay(&mut canvas, &drawn, whole(x * scale), whole(y * scale));
                at += if across { pane.width } else { pane.height } + gap;
            }
        }
        Layout::Slider { split } => {
            let first = draw(&load(0)?, &panes[0], scale);
            let second = draw(&load(1)?, &panes[1], scale);
            let cut = pixels(split.clamp(0.0, 1.0) * f64::from(canvas.width()));
            let line = pixels(scale).max(1);
            for (x, y, pixel) in canvas.enumerate_pixels_mut() {
                let from = if x < cut { &first } else { &second };
                if let Some(value) = from.get_pixel_checked(x, y) {
                    *pixel = *value;
                }
                if x + line >= cut && x < cut + line {
                    *pixel = LINE;
                }
            }
        }
    }
    Ok(canvas)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(width: u32, height: u32, value: u8) -> DynamicImage {
        DynamicImage::ImageRgba8(RgbaImage::from_pixel(
            width,
            height,
            Rgba([value, value, value, 255]),
        ))
    }

    /// The view, each photo read as it is drawn, as Save view reads them.
    fn show(photos: &[DynamicImage], panes: &[Pane], layout: Layout) -> RgbaImage {
        let sizes: Vec<_> = photos.iter().map(|p| (p.width(), p.height())).collect();
        render(&sizes, panes, layout, |i| Ok(photos[i].clone())).unwrap()
    }

    #[test]
    fn a_photo_scaled_smoothly_never_costs_much_more_than_its_pane() {
        // Up to twice its size a photo is scaled smoothly: the part scaled reaches past the pane
        // by at most a photo pixel a side.
        for (size, zoom, scale) in [
            ((32, 32), 64.0, 0.003),
            ((6000, 4000), 1.0, 1.0),
            ((640, 480), 3.0, 0.5),
        ] {
            let pane = Pane {
                zoom,
                cx: 0.37,
                ..pane(300.0, 300.0)
            };
            let plan = Plan::new(size, &pane, scale).unwrap();
            assert!(plan.step <= SQUARE, "{size:?} is scaled smoothly");
            let (w, h) = plan.scaled();
            let most = (300.0 * scale + 2.0 * plan.step + 2.0).ceil();
            assert!(
                f64::from(w) <= most && f64::from(h) <= most,
                "{size:?} gave {w} × {h}"
            );
        }
    }

    #[test]
    fn a_tiny_photo_zoomed_far_shows_square_pixels() {
        // 32 photo pixels, zoomed 64 times beside a large photo: sampled, never enlarged whole.
        let photos = [plain(32, 32, 50), plain(3000, 3000, 150)];
        let far = Pane {
            zoom: 64.0,
            ..pane(300.0, 300.0)
        };
        assert!(Plan::new((32, 32), &far, 10.0).is_some_and(|plan| plan.step > SQUARE));
        let view = show(
            &photos,
            &[far, pane(300.0, 300.0)],
            Layout::Row { gap: 0.0 },
        );
        assert_eq!(view.get_pixel(10, 10).0[0], 50);
    }

    #[test]
    fn a_clear_photo_is_saved_on_white() {
        let clear = DynamicImage::ImageRgba8(RgbaImage::from_pixel(20, 20, Rgba([0, 0, 0, 0])));
        let panes = [pane(100.0, 100.0), pane(100.0, 100.0)];
        let view = show(
            &[clear.clone(), clear],
            &panes,
            Layout::Slider { split: 0.5 },
        );
        assert_eq!(view.get_pixel(20, 50).0, BACKGROUND.0);
    }

    fn pane(width: f64, height: f64) -> Pane {
        Pane {
            width,
            height,
            zoom: 1.0,
            cx: 0.5,
            cy: 0.5,
        }
    }

    #[test]
    fn a_row_keeps_each_pane_and_the_gap_at_the_photos_detail() {
        let photos = [plain(400, 300, 10), plain(400, 300, 200)];
        let panes = [pane(200.0, 150.0), pane(200.0, 150.0)];
        let view = show(&photos, &panes, Layout::Row { gap: 10.0 });
        // Two photo pixels to a screen pixel: 410 screen pixels wide, 820 out.
        assert_eq!((view.width(), view.height()), (820, 300));
        assert_eq!(view.get_pixel(100, 150).0[0], 10);
        assert_eq!(view.get_pixel(405, 150).0, BACKGROUND.0, "the gap");
        assert_eq!(view.get_pixel(700, 150).0[0], 200);
        let close = show(&photos, &panes, Layout::Row { gap: 0.0 });
        assert_eq!(close.width(), 800, "no gap: the photos touch");
    }

    #[test]
    fn a_zoomed_pane_shows_its_part_and_sets_the_detail() {
        let mut halves = RgbaImage::from_pixel(400, 300, Rgba([10, 10, 10, 255]));
        for (x, _, pixel) in halves.enumerate_pixels_mut() {
            if x >= 200 {
                *pixel = Rgba([250, 250, 250, 255]);
            }
        }
        let photos = [DynamicImage::ImageRgba8(halves), plain(400, 300, 90)];
        let zoomed = Pane {
            zoom: 2.0,
            cx: 0.75,
            ..pane(200.0, 150.0)
        };
        let view = show(
            &photos,
            &[zoomed, pane(200.0, 150.0)],
            Layout::Column { gap: 0.0 },
        );
        // The second pane shows two photo pixels to a screen pixel, so the view does too; zoomed
        // twice, the first pane shows the right half of its photo only, bright.
        assert_eq!((view.width(), view.height()), (400, 600));
        assert!(
            view.get_pixel(40, 40).0[0] > 200,
            "{:?}",
            view.get_pixel(40, 40)
        );
        assert_eq!(view.get_pixel(40, 400).0[0], 90);
    }

    #[test]
    fn the_slider_takes_the_first_photo_left_of_its_line() {
        let photos = [plain(300, 200, 20), plain(300, 200, 220)];
        let panes = [pane(300.0, 200.0), pane(300.0, 200.0)];
        let view = show(&photos, &panes, Layout::Slider { split: 0.25 });
        assert_eq!(view.get_pixel(10, 100).0[0], 20);
        assert_eq!(view.get_pixel(250, 100).0[0], 220);
        assert_eq!(view.get_pixel(75, 100).0, LINE.0);
        assert!(
            render(
                &[(300, 200)],
                &panes[..1],
                Layout::Row { gap: 0.0 },
                |_| Ok(plain(1, 1, 0))
            )
            .is_err()
        );
    }
}
