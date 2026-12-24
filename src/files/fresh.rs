//! New files that never replace anything: a save appears whole at a free name or not at all, and
//! a rename refuses a taken name in the same call where the system can. Medley's own, used in
//! every build, so a build without StegoCode needs no Secret Protection Core; its behaviour follows
//! that library's `publish_new_file` and `rename_new`, without its staging folder held open
//! through the save. A file is the user's alone (mode 0600 on Unix) unless the caller grants
//! more with `new_file_granting`, as a copy of a photo does.
//!
//! Grants (CORE-55): the file is staged in the target folder under a hidden random name, so
//! whoever may write in that folder can see the name and, where the folder lets them (no sticky
//! bit), put something else there before it takes the final name. On Unix the saved name is then
//! checked against the file Medley wrote, and a swap is reported, not hidden; the folder is the
//! person's own choice of place, as for any save there.
#![allow(
    unsafe_code,
    reason = "renameat2, renameatx_np and MoveFileExW are foreign functions; each call has its \
              SAFETY comment"
)]

use std::fs::{File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};

/// Why a new file was not written, or was written with something left over.
#[derive(Debug)]
pub enum NewFileError {
    /// Something is at the name already, or took it meanwhile; nothing was replaced.
    Taken(PathBuf),
    /// The system refused, or the writing failed; nothing is at the name.
    Io(io::Error),
    /// The file was saved, but its hidden staged name beside it could not be removed: a second
    /// name of the same file, or what was put there instead.
    LeftBehind { staged: PathBuf, error: io::Error },
    /// Something else took the staged name before it was given the final one: what is at the
    /// name now is not the file Medley wrote.
    Swapped(PathBuf),
}

impl std::fmt::Display for NewFileError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let show = |path: &Path| super::display::displayable_os(path.as_os_str()).into_owned();
        match self {
            Self::Taken(path) => write!(f, "{} exists already; nothing was replaced", show(path)),
            Self::Io(error) => write!(f, "{error}"),
            Self::LeftBehind { staged, error } => write!(
                f,
                "The file was saved, but the hidden file {} beside it could not be removed: {error}",
                show(staged)
            ),
            Self::Swapped(path) => write!(
                f,
                "Something replaced the file while it was saved; {} is not what Medley wrote and was left as it is",
                show(path)
            ),
        }
    }
}

impl std::error::Error for NewFileError {}

/// Bytes of randomness in a staging name: two saves never pick the same one.
const STAGING_RANDOM: usize = 12;

/// Writes a new file at `path` that `write` fills; nothing is at `path` unless all of it went
/// through. `write` fills a file of this user alone, made new beside `path` under a random hidden
/// name and flushed to the disk, which then takes the name in one step that replaces nothing:
/// a rename that refuses a taken name, else a hard link. A taken name, a failed write, a panic or
/// a refused step leaves nothing at `path` and removes the staged file.
pub fn new_file(
    path: &Path,
    write: impl FnOnce(&mut File) -> io::Result<()>,
) -> Result<(), NewFileError> {
    new_file_with(path, PRIVATE, write, rename_new)
}

/// `new_file` for a file others may read: the group's and others' read bits of `mode` (as a
/// photo's own mode gives them; writing and execution never), the owner reading and writing;
/// the umask narrows them as for any new file. The staged file has the same mode from the start.
pub fn new_file_granting(
    path: &Path,
    mode: u32,
    write: impl FnOnce(&mut File) -> io::Result<()>,
) -> Result<(), NewFileError> {
    new_file_with(path, (mode & 0o044) | PRIVATE, write, rename_new)
}

/// The owner reads and writes, nobody else.
const PRIVATE: u32 = 0o600;

/// `new_file` with the mode and the rename step given, so tests can take the other paths.
fn new_file_with(
    path: &Path,
    mode: u32,
    write: impl FnOnce(&mut File) -> io::Result<()>,
    rename: fn(&Path, &Path) -> io::Result<()>,
) -> Result<(), NewFileError> {
    if names_a_folder(path) {
        return Err(NewFileError::Io(io::Error::new(
            io::ErrorKind::InvalidInput,
            "a file name is needed, not a folder",
        )));
    }
    if std::fs::symlink_metadata(path).is_ok() {
        return Err(NewFileError::Taken(path.to_owned()));
    }
    let mut staged = Staged::create(folder_of(path).join(staging_name()?), mode)?;
    write(&mut staged.file)
        .and_then(|()| staged.file.sync_all())
        .map_err(NewFileError::Io)?;
    give_name(&staged.path, path, rename).map_err(|error| match error.kind() {
        io::ErrorKind::AlreadyExists => NewFileError::Taken(path.to_owned()),
        _ => NewFileError::Io(error),
    })?;
    staged.published(path)
}

