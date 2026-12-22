//! The folder that keeps the albums and collections: `albums/<id>.txt` and
//! `collections/<id>.txt` under `$XDG_DATA_HOME/medley`, by default `~/.local/share/medley`.
//! Every change reads the file again, changes it and writes it whole, so two windows that change
//! different albums never undo each other's work. Two changes of the same album at the same
//! moment, as a move that ends while photos are added to it, keep only the later one.
//!
//! Grants (CORE-55): the folders are made for the owner only (0700) and every file is written as
//! a new owner-only file (0600) that replaces the old one (`files::owner`). A store folder that
//! another account owns, or that others may write to, is refused before anything is read from it.
//! The folders above the store are not checked: an account that may change the data folder
//! itself could swap the store, so the data folder is trusted as the account's own. Anyone
//! running as this account can read the paths of the photos and change the lists; a changed list
//! makes Medley show other files as photos, which that account can open anyway. Files are read
//! and written only up to [`MAX_FILE_BYTES`], and only names made of an [`Id`] are read or
//! written, so a collection file cannot point Medley at a file outside the folder.
mod favorites;

use super::{Album, Collection, Error, Id, Link, MAX_ALBUMS, MAX_COLLECTIONS, Shelf};
use super::{clean_name, parse_categories};
use crate::files::{self, owner};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Largest album or collection file that is read: about 50,000 photo lines.
pub const MAX_FILE_BYTES: u64 = 8 * 1024 * 1024;

/// The albums and collections kept in one folder.
#[derive(Clone, Debug)]
pub struct Store {
    root: PathBuf,
}

impl Store {
    /// A store in `root`; nothing is created until something is saved.
    pub fn at(root: PathBuf) -> Self {
        Self { root }
    }

    /// The folder the store keeps its files in, where Medley's other lists of this account go
    /// too.
    #[cfg_attr(not(feature = "books"), allow(dead_code))]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The store of this account: `medley` in the account's data folder, by default
    /// `~/.local/share/medley`.
    pub fn default_location() -> Result<Self, Error> {
        let base = files::base_folder(files::BaseFolder::Data).ok_or(Error::NoFolder)?;
        Ok(Self::at(base.join("medley")))
    }

    /// Every album and collection, Favorites first; nothing is written. A file that does not read
    /// as a list is counted as skipped and left as it is; a folder that cannot be read is an
    /// error, never an empty shelf.
    pub fn shelf(&self) -> Result<Shelf, Error> {
        self.check_private()?;
        let (mut albums, broken_albums) = self.read_all("albums", MAX_ALBUMS, Album::parse)?;
        let (collections, broken_collections) =
            self.read_all("collections", MAX_COLLECTIONS, Collection::parse)?;
        let starred = match albums.iter().position(|a| a.id == Id::favorites()) {
            Some(index) => albums.remove(index).photos,
            None => Vec::new(),
        };
        Ok(Shelf {
            albums,
            collections,
            starred,
            skipped: broken_albums + broken_collections,
        })
    }

    /// One album as its file holds it now.
    pub fn album(&self, id: &Id) -> Result<Album, Error> {
        let path = self.file("albums", id);
        let source = read(&path)?.ok_or(Error::Gone)?;
        Album::parse(id.clone(), &source).ok_or_else(|| Error::Broken(files::label(&path)))
    }

    /// Makes an empty album of photos.
    #[cfg(test)]
    pub fn create_album(
        &self,
        name: &str,
        categories: &str,
        collection: Option<&Id>,
        created: &str,
    ) -> Result<Id, Error> {
        self.create_album_on(name, categories, collection, created, super::Media::Photos)
    }

