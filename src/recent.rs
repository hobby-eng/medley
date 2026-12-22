//! File → Recent: the last folders and photos opened, newest first, kept in
//! `$XDG_CONFIG_HOME/medley/recent.txt` (by default `~/.config/medley/recent.txt`) as one
//! `folder` or `photo` line each. Only what the viewer opens is kept: nothing StegoCode opens
//! passes through here, and Settings can turn the list off, which empties it.
use crate::files::{self, BaseFolder};
use std::path::{Path, PathBuf};

/// The most entries the list keeps.
pub const MAX: usize = 10;
/// The longest list file read, in bytes: ten paths with room to spare; a longer one is not read.
const MAX_FILE: u64 = 64 * 1024;

/// What an entry opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Folder,
    Photo,
}

impl Kind {
    fn word(self) -> &'static str {
        match self {
            Self::Folder => "folder",
            Self::Photo => "photo",
        }
    }
}

/// One folder or photo opened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub kind: Kind,
    pub path: PathBuf,
}

impl Item {
    /// Whether it is still there to open.
    pub fn present(&self) -> bool {
        match self.kind {
            Kind::Folder => self.path.is_dir(),
            Kind::Photo => self.path.is_file(),
        }
    }
}

/// The list, newest first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Recent {
    items: Vec<Item>,
}

impl Recent {
    /// The saved list; an empty one when there is none or it cannot be read.
    pub fn load() -> Self {
        file()
            .map(|path| Self::load_from(&path))
            .unwrap_or_default()
    }

    /// The list in `path`, read only from a regular file of this account's private folder, not
    /// through a link; an empty one otherwise.
    fn load_from(path: &Path) -> Self {
        let private = path
            .parent()
            .is_none_or(|folder| files::owner::check_private(folder).is_ok());
        let text = files::owner::read(path, MAX_FILE)
            .ok()
            .filter(|_| private)
            .and_then(|bytes| String::from_utf8(bytes).ok());
        text.map(|text| Self::parse(&text)).unwrap_or_default()
    }

    pub fn items(&self) -> &[Item] {
        &self.items
    }

    /// Puts a folder or photo first. A path that is not absolute UTF-8 on one line is not
    /// kept, since the list file could not hold it unchanged; false then, and when it changed
    /// nothing.
    pub fn add(&mut self, kind: Kind, path: &Path) -> bool {
        let Some(text) = path.to_str() else {
            return false;
        };
        if !path.is_absolute() || text.contains(['\n', '\r']) {
            return false;
        }
        let item = Item {
            kind,
            path: path.to_owned(),
        };
        if self.items.first() == Some(&item) {
            return false;
        }
        self.items.retain(|old| old.path != item.path);
        self.items.insert(0, item);
        self.items.truncate(MAX);
        true
    }

    /// Takes out the entry for `path`; false when there is none.
    pub fn remove(&mut self, path: &Path) -> bool {
        let before = self.items.len();
        self.items.retain(|item| item.path != path);
        self.items.len() != before
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }

    /// Writes the list for this account alone (folder 0700, file 0600), replacing the old one in
    /// one step, as Settings is written; an empty list removes the file. Another Medley running
    /// at the same time keeps its own list and writes it whole, so the last one written stays.
    pub fn save(&self) -> Result<(), String> {
        let path = file().ok_or("No home folder for the list of recent files.")?;
        self.save_at(&path)
    }

    /// Grants (CORE-55): a folder that another account owns or may write to is refused, so no
    /// one else can plant or read the list.
    fn save_at(&self, path: &Path) -> Result<(), String> {
        // Emptying the list removes its file wherever it is; only writing needs a safe folder.
        if self.items.is_empty() {
            return match std::fs::remove_file(path) {
                Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                    Err(format!("The list of recent files stays: {error}"))
                }
                _ => Ok(()),
            };
        }
        if let Some(folder) = path.parent() {
            files::owner::folder(folder)?;
            files::owner::check_private(folder)?;
        }
        files::owner::replace(path, self.text().as_bytes(), files::owner::Flush::Synced)
    }

    fn parse(text: &str) -> Self {
        let mut list = Self::default();
        for line in text.lines().rev() {
            let Some((word, path)) = line.split_once(' ') else {
                continue;
            };
            let kind = match word {
                "folder" => Kind::Folder,
                "photo" => Kind::Photo,
                _ => continue,
            };
            list.add(kind, Path::new(path));
        }
        list
    }

    fn text(&self) -> String {
        let mut text = String::from("# Folders and photos Medley opened, newest first.\n");
        for item in &self.items {
            if let Some(path) = item.path.to_str() {
                text.push_str(&format!("{} {path}\n", item.kind.word()));
            }
        }
        text
    }
}

