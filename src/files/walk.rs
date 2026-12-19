//! A walk through a folder and the folders below it, level by level, so that a limit keeps the
//! nearest: hidden folders, links and the system's own folders are passed over, so that a link
//! leading back up never loops; drives and shares mounted below are passed over too unless the
//! walk is to enter them, so that a network share never holds it up. A mount point passed over
//! is known from the system's list and never touched.
use std::collections::{HashSet, VecDeque};
use std::fs::DirEntry;
use std::path::{Path, PathBuf};

/// How far a walk goes: how deep below its folder, how many folders it reads and whether it
/// enters drives and shares mounted below.
pub struct Reach {
    pub deepest: usize,
    pub folders: usize,
    pub mounted: bool,
}

/// How a walk ended.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Walked {
    /// The reach left folders unread.
    pub cut: bool,
    /// The visitor ended the walk.
    pub ended: bool,
    /// `go_on` stopped it.
    pub stopped: bool,
    /// Folders below that could not be read.
    pub unreadable: usize,
}

/// Folders passed over though they are not hidden by name: the Windows recycle bin and the
/// system's own.
const PASSED_OVER: [&str; 2] = ["$recycle.bin", "system volume information"];

/// Walks `root` and the folders below it, handing `visit` each file's entry, and stopping when
/// it returns false. `go_on` is asked before each folder is read and before each entry, and
/// stops the walk when it says no. An error when `root` itself cannot be read.
pub fn walk(
    root: &Path,
    reach: &Reach,
    go_on: &dyn Fn() -> bool,
    visit: &mut dyn FnMut(&DirEntry) -> bool,
) -> std::io::Result<Walked> {
    // The mount points below the folder, named as it was opened, through a link or not.
    let real = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let mounts: HashSet<PathBuf> = if reach.mounted {
        HashSet::new()
    } else {
        crate::platform::mounts::points()
            .into_iter()
            .filter_map(|mount| mount.strip_prefix(&real).ok().map(|below| root.join(below)))
            .collect()
    };
    let mut walked = Walked::default();
    let mut folders = VecDeque::from([(root.to_path_buf(), 0)]);
    let mut seen = 1;
    while let Some((folder, depth)) = folders.pop_front() {
        if !go_on() {
            walked.stopped = true;
            return Ok(walked);
        }
        let entries = match std::fs::read_dir(&folder) {
            Ok(entries) => entries,
            Err(error) if folder == root => return Err(error),
            Err(_) => {
                walked.unreadable += 1;
                continue;
            }
        };
        for entry in entries {
            if !go_on() {
                walked.stopped = true;
                return Ok(walked);
            }
            let Ok(entry) = entry else { continue };
            // A mount point before anything that could look at it.
            if mounts.contains(&entry.path()) {
                continue;
            }
            // The entry's own type: a link is neither a file nor a folder here.
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_file() {
                if !visit(&entry) {
                    walked.ended = true;
                    return Ok(walked);
                }
            } else if kind.is_dir() {
                let name = entry.file_name().to_string_lossy().to_lowercase();
                if name.starts_with('.') || PASSED_OVER.contains(&name.as_str()) {
                    continue;
                }
                if depth == reach.deepest || seen == reach.folders {
                    walked.cut = true;
                    continue;
                }
                seen += 1;
                folders.push_back((entry.path(), depth + 1));
            }
        }
    }
    Ok(walked)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_walk_goes_level_by_level_past_hidden_folders_and_links() -> std::io::Result<()> {
        let base = crate::files::scratch_folder("walk");
        let result = (|| {
            for (path, bytes) in [
                ("a.jpg", "a"),
                ("trip/b.jpg", "b"),
                ("trip/day/c.jpg", "c"),
                (".hidden/d.jpg", "d"),
            ] {
                let path = base.join(path);
                std::fs::create_dir_all(path.parent().unwrap_or(&base))?;
                std::fs::write(path, bytes)?;
            }
            #[cfg(unix)]
            std::os::unix::fs::symlink(&base, base.join("trip/back"))?;
            let mut seen = Vec::new();
            let all = Reach {
                deepest: 16,
                folders: 100,
                mounted: false,
            };
            let walked = walk(&base, &all, &|| true, &mut |entry| {
                seen.push(entry.file_name().to_string_lossy().into_owned());
                true
            })?;
            assert_eq!(
                seen,
                ["a.jpg", "b.jpg", "c.jpg"],
                "nearest first, hidden and links passed"
            );
            assert_eq!(walked, Walked::default());
            let near = Reach {
                deepest: 1,
                folders: 100,
                mounted: false,
            };
            let mut count = 0;
            let walked = walk(&base, &near, &|| true, &mut |_| {
                count += 1;
                true
            })?;
            assert_eq!((count, walked.cut), (2, true), "trip/day is past the reach");
            let walked = walk(&base, &all, &|| true, &mut |_| false)?;
            assert!(walked.ended);
            let walked = walk(&base, &all, &|| false, &mut |_| true)?;
            assert!(walked.stopped);
            assert!(walk(&base.join("absent"), &all, &|| true, &mut |_| true).is_err());
            Ok(())
        })();
        std::fs::remove_dir_all(&base)?;
        result
    }
}
