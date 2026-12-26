//! Albums, collections and favorites in the viewer: the Browse lists, the Collections panel, the
//! Add to album menu, opening an album or every favorite, the star, and the name and plan dialogs.
//! The album files belong to `crate::albums`; moving files and finding missing photos live in
//! `relocate`. The lists that show albums, collections, tags and dates are filled in `lists`.
mod lists;
mod shelves;

use super::{Library, Main, Organizer, Request, browse, order::Narrow};
use crate::albums::{self, Id, Link, Shelf, Store};
use crate::files;
use crate::workspaces::viewer::Command;
use slint::{ComponentHandle, Model, SharedString};
use std::{
    cell::RefCell,
    collections::{BTreeSet, HashSet},
    path::PathBuf,
    rc::Rc,
};

/// What the main area lists, as `Organizer.browse` numbers it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Pane {
    Photos = 0,
    Albums = 1,
    Collections = 2,
    Tags = 3,
    Dates = 4,
    People = 5,
    Map = 6,
    Music = 7,
    Books = 8,
}

/// What a row of the Albums list or the Collections panel opens.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Opening {
    AllFavorites,
    Collection(Id),
    /// The photos a collection holds itself, beside its albums.
    CollectionPhotos(Id),
    Album(Id),
}

/// A list of the store that holds photos: an album, a collection's own photos, or the
/// favorites.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Holder {
    Album(Id),
    Collection(Id),
    Favorites,
}

/// A plan waiting for its confirmation in the plan dialog.
pub(super) enum Plan {
    /// The moves, and for an arrangement the folder chosen, under which missing folders are made.
    Move(Vec<(PathBuf, files::moves::Step)>, Option<PathBuf>),
    DeleteAlbum(Id),
    DeleteCollection(Id),
    /// An album merged into another: its photos go there, then it is deleted.
    MergeAlbum(Id, Id),
    /// A collection merged into another, or into a new Merged collection.
    MergeCollection(Id, Option<Id>),
}

/// The organizing state of one window.
pub(super) struct Organizing {
    /// `None` when there is no home folder to keep albums in.
    store: Option<Store>,
    shelf: Shelf,
    /// Every photo with a star, for the marks on the rows.
    favorites: HashSet<PathBuf>,
    /// What the rows of the Albums list, the Collections list and the Collections panel open.
    album_rows: Vec<Opening>,
    collection_rows: Vec<Id>,
    shelf_rows: Vec<Opening>,
    /// The collection whose albums the Albums list shows.
    collection: Option<Id>,
    /// The lists that drops waiting for the worker go into, in their order.
    pub(super) dropping: std::collections::VecDeque<Holder>,
    /// The photo a drag from the list began on.
    dragged: Option<PathBuf>,
    /// The Add to album menu: each collection with its album ids, then the loose albums.
    picks: Vec<(Id, Vec<Id>)>,
    /// The Place menu of the album whose menu opened: the collections of its own shelf.
    places: Vec<Id>,
    /// The Merge into menus: the other albums of the album's shelf, and the other collections of
    /// the collection's shelf.
    partners: Vec<Id>,
    joins: Vec<Id>,
    /// The albums or the collections a list of the Library menu shows.
    library: Vec<Id>,
    loose: Vec<Id>,
    /// What the photo list shows instead of a folder: an album, or every favorite.
    shown: Option<Opening>,
    /// An album or Favorites whose links the worker checks now, with its name and a note for the
    /// status line.
    pending: Option<(u64, Opening, String, Option<String>)>,
    /// The keys behind the rows of the Tags and Dates lists, and the open years and months.
    tag_keys: Vec<String>,
    date_keys: Vec<String>,
    open_dates: BTreeSet<String>,
    /// The album or collection whose menu was opened last.
    menu_album: Option<Id>,
    menu_collection: Option<Id>,
    /// What the name dialog saves: the album or collection it edits, the collection a new album
    /// goes into, and whether the new album takes the chosen photos.
    editing: Option<Id>,
    into: Option<Id>,
    with_photos: bool,
    pub plan: Option<Plan>,
    /// The shelf whose collections the lists show.
    pub(super) media: albums::Media,
}

impl Organizing {
    pub(super) fn new(store: Option<Store>) -> Self {
        Self {
            store,
            shelf: Shelf::default(),
            favorites: HashSet::new(),
            album_rows: Vec::new(),
            collection_rows: Vec::new(),
            shelf_rows: Vec::new(),
            collection: None,
            dropping: std::collections::VecDeque::new(),
            dragged: None,
            picks: Vec::new(),
            places: Vec::new(),
            partners: Vec::new(),
            joins: Vec::new(),
            library: Vec::new(),
            loose: Vec::new(),
            shown: None,
            pending: None,
            tag_keys: Vec::new(),
            date_keys: Vec::new(),
            open_dates: BTreeSet::new(),
            menu_album: None,
            menu_collection: None,
            editing: None,
            into: None,
            with_photos: false,
            plan: None,
            media: albums::Media::Photos,
        }
    }

    /// Each listed photo with the `Collection/Album` folder Arrange files by collections gives it.
    pub(super) fn arrangement(&self) -> Vec<(PathBuf, PathBuf)> {
        self.shelf.arrangement()
    }

    /// The store, or why there is none.
    pub(super) fn store(&self) -> Result<Store, albums::Error> {
        self.store.clone().ok_or(albums::Error::NoFolder)
    }

    /// The list of the store the photos shown belong to.
    pub(super) fn holder(&self) -> Option<Holder> {
        match self.shown.as_ref()? {
            Opening::Album(id) => Some(Holder::Album(id.clone())),
            Opening::CollectionPhotos(id) => Some(Holder::Collection(id.clone())),
            Opening::AllFavorites => Some(Holder::Favorites),
            Opening::Collection(_) => None,
        }
    }

    pub(super) fn is_favorite(&self, path: &std::path::Path) -> bool {
        self.favorites.contains(path)
    }
}

/// `n` things, as a person reads it.
pub(super) fn count(n: usize, one: &str, many: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {many}")
    }
}

impl Library {
    /// Makes Favorites when the store has none yet, then fills the lists.
    pub(super) fn start_albums(&mut self, ui: &Main) {
        if let Ok(store) = self.organizing.store()
            && let Err(error) = store.ensure_favorites()
        {
            ui.set_browser_status(error.to_string().into());
        }
        self.reload_albums(ui);
    }