/// Whether `path` ends in a separator or a dot step, so it cannot name a new file.
fn names_a_folder(path: &Path) -> bool {
    let text = path.as_os_str().to_string_lossy();
    let dot_step = text
        .strip_suffix('.')
        .is_some_and(|rest| rest.is_empty() || rest.ends_with(std::path::is_separator));
    text.ends_with(std::path::is_separator)
        || dot_step
        || !matches!(
            path.components().next_back(),
            Some(std::path::Component::Normal(_))
        )
}

fn folder_of(path: &Path) -> &Path {
    path.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
}

/// The staged file: removed when it goes, unless it was published, so an error or a panic in
/// the writing leaves nothing behind.
struct Staged {
    path: PathBuf,
    file: File,
    armed: bool,
}

impl Staged {
    fn create(path: PathBuf, mode: u32) -> Result<Self, NewFileError> {
        let file = fresh_file(&path, mode).map_err(NewFileError::Io)?;
        Ok(Self {
            path,
            file,
            armed: true,
        })
    }

    /// After the file took the name `path`: checks that the name leads to it, makes the name
    /// last (the folder flushed where the system allows), and drops the staged name, which a
    /// rename removed already and a hard link left as a second name.
    fn published(mut self, path: &Path) -> Result<(), NewFileError> {
        self.armed = false;
        let same = same_file(&self.file, path);
        // A folder that cannot be flushed (some file systems refuse) still has the name; only
        // a crash in the next moments could lose it.
        #[cfg(unix)]
        let _ = File::open(folder_of(path)).and_then(|folder| folder.sync_all());
        let removed = match std::fs::remove_file(&self.path) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        };
        if !same {
            return Err(NewFileError::Swapped(path.to_owned()));
        }
        removed.map_err(|error| NewFileError::LeftBehind {
            staged: self.path.clone(),
            error,
        })
    }
}

impl Drop for Staged {
    fn drop(&mut self) {
        if self.armed {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

/// Whether `path` names the open `file` itself, and not a link or another file.
#[cfg(unix)]
fn same_file(file: &File, path: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    match (file.metadata(), std::fs::symlink_metadata(path)) {
        (Ok(a), Ok(b)) => a.dev() == b.dev() && a.ino() == b.ino(),
        _ => false,
    }
}

/// Elsewhere the name is not compared with the open file: the staged name is trusted as on any
/// save into that folder.
#[cfg(not(unix))]
fn same_file(_file: &File, _path: &Path) -> bool {
    true
}

/// A hidden name for a staged file, `.medley-` and random hexadecimal.
fn staging_name() -> Result<String, NewFileError> {
    let mut random = [0_u8; STAGING_RANDOM];
    getrandom::fill(&mut random)
        .map_err(|e| NewFileError::Io(io::Error::other(format!("no randomness: {e}"))))?;
    Ok(format!(
        ".medley-{}.part",
        random
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    ))
}

/// Gives the staged file the name `path`, replacing nothing.
fn give_name(
    staged: &Path,
    path: &Path,
    rename: fn(&Path, &Path) -> io::Result<()>,
) -> io::Result<()> {
    match rename(staged, path) {
        Err(error) if error.kind() == io::ErrorKind::Unsupported => {
            std::fs::hard_link(staged, path)
        }
        done => done,
    }
}

/// A new file of `mode` less the umask on Unix (elsewhere the system's defaults);
/// `AlreadyExists` where something is there, a link included.
fn fresh_file(path: &Path, mode: u32) -> io::Result<File> {
    let mut options = OpenOptions::new();
    // Read too, so whoever fills it can check what it holds.
    options.read(true).write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(mode);
    }
    #[cfg(not(unix))]
    let _ = mode;
    options.open(path)
}

/// Renames `from` to `to` only where nothing is at `to`: `AlreadyExists` otherwise, and
/// `Unsupported` where the system cannot refuse a taken name in the same call (a file system
/// without `RENAME_NOREPLACE` or `RENAME_EXCL`, systems other than Linux, Apple's and Windows),
/// where a caller falls back to a hard link.
pub fn rename_new(from: &Path, to: &Path) -> io::Result<()> {
    system::rename_new(from, to)
}

#[cfg(any(target_os = "linux", target_os = "android"))]
mod system {
    use super::{Path, io};
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;

    pub(super) fn rename_new(from: &Path, to: &Path) -> io::Result<()> {
        let (from, to) = (c_path(from)?, c_path(to)?);
        // SAFETY: both names are NUL-terminated C strings that live for the call; the flag asks
        // the kernel to refuse a taken name.
        let done = unsafe {
            libc::syscall(
                libc::SYS_renameat2,
                libc::AT_FDCWD,
                from.as_ptr(),
                libc::AT_FDCWD,
                to.as_ptr(),
                libc::RENAME_NOREPLACE,
            )
        };
        if done == 0 {
            return Ok(());
        }
        let error = io::Error::last_os_error();
        match error.raw_os_error() {
            Some(libc::EINVAL | libc::ENOSYS | libc::EOPNOTSUPP) => {
                Err(io::ErrorKind::Unsupported.into())
            }
            _ => Err(error),
        }
    }

    fn c_path(path: &Path) -> io::Result<CString> {
        CString::new(path.as_os_str().as_bytes())
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "a path with a NUL byte"))
    }
}

