//! The lists that show albums and collections: the Albums and Collections lists of the Browse
//! menu, the Collections panel, the Add to album menu, and the Tags and Dates lists.
use super::{Library, Main, Opening, Organizer, browse, count};
use crate::albums::{self, Id, Order, Store};
use crate::files;
use crate::workspaces::viewer::{
    AlbumPick, AlbumRow, CollectionRow, CountRow, ShelfCount, ShelfRow,
};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

fn names<'a>(items: impl Iterator<Item = &'a str>) -> ModelRc<SharedString> {
    super::super::super::names(items.map(str::to_owned))
}

impl Library {
    /// Reads the albums and collections again and fills every list and menu that shows them.
    pub(in super::super) fn reload_albums(&mut self, ui: &Main) {
        let o = &mut self.organizing;
        o.shelf = match o.store.as_ref().map(Store::shelf) {
            Some(Ok(shelf)) => shelf,
            // The lists that showed stay, so no star or album seems to vanish.
            Some(Err(error)) => {
                ui.set_browser_status(error.to_string().into());
                std::mem::take(&mut o.shelf)
            }
            None => albums::Shelf::default(),
        };
        o.favorites = o.shelf.favorite_paths();
        if o.shelf.skipped() > 0 {
            let files = count(o.shelf.skipped(), "album file", "album files");
            ui.set_browser_status(
                format!("{files} could not be read and stay as they are.").into(),
            );
        }
        // The Add to album menu of a photo offers the photos' collections.
        let mut picks = Vec::new();
        o.picks.clear();
        for collection in o.shelf.collections_on(albums::Media::Photos) {
            let albums = o.shelf.albums_of(collection);
            picks.push(AlbumPick {
                name: collection.name().into(),
                albums: names(albums.iter().map(|a| a.name())),
                favorites: *collection.id() == Id::favorites(),
            });
            o.picks.push((
                collection.id().clone(),
                albums.iter().map(|a| a.id().clone()).collect(),
            ));
        }
        let loose = o.shelf.standalone_on(albums::Media::Photos);
        o.loose = loose.iter().map(|a| a.id().clone()).collect();
        let global = ui.global::<Organizer>();
        global.set_picks(ModelRc::new(VecModel::from(picks)));
        global.set_loose(names(loose.iter().map(|a| a.name())));
        self.fill_albums(ui);
        self.fill_collections(ui);
        self.fill_shelf(ui);
        self.fill_shelves(ui);
        self.show_favorites();
        self.show_starred(ui);
    }

    /// The Albums list: every album, or the albums of one collection; Favorites starts with a
    /// row for every favorite.
    pub(super) fn fill_albums(&mut self, ui: &Main) {
        let global = ui.global::<Organizer>();
        let o = &mut self.organizing;
        let order = Order::from_index(global.get_album_sort());
        let collection = o.collection.as_ref().and_then(|c| o.shelf.collection(c));
        let in_favorites = collection.is_some_and(|c| *c.id() == Id::favorites());
        let media = o.media;
        let shelves = o.shelf.media_map();
        let mut albums: Vec<&albums::Album> = match collection {
            Some(collection) => o.shelf.albums_of(collection),
            None => o
                .shelf
                .albums()
                .iter()
                .filter(|album| shelves.get(album.id()) == Some(&media))
                .collect(),
        };
        order.sort(&mut albums);
        let mut rows = Vec::new();
        o.album_rows.clear();
        if in_favorites {
            let all = o.shelf.all_favorites().len();
            rows.push(AlbumRow {
                name: "All favorites".into(),
                detail: format!("{} with a star", count(all, "photo", "photos")).into(),
                menu: false,
                ..Default::default()
            });
            o.album_rows.push(Opening::AllFavorites);
        }
        // A collection's own photos, beside its albums, open as a list of their own.
        if let Some(collection) = collection
            .filter(|c| !in_favorites && super::holds_files(c.media()) && !c.photos().is_empty())
        {
            rows.push(AlbumRow {
                name: format!("Photos in {}", collection.name()).into(),
                detail: format!(
                    "{} of its own",
                    count(collection.photos().len(), "photo", "photos")
                )
                .into(),
                menu: false,
                ..Default::default()
            });
            o.album_rows
                .push(Opening::CollectionPhotos(collection.id().clone()));
        }
        let mut previous = None;
        for album in albums {
            let heading = order.heading(album);
            let shown = if previous.as_ref() == Some(&heading) {
                String::new()
            } else {
                heading.clone()
            };
            previous = Some(heading);
            let mut detail = vec![count(album.photos().len(), "photo", "photos")];
            detail.extend(album.folder().map(files::label));
            if let Some(day) = album.created().get(..10) {
                detail.push(format!("made {day}"));
            }
            rows.push(AlbumRow {
                name: album.name().into(),
                detail: detail.join(" · ").into(),
                categories: album.categories().join(", ").into(),
                heading: shown.into(),
                menu: true,
            });
            o.album_rows.push(Opening::Album(album.id().clone()));
        }
        global.set_collection(collection.map(|c| c.name()).unwrap_or_default().into());
        global.set_in_favorites(in_favorites);
        global.set_albums(ModelRc::new(VecModel::from(rows)));
    }

