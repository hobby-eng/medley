//! View → Split view: a second gallery beside or below the main one, with a folder, an order and
//! a selection of its own. It lists one folder, without its subfolders, makes the thumbnails of
//! the tiles near the view on thumbnail threads of its own, which StegoCode holds like the main
//! ones, and keeps only those. It lists the folder again whenever the folder changes on the disk.
//! Photos copy and move between the two sides; a copy never replaces a file, and a move shows
//! its plan first, as Move files does.
use super::{
    Library, Main, Request, SideTile, Split,
    io::{
        Event,
        thumbnails::{Job, Thumbnails},
    },
    organize::count,
    turning,
};
use crate::files::{self, thumbnails::Size};
use slint::{ComponentHandle, Image, Model, ModelRc, VecModel};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    ops::Range,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    time::{Duration, Instant, SystemTime},
};

/// Tiles above and below the shown ones whose thumbnails are made and kept, so a short scroll
/// finds them ready.
const MARGIN: usize = 24;
/// How often the second gallery looks whether its folder changed on the disk.
const LOOK_EVERY: Duration = Duration::from_secs(1);

/// A photo of the second gallery's folder.
#[derive(Clone, Debug)]
struct Photo {
    path: PathBuf,
    modified: Option<SystemTime>,
    size: u64,
    marked: bool,
    /// How far a video's thumbnail on its tile is turned, in quarters clockwise; `None` for one
    /// that stays upright.
    turn: Option<u8>,
}

/// What the side's own threads report.
enum News {
    /// The chosen folder, or `None` when the chooser was closed.
    Chosen(Option<PathBuf>),
    /// The photos of listing `g`, or why the folder could not be read.
    Listed(u64, PathBuf, Result<Vec<Photo>, String>),
    /// A copy ended: what to say, the copies made, and whether they went to the main side.
    Copied(String, Vec<PathBuf>, bool),
}

/// The second gallery.
pub(super) struct Side {
    folder: Option<PathBuf>,
    photos: Vec<Photo>,
    /// Each photo's place in `photos`.
    places: HashMap<PathBuf, usize>,
    current: Option<usize>,
    /// The photo a Shift+click marks the run from.
    anchor: Option<usize>,
    tiles: Rc<VecModel<SideTile>>,
    /// The tiles that show.
    shown: Range<usize>,
    /// The photos whose tiles hold a thumbnail, and those whose thumbnail could not be made.
    holding: HashSet<usize>,
    unreadable: HashSet<PathBuf>,
    /// Started when the split first opens.
    thumbnails: Option<Thumbnails>,
    thumbnail_events: Option<mpsc::Receiver<Event>>,
    taken: u64,
    listing: Arc<AtomicU64>,
    /// The folder's change time when its listing started, whether that listing is still under
    /// way, and when the folder was last looked at.
    listed: Option<SystemTime>,
    listing_now: bool,
    looked: Instant,
    /// The real paths of this side's folder and of the main side's last folder, so that one
    /// folder reached by two spellings counts as one.
    real: Option<PathBuf>,
    main_real: RefCell<Option<(PathBuf, PathBuf)>>,
    news: mpsc::Sender<News>,
    heard: mpsc::Receiver<News>,
    paused: bool,
}

impl Side {
    pub(super) fn new() -> Self {
        let (news, heard) = mpsc::channel();
        Self {
            folder: None,
            photos: Vec::new(),
            places: HashMap::new(),
            current: None,
            anchor: None,
            tiles: Rc::new(VecModel::default()),
            shown: 0..0,
            holding: HashSet::new(),
            unreadable: HashSet::new(),
            thumbnails: None,
            thumbnail_events: None,
            taken: 0,
            listing: Arc::new(AtomicU64::new(0)),
            listed: None,
            listing_now: false,
            looked: Instant::now(),
            real: None,
            main_real: RefCell::new(None),
            news,
            heard,
            paused: true,
        }
    }

    /// The marked photos.
    fn marked(&self) -> Vec<PathBuf> {
        self.photos
            .iter()
            .filter(|photo| photo.marked)
            .map(|photo| photo.path.clone())
            .collect()
    }

