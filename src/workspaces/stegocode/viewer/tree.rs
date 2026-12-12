//! The folder tree: the places people keep photos (Pictures, the home folder, mounted drives and
//! the file system root), opened down to the open folder, with any folder expandable on request.
//! Only folder names are read; symbolic links and hidden folders are left out.
use super::FolderRow;
use crate::files;
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

/// The most subfolders one folder lists.
const MAX_CHILDREN: usize = 2000;

/// Which folders are open and which rows show.
#[derive(Default)]
pub(super) struct Tree {
    roots: Vec<(String, PathBuf)>,
    expanded: BTreeSet<PathBuf>,
    /// The path of each shown row, in order.
    pub shown: Vec<PathBuf>,
}

impl Tree {
    /// A tree with the places of this computer at the top, all closed.
    pub fn new() -> Self {
        Self {
            roots: places(),
            ..Self::default()
        }
    }

    /// Opens `folder` and every folder above it, so it shows with its siblings and subfolders.
    pub fn reveal(&mut self, folder: &Path) {
        for above in folder.ancestors() {
            self.expanded.insert(above.to_path_buf());
        }
    }

    /// Opens or closes the folder of a shown row.
    pub fn toggle(&mut self, row: usize) {
        if let Some(path) = self.shown.get(row).cloned()
            && !self.expanded.remove(&path)
        {
            self.expanded.insert(path);
        }
    }

    /// The rows to show, with `open` highlighted.
    pub fn rows(&mut self, open: Option<&Path>) -> Vec<FolderRow> {
        let mut rows = Vec::new();
        self.shown.clear();
        let roots = self.roots.clone();
        let other_roots: BTreeSet<&Path> = roots.iter().map(|(_, p)| p.as_path()).collect();
        for (name, path) in &roots {
            self.push(&mut rows, name.clone(), path, 0, open, &other_roots);
        }
        rows
    }

    fn push(
        &mut self,
        rows: &mut Vec<FolderRow>,
        name: String,
        path: &Path,
        depth: i32,
        open: Option<&Path>,
        roots: &BTreeSet<&Path>,
    ) {
        let expanded = self.expanded.contains(path);
        let children = if expanded {
            subfolders(path)
        } else {
            Vec::new()
        };
        rows.push(FolderRow {
            name: name.into(),
            path: path.to_string_lossy().into_owned().into(),
            depth,
            selected: open == Some(path),
            expanded,
            expandable: !expanded || !children.is_empty(),
        });
        self.shown.push(path.to_path_buf());
        for child in children {
            // A place listed at the top is not repeated inside another place.
            if !roots.contains(child.as_path()) {
                self.push(rows, files::label(&child), &child, depth + 1, open, roots);
            }
        }
    }
}

/// Pictures, the home folder, mounted drives and the file system root, as they exist here.
fn places() -> Vec<(String, PathBuf)> {
    let mut places = Vec::new();
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute());
    if let Some(home) = &home {
        let pictures = home.join("Pictures");
        if pictures.is_dir() {
            places.push(("Pictures".to_owned(), pictures));
        }
        places.push(("Home".to_owned(), home.clone()));
    }
    let user = home.as_deref().map(files::label).unwrap_or_default();
    for base in [
        PathBuf::from("/media").join(&user),
        PathBuf::from("/run/media").join(&user),
    ] {
        places.extend(
            subfolders(&base)
                .into_iter()
                .map(|drive| (files::label(&drive), drive)),
        );
    }
    places.push(("Computer".to_owned(), PathBuf::from("/")));
    places
}

/// The visible subfolders of a folder, sorted by name; links and hidden folders are skipped.
fn subfolders(path: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(path) else {
        return Vec::new();
    };
    let mut folders: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .filter(|entry| !entry.file_name().to_string_lossy().starts_with('.'))
        .map(|entry| entry.path())
        .take(MAX_CHILDREN)
        .collect();
    folders.sort_by_key(|p| files::label(p).to_lowercase());
    folders
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_open_folder_shows_with_its_siblings_and_folders_expand() -> Result<(), String> {
        let mut nonce = [0_u8; 8];
        getrandom::fill(&mut nonce).map_err(|e| e.to_string())?;
        let base =
            std::env::temp_dir().join(format!("medley-tree-{:x}", u64::from_le_bytes(nonce)));
        let result = (|| -> Result<(), String> {
            for folder in ["a/inner", "b", ".hidden", "c/deep/deeper"] {
                std::fs::create_dir_all(base.join(folder)).map_err(|e| e.to_string())?;
            }
            let mut tree = Tree {
                roots: vec![("Base".into(), base.clone())],
                ..Tree::default()
            };
            assert_eq!(tree.rows(None).len(), 1, "places start closed");
            tree.reveal(&base.join("c/deep"));
            let rows = tree.rows(Some(&base.join("c/deep")));
            let names: Vec<String> = rows.iter().map(|r| r.name.to_string()).collect();
            assert_eq!(
                names,
                ["Base", "a", "b", "c", "deep", "deeper"],
                "siblings show, hidden do not"
            );
            assert!(
                rows[4].selected && rows[4].expanded,
                "the open folder shows its subfolders"
            );
            tree.toggle(1);
            let rows = tree.rows(Some(&base.join("c/deep")));
            assert_eq!(
                rows[2].name.as_str(),
                "inner",
                "a folder opens without being selected"
            );
            tree.toggle(2);
            let rows = tree.rows(None);
            assert!(
                !rows[2].expandable,
                "a folder without subfolders loses its arrow"
            );
            Ok(())
        })();
        std::fs::remove_dir_all(&base).map_err(|e| e.to_string())?;
        result
    }
}
