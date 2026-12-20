//! A video played in Preview: FFmpeg reads the file at the pace it plays and sends its frames
//! and its sound, each on a pipe; a thread keeps the newest frame, which the window takes up to
//! sixty times a second, and the sound goes on to the system's sound player, opened first so the
//! picture does not run ahead of it. Whatever may wait (asking `ffprobe` the video's size and
//! length, opening the sound player, starting FFmpeg) happens on a thread of its own, which the
//! window then takes up. Pause and a seek stop FFmpeg and start it again from the place asked;
//! another file chosen, another view or workspace, the window closing or StegoCode opening
//! stops the video.
use super::{Main, Playback};
use slint::{ComponentHandle, Rgba8Pixel, SharedPixelBuffer, Timer, TimerMode};
use std::{
    cell::RefCell,
    io::Read,
    path::PathBuf,
    rc::{Rc, Weak},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

/// The largest frame played, each way; a video is fitted in, its proportions kept.
const LARGEST: u32 = 1280;

/// How often the window looks while frames come, and while the video stands.
const RUNNING: Duration = Duration::from_millis(16);
const STANDING: Duration = Duration::from_millis(200);

/// What the frame thread leaves for the window: the newest frame, and whether the video ended.
#[derive(Default)]
struct Shared {
    frame: Mutex<Option<SharedPixelBuffer<Rgba8Pixel>>>,
    ended: AtomicBool,
}

/// A video under way: FFmpeg, the sound player it feeds, where it started and when. Dropping it
/// stops the sound player first, then FFmpeg.
struct Running {
    speaker: Option<std::process::Child>,
    _playing: crate::platform::video::Playing,
    shared: Arc<Shared>,
    from: f64,
    started: Instant,
}

impl Drop for Running {
    fn drop(&mut self) {
        if let Some(speaker) = self.speaker.as_mut() {
            let _ = speaker.kill();
            let _ = speaker.wait();
        }
    }
}

/// What a start on its thread gives: the video's size and length when they were asked, and the
/// video under way.
struct Started {
    shape: Option<((u32, u32), f64)>,
    running: Running,
}

/// What a start on its thread leaves for the window.
type Slot = Arc<Mutex<Option<Result<Started, String>>>>;

/// A start under way on its thread; the window takes what it gives, and a thread that ended
/// without giving anything failed.
struct Coming {
    slot: Slot,
    thread: Option<std::thread::JoinHandle<()>>,
}

/// The player of one window: the video and where it stands. The video is known by its file, as
/// its row moves when the list is sorted again.
#[derive(Default)]
struct Player {
    path: Option<PathBuf>,
    /// The frames' size and the length, known once asked.
    shape: Option<((u32, u32), f64)>,
    /// Where a paused video stands, or where a start under way begins.
    at: f64,
    running: Option<Running>,
    coming: Option<Coming>,
}

impl Player {
    /// A player for the video at `path`, standing at its start.
    fn new(path: PathBuf) -> Self {
        Self {
            path: Some(path),
            ..Self::default()
        }
    }

    /// Whether it plays the video at `path`.
    fn holds(&self, path: &PathBuf) -> bool {
        self.path.as_ref() == Some(path)
    }

    /// The length in seconds, 0 while unknown.
    fn duration(&self) -> f64 {
        self.shape.map_or(0.0, |(_, seconds)| seconds)
    }

    /// Where the video stands now.
    fn position(&self) -> f64 {
        let duration = self.duration();
        match &self.running {
            Some(running) => running.from + running.started.elapsed().as_secs_f64(),
            None => self.at,
        }
        .min(if duration > 0.0 { duration } else { f64::MAX })
    }

    /// Starts the video from `from` seconds on a thread: its size and length first when not yet
    /// known, then the sound player, which takes a moment to start, then FFmpeg.
    fn start(&mut self, from: f64) {
        let Some(path) = self.path.clone() else {
            return;
        };
        self.running = None;
        self.at = from;
        let known = self.shape;
        let slot: Slot = Arc::default();
        let given = slot.clone();
        let spawned = std::thread::Builder::new()
            .name("viewer-video-start".into())
            .spawn(move || {
                let shape = known.unwrap_or_else(|| measure(&path));
                // A start no longer wanted opens nothing.
                if Arc::strong_count(&given) == 1 {
                    return;
                }
                let started = begin(&path, from, shape.0).map(|running| Started {
                    shape: known.is_none().then_some(shape),
                    running,
                });
                if let Ok(mut given) = given.lock() {
                    *given = Some(started);
                }
            });
        let thread = match spawned {
            Ok(thread) => Some(thread),
            Err(error) => {
                *slot
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) =
                    Some(Err(format!("The video could not start: {error}")));
                None
            }
        };
        self.coming = Some(Coming { slot, thread });
    }

    /// Takes up a start that finished; an error says why it did not.
    fn take_started(&mut self) -> Result<(), String> {
        let Some(coming) = &self.coming else {
            return Ok(());
        };
        let done = coming.slot.lock().ok().and_then(|mut slot| slot.take());
        match done {
            None if coming
                .thread
                .as_ref()
                .is_some_and(std::thread::JoinHandle::is_finished) =>
            {
                self.coming = None;
                Err("The video could not start.".into())
            }
            None => Ok(()),
            Some(Ok(started)) => {
                self.coming = None;
                if let Some(shape) = started.shape {
                    self.shape = Some(shape);
                }
                self.running = Some(started.running);
                Ok(())
            }
            Some(Err(error)) => {
                self.coming = None;
                Err(error)
            }
        }
    }

    /// Whether it plays or is starting to.
    fn going(&self) -> bool {
        self.running.is_some() || self.coming.is_some()
    }

    /// Stops the video where it stands, to go on from there.
    fn pause(&mut self) {
        if self.running.is_some() {
            self.at = self.position();
        }
        self.running = None;
        self.coming = None;
    }

    /// Stops the video and lets it go.
    fn stop(&mut self) {
        *self = Self::default();
    }
}

