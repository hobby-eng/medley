//! Public viewer and editor files. The shared StegoCode library owns all private operations.

use display::displayable_os;
use fresh::{NewFileError, new_file};
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

const MAX_PHOTO_BYTES: u64 = 64 * 1024 * 1024;
#[cfg(unix)]
#[path = "files/account.rs"]
mod account;
#[path = "files/batch.rs"]
pub mod batch;
#[path = "files/copies.rs"]
pub mod copies;
#[path = "files/details.rs"]
pub mod details;
#[path = "files/display.rs"]
pub mod display;
#[path = "files/fresh.rs"]
pub mod fresh;
#[path = "files/moves.rs"]
pub mod moves;
#[path = "files/owner.rs"]
pub mod owner;
#[path = "files/thumbnails.rs"]
pub mod thumbnails;
#[path = "files/walk.rs"]
pub mod walk;

/// The account's base folders of the XDG base directory specification.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BaseFolder {
    Config,
    Data,
    Cache,
}

/// `$XDG_CONFIG_HOME`, `$XDG_DATA_HOME` or `$XDG_CACHE_HOME` when it names an absolute folder,
/// else `~/.config`, `~/.local/share` or `~/.cache`; `None` without an absolute `HOME`. The
/// specification ignores relative folders; so does Medley.
pub fn base_folder(kind: BaseFolder) -> Option<PathBuf> {
    let (variable, fallback) = match kind {
        BaseFolder::Config => ("XDG_CONFIG_HOME", ".config"),
        BaseFolder::Data => ("XDG_DATA_HOME", ".local/share"),
        BaseFolder::Cache => ("XDG_CACHE_HOME", ".cache"),
    };
    match std::env::var_os(variable).map(PathBuf::from) {
        Some(folder) if folder.is_absolute() => Some(folder),
        _ => std::env::var_os("HOME")
            .map(PathBuf::from)
            .filter(|home| home.is_absolute())
            .map(|home| home.join(fallback)),
    }
}

/// A new empty folder of its own under the system's temporary folder, for a test: `name` and a
/// random number name it, so tests running at once never share one.
#[cfg(test)]
pub(crate) fn scratch_folder(name: &str) -> PathBuf {
    let mut nonce = [0_u8; 8];
    getrandom::fill(&mut nonce).unwrap();
    let path =
        std::env::temp_dir().join(format!("medley-{name}-{:016x}", u64::from_le_bytes(nonce)));
    std::fs::create_dir(&path).unwrap();
    path
}

/// A small text file of at most `limit` bytes, read through a link as the file it names, and
/// only when that is a regular file; bytes that are not UTF-8 become U+FFFD. For files the
/// person keeps by hand or the system owns (settings, os-release), not for Medley's own lists,
/// which `owner::read` reads without following links.
pub fn read_small_text(path: &Path, limit: u64) -> Option<String> {
    use std::io::Read;
    // Checked before opening, and opened without waiting, so a pipe or a device put in the
    // file's place never holds the window; checked again on what was opened.
    if !std::fs::metadata(path).ok()?.is_file() {
        return None;
    }
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NONBLOCK);
    }
    let file = options.open(path).ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    file.take(limit).read_to_end(&mut bytes).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// The SHA-256 of a regular file of any size, read a piece at a time; `go_on` is asked before
/// each piece, and `None` comes back once it says no.
pub fn digest(path: &Path, go_on: &dyn Fn() -> bool) -> Result<Option<[u8; 32]>, String> {
    use sha2::{Digest, Sha256};
    let label = displayable_os(path.as_os_str());
    let (mut file, _) = regular(path, u64::MAX).map_err(|error| format!("{label}: {error}"))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0_u8; 1024 * 1024];
    loop {
        if !go_on() {
            return Ok(None);
        }
        match file.read(&mut buffer) {
            Ok(0) => return Ok(Some(hasher.finalize().into())),
            Ok(n) => hasher.update(&buffer[..n]),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(format!("{label}: {error}")),
        }
    }
}

/// `length` bytes of a regular file from `offset`, or fewer where the file ends first.
pub fn read_range(path: &Path, offset: u64, length: u64) -> Result<Vec<u8>, String> {
    use std::io::Seek;
    let label = displayable_os(path.as_os_str());
    let (mut file, _) = regular(path, u64::MAX).map_err(|error| format!("{label}: {error}"))?;
    file.seek(io::SeekFrom::Start(offset))
        .map_err(|error| format!("{label}: {error}"))?;
    let mut bytes = Vec::new();
    file.take(length)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("{label}: {error}"))?;
    Ok(bytes)
}

/// The first `most` bytes of a regular file, or all of it when it is smaller: a camera raw file
/// keeps its preview near its start.
pub fn read_head(path: &Path, most: u64) -> Result<Vec<u8>, String> {
    let label = displayable_os(path.as_os_str());
    let (file, length) = regular(path, u64::MAX).map_err(|error| format!("{label}: {error}"))?;
    let mut bytes = Vec::new();
    file.take(most.min(length))
        .read_to_end(&mut bytes)
        .map_err(|error| format!("{label}: {error}"))?;
    Ok(bytes)
}

/// Read a public preview using the same bounds as job input.
pub fn read_preview(path: &Path) -> Result<Vec<u8>, String> {
    read_photo(path, &mut 0, 64 * 1024 * 1024)
}

fn regular(path: &Path, limit: u64) -> io::Result<(File, u64)> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_CLOEXEC | libc::O_NONBLOCK);
    }
    let file = options.open(path)?;
    let info = file.metadata()?;
    if !info.is_file() || info.len() > limit {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "choose a regular file within the supported size limit",
        ));
    }
    Ok((file, info.len()))
}

/// A regular file opened for reading, as the readers here open one, with its length; the error
/// names the file.
#[cfg(feature = "medical")]
pub fn open_regular(path: &Path) -> Result<(File, u64), String> {
    regular(path, u64::MAX)
        .map_err(|error| format!("{}: {error}", displayable_os(path.as_os_str())))
}

