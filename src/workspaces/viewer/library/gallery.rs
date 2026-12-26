//! The window side of the gallery: the lines Slint builds, the scroll position, and the
//! thumbnails held for what shows. `lines` stacks the lines; `residency` decides which
//! thumbnails stay; the thumbnail threads in `io::thumbnails` make the missing ones.
use super::{
    Library, LineMetrics, Main,
    io::{
        Facts,
        thumbnails::{Job, Thumb},
    },
    order,
};
use crate::files::{
    self,
    thumbnails::{self, Size},
};
use slint::{ComponentHandle, Image, Model};
use std::{path::PathBuf, time::Duration};

/// How often the order is redone while facts that change it are still arriving.
const ORDER_PAUSE: Duration = Duration::from_millis(300);

impl Library {
    /// The gallery reported its line sizes, its scroll position or its visible height. New sizes
    /// keep the selected photo, or else the first one shown, where it was on screen.
    pub(super) fn viewport(&mut self, ui: &Main, metrics: LineMetrics, top: f32, visible: f32) {
        let anchor = self.anchor();
        if self.layout.set_view(metrics, top, visible)
            && let Some((path, offset)) = anchor
            && let Some(photo) = self.photo_at(&path)
        {
            self.layout.place(photo, offset);
        }
        self.show_lines(ui);
    }

    /// The filmstrip shows `count` photos from `first` on.
    pub(super) fn strip(&mut self, ui: &Main, first: i32, count: i32) {
        let first = usize::try_from(first).unwrap_or_default();
        let count = usize::try_from(count).unwrap_or_default();
        self.residency.set_strip(first..first + count);
        self.hold_thumbnails(ui);
    }

    /// Moves the selection by `lines` lines and `pages` screens of lines, in its column.
    pub(super) fn go_lines(&mut self, ui: &Main, lines: i32, pages: i32) {
        if let Some(photo) = self.selected_photo() {
            let by = lines.saturating_add(pages.saturating_mul(self.layout.page()));
            let target = self.layout.step(photo, by);
            self.select(ui, i32::try_from(target).unwrap_or(i32::MAX));
        }
    }

    /// The photo that keeps its place when the lines move: the selected one when it shows,
    /// else the first one shown, with how far below the top of the view its line starts.
    pub(super) fn anchor(&self) -> Option<(PathBuf, f32)> {
        let shown = self.layout.on_screen();
        let photo = self
            .selected_photo()
            .filter(|photo| self.layout.offset(*photo).is_some())
            .or((!shown.is_empty()).then_some(shown.start))?;
        let item = self.items.get(*self.visible.get(photo)?)?;
        Some((item.path().to_path_buf(), self.layout.offset(photo)?))
    }

    /// Hands Slint the lines near the view, and keeps the thumbnails in step with them.
    pub(super) fn show_lines(&mut self, ui: &Main) {
        let lines = self.layout.shown();
        if self.lines.row_count() == lines.len() {
            for (n, line) in lines.into_iter().enumerate() {
                if self.lines.row_data(n).as_ref() != Some(&line) {
                    self.lines.set_row_data(n, line);
                }
            }
        } else {
            self.lines.set_vec(lines);
        }
        ui.set_browser_lines_height(self.layout.height());
        // Only a real move is sent back, so the view's report and this answer settle at once.
        if (ui.get_browser_scroll() + self.layout.top()).abs() > 0.5 {
            ui.set_browser_scroll(-self.layout.top());
        }
        self.residency.set_gallery(self.layout.on_screen());
        self.hold_thumbnails(ui);
    }

