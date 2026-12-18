//! Browse → Music: the music of the main side's folder, of another folder, or of an M3U playlist,
//! listed with its tags in an order of the person's choice, and played by `media::audio`'s
//! player, track after track; a track that cannot play is passed over. The tags are read on a
//! thread; a cover is read when its track starts. Edited tags go into a copy beside the track,
//! made on a thread. A playlist is saved as a new M3U file of absolute paths and never replaces a
//! file. Nothing is read and nothing sounds while StegoCode is open.
use super::{Library, Main, Music, Organizer, TrackRow, io::thumbnails};
use crate::files;
use crate::media::audio::{self, Edit, Facts, Heard, Order, Player};
use slint::{ComponentHandle, Image, ModelRc, VecModel};
use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    time::Duration,
};

/// The most tracks one listing or playlist holds.
const MOST: usize = 20_000;

/// One track of the list.
#[derive(Clone, Debug, PartialEq)]
struct Track {
    path: PathBuf,
    facts: Facts,
}

/// What the music threads report.
enum News {
    /// Tracks of listing `g`, with what to call the list, or why it could not be read.
    Listed(u64, String, Result<Vec<Track>, String>),
    /// A chosen folder or playlist.
    Chosen(Choice),
    /// The cover of a track, as image pixels.
    Cover(PathBuf, Option<slint::SharedPixelBuffer<slint::Rgba8Pixel>>),
    /// A playlist written, with how many tracks it had to leave out, or why it was not.
    Saved(Result<(PathBuf, usize), String>),
    /// The copy with new tags of the track at the path, or why it was not made.
    Tagged(PathBuf, Result<PathBuf, String>),
}

enum Choice {
    Folder(PathBuf),
    Playlist(PathBuf),
    SaveTo(PathBuf),
}

/// The music of one window.
pub(super) struct State {
    tracks: Vec<Track>,
    /// The folder or playlist listed, and whether it is the main side's folder, which the list
    /// follows until another folder or a playlist is chosen.
    listed_from: Option<PathBuf>,
    follows_main: bool,
    /// The album of the Music shelf the list shows, and how many of its tracks are missing.
    album: Option<crate::albums::Id>,
    missing: usize,
    /// A track chosen in the main list, which plays once its folder is listed here.
    asked: Option<PathBuf>,
    /// The track playing or paused, with its length, and tracks that failed one after another.
    playing: Option<PathBuf>,
    length: Option<u64>,
    paused: bool,
    failures: usize,
    /// The track whose tags the editor shows.
    editing: Option<PathBuf>,
    listing: Arc<AtomicU64>,
    player: Option<Player>,
    heard: Option<mpsc::Receiver<Heard>>,
    news: mpsc::Sender<News>,
    told: mpsc::Receiver<News>,
    rows: Rc<VecModel<TrackRow>>,
}

impl State {
    pub(super) fn new() -> Self {
        let (news, told) = mpsc::channel();
        Self {
            tracks: Vec::new(),
            listed_from: None,
            follows_main: true,
            album: None,
            missing: 0,
            asked: None,
            playing: None,
            length: None,
            paused: false,
            failures: 0,
            editing: None,
            listing: Arc::default(),
            player: None,
            heard: None,
            news,
            told,
            rows: Rc::new(VecModel::default()),
        }
    }

    /// Hands the player an order, starting a new player when there is none or its thread has
    /// ended.
    fn order(&mut self, order: Order) -> Result<(), String> {
        if let Some(player) = &self.player
            && player.order(order.clone())
        {
            return Ok(());
        }
        let (heard, hearing) = mpsc::channel();
        let player = Player::start(heard, thumbnails::held)
            .map_err(|e| format!("The player could not start: {e}"))?;
        player.order(order);
        self.player = Some(player);
        self.heard = Some(hearing);
        Ok(())
    }

    fn index_of(&self, path: &Path) -> Option<usize> {
        self.tracks.iter().position(|track| track.path == path)
    }
}

/// "1 track" or "3 tracks".
fn count_of(n: usize, one: &str, many: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {many}")
    }
}

