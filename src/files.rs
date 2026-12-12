//! Explicit host-side file choices and bounded transfers to the pathless worker.

use secret_protection_core::{
    PublishError, Secret, displayable_os, publish_new_file, publish_new_folder,
};
use sha2::{Digest as _, Sha256};
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use crate::jobs::{Inputs, OutputFile};

const MAX_PHOTO_BYTES: u64 = 64 * 1024 * 1024;
const MAX_PAYLOAD_BYTES: u64 = 32 * 1024 * 1024;
pub(crate) const MAX_PHOTOS: usize = 256;
#[path = "files/chooser.rs"]
mod chooser;

#[derive(Default)]
pub struct Sources {
    pub covers: Vec<PathBuf>,
    pub cover_hashes: Vec<[u8; 32]>,
    pub additional: Option<PathBuf>,
    pub payload: Option<PathBuf>,
    pub decoy: Option<PathBuf>,
    pub output: Option<PathBuf>,
}

pub fn load(
    sources: &Sources,
    mut inputs: Inputs,
    operation: u8,
    use_decoy: bool,
    check_stop: impl Fn() -> Result<(), String>,
) -> Result<Inputs, String> {
    check_stop()?;
    if sources.covers.len() > MAX_PHOTOS {
        return Err(format!("Choose at most {MAX_PHOTOS} photos."));
    }
    if matches!(operation, 6 | 7) {
        return Ok(inputs);
    }
    let mut reserved = 1024 * 1024_u64;
    let budget = secret_protection_core::available_memory()
        .map(|bytes| (bytes / 3).min(512 * 1024 * 1024))
        .ok_or_else(|| "Cannot confirm memory available for input.".to_owned())?;
    if !sources.cover_hashes.is_empty() && sources.cover_hashes.len() != sources.covers.len() {
        return Err("The photo selection changed; add the photos again.".into());
    }
    for (index, path) in sources.covers.iter().enumerate() {
        check_stop()?;
        let bytes = read_photo(path, &mut reserved, budget)?;
        if let Some(expected) = sources.cover_hashes.get(index) {
            let actual: [u8; 32] = Sha256::digest(&bytes).into();
            if *expected != actual {
                return Err("A photo changed on disk; remove it and add it again.".into());
            }
        }
        inputs.covers.push(bytes);
    }
    if let Some(path) = &sources.additional {
        check_stop()?;
        inputs.additional = Some(read_photo(path, &mut reserved, budget)?);
    }
    if matches!(operation, 1 | 2) {
        if let Some(path) = &sources.payload {
            check_stop()?;
            (inputs.payload, inputs.payload_name) = read_payload(path, &mut reserved, budget)?;
        }
        if use_decoy && let Some(path) = &sources.decoy {
            check_stop()?;
            (inputs.decoy_payload, inputs.decoy_name) = read_payload(path, &mut reserved, budget)?;
        }
    }
    Ok(inputs)
}

/// Read a public preview using the same bounds as job input.
pub fn read_preview(path: &Path) -> Result<Vec<u8>, String> {
    read_photo(path, &mut 0, 64 * 1024 * 1024)
}