#[cfg(target_vendor = "apple")]
mod system {
    use super::{Path, io};
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;

    pub(super) fn rename_new(from: &Path, to: &Path) -> io::Result<()> {
        let (from, to) = (c_path(from)?, c_path(to)?);
        // SAFETY: both names are NUL-terminated C strings that live for the call; RENAME_EXCL
        // refuses a taken name.
        let done = unsafe {
            libc::renameatx_np(
                libc::AT_FDCWD,
                from.as_ptr(),
                libc::AT_FDCWD,
                to.as_ptr(),
                libc::RENAME_EXCL,
            )
        };
        if done == 0 {
            return Ok(());
        }
        let error = io::Error::last_os_error();
        match error.raw_os_error() {
            Some(libc::EINVAL | libc::ENOTSUP) => Err(io::ErrorKind::Unsupported.into()),
            _ => Err(error),
        }
    }

    fn c_path(path: &Path) -> io::Result<CString> {
        CString::new(path.as_os_str().as_bytes())
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "a path with a NUL byte"))
    }
}

#[cfg(windows)]
mod system {
    use super::{Path, io};
    use std::os::windows::ffi::OsStrExt;

    // SAFETY: the declaration matches MoveFileExW in kernel32 (two wide C strings and a DWORD of
    // flags, a BOOL back), which every Windows has.
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn MoveFileExW(existing: *const u16, new: *const u16, flags: u32) -> i32;
    }

    /// MoveFileExW without MOVEFILE_REPLACE_EXISTING never replaces what is at `to`, on FAT and
    /// exFAT too, which have no hard links.
    pub(super) fn rename_new(from: &Path, to: &Path) -> io::Result<()> {
        let (from, to) = (wide(from)?, wide(to)?);
        // SAFETY: both names are NUL-terminated and live for the call; flags 0 replace nothing.
        let moved = unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), 0) };
        if moved == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    fn wide(path: &Path) -> io::Result<Vec<u16>> {
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        if wide[..wide.len() - 1].contains(&0) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "a path with a NUL",
            ));
        }
        Ok(wide)
    }
}

/// Other systems: no rename here refuses a taken name in the same call, so callers use a hard
/// link, which does.
#[cfg(not(any(
    target_os = "linux",
    target_os = "android",
    target_vendor = "apple",
    windows
)))]
mod system {
    use super::{Path, io};

    pub(super) fn rename_new(_from: &Path, _to: &Path) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn folder() -> PathBuf {
        let mut random = [0_u8; 8];
        getrandom::fill(&mut random).unwrap();
        let path = std::env::temp_dir().join(format!(
            "medley-fresh-{}",
            random
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>()
        ));
        std::fs::create_dir(&path).unwrap();
        path
    }

