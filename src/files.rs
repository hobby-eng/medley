//! Public viewer and editor files. The shared StegoCode library owns all private operations.

use secret_protection_core::{PublishError, displayable_os, publish_new_file};
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

const MAX_PHOTO_BYTES: u64 = 64 * 1024 * 1024;
#[path = "files/batch.rs"]
pub mod batch;
#[path = "files/chooser.rs"]
mod chooser;
#[path = "files/desktop.rs"]
pub mod desktop;
#[path = "files/thumbnails.rs"]
pub mod thumbnails;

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

fn read_photo(path: &Path, reserved: &mut u64, budget: u64) -> Result<Vec<u8>, String> {
    let label = secret_protection_core::displayable_os(path.as_os_str());
    let (file, expected) =
        regular(path, MAX_PHOTO_BYTES).map_err(|error| format!("{label}: {error}"))?;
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

/// Whether a file chooser is open now.
pub fn chooser_open() -> bool {
    chooser::any_open()
}

/// The optional Linux file chooser runs in its own process with no secret arguments.
pub fn choose(role: i32, operation: i32) -> Result<Vec<String>, String> {
    chooser::choose(role, operation)
}

/// File name extensions of the photos Medley opens, in lowercase.
pub const PHOTO_EXTENSIONS: &[&str] = &["jpg", "jpeg", "png", "webp", "tif", "tiff", "gif", "bmp"];

/// Whether the path ends in an extension Medley opens.
pub fn is_photo(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| PHOTO_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
}

/// Glob patterns of the photo extensions in both cases, for a file chooser filter.
fn photo_patterns() -> String {
    PHOTO_EXTENSIONS
        .iter()
        .flat_map(|e| [format!("*.{e}"), format!("*.{}", e.to_ascii_uppercase())])
        .collect::<Vec<_>>()
        .join(" ")
}

/// Moves a file to the desktop trash, from where it can be restored. Grants (CORE-55): `gio`
/// runs by absolute path with no terminal, gets one path after `--`, and moves only that file.
pub fn trash(path: &Path) -> Result<(), String> {
    let result = std::process::Command::new("/usr/bin/gio")
        .stdin(std::process::Stdio::null())
        .arg("trash")
        .arg("--")
        .arg(path)
        .output()
        .map_err(|e| format!("Moving to the trash needs gio: {e}"))?;
    if result.status.success() {
        Ok(())
    } else {
        Err(format!(
            "{} could not be moved to the trash: {}",
            label(path),
            String::from_utf8_lossy(&result.stderr).trim()
        ))
    }
}

/// A file's name as the window shows it.
pub fn label(path: &Path) -> String {
    displayable_os(path.file_name().unwrap_or(path.as_os_str())).into_owned()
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
fn same_type(extension: &str) -> Vec<&str> {
    match extension {
        "jpg" | "jpeg" => vec!["jpg", "jpeg"],
        "tif" | "tiff" => vec!["tif", "tiff"],
        other => vec![other],
    }
}

/// Asks for the name of a new file with the extension, starting at `initial`; `None` when
/// cancelled. A missing extension is added; another file type.s extension is refused.
pub fn choose_new(extension: &str, initial: &Path) -> Result<Option<PathBuf>, String> {
    let wanted = same_type(extension);
    let patterns = wanted
        .iter()
        .flat_map(|e| [format!("*.{e}"), format!("*.{}", e.to_ascii_uppercase())])
        .collect::<Vec<_>>()
        .join(" ");
    let title = format!("Save a new {} file", extension.to_ascii_uppercase());
    let filter = format!("{} image | {patterns}", extension.to_ascii_uppercase());
    match chooser::choose_new(&title, initial, &filter)? {
        Some(chosen) => with_extension(&wanted, Path::new(&chosen)).map(Some),
        None => Ok(None),
    }
}

fn with_extension(wanted: &[&str], path: &Path) -> Result<PathBuf, String> {
    match path.extension().and_then(|e| e.to_str()) {
        None | Some("") => Ok(path.with_extension(wanted[0])),
        Some(ext) if wanted.iter().any(|w| ext.eq_ignore_ascii_case(w)) => Ok(path.to_path_buf()),
        Some(_) => Err(format!(
            "The copy is a {} file. Choose a name ending in .{}.",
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
    (1..100)
        .map(name)
        .find(|path| path.symlink_metadata().is_err())
        .unwrap_or_else(|| name(1))
}

/// A name in `folder` that is free now: `stem.extension`, else `stem-2.extension` and on.
pub fn free_name_in(folder: &Path, stem: &str, extension: &str) -> PathBuf {
    let name = |n: u32| {
        if n == 1 {
            folder.join(format!("{stem}.{extension}"))
        } else {
            folder.join(format!("{stem}-{n}.{extension}"))
        }
    };
    (1..1000)
        .map(name)
        .find(|path| path.symlink_metadata().is_err())
        .unwrap_or_else(|| name(1))
}

/// Writes `bytes` as a new file at `path`. The source and any name already taken are refused;
/// nothing is ever replaced.
pub fn publish_copy(path: &Path, bytes: &[u8], source: &Path) -> Result<(), String> {
    let same = path == source
        || matches!((path.canonicalize(), source.canonicalize()), (Ok(a), Ok(b)) if a == b);
    if same {
        return Err("Medley never overwrites the original. Choose another name.".into());
    }
    match publish_new_file(path, |file| file.write_all(bytes)) {
        Ok(()) | Err(PublishError::LeftStagingLink { .. }) => Ok(()),
        Err(PublishError::Taken(_)) => Err(
            "A file with that name already exists. Nothing was saved; choose another name.".into(),
        ),
        Err(error) => Err(error.to_string()),
    }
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
    rename_to(path, &renamed).map(|()| renamed)
}

/// Moves `from` to the free name `to` in the same file system; a taken name is refused.
fn rename_to(from: &Path, to: &Path) -> Result<(), String> {
    let taken = || format!("{} already exists.", label(to));
    // The kernel refuses a taken name in the same call (RENAME_NOREPLACE); where the file system
    // cannot, a hard link refuses it instead. With neither, nothing is renamed.
    match secret_protection_core::rename_new(from, to) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Err(taken()),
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn copies_never_replace_the_source_or_a_taken_name() -> Result<(), Box<dyn std::error::Error>> {
        let mut nonce = [0_u8; 8];
        getrandom::fill(&mut nonce)?;
        let base =
            std::env::temp_dir().join(format!("medley-copies-{:x}", u64::from_le_bytes(nonce)));
        std::fs::create_dir(&base)?;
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
        let mut nonce = [0_u8; 8];
        getrandom::fill(&mut nonce)?;
        let base =
            std::env::temp_dir().join(format!("medley-rename-{:x}", u64::from_le_bytes(nonce)));
        std::fs::create_dir(&base)?;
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
