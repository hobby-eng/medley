//! Image → Scans → Split scanned photos…: several photos laid on a scanner at once, found as the
//! areas that differ from the lid's even colour, each to become a file of its own.
use super::edit::{self, Rect};
use image::DynamicImage;

/// The longest side the search works on; the areas found are scaled back to the photo.
const SEARCH_SIDE: u32 = 800;

/// The smallest photo found, as a share of each side of the scan: smaller marks are dust.
const SMALLEST: f64 = 0.06;

/// The areas of the separate photos on a scan, in its own pixels, top to bottom and then left
/// to right. A pixel belongs to a photo when a channel differs from the lid's colour by more
/// than `tolerance`; photos closer together than about half a percent of the scan count as one.
pub fn find_photos(image: &DynamicImage, tolerance: u8) -> Vec<Rect> {
    let (full_w, full_h) = (image.width(), image.height());
    if full_w < 8 || full_h < 8 {
        return Vec::new();
    }
    let reduced = if full_w.max(full_h) > SEARCH_SIDE {
        image.thumbnail(SEARCH_SIDE, SEARCH_SIDE)
    } else {
        image.clone()
    };
    let small = reduced.to_rgb8();
    let clear = reduced.to_rgba8();
    let (w, h) = small.dimensions();
    let lid = edit::border_colour(&small);
    // A clear pixel is lid whatever colour it hides.
    let differs: Vec<bool> = small
        .pixels()
        .zip(clear.pixels())
        .map(|(p, c)| c.0[3] >= 128 && (0..3).any(|i| p.0[i].abs_diff(lid[i]) > tolerance))
        .collect();
    // Grown by a few pixels, so a photo's light edge or a gap in it does not split it.
    let reach = (w.max(h) / 200).max(1);
    let grown = grow(&differs, w, h, reach);
    let mut seen = vec![false; grown.len()];
    let mut found = Vec::new();
    let index = |x: u32, y: u32| (y * w + x) as usize;
    for start in 0..grown.len() {
        if !grown[start] || seen[start] {
            continue;
        }
        seen[start] = true;
        let mut stack = vec![start];
        let (mut left, mut top, mut right, mut bottom) = (w, h, 0, 0);
        while let Some(at) = stack.pop() {
            let (x, y) = ((at % w as usize) as u32, (at / w as usize) as u32);
            // The bounds come from the pixels that differ, not from the growth around them.
            if differs[at] {
                (left, top) = (left.min(x), top.min(y));
                (right, bottom) = (right.max(x + 1), bottom.max(y + 1));
            }
            let neighbours = [
                (x > 0).then(|| index(x - 1, y)),
                (x + 1 < w).then(|| index(x + 1, y)),
                (y > 0).then(|| index(x, y - 1)),
                (y + 1 < h).then(|| index(x, y + 1)),
            ];
            for next in neighbours.into_iter().flatten() {
                if grown[next] && !seen[next] {
                    seen[next] = true;
                    stack.push(next);
                }
            }
        }
        if right > left && bottom > top {
            found.push(Rect {
                x: left,
                y: top,
                w: right - left,
                h: bottom - top,
            });
        }
    }
    // Pieces of one photo split by a light area inside it join: boxes that meet or overlap,
    // and boxes lined up edge to edge across a gap of up to 1.5 % of the scan. Separate photos
    // laid with less space than that between lined-up edges join too.
    let found = join_touching(found, reach, (w.max(h) * 3 / 200).max(reach));
    let big = |side: u32, whole: u32| f64::from(side) >= f64::from(whole) * SMALLEST;
    let found: Vec<Rect> = found
        .into_iter()
        .filter(|area| big(area.w, w) && big(area.h, h))
        .collect();
    // One area over nearly the whole scan means the corners were photo, not lid.
    let whole = |area: &Rect| {
        f64::from(area.w) > f64::from(w) * 0.95 && f64::from(area.h) > f64::from(h) * 0.95
    };
    if found.iter().any(whole) {
        return Vec::new();
    }
    // Back to the scan's own pixels, rounded inwards so no lid is kept.
    let scale = |at: u32, full: u32, shown: u32, up: bool| {
        let exact = u64::from(at) * u64::from(full);
        let value = if up {
            exact.div_ceil(u64::from(shown))
        } else {
            exact / u64::from(shown)
        };
        u32::try_from(value).unwrap_or(full).min(full)
    };
    let areas: Vec<Rect> = found
        .into_iter()
        .filter_map(|area| {
            let left = scale(area.x, full_w, w, true);
            let top = scale(area.y, full_h, h, true);
            let right = scale(area.x + area.w, full_w, w, false);
            let bottom = scale(area.y + area.h, full_h, h, false);
            (right > left && bottom > top).then_some(Rect {
                x: left,
                y: top,
                w: right - left,
                h: bottom - top,
            })
        })
        .collect();
    reading_order(areas)
}