    fn names(folder: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(folder)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn a_new_file_appears_whole_and_leaves_no_staged_copy() {
        let base = folder();
        let path = base.join("copy.jpg");
        new_file(&path, |file| file.write_all(b"photo")).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"photo");
        assert_eq!(names(&base), ["copy.jpg"]);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600, "a file of this user alone");
        }
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn a_taken_name_or_a_failed_write_leaves_everything_as_it_was() {
        let base = folder();
        let path = base.join("taken.jpg");
        std::fs::write(&path, b"first").unwrap();
        assert!(matches!(
            new_file(&path, |file| file.write_all(b"second")),
            Err(NewFileError::Taken(_))
        ));
        assert_eq!(std::fs::read(&path).unwrap(), b"first");
        let failed = base.join("failed.jpg");
        let error = new_file(&failed, |_| Err(io::Error::other("disk full")));
        assert!(matches!(error, Err(NewFileError::Io(_))));
        assert_eq!(
            names(&base),
            ["taken.jpg"],
            "no staged copy and no failed file"
        );
        #[cfg(unix)]
        {
            let link = base.join("link.jpg");
            std::os::unix::fs::symlink(base.join("nowhere"), &link).unwrap();
            assert!(matches!(
                new_file(&link, |_| Ok(())),
                Err(NewFileError::Taken(_))
            ));
        }
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn a_hard_link_names_the_file_where_no_rename_can_and_leaves_one_name() {
        let base = folder();
        let path = base.join("linked.jpg");
        let unsupported = |_: &Path, _: &Path| Err(io::ErrorKind::Unsupported.into());
        new_file_with(&path, PRIVATE, |file| file.write_all(b"photo"), unsupported).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"photo");
        assert_eq!(names(&base), ["linked.jpg"], "the staged name went");
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    #[cfg(unix)]
    fn a_staged_file_swapped_before_it_takes_the_name_is_reported() {
        let base = folder();
        let path = base.join("swapped.jpg");
        let swap = |staged: &Path, to: &Path| {
            std::fs::remove_file(staged)?;
            std::fs::write(staged, b"someone else's")?;
            rename_new(staged, to)
        };
        let saved = new_file_with(&path, PRIVATE, |file| file.write_all(b"photo"), swap);
        assert!(matches!(saved, Err(NewFileError::Swapped(_))));
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn a_panic_a_folder_name_or_a_writer_error_leaves_nothing() {
        let base = folder();
        let path = base.join("panic.jpg");
        let caught = std::panic::catch_unwind(|| {
            let _ = new_file(&path, |_| panic!("the writer failed"));
        });
        assert!(caught.is_err());
        assert!(names(&base).is_empty(), "no staged copy after a panic");
        let refused = new_file(&base.join("name").join(""), |_| Ok(()));
        assert!(
            matches!(refused, Err(NewFileError::Io(_))),
            "a trailing separator"
        );
        let dot = new_file(&base.join("new").join("."), |_| Ok(()));
        assert!(
            matches!(dot, Err(NewFileError::Io(_))),
            "a trailing dot step"
        );
        let writer = new_file(&path, |_| Err(io::ErrorKind::AlreadyExists.into()));
        assert!(
            matches!(writer, Err(NewFileError::Io(_))),
            "the writer's own error"
        );
        assert!(names(&base).is_empty());
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn a_rename_refuses_a_taken_name_or_says_it_cannot() {
        let base = folder();
        let (from, to) = (base.join("a.jpg"), base.join("b.jpg"));
        std::fs::write(&from, b"a").unwrap();
        std::fs::write(&to, b"b").unwrap();
        match rename_new(&from, &to) {
            Err(error) => assert!(matches!(
                error.kind(),
                io::ErrorKind::AlreadyExists | io::ErrorKind::Unsupported
            )),
            Ok(()) => panic!("a taken name was replaced"),
        }
        assert_eq!(std::fs::read(&to).unwrap(), b"b");
        let free = base.join("c.jpg");
        if rename_new(&from, &free).is_ok() {
            assert_eq!(std::fs::read(&free).unwrap(), b"a");
            assert!(!from.exists());
        }
        std::fs::remove_dir_all(&base).unwrap();
    }
}
