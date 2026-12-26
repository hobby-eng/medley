//! A system without a backend yet (Windows and macOS for now): no feature is offered, the window
//! hides their menu rows, and a call that comes anyway says that the feature is missing here.
//! Windows and macOS backends come later.
use super::{App, Features, Target};
use std::path::{Path, PathBuf};

/// What every missing feature says.
const MISSING: &str = "This feature is not available on this system yet.";

/// No feature has a backend here, apart from File associations on Windows.
pub fn features() -> Features {
    Features {
        associations: cfg!(windows),
        ..Features::default()
    }
}

pub mod chooser {
    use super::MISSING;
    use std::path::Path;

    /// No chooser is ever open here.
    #[cfg(feature = "stegocode")]
    pub fn any_open() -> bool {
        false
    }

    pub fn choose(_role: i32, _operation: i32) -> Result<Vec<String>, String> {
        Err(MISSING.into())
    }

    pub fn choose_new(
        _title: &str,
        _initial: &Path,
        _filter: &str,
    ) -> Result<Option<String>, String> {
        Err(MISSING.into())
    }
}

pub mod mounts {
    /// No table of mounts is read here.
    pub fn points() -> std::collections::HashSet<std::path::PathBuf> {
        std::collections::HashSet::new()
    }

    /// Where discs, sticks and other drives put in are found: the lettered drives of Windows,
    /// the volumes of macOS.
    #[cfg(feature = "medical")]
    pub fn discs() -> Vec<std::path::PathBuf> {
        if cfg!(windows) {
            return ('D'..='Z')
                .map(|letter| std::path::PathBuf::from(format!("{letter}:\\")))
                .filter(|drive| drive.is_dir())
                .collect();
        }
        let mut discs: Vec<std::path::PathBuf> = std::fs::read_dir("/Volumes")
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .collect();
        discs.sort();
        discs
    }
}

pub mod desktop {
    use super::{App, MISSING, Path};

    pub fn apps_for(_mime: &str) -> Vec<App> {
        Vec::new()
    }

    /// No hex editor is looked for here yet.
    pub fn hex_editor() -> Option<App> {
        None
    }

    pub fn launch(_app: &App, _photo: &Path) -> Result<(), String> {
        Err(MISSING.into())
    }

    pub fn show_in_folder(_photo: &Path) -> Result<(), String> {
        Err(MISSING.into())
    }

    pub fn open_web(_address: &str) -> Result<(), String> {
        Err(MISSING.into())
    }

    #[cfg(feature = "network")]
    #[cfg_attr(not(feature = "books"), allow(dead_code))]
    pub fn search_web(_text: &str) -> Result<(), String> {
        Err(MISSING.into())
    }

    #[cfg(feature = "network")]
    #[cfg_attr(not(feature = "books"), allow(dead_code))]
    pub fn translate_web(_text: &str, _to: &str) -> Result<(), String> {
        Err(MISSING.into())
    }

    #[cfg(feature = "network")]
    #[cfg_attr(not(feature = "books"), allow(dead_code))]
    pub fn look_up_web(_words: &str, _language: &str) -> Result<(), String> {
        Err(MISSING.into())
    }
}

#[cfg(all(feature = "network", any(feature = "translate", feature = "ai-chat")))]
pub mod secrets {
    const MISSING: &str = "Medley reaches the system keyring on Linux only, so far.";

    pub fn store(_service: &str, _label: &str, _key: &str) -> Result<(), String> {
        Err(MISSING.into())
    }

    pub fn lookup(_service: &str) -> Result<Option<String>, String> {
        Err(MISSING.into())
    }

    pub fn clear(_service: &str) -> Result<(), String> {
        Err(MISSING.into())
    }
}

#[cfg(feature = "books")]
pub mod speech {
    use super::MISSING;

    pub fn available() -> bool {
        false
    }

    /// No speech here.
    pub struct Speech;

    /// A voice, as the Linux backend names one.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct Voice {
        pub module: String,
        pub name: String,
        pub language: String,
    }

    pub fn voices(_language: &str) -> Vec<Voice> {
        Vec::new()
    }

    impl Speech {
        pub fn start(
            _text: &str,
            _voice: Option<&Voice>,
            _rate: i32,
            _language: Option<&str>,
        ) -> Result<Self, String> {
            Err(MISSING.into())
        }

        pub fn ended(&self) -> Option<Result<(), String>> {
            Some(Ok(()))
        }

        pub fn stop(&self) {}
    }
}

pub mod trash {
    use super::{MISSING, Path};

    pub fn trash(_path: &Path) -> Result<(), String> {
        Err(MISSING.into())
    }
}

pub mod share {
    use super::{MISSING, PathBuf, Target};

