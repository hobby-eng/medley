//! Bounded public-image work, serialized off the UI thread.
mod convert;
mod details;
mod duplicates;
mod inspect;
use super::session::{Change, SaveRequest, Session, Status};
use crate::files;
use crate::media::clean::{Keep, Survey};
use image::{DynamicImage, ImageReader, Limits, metadata::Orientation};
use slint::{Rgba8Pixel, SharedPixelBuffer};
use std::{
    collections::VecDeque,
    io::Cursor,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
};

pub(super) const MAX_IMAGES: usize = 256;
/// What a file chooser opens: a folder, photos in place of the list, or photos added to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Pick {
    Folder,
    Open,
    Add,
}
pub(super) enum Request {
    Files(u64, Vec<PathBuf>),
    Folder(u64, PathBuf),
    Pick(u64, Pick),
    /// Find files with the same content among these listed photos.
    Duplicates(u64, Vec<PathBuf>),
    /// Move these files to the desktop trash.
    Trash(u64, Vec<PathBuf>),
    /// Convert these photos into new files in a folder the user chooses.
    Convert(u64, Vec<PathBuf>, SaveRequest),
    Select(u64, PathBuf),
    BackgroundSelect(u64, PathBuf),
    Edit(u64, Change),
    Save(u64, SaveRequest),
    Clean(u64, Keep),
}
/// A listed photo's thumbnail and facts.
pub(super) struct Thumb {
    pub path: PathBuf,
    pub dims: String,
    pub size: String,
    pub format: String,
    pub pixels: SharedPixelBuffer<Rgba8Pixel>,
    pub size_bytes: u64,
    /// When the photo was taken, else when the file changed: `YYYY-MM-DD HH:MM`.
    pub date: String,
}
/// What the details panel and the clean dialog show about the selected photo.
pub(super) struct Inspection {
    pub facts: Vec<(String, String)>,
    pub survey: Survey,
    /// Metadata can be removed byte for byte: JPEG and PNG.
    pub cleanable: bool,
}
pub(super) enum Event {
    /// A photo to show in a window of its own.
    Open(PathBuf),
    /// Files moved to the trash, and why the rest stayed when one could not be moved.
    Trashed(u64, Vec<PathBuf>, Option<String>),
    Listed(u64, Vec<PathBuf>),
    /// Sets of listed photos with identical bytes, two or more in each.
    Duplicates(u64, Vec<Vec<PathBuf>>),
    ScanAborted(u64, String),
    Failed(u64, PathBuf, String),
    Native(u64, bool),
    Folder(u64, PathBuf, Vec<PathBuf>),
    Photo(u64, Box<Thumb>),
    Preview(u64, SharedPixelBuffer<Rgba8Pixel>, bool),
    Details(u64, String),
    Inspected(u64, Box<Inspection>),
    Edited(u64, Status),
    Message(String),
}
/// The counters the window and the worker share.
pub(super) struct Counters {
    /// The folder scan in force; older listings are dropped.
    pub scan: Arc<AtomicU64>,
    /// The selection in force; older previews and edits are dropped.
    pub selection: Arc<AtomicU64>,
    /// The newest live colour setting; older ones are skipped.
    pub tone: Arc<AtomicU64>,
}
pub(super) fn start(
    events: mpsc::Sender<Event>,
    counters: &Counters,
) -> std::io::Result<mpsc::Sender<Request>> {
    let (send, receive) = mpsc::channel();
    let details = details::Worker::start(events.clone(), counters.selection.clone())?;
    let mut worker = Worker::new(events, counters);
    std::thread::Builder::new()
        .name("viewer-images".into())
        .spawn(move || {
            while let Some(work) = next_work(&receive, &mut worker.pending, &mut worker.deferred) {
                let result = match work {
                    Work::Request(request) => worker.handle(request),
                    Work::Thumbnail(g, path) => {
                        inspect::load_files(g, vec![path], &worker.events, &worker.scan)
                    }
                };
                if worker.pending.is_empty()
                    && worker.deferred.preview.is_none()
                    && let Some(job) = worker.deferred.details.take()
                {
                    details.submit(job);
                }
                if let Err(error) = result
                    && worker.events.send(Event::Message(error)).is_err()
                {
                    break;
                }
            }
        })?;
    Ok(send)
}
#[derive(Default)]
struct Deferred {
    preview: Option<(u64, PathBuf)>,
    details: Option<details::Job>,
}
enum Work {
    Request(Request),
    Thumbnail(u64, PathBuf),
}
fn next_work(
    receive: &mpsc::Receiver<Request>,
    pending: &mut VecDeque<(u64, PathBuf)>,
    deferred: &mut Deferred,
) -> Option<Work> {
    match receive.try_recv() {
        Ok(request) => return Some(Work::Request(request)),
        Err(mpsc::TryRecvError::Disconnected) => return None,
        Err(mpsc::TryRecvError::Empty) => {}
    }
    if let Some((g, path)) = pending.pop_front() {
        return Some(Work::Thumbnail(g, path));
    }
    if let Some((g, path)) = deferred.preview.take() {
        return Some(Work::Request(Request::Select(g, path)));
    }
    receive.recv().ok().map(Work::Request)
}
fn enqueue(pending: &mut VecDeque<(u64, PathBuf)>, g: u64, paths: Vec<PathBuf>, scan: &AtomicU64) {
    let current = scan.load(Ordering::Relaxed);
    pending.retain(|(generation, _)| *generation == current);
    if g == current {
        let remaining = MAX_IMAGES.saturating_sub(pending.len());
        pending.extend(paths.into_iter().take(remaining).map(|path| (g, path)));
    }
}