fn read_photo(path: &Path, reserved: &mut u64, budget: u64) -> Result<Vec<u8>, String> {
    read_within(path, MAX_PHOTO_BYTES, reserved, budget)
}

/// A document's bytes, read as a photo's are, up to `limit` bytes.
#[cfg(any(feature = "books", feature = "medical"))]
pub fn read_document(path: &Path, limit: u64) -> Result<Vec<u8>, String> {
    read_within(path, limit, &mut 0, limit)
}

/// A regular file of at most `limit` bytes, counted against `budget` with what `reserved`
/// already holds.
fn read_within(
    path: &Path,
    limit: u64,
    reserved: &mut u64,
    budget: u64,
) -> Result<Vec<u8>, String> {
    let label = displayable_os(path.as_os_str());
    let (file, expected) = regular(path, limit).map_err(|error| format!("{label}: {error}"))?;
    *reserved = reserved
        .checked_add(expected)
        .ok_or_else(|| "The selected photo set is too large.".to_owned())?;
    if *reserved > budget {
        return Err("The selected photos exceed the current input-memory budget.".into());
    }
    let mut bytes = Vec::new();
    let capacity = usize::try_from(expected).map_err(|error| error.to_string())?;
    bytes
        .try_reserve_exact(capacity)
        .map_err(|error| error.to_string())?;
    file.take(expected + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("{label}: {error}"))?;
    if bytes.len() != capacity {
        return Err(format!("{label}: the file size changed while it was read."));
    }
    Ok(bytes)
}

/// Whether a file chooser is open now; StegoCode waits for it to close.
#[cfg(feature = "stegocode")]
pub fn chooser_open() -> bool {
    crate::platform::chooser::any_open()
}

/// The system's file chooser for a role; it runs in its own process with no secret arguments.
/// The viewer's choices of the file chooser, as `choose` takes them; StegoCode's own roles (1 to
/// 4 and 8) are its business.
pub mod role {
    /// Photos to open.
    pub const PHOTOS: i32 = 0;
    /// A folder to open.
    pub const FOLDER: i32 = 5;
    /// One photo to open.
    pub const PHOTO: i32 = 6;
    /// The folder for converted or cleaned copies.
    pub const CONVERTED: i32 = 7;
    /// The folder photos move into.
    pub const MOVE_INTO: i32 = 9;
    /// The folder to look for missing photos in.
    pub const SEARCH: i32 = 10;
    /// The folder Send to copies into.
    pub const COPIES: i32 = 11;
    /// The folder for the pages of a PDF saved as pictures.
    #[cfg_attr(not(feature = "books"), allow(dead_code))]
    pub const PAGES: i32 = 18;
    /// The folder for the photos of a split scan.
    pub const SEPARATED: i32 = 12;
    /// The folder albums are arranged in.
    pub const ARRANGE: i32 = 13;
    /// The folder scanned pages go into.
    pub const SCANS: i32 = 14;
    /// The folder the scans of a hospital's disc go into.
    #[cfg(feature = "medical")]
    pub const DISC: i32 = 16;
    /// A hospital's disc, or a folder of scans, to take them from.
    #[cfg(feature = "medical")]
    pub const DISC_FROM: i32 = 17;
    /// A playlist to open in Browse → Music.
    #[cfg_attr(not(feature = "music"), allow(dead_code))]
    pub const PLAYLIST: i32 = 15;
}

pub fn choose(role: i32, operation: i32) -> Result<Vec<String>, String> {
    if cfg!(test) {
        // The tests open no window on the screen of the person who runs them.
        return Err("The tests choose no file.".into());
    }
    crate::platform::chooser::choose(role, operation)
}

/// A kind of photo Medley reads: its usual name, its file name extensions in lowercase, and the
/// MIME types File associations offers Medley for: one for every extension, in their order, or
/// the format's own.
#[derive(Debug, PartialEq, Eq)]
pub struct PhotoFormat {
    pub name: &'static str,
    pub extensions: &'static [&'static str],
    pub types: &'static [&'static str],
    /// File associations ticks it at first, so Make Medley the default takes it.
    pub ticked_first: bool,
}

/// The photos Medley reads, in the order the format filter offers them.
pub const PHOTO_FORMATS: &[PhotoFormat] = &[
    PhotoFormat {
        name: "JPEG",
        extensions: &["jpg", "jpeg"],
        types: &["image/jpeg"],
        ticked_first: true,
    },
    PhotoFormat {
        name: "PNG",
        extensions: &["png"],
        types: &["image/png"],
        ticked_first: true,
    },
    PhotoFormat {
        name: "WebP",
        extensions: &["webp"],
        types: &["image/webp"],
        ticked_first: true,
    },
    PhotoFormat {
        name: "TIFF",
        extensions: &["tif", "tiff"],
        types: &["image/tiff"],
        ticked_first: true,
    },
    PhotoFormat {
        name: "GIF",
        extensions: &["gif"],
        types: &["image/gif"],
        ticked_first: true,
    },
    PhotoFormat {
        name: "BMP",
        extensions: &["bmp"],
        types: &["image/bmp"],
        ticked_first: true,
    },
    PhotoFormat {
        name: "ICO",
        extensions: &["ico"],
        types: &["image/vnd.microsoft.icon"],
        ticked_first: true,
    },
    PhotoFormat {
        name: "TGA",
        extensions: &["tga"],
        types: &["image/x-tga"],
        ticked_first: true,
    },
    PhotoFormat {
        name: "SVG",
        extensions: &["svg", "svgz"],
        types: &["image/svg+xml"],
        // Drawings stay with the browser or the program that edits them unless ticked.
        ticked_first: false,
    },
    PhotoFormat {
        name: "PSD",
        extensions: &["psd", "psb"],
        types: &["image/vnd.adobe.photoshop"],
        // Layered pictures stay with the program that edits them unless ticked.
        ticked_first: false,
    },
    PhotoFormat {
        name: "HEIF",
        extensions: crate::media::heif::HEIF_EXTENSIONS,
        types: &["image/heif"],
        ticked_first: true,
    },
    PhotoFormat {
        name: "AVIF",
        extensions: crate::media::heif::AVIF_EXTENSIONS,
        types: &["image/avif"],
        ticked_first: true,
    },
    PhotoFormat {
        name: "DICOM",
        extensions: crate::media::dicom::EXTENSIONS,
        types: &["application/dicom"],
        // Scans stay with the program that reads them for a doctor unless ticked.
        ticked_first: false,
    },
    PhotoFormat {
        name: "Font",
        extensions: crate::media::font::EXTENSIONS,
        types: &["font/ttf", "font/otf", "font/collection"],
        // Fonts stay with the desktop's font viewer unless ticked.
        ticked_first: false,
    },
    PhotoFormat {
        name: "Camera raw",
        extensions: crate::media::raw::EXTENSIONS,
        types: crate::media::raw::TYPES,
        // Raw files stay with the program that develops them unless ticked.
        ticked_first: false,
    },
    // Medical volumes have no MIME type of their own on the desktop; they stay with the program
    // that reads them for a doctor.
    #[cfg(feature = "medical")]
    PhotoFormat {
        name: "NIfTI",
        extensions: crate::medical::NIFTI,
        types: &[],
        ticked_first: false,
    },
    #[cfg(feature = "medical")]
    PhotoFormat {
        name: "NRRD",
        extensions: crate::medical::NRRD,
        types: &[],
        ticked_first: false,
    },
    #[cfg(feature = "medical")]
    PhotoFormat {
        name: "MetaImage",
        extensions: crate::medical::METAIMAGE,
        types: &[],
        ticked_first: false,
    },
];

