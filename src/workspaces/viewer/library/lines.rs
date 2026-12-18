//! The gallery as lines: a heading above each titled group, then rows of as many photos as the
//! view has columns (one photo per row in the list and the table). Rust stacks the lines with
//! the sizes the view reports and hands Slint only the lines near the visible part, so the
//! window builds a few dozen elements however many photos a folder holds.
//!
//! This module uses nothing but the three Slint structs, so `examples/check_layout.rs` renders
//! its screens with the same layout.
use super::{LineMetrics, PhotoGroup, PhotoLine};
use slint::SharedString;
use std::ops::Range;

/// Pixels of lines built beyond each edge of the visible part, so that a small scroll never
/// shows a gap before Rust answers.
const OVERSCAN: f32 = 240.0;

#[derive(Clone, Debug, PartialEq)]
enum Kind {
    /// The heading of group `n`.
    Heading(usize),
    /// Photos by their index in the shown order.
    Photos(Range<usize>),
}

#[derive(Clone, Debug, PartialEq)]
struct Line {
    y: f32,
    height: f32,
    kind: Kind,
}

/// The stacked lines, the scroll position and the visible height of the gallery.
#[derive(Default)]
pub(super) struct Layout {
    /// `None` until the view has reported its sizes.
    metrics: Option<LineMetrics>,
    /// Title, photo count and whether it is folded, of each group.
    groups: Vec<(SharedString, usize, bool)>,
    lines: Vec<Line>,
    /// The indices in `lines` of the photo lines, in order.
    photo_lines: Vec<usize>,
    height: f32,
    /// How far the content is scrolled, zero or more.
    top: f32,
    visible: f32,
}

impl Layout {
    /// Takes the groups of the shown photos. Without groups, all `photos` form one untitled group.
    /// A scroll position past the new content moves back within it.
    pub fn set_groups(&mut self, groups: &[PhotoGroup], photos: usize) {
        self.groups = groups
            .iter()
            .map(|g| {
                (
                    g.title.clone(),
                    usize::try_from(g.count).unwrap_or_default(),
                    g.folded,
                )
            })
            .collect();
        if self.groups.is_empty() && photos > 0 {
            self.groups.push((SharedString::new(), photos, false));
        }
        self.arrange();
        self.clamp();
    }

    /// Takes the view's sizes and its visible part. Returns true when the sizes changed, which
    /// moves every line.
    pub fn set_view(&mut self, metrics: LineMetrics, top: f32, visible: f32) -> bool {
        self.top = top.max(0.0);
        self.visible = visible.max(0.0);
        let changed = self.metrics.as_ref() != Some(&metrics);
        if changed {
            self.metrics = Some(metrics);
            self.arrange();
        }
        self.clamp();
        changed
    }

    /// The height of all lines together.
    pub fn height(&self) -> f32 {
        self.height
    }

    /// How far the content is scrolled.
    pub fn top(&self) -> f32 {
        self.top
    }

    /// Scrolls to `top`, kept within the content.
    pub fn scroll_to(&mut self, top: f32) {
        self.top = top;
        self.clamp();
    }

    /// How far below the top of the visible part the line of `photo` starts; `None` when the
    /// photo has no line or its line is out of sight.
    pub fn offset(&self, photo: usize) -> Option<f32> {
        let line = &self.lines[self.photo_line(photo)?];
        let offset = line.y - self.top;
        (offset + line.height > 0.0 && offset < self.visible).then_some(offset)
    }

    /// Scrolls so that the line of `photo` starts `offset` below the top of the visible part.
    pub fn place(&mut self, photo: usize, offset: f32) {
        if let Some(line) = self.photo_line(photo) {
            self.scroll_to(self.lines[line].y - offset);
        }
    }

    /// Scrolls as little as needed to show the whole line of `photo` with the view's margin,
    /// and the heading of its group when the line is the group's first.
    pub fn reveal(&mut self, photo: usize) {
        let (Some(line), Some(metrics)) = (self.photo_line(photo), self.metrics.as_ref()) else {
            return;
        };
        let Line { y, height, .. } = self.lines[line];
        let heading = line
            .checked_sub(1)
            .map(|above| &self.lines[above])
            .filter(|above| matches!(above.kind, Kind::Heading(_)));
        let start = heading.map_or(y, |above| above.y);
        if start < self.top {
            self.scroll_to(start - metrics.margin);
        } else if y + height > self.top + self.visible {
            self.scroll_to(y + height - self.visible + metrics.margin);
        }
    }

    /// The lines near the visible part, for Slint to build.
    pub fn shown(&self) -> Vec<PhotoLine> {
        let near = self.overlapping(self.top - OVERSCAN, self.top + self.visible + OVERSCAN);
        self.lines[near]
            .iter()
            .map(|line| match &line.kind {
                Kind::Heading(group) => {
                    let (title, count, folded) = &self.groups[*group];
                    PhotoLine {
                        y: line.y,
                        heading: true,
                        title: title.clone(),
                        photos: int(*count),
                        group: int(*group),
                        folded: *folded,
                        ..Default::default()
                    }
                }
                Kind::Photos(range) => PhotoLine {
                    y: line.y,
                    first: int(range.start),
                    count: int(range.len()),
                    ..Default::default()
                },
            })
            .collect()
    }