    /// Makes an empty album, in a collection when one is given. `categories` are typed with
    /// commas between them; `created` is the date to show, `YYYY-MM-DD HH:MM`. When the album
    /// cannot join its collection, its new file is removed again.
    pub fn create_album_on(
        &self,
        name: &str,
        categories: &str,
        collection: Option<&Id>,
        created: &str,
        media: super::Media,
    ) -> Result<Id, Error> {
        let name = clean_name(name)?;
        let categories = parse_categories(categories)?;
        let shelf = self.shelf()?;
        if collection.is_some_and(|c| shelf.collection(c).is_none()) {
            return Err(Error::Gone);
        }
        if shelf.sibling_named(&name, collection, None) {
            return Err(Error::TakenName(name));
        }
        if shelf.albums.len() + shelf.skipped >= MAX_ALBUMS {
            return Err(Error::TooMany);
        }
        let album = Album {
            id: Id::random()?,
            name,
            created: created.to_owned(),
            categories,
            photos: Vec::new(),
            media,
            kept: Vec::new(),
        };
        self.save_album(&album)?;
        if let Some(collection) = collection
            && let Err(error) = self.place(&album.id, Some(collection))
        {
            // One attempt; a file left behind is an empty album that stands alone, and says so.
            return match std::fs::remove_file(self.file("albums", &album.id)) {
                Ok(()) => Err(error),
                Err(_) => Err(Error::Unwritable(format!(
                    "{error} The empty album {} stays and stands alone.",
                    album.name
                ))),
            };
        }
        Ok(album.id)
    }

    /// Adds photos the album does not hold yet; returns how many were added. Photos put into a
    /// favorite category leave the list of photos starred without one.
    pub fn add(&self, album: &Id, photos: &[Link]) -> Result<usize, Error> {
        built_in(album)?;
        let mut held = self.album(album)?;
        let added = held.add(photos)?;
        if added > 0 {
            self.save_album(&held)?;
        }
        if self
            .shelf()?
            .holding(album)
            .iter()
            .any(|c| c.id == Id::favorites())
        {
            let paths: Vec<PathBuf> = photos.iter().map(|l| l.path.clone()).collect();
            self.unstar_only(&paths)?;
        }
        Ok(added)
    }

    /// Adds photos to the collection itself, beside its albums; returns how many were added.
    /// Favorites keeps its photos in its categories and its list of stars instead.
    pub fn add_to_collection(&self, collection: &Id, photos: &[Link]) -> Result<usize, Error> {
        built_in(collection)?;
        let mut held = self
            .shelf()?
            .collection(collection)
            .cloned()
            .ok_or(Error::Gone)?;
        if !matches!(held.media, super::Media::Photos | super::Media::Video) {
            return Err(Error::WrongShelf);
        }
        let added = super::add_links(&mut held.photos, photos)?;
        if added > 0 {
            self.save_collection(&held)?;
        }
        Ok(added)
    }

    /// Takes photos out of the collection itself; the files stay. Returns how many.
    pub fn remove_from_collection(
        &self,
        collection: &Id,
        paths: &[PathBuf],
    ) -> Result<usize, Error> {
        let mut held = self
            .shelf()?
            .collection(collection)
            .cloned()
            .ok_or(Error::Gone)?;
        let removed = super::remove_links(&mut held.photos, paths);
        if removed > 0 {
            self.save_collection(&held)?;
        }
        Ok(removed)
    }

    /// Takes photos out of the album; the files stay. Returns how many were taken out.
    pub fn remove(&self, album: &Id, paths: &[PathBuf]) -> Result<usize, Error> {
        let mut held = self.album(album)?;
        let removed = held.remove(paths);
        if removed > 0 {
            self.save_album(&held)?;
        }
        Ok(removed)
    }

    /// Gives the album a new name and new categories, typed with commas between them.
    pub fn describe(&self, album: &Id, name: &str, categories: &str) -> Result<(), Error> {
        built_in(album)?;
        let name = clean_name(name)?;
        let categories = parse_categories(categories)?;
        let shelf = self.shelf()?;
        let holders = shelf.holding(album);
        let taken = if holders.is_empty() {
            shelf.sibling_named(&name, None, Some(album))
        } else {
            holders
                .iter()
                .any(|c| shelf.sibling_named(&name, Some(&c.id), Some(album)))
        };
        if taken {
            return Err(Error::TakenName(name));
        }
        let mut held = self.album(album)?;
        held.name = name;
        held.categories = categories;
        // Categories past the limit that the file kept would come back on the next read.
        held.kept
            .retain(|line| line.split_once('=').map(|(key, _)| key.trim()) != Some("category"));
        self.save_album(&held)
    }

    /// Deletes the album's list and takes it out of its collections; the photos stay.
    pub fn delete_album(&self, album: &Id) -> Result<(), Error> {
        built_in(album)?;
        self.place(album, None)?;
        remove(&self.file("albums", album))
    }

