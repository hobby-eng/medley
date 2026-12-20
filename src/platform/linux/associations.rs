//! File associations on Linux: which program opens each photo type, and making Medley that
//! program on the person's choice. Medley describes itself to the desktop in its own entry in
//! `~/.local/share/applications`, and GLib's `gio mime` records the choice per user in
//! `mimeapps.list`. The programs that opened each type before Medley are kept in Medley's data
//! folder, so they can be put back. At start Medley puts its icon in the person's icon folder and,
//! when there is no entry yet, writes one, so the dock shows Medley's icon for its windows.
use crate::files::{self, owner};
use crate::platform::APP_ID;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Medley's own desktop entry.
pub const ENTRY: &str = "medley.desktop";
/// A line only Medley's entry carries, so a file of that name made by something else is never
/// replaced.
const MARK: &str = "X-Medley-Entry=true";
/// The photo types Medley opens, with their names.
pub fn types() -> impl Iterator<Item = (&'static str, &'static str)> {
    rows()
        .into_iter()
        .flat_map(|(name, types, _)| types.into_iter().map(move |mime| (mime, name)))
}

/// Each kind of file File associations lists: its name, its MIME types, and whether it is ticked
/// at first.
pub fn rows() -> Vec<(&'static str, Vec<&'static str>, bool)> {
    // A kind with no MIME type, as medical volumes, cannot be given to a program here.
    crate::platform::openables()
        .into_iter()
        .filter(|kind| !kind.types.is_empty())
        .map(|kind| (kind.name, kind.types, kind.ticked))
        .collect()
}

/// Whether Medley opens photos of this type.
fn known(mime: &str) -> bool {
    types().any(|(known, _)| known == mime)
}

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

/// Medley's desktop entry for the program at `program`; with `listed` it names those photo
/// types, as its `MimeType` key lists them, so the desktop offers Medley for them.
fn entry_text(program: &Path, listed: Option<&str>) -> Option<String> {
    let types = listed.map_or_else(String::new, |list| format!("MimeType={list}\n"));
    Some(format!(
        "[Desktop Entry]\nType=Application\nName=Medley\nGenericName=Photo viewer\n\
         Comment=View, edit and organize photos\nExec={} %F\nIcon={APP_ID}\n\
         StartupWMClass={APP_ID}\nTerminal=false\nNoDisplay=true\nCategories=Graphics;Viewer;\n\
         {types}{MARK}\n",
        quoted(program)?
    ))
}

/// Writes or refreshes Medley's desktop entry for the running program, with the types it
/// listed before and the ones ticked now: the desktop may hand Medley a type its entry lists
/// even where no one chose Medley for it, so it lists none the person did not tick.
fn install_entry(ticked: &[&str]) -> Result<(), String> {
    let before = entry_now()
        .filter(|text| text.contains(MARK))
        .and_then(|text| listed_types(&text));
    write_entry(&program()?, Some(&with_ticked(before.as_deref(), ticked)))
}

/// The types an entry lists, `before`, with the ticked ones Medley opens added, once each, as
/// its `MimeType` key holds them.
fn with_ticked(before: Option<&str>, ticked: &[&str]) -> String {
    let mut listed: Vec<&str> = before
        .unwrap_or_default()
        .split(';')
        .filter(|mime| !mime.is_empty())
        .collect();
    for &mime in ticked {
        if known(mime) && !listed.contains(&mime) {
            listed.push(mime);
        }
    }
    listed.iter().map(|mime| format!("{mime};")).collect()
}

/// The types an entry lists that Medley still opens, as its `MimeType` key holds them.
fn listed_types(text: &str) -> Option<String> {
    let list = text
        .lines()
        .find_map(|line| line.strip_prefix("MimeType="))?;
    Some(
        list.split(';')
            .filter(|mime| known(mime))
            .map(|mime| format!("{mime};"))
            .collect(),
    )
}

/// Writes Medley's desktop entry for `program` where it differs from the one there; an entry of
/// that name that Medley did not write is left alone.
fn write_entry(program: &Path, listed: Option<&str>) -> Result<(), String> {
    let folder = applications().ok_or("The data folder is unknown.")?;
    let text = entry_text(program, listed)
        .ok_or("Medley's own path holds a % or a control character, which an entry cannot name.")?;
    write_own(&folder.join(ENTRY), text.as_bytes(), MARK.as_bytes())
}

/// Writes `bytes` at `path` unless the same bytes are there; a file there without `mark`, which
/// Medley did not write, a link included, stays.
fn write_own(path: &Path, bytes: &[u8], mark: &[u8]) -> Result<(), String> {
    match owner::read(path, 1024 * 1024) {
        Ok(old) if old == bytes => return Ok(()),
        Ok(old) if old.windows(mark.len()).any(|part| part == mark) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        _ => {
            return Err(format!(
                "{} already exists and is not Medley's; nothing was changed.",
                path.display()
            ));
        }
    }
    if let Some(folder) = path.parent() {
        owner::folder(folder)?;
    }
    owner::replace(path, bytes, owner::Flush::Synced)
}

/// Medley's icon, the one its windows show.
const ICON: &[u8] = include_bytes!("../../../ui/assets/medley.svg");
/// What only Medley's icon carries.
const ICON_MARK: &[u8] = b"id=\"medley-icon\"";