/// The image worker's state: queues, the selected photo's edit and the shared counters.
struct Worker {
    events: mpsc::Sender<Event>,
    scan: Arc<AtomicU64>,
    selection: Arc<AtomicU64>,
    tone: Arc<AtomicU64>,
    editing: Option<Session>,
    pending: VecDeque<(u64, PathBuf)>,
    deferred: Deferred,
}

impl Worker {
    fn new(events: mpsc::Sender<Event>, counters: &Counters) -> Self {
        Self {
            events,
            scan: counters.scan.clone(),
            selection: counters.selection.clone(),
            tone: counters.tone.clone(),
            editing: None,
            pending: VecDeque::new(),
            deferred: Deferred::default(),
        }
    }

    fn announce(&mut self, g: u64, paths: Vec<PathBuf>) -> Result<(), String> {
        let current = self.scan.load(Ordering::Relaxed);
        self.pending
            .retain(|(generation, _)| *generation == current);
        if g != current {
            return Ok(());
        }
        let paths: Vec<_> = paths
            .into_iter()
            .take(MAX_IMAGES.saturating_sub(self.pending.len()))
            .collect();
        send(&self.events, Event::Listed(g, paths.clone()))?;
        enqueue(&mut self.pending, g, paths, &self.scan);
        Ok(())
    }

    /// Lists chosen or dropped files, leaving out what the viewer cannot show.
    fn add_files(&mut self, g: u64, paths: Vec<PathBuf>) -> Result<(), String> {
        let total = paths.len();
        let photos: Vec<_> = paths.into_iter().filter(|p| files::is_photo(p)).collect();
        if photos.len() < total {
            let skipped = total - photos.len();
            send(
                &self.events,
                Event::Message(format!(
                    "Skipped {skipped} {} that {} not JPEG or PNG.",
                    if skipped == 1 { "file" } else { "files" },
                    if skipped == 1 { "is" } else { "are" }
                )),
            )?;
        }
        self.announce(g, photos)
    }

