//! Tools → Join images: two or more photos on one sheet, in a row, a column or a grid, with a
//! gap of a chosen width around and between them on a background colour. A row brings every
//! photo to the lowest photo's height, a column to the narrowest photo's width, and a grid fits
//! each into cells as large as the smallest photo; no photo is enlarged. A sheet larger than the
//! editor's limits is scaled down as a whole.
use super::edit::{MAX_PIXELS, MAX_SIDE};
use image::{DynamicImage, Rgba, RgbaImage, imageops};

/// How the photos are laid out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    Row,
    Column,
    Grid,
}

impl Layout {
    /// The layout of the dialog's choice: 0 row, 1 column, 2 grid.
    pub fn from_index(index: i32) -> Self {
        match index {
            1 => Self::Column,
            2 => Self::Grid,
            _ => Self::Row,
        }
    }
}

/// The sheet's layout, the gap in pixels and the background, red, green, blue and alpha.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sheet {
    pub layout: Layout,
    pub gap: u32,
    pub background: [u8; 4],
}

/// Where each photo goes on a sheet of this size: left, top, width and height.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    pub size: (u32, u32),
    pub places: Vec<(u32, u32, u32, u32)>,
}

/// The most photos one sheet takes.
pub const MOST: usize = 64;

/// The sheet for photos of these sizes; `None` without two photos, past `MOST`, or with a photo
/// of no size.
pub fn plan(sizes: &[(u32, u32)], sheet: Sheet) -> Option<Plan> {
    if sizes.len() < 2 || sizes.len() > MOST || sizes.iter().any(|&(w, h)| w == 0 || h == 0) {
        return None;
    }
    let side = f64::from(MAX_SIDE);
    #[expect(clippy::cast_precision_loss, reason = "a pixel count far below 2^52")]
    let pixels = MAX_PIXELS as f64;
    let mut scale = 1.0_f64;
    // Rounding each photo and gap can add a pixel each, so the scale is taken again until the
    // sheet is within the limits.
    for _ in 0..32 {
        let plan = layout(sizes, sheet.layout, f64::from(sheet.gap), scale);
        let (w, h) = (f64::from(plan.size.0), f64::from(plan.size.1));
        if w <= side && h <= side && w * h <= pixels {
            return Some(plan);
        }
        scale *= (side / w)
            .min(side / h)
            .min((pixels / (w * h)).sqrt())
            .min(1.0)
            * 0.995;
    }
    None
}

/// The layout at `scale` times the photos' common size.
fn layout(sizes: &[(u32, u32)], layout: Layout, gap: f64, scale: f64) -> Plan {
    let gap = (gap * scale).round();
    // A length, at least a pixel, and a position.
    let px = |v: f64| v.round().max(1.0) as u32;
    let at = |v: f64| v.round().max(0.0) as u32;
    let mut places = Vec::with_capacity(sizes.len());
    let size = match layout {
        Layout::Row => {
            let height = sizes
                .iter()
                .map(|s| f64::from(s.1))
                .fold(f64::MAX, f64::min)
                * scale;
            let mut x = gap;
            for &(w, h) in sizes {
                let width = f64::from(w) * height / f64::from(h);
                places.push((at(x), at(gap), px(width), px(height)));
                x += width.round().max(1.0) + gap;
            }
            (px(x), px(height + 2.0 * gap))
        }
        Layout::Column => {
            let width = sizes
                .iter()
                .map(|s| f64::from(s.0))
                .fold(f64::MAX, f64::min)
                * scale;
            let mut y = gap;
            for &(w, h) in sizes {
                let height = f64::from(h) * width / f64::from(w);
                places.push((at(gap), at(y), px(width), px(height)));
                y += height.round().max(1.0) + gap;
            }
            (px(width + 2.0 * gap), px(y))
        }
        Layout::Grid => {
            let n = sizes.len();
            let columns = (n as f64).sqrt().ceil() as usize;
            let rows = n.div_ceil(columns);
            // Cells the size of the smallest photo by area, so one narrow banner does not
            // shrink every cell.
            let &(small_w, small_h) = sizes
                .iter()
                .min_by_key(|s| u64::from(s.0) * u64::from(s.1))
                .unwrap_or(&(1, 1));
            let cell_w = f64::from(small_w) * scale;
            let cell_h = f64::from(small_h) * scale;
            let (cell_w, cell_h) = (cell_w.round().max(1.0), cell_h.round().max(1.0));
            for (i, &(w, h)) in sizes.iter().enumerate() {
                let (column, row) = ((i % columns) as f64, (i / columns) as f64);
                // Fitted inside its cell and centred there.
                let fit = (cell_w / f64::from(w)).min(cell_h / f64::from(h));
                let (width, height) = (
                    (f64::from(w) * fit).round().max(1.0),
                    (f64::from(h) * fit).round().max(1.0),
                );
                let left = gap + column * (cell_w + gap) + ((cell_w - width) / 2.0).floor();
                let top = gap + row * (cell_h + gap) + ((cell_h - height) / 2.0).floor();
                places.push((left as u32, top as u32, width as u32, height as u32));
            }
            (
                px(gap + columns as f64 * (cell_w + gap)),
                px(gap + rows as f64 * (cell_h + gap)),
            )
        }
    };
    Plan { size, places }
}