    /// Puts an album on a shelf of its own, so it stays there out of any collection.
    pub fn set_media(&self, album: &Id, media: super::Media) -> Result<(), Error> {
        built_in(album)?;
        let mut held = self.album(album)?;
        if held.media != media {
            held.media = media;
            self.save_album(&held)?;
        }
        Ok(())
    }

    /// Makes an empty collection of photos.
    #[cfg(test)]
    pub fn create_collection(&self, name: &str) -> Result<Id, Error> {
        self.create_collection_on(name, super::Media::Photos)
    }

    /// Makes an empty collection on a shelf.
    pub fn create_collection_on(&self, name: &str, media: super::Media) -> Result<Id, Error> {
        let name = clean_name(name)?;
        let shelf = self.shelf()?;
        if shelf.collection_named(&name, None) {
            return Err(Error::TakenName(name));
        }
        if shelf.collections.len() >= MAX_COLLECTIONS {
            return Err(Error::TooMany);
        }
        let collection = Collection {
            id: Id::random()?,
            name,
            media,
            albums: Vec::new(),
            photos: Vec::new(),
            kept: Vec::new(),
        };
        self.save_collection(&collection)?;
        Ok(collection.id)
    }

    /// Gives the collection a new name.
    pub fn rename_collection(&self, collection: &Id, name: &str) -> Result<(), Error> {
        if *collection == Id::favorites() {
            return Err(Error::BuiltIn);
        }
        let name = clean_name(name)?;
        let shelf = self.shelf()?;
        if shelf.collection_named(&name, Some(collection)) {
            return Err(Error::TakenName(name));
        }
        let mut held = shelf.collection(collection).cloned().ok_or(Error::Gone)?;
        held.name = name;
        self.save_collection(&held)
    }

    /// Deletes the collection; its albums stay and stand alone.
    pub fn delete_collection(&self, collection: &Id) -> Result<(), Error> {
        if *collection == Id::favorites() {
            return Err(Error::BuiltIn);
        }
        remove(&self.file("collections", collection))
    }

    /// Puts the album into one collection, or into none, and out of every other. The new
    /// collection is written first: when a later write fails, the album shows in two collections
    /// rather than in none. Names repeat only in different collections, so a move onto a name
    /// taken there is refused.
    pub fn place(&self, album: &Id, collection: Option<&Id>) -> Result<(), Error> {
        built_in(album)?;
        let shelf = self.shelf()?;
        if let Some(target) = collection {
            let held = shelf.album(album).ok_or(Error::Gone)?;
            let into = shelf.collection(target).ok_or(Error::Gone)?;
            if shelf.sibling_named(&held.name, Some(target), Some(album)) {
                return Err(Error::TakenName(held.name.clone()));
            }
            if !into.albums.contains(album) {
                let mut changed = into.clone();
                changed.albums.push(album.clone());
                self.save_collection(&changed)?;
            }
        }
        for held in shelf
            .collections
            .iter()
            .filter(|c| Some(&c.id) != collection)
        {
            if held.albums.contains(album) {
                let mut changed = held.clone();
                changed.albums.retain(|a| a != album);
                self.save_collection(&changed)?;
            }
        }
        Ok(())
    }

    /// Points the links of every album and collection at the new paths of photos that Medley
    /// renamed or moved; returns how many links changed. A list that cannot be saved does not
    /// stop the others; the first such failure is returned once every list was tried.
    pub fn relink(&self, moves: &[(PathBuf, PathBuf)]) -> Result<usize, Error> {
        let map: HashMap<&Path, &Path> = moves
            .iter()
            .map(|(from, to)| (from.as_path(), to.as_path()))
            .collect();
        let shelf = self.shelf()?;
        let mut failure = None;
        let starred = match (!shelf.starred.is_empty()).then(|| self.starred_list()) {
            Some(Ok(list)) => Some(list),
            Some(Err(error)) => {
                failure = Some(error);
                None
            }
            None => None,
        };
        let mut changed = 0;
        for mut held in shelf.albums.into_iter().chain(starred) {
            let n = held.relink(&map);
            if n > 0 {
                match self.save_album(&held) {
                    Ok(()) => changed += n,
                    Err(error) => {
                        failure.get_or_insert(error);
                    }
                }
            }
        }
        for mut held in shelf.collections {
            let n = super::relink_links(&mut held.photos, &map);
            if n > 0 {
                match self.save_collection(&held) {
                    Ok(()) => changed += n,
                    Err(error) => {
                        failure.get_or_insert(error);
                    }
                }
            }
        }
        match failure {
            Some(error) => Err(error),
            None => Ok(changed),
        }
    }

