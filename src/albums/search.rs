//! Finding moved photos again: an album still names a photo that is no longer at its path, so the
//! photo is looked for by its file name and size in a folder and the folders below it.
use super::{Error, Link};
use std::collections::HashMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// Most folder entries one search reads.
pub const MAX_ENTRIES: usize = 200_000;
/// Deepest folder level below the chosen one that a search enters.
pub const MAX_DEPTH: usize = 16;

/// What a search found.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Found {
    /// Each missing path with the one file that has its name and size.
    pub moves: Vec<(PathBuf, PathBuf)>,
    /// Missing photos with more than one file of their name and size; they stay missing.
    pub ambiguous: usize,
    /// Folders that could not be read; photos in them may not have been found.
    pub unreadable: usize,
    /// The search ended at [`MAX_ENTRIES`] or because it was told to stop.
    pub stopped: bool,
}

/// Looks for the missing photos in `folder` and below, without following links or entering
/// hidden folders. `keep_going` is asked before each folder; a search told to stop returns what
/// it found so far, marked as stopped.
pub fn find_again(
    missing: &[Link],
    folder: &Path,
    keep_going: &dyn Fn() -> bool,
) -> Result<Found, Error> {
    let mut wanted: HashMap<OsString, Vec<usize>> = HashMap::new();
    for (index, link) in missing.iter().enumerate() {
        if let Some(name) = link.path().file_name() {
            wanted.entry(name.to_owned()).or_default().push(index);
        }
    }
    let mut candidates: Vec<Vec<PathBuf>> = vec![Vec::new(); missing.len()];
    let mut found = Found::default();
    let mut entries = 0_usize;
    let mut stack = vec![(folder.to_path_buf(), 0_usize)];
    while let Some((dir, depth)) = stack.pop() {
        if !keep_going() {
            found.stopped = true;
            break;
        }
        let listing = match std::fs::read_dir(&dir) {
            Ok(listing) => listing,
            Err(e) if depth == 0 => {
                return Err(Error::Unreadable(format!(
                    "{}: {e}",
                    crate::files::label(&dir)
                )));
            }
            Err(_) => {
                found.unreadable += 1;
                continue;
            }
        };
        for entry in listing.filter_map(Result::ok) {
            entries += 1;
            if entries > MAX_ENTRIES {
                found.stopped = true;
                break;
            }
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let name = entry.file_name();
            if kind.is_dir() && depth < MAX_DEPTH && !name.to_string_lossy().starts_with('.') {
                stack.push((entry.path(), depth + 1));
            } else if kind.is_file()
                && let Some(indexes) = wanted.get(&name)
                && let Ok(info) = entry.metadata()
            {
                for &i in indexes.iter().filter(|&&i| missing[i].size() == info.len()) {
                    candidates[i].push(entry.path());
                }
            }
        }
        if found.stopped {
            break;
        }
    }
    for (link, places) in missing.iter().zip(candidates) {
        match places.as_slice() {
            [one] => found.moves.push((link.path().to_owned(), one.clone())),
            [] => {}
            _ => found.ambiguous += 1,
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moved_photos_are_found_by_name_and_size() -> Result<(), Box<dyn std::error::Error>> {
        let mut nonce = [0_u8; 8];
        getrandom::fill(&mut nonce)?;
        let base =
            std::env::temp_dir().join(format!("medley-find-{:x}", u64::from_le_bytes(nonce)));
        let result = (|| -> Result<(), Box<dyn std::error::Error>> {
            for folder in ["new/deep", "other", ".hidden"] {
                std::fs::create_dir_all(base.join(folder))?;
            }
            std::fs::write(base.join("new/deep/a.jpg"), b"12345")?;
            std::fs::write(base.join("other/a.jpg"), b"1234")?;
            std::fs::write(base.join("new/b.jpg"), b"xy")?;
            std::fs::write(base.join("other/b.jpg"), b"zw")?;
            std::fs::write(base.join(".hidden/c.jpg"), b"c")?;
            let missing = [
                Link::new("/gone/a.jpg".into(), 5),
                Link::new("/gone/b.jpg".into(), 2),
                Link::new("/gone/c.jpg".into(), 1),
            ];
            let found = find_again(&missing, &base, &|| true)?;
            assert_eq!(
                found.moves,
                vec![(PathBuf::from("/gone/a.jpg"), base.join("new/deep/a.jpg"))]
            );
            assert_eq!(
                found.ambiguous, 1,
                "two files are called b.jpg and have 2 bytes"
            );
            assert!(!found.stopped);
            let stopped = find_again(&missing, &base, &|| false)?;
            assert!(stopped.stopped && stopped.moves.is_empty());
            assert!(find_again(&missing, &base.join("absent"), &|| true).is_err());
            Ok(())
        })();
        std::fs::remove_dir_all(&base)?;
        result
    }
}
