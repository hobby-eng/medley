//! Which thumbnails the window holds: those of the photos the gallery and the filmstrip show,
//! a screen beyond them for scrolling, and the selected photo's neighbours. Thumbnails further
//! away are dropped, so memory grows with the window, never with the folder.
use std::{collections::HashSet, ops::Range};

/// Photos on each side of the selection that keep their thumbnails.
const AROUND_SELECTION: usize = 2;

/// What the gallery and the filmstrip show, by index in the shown order.
#[derive(Default)]
pub(super) struct Residency {
    gallery: Range<usize>,
    strip: Range<usize>,
}

impl Residency {
    /// Takes the photos the gallery shows now.
    pub fn set_gallery(&mut self, shown: Range<usize>) {
        self.gallery = shown;
    }

    /// Takes the photos the filmstrip shows now.
    pub fn set_strip(&mut self, shown: Range<usize>) {
        self.strip = shown;
    }

    /// The photos to have thumbnails for, most urgent first: what shows, then the selection's
    /// neighbours, then a screen ahead of and behind each view. Indices stay below `total`.
    pub fn wanted(&self, selected: Option<usize>, total: usize) -> Vec<usize> {
        let mut order = Vec::new();
        let mut seen = HashSet::new();
        let mut add = |range: Range<usize>| {
            for photo in range.start.min(total)..range.end.min(total) {
                if seen.insert(photo) {
                    order.push(photo);
                }
            }
        };
        add(self.gallery.clone());
        add(self.strip.clone());
        if let Some(photo) = selected {
            add(around(photo..photo + 1, AROUND_SELECTION));
        }
        for shown in [&self.gallery, &self.strip] {
            let screen = shown.len();
            add(shown.end..shown.end + screen);
            add(shown.start.saturating_sub(screen)..shown.start);
        }
        order
    }

    /// Whether the thumbnail of `photo` stays: within two screens of what a view shows, or next
    /// to the selection.
    pub fn keeps(&self, photo: usize, selected: Option<usize>) -> bool {
        let near = |shown: &Range<usize>| around(shown.clone(), 2 * shown.len()).contains(&photo);
        near(&self.gallery)
            || near(&self.strip)
            || selected.is_some_and(|s| around(s..s + 1, AROUND_SELECTION).contains(&photo))
    }
}

/// `range` widened by `extra` on each side.
fn around(range: Range<usize>, extra: usize) -> Range<usize> {
    range.start.saturating_sub(extra)..range.end.saturating_add(extra)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shown_photos_come_first_and_far_ones_are_dropped() {
        let mut residency = Residency::default();
        residency.set_gallery(100..130);
        residency.set_strip(300..310);
        let wanted = residency.wanted(Some(500), 10_000);
        assert_eq!(wanted[..30], (100..130).collect::<Vec<_>>()[..]);
        assert_eq!(wanted[30..40], (300..310).collect::<Vec<_>>()[..]);
        assert_eq!(wanted[40..45], [498, 499, 500, 501, 502]);
        assert!(wanted.contains(&159) && wanted.contains(&70) && !wanted.contains(&69));
        let unique: std::collections::HashSet<_> = wanted.iter().collect();
        assert_eq!(unique.len(), wanted.len(), "each photo once");
        assert!(residency.keeps(40, None) && residency.keeps(189, None));
        assert!(!residency.keeps(39, None) && !residency.keeps(400, None));
        assert!(residency.keeps(502, Some(500)) && !residency.keeps(503, Some(500)));
        let kept = (0..10_000)
            .filter(|p| residency.keeps(*p, Some(500)))
            .count();
        assert_eq!(
            kept,
            150 + 50 + 5,
            "bounded by the views, not by the folder"
        );
        assert!(residency.wanted(None, 120).iter().all(|p| *p < 120));
    }
}
