//! The model files Medley fetches on a click for faces, for text, for translations and for the
//! subject of a photo: what each is, where it comes from and the bytes it must have, the folder
//! they live in, their check and their fetch.
use sha2::{Digest, Sha256};
use std::{
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};

/// A model file: what it is, where it comes from, and the bytes it must have.
pub struct ModelFile {
    #[cfg_attr(
        not(any(feature = "faces", feature = "ocr", feature = "subject")),
        allow(dead_code, reason = "translation names the two languages instead")
    )]
    pub name: &'static str,
    pub file: &'static str,
    /// Read only by the fetch, which a build without `network` leaves out.
    #[cfg_attr(not(feature = "network"), allow(dead_code))]
    pub address: &'static str,
    pub size: u64,
    pub sha256: &'static str,
}

impl ModelFile {
    /// Whether the file is in `folder` with its size; its bytes are checked when it loads.
    pub fn present(&self, folder: &Path) -> bool {
        std::fs::metadata(folder.join(self.file))
            .is_ok_and(|meta| meta.is_file() && meta.len() == self.size)
    }

    /// The file's bytes from `folder`, refused when they are not the expected ones; `missing`
    /// says what a person hears when it is not there.
    pub fn read(&self, folder: &Path, missing: impl Fn() -> String) -> Result<Vec<u8>, String> {
        let bytes = std::fs::read(folder.join(self.file)).map_err(|_| missing())?;
        if sha256_hex(&bytes) != self.sha256 {
            return Err(format!(
                "{} is not the expected file; download it again.",
                self.file
            ));
        }
        Ok(bytes)
    }
}

/// Fetches into `folder` those of `files` that are missing or not the expected ones; `say` hears
/// which file comes, how many megabytes of it are here and how many it has. `stop` set ends it.
#[cfg(feature = "network")]
pub fn fetch<'a>(
    folder: &Path,
    files: impl IntoIterator<Item = &'a ModelFile>,
    stop: &AtomicBool,
    mut say: impl FnMut(&ModelFile, u64, u64),
) -> Result<(), String> {
    const MEGABYTE: u64 = 1_048_576;
    crate::files::owner::folder(folder)?;
    drop_old_parts(folder);
    for file in files {
        let into = folder.join(file.file);
        if file.present(folder)
            && std::fs::read(&into).is_ok_and(|bytes| sha256_hex(&bytes) == file.sha256)
        {
            continue;
        }
        let wanted = crate::network::Wanted {
            address: file.address,
            size: file.size,
            sha256: file.sha256,
        };
        let mut shown = u64::MAX;
        crate::network::fetch(&wanted, &into, stop, |received| {
            // A line each megabyte is enough.
            if received / MEGABYTE != shown {
                shown = received / MEGABYTE;
                say(file, shown, file.size.div_ceil(MEGABYTE));
            }
        })?;
    }
    Ok(())
}

#[cfg(not(feature = "network"))]
pub fn fetch<'a>(
    _folder: &Path,
    _files: impl IntoIterator<Item = &'a ModelFile>,
    _stop: &AtomicBool,
    _say: impl FnMut(&ModelFile, u64, u64),
) -> Result<(), String> {
    Err("This Medley does not go online: put the model files in the folder by hand.".into())
}

/// Takes away the parts a download left a day ago or more, when Medley stopped in the middle; a
/// part of a fetch still under way, as in another window, stays.
#[cfg(feature = "network")]
fn drop_old_parts(folder: &Path) {
    const DAY: std::time::Duration = std::time::Duration::from_secs(24 * 3600);
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let old = entry
            .metadata()
            .and_then(|meta| meta.modified())
            .ok()
            .and_then(|time| std::time::SystemTime::now().duration_since(time).ok())
            .is_some_and(|age| age > DAY);
        if old && name.starts_with(".medley-") && name.ends_with(".part") {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// `$XDG_DATA_HOME/medley/models`, by default `~/.local/share/medley/models`.
pub fn model_folder() -> Option<PathBuf> {
    crate::files::base_folder(crate::files::BaseFolder::Data)
        .map(|data| data.join("medley").join("models"))
}

/// The SHA-256 of bytes, as lowercase hex.
fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_file_is_known_by_the_hash_everybody_knows() {
        assert_eq!(
            super::sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