    /// Shows a Browse list, or the photos again.
    pub(super) fn show_pane(&mut self, ui: &Main, pane: Pane) {
        match pane {
            Pane::Albums => {
                self.organizing.collection = None;
                self.reload_albums(ui);
            }
            Pane::Collections => self.reload_albums(ui),
            Pane::Tags | Pane::Dates => self.fill_counts(ui),
            #[cfg(feature = "faces")]
            Pane::People => self.show_people(ui),
            #[cfg(not(feature = "faces"))]
            Pane::People => {}
            Pane::Map => self.show_map(ui),
            #[cfg(feature = "music")]
            Pane::Music => self.show_music(ui),
            #[cfg(not(feature = "music"))]
            Pane::Music => {}
            #[cfg(feature = "books")]
            Pane::Books => self.show_books(ui),
            #[cfg(not(feature = "books"))]
            Pane::Books => {}
            Pane::Photos => {}
        }
        ui.global::<Organizer>().set_browse(pane as i32);
    }

    /// Lists an album's photos, or every favorite, in place of the folder. The worker first finds
    /// out which photos are where the links say; the others show as missing and are not read.
    /// `note` is added to the status line once the photos show.
    fn open(&mut self, ui: &Main, opening: Opening, note: Option<String>) {
        let (name, links) = match &opening {
            Opening::Collection(id) => {
                self.organizing.collection = Some(id.clone());
                self.fill_albums(ui);
                ui.global::<Organizer>().set_browse(Pane::Albums as i32);
                return;
            }
            Opening::AllFavorites => (
                "All favorites".to_owned(),
                self.organizing.shelf.all_favorites(),
            ),
            Opening::CollectionPhotos(id) => match self.organizing.shelf.collection(id) {
                Some(collection) => (
                    format!("Photos in {}", collection.name()),
                    collection.photos().to_vec(),
                ),
                None => {
                    ui.set_browser_status(albums::Error::Gone.to_string().into());
                    return;
                }
            },
            // An album of music or books opens in its own pane.
            Opening::Album(id) if self.open_on_shelf(ui, id) => return,
            Opening::Album(id) => match self.organizing.store().and_then(|store| store.album(id)) {
                Ok(album) => (album.name().to_owned(), album.photos().to_vec()),
                Err(error) => {
                    ui.set_browser_status(error.to_string().into());
                    return;
                }
            },
        };
        ui.set_browser_status(format!("Opening {name}…").into());
        let g = self.next_scan();
        self.organizing.pending = Some((g, opening, name, note));
        self.send(ui, Request::CheckLinks(g, links));
    }

    /// Shows the photos of the album or of Favorites that the worker checked.
    pub(super) fn show_links(&mut self, ui: &Main, g: u64, links: &[(PathBuf, bool)]) {
        if self.organizing.pending.as_ref().map(|p| p.0) != Some(g) {
            return;
        }
        let Some((_, opening, name, note)) = self.organizing.pending.take() else {
            return;
        };
        let (present, missing) = self.list_links(links);
        self.organizing.shown = Some(opening);
        let global = ui.global::<Organizer>();
        global.set_in_album(matches!(
            self.organizing.holder(),
            Some(Holder::Album(_) | Holder::Collection(_))
        ));
        global.set_missing(i32::try_from(missing).unwrap_or(i32::MAX));
        global.set_browse(Pane::Photos as i32);
        self.open_folder = None;
        self.show_tree(ui);
        self.fill_shelf(ui);
        self.refresh(ui);
        ui.set_browser_location(name.as_str().into());
        let photos = count(present, "photo", "photos");
        let mut message = match missing {
            0 => format!("{name} · {photos}"),
            n => format!(
                "{name} · {photos} · {n} missing: Find missing photos looks for them by name \
                 and size."
            ),
        };
        if let Some(note) = note {
            message = format!("{note} {message}");
        }
        ui.set_browser_status(message.into());
    }

    /// Opens again the album or Favorites whose link check a cancelled folder choice stopped;
    /// `message`, why the folder did not open, stays in the status line before the album's.
    pub(super) fn resume_opening(&mut self, ui: &Main, message: String) {
        if let Some((_, opening, _, note)) = self.organizing.pending.take() {
            let note = match note {
                Some(note) => format!("{message} {note}"),
                None => message,
            };
            self.open(ui, opening, Some(note));
        }
    }

    /// Lists the shown album, or every favorite, again; `note` goes before its status.
    pub(super) fn reopen(&mut self, ui: &Main, note: Option<String>) {
        if let Some(shown) = self.organizing.shown.clone() {
            self.open(ui, shown, note);
        }
    }

    /// Replaces the list with these photos; returns how many are where the links say and how many
    /// are missing.
    fn list_links(&mut self, links: &[(PathBuf, bool)]) -> (usize, usize) {
        self.clear_list();
        let mut present = Vec::new();
        let mut missing = 0;
        for (path, there) in links {
            if !self.items.add(path.clone()) {
                continue;
            }
            if *there {
                present.push(path.clone());
            } else if let Some(item) = self.items.get_mut(path) {
                missing += 1;
                item.known = true;
                item.failed = true;
                item.row.dims = "Missing".into();
                item.structure = "Not found where the album says. Find missing photos looks for \
                                  it by name and size."
                    .into();
            }
        }
        self.show_favorites();
        let found = present.len();
        self.thumbnails.list(self.scan_id(), present);
        (found, missing)
    }

    /// Forgets the album or the favorites when the list shows a folder or chosen photos again.
    pub(super) fn leave_references(&mut self, ui: &Main) {
        self.organizing.shown = None;
        self.organizing.pending = None;
        self.narrow = None;
        let global = ui.global::<Organizer>();
        global.set_in_album(false);
        global.set_missing(0);
        global.set_browse(Pane::Photos as i32);
        self.fill_shelf(ui);
    }

    /// Marks the listed photos that have a star.
    pub(super) fn show_favorites(&mut self) {
        for item in 0..self.items.len() {
            let favorite = self.organizing.favorites.contains(self.items[item].path());
            if self.items[item].row.favorite != favorite {
                self.items[item].row.favorite = favorite;
                if let Some(photo) = self.photo_of(item) {
                    self.rows.set_row_data(photo, self.items[item].row.clone());
                }
            }
        }
    }

    /// Tells the menus whether every photo a command acts on has a star.
    pub(super) fn show_starred(&self, ui: &Main) {
        let targets = self.targets();
        let starred = !targets.is_empty() && targets.iter().all(|p| self.organizing.is_favorite(p));
        ui.global::<Organizer>().set_starred(starred);
    }