    /// No target exists here, so no way to one either.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub enum Way {}

    /// The most photos one Send to hands over.
    pub const MAX_PHOTOS: usize = 200;

    pub fn targets() -> Vec<Target> {
        Vec::new()
    }

    pub fn send(_target: &Target, _photos: &[PathBuf]) -> Result<String, String> {
        Err(MISSING.into())
    }
}

pub mod background {
    use super::{MISSING, Path, PathBuf};

    pub fn set(_photo: &Path) -> Result<PathBuf, String> {
        Err(MISSING.into())
    }
}

pub mod print {
    use super::MISSING;

    pub fn print(
        _title: &str,
        _make: impl FnOnce(crate::media::pdf::Page) -> Option<Vec<u8>>,
    ) -> Result<String, crate::platform::print::Refused> {
        Err(crate::platform::print::Refused::Failed(MISSING.into()))
    }

    pub fn printers() -> Result<Vec<String>, String> {
        Err(MISSING.into())
    }

    pub fn lp(_printer: &str, _copies: u32, _title: &str, _pdf: Vec<u8>) -> Result<String, String> {
        Err(MISSING.into())
    }
}

pub mod fonts {
    use super::MISSING;

    pub fn sans() -> Result<std::sync::Arc<Vec<u8>>, String> {
        Err(MISSING.into())
    }

    /// No font is chosen by language here.
    #[cfg_attr(not(all(feature = "ocr", feature = "translate")), allow(dead_code))]
    pub fn for_language(_language: &str) -> Option<(std::sync::Arc<Vec<u8>>, u32)> {
        None
    }

    /// There is no list to read here.
    pub fn ready() -> bool {
        true
    }

    /// No usual family is named here.
    pub fn usual_family() -> Option<&'static str> {
        None
    }

    /// No family is listed here: text is drawn in the watermark's font.
    pub fn families() -> &'static [(String, Vec<()>)] {
        &[]
    }

    pub fn face(
        _family: &str,
        bold: bool,
        italic: bool,
    ) -> Result<(std::sync::Arc<Vec<u8>>, bool, bool), String> {
        // The watermark's font is bold already.
        let _ = bold;
        Ok((sans()?, false, italic))
    }
}

pub mod scanner {
    use super::MISSING;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::AtomicBool;

    /// A scanner, as the Linux backend names one.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct Scanner {
        pub id: String,
        pub name: String,
    }

    /// How a page is scanned.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Mode {
        Colour,
        Grey,
        Lineart,
    }

    /// What a scanner offers; nothing here.
    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    pub struct Options {
        pub modes: Vec<String>,
        pub sources: Vec<String>,
    }

    impl Options {
        pub fn mode(&self, _mode: Mode) -> Option<&str> {
            None
        }

        pub fn flatbed(&self) -> Option<&str> {
            None
        }

        pub fn feeder(&self, _both_sides: bool) -> Option<&str> {
            None
        }
    }

    pub fn scanners() -> Result<Vec<Scanner>, String> {
        Err(MISSING.into())
    }

    pub fn options(_id: &str) -> Result<Options, String> {
        Err(MISSING.into())
    }

    pub fn scan(
        _id: &str,
        _resolution: u32,
        _mode: Option<&str>,
        _flatbed: Option<&str>,
        _stop: &AtomicBool,
    ) -> Result<Vec<u8>, String> {
        Err(MISSING.into())
    }

    pub fn scan_feeder(
        _id: &str,
        _resolution: u32,
        _mode: Option<&str>,
        _source: &str,
        _folder: &Path,
        _stop: &AtomicBool,
    ) -> Result<(Vec<PathBuf>, Option<String>), String> {
        Err(MISSING.into())
    }
}

/// File associations on Windows, which lets no program set itself as the default: Medley adds
/// itself among the programs for the kinds of file it opens, for this account (its ProgID,
/// `Medley.File`, and its capabilities, through `reg.exe` under HKEY_CURRENT_USER), and then
/// opens Settings → Default apps on its own page, where the person chooses.
#[cfg(windows)]
pub mod associations {
    use std::process::{Command, Stdio};

    pub const ENTRY: &str = "Medley.File";
    const CAPABILITIES: &str = r"Software\Medley\Capabilities";

    /// Each kind of file Medley opens, keyed by its extensions here; Windows knows a file by
    /// its last extension only, so one of two parts, as `nii.gz`, is left out.
    pub fn rows() -> Vec<(&'static str, Vec<&'static str>, bool)> {
        crate::platform::openables()
            .into_iter()
            .map(|kind| {
                let single = kind
                    .extensions
                    .into_iter()
                    .filter(|e| !e.contains('.'))
                    .collect();
                (kind.name, single, kind.ticked)
            })
            .collect()
    }

