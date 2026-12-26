//! The listed photos with their facts, tags and thumbnails. A photo is found by its path in
//! constant time, so listing, renaming and updating stay fast in a folder of any size.
use super::PhotoRow;
use crate::files::{self, thumbnails::Size};
use std::{
    collections::HashMap,
    ops::{Index, IndexMut},
    path::{Path, PathBuf},
};

/// One listed photo.
pub(super) struct Item {
    /// Changes only through `Catalogue::rename`, which keeps the index in step.
    path: PathBuf,
    /// The name in lowercase, which search and sorting compare.
    pub key: String,
    pub row: PhotoRow,
    /// A photo, or a book, music or video listed with the photos.
    pub kind: crate::files::FileKind,
    pub tags: Vec<String>,
    /// The caption of its sidecar, or the one typed.
    pub caption: String,
    /// Its sidecar was written by another program: Medley reads it but does not change it.
    pub foreign: bool,
    /// The worker reported what its sidecar holds; facts read earlier no longer change it.
    pub labels_settled: bool,
    pub structure: String,
    pub size_bytes: u64,
    /// When the photo was taken, else when the file last changed: `YYYY-MM-DD HH:MM`; sorts as
    /// text.
    pub date: String,
    /// When the file last changed, `YYYY-MM-DD HH:MM` in UTC; empty until the facts arrive.
    pub modified: String,
    /// The upright pixel size, once a header or a thumbnail gave it.
    pub pixels: Option<(u32, u32)>,
    /// The file size, date and pixel size have been read.
    pub known: bool,
    /// The size of the thumbnail in `row.thumb`, when it holds one.
    pub thumb: Option<Size>,
    /// No thumbnail could be made; it is not asked for again.
    pub failed: bool,
    /// Where it was taken, from its GPS data: latitude and longitude in degrees.
    pub position: Option<(f64, f64)>,
    /// How a video is shown turned beyond what its file says, in quarters clockwise, and
    /// whether that is known; `pixels` and the thumbnail have it already.
    pub turn: u8,
    pub turn_settled: bool,
    /// The thumbnail stays upright however the video is turned, as a cover does.
    pub upright: bool,
    /// The patient, study and series a DICOM file names.
    #[cfg(feature = "medical")]
    pub scan: Option<Box<crate::media::dicom::disc::Belongs>>,
}

