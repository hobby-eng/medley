//! The shelves: Photos, Video, Music and Books. A collection stands on one shelf and its albums
//! with it; the Shelves panel shows each shelf with how many files its albums hold, and a
//! click shows that shelf's collections. An album of music opens in Browse → Music and one of
//! books in Browse → Books; a track or a book goes into an album of its own shelf, in a
//! collection named after the shelf when there is none yet.
use super::{Library, Main, count};
#[cfg(any(feature = "music", feature = "books"))]
use super::{Organizer, Pane};
use crate::albums::{self, Id, Link, Media};
#[cfg(any(feature = "music", feature = "books"))]
use slint::ComponentHandle;
use std::path::{Path, PathBuf};

impl Library {
    /// The Shelves panel's click: the lists show the collections of that shelf.
    pub(in super::super) fn open_media(&mut self, ui: &Main, index: i32) {
        let media = Media::from_index(usize::try_from(index).unwrap_or(0));
        self.organizing.media = media;
        self.organizing.collection = None;
        self.reload_albums(ui);
        let on_shelf = self.organizing.shelf.collections_on(media).len();
        ui.set_browser_status(
            format!(
                "{}: {} with {}.",
                media.name(),
                count(on_shelf, "collection", "collections"),
                count(self.organizing.shelf.count_on(media), "file", "files")
            )
            .into(),
        );
    }

    /// The albums on a shelf, by name, for the Add to album choices of Music and Books.
    pub(in super::super) fn albums_on(&self, media: Media) -> Vec<(Id, String)> {
        let shelf = &self.organizing.shelf;
        let shelves = shelf.media_map();
        let mut albums: Vec<(Id, String)> = shelf
            .albums()
            .iter()
            .filter(|album| shelves.get(album.id()) == Some(&media))
            .map(|album| (album.id().clone(), album.name().to_owned()))
            .collect();
        albums.sort_by_key(|(_, name)| name.to_lowercase());
        albums
    }

    /// The shelf's collection new albums go into: its first, else a new one named after the
    /// shelf, or after the shelf and a number when another shelf has that name.
    fn shelf_collection(&self, store: &albums::Store, media: Media) -> Result<Id, albums::Error> {
        if let Some(collection) = self.organizing.shelf.collections_on(media).first() {
            return Ok(collection.id().clone());
        }
        let mut last = None;
        for n in 1..10 {
            let name = match n {
                1 => media.name().to_owned(),
                n => format!("{} {n}", media.name()),
            };
            match store.create_collection_on(&name, media) {
                Err(albums::Error::TakenName(taken)) => {
                    last = Some(albums::Error::TakenName(taken))
                }
                made => return made,
            }
        }
        Err(last.unwrap_or(albums::Error::TooMany))
    }

    /// Puts files into an album of a shelf: the album `album` when given, else the shelf's
    /// album named `name`, made in the shelf's collection when there is none. Returns what to
    /// say.
    #[cfg_attr(
        not(any(feature = "music", feature = "books")),
        expect(dead_code, reason = "only Music and Books add files to their shelves")
    )]
    pub(in super::super) fn add_to_shelf(
        &mut self,
        ui: &Main,
        media: Media,
        album: Option<Id>,
        name: &str,
        files: &[PathBuf],
    ) -> String {
        let links: Vec<Link> = files
            .iter()
            .filter_map(|path| {
                let size = std::fs::metadata(path).ok()?.len();
                Some(Link::new(path.clone(), size))
            })
            .collect();
        if links.is_empty() {
            return "Choose a file to add.".into();
        }
        let named = self
            .albums_on(media)
            .into_iter()
            .find(|(_, existing)| existing.to_lowercase() == name.trim().to_lowercase())
            .map(|(id, _)| id);
        let added = (|| -> Result<(String, usize), albums::Error> {
            let store = self.organizing.store()?;
            let album = match album.or(named) {
                Some(album) => album,
                None => {
                    let collection = self.shelf_collection(&store, media)?;
                    let created =
                        crate::files::utc_text(std::time::SystemTime::now()).unwrap_or_default();
                    store.create_album_on(name, "", Some(&collection), &created, media)?
                }
            };
            let added = store.add(&album, &links)?;
            let name = store.album(&album)?.name().to_owned();
            Ok((name, added))
        })();
        self.reload_albums(ui);
        match added {
            Ok((name, 0)) => format!("{name} holds this already."),
            Ok((name, n)) => format!(
                "Added {} to {name} on the {} shelf. The files stay where they are.",
                count(n, "file", "files"),
                media.name()
            ),
            Err(error) => error.to_string(),
        }
    }

    /// Takes a file out of an album of music or books; the file stays where it is.
    #[cfg_attr(
        not(any(feature = "music", feature = "books")),
        expect(
            dead_code,
            reason = "only Music and Books take files out of their albums"
        )
    )]
    pub(in super::super) fn remove_from_shelf(
        &mut self,
        ui: &Main,
        album: &Id,
        file: &Path,
    ) -> String {
        let removed = self
            .organizing
            .store()
            .and_then(|store| store.remove(album, &[file.to_path_buf()]));
        self.reload_albums(ui);
        match removed {
            Ok(_) => {
                self.open_on_shelf(ui, album);
                format!(
                    "Took {} out of the album; the file stays where it is.",
                    crate::files::label(file)
                )
            }
            Err(error) => error.to_string(),
        }
    }

    /// Opens an album of music or books in its own pane; false for an album of photos, which
    /// the photo list shows.
    pub(in super::super) fn open_on_shelf(&mut self, ui: &Main, album: &Id) -> bool {
        let media = self.organizing.shelf.media_of(album);
        let Some(found) = self.organizing.shelf.album(album) else {
            return false;
        };
        let name = found.name().to_owned();
        let paths: Vec<PathBuf> = found
            .photos()
            .iter()
            .map(|link| link.path().to_path_buf())
            .collect();
        match media {
            #[cfg(feature = "music")]
            Media::Music => {
                self.list_music_paths(ui, album, &name, paths);
                ui.global::<Organizer>().set_browse(Pane::Music as i32);
                true
            }
            #[cfg(feature = "books")]
            Media::Books => {
                self.list_books_paths(ui, album, &name, paths);
                ui.global::<Organizer>().set_browse(Pane::Books as i32);
                true
            }
            Media::Photos => false,
            _ => {
                ui.set_browser_status(
                    format!(
                        "{name} lists {}; Medley opens these files in a later version.",
                        count(paths.len(), "file", "files")
                    )
                    .into(),
                );
                true
            }
        }
    }
}