    /// The photos a command for "these photos" acts on, with their sizes for album links, and
    /// how many could not be read. A size the facts gave is used as it is; only the others are
    /// asked of the system.
    fn links(&self) -> (Vec<Link>, usize) {
        self.links_of(self.targets())
    }

    /// Links to these files, with their sizes; also how many could not be read.
    pub(super) fn links_of(&self, paths: Vec<PathBuf>) -> (Vec<Link>, usize) {
        let mut unreadable = 0;
        let links = paths
            .into_iter()
            .filter_map(|path| {
                let known = self
                    .items
                    .find(&path)
                    .map(|i| &self.items[i])
                    .filter(|item| item.known && item.size_bytes > 0)
                    .map(|item| item.size_bytes);
                match known.or_else(|| std::fs::metadata(&path).ok().map(|info| info.len())) {
                    Some(size) => Some(Link::new(path, size)),
                    None => {
                        unreadable += 1;
                        None
                    }
                }
            })
            .collect();
        (links, unreadable)
    }

    /// The note for things that could not be read and were left out.
    pub(super) fn left_out(unreadable: usize, (one, many): (&str, &str)) -> String {
        match unreadable {
            0 => String::new(),
            n => format!(" {} could not be read and stayed out.", count(n, one, many)),
        }
    }

    /// Stars the photos, or takes their stars off when every one has a star.
    fn toggle_star(&mut self, ui: &Main) {
        let targets = self.targets();
        let starred = !targets.is_empty() && targets.iter().all(|p| self.organizing.is_favorite(p));
        let (links, unreadable) = if starred {
            (Vec::new(), 0)
        } else {
            self.links()
        };
        let result = if starred {
            self.remove_from(&Holder::Favorites, &targets)
        } else {
            self.add_to(&Holder::Favorites, &links)
        };
        let message = match &result {
            Ok(n) if starred => format!("Took the star off {}.", count(*n, "photo", "photos")),
            Ok(n) => format!(
                "Starred {}; they are in Favorites.{}",
                count(*n, "photo", "photos"),
                Self::left_out(unreadable, ("photo", "photos"))
            ),
            Err(error) => error.to_string(),
        };
        self.reload_albums(ui);
        // Photos leave All favorites only when their stars are really off.
        if starred && result.is_ok() && self.organizing.shown == Some(Opening::AllFavorites) {
            self.drop_listed(ui, &targets);
        }
        ui.set_browser_status(message.into());
    }

    /// Takes photos out of the list, as when they left the album it shows or went to the trash.
    /// A selected photo that goes gives the selection to the next that stays, else the one
    /// before.
    pub(super) fn drop_listed(&mut self, ui: &Main, paths: &[PathBuf]) {
        let gone: HashSet<&std::path::Path> = paths.iter().map(PathBuf::as_path).collect();
        // The selected photo's place, and the photo after it that stays, else the one before.
        let mut successor = None;
        if self.selected.as_deref().is_some_and(|p| gone.contains(p)) {
            let at = self.selected_photo().unwrap_or(0).min(self.visible.len());
            let stays = |item: &&usize| !gone.contains(self.items[**item].path());
            let next = self.visible[at..]
                .iter()
                .find(stays)
                .or_else(|| self.visible[..at].iter().rev().find(stays))
                .map(|&item| self.items[item].path().to_path_buf());
            successor = Some((at, next));
        }
        self.items.retain(|item| !gone.contains(item.path()));
        self.holding = (0..self.items.len())
            .filter(|i| self.items[*i].thumb.is_some())
            .collect();
        self.visible.clear();
        self.position.clear();
        self.refresh(ui);
        // The list fell back to its first photo; the photo that took the place is chosen
        // instead, read and shown as any photo chosen is, or the same place when it went too.
        if let Some((at, next)) = successor {
            let index = next
                .as_deref()
                .and_then(|path| self.photo_at(path))
                .or_else(|| self.visible.len().checked_sub(1).map(|last| at.min(last)));
            // Chosen as a key would choose it: brought into view and read at once.
            if let Some(index) = index.and_then(|i| i32::try_from(i).ok()) {
                self.select_mode(ui, index, true);
            }
        }
    }

    /// The album chosen in the Add to album menu.
    fn chosen_album(&self, ui: &Main) -> Option<Id> {
        let global = ui.global::<Organizer>();
        let album = usize::try_from(global.get_choice_album()).ok()?;
        match usize::try_from(global.get_choice_collection()) {
            Ok(c) => self.organizing.picks.get(c)?.1.get(album).cloned(),
            Err(_) => self.organizing.loose.get(album).cloned(),
        }
    }

    /// The collection chosen in a menu, or none.
    fn chosen_collection(&self, ui: &Main) -> Option<Id> {
        let index = usize::try_from(ui.global::<Organizer>().get_choice_collection()).ok()?;
        self.organizing.picks.get(index).map(|(id, _)| id.clone())
    }

    /// Adds the chosen photos to an album; the files stay where they are.
    fn add_to_album(&mut self, ui: &Main, album: &Id) {
        let chosen = self.targets();
        let message = self.add_files_to_album(ui, album.clone(), chosen, ("photo", "photos"));
        ui.set_browser_status(message.into());
    }

    /// Adds these files to an album as links, the files staying where they are; says how it
    /// went, naming them as `nouns`.
    pub(super) fn add_files_to_album(
        &mut self,
        ui: &Main,
        album: Id,
        paths: Vec<PathBuf>,
        nouns: (&str, &str),
    ) -> String {
        let (links, unreadable) = self.links_of(paths);
        let holder = Holder::Album(album);
        let result = self.add_to(&holder, &links);
        let message = Self::added(&self.holder_name(&holder), result, unreadable, nouns);
        self.reload_albums(ui);
        message
    }

    /// The albums of photos, by id and name, in the shelf's order.
    pub(super) fn photo_albums(&self) -> Vec<(Id, String)> {
        let shelf = &self.organizing.shelf;
        shelf
            .albums()
            .iter()
            .filter(|album| shelf.media_of(album.id()) == albums::Media::Photos)
            .map(|album| (album.id().clone(), album.name().to_owned()))
            .collect()
    }