    fn handle(&mut self, request: Request) -> Result<(), String> {
        match request {
            Request::Pick(g, pick) => self.pick(g, pick)?,
            Request::Duplicates(g, paths) => {
                send(
                    &self.events,
                    Event::Message(format!("Comparing the bytes of {} photos…", paths.len())),
                )?;
                let sets = duplicates::find(g, &paths, &self.scan)?;
                send(&self.events, Event::Duplicates(g, sets))?;
            }
            Request::Trash(g, paths) => {
                let mut moved = Vec::new();
                let mut error = None;
                for path in paths {
                    match files::trash(&path) {
                        Ok(()) => moved.push(path),
                        Err(problem) => {
                            error = Some(problem);
                            break;
                        }
                    }
                }
                send(&self.events, Event::Trashed(g, moved, error))?;
            }
            Request::Convert(g, paths, request) => {
                convert::convert(g, &paths, request, &self.scan, &self.events)?;
            }
            Request::Folder(g, path) => match folder_files(g, path, &self.events, &self.scan) {
                Ok(paths) => self.announce(g, paths)?,
                Err(error) => send(&self.events, Event::ScanAborted(g, error))?,
            },
            Request::Files(g, paths) => self.add_files(g, paths)?,
            Request::BackgroundSelect(g, path) => {
                self.deferred.preview = Some((g, path));
            }
            Request::Select(g, path) => self.select(g, path)?,
            Request::Edit(g, change) => {
                let tone = self.tone.clone();
                let events = self.events.clone();
                self.session(g)?.change(change, &tone, &events)?;
            }
            Request::Save(g, request) => {
                let selection = self.selection.clone();
                let events = self.events.clone();
                self.session(g)?.save(request, &selection, &events)?;
            }
            Request::Clean(g, keep) => {
                let selection = self.selection.clone();
                let events = self.events.clone();
                self.session(g)?.clean(keep, &selection, &events)?;
            }
        }
        Ok(())
    }

    /// Runs a file chooser. A cancelled folder choice resumes the thumbnails still waiting; one
    /// opened photo goes to a window of its own; added photos join the list.
    fn pick(&mut self, g: u64, pick: Pick) -> Result<(), String> {
        if pick == Pick::Folder {
            let result = files::choose(5, 0).and_then(|paths| match paths.first() {
                Some(path) => folder_files(g, PathBuf::from(path), &self.events, &self.scan),
                None => Err("Folder selection cancelled.".into()),
            });
            return match result {
                Ok(paths) => self.announce(g, paths),
                Err(error) => send(&self.events, Event::ScanAborted(g, error)),
            };
        }
        if pick == Pick::Open {
            return match files::choose(6, 0)?.into_iter().next() {
                Some(path) => send(&self.events, Event::Open(PathBuf::from(path))),
                None => Ok(()),
            };
        }
        let paths = files::choose(0, 0)?;
        self.add_files(g, paths.into_iter().map(PathBuf::from).collect())
    }

    /// The edit of selection `g`, loading the photo first when its preview still waits.
    fn session(&mut self, g: u64) -> Result<&mut Session, String> {
        if self.selection.load(Ordering::Relaxed) != g {
            return Err("Another photo was selected meanwhile.".into());
        }
        if self.editing.as_ref().map(|s| s.generation) != Some(g)
            && let Some((waiting, path)) = self.deferred.preview.take()
        {
            if waiting == g {
                self.select(g, path)?;
            } else {
                self.deferred.preview = Some((waiting, path));
            }
        }
        self.editing
            .as_mut()
            .filter(|session| session.generation == g)
            .ok_or_else(|| "Select a photo first.".into())
    }

    fn select(&mut self, g: u64, path: PathBuf) -> Result<(), String> {
        self.deferred.preview = None;
        self.deferred.details = None;
        if self.selection.load(Ordering::Relaxed) != g {
            return Ok(());
        }
        let bytes = Arc::new(files::read_preview(&path)?);
        let image = decode_bytes(&bytes)?;
        // Photos up to 40 megapixels show every pixel; larger ones show at 4K screen size.
        let native = u64::from(image.width()) * u64::from(image.height()) <= 40_000_000;
        let shown = if native {
            pixels(&image, image.width(), image.height())
        } else {
            pixels(&image, 3840, 2160)
        };
        if self.selection.load(Ordering::Relaxed) != g {
            return Ok(());
        }
        // Rendering does not wait for the much more expensive JPEG structure parser.
        send(&self.events, Event::Preview(g, shown, true))?;
        send(&self.events, Event::Native(g, native))?;
        let session = Session::new(g, path.clone(), bytes.clone(), image);
        send(&self.events, Event::Edited(g, session.status()))?;
        send(
            &self.events,
            Event::Inspected(g, Box::new(inspect::inspect(&path, &bytes))),
        )?;
        self.editing = Some(session);
        self.deferred.details = Some(details::Job {
            generation: g,
            bytes,
        });
        Ok(())
    }
}

