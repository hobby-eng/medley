//! A video played in Preview: FFmpeg reads the file at the pace it plays and sends its frames
//! and its sound, each on a pipe; a thread keeps the newest frame, which the window takes up to
//! sixty times a second, and the sound goes on to the system's sound player, opened first so the
//! picture does not run ahead of it. Whatever may wait (asking `ffprobe` the video's size and
//! length, opening the sound player, starting FFmpeg) happens on a thread of its own, which the
//! window then takes up. Pause and a seek stop FFmpeg and start it again from the place asked;
//! another file chosen, another view or workspace, the window closing or StegoCode opening
//! stops the video.
pub(super) mod peek;

use super::{Main, Playback, made::Made, turning};
use slint::{ComponentHandle, Rgba8Pixel, SharedPixelBuffer, Timer, TimerMode};
use std::{
    cell::RefCell,
    io::Read,
    path::PathBuf,
    rc::{Rc, Weak},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU8, Ordering},
    },
    time::{Duration, Instant},
};

/// The largest frame played, each way; a video is fitted in, its proportions kept.
const LARGEST: u32 = 1280;

/// Where in a video its thumbnail is from, in seconds.
const STILL: f64 = 1.0;

/// What shows over the video while its frame is taken.
const TAKING: &str = "Taking the frame…";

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

/// How loud the sound plays, 0 to 1, shared with the thread that carries it, so a change is
/// heard at once.
#[derive(Clone)]
struct Loudness(Arc<std::sync::atomic::AtomicU32>);

impl Default for Loudness {
    fn default() -> Self {
        Self(Arc::new(std::sync::atomic::AtomicU32::new(
            1.0_f32.to_bits(),
        )))
    }
}

impl Loudness {
    fn get(&self) -> f32 {
        f32::from_bits(self.0.load(Ordering::Relaxed))
    }

    fn set(&self, volume: f32) {
        self.0
            .store(volume.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
    }
}

/// The speeds offered, in the order a click steps through them.
const SPEEDS: [f64; 4] = [1.0, 1.5, 2.0, 0.5];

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
struct Player {
    path: Option<PathBuf>,
    /// The frames' size and the length, known once asked.
    shape: Option<((u32, u32), f64)>,
    /// The file changed since: the next start asks again.
    changed: bool,
    /// Where a paused video stands, or where a start under way begins.
    at: f64,
    /// Where the frame that still shows is from, of a video that ended and stands at its start.
    over: Option<f64>,
    running: Option<Running>,
    coming: Option<Coming>,
    /// How fast it plays, 1 the video's own pace, and how loud.
    speed: f64,
    loudness: Loudness,
    /// How its frames are turned, in quarters clockwise, shared with the thread that reads them.
    turn: Arc<AtomicU8>,
    /// Its picture alone plays, no sound player started.
    silent: bool,
    /// The largest frame, each way.
    largest: u32,
}

impl Default for Player {
    fn default() -> Self {
        Self {
            path: None,
            shape: None,
            changed: false,
            at: 0.0,
            over: None,
            running: None,
            coming: None,
            speed: 1.0,
            loudness: Loudness::default(),
            turn: Arc::default(),
            silent: false,
            largest: LARGEST,
        }
    }
}

impl Player {
    /// A player without sound, of frames at most `largest` pixels each way.
    fn silent(largest: u32) -> Self {
        Self {
            silent: true,
            largest,
            ..Self::default()
        }
    }

