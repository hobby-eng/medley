//! The frames of a picture played in Preview: an animation as it was made, a scan's frames or
//! slices round and round. A thread of its own draws them ahead of their time, one kept ready,
//! so a slow file plays slower and never holds up the window. Stopping leaves the frame that
//! shows, which the worker is then given as it was drawn, so edits, copies and measurements are
//! of it and of no other. Another file, another view or workspace, a step by hand, Measure and
//! StegoCode opening all stop it.
use super::io::{self, Drawn, Request, thumbnails};
use super::{Library, Main, large_view};
use crate::media::contrast::Contrast;
use crate::media::frames::play::{Motion, Player, Shown};
use crate::workspaces::viewer::{Frames, Organizer};
use slint::{ComponentHandle, Image, Rgba8Pixel, SharedPixelBuffer};
use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

/// How long the drawing thread sleeps at once, so that it stops soon after it is told to.
const NAP: Duration = Duration::from_millis(20);

/// A frame drawn, for the window and for the worker.
struct Ready {
    frame: usize,
    pixels: SharedPixelBuffer<Rgba8Pixel>,
    drawn: Box<Drawn>,
}

/// What the drawing thread leaves for the window.
#[derive(Default)]
struct Shared {
    /// The newest frame, until the window takes it.
    frame: Mutex<Option<Ready>>,
    /// Why the playing ended by itself.
    failed: Mutex<Option<String>>,
    stop: AtomicBool,
}

impl Shared {
    fn goes_on(&self) -> bool {
        !self.stop.load(Ordering::Relaxed) && !thumbnails::held()
    }
}

/// Frames under way; dropping it stops the thread.
pub(super) struct Cine {
    shared: Arc<Shared>,
    thread: JoinHandle<()>,
    /// The frame that shows, once one was played, until the worker is given it.
    shown: RefCell<Option<(usize, Box<Drawn>)>>,
}

impl Drop for Cine {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
    }
}

impl Cine {
    /// Plays the file at `path` from frame `from` on, a scan in the window `contrast` asks for.
    fn start(path: PathBuf, from: usize, contrast: Contrast) -> Result<Self, String> {
        let shared = Arc::new(Shared::default());
        let theirs = shared.clone();
        let thread = std::thread::Builder::new()
            .name("viewer-frames".into())
            .spawn(move || {
                if let Err(error) = play(&path, from, contrast, &theirs)
                    && theirs.goes_on()
                    && let Ok(mut failed) = theirs.failed.lock()
                {
                    *failed = Some(error);
                }
            })
            .map_err(|e| format!("The frames cannot be played: {e}"))?;
        Ok(Self {
            shared,
            thread,
            shown: RefCell::new(None),
        })
    }

    /// Whether a frame it drew is the one that shows.
    pub(super) fn shows(&self) -> bool {
        self.shown.borrow().is_some()
    }
}

/// Draws the frames from `from` on for as long as nobody stops it, each at its time.
fn play(path: &Path, from: usize, contrast: Contrast, shared: &Shared) -> Result<(), String> {
    let still = || shared.goes_on();
    if !still() {
        return Ok(());
    }
    // A volume is read slice by slice, never whole.
    let bytes = if crate::media::frames::is_volume(path) {
        Vec::new()
    } else {
        crate::media::picture::read_frames(path)?
    };
    let turned = io::orientation(&bytes);
    let limits = (io::SIDE, io::MEMORY);
    let mut player = Player::new(path, Arc::new(bytes), from, limits, contrast, &still)?;
    let mut due = Instant::now();
    loop {
        let Shown {
            frame,
            picture,
            greys,
            time,
        } = player.step(&still)?;
        let image = io::oriented(picture, turned);
        let (pixels, _) = io::shown(&image);
        let ready = Ready {
            frame,
            pixels,
            drawn: Box::new(Drawn { image, greys }),
        };
        // The frame before it stays its time.
        while let Some(left) = due.checked_duration_since(Instant::now())
            && !left.is_zero()
            && still()
        {
            std::thread::sleep(left.min(NAP));
        }
        if !still() {
            return Ok(());
        }
        if let Ok(mut newest) = shared.frame.lock() {
            *newest = Some(ready);
        }
        // A frame that came late is followed after its own time, never by a rush of those
        // behind it.
        due = due.max(Instant::now()) + time;
    }
}

