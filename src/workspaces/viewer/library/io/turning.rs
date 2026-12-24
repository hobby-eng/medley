//! Saving a video's turn: into the file itself, or into a copy. The picture and sound are never
//! encoded again. An MP4 or MOV says in its header how it is turned, so only that changes there;
//! a Matroska or WebM file is written again by FFmpeg, its streams as they are; any other video,
//! whose container has no place for a turn, becomes a Matroska copy.
use super::{Event, send, thumbnails};
use crate::files;
use crate::media::video::{self, Keeps, Patch};
use std::{
    fs::File,
    io::{self, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard, PoisonError, TryLockError, mpsc},
    thread::JoinHandle,
    time::Duration,
};

/// How much is copied before looking whether StegoCode opened.
const PIECE: u64 = 64 * 1024 * 1024;

/// A saved video counts as changed this much after it last did: the list keeps its place by
/// date, while programs that compare dates see the change (some drives keep even seconds only).
const LATER: Duration = Duration::from_secs(2);

/// How much smaller, in bytes, any file written again may be.
const ROOM: u64 = 1024 * 1024;

const HELD: &str = "Paused while StegoCode is open.";
const NONE_TURNED: &str = "No video chosen is turned.";

/// One video is written at a time, whichever window asked: the disk has enough with one, and two
/// never change one file.
static ONE: Mutex<()> = Mutex::new(());

/// The threads that save, for `finish`.
static UNDER_WAY: Mutex<Vec<JoinHandle<()>>> = Mutex::new(Vec::new());

/// Saves the turns of these videos on a thread of its own, into the files themselves or, with
/// `over` false, into copies where the person chooses.
pub(in super::super) fn start(
    events: &mpsc::Sender<Event>,
    videos: Vec<PathBuf>,
    over: bool,
) -> Result<(), String> {
    let tell = Tell(events.clone());
    let thread = std::thread::Builder::new()
        .name("viewer-video-turn".into())
        .spawn(move || {
            let said = if over {
                save_over(&tell, &videos)
            } else {
                save_copies(&tell, &videos)
            };
            tell.say(said);
        })
        .map_err(|e| format!("Medley could not start the work: {e}"))?;
    let mut under_way = UNDER_WAY.lock().unwrap_or_else(PoisonError::into_inner);
    under_way.retain(|thread| !thread.is_finished());
    under_way.push(thread);
    Ok(())
}

/// Waits until every video asked for is saved; not while StegoCode is open, which nothing would
/// close any more.
pub(in super::super) fn finish() {
    while !thumbnails::held() {
        let next = UNDER_WAY
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pop();
        match next {
            Some(thread) => drop(thread.join()),
            None => return,
        }
    }
}

/// Tells the window how it goes; the work goes on also once the window is closed.
struct Tell(mpsc::Sender<Event>);

impl Tell {
    fn send(&self, event: Event) {
        let _ = send(&self.0, event);
    }

    fn say(&self, message: String) {
        self.send(Event::Message(message));
    }

    /// Waits for its turn to write `path`, and says so.
    fn begin(&self, path: &Path) -> MutexGuard<'static, ()> {
        let name = files::label(path);
        let one = match ONE.try_lock() {
            Ok(one) => one,
            Err(TryLockError::Poisoned(one)) => one.into_inner(),
            Err(TryLockError::WouldBlock) => {
                self.say(format!("{name} is saved after the video before it…"));
                ONE.lock().unwrap_or_else(PoisonError::into_inner)
            }
        };
        thumbnails::wait_while_held();
        self.say(format!("Saving {name} turned…"));
        one
    }
}

/// Gives a file to the trash unless StegoCode opened meanwhile, when nothing is written.
fn trash(path: &Path) -> Result<(), String> {
    if thumbnails::held() {
        return Err(HELD.into());
    }
    crate::platform::trash::trash(path)
}

