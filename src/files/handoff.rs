//! Read-only copies of a photo handed to another program, so that program never gets the
//! original to write: a hex editor that saves changes the copy's name, never the photo.
//!
//! The copies live in `$XDG_RUNTIME_DIR/medley/handoff/<process>/<n>/`, keeping the photo's
//! name. The runtime folder belongs to this account alone and is cleared by the system when the
//! session ends; on Linux it is held in memory, so a copy is at most `LARGEST` bytes and a Medley
//! keeps its newest `KEPT` copies. Each copy is mode 0400 inside folders of mode 0700. Medley
//! removes its own copies when it ends, and at start those of a Medley that is no longer running.
//! Without a runtime folder no copy is made and nothing is handed over.
use std::io::{self, Read};
use std::path::{Path, PathBuf};

/// The largest file copied: the runtime folder is memory shared with the whole session.
const LARGEST: u64 = 512 * 1024 * 1024;

/// How many copies one Medley keeps; making another removes the oldest.
const KEPT: usize = 3;

/// The folder of every Medley's hand-off copies, when the runtime folder is set.
fn root() -> Option<PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|folder| folder.is_absolute())
        .map(|folder| folder.join("medley").join("handoff"))
}

/// The folder of this process's copies.
fn own(root: &Path) -> PathBuf {
    root.join(std::process::id().to_string())
}

/// Makes a read-only copy of the photo and returns where it is.
pub fn copy(photo: &Path) -> Result<PathBuf, String> {
    let root = root().ok_or_else(|| {
        "There is no private runtime folder (XDG_RUNTIME_DIR) for a read-only copy, so nothing \
         was opened."
            .to_owned()
    })?;
    copy_in(&root, photo)
}

/// `copy` under the given folder of copies.
fn copy_in(root: &Path, photo: &Path) -> Result<PathBuf, String> {
    // The runtime folder must exist already: one made here could sit where others may write.
    let runtime = root
        .ancestors()
        .nth(2)
        .ok_or_else(|| "The runtime folder is missing.".to_owned())?;
    if !runtime.is_dir() {
        return Err(format!("{} is not a folder.", super::label(runtime)));
    }
    super::owner::check_private(runtime)?;
    let own = own(root);
    super::owner::folder(&own)?;
    // Every folder from the runtime folder down must be this account's own, checked once they
    // all exist.
    for folder in own.ancestors().take(4) {
        super::owner::check_private(folder)?;
    }
    let name = photo
        .file_name()
        .ok_or_else(|| "The photo has no file name.".to_owned())?;
    let source = open_regular(photo).map_err(|e| format!("{}: {e}", super::label(photo)))?;
    let size = source.metadata().map_err(|e| e.to_string())?.len();
    if size > LARGEST {
        return Err(format!(
            "{} is larger than {}, too large for a read-only copy in memory; nothing was opened.",
            super::label(photo),
            super::size_text(LARGEST)
        ));
    }
    keep_newest(&own, KEPT - 1);
    // The runtime folder is memory the whole session shares: a copy may take a quarter of what
    // is free there at most.
    if let Some(free) = free_space(&own)
        && size.saturating_mul(4) > free
    {
        return Err(format!(
            "There is too little free memory in the session's runtime folder for a copy of {}; \
             nothing was opened.",
            super::label(photo)
        ));
    }
    let folder = fresh_folder(&own).map_err(|e| e.to_string())?;
    let target = folder.join(name);
    let mut source = source.take(LARGEST);
    super::fresh::new_file(&target, |file| {
        io::copy(&mut source, file)?;
        file.set_permissions(read_only(file)?)
    })
    .map_err(|error| {
        remove(&folder);
        error.to_string()
    })?;
    Ok(target)
}