    /// The list dropped files go into: the album of music or books open in its pane, the
    /// collection of photos or videos or Favorites whose albums show, else the album, the
    /// collection's own photos or the favorites the photo list shows, also behind tags, dates,
    /// people or the map; none while a folder or chosen files show.
    fn drop_target(&self, ui: &Main) -> Option<Holder> {
        let browse = ui.global::<Organizer>().get_browse();
        if browse == Pane::Albums as i32 {
            // A collection of music or books, or All albums, takes no files: they open instead.
            let collection = self.organizing.collection.as_ref()?;
            if *collection == Id::favorites() {
                return Some(Holder::Favorites);
            }
            let held = self.organizing.shelf.collection(collection)?;
            return holds_files(held.media()).then(|| Holder::Collection(collection.clone()));
        }
        if browse == Pane::Music as i32 || browse == Pane::Books as i32 {
            // A folder of music or books dropped there opens, as before.
            return self.pane_album(browse).cloned().map(Holder::Album);
        }
        // Tags, dates, people and the map stand before the photo list: its list takes them.
        self.organizing.holder()
    }

    /// The album of music or books that pane `browse` shows, if it is one of those.
    fn pane_album(&self, browse: i32) -> Option<&Id> {
        #[cfg(feature = "music")]
        if browse == Pane::Music as i32 {
            return self.music.album.as_ref();
        }
        #[cfg(feature = "books")]
        if browse == Pane::Books as i32 {
            return self.books.album.as_ref();
        }
        let _ = browse;
        None
    }

    /// Takes the files of a drop: into the album or collection open, kept at once with no Save,
    /// only as links, the files staying where they are; else folders open and files are listed,
    /// as before. Nothing is taken while StegoCode is open.
    pub(super) fn take_drop(&mut self, ui: &Main) {
        let paths = std::mem::take(&mut self.dropped);
        if super::io::thumbnails::held() {
            return;
        }
        if let Some(holder) = self.drop_target(ui) {
            // The worker finds the files and their sizes; `gathered` puts them in.
            self.organizing.dropping.push_back(holder);
            ui.set_browser_status("Adding the dropped files…".into());
            self.send(ui, Request::Gather(paths));
            return;
        }
        // A folder replaces the list, and dropped files are added to it after.
        let (folders, files): (Vec<PathBuf>, Vec<PathBuf>) =
            paths.into_iter().partition(|path| path.is_dir());
        for folder in folders {
            self.send(ui, Request::Folder(self.next_scan(), folder));
        }
        if !files.is_empty() {
            self.send(ui, Request::Files(self.scan_id(), files));
        }
    }

    /// Puts the files the worker gathered for a drop into the list it was dropped on, those that
    /// belong on its shelf, and shows the list anew.
    pub(super) fn gathered(&mut self, ui: &Main, links: Vec<Link>, left: usize) {
        let Some(holder) = self.organizing.dropping.pop_front() else {
            return;
        };
        let notes = if left > 0 {
            format!(
                " {} stayed out: Medley does not open them, could not read them, or a drop \
                 holds no more.",
                count(left, "file", "files")
            )
        } else {
            String::new()
        };
        self.put_into(ui, &holder, links, 0, &notes);
    }

    /// A drag from the list began on the photo at `photo` in it.
    fn drag_started(&mut self, photo: i32) {
        self.organizing.dragged = usize::try_from(photo)
            .ok()
            .and_then(|photo| self.visible.get(photo))
            .map(|&item| self.items[item].path().to_path_buf());
    }

    /// The photo a drag from the list began on, onto a row of the side panel's shelf, goes into
    /// that album or collection, with the other chosen photos when it is one of them, as files
    /// dropped from a file manager do; the files stay where they are.
    fn drop_on_shelf(&mut self, ui: &Main, row: i32) {
        let Some(opening) = usize::try_from(row)
            .ok()
            .and_then(|row| self.organizing.shelf_rows.get(row).cloned())
        else {
            return;
        };
        if super::io::thumbnails::held() {
            return;
        }
        let holder = match opening {
            Opening::Album(id) => Holder::Album(id),
            Opening::Collection(id) | Opening::CollectionPhotos(id) => Holder::Collection(id),
            Opening::AllFavorites => Holder::Favorites,
        };
        if let Holder::Collection(_) = &holder
            && !holds_files(self.holder_media(&holder))
        {
            ui.set_browser_status(
                "Photos and videos go into a collection of photos or videos.".into(),
            );
            return;
        }
        let Some(pressed) = self.organizing.dragged.take() else {
            return;
        };
        let marked = self
            .items
            .find(&pressed)
            .is_some_and(|item| self.items[item].row.marked);
        let paths = if marked {
            self.targets()
        } else {
            vec![pressed]
        };
        let (links, unreadable) = self.links_of(paths);
        self.put_into(ui, &holder, links, unreadable, "");
    }

    /// Puts files into a list of the store, those that belong on its shelf, says how it went with
    /// `notes` after, and shows the list anew where it shows.
    fn put_into(
        &mut self,
        ui: &Main,
        holder: &Holder,
        links: Vec<Link>,
        unreadable: usize,
        notes: &str,
    ) {
        let name = self.holder_name(holder);
        let media = self.holder_media(holder);
        let total = links.len();
        let links: Vec<Link> = links
            .into_iter()
            .filter(|link| media.fits(link.path()))
            .collect();
        let mut notes = notes.to_owned();
        if links.len() < total {
            notes.insert_str(
                0,
                &format!(
                    " {} of another kind stayed out.",
                    count(total - links.len(), "file", "files")
                ),
            );
        }
        if links.is_empty() {
            let unread = Self::left_out(unreadable, ("file", "files"));
            ui.set_browser_status(format!("Nothing was added to {name}.{notes}{unread}").into());
            return;
        }
        let result = self.add_to(holder, &links);
        let added = matches!(result, Ok(n) if n > 0);
        let message = Self::added(&name, result, unreadable, ("file", "files")) + &notes;
        self.reload_albums(ui);
        // The list shows anew only while it is what shows and nothing else is opening.
        let browse = ui.global::<Organizer>().get_browse();
        if added
            && let Holder::Album(album) = holder
            && self.pane_album(browse) == Some(album)
        {
            let album = album.clone();
            self.open_on_shelf(ui, &album);
        } else if added
            && browse == Pane::Photos as i32
            && self.organizing.pending.is_none()
            && self.organizing.holder().as_ref() == Some(holder)
        {
            self.reopen(ui, Some(message));
            return;
        }
        ui.set_browser_status(message.into());
    }

    /// Puts photos into a list of the store; returns how many went in.
    fn add_to(&self, holder: &Holder, links: &[Link]) -> Result<usize, albums::Error> {
        self.organizing.store().and_then(|store| match holder {
            Holder::Album(album) => store.add(album, links),
            Holder::Collection(collection) => store.add_to_collection(collection, links),
            Holder::Favorites => store.star(links),
        })
    }

