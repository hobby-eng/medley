//! Music: the one adapter of `symphonia`, which decodes MP3, AAC and ALAC in MP4, FLAC, Ogg
//! Vorbis, WAV and AIFF in pure Rust, and of `lofty`, which reads and writes their tags. A track's
//! facts and cover come from its tags; edited tags go into a new copy, never into the original.
//! The player decodes on a thread of its own and hands 16-bit samples to the system's sound
//! helper (`platform::audio`); it pauses while StegoCode is open.
use lofty::prelude::*;
use std::{
    path::{Path, PathBuf},
    process::{Child, ChildStdin},
    sync::mpsc,
    time::{Duration, Instant},
};
use symphonia::core::{
    audio::SampleBuffer,
    codecs::{CODEC_TYPE_NULL, Decoder, DecoderOptions},
    errors::Error as Problem,
    formats::{FormatOptions, FormatReader, SeekMode, SeekTo},
    io::MediaSourceStream,
    meta::MetadataOptions,
    probe::Hint,
    units::{Time, TimeBase},
};

/// File name extensions of the music Medley plays, in lowercase.
pub const EXTENSIONS: &[&str] = &[
    "mp3", "m4a", "aac", "flac", "ogg", "oga", "wav", "aif", "aiff",
];

/// Whether the path ends in an extension Medley plays.
pub fn is_music(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
}

/// The largest cover kept from a track's tags.
const COVER_LIMIT: usize = 8 * 1024 * 1024;

/// What a track's tags and header say.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Facts {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub genre: Option<String>,
    pub year: Option<u16>,
    pub track: Option<u32>,
    pub seconds: Option<u64>,
    /// Kilobits a second of the sound.
    pub bitrate: Option<u32>,
    pub sample_rate: Option<u32>,
    pub channels: Option<u8>,
}

/// The facts of a track; a file whose tags cannot be read gives none.
pub fn facts(path: &Path) -> Facts {
    let Ok(file) = lofty::read_from_path(path) else {
        return Facts::default();
    };
    let properties = file.properties();
    let sound = Facts {
        seconds: Some(properties.duration().as_secs()).filter(|s| *s > 0),
        bitrate: properties.audio_bitrate().filter(|b| *b > 0),
        sample_rate: properties.sample_rate().filter(|r| *r > 0),
        channels: properties.channels().filter(|c| *c > 0),
        ..Facts::default()
    };
    let Some(tag) = file.primary_tag().or_else(|| file.first_tag()) else {
        return sound;
    };
    let text = |value: Option<std::borrow::Cow<'_, str>>| {
        value
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty())
    };
    Facts {
        title: text(tag.title()),
        artist: text(tag.artist()),
        album: text(tag.album()),
        genre: text(tag.genre()),
        year: tag.date().map(|date| date.year).filter(|year| *year > 0),
        track: tag.track(),
        ..sound
    }
}

/// The track's front cover, or its first picture, as the bytes of an image file.
pub fn cover(path: &Path) -> Option<Vec<u8>> {
    let file = lofty::read_from_path(path).ok()?;
    let tag = file.primary_tag().or_else(|| file.first_tag())?;
    let pictures = tag.pictures();
    let picture = pictures
        .iter()
        .find(|p| p.pic_type() == lofty::picture::PictureType::CoverFront)
        .or_else(|| pictures.first())?;
    Some(picture.data().to_vec()).filter(|data| data.len() <= COVER_LIMIT)
}

/// Tags to write into a copy; an empty text clears that tag.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Edit {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub genre: String,
    pub year: Option<u16>,
}

