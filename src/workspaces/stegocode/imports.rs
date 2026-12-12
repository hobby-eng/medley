//! Bounded carrier admission, before any file is read as a public image.
use std::path::{Path, PathBuf};

pub(super) fn jpeg(path: &Path) -> bool {
    path.extension()
        .and_then(|s| s.to_str())
        .is_some_and(|s| s.eq_ignore_ascii_case("jpg") || s.eq_ignore_ascii_case("jpeg"))
}
pub(super) fn folder(path: &Path) -> Result<Vec<PathBuf>, String> {
    let mut files = Vec::new();
    for (index, entry) in std::fs::read_dir(path)
        .map_err(|e| e.to_string())?
        .enumerate()
    {
        if index >= 4096 {
            return Err("This folder has more than 4096 entries. Choose a smaller folder.".into());
        }
        let entry = entry.map_err(|e| e.to_string())?;
        if entry.file_type().map_err(|e| e.to_string())?.is_file() && jpeg(&entry.path()) {
            files.push(entry.path());
            if files.len() > crate::files::MAX_PHOTOS {
                return Err("Choose at most 256 JPEG photos.".into());
            }
        }
    }
    files.sort();
    Ok(files)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unrelated_payload_extensions_are_not_carriers() {
        assert!(jpeg(Path::new("public.JPEG")));
        assert!(jpeg(Path::new("public.jpg")));
        for value in ["public.backup", "public.png", "public.jpg.backup", "public"] {
            assert!(!jpeg(Path::new(value)));
        }
    }
}
