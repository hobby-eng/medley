//! What a person measured, pointed at and wrote on a picture, kept in Medley's own data, one
//! small text file for each picture under `$XDG_DATA_HOME/medley/marks` (by default
//! `~/.local/share/medley/marks`). The picture's file is never changed, and is named nowhere:
//! it is known by what it holds, so its marks come back after it was renamed, moved or copied.
use super::figures::{Figure, Kind, MOST_POINTS, Point};
use super::scale::{Scale, Source};
use crate::files::{self, owner};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs::TryLockError;
use std::io::{Read, Seek};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// The most figures drawn on one frame, and the most figures and points one picture keeps.
pub const MOST_FIGURES: usize = 200;
const MOST_ALTOGETHER: usize = 5000;
const MOST_POINTS_ALTOGETHER: usize = 50_000;
/// The furthest from a picture's corner anything is drawn, in pixels.
const FURTHEST: f64 = 1e7;
/// The most letters of what is written beside a figure.
pub const MOST_LETTERS: usize = 500;
const MAX_FILE: u64 = 16 * 1024 * 1024;
const FIRST_LINE: &str = "Medley marks 1";
/// How much of a file is read at once.
const PIECE: usize = 1024 * 1024;

/// What is kept of one picture: the figures of each of its frames, from 0, and the scale the
/// person set, as the millimetres a pixel covers across and down.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Marks {
    pub frames: BTreeMap<usize, Vec<Figure>>,
    pub scale: Option<Scale>,
}

/// What a file is known by: all it holds, hashed. A part would not do: two scans of one series,
/// kept as they are, differ in as little as a few rows.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Known(String);

/// A picture's file, and the one beside it that holds a volume's values, opened with their
/// lengths: what is read of them stays the same though they are renamed or others take their
/// place.
pub struct Opened {
    files: Vec<(std::fs::File, u64)>,
    pub place: Place,
}

/// Which file a picture was in as it was opened, whatever its name is since, and how many were
/// opened before it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    file: FileId,
    turn: Turn,
}

/// When a file was opened, or written: after whatever took its turn before.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Turn(u64);

impl Turn {
    pub fn next() -> Self {
        static TURNS: AtomicU64 = AtomicU64::new(0);
        Self(TURNS.fetch_add(1, Ordering::SeqCst))
    }
}

/// What tells a file from its copies: the device and its number there; elsewhere when it was
/// made.
#[cfg(unix)]
type FileId = (u64, u64);
#[cfg(not(unix))]
type FileId = Option<std::time::SystemTime>;

impl Place {
    /// The place of the file these are the facts of, which was opened after its `turn` was
    /// taken, or written before.
    pub fn of(info: &std::fs::Metadata, turn: Turn) -> Self {
        #[cfg(unix)]
        let file = {
            use std::os::unix::fs::MetadataExt;
            (info.dev(), info.ino())
        };
        #[cfg(not(unix))]
        let file = info.created().ok();
        Self { file, turn }
    }

    /// Whether both are the same file.
    pub fn is(&self, other: &Self) -> bool {
        self.file == other.file
    }

    /// Whether it was opened before the other.
    pub fn before(&self, other: &Self) -> bool {
        self.turn < other.turn
    }
}

impl Opened {
    pub fn at(path: &Path) -> Result<Self, String> {
        let turn = Turn::next();
        let beside = super::data_beside(path);
        let files = std::iter::once(path)
            .chain(beside.as_deref())
            .map(files::open_regular)
            .collect::<Result<Vec<_>, _>>()?;
        let info = files.first().map(|(file, _)| file.metadata());
        let info = info.ok_or("No file was opened.")?;
        let place = Place::of(&info.map_err(|e| e.to_string())?, turn);
        Ok(Self { files, place })
    }

    /// The size of the picture's own file and when what it holds changed.
    pub fn content(&self) -> Option<(u64, std::time::SystemTime)> {
        let info = self.files.first()?.0.metadata().ok()?;
        Some((info.len(), info.modified().ok()?))
    }
}

impl Known {
    #[cfg(test)]
    fn of(path: &Path, still: &dyn Fn() -> bool) -> Result<Option<Self>, String> {
        Self::read(&mut Opened::at(path)?, still)
    }