/// Copies the track into its own folder under a free name and writes `edit` into the copy's
/// tags; the original stays as it was. Returns the copy, or why it failed, removing a copy that
/// could not be tagged.
pub fn write_copy(path: &Path, edit: &Edit) -> Result<PathBuf, String> {
    let folder = path.parent().ok_or("The track has no folder.")?;
    let copy = crate::files::copies::copy_into(path, folder)?;
    let tagged = (|| -> Result<(), String> {
        let mut file = lofty::read_from_path(&copy).map_err(|e| e.to_string())?;
        if file.primary_tag().is_none() {
            let kind = file.primary_tag_type();
            file.insert_tag(lofty::tag::Tag::new(kind));
        }
        let tag = file
            .primary_tag_mut()
            .ok_or("This kind of file holds no tags.")?;
        for (value, set, remove) in [
            (
                &edit.title,
                lofty::tag::Tag::set_title as fn(&mut lofty::tag::Tag, String),
                lofty::tag::Tag::remove_title as fn(&mut lofty::tag::Tag),
            ),
            (
                &edit.artist,
                lofty::tag::Tag::set_artist,
                lofty::tag::Tag::remove_artist,
            ),
            (
                &edit.album,
                lofty::tag::Tag::set_album,
                lofty::tag::Tag::remove_album,
            ),
            (
                &edit.genre,
                lofty::tag::Tag::set_genre,
                lofty::tag::Tag::remove_genre,
            ),
        ] {
            match value.trim() {
                "" => remove(tag),
                text => set(tag, text.to_owned()),
            }
        }
        match edit.year {
            Some(year) => tag.set_date(lofty::tag::items::Timestamp {
                year,
                ..Default::default()
            }),
            None => tag.remove_date(),
        }
        file.save_to_path(&copy, lofty::config::WriteOptions::default())
            .map_err(|e| e.to_string())
    })();
    match tagged {
        Ok(()) => Ok(copy),
        Err(error) => {
            let _ = std::fs::remove_file(&copy);
            Err(format!("The tags could not be written: {error}"))
        }
    }
}

/// What the window tells the player.
#[derive(Clone, Debug, PartialEq)]
pub enum Order {
    Play(PathBuf),
    Pause,
    Resume,
    /// Go to this many seconds into the track.
    Seek(f64),
    Stop,
    /// From 0 (silent) to 1 (as recorded).
    Volume(f32),
}

/// What the player tells the window.
#[derive(Debug, PartialEq)]
pub enum Heard {
    /// The track plays at this many seconds of its length, as heard.
    At(PathBuf, f64, Option<f64>),
    /// The track moved to this many seconds while it stays as it was, playing or paused.
    Sought(PathBuf, f64, Option<f64>),
    Paused(PathBuf),
    /// The track played to its end.
    Ended(PathBuf),
    /// The track could not be played; `opening` when it could not even start.
    Failed(PathBuf, String, bool),
}

/// The window's handle on the player thread; dropping it ends the thread and the sound.
pub struct Player {
    orders: mpsc::Sender<Order>,
}

impl Player {
    /// Starts the player; it reports to `heard`. `held` says whether StegoCode is open.
    pub fn start(heard: mpsc::Sender<Heard>, held: fn() -> bool) -> std::io::Result<Self> {
        let (orders, taken) = mpsc::channel();
        std::thread::Builder::new()
            .name("viewer-music".into())
            .spawn(move || run(&taken, &heard, held))?;
        Ok(Self { orders })
    }

    /// Hands the player an order; false when its thread has ended, as after a panic in a
    /// decoder, so the window starts a new one.
    pub fn order(&self, order: Order) -> bool {
        self.orders.send(order).is_ok()
    }
}

/// The sound helper of a track, with what it was given.
struct Out {
    child: Child,
    input: ChildStdin,
    rate: u32,
    channels: u16,
    /// Where in the track the helper started, when, and how many frames it was given since.
    from: f64,
    started: Instant,
    frames: u64,
}

impl Out {
    /// Where the listener is: the helper plays its frames in real time from its start, so what
    /// it holds beyond the time since then is not heard yet.
    fn heard(&self) -> f64 {
        #[expect(clippy::cast_precision_loss, reason = "frames of a track")]
        let given = self.frames as f64 / f64::from(self.rate.max(1));
        self.from + given.min(self.started.elapsed().as_secs_f64())
    }

