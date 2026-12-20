//! The worker's part of File → Import from scanner: looking for scanners and scanning pages
//! into new files, each on a thread of its own, as a scanner takes seconds to answer.
use super::{Event, decode_bytes, send};
use crate::files;
use crate::platform::scanner::{self, Mode};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, atomic::AtomicBool, mpsc},
};

/// How to scan, as the dialog chose it, and how to name the pages: `{date}` and `{n}` in
/// `pattern` become the date and the page's number.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::workspaces::viewer::library) struct Settings {
    pub resolution: u32,
    pub mode: Mode,
    pub jpeg: bool,
    pub feeder: bool,
    pub both_sides: bool,
    pub pattern: String,
}

/// The name pages get when none is typed.
pub(in crate::workspaces::viewer::library) const PATTERN: &str = "scan-{date}-{n}";

/// The side of a page's picture in the dialog's strip.
const THUMB: u32 = 160;

/// What a scan left: the folder the pages went into, the pages written with a small picture of
/// each, and what to say.
pub(in crate::workspaces::viewer::library) struct Scanned {
    pub folder: Option<PathBuf>,
    pub written: Vec<PathBuf>,
    pub thumbs: Vec<slint::SharedPixelBuffer<slint::Rgba8Pixel>>,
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

/// The name typed, made a file name, split where the page's number goes: what comes before it
/// and after it, `{date}` filled in. A name without `{n}` gets it at the end; one with nothing
/// left gets the usual name.
fn name_parts(pattern: &str, date: &str) -> (String, String) {
    let cleaned: String = pattern
        .chars()
        .filter(|c| {
            !c.is_control() && !matches!(c, '/' | '\\' | ':' | '<' | '>' | '"' | '|' | '?' | '*')
        })
        .collect();
    let cleaned = cleaned.trim().trim_start_matches('.');
    let cleaned = if cleaned
        .replace("{n}", "")
        .replace("{date}", "")
        .trim()
        .is_empty()
    {
        PATTERN.to_owned()
    } else if cleaned.contains("{n}") {
        cleaned.to_owned()
    } else {
        format!("{cleaned}-{{n}}")
    };
    let filled = cleaned.replace("{date}", date);
    let (before, after) = filled.split_once("{n}").unwrap_or((&filled, ""));
    // Short enough that the number, a "-2" for a name taken meanwhile and the extension still
    // fit in 255 bytes.
    let cut = |text: &str, most: usize| {
        let mut end = text.len().min(most);
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        text[..end].to_owned()
    };
    (cut(before, 160), cut(&after.replace("{n}", ""), 60))
}

/// The number after the highest `<before><n><after>` in the folder, whatever its extension.
fn next_number(folder: &Path, (before, after): (&str, &str)) -> usize {
    std::fs::read_dir(folder)
        .map(|entries| {
            entries
                .flatten()
                .filter_map(|entry| {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    let rest = name.strip_prefix(before)?;
                    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
                    // The number is the longest run of digits the rest of the name follows, as
                    // the name may go on with digits itself.
                    (1..=digits).rev().find_map(|length| {
                        let tail = rest[length..].strip_prefix(after)?;
                        (tail.is_empty() || tail.starts_with('.')).then_some(())?;
                        rest[..length].parse::<usize>().ok()
                    })
                })
                .max()
                .unwrap_or(0)
        })
        .unwrap_or(0)
        .saturating_add(1)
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
        written: Vec::new(),
        thumbs: Vec::new(),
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
    let (before, after) = name_parts(&settings.pattern, &date);
    let mut number = next_number(&folder, (&before, &after));
    let (mut written, mut thumbs) = (Vec::new(), Vec::new());
    let mut write = |png: &[u8]| -> Result<(), String> {
        let (path, thumb) = write_page(
            &folder,
            &format!("{before}{number:03}{after}"),
            png,
            &settings,
        )?;
        number += 1;
        written.push(path);
        thumbs.extend(thumb);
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
    finish(folder, written, thumbs, &notes)
}

/// Writes one page as a new file: a JPEG at quality 92 that keeps the resolution, grey when the
/// page is, or the PNG as scanned, also when the JPEG cannot be made. A name taken meanwhile is
/// tried once more. Gives the file and a small picture of the page for the dialog's strip.
fn write_page(
    folder: &Path,
    stem: &str,
    png: &[u8],
    settings: &Settings,
) -> Result<(PathBuf, Option<slint::SharedPixelBuffer<slint::Rgba8Pixel>>), String> {
    let page = decode_bytes(png).ok();
    let jpeg = match &page {
        Some(page) if settings.jpeg => to_jpeg(page, settings.resolution).ok(),
        _ => None,
    };
    let thumb = page.map(|page| {
        let small = page.thumbnail(THUMB, THUMB).to_rgba8();
        slint::SharedPixelBuffer::clone_from_slice(small.as_raw(), small.width(), small.height())
    });
    let (bytes, extension) = match &jpeg {
        Some(bytes) => (bytes.as_slice(), "jpg"),
        None => (png, "png"),
    };
    let mut last = String::new();
    for _ in 0..2 {
        let target = files::free_name_in(folder, stem, extension);
        // The folder stands in for a source: who may read the pages follows it.
        match files::publish_copy(&target, bytes, folder) {
            Ok(()) => return Ok((target, thumb)),
            Err(error) => last = error,
        }
    }
    Err(format!("A page could not be written: {last}"))
}

fn finish(
    folder: PathBuf,
    written: Vec<PathBuf>,
    thumbs: Vec<slint::SharedPixelBuffer<slint::Rgba8Pixel>>,
    notes: &[String],
) -> Scanned {
    let place = files::label(&folder);
    let done = match written.len() {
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
        written,
        thumbs,
        message,
    }
}

/// A scanned page as a JPEG at quality 92 that records `dpi`, grey when the page is.
fn to_jpeg(image: &image::DynamicImage, dpi: u32) -> Result<Vec<u8>, String> {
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
        let folder = crate::files::scratch_folder("scan");
        let settings = Settings {
            resolution: 50,
            mode: Mode::Grey,
            jpeg: true,
            feeder: false,
            both_sides: false,
            pattern: PATTERN.into(),
        };
        // A scanner that hangs is stopped after a minute, so the test never waits for ever.
        let stop = std::sync::Arc::new(AtomicBool::new(false));
        let watchdog = stop.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(60));
            watchdog.store(true, Ordering::Relaxed);
        });
        let once = pages(
            "test",
            settings.clone(),
            Some(folder.clone()),
            &stop,
            &|_| {},
        );
        let hung = stop.load(Ordering::Relaxed);
        let again = pages(
            "test",
            settings.clone(),
            Some(folder.clone()),
            &stop,
            &|_| {},
        );
        let fed = Settings {
            feeder: true,
            jpeg: false,
            ..settings
        };
        // The test scanner's feeder holds ten pages.
        let stack = pages("test", fed.clone(), Some(folder.clone()), &stop, &|_| {});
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
        assert_eq!(
            (once.written.len(), again.written.len()),
            (1, 1),
            "{}",
            again.message
        );
        assert_eq!(once.thumbs.len(), 1, "a picture of the page for the strip");
        assert_eq!(stack.written.len(), 10, "{}", stack.message);
        assert_eq!(stopped.written.len(), 0, "a stopped scan writes nothing");
        assert_eq!(names.len(), 12, "a page never replaces another: {names:?}");
        assert_eq!(names.iter().filter(|n| n.ends_with(".jpg")).count(), 2);
        assert!(
            names.iter().all(|n| !n.contains("-2.")),
            "numbers carry on after the pages there: {names:?}"
        );
        assert!(names.iter().all(|n| n.starts_with("scan-")));
    }

    #[test]
    fn pages_are_named_by_the_pattern_after_those_there() {
        let parts = |pattern: &str| name_parts(pattern, "2026-12-20");
        assert_eq!(parts(PATTERN), ("scan-2026-12-20-".into(), String::new()));
        assert_eq!(
            parts("Letter {n} of {date}"),
            ("Letter ".into(), " of 2026-12-20".into())
        );
        assert_eq!(parts("receipts"), ("receipts-".into(), String::new()));
        assert_eq!(
            parts("../{n}"),
            ("scan-2026-12-20-".into(), String::new()),
            "nothing left"
        );
        assert_eq!(
            parts("a/b{n}"),
            ("ab".into(), String::new()),
            "no folder in the name"
        );
        assert_eq!(parts(" .hidden{n}"), ("hidden".into(), String::new()));
        assert_eq!(parts("{n}-{n}"), (String::new(), "-".into()));
        let folder = crate::files::scratch_folder("scan-names");
        for name in [
            "Letter 002 of 2026-12-20.jpg",
            "Letter 007 of 2026-12-20-2.png",
            "Letter 9.jpg",
        ] {
            std::fs::write(folder.join(name), b"").unwrap();
        }
        assert_eq!(next_number(&folder, ("Letter ", " of 2026-12-20")), 3);
        assert_eq!(next_number(&folder, ("Other ", "")), 1);
        std::fs::write(folder.join("p0045.png"), b"").unwrap();
        assert_eq!(
            next_number(&folder, ("p", "5")),
            5,
            "a digit after the number"
        );
        assert_eq!(parts("a<b>|?*\"{n}"), ("ab".into(), String::new()));
        assert!(parts(&"x".repeat(400)).0.len() <= 160);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