    /// The photos whose line is at least partly visible.
    pub fn on_screen(&self) -> Range<usize> {
        let lines = &self.lines[self.overlapping(self.top, self.top + self.visible)];
        let mut photos = lines.iter().filter_map(|line| match &line.kind {
            Kind::Photos(range) => Some(range.clone()),
            Kind::Heading(_) => None,
        });
        match (photos.next(), photos.next_back()) {
            (Some(first), Some(last)) => first.start..last.end,
            (Some(only), None) => only,
            _ => 0..0,
        }
    }

    /// The photo `lines` photo lines below `photo` (above when negative), in the same column
    /// where that line is long enough. Headings are passed over; past either end the first or
    /// the last photo is chosen.
    pub fn step(&self, photo: usize, lines: i32) -> usize {
        let Some(index) = self.photo_index(photo) else {
            return photo;
        };
        let column = photo - self.photos_of(self.photo_lines[index]).start;
        let target = i64::try_from(index).unwrap_or(i64::MAX) + i64::from(lines);
        let last = self.photo_lines.len() - 1;
        match usize::try_from(target) {
            Err(_) => 0,
            Ok(n) if n > last => self.photos_of(self.photo_lines[last]).end.saturating_sub(1),
            Ok(n) => {
                let range = self.photos_of(self.photo_lines[n]);
                (range.start + column).min(range.end - 1)
            }
        }
    }

    /// The photo lines that fill the visible height, at least one.
    pub fn page(&self) -> i32 {
        let step = self.metrics.as_ref().map_or(0.0, |m| m.line + m.line_gap);
        if step <= 0.0 {
            return 1;
        }
        // Whole lines only; a window's height in lines fits an i32.
        let lines = (self.visible / step).floor() as i32;
        lines.max(1)
    }

    fn arrange(&mut self) {
        self.lines.clear();
        self.photo_lines.clear();
        let Some(m) = self.metrics.clone() else {
            self.height = 0.0;
            return;
        };
        let columns = usize::try_from(m.columns).unwrap_or(1).max(1);
        let mut y = m.top;
        let mut first = 0;
        for (n, (title, count, folded)) in self.groups.iter().enumerate() {
            if n > 0 {
                y += m.group_gap;
            }
            if !title.is_empty() {
                self.lines.push(Line {
                    y,
                    height: m.heading,
                    kind: Kind::Heading(n),
                });
                y += m.heading + m.heading_gap;
            }
            // A folded group shows its heading alone; its photos are not in the shown order.
            if *folded {
                continue;
            }
            let end = first + count;
            for start in (first..end).step_by(columns) {
                if start > first {
                    y += m.line_gap;
                }
                self.photo_lines.push(self.lines.len());
                self.lines.push(Line {
                    y,
                    height: m.line,
                    kind: Kind::Photos(start..(start + columns).min(end)),
                });
                y += m.line;
            }
            first = end;
        }
        self.height = y + m.bottom;
    }

    fn clamp(&mut self) {
        self.top = self.top.min(self.height - self.visible).max(0.0);
    }

    /// The indices of the lines that reach into `from..to`.
    fn overlapping(&self, from: f32, to: f32) -> Range<usize> {
        let start = self.lines.partition_point(|l| l.y + l.height <= from);
        let end = self.lines.partition_point(|l| l.y < to);
        start..end.max(start)
    }

    /// The index in `lines` of the line that holds `photo`.
    fn photo_line(&self, photo: usize) -> Option<usize> {
        self.photo_index(photo).map(|n| self.photo_lines[n])
    }

    /// The index in `photo_lines` of the line that holds `photo`.
    fn photo_index(&self, photo: usize) -> Option<usize> {
        let n = self
            .photo_lines
            .partition_point(|line| self.photos_of(*line).end <= photo);
        self.photo_lines
            .get(n)
            .is_some_and(|line| self.photos_of(*line).contains(&photo))
            .then_some(n)
    }

    fn photos_of(&self, line: usize) -> Range<usize> {
        match &self.lines[line].kind {
            Kind::Photos(range) => range.clone(),
            Kind::Heading(_) => 0..0,
        }
    }
}

