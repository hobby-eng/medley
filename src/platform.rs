//! System features behind one small interface each: the file chooser, the programs that open a
//! photo, a hex editor, the file manager, the trash, Send to and the desktop background. Linux has a backend
//! for each; on another system the backend offers what it has, `features` says which, and the
//! window hides the menu rows of the rest. The clipboard (`clipboard`) works on every system.
use std::path::{Path, PathBuf};

#[path = "platform/clipboard.rs"]
pub mod clipboard;

#[cfg(target_os = "linux")]
#[path = "platform/linux.rs"]
mod system;
#[cfg(not(target_os = "linux"))]
#[path = "platform/other.rs"]
mod system;

/// Stops the system programs run for a file (Poppler's, DjVuLibre's, unrar, FFmpeg's) and
/// starts none while `held`, as while StegoCode is open.
#[cfg_attr(
    not(feature = "stegocode"),
    allow(dead_code, reason = "only StegoCode holds them")
)]
pub fn hold_tools(held: bool) {
    system::hold_tools(held);
}

/// Medley run again with `arguments` for one piece of work on a file from anywhere, such as a
/// font's sheet: in a process of its own with little time and memory, so that a file made to
/// make a reader work without end costs that process only; what it writes comes back.
pub fn helper(arguments: &[&std::ffi::OsStr]) -> Result<Vec<u8>, String> {
    system::helper(arguments)
}

/// Whether the system programs run for a file are held now.
pub fn tools_held() -> bool {
    system::tools_held()
}

/// The name the desktop knows Medley by: its windows carry it, and its entry and icon have it.
pub const APP_ID: &str = "medley";

/// Which system features this build offers on this system.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Features {
    pub chooser: bool,
    pub open_with: bool,
    pub reveal: bool,
    pub trash: bool,
    pub send: bool,
    pub background: bool,
    /// A hex editor is installed.
    pub hex: bool,
    /// A web page can be opened in the browser.
    pub web: bool,
    /// The desktop's print dialog can be asked for.
    pub print: bool,
    /// Scanners can be asked for pages.
    pub scanner: bool,
    /// The program that opens each photo type can be read and set.
    pub associations: bool,
}

/// The features of this system.
pub fn features() -> Features {
    system::features()
}

/// The memory a program can still have without another being pushed out, in bytes, where the
/// system says it.
#[cfg_attr(not(feature = "subject"), allow(dead_code))]
pub fn free_memory() -> Option<u64> {
    let said = std::fs::read_to_string("/proc/meminfo").ok()?;
    memory_in(&said)
}

/// The memory available as Linux's `/proc/meminfo` says it, which counts in KiB.
#[cfg_attr(not(feature = "subject"), allow(dead_code))]
fn memory_in(said: &str) -> Option<u64> {
    let line = said
        .lines()
        .find_map(|line| line.strip_prefix("MemAvailable:"))?;
    let kib: u64 = line.trim().strip_suffix("kB")?.trim().parse().ok()?;
    kib.checked_mul(1024)
}

/// A program the desktop offers for a file type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct App {
    /// The name the program gives itself.
    pub name: String,
    /// The file that describes it to the desktop, such as a `.desktop` file.
    pub file: PathBuf,
}

/// A place Send to hands photos to: a program, a phone or a folder found on this computer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    /// What the menu shows.
    pub name: String,
    pub(crate) way: system::share::Way,
}

/// The person's language, as two or three lowercase letters such as `ru`, from the locale the
/// system gives programs; English when it names none.
#[cfg_attr(
    not(all(feature = "books", any(feature = "network", feature = "translate"))),
    allow(dead_code)
)]
pub fn user_language() -> String {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .filter_map(|name| std::env::var(name).ok())
        .find_map(|locale| language_of(&locale))
        .unwrap_or_else(|| "en".to_owned())
}

/// The language part of a code such as `en-GB`, `pt_BR` or `zh-Hans`, lowercase.
#[cfg_attr(not(any(feature = "books", feature = "translate")), allow(dead_code))]
pub fn primary_language(code: &str) -> String {
    code.split(['-', '_'])
        .next()
        .unwrap_or(code)
        .to_ascii_lowercase()
}

/// The language a locale such as `ru_RU.UTF-8` names, if it names one.
#[cfg_attr(
    not(all(feature = "books", any(feature = "network", feature = "translate"))),
    allow(dead_code)
)]
fn language_of(locale: &str) -> Option<String> {
    let code: String = locale
        .chars()
        .take_while(char::is_ascii_alphabetic)
        .collect::<String>()
        .to_ascii_lowercase();
    (matches!(code.len(), 2 | 3) && code != "c").then_some(code)
}