fn folder_files(
    g: u64,
    path: PathBuf,
    events: &mpsc::Sender<Event>,
    scan: &AtomicU64,
) -> Result<Vec<PathBuf>, String> {
    let mut folders = Vec::new();
    let mut files = Vec::new();
    let mut truncated = false;
    for (n, entry) in std::fs::read_dir(&path)
        .map_err(|e| e.to_string())?
        .enumerate()
    {
        if n >= 4096 {
            truncated = true;
            break;
        }
        if scan.load(Ordering::Relaxed) != g {
            return Ok(Vec::new());
        }
        let entry = entry.map_err(|e| e.to_string())?;
        let kind = entry.file_type().map_err(|e| e.to_string())?;
        // Hidden folders stay hidden; directory symlinks are not followed.
        if kind.is_dir() && !entry.file_name().to_string_lossy().starts_with('.') {
            folders.push(entry.path());
        }
        if kind.is_file() && files::is_photo(&entry.path()) {
            if files.len() < MAX_IMAGES {
                files.push(entry.path());
            } else {
                truncated = true;
            }
        }
    }
    folders.sort_by_key(|p| files::label(p).to_lowercase());
    files.sort();
    send(events, Event::Folder(g, path, folders))?;
    if truncated {
        send(
            events,
            Event::Message("Folder listing limited to 4096 entries and 256 photos.".into()),
        )?;
    }
    Ok(files)
}
/// Decodes within memory limits and turns the photo upright as its EXIF orientation says.
fn decode_bytes(bytes: &[u8]) -> Result<DynamicImage, String> {
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    let mut limits = Limits::default();
    limits.max_alloc = Some(256 * 1024 * 1024);
    limits.max_image_width = Some(32768);
    limits.max_image_height = Some(32768);
    reader.limits(limits);
    let mut image = reader.decode().map_err(|e| e.to_string())?;
    if let Some(orientation) = crate::media::container::exif_block(bytes)
        .and_then(crate::media::exif::parse)
        .and_then(|exif| exif.orientation)
        .and_then(|value| u8::try_from(value).ok())
        .and_then(Orientation::from_exif)
    {
        image.apply_orientation(orientation);
    }
    Ok(image)
}
pub(super) fn pixels(
    image: &DynamicImage,
    width: u32,
    height: u32,
) -> SharedPixelBuffer<Rgba8Pixel> {
    let small = if width >= image.width() && height >= image.height() {
        image.to_rgba8()
    } else {
        image.thumbnail(width, height).to_rgba8()
    };
    SharedPixelBuffer::clone_from_slice(small.as_raw(), small.width(), small.height())
}
pub(super) fn send(events: &mpsc::Sender<Event>, event: Event) -> Result<(), String> {
    events.send(event).map_err(|_| "The viewer closed.".into())
}
#[cfg(test)]
mod tests {
    use super::*;

    fn worker() -> (Worker, mpsc::Receiver<Event>) {
        let (events, receive) = mpsc::channel();
        let counters = Counters {
            scan: Arc::new(AtomicU64::new(1)),
            selection: Arc::new(AtomicU64::new(1)),
            tone: Arc::new(AtomicU64::new(0)),
        };
        (Worker::new(events, &counters), receive)
    }