    /// Reads what the picture in these files is known by, from their start; `None` once it is
    /// not wanted any more.
    pub fn read(files: &mut Opened, still: &dyn Fn() -> bool) -> Result<Option<Self>, String> {
        let mut hash = Sha256::new();
        for (file, length) in &mut files.files {
            if !add(&mut hash, (file, *length), still)? {
                return Ok(None);
            }
        }
        Ok(Some(Self::from(hash)))
    }

    /// What a picture is known by whose one file holds this.
    pub fn holding(bytes: &[u8]) -> Self {
        let mut hash = Sha256::new();
        hash.update((bytes.len() as u64).to_le_bytes());
        hash.update(bytes);
        Self::from(hash)
    }

    fn from(hash: Sha256) -> Self {
        let mut name = String::with_capacity(64);
        for byte in hash.finalize() {
            let _ = write!(name, "{byte:02x}");
        }
        Self(name)
    }

    fn file(&self, folder: &Path) -> PathBuf {
        folder.join(format!("{}.txt", self.0))
    }
}

/// Adds the length of a file and all it holds; `false` where it was left off.
fn add(
    hash: &mut Sha256,
    (file, length): (&mut std::fs::File, u64),
    still: &dyn Fn() -> bool,
) -> Result<bool, String> {
    file.rewind().map_err(|e| e.to_string())?;
    hash.update(length.to_le_bytes());
    let mut piece = vec![0; PIECE];
    loop {
        if !still() {
            return Ok(false);
        }
        match file.read(&mut piece).map_err(|e| e.to_string())? {
            0 => return Ok(true),
            read => hash.update(&piece[..read]),
        }
    }
}

/// Where the marks are; tests keep them only where they say.
fn folder() -> Option<PathBuf> {
    #[cfg(test)]
    return tests::FOLDER.with_borrow(Clone::clone);
    #[cfg(not(test))]
    Some(
        files::base_folder(files::BaseFolder::Data)?
            .join("medley")
            .join("marks"),
    )
}

const NAMES: [(Kind, &str); 7] = [
    (Kind::Length, "length"),
    (Kind::Angle, "angle"),
    (Kind::Lines, "lines"),
    (Kind::Ellipse, "ellipse"),
    (Kind::Outline, "outline"),
    (Kind::Arrow, "arrow"),
    (Kind::Note, "note"),
];

impl Marks {
    pub fn is_empty(&self) -> bool {
        self.scale.is_none() && self.frames.values().all(Vec::is_empty)
    }

    /// The marks as lines: a frame's number, then its figures, each its kind, its points and
    /// what is written beside it.
    pub fn text(&self) -> String {
        let mut out = format!("{FIRST_LINE}\n");
        if let Some((x, y)) = self.scale.as_ref().and_then(|scale| scale.pixel) {
            let _ = writeln!(out, "scale {x} {y}");
        }
        for (frame, figures) in self.frames.iter().filter(|(_, list)| !list.is_empty()) {
            let _ = writeln!(out, "frame {frame}");
            for figure in figures {
                let name = NAMES
                    .iter()
                    .find(|(kind, _)| *kind == figure.kind)
                    .map_or("", |(_, name)| name);
                out.push_str(name);
                for (x, y) in &figure.points {
                    let _ = write!(out, " {x:.3} {y:.3}");
                }
                if !figure.words.is_empty() {
                    out.push_str(" | ");
                    out.push_str(&one_line(&figure.words));
                }
                out.push('\n');
            }
        }
        out
    }

    /// The marks these lines give; a line that does not read is left out.
    fn parse(text: &str) -> Result<Self, String> {
        let mut lines = text.lines();
        if lines.next() != Some(FIRST_LINE) {
            return Err("they were written by another version of Medley".into());
        }
        let mut marks = Self::default();
        let mut frame = None;
        let mut room = (MOST_ALTOGETHER, MOST_POINTS_ALTOGETHER);
        for line in lines {
            let (line, words) = line.split_once(" | ").unwrap_or((line, ""));
            let mut parts = line.split(' ');
            let name = parts.next().unwrap_or_default();
            if name == "frame" {
                frame = parts.next().and_then(|n| n.parse().ok());
                continue;
            }
            let numbers: Option<Vec<f64>> = parts
                .take(2 * MOST_POINTS + 2)
                .map(|n| n.parse().ok().filter(|n: &f64| n.abs() <= FURTHEST))
                .collect();
            let Some(numbers) = numbers else {
                continue;
            };
            if name == "scale" {
                if let &[x, y] = numbers.as_slice() {
                    marks.scale = Scale::whole((x, y), Source::Person);
                }
                continue;
            }
            let Some((kind, _)) = NAMES.iter().find(|(_, known)| *known == name) else {
                continue;
            };
            let points: Vec<Point> = numbers
                .as_chunks::<2>()
                .0
                .iter()
                .map(|&[x, y]| (x, y))
                .collect();
            let Some(frame) = frame else {
                continue;
            };
            room = room
                .0
                .checked_sub(1)
                .zip(room.1.checked_sub(points.len()))
                .ok_or(TOO_MANY)?;
            let mut figure = Figure::new(*kind, points);
            figure.words = words.chars().take(MOST_LETTERS).collect();
            if figure.whole() && (*kind != Kind::Note || !figure.words.is_empty()) {
                marks.frames.entry(frame).or_default().push(figure);
            }
        }
        Ok(marks)
    }

