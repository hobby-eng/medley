//! How videos are shown turned: a turn made in Medley shows from then on, before it is saved into
//! the file, and is kept in `$XDG_CONFIG_HOME/medley/turns.txt` (by default
//! `~/.config/medley/turns.txt`). A video is known there by its size in bytes and the moment it
//! last changed, never by its name or folder: the turn follows a file that is renamed or moved,
//! the list names no file, and a video changed since shows as it is.
use crate::files::{self, BaseFolder};
use std::{
    collections::{BTreeSet, HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicUsize, Ordering},
    },
    time::UNIX_EPOCH,
};

/// The most turns kept; the oldest go first.
const MOST: usize = 10_000;
/// The longest list read, in bytes: `MOST` lines of the longest numbers, and room to spare.
const MAX_FILE: u64 = 1024 * 1024;

/// A file by its size and its last change, in nanoseconds since 1970.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct Key(u64, u128);

impl Key {
    fn of(path: &Path) -> Option<Self> {
        let info = std::fs::metadata(path).ok()?;
        let changed = info.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
        Some(Self(info.len(), changed.as_nanos()))
    }
}

/// A turn kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Kept {
    /// Its place in the order the turns were made.
    place: u64,
    /// Quarters clockwise, 1 to 3.
    quarters: u8,
    /// After a save in place, which leaves the size: the quarters the file itself said before.
    /// The turn holds only for a file that still says them, so that the one saved does not turn
    /// again when a program sets its date back.
    own: Option<u8>,
}

/// How the video itself says it is turned, in quarters clockwise.
pub fn own_turn(path: &Path) -> Option<u8> {
    u8::try_from(crate::media::video::facts(path)?.turn / 90).ok()
}

/// The turns kept, by the video.
#[derive(Debug, Default, PartialEq, Eq)]
struct Turns {
    kept: HashMap<Key, Kept>,
    next: u64,
}

/// Quarters as the list writes them.
const DEGREES: [&str; 4] = ["0", "90", "180", "270"];

impl Turns {
    fn set(&mut self, key: Key, quarters: u8, own: Option<u8>) {
        if quarters.is_multiple_of(4) {
            self.kept.remove(&key);
            return;
        }
        self.kept.insert(
            key,
            Kept {
                place: self.next,
                quarters: quarters % 4,
                own,
            },
        );
        self.next += 1;
        if self.kept.len() > MOST
            && let Some(oldest) = self
                .kept
                .iter()
                .min_by_key(|(_, kept)| kept.place)
                .map(|(key, _)| *key)
        {
            self.kept.remove(&oldest);
        }
    }

    fn get(&self, key: Key) -> Option<Kept> {
        self.kept.get(&key).copied()
    }

    /// The list as lines of size, moment and degrees, and after a save in place the degrees the
    /// file said before; lines that do not read are left out.
    fn parse(text: &str) -> Self {
        let mut turns = Self::default();
        let quarters = |word: &str| {
            let place = DEGREES.iter().position(|degrees| *degrees == word)?;
            u8::try_from(place).ok()
        };
        for line in text.lines().take(MOST) {
            let words: Vec<&str> = line.split(' ').collect();
            let (size, changed, turn, own) = match words[..] {
                [size, changed, turn] => (size, changed, turn, None),
                [size, changed, turn, own] => match quarters(own) {
                    Some(own) => (size, changed, turn, Some(own)),
                    None => continue,
                },
                _ => continue,
            };
            if let (Ok(size), Ok(changed), Some(turn)) =
                (size.parse(), changed.parse(), quarters(turn))
            {
                turns.set(Key(size, changed), turn, own);
            }
        }
        turns
    }

    fn text(&self) -> String {
        let mut lines: Vec<_> = self.kept.iter().collect();
        lines.sort_by_key(|(_, kept)| kept.place);
        let degrees = |quarters: u8| DEGREES[usize::from(quarters % 4)];
        lines
            .into_iter()
            .map(|(Key(size, changed), kept)| {
                let own = kept
                    .own
                    .map_or_else(String::new, |own| format!(" {}", degrees(own)));
                format!("{size} {changed} {}{own}\n", degrees(kept.quarters))
            })
            .collect()
    }

    /// The list in `path`, read only from a regular file of this account's private folder, not
    /// through a link; `None` where there is none that can be read.
    fn load(path: &Path) -> Option<Self> {
        if let Some(folder) = path.parent() {
            files::owner::check_private(folder).ok()?;
        }
        let bytes = files::owner::read(path, MAX_FILE).ok()?;
        Some(Self::parse(&String::from_utf8(bytes).ok()?))
    }