/// The areas row by row, top to bottom, and left to right in a row: an area joins the row of
/// the highest one left when its top is above that one's middle.
fn reading_order(mut areas: Vec<Rect>) -> Vec<Rect> {
    areas.sort_by_key(|area| (area.y, area.x));
    let mut ordered = Vec::with_capacity(areas.len());
    while !areas.is_empty() {
        let first = areas[0];
        let middle = first.y + first.h / 2;
        let (mut row, rest): (Vec<Rect>, Vec<Rect>) =
            areas.into_iter().partition(|area| area.y < middle);
        row.sort_by_key(|area| area.x);
        ordered.extend(row);
        areas = rest;
    }
    ordered
}

/// Joins boxes, until none are left to join, that lie within `gap` pixels of each other, or
/// within `aligned` pixels when both edges across the gap line up (within `gap`), as the halves
/// of one photo do.
fn join_touching(mut boxes: Vec<Rect>, gap: u32, aligned: u32) -> Vec<Rect> {
    let within = |a: &Rect, b: &Rect, room: u32| {
        a.x <= b.x + b.w + room
            && b.x <= a.x + a.w + room
            && a.y <= b.y + b.h + room
            && b.y <= a.y + a.h + room
    };
    let lined = |a: &Rect, b: &Rect| {
        let same = |p: u32, q: u32| p.abs_diff(q) <= gap;
        let columns = same(a.x, b.x) && same(a.x + a.w, b.x + b.w);
        let rows = same(a.y, b.y) && same(a.y + a.h, b.y + b.h);
        (columns || rows) && within(a, b, aligned)
    };
    let near = |a: &Rect, b: &Rect| within(a, b, gap) || lined(a, b);
    let mut joined = true;
    while joined {
        joined = false;
        'outer: for i in 0..boxes.len() {
            for j in i + 1..boxes.len() {
                if near(&boxes[i], &boxes[j]) {
                    let (a, b) = (boxes[i], boxes.swap_remove(j));
                    let (left, top) = (a.x.min(b.x), a.y.min(b.y));
                    let (right, bottom) = ((a.x + a.w).max(b.x + b.w), (a.y + a.h).max(b.y + b.h));
                    boxes[i] = Rect {
                        x: left,
                        y: top,
                        w: right - left,
                        h: bottom - top,
                    };
                    joined = true;
                    break 'outer;
                }
            }
        }
    }
    boxes
}

