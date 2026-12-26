//! Turning videos: Rotate turns the videos chosen where they show, at once and from then on
//! (`crate::turns` keeps it), and Save puts the turn into the files (`io::turning`). The threads
//! give a video's pictures as the file has them; they are turned here, so a turn needs nothing
//! read again.
use super::{Library, Main, Playback, Request, gallery::dims_text, io, order};
use crate::files::{self, FileKind};
use crate::workspaces::viewer::TurnVideos;
use image::{ImageBuffer, Rgba, imageops};
use slint::{ComponentHandle, Image, Rgba8Pixel, SharedPixelBuffer};
use std::{
    cell::RefCell,
    collections::HashSet,
    path::{Path, PathBuf},
    rc::Rc,
};

type Pixels = SharedPixelBuffer<Rgba8Pixel>;

/// The picture turned by `quarters` clockwise.
pub(super) fn turned(pixels: Pixels, quarters: u8) -> Pixels {
    let (width, height) = (pixels.width(), pixels.height());
    let quarters = quarters % 4;
    let (w, h) = if quarters.is_multiple_of(2) {
        (width, height)
    } else {
        (height, width)
    };
    if quarters == 0 {
        return pixels;
    }
    let mut out = Pixels::new(w, h);
    {
        let from = ImageBuffer::<Rgba<u8>, &[u8]>::from_raw(width, height, pixels.as_bytes());
        let to = ImageBuffer::<Rgba<u8>, &mut [u8]>::from_raw(w, h, out.make_mut_bytes());
        // Both hold their pixels exactly, and their sides agree, so neither step fails.
        if let (Some(from), Some(mut to)) = (from, to) {
            let _ = match quarters {
                1 => imageops::rotate90_in(&from, &mut to),
                2 => imageops::rotate180_in(&from, &mut to),
                _ => imageops::rotate270_in(&from, &mut to),
            };
        }
    }
    out
}

/// `turned` for a picture the window shows; one without pixels stays as it is.
pub(super) fn turned_image(image: &Image, quarters: u8) -> Image {
    match image.to_rgba8() {
        Some(pixels) if !quarters.is_multiple_of(4) => Image::from_rgba8(turned(pixels, quarters)),
        _ => image.clone(),
    }
}

/// The size of a picture turned by `quarters`.
pub(super) fn turned_size((width, height): (u32, u32), quarters: u8) -> (u32, u32) {
    if quarters.is_multiple_of(2) {
        (width, height)
    } else {
        (height, width)
    }
}

impl Library {
    /// The turn of the video at `path`, taken up now when its facts have not come yet.
    pub(super) fn turn_of(&mut self, path: &Path) -> u8 {
        let Some(item) = self.items.get_mut(path) else {
            return 0;
        };
        if item.kind == FileKind::Video && !item.known && !item.turn_settled {
            item.turn = crate::turns::of(path);
            item.turn_settled = true;
        }
        item.turn
    }

    /// Takes the turn a listing found; one made since stays.
    pub(super) fn take_turn(&mut self, path: &Path, turn: u8) {
        if let Some(item) = self.items.get_mut(path)
            && !item.turn_settled
        {
            item.turn_settled = true;
            let more = (turn + 4 - item.turn) % 4;
            self.turn_item(path, more);
        }
    }

    /// Turns what the list keeps of the video at `path` by `quarters` more: its thumbnail and
    /// its size. A cover, or a plain picture of a film, stays upright.
    fn turn_item(&mut self, path: &Path, quarters: u8) {
        let Some(item) = self.items.get_mut(path) else {
            return;
        };
        item.turn = (item.turn + quarters) % 4;
        item.turn_settled = true;
        if !item.upright && item.row.thumb.size().width > 0 {
            item.row.thumb = turned_image(&item.row.thumb, quarters);
        }
        if let Some(size) = item.pixels.filter(|_| !item.failed) {
            let size = turned_size(size, quarters);
            item.pixels = Some(size);
            item.row.dims = format!("{} video", dims_text(size)).into();
        }
    }

    /// The videos among the files a command acts on.
    fn chosen_videos(&self) -> Vec<PathBuf> {
        let mut videos = self.targets();
        videos.retain(|path| files::kind_of(path) == Some(FileKind::Video));
        videos
    }

    /// The video Preview shows, or those chosen in the list.
    fn videos(&self, shown: bool) -> Vec<PathBuf> {
        if shown {
            self.shown_video()
        } else {
            self.chosen_videos()
        }
    }

