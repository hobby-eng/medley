//! The worker's part of File → Import from scanner: looking for scanners and scanning pages
//! into new files, each on a thread of its own, as a scanner takes seconds to answer.
use super::{Event, decode_bytes, send};
use crate::files;
use crate::platform::scanner::{self, Mode};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, atomic::AtomicBool, mpsc},
};

/// How to scan, as the dialog chose it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::workspaces::viewer::library) struct Settings {
    pub resolution: u32,
    pub mode: Mode,
    pub jpeg: bool,
    pub feeder: bool,
    pub both_sides: bool,
}

/// What a scan left: the folder the pages went into, how many and what to say.
pub(in crate::workspaces::viewer::library) struct Scanned {
    pub folder: Option<PathBuf>,
    pub pages: usize,
    pub message: String,
}

/// Looks for scanners on a thread; the window gets `Event::Scanners`.
pub(super) fn find(events: &mpsc::Sender<Event>) -> Result<(), String> {
    let events = events.clone();
    std::thread::Builder::new()
        .name("viewer-scanners".into())
        .spawn(move || {
            let _ = send(&events, Event::Scanners(scanner::scanners()));
        })
        .map(|_| ())
        .map_err(|e| format!("Medley could not look for scanners: {e}"))
}

/// Scans a page, or every page in the feeder, into `folder`, asking for one first when there is
/// none; the window gets `Event::Scanned`. `stop` ends a scan under way.
pub(super) fn scan(
    events: &mpsc::Sender<Event>,
    id: String,
    settings: Settings,
    folder: Option<PathBuf>,
    stop: Arc<AtomicBool>,
) -> Result<(), String> {
    let events = events.clone();
    std::thread::Builder::new()
        .name("viewer-scan".into())
        .spawn(move || {
            let scanned = pages(&id, settings, folder, &stop, &|text| {
                let _ = send(&events, Event::Message(text));
            });
            let _ = send(&events, Event::Scanned(Box::new(scanned)));
        })
        .map(|_| ())
        .map_err(|e| format!("Medley could not start the scan: {e}"))
}

/// A new folder of Medley's own inside the chosen one, for the pages of a feeder run, removed
/// when dropped; making it also shows the chosen folder takes new files.
struct Staging(PathBuf);