    /// `reg.exe` by its full path.
    fn reg() -> Option<std::path::PathBuf> {
        let root = std::env::var_os("SystemRoot")?;
        let path = std::path::Path::new(&root).join(r"System32\reg.exe");
        path.is_file().then_some(path)
    }

    fn run(arguments: &[&str]) -> Result<String, String> {
        let program = reg().ok_or("reg.exe was not found.")?;
        let output = Command::new(program)
            .args(arguments)
            .stdin(Stdio::null())
            .output()
            .map_err(|e| e.to_string())?;
        if output.status.success() {
            Ok(String::from_utf8_lossy(&output.stdout).into_owned())
        } else {
            Err(format!(
                "The registry could not be changed: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            ))
        }
    }

    /// The program the person chose for the extension, by its ProgID; Medley's as `ENTRY`.
    /// Newer Windows keeps the choice under `UserChoiceLatest`, earlier ones under `UserChoice`.
    pub fn default_for(extension: &str) -> Option<String> {
        ["UserChoiceLatest", "UserChoice"].iter().find_map(|kept| {
            let key = format!(
                r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.{extension}\{kept}"
            );
            let said = run(&["query", &key, "/v", "ProgId"]).ok()?;
            said.lines()
                .find_map(|line| line.trim().strip_prefix("ProgId"))
                .and_then(|rest| rest.trim().strip_prefix("REG_SZ"))
                .map(|id| id.trim().to_owned())
                .filter(|id| !id.is_empty())
        })
    }

    /// Nothing to write at start: Medley adds itself when asked to.
    pub fn describe() -> Result<(), String> {
        Ok(())
    }

    pub fn name_of(id: &str) -> String {
        if id == ENTRY {
            "Medley".into()
        } else {
            id.to_owned()
        }
    }

    pub fn earlier() -> Vec<(String, String)> {
        Vec::new()
    }

    /// Adds Medley among the programs for the extensions given, then opens Settings on Medley's
    /// page, where Windows lets the person choose it.
    pub fn make_default(extensions: &[&str]) -> Result<usize, String> {
        let program = std::env::current_exe().map_err(|e| e.to_string())?;
        let program = program
            .to_str()
            .ok_or("Medley's path cannot be written in the registry.")?;
        let class = format!(r"HKCU\Software\Classes\{ENTRY}");
        let open = format!(r"{class}\shell\open\command");
        let command = format!("\"{program}\" \"%1\"");
        run(&["add", &class, "/ve", "/d", "Medley file", "/f"])?;
        run(&["add", &open, "/ve", "/d", &command, "/f"])?;
        let icon = format!(r"{class}\DefaultIcon");
        run(&["add", &icon, "/ve", "/d", &format!("\"{program}\",0"), "/f"])?;
        let capabilities = format!(r"HKCU\{CAPABILITIES}");
        run(&[
            "add",
            &capabilities,
            "/v",
            "ApplicationName",
            "/d",
            "Medley",
            "/f",
        ])?;
        run(&[
            "add",
            &capabilities,
            "/v",
            "ApplicationDescription",
            "/d",
            "View, edit and organize photos",
            "/f",
        ])?;
        let kinds = format!(r"{capabilities}\FileAssociations");
        for extension in extensions {
            let dotted = format!(".{extension}");
            run(&["add", &kinds, "/v", &dotted, "/d", ENTRY, "/f"])?;
            let with = format!(r"HKCU\Software\Classes\{dotted}\OpenWithProgids");
            run(&["add", &with, "/v", ENTRY, "/t", "REG_NONE", "/f"])?;
        }
        run(&[
            "add",
            r"HKCU\Software\RegisteredApplications",
            "/v",
            "Medley",
            "/d",
            CAPABILITIES,
            "/f",
        ])?;
        let settings = std::env::var_os("SystemRoot")
            .map(|root| std::path::Path::new(&root).join("explorer.exe"))
            .ok_or("Settings could not be opened.")?;
        Command::new(settings)
            .arg("ms-settings:defaultapps?registeredAppUser=Medley")
            .stdin(Stdio::null())
            .spawn()
            .map_err(|e| e.to_string())?;
        Err(
            "Medley is now among the programs for these files; Windows lets you choose it in \
             Settings → Default apps, which opens now."
                .into(),
        )
    }

    pub fn put_back() -> Result<(usize, usize), String> {
        Err("Windows sets the programs in Settings → Default apps.".into())
    }

    pub fn entry_current() -> bool {
        true
    }

    pub fn entry_program() -> Option<String> {
        None
    }
}

#[cfg(not(windows))]
pub mod associations {
    use super::MISSING;

    pub const ENTRY: &str = "medley.desktop";
    pub fn rows() -> Vec<(&'static str, Vec<&'static str>, bool)> {
        Vec::new()
    }

    pub fn default_for(_mime: &str) -> Option<String> {
        None
    }

    /// Nothing to write here: the window's own icon is what the system shows.
    pub fn describe() -> Result<(), String> {
        Ok(())
    }

    pub fn name_of(id: &str) -> String {
        id.to_owned()
    }

    pub fn earlier() -> Vec<(String, String)> {
        Vec::new()
    }

    pub fn make_default(_types: &[&str]) -> Result<usize, String> {
        Err(MISSING.into())
    }

    pub fn put_back() -> Result<(usize, usize), String> {
        Err(MISSING.into())
    }

    pub fn entry_current() -> bool {
        false
    }

    pub fn entry_program() -> Option<String> {
        None
    }
}

#[cfg(feature = "music")]
pub mod audio {
    use super::MISSING;

    pub fn open(_rate: u32, _channels: u16) -> Result<std::process::Child, String> {
        Err(MISSING.into())
    }

    pub fn open_buffered(
        _rate: u32,
        _channels: u16,
        _quick: bool,
    ) -> Result<std::process::Child, String> {
        Err(MISSING.into())
    }
}

#[cfg(feature = "books")]
pub mod books {
    use super::MISSING;
    use std::path::Path;

    pub fn pdf_info(_path: &Path) -> Result<crate::media::books::PdfInfo, String> {
        Err(MISSING.into())
    }

    pub fn pdf_page(_path: &Path, _page: usize, _width: u32) -> Result<Vec<u8>, String> {
        Err(MISSING.into())
    }

    pub fn pdf_page_at(_path: &Path, _page: usize, _dpi: u32) -> Result<Vec<u8>, String> {
        Err(MISSING.into())
    }

    pub fn djvu_pages(_path: &Path) -> Result<usize, String> {
        Err(MISSING.into())
    }

    pub fn djvu_page(_path: &Path, _page: usize, _width: u32) -> Result<Vec<u8>, String> {
        Err(MISSING.into())
    }

    pub fn rar_names(_path: &Path) -> Result<Vec<String>, String> {
        Err(MISSING.into())
    }

    pub fn rar_file(_path: &Path, _name: &str) -> Result<Vec<u8>, String> {
        Err(MISSING.into())
    }
}

/// No FFmpeg is looked for here yet: a video's facts come from its container alone.
pub mod video {
    use std::path::Path;

    pub fn probe(_path: &Path) -> Option<String> {
        None
    }

    pub fn frame(_path: &Path, _width: u32) -> crate::platform::video::Frame {
        crate::platform::video::Frame::None
    }

    pub fn can_play() -> bool {
        false
    }

    pub fn shape(_path: &Path) -> Option<(u32, u32)> {
        None
    }

    pub fn play(
        _path: &Path,
        _from: f64,
        _size: (u32, u32),
        _sound: bool,
        _speed: f64,
    ) -> Result<crate::platform::video::Playing, String> {
        Err("Medley plays videos through FFmpeg on Linux only, so far.".into())
    }

    pub fn snapshot(_path: &Path, _at: f64) -> Result<Vec<u8>, String> {
        Err("Medley takes a video's frames through FFmpeg on Linux only, so far.".into())
    }

    pub fn has_cover(_path: &Path) -> Result<bool, String> {
        Ok(false)
    }

    pub fn turned(
        _path: &Path,
        _quarters: u8,
        _container: &str,
        _target: &std::fs::File,
    ) -> Result<(f64, bool), String> {
        Err("Medley saves the turn of this kind of video through FFmpeg on Linux only, so far; MP4 and MOV files take it here.".into())
    }

    #[cfg(feature = "medical")]
    pub fn film(
        _raw: &Path,
        _size: (u32, u32),
        _rate: f64,
        _target: &std::fs::File,
    ) -> Result<(), String> {
        Err("Medley makes films through FFmpeg on Linux only, so far; a GIF is made here.".into())
    }

    pub fn still(
        _path: &Path,
        _transforms: &[crate::media::heif::Transform],
    ) -> Result<Vec<u8>, String> {
        Err("Medley shows HEIF and AVIF pictures through FFmpeg on Linux only, so far.".into())
    }
}

pub fn helper(_arguments: &[&std::ffi::OsStr]) -> Result<Vec<u8>, String> {
    Err("Medley draws fonts on Linux only, so far.".into())
}

/// No system program runs for a file here, so there is nothing to hold.
#[cfg_attr(
    not(feature = "stegocode"),
    allow(dead_code, reason = "only StegoCode holds them")
)]
pub fn hold_tools(_held: bool) {}

pub fn tools_held() -> bool {
    false
}
