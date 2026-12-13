//! Copies of photos in another folder, for Send to: a synced folder, a removable drive or a folder
//! the person chose. A copy is a new file made with `create_new`, so a name taken meanwhile is
//! skipped and no file is ever replaced; a copy cut short is removed. On Unix the copy keeps the
//! read and write bits of the photo, so a photo only its owner may read stays so.
use std::{
    fs::OpenOptions,
    io,
    path::{Path, PathBuf},
};

/// The most names tried for one copy: `photo.jpg`, `photo-2.jpg` and on.
const MAX_NAMES: u32 = 999;

/// Copies every photo into `folder` and returns the new paths; stops at the first photo that
/// cannot be copied and says which and why, after the copies already made.
pub fn copy_all(photos: &[PathBuf], folder: &Path) -> Result<Vec<PathBuf>, String> {
    let mut made = Vec::new();
    for photo in photos {
        match copy_into(photo, folder) {
            Ok(copy) => made.push(copy),
            Err(error) if made.is_empty() => return Err(error),
            Err(error) => {
                return Err(format!(
                    "Copied {} of {} photos; then {error}",
                    made.len(),
                    photos.len()
                ));
            }
        }
    }
    Ok(made)
}

/// Copies `photo` into `folder` under its own name, else the first free one of `name-2.jpg` on.
pub fn copy_into(photo: &Path, folder: &Path) -> Result<PathBuf, String> {
    let (mut source, _) = super::regular(photo, u64::MAX)
        .map_err(|e| format!("{} cannot be read: {e}", super::label(photo)))?;
    let stem = photo
        .file_stem()
        .map_or_else(|| "photo".into(), |s| s.to_string_lossy().into_owned());
    let extension = photo
        .extension()
        .map(|e| e.to_string_lossy().into_owned())
        .unwrap_or_default();
    for n in 1..=MAX_NAMES {
        let name = match (n, extension.is_empty()) {
            (1, true) => stem.clone(),
            (1, false) => format!("{stem}.{extension}"),
            (_, true) => format!("{stem}-{n}"),
            (_, false) => format!("{stem}-{n}.{extension}"),
        };
        let target = folder.join(name);
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
            if let Ok(info) = source.metadata() {
                options.mode(info.permissions().mode() & 0o666);
            }
        }
        let mut copy = match options.open(&target) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(format!("{} cannot take copies: {error}", folder.display())),
        };
        let written = io::copy(&mut source, &mut copy).and_then(|_| copy.sync_all());
        if let Err(error) = written {
            drop(copy);
            // One attempt; the copy was ours and is incomplete.
            let _ = std::fs::remove_file(&target);
            return Err(format!("copying {} stopped: {error}", super::label(photo)));
        }
        return Ok(target);
    }
    Err(format!(
        "{} has {MAX_NAMES} copies there already.",
        super::label(photo)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_take_a_free_name_and_never_replace() -> Result<(), String> {
        let base = std::env::temp_dir().join(format!("medley-copies-{}", std::process::id()));
        let (source, target) = (base.join("source"), base.join("target"));
        std::fs::create_dir_all(&source).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(&target).map_err(|e| e.to_string())?;
        let photo = source.join("beach.jpg");
        std::fs::write(&photo, b"photo bytes").map_err(|e| e.to_string())?;
        std::fs::write(target.join("beach.jpg"), b"other").map_err(|e| e.to_string())?;
        let copies = copy_all(&[photo.clone(), photo.clone()], &target)?;
        assert_eq!(
            copies,
            [target.join("beach-2.jpg"), target.join("beach-3.jpg")]
        );
        assert_eq!(
            std::fs::read(&copies[0]).map_err(|e| e.to_string())?,
            b"photo bytes"
        );
        let kept = std::fs::read(target.join("beach.jpg")).map_err(|e| e.to_string())?;
        assert_eq!(kept, b"other", "the file there stays");
        let partly = copy_all(&[photo, source.join("missing.jpg")], &target);
        assert!(partly.is_err_and(|e| e.starts_with("Copied 1 of 2 photos")));
        assert!(copy_into(&source.join("missing.jpg"), &target).is_err());
        std::fs::remove_dir_all(&base).map_err(|e| e.to_string())
    }
}