    fn file(&self, kind: &str, id: &Id) -> PathBuf {
        self.root.join(kind).join(format!("{}.txt", id.as_str()))
    }

    fn save_album(&self, album: &Album) -> Result<(), Error> {
        self.save(&self.file("albums", &album.id), &album.text())
    }

    fn save_collection(&self, collection: &Collection) -> Result<(), Error> {
        self.save(
            &self.file("collections", &collection.id),
            &collection.text(),
        )
    }

    /// Writes a list; one that would be too large to read back is refused.
    fn save(&self, path: &Path, text: &str) -> Result<(), Error> {
        if u64::try_from(text.len()).map_or(true, |n| n > MAX_FILE_BYTES) {
            return Err(Error::TooLarge);
        }
        if let Some(folder) = path.parent() {
            owner::folder(folder).map_err(Error::Unwritable)?;
        }
        self.check_private()?;
        owner::replace(path, text.as_bytes(), owner::Flush::Synced).map_err(Error::Unwritable)
    }

    /// Refuses a store whose folders another account owns or others may write to.
    fn check_private(&self) -> Result<(), Error> {
        for folder in [
            self.root.clone(),
            self.root.join("albums"),
            self.root.join("collections"),
        ] {
            owner::check_private(&folder).map_err(Error::NotPrivate)?;
        }
        Ok(())
    }

    /// The files of one folder whose names are ids, read in id order up to `limit`; returns them
    /// and how many were broken or beyond the limit. No folder yet is an empty one.
    fn read_all<T>(
        &self,
        kind: &str,
        limit: usize,
        parse: fn(Id, &str) -> Option<T>,
    ) -> Result<(Vec<T>, usize), Error> {
        let folder = self.root.join(kind);
        let entries = match std::fs::read_dir(&folder) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok((Vec::new(), 0)),
            Err(e) => {
                return Err(Error::Unreadable(format!("{}: {e}", files::label(&folder))));
            }
        };
        let mut ids: Vec<Id> = entries
            .filter_map(Result::ok)
            .filter_map(|e| {
                let name = e.file_name();
                Id::parse(name.to_str()?.strip_suffix(".txt")?)
            })
            .collect();
        ids.sort();
        let mut skipped = ids.len().saturating_sub(limit);
        let mut found = Vec::new();
        for id in ids.into_iter().take(limit) {
            match read(&self.file(kind, &id)) {
                Ok(Some(text)) => match parse(id, &text) {
                    Some(item) => found.push(item),
                    None => skipped += 1,
                },
                // Deleted meanwhile by another window.
                Ok(None) => {}
                Err(_) => skipped += 1,
            }
        }
        Ok((found, skipped))
    }
}

/// Refuses the built-in list of starred photos where an album is expected.
fn built_in(album: &Id) -> Result<(), Error> {
    if *album == Id::favorites() {
        Err(Error::BuiltIn)
    } else {
        Ok(())
    }
}