    /// Stops the helper at once, so what it still holds is not heard.
    fn stop(mut self) {
        drop(self.input);
        let _ = self.child.kill();
        let _ = self.child.wait();
    }

    /// Lets the helper play out what it holds, then ends it; a helper that stops taking sound
    /// is ended after the time its sound needs and two seconds more, and StegoCode opening ends
    /// it at once.
    fn finish(mut self, held: fn() -> bool) {
        drop(self.input);
        #[expect(clippy::cast_precision_loss, reason = "frames of a track")]
        let left =
            self.frames as f64 / f64::from(self.rate.max(1)) - self.started.elapsed().as_secs_f64();
        let deadline = Instant::now() + Duration::from_secs_f64(left.max(0.0) + 2.0);
        while Instant::now() < deadline && !held() {
            if !matches!(self.child.try_wait(), Ok(None)) {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// A track being played.
struct Playing {
    path: PathBuf,
    format: Box<dyn FormatReader>,
    decoder: Box<dyn Decoder>,
    track: u32,
    time_base: Option<TimeBase>,
    length: Option<f64>,
    /// Where the decoding is, which runs ahead of what is heard.
    at: f64,
    paused: bool,
    out: Option<Out>,
}

/// A track Medley can decode: its id, time base and length, and its decoder.
type Decodable = (u32, Option<TimeBase>, Option<f64>, Box<dyn Decoder>);

/// The first track Medley can decode, with its decoder.
fn decodable(format: &dyn FormatReader) -> Result<Decodable, String> {
    let track = format
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
        .ok_or("This file holds no sound Medley can play.")?;
    let decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(|e| format!("This kind of sound cannot be played: {e}"))?;
    let time_base = track.codec_params.time_base;
    let length = match (time_base, track.codec_params.n_frames) {
        (Some(base), Some(frames)) => Some(seconds(base.calc_time(frames))),
        _ => None,
    };
    Ok((track.id, time_base, length, decoder))
}

impl Playing {
    fn open(path: &Path) -> Result<Self, String> {
        // A FIFO or a device named like a track would hold the player.
        if !std::fs::metadata(path).is_ok_and(|meta| meta.is_file()) {
            return Err("The track is not a file.".into());
        }
        let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
        let stream = MediaSourceStream::new(Box::new(file), Default::default());
        let mut hint = Hint::new();
        if let Some(extension) = path.extension().and_then(|e| e.to_str()) {
            hint.with_extension(extension);
        }
        let probed = symphonia::default::get_probe()
            .format(
                &hint,
                stream,
                &FormatOptions {
                    enable_gapless: true,
                    ..Default::default()
                },
                &MetadataOptions::default(),
            )
            .map_err(|e| format!("This file cannot be played: {e}"))?;
        let format = probed.format;
        let (track, time_base, length, decoder) = decodable(format.as_ref())?;
        Ok(Self {
            path: path.to_path_buf(),
            format,
            decoder,
            track,
            time_base,
            length,
            at: 0.0,
            paused: false,
            out: None,
        })
    }

    /// Where the listener is in the track.
    fn heard(&self) -> f64 {
        self.out.as_ref().map_or(self.at, Out::heard)
    }

    /// Stops the helper without moving the decoding, as when the track is left.
    fn halt(&mut self) {
        if let Some(out) = self.out.take() {
            out.stop();
        }
    }

    /// Stops the helper, so what it still holds is not heard; the decoding goes back to what
    /// was heard, so nothing is skipped when the sound starts again.
    fn silence(&mut self) {
        if let Some(out) = self.out.take() {
            let heard = out.heard();
            out.stop();
            if heard + 0.05 < self.at {
                self.seek_to(heard);
            }
        }
    }

    /// A new stream, as in a chained Ogg file: the track and its decoder are found again.
    fn renew(&mut self) -> Result<(), String> {
        let (track, time_base, length, decoder) = decodable(self.format.as_ref())?;
        (self.track, self.time_base, self.decoder) = (track, time_base, decoder);
        self.length = length.or(self.length);
        Ok(())
    }

    /// Decodes and plays the next stretch of sound; false at the end of the track.
    fn step(&mut self, volume: f32) -> Result<bool, String> {
        let packet = match self.format.next_packet() {
            Ok(packet) => packet,
            Err(Problem::IoError(error)) if error.kind() == std::io::ErrorKind::UnexpectedEof => {
                return Ok(false);
            }
            Err(Problem::ResetRequired) => {
                self.renew()?;
                return Ok(true);
            }
            Err(error) => return Err(error.to_string()),
        };
        if packet.track_id() != self.track {
            return Ok(true);
        }
        if let Some(base) = self.time_base {
            self.at = seconds(base.calc_time(packet.ts()));
        }
        let decoded = match self.decoder.decode(&packet) {
            Ok(decoded) => decoded,
            // A damaged stretch is skipped, as players do.
            Err(Problem::DecodeError(_)) => return Ok(true),
            Err(Problem::ResetRequired) => {
                self.renew()?;
                return Ok(true);
            }
            Err(error) => return Err(error.to_string()),
        };
        let spec = *decoded.spec();
        let channels = u16::try_from(spec.channels.count()).map_err(|e| e.to_string())?;
        let frames = u64::try_from(decoded.frames()).map_err(|e| e.to_string())?;
        let capacity = u64::try_from(decoded.capacity()).map_err(|e| e.to_string())?;
        let mut samples = SampleBuffer::<i16>::new(capacity, spec);
        samples.copy_interleaved_ref(decoded);
        let bytes: Vec<u8> = samples
            .samples()
            .iter()
            .flat_map(|sample| {
                #[expect(clippy::cast_possible_truncation, reason = "scaled within i16")]
                let scaled = (f32::from(*sample) * volume) as i16;
                scaled.to_le_bytes()
            })
            .collect();
        // A change of rate or channels needs a helper started anew.
        if self
            .out
            .as_ref()
            .is_some_and(|out| (out.rate, out.channels) != (spec.rate, channels))
            && let Some(out) = self.out.take()
        {
            out.stop();
        }
        if self.out.is_none() {
            let mut child = crate::platform::audio::open(spec.rate, channels)?;
            let input = child
                .stdin
                .take()
                .ok_or("The sound helper took no input.")?;
            self.out = Some(Out {
                child,
                input,
                rate: spec.rate,
                channels,
                from: self.at,
                started: Instant::now(),
                frames: 0,
            });
        }
        if let Some(out) = &mut self.out {
            use std::io::Write;
            out.input
                .write_all(&bytes)
                .map_err(|e| format!("The sound stopped: {e}"))?;
            out.frames += frames;
        }
        Ok(true)
    }

    /// Moves the decoding to `to` seconds; the caller has stopped the helper.
    fn seek_to(&mut self, to: f64) {
        let to = to.max(0.0);
        #[expect(clippy::cast_possible_truncation, reason = "seconds of a track")]
        let time = Time::new(to.trunc() as u64, to.fract());
        let sought = self.format.seek(
            SeekMode::Accurate,
            SeekTo::Time {
                time,
                track_id: Some(self.track),
            },
        );
        if sought.is_ok() {
            self.at = to;
        }
        self.decoder.reset();
    }

    fn seek(&mut self, to: f64) {
        if let Some(out) = self.out.take() {
            out.stop();
        }
        self.seek_to(to);
    }
}

fn seconds(time: Time) -> f64 {
    #[expect(clippy::cast_precision_loss, reason = "seconds of a track")]
    let whole = time.seconds as f64;
    whole + time.frac
}

/// Silences a track; a panic in a demuxer while it seeks back only stops the sound.
fn quietly(track: &mut Playing) {
    if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| track.silence())).is_err() {
        track.halt();
    }
}

/// Opens a track, turning a panic in a demuxer into a failure.
fn open_safely(path: &Path) -> Result<Playing, String> {
    std::panic::catch_unwind(|| Playing::open(path))
        .unwrap_or_else(|_| Err("This file broke the decoder.".into()))
}

/// The player thread: plays one track at a time and reports where it is about four times a
/// second. A track asked for while StegoCode is open waits until it closes.
fn run(orders: &mpsc::Receiver<Order>, heard: &mpsc::Sender<Heard>, held: fn() -> bool) {
    let mut playing: Option<Playing> = None;
    let mut waiting: Option<PathBuf> = None;
    let mut volume = 1.0_f32;
    let mut told = Instant::now();
    loop {
        let active = playing.as_ref().is_some_and(|p| !p.paused) || waiting.is_some();
        let order = if active {
            match orders.try_recv() {
                Ok(order) => Some(order),
                Err(mpsc::TryRecvError::Empty) => None,
                Err(mpsc::TryRecvError::Disconnected) => break,
            }
        } else {
            match orders.recv_timeout(Duration::from_millis(250)) {
                Ok(order) => Some(order),
                Err(mpsc::RecvTimeoutError::Timeout) => None,
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        };
        match order {
            Some(Order::Play(path)) => {
                if let Some(mut old) = playing.take() {
                    old.halt();
                }
                waiting = Some(path);
            }
            Some(Order::Pause) => {
                if let Some(track) = &mut playing {
                    quietly(track);
                    track.paused = true;
                    let _ = heard.send(Heard::Paused(track.path.clone()));
                }
            }
            Some(Order::Resume) => {
                if let Some(track) = &mut playing {
                    track.paused = false;
                }
            }
            Some(Order::Seek(to)) => {
                if let Some(track) = &mut playing {
                    track.seek(to);
                    let _ = heard.send(Heard::Sought(track.path.clone(), track.at, track.length));
                }
            }
            Some(Order::Stop) => {
                waiting = None;
                if let Some(mut track) = playing.take() {
                    track.halt();
                }
            }
            Some(Order::Volume(level)) => volume = level.clamp(0.0, 1.0),
            None => {}
        }
        // Nothing is read and nothing sounds while StegoCode is open.
        if held() {
            if let Some(track) = &mut playing
                && !track.paused
            {
                quietly(track);
                track.paused = true;
                let _ = heard.send(Heard::Paused(track.path.clone()));
            }
            if waiting.is_some() {
                std::thread::sleep(Duration::from_millis(200));
            }
            continue;
        }
        if let Some(path) = waiting.take() {
            match open_safely(&path) {
                Ok(track) => playing = Some(track),
                Err(error) => {
                    let _ = heard.send(Heard::Failed(path, error, true));
                }
            }
        }
        let Some(track) = &mut playing else { continue };
        if track.paused {
            continue;
        }
        let stepped = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| track.step(volume)))
            .unwrap_or_else(|_| Err("This file broke the decoder.".into()));
        match stepped {
            Ok(true) => {
                if told.elapsed() >= Duration::from_millis(250) {
                    told = Instant::now();
                    let _ = heard.send(Heard::At(track.path.clone(), track.heard(), track.length));
                }
            }
            Ok(false) => {
                if let Some(out) = track.out.take() {
                    out.finish(held);
                }
                let _ = heard.send(Heard::Ended(track.path.clone()));
                playing = None;
            }
            Err(error) => {
                if let Some(out) = track.out.take() {
                    out.stop();
                }
                let _ = heard.send(Heard::Failed(track.path.clone(), error, false));
                playing = None;
            }
        }
    }
    if let Some(mut track) = playing {
        track.halt();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A WAV file of `seconds` of a quiet tone, 8 kHz mono.
    pub(crate) fn wav(seconds: u32) -> Vec<u8> {
        let rate = 8000_u32;
        let samples = rate * seconds;
        let mut bytes = b"RIFF".to_vec();
        bytes.extend((36 + samples * 2).to_le_bytes());
        bytes.extend(b"WAVEfmt ");
        bytes.extend(16_u32.to_le_bytes());
        bytes.extend(1_u16.to_le_bytes());
        bytes.extend(1_u16.to_le_bytes());
        bytes.extend(rate.to_le_bytes());
        bytes.extend((rate * 2).to_le_bytes());
        bytes.extend(2_u16.to_le_bytes());
        bytes.extend(16_u16.to_le_bytes());
        bytes.extend(b"data");
        bytes.extend((samples * 2).to_le_bytes());
        for n in 0..samples {
            #[expect(clippy::cast_possible_truncation, reason = "a small sine")]
            let value = ((f64::from(n) * 0.2).sin() * 200.0) as i16;
            bytes.extend(value.to_le_bytes());
        }
        bytes
    }

    #[test]
    fn music_files_are_known_by_their_extension() {
        assert!(is_music(Path::new("/m/a.MP3")));
        assert!(is_music(Path::new("/m/b.flac")));
        assert!(!is_music(Path::new("/m/c.jpg")));
        assert!(!is_music(Path::new("/m/d")));
    }

    #[test]
    fn a_track_opens_decodes_and_seeks() -> Result<(), Box<dyn std::error::Error>> {
        let mut nonce = [0_u8; 8];
        getrandom::fill(&mut nonce)?;
        let folder =
            std::env::temp_dir().join(format!("medley-music-{:x}", u64::from_le_bytes(nonce)));
        std::fs::create_dir(&folder)?;
        let result = (|| -> Result<(), Box<dyn std::error::Error>> {
            let path = folder.join("tone.wav");
            std::fs::write(&path, wav(3))?;
            assert_eq!(facts(&path).seconds, Some(3));
            let mut track = Playing::open(&path)?;
            let length = track.length.ok_or("no length")?;
            assert!((length - 3.0).abs() < 0.01, "{length}");
            track.seek(2.0);
            assert!((track.at - 2.0).abs() < 0.01);
            assert!((track.heard() - 2.0).abs() < 0.01, "nothing sounds yet");
            assert!(Playing::open(&folder.join("missing.wav")).is_err());
            std::fs::write(folder.join("broken.mp3"), b"not music")?;
            assert!(Playing::open(&folder.join("broken.mp3")).is_err());
            Ok(())
        })();
        std::fs::remove_dir_all(&folder)?;
        result
    }

    #[test]
    fn edited_tags_go_into_a_copy() -> Result<(), Box<dyn std::error::Error>> {
        let mut nonce = [0_u8; 8];
        getrandom::fill(&mut nonce)?;
        let folder =
            std::env::temp_dir().join(format!("medley-tags-{:x}", u64::from_le_bytes(nonce)));
        std::fs::create_dir(&folder)?;
        let result = (|| -> Result<(), Box<dyn std::error::Error>> {
            let path = folder.join("tone.wav");
            let original = wav(1);
            std::fs::write(&path, &original)?;
            let edit = Edit {
                title: "Tone".into(),
                artist: "Medley".into(),
                album: "Tests".into(),
                genre: String::new(),
                year: Some(2026),
            };
            let copy = write_copy(&path, &edit)?;
            assert_ne!(copy, path);
            assert_eq!(std::fs::read(&path)?, original, "the original stays");
            let read = facts(&copy);
            assert_eq!(read.title.as_deref(), Some("Tone"));
            assert_eq!(read.artist.as_deref(), Some("Medley"));
            assert_eq!(read.album.as_deref(), Some("Tests"));
            assert_eq!(read.year, Some(2026));
            Ok(())
        })();
        std::fs::remove_dir_all(&folder)?;
        result
    }
}