/// Removes all but the `count` newest numbered folders of copies.
fn keep_newest(own: &Path, count: usize) {
    let Ok(entries) = std::fs::read_dir(own) else {
        return;
    };
    let mut numbers: Vec<u32> = entries
        .flatten()
        .filter_map(|entry| entry.file_name().to_str()?.parse().ok())
        .collect();
    numbers.sort_unstable();
    let old = numbers.len().saturating_sub(count);
    for number in &numbers[..old] {
        remove(&own.join(number.to_string()));
    }
}

/// The bytes free for this account on the file system that holds `folder`, when it can be told.
#[cfg(unix)]
#[allow(
    unsafe_code,
    reason = "statvfs is a foreign function; the call has its SAFETY comment"
)]
#[allow(
    clippy::useless_conversion,
    reason = "the block counts are 32-bit on some systems"
)]
fn free_space(folder: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    let path = std::ffi::CString::new(folder.as_os_str().as_bytes()).ok()?;
    let mut stats = std::mem::MaybeUninit::<libc::statvfs>::uninit();
    // SAFETY: `path` is a NUL-terminated string that lives through the call, and `stats` points
    // at memory for one statvfs, which the call fills when it returns 0.
    let done = unsafe { libc::statvfs(path.as_ptr(), stats.as_mut_ptr()) };
    if done != 0 {
        return None;
    }
    // SAFETY: the call returned 0, so it filled `stats`.
    let stats = unsafe { stats.assume_init() };
    u64::from(stats.f_bavail).checked_mul(u64::from(stats.f_frsize))
}

#[cfg(not(unix))]
fn free_space(_folder: &Path) -> Option<u64> {
    None
}

/// A new numbered folder for one copy, so every copy keeps the photo's own name.
fn fresh_folder(parent: &Path) -> io::Result<PathBuf> {
    #[cfg(unix)]
    let builder = {
        let mut builder = std::fs::DirBuilder::new();
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        builder
    };
    #[cfg(not(unix))]
    let builder = std::fs::DirBuilder::new();
    // After the newest, so a removed old folder's number is never taken again.
    let newest = std::fs::read_dir(parent)?
        .flatten()
        .filter_map(|entry| entry.file_name().to_str()?.parse::<u32>().ok())
        .max()
        .unwrap_or(0);
    for n in newest.saturating_add(1)..newest.saturating_add(100) {
        let folder = parent.join(n.to_string());
        match builder.create(&folder) {
            Ok(()) => return Ok(folder),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::other(
        "too many copies; restart Medley to clear them",
    ))
}

/// Opens a regular file without waiting, so a pipe put in the photo's place never holds Medley.
fn open_regular(path: &Path) -> io::Result<std::fs::File> {
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::custom_flags(&mut options, libc::O_NONBLOCK);
    let file = options.open(path)?;
    if file.metadata()?.is_file() {
        Ok(file)
    } else {
        Err(io::Error::other("not a regular file"))
    }
}

/// Read for the owner only.
fn read_only(file: &std::fs::File) -> io::Result<std::fs::Permissions> {
    let mut permissions = file.metadata()?.permissions();
    #[cfg(unix)]
    std::os::unix::fs::PermissionsExt::set_mode(&mut permissions, 0o400);
    #[cfg(not(unix))]
    permissions.set_readonly(true);
    Ok(permissions)
}

/// Removes this Medley's copies, when it ends.
pub fn clear_own() {
    if let Some(root) = root() {
        remove(&own(&root));
    }
}

/// Removes the copies of every Medley that is no longer running, when one starts.
pub fn clear_stale() {
    if let Some(root) = root() {
        clear_stale_in(&root);
    }
}

/// `clear_stale` under the given folder of copies.
fn clear_stale_in(root: &Path) {
    if super::owner::check_private(root).is_err() {
        return;
    }
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let running = name
            .to_str()
            .and_then(|n| n.parse::<u32>().ok())
            .is_some_and(running);
        if !running {
            remove(&entry.path());
        }
    }
}