/// A kind of file Medley opens, as File associations offers it: its name, its file name
/// extensions, their MIME types once each, and whether it is ticked at first.
#[cfg_attr(
    not(any(target_os = "linux", windows)),
    allow(dead_code, reason = "File associations has no backend here yet")
)]
pub struct Openable {
    pub name: &'static str,
    #[cfg_attr(
        not(windows),
        allow(
            dead_code,
            reason = "Windows keys the kinds of file by their extensions"
        )
    )]
    pub extensions: Vec<&'static str>,
    #[cfg_attr(
        windows,
        allow(dead_code, reason = "Linux keys the kinds of file by their MIME types")
    )]
    pub types: Vec<&'static str>,
    pub ticked: bool,
}

/// Every kind of file Medley opens, in the order File associations lists them: each photo
/// format, then books and music where this Medley reads them; books and music start unticked,
/// as a reader or a player of the person's own keeps them.
#[cfg_attr(
    not(any(target_os = "linux", windows)),
    allow(dead_code, reason = "File associations has no backend here yet")
)]
pub fn openables() -> Vec<Openable> {
    let mut kinds: Vec<Openable> = crate::files::PHOTO_FORMATS
        .iter()
        .map(|format| Openable {
            name: format.name,
            extensions: format.extensions.to_vec(),
            types: once_each(format.types.iter().copied()),
            ticked: format.ticked_first,
        })
        .collect();
    // `also` holds the types the desktop finds by a file's contents rather than its name.
    let mut group =
        |name: &'static str, extensions: &'static [&'static str], also: &[&'static str]| {
            kinds.push(Openable {
                name,
                extensions: extensions.to_vec(),
                types: once_each(
                    extensions
                        .iter()
                        .filter_map(|extension| mime(Path::new(&format!("file.{extension}"))))
                        .chain(also.iter().copied()),
                ),
                ticked: false,
            });
        };
    #[cfg(feature = "books")]
    group("Books", crate::media::books::EXTENSIONS, &[]);
    #[cfg(feature = "music")]
    group(
        "Music",
        crate::media::audio::EXTENSIONS,
        &["audio/x-vorbis+ogg", "audio/x-flac+ogg"],
    );
    let _ = &mut group;
    kinds
}

/// The values once each, in their first order.
#[cfg_attr(
    not(any(target_os = "linux", windows)),
    allow(dead_code, reason = "File associations has no backend here yet")
)]
fn once_each(values: impl Iterator<Item = &'static str>) -> Vec<&'static str> {
    let mut kept = Vec::new();
    for value in values {
        if !kept.contains(&value) {
            kept.push(value);
        }
    }
    kept
}

/// The MIME type of a listed file, from its name: photos, books, music and video.
pub fn mime(path: &Path) -> Option<&'static str> {
    let extension = crate::files::extension_of(path)?;
    if let Some(format) = crate::files::photo_format(&extension) {
        return format.type_of(&extension);
    }
    Some(match extension.as_str() {
        crate::files::ZIPPED_FB2 => "application/x-zip-compressed-fb2",
        "epub" => "application/epub+zip",
        "fb2" => "application/x-fictionbook+xml",
        "pdf" => "application/pdf",
        "djvu" | "djv" => "image/vnd.djvu",
        "cbz" => "application/vnd.comicbook+zip",
        "cbr" => "application/vnd.comicbook-rar",
        "mp3" => "audio/mpeg",
        "m4a" => "audio/mp4",
        "aac" => "audio/aac",
        "flac" => "audio/flac",
        "ogg" | "oga" => "audio/ogg",
        "wav" => "audio/x-wav",
        "aif" | "aiff" => "audio/x-aiff",
        "mp4" | "m4v" => "video/mp4",
        "mov" => "video/quicktime",
        "mkv" => "video/x-matroska",
        "webm" => "video/webm",
        "avi" => "video/x-msvideo",
        "mpg" | "mpeg" => "video/mpeg",
        "wmv" => "video/x-ms-wmv",
        "3gp" => "video/3gpp",
        "mts" | "m2ts" => "video/mp2t",
        "ogv" => "video/ogg",
        _ => return None,
    })
}

/// The file chooser: `choose` for photos and folders by role, `choose_new` for a new file's name,
/// and `any_open`, which StegoCode checks before it opens.
pub mod chooser {
    #[cfg(feature = "stegocode")]
    pub use super::system::chooser::any_open;
    pub use super::system::chooser::{choose, choose_new};
}

/// Where drives and shares are mounted, so that a walk through folders can pass them over.
pub mod mounts {
    #[cfg(feature = "medical")]
    pub use super::system::mounts::discs;
    pub use super::system::mounts::points;
}

/// The programs that open a photo, and the file manager.
pub mod desktop {
    pub use super::system::desktop::{apps_for, hex_editor, launch, open_web, show_in_folder};
    // The book reader's look-ups in the browser.
    #[cfg(all(feature = "network", feature = "books"))]
    pub use super::system::desktop::{look_up_web, search_web, translate_web};
}