impl PhotoFormat {
    /// The MIME type of a file of this format with `extension`: its own where each extension has
    /// one, else the format's.
    pub fn type_of(&self, extension: &str) -> Option<&'static str> {
        let extension = extension.to_ascii_lowercase();
        if self.types.len() == self.extensions.len()
            && let Some(at) = self.extensions.iter().position(|known| *known == extension)
        {
            return self.types.get(at).copied();
        }
        self.types.first().copied()
    }
}

/// The format of a photo with this file name extension, in any case.
pub fn photo_format(extension: &str) -> Option<&'static PhotoFormat> {
    let extension = extension.to_ascii_lowercase();
    PHOTO_FORMATS
        .iter()
        .find(|format| format.extensions.contains(&extension.as_str()))
}

/// What a listed file is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FileKind {
    Photo,
    /// An e-book, a document or a comic for Browse, Books.
    #[cfg_attr(not(feature = "books"), allow(dead_code))]
    Book,
    /// A track for Browse, Music.
    #[cfg_attr(not(feature = "music"), allow(dead_code))]
    Music,
    /// A video, which the system's own program plays for now.
    Video,
}

/// File name extensions of the videos Medley lists, in lowercase.
pub const VIDEO_EXTENSIONS: &[&str] = &[
    "mp4", "m4v", "mov", "mkv", "webm", "avi", "mpg", "mpeg", "wmv", "3gp", "mts", "m2ts", "ogv",
];

/// The double extension of a zipped FictionBook.
pub const ZIPPED_FB2: &str = "fb2.zip";
/// A gzipped NIfTI volume's two extensions, taken as one.
pub const GZIPPED_NIFTI: &str = "nii.gz";

/// A file's type as its name gives it, in lowercase: its extension, or `fb2.zip` for a zipped
/// FictionBook.
pub fn extension_of(path: &Path) -> Option<String> {
    let name = path.file_name()?.to_str()?.to_ascii_lowercase();
    for double in [ZIPPED_FB2, GZIPPED_NIFTI] {
        if name.ends_with(&format!(".{double}")) {
            return Some(double.to_owned());
        }
    }
    Some(path.extension()?.to_str()?.to_ascii_lowercase())
}

/// What kind of file Medley takes this one for, by its name; `None` for a file it neither
/// shows nor opens. Books and music count only where this Medley reads them.
pub fn kind_of(path: &Path) -> Option<FileKind> {
    if is_photo(path) {
        return Some(FileKind::Photo);
    }
    #[cfg(feature = "books")]
    if crate::media::books::Kind::of(path).is_some() {
        return Some(FileKind::Book);
    }
    #[cfg(feature = "music")]
    if crate::media::audio::is_music(path) {
        return Some(FileKind::Music);
    }
    let extension = path.extension()?.to_str()?.to_ascii_lowercase();
    VIDEO_EXTENSIONS
        .contains(&extension.as_str())
        .then_some(FileKind::Video)
}

/// The name patterns of every file a folder lists, by kind, for a file chooser's filters.
#[cfg_attr(
    not(target_os = "linux"),
    allow(dead_code, reason = "only the Linux file chooser takes filters yet")
)]
pub fn listed_patterns() -> Vec<(&'static str, Vec<String>)> {
    let patterns = |extensions: &[&str]| -> Vec<String> {
        extensions
            .iter()
            .flat_map(|e| [format!("*.{e}"), format!("*.{}", e.to_ascii_uppercase())])
            .collect()
    };
    let photos: Vec<&str> = PHOTO_FORMATS
        .iter()
        .flat_map(|format| format.extensions.iter().copied())
        .collect();
    let mut kinds = vec![("Photos", patterns(&photos))];
    #[cfg(feature = "books")]
    {
        let mut books = patterns(crate::media::books::EXTENSIONS);
        books.extend(patterns(&[ZIPPED_FB2]));
        kinds.push(("Books", books));
    }
    #[cfg(feature = "music")]
    kinds.push(("Music", patterns(crate::media::audio::EXTENSIONS)));
    kinds.push(("Video", patterns(VIDEO_EXTENSIONS)));
    kinds
}

/// Whether a folder lists this file: a photo, a book, music or a video.
pub fn is_listed(path: &Path) -> bool {
    kind_of(path).is_some()
}

/// Whether the path ends in the extension of a photo Medley reads.
pub fn is_photo(path: &Path) -> bool {
    extension_of(path)
        .as_deref()
        .and_then(photo_format)
        .is_some()
}