    /// The video Preview shows, which its own buttons act on whatever is marked in the list.
    fn shown_video(&self) -> Vec<PathBuf> {
        let mut shown = Vec::from_iter(self.selected.clone());
        shown.retain(|path| files::kind_of(path) == Some(FileKind::Video));
        shown
    }

    /// The listed videos of these lengths, in bytes: `turns` knows a video by its length and
    /// moment, so an identical copy turns with it, and another name of one file is saved with it.
    /// One whose facts are still to come may be any of them.
    fn as_long(&self, lengths: &HashSet<u64>) -> Vec<PathBuf> {
        self.items
            .iter()
            .filter(|item| {
                item.kind == FileKind::Video
                    && (lengths.contains(&item.size_bytes) || !item.known && item.turn_settled)
            })
            .map(|item| item.path().to_path_buf())
            .collect()
    }

    /// Rotate on videos: shows these turned by `quarters` more, and keeps it.
    fn turn_videos(&mut self, ui: &Main, videos: &[PathBuf], quarters: u8) {
        if videos.is_empty() {
            return;
        }
        // A video saved a moment ago is not taken for one turned back.
        self.turns_tick(ui, crate::turns::Seen::now());
        // Each video's turn is known before it gets another.
        for path in videos {
            self.turn_of(path);
        }
        let kept = crate::turns::turn(videos, quarters);
        self.follow_turns(ui, videos);
        self.turns_tick(ui, crate::turns::Seen::now());
        let said = match videos {
            [one] => match self.turn_of(one) {
                0 => format!("{} shows as the file has it.", files::label(one)),
                turn => format!(
                    "{} shows turned {}° clockwise. Save puts that into the file.",
                    files::label(one),
                    u16::from(turn) * 90
                ),
            },
            many => format!(
                "Turned {} videos. Save puts that into the files.",
                many.len()
            ),
        };
        ui.set_browser_status(kept.err().unwrap_or(said).into());
    }

    /// Opens Batch's Rotate videos for the marked videos, else every one that shows.
    pub(super) fn show_turn_videos(&self, ui: &Main) {
        let videos = self.batch_videos().len();
        let dialog = ui.global::<TurnVideos>();
        dialog.set_videos(i32::try_from(videos).unwrap_or(i32::MAX));
        // Into the files only when it is asked for this time.
        dialog.set_write(false);
        ui.invoke_show_turn_videos();
    }

    /// Turns what shows of these videos as the list of turns has them now.
    fn follow_turns(&mut self, ui: &Main, videos: &[PathBuf]) {
        let mut any = false;
        for path in videos {
            let Some(item) = self.items.find(path) else {
                continue;
            };
            let more = (crate::turns::of(path) + 4 - self.turn_of(path)) % 4;
            if more == 0 {
                continue;
            }
            any = true;
            self.turn_item(path, more);
            if let Some(photo) = self.photo_of(item) {
                slint::Model::set_row_data(&*self.rows, photo, self.items[item].row.clone());
            }
            if self.selected.as_ref() == Some(path) {
                self.turn_shown(ui, more);
            }
        }
        if any && order::Settings::read(ui).0.uses_pixels() {
            self.refresh(ui);
        }
    }

    /// Takes up what changed since, up to `until`: videos saved, here or from another window, and
    /// those turned in another window.
    pub(super) fn turns_tick(&mut self, ui: &Main, until: crate::turns::Seen) {
        let Some(news) = self.turns_seen.news(until) else {
            return;
        };
        for (path, _) in &news.saved {
            self.turn_saved(ui, path);
        }
        // Another name of a file saved shows turned still, which the file says itself now.
        if !news.saved.is_empty() {
            let lengths = news.saved.iter().map(|(_, length)| *length).collect();
            for path in self.as_long(&lengths) {
                let before = self.turn_of(&path);
                if before != 0 && before != crate::turns::of(&path) {
                    self.turn_saved(ui, &path);
                }
            }
        }
        if !news.turned.is_empty() {
            self.follow_turns(ui, &self.as_long(&news.turned));
        }
        self.side
            .follow_turns(!news.turned.is_empty(), !news.saved.is_empty());
        self.show_turns(ui);
    }