fn save_over(tell: &Tell, videos: &[PathBuf]) -> String {
    let mut saved = Vec::new();
    let mut errors = Vec::new();
    let mut trashed = false;
    for path in videos {
        let _one = tell.begin(path);
        // Asked once it is its turn: the video before may have been this very file.
        let Some(saving) = crate::turns::saving(path) else {
            continue;
        };
        match into_file(path, saving.quarters, trash) {
            Ok(way) => {
                trashed |= way == Way::Again;
                saved.push(path);
                let own = match way {
                    Way::InPlace(own) => Some(own),
                    Way::Again => None,
                };
                if let Err(error) = saving.done(own) {
                    errors.push(error);
                }
            }
            Err(error) => errors.push(error),
        }
    }
    let mut said = match &saved[..] {
        [] if errors.is_empty() => NONE_TURNED.into(),
        [] => String::new(),
        [one] => format!("Saved the turn into {}.", files::label(one)),
        many => format!("Saved the turns into {} videos.", many.len()),
    };
    if trashed {
        said.push_str(" What was written again is in the trash as it was.");
    }
    with_errors(said, &errors)
}

fn save_copies(tell: &Tell, videos: &[PathBuf]) -> String {
    const CANCELLED: &str = "Nothing was saved.";
    let videos: Vec<(&PathBuf, u8)> = videos
        .iter()
        .map(|path| (path, crate::turns::of(path)))
        .filter(|(_, quarters)| *quarters != 0)
        .collect();
    // Where each goes is asked first, so that no work of others waits for the answer.
    let mut targets: Box<dyn FnMut(&Path) -> PathBuf> = match &videos[..] {
        [] => return NONE_TURNED.into(),
        [(path, _)] => {
            let extension = extension(path);
            let suggested = files::free_name(path, "turned", &extension);
            match files::choose_new_kind(&extension, "video", &suggested) {
                Ok(Some(target)) => Box::new(move |_| target.clone()),
                Ok(None) => return CANCELLED.into(),
                Err(error) => return error,
            }
        }
        _ => match files::choose(files::role::COPIES, 0) {
            Ok(chosen) => match chosen.into_iter().next().map(PathBuf::from) {
                Some(folder) => Box::new(move |path| {
                    let stem = path
                        .file_stem()
                        .map_or_else(|| "video".into(), |s| s.to_string_lossy().into_owned());
                    files::free_name_in(&folder, &format!("{stem}-turned"), &extension(path))
                }),
                None => return CANCELLED.into(),
            },
            Err(error) => return error,
        },
    };
    let mut made = Vec::new();
    let mut errors = Vec::new();
    let mut lost = Lost::default();
    for (path, quarters) in &videos {
        let _one = tell.begin(path);
        let target = targets(path);
        match into_copy(path, *quarters, &target) {
            Ok(without) => {
                lost.cover |= without.cover;
                lost.end |= without.end;
                made.push(target);
            }
            Err(error) => errors.push(error),
        }
    }
    let mut said = match &made[..] {
        [] => String::new(),
        [one] => format!("Saved {}.", one.display()),
        many => format!("Saved {} turned copies.", many.len()),
    };
    let one = made.len() == 1;
    if lost.cover {
        said.push_str(if one {
            " Its cover did not go along."
        } else {
            " Covers did not go along."
        });
    }
    if lost.end {
        said.push_str(if one {
            " It is shorter than the original, which may be damaged: keep that too."
        } else {
            " Some are shorter than their originals, which may be damaged: keep those too."
        });
    }
    with_errors(said, &errors)
}

/// What was done, then the first thing that went wrong and how many more did.
fn with_errors(mut said: String, errors: &[String]) -> String {
    if let Some(first) = errors.first() {
        if !said.is_empty() {
            said.push(' ');
        }
        said.push_str(first);
        match errors.len() - 1 {
            0 => {}
            1 => said.push_str(" One more video was not saved."),
            n => said.push_str(&format!(" {n} more videos were not saved.")),
        }
    }
    said
}

/// The extension of a turned copy: the video's own, or Matroska's where its container has no
/// place for a turn.
fn extension(path: &Path) -> String {
    match video::keeps(path) {
        Keeps::Nowhere => "mkv".into(),
        _ => files::extension_of(path).unwrap_or_else(|| "mp4".into()),
    }
}

