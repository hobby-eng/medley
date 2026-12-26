//! Reading and keeping the marks of pictures, on one thread of its own for every window: what a
//! picture is known by takes reading all of it, which nothing else should wait for, and a mark
//! drawn is written before Medley closes whatever else is under way, also one drawn before the
//! picture was read that far. Pictures go by numbers here, not by their files' names, so a mark
//! stays with its picture whatever the file is called by the time it is written.
use super::{Event, send, thumbnails};
use crate::medical::marks::{self, Known, Marks, Opened, Place, Turn, merged};
use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
        mpsc,
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

/// A picture as one window has it, as long as its file holds the same.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(in super::super) struct Picture(u64);

impl Picture {
    pub fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        Self(NEXT.fetch_add(1, Ordering::Relaxed))
    }
}

/// Marks that are kept of a picture, as they were last read or written for its window.
#[derive(Clone, Debug, Default)]
pub(in super::super) struct Taken {
    /// Which reading the window has them by: 0 before the first.
    reading: u64,
    /// The last reading of any picture before they were written for the window.
    wrote: u64,
    pub marks: Arc<Marks>,
    /// The reading the window had them by until this one, and what it knew then to be kept.
    was: Option<(u64, Arc<Marks>)>,
}

impl Taken {
    /// What is kept as the window knows it that has `read` these last, where these are kept for
    /// it: what it had written after that reading, before it heard of it, counts too.
    pub fn known_by(&self, read: &Self) -> Self {
        if self.reading == read.reading {
            return self.clone();
        }
        if self.wrote < read.reading {
            return read.clone();
        }
        let since = read.was.as_ref();
        let marks = match since.filter(|(reading, _)| *reading == self.reading) {
            Some((_, was)) => merged(was, &read.marks, &self.marks),
            None => both(&read.marks, &self.marks),
        };
        Self {
            marks: Arc::new(marks),
            wrote: self.wrote,
            ..read.clone()
        }
    }

    /// These as the window has them that had those `last` read, and knew `before` to be kept.
    pub fn heard_after(self, last: &Self, before: &Self) -> Self {
        Self {
            was: Some((last.reading, before.marks.clone())),
            ..self
        }
    }
}

fn both(some: &Marks, others: &Marks) -> Marks {
    merged(&Marks::default(), some, others)
}

/// How many times marks were read.
static READINGS: AtomicU64 = AtomicU64::new(0);

/// The marks of a picture as they were read, and those that were kept for the window until then.
#[derive(Clone, Debug)]
pub(in super::super) struct Reading {
    pub there: Taken,
    pub before: Taken,
}

/// What came of reading the marks of a picture; `Err` says why they cannot be kept. `None` where
/// another picture was chosen before they were read.
pub(in super::super) type Read = Option<Result<Reading, String>>;

/// How long the marks of a picture are wanted: while it is still chosen, as the first number and
/// as the second says, or to the end once something else has to know what is kept.
pub(in super::super) struct Wanted {
    pub chosen: (u64, Arc<AtomicU64>),
    pub needed: Arc<AtomicBool>,
}

impl Wanted {
    fn still(&self) -> bool {
        let (number, chosen) = &self.chosen;
        self.needed.load(Ordering::Relaxed)
            || !CLOSING.load(Ordering::Relaxed) && chosen.load(Ordering::Relaxed) == *number
    }
}

pub(in super::super) enum Task {
    /// Read the marks of the picture in these files, while it is wanted.
    Read(Picture, Opened, Wanted),
    /// Keep these marks of the picture for the window, which has those last read so; its files,
    /// where what it is known by may not have been read yet.
    Keep(Picture, Option<Opened>, Marks, Taken),
    /// The first file was written over with other metadata, and is the second since: what is
    /// kept of it goes along.
    Rewrote(Source, Source),
}

impl Task {
    pub fn writes(&self) -> bool {
        !matches!(self, Self::Read(..))
    }
}

/// What a file was known by when it was opened there.
#[derive(Clone)]
pub(in super::super) struct Source {
    known: Known,
    place: Place,
}

impl Source {
    /// The file at `path`, `known` by what it holds; `None` where it cannot be told.
    pub fn of(path: &std::path::Path, known: Known) -> Option<Self> {
        let place = Place::of(&std::fs::metadata(path).ok()?, Turn::next());
        Some(Self { known, place })
    }

    /// Whether both are the same file, holding the same.
    fn is(&self, other: &Self) -> bool {
        self.known == other.known && self.place.is(&other.place)
    }
}

/// What is known of a picture: its file, and the marks kept for its window, as they were last
/// read or written.
#[derive(Default)]
struct Held {
    source: Option<Source>,
    kept: Taken,
}

