//! File associations on Linux: which program opens each photo type, and making Medley that
//! program on the person's choice. Medley describes itself to the desktop in its own entry in
//! `~/.local/share/applications`, and GLib's `gio mime` records the choice per user in
//! `mimeapps.list`. The programs that opened each type before Medley are kept in Medley's data
//! folder, so they can be put back.
use crate::files::{self, owner};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Medley's own desktop entry.
pub const ENTRY: &str = "medley.desktop";
/// A line only Medley's entry carries, so a file of that name made by something else is never
/// replaced.
const MARK: &str = "X-Medley-Entry=true";
/// The photo types Medley opens, with their names.
pub const TYPES: [(&str, &str); 6] = [
    ("image/jpeg", "JPEG"),
    ("image/png", "PNG"),
    ("image/webp", "WebP"),
    ("image/tiff", "TIFF"),
    ("image/gif", "GIF"),
    ("image/bmp", "BMP"),
];

/// Whether `gio` is there to read and set the choices.
pub fn available() -> bool {
    Path::new("/usr/bin/gio").exists()
}

/// The name of the program a desktop entry describes, else the entry's own name.
pub fn name_of(id: &str) -> String {
    if id == ENTRY {
        return "Medley".into();
    }
    super::desktop::find(id).map_or_else(
        || id.trim_end_matches(".desktop").to_owned(),
        |app| app.name,
    )
}

/// The desktop entry that opens `mime` now, such as `org.gnome.Loupe.desktop`.
pub fn default_for(mime: &str) -> Option<String> {
    let output = Command::new("/usr/bin/gio")
        .env("LC_ALL", "C")
        .args(["mime", mime])
        .stdin(Stdio::null())
        .output()
        .ok()?;
    parse_default(&String::from_utf8_lossy(&output.stdout))
}

fn parse_default(text: &str) -> Option<String> {
    text.lines()
        .find_map(|line| line.strip_prefix("Default application for "))
        .and_then(|rest| rest.rsplit(": ").next())
        .map(|id| id.trim().to_owned())
        .filter(|id| id.ends_with(".desktop") && !id.contains('/'))
}

/// The folder of the person's own desktop entries.
fn applications() -> Option<PathBuf> {
    files::base_folder(files::BaseFolder::Data).map(|data| data.join("applications"))
}