/// "3:07" or "1:02:03".
fn clock(seconds: f64) -> String {
    #[expect(clippy::cast_possible_truncation, reason = "seconds of a track")]
    let total = seconds.max(0.0) as u64;
    let (hours, minutes, seconds) = (total / 3600, total / 60 % 60, total % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

/// Waits while StegoCode is open, so a listing reads nothing meanwhile.
fn wait_while_held() {
    while thumbnails::held() {
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// The tags of each path, read while StegoCode is closed; a file that breaks the tag reader has
/// none.
fn with_facts(paths: Vec<PathBuf>) -> Vec<Track> {
    paths
        .into_iter()
        .map(|path| {
            wait_while_held();
            let facts = std::panic::catch_unwind(|| audio::facts(&path)).unwrap_or_default();
            Track { path, facts }
        })
        .collect()
}

/// The audio files of a folder, without its subfolders and hidden files, with their tags; links
/// to files count, as in a playlist.
fn read_folder(folder: &Path) -> Result<Vec<Track>, String> {
    let entries =
        std::fs::read_dir(folder).map_err(|e| format!("{}: {e}", files::label(folder)))?;
    let mut paths: Vec<PathBuf> = entries
        .flatten()
        .filter(|entry| !entry.file_name().as_encoded_bytes().starts_with(b"."))
        .map(|entry| entry.path())
        .filter(|path| audio::is_music(path) && path.is_file())
        .collect();
    paths.sort();
    paths.truncate(MOST);
    Ok(with_facts(paths))
}

/// A `file:` URI's path, its `%XX` escapes decoded; a URI naming another host is none.
fn uri_path(uri: &str) -> Option<PathBuf> {
    let scheme = uri.get(..5).filter(|s| s.eq_ignore_ascii_case("file:"))?;
    let rest = &uri[scheme.len()..];
    let rest = match rest.strip_prefix("//") {
        Some(rest) => rest.strip_prefix("localhost").unwrap_or(rest),
        None => rest,
    };
    if !rest.starts_with('/') {
        return None;
    }
    let bytes = rest.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = |b: u8| char::from(b).to_digit(16);
        match (
            bytes[i],
            bytes.get(i + 1).copied().and_then(hex),
            bytes.get(i + 2).copied().and_then(hex),
        ) {
            (b'%', Some(high), Some(low)) => {
                out.push(u8::try_from(high * 16 + low).ok()?);
                i += 3;
            }
            (byte, _, _) => {
                out.push(byte);
                i += 1;
            }
        }
    }
    #[cfg(unix)]
    let path = {
        use std::os::unix::ffi::OsStringExt;
        PathBuf::from(std::ffi::OsString::from_vec(out))
    };
    #[cfg(not(unix))]
    let path = PathBuf::from(String::from_utf8(out).ok()?);
    Some(path)
}

/// The paths an M3U playlist names: absolute paths, paths relative to its folder, or `file:`
/// URIs; comment lines are left out, and the spaces of a path kept.
fn playlist_paths(text: &str, folder: &Path) -> Vec<PathBuf> {
    text.trim_start_matches('\u{feff}')
        .lines()
        .map(|line| line.trim_end_matches('\r'))
        .filter(|line| !line.trim().is_empty() && !line.starts_with('#'))
        .filter_map(|line| {
            if line
                .get(..5)
                .is_some_and(|s| s.eq_ignore_ascii_case("file:"))
            {
                return uri_path(line);
            }
            let path = Path::new(line);
            Some(if path.is_absolute() {
                path.to_path_buf()
            } else {
                folder.join(path)
            })
        })
        .collect()
}

/// The tracks an M3U playlist names that are music files here.
fn read_playlist(playlist: &Path) -> Result<Vec<Track>, String> {
    let text = files::read_small_text(playlist, 4 * 1024 * 1024).ok_or_else(|| {
        format!(
            "{} could not be read as a playlist of at most 4 MiB.",
            files::label(playlist)
        )
    })?;
    let folder = playlist.parent().unwrap_or_else(|| Path::new("/"));
    let paths: Vec<PathBuf> = playlist_paths(&text, folder)
        .into_iter()
        .filter(|path| audio::is_music(path) && path.is_file())
        .take(MOST)
        .collect();
    Ok(with_facts(paths))
}

/// An extended M3U playlist of the tracks, with absolute paths, and how many tracks it leaves
/// out: a path that is not UTF-8 or holds a line break cannot be written as one line.
fn playlist_text(tracks: &[Track]) -> (String, usize) {
    let mut text = String::from("#EXTM3U\n");
    let mut left_out = 0;
    for track in tracks {
        let Some(path) = track.path.to_str().filter(|p| !p.contains(['\n', '\r'])) else {
            left_out += 1;
            continue;
        };
        let seconds = track
            .facts
            .seconds
            .and_then(|s| i64::try_from(s).ok())
            .unwrap_or(-1);
        let title = match (&track.facts.artist, &track.facts.title) {
            (Some(artist), Some(title)) => format!("{artist} - {title}"),
            (None, Some(title)) => title.clone(),
            _ => files::label(&track.path),
        };
        // A line break in a tag would end the line early.
        let title = title.replace(['\n', '\r'], " ");
        text.push_str(&format!("#EXTINF:{seconds},{title}\n{path}\n"));
    }
    (text, left_out)
}

/// Writes a new file, never over one, and removes what it wrote when it fails.
fn write_new(path: &Path, text: &str) -> Result<(), String> {
    use std::io::Write;
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| format!("{}: {e}", files::label(path)))?;
    let written = file
        .write_all(text.as_bytes())
        .and_then(|()| file.sync_all());
    if let Err(error) = written {
        drop(file);
        let _ = std::fs::remove_file(path);
        return Err(format!("{}: {error}", files::label(path)));
    }
    Ok(())
}

impl Library {
    fn music_rows(&self, ui: &Main) {
        let rows: Vec<TrackRow> = self
            .music
            .tracks
            .iter()
            .map(|track| TrackRow {
                title: track
                    .facts
                    .title
                    .clone()
                    .unwrap_or_else(|| files::label(&track.path))
                    .into(),
                artist: track.facts.artist.clone().unwrap_or_default().into(),
                album: track.facts.album.clone().unwrap_or_default().into(),
                year: track
                    .facts
                    .year
                    .map(|y| y.to_string())
                    .unwrap_or_default()
                    .into(),
                length: track
                    .facts
                    .seconds
                    .map(|s| {
                        #[expect(clippy::cast_precision_loss, reason = "seconds of a track")]
                        let s = s as f64;
                        clock(s)
                    })
                    .unwrap_or_default()
                    .into(),
            })
            .collect();
        self.music.rows.set_vec(rows);
        // The track playing may be out of this list; the player still shows it.
        let playing = self
            .music
            .playing
            .as_deref()
            .and_then(|path| self.music.index_of(path));
        ui.global::<Music>()
            .set_playing(playing.and_then(|i| i32::try_from(i).ok()).unwrap_or(-1));
    }

    /// Puts the tracks in the order the pane shows.
    fn order_music(&mut self, ui: &Main) {
        let music = ui.global::<Music>();
        let (by, descending) = (music.get_sort(), music.get_descending());
        let selected = usize::try_from(music.get_selected())
            .ok()
            .and_then(|i| self.music.tracks.get(i))
            .map(|track| track.path.clone());
        let key = |text: &Option<String>| text.as_deref().unwrap_or("").to_lowercase();
        self.music.tracks.sort_by(|a, b| {
            let (fa, fb) = (&a.facts, &b.facts);
            let by_album = || {
                key(&fa.album)
                    .cmp(&key(&fb.album))
                    .then(fa.track.cmp(&fb.track))
            };
            let order = match by {
                1 => key(&fa.title).cmp(&key(&fb.title)),
                2 => key(&fa.artist).cmp(&key(&fb.artist)).then_with(by_album),
                3 => fa.year.cmp(&fb.year).then_with(by_album),
                4 => key(&fa.genre).cmp(&key(&fb.genre)).then_with(by_album),
                5 => std::cmp::Ordering::Equal,
                _ => by_album(),
            }
            .then_with(|| a.path.cmp(&b.path));
            if descending { order.reverse() } else { order }
        });
        let selected = selected.and_then(|path| self.music.index_of(&path));
        music.set_selected(selected.and_then(|i| i32::try_from(i).ok()).unwrap_or(-1));
        self.music_rows(ui);
    }

    /// Lists `from`, a folder or a playlist, on a thread.
    fn list_music(&mut self, ui: &Main, from: PathBuf) {
        let g = self.music.listing.fetch_add(1, Ordering::Relaxed) + 1;
        self.music.album = None;
        self.music.missing = 0;
        ui.global::<Music>().set_in_album(false);
        self.music.listed_from = Some(from.clone());
        let news = self.music.news.clone();
        ui.global::<Music>()
            .set_note(format!("Reading {}…", files::label(&from)).into());
        let spawned = std::thread::Builder::new()
            .name("viewer-music-list".into())
            .spawn(move || {
                wait_while_held();
                let playlist = from.extension().and_then(|e| e.to_str()).is_some_and(|e| {
                    e.eq_ignore_ascii_case("m3u") || e.eq_ignore_ascii_case("m3u8")
                });
                let listed = std::panic::catch_unwind(|| {
                    if playlist {
                        read_playlist(&from)
                    } else {
                        read_folder(&from)
                    }
                })
                .unwrap_or_else(|_| Err(format!("{} could not be read.", files::label(&from))));
                let _ = news.send(News::Listed(g, files::label(&from), listed));
            });
        if let Err(error) = spawned {
            ui.global::<Music>().set_note(error.to_string().into());
        }
    }

    /// Lists the tracks of an album of the Music shelf; the list then stays with the album.
    pub(in super::super) fn list_music_paths(
        &mut self,
        ui: &Main,
        album: &crate::albums::Id,
        name: &str,
        paths: Vec<PathBuf>,
    ) {
        let g = self.music.listing.fetch_add(1, Ordering::Relaxed) + 1;
        self.music.listed_from = None;
        self.music.follows_main = false;
        self.music.album = Some(album.clone());
        // Only files no longer where the album says count as missing.
        let (paths, missing): (Vec<PathBuf>, Vec<PathBuf>) =
            paths.into_iter().partition(|path| path.is_file());
        self.music.missing = missing.len();
        let paths: Vec<PathBuf> = paths
            .into_iter()
            .filter(|path| audio::is_music(path))
            .take(MOST)
            .collect();
        let (news, name) = (self.music.news.clone(), name.to_owned());
        let music = ui.global::<Music>();
        music.set_in_album(true);
        music.set_note(format!("Reading {name}…").into());
        let spawned = std::thread::Builder::new()
            .name("viewer-music-list".into())
            .spawn(move || {
                wait_while_held();
                let listed = std::panic::catch_unwind(|| with_facts(paths))
                    .map_err(|_| format!("{name} could not be read."));
                let _ = news.send(News::Listed(g, name, listed));
            });
        if let Err(error) = spawned {
            music.set_note(error.to_string().into());
        }
    }

    /// Remove from album: the selected track leaves the album the list shows.
    fn music_out_of_album(&mut self, ui: &Main) {
        let Some(album) = self.music.album.clone() else {
            return;
        };
        let Some(track) = usize::try_from(ui.global::<Music>().get_selected())
            .ok()
            .and_then(|i| self.music.tracks.get(i))
            .map(|track| track.path.clone())
        else {
            return;
        };
        let said = self.remove_from_shelf(ui, &album, &track);
        ui.set_browser_status(said.into());
    }

    /// Add to album: the selected track goes into the chosen album of the Music shelf, or into
    /// a new album named after the list.
    fn music_to_album(&mut self, ui: &Main) {
        let music = ui.global::<Music>();
        let Some(track) = usize::try_from(music.get_selected())
            .ok()
            .and_then(|i| self.music.tracks.get(i))
            .map(|track| track.path.clone())
        else {
            return;
        };
        let albums = self.albums_on(crate::albums::Media::Music);
        let choice = usize::try_from(music.get_album_choice()).unwrap_or(0);
        let album = choice
            .checked_sub(1)
            .and_then(|i| albums.get(i))
            .map(|(id, _)| id.clone());
        let name = Some(music.get_source().to_string())
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| "Music".into());
        let said = self.add_to_shelf(ui, crate::albums::Media::Music, album, &name, &[track]);
        ui.set_browser_status(said.into());
    }

    /// Plays a track chosen elsewhere, in the main list or File, Open file: Browse, Music lists
    /// its folder and the track plays there.
    pub(in super::super) fn play_file(&mut self, ui: &Main, path: PathBuf) {
        let index = self.music.index_of(&path);
        let folder = path.parent().map(Path::to_path_buf).unwrap_or_default();
        if index.is_none() && self.open_folder.as_ref() != Some(&folder) {
            // Browse, Music lists the track's folder, not the main side's.
            self.music.follows_main = false;
        }
        // Straight to the pane: the menu's callback would borrow the library again.
        self.show_pane(ui, super::organize::Pane::Music);
        match index {
            Some(index) => self.play_track(ui, index),
            None => {
                self.music.asked = Some(path);
                self.list_music(ui, folder);
            }
        }
    }

    /// Browse → Music opened: it lists the main side's folder, unless another folder or a
    /// playlist was chosen.
    pub(super) fn show_music(&mut self, ui: &Main) {
        if self.music.follows_main
            && let Some(folder) = self.open_folder.clone()
            && self.music.listed_from.as_ref() != Some(&folder)
        {
            self.list_music(ui, folder);
        }
    }

    fn play_track(&mut self, ui: &Main, index: usize) {
        let Some(track) = self.music.tracks.get(index).cloned() else {
            return;
        };
        let volume = ui.global::<Music>().get_volume();
        let ordered = self
            .music
            .order(Order::Volume(volume))
            .and_then(|()| self.music.order(Order::Play(track.path.clone())));
        if let Err(error) = ordered {
            ui.set_browser_status(error.into());
            return;
        }
        self.music.playing = Some(track.path.clone());
        self.music.length = track.facts.seconds;
        self.music.paused = false;
        let music = ui.global::<Music>();
        music.set_seeking(false);
        music.set_active(true);
        music.set_paused(false);
        music.set_playing(i32::try_from(index).unwrap_or(-1));
        music.set_progress(0.0);
        music.set_times("".into());
        music.set_now_title(
            track
                .facts
                .title
                .clone()
                .unwrap_or_else(|| files::label(&track.path))
                .into(),
        );
        music.set_now_artist(
            [track.facts.artist.clone(), track.facts.album.clone()]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" — ")
                .into(),
        );
        music.set_cover(Image::default());
        let news = self.music.news.clone();
        let path = track.path.clone();
        let _ = std::thread::Builder::new()
            .name("viewer-music-cover".into())
            .spawn(move || {
                wait_while_held();
                let pixels = std::panic::catch_unwind(|| audio::cover(&path))
                    .ok()
                    .flatten()
                    .and_then(|bytes| image::load_from_memory(&bytes).ok())
                    .map(|image| image.thumbnail(256, 256).to_rgba8())
                    .map(|image| {
                        slint::SharedPixelBuffer::clone_from_slice(
                            image.as_raw(),
                            image.width(),
                            image.height(),
                        )
                    });
                let _ = news.send(News::Cover(path, pixels));
            });
    }

    /// The next (1) or previous (-1) track after the one playing, or the selected one.
    fn step_music(&mut self, ui: &Main, by: i64) {
        let count = self.music.tracks.len();
        if count == 0 {
            return;
        }
        let from = self
            .music
            .playing
            .as_deref()
            .and_then(|path| self.music.index_of(path))
            .or_else(|| usize::try_from(ui.global::<Music>().get_selected()).ok());
        let to = match from {
            Some(from) => i64::try_from(from)
                .unwrap_or_default()
                .saturating_add(by)
                .clamp(0, i64::try_from(count - 1).unwrap_or_default()),
            None => 0,
        };
        if let Ok(to) = usize::try_from(to) {
            ui.global::<Music>()
                .set_selected(i32::try_from(to).unwrap_or(-1));
            self.play_track(ui, to);
        }
    }

    fn stop_music(&mut self, ui: &Main) {
        if let Some(player) = &self.music.player {
            player.order(Order::Stop);
        }
        self.music.playing = None;
        self.music.failures = 0;
        let music = ui.global::<Music>();
        music.set_active(false);
        music.set_playing(-1);
        music.set_progress(0.0);
        music.set_times("".into());
        music.set_now_title("".into());
        music.set_now_artist("".into());
        music.set_cover(Image::default());
    }

    /// Shows where the track is.
    fn show_time(&self, ui: &Main, at: f64, length: Option<f64>) {
        let music = ui.global::<Music>();
        #[expect(clippy::cast_precision_loss, reason = "seconds of a track")]
        let length = length.or(self.music.length.map(|s| s as f64));
        #[expect(clippy::cast_possible_truncation, reason = "a fraction")]
        let progress = length.map_or(0.0, |length| (at / length.max(0.001)).clamp(0.0, 1.0)) as f32;
        // A drag on the slider is the person's until it is let go.
        if !music.get_seeking() {
            music.set_progress(progress);
        }
        music.set_times(
            match length {
                Some(length) => format!("{} / {}", clock(at), clock(length)),
                None => clock(at),
            }
            .into(),
        );
    }

    /// Takes what the player and the music threads report; on the window's timer.
    pub(super) fn music_tick(&mut self, ui: &Main) {
        let heard: Vec<Heard> = self
            .music
            .heard
            .as_ref()
            .map(|heard| heard.try_iter().collect())
            .unwrap_or_default();
        let music = ui.global::<Music>();
        for news in heard {
            let current = |path: &PathBuf| Some(path) == self.music.playing.as_ref();
            match news {
                Heard::At(path, at, length) if current(&path) => {
                    self.music.failures = 0;
                    // The decoder's length serves a seek when the tags have none.
                    #[expect(clippy::cast_possible_truncation, reason = "seconds of a track")]
                    if let Some(length) = length.filter(|l| l.is_finite() && *l > 0.0) {
                        self.music.length = Some(length.round() as u64);
                    }
                    self.show_time(ui, at, length);
                    if self.music.paused {
                        self.music.paused = false;
                        music.set_paused(false);
                    }
                }
                Heard::Sought(path, at, length) if current(&path) => {
                    self.show_time(ui, at, length);
                }
                Heard::Paused(path) if current(&path) => {
                    self.music.paused = true;
                    music.set_paused(true);
                }
                Heard::Ended(path) if current(&path) => self.after_track(ui, &path),
                Heard::Failed(path, error, opening) => {
                    ui.set_browser_status(format!("{}: {error}", files::label(&path)).into());
                    if current(&path) {
                        // A track that cannot start is passed over, unless every track failed.
                        self.music.failures += 1;
                        if opening && self.music.failures < self.music.tracks.len() {
                            self.after_track(ui, &path);
                        } else {
                            self.stop_music(ui);
                        }
                    }
                }
                _ => {}
            }
        }
        let told: Vec<News> = self.music.told.try_iter().collect();
        for news in told {
            self.music_news(ui, news);
        }
        // A new folder on the main side lists again while the music pane shows it.
        if ui.global::<Organizer>().get_browse() == super::organize::Pane::Music as i32 {
            self.show_music(ui);
        }
    }

    /// The track at `path` ended: the next one in the list plays, or the player stops.
    fn after_track(&mut self, ui: &Main, path: &Path) {
        let next = self.music.index_of(path).map(|i| i + 1);
        match next.filter(|next| *next < self.music.tracks.len()) {
            Some(next) => {
                ui.global::<Music>()
                    .set_selected(i32::try_from(next).unwrap_or(-1));
                self.play_track(ui, next);
            }
            None => self.stop_music(ui),
        }
    }

    fn music_news(&mut self, ui: &Main, news: News) {
        let music = ui.global::<Music>();
        match news {
            News::Listed(g, name, listed) if g == self.music.listing.load(Ordering::Relaxed) => {
                match listed {
                    Ok(tracks) => {
                        music.set_note(
                            if tracks.is_empty() {
                                format!("No music in {name}.")
                            } else {
                                String::new()
                            }
                            .into(),
                        );
                        self.music.tracks = tracks;
                    }
                    Err(error) => {
                        self.music.tracks.clear();
                        music.set_note(error.into());
                    }
                }
                // Tracks of an album that are no longer where it says are counted.
                if self.music.missing > 0 && self.music.album.is_some() {
                    music.set_note(
                        format!(
                            "{} of the album could not be found where it says.",
                            count_of(self.music.missing, "track", "tracks")
                        )
                        .into(),
                    );
                }
                music.set_source(name.into());
                self.order_music(ui);
                if let Some(path) = self.music.asked.take() {
                    match self.music.index_of(&path) {
                        Some(index) => self.play_track(ui, index),
                        None => music.set_note(
                            format!("{} could not be found.", files::label(&path)).into(),
                        ),
                    }
                }
            }
            News::Listed(..) => {}
            News::Chosen(Choice::Folder(path) | Choice::Playlist(path)) => {
                self.music.follows_main = false;
                self.list_music(ui, path);
            }
            News::Chosen(Choice::SaveTo(path)) => {
                let (text, left_out) = playlist_text(&self.music.tracks);
                let news = self.music.news.clone();
                let _ = std::thread::Builder::new()
                    .name("viewer-music-save".into())
                    .spawn(move || {
                        let written = write_new(&path, &text).map(|()| (path, left_out));
                        let _ = news.send(News::Saved(written));
                    });
            }
            News::Cover(path, pixels) if Some(&path) == self.music.playing.as_ref() => {
                music.set_cover(pixels.map(Image::from_rgba8).unwrap_or_default());
            }
            News::Cover(..) => {}
            News::Saved(Ok((path, 0))) => {
                ui.set_browser_status(format!("Saved {}.", files::label(&path)).into());
            }
            News::Saved(Ok((path, left_out))) => {
                ui.set_browser_status(
                    format!(
                        "Saved {}; {left_out} tracks whose paths hold line breaks or other \
                         characters a playlist cannot carry were left out.",
                        files::label(&path)
                    )
                    .into(),
                );
            }
            News::Saved(Err(error)) => ui.set_browser_status(error.into()),
            // A result for another track than the editor shows only says what happened.
            News::Tagged(track, Ok(copy)) if self.music.editing.as_ref() != Some(&track) => {
                ui.set_browser_status(
                    format!("Saved a copy with the new tags: {}.", files::label(&copy)).into(),
                );
            }
            News::Tagged(track, Err(error)) if self.music.editing.as_ref() != Some(&track) => {
                ui.set_browser_status(error.into());
            }
            News::Tagged(_, Ok(copy)) => {
                music.set_editing(false);
                self.music.editing = None;
                ui.set_browser_status(
                    format!("Saved a copy with the new tags: {}.", files::label(&copy)).into(),
                );
                if let Some(from) = self.music.listed_from.clone().filter(|from| from.is_dir()) {
                    self.list_music(ui, from);
                }
            }
            News::Tagged(_, Err(error)) => {
                music.set_edit_busy(false);
                music.set_edit_problem(error.into());
            }
        }
    }

    fn edit_tags(&mut self, ui: &Main) {
        let music = ui.global::<Music>();
        let Some(track) = usize::try_from(music.get_selected())
            .ok()
            .and_then(|i| self.music.tracks.get(i))
        else {
            return;
        };
        let facts = &track.facts;
        self.music.editing = Some(track.path.clone());
        music.set_edit_title(facts.title.clone().unwrap_or_default().into());
        music.set_edit_artist(facts.artist.clone().unwrap_or_default().into());
        music.set_edit_album(facts.album.clone().unwrap_or_default().into());
        music.set_edit_genre(facts.genre.clone().unwrap_or_default().into());
        music.set_edit_year(facts.year.map(|y| y.to_string()).unwrap_or_default().into());
        music.set_edit_problem("".into());
        music.set_edit_busy(false);
        music.set_editing(true);
    }

    /// Saves the copy with the new tags on a thread, as a large track on a slow drive takes a
    /// while.
    fn save_tags(&mut self, ui: &Main) {
        let music = ui.global::<Music>();
        let Some(path) = self.music.editing.clone() else {
            music.set_editing(false);
            return;
        };
        let year = music.get_edit_year();
        let year = match year.trim() {
            "" => None,
            text => match text.parse::<u16>() {
                Ok(year @ 1..=9999) => Some(year),
                _ => {
                    music.set_edit_problem("The year is a number such as 1999.".into());
                    return;
                }
            },
        };
        let edit = Edit {
            title: music.get_edit_title().into(),
            artist: music.get_edit_artist().into(),
            album: music.get_edit_album().into(),
            genre: music.get_edit_genre().into(),
            year,
        };
        music.set_edit_busy(true);
        music.set_edit_problem("".into());
        let news = self.music.news.clone();
        let spawned = std::thread::Builder::new()
            .name("viewer-music-tags".into())
            .spawn(move || {
                wait_while_held();
                let tagged = std::panic::catch_unwind(|| audio::write_copy(&path, &edit))
                    .unwrap_or_else(|_| Err("This file broke the tag writer.".into()));
                let _ = news.send(News::Tagged(path, tagged));
            });
        if let Err(error) = spawned {
            music.set_edit_busy(false);
            music.set_edit_problem(error.to_string().into());
        }
    }
}