/// How a video took its turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Way {
    /// A few bytes of it changed; before, it said this turn itself, in quarters.
    InPlace(u8),
    /// It was written again, and the file before is in the trash.
    Again,
}

/// Puts the turn into the video itself, which is given to `trash` when it is written again.
fn into_file(
    path: &Path,
    quarters: u8,
    trash: impl FnOnce(&Path) -> Result<(), String>,
) -> Result<Way, String> {
    let name = files::label(path);
    let changed = files::own_writable(path)?.modified().ok();
    let failed = |error: String| format!("{name} was not saved: {error}");
    let way = match video::keeps(path) {
        Keeps::Header => {
            let own = crate::turns::own_turn(path).unwrap_or(0);
            let mut file = File::options()
                .read(true)
                .write(true)
                .open(path)
                .map_err(|e| failed(e.to_string()))?;
            let patches = video::turn_patches(&mut file, quarters).map_err(failed)?;
            if let Err(error) = write_patches(&mut file, &patches) {
                // It is as it was, and goes by its date.
                if let Some(changed) = changed {
                    let _ = file.set_modified(changed);
                }
                return Err(failed(error.to_string()));
            }
            Way::InPlace(own)
        }
        Keeps::Rewritten(container) => {
            if video::cover(path).is_some()
                || crate::platform::video::has_cover(path).map_err(failed)?
            {
                return Err(format!(
                    "{name} carries a cover, which writing it again would lose: Save as… writes a \
                     copy without it."
                ));
            }
            files::replace_via_trash_with(
                path,
                |file| match rewrite(path, quarters, container, file)? {
                    true => Ok(()),
                    false => Err(io::Error::other(
                        "FFmpeg could not read all of it, so it may be damaged. Save as… writes \
                         what it can",
                    )),
                },
                trash,
            )?;
            Way::Again
        }
        Keeps::Nowhere => {
            return Err(format!(
                "{name} is of a kind that cannot keep a turn: Save as… writes a Matroska (MKV) \
                 copy, its picture and sound as they are."
            ));
        }
    };
    if let Some(later) = changed.and_then(|changed| changed.checked_add(LATER))
        && let Ok(file) = File::options().write(true).open(path)
    {
        let _ = file.set_modified(later);
    }
    Ok(way)
}

/// What a copy lacks of its original.
#[derive(Debug, Default, PartialEq, Eq)]
struct Lost {
    cover: bool,
    end: bool,
}

/// Writes the video, turned, as the new file `target`.
fn into_copy(path: &Path, quarters: u8, target: &Path) -> Result<Lost, String> {
    let keeps = video::keeps(path);
    let mut whole = true;
    files::publish_copy_with(target, path, |file| match keeps {
        Keeps::Header => {
            copy(&mut File::open(path)?, file)?;
            let patches = video::turn_patches(file, quarters).map_err(io::Error::other)?;
            write_patches(file, &patches)
        }
        Keeps::Rewritten(container) => {
            whole = rewrite(path, quarters, container, file)?;
            Ok(())
        }
        Keeps::Nowhere => {
            whole = rewrite(path, quarters, "matroska", file)?;
            Ok(())
        }
    })
    .map_err(|error| format!("{} was not saved: {error}", files::label(path)))?;
    Ok(Lost {
        cover: keeps != Keeps::Header && crate::platform::video::has_cover(path).unwrap_or(false),
        end: !whole,
    })
}

/// Copies the whole file unless StegoCode opens meanwhile.
fn copy(source: &mut File, target: &mut File) -> io::Result<()> {
    while io::copy(&mut source.take(PIECE), target)? > 0 {
        if thumbnails::held() {
            return Err(io::Error::other(HELD));
        }
    }
    Ok(())
}