    /// Takes photos out of a list of the store; returns how many left it.
    fn remove_from(&self, holder: &Holder, paths: &[PathBuf]) -> Result<usize, albums::Error> {
        self.organizing.store().and_then(|store| match holder {
            Holder::Album(album) => store.remove(album, paths),
            Holder::Collection(collection) => store.remove_from_collection(collection, paths),
            Holder::Favorites => store.unstar(paths),
        })
    }

    /// The photos a list of the store holds, as it is now.
    pub(super) fn holder_links(&self, holder: &Holder) -> Result<Vec<Link>, albums::Error> {
        let store = self.organizing.store()?;
        match holder {
            Holder::Album(album) => Ok(store.album(album)?.photos().to_vec()),
            Holder::Collection(collection) => store
                .shelf()?
                .collection(collection)
                .map(|c| c.photos().to_vec())
                .ok_or(albums::Error::Gone),
            Holder::Favorites => Ok(store.shelf()?.all_favorites()),
        }
    }

    /// A list's name, as messages give it.
    fn holder_name(&self, holder: &Holder) -> String {
        let shelf = &self.organizing.shelf;
        match holder {
            Holder::Album(album) => shelf.album(album).map(|a| a.name().to_owned()),
            Holder::Collection(collection) => {
                shelf.collection(collection).map(|c| c.name().to_owned())
            }
            Holder::Favorites => Some(albums::FAVORITES.to_owned()),
        }
        .unwrap_or_default()
    }

    /// The shelf a list stands on.
    fn holder_media(&self, holder: &Holder) -> albums::Media {
        let shelf = &self.organizing.shelf;
        match holder {
            Holder::Album(album) => shelf.media_of(album),
            Holder::Collection(collection) => shelf
                .collection(collection)
                .map_or(albums::Media::Photos, albums::Collection::media),
            Holder::Favorites => albums::Media::Photos,
        }
    }

    /// How adding to `name` went, with the things named as `nouns`.
    fn added(
        name: &str,
        result: Result<usize, albums::Error>,
        unreadable: usize,
        (one, many): (&str, &str),
    ) -> String {
        match result {
            Ok(0) if unreadable > 0 => format!(
                "Nothing was added.{}",
                Self::left_out(unreadable, (one, many))
            ),
            Ok(0) => format!("{name} holds these {many} already."),
            Ok(n) => format!(
                "Added {} to {name}; only links are kept, the files stay where they are.{}",
                count(n, one, many),
                Self::left_out(unreadable, (one, many))
            ),
            Err(error) => error.to_string(),
        }
    }

    /// Takes the chosen photos out of the album, or the collection, the list shows.
    fn remove_from_album(&mut self, ui: &Main) {
        let (holder, what) = match self.organizing.holder() {
            Some(holder @ Holder::Album(_)) => (holder, "album"),
            Some(holder @ Holder::Collection(_)) => (holder, "collection"),
            _ => return,
        };
        let paths = self.targets();
        match self.remove_from(&holder, &paths) {
            Ok(n) => {
                self.reload_albums(ui);
                self.drop_listed(ui, &paths);
                let photos = count(n, "photo", "photos");
                ui.set_browser_status(
                    format!("Took {photos} out of the {what}. The files stay where they are.")
                        .into(),
                );
            }
            Err(error) => ui.set_browser_status(error.to_string().into()),
        }
    }

    /// Opens the name dialog: `kind` as `Organizer.dialog` numbers it, 5 for a new category of
    /// Favorites.
    fn ask_names(&mut self, ui: &Main, kind: i32, editing: Option<Id>) {
        let o = &mut self.organizing;
        let (name, categories) = match (kind, editing.as_ref()) {
            (2, Some(id)) => o
                .shelf
                .album(id)
                .map(|a| (a.name().to_owned(), a.categories().join(", ")))
                .unwrap_or_default(),
            (4, Some(id)) => (
                o.shelf
                    .collection(id)
                    .map(|c| c.name().to_owned())
                    .unwrap_or_default(),
                String::new(),
            ),
            _ => (String::new(), String::new()),
        };
        o.editing = editing;
        let global = ui.global::<Organizer>();
        global.set_dialog(kind);
        global.set_name(name.into());
        global.set_categories(categories.into());
        global.set_problem("".into());
        ui.invoke_show_names();
    }

    /// Saves what the name dialog holds.
    fn save_names(&mut self, ui: &Main) -> Result<(), albums::Error> {
        let global = ui.global::<Organizer>();
        let (name, categories) = (global.get_name(), global.get_categories());
        let store = self.organizing.store()?;
        match (global.get_dialog(), self.organizing.editing.clone()) {
            (1 | 5, _) => {
                let created = files::utc_text(std::time::SystemTime::now()).unwrap_or_default();
                // An album made from the photo list holds photos; one made elsewhere stands on
                // the shelf shown.
                let media = if global.get_browse() == Pane::Photos as i32 {
                    albums::Media::Photos
                } else {
                    self.organizing.media
                };
                let id = store.create_album_on(
                    &name,
                    &categories,
                    self.organizing.into.as_ref(),
                    &created,
                    media,
                )?;
                self.reload_albums(ui);
                if self.organizing.with_photos {
                    self.add_to_album(ui, &id);
                } else {
                    ui.set_browser_status(
                        format!("Made the {} {}.", album_word(media), name.trim()).into(),
                    );
                }
            }
            (2, Some(id)) => store.describe(&id, &name, &categories)?,
            (3, _) => {
                store.create_collection_on(&name, self.organizing.media)?;
            }
            (4, Some(id)) => store.rename_collection(&id, &name)?,
            _ => return Err(albums::Error::Gone),
        }
        self.reload_albums(ui);
        Ok(())
    }

    /// Opens the plan dialog for a plan that waits for its confirmation.
    pub(super) fn ask_plan(
        &mut self,
        ui: &Main,
        plan: Plan,
        title: &str,
        text: &str,
        lines: Vec<String>,
        confirm: &str,
    ) {
        let global = ui.global::<Organizer>();
        global.set_plan_title(title.into());
        global.set_plan_text(text.into());
        global.set_plan_lines(super::super::names(lines.into_iter()));
        global.set_plan_confirm(confirm.into());
        self.organizing.plan = Some(plan);
        ui.invoke_show_plan();
    }