impl Library {
    /// The frame that shows now, as the worker read it; an animation just chosen starts to move.
    pub(super) fn show_frames(&mut self, ui: &Main, frames: io::Frames) {
        // A step asked for since then, or the frames that play now, come after this one.
        let newest = self.counters.frame.load(Ordering::Relaxed);
        let late = frames.asked.is_some_and(|asked| asked != newest);
        if late && self.cine.is_some() {
            return;
        }
        self.cine = None;
        // Another frame is another photo to edit, on which nothing was found.
        self.forget_subject(ui);
        self.frames = (
            if late { self.frames.0 } else { frames.frame },
            frames.count,
        );
        ui.set_photo_frame(i32::try_from(frames.frame).unwrap_or(0));
        ui.set_photo_frames(i32::try_from(frames.count).unwrap_or(1));
        let global = ui.global::<Frames>();
        global.set_motion(match frames.motion {
            Motion::Still => 0,
            Motion::Scan => 1,
            Motion::Animation => 2,
        });
        global.set_playing(false);
        #[cfg(feature = "medical")]
        {
            self.measure_frame(ui, frames.frame, frames.content);
            super::planes::offer(ui, frames.body);
            self.show_contrast(ui, frames.greys);
        }
        // Only the medical tools look at these.
        #[cfg(not(feature = "medical"))]
        let _ = (frames.content, frames.greys, frames.body);
        if frames.asked.is_none() {
            self.move_at_once(ui);
        }
    }

    /// Starts the animation that shows, where animations move at once.
    pub(super) fn move_at_once(&mut self, ui: &Main) {
        if ui.global::<Frames>().get_motion() == 2
            && self.cine.is_none()
            && !self.stopped
            && ui.get_edit_steps() == 0
            && crate::workspaces::viewer::preferences::play_animations()
            && may_play(ui)
        {
            self.play_frames(ui);
        }
    }

    /// Another file is chosen: nothing plays until its picture shows.
    pub(super) fn no_frames(&mut self, ui: &Main) {
        self.cine = None;
        self.stopped = false;
        self.frames = (0, 1);
        ui.set_photo_frame(0);
        ui.set_photo_frames(1);
        let global = ui.global::<Frames>();
        global.set_motion(0);
        global.set_playing(false);
        #[cfg(feature = "medical")]
        {
            super::planes::offer(ui, false);
            self.show_contrast(ui, None);
        }
    }

    fn play_frames(&mut self, ui: &Main) {
        let Some(path) = self.selected.clone() else {
            return;
        };
        if self.keeps_edits(ui) {
            return;
        }
        #[cfg(feature = "medical")]
        let contrast = self.contrast.asked.clone();
        #[cfg(not(feature = "medical"))]
        let contrast = Contrast::File;
        match Cine::start(path, self.frames.0 + 1, contrast) {
            Ok(cine) => {
                // A step still being read no longer matters.
                self.counters.frame.fetch_add(1, Ordering::Relaxed);
                self.cine = Some(cine);
                ui.global::<Frames>().set_playing(true);
            }
            Err(error) => ui.set_browser_status(error.into()),
        }
    }

    /// Stops the frames where they are; the worker reads the one that shows.
    pub(super) fn stop_frames(&mut self, ui: &Main) {
        self.settle_frames(ui);
        self.cine = None;
    }

    /// Has the frames that play stand still, the worker reading the one that shows.
    pub(super) fn settle_frames(&self, ui: &Main) {
        if let Some(cine) = &self.cine {
            cine.shared.stop.store(true, Ordering::Relaxed);
            ui.global::<Frames>().set_playing(false);
            if let Some((frame, drawn)) = cine.shown.take() {
                self.ask_frame(ui, frame, Some(drawn));
            }
        }
    }

    /// Shows the frame `step` from the one that shows, as far as there are any.
    fn frame_step(&mut self, ui: &Main, step: i32) {
        let wanted = i64::try_from(self.frames.0).unwrap_or(0) + i64::from(step);
        self.go_to_frame(ui, usize::try_from(wanted).unwrap_or(0));
    }

    /// Shows this frame, or the last one there is.
    pub(super) fn go_to_frame(&mut self, ui: &Main, wanted: usize) {
        self.stop_frames(ui);
        self.stopped = true;
        let (frame, count) = self.frames;
        let wanted = wanted.min(count.saturating_sub(1));
        if wanted != frame && !self.keeps_edits(ui) {
            // It stays chosen, and a quick second step goes on from here.
            self.frames.0 = wanted;
            self.ask_frame(ui, wanted, None);
        }
    }