/// `mask` grown by `reach` pixels in each direction (a square), in two passes.
fn grow(mask: &[bool], w: u32, h: u32, reach: u32) -> Vec<bool> {
    let (w, h, reach) = (w as usize, h as usize, reach as usize);
    let mut wide = vec![false; mask.len()];
    for y in 0..h {
        for x in 0..w {
            let (from, to) = (x.saturating_sub(reach), (x + reach).min(w - 1));
            wide[y * w + x] = (from..=to).any(|i| mask[y * w + i]);
        }
    }
    let mut tall = vec![false; mask.len()];
    for y in 0..h {
        let (from, to) = (y.saturating_sub(reach), (y + reach).min(h - 1));
        for x in 0..w {
            tall[y * w + x] = (from..=to).any(|j| wide[j * w + x]);
        }
    }
    tall
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scan(photos: &[(u32, u32, u32, u32)]) -> DynamicImage {
        let mut page = image::RgbImage::from_pixel(1000, 700, image::Rgb([248, 248, 246]));
        for &(x, y, w, h) in photos {
            for py in y..y + h {
                for px in x..x + w {
                    page.put_pixel(px, py, image::Rgb([(px % 200) as u8, 90, (py % 150) as u8]));
                }
            }
        }
        DynamicImage::ImageRgb8(page)
    }

    #[test]
    fn three_photos_on_a_scan_are_found_in_reading_order() {
        let photos = [
            (520, 60, 400, 260),
            (60, 50, 380, 280),
            (300, 400, 420, 250),
        ];
        let mut page = scan(&photos);
        // Dust on the lid stays lid.
        if let DynamicImage::ImageRgb8(pixels) = &mut page {
            pixels.put_pixel(480, 360, image::Rgb([0, 0, 0]));
        }
        let found = find_photos(&page, 24);
        assert_eq!(found.len(), 3, "{found:?}");
        let expected = [photos[1], photos[0], photos[2]];
        for (area, (x, y, w, h)) in found.iter().zip(expected) {
            // Inside the photo and within a few pixels of its edges (the search is reduced).
            assert!(area.x >= x && area.y >= y, "{area:?}");
            assert!(
                area.x + area.w <= x + w && area.y + area.h <= y + h,
                "{area:?}"
            );
            assert!(area.w + 6 >= w && area.h + 6 >= h, "{area:?}");
        }
    }

    #[test]
    fn a_photo_split_by_a_light_band_stays_one_and_rows_hold_together() {
        // A photo with a band of the lid's colour across it, as a white sky.
        let mut page = scan(&[(100, 100, 500, 400)]);
        if let DynamicImage::ImageRgb8(pixels) = &mut page {
            for y in 250..262 {
                for x in 100..600 {
                    pixels.put_pixel(x, y, image::Rgb([248, 248, 246]));
                }
            }
        }
        assert_eq!(find_photos(&page, 24).len(), 1);
        // Two photos side by side whose tops differ a little: the left one first.
        let row = scan(&[(560, 75, 380, 300), (40, 60, 400, 300)]);
        let found = find_photos(&row, 24);
        assert_eq!(found.len(), 2);
        assert!(found[0].x < found[1].x, "{found:?}");
        // Not reduced: a scan under the search size works on its own pixels.
        let small = image::RgbImage::from_fn(300, 200, |x, y| {
            image::Rgb(if (50..150).contains(&x) && (40..160).contains(&y) {
                [30, 60, 90]
            } else {
                [250; 3]
            })
        });
        let found = find_photos(&DynamicImage::ImageRgb8(small), 24);
        assert_eq!(found.len(), 1);
        assert_eq!(
            (found[0].x, found[0].y, found[0].w, found[0].h),
            (50, 40, 100, 120)
        );
    }

    #[test]
    fn photos_of_one_width_laid_apart_stay_apart() {
        // Stacked, edges lined up, 3 % of the long side apart.
        let stacked = scan(&[(200, 40, 500, 290), (200, 360, 500, 300)]);
        assert_eq!(find_photos(&stacked, 24).len(), 2);
    }

    #[test]
    fn a_scan_whose_corners_are_photo_gives_no_split() {
        // Two photos covering all four corners: the lid's colour cannot be known.
        let covered = scan(&[(0, 0, 1000, 340), (0, 360, 1000, 340)]);
        assert!(find_photos(&covered, 24).is_empty());
    }

    #[test]
    fn an_empty_scan_or_a_tiny_one_has_no_photo() {
        assert!(find_photos(&scan(&[]), 24).is_empty());
        assert!(find_photos(&DynamicImage::new_rgb8(4, 4), 24).is_empty());
        assert_eq!(find_photos(&scan(&[(100, 100, 600, 400)]), 24).len(), 1);
    }
}