/// A file's text; `None` when there is no file. A link, a file larger than [`MAX_FILE_BYTES`]
/// and a file that is not UTF-8 are refused.
fn read(path: &Path) -> Result<Option<String>, Error> {
    let unreadable = |why: String| Error::Unreadable(format!("{}: {why}", files::label(path)));
    match owner::read(path, MAX_FILE_BYTES) {
        Ok(bytes) => String::from_utf8(bytes)
            .map(Some)
            .map_err(|_| unreadable("not UTF-8 text".into())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(unreadable(e.to_string())),
    }
}

fn remove(path: &Path) -> Result<(), Error> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(Error::Gone),
        Err(e) => Err(Error::Unwritable(format!("{}: {e}", files::label(path)))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::albums::STARTING_CATEGORIES;
    #[cfg(unix)]
    use std::os::unix::fs::PermissionsExt;

    fn store() -> Result<(Store, PathBuf), Box<dyn std::error::Error>> {
        let base = crate::files::scratch_folder("albums");
        let store = Store::at(base.join("medley"));
        assert!(store.ensure_favorites()?, "a new store gets Favorites");
        Ok((store, base))
    }

    fn link(path: &str) -> Link {
        Link::new(PathBuf::from(path), 10)
    }

    #[test]
    #[cfg_attr(
        not(unix),
        ignore = "Unix paths; the Windows path tests are still to write"
    )]
    fn a_collection_holds_photos_of_its_own() -> Result<(), Box<dyn std::error::Error>> {
        let (store, base) = store()?;
        let result = (|| -> Result<(), Box<dyn std::error::Error>> {
            let trips = store.create_collection("Trips")?;
            let sea = store.create_album("Sea", "", Some(&trips), "")?;
            store.add(&sea, &[link("/p/a.jpg")])?;
            assert_eq!(
                store.add_to_collection(&trips, &[link("/p/a.jpg"), link("/p/b.jpg")])?,
                2
            );
            assert_eq!(store.add_to_collection(&trips, &[link("/p/b.jpg")])?, 0);
            assert_eq!(
                store.add_to_collection(&Id::favorites(), &[link("/p/c.jpg")]),
                Err(Error::BuiltIn),
                "Favorites takes stars, not photos of its own"
            );
            let songs = store.create_collection_on("Songs", crate::albums::Media::Music)?;
            assert_eq!(
                store.add_to_collection(&songs, &[link("/m/a.mp3")]),
                Err(Error::WrongShelf),
                "music stays in albums"
            );
            // Moved by Medley, the photo keeps its place in the collection.
            assert_eq!(store.relink(&[("/p/b.jpg".into(), "/q/b.jpg".into())])?, 1);
            let shelf = store.shelf()?;
            let held = shelf.collection(&trips).ok_or("no collection")?;
            assert_eq!(held.photos(), &[link("/p/a.jpg"), link("/q/b.jpg")]);
            assert_eq!(shelf.count_on(crate::albums::Media::Photos), 2);
            // Arranged, a photo of an album goes with the album; the collection's own photos
            // lie in the collection's folder.
            let placed = shelf.arrangement();
            assert!(placed.contains(&("/p/a.jpg".into(), PathBuf::from("Trips/Sea"))));
            assert!(placed.contains(&("/q/b.jpg".into(), PathBuf::from("Trips"))));
            assert_eq!(
                store.remove_from_collection(&trips, &["/q/b.jpg".into()])?,
                1
            );
            assert_eq!(
                store.shelf()?.collection(&trips).map(|c| c.photos().len()),
                Some(1)
            );
            Ok(())
        })();
        std::fs::remove_dir_all(base)?;
        result
    }

    #[test]
    #[cfg_attr(
        not(unix),
        ignore = "Unix paths; the Windows path tests are still to write"
    )]
    fn albums_and_collections_are_kept_in_owner_only_files()
    -> Result<(), Box<dyn std::error::Error>> {
        let (store, base) = store()?;
        let result = (|| -> Result<(), Box<dyn std::error::Error>> {
            let trips = store.create_collection("Trips")?;
            let sea =
                store.create_album("Sea", "Travel, Beach", Some(&trips), "2026-12-12 10:30")?;
            let home = store.create_album("Home", "", None, "")?;
            assert_eq!(
                store.create_album(" sea ", "", Some(&trips), ""),
                Err(Error::TakenName("sea".into()))
            );
            let loose_sea = store.create_album("Sea", "", None, "")?;
            store.delete_album(&loose_sea)?;
            assert_eq!(store.add(&sea, &[link("/p/a.jpg"), link("/p/b.jpg")])?, 2);
            assert_eq!(store.add(&sea, &[link("/p/a.jpg")])?, 0);
            let shelf = store.shelf()?;
            assert_eq!(shelf.albums().len(), 2 + STARTING_CATEGORIES.len());
            let held = shelf.collection(&trips).ok_or("no collection")?;
            assert_eq!(
                shelf
                    .albums_of(held)
                    .iter()
                    .map(|a| a.name())
                    .collect::<Vec<_>>(),
                ["Sea"]
            );
            assert_eq!(
                shelf
                    .standalone()
                    .iter()
                    .map(|a| a.name())
                    .collect::<Vec<_>>(),
                ["Home"]
            );
            // Only this account may read the lists, where the system keeps modes.
            let folder = base.join("medley").join("albums");
            let file = folder.join(format!("{}.txt", sea.as_str()));
            #[cfg(unix)]
            {
                assert_eq!(
                    std::fs::metadata(&folder)?.permissions().mode() & 0o777,
                    0o700
                );
                assert_eq!(
                    std::fs::metadata(&file)?.permissions().mode() & 0o777,
                    0o600
                );
            }
            assert!(std::fs::read_to_string(&file)?.contains("photo = 10 /p/a.jpg"));
            store.place(&home, Some(&trips))?;
            store.place(&sea, None)?;
            let shelf = store.shelf()?;
            assert_eq!(shelf.holding(&home).len(), 1);
            assert!(shelf.holding(&sea).is_empty());
            store.describe(&sea, "Sea and sun", "Summer")?;
            assert_eq!(store.album(&sea)?.categories(), ["Summer"]);
            store.delete_album(&home)?;
            assert_eq!(store.album(&home), Err(Error::Gone));
            let shelf = store.shelf()?;
            assert!(
                shelf
                    .collection(&trips)
                    .is_some_and(|c| shelf.albums_of(c).is_empty())
            );
            store.delete_collection(&trips)?;
            assert_eq!(store.shelf()?.collections().len(), 1, "Favorites stays");
            Ok(())
        })();
        std::fs::remove_dir_all(&base)?;
        result
    }

    #[test]
    #[cfg_attr(
        not(unix),
        ignore = "Unix paths; the Windows path tests are still to write"
    )]
    fn an_arrangement_gives_each_photo_once_a_collection_and_album_folder()
    -> Result<(), Box<dyn std::error::Error>> {
        let (store, base) = store()?;
        let result = (|| -> Result<(), Box<dyn std::error::Error>> {
            let trips = store.create_collection("Trips/2026")?;
            let sea = store.create_album("Sea", "", Some(&trips), "")?;
            let alps = store.create_album("..Alps", "", Some(&trips), "")?;
            let loose = store.create_album("Con: <it>?.", "", None, "")?;
            store.add(&sea, &[link("/p/a.jpg"), link("/p/b.jpg")])?;
            store.add(&alps, &[link("/p/b.jpg"), link("/p/c.jpg")])?;
            store.add(&loose, &[link("/p/d.jpg")])?;
            let placed = store.shelf()?.arrangement();
            let folder = |a: &str, b: &str| PathBuf::from(a).join(b);
            assert_eq!(
                placed,
                vec![
                    (PathBuf::from("/p/a.jpg"), folder("Trips-2026", "Sea")),
                    (PathBuf::from("/p/b.jpg"), folder("Trips-2026", "Sea")),
                    (PathBuf::from("/p/c.jpg"), folder("Trips-2026", "Alps")),
                    (
                        PathBuf::from("/p/d.jpg"),
                        folder("Albums without a collection", "Con- -it--")
                    ),
                ],
                "a photo once, with its first album; no separator or leading dot in a folder"
            );
            Ok(())
        })();
        std::fs::remove_dir_all(&base)?;
        result
    }

    #[test]
    #[cfg_attr(
        not(unix),
        ignore = "Unix paths; the Windows path tests are still to write"
    )]
    fn renames_move_the_links_and_broken_files_are_skipped()
    -> Result<(), Box<dyn std::error::Error>> {
        let (store, base) = store()?;
        let result = (|| -> Result<(), Box<dyn std::error::Error>> {
            let sea = store.create_album("Sea", "", None, "")?;
            store.add(&sea, &[link("/p/a.jpg"), link("/p/b.jpg")])?;
            let moves = vec![(PathBuf::from("/p/a.jpg"), PathBuf::from("/q/a.jpg"))];
            assert_eq!(store.relink(&moves)?, 1);
            let paths: Vec<_> = store
                .album(&sea)?
                .photos()
                .iter()
                .map(|l| l.path().to_owned())
                .collect();
            assert_eq!(
                paths,
                [PathBuf::from("/q/a.jpg"), PathBuf::from("/p/b.jpg")]
            );
            assert_eq!(store.remove(&sea, &[PathBuf::from("/p/b.jpg")])?, 1);
            let albums = base.join("medley").join("albums");
            std::fs::write(albums.join("00000000000000aa.txt"), "no name here\n")?;
            std::fs::write(albums.join("notes.txt"), "name = ignored\n")?;
            std::fs::write(
                albums.join("00000000000000bb.txt"),
                vec![b'#'; 9 * 1024 * 1024],
            )?;
            let shelf = store.shelf()?;
            assert_eq!(shelf.albums().len(), 1 + STARTING_CATEGORIES.len());
            assert_eq!(shelf.skipped(), 2, "the nameless and the oversized file");
            Ok(())
        })();
        std::fs::remove_dir_all(&base)?;
        result
    }

    #[test]
    #[cfg_attr(
        not(unix),
        ignore = "Unix paths; the Windows path tests are still to write"
    )]
    fn stars_and_favorite_categories_share_one_favorites() -> Result<(), Box<dyn std::error::Error>>
    {
        let (store, base) = store()?;
        let result = (|| -> Result<(), Box<dyn std::error::Error>> {
            let shelf = store.shelf()?;
            let favorites = shelf.favorites().ok_or("no Favorites")?;
            let names: Vec<_> = shelf
                .albums_of(favorites)
                .iter()
                .map(|a| a.name())
                .collect();
            assert_eq!(names, STARTING_CATEGORIES);
            assert_eq!(store.shelf()?.albums().len(), 3);
            assert!(!store.ensure_favorites()?, "made only once");
            let travel = shelf.albums_of(favorites)[0].id().clone();
            assert_eq!(store.star(&[link("/p/a.jpg"), link("/p/b.jpg")])?, 2);
            assert_eq!(store.star(&[link("/p/a.jpg")])?, 0, "a favorite already");
            store.add(&travel, &[link("/p/a.jpg")])?;
            let shelf = store.shelf()?;
            assert_eq!(shelf.all_favorites().len(), 2);
            assert_eq!(
                shelf.starred.len(),
                1,
                "a.jpg left the photos without a category"
            );
            assert_eq!(store.unstar(&[PathBuf::from("/p/a.jpg")])?, 1);
            assert!(store.album(&travel)?.photos().is_empty());
            assert_eq!(store.shelf()?.favorite_paths().len(), 1);
            // The same name may be used in another collection, not twice in one.
            let own = store.create_album("Travel", "", None, "")?;
            assert_eq!(
                store.place(&own, Some(&Id::favorites())),
                Err(Error::TakenName("Travel".into()))
            );
            assert_eq!(
                store.delete_collection(&Id::favorites()),
                Err(Error::BuiltIn)
            );
            assert_eq!(
                store.rename_collection(&Id::favorites(), "Best"),
                Err(Error::BuiltIn)
            );
            assert_eq!(store.delete_album(&Id::favorites()), Err(Error::BuiltIn));
            store.relink(&[(PathBuf::from("/p/b.jpg"), PathBuf::from("/q/b.jpg"))])?;
            assert!(
                store
                    .shelf()?
                    .favorite_paths()
                    .contains(Path::new("/q/b.jpg"))
            );
            Ok(())
        })();
        std::fs::remove_dir_all(&base)?;
        result
    }

    #[test]
    fn broken_or_shared_lists_are_never_overwritten() -> Result<(), Box<dyn std::error::Error>> {
        let (store, base) = store()?;
        let result = (|| -> Result<(), Box<dyn std::error::Error>> {
            let starred = base.join("medley/albums/0000000000000000.txt");
            std::fs::write(&starred, "a hand edit without a name\n")?;
            assert!(matches!(
                store.star(&[link("/p/a.jpg")]),
                Err(Error::Broken(_))
            ));
            assert_eq!(
                std::fs::read_to_string(&starred)?,
                "a hand edit without a name\n"
            );
            let gone = store.create_collection("Gone")?;
            store.delete_collection(&gone)?;
            let before = store.shelf()?.albums().len();
            assert_eq!(
                store.create_album("Late", "", Some(&gone), ""),
                Err(Error::Gone)
            );
            assert_eq!(
                store.shelf()?.albums().len(),
                before,
                "no album is left behind"
            );
            let big = store.create_album("Big", "", None, "")?;
            let long = "x".repeat(200);
            let links: Vec<Link> = (0..45_000)
                .map(|n| link(&format!("/p/{long}/{n}.jpg")))
                .collect();
            assert_eq!(store.add(&big, &links), Err(Error::TooLarge));
            // A store other accounts may write is refused, where the system keeps modes.
            #[cfg(unix)]
            {
                let root = base.join("medley");
                std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o777))?;
                assert!(matches!(store.shelf(), Err(Error::NotPrivate(_))));
                std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o700))?;
            }
            Ok(())
        })();
        std::fs::remove_dir_all(&base)?;
        result
    }
}