    /// Asks before an album's or a collection's list is deleted.
    fn ask_delete(&mut self, ui: &Main, plan: Plan) {
        let shelf = &self.organizing.shelf;
        let (title, text, confirm) = match &plan {
            Plan::DeleteAlbum(id) => (
                format!(
                    "Delete the {} {}?",
                    album_word(shelf.media_of(id)),
                    shelf.album(id).map(|a| a.name()).unwrap_or_default()
                ),
                "Only the list is deleted. Its files stay where they are, in their folders and \
                 in other lists."
                    .to_owned(),
                "Delete",
            ),
            Plan::DeleteCollection(id) => (
                format!(
                    "Delete the collection {}?",
                    shelf.collection(id).map(|c| c.name()).unwrap_or_default()
                ),
                match shelf.collection(id).map_or(0, |c| c.photos().len()) {
                    0 => "Its albums stay and stand alone; no photo changes.".to_owned(),
                    n => format!(
                        "Its albums stay and stand alone; its {} of its own leave the list, \
                         the files stay where they are.",
                        count(n, "photo", "photos")
                    ),
                },
                "Delete collection",
            ),
            Plan::Move(..) | Plan::MergeAlbum(..) | Plan::MergeCollection(..) => return,
        };
        self.ask_plan(ui, plan, &title, &text, Vec::new(), confirm);
    }

    /// Asks before an album or a collection is merged into another.
    fn ask_merge(&mut self, ui: &Main, plan: Plan) {
        let shelf = &self.organizing.shelf;
        let album = |id: &Id| {
            shelf
                .album(id)
                .map(|a| a.name().to_owned())
                .unwrap_or_default()
        };
        let collection = |id: &Id| {
            shelf
                .collection(id)
                .map(|c| c.name().to_owned())
                .unwrap_or_default()
        };
        let (title, text) = match &plan {
            Plan::MergeAlbum(from, into) => (
                format!(
                    "Merge the {} {} into {}?",
                    album_word(shelf.media_of(from)),
                    album(from),
                    album(into)
                ),
                format!(
                    "{} gets the files of {}, and the list {} is deleted. The files stay \
                     where they are.",
                    album(into),
                    album(from),
                    album(from)
                ),
            ),
            Plan::MergeCollection(from, into) => {
                let target = into.as_ref().map_or_else(
                    || "a new collection, Merged collection".to_owned(),
                    collection,
                );
                (
                    format!("Merge the collection {} into {target}?", collection(from)),
                    format!(
                        "Its albums and its photos go into {target}, and the collection {} is \
                         deleted. No file changes.",
                        collection(from)
                    ),
                )
            }
            _ => return,
        };
        self.ask_plan(ui, plan, &title, &text, Vec::new(), "Merge");
    }

    /// Merges a collection into another, or into a new one on its shelf.
    fn merge_collection(&self, from: &Id, into: Option<Id>) -> Result<Id, albums::Error> {
        let shelf = &self.organizing.shelf;
        let source = shelf.collection(from).ok_or(albums::Error::Gone)?;
        let albums: Vec<(Id, albums::Media)> = shelf
            .albums_of(source)
            .iter()
            .map(|a| (a.id().clone(), shelf.media_of(a.id())))
            .collect();
        let (photos, media) = (source.photos().to_vec(), source.media());
        let store = self.organizing.store()?;
        let into = match into {
            Some(id) => id,
            None => store.create_collection_on("Merged collection", media)?,
        };
        for (album, media) in &albums {
            if *media != albums::Media::Photos {
                store.set_media(album, *media)?;
            }
            store.place(album, Some(&into))?;
        }
        if !photos.is_empty() {
            store.add_to_collection(&into, &photos)?;
        }
        store.delete_collection(from)?;
        Ok(into)
    }

    /// Carries out the confirmed plan.
    fn confirm_plan(&mut self, ui: &Main) {
        let mut merged = None;
        let result = match self.organizing.plan.take() {
            Some(Plan::Move(plan, base)) => return self.start_move(ui, plan, base),
            Some(Plan::DeleteAlbum(id)) => {
                self.organizing.store().and_then(|s| s.delete_album(&id))
            }
            Some(Plan::DeleteCollection(id)) => self
                .organizing
                .store()
                .and_then(|s| s.delete_collection(&id)),
            Some(Plan::MergeAlbum(from, into)) => {
                let result = self.organizing.store().and_then(|s| {
                    let album = s.album(&from)?;
                    s.add(&into, album.photos())?;
                    s.delete_album(&from)
                });
                merged = Some(Opening::Album(into));
                result
            }
            Some(Plan::MergeCollection(from, into)) => match self.merge_collection(&from, into) {
                Ok(into) => {
                    if self.organizing.collection.as_ref() == Some(&from) {
                        self.organizing.collection = Some(into);
                    }
                    Ok(())
                }
                Err(error) => Err(error),
            },
            None => return,
        };
        self.reload_albums(ui);
        // An album shown that is gone shows the one it went into, or the albums.
        if let Some(Opening::Album(id)) = self.organizing.shown.clone()
            && self.organizing.shelf.album(&id).is_none()
        {
            match merged {
                Some(opening) => self.open(ui, opening, None),
                None => self.show_pane(ui, Pane::Albums),
            }
        }
        if self
            .organizing
            .collection
            .as_ref()
            .is_some_and(|c| self.organizing.shelf.collection(c).is_none())
        {
            self.organizing.collection = None;
            self.fill_albums(ui);
        }
        if let Err(error) = result {
            ui.set_browser_status(error.to_string().into());
        }
    }

    /// Puts the album whose menu is open into the collection the menu chose, or into none.
    fn place_album(&mut self, ui: &Main) {
        if let Some(album) = self.organizing.menu_album.clone() {
            let into = usize::try_from(ui.global::<Organizer>().get_choice_collection())
                .ok()
                .and_then(|i| self.organizing.places.get(i).cloned());
            // The album keeps its shelf, in a collection of it or in none.
            let media = self.organizing.shelf.media_of(&album);
            if let Err(error) = self.organizing.store().and_then(|s| {
                if media != albums::Media::Photos {
                    s.set_media(&album, media)?;
                }
                s.place(&album, into.as_ref())
            }) {
                ui.set_browser_status(error.to_string().into());
            }
            self.reload_albums(ui);
        }
    }