/// A length of time as "3:07" or "1:02:03".
pub fn clock_text(seconds: f64) -> String {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "seconds of a track or a video, made non-negative"
    )]
    let total = seconds.max(0.0) as u64;
    let (hours, minutes, seconds) = (total / 3600, total / 60 % 60, total % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

/// A moment as UTC date and time.
pub fn utc_text(time: std::time::SystemTime) -> Option<String> {
    let seconds = time.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
    let days = i64::try_from(seconds / 86_400).ok()?;
    let (year, month, day) = civil(days);
    let minutes = seconds % 86_400 / 60;
    Some(format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}",
        minutes / 60,
        minutes % 60
    ))
}

/// Year, month and day of a day count since 1970-01-01, in the proleptic Gregorian calendar.
fn civil(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted + 2) / 5 + 1;
    let month = if shifted < 10 {
        shifted + 3
    } else {
        shifted - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// A file's name as the window shows it.
pub fn label(path: &Path) -> String {
    displayable_os(path.file_name().unwrap_or(path.as_os_str())).into_owned()
}

/// A count with `mark` between its thousands: `1,234,567` or `1 234 567`.
pub fn grouped(n: u64, mark: char) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            out.push(mark);
        }
        out.push(digit);
    }
    out
}

/// A size as people read it.
pub fn size_text(bytes: u64) -> String {
    if bytes >= 1 << 20 {
        format!("{:.2} MiB", bytes as f64 / 1_048_576.0)
    } else {
        format!("{:.1} KiB", bytes as f64 / 1024.0)
    }
}

/// The extensions that name a file of the same type as `extension`: `.jpg` and `.jpeg` are one
/// type, and so are `.tif` and `.tiff`.
pub fn same_type(extension: &str) -> Vec<&str> {
    match extension {
        "jpg" | "jpeg" => vec!["jpg", "jpeg"],
        "tif" | "tiff" => vec!["tif", "tiff"],
        other => vec![other],
    }
}

/// Asks for the name of a new image file with the extension, starting at `initial`; `None` when
/// cancelled. A missing extension is added; another file type's extension is refused.
pub fn choose_new(extension: &str, initial: &Path) -> Result<Option<PathBuf>, String> {
    choose_new_kind(extension, "image", initial)
}

/// As `choose_new`, for a file of `kind`, such as "text", which the chooser's filter names.
pub fn choose_new_kind(
    extension: &str,
    kind: &str,
    initial: &Path,
) -> Result<Option<PathBuf>, String> {
    if cfg!(test) {
        return Err("The tests choose no file.".into());
    }
    let wanted = same_type(extension);
    let patterns = wanted
        .iter()
        .flat_map(|e| [format!("*.{e}"), format!("*.{}", e.to_ascii_uppercase())])
        .collect::<Vec<_>>()
        .join(" ");
    let title = format!("Save a new {} file", extension.to_ascii_uppercase());
    let filter = format!("{} {kind} | {patterns}", extension.to_ascii_uppercase());
    match crate::platform::chooser::choose_new(&title, initial, &filter)? {
        Some(chosen) => with_extension(&wanted, Path::new(&chosen)).map(Some),
        None => Ok(None),
    }
}

fn with_extension(wanted: &[&str], path: &Path) -> Result<PathBuf, String> {
    match path.extension().and_then(|e| e.to_str()) {
        None | Some("") => Ok(path.with_extension(wanted[0])),
        Some(ext) if wanted.iter().any(|w| ext.eq_ignore_ascii_case(w)) => Ok(path.to_path_buf()),
        Some(_) => Err(format!(
            "The new file is a {} file. Choose a name ending in .{}.",
            wanted[0].to_uppercase(),
            wanted[0]
        )),
    }
}

/// A name beside `source` that is free now: `photo-edited.jpg`, else `photo-edited-2.jpg` and
/// on. Only a suggestion; publishing still refuses a name taken meanwhile.
pub fn free_name(source: &Path, suffix: &str, extension: &str) -> PathBuf {
    let folder = source.parent().unwrap_or_else(|| Path::new(""));
    let stem = source
        .file_stem()
        .map_or_else(|| "photo".into(), |s| s.to_string_lossy().into_owned());
    let name = |n: u32| {
        if n == 1 {
            folder.join(format!("{stem}-{suffix}.{extension}"))
        } else {
            folder.join(format!("{stem}-{suffix}-{n}.{extension}"))
        }
    };
    // A name whose sidecar is left over would show that sidecar's tags.
    (1..100)
        .map(name)
        .find(|path| path.symlink_metadata().is_err() && !sidecar_taken(path))
        .unwrap_or_else(|| name(1))
}

/// The folder of the drafts, which only this account reads.
fn drafts() -> Option<PathBuf> {
    Some(
        base_folder(BaseFolder::Cache)?
            .join("medley")
            .join("drafts"),
    )
}

/// How the names of what a film is made of start, which nobody asked to keep.
pub const MAKING: &str = "making-";

/// Drops the drafts a day old or more whose names `start` so: those of a Medley that was ended
/// before it could.
pub fn drop_old_drafts(start: &str) {
    const DAY: std::time::Duration = std::time::Duration::from_secs(24 * 3600);
    let Some(entries) = drafts().and_then(|folder| std::fs::read_dir(folder).ok()) else {
        return;
    };
    for entry in entries.flatten() {
        let changed = entry.metadata().and_then(|meta| meta.modified());
        let age = changed.ok().and_then(|time| time.elapsed().ok());
        let named = entry.file_name().to_string_lossy().starts_with(start);
        if named && age.is_some_and(|age| age > DAY) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// Keeps `bytes` as a draft: a file Medley made that the person has not saved yet, in Medley's
/// own cache folder, which only this account reads; drafts a day old or more go first.
#[cfg_attr(
    not(feature = "books"),
    allow(dead_code, reason = "drafts open in the reader of books")
)]
pub fn write_draft(stem: &str, extension: &str, bytes: &[u8]) -> Result<PathBuf, String> {
    let folder = drafts().ok_or("There is no cache folder to keep the draft in.")?;
    owner::folder(&folder)?;
    drop_old_drafts("");
    let path = free_name_in(&folder, stem, extension);
    owner::replace(&path, bytes, owner::Flush::Synced)?;
    Ok(path)
}