    /// Turns the large picture of the video chosen, and what plays of it.
    fn turn_shown(&mut self, ui: &Main, quarters: u8) {
        if !self.preview_ready {
            if !ui.get_browser_preview_pending() {
                ui.set_browser_preview(self.selected_thumbnail());
            }
        } else if !self.preview_upright
            && let Some(pixels) = self.preview_pixels.take()
        {
            let pixels = turned(pixels, quarters);
            self.preview_pixels = Some(pixels.clone());
            ui.set_browser_preview(Image::from_rgba8(pixels));
        }
        let playback = ui.global::<Playback>();
        playback.set_offered(shown_turn(self) != 0);
        playback.invoke_turned();
        playback.invoke_peek_turned(false);
    }

    /// Whether the video at `path` shows turned beyond what its file says.
    fn turned(&self, path: &Path) -> bool {
        self.items
            .find(path)
            .is_some_and(|item| self.items[item].turn != 0)
    }

    /// Tells the menus which videos chosen have a turn to save, and Preview how far the one
    /// shown is turned.
    pub(super) fn show_turns(&self, ui: &Main) {
        let turned: Vec<PathBuf> = self
            .chosen_videos()
            .into_iter()
            .filter(|path| self.turned(path))
            .collect();
        ui.set_turned_videos(i32::try_from(turned.len()).unwrap_or(i32::MAX));
        ui.set_turned_video(
            turned
                .first()
                .map(|path| files::label(path))
                .unwrap_or_default()
                .into(),
        );
        ui.global::<Playback>()
            .set_turn(i32::from(shown_turn(self)) * 90);
    }

    /// The file of this video says its turn itself now: what shows stays until a picture made
    /// from the file as it is comes, and what was turned meanwhile is still to save.
    fn turn_saved(&mut self, ui: &Main, path: &Path) {
        // A window that does not show it leaves the file alone.
        if self.items.find(path).is_none() && !self.side.lists(path) {
            return;
        }
        let left = crate::turns::of(path);
        self.side.turn_saved(path, left);
        if let Some(item) = self.items.find(path) {
            self.holding.remove(&item);
            let entry = &mut self.items[item];
            entry.turn = left;
            entry.turn_settled = true;
            entry.known = false;
            entry.thumb = None;
            self.relist_unknown(&[path.to_path_buf()]);
            self.hold_thumbnails(ui);
        }
        if self.selected.as_deref() == Some(path) {
            let playback = ui.global::<Playback>();
            playback.set_offered(left != 0 && playback.get_offered());
            playback.invoke_turn_saved();
            playback.invoke_peek_turned(true);
            self.send(ui, Request::Select(self.selection_id(), path.to_path_buf()));
        }
    }
}

/// How far the video chosen is turned, in quarters.
fn shown_turn(library: &Library) -> u8 {
    library
        .selected
        .as_deref()
        .and_then(|path| library.items.find(path))
        .map_or(0, |item| library.items[item].turn)
}

pub(super) fn wire(ui: &Main, state: &Rc<RefCell<Library>>) {
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_turn_videos(move |quarters, shown| {
        if let Some(ui) = weak.upgrade() {
            let quarters = u8::try_from(quarters.rem_euclid(4)).unwrap_or(0);
            let mut library = library.borrow_mut();
            let videos = library.videos(shown);
            library.turn_videos(&ui, &videos, quarters);
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_save_turns(move |over, shown| {
        if let Some(ui) = weak.upgrade() {
            let library = library.borrow();
            let mut videos = library.videos(shown);
            videos.retain(|path| library.turned(path));
            // Not through the worker, whose work before it may be long: Medley may close
            // meanwhile, and waits only for what has started.
            if let Err(error) = io::turning::start(&library.events, videos, over) {
                ui.set_browser_status(error.into());
            }
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    let batch = ui.global::<TurnVideos>();
    batch.on_turn(move |quarters, write| {
        let Some(ui) = weak.upgrade() else { return };
        let quarters = u8::try_from(quarters.rem_euclid(4)).unwrap_or(0);
        let mut library = library.borrow_mut();
        let mut videos = library.batch_videos();
        library.turn_videos(&ui, &videos, quarters);
        if write {
            videos.retain(|path| library.turned(path));
            if let Err(error) = io::turning::start(&library.events, videos, true) {
                ui.set_browser_status(error.into());
            }
        }
    });
    let playback = ui.global::<Playback>();
    let weak = ui.as_weak();
    playback.on_rotate(move || {
        if let Some(ui) = weak.upgrade() {
            ui.invoke_turn_videos(1, true);
        }
    });
    let weak = ui.as_weak();
    playback.on_save_turn(move |over| {
        if let Some(ui) = weak.upgrade() {
            if over {
                ui.invoke_save_video(true);
            } else {
                ui.invoke_save_turns(false, true);
            }
        }
    });
}