/// The system's fonts, for text drawn on a photo.
pub mod fonts {
    #[cfg(all(feature = "ocr", feature = "translate"))]
    pub use super::system::fonts::for_language;
    pub use super::system::fonts::{face, families, ready, sans, usual_family};
}

/// File associations: the program that opens each photo type, and Medley as that program.
pub mod associations {
    pub use super::system::associations::{
        ENTRY, default_for, describe, earlier, entry_current, entry_program, make_default, name_of,
        put_back, rows,
    };
}

/// Scanners: the ones found, what each offers, and pages from the glass or the feeder.
pub mod scanner {
    pub use super::system::scanner::{Mode, Scanner, options, scan, scan_feeder, scanners};
}

/// The desktop's print dialog, which prints a PDF Medley writes.
pub mod print {
    pub use super::system::print::{lp, print, printers};

    /// Why the desktop's print dialog did not print.
    #[cfg_attr(
        not(target_os = "linux"),
        allow(dead_code, reason = "only Linux has a print dialog yet")
    )]
    pub enum Refused {
        /// The dialog is not there or would not open: Medley asks itself and CUPS prints.
        NoDialog(String),
        /// Printing failed after the dialog.
        Failed(String),
    }
}

/// The trash, from where files can be restored.
pub mod trash {
    pub use super::system::trash::trash;
}

/// Send to: the targets found on this computer, and handing photos to one.
pub mod send {
    pub use super::system::share::{MAX_PHOTOS, send, targets};
}

/// Sound out: a helper that plays the samples Medley decodes.
#[cfg(feature = "music")]
pub mod audio {
    pub use super::system::audio::{open, open_buffered};
}

/// Keys of the person's own in the system keyring, such as a translation service's.
#[cfg(all(feature = "network", any(feature = "translate", feature = "ai-chat")))]
pub mod secrets {
    pub use super::system::secrets::{clear, lookup, store};
}

/// Read aloud, for the book reader.
#[cfg(feature = "books")]
pub mod speech {
    pub use super::system::speech::{Speech, Voice, available, voices};
}

/// Book pages that need a system program: PDF, DjVu and RAR comic archives.
#[cfg(feature = "books")]
pub mod books {
    pub use super::system::books::{
        djvu_page, djvu_pages, pdf_info, pdf_page, pdf_page_at, rar_file, rar_names,
    };
}

/// What a video says about itself and a frame of it, through FFmpeg's tools where installed.
pub mod video {
    #[cfg(feature = "medical")]
    pub use super::system::video::film;
    pub use super::system::video::{
        can_play, frame, has_cover, play, probe, shape, snapshot, still, turned,
    };

    /// A video playing through FFmpeg: its frames on one pipe and its sound on another, each
    /// sent as it falls due. Dropping it stops both.
    pub struct Playing {
        pub frames: std::process::Child,
        pub sound: Option<std::process::Child>,
    }

    impl Drop for Playing {
        fn drop(&mut self) {
            for child in std::iter::once(&mut self.frames).chain(self.sound.as_mut()) {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
    }

    /// A video's frame, or why there is none.
    #[cfg_attr(
        not(target_os = "linux"),
        allow(dead_code, reason = "only Linux runs FFmpeg yet")
    )]
    pub enum Frame {
        Png(Vec<u8>),
        /// FFmpeg is not installed, or the video gives no frame: asking again gives none.
        None,
        /// FFmpeg was stopped for StegoCode or ran out of time: a later try may give one.
        Later,
    }
}

/// The desktop background.
pub mod background {
    pub use super::system::background::set;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_free_memory_is_read_from_what_linux_says() {
        let said = "MemTotal:       15911068 kB\nMemFree:  1 kB\nMemAvailable:    6291456 kB\n";
        assert_eq!(memory_in(said), Some(6 << 30));
        assert_eq!(memory_in("MemTotal: 1 kB\n"), None);
        assert_eq!(memory_in("MemAvailable: much kB\n"), None);
    }

    #[test]
    fn a_locale_names_its_language() {
        assert_eq!(language_of("ru_RU.UTF-8").as_deref(), Some("ru"));
        assert_eq!(language_of("de").as_deref(), Some("de"));
        assert_eq!(language_of("C.UTF-8"), None);
        assert_eq!(language_of("POSIX"), None);
        assert_eq!(language_of(""), None);
    }

    #[test]
    fn types_follow_the_file_name() {
        assert_eq!(mime(Path::new("/p/a.JPG")), Some("image/jpeg"));
        assert_eq!(mime(Path::new("/p/a.tiff")), Some("image/tiff"));
        assert_eq!(mime(Path::new("/p/a.txt")), None);
        assert_eq!(mime(Path::new("/p/noextension")), None);
    }
}