    /// Starts the side's thumbnail threads, once.
    fn start_thumbnails(&mut self) -> Result<(), String> {
        if self.thumbnails.is_none() {
            let (events, incoming) = mpsc::channel();
            let thumbnails = Thumbnails::start(&events, self.listing.clone())
                .map_err(|e| format!("The second gallery could not start: {e}"))?;
            self.thumbnails = Some(thumbnails);
            self.thumbnail_events = Some(incoming);
        }
        Ok(())
    }

    /// Lists the folder again on a thread of its own.
    fn list(&mut self) {
        let Some(folder) = self.folder.clone() else {
            return;
        };
        let g = self.listing.fetch_add(1, Ordering::Relaxed) + 1;
        let news = self.news.clone();
        self.looked = Instant::now();
        // A change made while the folder is read shows at the next look.
        self.listed = changed(&folder);
        self.listing_now = true;
        self.real = Some(real(&folder));
        let spawned = std::thread::Builder::new()
            .name("viewer-side-list".into())
            .spawn(move || {
                let listed = read_folder(&folder);
                let _ = news.send(News::Listed(g, folder, listed));
            });
        if let Err(error) = spawned {
            let _ = self.news.send(News::Listed(
                g,
                self.folder.clone().unwrap_or_default(),
                Err(error.to_string()),
            ));
        }
    }

    /// Whether the folder changed on the disk since its listing started; asked once a second,
    /// and never while a listing is under way.
    fn changed_on_disk(&mut self) -> bool {
        if self.listing_now || self.looked.elapsed() < LOOK_EVERY {
            return false;
        }
        self.looked = Instant::now();
        self.folder.as_deref().and_then(changed) != self.listed
    }

    /// Puts the photos in the order the side shows.
    fn order(&mut self, by: i32, descending: bool) {
        let current = self.current.map(|i| self.photos[i].path.clone());
        let anchor = self.anchor.map(|i| self.photos[i].path.clone());
        self.photos.sort_by(|a, b| {
            let name = || {
                files::label(&a.path)
                    .to_lowercase()
                    .cmp(&files::label(&b.path).to_lowercase())
            };
            let order = match by {
                1 => a.modified.cmp(&b.modified).then_with(name),
                2 => a.size.cmp(&b.size).then_with(name),
                _ => name(),
            };
            if descending { order.reverse() } else { order }
        });
        self.places = self
            .photos
            .iter()
            .enumerate()
            .map(|(i, photo)| (photo.path.clone(), i))
            .collect();
        self.current = current.and_then(|path| self.places.get(&path).copied());
        self.anchor = anchor.and_then(|path| self.places.get(&path).copied());
    }

    /// The thumbnails the tiles hold, by photo, its change time and its size, taken before the
    /// photos change so that `fill` gives them back to the same files.
    fn take_thumbs(&mut self) -> HashMap<Key, (Image, Option<u8>)> {
        let mut thumbs = HashMap::new();
        for photo in std::mem::take(&mut self.holding) {
            if let (Some(entry), Some(tile)) = (self.photos.get(photo), self.tiles.row_data(photo))
            {
                thumbs.insert(key(entry), (tile.thumb, entry.turn));
            }
        }
        thumbs
    }

    /// Forgets the folder's photos, as another folder opens.
    fn forget(&mut self) {
        self.photos.clear();
        self.places.clear();
        self.current = None;
        self.anchor = None;
        self.holding.clear();
        self.unreadable.clear();
        self.tiles.set_vec(Vec::new());
    }

    /// Rebuilds the tiles from the photos, with the thumbnails `thumbs` kept for them.
    fn fill(&mut self, mut thumbs: HashMap<Key, (Image, Option<u8>)>) {
        let tiles: Vec<SideTile> = self
            .photos
            .iter_mut()
            .enumerate()
            .map(|(i, photo)| {
                let name = files::label(&photo.path);
                let held = thumbs.remove(&key(photo));
                if held.is_some() {
                    self.holding.insert(i);
                }
                let (thumb, turn) = held.unwrap_or_default();
                photo.turn = turn;
                SideTile {
                    thumb,
                    name: name.into(),
                    detail: files::size_text(photo.size).into(),
                    marked: photo.marked,
                }
            })
            .collect();
        self.tiles.set_vec(tiles);
        self.want();
    }