impl Item {
    /// A photo whose facts and thumbnail are still to come.
    pub fn new(path: PathBuf) -> Self {
        let name = files::label(&path);
        let format = files::extension_of(&path)
            .unwrap_or_else(|| "Image".into())
            .to_uppercase();
        let kind = files::kind_of(&path).unwrap_or(files::FileKind::Photo);
        // A file that is not a photo shows its kind where a photo shows its pixel size.
        let dims = if kind == files::FileKind::Photo {
            "Loading…".to_owned()
        } else {
            super::io::other::kind_name(&path, kind)
        };
        Self {
            key: name.to_lowercase(),
            row: PhotoRow {
                name: name.into(),
                format: format.into(),
                dims: dims.into(),
                kind: match kind {
                    files::FileKind::Photo => 0,
                    files::FileKind::Book => 1,
                    files::FileKind::Music => 2,
                    files::FileKind::Video => 3,
                },
                size: "—".into(),
                ..Default::default()
            },
            path,
            kind,
            tags: Vec::new(),
            caption: String::new(),
            foreign: false,
            labels_settled: false,
            structure: "Reading the file…".into(),
            size_bytes: 0,
            date: String::new(),
            modified: String::new(),
            pixels: None,
            known: false,
            thumb: None,
            failed: false,
            position: None,
            turn: 0,
            turn_settled: false,
            upright: false,
            #[cfg(feature = "medical")]
            scan: None,
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

/// The photos in the order they were listed, with an index by path.
#[derive(Default)]
pub(super) struct Catalogue {
    items: Vec<Item>,
    index: HashMap<PathBuf, usize>,
}

impl Catalogue {
    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn iter(&self) -> std::slice::Iter<'_, Item> {
        self.items.iter()
    }

    pub fn get(&self, i: usize) -> Option<&Item> {
        self.items.get(i)
    }

    /// The position of the photo at `path`.
    pub fn find(&self, path: &Path) -> Option<usize> {
        self.index.get(path).copied()
    }

    /// The photo at `path`, to change its facts or tags.
    pub fn get_mut(&mut self, path: &Path) -> Option<&mut Item> {
        self.find(path).map(|i| &mut self.items[i])
    }

    /// Adds a photo unless it is listed already; returns whether it was added.
    pub fn add(&mut self, path: PathBuf) -> bool {
        if self.index.contains_key(&path) {
            return false;
        }
        self.index.insert(path.clone(), self.items.len());
        self.items.push(Item::new(path));
        true
    }

    /// Moves a listed photo to the new path it has on disk.
    pub fn rename(&mut self, from: &Path, to: PathBuf) {
        self.rename_all(&[(from.to_path_buf(), to)]);
    }

    /// Moves listed photos to their new paths all at once, so that swaps and shifts within the
    /// batch, where one photo takes the name another one leaves, keep every photo findable.
    pub fn rename_all(&mut self, moves: &[(PathBuf, PathBuf)]) {
        let found: Vec<(usize, &PathBuf)> = moves
            .iter()
            .filter_map(|(from, to)| Some((self.index.remove(from)?, to)))
            .collect();
        for (i, to) in found {
            let item = &mut self.items[i];
            let name = files::label(to);
            item.key = name.to_lowercase();
            item.row.name = name.into();
            item.path = to.clone();
            self.index.insert(to.clone(), i);
        }
    }

    /// Keeps the photos `keep` accepts; positions after a removed photo move down.
    pub fn retain(&mut self, keep: impl FnMut(&Item) -> bool) {
        self.items.retain(keep);
        self.index = self
            .items
            .iter()
            .enumerate()
            .map(|(i, item)| (item.path.clone(), i))
            .collect();
    }

    pub fn clear(&mut self) {
        self.items.clear();
        self.index.clear();
    }
}

impl Index<usize> for Catalogue {
    type Output = Item;
    fn index(&self, i: usize) -> &Item {
        &self.items[i]
    }
}

impl IndexMut<usize> for Catalogue {
    fn index_mut(&mut self, i: usize) -> &mut Item {
        &mut self.items[i]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn photos_are_found_by_path_after_renames_and_removals() {
        let mut catalogue = Catalogue::default();
        assert!(catalogue.add("/p/a.jpg".into()));
        assert!(catalogue.add("/p/B.png".into()));
        assert!(
            !catalogue.add("/p/a.jpg".into()),
            "a listed photo is not added twice"
        );
        assert_eq!(catalogue[1].key, "b.png");
        assert_eq!(catalogue[1].row.format.as_str(), "PNG");
        catalogue.rename(Path::new("/p/B.png"), "/p/c.png".into());
        assert_eq!(catalogue.find(Path::new("/p/c.png")), Some(1));
        assert_eq!(catalogue.find(Path::new("/p/B.png")), None);
        assert_eq!(catalogue[1].row.name.as_str(), "c.png");
        catalogue.add("/p/d.png".into());
        catalogue.rename_all(&[
            ("/p/c.png".into(), "/p/d.png".into()),
            ("/p/d.png".into(), "/p/c.png".into()),
        ]);
        assert_eq!(
            catalogue.find(Path::new("/p/d.png")),
            Some(1),
            "a swap keeps both"
        );
        assert_eq!(catalogue.find(Path::new("/p/c.png")), Some(2));
        assert_eq!(catalogue[2].row.name.as_str(), "c.png");
        catalogue.retain(|item| item.path() != Path::new("/p/a.jpg"));
        assert_eq!(catalogue.find(Path::new("/p/d.png")), Some(0));
        assert_eq!(catalogue.len(), 2);
    }
}