    fn folder(name: &str) -> Result<PathBuf, String> {
        let mut nonce = [0_u8; 8];
        getrandom::fill(&mut nonce).map_err(|e| e.to_string())?;
        let directory =
            std::env::temp_dir().join(format!("medley-{name}-{:016x}", u64::from_le_bytes(nonce)));
        std::fs::create_dir(&directory).map_err(|e| e.to_string())?;
        Ok(directory)
    }

    #[test]
    fn folder_names_are_visible_before_any_image_is_decoded() -> Result<(), String> {
        let directory = folder("list-first")?;
        let result = (|| {
            // Deliberately invalid image bytes: listing must not depend on successful decoding.
            for name in ["first.jpg", "second.png", "notes.txt"] {
                std::fs::write(directory.join(name), b"public undecoded fixture")
                    .map_err(|e| e.to_string())?;
            }
            std::fs::create_dir(directory.join(".hidden")).map_err(|e| e.to_string())?;
            std::fs::create_dir(directory.join("Album")).map_err(|e| e.to_string())?;
            let (mut worker, receive) = worker();
            worker.handle(Request::Folder(1, directory.clone()))?;
            let mut names = 0;
            let mut folders = Vec::new();
            for event in receive.try_iter() {
                match event {
                    Event::Listed(1, paths) => names += paths.len(),
                    Event::Folder(1, _, children) => folders = children,
                    _ => {}
                }
            }
            if names != 2 {
                return Err(format!("Expected both photos before decode; got {names}."));
            }
            assert_eq!(folders, vec![directory.join("Album")]);
            Ok(())
        })();
        std::fs::remove_dir_all(directory).map_err(|e| e.to_string())?;
        result
    }

    #[test]
    fn dropped_files_that_are_no_photos_are_skipped() -> Result<(), String> {
        let (mut worker, receive) = worker();
        worker.handle(Request::Files(
            1,
            vec!["a.JPG".into(), "b.txt".into(), "c.png".into()],
        ))?;
        let events: Vec<_> = receive.try_iter().collect();
        assert!(matches!(&events[0], Event::Message(m) if m.contains("Skipped 1 file")));
        assert!(matches!(&events[1], Event::Listed(1, paths) if paths.len() == 2));
        Ok(())
    }

    #[test]
    fn thumbnail_decode_timing() {
        let image = DynamicImage::new_rgb8(2400, 1600);
        let mut bytes = Cursor::new(Vec::new());
        image
            .write_to(&mut bytes, image::ImageFormat::Jpeg)
            .unwrap();
        let started = std::time::Instant::now();
        for _ in 0..3 {
            let decoded = decode_bytes(bytes.get_ref()).unwrap();
            let thumb = pixels(&decoded, 480, 300);
            assert!(thumb.width() <= 480 && thumb.height() <= 300);
        }
        eprintln!(
            "Three synthetic 3.84 MP JPEG thumbnails: {:?}",
            started.elapsed()
        );
    }

    #[test]
    fn orientation_turns_the_decoded_photo_upright() -> Result<(), String> {
        let image = DynamicImage::new_rgb8(30, 20);
        let mut plain = Cursor::new(Vec::new());
        image
            .write_to(&mut plain, image::ImageFormat::Jpeg)
            .map_err(|e| e.to_string())?;
        let plain = plain.into_inner();
        let tiff =
            crate::media::exif::tests::tiff(&[vec![(0x0112, crate::media::exif::tests::short(6))]]);
        let mut file = plain[..2].to_vec();
        file.extend([0xFF, 0xE1]);
        file.extend(((tiff.len() + 8) as u16).to_be_bytes());
        file.extend(b"Exif\0\0");
        file.extend(tiff);
        file.extend(&plain[2..]);
        let upright = decode_bytes(&file)?;
        assert_eq!((upright.width(), upright.height()), (20, 30));
        Ok(())
    }