    /// The tiles whose thumbnails are wanted: none while nothing shows.
    fn kept(&self) -> Range<usize> {
        if self.shown.is_empty() || self.paused {
            return 0..0;
        }
        let start = self
            .shown
            .start
            .saturating_sub(MARGIN)
            .min(self.photos.len());
        let end = (self.shown.end + MARGIN).min(self.photos.len());
        start..end.max(start)
    }

    /// Asks for the thumbnails of the tiles near the view and lets the others go.
    fn want(&mut self) {
        let kept = self.kept();
        for photo in self.holding.clone() {
            if !kept.contains(&photo) {
                self.holding.remove(&photo);
                if let Some(mut tile) = self.tiles.row_data(photo) {
                    tile.thumb = Image::default();
                    self.tiles.set_row_data(photo, tile);
                }
            }
        }
        let Some(thumbnails) = &self.thumbnails else {
            return;
        };
        let shown = self.shown.start.min(kept.end)..self.shown.end.min(kept.end);
        let jobs = shown
            .clone()
            .chain(kept.clone().filter(|i| !shown.contains(i)))
            .filter(|i| !self.holding.contains(i))
            .map(|i| &self.photos[i].path)
            .filter(|path| !self.unreadable.contains(*path))
            .map(|path| Job {
                path: path.clone(),
                size: Size::Large,
            })
            .collect();
        thumbnails.want(jobs, self.taken);
    }

    /// Takes the thumbnails made since the last tick.
    fn take_thumbnails(&mut self) {
        let events: Vec<Event> = self
            .thumbnail_events
            .as_ref()
            .map(|incoming| incoming.try_iter().take(64).collect())
            .unwrap_or_default();
        let kept = self.kept();
        for event in events {
            match event {
                Event::Thumbnail(thumb) => {
                    self.taken = self.taken.max(thumb.number);
                    if let Some(&photo) = self.places.get(&thumb.path)
                        && kept.contains(&photo)
                        && let Some(mut tile) = self.tiles.row_data(photo)
                    {
                        let turn = (!thumb.upright
                            && files::kind_of(&thumb.path) == Some(files::FileKind::Video))
                        .then(|| crate::turns::of(&thumb.path));
                        self.photos[photo].turn = turn;
                        tile.thumb =
                            Image::from_rgba8(turning::turned(thumb.pixels, turn.unwrap_or(0)));
                        self.tiles.set_row_data(photo, tile);
                        self.holding.insert(photo);
                    }
                }
                Event::Unreadable(number, path, _) => {
                    self.taken = self.taken.max(number);
                    self.unreadable.insert(path);
                }
                _ => {}
            }
        }
    }

    pub(super) fn lists(&self, path: &Path) -> bool {
        self.places.contains_key(path)
    }

    /// Turns the thumbnails on the tiles as their videos show now, some `turned` and some
    /// `saved` since. Where one was saved, a tile that changed may show another name of its file,
    /// which says the turn itself now: its picture is made again.
    pub(super) fn follow_turns(&mut self, turned: bool, saved: bool) {
        for photo in self.holding.clone() {
            let Some(entry) = self.photos.get_mut(photo) else {
                continue;
            };
            let Some(before) = entry.turn.filter(|turn| turned || *turn != 0) else {
                continue;
            };
            let now = crate::turns::of(&entry.path);
            if now != before && saved {
                entry.turn = Some(now);
                self.holding.remove(&photo);
            } else if now != before
                && let Some(mut tile) = self.tiles.row_data(photo)
            {
                entry.turn = Some(now);
                tile.thumb = turning::turned_image(&tile.thumb, (now + 4 - before) % 4);
                self.tiles.set_row_data(photo, tile);
            }
        }
        if saved {
            self.want();
        }
    }