/// Whether `path` is a draft kept by [`write_draft`].
#[cfg(all(test, feature = "books"))]
pub fn is_draft(path: &Path) -> bool {
    path.parent()
        .is_some_and(|folder| folder.ends_with("medley/drafts"))
}

/// A name in `folder` that is free now: `stem.extension`, else `stem-2.extension` and on.
pub fn free_name_in(folder: &Path, stem: &str, extension: &str) -> PathBuf {
    free_name_among(folder, stem, extension, |_| true)
}

/// `free_name_in` that also passes over the names `free` says no to, which other work was given
/// and has not written yet.
pub fn free_name_among(
    folder: &Path,
    stem: &str,
    extension: &str,
    free: impl Fn(&Path) -> bool,
) -> PathBuf {
    let name = |n: u32| {
        if n == 1 {
            folder.join(format!("{stem}.{extension}"))
        } else {
            folder.join(format!("{stem}-{n}.{extension}"))
        }
    };
    (1..=100_000)
        .map(name)
        .find(|path| free(path) && path.symlink_metadata().is_err() && !sidecar_taken(path))
        .unwrap_or_else(|| name(1))
}

/// Writes `bytes` as a new file at `path`. The source and any name already taken are refused;
/// nothing is ever replaced. Who else may read it follows the source, as far as the umask
/// allows; nobody else may write it; the owner always may, and nobody else when the source
/// cannot be read.
pub fn publish_copy(path: &Path, bytes: &[u8], source: &Path) -> Result<(), String> {
    publish_copy_with(path, source, |file| file.write_all(bytes))
}

/// How many files are being written.
static WRITING: AtomicUsize = AtomicUsize::new(0);

/// As long as it is there, a file the person asked for is being written, which Medley waits for
/// before it closes.
pub struct Writing(());

impl Writing {
    pub fn begin() -> Self {
        WRITING.fetch_add(1, Ordering::SeqCst);
        Self(())
    }

    /// Whether any file is being written.
    pub fn any() -> bool {
        WRITING.load(Ordering::SeqCst) > 0
    }
}

impl Drop for Writing {
    fn drop(&mut self) {
        WRITING.fetch_sub(1, Ordering::SeqCst);
    }
}

/// `publish_copy` for a file too large to hold: `write` fills the new file.
pub fn publish_copy_with(
    path: &Path,
    source: &Path,
    write: impl FnOnce(&mut File) -> io::Result<()>,
) -> Result<(), String> {
    let same = path == source
        || matches!((path.canonicalize(), source.canonicalize()), (Ok(a), Ok(b)) if a == b);
    if same {
        return Err("Medley never overwrites the original. Choose another name.".into());
    }
    let _writing = Writing::begin();
    #[cfg(unix)]
    let mode = {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(source).map_or(0, |info| info.permissions().mode())
    };
    #[cfg(not(unix))]
    let mode = 0;
    match fresh::new_file_granting(path, mode, write) {
        Ok(()) => Ok(()),
        Err(NewFileError::Taken(_)) => Err(
            "A file with that name already exists. Nothing was saved; choose another name.".into(),
        ),
        Err(error) => Err(error.to_string()),
    }
}

/// Puts `bytes` in place of the file at `path`, which Save over the original asks for: the new
/// file is written first beside it under a hidden name, then `trash` takes the original to the
/// desktop's trash, where it can be restored, and the new file takes its name in one step that
/// never replaces another file. The sidecar keeps the name, and with it the photo's tags. While
/// the trash refuses the original nothing changes; a later step that fails says where each file
/// is.
pub fn replace_via_trash(
    path: &Path,
    bytes: &[u8],
    trash: impl FnOnce(&Path) -> Result<(), String>,
) -> Result<(), String> {
    replace_via_trash_with(path, |file| file.write_all(bytes), trash)
}

/// The file at `path`, which Save may change: a link is no file of its own to replace, and a
/// file kept read-only stays as it is.
pub fn own_writable(path: &Path) -> Result<std::fs::Metadata, String> {
    let info = std::fs::symlink_metadata(path)
        .map_err(|e| format!("{} cannot be read: {e}", label(path)))?;
    if info.file_type().is_symlink() {
        return Err(format!(
            "{} is a link to another file, so it was not replaced.",
            label(path)
        ));
    }
    if info.permissions().readonly() {
        return Err(format!(
            "{} is read-only, so it was not replaced.",
            label(path)
        ));
    }
    Ok(info)
}

