//! Favorites: the built-in collection whose albums are the favorite categories, and the list of
//! photos starred without a category. Both use the id of sixteen zeros, one in each folder.
use super::{Error, Store};
use crate::albums::{Album, Collection, FAVORITES, Id, Link, STARTING_CATEGORIES};
use std::path::PathBuf;

impl Store {
    /// Makes Favorites with its starting categories when the store has none yet; returns whether
    /// it made it. A Favorites file that exists, even one that does not read, is left as it is.
    pub fn ensure_favorites(&self) -> Result<bool, Error> {
        let path = self.file("collections", &Id::favorites());
        match path.symlink_metadata() {
            Ok(_) => return Ok(false),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(Error::Unreadable(e.to_string())),
        }
        let categories: Vec<Album> = STARTING_CATEGORIES
            .iter()
            .map(|name| {
                Ok(Album {
                    id: Id::random()?,
                    name: (*name).to_owned(),
                    created: String::new(),
                    categories: Vec::new(),
                    photos: Vec::new(),
                    media: super::super::Media::Photos,
                    kept: Vec::new(),
                })
            })
            .collect::<Result<_, Error>>()?;
        // The collection first: ids of categories not written yet are left out when it is read,
        // and a collection that cannot be written leaves nothing behind to pile up.
        self.save_collection(&Collection {
            id: Id::favorites(),
            name: FAVORITES.to_owned(),
            media: super::super::Media::Photos,
            albums: categories.iter().map(|a| a.id.clone()).collect(),
            photos: Vec::new(),
            kept: Vec::new(),
        })?;
        for album in &categories {
            self.save_album(album)?;
        }
        Ok(true)
    }

    /// Stars photos: those that are no favorite yet join Favorites without a category. Returns
    /// how many were starred.
    pub fn star(&self, photos: &[Link]) -> Result<usize, Error> {
        let known = self.shelf()?.favorite_paths();
        let new: Vec<Link> = photos
            .iter()
            .filter(|l| !known.contains(&l.path))
            .cloned()
            .collect();
        let mut list = self.starred_list()?;
        let added = list.add(&new)?;
        if added > 0 {
            self.save_album(&list)?;
        }
        Ok(added)
    }

    /// Takes photos out of Favorites: out of the starred list and out of every category.
    /// Returns how many photos had a star.
    pub fn unstar(&self, paths: &[PathBuf]) -> Result<usize, Error> {
        let shelf = self.shelf()?;
        let favorites = shelf.favorite_paths();
        let had = paths.iter().filter(|p| favorites.contains(*p)).count();
        self.unstar_only(paths)?;
        if let Some(collection) = shelf.favorites() {
            for category in shelf.albums_of(collection) {
                self.remove(&category.id, paths)?;
            }
        }
        Ok(had)
    }

    /// Drops photos from the list of photos starred without a category.
    pub(super) fn unstar_only(&self, paths: &[PathBuf]) -> Result<(), Error> {
        let mut list = self.starred_list()?;
        if list.remove(paths) > 0 {
            self.save_album(&list)?;
        }
        Ok(())
    }

    /// The list of photos starred without a category; empty before the first star. A list that
    /// exists but does not read is an error, so that a star never overwrites it.
    pub(super) fn starred_list(&self) -> Result<Album, Error> {
        match self.album(&Id::favorites()) {
            Err(Error::Gone) => Ok(Album {
                id: Id::favorites(),
                name: FAVORITES.to_owned(),
                created: String::new(),
                categories: Vec::new(),
                photos: Vec::new(),
                media: super::super::Media::Photos,
                kept: Vec::new(),
            }),
            other => other,
        }
    }
}