    /// The file of the video at `path` says its turn itself now, all but `left`: its tile shows
    /// it already, until a picture made from the file as it is comes.
    pub(super) fn turn_saved(&mut self, path: &Path, left: u8) {
        if let Some(&photo) = self.places.get(path)
            && let Some(entry) = self.photos.get_mut(photo)
            && entry.turn.is_some()
        {
            entry.turn = Some(left);
            self.holding.remove(&photo);
            self.want();
        }
    }

    /// Marks or unmarks one tile.
    fn set_mark(&mut self, photo: usize, marked: bool) {
        if let Some(entry) = self.photos.get_mut(photo)
            && entry.marked != marked
        {
            entry.marked = marked;
            if let Some(mut tile) = self.tiles.row_data(photo) {
                tile.marked = marked;
                self.tiles.set_row_data(photo, tile);
            }
        }
    }

    /// Chooses one photo alone, as a plain click does.
    fn choose_one(&mut self, photo: usize) {
        for i in 0..self.photos.len() {
            self.set_mark(i, i == photo);
        }
        self.current = Some(photo);
        self.anchor = Some(photo);
    }
}

/// A photo as its thumbnail belongs to it: its path, change time and size.
type Key = (PathBuf, Option<SystemTime>, u64);

fn key(photo: &Photo) -> Key {
    (photo.path.clone(), photo.modified, photo.size)
}

/// When `folder` last changed.
fn changed(folder: &Path) -> Option<SystemTime> {
    std::fs::metadata(folder).ok()?.modified().ok()
}

/// The path with its links resolved, or as written when that fails.
fn real(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// The photos of `folder`, without its subfolders; links and hidden files are left out.
fn read_folder(folder: &Path) -> Result<Vec<Photo>, String> {
    let entries =
        std::fs::read_dir(folder).map_err(|e| format!("{}: {e}", files::label(folder)))?;
    let mut photos = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let hidden = entry.file_name().as_encoded_bytes().starts_with(b".");
        let Ok(meta) = entry.metadata() else { continue };
        if hidden || !meta.is_file() || !files::is_listed(&path) {
            continue;
        }
        photos.push(Photo {
            path,
            modified: meta.modified().ok(),
            size: meta.len(),
            marked: false,
            turn: None,
        });
    }
    Ok(photos)
}

/// Copies `photos` into `folder` on a thread of its own and reports what was made.
fn copy_on_thread(news: &mpsc::Sender<News>, photos: Vec<PathBuf>, folder: PathBuf, to_main: bool) {
    let sender = news.clone();
    let spawned = std::thread::Builder::new()
        .name("viewer-side-copy".into())
        .spawn(move || {
            let mut made = Vec::new();
            let mut said = None;
            for photo in &photos {
                match files::copies::copy_into(photo, &folder) {
                    Ok(copy) => made.push(copy),
                    Err(error) => {
                        said = Some(format!(
                            "Copied {} of {} photos; then {error}",
                            made.len(),
                            photos.len()
                        ));
                        break;
                    }
                }
            }
            let said = said.unwrap_or_else(|| {
                format!(
                    "Copied {} to {}.",
                    count(made.len(), "photo", "photos"),
                    files::label(&folder)
                )
            });
            let _ = sender.send(News::Copied(said, made, to_main));
        });
    if let Err(error) = spawned {
        let _ = news.send(News::Copied(error.to_string(), Vec::new(), to_main));
    }
}

impl Library {
    /// The folder the main side lists, which photos of the second gallery can go to.
    fn main_folder(&self) -> Option<PathBuf> {
        self.open_folder.clone()
    }

    /// Photos can go across: both sides show a folder, and not the same one.
    fn sides_differ(&self) -> bool {
        let (Some(side), Some(main)) = (&self.side.real, self.main_folder()) else {
            return false;
        };
        let mut cached = self.side.main_real.borrow_mut();
        let main_real = match cached.as_ref() {
            Some((path, real)) if *path == main => real.clone(),
            _ => {
                let found = real(&main);
                *cached = Some((main, found.clone()));
                found
            }
        };
        *side != main_real
    }