    /// Writes the list for this account alone, replacing the old one in one step.
    fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(folder) = path.parent() {
            files::owner::folder(folder)?;
            files::owner::check_private(folder)?;
        }
        // Not written through: the window waits for this, and a disk busy with a film is slow.
        files::owner::replace(path, self.text().as_bytes(), files::owner::Flush::Cached)
    }
}

/// The turns of this process, read from the list when first asked.
#[derive(Default)]
struct State {
    turns: Turns,
    /// The list could not be written, so it holds less than `turns`.
    ahead: bool,
    /// The videos being saved, which go by what they were until that is done: a turn made
    /// meanwhile is not lost between the old file and the new one.
    saving: HashMap<PathBuf, Key>,
    /// What changed since Medley started, by which each window learns of it: the lengths in
    /// bytes of the videos turned, and the videos saved with their lengths before.
    turned: Vec<u64>,
    saved: Vec<(PathBuf, u64)>,
}

/// How long `State::turned` and `State::saved` are, which every window asks all the time and
/// must not wait for.
static TURNED: AtomicUsize = AtomicUsize::new(0);
static SAVED: AtomicUsize = AtomicUsize::new(0);

impl State {
    fn was_turned(&mut self, key: Key) {
        self.turned.push(key.0);
        TURNED.store(self.turned.len(), Ordering::Release);
    }

    fn was_saved(&mut self, path: &Path, before: Key) {
        self.saved.push((path.to_path_buf(), before.0));
        SAVED.store(self.saved.len(), Ordering::Release);
    }

    /// Reads the list again before a change, as another Medley may have written it since.
    fn read_again(&mut self) {
        if !self.ahead
            && let Some(turns) = file().and_then(|path| Turns::load(&path))
        {
            self.turns = turns;
        }
    }

    fn keep(&mut self) -> Result<(), String> {
        let Some(path) = file() else {
            return Ok(());
        };
        let kept = self.turns.save(&path);
        self.ahead = kept.is_err();
        kept.map_err(|error| format!("The turn is not remembered after Medley closes: {error}"))
    }
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn with<T>(work: impl FnOnce(&mut State) -> T) -> T {
    let mut state = STATE.lock().unwrap_or_else(PoisonError::into_inner);
    work(state.get_or_insert_with(|| {
        let mut state = State::default();
        state.read_again();
        state
    }))
}

/// Where the list is kept; nowhere in a test, which never touches the person's own.
fn file() -> Option<PathBuf> {
    if cfg!(test) {
        return None;
    }
    Some(
        files::base_folder(BaseFolder::Config)?
            .join("medley")
            .join("turns.txt"),
    )
}

/// What a video goes by, looked at while the list is free: a drive that is gone holds up only
/// whoever asks about a video on it.
struct Look {
    key: Key,
    /// How the file itself says it is turned, looked at only where a turn kept asks for it.
    own: Option<Option<u8>>,
    /// It was being saved, and how many videos were saved before.
    saving: bool,
    saved: usize,
}

impl Look {
    fn at(path: &Path) -> Option<Self> {
        let (saving, saved) = with(|state| (state.saving.get(path).copied(), state.saved.len()));
        let key = saving.or_else(|| Key::of(path))?;
        let asks = with(|state| state.turns.get(key).is_some_and(|kept| kept.own.is_some()));
        Some(Self {
            key,
            own: (asks && saving.is_none()).then(|| own_turn(path)),
            saving: saving.is_some(),
            saved,
        })
    }