/// Puts Medley's icon among the person's icons and names it in Medley's entry, so the desktop
/// shows Medley's icon for its windows. With no entry yet, one is written for the running program
/// without photo types, so Medley opens no type the person did not give it; an entry already
/// there keeps the program it starts and its types. Which program opens a type changes only
/// through `make_default`.
pub fn describe() -> Result<(), String> {
    let icons = files::base_folder(files::BaseFolder::Data)
        .ok_or("The data folder is unknown.")?
        .join("icons/hicolor/scalable/apps");
    write_own(&icons.join(format!("{APP_ID}.svg")), ICON, ICON_MARK)?;
    match entry_now() {
        Some(text) if text.contains(MARK) => {
            let program = program_in(&text).ok_or("Medley's entry names no program.")?;
            // The types it lists stay as they are: a newer Medley adds none without a click.
            write_entry(Path::new(&program), listed_types(&text).as_deref())
        }
        Some(_) => Err("Another program's entry has Medley's name; it stays.".into()),
        None => write_entry(&program()?, None),
    }
}

/// The program the entry starts: the AppImage itself when Medley runs from one, as its
/// mounted copy goes when Medley ends; else the running program, unless it was replaced since.
fn program() -> Result<PathBuf, String> {
    // Only Medley's own AppImage: the variable also reaches programs another AppImage starts.
    if let Some(image) = std::env::var_os("APPIMAGE").map(PathBuf::from)
        && image.is_absolute()
        && image.is_file()
        && let Some(mounted) = std::env::var_os("APPDIR").map(PathBuf::from)
        && std::env::current_exe().is_ok_and(|exe| exe.starts_with(&mounted))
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

/// The text of Medley's entry, when one is there.
fn entry_now() -> Option<String> {
    let path = applications()?.join(ENTRY);
    let bytes = owner::read(&path, 64 * 1024).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// The program Medley's entry starts now, when the entry is there.
pub fn entry_program() -> Option<String> {
    program_in(&entry_now()?)
}

/// The program an entry's `Exec` key names, both escapes `quoted` adds undone: the entry
/// format's, then the quoting of the program.
fn program_in(text: &str) -> Option<String> {
    let exec = text.lines().find_map(|line| line.strip_prefix("Exec="))?;
    let mut value = String::new();
    let mut chars = exec.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            value.push(c);
            continue;
        }
        match chars.next() {
            Some('\\') | None => value.push('\\'),
            Some('s') => value.push(' '),
            Some(other) => {
                value.push('\\');
                value.push(other);
            }
        }
    }
    let mut chars = value.strip_prefix('"')?.chars();
    let mut program = String::new();
    loop {
        match chars.next()? {
            '"' => return Some(program),
            '\\' => program.push(chars.next()?),
            c => program.push(c),
        }
    }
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
            (known(mime) && id.ends_with(".desktop") && !id.contains('/') && id != ENTRY)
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
    // The programs are read before Medley's entry lists the types: the desktop may count an
    // entry that lists a type as its program where no one chose one, and the program that
    // opened it until now would then be lost.
    let mut kept = earlier();
    let mut wanted = Vec::new();
    for &mime in types {
        if !known(mime) {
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
    install_entry(types)?;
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
        let all: Vec<&str> = types().map(|(mime, _)| mime).collect();
        let text = entry_text(
            Path::new("/opt/my apps/me\"dley"),
            Some(&with_ticked(None, &all)),
        )
        .unwrap();
        // Ticking adds to what the entry listed, and never a type Medley does not open.
        assert_eq!(
            with_ticked(
                Some("image/png;"),
                &["image/jpeg", "image/png", "text/x-other"]
            ),
            "image/png;image/jpeg;"
        );
        assert_eq!(with_ticked(None, &[]), "");
        // An entry written before keeps its types: a newer Medley adds none, and drops what it
        // no longer opens.
        assert_eq!(
            listed_types("[Desktop Entry]\nMimeType=image/jpeg;text/x-other;image/png;\n")
                .as_deref(),
            Some("image/jpeg;image/png;")
        );
        assert_eq!(listed_types("[Desktop Entry]\nName=Medley\n"), None);
        assert!(
            text.contains("Exec=\"/opt/my apps/me\\\\\"dley\" %F\n"),
            "{text}"
        );
        assert!(text.contains("MimeType=image/jpeg;image/png;"), "{text}");
        assert!(
            types().all(|(mime, _)| text.contains(&format!("{mime};"))),
            "every type Medley opens: {text}"
        );
        assert!(text.contains(MARK));
        assert!(entry_text(Path::new("/opt/a\nb"), None).is_none());
        assert!(
            entry_text(Path::new("/opt/100%d/medley"), None).is_none(),
            "a % is never written"
        );
        assert!(text.contains("NoDisplay=true\n"));
        assert!(
            text.contains("Icon=medley\nStartupWMClass=medley\n"),
            "{text}"
        );
        assert!(
            ICON.windows(ICON_MARK.len()).any(|part| part == ICON_MARK),
            "the icon carries its mark"
        );
        for program in ["/opt/my apps/medley", "/opt/a$b/`me`/\\x\"y\\\\z/medley"] {
            let text = entry_text(Path::new(program), None).unwrap();
            assert_eq!(program_in(&text).as_deref(), Some(program), "{text}");
            // Read back and written again, the entry stays the same.
            let again = entry_text(Path::new(&program_in(&text).unwrap()), None).unwrap();
            assert_eq!(again, text);
        }
        let plain = entry_text(Path::new("/opt/medley"), None).unwrap();
        assert!(
            !plain.contains("MimeType="),
            "an entry written at start opens no type"
        );
    }
}