    /// Shows the side's state in the window.
    fn show_side(&self, ui: &Main) {
        let split = ui.global::<Split>();
        let side = &self.side;
        let (name, place) = match &side.folder {
            Some(folder) => (files::label(folder), folder.to_string_lossy().into_owned()),
            None => (String::new(), String::new()),
        };
        split.set_name(name.into());
        split.set_place(place.into());
        split.set_current(
            side.current
                .and_then(|i| i32::try_from(i).ok())
                .unwrap_or(-1),
        );
        let marked = side.photos.iter().filter(|p| p.marked).count();
        split.set_marked(i32::try_from(marked).unwrap_or(i32::MAX));
        split.set_can_give(self.main_folder().is_some() && self.sides_differ());
        split.set_can_take(self.sides_differ());
    }

    /// View → Split view ▸ Side by side (1) or Top and bottom (2); the ticked one closes the
    /// split.
    pub(super) fn split(&mut self, ui: &Main, mode: i32) {
        let split = ui.global::<Split>();
        if split.get_mode() == mode {
            self.close_split(ui);
            return;
        }
        if let Err(error) = self.side.start_thumbnails() {
            ui.set_browser_status(error.into());
            return;
        }
        let opening = split.get_mode() == 0;
        split.set_mode(mode);
        if opening {
            // The second side starts in the folder the main side shows; one chosen before is
            // listed again, as it may have changed meanwhile.
            if self.side.folder.is_none() {
                self.side.folder = self.main_folder();
            }
            self.side.list();
            ui.set_browser_status(
                "The second gallery has a folder, an order and a selection of its own.".into(),
            );
        }
        self.show_side(ui);
    }

    fn close_split(&mut self, ui: &Main) {
        ui.global::<Split>().set_mode(0);
        self.side.shown = 0..0;
        self.side.want();
        self.side.paused = true;
        if let Some(thumbnails) = &self.side.thumbnails {
            thumbnails.pause(true);
        }
        ui.set_browser_status("One gallery.".into());
    }

    /// Takes what the side's threads report and keeps the window in step; called on the
    /// window's timer.
    pub(super) fn side_tick(&mut self, ui: &Main) {
        // A copy or listing that ends while the split is closed still reports.
        let news: Vec<News> = self.side.heard.try_iter().collect();
        for news in news {
            self.side_news(ui, news);
        }
        self.side.take_thumbnails();
        let split = ui.global::<Split>();
        if split.get_mode() == 0 {
            return;
        }
        // The second gallery hides in the slideshow, full screen and the other workspaces, as
        // the panels do.
        let showing = ui.window().is_visible()
            && ui.get_workspace() == 0
            && !ui.get_slideshow()
            && !ui.get_full_photo();
        if showing == self.side.paused {
            self.side.paused = !showing;
            // Hidden, nothing is kept: `want` lets the thumbnails go before the threads pause.
            if !showing {
                self.side.want();
            }
            if let Some(thumbnails) = &self.side.thumbnails {
                thumbnails.pause(!showing);
            }
            if showing {
                self.side.want();
            }
        }
        if showing && self.side.changed_on_disk() {
            self.side.list();
        }
        // The main side may have opened another folder or an album meanwhile.
        let give = self.main_folder().is_some() && self.sides_differ();
        if split.get_can_give() != give || split.get_can_take() != self.sides_differ() {
            self.show_side(ui);
        }
    }