    /// The marks without notes nothing is written in yet, which no file keeps.
    #[must_use]
    pub fn said(mut self) -> Self {
        for list in self.frames.values_mut() {
            list.retain(|figure| figure.kind != Kind::Note || !figure.words.is_empty());
        }
        self
    }

    /// Whether both have the same marks, in whatever order.
    pub fn alike(&self, other: &Self) -> bool {
        let none = Vec::new();
        let mut frames = self.frames.keys().chain(other.frames.keys());
        self.scale == other.scale
            && frames.all(|frame| {
                let of = |marks: &Self| marks.frames.get(frame).unwrap_or(&none).clone();
                let (some, others) = (of(self), of(other));
                some.len() == others.len()
                    && some.iter().all(|one| others.iter().any(|o| same(one, o)))
            })
    }

    /// Refuses more marks than one picture keeps.
    fn held(&self) -> Result<(), String> {
        let figures = || self.frames.values().flatten();
        let points: usize = figures().map(|figure| figure.points.len()).sum();
        if figures().count() > MOST_ALTOGETHER || points > MOST_POINTS_ALTOGETHER {
            return Err(TOO_MANY.into());
        }
        Ok(())
    }
}

const TOO_MANY: &str = "there are more of them than one picture keeps";

/// Whether two figures are the same one, as near as their file keeps them.
pub fn same(a: &Figure, b: &Figure) -> bool {
    let near = |a: f64, b: f64| (a - b).abs() < 0.002;
    a.kind == b.kind
        && a.words == b.words
        && a.points.len() == b.points.len()
        && a.points
            .iter()
            .zip(&b.points)
            .all(|(a, b)| near(a.0, b.0) && near(a.1, b.1))
}

/// The marks of one window put together with those another wrote since: `now` with what is
/// `there` and was not `before`, and without what was `before` and is not there any more.
pub fn merged(before: &Marks, there: &Marks, now: &Marks) -> Marks {
    let has = |marks: &Marks, frame: &usize, one: &Figure| {
        marks
            .frames
            .get(frame)
            .is_some_and(|list| list.iter().any(|known| same(known, one)))
    };
    let mut all = now.clone();
    for (frame, list) in &mut all.frames {
        list.retain(|one| !has(before, frame, one) || has(there, frame, one));
    }
    for (frame, list) in &there.frames {
        for one in list {
            if !has(before, frame, one) && !has(now, frame, one) {
                all.frames.entry(*frame).or_default().push(one.clone());
            }
        }
    }
    if now.scale == before.scale {
        all.scale.clone_from(&there.scale);
    }
    all
}

/// Words on one line, without what would break the file's own lines.
pub fn one_line(words: &str) -> String {
    let words: String = words
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(MOST_LETTERS)
        .collect();
    words.trim().to_owned()
}

/// What was kept of the picture known so; why not, where nothing can be read and so nothing
/// may be written over it.
pub fn load(known: &Known) -> Result<Marks, String> {
    let read = || {
        let folder = folder().ok_or("there is no folder for Medley's own data")?;
        owner::check_private(&folder)?;
        load_from(&folder, known)
    };
    read().map_err(|error| format!("The marks of this photo cannot be kept: {error}"))
}

fn load_from(folder: &Path, known: &Known) -> Result<Marks, String> {
    match owner::read(&known.file(folder), MAX_FILE) {
        Ok(bytes) => {
            Marks::parse(&String::from_utf8(bytes).map_err(|_| "they are no text any more")?)
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Marks::default()),
        Err(error) => Err(error.to_string()),
    }
}

