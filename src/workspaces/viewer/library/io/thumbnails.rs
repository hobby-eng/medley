//! Thumbnails and listing facts, made on a few threads beside the image worker. The window
//! says which thumbnails it wants, most urgent first, and each wish replaces the queue, so a
//! photo scrolled past is never decoded. The facts of every listed photo (file size, date and
//! pixel size) are read whenever no thumbnail waits.
//!
//! JPEG photos are decoded at full size and then reduced: zune-jpeg 0.5.15 offers no
//! reduced-resolution decoding. The shared cache makes that cost a one-time one per photo.
use super::{Event, Facts, decode_bytes, send};
use crate::files::{
    self,
    thumbnails::{self as cache, Cache, Original, Size},
};
use image::RgbaImage;
use slint::{Rgba8Pixel, SharedPixelBuffer};
use std::{
    collections::{HashSet, VecDeque},
    panic::{AssertUnwindSafe, catch_unwind},
    path::{Path, PathBuf},
    sync::{
        Arc, Condvar, Mutex, MutexGuard,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc,
    },
};

/// The most decoding threads; each may hold a large photo while it decodes.
const MAX_THREADS: usize = 4;
/// Photos whose facts one step reads before it looks for wanted thumbnails again.
const FACTS_BATCH: usize = 64;
/// While both wait, one step in this many reads facts, so dates arrive while thumbnails load.
const FACTS_EVERY: u64 = 4;

/// Set while StegoCode is open: no thumbnail work starts in any window, and nothing is read from
/// or written to the cache. The host sets it before it hides the windows.
static HELD: AtomicBool = AtomicBool::new(false);

/// Holds or releases the thumbnail work of every window. Each window resumes its own work when
/// it shows again.
#[cfg(feature = "stegocode")]
pub(in super::super) fn hold_all(held: bool) {
    HELD.store(held, Ordering::Relaxed);
}

/// Whether StegoCode is open, so that no viewer work reads or writes photos.
pub(in super::super) fn held() -> bool {
    HELD.load(Ordering::Relaxed)
}

/// Waits on a worker's thread while StegoCode is open, so it reads nothing meanwhile.
pub(in super::super) fn wait_while_held() {
    while held() {
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
}

/// A photo's bytes for work that goes through many files, as Medley decodes them (a camera raw
/// file's preview), read once StegoCode is closed.
pub(in super::super) fn read_when_free(path: &std::path::Path) -> Result<Vec<u8>, String> {
    wait_while_held();
    crate::media::picture::read(path)
}

/// A file's own bytes, as they are on disk, read once StegoCode is closed.
pub(in super::super) fn read_file_when_free(path: &std::path::Path) -> Result<Vec<u8>, String> {
    wait_while_held();
    crate::files::read_preview(path)
}

/// A thumbnail the window wants.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(in super::super) struct Job {
    pub path: PathBuf,
    pub size: Size,
}

/// A finished thumbnail, numbered so that the window can say which results it has taken.
pub(in super::super) struct Thumb {
    pub number: u64,
    pub path: PathBuf,
    pub size: Size,
    pub pixels: SharedPixelBuffer<Rgba8Pixel>,
    /// The photo's upright pixel size when it was decoded; `None` when the cache answered.
    pub dims: Option<(u32, u32)>,
    /// It stays upright however a video is turned: a cover, or a plain picture of its kind.
    pub upright: bool,
}

#[derive(Default)]
struct Queue {
    jobs: VecDeque<Job>,
    running: HashSet<Job>,
    /// Results sent but not yet taken by the window, by number.
    sent: VecDeque<(u64, Job)>,
    next: u64,
    /// Photos waiting for their facts, with the listing they belong to.
    facts: VecDeque<(u64, PathBuf)>,
    /// Steps handed out, which decides when facts take their turn.
    steps: u64,
    closed: bool,
}