fn int(value: usize) -> i32 {
    i32::try_from(value).unwrap_or(i32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The grid's sizes with three columns and 100-pixel lines.
    fn grid() -> LineMetrics {
        LineMetrics {
            columns: 3,
            line: 100.0,
            line_gap: 12.0,
            heading: 28.0,
            heading_gap: 6.0,
            group_gap: 12.0,
            top: 12.0,
            bottom: 12.0,
            margin: 12.0,
        }
    }

    fn group(title: &str, first: i32, count: i32) -> PhotoGroup {
        PhotoGroup {
            title: title.into(),
            first,
            count,
            folded: false,
        }
    }

    fn layout(groups: &[PhotoGroup], photos: usize, visible: f32) -> Layout {
        let mut layout = Layout::default();
        layout.set_groups(groups, photos);
        layout.set_view(grid(), 0.0, visible);
        layout
    }

    #[test]
    fn a_folded_group_shows_its_heading_alone() {
        let mut folded = group("2025", 0, 7);
        folded.folded = true;
        let groups = [folded, group("2026", 0, 2)];
        let layout = layout(&groups, 2, 2000.0);
        let lines = layout.shown();
        let headings: Vec<(String, i32, bool, i32)> = lines
            .iter()
            .filter(|line| line.heading)
            .map(|line| (line.title.to_string(), line.photos, line.folded, line.group))
            .collect();
        assert_eq!(
            headings,
            [("2025".into(), 7, true, 0), ("2026".into(), 2, false, 1)]
        );
        let photos: Vec<(i32, i32)> = lines
            .iter()
            .filter(|line| !line.heading)
            .map(|line| (line.first, line.count))
            .collect();
        assert_eq!(
            photos.iter().map(|(_, count)| count).sum::<i32>(),
            2,
            "only 2026's photos"
        );
        assert_eq!(photos[0].0, 0);
    }

    #[test]
    fn lines_stack_as_the_views_layouts_did() {
        // Group A: heading at 12, rows at 46 and 158; group B: heading at 270, row at 304.
        let groups = [group("A", 0, 5), group("B", 5, 2)];
        let layout = layout(&groups, 7, 1000.0);
        let lines = layout.shown();
        let tops: Vec<_> = lines
            .iter()
            .map(|l| (l.y, l.heading, l.first, l.count))
            .collect();
        assert_eq!(
            tops,
            [
                (12.0, true, 0, 0),
                (46.0, false, 0, 3),
                (158.0, false, 3, 2),
                (270.0, true, 0, 0),
                (304.0, false, 5, 2),
            ]
        );
        assert_eq!((lines[0].title.as_str(), lines[0].photos), ("A", 5));
        assert_eq!(layout.height(), 304.0 + 100.0 + 12.0);
        let plain = super::tests::layout(&[], 4, 1000.0);
        assert_eq!(
            plain.shown().len(),
            2,
            "no groups: one untitled group, no heading"
        );
    }

    #[test]
    fn only_lines_near_the_visible_part_are_built() {
        let layout = layout(&[group("", 0, 30_000)], 30_000, 600.0);
        assert_eq!(
            layout.shown().len(),
            8,
            "six visible lines and two of overscan"
        );
        assert_eq!(layout.on_screen(), 0..18);
        let mut far = layout;
        far.scroll_to(f32::MAX);
        assert_eq!(
            far.top(),
            far.height() - 600.0,
            "the scroll stays within the content"
        );
        assert_eq!(far.on_screen().end, 30_000);
        assert!(far.shown().len() <= 10);
    }

    #[test]
    fn reveal_and_place_move_the_view_to_a_photo() {
        let mut layout = layout(&[group("", 0, 300)], 300, 300.0);
        layout.reveal(299);
        let last = layout.offset(299).unwrap();
        assert!(
            last + 100.0 <= 300.0 - 12.0 + 0.01,
            "the last line shows whole"
        );
        layout.reveal(0);
        assert_eq!(layout.top(), 0.0);
        let mut grouped = super::tests::layout(&[group("A", 0, 300)], 300, 300.0);
        grouped.scroll_to(5000.0);
        grouped.reveal(1);
        assert_eq!(grouped.top(), 0.0, "the first line shows with its heading");
        assert_eq!(layout.offset(150), None, "photo 150 is out of sight");
        layout.place(150, 40.0);
        assert_eq!(layout.offset(150), Some(40.0));
        layout.set_groups(&[group("", 0, 3)], 3);
        assert_eq!(
            layout.top(),
            0.0,
            "fewer photos bring the view back within them"
        );
        assert_eq!(layout.shown().len(), 1);
    }

    #[test]
    fn steps_keep_the_column_and_pass_over_headings() {
        let groups = [group("A", 0, 4), group("B", 4, 6)];
        let layout = layout(&groups, 10, 1000.0);
        assert_eq!(
            layout.step(1, 1),
            3,
            "the short last line of A holds only photo 3"
        );
        assert_eq!(layout.step(3, 1), 4, "across the heading of B, same column");
        assert_eq!(layout.step(8, -1), 5);
        assert_eq!(layout.step(5, -1), 3, "back across the heading");
        assert_eq!(
            layout.step(2, -1),
            0,
            "above the first line: the first photo"
        );
        assert_eq!(layout.step(5, 9), 9, "below the last line: the last photo");
        assert_eq!(layout.page(), 8);
    }
}