    /// How the video is shown turned; `None` when it must be looked at again, as a save of it
    /// began or ended meanwhile.
    fn turn(&self, state: &State, path: &Path) -> Option<u8> {
        let saving = state.saving.get(path);
        let since = state.saved.get(self.saved..).unwrap_or_default();
        if self.saving != saving.is_some()
            || saving.is_some_and(|key| *key != self.key)
            || since.iter().any(|(saved, _)| saved == path)
        {
            return None;
        }
        let Some(kept) = state.turns.get(self.key) else {
            return Some(0);
        };
        match (kept.own, self.own) {
            (Some(own), Some(says)) if says != Some(own) => Some(0),
            (Some(_), None) if !self.saving => None,
            _ => Some(kept.quarters),
        }
    }
}

/// Does `work` on the list with what the video at `path` goes by and how it is shown turned.
fn on<T>(path: &Path, mut work: impl FnMut(&mut State, Key, u8) -> T) -> Option<T> {
    loop {
        let look = Look::at(path)?;
        let done = with(|state| {
            let quarters = look.turn(state, path)?;
            Some(work(state, look.key, quarters))
        });
        if done.is_some() {
            return done;
        }
    }
}

/// How the video at `path` is shown turned, in quarters clockwise from 0 to 3, beyond what the
/// file itself says.
pub fn of(path: &Path) -> u8 {
    // With no turn kept, no file is looked at.
    if with(|state| state.turns.kept.is_empty()) {
        return 0;
    }
    on(path, |_, _, quarters| quarters).unwrap_or(0)
}

/// Shows these videos turned by `quarters` more; copies alike in size and moment are one video
/// here, and turn once. The turns hold while Medley runs also where the list could not be
/// written, which the error says.
pub fn turn(videos: &[PathBuf], quarters: u8) -> Result<(), String> {
    let mut kept = Ok(());
    let mut turned = BTreeSet::new();
    let mut left: Vec<&PathBuf> = videos.iter().collect();
    while !left.is_empty() {
        let looks: Vec<(&PathBuf, Look)> = left
            .drain(..)
            .filter_map(|path| Some((path, Look::at(path)?)))
            .collect();
        with(|state| {
            state.read_again();
            for (path, look) in looks {
                let Some(now) = look.turn(state, path) else {
                    left.push(path);
                    continue;
                };
                if turned.insert(look.key) {
                    let own = state.turns.get(look.key).and_then(|kept| kept.own);
                    let own = look.own.unwrap_or(own);
                    state.turns.set(look.key, now + quarters % 4, own);
                    state.was_turned(look.key);
                }
            }
            kept = state.keep();
        });
    }
    kept
}

/// How much of what changed a window has taken up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seen {
    turned: usize,
    saved: usize,
}

/// What changed since a window last looked.
pub struct News {
    /// The lengths in bytes of the videos turned.
    pub turned: HashSet<u64>,
    /// The videos saved, and the lengths they had before.
    pub saved: Vec<(PathBuf, u64)>,
}

impl Seen {
    /// All that changed until now. It waits for nothing.
    pub fn now() -> Self {
        Self {
            turned: TURNED.load(Ordering::Acquire),
            saved: SAVED.load(Ordering::Acquire),
        }
    }

    /// What changed since, up to `until`, if anything did.
    pub fn news(&mut self, until: Self) -> Option<News> {
        if *self == until {
            return None;
        }
        let since = std::mem::replace(self, until);
        Some(with(|state| News {
            turned: state
                .turned
                .get(since.turned..until.turned)
                .unwrap_or_default()
                .iter()
                .copied()
                .collect(),
            saved: state
                .saved
                .get(since.saved..until.saved)
                .unwrap_or_default()
                .to_vec(),
        }))
    }
}

/// A video whose turn is being written into its file.
pub struct Saving {
    path: PathBuf,
    before: Key,
    /// The turn to write, in quarters clockwise, 1 to 3.
    pub quarters: u8,
}

/// Takes up saving the turn of the video at `path`; `None` where it shows as the file has it, as
/// when it was saved under another name of the same file, which the windows learn too.
pub fn saving(path: &Path) -> Option<Saving> {
    on(path, |state, before, quarters| {
        if quarters == 0 {
            state.was_saved(path, before);
            return None;
        }
        state.saving.insert(path.to_path_buf(), before);
        Some(Saving {
            path: path.to_path_buf(),
            before,
            quarters,
        })
    })
    .flatten()
}

impl Saving {
    /// The file says the turn itself now: only what was turned meanwhile stays beside it. `own`
    /// is what the file said before, in quarters, when it was changed in place. The file as it
    /// was keeps its turn, as an identical copy or one brought back from the trash shows with it.
    pub fn done(self, own: Option<u8>) -> Result<(), String> {
        let now = Key::of(&self.path);
        // Its date may be as before, where it could not be set.
        let says = now
            .filter(|now| *now == self.before)
            .and_then(|_| own_turn(&self.path));
        with(|state| {
            state.read_again();
            state.saving.remove(&self.path);
            state.was_saved(&self.path, self.before);
            let kept = state.turns.get(self.before).map_or(0, |kept| kept.quarters);
            let left = (kept + 4 - self.quarters) % 4;
            if own.is_some() {
                state.turns.set(self.before, kept, own);
            }
            // With nothing left, a turn there is an identical copy's, saved before this one.
            if left != 0
                && let Some(now) = now
            {
                state.turns.set(now, left, says);
            }
            state.keep()
        })
    }
}