    #[test]
    fn preview_is_delivered_before_file_structure() -> Result<(), String> {
        let directory = folder("preview-order")?;
        let path = directory.join("public.png");
        let image = DynamicImage::new_rgb8(24, 16);
        image
            .save_with_format(&path, image::ImageFormat::Png)
            .map_err(|e| e.to_string())?;
        let (mut worker, receive) = worker();
        let result = worker.handle(Request::Select(1, path.clone()));
        std::fs::remove_dir_all(directory).map_err(|e| e.to_string())?;
        result?;
        assert!(matches!(receive.try_recv(), Ok(Event::Preview(1, _, true))));
        assert!(matches!(receive.try_recv(), Ok(Event::Native(1, true))));
        assert!(matches!(receive.try_recv(), Ok(Event::Edited(1, s)) if s.width == 24));
        assert!(matches!(receive.try_recv(), Ok(Event::Inspected(1, _))));
        assert!(
            receive.try_recv().is_err(),
            "Structure work must not run before pending thumbnails"
        );
        assert_eq!(
            worker.deferred.details.as_ref().map(|job| job.generation),
            Some(1)
        );
        Ok(())
    }

    #[test]
    fn edits_wait_for_a_deferred_preview_and_refuse_stale_selections() -> Result<(), String> {
        let directory = folder("deferred-edit")?;
        let path = directory.join("public.png");
        DynamicImage::new_rgb8(24, 16)
            .save_with_format(&path, image::ImageFormat::Png)
            .map_err(|e| e.to_string())?;
        let (mut worker, receive) = worker();
        worker.handle(Request::BackgroundSelect(1, path.clone()))?;
        let result = worker.handle(Request::Edit(1, Change::Step(0, [1, 0, 0, 0])));
        std::fs::remove_dir_all(directory).map_err(|e| e.to_string())?;
        result?;
        let status = receive.try_iter().find_map(|event| match event {
            Event::Edited(1, status) if status.steps == 1 => Some(status),
            _ => None,
        });
        assert_eq!(status.map(|s| (s.width, s.height)), Some((16, 24)));
        worker.selection.store(2, Ordering::Relaxed);
        assert!(worker.handle(Request::Edit(1, Change::Undo)).is_err());
        Ok(())
    }

    #[test]
    fn selected_image_precedes_pending_thumbnails_and_queue_is_bounded() {
        let (send, receive) = mpsc::channel();
        let scan = AtomicU64::new(3);
        let mut pending = VecDeque::new();
        enqueue(
            &mut pending,
            3,
            (0..300)
                .map(|n| PathBuf::from(format!("public-{n}.jpg")))
                .collect(),
            &scan,
        );
        assert_eq!(pending.len(), MAX_IMAGES);
        send.send(Request::Select(7, "selected.jpg".into()))
            .unwrap();
        assert!(matches!(
            next_work(&receive, &mut pending, &mut Deferred::default()),
            Some(Work::Request(Request::Select(7, _)))
        ));
        assert_eq!(pending.len(), MAX_IMAGES);
        assert!(matches!(
            next_work(&receive, &mut pending, &mut Deferred::default()),
            Some(Work::Thumbnail(3, _))
        ));
        scan.store(4, Ordering::Relaxed);
        enqueue(&mut pending, 4, vec!["new-folder.jpg".into()], &scan);
        assert_eq!(pending.len(), 1);
        drop(send);
        assert!(next_work(&receive, &mut pending, &mut Deferred::default()).is_none());
    }

    #[test]
    fn automatic_preview_waits_for_thumbnails_but_explicit_selection_does_not() {
        let (send, receive) = mpsc::channel();
        let mut pending = VecDeque::from([(1, PathBuf::from("thumb.jpg"))]);
        let mut deferred = Deferred {
            preview: Some((2, "auto.jpg".into())),
            details: None,
        };
        assert!(matches!(
            next_work(&receive, &mut pending, &mut deferred),
            Some(Work::Thumbnail(1, _))
        ));
        send.send(Request::Select(3, "clicked.jpg".into())).unwrap();
        assert!(matches!(
            next_work(&receive, &mut pending, &mut deferred),
            Some(Work::Request(Request::Select(3, _)))
        ));
        assert!(matches!(
            next_work(&receive, &mut pending, &mut deferred),
            Some(Work::Request(Request::Select(2, _)))
        ));
    }
}