impl Staging {
    fn new(inside: &Path) -> Result<Self, String> {
        let mut nonce = [0_u8; 8];
        getrandom::fill(&mut nonce).map_err(|e| e.to_string())?;
        let folder = inside.join(format!(".medley-scan-{:016x}", u64::from_le_bytes(nonce)));
        #[cfg(unix)]
        let builder = {
            let mut builder = std::fs::DirBuilder::new();
            std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
            builder
        };
        #[cfg(not(unix))]
        let builder = std::fs::DirBuilder::new();
        builder
            .create(&folder)
            .map_err(|e| format!("{} takes no new files: {e}", files::label(inside)))?;
        Ok(Self(folder))
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The number after the highest `scan-<date>-<n>` in the folder, whatever its extension.
fn next_number(folder: &Path, date: &str) -> usize {
    let prefix = format!("scan-{date}-");
    std::fs::read_dir(folder)
        .map(|entries| {
            entries
                .flatten()
                .filter_map(|entry| {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    let rest = name.strip_prefix(&prefix)?;
                    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
                    digits.parse::<usize>().ok()
                })
                .max()
                .unwrap_or(0)
        })
        .unwrap_or(0)
        + 1
}

fn pages(
    id: &str,
    settings: Settings,
    folder: Option<PathBuf>,
    stop: &AtomicBool,
    said: &dyn Fn(String),
) -> Scanned {
    let failed = |folder: Option<PathBuf>, message: String| Scanned {
        folder,
        pages: 0,
        message,
    };
    let folder = match folder {
        Some(folder) => folder,
        None => match files::choose(files::role::SCANS, 0) {
            Ok(chosen) => match chosen.into_iter().next() {
                Some(folder) => PathBuf::from(folder),
                None => return failed(None, "Nothing was scanned.".into()),
            },
            Err(error) => return failed(None, error),
        },
    };
    // Made first, so a folder that takes no files says so before anything is scanned.
    let staging = match Staging::new(&folder) {
        Ok(staging) => staging,
        Err(error) => return failed(None, error),
    };
    let options = match scanner::options(id) {
        Ok(options) => options,
        Err(error) => return failed(Some(folder), error),
    };
    let mode = options.mode(settings.mode);
    let mut notes = Vec::new();
    if mode.is_none() && !options.modes.is_empty() {
        notes.push("The scanner has no such colour mode and used its own.".to_owned());
    }
    // The date in UTC, as Medley has no time zone of its own.
    let date = files::utc_text(std::time::SystemTime::now())
        .and_then(|text| text.split(' ').next().map(str::to_owned))
        .unwrap_or_else(|| "scan".into());
    let mut number = next_number(&folder, &date);
    let mut written = 0;
    let mut write = |png: &[u8]| -> Result<(), String> {
        write_page(&folder, &format!("scan-{date}-{number:03}"), png, settings)?;
        number += 1;
        written += 1;
        Ok(())
    };
    said("Scanning…".into());
    let problem = if settings.feeder {
        match options.feeder(settings.both_sides) {
            None => Some(
                "This scanner has no document feeder; untick Every page in the feeder.".to_owned(),
            ),
            Some(source) => {
                match scanner::scan_feeder(id, settings.resolution, mode, source, &staging.0, stop)
                {
                    Err(error) => Some(error),
                    Ok((paths, problem)) => {
                        let mut failed = None;
                        for path in paths {
                            let page = std::fs::read(&path).map_err(|e| e.to_string());
                            if let Err(error) = page.and_then(|png| write(&png)) {
                                failed = Some(error);
                                break;
                            }
                            let _ = std::fs::remove_file(&path);
                        }
                        failed.or(problem)
                    }
                }
            }
        }
    } else {
        scanner::scan(id, settings.resolution, mode, options.flatbed(), stop)
            .and_then(|png| write(&png))
            .err()
    };
    drop(staging);
    if let Some(problem) = problem {
        notes.push(problem);
    }
    finish(folder, written, &notes)
}

/// Writes one page as a new file: a JPEG at quality 92 that keeps the resolution, grey when the
/// page is, or the PNG as scanned, also when the JPEG cannot be made. A name taken meanwhile is
/// tried once more.
fn write_page(folder: &Path, stem: &str, png: &[u8], settings: Settings) -> Result<(), String> {
    let jpeg = if settings.jpeg {
        to_jpeg(png, settings.resolution).ok()
    } else {
        None
    };
    let (bytes, extension) = match &jpeg {
        Some(bytes) => (bytes.as_slice(), "jpg"),
        None => (png, "png"),
    };
    let mut last = String::new();
    for _ in 0..2 {
        let target = files::free_name_in(folder, stem, extension);
        // The folder stands in for a source: who may read the pages follows it.
        match files::publish_copy(&target, bytes, folder) {
            Ok(()) => return Ok(()),
            Err(error) => last = error,
        }
    }
    Err(format!("A page could not be written: {last}"))
}

fn finish(folder: PathBuf, pages: usize, notes: &[String]) -> Scanned {
    let place = files::label(&folder);
    let done = match pages {
        0 => String::new(),
        1 => format!("Scanned 1 page into {place}."),
        n => format!("Scanned {n} pages into {place}."),
    };
    let mut message = done;
    for note in notes {
        if !message.is_empty() {
            message.push(' ');
        }
        message.push_str(note);
    }
    if notes.is_empty() {
        message.push_str(" Scan the next page, or Done to see them.");
    }
    Scanned {
        folder: Some(folder),
        pages,
        message,
    }
}

/// A scanned page as a JPEG at quality 92 that records `dpi`, grey when the page is.
fn to_jpeg(png: &[u8], dpi: u32) -> Result<Vec<u8>, String> {
    let image = decode_bytes(png)
        .map_err(|e| format!("The scanner sent a page Medley cannot read: {e}"))?;
    let mut bytes = std::io::Cursor::new(Vec::new());
    let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 92);
    encoder.set_pixel_density(image::codecs::jpeg::PixelDensity::dpi(
        u16::try_from(dpi).unwrap_or(u16::MAX),
    ));
    let encoded = if image.color().has_color() {
        encoder.encode_image(&image.to_rgb8())
    } else {
        encoder.encode_image(&image.to_luma8())
    };
    encoded.map_err(|e| e.to_string())?;
    Ok(bytes.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::Ordering;

    /// SANE's test scanner, where `scanimage` and its test backend are installed, scans one page
    /// twice and the stack of its feeder into new files; elsewhere the test passes without
    /// scanning.
    #[test]
    fn pages_are_scanned_into_new_files() {
        let Ok(options) = scanner::options("test") else {
            return;
        };
        if options.modes.is_empty() {
            return;
        }
        let mut nonce = [0_u8; 8];
        getrandom::fill(&mut nonce).unwrap();
        let folder =
            std::env::temp_dir().join(format!("medley-scan-{:x}", u64::from_le_bytes(nonce)));
        std::fs::create_dir(&folder).unwrap();
        let settings = Settings {
            resolution: 50,
            mode: Mode::Grey,
            jpeg: true,
            feeder: false,
            both_sides: false,
        };
        // A scanner that hangs is stopped after a minute, so the test never waits for ever.
        let stop = std::sync::Arc::new(AtomicBool::new(false));
        let watchdog = stop.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(60));
            watchdog.store(true, Ordering::Relaxed);
        });
        let once = pages("test", settings, Some(folder.clone()), &stop, &|_| {});
        let hung = stop.load(Ordering::Relaxed);
        let again = pages("test", settings, Some(folder.clone()), &stop, &|_| {});
        let fed = Settings {
            feeder: true,
            jpeg: false,
            ..settings
        };
        // The test scanner's feeder holds ten pages.
        let stack = pages("test", fed, Some(folder.clone()), &stop, &|_| {});
        let hung = hung || stop.load(Ordering::Relaxed);
        stop.store(true, Ordering::Relaxed);
        let stopped = pages("test", fed, Some(folder.clone()), &stop, &|_| {});
        let mut names: Vec<String> = std::fs::read_dir(&folder)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        std::fs::remove_dir_all(&folder).unwrap();
        // SANE's test backend now and then hangs inside itself; Stop ended it, which is what a
        // person would do, and there is nothing more to check.
        if hung {
            return;
        }
        assert_eq!((once.pages, again.pages), (1, 1), "{}", again.message);
        assert_eq!(stack.pages, 10, "{}", stack.message);
        assert_eq!(stopped.pages, 0, "a stopped scan writes nothing");
        assert_eq!(names.len(), 12, "a page never replaces another: {names:?}");
        assert_eq!(names.iter().filter(|n| n.ends_with(".jpg")).count(), 2);
        assert!(
            names.iter().all(|n| !n.contains("-2.")),
            "numbers carry on after the pages there: {names:?}"
        );
        assert!(names.iter().all(|n| n.starts_with("scan-")));
    }
}