fn file() -> Option<PathBuf> {
    Some(
        files::base_folder(BaseFolder::Config)?
            .join("medley")
            .join("recent.txt"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg_attr(
        not(unix),
        ignore = "Unix paths; the Windows path tests are still to write"
    )]
    fn the_newest_comes_first_once_and_the_list_keeps_ten() {
        let mut list = Recent::default();
        for n in 0..12 {
            assert!(list.add(Kind::Folder, Path::new(&format!("/photos/{n}"))));
        }
        assert_eq!(list.items().len(), MAX);
        assert_eq!(list.items()[0].path, Path::new("/photos/11"));
        assert!(list.add(Kind::Photo, Path::new("/photos/5")));
        assert_eq!(
            list.items()[0],
            Item {
                kind: Kind::Photo,
                path: "/photos/5".into()
            }
        );
        assert_eq!(
            list.items()
                .iter()
                .filter(|i| i.path == Path::new("/photos/5"))
                .count(),
            1
        );
        assert!(
            !list.add(Kind::Photo, Path::new("/photos/5")),
            "already first"
        );
    }

    #[test]
    fn a_path_the_file_cannot_hold_is_not_kept() {
        let mut list = Recent::default();
        assert!(!list.add(Kind::Photo, Path::new("relative.jpg")));
        assert!(!list.add(Kind::Photo, Path::new("/two\nlines.jpg")));
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStrExt;
            let bytes = std::ffi::OsStr::from_bytes(b"/photos/\xff.jpg");
            assert!(!list.add(Kind::Photo, Path::new(bytes)));
        }
        assert!(list.items().is_empty());
    }

    #[test]
    #[cfg_attr(
        not(unix),
        ignore = "Unix paths; the Windows path tests are still to write"
    )]
    fn the_list_reads_back_as_written_and_skips_what_it_does_not_know() {
        let mut list = Recent::default();
        list.add(Kind::Folder, Path::new("/photos/Holiday"));
        list.add(Kind::Photo, Path::new("/photos/a b.jpg"));
        assert_eq!(Recent::parse(&list.text()), list);
        let odd = "# note\nvideo /x.mp4\nphoto relative.jpg\nphoto /ok.jpg\n";
        assert_eq!(
            Recent::parse(odd).items(),
            [Item {
                kind: Kind::Photo,
                path: "/ok.jpg".into()
            }]
        );
    }

    #[test]
    #[cfg_attr(
        not(unix),
        ignore = "Unix paths; the Windows path tests are still to write"
    )]
    fn an_entry_leaves_by_its_path_and_clear_empties_the_list() {
        let mut list = Recent::default();
        list.add(Kind::Folder, &std::env::temp_dir());
        list.add(Kind::Photo, Path::new("/nowhere/medley-missing.jpg"));
        assert!(!list.items()[0].present() && list.items()[1].present());
        assert!(!list.remove(Path::new("/elsewhere.jpg")));
        assert!(list.remove(Path::new("/nowhere/medley-missing.jpg")));
        assert_eq!(list.items().len(), 1);
        list.clear();
        assert!(list.items().is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn the_file_is_private_read_back_and_gone_when_the_list_is() {
        use std::os::unix::fs::PermissionsExt;
        let base = crate::files::scratch_folder("recent");
        let path = base.join("medley").join("recent.txt");
        let mut list = Recent::default();
        list.add(Kind::Photo, Path::new("/photos/a.jpg"));
        list.save_at(&path).unwrap();
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&path), 0o600);
        assert_eq!(mode(path.parent().unwrap()), 0o700);
        assert_eq!(Recent::load_from(&path), list);
        // A link in its place is not followed.
        let link = path.with_file_name("link.txt");
        std::os::unix::fs::symlink(&path, &link).unwrap();
        assert_eq!(Recent::load_from(&link), Recent::default());
        // A file longer than the bound is not read at all.
        let long = path.with_file_name("long.txt");
        std::fs::write(&long, "x".repeat(usize::try_from(MAX_FILE).unwrap() + 1)).unwrap();
        assert_eq!(Recent::load_from(&long), Recent::default());
        list.clear();
        list.save_at(&path).unwrap();
        assert!(!path.exists(), "an empty list leaves no file");
        std::fs::remove_dir_all(&base).unwrap();
    }
}
