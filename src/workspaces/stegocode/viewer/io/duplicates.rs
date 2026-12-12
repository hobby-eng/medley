//! Exact duplicates: listed photos whose bytes are identical. Files of different sizes are never
//! read; files of the same size are compared by SHA-256.
use super::{AtomicU64, Ordering};
use crate::files;
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, path::PathBuf};

/// Sets of two or more paths with the same content, in the order of their first path. Stops
/// without a result when another folder is opened meanwhile.
pub(super) fn find(
    g: u64,
    paths: &[PathBuf],
    scan: &AtomicU64,
) -> Result<Vec<Vec<PathBuf>>, String> {
    let mut by_size: BTreeMap<u64, Vec<&PathBuf>> = BTreeMap::new();
    for path in paths {
        if let Ok(info) = std::fs::metadata(path)
            && info.is_file()
        {
            by_size.entry(info.len()).or_default().push(path);
        }
    }
    let mut sets = Vec::new();
    for candidates in by_size.into_values().filter(|c| c.len() > 1) {
        let mut by_hash: BTreeMap<[u8; 32], Vec<PathBuf>> = BTreeMap::new();
        for path in candidates {
            if scan.load(Ordering::Relaxed) != g {
                return Ok(Vec::new());
            }
            let bytes = files::read_preview(path)?;
            by_hash
                .entry(Sha256::digest(&bytes).into())
                .or_default()
                .push(path.clone());
        }
        sets.extend(by_hash.into_values().filter(|set| set.len() > 1));
    }
    for set in &mut sets {
        set.sort();
    }
    sets.sort();
    Ok(sets)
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
            let sets = find(3, &[c.clone(), b.clone(), d, a.clone()], &scan)?;
            assert_eq!(sets, vec![vec![a.clone(), b.clone()]]);
            scan.store(4, Ordering::Relaxed);
            assert!(
                find(3, &[a, b, c], &scan)?.is_empty(),
                "a newer folder stops the search"
            );
            Ok(())
        })();
        std::fs::remove_dir_all(&base).map_err(|e| e.to_string())?;
        result
    }
}