/// Check a payload and return its length without reading its contents.
pub fn payload_size(path: &Path) -> Result<usize, String> {
    let (_, size) = regular(path, MAX_PAYLOAD_BYTES).map_err(|e| e.to_string())?;
    usize::try_from(size).map_err(|e| e.to_string())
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

fn read_payload(path: &Path, reserved: &mut u64, budget: u64) -> Result<(Secret, Secret), String> {
    let (mut file, expected) =
        regular(path, MAX_PAYLOAD_BYTES).map_err(|error| error.to_string())?;
    *reserved = reserved
        .checked_add(expected)
        .ok_or_else(|| "The selected input is too large.".to_owned())?;
    if *reserved > budget {
        return Err("The photos and payload exceed the input-memory budget.".into());
    }
    let length = usize::try_from(expected).map_err(|error| error.to_string())?;
    let mut bytes = Secret::try_zeroed(length)
        .and_then(|b| b.require(crate::security::GUARANTEES))
        .map_err(|e| e.to_string())?;
    file.read_exact(bytes.as_mut_bytes())
        .map_err(|error| error.to_string())?;
    if file.metadata().map_err(|error| error.to_string())?.len() != expected {
        return Err("The payload size changed while it was read.".into());
    }
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("payload.bin");
    let mut kept = crate::security::buffer(name.len())?;
    kept.push(name.as_bytes())
        .map_err(|error| error.to_string())?;
    Ok((bytes, kept))
}

pub fn save(operation: u8, path: &Path, files: &[OutputFile]) -> Result<String, String> {
    let recovered;
    let path = if matches!(operation, 3 | 4) {
        let [only] = files else {
            return Err("Recovery must produce one file.".into());
        };
        recovered = recovery_path(path, &only.name)?;
        &recovered
    } else {
        path
    };
    let publication = if operation == 2 && files.len() != 1 {
        publish_new_folder(path, |folder| {
            for (position, output) in files.iter().enumerate() {
                let mut file = folder.new_file(format!("photo-{:03}.jpg", position + 1))?;
                file.write_all(output.bytes.as_bytes())?;
            }
            Ok(())
        })
    } else {
        let [only] = files else {
            return Err("The selected operation must produce one output file.".into());
        };
        publish_new_file(path, |file| file.write_all(only.bytes.as_bytes()))
    };
    let target = displayable_os(path.as_os_str());
    match publication {
        Ok(()) => Ok(format!("Saved to {target}.")),
        Err(PublishError::LeftStagingLink { staging, .. }) => {
            let staging = displayable_os(staging.as_os_str());
            Ok(format!(
                "Saved to {target}. Cleanup is incomplete at {staging}."
            ))
        }
        Err(PublishError::Replaced(_)) => Err(format!(
            "The output was published, but its identity at {target} could not be confirmed."
        )),
        Err(error) => Err(error.to_string()),
    }
}

/// Worker names are data, never relative paths or instructions to overwrite a file.
fn recovery_path(folder: &Path, name: &str) -> Result<PathBuf, String> {
    use std::path::Component;
    let mut parts = Path::new(name).components();
    if !folder.is_dir()
        || !matches!(parts.next(), Some(Component::Normal(_)))
        || parts.next().is_some()
        || name.contains(['/', '\\', ':'])
        || name.chars().any(char::is_control)
        || name.ends_with(['.', ' '])
    {
        return Err("The recovered filename or destination is not valid.".into());
    }
    Ok(folder.join(name))
}

/// The optional Linux file chooser runs in its own process with no secret arguments.
pub fn choose(role: i32, operation: i32) -> Result<Vec<String>, String> {
    chooser::choose(role, operation)
}

/// A file's name as the window shows it.
pub fn label(path: &Path) -> String {
    displayable_os(path.file_name().unwrap_or(path.as_os_str())).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn single_carrier_publishes_a_file_and_sets_publish_a_folder()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut nonce = [0; 8];
        getrandom::fill(&mut nonce)?;
        let base =
            std::env::temp_dir().join(format!("public-output-{:x}", u64::from_le_bytes(nonce)));
        std::fs::create_dir(&base)?;
        let output = || -> Result<OutputFile, String> {
            let mut bytes = crate::security::buffer(16)?;
            bytes.push(b"public JPEG").map_err(|e| e.to_string())?;
            Ok(OutputFile {
                name: "out.jpg".into(),
                bytes,
            })
        };
        let path = base.join("out.jpg");
        save(2, &path, &[output()?])?;
        assert!(path.is_file());
        assert!(save(2, &path, &[output()?]).is_err());
        let folder = base.join("set");
        save(2, &folder, &[output()?, output()?])?;
        assert!(folder.join("photo-001.jpg").is_file());
        assert!(folder.join("photo-002.jpg").is_file());
        let mut recovered = output()?;
        recovered.name = "public-original.backup".into();
        save(3, &base, &[recovered])?;
        assert!(base.join("public-original.backup").is_file());
        let mut collision = output()?;
        collision.name = "public-original.backup".into();
        assert!(save(4, &base, &[collision]).is_err());
        for name in [
            "../escape",
            "/escape",
            "..",
            "",
            "nested/file",
            "nested\\file",
        ] {
            assert!(recovery_path(&base, name).is_err());
        }
        std::fs::remove_file(base.join("public-original.backup"))?;
        std::fs::remove_file(path)?;
        std::fs::remove_file(folder.join("photo-001.jpg"))?;
        std::fs::remove_file(folder.join("photo-002.jpg"))?;
        std::fs::remove_dir(folder)?;
        std::fs::remove_dir(base)?;
        Ok(())
    }
    #[test]
    fn changed_carrier_is_refused_before_worker_submission()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut nonce = [0_u8; 8];
        getrandom::fill(&mut nonce)?;
        let path = std::env::temp_dir().join(format!(
            "stegocode-public-{:016x}.jpg",
            u64::from_le_bytes(nonce)
        ));
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)?;
        file.write_all(b"public changed carrier")?;
        drop(file);
        let sources = Sources {
            covers: vec![path.clone()],
            cover_hashes: vec![[0; 32]],
            ..Default::default()
        };
        let result = load(&sources, Inputs::empty()?, 2, false, || Ok(()));
        std::fs::remove_file(path)?;
        assert!(matches!(result, Err(e) if e.contains("changed on disk")));
        Ok(())
    }
}