struct Shared {
    queue: Mutex<Queue>,
    ready: Condvar,
    scan: Arc<AtomicU64>,
    cache: Option<Cache>,
    /// The tiles of books, music and video drawn last.
    tiles: super::other::Tiles,
    /// The window is hidden: no new work starts and the cache is not used.
    paused: AtomicBool,
    /// Set once a cache write failed, so the status line says it once.
    warned: AtomicBool,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Queue> {
        // A thread that panicked while holding the lock left a queue that is still consistent.
        self.queue
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The window is hidden or StegoCode is open.
    fn paused(&self) -> bool {
        self.paused.load(Ordering::Relaxed) || HELD.load(Ordering::Relaxed)
    }

    /// The cache, while it is switched on and the window shows; asked right before each use.
    fn cache(&self) -> Option<&Cache> {
        let usable = cache::switched_on() && !self.paused();
        self.cache.as_ref().filter(|_| usable)
    }
}

/// Closes the queue when the last window handle goes, so the threads end.
struct Owner(Arc<Shared>);

impl Drop for Owner {
    fn drop(&mut self) {
        self.0.lock().closed = true;
        self.0.ready.notify_all();
    }
}

/// The window's handle on the thumbnail threads; clones share them.
#[derive(Clone)]
pub(in super::super) struct Thumbnails(Arc<Owner>);

enum Work {
    Thumbnail(Job),
    Facts(u64, Vec<PathBuf>),
}

impl Thumbnails {
    /// Starts the threads; they send what they make to `events` and drop the facts of listings
    /// older than `scan`. Threads started before a failed start end with the returned error.
    pub fn start(events: &mpsc::Sender<Event>, scan: Arc<AtomicU64>) -> std::io::Result<Self> {
        let owner = Owner(Arc::new(Shared {
            queue: Mutex::new(Queue::default()),
            ready: Condvar::new(),
            scan,
            cache: Cache::shared(),
            tiles: super::other::Tiles::default(),
            paused: AtomicBool::new(false),
            warned: AtomicBool::new(false),
        }));
        let threads = std::thread::available_parallelism()
            .map_or(2, |n| n.get() / 2)
            .clamp(2, MAX_THREADS);
        for n in 0..threads {
            let (shared, events) = (owner.0.clone(), events.clone());
            std::thread::Builder::new()
                .name(format!("viewer-thumbnails-{n}"))
                .spawn(move || run(&shared, &events))?;
        }
        Ok(Self(Arc::new(owner)))
    }

    /// Replaces the wanted thumbnails. Results up to number `taken` have reached the window;
    /// later ones are on their way and are not asked for again.
    pub fn want(&self, jobs: Vec<Job>, taken: u64) {
        let shared = &self.0.0;
        let mut queue = shared.lock();
        queue.sent.retain(|(number, _)| *number > taken);
        let busy: HashSet<Job> = queue
            .sent
            .iter()
            .map(|(_, job)| job.clone())
            .chain(queue.running.iter().cloned())
            .collect();
        queue.jobs = jobs.into_iter().filter(|job| !busy.contains(job)).collect();
        drop(queue);
        shared.ready.notify_all();
    }

    /// Stops or resumes the work. While paused, the wanted thumbnails are dropped, waiting facts
    /// stay for later, and work already running finishes without touching the cache.
    pub fn pause(&self, paused: bool) {
        let shared = &self.0.0;
        // Under the lock, so a thread about to wait cannot miss the wake-up of a resume.
        let mut queue = shared.lock();
        shared.paused.store(paused, Ordering::Relaxed);
        if paused {
            queue.jobs.clear();
        }
        drop(queue);
        shared.ready.notify_all();
    }