/// Whether a process with this number runs. Only Linux can tell; elsewhere copies stay for the
/// system to clear.
fn running(process: u32) -> bool {
    // Only a /proc that shows this process under its own number can tell; another one, or none,
    // keeps every copy.
    let own = std::fs::read_link("/proc/self")
        .ok()
        .is_some_and(|link| link == Path::new(&std::process::id().to_string()));
    if cfg!(target_os = "linux") && own {
        Path::new("/proc").join(process.to_string()).exists()
    } else {
        true
    }
}

/// Removes a folder of copies; links inside are removed, never followed.
fn remove(folder: &Path) {
    match std::fs::symlink_metadata(folder) {
        Ok(info) if info.is_dir() => {
            let _ = std::fs::remove_dir_all(folder);
        }
        Ok(_) => {
            let _ = std::fs::remove_file(folder);
        }
        Err(_) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A new folder of the test's own, which it removes at the end.
    fn base(tag: &str) -> PathBuf {
        let mut nonce = [0_u8; 8];
        getrandom::fill(&mut nonce).unwrap();
        let folder =
            std::env::temp_dir().join(format!("medley-{tag}-{:x}", u64::from_le_bytes(nonce)));
        super::super::owner::folder(&folder).unwrap();
        folder
    }

    #[test]
    fn a_copy_is_read_only_keeps_the_name_and_goes_with_its_medley() {
        let base = base("handoff");
        let root = base.join("medley").join("handoff");
        let photo = base.join("photo.jpg");
        std::fs::write(&photo, b"bytes").unwrap();
        let first = copy_in(&root, &photo).unwrap();
        let second = copy_in(&root, &photo).unwrap();
        assert_ne!(first, second, "a second copy never replaces the first");
        assert_eq!(first.file_name(), photo.file_name());
        assert!(first.starts_with(own(&root)));
        assert_eq!(std::fs::read(&first).unwrap(), b"bytes");
        assert!(std::fs::metadata(&first).unwrap().permissions().readonly());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode(&first), 0o400);
            assert_eq!(mode(&root), 0o700);
            assert_eq!(mode(&own(&root)), 0o700);
        }
        assert_eq!(
            std::fs::read(&photo).unwrap(),
            b"bytes",
            "the photo stays as it was"
        );
        let third = copy_in(&root, &photo).unwrap();
        let fourth = copy_in(&root, &photo).unwrap();
        assert!(!first.exists(), "only the newest copies stay");
        assert!(second.exists() && third.exists() && fourth.exists());
        let first = fourth;

        // A Medley that no longer runs leaves copies; the next one removes them, not its own.
        let gone = root.join("4294967295");
        std::fs::create_dir(&gone).unwrap();
        std::fs::write(gone.join("old.jpg"), b"old").unwrap();
        clear_stale_in(&root);
        if cfg!(target_os = "linux") {
            assert!(!gone.exists(), "a stopped Medley's copies go");
        }
        assert!(first.exists(), "a running Medley's copies stay");
        remove(&own(&root));
        assert!(!own(&root).exists());
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn only_a_regular_file_is_copied() {
        let base = base("handoff-kinds");
        let root = base.join("medley").join("handoff");
        let missing = copy_in(&root, &base.join("missing.jpg")).unwrap_err();
        assert!(missing.contains("missing.jpg"), "{missing}");
        let folder = copy_in(&root, &base).unwrap_err();
        assert!(folder.contains("not a regular file"), "{folder}");
        let elsewhere = base.join("missing").join("medley").join("handoff");
        assert!(
            copy_in(&elsewhere, &base.join("x.jpg")).is_err(),
            "no runtime folder"
        );
        assert!(!base.join("missing").exists(), "and none is made");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let photo = base.join("photo.jpg");
            std::fs::write(&photo, b"bytes").unwrap();
            std::fs::set_permissions(&base, std::fs::Permissions::from_mode(0o770)).unwrap();
            let open = copy_in(&root, &photo).unwrap_err();
            assert!(open.contains("others may write"), "{open}");
            std::fs::set_permissions(&base, std::fs::Permissions::from_mode(0o700)).unwrap();
        }
        std::fs::remove_dir_all(&base).unwrap();
    }
}