/// Keeps `marks` for the picture known so, in place of those there `before` as this window
/// knew them, with what another window changed since; none takes its file away.
pub fn keep(known: &Known, marks: &Marks, before: &Marks) -> Result<(), String> {
    let folder = folder().ok_or("There is no folder for Medley's own data.")?;
    keep_in(&folder, known, marks, before)
        .map_err(|error| format!("The marks were not kept: {error}"))
}

/// Holds the marks against another Medley that writes them too, until what it gives is dropped:
/// one that read them before this one wrote would write them back.
fn alone(folder: &Path) -> Result<Option<std::fs::File>, String> {
    const PATIENCE: Duration = Duration::from_secs(5);
    let file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(folder.join("lock"))
        .map_err(|e| e.to_string())?;
    let since = Instant::now();
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(Some(file)),
            Err(TryLockError::WouldBlock) if since.elapsed() < PATIENCE => {
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(TryLockError::WouldBlock) => return Err("another Medley holds them".into()),
            // Some network disks have no locks.
            Err(TryLockError::Error(_)) => return Ok(None),
        }
    }
}

fn keep_in(folder: &Path, known: &Known, marks: &Marks, before: &Marks) -> Result<(), String> {
    if marks.is_empty() && !folder.exists() {
        return Ok(());
    }
    owner::folder(folder)?;
    owner::check_private(folder)?;
    let _alone = alone(folder)?;
    let path = known.file(folder);
    let there = load_from(folder, known)?;
    let marks = &merged(before, &there, marks);
    if marks.is_empty() {
        return match std::fs::remove_file(&path) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error.to_string()),
            _ => Ok(()),
        };
    }
    marks.held()?;
    owner::replace(&path, marks.text().as_bytes(), owner::Flush::Synced)
}

#[cfg(test)]
pub mod tests {
    use super::*;

    thread_local! {
        /// Where a test keeps marks, on its own thread.
        pub static FOLDER: std::cell::RefCell<Option<PathBuf>> = const {
            std::cell::RefCell::new(None)
        };
    }

    fn known_of(path: &Path) -> Known {
        Known::of(path, &|| true).unwrap().unwrap()
    }

    fn lines(ends: &[f64]) -> Marks {
        let line = |to: &f64| Figure::new(Kind::Length, vec![(0.0, 0.0), (*to, 0.0)]);
        Marks {
            frames: BTreeMap::from([(0, ends.iter().map(line).collect())]),
            scale: None,
        }
    }

    fn ends(marks: &Marks) -> Vec<f64> {
        let list = marks.frames.values().flatten();
        list.map(|figure| figure.points[1].0).collect()
    }

