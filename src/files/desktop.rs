//! The desktop's own programs for a photo: the ones registered for its type, and the file
//! manager. Medley only asks GLib's `gio` and the file manager's D-Bus service; it passes the
//! public photo path and nothing else.
//!
//! Grants (CORE-55): every call starts a child with Medley's environment and working folder
//! and no open descriptors beyond the standard three, since Rust opens files close-on-exec.
//! Programs are named by absolute path, never looked up in `PATH`. "Open with" runs what a
//! `.desktop` file in the XDG data folders names, so whoever can write those folders as this
//! account chooses that program; such an account can already run programs as the user. The
//! service that owns `org.freedesktop.FileManager1` on the session bus learns the photo path.
//! None of this runs while StegoCode is open, since the viewer windows are hidden then.
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// A desktop helper with no terminal input or output, in a process group of its own, so it
/// neither reads what is typed in Medley's terminal nor ends with Ctrl+C there (CORE-55).
fn detached(program: &str) -> Command {
    let mut command = Command::new(program);
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0);
    command
}

/// A program the desktop offers for a file type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct App {
    /// The name the program gives itself.
    pub name: String,
    /// Its `.desktop` file.
    pub file: PathBuf,
}

/// The MIME type of a photo path, from its extension.
pub fn mime(path: &Path) -> Option<&'static str> {
    let extension = path.extension()?.to_str()?.to_ascii_lowercase();
    Some(match extension.as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "webp" => "image/webp",
        "tif" | "tiff" => "image/tiff",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        _ => return None,
    })
}

/// The programs registered for the type, the default one first; Medley itself is left out.
pub fn apps_for(mime: &str) -> Vec<App> {
    let Ok(output) = Command::new("/usr/bin/gio")
        .env("LC_ALL", "C")
        .args(["mime", mime])
        .output()
    else {
        return Vec::new();
    };
    let text = String::from_utf8_lossy(&output.stdout);
    let mut ids: Vec<String> = text
        .lines()
        .filter_map(|line| line.strip_prefix("Default application for "))
        .filter_map(|rest| rest.rsplit(": ").next())
        .map(str::to_owned)
        .collect();
    let mut registered = false;
    for line in text.lines() {
        if line.ends_with("applications:") {
            registered = line.starts_with("Registered");
            continue;
        }
        if registered && let Some(id) = line.strip_prefix('\t') {
            ids.push(id.trim().to_owned());
        }
    }
    let mut apps = Vec::new();
    for id in ids {
        if id.to_ascii_lowercase().contains("medley")
            || apps.iter().any(|a: &App| a.file.ends_with(&id))
        {
            continue;
        }
        if let Some(app) = find(&id) {
            apps.push(app);
        }
    }
    apps
}

/// The folders that hold `.desktop` files, the user's own first.
fn application_folders() -> Vec<PathBuf> {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|h| h.is_absolute());
    let mut folders = Vec::new();
    match std::env::var_os("XDG_DATA_HOME") {
        // The XDG specification ignores relative folders; so does Medley.
        Some(data) if PathBuf::from(&data).is_absolute() => folders.push(PathBuf::from(data)),
        _ => folders.extend(home.iter().map(|h| h.join(".local/share"))),
    }
    let system =
        std::env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".into());
    folders.extend(
        system
            .split(':')
            .map(PathBuf::from)
            .filter(|p| p.is_absolute()),
    );
    folders.extend(
        home.iter()
            .map(|h| h.join(".local/share/flatpak/exports/share")),
    );
    folders.push("/var/lib/flatpak/exports/share".into());
    folders.push("/var/lib/snapd/desktop".into());
    folders
        .into_iter()
        .map(|f| f.join("applications"))
        .collect()
}

/// Reads the name of a desktop entry; hidden entries give `None`.
fn find(id: &str) -> Option<App> {
    let file = application_folders()
        .into_iter()
        .map(|f| f.join(id))
        .find(|p| p.is_file())?;
    let text = std::fs::read_to_string(&file).ok()?;
    let mut name = None;
    let mut in_entry = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_entry {
            continue;
        }
        if line == "NoDisplay=true" || line == "Hidden=true" {
            return None;
        }
        if name.is_none()
            && let Some(value) = line.strip_prefix("Name=")
        {
            name = Some(value.to_owned());
        }
    }
    Some(App { name: name?, file })
}

/// Opens the photo in the program. The program runs on its own; Medley does not wait for it.
pub fn launch(app: &App, photo: &Path) -> Result<(), String> {
    let mut child = detached("/usr/bin/gio")
        .arg("launch")
        .arg(&app.file)
        .arg(photo)
        .spawn()
        .map_err(|e| format!("Could not start {}: {e}", app.name))?;
    // `gio launch` ends as soon as the program started; collect it so no zombie stays.
    std::thread::spawn(move || child.wait());
    Ok(())
}

/// A `file://` URI with every byte outside the unreserved set percent-encoded.
fn file_uri(path: &Path) -> String {
    use std::os::unix::ffi::OsStrExt;
    let mut uri = String::from("file://");
    for &byte in path.as_os_str().as_bytes() {
        if byte.is_ascii_alphanumeric() || b"/-._~".contains(&byte) {
            uri.push(char::from(byte));
        } else {
            uri.push_str(&format!("%{byte:02X}"));
        }
    }
    uri
}

/// Shows the photo selected in the file manager, or opens its folder when the file manager does
/// not offer that.
pub fn show_in_folder(photo: &Path) -> Result<(), String> {
    let item = format!("['{}']", file_uri(photo).replace('\'', "%27"));
    let shown = detached("/usr/bin/gdbus")
        .args([
            "call",
            "--session",
            "--timeout",
            "5",
            "--dest",
            "org.freedesktop.FileManager1",
            "--object-path",
            "/org/freedesktop/FileManager1",
            "--method",
            "org.freedesktop.FileManager1.ShowItems",
            &item,
            "",
        ])
        .status()
        .is_ok_and(|s| s.success());
    if shown {
        return Ok(());
    }
    let folder = photo.parent().ok_or("The photo has no folder.")?;
    let mut child = detached("/usr/bin/gio")
        .arg("open")
        .arg(folder)
        .spawn()
        .map_err(|e| format!("Could not open the folder: {e}"))?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn types_and_uris_follow_the_file_name() {
        assert_eq!(mime(Path::new("/p/a.JPG")), Some("image/jpeg"));
        assert_eq!(mime(Path::new("/p/a.tiff")), Some("image/tiff"));
        assert_eq!(mime(Path::new("/p/a.txt")), None);
        assert_eq!(
            file_uri(Path::new("/p/my photo#1.jpg")),
            "file:///p/my%20photo%231.jpg"
        );
        assert_eq!(
            file_uri(Path::new("/p/фото.jpg")),
            "file:///p/%D1%84%D0%BE%D1%82%D0%BE.jpg"
        );
    }
}
