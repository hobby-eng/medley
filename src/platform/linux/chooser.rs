//! Linux desktop choices. Output kind is explicit: JPEG, photo set, or recovered bytes.
use crate::files::role;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

/// File choosers open right now; StegoCode does not open while one is, so a late choice cannot
/// act on the viewer during a session.
static OPEN: AtomicUsize = AtomicUsize::new(0);

/// Counts one open chooser for as long as it lives.
struct Open;
impl Open {
    fn new() -> Self {
        OPEN.fetch_add(1, Ordering::SeqCst);
        Open
    }
}
impl Drop for Open {
    fn drop(&mut self) {
        OPEN.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Whether a file chooser is open.
#[cfg(feature = "stegocode")]
pub fn any_open() -> bool {
    OPEN.load(Ordering::SeqCst) > 0
}

pub fn choose(role: i32, operation: i32) -> Result<Vec<String>, String> {
    let mut command = std::process::Command::new("/usr/bin/zenity");
    command.arg("--file-selection");
    let output = matches!(role, 4 | 8);
    match role {
        role::PHOTOS => {
            command.args(["--title=Choose files", "--multiple", "--separator=\u{1f}"]);
        }
        1 => {
            command.arg("--title=Choose the additional JPEG");
        }
        2 | 3 => {
            command.arg("--title=Choose a payload file");
        }
        role::FOLDER => {
            command.args(["--directory", "--title=Open photo folder"]);
        }
        role::CONVERTED => {
            command.args([
                "--directory",
                "--title=Choose the folder for the converted photos",
            ]);
        }
        role::MOVE_INTO => {
            command.args([
                "--directory",
                "--title=Choose the folder to move the photos into",
            ]);
        }
        role::SEARCH => {
            command.args([
                "--directory",
                "--title=Choose the folder to look for the missing photos in",
            ]);
        }
        role::COPIES => {
            command.args(["--directory", "--title=Choose the folder for the copies"]);
        }
        role::SCANS => {
            command.args([
                "--directory",
                "--title=Choose the folder for the scanned pages",
            ]);
        }
        #[cfg(feature = "medical")]
        role::DISC => {
            command.args(["--directory", "--title=Choose the folder the scans go into"]);
        }
        #[cfg(feature = "medical")]
        role::DISC_FROM => {
            command.args([
                "--directory",
                "--title=Choose the disc or the folder with the scans",
            ]);
        }
        role::ARRANGE => {
            command.args([
                "--directory",
                "--title=Choose the folder to arrange the photos in",
            ]);
        }
        role::PAGES => {
            command.args(["--directory", "--title=Choose the folder for the pages"]);
        }
        role::SEPARATED => {
            command.args([
                "--directory",
                "--title=Choose the folder for the separated photos",
            ]);
        }
        role::PLAYLIST => {
            command.arg("--title=Open a playlist");
            command.arg("--file-filter=Playlists | *.m3u *.m3u8 *.M3U *.M3U8");
        }
        role::PHOTO => {
            command.arg("--title=Open a file");
            let kinds = crate::files::listed_patterns();
            let all: Vec<&str> = kinds
                .iter()
                .flat_map(|(_, patterns)| patterns.iter().map(String::as_str))
                .collect();
            command.arg(format!(
                "--file-filter=Photos, books, music and video | {}",
                all.join(" ")
            ));
            for (name, patterns) in &kinds {
                command.arg(format!("--file-filter={name} | {}", patterns.join(" ")));
            }
        }
        4 | 8 if matches!(operation, 3 | 4) => {
            command.args(["--directory", "--title=Choose recovery folder"]);
        }
        4 | 8 => {
            command.args([
                "--save",
                if operation == 2 {
                    "--title=Name a new output folder"
                } else {
                    "--title=Save a new file"
                },
            ]);
        }
        _ => return Err("Unknown file choice.".into()),
    }
    let directory = pictures_dir();
    if let Some(directory) = directory {
        let save_name = output && !matches!(operation, 3 | 4);
        let initial = if save_name {
            directory.join(suggested_name(operation))
        } else {
            directory.join("")
        };
        let mut argument = std::ffi::OsString::from("--filename=");
        argument.push(initial);
        if !save_name {
            argument.push(std::path::MAIN_SEPARATOR.to_string());
        }
        command.arg(argument);
    } else if output && !matches!(operation, 3 | 4) {
        command.arg(format!("--filename={}", suggested_name(operation)));
    }
    if output && operation == 1 {
        command.arg("--file-filter=JPEG image | *.jpg *.jpeg *.JPG *.JPEG");
    }
    let open = Open::new();
    let result = command
        .output()
        .map_err(|e| format!("File chooser unavailable: {e}"))?;
    drop(open);
    if result.status.code() == Some(1) {
        return Ok(Vec::new());
    }
    if !result.status.success() {
        return Err("The file chooser could not complete.".into());
    }
    let chosen = String::from_utf8(result.stdout).map_err(|_| "Choose a UTF-8 file path.")?;
    chosen
        .trim_end_matches('\n')
        .split('\u{1f}')
        .filter(|s| !s.is_empty())
        .map(|path| {
            if output && operation == 1 {
                jpeg_path(path)
            } else {
                Ok(path.to_owned())
            }
        })
        .collect()
}

/// Asks for the name of a new public file, starting at `initial`; `None` when cancelled.
pub fn choose_new(title: &str, initial: &Path, filter: &str) -> Result<Option<String>, String> {
    let mut command = std::process::Command::new("/usr/bin/zenity");
    command.args(["--file-selection", "--save"]);
    command.arg(format!("--title={title}"));
    let mut argument = std::ffi::OsString::from("--filename=");
    argument.push(initial);
    command.arg(argument);
    command.arg(format!("--file-filter={filter}"));
    let open = Open::new();
    let result = command
        .output()
        .map_err(|e| format!("File chooser unavailable: {e}"))?;
    drop(open);
    if result.status.code() == Some(1) {
        return Ok(None);
    }
    if !result.status.success() {
        return Err("The file chooser could not complete.".into());
    }
    let chosen = String::from_utf8(result.stdout).map_err(|_| "Choose a UTF-8 file path.")?;
    let chosen = chosen.trim_end_matches('\n');
    Ok((!chosen.is_empty()).then(|| chosen.to_owned()))
}

fn suggested_name(operation: i32) -> &'static str {
    match operation {
        1 => "out.jpg",
        2 => "out",
        _ => "recovered.bin",
    }
}

fn jpeg_path(value: &str) -> Result<String, String> {
    let path = Path::new(value);
    match path.extension().and_then(|ext| ext.to_str()) {
        None | Some("") => Ok(path.with_extension("jpg").to_string_lossy().into_owned()),
        Some(ext) if ext.eq_ignore_ascii_case("jpg") || ext.eq_ignore_ascii_case("jpeg") => {
            Ok(value.to_owned())
        }
        Some(_) => Err("The result is a JPEG. Choose a .jpg or .jpeg filename.".into()),
    }
}

fn pictures_dir() -> Option<PathBuf> {
    // XDG resolves localized and relocated Pictures directories without evaluating shell files.
    if let Ok(result) = std::process::Command::new("/usr/bin/xdg-user-dir")
        .arg("PICTURES")
        .output()
        && result.status.success()
        && let Ok(text) = String::from_utf8(result.stdout)
    {
        let path = PathBuf::from(text.trim_end_matches('\n'));
        if path.is_absolute() && path.is_dir() {
            return Some(path);
        }
    }
    let home = PathBuf::from(std::env::var_os("HOME")?);
    let pictures = home.join("Pictures");
    Some(if pictures.is_dir() { pictures } else { home })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn jpeg_extension_is_added_only_when_missing() {
        assert_eq!(jpeg_path("/public/out"), Ok("/public/out.jpg".into()));
        assert_eq!(jpeg_path("/public/out."), Ok("/public/out.jpg".into()));
        assert_eq!(jpeg_path("/public/out.JPEG"), Ok("/public/out.JPEG".into()));
        assert!(jpeg_path("/public/out.png").is_err());
        assert_eq!(suggested_name(1), "out.jpg");
        assert_eq!(suggested_name(2), "out");
        assert_eq!(suggested_name(3), "recovered.bin");
    }
}