    /// The Collections list, Favorites first.
    fn fill_collections(&mut self, ui: &Main) {
        let o = &mut self.organizing;
        let on_shelf = o.shelf.collections_on(o.media);
        let rows: Vec<CollectionRow> = on_shelf
            .iter()
            .map(|c| {
                let albums = o.shelf.albums_of(c);
                let few = albums
                    .iter()
                    .take(6)
                    .map(|a| a.name())
                    .collect::<Vec<_>>()
                    .join(", ");
                let favorites = *c.id() == Id::favorites();
                let kind = if favorites {
                    ("category", "categories")
                } else {
                    ("album", "albums")
                };
                let detail = count(albums.len(), kind.0, kind.1);
                CollectionRow {
                    name: c.name().into(),
                    detail: if few.is_empty() {
                        detail
                    } else {
                        format!("{detail}: {few}")
                    }
                    .into(),
                    menu: !favorites,
                }
            })
            .collect();
        o.collection_rows = on_shelf.iter().map(|c| c.id().clone()).collect();
        ui.global::<Organizer>()
            .set_collections(ModelRc::new(VecModel::from(rows)));
    }

    /// The Collections panel: Favorites with its categories, each collection with its albums,
    /// then the albums that stand alone.
    pub(super) fn fill_shelf(&mut self, ui: &Main) {
        let o = &mut self.organizing;
        ui.global::<Organizer>()
            .set_music_shelf(o.media == crate::albums::Media::Music);
        let mut rows = Vec::new();
        o.shelf_rows.clear();
        let shown = o.shown.clone();
        // A collection's own photos light up the collection's row.
        let current = |opening: &Opening| match (shown.as_ref(), opening) {
            (Some(Opening::CollectionPhotos(id)), Opening::Collection(row)) => id == row,
            _ => shown.as_ref() == Some(opening),
        };
        for collection in o.shelf.collections_on(o.media) {
            let opening = if *collection.id() == Id::favorites() {
                Opening::AllFavorites
            } else {
                Opening::Collection(collection.id().clone())
            };
            rows.push(ShelfRow {
                name: collection.name().into(),
                depth: 0,
                album: false,
                current: current(&opening),
            });
            o.shelf_rows.push(opening);
            for album in o.shelf.albums_of(collection) {
                let opening = Opening::Album(album.id().clone());
                rows.push(ShelfRow {
                    name: album.name().into(),
                    depth: 1,
                    album: true,
                    current: current(&opening),
                });
                o.shelf_rows.push(opening);
            }
        }
        for album in o.shelf.standalone_on(o.media) {
            let opening = Opening::Album(album.id().clone());
            rows.push(ShelfRow {
                name: album.name().into(),
                depth: 0,
                album: true,
                current: current(&opening),
            });
            o.shelf_rows.push(opening);
        }
        ui.global::<Organizer>()
            .set_shelf(ModelRc::new(VecModel::from(rows)));
    }

    /// The Shelves panel: each shelf with how many files its collections hold.
    pub(super) fn fill_shelves(&mut self, ui: &Main) {
        let o = &self.organizing;
        let rows: Vec<ShelfCount> = albums::Media::ALL
            .iter()
            .map(|media| ShelfCount {
                name: media.name().into(),
                count: i32::try_from(o.shelf.count_on(*media)).unwrap_or(i32::MAX),
            })
            .collect();
        let global = ui.global::<Organizer>();
        global.set_shelves(ModelRc::new(VecModel::from(rows)));
        global.set_media(i32::try_from(o.media.index()).unwrap_or(0));
        // The Add to album choices of Music and Books: New album, then the shelf's albums.
        let choices = |media: albums::Media| {
            let names = std::iter::once("New album".to_owned())
                .chain(self.albums_on(media).into_iter().map(|(_, name)| name));
            super::super::super::names(names)
        };
        #[cfg(feature = "music")]
        ui.global::<crate::workspaces::viewer::Music>()
            .set_albums(choices(albums::Media::Music));
        #[cfg(feature = "books")]
        ui.global::<crate::workspaces::viewer::Books>()
            .set_albums(choices(albums::Media::Books));
        let _ = choices;
    }

    /// Fills the Tags and Dates lists from the listed photos.
    pub(super) fn fill_counts(&mut self, ui: &Main) {
        let tags = browse::tags(self.items.iter().map(|i| i.tags.as_slice()));
        let dates = browse::dates(
            self.items.iter().map(|i| i.date.as_str()),
            &self.organizing.open_dates,
        );
        let rows = |counts: &[browse::Count]| {
            ModelRc::new(VecModel::from(
                counts
                    .iter()
                    .map(|c| CountRow {
                        name: c.name.as_str().into(),
                        count: i32::try_from(c.count).unwrap_or(i32::MAX),
                        depth: i32::try_from(c.depth).unwrap_or_default(),
                        branch: c.branch,
                        open: c.open,
                    })
                    .collect::<Vec<_>>(),
            ))
        };
        let global = ui.global::<Organizer>();
        global.set_tags(rows(&tags));
        global.set_dates(rows(&dates));
        self.organizing.tag_keys = tags.into_iter().map(|c| c.key).collect();
        self.organizing.date_keys = dates.into_iter().map(|c| c.key).collect();
    }
}