/// The video's frame size and length in seconds: from `ffprobe` and the container.
fn measure(path: &std::path::Path) -> ((u32, u32), f64) {
    let facts = crate::media::video::facts(path).unwrap_or_default();
    let size = crate::platform::video::shape(path).map_or_else(
        || frame_size(facts.width, facts.height),
        |(width, height)| frame_size(Some(width), Some(height)),
    );
    let seconds = facts.seconds.or_else(|| {
        let length = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
        crate::platform::video::probe(path)
            .and_then(|said| crate::media::video::from_probe(&said, length).seconds)
    });
    (
        size,
        seconds.filter(|s| s.is_finite() && *s > 0.0).unwrap_or(0.0),
    )
}

/// Starts FFmpeg from `from` seconds with the sound player before it, and the threads that
/// carry the frames and the sound.
fn begin(path: &std::path::Path, from: f64, size: (u32, u32)) -> Result<Running, String> {
    let mut speaker = open_speaker();
    let playing = crate::platform::video::play(path, from, size, speaker.is_some());
    let mut playing = match playing {
        Ok(playing) => playing,
        Err(error) => {
            if let Some(speaker) = speaker.as_mut() {
                let _ = speaker.kill();
                let _ = speaker.wait();
            }
            return Err(error);
        }
    };
    let shared = Arc::new(Shared::default());
    let frames = playing.frames.stdout.take();
    let sound = playing.sound.as_mut().and_then(|sound| sound.stdout.take());
    let input = speaker.as_mut().and_then(|speaker| speaker.stdin.take());
    // Held from here, so whatever fails below stops the sound player and FFmpeg.
    let running = Running {
        speaker,
        _playing: playing,
        shared: shared.clone(),
        from,
        started: Instant::now(),
    };
    let frames = frames.ok_or("FFmpeg gave no frames.")?;
    std::thread::Builder::new()
        .name("viewer-video".into())
        .spawn(move || read_frames(frames, size, &shared))
        .map_err(|e| format!("The video could not start: {e}"))?;
    if let (Some(mut sound), Some(mut input)) = (sound, input) {
        // Ends when FFmpeg or the sound player is stopped, whichever comes first.
        let _ = std::thread::Builder::new()
            .name("viewer-video-sound".into())
            .spawn(move || {
                let _ = std::io::copy(&mut sound, &mut input);
            });
    }
    Ok(running)
}

/// The system's sound player, where Medley plays sound; none otherwise, and the video is silent.
fn open_speaker() -> Option<std::process::Child> {
    #[cfg(feature = "music")]
    return crate::platform::audio::open_buffered(48_000, 2, true).ok();
    #[cfg(not(feature = "music"))]
    None
}

/// Reads frames of `width` × `height` RGBA until the pipe ends, keeping the newest.
fn read_frames(mut frames: impl Read, (width, height): (u32, u32), shared: &Shared) {
    loop {
        let mut buffer = SharedPixelBuffer::<Rgba8Pixel>::new(width, height);
        if buffer.as_bytes().is_empty() || frames.read_exact(buffer.make_mut_bytes()).is_err() {
            break;
        }
        if let Ok(mut newest) = shared.frame.lock() {
            *newest = Some(buffer);
        }
    }
    shared.ended.store(true, Ordering::Relaxed);
}