    /// A player for the video at `path`, standing at its start, as fast and as loud as the one
    /// before.
    fn new(path: PathBuf, before: &Self) -> Self {
        Self {
            turn: Arc::new(AtomicU8::new(crate::turns::of(&path))),
            path: Some(path),
            speed: before.speed,
            loudness: before.loudness.clone(),
            silent: before.silent,
            largest: before.largest,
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
            Some(running) => running.from + running.started.elapsed().as_secs_f64() * self.speed,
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
        self.stand(from);
        let known = self.shape.filter(|_| !self.changed);
        let (speed, largest) = (self.speed, self.largest);
        let loudness = (!self.silent).then(|| self.loudness.clone());
        let turn = self.turn.clone();
        let slot: Slot = Arc::default();
        let given = slot.clone();
        let spawned = std::thread::Builder::new()
            .name("viewer-video-start".into())
            .spawn(move || {
                let shape = known.unwrap_or_else(|| measure(&path, largest));
                // A start no longer wanted opens nothing.
                if Arc::strong_count(&given) == 1 {
                    return;
                }
                let started =
                    begin(&path, from, shape.0, speed, loudness, turn).map(|running| Started {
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
                    self.changed = false;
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

    /// Puts a video that does not play at `at` seconds.
    fn stand(&mut self, at: f64) {
        (self.at, self.over) = (at, None);
    }

    /// Stops the video where it stands, to go on from there.
    fn pause(&mut self) {
        if self.running.is_some() {
            self.at = self.position();
        }
        self.running = None;
        self.coming = None;
    }

    /// Takes up the turn the video has now, and says how far that is from the one before.
    fn follow_turn(&self) -> u8 {
        let now = self.path.as_deref().map_or(0, crate::turns::of);
        (now + 4 - self.turn.swap(now, Ordering::Relaxed) % 4) % 4
    }

    /// Stops the video and lets it go, keeping how fast and how loud it played.
    fn stop(&mut self) {
        *self = Self {
            speed: self.speed,
            loudness: self.loudness.clone(),
            silent: self.silent,
            largest: self.largest,
            ..Self::default()
        };
    }
}

/// The video's frame size and length in seconds: from `ffprobe` and the container.
fn measure(path: &std::path::Path, largest: u32) -> ((u32, u32), f64) {
    let facts = crate::media::video::facts(path).unwrap_or_default();
    let size = crate::platform::video::shape(path).map_or_else(
        || frame_size(facts.width, facts.height, largest),
        |(width, height)| frame_size(Some(width), Some(height), largest),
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

/// Starts FFmpeg from `from` seconds with the sound player before it, none without a `loudness`,
/// and the threads that carry the frames and the sound.
fn begin(
    path: &std::path::Path,
    from: f64,
    size: (u32, u32),
    speed: f64,
    loudness: Option<Loudness>,
    turn: Arc<AtomicU8>,
) -> Result<Running, String> {
    let mut speaker = loudness.as_ref().and_then(|_| open_speaker());
    let playing = crate::platform::video::play(path, from, size, speaker.is_some(), speed);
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
        .spawn(move || read_frames(frames, size, &turn, &shared))
        .map_err(|e| format!("The video could not start: {e}"))?;
    if let (Some(mut sound), Some(mut input), Some(loudness)) = (sound, input, loudness) {
        // Ends when FFmpeg or the sound player is stopped, whichever comes first.
        let _ = std::thread::Builder::new()
            .name("viewer-video-sound".into())
            .spawn(move || carry_sound(&mut sound, &mut input, &loudness));
    }
    Ok(running)
}

/// Carries 16-bit samples from FFmpeg to the sound player, each as loud as `loudness` says when
/// it passes; ends when either side is stopped.
fn carry_sound(sound: &mut impl Read, speaker: &mut impl std::io::Write, loudness: &Loudness) {
    let mut buffer = vec![0u8; 8192];
    // A sample split between two reads waits for its second byte.
    let mut held: Option<u8> = None;
    loop {
        let start = usize::from(held.is_some());
        if let Some(byte) = held.take() {
            buffer[0] = byte;
        }
        let read = match sound.read(&mut buffer[start..]) {
            Ok(0) | Err(_) => return,
            Ok(read) => read + start,
        };
        let whole = read / 2 * 2;
        if whole < read {
            held = Some(buffer[whole]);
        }
        let volume = loudness.get();
        if volume < 0.999 {
            for pair in buffer[..whole].as_chunks_mut::<2>().0 {
                let sample = f32::from(i16::from_le_bytes(*pair)) * volume;
                #[expect(clippy::cast_possible_truncation, reason = "within i16 by the volume")]
                let quieter = sample.round() as i16;
                *pair = quieter.to_le_bytes();
            }
        }
        if speaker.write_all(&buffer[..whole]).is_err() {
            return;
        }
    }
}

/// The next speed of `SPEEDS` after `now`.
fn next_speed(now: f64) -> f64 {
    let at = SPEEDS
        .iter()
        .position(|speed| (speed - now).abs() < 1e-6)
        .unwrap_or(0);
    SPEEDS[(at + 1) % SPEEDS.len()]
}

/// How far before a place that has no frame, as at the end, one is looked for, in seconds.
const BEFORE: [f64; 8] = [0.0, 0.04, 0.1, 0.2, 0.3, 0.5, 1.0, 2.0];

/// The frame at `at` seconds, or the first that `take` finds shortly before: the last of a video
/// that is over, or, where a thumbnail was to be, the first of a short one.
fn frame_at(
    at: f64,
    take: impl Fn(f64) -> Result<Vec<u8>, String>,
) -> Result<(Vec<u8>, f64), String> {
    let mut refused = None;
    for back in BEFORE {
        let at = (at - back).max(0.0);
        match take(at) {
            Ok(png) => return Ok((png, at)),
            Err(error) => refused = refused.or(Some(error)),
        }
        if at <= 0.0 {
            break;
        }
    }
    Err(refused.unwrap_or_default())
}

/// The frame at `at` seconds whole, named for the video and the time.
fn snapshot(video: &std::path::Path, at: f64) -> Result<Made, String> {
    let (png, at) = frame_at(at, |at| crate::platform::video::snapshot(video, at))?;
    let png = as_shown(video, png)?;
    let picture = image::load_from_memory(&png).map_err(|error| error.to_string())?;
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "whole seconds"
    )]
    let seconds = at.max(0.0).round() as u64;
    let (minutes, seconds) = (seconds / 60, seconds % 60);
    Ok(Made::new(
        "Frame of the video",
        video,
        &format!("frame-{minutes}m{seconds:02}s"),
        &picture,
        true,
        &format!("{} at {minutes}:{seconds:02}", crate::files::label(video)),
    ))
}

/// A frame of the video turned as Medley shows the video.
pub(super) fn as_shown(video: &std::path::Path, png: Vec<u8>) -> Result<Vec<u8>, String> {
    let turn = crate::turns::of(video);
    if turn == 0 {
        return Ok(png);
    }
    let frame = image::load_from_memory(&png).map_err(|e| e.to_string())?;
    let frame = match turn {
        1 => frame.rotate90(),
        2 => frame.rotate180(),
        _ => frame.rotate270(),
    };
    let mut out = std::io::Cursor::new(Vec::new());
    frame
        .write_to(&mut out, image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok(out.into_inner())
}

/// The system's sound player, where Medley plays sound; none otherwise, and the video is silent.
fn open_speaker() -> Option<std::process::Child> {
    #[cfg(feature = "music")]
    return crate::platform::audio::open_buffered(48_000, 2, true).ok();
    #[cfg(not(feature = "music"))]
    None
}

/// Reads frames of `width` × `height` RGBA until the pipe ends, keeping the newest, turned.
fn read_frames(
    mut frames: impl Read,
    (width, height): (u32, u32),
    turn: &AtomicU8,
    shared: &Shared,
) {
    loop {
        let mut buffer = SharedPixelBuffer::<Rgba8Pixel>::new(width, height);
        if buffer.as_bytes().is_empty() || frames.read_exact(buffer.make_mut_bytes()).is_err() {
            break;
        }
        let buffer = turning::turned(buffer, turn.load(Ordering::Relaxed));
        if let Ok(mut newest) = shared.frame.lock() {
            *newest = Some(buffer);
        }
    }
    shared.ended.store(true, Ordering::Relaxed);
}

/// The size frames are made at: the video's own proportions within the largest frame, even
/// numbers each way, as FFmpeg's scalers like them.
fn frame_size(width: Option<u32>, height: Option<u32>, largest: u32) -> (u32, u32) {
    let (Some(width), Some(height)) = (width.filter(|w| *w > 0), height.filter(|h| *h > 0)) else {
        return (largest, largest * 9 / 32 * 2);
    };
    let scale = (f64::from(largest) / f64::from(width.max(height))).min(1.0);
    let even = |side: u32| {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a side between 2 and the largest"
        )]
        let scaled = (f64::from(side) * scale).round() as u32;
        (scaled / 2 * 2).clamp(2, largest)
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
    #[expect(clippy::cast_possible_truncation, reason = "a speed shown")]
    playback.set_speed(player.speed as f32);
    playback.set_volume(player.loudness.get());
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
                        let over = player.position();
                        player.running = None;
                        player.stand(0.0);
                        player.over = Some(over);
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
    let framed = chosen.clone();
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
                    let next = Player::new(path, &player);
                    *player = next;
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
                player.stand(at);
            }
            after(&ui, &player);
        });
    }
    {
        let (weak, player, after) = (ui.as_weak(), player.clone(), after.clone());
        playback.on_skip(move |seconds| {
            let Some(ui) = weak.upgrade() else { return };
            let mut player = player.borrow_mut();
            if player.path.is_none() {
                return;
            }
            let duration = player.duration();
            let mut at = (player.position() + f64::from(seconds)).max(0.0);
            if duration > 0.0 {
                at = at.min(duration);
            }
            if player.going() {
                player.start(at);
            } else {
                player.stand(at);
            }
            after(&ui, &player);
        });
    }
    {
        let (weak, player, after) = (ui.as_weak(), player.clone(), after.clone());
        playback.on_next_speed(move || {
            let Some(ui) = weak.upgrade() else { return };
            let mut player = player.borrow_mut();
            let at = player.position();
            player.speed = next_speed(player.speed);
            // Under way, it goes on from where it stands at the new pace.
            if player.going() {
                player.start(at);
            }
            after(&ui, &player);
        });
    }
    {
        let (weak, player) = (ui.as_weak(), player.clone());
        playback.on_volume_changed(move |volume| {
            let Some(ui) = weak.upgrade() else { return };
            let player = player.borrow();
            player.loudness.set(volume);
            ui.global::<Playback>().set_volume(player.loudness.get());
        });
    }
    {
        let (weak, player, after) = (ui.as_weak(), player.clone(), after.clone());
        playback.on_snapshot(move || {
            let Some(ui) = weak.upgrade() else { return };
            // A double click asks for one frame.
            if ui.global::<Playback>().get_note() == TAKING {
                return;
            }
            let mut player = player.borrow_mut();
            // It stands while its frame is looked at. One that was not played gives the frame its
            // thumbnail shows.
            player.pause();
            let shown = framed(&ui);
            let (video, at) = match (player.path.clone(), shown) {
                (Some(path), shown) if shown.as_ref().is_none_or(|shown| *shown == path) => {
                    (path, player.over.unwrap_or(player.at))
                }
                (_, Some(shown)) => (shown, STILL),
                (_, None) => return,
            };
            after(&ui, &player);
            ui.global::<Playback>().set_note(TAKING.into());
            ui.set_browser_status(TAKING.into());
            let weak = ui.as_weak();
            let _ = std::thread::Builder::new()
                .name("viewer-video-frame".into())
                .spawn(move || {
                    let made = snapshot(&video, at);
                    let _ = weak.upgrade_in_event_loop(move |ui| {
                        let note = made.as_ref().err().cloned().unwrap_or_default();
                        // Another file chosen since took the note away: it is of the one before.
                        let playback = ui.global::<Playback>();
                        if playback.get_note() == TAKING {
                            playback.set_note(note.as_str().into());
                        }
                        match made {
                            Ok(made) => super::made::show(&ui, made),
                            Err(_) => ui.set_browser_status(note.into()),
                        }
                    });
                });
        });
    }
    {
        // The frames to come are turned as they are read; one that stands is turned here.
        let (weak, player) = (ui.as_weak(), player.clone());
        playback.on_turned(move || {
            let Some(ui) = weak.upgrade() else { return };
            let player = player.borrow();
            let more = player.follow_turn();
            // A frame read before the turn is not shown after it.
            if more != 0
                && let Some(running) = &player.running
                && let Ok(mut waiting) = running.shared.frame.lock()
            {
                *waiting = None;
            }
            let playback = ui.global::<Playback>();
            playback.set_frame(turning::turned_image(&playback.get_frame(), more));
        });
    }
    {
        // The file itself says the turn now: FFmpeg reads it again where it stood.
        let (weak, player, after) = (ui.as_weak(), player.clone(), after.clone());
        playback.on_turn_saved(move || {
            let Some(ui) = weak.upgrade() else { return };
            let mut player = player.borrow_mut();
            player.follow_turn();
            // The frames come with the turn, which may change their sides.
            player.changed = true;
            let at = player.position();
            if player.going() {
                player.start(at);
                after(&ui, &player);
            }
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
    fn the_frame_at_the_end_is_the_last_not_the_first() {
        // Frames to 9.96 s of a video whose sound goes on to 10.3 s.
        let take = |at: f64| {
            if at <= 9.96 {
                Ok(vec![1])
            } else {
                Err("none there".to_owned())
            }
        };
        let (_, at) = frame_at(10.3, take).unwrap();
        assert!((9.7..=9.96).contains(&at), "{at}");
        assert_eq!(frame_at(4.0, take).unwrap().1, 4.0);
        // One shorter than where a thumbnail is from.
        let short = |at: f64| {
            if at <= 0.4 {
                Ok(vec![1])
            } else {
                Err("none".into())
            }
        };
        assert_eq!(frame_at(STILL, short).unwrap().1, 0.0);
        let refused = frame_at(3.0, |at| Err(format!("not at {at}")));
        assert_eq!(refused, Err("not at 3".into()));
    }

    #[test]
    fn frames_keep_the_video_proportions_within_the_largest() {
        assert_eq!(frame_size(Some(1920), Some(1080), LARGEST), (1280, 720));
        assert_eq!(frame_size(Some(1080), Some(1920), LARGEST), (720, 1280));
        assert_eq!(frame_size(Some(640), Some(480), LARGEST), (640, 480));
        assert_eq!(frame_size(Some(641), Some(361), LARGEST), (640, 360));
        assert_eq!(frame_size(None, Some(10), LARGEST), (1280, 720));
        assert_eq!(
            frame_size(Some(3), Some(1), LARGEST),
            (2, 2),
            "never below two"
        );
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
            let mut player = Player::new(path.clone(), &Player::default());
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
    fn the_sound_follows_the_volume_and_the_speeds_go_round() {
        let samples: Vec<u8> = [1000i16, -2000, 3000]
            .iter()
            .flat_map(|s| s.to_le_bytes())
            .collect();
        let loudness = Loudness::default();
        loudness.set(0.5);
        let mut out = Vec::new();
        carry_sound(&mut &samples[..], &mut out, &loudness);
        let heard: Vec<i16> = out
            .chunks(2)
            .map(|pair| i16::from_le_bytes([pair[0], pair[1]]))
            .collect();
        assert_eq!(heard, [500, -1000, 1500]);
        loudness.set(3.0);
        assert!(
            (loudness.get() - 1.0).abs() < f32::EPSILON,
            "never louder than the video"
        );
        assert!((next_speed(1.0) - 1.5).abs() < 1e-9);
        assert!((next_speed(0.5) - 1.0).abs() < 1e-9, "round again");
        assert!(
            (next_speed(0.7) - 1.5).abs() < 1e-9,
            "an unknown speed starts over"
        );
    }

    #[test]
    fn frames_are_read_until_the_pipe_ends() {
        let shared = Shared::default();
        let bytes = [1u8; 2 * 2 * 4 * 2 + 3];
        read_frames(&bytes[..], (2, 2), &AtomicU8::new(0), &shared);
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