    #[test]
    fn two_windows_keep_the_marks_of_both() {
        let home = crate::files::scratch_folder("marks-two");
        let picture = home.join("a.dcm");
        std::fs::write(&picture, b"a picture").unwrap();
        assert_eq!(Known::of(&picture, &|| false), Ok(None), "left off");
        let known = known_of(&picture);
        let kept = home.join("marks");
        let write = |now: &[f64], before: &[f64]| {
            keep_in(&kept, &known, &lines(now), &lines(before)).unwrap();
            ends(&load_from(&kept, &known).unwrap())
        };
        assert_eq!(write(&[1.0, 2.0], &[]), [1.0, 2.0]);
        // One adds 50 to what it read and the other, which never saw that, 70.
        assert_eq!(write(&[1.0, 2.0, 50.0], &[1.0, 2.0]), [1.0, 2.0, 50.0]);
        assert_eq!(
            write(&[1.0, 2.0, 70.0], &[1.0, 2.0]),
            [1.0, 2.0, 70.0, 50.0]
        );
        // One takes 2 away, and the other's next mark does not bring it back.
        assert_eq!(write(&[1.0, 50.0], &[1.0, 2.0, 50.0]), [1.0, 50.0, 70.0]);
        assert_eq!(
            write(&[1.0, 2.0, 70.0, 80.0], &[1.0, 2.0, 70.0]),
            [1.0, 70.0, 80.0, 50.0]
        );
        // Two runs of Medley write in turn, and none loses what the other wrote.
        std::thread::scope(|scope| {
            for run in 0..4 {
                let (kept, known) = (&kept, &known);
                scope.spawn(move || {
                    let mut before = Marks::default();
                    for n in 0..10 {
                        let mut now = before.clone();
                        let line = lines(&[f64::from(1000 + run * 100 + n)]);
                        now.frames
                            .entry(0)
                            .or_default()
                            .extend(line.frames[&0].clone());
                        keep_in(kept, known, &now, &before).unwrap();
                        before = now;
                    }
                });
            }
        });
        assert_eq!(ends(&load_from(&kept, &known).unwrap()).len(), 4 + 40);
        // What cannot be read is not written over.
        let file = known.file(&kept);
        std::fs::write(&file, "Medley marks 2\nstar 1 1").unwrap();
        assert!(load_from(&kept, &known).is_err());
        assert!(keep_in(&kept, &known, &lines(&[1.0]), &Marks::default()).is_err());
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            "Medley marks 2\nstar 1 1"
        );
        std::fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn marks_no_person_drew_do_not_hold_up_the_reading() {
        // A corner so far off that the outline's rows are no numbers any more.
        let far = "Medley marks 1\nframe 0\noutline 0 0 9 1e305 9 0\n\
                   outline 0 1e17 9 100000000000000016 9 1e17";
        assert_eq!(Marks::parse(far), Ok(Marks::default()));
        let mut many = String::from("Medley marks 1\nframe 0\n");
        for _ in 0..30 {
            many.push_str("outline");
            for n in 0..MOST_POINTS {
                let _ = write!(many, " {} {}", n * 7 % 1000, n * 13 % 1000);
            }
            many.push('\n');
        }
        assert!(Marks::parse(&many).is_err());
        assert!(lines(&[1.0; MOST_ALTOGETHER + 1]).held().is_err());
        // More than are drawn on one frame come back whole, as two windows may have made them.
        let many: Vec<f64> = (1..=260).map(f64::from).collect();
        assert_eq!(ends(&Marks::parse(&lines(&many).text()).unwrap()), many);
    }

    #[test]
    fn marks_come_back_for_the_same_content_under_another_name() {
        let home = crate::files::scratch_folder("marks-kept");
        let kept = home.join("marks");
        let (one, other) = (home.join("a.dcm"), home.join("b.dcm"));
        std::fs::write(&one, vec![7; 3_000_000]).unwrap();
        std::fs::copy(&one, &other).unwrap();
        let known = known_of(&one);
        assert_eq!(known, known_of(&other));
        assert!(load_from(&kept, &known).unwrap().is_empty());

        let mut arrow = Figure::new(Kind::Arrow, vec![(1.0, 2.0), (30.5, 40.25)]);
        arrow.words = "here | there\nand on".into();
        let marks = Marks {
            frames: BTreeMap::from([
                (
                    0,
                    vec![Figure::new(Kind::Length, vec![(0.0, 0.0), (5.0, 5.0)])],
                ),
                (12, vec![arrow]),
            ]),
            scale: Scale::whole((0.25, 0.5), Source::Person),
        };
        keep_in(&kept, &known, &marks, &Marks::default()).unwrap();
        let back = load_from(&kept, &known).unwrap();
        assert_eq!(back.scale, marks.scale);
        assert_eq!(back.frames[&0], marks.frames[&0]);
        assert_eq!(back.frames[&12][0].points, marks.frames[&12][0].points);
        assert_eq!(back.frames[&12][0].words, "here | there and on");

        // Another content, by one byte anywhere, has none of them.
        let mut bytes = std::fs::read(&one).unwrap();
        bytes[1_234_567] = 8;
        std::fs::write(&one, bytes).unwrap();
        assert_ne!(known, known_of(&one));

        keep_in(&kept, &known, &Marks::default(), &back).unwrap();
        assert!(load_from(&kept, &known).unwrap().is_empty());
        assert!(!known_of(&other).file(&kept).exists());
        std::fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn lines_that_do_not_read_are_left_out() {
        let marks = Marks::parse(
            "Medley marks 1\nscale nan 1\nlength 1 1 9 9\nframe 3\nlength 1 1 9\nlength 1 1 9 9\n\
             angle 1 inf 2 2 3 3\nsquare 1 1 2 2\nnote 4 4 | a\nnote 4 4\nframe x\nnote 5 5 | b",
        )
        .unwrap();
        assert_eq!(marks.scale, None);
        assert_eq!(marks.frames.len(), 1);
        assert_eq!(marks.frames[&3].len(), 2);
        assert!(Marks::parse("something else").is_err());
    }
}
