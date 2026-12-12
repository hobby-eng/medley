//! Bounded public-image work, serialized off the UI thread.
mod details;
use crate::files;
use image::{DynamicImage, ImageReader, Limits};
use slint::{Rgba8Pixel, SharedPixelBuffer};
use std::{
    collections::VecDeque,
    io::{Cursor, Write},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
};

pub(super) const MAX_IMAGES: usize = 256;
pub(super) enum Request {
    Files(u64, Vec<PathBuf>),
    Folder(u64, PathBuf),
    Pick(u64, bool),
    Select(u64, PathBuf),
    BackgroundSelect(u64, PathBuf),
    Edit(u64, i32, i32),
    Save(u64, i32, i32),
}
pub(super) enum Event {
    Listed(u64, Vec<PathBuf>),
    ScanAborted(u64, String),
    Failed(u64, PathBuf, String),
    Native(u64, bool),
    Folder(u64, PathBuf, Vec<PathBuf>),
    Photo(
        u64,
        PathBuf,
        String,
        String,
        String,
        SharedPixelBuffer<Rgba8Pixel>,
        u64,
    ),
    Preview(u64, SharedPixelBuffer<Rgba8Pixel>, bool),
    Details(u64, String),
    Message(String),
}
pub(super) fn start(
    events: mpsc::Sender<Event>,
    scan: Arc<AtomicU64>,
    selection: Arc<AtomicU64>,
) -> std::io::Result<mpsc::Sender<Request>> {
    let (send, receive) = mpsc::channel();
    let details = details::Worker::start(events.clone(), selection.clone())?;
    std::thread::Builder::new()
        .name("viewer-images".into())
        .spawn(move || {
            let mut editing: Option<(u64, DynamicImage, u64)> = None;
            let mut pending = VecDeque::new();
            let mut deferred = Deferred::default();
            while let Some(work) = next_work(&receive, &mut pending, &mut deferred) {
                let result = match work {
                    Work::Request(request) => handle(
                        request,
                        &events,
                        &scan,
                        &selection,
                        &mut editing,
                        &mut pending,
                        &mut deferred,
                    ),
                    Work::Thumbnail(g, path) => load_files(g, vec![path], &events, &scan),
                };
                if pending.is_empty()
                    && deferred.preview.is_none()
                    && let Some(job) = deferred.details.take()
                {
                    details.submit(job);
                }
                if let Err(error) = result
                    && events.send(Event::Message(error)).is_err()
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
fn announce(
    pending: &mut VecDeque<(u64, PathBuf)>,
    g: u64,
    paths: Vec<PathBuf>,
    scan: &AtomicU64,
    events: &mpsc::Sender<Event>,
) -> Result<(), String> {
    pending.retain(|(generation, _)| *generation == scan.load(Ordering::Relaxed));
    if g != scan.load(Ordering::Relaxed) {
        return Ok(());
    }
    let paths: Vec<_> = paths
        .into_iter()
        .take(MAX_IMAGES.saturating_sub(pending.len()))
        .collect();
    send(events, Event::Listed(g, paths.clone()))?;
    enqueue(pending, g, paths, scan);
    Ok(())
}
fn handle(
    request: Request,
    events: &mpsc::Sender<Event>,
    scan: &AtomicU64,
    selection: &AtomicU64,
    editing: &mut Option<(u64, DynamicImage, u64)>,
    pending: &mut VecDeque<(u64, PathBuf)>,
    deferred: &mut Deferred,
) -> Result<(), String> {
    match request {
        Request::Pick(g, folder) => {
            let result = files::choose(if folder { 5 } else { 0 }, 0).and_then(|paths| {
                if folder {
                    match paths.first() {
                        Some(path) => folder_files(g, PathBuf::from(path), events, scan),
                        None => Err("Folder selection cancelled.".into()),
                    }
                } else {
                    Ok(paths.into_iter().map(PathBuf::from).collect())
                }
            });
            match result {
                Ok(paths) => announce(pending, g, paths, scan, events)?,
                Err(error) if folder => send(events, Event::ScanAborted(g, error))?,
                Err(error) => return Err(error),
            }
        }
        Request::Folder(g, path) => match folder_files(g, path, events, scan) {
            Ok(paths) => announce(pending, g, paths, scan, events)?,
            Err(error) => send(events, Event::ScanAborted(g, error))?,
        },
        Request::Files(g, paths) => announce(pending, g, paths, scan, events)?,
        Request::BackgroundSelect(g, path) => {
            deferred.preview = Some((g, path));
        }
        Request::Select(g, path) => {
            deferred.preview = None;
            deferred.details = None;
            if selection.load(Ordering::Relaxed) != g {
                return Ok(());
            }
            let bytes = files::read_preview(&path)?;
            let image = decode_bytes(&bytes)?;
            let native = u64::from(image.width()) * u64::from(image.height()) <= 16_000_000;
            let pixels = if native {
                pixels(&image, image.width(), image.height())
            } else {
                pixels(&image, 1100, 700)
            };
            if selection.load(Ordering::Relaxed) != g {
                return Ok(());
            }
            *editing = Some((g, image, bytes.len() as u64));
            // Rendering does not wait for the much more expensive JPEG structure parser.
            send(events, Event::Preview(g, pixels, true))?;
            send(events, Event::Native(g, native))?;
            deferred.details = Some(details::Job {
                generation: g,
                bytes,
            });
        }
        Request::Edit(g, tool, value) => {
            if selection.load(Ordering::Relaxed) != g {
                return Ok(());
            }
            let Some((current, image, _)) = editing else {
                return Err("Select a photo first.".into());
            };
            if g != *current {
                return Err("The selected photo changed.".into());
            }
            *image = apply(image, tool, value)?;
            send(events, Event::Preview(g, pixels(image, 1100, 700), false))?;
        }
        Request::Save(g, mode, value) => {
            let Some((current, image, source_size)) = editing else {
                return Err("Select a photo first.".into());
            };
            if g != *current || selection.load(Ordering::Relaxed) != g {
                return Err("The selected photo changed.".into());
            }
            let chosen = files::choose(4, 1)?;
            let Some(path) = chosen.first() else {
                return Ok(());
            };
            // The chooser is asynchronous to the UI; refuse a stale selection before publishing.
            if selection.load(Ordering::Relaxed) != g {
                return Err(
                    "Selection changed while choosing the output. Nothing was saved.".into(),
                );
            }
            let target = super::export::target(mode, value, Some(*source_size))?;
            let bytes = super::export::jpeg(image, target)?;
            if selection.load(Ordering::Relaxed) != g {
                return Err("Selection changed during encoding. Nothing was saved.".into());
            }
            secret_protection_core::publish_new_file(Path::new(path), |file| {
                file.write_all(&bytes)
            })
            .map_err(|e| e.to_string())?;
            send(
                events,
                Event::Message("Saved a new JPEG copy; the original is unchanged.".into()),
            )?;
        }
    }
    Ok(())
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
        // Do not follow directory symlinks while building the tree.
        if kind.is_dir() {
            folders.push(entry.path());
        }
        if kind.is_file() && supported(&entry.path()) {
            if files.len() < MAX_IMAGES {
                files.push(entry.path());
            } else {
                truncated = true;
            }
        }
    }
    folders.sort();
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
fn supported(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "jpg" | "jpeg" | "png"))
}
fn load_files(
    g: u64,
    paths: Vec<PathBuf>,
    events: &mpsc::Sender<Event>,
    scan: &AtomicU64,
) -> Result<(), String> {
    for path in paths.into_iter().take(MAX_IMAGES) {
        if scan.load(Ordering::Relaxed) != g {
            break;
        }
        let result = files::read_preview(&path).and_then(|bytes| {
            let size_bytes = bytes.len() as u64;
            let image = decode_bytes(&bytes)?;
            let dims = format!("{} × {}", image.width(), image.height());
            let size = size_bytes;
            let size = if size >= 1 << 20 {
                format!("{:.2} MiB", size as f64 / 1048576.0)
            } else {
                format!("{:.1} KiB", size as f64 / 1024.0)
            };
            let format = path
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("Image")
                .to_uppercase();
            send(
                events,
                Event::Photo(
                    g,
                    path.clone(),
                    dims,
                    size,
                    format,
                    pixels(&image, 480, 300),
                    size_bytes,
                ),
            )
        });
        if let Err(error) = result {
            send(events, Event::Failed(g, path, error))?;
        }
    }
    Ok(())
}
fn decode_bytes(bytes: &[u8]) -> Result<DynamicImage, String> {
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    let mut limits = Limits::default();
    limits.max_alloc = Some(256 * 1024 * 1024);
    limits.max_image_width = Some(32768);
    limits.max_image_height = Some(32768);
    reader.limits(limits);
    reader.decode().map_err(|e| e.to_string())
}
fn pixels(image: &DynamicImage, width: u32, height: u32) -> SharedPixelBuffer<Rgba8Pixel> {
    let small = if width >= image.width() && height >= image.height() {
        image.to_rgba8()
    } else {
        image.thumbnail(width, height).to_rgba8()
    };
    SharedPixelBuffer::clone_from_slice(small.as_raw(), small.width(), small.height())
}
fn apply(image: &DynamicImage, tool: i32, value: i32) -> Result<DynamicImage, String> {
    Ok(match tool {
        0 => {
            let (a, b) = match value {
                0 => (1, 1),
                1 => (4, 3),
                2 => (16, 9),
                _ => return Err("Unknown crop ratio.".into()),
            };
            let width = image.width().min(image.height() * a / b).max(1);
            let height = image.height().min(width * b / a).max(1);
            image.crop_imm(
                (image.width() - width) / 2,
                (image.height() - height) / 2,
                width,
                height,
            )
        }
        1 if value == 1 => image.rotate90(),
        1 if value == 2 => image.fliph(),
        2 if (16..=16384).contains(&value) => {
            let width = u32::try_from(value).map_err(|e| e.to_string())?;
            let height =
                ((u64::from(image.height()) * u64::from(width)) / u64::from(image.width())).max(1);
            if u64::from(width) * height > 32_000_000 {
                return Err("Resize is limited to 32 megapixels.".into());
            }
            image.resize_exact(
                width,
                u32::try_from(height).map_err(|e| e.to_string())?,
                image::imageops::FilterType::Lanczos3,
            )
        }
        3 if (-100..=100).contains(&value) => image.brighten(value),
        _ => return Err("Unsupported edit.".into()),
    })
}
fn send(events: &mpsc::Sender<Event>, event: Event) -> Result<(), String> {
    events.send(event).map_err(|_| "The viewer closed.".into())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn folder_names_are_visible_before_any_image_is_decoded() -> Result<(), String> {
        let directory =
            std::env::temp_dir().join(format!("photoview-list-first-{}", std::process::id()));
        std::fs::create_dir(&directory).map_err(|e| e.to_string())?;
        let result = (|| {
            // Deliberately invalid image bytes: listing must not depend on successful decoding.
            for name in ["first.jpg", "second.png"] {
                std::fs::write(directory.join(name), b"public undecoded fixture")
                    .map_err(|e| e.to_string())?;
            }
            let (send, receive) = mpsc::channel();
            handle(
                Request::Folder(1, directory.clone()),
                &send,
                &AtomicU64::new(1),
                &AtomicU64::new(0),
                &mut None,
                &mut VecDeque::new(),
                &mut Deferred::default(),
            )?;
            let names: usize = receive
                .try_iter()
                .filter_map(|event| match event {
                    Event::Listed(1, paths) => Some(paths.len()),
                    _ => None,
                })
                .sum();
            if names != 2 {
                return Err(format!(
                    "Expected both filenames before decode; got {names}."
                ));
            }
            Ok(())
        })();
        for name in ["first.jpg", "second.png"] {
            let _ = std::fs::remove_file(directory.join(name));
        }
        std::fs::remove_dir(directory).map_err(|e| e.to_string())?;
        result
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
    fn preview_is_delivered_before_file_structure() -> Result<(), String> {
        use std::io::Write as _;
        let path = std::env::temp_dir().join(format!(
            "photoview-preview-order-{}.png",
            std::process::id()
        ));
        let image = DynamicImage::new_rgb8(24, 16);
        let mut bytes = Cursor::new(Vec::new());
        image
            .write_to(&mut bytes, image::ImageFormat::Png)
            .map_err(|e| e.to_string())?;
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .map_err(|e| e.to_string())?;
        file.write_all(bytes.get_ref()).map_err(|e| e.to_string())?;
        drop(file);
        let (send, receive) = mpsc::channel();
        let mut deferred = Deferred::default();
        let result = handle(
            Request::Select(1, path.clone()),
            &send,
            &AtomicU64::new(0),
            &AtomicU64::new(1),
            &mut None,
            &mut VecDeque::new(),
            &mut deferred,
        );
        std::fs::remove_file(path).map_err(|e| e.to_string())?;
        result?;
        assert!(matches!(receive.try_recv(), Ok(Event::Preview(1, _, true))));
        assert!(matches!(receive.try_recv(), Ok(Event::Native(1, true))));
        assert!(
            receive.try_recv().is_err(),
            "Structure work must not run before pending thumbnails"
        );
        assert_eq!(deferred.details.as_ref().map(|job| job.generation), Some(1));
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

    #[test]
    fn crop_rotate_and_resize_have_expected_dimensions() {
        let image = DynamicImage::new_rgb8(120, 80);
        let square = apply(&image, 0, 0).unwrap();
        assert_eq!((square.width(), square.height()), (80, 80));
        let rotated = apply(&image, 1, 1).unwrap();
        assert_eq!((rotated.width(), rotated.height()), (80, 120));
        let resized = apply(&image, 2, 60).unwrap();
        assert_eq!((resized.width(), resized.height()), (60, 40));
        assert!(apply(&image, 2, 16384).is_err());
    }
}