/// A file that was written with other metadata, and is known by something else since.
struct Rewritten {
    from: Source,
    to: Source,
    /// What was kept of it until then; `None` while that is still to go along.
    marks: Option<Marks>,
}

/// The pictures of every window.
#[derive(Default)]
pub(in super::super) struct Pictures {
    held: HashMap<Picture, Held>,
    rewritten: Vec<Rewritten>,
}

/// What the thread is given.
enum Given {
    Task(mpsc::Sender<Event>, Box<Task>),
    /// No window has the picture any more.
    Forget(Picture),
}

struct Keeper {
    tasks: mpsc::Sender<Given>,
    thread: JoinHandle<()>,
}

static KEEPER: Mutex<Option<Keeper>> = Mutex::new(None);
/// Medley closes: what is still to be read is not any more.
static CLOSING: AtomicBool = AtomicBool::new(false);
/// How many marks are still to be written.
static WRITING: AtomicUsize = AtomicUsize::new(0);
/// Counts on while a picture is read to write its marks.
static PROGRESS: AtomicU64 = AtomicU64::new(0);
/// How long a disk that gives nothing is waited for as Medley closes.
const PATIENCE: Duration = Duration::from_secs(10);

/// Has the task done after those given before it; what comes of it is said in `events`.
pub(in super::super) fn give(events: &mpsc::Sender<Event>, task: Task) -> Result<(), String> {
    let writes = task.writes();
    if writes {
        WRITING.fetch_add(1, Ordering::SeqCst);
    }
    let given = send_on(Given::Task(events.clone(), Box::new(task)));
    if given.is_err() && writes {
        WRITING.fetch_sub(1, Ordering::SeqCst);
    }
    given
}

/// Lets go of what is known of the picture, once the tasks given before are done.
pub(in super::super) fn forget(picture: Picture) {
    let keeper = KEEPER.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(keeper) = keeper.as_ref() {
        let _ = keeper.tasks.send(Given::Forget(picture));
    }
}

fn send_on(task: Given) -> Result<(), String> {
    let mut keeper = KEEPER.lock().unwrap_or_else(PoisonError::into_inner);
    let running = match keeper.take().filter(|k| !k.thread.is_finished()) {
        Some(running) => running,
        None => {
            let (tasks, given) = mpsc::channel::<Given>();
            let thread = std::thread::Builder::new()
                .name("viewer-marks".into())
                .spawn(move || {
                    let mut pictures = Pictures::default();
                    for given in given {
                        let (events, task) = match given {
                            Given::Task(events, task) => (events, *task),
                            Given::Forget(picture) => {
                                pictures.held.remove(&picture);
                                continue;
                            }
                        };
                        let writes = task.writes();
                        thumbnails::wait_while_held();
                        run(&events, task, &mut pictures);
                        if writes {
                            WRITING.fetch_sub(1, Ordering::SeqCst);
                        }
                    }
                })
                .map_err(|e| format!("Medley could not start the work: {e}"))?;
            Keeper { tasks, thread }
        }
    };
    let given = running.tasks.send(task).map_err(|e| e.to_string());
    *keeper = Some(running);
    given
}

pub(in super::super) fn run(events: &mpsc::Sender<Event>, task: Task, pictures: &mut Pictures) {
    match task {
        Task::Read(picture, files, wanted) => {
            let read = source_of(files, &|| wanted.still())
                .and_then(|source| source.map(|it| pictures.read(picture, it)).transpose());
            let _ = send(
                events,
                match read {
                    Ok(Some(None)) => Event::MarksElsewhere(picture),
                    Ok(Some(Some(reading))) => Event::Marks(picture, Some(Ok(reading))),
                    Ok(None) => Event::Marks(picture, None),
                    Err(error) => Event::Marks(picture, Some(Err(error))),
                },
            );
        }
        Task::Keep(picture, files, marks, taken) => {
            if let Err(error) = pictures.keep(picture, files, marks, &taken) {
                let held = pictures.held.get(&picture);
                let known = held.is_some_and(|held| held.source.is_some());
                let _ = send(events, Event::MarksNotKept(picture, known));
                let _ = send(events, Event::Message(error));
            }
        }
        Task::Rewrote(from, to) => {
            if let Err(error) = pictures.rewrote(from, to) {
                let _ = send(events, Event::Message(error));
            }
        }
    }
}

impl Pictures {
    /// The file as it is now that other metadata may have been written to it since it was
    /// opened.
    fn now<'a>(&'a self, source: &'a Source) -> &'a Source {
        let mut now = source;
        for one in &self.rewritten {
            if source.place.before(&one.to.place) && one.from.is(now) {
                now = &one.to;
            }
        }
        now
    }