    /// Adds photos of listing `g` whose facts are needed. Waiting photos of an older listing are
    /// dropped.
    pub fn list(&self, g: u64, paths: Vec<PathBuf>) {
        let mut queue = self.0.0.lock();
        queue.facts.retain(|(listing, _)| *listing >= g);
        queue.facts.extend(paths.into_iter().map(|path| (g, path)));
        drop(queue);
        self.0.0.ready.notify_all();
    }
}

fn run(shared: &Shared, events: &mpsc::Sender<Event>) {
    while let Some(work) = next(shared) {
        let sent = match work {
            Work::Thumbnail(job) => {
                // A decoder that panics on a hostile file fails that photo, not the thread.
                let attempt = || {
                    catch_unwind(AssertUnwindSafe(|| make(&job.path, job.size, shared)))
                        .unwrap_or_else(|_| Err("The decoder stopped on this file.".into()))
                };
                let mut made = attempt();
                // A program stopped as StegoCode opened tries again once it closes.
                while made.is_err() && held() {
                    wait_while_held();
                    made = attempt();
                }
                finish(shared, events, job, made)
            }
            Work::Facts(g, paths) => read_facts(shared, events, g, paths),
        };
        if sent.is_err() {
            return;
        }
    }
}

/// Reads the facts of `paths` and sends them. A newer listing drops the rest; a pause puts the
/// rest back for later.
fn read_facts(
    shared: &Shared,
    events: &mpsc::Sender<Event>,
    g: u64,
    paths: Vec<PathBuf>,
) -> Result<(), String> {
    let mut facts = Vec::with_capacity(paths.len());
    let mut paths = paths.into_iter();
    for path in paths.by_ref() {
        if shared.scan.load(Ordering::Relaxed) != g {
            break;
        }
        if shared.paused() {
            let mut queue = shared.lock();
            for rest in std::iter::once(path).chain(paths.by_ref()).rev() {
                queue.facts.push_front((g, rest));
            }
            break;
        }
        match catch_unwind(AssertUnwindSafe(|| {
            crate::media::listing::read(path.clone())
        })) {
            Ok(fact) => facts.push(fact),
            Err(_) => facts.push(Facts::unknown(path, String::new())),
        }
    }
    send(events, Event::Facts(g, facts))
}

/// The next work, waiting while there is none or the window is hidden; `None` once the window
/// has gone.
fn next(shared: &Shared) -> Option<Work> {
    let mut queue = shared.lock();
    loop {
        if queue.closed {
            return None;
        }
        if !shared.paused() {
            let current = shared.scan.load(Ordering::Relaxed);
            queue.facts.retain(|(g, _)| *g == current);
            queue.steps += 1;
            let facts_turn = !queue.facts.is_empty() && queue.steps.is_multiple_of(FACTS_EVERY);
            if !facts_turn {
                while let Some(job) = queue.jobs.pop_front() {
                    if queue.running.insert(job.clone()) {
                        return Some(Work::Thumbnail(job));
                    }
                }
            }
            if !queue.facts.is_empty() {
                let take = queue.facts.len().min(FACTS_BATCH);
                let paths = queue.facts.drain(..take).map(|(_, path)| path).collect();
                return Some(Work::Facts(current, paths));
            }
        }
        queue = shared
            .ready
            .wait(queue)
            .unwrap_or_else(std::sync::PoisonError::into_inner);
    }
}

struct Made {
    image: RgbaImage,
    dims: Option<(u32, u32)>,
    /// What went wrong when the cache would not keep the thumbnail.
    unkept: Option<String>,
    upright: bool,
}

/// Sends a finished thumbnail or its failure with the next result number. Numbering and
/// sending happen under one lock, so results reach the window in the order of their numbers.
fn finish(
    shared: &Shared,
    events: &mpsc::Sender<Event>,
    job: Job,
    made: Result<Made, String>,
) -> Result<(), String> {
    let made = made.map(|made| {
        let pixels = SharedPixelBuffer::clone_from_slice(
            made.image.as_raw(),
            made.image.width(),
            made.image.height(),
        );
        (pixels, made.dims, made.unkept, made.upright)
    });
    if let Ok((_, _, Some(error), _)) = &made
        && !shared.warned.swap(true, Ordering::Relaxed)
    {
        send(
            events,
            Event::Message(format!(
                "Thumbnails are not kept in the shared cache: {error}"
            )),
        )?;
    }
    let mut queue = shared.lock();
    queue.running.remove(&job);
    queue.next += 1;
    let number = queue.next;
    queue.sent.push_back((number, job.clone()));
    match made {
        Ok((pixels, dims, _, upright)) => send(
            events,
            Event::Thumbnail(Box::new(Thumb {
                number,
                path: job.path,
                size: job.size,
                pixels,
                dims,
                upright,
            })),
        ),
        Err(error) => send(events, Event::Unreadable(number, job.path, error)),
    }
}

/// The thumbnail of `path` at most `size` on its longer side: from the cache when it holds a
/// matching one, else decoded, made upright and kept in the cache. Whether the cache may be
/// used is asked again right before each use.
fn make(path: &Path, size: Size, shared: &Shared) -> Result<Made, String> {
    // A book, a track or a video shows its cover, or a plain picture of its kind, kept in memory
    // and never in the shared cache, which other programs read.
    if let Some(kind) = files::kind_of(path).filter(|k| *k != files::FileKind::Photo) {
        let (image, upright) = shared.tiles.tile(path, kind, size.pixels());
        return Ok(Made {
            image,
            dims: None,
            unkept: None,
            upright,
        });
    }
    // The photo is identified before it is read, so a change meanwhile makes the entry stale.
    let original = shared.cache().and_then(|_| Original::of(path).ok());
    if let (Some(cache), Some(original)) = (shared.cache(), original.as_ref())
        && let Some(image) = cache.find(original, size)
    {
        return Ok(Made {
            image,
            dims: None,
            unkept: None,
            upright: false,
        });
    }
    let image = decode_bytes(&crate::media::picture::read(path)?)?;
    let dims = (image.width(), image.height());
    let side = size.pixels();
    let reduced = dims.0 > side || dims.1 > side;
    let image = if reduced {
        image.thumbnail(side, side).to_rgba8()
    } else {
        image.to_rgba8()
    };
    // A photo no larger than the thumbnail decodes as fast as its thumbnail would.
    let unkept = match (shared.cache(), original) {
        (Some(cache), Some(original)) if reduced => {
            cache.store(&original, size, &image, dims).err()
        }
        _ => None,
    };
    Ok(Made {
        image,
        dims: Some(dims),
        unkept,
        upright: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pool() -> (Thumbnails, mpsc::Receiver<Event>, Arc<AtomicU64>) {
        let (events, receive) = mpsc::channel();
        let scan = Arc::new(AtomicU64::new(1));
        let pool = Thumbnails::start(&events, scan.clone()).unwrap();
        (pool, receive, scan)
    }

    fn photo(directory: &Path, name: &str, width: u32) -> PathBuf {
        let path = directory.join(name);
        image::DynamicImage::new_rgb8(width, width / 2)
            .save_with_format(&path, image::ImageFormat::Png)
            .unwrap();
        path
    }

    #[test]
    fn wanted_thumbnails_arrive_reduced_and_numbered() {
        let directory = crate::files::scratch_folder("pool");
        let big = photo(&directory, "big.png", 600);
        let small = photo(&directory, "small.png", 40);
        let (pool, receive, _) = pool();
        let jobs = vec![
            Job {
                path: big.clone(),
                size: Size::Large,
            },
            Job {
                path: small.clone(),
                size: Size::Large,
            },
            Job {
                path: directory.join("missing.png"),
                size: Size::Large,
            },
        ];
        pool.want(jobs, 0);
        let mut got = Vec::new();
        for _ in 0..3 {
            match receive
                .recv_timeout(std::time::Duration::from_secs(20))
                .unwrap()
            {
                Event::Thumbnail(thumb) => {
                    got.push((thumb.number, thumb.pixels.width(), thumb.dims));
                }
                Event::Unreadable(number, path, _) => {
                    assert!(path.ends_with("missing.png"));
                    got.push((number, 0, None));
                }
                _ => panic!("unexpected event"),
            }
        }
        got.sort_unstable();
        assert_eq!(got.iter().map(|g| g.0).collect::<Vec<_>>(), [1, 2, 3]);
        assert!(got.iter().any(|g| g.1 == 256 && g.2 == Some((600, 300))));
        assert!(got.iter().any(|g| g.1 == 40 && g.2 == Some((40, 20))));
        // Results not yet taken are not made again; taken ones may be.
        pool.want(
            vec![Job {
                path: big.clone(),
                size: Size::Large,
            }],
            0,
        );
        assert!(
            receive
                .recv_timeout(std::time::Duration::from_millis(300))
                .is_err()
        );
        pool.want(
            vec![Job {
                path: big,
                size: Size::Large,
            }],
            3,
        );
        assert!(matches!(
            receive.recv_timeout(std::time::Duration::from_secs(20)),
            Ok(Event::Thumbnail(thumb)) if thumb.number == 4
        ));
        drop(pool);
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn a_paused_pool_starts_nothing_until_it_resumes() {
        let directory = crate::files::scratch_folder("pause");
        let path = photo(&directory, "paused.png", 300);
        let (pool, receive, _) = pool();
        pool.pause(true);
        let job = Job {
            path,
            size: Size::Large,
        };
        pool.want(vec![job.clone()], 0);
        pool.list(1, vec!["later.jpg".into()]);
        assert!(
            receive
                .recv_timeout(std::time::Duration::from_millis(300))
                .is_err()
        );
        pool.pause(false);
        pool.want(vec![job], 0);
        let mut kinds = Vec::new();
        for _ in 0..2 {
            match receive.recv_timeout(std::time::Duration::from_secs(20)) {
                Ok(Event::Thumbnail(_)) => kinds.push("thumbnail"),
                Ok(Event::Facts(1, facts)) if facts.len() == 1 => kinds.push("facts"),
                _ => panic!("the thumbnail and the facts after resuming"),
            }
        }
        kinds.sort_unstable();
        assert_eq!(kinds, ["facts", "thumbnail"], "the waiting facts were kept");
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn facts_of_an_older_listing_are_dropped() {
        let (pool, receive, scan) = pool();
        scan.store(2, Ordering::Relaxed);
        pool.list(1, vec!["old.jpg".into()]);
        pool.list(2, vec!["new-a.jpg".into(), "new-b.jpg".into()]);
        let Ok(Event::Facts(2, facts)) = receive.recv_timeout(std::time::Duration::from_secs(20))
        else {
            panic!("the facts of listing 2");
        };
        assert_eq!(facts.len(), 2);
        assert!(
            receive
                .recv_timeout(std::time::Duration::from_millis(200))
                .is_err()
        );
    }
}