    /// Drops the thumbnails far from what shows and asks for the missing ones near it.
    pub(super) fn hold_thumbnails(&mut self, ui: &Main) {
        let selected = self.selected_photo();
        let far: Vec<usize> = self
            .holding
            .iter()
            .copied()
            .filter(|item| {
                !self
                    .photo_of(*item)
                    .is_some_and(|photo| self.residency.keeps(photo, selected))
            })
            .collect();
        for item in far {
            self.drop_thumbnail(item);
        }
        let size = if ui.get_browser_view() == 4 {
            Size::XLarge
        } else {
            Size::Large
        };
        let jobs = self
            .residency
            .wanted(selected, self.visible.len())
            .into_iter()
            .filter_map(|photo| {
                let item = &self.items[self.visible[photo]];
                (!item.failed && item.thumb.is_none_or(|held| held < size)).then(|| Job {
                    path: item.path().to_path_buf(),
                    size,
                })
            })
            .collect();
        self.thumbnails.want(jobs, self.taken);
    }

    pub(super) fn drop_thumbnail(&mut self, item: usize) {
        self.holding.remove(&item);
        if item >= self.items.len() {
            return;
        }
        let photo = self.photo_of(item);
        let entry = &mut self.items[item];
        entry.thumb = None;
        entry.row.thumb = Image::default();
        if let Some(photo) = photo {
            self.rows.set_row_data(photo, entry.row.clone());
        }
    }

    /// Shows a thumbnail that arrived while its photo is still near what shows.
    pub(super) fn take_thumbnail(&mut self, ui: &Main, thumb: Thumb) {
        self.taken = self.taken.max(thumb.number);
        let Some(item) = self.items.find(&thumb.path) else {
            return;
        };
        // A size that only the thumbnail gave moves the photo in a sort by pixels, and may bring a
        // photo that a shape filter hid back into the list; it is kept even when the photo is not
        // shown now.
        if let Some(dims) = thumb.dims {
            let entry = &mut self.items[item];
            entry.row.dims = dims_text(dims).into();
            self.order_due |=
                entry.pixels != Some(dims) && order::Settings::read(ui).0.uses_pixels();
            entry.pixels = Some(dims);
        }
        let Some(photo) = self.photo_of(item) else {
            return;
        };
        if !self.residency.keeps(photo, self.selected_photo()) {
            return;
        }
        let turn = if thumb.upright {
            0
        } else {
            self.turn_of(&thumb.path)
        };
        let entry = &mut self.items[item];
        if entry.thumb.is_none_or(|held| held <= thumb.size) {
            entry.row.thumb = Image::from_rgba8(super::turning::turned(thumb.pixels, turn));
            entry.upright = thumb.upright;
            entry.thumb = Some(thumb.size);
            self.holding.insert(item);
        }
        self.rows.set_row_data(photo, entry.row.clone());
        // A thumbnail stands in only where nothing is kept: the photo kept stays as it is.
        if self.selected.as_deref() == Some(thumb.path.as_path())
            && !self.preview_ready
            && !ui.get_browser_preview_pending()
        {
            ui.set_browser_preview(entry.row.thumb.clone());
        }
    }

    /// Marks a photo whose thumbnail could not be made, so it is not asked for again.
    pub(super) fn unreadable(
        &mut self,
        ui: &Main,
        number: u64,
        path: &std::path::Path,
        error: String,
    ) {
        self.taken = self.taken.max(number);
        let Some(item) = self.items.find(path) else {
            return;
        };
        let entry = &mut self.items[item];
        entry.failed = true;
        entry.row.dims = "Unavailable".into();
        entry.structure = error.clone();
        if let Some(photo) = self.photo_of(item) {
            self.rows.set_row_data(photo, self.items[item].row.clone());
        }
        self.details(ui);
        ui.set_browser_status(format!("{}: {error}", files::label(path)).into());
    }