    fn side_news(&mut self, ui: &Main, news: News) {
        let split = ui.global::<Split>();
        match news {
            News::Chosen(Some(folder)) => {
                self.side.folder = Some(folder);
                self.side.forget();
                self.side.list();
                split.set_listing(split.get_listing() + 1);
                self.show_side(ui);
            }
            News::Chosen(None) => {}
            News::Listed(g, folder, listed)
                if g == self.side.listing.load(Ordering::Relaxed)
                    && self.side.folder.as_ref() == Some(&folder) =>
            {
                let current = self.side.current.map(|i| self.side.photos[i].path.clone());
                let anchor = self.side.anchor.map(|i| self.side.photos[i].path.clone());
                let marked: HashSet<PathBuf> = self.side.marked().into_iter().collect();
                let thumbs = self.side.take_thumbs();
                self.side.listing_now = false;
                match listed {
                    Ok(mut photos) => {
                        for photo in &mut photos {
                            photo.marked = marked.contains(&photo.path);
                        }
                        self.side.photos = photos;
                        split.set_note("".into());
                    }
                    Err(error) => {
                        self.side.photos.clear();
                        split.set_note(error.into());
                    }
                }
                self.side.unreadable.clear();
                // `order` finds the current photo and the anchor again by path.
                self.side.current = None;
                self.side.anchor = None;
                self.side.order(split.get_sort(), split.get_descending());
                self.side.current = current.and_then(|p| self.side.places.get(&p).copied());
                self.side.anchor = anchor.and_then(|p| self.side.places.get(&p).copied());
                self.side.fill(thumbs);
                self.show_side(ui);
            }
            News::Listed(..) => {}
            News::Copied(said, made, to_main) => {
                ui.set_browser_status(said.as_str().into());
                if to_main {
                    self.add_to_main(ui, made);
                } else {
                    self.side.list();
                }
            }
        }
    }

    /// Lists photos that came into the main side's folder, without listing it again, so the
    /// status line and the scroll position stay.
    fn add_to_main(&mut self, ui: &Main, arrived: Vec<PathBuf>) {
        let Some(folder) = self.main_folder() else {
            return;
        };
        let arrived: Vec<PathBuf> = arrived
            .into_iter()
            .filter(|path| path.parent() == Some(folder.as_path()))
            .collect();
        if !arrived.is_empty() {
            self.send(ui, Request::Files(self.scan_id(), arrived));
        }
    }

    /// After a move: the photos that came into the main side's folder are listed, and the second
    /// gallery lists its folder again when the move touched it.
    pub(super) fn after_move(&mut self, ui: &Main, done: &[(PathBuf, PathBuf)]) {
        self.add_to_main(ui, done.iter().map(|(_, to)| to.clone()).collect());
        if let Some(folder) = self.side.folder.clone() {
            let touched = done.iter().any(|(from, to)| {
                from.parent() == Some(folder.as_path()) || to.parent() == Some(folder.as_path())
            });
            if touched {
                self.side.list();
            }
        }
    }

    /// Copy to other side and Move to other side for the main side's photos.
    pub(super) fn across_from_main(&mut self, ui: &Main, moving: bool) {
        let photos = self.targets();
        let Some(folder) = self.side.folder.clone().filter(|_| self.sides_differ()) else {
            ui.set_browser_status(
                "Choose another folder for the second gallery first: both sides show this one."
                    .into(),
            );
            return;
        };
        if photos.is_empty() {
            return;
        }
        if moving {
            let plan = files::moves::plan(&photos, &folder);
            self.plan_move(ui, &folder, plan);
        } else {
            ui.set_browser_status("Copying the photos…".into());
            copy_on_thread(&self.side.news, photos, folder, false);
        }
    }

    /// The second gallery's Copy and Move across to the main side.
    fn across_from_side(&mut self, ui: &Main, moving: bool) {
        let photos = self.side.marked();
        let Some(folder) = self.main_folder().filter(|_| self.sides_differ()) else {
            ui.set_browser_status(
                "The main side shows no other folder to put the photos in.".into(),
            );
            return;
        };
        if photos.is_empty() {
            return;
        }
        if moving {
            let plan = files::moves::plan(&photos, &folder);
            self.plan_move(ui, &folder, plan);
        } else {
            ui.set_browser_status("Copying the photos…".into());
            copy_on_thread(&self.side.news, photos, folder, true);
        }
    }

    fn side_click(&mut self, ui: &Main, index: i32, ctrl: bool, shift: bool) {
        let Some(photo) = usize::try_from(index)
            .ok()
            .filter(|i| *i < self.side.photos.len())
        else {
            return;
        };
        if shift {
            let from = self.side.anchor.unwrap_or(photo);
            let run = from.min(photo)..=from.max(photo);
            for i in 0..self.side.photos.len() {
                if run.contains(&i) {
                    self.side.set_mark(i, true);
                } else if !ctrl {
                    self.side.set_mark(i, false);
                }
            }
            self.side.current = Some(photo);
        } else if ctrl {
            let marked = !self.side.photos[photo].marked;
            self.side.set_mark(photo, marked);
            self.side.current = Some(photo);
            self.side.anchor = Some(photo);
        } else {
            self.side.choose_one(photo);
        }
        self.show_side(ui);
    }