impl Drop for Saving {
    fn drop(&mut self) {
        with(|state| state.saving.remove(&self.path));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turns_add_up_and_the_list_reads_back() {
        let (a, b) = (Key(10, 5), Key(u64::MAX, u128::from(u64::MAX)));
        let mut turns = Turns::default();
        let of = |turns: &Turns, key| turns.get(key).map_or(0, |kept| kept.quarters);
        turns.set(a, 1, None);
        turns.set(b, 6, Some(3));
        assert_eq!((of(&turns, a), of(&turns, b)), (1, 2));
        assert_eq!(
            turns.text(),
            "10 5 90\n18446744073709551615 18446744073709551615 180 270\n"
        );
        assert_eq!(Turns::parse(&turns.text()), turns);
        turns.set(a, 4, None);
        assert_eq!(of(&turns, a), 0, "a whole turn is none");
        assert_eq!(turns.kept.len(), 1);
        let odd = Turns::parse("no\n1 2 45\n1 2\n-1 2 90\n5 6 90 1\n3 4 270\n");
        assert_eq!(odd.text(), "3 4 270\n");
    }

    #[test]
    fn the_oldest_turn_goes_when_the_list_is_full() {
        let mut turns = Turns::default();
        for n in 0..=MOST as u64 {
            turns.set(Key(n, 0), 1, None);
        }
        assert_eq!(turns.kept.len(), MOST);
        assert!(turns.get(Key(0, 0)).is_none() && turns.get(Key(1, 0)).is_some());
    }

    #[test]
    fn a_turn_follows_a_renamed_file_and_not_a_changed_one() {
        let base = files::scratch_folder("turns");
        let (path, moved) = (base.join("a.mp4"), base.join("b.mp4"));
        std::fs::write(&path, b"video of some length for this test alone").unwrap();
        turn(std::slice::from_ref(&path), 3).unwrap();
        std::fs::rename(&path, &moved).unwrap();
        assert_eq!((of(&path), of(&moved)), (0, 3));
        std::fs::write(&moved, b"another").unwrap();
        assert_eq!(of(&moved), 0);
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn copies_alike_turn_once_and_each_is_saved() {
        let base = files::scratch_folder("turns-twins");
        let paths = [base.join("a.mp4"), base.join("b.mp4")];
        let moment = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_234);
        let write = |path: &Path, bytes: &[u8]| {
            std::fs::write(path, bytes).unwrap();
            let file = std::fs::File::options().write(true).open(path).unwrap();
            file.set_modified(moment).unwrap();
        };
        paths
            .iter()
            .for_each(|path| write(path, b"twins of one length"));
        turn(&paths, 1).unwrap();
        assert_eq!((of(&paths[0]), of(&paths[1])), (1, 1));
        let first = saving(&paths[0]).unwrap();
        std::fs::write(&paths[0], b"written again").unwrap();
        assert_eq!(
            of(&paths[0]),
            1,
            "it goes by what it was until that is done"
        );
        first.done(None).unwrap();
        assert_eq!((of(&paths[0]), of(&paths[1])), (0, 1));
        assert!(saving(&paths[0]).is_none());
        assert_eq!(saving(&paths[1]).map(|one| one.quarters), Some(1));
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn a_turn_made_while_the_file_is_saved_stays() {
        let base = files::scratch_folder("turns-saving");
        let path = base.join("a.mkv");
        std::fs::write(&path, b"a video about to be saved").unwrap();
        turn(std::slice::from_ref(&path), 1).unwrap();
        let one = saving(&path).unwrap();
        std::fs::write(&path, b"a video saved with its turn").unwrap();
        turn(std::slice::from_ref(&path), 2).unwrap();
        assert_eq!(one.quarters, 1);
        one.done(None).unwrap();
        assert_eq!(of(&path), 2);
        // One that failed leaves the turn as it was.
        drop(saving(&path).unwrap());
        assert_eq!(of(&path), 2);
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn a_window_learns_what_was_turned_and_saved_since() {
        let base = files::scratch_folder("turns-news");
        let path = base.join("a.mkv");
        // A length no other test's video has: the news are the program's.
        std::fs::write(&path, [7; 12_347]).unwrap();
        let mut seen = Seen::now();
        turn(std::slice::from_ref(&path), 1).unwrap();
        let news = seen.news(Seen::now()).unwrap();
        assert!(news.turned.contains(&12_347));
        let saving = saving(&path).unwrap();
        std::fs::write(&path, [7; 12_348]).unwrap();
        saving.done(None).unwrap();
        let news = seen.news(Seen::now()).unwrap();
        assert!(!news.turned.contains(&12_347));
        assert!(news.saved.contains(&(path, 12_347)));
        let now = seen;
        assert!(seen.news(now).is_none());
        std::fs::remove_dir_all(base).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn the_list_is_written_for_this_account_alone() {
        use std::os::unix::fs::PermissionsExt;
        let base = files::scratch_folder("turns-list");
        let path = base.join("medley").join("turns.txt");
        let mut turns = Turns::default();
        turns.set(Key(7, 8), 2, None);
        turns.save(&path).unwrap();
        assert_eq!(
            std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert_eq!(Turns::load(&path), Some(turns));
        std::fs::remove_dir_all(base).unwrap();
    }
}