/// An empty sheet of the plan's size in the background colour.
pub fn canvas(plan: &Plan, sheet: Sheet) -> RgbaImage {
    RgbaImage::from_pixel(plan.size.0, plan.size.1, Rgba(sheet.background))
}

/// Lays one photo on the sheet at its place, scaled to it.
pub fn lay(canvas: &mut RgbaImage, image: &DynamicImage, (x, y, w, h): (u32, u32, u32, u32)) {
    let piece = if (w, h) == (image.width(), image.height()) {
        image.to_rgba8()
    } else if image.width() > w.saturating_mul(3) && image.height() > h.saturating_mul(3) {
        // A fast shrink to twice the size first, then the careful filter on what is left.
        image
            .thumbnail_exact(w * 2, h * 2)
            .resize_exact(w, h, imageops::FilterType::Lanczos3)
            .to_rgba8()
    } else {
        image
            .resize_exact(w, h, imageops::FilterType::Lanczos3)
            .to_rgba8()
    };
    imageops::overlay(canvas, &piece, i64::from(x), i64::from(y));
}

/// The photos joined on one sheet; `None` as `plan` says. Medley itself lays one photo at a
/// time, so as to hold only one in memory.
#[cfg(test)]
fn join(images: &[DynamicImage], sheet: Sheet) -> Option<RgbaImage> {
    let sizes: Vec<(u32, u32)> = images.iter().map(|i| (i.width(), i.height())).collect();
    let plan = plan(&sizes, sheet)?;
    let mut sheet_image = canvas(&plan, sheet);
    for (image, &place) in images.iter().zip(&plan.places) {
        lay(&mut sheet_image, image, place);
    }
    Some(sheet_image)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sheet(layout: Layout, gap: u32) -> Sheet {
        Sheet {
            layout,
            gap,
            background: [255, 255, 255, 255],
        }
    }

    #[test]
    fn a_row_brings_the_photos_to_the_lowest_height() {
        let plan = plan(&[(400, 300), (200, 100)], sheet(Layout::Row, 10)).unwrap();
        assert_eq!(plan.places, vec![(10, 10, 133, 100), (153, 10, 200, 100)]);
        assert_eq!(plan.size, (363, 120));
    }

    #[test]
    fn a_column_brings_the_photos_to_the_narrowest_width() {
        let plan = plan(&[(400, 300), (200, 100)], sheet(Layout::Column, 0)).unwrap();
        assert_eq!(plan.places, vec![(0, 0, 200, 150), (0, 150, 200, 100)]);
        assert_eq!(plan.size, (200, 250));
    }

    #[test]
    fn a_grid_fits_each_photo_into_its_cell() {
        let plan = plan(
            &[(400, 300), (300, 400), (400, 300)],
            sheet(Layout::Grid, 4),
        )
        .unwrap();
        // Two columns, two rows of cells the size of the first photo, the smallest by area.
        assert_eq!(plan.size, (812, 612));
        assert_eq!(plan.places[0], (4, 4, 400, 300));
        assert_eq!(plan.places[1], (495, 4, 225, 300));
        assert_eq!(plan.places[2], (4, 308, 400, 300));
    }

    #[test]
    fn a_huge_sheet_is_scaled_within_the_limits() {
        // Many sizes and gaps, from a fixed sequence, in every layout.
        let mut seed = 0x2545_f491_u64;
        let mut next = |most: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed % most
        };
        for round in 0..300 {
            let n = 2 + next(63) as usize;
            let sizes: Vec<(u32, u32)> = (0..n)
                .map(|_| (100 + next(7900) as u32, 100 + next(7900) as u32))
                .collect();
            let layout = [Layout::Row, Layout::Column, Layout::Grid][round % 3];
            let plan = plan(&sizes, sheet(layout, next(401) as u32)).unwrap();
            let (w, h) = plan.size;
            assert!(w <= MAX_SIDE && h <= MAX_SIDE, "{round}: {w} × {h}");
            assert!(
                u64::from(w) * u64::from(h) <= MAX_PIXELS,
                "{round}: {w} × {h}"
            );
            assert!(
                plan.places
                    .iter()
                    .all(|&(x, y, pw, ph)| x + pw <= w && y + ph <= h)
            );
        }
    }

    #[test]
    fn one_photo_or_an_empty_one_makes_no_sheet() {
        assert!(plan(&[(10, 10)], sheet(Layout::Row, 0)).is_none());
        assert!(plan(&[(10, 10), (0, 5)], sheet(Layout::Row, 0)).is_none());
    }

    #[test]
    fn joined_photos_lie_on_the_background() {
        let red =
            DynamicImage::ImageRgb8(image::RgbImage::from_pixel(20, 10, image::Rgb([255, 0, 0])));
        let blue =
            DynamicImage::ImageRgb8(image::RgbImage::from_pixel(10, 10, image::Rgb([0, 0, 255])));
        let joined = join(&[red, blue], sheet(Layout::Row, 2)).unwrap();
        assert_eq!(joined.dimensions(), (36, 14));
        assert_eq!(joined.get_pixel(0, 0).0, [255, 255, 255, 255]);
        assert_eq!(joined.get_pixel(5, 5).0, [255, 0, 0, 255]);
        assert_eq!(joined.get_pixel(30, 5).0, [0, 0, 255, 255]);
    }
}