/// The size frames are made at: the video's own proportions within the largest frame, even
/// numbers each way, as FFmpeg's scalers like them.
fn frame_size(width: Option<u32>, height: Option<u32>) -> (u32, u32) {
    let (Some(width), Some(height)) = (width.filter(|w| *w > 0), height.filter(|h| *h > 0)) else {
        return (LARGEST, LARGEST * 9 / 16);
    };
    let scale = (f64::from(LARGEST) / f64::from(width.max(height))).min(1.0);
    let even = |side: u32| {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a side between 2 and LARGEST"
        )]
        let scaled = (f64::from(side) * scale).round() as u32;
        (scaled / 2 * 2).clamp(2, LARGEST)
    };
    (even(width), even(height))
}

/// A time as the bar shows it.
fn clock(seconds: f64) -> String {
    crate::files::clock_text(seconds.max(0.0))
}

/// Shows where the player stands.
fn show(ui: &Main, player: &Player) {
    let playback = ui.global::<Playback>();
    playback.set_playing(player.path.is_some());
    playback.set_paused(!player.going());
    #[expect(clippy::cast_possible_truncation, reason = "seconds shown")]
    playback.set_position(player.position() as f32);
    #[expect(clippy::cast_possible_truncation, reason = "seconds shown")]
    playback.set_duration(player.duration() as f32);
    playback.set_time(
        format!(
            "{} / {}",
            clock(player.position()),
            clock(player.duration())
        )
        .into(),
    );
}

/// How often the window looks: quickly while frames come or a start is under way, slowly while
/// the video stands; never without one.
fn every(player: &Player) -> Option<Duration> {
    player
        .path
        .as_ref()
        .map(|_| if player.going() { RUNNING } else { STANDING })
}

/// Connects Preview's video controls: Play and Pause, the bar to seek, and Stop. `chosen` gives
/// the file chosen, when that is a video.
pub(super) fn wire(ui: &Main, chosen: impl Fn(&Main) -> Option<PathBuf> + 'static) {
    let player = Rc::new(RefCell::new(Player::default()));
    let timer = Rc::new(Timer::default());
    let chosen = Rc::new(chosen);
    // Each tick takes up a start, takes the newest frame, moves the bar, and stops the video
    // where it should.
    let tick: Rc<dyn Fn()> = {
        let (weak, player, timer, chosen) = (
            ui.as_weak(),
            player.clone(),
            Rc::downgrade(&timer),
            chosen.clone(),
        );
        Rc::new(move || {
            let Some(ui) = weak.upgrade() else { return };
            let mut player = player.borrow_mut();
            // Another file may be chosen now, as when the video went to the trash.
            let gone = !chosen(&ui).is_some_and(|chosen| player.holds(&chosen))
                || ui.get_browser_view() != 3
                || ui.get_workspace() != 0
                || !ui.window().is_visible()
                || crate::platform::tools_held();
            let mut failed = None;
            if gone {
                player.stop();
                ui.global::<Playback>().set_frame(slint::Image::default());
            } else {
                if let Err(error) = player.take_started() {
                    player.stop();
                    failed = Some(error);
                }
                if let Some(running) = &player.running {
                    let frame = running.shared.frame.lock().ok().and_then(|mut f| f.take());
                    let ended = running.shared.ended.load(Ordering::Relaxed);
                    if let Some(frame) = frame {
                        ui.global::<Playback>()
                            .set_frame(slint::Image::from_rgba8(frame));
                    } else if ended {
                        // At the end the last frame stays, standing at the start for another go.
                        player.running = None;
                        player.at = 0.0;
                    }
                }
            }
            show(&ui, &player);
            if let Some(error) = failed {
                ui.set_browser_status(error.into());
            }
            if let Some(timer) = Weak::upgrade(&timer) {
                match every(&player) {
                    None => timer.stop(),
                    Some(every) if timer.interval() != every => timer.set_interval(every),
                    Some(_) => {}
                }
            }
        })
    };
    // After a click: shown at once, and looked at as often as the player needs.
    let after = {
        let (timer, tick) = (timer, tick);
        Rc::new(move |ui: &Main, player: &Player| {
            show(ui, player);
            match every(player) {
                None => timer.stop(),
                Some(every) => {
                    let tick = tick.clone();
                    timer.start(TimerMode::Repeated, every, move || tick());
                }
            }
        })
    };
    let playback = ui.global::<Playback>();
    {
        let (weak, player, chosen, after) = (ui.as_weak(), player.clone(), chosen, after.clone());
        playback.on_toggle(move || {
            let Some(ui) = weak.upgrade() else { return };
            let fresh = chosen(&ui);
            let mut player = player.borrow_mut();
            if player.going() {
                player.pause();
            } else {
                // Another video chosen since this one stopped starts that one.
                if !fresh.as_ref().is_some_and(|fresh| player.holds(fresh)) {
                    let Some(path) = fresh else { return };
                    *player = Player::new(path);
                }
                let at = player.at;
                player.start(at);
            }
            after(&ui, &player);
        });
    }
    {
        let (weak, player, after) = (ui.as_weak(), player.clone(), after.clone());
        playback.on_seek(move |share| {
            let Some(ui) = weak.upgrade() else { return };
            let mut player = player.borrow_mut();
            let duration = player.duration();
            if player.path.is_none() || duration <= 0.0 {
                return;
            }
            let at = f64::from(share).clamp(0.0, 1.0) * duration;
            if player.going() {
                player.start(at);
            } else {
                player.at = at;
            }
            after(&ui, &player);
        });
    }
    {
        let (weak, player, after) = (ui.as_weak(), player, after);
        playback.on_stop(move || {
            let Some(ui) = weak.upgrade() else { return };
            let mut player = player.borrow_mut();
            player.stop();
            ui.global::<Playback>().set_frame(slint::Image::default());
            after(&ui, &player);
        });
    }
}