    /// Carries out an organizing command of the menus.
    fn act(&mut self, ui: &Main, command: Command) {
        match command {
            Command::BrowsePhotos => self.show_pane(ui, Pane::Photos),
            Command::BrowseAlbums => self.show_pane(ui, Pane::Albums),
            Command::BrowseCollections => self.show_pane(ui, Pane::Collections),
            Command::BrowseTags => self.show_pane(ui, Pane::Tags),
            Command::BrowseDates => self.show_pane(ui, Pane::Dates),
            Command::BrowsePeople => self.show_pane(ui, Pane::People),
            Command::BrowseMap => self.show_pane(ui, Pane::Map),
            Command::BrowseMusic => self.show_pane(ui, Pane::Music),
            Command::BrowseBooks => self.show_pane(ui, Pane::Books),
            Command::ToggleStar => self.toggle_star(ui),
            Command::AddToAlbum => {
                if let Some(album) = self.chosen_album(ui) {
                    self.add_to_album(ui, &album);
                }
            }
            Command::NewAlbum => {
                // From the photo list a new album takes the chosen photos; from the Albums list it
                // goes into the collection the list shows.
                let pane = ui.global::<Organizer>().get_browse();
                let photos = pane == Pane::Photos as i32;
                self.organizing.into = if photos {
                    self.chosen_collection(ui)
                } else if pane == Pane::Albums as i32 {
                    self.organizing.collection.clone()
                } else {
                    None
                };
                self.organizing.with_photos = photos && !self.targets().is_empty();
                let category = self.organizing.into == Some(Id::favorites());
                self.ask_names(ui, if category { 5 } else { 1 }, None);
            }
            Command::AlbumProperties => {
                let album = self.organizing.menu_album.clone();
                self.ask_names(ui, 2, album);
            }
            Command::OpenAlbum => {
                if let Some(album) = self.organizing.menu_album.clone() {
                    self.open(ui, Opening::Album(album), None);
                }
            }
            Command::PlaceAlbum => self.place_album(ui),
            Command::MergeAlbum => {
                let into = usize::try_from(ui.global::<Organizer>().get_choice_collection())
                    .ok()
                    .and_then(|i| self.organizing.partners.get(i).cloned());
                if let (Some(from), Some(into)) = (self.organizing.menu_album.clone(), into) {
                    self.ask_merge(ui, Plan::MergeAlbum(from, into));
                }
            }
            Command::MergeCollection => {
                let into = usize::try_from(ui.global::<Organizer>().get_choice_collection())
                    .ok()
                    .and_then(|i| self.organizing.joins.get(i).cloned());
                if let Some(from) = self.organizing.menu_collection.clone() {
                    self.ask_merge(ui, Plan::MergeCollection(from, into));
                }
            }
            Command::DeleteAlbum => {
                if let Some(album) = self.organizing.menu_album.clone() {
                    self.ask_delete(ui, Plan::DeleteAlbum(album));
                }
            }
            Command::NewCollection => self.ask_names(ui, 3, None),
            #[cfg(feature = "medical")]
            Command::AlbumsByPatient => self.albums_by_patient(ui),
            Command::RenameCollection => {
                let collection = self.organizing.menu_collection.clone();
                self.ask_names(ui, 4, collection);
            }
            Command::DeleteCollection => {
                if let Some(collection) = self.organizing.menu_collection.clone() {
                    self.ask_delete(ui, Plan::DeleteCollection(collection));
                }
            }
            Command::RemoveFromAlbum => self.remove_from_album(ui),
            Command::MoveFiles => self.choose_move_folder(ui),
            Command::ArrangeCollections => self.choose_arrange_folder(ui),
            Command::FindMissing => self.choose_search_folder(ui),
            _ => {}
        }
    }

    /// Opens the row of a Browse list that a click chose.
    fn open_row(&mut self, ui: &Main, list: List, row: i32) {
        let Ok(row) = usize::try_from(row) else {
            return;
        };
        let o = &self.organizing;
        let opening = match list {
            List::Albums => o.album_rows.get(row).cloned(),
            List::Collections => o.collection_rows.get(row).cloned().map(Opening::Collection),
            List::Shelf => o.shelf_rows.get(row).cloned(),
        };
        if let Some(opening) = opening {
            self.open(ui, opening, None);
        }
    }

    /// Narrows the photo list to the tag or date of a Browse row.
    fn narrow_to(&mut self, ui: &Main, narrow: Option<Narrow>) {
        if narrow.is_some() {
            self.narrow = narrow;
            ui.global::<Organizer>().set_browse(Pane::Photos as i32);
            self.refresh(ui);
        }
    }
}

/// The lists whose rows open something.
#[derive(Clone, Copy)]
enum List {
    Albums,
    Collections,
    Shelf,
}

