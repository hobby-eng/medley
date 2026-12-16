//! Exact duplicates: listed photos whose bytes are identical. Files of different sizes are never
//! read; files of the same size are compared by SHA-256.
use super::{AtomicU64, Ordering};
use crate::files;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

/// What identifies a file whatever its name: a second hard link to it is the same file, not a
/// duplicate. On Unix the device and inode; elsewhere the canonical path.
#[cfg(unix)]
fn identity(path: &Path, info: &std::fs::Metadata) -> Option<(u64, u64, PathBuf)> {
    use std::os::unix::fs::MetadataExt;
    let _ = path;
    Some((info.dev(), info.ino(), PathBuf::new()))
}
#[cfg(not(unix))]
fn identity(path: &Path, _info: &std::fs::Metadata) -> Option<(u64, u64, PathBuf)> {
    path.canonicalize().ok().map(|canonical| (0, 0, canonical))
}

/// Sets of two or more paths with the same content, in the order of their first path, and how
/// many files were too large to compare. The same file reached by two paths (a hard link or a
/// linked folder) counts once, so it can never pass for its own copy; symbolic links are left
/// out. Stops without a result when another folder is opened meanwhile.
pub(super) fn find(
    g: u64,
    paths: &[PathBuf],
    scan: &AtomicU64,
) -> Result<(Vec<Vec<PathBuf>>, usize), String> {
    let mut by_size: BTreeMap<u64, Vec<&PathBuf>> = BTreeMap::new();
    let mut seen = BTreeSet::new();
    for path in paths {
        if let Ok(info) = std::fs::symlink_metadata(path)
            && info.is_file()
            && identity(path, &info).is_some_and(|id| seen.insert(id))
        {
            by_size.entry(info.len()).or_default().push(path);
        }
    }
    let mut skipped = 0;
    let mut sets = Vec::new();
    for candidates in by_size.into_values().filter(|c| c.len() > 1) {
        let mut by_hash: BTreeMap<[u8; 32], Vec<PathBuf>> = BTreeMap::new();
        for path in candidates {
            if scan.load(Ordering::Relaxed) != g {
                return Ok((Vec::new(), 0));
            }
            match digest(path) {
                Ok(hash) => by_hash.entry(hash).or_default().push(path.clone()),
                Err(_) => skipped += 1,
            }
        }
        sets.extend(by_hash.into_values().filter(|set| set.len() > 1));
    }
    for set in &mut sets {
        set.sort();
    }
    sets.sort();
    Ok((sets, skipped))
}

/// The SHA-256 of a file read within the photo size limit.
pub(super) fn digest(path: &Path) -> Result<[u8; 32], String> {
    Ok(Sha256::digest(files::read_preview(path)?).into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_identical_bytes_count_as_duplicates() -> Result<(), String> {
        let mut nonce = [0_u8; 8];
        getrandom::fill(&mut nonce).map_err(|e| e.to_string())?;
        let base =
            std::env::temp_dir().join(format!("medley-dupes-{:x}", u64::from_le_bytes(nonce)));
        std::fs::create_dir(&base).map_err(|e| e.to_string())?;
        let result = (|| {
            let write = |name: &str, bytes: &[u8]| -> Result<PathBuf, String> {
                let path = base.join(name);
                std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
                Ok(path)
            };
            let a = write("a.jpg", b"public bytes one")?;
            let b = write("b.jpg", b"public bytes one")?;
            let c = write("c.jpg", b"public bytes two")?;
            let d = write("d.jpg", b"short")?;
            let scan = AtomicU64::new(3);
            let link = base.join("link.jpg");
            std::fs::hard_link(&c, &link).map_err(|e| e.to_string())?;
            let (sets, skipped) = find(3, &[c.clone(), b.clone(), d, a.clone(), link], &scan)?;
            assert_eq!(
                sets,
                vec![vec![a.clone(), b.clone()]],
                "a hard link is not a copy"
            );
            assert_eq!(skipped, 0);
            scan.store(4, Ordering::Relaxed);
            assert!(
                find(3, &[a, b, c], &scan)?.0.is_empty(),
                "a newer folder stops the search"
            );
            Ok(())
        })();
        std::fs::remove_dir_all(&base).map_err(|e| e.to_string())?;
        result
    }
}