/// Whether FFmpeg is there to play videos with.
pub(super) fn available() -> bool {
    crate::platform::video::can_play()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_keep_the_video_proportions_within_the_largest() {
        assert_eq!(frame_size(Some(1920), Some(1080)), (1280, 720));
        assert_eq!(frame_size(Some(1080), Some(1920)), (720, 1280));
        assert_eq!(frame_size(Some(640), Some(480)), (640, 480));
        assert_eq!(frame_size(Some(641), Some(361)), (640, 360));
        assert_eq!(frame_size(None, Some(10)), (1280, 720));
        assert_eq!(frame_size(Some(3), Some(1)), (2, 2), "never below two");
    }

    /// A second of FFmpeg's test picture starts on its thread: its size and length are found,
    /// frames come, and pausing stops it where it stood; where FFmpeg is missing nothing plays.
    #[test]
    fn a_video_starts_on_its_thread_and_pauses() {
        if !available() {
            return;
        }
        let base = crate::files::scratch_folder("player");
        let path = base.join("test.mkv");
        let made = std::process::Command::new("/usr/bin/ffmpeg")
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "testsrc=size=64x48:rate=10:duration=2",
            ])
            .arg(&path)
            .status()
            .is_ok_and(|status| status.success());
        if made {
            let mut player = Player::new(path.clone());
            player.start(0.0);
            let waited = Instant::now();
            while player.running.is_none() && waited.elapsed() < Duration::from_secs(20) {
                player.take_started().unwrap();
                std::thread::sleep(Duration::from_millis(20));
            }
            assert_eq!(player.shape.map(|(size, _)| size), Some((64, 48)));
            assert!(
                (player.duration() - 2.0).abs() < 0.2,
                "{}",
                player.duration()
            );
            let shared = player.running.as_ref().unwrap().shared.clone();
            let waited = Instant::now();
            while shared.frame.lock().unwrap().is_none()
                && waited.elapsed() < Duration::from_secs(20)
            {
                std::thread::sleep(Duration::from_millis(20));
            }
            assert!(shared.frame.lock().unwrap().is_some(), "a frame came");
            player.pause();
            assert!(!player.going() && player.at >= 0.0);
        }
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn frames_are_read_until_the_pipe_ends() {
        let shared = Shared::default();
        let bytes = [1u8; 2 * 2 * 4 * 2 + 3];
        read_frames(&bytes[..], (2, 2), &shared);
        assert!(shared.ended.load(Ordering::Relaxed));
        let frame = shared.frame.lock().unwrap().take().unwrap();
        assert_eq!(frame.as_bytes(), [1u8; 16]);
    }

    #[test]
    fn a_player_stands_where_it_was_and_knows_its_video() {
        let player = Player {
            at: 12.5,
            shape: Some(((640, 360), 10.0)),
            path: Some(PathBuf::from("/v/a.mp4")),
            ..Player::default()
        };
        assert!(
            (player.position() - 10.0).abs() < 1e-9,
            "never past the end"
        );
        assert!(player.holds(&PathBuf::from("/v/a.mp4")));
        assert!(!player.holds(&PathBuf::from("/v/b.mp4")), "another file");
    }
}