    /// The arrow keys, Home and End: the photo `to`, kept inside the folder, alone.
    fn side_go(&mut self, ui: &Main, to: i32) {
        let last = self.side.photos.len().saturating_sub(1);
        if self.side.photos.is_empty() {
            return;
        }
        let photo = usize::try_from(to.max(0)).unwrap_or_default().min(last);
        self.side.choose_one(photo);
        self.show_side(ui);
        let split = ui.global::<Split>();
        split.set_keyed(split.get_keyed().wrapping_add(1));
    }

    fn side_mark_all(&mut self, ui: &Main, mark: bool) {
        for i in 0..self.side.photos.len() {
            self.side.set_mark(i, mark);
        }
        self.show_side(ui);
    }

    /// Swap: the main side opens the second side's folder and the second side the main one's.
    fn swap_sides(&mut self, ui: &Main) {
        if !self.sides_differ() {
            return;
        }
        let (Some(side), Some(main)) = (self.side.folder.clone(), self.main_folder()) else {
            return;
        };
        self.send(ui, Request::Folder(self.next_scan(), side));
        self.side.folder = Some(main);
        self.side.forget();
        self.side.list();
        let split = ui.global::<Split>();
        split.set_listing(split.get_listing() + 1);
        self.show_side(ui);
    }
}