/// Writes each change in its place; what was there comes back when one cannot be written.
fn write_patches(file: &mut File, patches: &[Patch]) -> io::Result<()> {
    let write = |mut file: &File, at: u64, bytes: &[u8]| {
        file.seek(SeekFrom::Start(at))?;
        file.write_all(bytes)
    };
    let written = patches
        .iter()
        .try_for_each(|patch| write(file, patch.at, &patch.new))
        .and_then(|()| file.sync_all());
    written.map_err(|error| {
        let back = patches
            .iter()
            .try_for_each(|patch| write(file, patch.at, &patch.old))
            .and_then(|()| file.sync_all());
        match back {
            Ok(()) => error,
            Err(_) => io::Error::other(format!(
                "{error}; it may show turned or not, its picture and sound are as they were"
            )),
        }
    })
}

/// Fills `target` with the video through FFmpeg, and checks that it says the turn; false when
/// it lacks a part of the video, as FFmpeg passes over what it cannot read without a word.
fn rewrite(path: &Path, quarters: u8, container: &str, target: &mut File) -> io::Result<bool> {
    let own = video::facts(path).unwrap_or_default();
    let (start, whole) = crate::platform::video::turned(path, quarters, container, target)
        .map_err(io::Error::other)?;
    let made = video::matroska_facts(target)
        .filter(|made| made.turn == (own.turn + u16::from(quarters) * 90) % 360)
        .ok_or_else(|| io::Error::other("FFmpeg did not write the turn as asked."))?;
    // A Matroska's length counts from 0, wherever its times start.
    let shorter = matches!(
        (own.seconds, made.seconds),
        (Some(before), Some(now)) if now + (before / 100.0).max(1.0) < before - start.max(0.0)
    );
    // It may hold room it does not use, though not most of it.
    let (before, now) = (path.metadata()?.len(), target.metadata()?.len());
    let smaller =
        matches!(video::keeps(path), Keeps::Rewritten(_)) && now.saturating_add(ROOM) < before / 2;
    Ok(whole && !shorter && !smaller)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A second of FFmpeg's test picture, 64 × 48; false where FFmpeg cannot make it.
    fn made(path: &Path) -> bool {
        std::process::Command::new("/usr/bin/ffmpeg")
            .args(["-v", "error", "-f", "lavfi", "-i"])
            .arg("testsrc=size=64x48:rate=10:duration=1")
            .arg(path)
            .status()
            .is_ok_and(|status| status.success())
    }

    fn shown(path: &Path) -> Option<(u32, u32)> {
        video::facts(path)?.shown_size()
    }

    #[test]
    fn an_mp4_takes_a_turn_in_place_and_gives_it_back() {
        let base = files::scratch_folder("turn-mp4");
        let path = base.join("a.mp4");
        if made(&path) {
            let before = std::fs::read(&path).unwrap();
            let changed = path.metadata().unwrap().modified().unwrap();
            let kept = |_: &Path| -> Result<(), String> { panic!("nothing goes to the trash") };
            assert_eq!(into_file(&path, 1, kept), Ok(Way::InPlace(0)));
            assert_eq!(shown(&path), Some((48, 64)));
            assert_eq!(crate::platform::video::shape(&path), Some((48, 64)));
            assert_eq!(
                path.metadata().unwrap().modified().unwrap(),
                changed + LATER,
                "it keeps its place by date"
            );
            let after = std::fs::read(&path).unwrap();
            let differ = before.iter().zip(&after).filter(|(a, b)| a != b).count();
            assert!(before.len() == after.len() && differ <= 36, "{differ}");
            assert_eq!(into_file(&path, 3, kept), Ok(Way::InPlace(1)));
            assert_eq!(std::fs::read(&path).unwrap(), before, "byte for byte");
            // A copy leaves the video as it is and replaces nothing.
            let copy = base.join("copy.mp4");
            assert_eq!(into_copy(&path, 2, &copy), Ok(Lost::default()));
            assert_eq!(video::facts(&copy).unwrap().turn, 180);
            assert_eq!(std::fs::read(&path).unwrap(), before);
            assert!(into_copy(&path, 1, &copy).is_err());
            assert!(into_copy(&path, 1, &path).is_err());
            assert_eq!(video::facts(&copy).unwrap().turn, 180);
        }
        std::fs::remove_dir_all(base).unwrap();
    }

    /// A save in place leaves the size, so once a program sets the date back the file goes by
    /// what it was: it does not turn again, while a copy of it as it was does.
    #[cfg(unix)]
    #[test]
    fn a_saved_video_with_its_old_date_or_another_name_does_not_turn_again() {
        let base = files::scratch_folder("turn-date");
        let (path, copy, link) = (base.join("a.mp4"), base.join("b.mp4"), base.join("c.mp4"));
        if made(&path) {
            let date = path.metadata().unwrap().modified().unwrap();
            let set_date = |path: &Path| {
                let file = File::options().write(true).open(path).unwrap();
                file.set_modified(date).unwrap();
            };
            std::fs::copy(&path, &copy).unwrap();
            set_date(&copy);
            std::fs::hard_link(&path, &link).unwrap();
            crate::turns::turn(std::slice::from_ref(&path), 1).unwrap();
            let turns = || [&path, &copy, &link].map(|path| crate::turns::of(path));
            assert_eq!(turns(), [1, 1, 1]);
            let saving = crate::turns::saving(&path).unwrap();
            assert_eq!(into_file(&path, 1, |_| Ok(())), Ok(Way::InPlace(0)));
            saving.done(Some(0)).unwrap();
            assert_eq!(turns(), [0, 1, 0]);
            assert!(crate::turns::saving(&link).is_none(), "the same file");
            set_date(&path);
            assert_eq!(turns(), [0, 1, 0]);
            // It turns on from there as any other.
            crate::turns::turn(std::slice::from_ref(&path), 2).unwrap();
            assert_eq!(crate::turns::of(&path), 2);
        }
        std::fs::remove_dir_all(base).unwrap();
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_matroska_is_written_again_and_an_avi_becomes_one() {
        let base = files::scratch_folder("turn-mkv");
        let (path, avi) = (base.join("a.mkv"), base.join("b.avi"));
        if made(&path) && made(&avi) {
            assert_eq!(video::keeps(&path), Keeps::Rewritten("matroska"));
            let old = base.join("old.mkv");
            let trash = |from: &Path| std::fs::rename(from, &old).map_err(|e| e.to_string());
            let before = std::fs::read(&path).unwrap();
            if let Err(error) = into_file(&path, 1, trash) {
                // An older FFmpeg says so, and the video stays.
                assert!(error.contains("6.1"), "{error}");
                assert_eq!(std::fs::read(&path).unwrap(), before);
                std::fs::remove_dir_all(base).unwrap();
                return;
            }
            assert_eq!(std::fs::read(&old).unwrap(), before);
            assert_eq!(shown(&path), Some((48, 64)));
            assert_eq!(crate::platform::video::shape(&path), Some((48, 64)));
            assert_eq!(video::facts(&path).unwrap().seconds, Some(1.0));
            std::fs::remove_file(&old).unwrap();
            assert_eq!(into_file(&path, 1, trash), Ok(Way::Again));
            assert_eq!(video::facts(&path).unwrap().turn, 180, "turns add up");
            // An AVI has no place for a turn: the file stays, and a copy is a Matroska.
            assert!(into_file(&avi, 1, |_| Ok(())).unwrap_err().contains("MKV"));
            assert_eq!(extension(&avi), "mkv");
            let copy = base.join("b-turned.mkv");
            assert_eq!(into_copy(&avi, 3, &copy), Ok(Lost::default()));
            assert_eq!(video::facts(&copy).unwrap().turn, 270);
        }
        std::fs::remove_dir_all(base).unwrap();
    }

    /// FFmpeg ends well on a damaged file and leaves out what it could not read: that never
    /// takes the place of the video.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_damaged_matroska_and_one_with_a_cover_stay() {
        let base = files::scratch_folder("turn-damaged");
        let path = base.join("a.mkv");
        let ffmpeg = |arguments: &[&str], out: &Path| {
            std::process::Command::new("/usr/bin/ffmpeg")
                .args(["-v", "error", "-f", "lavfi", "-i"])
                .arg("testsrc=size=320x240:rate=25:duration=20")
                .args(arguments)
                .arg(out)
                .status()
                .is_ok_and(|status| status.success())
        };
        let untouched = |path: &Path, says: &str| {
            let before = std::fs::read(path).unwrap();
            let said = into_file(path, 1, |_| panic!("it stays")).unwrap_err();
            assert_eq!(std::fs::read(path).unwrap(), before);
            says.split('|').any(|says| said.contains(says)) || panic!("{said}")
        };
        if made(&base.join("probe.mkv")) && ffmpeg(&["-c:v", "mpeg4", "-g", "10"], &path) {
            let mut bytes = std::fs::read(&path).unwrap();
            let quarter = bytes.len() / 4;
            bytes[quarter * 2..quarter * 3].fill(0);
            std::fs::write(&path, bytes).unwrap();
            assert!(untouched(&path, "damaged|6.1"));
            // A few bytes lost in a long one leave its length and nearly its size.
            assert!(ffmpeg(&["-y", "-c:v", "mpeg4", "-g", "10"], &path));
            let mut bytes = std::fs::read(&path).unwrap();
            let half = bytes.len() / 2;
            bytes[half..half + 4096].fill(0);
            std::fs::write(&path, bytes).unwrap();
            assert!(untouched(&path, "damaged|6.1"));
            // One whose times start late, or that keeps room for an index, is whole.
            let late = ["-c:v", "mpeg4", "-output_ts_offset", "30"];
            let roomy = ["-c:v", "mpeg4", "-reserve_index_space", "200k"];
            for (name, arguments) in [("late.mkv", &late), ("roomy.mkv", &roomy)] {
                let healthy = base.join(name);
                assert!(ffmpeg(arguments, &healthy));
                match into_file(&healthy, 1, |from| {
                    std::fs::remove_file(from).map_err(|e| e.to_string())
                }) {
                    Ok(way) => assert_eq!(way, Way::Again, "{name}"),
                    Err(error) => assert!(error.contains("6.1"), "{name}: {error}"),
                }
            }
            let picture = base.join("cover.png");
            let covered = base.join("b.mkv");
            assert!(ffmpeg(&["-frames:v", "1"], &picture));
            let attach = picture.to_string_lossy().into_owned();
            let with_cover = [
                "-t",
                "1",
                "-attach",
                &attach,
                "-metadata:s:t",
                "mimetype=image/png",
            ];
            if ffmpeg(&with_cover, &covered) {
                assert!(untouched(&covered, "cover"));
                let copy = base.join("copy.mkv");
                if let Ok(lost) = into_copy(&covered, 1, &copy) {
                    assert_eq!(
                        lost,
                        Lost {
                            cover: true,
                            end: false
                        }
                    );
                }
            }
        }
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn a_broken_or_foreign_file_stays_as_it_is() {
        let base = files::scratch_folder("turn-broken");
        let path = base.join("a.mp4");
        std::fs::write(&path, b"\0\0\0\x10ftypisom\0\0\0\0\0\0\0\x0cmoovnone").unwrap();
        let before = std::fs::read(&path).unwrap();
        assert!(into_file(&path, 1, |_| Ok(())).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), before);
        assert!(into_copy(&path, 1, &base.join("b.mp4")).is_err());
        assert_eq!(
            std::fs::read_dir(&base).unwrap().count(),
            1,
            "no copy is left"
        );
        #[cfg(unix)]
        {
            let link = base.join("link.mp4");
            std::os::unix::fs::symlink(&path, &link).unwrap();
            assert!(
                into_file(&link, 1, |_| Ok(()))
                    .unwrap_err()
                    .contains("link")
            );
        }
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn what_went_wrong_is_said_once_with_how_many_more() {
        let errors = ["a failed.".to_owned(), "b failed.".to_owned()];
        assert_eq!(with_errors(String::new(), &errors[..1]), "a failed.");
        assert_eq!(
            with_errors("Saved.".into(), &errors),
            "Saved. a failed. One more video was not saved."
        );
    }
}