/// `replace_via_trash` for a file too large to hold: `write` fills the new file.
pub fn replace_via_trash_with(
    path: &Path,
    write: impl FnOnce(&mut File) -> io::Result<()>,
    trash: impl FnOnce(&Path) -> Result<(), String>,
) -> Result<(), String> {
    let info = own_writable(path)?;
    let _writing = Writing::begin();
    #[cfg(unix)]
    let mode = {
        use std::os::unix::fs::PermissionsExt;
        info.permissions().mode()
    };
    #[cfg(not(unix))]
    let mode = 0;
    // The start of the name tells whose it is; the whole of a long one would leave no room.
    let name: String = path
        .file_name()
        .ok_or("A file name is needed.")?
        .to_string_lossy()
        .chars()
        .take(50)
        .collect();
    let mut nonce = [0_u8; 8];
    getrandom::fill(&mut nonce).map_err(|e| e.to_string())?;
    let temporary = path.with_file_name(format!(
        ".{name}.medley-new-{:016x}",
        u64::from_le_bytes(nonce)
    ));
    if let Err(e) = fresh::new_file_granting(&temporary, mode, |file| {
        write(file)?;
        file.sync_all()
    }) {
        let _ = std::fs::remove_file(&temporary);
        return Err(format!(
            "The new file could not be written beside the original, so it stays as it was: {e}"
        ));
    }
    // Still being recorded, downloaded or edited: what was written is not all of it.
    let same = std::fs::symlink_metadata(path)
        .is_ok_and(|now| now.len() == info.len() && now.modified().ok() == info.modified().ok());
    if !same {
        let _ = std::fs::remove_file(&temporary);
        return Err(format!(
            "{} changed while it was being saved, so it stays as it is.",
            label(path)
        ));
    }
    if let Err(error) = trash(path) {
        let _ = std::fs::remove_file(&temporary);
        return Err(format!(
            "The original could not go to the trash, so it stays as it was: {error}"
        ));
    }
    let moved = rename_to(&temporary, path);
    // The new name is kept on disk before Medley says it is done.
    if let Some(folder) = path.parent() {
        let _ = File::open(folder).and_then(|folder| folder.sync_all());
    }
    // The name may be the new photo's already, when a link was made and the hidden name could
    // not be taken off; another file there is no such case.
    let same_file = || {
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            matches!(
                (std::fs::metadata(path), std::fs::metadata(&temporary)),
                (Ok(a), Ok(b)) if a.dev() == b.dev() && a.ino() == b.ino()
            )
        }
        #[cfg(not(unix))]
        false
    };
    match moved {
        Ok(()) => Ok(()),
        Err(error) if same_file() => Err(format!(
            "The file is saved under its name, but a hidden copy of it stays beside it, {}: \
             {error}",
            label(&temporary)
        )),
        Err(error) => Err(format!(
            "The original is in the trash, but the new file could not take its name ({error}); \
             it is {} in the same folder.",
            label(&temporary)
        )),
    }
}

/// The sidecar of a photo, where its tags and caption are kept: its whole name with `.xmp`
/// added, `photo.jpg.xmp`, as digiKam and darktable name it.
pub fn sidecar(photo: &Path) -> PathBuf {
    let mut name = photo.as_os_str().to_owned();
    name.push(".xmp");
    PathBuf::from(name)
}

/// Whether a photo's sidecar name is taken by a file of any kind.
pub fn sidecar_taken(photo: &Path) -> bool {
    sidecar(photo).symlink_metadata().is_ok()
}

/// Moves the sidecars of renamed photos along with them, by the rules the photos moved by: a
/// taken name is refused, never replaced. All go to temporary names first, so a swap or a shift
/// works, then each to its place; one that cannot is put back and named, and the rest go on. A
/// line naming what stayed behind, when something did.
pub fn follow_sidecars(done: &[(PathBuf, PathBuf)]) -> Option<String> {
    let mut nonce = [0_u8; 8];
    let tag = getrandom::fill(&mut nonce).map_or(0, |()| u64::from_le_bytes(nonce));
    let mut parked = Vec::new();
    let mut stayed = Vec::new();
    // A name another photo now has: a sidecar is never put back there.
    let taken: std::collections::HashSet<PathBuf> =
        done.iter().map(|(_, to)| sidecar(to)).collect();
    for (index, (from, to)) in done.iter().enumerate() {
        let (from, to) = (sidecar(from), sidecar(to));
        if !from.symlink_metadata().is_ok_and(|info| info.is_file()) {
            continue;
        }
        let temporary = from.with_file_name(format!(".medley-sidecar-{tag:016x}-{index}"));
        match rename_to(&from, &temporary) {
            Ok(()) => parked.push((temporary, from, to)),
            Err(_) => stayed.push(label(&from)),
        }
    }
    for (temporary, from, to) in parked {
        if rename_to(&temporary, &to).is_err() {
            // Back to the old name when no other photo has it now, else it keeps the temporary
            // one, which the line names.
            if !taken.contains(&from) && rename_to(&temporary, &from).is_ok() {
                stayed.push(label(&from));
            } else {
                stayed.push(label(&temporary));
            }
        }
    }
    (!stayed.is_empty()).then(|| {
        format!(
            "These sidecars, with the tags of photos that moved, stayed where they were: {}.",
            stayed.join(", ")
        )
    })
}

/// Gives the file a new name in its folder and returns the new path. The type stays (`.jpg` and
/// `.jpeg` count as one, and so do `.tif` and `.tiff`) and a name that is taken is refused.
pub fn rename_file(path: &Path, name: &str) -> Result<PathBuf, String> {
    let name = name.trim();
    if name.is_empty()
        || name == "."
        || name == ".."
        || name.contains(['/', '\\'])
        || name.chars().any(char::is_control)
    {
        return Err("Enter a file name without slashes.".into());
    }
    if name.len() > 255 {
        return Err("The name is too long.".into());
    }
    let renamed = path.with_file_name(name);
    let kind = |p: &Path| {
        let ext = p
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();
        match ext.as_str() {
            "jpeg" => "jpg".to_owned(),
            "tiff" => "tif".to_owned(),
            _ => ext,
        }
    };
    if kind(path) != kind(&renamed) {
        return Err(format!(
            "Keep the .{} extension so the file keeps its type.",
            kind(path)
        ));
    }
    if renamed == path {
        return Ok(renamed);
    }
    if sidecar_taken(&renamed) {
        return Err(format!(
            "{} is already there; it would give the photo another photo's tags.",
            label(&sidecar(&renamed))
        ));
    }
    rename_to(path, &renamed).map(|()| renamed)
}

/// Moves `from` to the free name `to` in the same file system; a taken name is refused.
fn rename_to(from: &Path, to: &Path) -> Result<(), String> {
    let taken = || format!("{} already exists.", label(to));
    // The kernel refuses a taken name in the same call (RENAME_NOREPLACE); where the file system
    // cannot, a hard link refuses it instead. With neither, nothing is renamed.
    match fresh::rename_new(from, to) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Err(taken()),
        // Another drive: the file is copied there as a new file, then the original goes.
        Err(e) if e.kind() == io::ErrorKind::CrossesDevices => copy_across(from, to),
        Err(e) if e.kind() == io::ErrorKind::Unsupported => match std::fs::hard_link(from, to) {
            Ok(()) => std::fs::remove_file(from)
                .map_err(|e| format!("The new name was added, but the old one stays: {e}")),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Err(taken()),
            Err(_) => Err(
                "This drive cannot rename a file without the risk of replacing another one.".into(),
            ),
        },
        Err(e) => Err(e.to_string()),
    }
}

