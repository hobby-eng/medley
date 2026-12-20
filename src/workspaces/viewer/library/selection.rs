//! Several photos chosen at once. A plain click chooses one photo; Ctrl+click adds a photo to the
//! selection or takes it out; Shift+click selects the run from the photo clicked before, and
//! Ctrl+Shift+click adds that run. Select all, Select none and Invert selection work on the shown
//! photos. A photo of the selection is marked in its row, so the mark follows renames and
//! survives a new order.
//!
//! Only shown photos stay marked: a search or a filter that hides a photo takes it out of the
//! selection. Commands for many photos (convert, rename, duplicates, tags) act on the selection
//! when there is one, else on every shown photo; commands for "these photos" act on the
//! selection, else on the current photo.
use super::{Library, Main, Request};
use crate::files::{self, FileKind};
use slint::{ComponentHandle, Model};
use std::sync::atomic::Ordering;
use std::{cell::RefCell, path::PathBuf, rc::Rc};

impl Library {
    /// A click on shown photo `index`, with Ctrl (`add`) and Shift (`range`) as they were held.
    pub(super) fn pick(&mut self, ui: &Main, index: i32, add: bool, range: bool) {
        let Some(photo) = usize::try_from(index)
            .ok()
            .filter(|p| *p < self.visible.len())
        else {
            return;
        };
        if range {
            let from = self
                .shift_from
                .as_deref()
                .and_then(|path| self.items.find(path))
                .and_then(|item| self.photo_of(item))
                .or(self.selected_photo())
                .unwrap_or(photo);
            // Further Shift+clicks select from the same photo.
            self.shift_from = Some(self.items[self.visible[from]].path().to_path_buf());
            if !add {
                self.mark_shown(|_, _| false);
            }
            let run = from.min(photo)..=from.max(photo);
            self.mark_shown(|p, marked| marked || run.contains(&p));
        } else {
            if add {
                // The photo chosen before joins, so Ctrl+click on a second photo selects both.
                if self.marked().is_empty()
                    && let Some(current) = self.selected_photo()
                {
                    self.mark_shown(|p, marked| marked || p == current);
                }
                self.mark_shown(|p, marked| if p == photo { !marked } else { marked });
            } else {
                self.mark_shown(|_, _| false);
            }
            self.shift_from = Some(self.items[self.visible[photo]].path().to_path_buf());
        }
        self.select(ui, index);
        self.show_marked(ui);
    }

    /// Marks every shown photo (`Some(true)`), none (`Some(false)`), or turns each mark over
    /// (`None`). With nothing marked, turning over leaves out the current photo, which counts as
    /// the selection.
    pub(super) fn mark_all(&mut self, ui: &Main, mark: Option<bool>) {
        match mark {
            Some(on) => self.mark_shown(|_, _| on),
            None => {
                let current = self
                    .marked()
                    .is_empty()
                    .then(|| self.selected_photo())
                    .flatten();
                if let Some(current) = current {
                    self.mark_shown(|p, _| p != current);
                } else {
                    self.mark_shown(|_, marked| !marked);
                }
            }
        }
        self.show_marked(ui);
    }

    /// Keeps the photo Shift+click selects from when files get new names.
    pub(super) fn follow_renames(&mut self, moves: &[(PathBuf, PathBuf)]) {
        if let Some((_, to)) = moves
            .iter()
            .find(|(from, _)| self.shift_from.as_ref() == Some(from))
        {
            self.shift_from = Some(to.clone());
        }
    }

    /// Takes the marks off photos that no longer show, after a new search, filter or listing.
    pub(super) fn unmark_hidden(&mut self) {
        for item in 0..self.items.len() {
            if self.photo_of(item).is_none() {
                self.items[item].row.marked = false;
            }
        }
    }

    /// Sets the mark of each shown photo to `mark(position, marked)`, updating changed rows.
    fn mark_shown(&mut self, mark: impl Fn(usize, bool) -> bool) {
        for (photo, item) in self.visible.iter().enumerate() {
            let entry = &mut self.items[*item];
            let wanted = mark(photo, entry.row.marked);
            if wanted != entry.row.marked {
                entry.row.marked = wanted;
                self.rows.set_row_data(photo, entry.row.clone());
            }
        }
    }

    /// Tells the window how many shown photos are marked.
    pub(super) fn show_marked(&self, ui: &Main) {
        ui.set_browser_marked(i32::try_from(self.marked().len()).unwrap_or(i32::MAX));
        self.show_starred(ui);
    }

    /// The marked photos that show, as items, in the order shown.
    pub(super) fn marked(&self) -> Vec<usize> {
        self.visible
            .iter()
            .copied()
            .filter(|item| self.items[*item].row.marked)
            .collect()
    }