/// A path as the `Exec` key of a desktop entry quotes it.
fn quoted(path: &Path) -> Option<String> {
    let text = path.to_str()?;
    // GLib reads a % in the program's path as a field code, and with %% finds no program.
    if text.chars().any(|c| c.is_control() || c == '%') {
        return None;
    }
    let mut out = String::from("\"");
    for c in text.chars() {
        if matches!(c, '"' | '`' | '$' | '\\') {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('"');
    // The desktop entry format reads a backslash in a value as an escape once more.
    Some(out.replace('\\', "\\\\"))
}

/// Medley's desktop entry for the program at `program`.
fn entry_text(program: &Path) -> Option<String> {
    let types: String = TYPES.iter().map(|(mime, _)| format!("{mime};")).collect();
    Some(format!(
        "[Desktop Entry]\nType=Application\nName=Medley\nGenericName=Photo viewer\n\
         Comment=View, edit and organize photos\nExec={} %F\nIcon=image-x-generic\n\
         Terminal=false\nNoDisplay=true\nCategories=Graphics;Viewer;\nMimeType={types}\n{MARK}\n",
        quoted(program)?
    ))
}

/// Writes or refreshes Medley's desktop entry for the running program; an entry of that name
/// that Medley did not write is left alone.
fn install_entry() -> Result<(), String> {
    let folder = applications().ok_or("The data folder is unknown.")?;
    let program = program()?;
    let text = entry_text(&program)
        .ok_or("Medley's own path holds a % or a control character, which an entry cannot name.")?;
    let path = folder.join(ENTRY);
    // Only Medley's own entry is ever replaced: anything else at that name, a link included,
    // stays.
    match owner::read(&path, 64 * 1024) {
        Ok(old) if String::from_utf8_lossy(&old).contains(MARK) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        _ => {
            return Err(format!(
                "{} already exists and is not Medley's; nothing was changed.",
                path.display()
            ));
        }
    }
    owner::folder(&folder)?;
    owner::replace(&path, text.as_bytes(), owner::Flush::Synced)
}

/// The program the entry starts: the AppImage itself when Medley runs from one, as its
/// mounted copy goes when Medley ends; else the running program, unless it was replaced since.
fn program() -> Result<PathBuf, String> {
    if let Some(image) = std::env::var_os("APPIMAGE").map(PathBuf::from)
        && image.is_absolute()
        && image.is_file()
    {
        return Ok(image);
    }
    let program = std::env::current_exe().map_err(|e| e.to_string())?;
    if !program.is_file() {
        return Err(
            "Medley's program file was replaced since it started; start it again first.".into(),
        );
    }
    Ok(program)
}

/// The program Medley's entry starts now, when the entry is there.
pub fn entry_program() -> Option<String> {
    let path = applications()?.join(ENTRY);
    let bytes = owner::read(&path, 64 * 1024).ok()?;
    program_in(&String::from_utf8_lossy(&bytes))
}

/// The program an entry's `Exec` key names, its quoting undone.
fn program_in(text: &str) -> Option<String> {
    text.lines()
        .find_map(|line| line.strip_prefix("Exec="))
        .and_then(|exec| exec.strip_prefix('"'))
        .and_then(|rest| rest.split("\" ").next())
        .map(|program| program.replace("\\\\", "\\").replace("\\\"", "\""))
}

/// Whether Medley's entry starts the program running now.
pub fn entry_current() -> bool {
    let Ok(program) = program() else {
        return false;
    };
    entry_program().as_deref() == program.to_str()
}

/// Where the programs that opened each type before Medley are kept.
fn earlier_file() -> Option<PathBuf> {
    files::base_folder(files::BaseFolder::Data).map(|data| data.join("medley/associations.txt"))
}

/// The programs kept from before, per type.
pub fn earlier() -> Vec<(String, String)> {
    let Some(path) = earlier_file() else {
        return Vec::new();
    };
    let Ok(bytes) = owner::read(&path, 64 * 1024) else {
        return Vec::new();
    };
    String::from_utf8_lossy(&bytes)
        .lines()
        .filter_map(|line| {
            let (mime, id) = line.split_once('\t')?;
            let known = TYPES.iter().any(|(m, _)| *m == mime);
            (known && id.ends_with(".desktop") && !id.contains('/') && id != ENTRY)
                .then(|| (mime.to_owned(), id.to_owned()))
        })
        .collect()
}

fn keep_earlier(pairs: &[(String, String)]) -> Result<(), String> {
    let path = earlier_file().ok_or("The data folder is unknown.")?;
    if let Some(folder) = path.parent() {
        owner::check_private(folder)?;
        owner::folder(folder)?;
    }
    let text: String = pairs
        .iter()
        .map(|(mime, id)| format!("{mime}\t{id}\n"))
        .collect();
    owner::replace(&path, text.as_bytes(), owner::Flush::Synced)
}

fn set(mime: &str, id: &str) -> Result<(), String> {
    let status = Command::new("/usr/bin/gio")
        .env("LC_ALL", "C")
        .args(["mime", mime, id])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|e| format!("Could not start gio: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("The desktop did not take the program for {mime}."))
    }
}

/// Makes Medley the program for these types, keeping the ones that opened them before, and
/// writes Medley's entry for the program running now; returns how many types Medley opens now
/// that it did not. The earlier programs are kept before anything changes.
pub fn make_default(types: &[&str]) -> Result<usize, String> {
    install_entry()?;
    let mut kept = earlier();
    let mut wanted = Vec::new();
    for &mime in types {
        if !TYPES.iter().any(|(m, _)| *m == mime) {
            continue;
        }
        let now = default_for(mime);
        if now.as_deref() == Some(ENTRY) {
            continue;
        }
        if let Some(id) = now {
            kept.retain(|(m, _)| m != mime);
            kept.push((mime.to_owned(), id));
        }
        wanted.push(mime);
    }
    keep_earlier(&kept)?;
    let mut changed = 0;
    for mime in wanted {
        set(mime, ENTRY)?;
        // A desktop's own list may still name another program, which then wins.
        if default_for(mime).as_deref() == Some(ENTRY) {
            changed += 1;
        }
    }
    Ok(changed)
}

/// Puts back the programs that opened each type before Medley, where Medley still opens it;
/// returns how many types changed and how many earlier programs are gone.
pub fn put_back() -> Result<(usize, usize), String> {
    let (mut changed, mut gone) = (0, 0);
    // A type the person gave to another program since stays theirs.
    for (mime, id) in earlier() {
        if default_for(&mime).as_deref() == Some(ENTRY) {
            match set(&mime, &id) {
                Ok(()) => changed += 1,
                Err(_) => gone += 1,
            }
        }
    }
    keep_earlier(&[])?;
    Ok((changed, gone))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_program_is_read_from_gio() {
        let text = "Default application for “image/jpeg”: org.gnome.Loupe.desktop\n\
                    Registered applications:\n\torg.gnome.Loupe.desktop\n";
        assert_eq!(
            parse_default(text).as_deref(),
            Some("org.gnome.Loupe.desktop")
        );
        assert_eq!(
            parse_default("No default applications for “image/x-foo”\n"),
            None
        );
        assert_eq!(
            parse_default("Default application for “a/b”: ../evil.desktop\n"),
            None
        );
    }

    #[test]
    fn the_entry_quotes_the_program_and_lists_the_types() {
        let text = entry_text(Path::new("/opt/my apps/me\"dley")).unwrap();
        assert!(
            text.contains("Exec=\"/opt/my apps/me\\\\\"dley\" %F\n"),
            "{text}"
        );
        assert!(text.contains(
            "MimeType=image/jpeg;image/png;image/webp;image/tiff;image/gif;image/bmp;\n"
        ));
        assert!(text.contains(MARK));
        assert!(entry_text(Path::new("/opt/a\nb")).is_none());
        assert!(
            entry_text(Path::new("/opt/100%d/medley")).is_none(),
            "a % is never written"
        );
        assert!(text.contains("NoDisplay=true\n"));
        assert_eq!(
            program_in(&entry_text(Path::new("/opt/my apps/medley")).unwrap()).as_deref(),
            Some("/opt/my apps/medley")
        );
    }
}