    /// Takes the facts of listed photos. When they change the order, the order is redone at
    /// most every `ORDER_PAUSE` while more arrive, so thousands of photos sort a few times only.
    pub(super) fn take_facts(&mut self, ui: &Main, facts: Vec<Facts>) {
        let reorders = order::Settings::read(ui).0.uses_facts();
        let mut labelled = false;
        let mut turned = false;
        for fact in facts {
            let Some(item) = self.items.find(&fact.path) else {
                continue;
            };
            self.take_turn(&fact.path, fact.turn);
            let entry = &mut self.items[item];
            turned |= entry.turn != 0;
            entry.known = true;
            if let Some(bytes) = fact.bytes {
                entry.size_bytes = bytes;
                entry.row.size = files::size_text(bytes).into();
            }
            entry.row.date = fact.date.as_str().into();
            entry.date = fact.date;
            entry.modified = fact.modified;
            entry.position = fact.position;
            // A search may be for a patient, whose files were not known by name before.
            #[cfg(feature = "medical")]
            {
                labelled |= fact.scan.is_some();
                entry.scan = fact.scan;
            }
            // The sidecar's labels; a photo is not tagged before its sidecar is read.
            if let Some(found) = fact.labels
                && !entry.labels_settled
                && !self.labelling.contains_key(&fact.path)
            {
                entry.foreign = !found.ours;
                if !found.labels.is_empty() {
                    entry.tags = found.labels.tags;
                    entry.caption = found.labels.caption;
                    labelled = true;
                }
            }
            if let Some(dims) = fact
                .dims
                .map(|dims| super::turning::turned_size(dims, entry.turn))
                && !entry.failed
                && matches!(entry.kind, files::FileKind::Photo | files::FileKind::Video)
            {
                entry.row.dims = if entry.kind == files::FileKind::Video {
                    format!("{} video", dims_text(dims)).into()
                } else {
                    dims_text(dims).into()
                };
                entry.pixels = Some(dims);
            }
            if !reorders && let Some(photo) = self.photo_of(item) {
                self.rows.set_row_data(photo, self.items[item].row.clone());
            }
        }
        // The one chosen may be among them, its turn not known before.
        if turned {
            self.show_turns(ui);
        }
        // Tags from sidecars change the tag list and what a tag filter shows.
        self.order_due |= reorders || labelled;
        self.settle(ui);
    }

    /// Redoes a waiting order once its pause has passed or the last facts are in.
    pub(super) fn settle(&mut self, ui: &Main) {
        if self.order_due
            && (self.ordered.elapsed() >= ORDER_PAUSE || self.items.iter().all(|i| i.known))
        {
            self.order_due = false;
            self.ordered = std::time::Instant::now();
            self.refresh(ui);
        }
    }

    /// Pauses the thumbnail work while the window is hidden, as while StegoCode is open, and
    /// resumes it when the window shows again.
    pub(super) fn follow_window(&mut self, ui: &Main) {
        // The cache switch belongs to the process; this window's Settings shows its state.
        if ui.get_thumbnail_cache() != thumbnails::switched_on() {
            ui.set_thumbnail_cache(thumbnails::switched_on());
        }
        let showing = ui.window().is_visible();
        if showing != self.showing {
            self.showing = showing;
            self.thumbnails.pause(!showing);
            if showing {
                self.hold_thumbnails(ui);
            }
        }
    }

    /// Asks again for the facts of renamed photos whose facts had not arrived under the old
    /// path.
    pub(super) fn relist_unknown(&self, paths: &[PathBuf]) {
        let waiting = paths
            .iter()
            .filter(|path| {
                self.items
                    .find(path)
                    .is_some_and(|item| !self.items[item].known)
            })
            .cloned()
            .collect();
        self.thumbnails.list(self.scan_id(), waiting);
    }

    /// The position in the shown order of the selected photo.
    pub(super) fn selected_photo(&self) -> Option<usize> {
        self.photo_at(self.selected.as_deref()?)
    }

    pub(super) fn photo_at(&self, path: &std::path::Path) -> Option<usize> {
        self.photo_of(self.items.find(path)?)
    }

    /// The position in the shown order of item `item`, when it shows.
    pub(super) fn photo_of(&self, item: usize) -> Option<usize> {
        self.position.get(item).copied().flatten()
    }
}

/// Pixel dimensions as the list shows them.
pub(super) fn dims_text((width, height): (u32, u32)) -> String {
    format!("{width} × {height}")
}