    /// The photos a command for many photos acts on: the marked ones, else every shown one.
    /// Books, music and video are left out: these commands read or rename photos.
    pub(super) fn batch_items(&self) -> Vec<usize> {
        self.batch_items_from(1)
    }

    /// The marked photos where at least `least` are, else every shown photo.
    fn batch_items_from(&self, least: usize) -> Vec<usize> {
        let marked = self.marked();
        let items = if marked.len() >= least {
            marked
        } else {
            self.visible.clone()
        };
        items
            .into_iter()
            .filter(|item| self.items[*item].kind == FileKind::Photo)
            .collect()
    }

    /// The paths of `batch_items`, in the order shown.
    pub(super) fn batch_paths(&self) -> Vec<PathBuf> {
        self.paths_of(&self.batch_items())
    }

    /// The photos Join images lays out: the marked ones when two or more are, else every shown
    /// one, as one photo chosen alone is only the photo looked at.
    pub(super) fn join_paths(&self) -> Vec<PathBuf> {
        self.paths_of(&self.batch_items_from(2))
    }

    fn paths_of(&self, items: &[usize]) -> Vec<PathBuf> {
        items
            .iter()
            .map(|item| self.items[*item].path().to_path_buf())
            .collect()
    }

    /// The photos Compare shows: the marked ones, or the one chosen and the photo after it in
    /// the list (before it, for the last).
    pub(super) fn compare_paths(&self) -> Vec<PathBuf> {
        let photos = self.photo_targets();
        let [one] = photos.as_slice() else {
            return photos;
        };
        let shown: Vec<usize> = self
            .visible
            .iter()
            .copied()
            .filter(|item| self.items[*item].kind == FileKind::Photo)
            .collect();
        let Some(at) = shown
            .iter()
            .position(|item| self.items[*item].path() == one.as_path())
        else {
            return photos;
        };
        let other = shown
            .get(at + 1)
            .or_else(|| at.checked_sub(1).and_then(|before| shown.get(before)));
        match other {
            Some(&other) => vec![one.clone(), self.items[other].path().to_path_buf()],
            None => photos,
        }
    }

    /// Every listed photo, shown or not, in the list's order; books, music and video left out.
    #[cfg(feature = "faces")]
    pub(super) fn photo_paths(&self) -> Vec<PathBuf> {
        self.items
            .iter()
            .filter(|item| item.kind == FileKind::Photo)
            .map(|item| item.path().to_path_buf())
            .collect()
    }

    /// The photos among `targets`, for a command that reads their pixels.
    pub(super) fn photo_targets(&self) -> Vec<PathBuf> {
        self.targets()
            .into_iter()
            .filter(|path| files::kind_of(path) == Some(FileKind::Photo))
            .collect()
    }

    /// Whether photos are marked, so commands act on them.
    pub(super) fn has_selection(&self) -> bool {
        self.visible.iter().any(|item| self.items[*item].row.marked)
    }

    /// The paths a command for "these photos" acts on: the selection, else the current photo.
    pub(super) fn targets(&self) -> Vec<PathBuf> {
        if self.has_selection() {
            self.marked()
                .into_iter()
                .map(|item| self.items[item].path().to_path_buf())
                .collect()
        } else {
            self.selected.iter().cloned().collect()
        }
    }
}

impl Library {
    /// Shows the frame or page `step` from the one shown of the selected photo, as far as it goes.
    fn frame_step(&mut self, ui: &Main, step: i32) {
        let (frame, frames) = self.frames;
        let wanted = i64::try_from(frame).unwrap_or(0) + i64::from(step);
        let Ok(wanted) = usize::try_from(wanted) else {
            return;
        };
        if wanted >= frames || wanted == frame {
            return;
        }
        let Some(path) = self.selected.clone() else {
            return;
        };
        // The same selection: its photo stays chosen, and a quick second step goes on from here.
        self.frames.0 = wanted;
        let id = self.counters.selection.load(Ordering::Relaxed);
        let asked = self.counters.frame.fetch_add(1, Ordering::Relaxed) + 1;
        self.send(ui, Request::Frame(id, path, wanted, asked));
    }
}

pub(super) fn wire(ui: &Main, state: &Rc<RefCell<Library>>) {
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_frame_step(move |step| {
        if let Some(ui) = weak.upgrade() {
            library.borrow_mut().frame_step(&ui, step);
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_browser_pick(move |index, add, range| {
        if let Some(ui) = weak.upgrade() {
            library.borrow_mut().pick(&ui, index, add, range);
        }
    });
    let marking = |mark: Option<bool>| {
        let (weak, library) = (ui.as_weak(), state.clone());
        move || {
            if let Some(ui) = weak.upgrade() {
                library.borrow_mut().mark_all(&ui, mark);
            }
        }
    };
    ui.on_select_all(marking(Some(true)));
    ui.on_select_none(marking(Some(false)));
    ui.on_invert_selection(marking(None));
}