    /// Asks the worker for a frame of the photo that shows, `drawn` where it was played.
    pub(super) fn ask_frame(&self, ui: &Main, frame: usize, drawn: Option<Box<Drawn>>) {
        let Some(path) = self.selected.clone() else {
            return;
        };
        let id = self.counters.selection.load(Ordering::Relaxed);
        let asked = self.counters.frame.fetch_add(1, Ordering::Relaxed) + 1;
        self.send(ui, Request::Frame(id, path, frame, asked, drawn));
    }

    /// The worker keeps this frame, which has edits; whatever played meanwhile is gone.
    pub(super) fn frame_kept(&mut self, ui: &Main, frame: usize) {
        self.cine = None;
        ui.global::<Frames>().set_playing(false);
        self.frames.0 = frame;
        ui.set_photo_frame(i32::try_from(frame).unwrap_or(0));
    }

    /// The photo has edits: frames that began to play before it was known stop, and the worker
    /// says which one the edits are of.
    pub(super) fn frame_edited(&mut self, ui: &Main) {
        if ui.get_edit_steps() > 0 && self.cine.take().is_some() {
            ui.global::<Frames>().set_playing(false);
            self.ask_frame(ui, self.frames.0, None);
        }
    }

    /// Whether the photo has edits that wait to be saved, which another frame would drop; says so.
    pub(super) fn keeps_edits(&self, ui: &Main) -> bool {
        let waiting = ui.get_edit_steps() > 0;
        if waiting {
            ui.set_browser_status(
                "This frame has edits that are not saved: save or undo them first.".into(),
            );
        }
        waiting
    }

    /// Puts the newest frame up, and stops where the large photo no longer shows.
    fn frames_tick(&mut self, ui: &Main) {
        if !may_play(ui) {
            self.stop_frames(ui);
            return;
        }
        let Some(cine) = self.cine.as_ref() else {
            ui.global::<Frames>().set_playing(false);
            return;
        };
        let taken = cine.shared.frame.lock().ok().and_then(|mut f| f.take());
        if let Some(Ready {
            frame,
            pixels,
            drawn,
        }) = taken
        {
            cine.shown.replace(Some((frame, drawn)));
            self.frames.0 = frame;
            self.preview_pixels = Some(pixels.clone());
            ui.set_photo_frame(i32::try_from(frame).unwrap_or(0));
            ui.set_browser_preview(Image::from_rgba8(pixels));
            return;
        }
        let ended = cine.thread.is_finished();
        let failed = cine.shared.failed.lock().ok().and_then(|mut f| f.take());
        if ended || failed.is_some() {
            self.stop_frames(ui);
            let error = failed.unwrap_or_else(|| "The frames stopped playing.".into());
            ui.set_browser_status(error.into());
        }
    }
}

/// Whether the large photo shows, in a window that may read files, and nothing is measured on it.
fn may_play(ui: &Main) -> bool {
    #[cfg(feature = "medical")]
    let measured = ui.global::<crate::workspaces::viewer::Measure>().get_on();
    #[cfg(not(feature = "medical"))]
    let measured = false;
    large_view(ui)
        && (ui.get_full_photo() || ui.global::<Organizer>().get_browse() == 0)
        && ui.window().is_visible()
        && !measured
        && !thumbnails::held()
}

pub(super) fn wire(ui: &Main, state: &Rc<RefCell<Library>>) {
    let global = ui.global::<Frames>();
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_frame_step(move |step| {
        if let Some(ui) = weak.upgrade() {
            library.borrow_mut().frame_step(&ui, step);
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    global.on_toggle(move || {
        let Some(ui) = weak.upgrade() else { return };
        let mut library = library.borrow_mut();
        if ui.global::<Frames>().get_playing() {
            library.stop_frames(&ui);
            library.stopped = true;
        } else if may_play(&ui) {
            library.stopped = false;
            library.play_frames(&ui);
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    global.on_tick(move || {
        if let Some(ui) = weak.upgrade()
            && let Ok(mut library) = library.try_borrow_mut()
        {
            library.frames_tick(&ui);
        }
    });
}