pub(super) fn wire(ui: &Main, state: &Rc<RefCell<Library>>) {
    let global = ui.global::<Organizer>();
    let on = |run: fn(&mut Library, &Main, i32)| {
        let (weak, library) = (ui.as_weak(), state.clone());
        move |row: i32| {
            if let Some(ui) = weak.upgrade() {
                run(&mut library.borrow_mut(), &ui, row);
            }
        }
    };
    global.on_open_album(on(|s, ui, row| s.open_row(ui, List::Albums, row)));
    global.on_open_collection(on(|s, ui, row| s.open_row(ui, List::Collections, row)));
    global.on_open_shelf(on(|s, ui, row| s.open_row(ui, List::Shelf, row)));
    global.on_drag_started(on(|s, _, photo| s.drag_started(photo)));
    {
        let (weak, library) = (ui.as_weak(), state.clone());
        global.on_drop_on_shelf(move |row| {
            if let Some(ui) = weak.upgrade() {
                library.borrow_mut().drop_on_shelf(&ui, row);
            }
        });
    }
    global.on_open_media(on(|s, ui, row| s.open_media(ui, row)));
    global.on_open_tag(on(|s, ui, row| {
        let tag = usize::try_from(row)
            .ok()
            .and_then(|r| s.organizing.tag_keys.get(r).cloned());
        s.narrow_to(ui, tag.map(Narrow::Tag));
    }));
    global.on_open_date(on(|s, ui, row| {
        let key = usize::try_from(row)
            .ok()
            .and_then(|r| s.organizing.date_keys.get(r).cloned());
        s.narrow_to(ui, key.map(Narrow::Date));
    }));
    global.on_toggle_date(on(|s, ui, row| {
        if let Some(key) = usize::try_from(row)
            .ok()
            .and_then(|r| s.organizing.date_keys.get(r).cloned())
            && !s.organizing.open_dates.remove(&key)
        {
            s.organizing.open_dates.insert(key);
        }
        s.fill_counts(ui);
    }));
    let (weak, library) = (ui.as_weak(), state.clone());
    global.on_act(move |command| {
        if let Some(ui) = weak.upgrade() {
            library.borrow_mut().act(&ui, command);
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    global.on_sort_albums(move || {
        if let Some(ui) = weak.upgrade() {
            library.borrow_mut().fill_albums(&ui);
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    global.on_album_menu(move |list, row| {
        let mut s = library.borrow_mut();
        let o = &mut s.organizing;
        let rows = if list == 1 {
            &o.album_rows
        } else {
            &o.shelf_rows
        };
        o.menu_album = match usize::try_from(row).ok().and_then(|r| rows.get(r)) {
            Some(Opening::Album(id)) => Some(id.clone()),
            _ => None,
        };
        if let Some(ui) = weak.upgrade() {
            album_menu_rows(o, &ui);
        }
        o.menu_album.is_some()
    });
    let library = state.clone();
    global.on_library_list(move |collections| {
        let mut s = library.borrow_mut();
        let listed = library_list(&s.organizing, collections);
        let names = listed.iter().map(|(_, name)| name.clone());
        let names = super::super::names(names.collect::<Vec<_>>().into_iter());
        s.organizing.library = listed.into_iter().map(|(id, _)| id).collect();
        names
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    global.on_library_choose(move |collection, row| {
        let Some(ui) = weak.upgrade() else {
            return false;
        };
        let mut s = library.borrow_mut();
        let o = &mut s.organizing;
        let chosen = usize::try_from(row)
            .ok()
            .and_then(|row| o.library.get(row).cloned());
        if collection {
            o.menu_collection = chosen.filter(|id| o.shelf.collection(id).is_some());
            collection_menu_rows(o, &ui);
            o.menu_collection.is_some()
        } else {
            o.menu_album = chosen.filter(|id| o.shelf.album(id).is_some());
            album_menu_rows(o, &ui);
            o.menu_album.is_some()
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    global.on_shown_album_menu(move || {
        let mut s = library.borrow_mut();
        let o = &mut s.organizing;
        o.menu_album = match &o.shown {
            Some(Opening::Album(id)) => Some(id.clone()),
            _ => None,
        };
        if let Some(ui) = weak.upgrade() {
            album_menu_rows(o, &ui);
        }
        o.menu_album.is_some()
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    global.on_collection_menu(move |row| {
        let mut s = library.borrow_mut();
        let o = &mut s.organizing;
        o.menu_collection = usize::try_from(row)
            .ok()
            .and_then(|r| o.collection_rows.get(r))
            .filter(|id| **id != Id::favorites())
            .cloned();
        if let Some(ui) = weak.upgrade() {
            collection_menu_rows(o, &ui);
        }
        o.menu_collection.is_some()
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    global.on_shown_collection_menu(move || {
        let mut s = library.borrow_mut();
        let o = &mut s.organizing;
        o.menu_collection = o.collection.clone().filter(|id| *id != Id::favorites());
        if let Some(ui) = weak.upgrade() {
            collection_menu_rows(o, &ui);
        }
        o.menu_collection.is_some()
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    global.on_save_names(move || {
        let Some(ui) = weak.upgrade() else {
            return SharedString::default();
        };
        match library.borrow_mut().save_names(&ui) {
            Ok(()) => SharedString::default(),
            Err(error) => error.to_string().into(),
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    global.on_confirm_plan(move || {
        if let Some(ui) = weak.upgrade() {
            library.borrow_mut().confirm_plan(&ui);
        }
    });
}

/// Whether lists of a shelf hold files of their own beside albums: those of photos and videos,
/// which the photo list shows.
fn holds_files(media: albums::Media) -> bool {
    matches!(media, albums::Media::Photos | albums::Media::Video)
}

/// What an album of a shelf is called.
fn album_word(media: albums::Media) -> &'static str {
    match media {
        albums::Media::Music => "playlist",
        _ => "album",
    }
}

/// The albums of the shelf shown, or its collections, with the names the Library menu lists them
/// by: an album with the collection it is in. Favorites itself is no collection to change.
fn library_list(o: &Organizing, collections: bool) -> Vec<(Id, String)> {
    let on_shelf = o.shelf.collections_on(o.media);
    if collections {
        return on_shelf
            .iter()
            .filter(|c| *c.id() != Id::favorites())
            .map(|c| (c.id().clone(), c.name().to_owned()))
            .collect();
    }
    let held = on_shelf.iter().flat_map(|c| {
        o.shelf
            .albums_of(c)
            .into_iter()
            .map(|a| (a.id().clone(), format!("{} — {}", a.name(), c.name())))
    });
    let alone = o
        .shelf
        .standalone_on(o.media)
        .into_iter()
        .map(|a| (a.id().clone(), a.name().to_owned()));
    held.chain(alone).collect()
}

/// The rows the menu of `o.menu_album` fills in: the collections of the album's own shelf for
/// its Collection menu, and the other albums of that shelf for Merge into.
fn album_menu_rows(o: &mut Organizing, ui: &Main) {
    let Some(album) = o.menu_album.clone() else {
        return;
    };
    let media = o.shelf.media_of(&album);
    let on_shelf = o.shelf.collections_on(media);
    o.places = on_shelf.iter().map(|c| c.id().clone()).collect();
    let names: Vec<String> = on_shelf.iter().map(|c| c.name().to_owned()).collect();
    let partners: Vec<(Id, String)> = o
        .shelf
        .albums()
        .iter()
        .filter(|a| *a.id() != album && o.shelf.media_of(a.id()) == media)
        .map(|a| (a.id().clone(), a.name().to_owned()))
        .collect();
    let global = ui.global::<Organizer>();
    global.set_places(super::super::names(names.into_iter()));
    global.set_partners(super::super::names(partners.iter().map(|(_, n)| n.clone())));
    o.partners = partners.into_iter().map(|(id, _)| id).collect();
}

/// The other collections of the shelf of `o.menu_collection`, for its Merge into menu.
fn collection_menu_rows(o: &mut Organizing, ui: &Main) {
    let Some(collection) = o.menu_collection.clone() else {
        return;
    };
    let media = o
        .shelf
        .collection(&collection)
        .map_or(albums::Media::Photos, |c| c.media());
    let joins: Vec<(Id, String)> = o
        .shelf
        .collections_on(media)
        .iter()
        .filter(|c| *c.id() != collection && *c.id() != Id::favorites())
        .map(|c| (c.id().clone(), c.name().to_owned()))
        .collect();
    ui.global::<Organizer>()
        .set_joins(super::super::names(joins.iter().map(|(_, n)| n.clone())));
    o.joins = joins.into_iter().map(|(id, _)| id).collect();
}