/// Moves `from` to the free name `to` on another file system: a new file there receives the bytes,
/// the permissions and the times, then `from` is removed. A taken name is refused, never replaced,
/// and the original stays until its copy is complete.
///
/// Grants (CORE-55): the copy keeps the read, write and execute bits of the original but never a
/// set-user-ID, set-group-ID or sticky bit, which a move by name would have kept; the copy is
/// owned by this account, as a move by name across drives cannot keep another owner either.
fn copy_across(from: &Path, to: &Path) -> Result<(), String> {
    let (mut source, length) =
        regular(from, u64::MAX).map_err(|e| format!("{}: {e}", label(from)))?;
    let info = source.metadata().map_err(|e| e.to_string())?;
    let times = std::fs::FileTimes::new()
        .set_accessed(info.accessed().map_err(|e| e.to_string())?)
        .set_modified(info.modified().map_err(|e| e.to_string())?);
    #[cfg(unix)]
    let mode = {
        use std::os::unix::fs::PermissionsExt;
        std::fs::Permissions::from_mode(info.permissions().mode() & 0o777)
    };
    #[cfg(not(unix))]
    let mode = info.permissions();
    let copied = new_file(to, |file| {
        if io::copy(&mut source, file)? != length {
            return Err(io::Error::other("the file changed while it was copied"));
        }
        file.set_permissions(mode)?;
        file.set_times(times)?;
        file.sync_all()
    });
    match copied {
        Ok(()) => {}
        Err(NewFileError::Taken(_)) => return Err(format!("{} already exists.", label(to))),
        Err(error) => return Err(format!("{}: {error}", label(from))),
    }
    std::fs::remove_file(from).map_err(|e| {
        format!(
            "{} was copied to its new folder, but the original stays: {e}",
            label(from)
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_under_way_is_known_until_it_is_written_or_refused() {
        let folder = scratch_folder("under-way");
        let (new, source) = (folder.join("new.bin"), folder.join("source.bin"));
        std::fs::write(&source, "it").unwrap();
        publish_copy_with(&new, &source, |file| {
            assert!(Writing::any());
            file.write_all(b"copy")
        })
        .unwrap();
        replace_via_trash_with(
            &new,
            |file| file.write_all(b"other"),
            |path| {
                assert!(Writing::any());
                std::fs::remove_file(path).map_err(|e| e.to_string())
            },
        )
        .unwrap();
        assert_eq!(std::fs::read(&new).unwrap(), b"other");
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn sidecars_follow_their_photos_even_in_a_swap() -> Result<(), Box<dyn std::error::Error>> {
        let base = crate::files::scratch_folder("sidecars");
        let result = (|| -> Result<(), Box<dyn std::error::Error>> {
            let (a, b, c) = (base.join("a.jpg"), base.join("b.jpg"), base.join("c.jpg"));
            std::fs::write(sidecar(&a), b"of a")?;
            std::fs::write(sidecar(&b), b"of b")?;
            // The photos swapped names: their sidecars swap too.
            assert_eq!(
                follow_sidecars(&[(a.clone(), b.clone()), (b.clone(), a.clone())]),
                None
            );
            assert_eq!(std::fs::read(sidecar(&a))?, b"of b");
            assert_eq!(std::fs::read(sidecar(&b))?, b"of a");
            // A sidecar whose new name is taken stays, and is named; the rest go on.
            std::fs::write(sidecar(&c), b"of c")?;
            let d = base.join("d.jpg");
            let stayed = follow_sidecars(&[(a.clone(), c.clone()), (b.clone(), d.clone())]);
            assert!(stayed.is_some_and(|line| line.contains("a.jpg.xmp")));
            assert_eq!(std::fs::read(sidecar(&a))?, b"of b", "put back");
            assert_eq!(std::fs::read(sidecar(&d))?, b"of a");
            assert_eq!(std::fs::read(sidecar(&c))?, b"of c", "never replaced");
            // A name whose sidecar is left over is not free.
            std::fs::write(base.join("a-copy.jpg.xmp"), b"left over")?;
            assert_eq!(free_name(&a, "copy", "jpg"), base.join("a-copy-2.jpg"));
            let leftovers = std::fs::read_dir(&base)?
                .flatten()
                .filter(|e| e.file_name().to_string_lossy().starts_with(".medley"))
                .count();
            assert_eq!(leftovers, 0);
            Ok(())
        })();
        std::fs::remove_dir_all(&base)?;
        result
    }

    #[test]
    fn saving_over_the_original_trashes_it_first_and_takes_its_name() {
        let base = crate::files::scratch_folder("replace");
        std::fs::create_dir_all(base.join("trash")).unwrap();
        let photo = base.join("sea.jpg");
        std::fs::write(&photo, b"old").unwrap();
        let trash = |path: &Path| {
            std::fs::rename(path, base.join("trash").join(path.file_name().unwrap()))
                .map_err(|e| e.to_string())
        };
        replace_via_trash(&photo, b"new", trash).unwrap();
        assert_eq!(std::fs::read(&photo).unwrap(), b"new");
        assert_eq!(std::fs::read(base.join("trash/sea.jpg")).unwrap(), b"old");
        // A trash that refuses changes nothing and leaves no hidden file behind.
        let refused = replace_via_trash(&photo, b"newer", |_| Err("no trash".into()));
        assert!(refused.is_err());
        assert_eq!(std::fs::read(&photo).unwrap(), b"new");
        let names: Vec<_> = std::fs::read_dir(&base)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names.len(), 2, "the photo and the trash folder: {names:?}");
        std::fs::remove_dir_all(&base).unwrap();
    }
    #[cfg(unix)]
    #[test]
    fn a_small_text_is_read_and_a_pipe_is_refused_without_waiting() {
        let base = crate::files::scratch_folder("small");
        let text = base.join("text");
        std::fs::write(&text, "x".repeat(100)).unwrap();
        assert_eq!(read_small_text(&text, 10).map(|t| t.len()), Some(10));
        let pipe = base.join("pipe");
        let made = std::process::Command::new("mkfifo").arg(&pipe).status();
        if made.is_ok_and(|status| status.success()) {
            assert_eq!(read_small_text(&pipe, 10), None);
        }
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    #[cfg(unix)]
    fn a_copy_across_drives_keeps_mode_and_time_and_never_replaces()
    -> Result<(), Box<dyn std::error::Error>> {
        use std::os::unix::fs::PermissionsExt;
        let base = crate::files::scratch_folder("across");
        let result = (|| -> Result<(), Box<dyn std::error::Error>> {
            let source = base.join("photo.jpg");
            std::fs::write(&source, b"public photo")?;
            std::fs::set_permissions(&source, std::fs::Permissions::from_mode(0o4644))?;
            let then =
                std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000);
            std::fs::File::options()
                .write(true)
                .open(&source)?
                .set_modified(then)?;
            let taken = base.join("taken.jpg");
            std::fs::write(&taken, b"kept")?;
            assert!(copy_across(&source, &taken).is_err());
            assert_eq!(std::fs::read(&taken)?, b"kept");
            assert!(source.is_file(), "a refused copy keeps the original");
            let moved = base.join("moved.jpg");
            copy_across(&source, &moved)?;
            assert!(!source.exists());
            assert_eq!(std::fs::read(&moved)?, b"public photo");
            let info = std::fs::metadata(&moved)?;
            assert_eq!(
                info.permissions().mode() & 0o7777,
                0o644,
                "no set-user-ID bit"
            );
            assert_eq!(info.modified()?, then);
            Ok(())
        })();
        std::fs::remove_dir_all(&base)?;
        result
    }

    #[test]
    fn dates_follow_the_calendar() {
        assert_eq!(civil(0), (1970, 1, 1));
        assert_eq!(civil(19_723), (2024, 1, 1));
        assert_eq!(civil(19_782), (2024, 2, 29));
        assert_eq!(civil(-1), (1969, 12, 31));
        let moment = std::time::UNIX_EPOCH
            + std::time::Duration::from_secs(19_723 * 86_400 + 14 * 3600 + 3 * 60 + 59);
        assert_eq!(utc_text(moment).as_deref(), Some("2024-01-01 14:03"));
    }

    #[test]
    fn copies_never_replace_the_source_or_a_taken_name() -> Result<(), Box<dyn std::error::Error>> {
        let base = crate::files::scratch_folder("copies");
        let source = base.join("photo.jpg");
        std::fs::write(&source, b"public original")?;
        let result = (|| -> Result<(), Box<dyn std::error::Error>> {
            assert!(publish_copy(&source, b"edited", &source).is_err());
            let alias = base.join(".").join("photo.jpg");
            assert!(publish_copy(&alias, b"edited", &source).is_err());
            let free = free_name(&source, "edited", "jpg");
            assert_eq!(free, base.join("photo-edited.jpg"));
            publish_copy(&free, b"edited", &source)?;
            assert!(publish_copy(&free, b"again", &source).is_err());
            assert_eq!(std::fs::read(&free)?, b"edited");
            assert_eq!(
                free_name(&source, "edited", "jpg"),
                base.join("photo-edited-2.jpg")
            );
            assert_eq!(std::fs::read(&source)?, b"public original");
            #[cfg(unix)]
            {
                use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
                let mode = |p: &Path| std::fs::metadata(p).map(|m| m.permissions().mode() & 0o777);
                // What the umask lets a new file keep of 0666.
                let probe = base.join("probe");
                std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .mode(0o666)
                    .open(&probe)?;
                let allowed = mode(&probe)?;
                for (original, copy) in [
                    (0o644, 0o644),
                    (0o666, 0o644),
                    (0o777, 0o644),
                    (0o600, 0o600),
                    (0o755, 0o644),
                    (0o400, 0o600),
                ] {
                    let photo = base.join(format!("mode-{original:o}.jpg"));
                    std::fs::write(&photo, b"photo")?;
                    std::fs::set_permissions(&photo, std::fs::Permissions::from_mode(original))?;
                    let saved = base.join(format!("mode-{original:o}-copy.jpg"));
                    publish_copy(&saved, b"edited", &photo)?;
                    assert_eq!(mode(&saved)?, copy & allowed, "a copy of {original:o}");
                }
            }
            assert_eq!(
                with_extension(&same_type("jpg"), Path::new("/a/out"))?,
                Path::new("/a/out.jpg")
            );
            assert!(with_extension(&same_type("jpg"), Path::new("/a/out.png")).is_err());
            assert_eq!(
                with_extension(&same_type("tif"), Path::new("/a/out.TIFF"))?,
                Path::new("/a/out.TIFF")
            );
            Ok(())
        })();
        std::fs::remove_dir_all(&base)?;
        result
    }
    #[test]
    fn rename_keeps_the_folder_and_type_and_refuses_taken_names()
    -> Result<(), Box<dyn std::error::Error>> {
        let base = crate::files::scratch_folder("rename");
        let first = base.join("first.jpg");
        let second = base.join("second.jpg");
        std::fs::write(&first, b"one")?;
        std::fs::write(&second, b"two")?;
        let result = (|| -> Result<(), Box<dyn std::error::Error>> {
            assert!(rename_file(&first, "second.jpg").is_err());
            assert_eq!(std::fs::read(&second)?, b"two");
            for bad in ["", "../out.jpg", "a/b.jpg", "first.png", "first"] {
                assert!(rename_file(&first, bad).is_err(), "{bad} must be refused");
            }
            let renamed = rename_file(&first, " holiday.JPEG ")?;
            assert_eq!(renamed, base.join("holiday.JPEG"));
            assert!(!first.exists());
            assert_eq!(std::fs::read(&renamed)?, b"one");
            Ok(())
        })();
        std::fs::remove_dir_all(&base)?;
        result
    }
}