/// Asks the file chooser on a thread, so the window stays responsive.
fn choose_on_thread(
    news: &mpsc::Sender<News>,
    choose: impl FnOnce() -> Option<Choice> + Send + 'static,
) {
    let news = news.clone();
    let _ = std::thread::Builder::new()
        .name("viewer-music-choose".into())
        .spawn(move || {
            if let Some(choice) = choose() {
                let _ = news.send(News::Chosen(choice));
            }
        });
}

/// Connects the music pane's callbacks.
pub(super) fn wire(ui: &Main, state: &Rc<RefCell<Library>>) {
    let music = ui.global::<Music>();
    music.set_tracks(ModelRc::from(state.borrow().music.rows.clone()));
    macro_rules! on {
        ($name:ident, |$library:ident, $ui:ident $(, $arg:ident)*| $body:expr) => {{
            let (weak, state) = (ui.as_weak(), state.clone());
            music.$name(move |$($arg),*| {
                if let Some($ui) = weak.upgrade() {
                    let $library = &mut *state.borrow_mut();
                    $body;
                }
            });
        }};
    }
    on!(on_play, |library, ui, index| {
        if let Ok(index) = usize::try_from(index) {
            library.music.failures = 0;
            library.play_track(&ui, index);
        }
    });
    on!(on_toggle, |library, ui| {
        match (library.music.playing.is_some(), library.music.paused) {
            (true, false) => {
                let _ = library.music.order(Order::Pause);
            }
            (true, true) => {
                if library.music.order(Order::Resume).is_ok() {
                    library.music.paused = false;
                    ui.global::<Music>().set_paused(false);
                }
            }
            _ => {
                let selected = usize::try_from(ui.global::<Music>().get_selected()).unwrap_or(0);
                library.play_track(&ui, selected);
            }
        }
    });
    on!(on_next, |library, ui| library.step_music(&ui, 1));
    on!(on_previous, |library, ui| library.step_music(&ui, -1));
    on!(on_stop, |library, ui| library.stop_music(&ui));
    on!(on_seek, |library, ui, fraction| {
        if library.music.playing.is_some()
            && let Some(length) = library.music.length
        {
            #[expect(clippy::cast_precision_loss, reason = "seconds of a track")]
            let to = f64::from(fraction) * length as f64;
            let _ = library.music.order(Order::Seek(to));
            library.show_time(&ui, to, None);
        }
    });
    on!(on_volume_changed, |library, ui| {
        if let Some(player) = &library.music.player {
            player.order(Order::Volume(ui.global::<Music>().get_volume()));
        }
    });
    on!(on_order_changed, |library, ui| library.order_music(&ui));
    on!(on_add_to_album, |library, ui| library.music_to_album(&ui));
    on!(on_remove_from_album, |library, ui| library
        .music_out_of_album(&ui));
    on!(on_edit_tags, |library, ui| library.edit_tags(&ui));
    on!(on_save_tags, |library, ui| library.save_tags(&ui));
    on!(on_open_folder, |library, ui| {
        let _ = ui;
        choose_on_thread(&library.music.news, || {
            files::choose(files::role::FOLDER, 0)
                .ok()?
                .into_iter()
                .next()
                .map(PathBuf::from)
                .filter(|path| path.is_dir())
                .map(Choice::Folder)
        });
    });
    on!(on_open_playlist, |library, ui| {
        let _ = ui;
        choose_on_thread(&library.music.news, || {
            files::choose(files::role::PLAYLIST, 0)
                .ok()?
                .into_iter()
                .next()
                .map(PathBuf::from)
                .filter(|path| path.is_file())
                .map(Choice::Playlist)
        });
    });
    on!(on_save_playlist, |library, ui| {
        let initial = library
            .music
            .listed_from
            .clone()
            .map(|from| from.with_extension("m3u"))
            .unwrap_or_else(|| PathBuf::from("playlist.m3u"));
        let _ = ui;
        choose_on_thread(&library.music.news, move || {
            files::choose_new_kind("m3u", "playlist", &initial)
                .ok()
                .flatten()
                .map(Choice::SaveTo)
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_read_as_a_clock() {
        assert_eq!(clock(0.0), "0:00");
        assert_eq!(clock(187.4), "3:07");
        assert_eq!(clock(3723.0), "1:02:03");
    }

    #[test]
    fn playlists_name_paths_uris_and_relative_paths() {
        let text = "\u{feff}/m/first.mp3\r\n#EXTINF:3,A\nfile:///m/My%20Music/b%C3%A9.flac\n\
                    file://localhost/m/c.ogg\nfile://server/m/d.ogg\nsub/e.wav\n  \n /m/space.mp3\n\
                    FILE:///m/f.mp3\nfile:/m/g.mp3\n";
        let paths = playlist_paths(text, Path::new("/lists"));
        let expected: Vec<PathBuf> = [
            "/m/first.mp3",
            "/m/My Music/bé.flac",
            "/m/c.ogg",
            "/lists/sub/e.wav",
            "/lists/ /m/space.mp3",
            "/m/f.mp3",
            "/m/g.mp3",
        ]
        .iter()
        .map(PathBuf::from)
        .collect();
        assert_eq!(paths, expected);
    }

    #[test]
    fn a_playlist_names_absolute_paths_and_reads_back() -> Result<(), Box<dyn std::error::Error>> {
        let mut nonce = [0_u8; 8];
        getrandom::fill(&mut nonce)?;
        let folder =
            std::env::temp_dir().join(format!("medley-m3u-{:x}", u64::from_le_bytes(nonce)));
        std::fs::create_dir(&folder)?;
        let result = (|| -> Result<(), Box<dyn std::error::Error>> {
            for name in ["b.wav", "a.wav", "notes.txt", "line\nbreak.wav"] {
                std::fs::write(folder.join(name), b"x")?;
            }
            let tracks = read_folder(&folder)?;
            let names: Vec<&std::ffi::OsStr> =
                tracks.iter().filter_map(|t| t.path.file_name()).collect();
            assert_eq!(names, ["a.wav", "b.wav", "line\nbreak.wav"]);
            let mut tagged = tracks.clone();
            tagged[0].facts.title = Some("One\nline".into());
            tagged[0].facts.artist = Some("Band".into());
            let (text, left_out) = playlist_text(&tagged);
            assert_eq!(left_out, 1, "a path with a line break is left out");
            assert!(text.starts_with("#EXTM3U\n#EXTINF:-1,Band - One line\n"));
            let playlist = folder.join("list.m3u");
            write_new(&playlist, &format!("{text}b.wav\nmissing.wav\n# note\n"))?;
            assert!(write_new(&playlist, "x").is_err(), "never over a file");
            let read: Vec<String> = read_playlist(&playlist)?
                .iter()
                .map(|t| files::label(&t.path))
                .collect();
            assert_eq!(read, ["a.wav", "b.wav", "b.wav"], "relative paths too");
            Ok(())
        })();
        std::fs::remove_dir_all(&folder)?;
        result
    }
}
