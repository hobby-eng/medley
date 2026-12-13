//! Files that only their owner may read: Medley's settings, its album and collection lists and
//! the thumbnail cache.
//!
//! Grants (CORE-55): new folders get mode 0700 and new files 0600, so other local accounts can
//! neither read nor change them; a folder that exists already keeps its mode. A file is replaced
//! by writing a new file beside it, created without following a link and without replacing
//! anything, and renaming it over the old one: a reader sees the old text or the new one, never
//! a mix, and a link at the name is replaced, not followed. Reads refuse a link at the last step
//! and anything but a regular file within a size limit. Anyone running as this account can still
//! read and change these files. The modes, the refused links and the check of who owns a folder
//! hold on Unix; a Windows or macOS build without them keeps the system's own defaults until
//! their backends set access lists.
use std::io::{Read, Write};
#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::path::Path;

/// How a replaced file reaches the disk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flush {
    /// Written through before the rename: lists and settings a person keeps.
    Synced,
    /// Left to the system: a cache that can be made again.
    Cached,
}

/// Creates `path` and its missing parents for the owner only.
pub fn folder(path: &Path) -> Result<(), String> {
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    builder.mode(0o700);
    builder
        .create(path)
        .map_err(|e| format!("{}: {e}", super::label(path)))
}

/// Refuses a folder that another account owns or that others may write to, since such an
/// account could plant or change what Medley reads from it. A folder that does not exist yet
/// passes: `folder` makes it private.
pub fn check_private(path: &Path) -> Result<(), String> {
    let label = super::label(path);
    match std::fs::metadata(path) {
        Ok(info) if !info.is_dir() => Err(format!("{label} is not a folder.")),
        #[cfg(unix)]
        Ok(info) if info.uid() != super::account::effective_uid() || info.mode() & 0o022 != 0 => {
            Err(format!(
                "{label} belongs to another account or others may write to it."
            ))
        }
        Ok(_) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("{label}: {e}")),
    }
}

/// Replaces the file at `path` with `bytes` in one step; the folder must exist.
pub fn replace(path: &Path, bytes: &[u8], flush: Flush) -> Result<(), String> {
    let mut nonce = [0_u8; 8];
    getrandom::fill(&mut nonce).map_err(|e| e.to_string())?;
    let staged = path.with_file_name(format!(
        ".{}.{:016x}.new",
        super::label(path),
        u64::from_le_bytes(nonce)
    ));
    let written = (|| {
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        options
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC);
        let mut file = options.open(&staged)?;
        file.write_all(bytes)?;
        if flush == Flush::Synced {
            file.sync_all()?;
        }
        std::fs::rename(&staged, path)
    })();
    written.map_err(|e| {
        // One attempt; the staged name is random, so a leftover never blocks a later save.
        let _ = std::fs::remove_file(&staged);
        format!("{}: {e}", super::label(path))
    })
}

/// The bytes of a regular file of at most `limit` bytes, read without following a link at its
/// last step.
pub fn read(path: &Path, limit: u64) -> std::io::Result<Vec<u8>> {
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    options.custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC | libc::O_NONBLOCK);
    let file = options.open(path)?;
    let info = file.metadata()?;
    if !info.is_file() || info.len() > limit {
        return Err(std::io::ErrorKind::InvalidData.into());
    }
    let mut bytes = Vec::new();
    file.take(limit).read_to_end(&mut bytes)?;
    Ok(bytes)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn files_are_for_the_owner_and_links_are_replaced_not_followed()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut nonce = [0_u8; 8];
        getrandom::fill(&mut nonce)?;
        let base =
            std::env::temp_dir().join(format!("medley-owner-{:x}", u64::from_le_bytes(nonce)));
        std::fs::create_dir(&base)?;
        let result = (|| -> Result<(), Box<dyn std::error::Error>> {
            let inner = base.join("a").join("b");
            folder(&inner)?;
            assert_eq!(
                std::fs::metadata(&inner)?.permissions().mode() & 0o777,
                0o700
            );
            let file = inner.join("list.txt");
            replace(&file, b"one", Flush::Synced)?;
            replace(&file, b"two", Flush::Cached)?;
            assert_eq!(read(&file, 3)?, b"two");
            assert!(read(&file, 2).is_err(), "over the limit");
            assert_eq!(
                std::fs::metadata(&file)?.permissions().mode() & 0o777,
                0o600
            );
            let target = base.join("elsewhere.txt");
            std::fs::write(&target, b"keep")?;
            let link = inner.join("linked.txt");
            std::os::unix::fs::symlink(&target, &link)?;
            assert!(read(&link, 64).is_err(), "a link is not followed");
            replace(&link, b"new", Flush::Synced)?;
            assert_eq!(std::fs::read(&target)?, b"keep");
            assert!(!std::fs::symlink_metadata(&link)?.file_type().is_symlink());
            assert_eq!(
                std::fs::read_dir(&inner)?.count(),
                2,
                "no staged file is left"
            );
            Ok(())
        })();
        std::fs::remove_dir_all(&base)?;
        result
    }
}
