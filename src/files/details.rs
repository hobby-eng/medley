//! What the file system says about a file, for Properties: its name and folder, its size, its
//! dates, and on Unix its permissions, owner and group. Only the file's metadata is read; names of
//! the owner and group come from `/etc/passwd` and `/etc/group`.
use std::path::Path;

/// The longest account database read, in bytes; real ones are a few kilobytes.
#[cfg(unix)]
const MAX_ACCOUNTS: u64 = 1 << 20;

/// Label and value pairs about the file, in reading order. A fact the system does not give is
/// left out, except the creation date, which says that it is not recorded.
pub fn about(path: &Path) -> Vec<(String, String)> {
    let mut facts = vec![("Name".to_owned(), super::label(path))];
    if let Some(folder) = path.parent() {
        facts.push(("Folder".into(), folder.to_string_lossy().into_owned()));
    }
    let Ok(info) = std::fs::metadata(path) else {
        facts.push(("File".into(), "Cannot be read now".into()));
        return facts;
    };
    facts.push(("Size".into(), exact_size(info.len())));
    let time = |moment: std::io::Result<std::time::SystemTime>| {
        moment
            .ok()
            .and_then(super::utc_text)
            .map(|text| format!("{text} UTC"))
    };
    if let Some(modified) = time(info.modified()) {
        facts.push(("Modified".into(), modified));
    }
    facts.push((
        "Created".into(),
        time(info.created()).unwrap_or_else(|| "Not recorded by the file system".into()),
    ));
    #[cfg(unix)]
    facts.extend(unix(&info));
    facts
}

/// A size in MiB or KiB with the exact count of bytes: `2.31 MiB (2 421 337 bytes)`.
fn exact_size(bytes: u64) -> String {
    let digits = bytes.to_string();
    let mut grouped = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            grouped.push(' ');
        }
        grouped.push(digit);
    }
    let unit = if bytes == 1 { "byte" } else { "bytes" };
    format!("{} ({grouped} {unit})", super::size_text(bytes))
}

/// Permissions, owner and group of a Unix file.
#[cfg(unix)]
fn unix(info: &std::fs::Metadata) -> Vec<(String, String)> {
    use std::os::unix::fs::MetadataExt;
    let mode = info.mode() & 0o7777;
    let account = |file: &str, id: u32| match name_of(file, id) {
        Some(name) => format!("{name} ({id})"),
        None => id.to_string(),
    };
    vec![
        (
            "Permissions".into(),
            format!("{} ({mode:o})", permissions(mode)),
        ),
        ("Owner".into(), account("/etc/passwd", info.uid())),
        ("Group".into(), account("/etc/group", info.gid())),
    ]
}

/// Mode bits as `ls` shows them: `rw-r--r--`.
#[cfg(unix)]
fn permissions(mode: u32) -> String {
    const LETTERS: [char; 3] = ['r', 'w', 'x'];
    (0..9)
        .map(|bit| {
            if mode & (0o400 >> bit) != 0 {
                LETTERS[bit % 3]
            } else {
                '-'
            }
        })
        .collect()
}

/// The name of account or group `id` in an account database of `name:password:id:…` lines.
#[cfg(unix)]
fn name_of(file: &str, id: u32) -> Option<String> {
    use std::io::Read;
    let mut text = String::new();
    std::fs::File::open(file)
        .ok()?
        .take(MAX_ACCOUNTS)
        .read_to_string(&mut text)
        .ok()?;
    name_in(&text, id)
}

#[cfg(unix)]
fn name_in(text: &str, id: u32) -> Option<String> {
    text.lines().find_map(|line| {
        let mut fields = line.split(':');
        let name = fields.next()?;
        let found: u32 = fields.nth(1)?.parse().ok()?;
        (found == id && !name.is_empty()).then(|| name.to_owned())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_gives_its_name_folder_size_and_dates() -> Result<(), String> {
        let folder = std::env::temp_dir().join(format!("medley-details-{}", std::process::id()));
        std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
        let path = folder.join("photo.jpg");
        std::fs::write(&path, vec![0_u8; 2048]).map_err(|e| e.to_string())?;
        let facts = about(&path);
        let value = |label: &str| {
            facts
                .iter()
                .find(|(l, _)| l == label)
                .map(|(_, v)| v.clone())
        };
        assert_eq!(value("Name").as_deref(), Some("photo.jpg"));
        assert_eq!(value("Size").as_deref(), Some("2.0 KiB (2 048 bytes)"));
        assert!(value("Modified").is_some_and(|m| m.ends_with(" UTC")));
        assert!(value("Created").is_some());
        #[cfg(unix)]
        assert!(value("Permissions").is_some_and(|p| p.len() > 9));
        let missing = about(&folder.join("gone.jpg"));
        assert_eq!(missing.last().map(|(l, _)| l.as_str()), Some("File"));
        std::fs::remove_dir_all(&folder).map_err(|e| e.to_string())
    }

    #[cfg(unix)]
    #[test]
    fn modes_and_account_names_read_like_ls() {
        assert_eq!(permissions(0o644), "rw-r--r--");
        assert_eq!(permissions(0o750), "rwxr-x---");
        let text = "root:x:0:0:root:/root:/bin/bash\n\nann:x:1000:1000::/home/ann:/bin/sh\nbroken";
        assert_eq!(name_in(text, 1000).as_deref(), Some("ann"));
        assert_eq!(name_in(text, 5), None);
        assert_eq!(exact_size(1), "0.0 KiB (1 byte)");
        assert_eq!(exact_size(2_421_337), "2.31 MiB (2 421 337 bytes)");
    }
}