    /// What the file is known by now, with the marks gone along that were kept of it before
    /// other metadata was written.
    fn known(&mut self, source: &Source) -> Result<Known, String> {
        let known = self.now(source).known.clone();
        for n in 0..self.rewritten.len() {
            let one = &self.rewritten[n];
            if one.marks.is_none() && self.now(&one.to).known == known {
                self.carry(n)?;
            }
        }
        Ok(known)
    }

    /// Has the marks go along that were kept of a file until it was written over.
    fn carry(&mut self, n: usize) -> Result<(), String> {
        let one = &self.rewritten[n];
        let to = &self.now(&one.to).known;
        let marks = marks::load(&one.from.known)?;
        if *to != one.from.known {
            marks::keep(to, &marks, &self.had(n, to))?;
        }
        self.rewritten[n].marks = Some(marks);
        Ok(())
    }

    /// What was kept of the file as it last was known so before, which it is again: marks taken
    /// away since are not to come back.
    fn had(&self, n: usize, known: &Known) -> Marks {
        let mut now = &self.rewritten[n].from;
        for one in self.rewritten[..n].iter().rev() {
            if one.to.is(now) {
                if one.from.known == *known {
                    return one.marks.clone().unwrap_or_default();
                }
                now = &one.from;
            }
        }
        Marks::default()
    }

    fn rewrote(&mut self, from: Source, to: Source) -> Result<(), String> {
        self.rewritten.push(Rewritten {
            from,
            to,
            marks: None,
        });
        self.carry(self.rewritten.len() - 1)
    }

    /// `None` where the file holds another picture than the window had there.
    fn read(&mut self, picture: Picture, source: Source) -> Result<Option<Reading>, String> {
        let known = self.known(&source)?;
        let held = self.held.get(&picture);
        let before = held.and_then(|held| held.source.as_ref());
        if before.is_some_and(|before| self.now(before).known != known) {
            return Ok(None);
        }
        let marks = Arc::new(marks::load(&known)?);
        let held = self.held.entry(picture).or_default();
        held.source = Some(source);
        Ok(Some(Reading {
            there: Taken {
                reading: READINGS.fetch_add(1, Ordering::Relaxed) + 1,
                marks,
                ..Taken::default()
            },
            before: held.kept.clone(),
        }))
    }

    fn keep(
        &mut self,
        picture: Picture,
        files: Option<Opened>,
        marks: Marks,
        taken: &Taken,
    ) -> Result<(), String> {
        let held = self.held.entry(picture).or_default();
        held.kept = held.kept.known_by(taken);
        let source = match (&held.source, files) {
            (Some(source), _) => source.clone(),
            (None, files) => {
                let read = files.map(|files| source_of(files, &|| true)).transpose();
                let read = read.map_err(|error| format!("The marks were not kept: {error}"))?;
                let source = read.flatten().ok_or("The marks were not kept yet.")?;
                held.source.insert(source).clone()
            }
        };
        let known = self.known(&source)?;
        let held = self.held.entry(picture).or_default();
        marks::keep(&known, &marks, &held.kept.marks)?;
        held.kept.marks = Arc::new(marks);
        held.kept.wrote = READINGS.load(Ordering::Relaxed);
        Ok(())
    }
}

/// Reads what the picture in these files is known by, while it is `wanted`, but not while
/// StegoCode is open.
fn source_of(mut files: Opened, wanted: &dyn Fn() -> bool) -> Result<Option<Source>, String> {
    loop {
        thumbnails::wait_while_held();
        let still = || {
            PROGRESS.fetch_add(1, Ordering::Relaxed);
            !thumbnails::held() && wanted()
        };
        if let Some(known) = Known::read(&mut files, &still)? {
            let place = files.place;
            return Ok(Some(Source { known, place }));
        }
        if !wanted() {
            return Ok(None);
        }
    }
}

/// Waits until every mark drawn is written, but not for a disk that gives nothing any more; and
/// not while StegoCode is open, which nothing would close.
pub(in super::super) fn finish() {
    CLOSING.store(true, Ordering::Relaxed);
    let keeper = KEEPER.lock().unwrap_or_else(PoisonError::into_inner).take();
    let Some(Keeper { tasks, thread }) = keeper else {
        return;
    };
    drop(tasks);
    let far = || {
        (
            WRITING.load(Ordering::SeqCst),
            PROGRESS.load(Ordering::Relaxed),
        )
    };
    let (mut before, mut since) = (far(), Instant::now());
    while before.0 > 0 && !thread.is_finished() && !thumbnails::held() {
        std::thread::sleep(Duration::from_millis(10));
        let now = far();
        if now != before {
            (before, since) = (now, Instant::now());
        } else if since.elapsed() > PATIENCE {
            return;
        }
    }
}
