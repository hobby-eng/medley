//! Finding moved photos again: an album still names a photo that is no longer at its path, so the
//! photo is looked for by its file name and size in a folder and the folders below it.
use super::{Error, Link};
use std::collections::HashMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// Most files one search looks at, and most folders it reads.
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
    /// The search left folders unread: it reached its limits or was told to stop.
    pub stopped: bool,
}

/// Looks for the missing photos in `folder` and below, drives mounted there included, as
/// `files::walk` walks them: no links, hidden folders or the system's own. `keep_going` is
/// asked as it goes; a search told to stop returns what it found so far, marked as stopped.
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
    let reach = crate::files::walk::Reach {
        deepest: MAX_DEPTH,
        folders: MAX_ENTRIES,
        // A moved photo may well be on a drive mounted below the chosen folder.
        mounted: true,
    };
    let walked = crate::files::walk::walk(folder, &reach, keep_going, &mut |entry| {
        entries += 1;
        if entries > MAX_ENTRIES {
            return false;
        }
        if let Some(indexes) = wanted.get(&entry.file_name())
            && let Ok(info) = entry.metadata()
        {
            for &i in indexes.iter().filter(|&&i| missing[i].size() == info.len()) {
                candidates[i].push(entry.path());
            }
        }
        true
    })
    .map_err(|e| Error::Unreadable(format!("{}: {e}", crate::files::label(folder))))?;
    found.unreadable = walked.unreadable;
    found.stopped = walked.stopped || walked.ended || walked.cut;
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
        let base = crate::files::scratch_folder("find");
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
