//! The batch's presets in `$XDG_CONFIG_HOME/medley/batch-presets.txt` (by default
//! `~/.config/medley/batch-presets.txt`). Until one is saved or removed there is no file, and the
//! first presets show.
use crate::files::{self, BaseFolder, owner};
use crate::media::batch::presets::{self, Preset};
use std::path::{Path, PathBuf};

/// The longest file read, in bytes: far more than the presets take.
const MAX_FILE: u64 = 1024 * 1024;

/// None in the tests, which leave the presets of the person alone.
fn file() -> Option<PathBuf> {
    if cfg!(test) {
        return None;
    }
    files::base_folder(BaseFolder::Config).map(|folder| folder.join("medley/batch-presets.txt"))
}

/// The presets kept, or why the file cannot be read.
pub(super) fn load() -> Result<Vec<Preset>, String> {
    file().map_or_else(|| Ok(presets::first()), |path| load_from(&path))
}

pub(super) fn save(kept: &[Preset]) -> Result<(), String> {
    let path = file().ok_or("There is no folder for the presets.")?;
    save_to(&path, kept)
}

fn load_from(path: &Path) -> Result<Vec<Preset>, String> {
    if path.symlink_metadata().is_err() {
        return Ok(presets::first());
    }
    if let Some(folder) = path.parent() {
        owner::check_private(folder)?;
    }
    let bytes =
        owner::read(path, MAX_FILE).map_err(|e| format!("The presets cannot be read: {e}"))?;
    let text = String::from_utf8(bytes).map_err(|_| "The presets' file is not text.")?;
    Ok(presets::read(&text))
}

fn save_to(path: &Path, kept: &[Preset]) -> Result<(), String> {
    let folder = path.parent().ok_or("There is no folder for the presets.")?;
    owner::folder(folder)?;
    owner::check_private(folder)?;
    let text = presets::write(kept);
    if text.len() as u64 > MAX_FILE {
        return Err("The presets would take more room than they have; take one out first.".into());
    }
    owner::replace(path, text.as_bytes(), owner::Flush::Synced)
        .map_err(|e| format!("The presets cannot be saved: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::batch::Chain;

    #[test]
    fn presets_stay_from_one_time_to_the_next() {
        let base = files::scratch_folder("batch-presets");
        let path = base.join("medley").join("batch-presets.txt");
        let first = load_from(&path).unwrap();
        assert_eq!(first, presets::first(), "none saved yet");
        let mut kept = first;
        kept.push(Preset::of("Mine", &Chain::default()));
        save_to(&path, &kept).unwrap();
        assert_eq!(load_from(&path).unwrap(), kept);
        save_to(&path, &[]).unwrap();
        assert!(load_from(&path).unwrap().is_empty(), "removed ones stay so");
        std::fs::write(&path, [0xff, 0xfe]).unwrap();
        assert!(load_from(&path).is_err());
        std::fs::remove_dir_all(&base).unwrap();
    }
}