/// Connects the second gallery's callbacks.
pub(super) fn wire(ui: &Main, state: &Rc<RefCell<Library>>) {
    let split = ui.global::<Split>();
    split.set_tiles(ModelRc::from(state.borrow().side.tiles.clone()));
    macro_rules! on {
        ($name:ident, |$library:ident, $ui:ident $(, $arg:ident)*| $body:expr) => {{
            let (weak, state) = (ui.as_weak(), state.clone());
            split.$name(move |$($arg),*| {
                if let Some($ui) = weak.upgrade() {
                    let $library = &mut *state.borrow_mut();
                    $body;
                }
            });
        }};
    }
    on!(on_choose_folder, |library, ui| {
        let news = library.side.news.clone();
        ui.set_browser_status("Choose the folder for the second gallery…".into());
        let spawned = std::thread::Builder::new()
            .name("viewer-side-choose".into())
            .spawn(move || {
                let chosen = files::choose(files::role::FOLDER, 0)
                    .ok()
                    .and_then(|chosen| chosen.into_iter().next())
                    .map(PathBuf::from)
                    .filter(|path| path.is_dir());
                let _ = news.send(News::Chosen(chosen));
            });
        if let Err(error) = spawned {
            ui.set_browser_status(error.to_string().into());
        }
    });
    on!(on_click, |library, ui, index, ctrl, shift| library
        .side_click(&ui, index, ctrl, shift));
    on!(on_go, |library, ui, to| library.side_go(&ui, to));
    // A photo opens in a window of its own once the library is free again; a book, a track
    // or a video opens in its own mode, as from the main list.
    let (weak, state_for_open) = (ui.as_weak(), state.clone());
    split.on_open(move |index| {
        let opened = {
            let library = state_for_open.borrow();
            usize::try_from(index)
                .ok()
                .and_then(|i| library.side.photos.get(i))
                .map(|photo| (library.opener.clone(), photo.path.clone()))
        };
        let Some((opener, path)) = opened else {
            return;
        };
        if files::kind_of(&path).is_some_and(|kind| kind != files::FileKind::Photo) {
            if let Some(ui) = weak.upgrade() {
                state_for_open.borrow_mut().open_file(&ui, path);
            }
        } else {
            opener(path);
        }
    });
    on!(on_shown, |library, ui, first, count| {
        let first = usize::try_from(first).unwrap_or_default();
        let count = usize::try_from(count).unwrap_or_default();
        library.side.shown = first..first.saturating_add(count);
        library.side.want();
        let _ = ui;
    });
    on!(on_order_changed, |library, ui| {
        let split = ui.global::<Split>();
        let thumbs = library.side.take_thumbs();
        library.side.order(split.get_sort(), split.get_descending());
        library.side.fill(thumbs);
        library.show_side(&ui);
    });
    on!(on_select_all, |library, ui| library
        .side_mark_all(&ui, true));
    on!(on_select_none, |library, ui| library
        .side_mark_all(&ui, false));
    on!(on_copy_across, |library, ui| library
        .across_from_side(&ui, false));
    on!(on_move_across, |library, ui| library
        .across_from_side(&ui, true));
    on!(on_swap, |library, ui| library.swap_sides(&ui));
    on!(on_close, |library, ui| library.close_split(&ui));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn photo(name: &str, size: u64, age: u64) -> Photo {
        Photo {
            path: PathBuf::from(format!("/p/{name}")),
            modified: SystemTime::UNIX_EPOCH.checked_add(Duration::from_secs(age)),
            size,
            marked: false,
            turn: None,
        }
    }

    #[test]
    fn the_second_gallery_sorts_by_name_date_and_size() {
        let mut side = Side::new();
        side.photos = vec![
            photo("b.jpg", 3, 1),
            photo("A.jpg", 1, 3),
            photo("c.jpg", 2, 2),
        ];
        side.current = Some(0);
        side.anchor = Some(2);
        let names = |side: &Side| {
            side.photos
                .iter()
                .map(|p| files::label(&p.path))
                .collect::<Vec<_>>()
        };
        side.order(0, false);
        assert_eq!(names(&side), ["A.jpg", "b.jpg", "c.jpg"]);
        assert_eq!(side.current, Some(1), "the current photo follows the order");
        assert_eq!(side.anchor, Some(2), "and so does the anchor");
        assert_eq!(side.places.get(Path::new("/p/c.jpg")), Some(&2));
        side.order(1, true);
        assert_eq!(names(&side), ["A.jpg", "c.jpg", "b.jpg"]);
        side.order(2, false);
        assert_eq!(names(&side), ["A.jpg", "c.jpg", "b.jpg"]);
    }

    #[test]
    fn only_the_tiles_near_the_view_keep_thumbnails() {
        let mut side = Side::new();
        side.photos = (0..100).map(|i| photo(&format!("{i}.jpg"), 1, 1)).collect();
        assert!(side.kept().is_empty(), "nothing while paused");
        side.paused = false;
        side.shown = 50..60;
        assert_eq!(side.kept(), 26..84);
        side.shown = 0..0;
        assert!(side.kept().is_empty(), "nothing when nothing shows");
    }

    #[test]
    fn the_second_gallery_lists_photos_but_not_hidden_files_or_folders()
    -> Result<(), Box<dyn std::error::Error>> {
        let folder = crate::files::scratch_folder("side");
        let result = (|| -> Result<(), Box<dyn std::error::Error>> {
            for name in ["a.jpg", ".b.jpg", "c.txt", "d.PNG"] {
                std::fs::write(folder.join(name), b"x")?;
            }
            std::fs::create_dir(folder.join("e.jpg"))?;
            let photos = read_folder(&folder)?;
            let mut names: Vec<String> = photos.iter().map(|p| files::label(&p.path)).collect();
            names.sort();
            assert_eq!(names, ["a.jpg", "d.PNG"]);
            // While a listing is under way the folder is not looked at again.
            let long_ago = || Instant::now().checked_sub(LOOK_EVERY * 2).ok_or("clock");
            let mut side = Side::new();
            side.folder = Some(folder.clone());
            side.list();
            side.looked = long_ago()?;
            assert!(!side.changed_on_disk(), "a listing is under way");
            side.listing_now = false;
            side.looked = long_ago()?;
            assert!(!side.changed_on_disk(), "nothing changed");
            side.listed = None;
            side.looked = long_ago()?;
            assert!(side.changed_on_disk());
            Ok(())
        })();
        std::fs::remove_dir_all(&folder)?;
        result
    }
}
