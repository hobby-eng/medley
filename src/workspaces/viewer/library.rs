//! Public library state. Never reads private carriers, passwords or operation reports.
//! A folder may hold any number of photos: the window builds only the lines near the view and
//! holds only the thumbnails near what shows (`gallery`, `lines`, `residency`).
mod actions;
mod batch;
#[cfg(feature = "books")]
mod books;
mod browse;
mod canvas;
mod catalogue;
mod cine;
mod commands;
#[cfg(feature = "medical")]
mod contrast;
pub(super) use commands::offer_fonts;
#[cfg(test)]
pub(super) use commands::{adjust_of, levels_of};
mod aligning;
#[cfg(feature = "ai-chat")]
mod assistant;
#[cfg(feature = "medical")]
mod discs;
mod export;
#[cfg(feature = "faces")]
mod faces;
mod filters;
mod gallery;
mod info;
mod io;
#[cfg(all(feature = "network", any(feature = "translate", feature = "ai-chat")))]
mod keyring;
#[cfg(feature = "medical")]
mod scans;
#[cfg(feature = "ai-chat")]
use super::{Assistant, ChatLine};
mod jobs;
mod lines;
mod made;
mod map;
#[cfg(feature = "medical")]
mod measuring;
#[cfg(feature = "music")]
mod music;
#[cfg(feature = "ocr")]
mod ocr;
mod order;
mod organize;
#[cfg(feature = "medical")]
mod patient;
mod pdf_pictures;
mod pixels;
#[cfg(feature = "medical")]
mod planes;
mod printing;
mod relocate;
mod residency;
mod selection;
mod session;
mod share;
#[cfg(feature = "books")]
mod shrink;
mod signing;
mod split;
#[cfg(feature = "subject")]
mod subject;
#[cfg(feature = "translate")]
mod translate;
mod tree;
mod turning;
#[cfg(feature = "ocr")]
use super::TextRecognition;
#[cfg(feature = "translate")]
use super::Translation;
use super::{
    AssociationRow, Cell, Command, ComparePhoto, CompareView, Filters, FolderRow, Info, InkRun,
    LineMetrics, Main, MapMark, MapTile, MapView, Organizer, PhotoGroup, PhotoLine, PhotoRow,
    Playback, PropertyRow, SideTile, SignatureTile, Split, System,
};
#[cfg(feature = "books")]
use super::{BookRow, Books, ContentsRow, MarkRow};
#[cfg(feature = "music")]
use super::{Music, TrackRow};
use crate::files;
use catalogue::Catalogue;
use io::{Counters, Event, Pick, Request, Trashing, thumbnails::Thumbnails};
use slint::{ComponentHandle, Image, ModelRc, Timer, TimerMode, VecModel};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    path::PathBuf,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};
/// Opens a photo in a new viewer window.
pub(super) type Opener = Rc<dyn Fn(PathBuf)>;
struct Library {
    rows: Rc<VecModel<PhotoRow>>,
    /// Photos whose tag changes the worker has not reported yet; they are not renamed meanwhile.
    labelling: HashMap<PathBuf, usize>,
    /// Where threads started for one piece of work send what they did.
    events: mpsc::Sender<Event>,
    /// What of the turns of videos this window has taken up.
    turns_seen: crate::turns::Seen,
    preview_ready: bool,
    /// It stays upright however the video is turned, as a cover does.
    preview_upright: bool,
    /// The pixels of the selected photo's preview and the photo's own size, which Pixel info
    /// reads.
    preview_pixels: Option<slint::SharedPixelBuffer<slint::Rgba8Pixel>>,
    photo_size: Option<(u32, u32)>,
    /// The frame or page of the selected photo shown, from 0, and how many it has.
    frames: (usize, usize),
    /// The frames that play now.
    cine: Option<cine::Cine>,
    /// The person stopped the frames of the photo that shows: they do not start by themselves.
    stopped: bool,
    /// How scans show their greys.
    #[cfg(feature = "medical")]
    contrast: contrast::State,
    /// Tools → Batch actions.
    batching: batch::Batching,
    /// View → Three planes, while they show.
    #[cfg(feature = "medical")]
    planes: Option<planes::Open>,
    items: Catalogue,
    /// The shown photos in order, as positions in `items`.
    visible: Vec<usize>,
    /// For each item, its place in `visible` when it shows.
    position: Vec<Option<usize>>,
    /// The gallery's lines and scroll position, and the lines Slint builds now.
    layout: lines::Layout,
    lines: Rc<VecModel<PhotoLine>>,
    /// What the views show, which decides the thumbnails held.
    residency: residency::Residency,
    /// The items whose rows hold a thumbnail.
    holding: HashSet<usize>,
    thumbnails: Thumbnails,
    /// The newest thumbnail result taken from the threads.
    taken: u64,
    /// Facts changed the order; it is redone after a pause.
    order_due: bool,
    ordered: Instant,
    /// The folder tree and the folder open in it.
    tree: tree::Tree,
    open_folder: Option<PathBuf>,
    selected: Option<PathBuf>,
    /// The photo Edit metadata shows, which its Save writes a copy of.
    meta_photo: Option<PathBuf>,
    /// The fields Edit metadata showed, which a save beside the photo compares with.
    meta_shown: Option<crate::media::annotate::Fields>,
    /// The camera data's fields and the XMP's as the dialog opened with them, to tell which the
    /// person changed.
    meta_forms: (
        crate::media::annotate::Fields,
        crate::media::annotate::Fields,
    ),
    /// Every value All tags listed, as read, against which a save finds the changes.
    meta_all: Vec<crate::media::tags::Item>,
    /// The photo types File associations lists, in its order.
    association_types: Vec<Vec<String>>,
    /// The scanners Import from scanner found, the folder its pages go into, and how many it
    /// scanned since it opened.
    scanners: Vec<crate::platform::scanner::Scanner>,
    scan_folder: Option<PathBuf>,
    scan_pages: usize,
    /// The photo albums the dialog offers for the pages, in its order after "No album", and the
    /// one chosen when it last closed.
    scan_albums: Vec<crate::albums::Id>,
    scan_chosen: Option<crate::albums::Id>,
    /// A scan is under way, and what stops it.
    scanning: bool,
    scan_stop: Arc<std::sync::atomic::AtomicBool>,
    /// The comparison View → Compare shows; older ones stop and are dropped, and leaving
    /// Compare moves it on.
    comparison: Arc<AtomicU64>,
    /// The selection was made by a click or a key, not picked for a new listing.
    chosen: bool,
    /// The photo a Shift+click marks the run from: the one clicked before.
    shift_from: Option<PathBuf>,
    /// The window shows; while it is hidden, as while StegoCode is open, no thumbnail work runs.
    showing: bool,
    /// Sets of identical files while a duplicate search is shown.
    duplicates: Option<Vec<Vec<PathBuf>>>,
    /// A tag or a date chosen in the Browse lists.
    narrow: Option<order::Narrow>,
    /// The groups folded under their heading while the folder stays open, by `order::fold_key`.
    folded: HashSet<String>,
    /// The names of the people on each photo, lowercase, for the search box.
    person_names: HashMap<PathBuf, String>,
    /// The `order::fold_key` of each group shown, in order.
    group_keys: Vec<String>,
    /// Albums, collections and favorites.
    organizing: organize::Organizing,
    /// Shows one photo in a window of its own.
    opener: Opener,
    /// Programs that can open the selected photo.
    programs: actions::Programs,
    /// The programs, phones and folders Send to found.
    targets: Vec<crate::platform::Target>,
    counters: Counters,
    requests: mpsc::Sender<Request>,
    /// People, faces and their models.
    #[cfg(feature = "faces")]
    faces: faces::State,
    /// The second gallery of Split view.
    side: split::Side,
    /// Browse → Map.
    map: map::Map,
    /// Browse → Music and its player.
    #[cfg(feature = "music")]
    music: music::State,
    /// Browse → Books and the reading mode.
    #[cfg(feature = "books")]
    books: books::State,
    /// Tools → Measure.
    #[cfg(feature = "medical")]
    measuring: measuring::Measuring,
    /// Tools → Recognize text….
    #[cfg(feature = "ocr")]
    ocr: ocr::State,
    /// The search for a photo's subject.
    #[cfg(feature = "subject")]
    subject: jobs::Job,
    /// Tools → Translate….
    #[cfg(feature = "translate")]
    translation: translate::State,
    /// The photo Medley's own print dialog prints, while it is open.
    printing: Option<io::PrintJob>,
    /// Join images' canvas, while it is open, and how many have opened.
    canvas: Option<canvas::Canvas>,
    canvases: u64,
    /// The photos Compare shows, for Save view.
    compared: std::cell::RefCell<Vec<PathBuf>>,
    /// The photos asked for in Compare, which are read into `compared`.
    comparing: std::cell::RefCell<Vec<PathBuf>>,
    /// How those after the first are laid over it.
    aligning: std::cell::RefCell<aligning::State>,
    /// Files dropped on the window, gathered until the drop is over.
    dropped: Vec<PathBuf>,
    /// The photos Move to trash asks about, while it asks, and those on their way to the trash.
    to_trash: Vec<PathBuf>,
    trashing: HashSet<PathBuf>,
}
impl Library {
    /// Hands a request to the image worker; false, and said, when the worker has stopped.
    fn send(&self, ui: &Main, request: Request) -> bool {
        // What works on the frame that shows has the worker read that one first.
        if request.of_the_frame() {
            self.settle_frames(ui);
        }
        let sent = self.requests.send(request).is_ok();
        if !sent {
            ui.set_browser_status("The image worker stopped.".into());
        }
        sent
    }
    fn scan_id(&self) -> u64 {
        self.counters.scan.load(Ordering::Relaxed)
    }
    fn next_scan(&self) -> u64 {
        self.counters.scan.fetch_add(1, Ordering::Relaxed) + 1
    }
    fn selection_id(&self) -> u64 {
        self.counters.selection.load(Ordering::Relaxed)
    }
    fn select(&mut self, ui: &Main, index: i32) {
        self.select_mode(ui, index, true);
    }
    /// The selected photo's thumbnail, or no image.
    fn selected_thumbnail(&self) -> Image {
        self.selected
            .as_deref()
            .and_then(|path| self.items.find(path))
            .map(|item| self.items[item].row.thumb.clone())
            .unwrap_or_default()
    }
    /// The photo after `index` in the direction from `before`, forward when there is none.
    /// The photo after `index` in the direction from `before`, forward when there is none; with
    /// `wraps` the list goes round, last to first being forward. A photo too large to keep
    /// twice in memory is not named.
    fn neighbour(&self, before: Option<usize>, index: i32, wraps: bool) -> Option<PathBuf> {
        /// The largest photo read ahead, in pixels, beside the one shown.
        const MOST_AHEAD: u64 = 40_000_000;
        let at = usize::try_from(index).ok()?;
        let last = self.visible.len().checked_sub(1)?;
        let backward = match before {
            Some(b) if wraps && b == last && at == 0 => false,
            Some(0) if wraps && at == last && last > 0 => true,
            Some(b) => b > at,
            None => false,
        };
        let next = match (backward, at) {
            (true, 0) if wraps => last,
            (true, 0) => return None,
            (true, _) => at - 1,
            (false, _) if at == last && wraps => 0,
            (false, _) => at + 1,
        };
        let item = &self.items[*self.visible.get(next).filter(|_| next != at)?];
        let small = item
            .pixels
            .is_none_or(|(w, h)| u64::from(w) * u64::from(h) <= MOST_AHEAD);
        small.then(|| item.path().to_path_buf())
    }
    /// Shows the selected photo's thumbnail while the photo is read, except in Preview and full
    /// screen, where the photo shown stays, dimmed, until the next one is ready: never a blurred
    /// thumbnail first. With no photo selected, or none shown yet, the thumbnail (or nothing)
    /// shows.
    pub(super) fn show_stand_in(&self, ui: &Main) {
        let keeps = large_view(ui)
            && self.selected.is_some()
            && !self.preview_ready
            && ui.get_browser_preview().size().width > 0;
        ui.set_browser_preview_pending(keeps);
        if !keeps {
            ui.set_browser_preview(self.selected_thumbnail());
        }
    }
    fn select_mode(&mut self, ui: &Main, index: i32, interactive: bool) {
        let before = self.selected_photo();
        let path = usize::try_from(index)
            .ok()
            .and_then(|i| self.visible.get(i))
            .map(|i| self.items[*i].path().to_path_buf());
        ui.set_browser_selected(index);
        // Keys, clicks and the filmstrip bring the photo into the gallery's view, also when it
        // was selected already.
        if interactive && let Ok(photo) = usize::try_from(index) {
            self.layout.reveal(photo);
            self.chosen = true;
        }
        if self.selected == path {
            // A click on the file the listing chose, or on a video that ended, plays it.
            let playback = ui.global::<Playback>();
            if interactive && playback.get_peek() < 0 {
                playback.invoke_chosen();
            }
            if interactive
                && !self.preview_ready
                && let Some(path) = path
            {
                self.send(ui, Request::Select(self.selection_id(), path));
            }
            self.show_lines(ui);
            return;
        }
        self.selected = path;
        // Another file starts at its first frame; its own count comes with its picture.
        self.no_frames(ui);
        self.chosen = interactive;
        self.preview_ready = false;
        self.preview_pixels = None;
        self.photo_size = None;
        pixels::forget(ui);
        #[cfg(feature = "medical")]
        self.measure_nothing(ui);
        self.update_programs(ui);
        let id = self.counters.selection.fetch_add(1, Ordering::Relaxed) + 1;
        // Preview and full screen keep the photo shown until the next one is ready, never a
        // blurred thumbnail first; elsewhere, and with nothing shown yet, the thumbnail stands
        // in while the photo is read.
        // The zoom starts again with each photo.
        ui.set_browser_native_preview(false);
        let large = large_view(ui);
        self.show_stand_in(ui);
        // The grid waits for the photo's own width: the thumbnail's would space it wrongly.
        ui.set_photo_width(0);
        ui.set_edit_preview(Image::default());
        ui.set_edit_before(false);
        commands::show_stroke(ui, None);
        commands::show_text_box(ui, None);
        commands::forget_text_place(ui);
        // Another photo opens fitted in the editor, however the last one was zoomed.
        ui.set_edit_zoom(1.0);
        ui.set_edit_peek(false);
        forget_selection(ui);
        self.forget_subject(ui);
        ui.global::<Playback>().set_offered(false);
        ui.global::<Playback>().invoke_chosen();
        if let Some(path) = &self.selected {
            let shown = path.to_string_lossy().into_owned();
            ui.set_browser_status(shown.clone().into());
            ui.set_browser_path(shown.into());
            self.send(
                ui,
                if interactive {
                    Request::Select(id, path.clone())
                } else {
                    Request::BackgroundSelect(id, path.clone())
                },
            );
            // The photo after it in the direction of travel is read ahead, to show at once.
            // Full screen and the slideshow step round the list; Preview stops at its ends.
            let wraps = ui.get_full_photo() || ui.get_slideshow();
            if large
                && !(ui.get_slideshow() && ui.get_slide_random())
                && let Some(next) = self.neighbour(before, index, wraps)
            {
                self.send(ui, Request::Ahead(id, next));
            }
        }
        self.details(ui);
        self.show_lines(ui);
        self.show_starred(ui);
    }
    fn details(&self, ui: &Main) {
        let item = self
            .selected
            .as_deref()
            .and_then(|path| self.items.find(path))
            .map(|i| &self.items[i]);
        ui.set_browser_tags(item.map(|i| i.tags.join(", ")).unwrap_or_default().into());
        ui.set_browser_caption(item.map(|i| i.caption.clone()).unwrap_or_default().into());
        ui.set_browser_labels_foreign(item.is_some_and(|i| i.foreign));
        self.show_turns(ui);
        ui.set_browser_structure(item.map(|i| i.structure.clone()).unwrap_or_default().into());
    }
    /// Redoes the search, the order and the groups. A photo the user selected keeps its place on
    /// screen while it shows; otherwise the view keeps its scroll position.
    fn refresh(&mut self, ui: &Main) {
        self.reorder(ui, true, 0);
    }

    /// The list redone. With `anchored`, the chosen photo stays where it was on the screen;
    /// else the scroll stays. A selected photo that no longer shows gives way to the photo at
    /// `fallback`, or the last.
    fn reorder(&mut self, ui: &Main, anchored: bool, fallback: usize) {
        let anchor = self.anchor().filter(|(path, _)| {
            anchored && self.chosen && self.selected.as_deref() == Some(path.as_path())
        });
        // The tags first: a tag filter whose tag is gone falls back to any tag before it filters.
        let mut tags = self
            .items
            .iter()
            .flat_map(|i| i.tags.iter().cloned())
            .collect::<Vec<_>>();
        tags.sort_by_key(|t| t.to_lowercase());
        tags.dedup();
        filters::show_tags(ui, &tags);
        ui.set_tags(super::names(tags.into_iter()));
        let (settings, problem) = order::Settings::read(ui);
        ui.global::<Filters>()
            .set_problem(problem.unwrap_or_default().into());
        let query = order::Query {
            settings: &settings,
            duplicates: self.duplicates.as_deref(),
            narrow: self.narrow.as_ref(),
            folded: Some(&self.folded),
            root: self.open_folder.as_deref(),
            names: Some(&self.person_names),
        };
        let order::Ordered {
            shown: visible,
            groups,
            keys,
            considered,
        } = order::order(self.items.iter(), &query);
        self.group_keys = keys;
        #[cfg(feature = "faces")]
        self.show_naming(ui);
        ui.set_browser_folded(groups.iter().any(|group| group.folded));
        ui.global::<Filters>()
            .set_total(i32::try_from(considered).unwrap_or(i32::MAX));
        self.visible = visible;
        self.position = vec![None; self.items.len()];
        for (photo, item) in self.visible.iter().enumerate() {
            self.position[*item] = Some(photo);
        }
        self.unmark_hidden();
        self.layout.set_groups(&groups, self.visible.len());
        if let Some((path, offset)) = anchor
            && let Some(photo) = self.items.find(&path).and_then(|i| self.photo_of(i))
        {
            self.layout.place(photo, offset);
        }
        self.rows.set_vec(
            self.visible
                .iter()
                .map(|i| self.items[*i].row.clone())
                .collect::<Vec<_>>(),
        );
        ui.set_browser_rows(ModelRc::from(self.rows.clone()));
        ui.set_browser_groups(ModelRc::new(VecModel::from(groups)));
        self.show_marked(ui);
        let plan = extra_copies(self.duplicates.as_deref().unwrap_or_default())
            .into_iter()
            .map(|(keep, extra)| {
                format!(
                    "{}  ·  keeps {}",
                    extra.to_string_lossy(),
                    files::label(&keep)
                )
            });
        ui.set_duplicate_plan(super::names(plan));
        let label = match (&self.duplicates, &self.narrow) {
            (Some(_), _) => "Exact duplicates".to_owned(),
            (None, Some(narrow)) => narrow.label(),
            (None, None) => String::new(),
        };
        ui.set_browser_filter_label(label.into());
        let index = self
            .selected_photo()
            .or_else(|| {
                self.visible
                    .len()
                    .checked_sub(1)
                    .map(|last| fallback.min(last))
            })
            .and_then(|i| i32::try_from(i).ok())
            .unwrap_or(-1);
        self.select_mode(ui, index, false);
        self.details(ui);
        self.show_lines(ui);
    }
    /// Shows the folder tree with the open folder highlighted.
    fn show_tree(&mut self, ui: &Main) {
        let rows = self.tree.rows(self.open_folder.as_deref());
        ui.set_folders(ModelRc::new(VecModel::from(rows)));
    }
    /// Opens a photo in a window of its own and keeps it in File → Recent.
    fn open_photo(&mut self, ui: &Main, path: PathBuf) {
        if files::kind_of(&path).is_some_and(|kind| kind != files::FileKind::Photo) {
            self.open_file(ui, path);
            return;
        }
        super::recent::opened(crate::recent::Kind::Photo, &path);
        (self.opener)(path);
    }

    /// The file chosen in the list, if any.
    fn chosen_path(&self, ui: &Main) -> Option<PathBuf> {
        usize::try_from(ui.get_browser_selected())
            .ok()
            .and_then(|i| self.visible.get(i))
            .map(|&item| self.items[item].path().to_path_buf())
    }

    /// Opens a book, a track or a video in its own mode: a book in Browse, Books, a track in
    /// Browse, Music, a video in the program the desktop plays it with.
    fn open_file(&mut self, ui: &Main, path: PathBuf) {
        match files::kind_of(&path) {
            #[cfg(feature = "books")]
            Some(files::FileKind::Book) => self.read_book(ui, path),
            #[cfg(feature = "music")]
            Some(files::FileKind::Music) => self.play_file(ui, path),
            Some(_) | None => {
                let program = crate::platform::mime(&path)
                    .and_then(|mime| crate::platform::desktop::apps_for(mime).into_iter().next());
                let said = match program {
                    Some(app) => match crate::platform::desktop::launch(&app, &path) {
                        Ok(()) => format!("{} opens in {}.", files::label(&path), app.name),
                        Err(error) => error,
                    },
                    None => format!(
                        "No program on this computer opens {}; Medley plays video in a later \
                         stage.",
                        files::label(&path)
                    ),
                };
                ui.set_browser_status(said.into());
            }
        }
    }

    /// Folds group `group` under its heading, or unfolds it; -1 folds every group shown, -2
    /// unfolds every group. The heading stays under the pointer, and a selected photo folded
    /// away gives way to the photo after its group.
    fn fold(&mut self, ui: &Main, group: i32) {
        let mut after = 0;
        match group {
            -1 => self.folded.extend(self.group_keys.iter().cloned()),
            -2 => self.folded.clear(),
            n => {
                let Some(n) = usize::try_from(n).ok() else {
                    return;
                };
                let Some(key) = self.group_keys.get(n) else {
                    return;
                };
                if !self.folded.remove(key) {
                    self.folded.insert(key.clone());
                }
                after = slint::Model::row_data(&ui.get_browser_groups(), n)
                    .and_then(|group| usize::try_from(group.first).ok())
                    .unwrap_or(0);
            }
        }
        self.reorder(ui, false, after);
    }

    /// An empty list, at its top, before another folder or album fills it: what was shown,
    /// chosen, folded or found in its faces goes.
    fn clear_list(&mut self) {
        self.items.clear();
        self.holding.clear();
        self.visible.clear();
        self.position.clear();
        self.duplicates = None;
        self.narrow = None;
        self.folded.clear();
        #[cfg(feature = "faces")]
        self.forget_found();
        self.layout.scroll_to(0.0);
    }

    /// Lists a newly opened folder. Its subfolders come from the tree, which reads them itself.
    fn show_folder(&mut self, ui: &Main, path: &std::path::Path) {
        self.clear_list();
        self.leave_references(ui);
        self.refresh(ui);
        self.open_folder = Some(path.to_path_buf());
        self.tree.reveal(path);
        self.show_tree(ui);
        ui.set_browser_location(files::label(path).into());
        ui.set_browser_status(path.to_string_lossy().into_owned().into());
    }
    /// Lists photos that are not listed yet and asks for their facts.
    fn add_listed(&mut self, ui: &Main, paths: Vec<PathBuf>) {
        let new: Vec<PathBuf> = paths
            .into_iter()
            .filter(|path| self.items.add(path.clone()))
            .collect();
        self.show_favorites();
        self.refresh(ui);
        self.thumbnails.list(self.scan_id(), new);
    }
    /// Lists a file Medley wrote just now, when the list shows its folder.
    fn list_new(&mut self, ui: &Main, path: PathBuf) {
        if self.open_folder.as_deref() == path.parent() {
            self.add_listed(ui, vec![path]);
        }
    }

    fn event(&mut self, ui: &Main, event: Event) {
        let selection = self.selection_id();
        match event {
            Event::Folder(g, path) if g == self.scan_id() => {
                super::recent::opened(crate::recent::Kind::Folder, &path);
                self.show_folder(ui, &path);
            }
            // The listing stays; its photos whose facts were still waiting carry on in the new
            // generation.
            Event::ScanAborted(g, message) if g == self.scan_id() => {
                let waiting = self
                    .items
                    .iter()
                    .filter(|item| !item.known)
                    .map(|item| item.path().to_path_buf())
                    .collect();
                self.thumbnails.list(g, waiting);
                ui.set_browser_status(message.as_str().into());
                self.resume_opening(ui, message);
            }
            Event::Open(path) => self.open_photo(ui, path),
            Event::Associations(rows, earlier, said) => {
                self.show_associations(ui, rows, earlier, said);
            }
            Event::Scanners(found) => self.show_scanners(ui, found),
            Event::Scanned(scanned) => self.scanned(ui, *scanned),
            Event::Compared(g, result) if g == self.comparison.load(Ordering::Relaxed) => {
                self.show_comparison(ui, result);
            }
            Event::CompareChosen(g, chosen) if g == self.comparison.load(Ordering::Relaxed) => {
                match chosen {
                    Ok(paths) => self.compare_more(ui, paths),
                    Err(error) => ui.set_compare_note(error.into()),
                }
            }
            // Files already moved are reported even when another folder opened meanwhile.
            Event::Trashed(report) => self.trashed(ui, report),
            Event::Replaced(path, steps, stands) => {
                #[cfg(feature = "medical")]
                self.measured_replaced(ui, &path, !stands);
                #[cfg(not(feature = "medical"))]
                let _ = stands;
                self.replaced(ui, &path, steps);
                ui.invoke_edits_saved();
            }
            Event::EditsSaved => ui.invoke_edits_saved(),
            Event::Labelled(labels, message) => self.labelled(ui, labels, &message),
            Event::Listed(g, paths) if g == self.scan_id() => self.add_listed(ui, paths),
            Event::Gathered(links, unreadable) => self.gathered(ui, links, unreadable),
            Event::Duplicates(g, sets, skipped, compared) if g == self.scan_id() => {
                self.show_duplicates(ui, sets, skipped, compared)
            }
            Event::Facts(g, facts) if g == self.scan_id() => self.take_facts(ui, facts),
            Event::Thumbnail(thumb) => self.take_thumbnail(ui, *thumb),
            Event::Unreadable(number, path, error) => self.unreadable(ui, number, &path, error),
            Event::Frames(g, frames) if g == selection => self.show_frames(ui, *frames),
            #[cfg(feature = "medical")]
            Event::Gauge(g, frame, gauge) if g == selection => self.gauged(ui, frame, gauge),
            #[cfg(feature = "medical")]
            Event::Marks(picture, read) => self.marks_read(ui, picture, read),
            #[cfg(feature = "medical")]
            Event::MarksElsewhere(picture) => self.marks_elsewhere(ui, picture),
            #[cfg(feature = "medical")]
            Event::MarksNotKept(picture, known) => self.measuring.not_kept(picture, known),
            Event::FrameFailed(g) if g == selection => {
                self.frames.0 = usize::try_from(ui.get_photo_frame()).unwrap_or(0);
            }
            Event::FrameKept(g, frame) if g == selection => self.frame_kept(ui, frame),
            Event::Native(g, native, (width, height)) if g == selection => {
                ui.set_browser_native_preview(native);
                ui.set_photo_width(i32::try_from(width).unwrap_or(i32::MAX));
                self.photo_size = Some((width, height));
            }
            Event::Hash(g, hash) if g == selection => info::add_hash(ui, hash),
            Event::Details(g, structure) if g == selection => {
                if let Some(path) = self.selected.clone()
                    && let Some(item) = self.items.get_mut(&path)
                {
                    item.structure = structure;
                }
                self.details(ui);
            }
            Event::NoPreview(g) if g == selection => {
                #[cfg(feature = "medical")]
                self.measure_no_picture(ui);
                ui.set_browser_preview_pending(false);
                ui.set_browser_preview(self.selected_thumbnail());
            }
            Event::Tile(g, pixels, upright) if g == selection => {
                let turn = match self.selected.clone() {
                    Some(path) if !upright => self.turn_of(&path),
                    _ => 0,
                };
                self.preview_upright = upright;
                self.event(ui, Event::Preview(g, turning::turned(pixels, turn), true));
            }
            Event::Preview(g, pixels, original) if g == selection => {
                // A frame that plays by now is newer than one the worker was given before.
                let original = original && !self.cine.as_ref().is_some_and(cine::Cine::shows);
                if original {
                    self.preview_pixels = Some(pixels.clone());
                    pixels::forget(ui);
                }
                let image = Image::from_rgba8(pixels);
                if original {
                    self.preview_ready = true;
                    ui.set_browser_preview_pending(false);
                    ui.set_browser_preview(image.clone());
                }
                ui.set_edit_preview(image);
            }
            Event::Inspected(g, inspection) if g == selection => show_inspection(ui, *inspection),
            Event::Edited(g, status) if g == selection => {
                if commands::show_status(ui, status) {
                    let text = session::Change::Text(commands::text_mark(ui));
                    self.send(ui, Request::Edit(selection, text));
                }
                self.frame_edited(ui);
            }
            Event::Looks(g, looks) if g == selection => commands::show_looks(ui, looks),
            Event::Picked(g, rgb) if g == selection => commands::picked(ui, self, rgb),
            // A stroke chosen after Draw was left is not kept for its return.
            Event::Stroke(g, chosen) if g == selection => commands::show_stroke(
                ui,
                chosen.filter(|_| ui.get_edit_tool() == super::commands::TOOL_DRAW),
            ),
            Event::TextBox(g, shown) if g == selection => commands::show_text_box(ui, shown),
            Event::Borders(g, area) if g == selection => commands::show_borders(ui, area),
            #[cfg(feature = "subject")]
            Event::Subject(g, told) if g == selection => subject::told(ui, self, told),
            #[cfg(feature = "faces")]
            Event::FaceFrame(frame) => match frame {
                Ok(frame) => self.find_face_in(ui, frame),
                Err(error) => ui.set_browser_status(error.into()),
            },
            Event::Meta(g, photo, found) if g == selection => {
                // Its sidecar is written only when Medley wrote it, or there is none yet.
                let beside = self
                    .items
                    .find(&photo)
                    .is_some_and(|item| self.items[item].known && !self.items[item].foreign);
                self.meta_shown = found.as_ref().ok().map(|found| found.fields.clone());
                self.meta_forms = found.as_ref().map_or_else(
                    |_| Default::default(),
                    |found| (found.exif.clone(), found.xmp.clone().unwrap_or_default()),
                );
                self.meta_all = found
                    .as_ref()
                    .map(|found| found.all.clone())
                    .unwrap_or_default();
                self.meta_photo = found.is_ok().then_some(photo);
                commands::show_meta(ui, found, beside);
            }
            Event::Histogram(g, channel, counts) if g == selection => {
                commands::show_histogram(ui, channel, &counts);
            }
            Event::Message(message) => ui.set_browser_status(message.into()),
            Event::Made(made) => made::show(ui, *made),
            Event::Canvas(opened) => self.open_canvas(ui, opened),
            Event::CanvasSaved(canvas, message) => self.canvas_saved(ui, canvas, &message),
            Event::PrintHere(job, printers, why) => self.offer_print(ui, *job, printers, &why),
            Event::Targets(targets) => self.show_targets(ui, targets),
            // The paths are absolute, so a plan holds whatever the list shows now.
            Event::MovePlan(folder, plan) => self.plan_move(ui, &folder, plan),
            Event::ArrangePlan(base, plan) => self.plan_arrange(ui, &base, plan),
            // Files already moved are reported even when another folder opened meanwhile.
            Event::Moved(done, problem, relink) => self.finish_move(ui, &done, problem, relink),
            Event::Links(g, links) => self.show_links(ui, g, &links),
            Event::Found(g, found) if g == self.scan_id() => self.found(ui, &found),
            #[cfg(feature = "faces")]
            Event::Faces(said) => self.heard_faces(ui, said),
            _ => {}
        }
    }
    /// Shows only the sets of identical files, or says that there are none.
    fn show_duplicates(
        &mut self,
        ui: &Main,
        sets: Vec<Vec<PathBuf>>,
        skipped: usize,
        compared: usize,
    ) {
        let photos: usize = sets.iter().map(Vec::len).sum();
        let message = match sets.len() {
            0 => format!(
                "No exact duplicates among {}.",
                if compared == 1 {
                    "1 photo".to_owned()
                } else {
                    format!("{compared} photos")
                }
            ),
            1 => {
                format!("{photos} photos have identical bytes. Show all photos to leave this view.")
            }
            n => format!(
                "{photos} photos in {n} sets have identical bytes. Show all photos to leave this view."
            ),
        };
        let message = match skipped {
            0 => message,
            n => format!("{message} {n} files over 64 MiB were not compared."),
        };
        ui.set_browser_status(message.into());
        self.duplicates = (!sets.is_empty()).then_some(sets);
        self.refresh(ui);
    }
    /// Drops the files moved to the trash from the list and from the duplicate search.
    fn trashed(&mut self, ui: &Main, report: io::Trashed) {
        let io::Trashed {
            asked,
            moved,
            error,
            what,
        } = report;
        // Only chosen files are kept from being sent twice; extra copies go once by their plan.
        if what == Trashing::Photos {
            for path in &asked {
                self.trashing.remove(path);
            }
        }
        if let Some(sets) = self.duplicates.as_mut() {
            for set in sets.iter_mut() {
                set.retain(|path| !moved.contains(path));
            }
            sets.retain(|set| set.len() > 1);
        }
        if self.duplicates.as_ref().is_some_and(Vec::is_empty) {
            self.duplicates = None;
        }
        self.drop_listed(ui, &moved);
        let things = match what {
            Trashing::Copies => organize::count(moved.len(), "copy", "copies"),
            Trashing::Photos => organize::count(moved.len(), "file", "files"),
        };
        let done = format!("Moved {things} to the trash.");
        ui.set_browser_status(
            match error {
                Some(error) => format!("{done} {error}"),
                None => done,
            }
            .into(),
        );
    }
    /// A photo saved over with `steps` edits: its thumbnail and facts are read anew and, when
    /// it is the one selected with no step made since, it is read again, its edits now in the
    /// file, and the panels let go of their live settings, which went into it too (a slider
    /// moved while it saved goes with them). Steps made while it saved stay, unsaved, on the
    /// photo as it was.
    fn replaced(&mut self, ui: &Main, path: &std::path::Path, steps: usize) {
        if let Some(item) = self.items.find(path) {
            self.drop_thumbnail(item);
            self.items[item].known = false;
        }
        self.relist_unknown(&[path.to_path_buf()]);
        self.hold_thumbnails(ui);
        let now = usize::try_from(ui.get_edit_steps()).unwrap_or(usize::MAX);
        if self.selected.as_deref() == Some(path) && now == steps {
            let index = self.selected_photo().and_then(|i| i32::try_from(i).ok());
            // The live settings went into the file: the panels let go of them, so that the photo
            // read again does not take them a second time. Text not shown on the photo, its
            // tool closed, was not saved and stays in its panel.
            let settings = ui.get_text_settings();
            let unsaved = (!commands::text_open(ui, &settings)).then_some(settings.text);
            ui.invoke_reset_live();
            if let Some(text) = unsaved {
                let mut settings = ui.get_text_settings();
                settings.text = text;
                ui.set_text_settings(settings);
            }
            self.selected = None;
            if let Some(index) = index {
                self.select_mode(ui, index, true);
            }
        }
    }
    /// Gives the selected file a new name on disk and in the list.
    fn rename(&mut self, ui: &Main, name: &str) -> Result<(), String> {
        let path = self.selected.clone().ok_or("Select a photo first.")?;
        if self.still_labelling([path.clone()]) {
            return Err("Its tags are still being written; try again in a moment.".into());
        }
        let renamed = files::rename_file(&path, name)?;
        let stayed = files::follow_sidecars(&[(path.clone(), renamed.clone())]);
        self.items.rename(&path, renamed.clone());
        self.follow_renames(&[(path.clone(), renamed.clone())]);
        let relink = self.relink_albums(ui, &[(path.clone(), renamed.clone())]);
        self.relist_unknown(std::slice::from_ref(&renamed));
        for set in self.duplicates.iter_mut().flatten() {
            for entry in set.iter_mut().filter(|entry| **entry == path) {
                *entry = renamed.clone();
            }
        }
        self.selected = Some(renamed.clone());
        ui.set_browser_path(renamed.to_string_lossy().into_owned().into());
        self.refresh(ui);
        self.reinspect(ui, Some(&path), &[(path.clone(), renamed.clone())]);
        let done = format!("Renamed to {}.", files::label(&renamed));
        let relink = match (relink, stayed) {
            (Some(a), Some(b)) => Some(format!("{a} {b}")),
            (a, b) => a.or(b),
        };
        ui.set_browser_status(
            match relink {
                Some(problem) => format!("{done} {problem}"),
                None => done,
            }
            .into(),
        );
        Ok(())
    }
}
/// Sends the chosen files to the trash, leaving out those on their way there already.
fn trash_files(ui: &Main, library: &mut Library, paths: Vec<PathBuf>) {
    let paths: Vec<PathBuf> = paths
        .into_iter()
        .filter(|path| library.trashing.insert(path.clone()))
        .collect();
    if paths.is_empty() {
        return;
    }
    ui.set_browser_status("Moving to the trash…".into());
    let pairs = paths.into_iter().map(|path| (None, path)).collect();
    library.send(ui, Request::Trash(pairs, Trashing::Photos));
}

/// For each set of identical files, the copy that stays and each copy that goes. The copy with
/// the shortest name stays, since added copies usually get longer names.
fn extra_copies(sets: &[Vec<PathBuf>]) -> Vec<(PathBuf, PathBuf)> {
    let mut plan = Vec::new();
    for set in sets {
        let Some(keep) = set
            .iter()
            .min_by_key(|path| (files::label(path).chars().count(), (*path).clone()))
        else {
            continue;
        };
        plan.extend(
            set.iter()
                .filter(|path| *path != keep)
                .map(|path| (keep.clone(), path.clone())),
        );
    }
    plan
}

impl Library {
    /// No model looks at the photo any more, and nothing one found is the selection.
    fn forget_subject(&self, ui: &Main) {
        #[cfg(feature = "subject")]
        {
            self.subject.stop();
            subject::forget(ui);
        }
        #[cfg(not(feature = "subject"))]
        let _ = ui;
    }
}

/// Clears what was shown about the previous selection until the worker answers.
fn forget_selection(ui: &Main) {
    ui.set_browser_path("".into());
    ui.set_browser_facts(ModelRc::new(VecModel::<Cell>::default()));
    ui.set_browser_more_facts(ModelRc::new(VecModel::<Cell>::default()));
    ui.set_clean_rows(ModelRc::new(VecModel::default()));
    ui.set_clean_profile(false);
    ui.set_clean_jpeg(false);
    ui.set_clean_orientation(false);
    ui.set_clean_supported(false);
    info::forget(ui);
    commands::forget_edit(ui);
}
fn show_inspection(ui: &Main, inspection: io::Inspection) {
    let cells = |facts: Vec<(String, String)>| {
        let cells: Vec<Cell> = facts
            .into_iter()
            .map(|(label, value)| Cell {
                label: label.into(),
                value: value.into(),
                note: "".into(),
                warn: false,
            })
            .collect();
        ModelRc::new(VecModel::from(cells))
    };
    ui.set_browser_facts(cells(inspection.facts));
    ui.set_browser_more_facts(cells(inspection.more));
    ui.set_clean_rows(clean_rows(&inspection.survey));
    ui.set_clean_profile(inspection.survey.profile);
    ui.set_clean_jpeg(inspection.jpeg);
    ui.set_clean_orientation(inspection.survey.orientation.is_some());
    ui.set_clean_supported(inspection.cleanable);
    info::show(ui, inspection.properties);
}
/// The Clean tool's rows: each group found, ticked for removal as the tool starts.
fn clean_rows(survey: &crate::media::clean::Survey) -> ModelRc<super::CleanRow> {
    use crate::media::clean::{Group, size_text};
    let rows: Vec<super::CleanRow> = survey
        .groups
        .iter()
        .map(|(group, bytes)| super::CleanRow {
            group: Group::ALL
                .iter()
                .position(|g| g == group)
                .and_then(|index| i32::try_from(index).ok())
                .unwrap_or(-1),
            label: group.label().into(),
            detail: match (survey.note(*group), bytes) {
                (Some(note), _) => note.into(),
                (None, 0) => "".into(),
                (None, bytes) => size_text(*bytes).into(),
            },
            remove: group.removed_at_first(),
        })
        .collect();
    ModelRc::new(VecModel::from(rows))
}
/// Holds the thumbnail work of every viewer window while StegoCode is open, or releases it.
#[cfg(feature = "stegocode")]
pub(in crate::workspaces) fn hold_all_thumbnails(held: bool) {
    io::thumbnails::hold_all(held);
    crate::platform::hold_tools(held);
}
/// Waits for the files, the marks and the videos still being saved, as Medley closes: the person
/// asked for them, and a file left half way would stay as a hidden one beside the original.
pub(in crate::workspaces) fn finish_saving() {
    io::finish_writing();
    #[cfg(feature = "medical")]
    {
        patient::finish();
        io::keeping::finish();
    }
    io::turning::finish();
}
/// Connects a viewer window to its own image worker and thumbnail threads, and to the albums
/// kept in `store`, when there is a home folder for them.
pub(super) fn wire(
    ui: &Main,
    paths: Vec<PathBuf>,
    opener: Opener,
    store: Option<crate::albums::Store>,
) -> Result<Timer, String> {
    filters::show_formats(ui);
    let (events, incoming) = mpsc::channel();
    let counters = Counters {
        scan: Arc::new(AtomicU64::new(1)),
        selection: Arc::new(AtomicU64::new(0)),
        tone: Arc::new(AtomicU64::new(0)),
        // As the window's Settings, read before it is wired.
        subfolders: Arc::new(AtomicBool::new(ui.get_browser_subfolders())),
        frame: Arc::new(AtomicU64::new(0)),
    };
    let thumbnails =
        Thumbnails::start(&events, counters.scan.clone()).map_err(|e| e.to_string())?;
    #[cfg(feature = "faces")]
    let face_events = events.clone();
    let own_events = events.clone();
    let requests = io::start(events, &counters).map_err(|e| e.to_string())?;
    let state = Rc::new(RefCell::new(Library {
        labelling: HashMap::new(),
        rows: Rc::new(VecModel::default()),
        events: own_events,
        turns_seen: crate::turns::Seen::now(),
        preview_ready: false,
        preview_upright: false,
        preview_pixels: None,
        photo_size: None,
        frames: (0, 1),
        cine: None,
        stopped: false,
        #[cfg(feature = "medical")]
        contrast: contrast::State::default(),
        batching: batch::Batching::default(),
        #[cfg(feature = "medical")]
        planes: None,
        items: Catalogue::default(),
        visible: Vec::new(),
        position: Vec::new(),
        layout: lines::Layout::default(),
        lines: Rc::new(VecModel::default()),
        residency: residency::Residency::default(),
        holding: HashSet::new(),
        thumbnails,
        taken: 0,
        order_due: false,
        ordered: Instant::now(),
        tree: tree::Tree::new(),
        open_folder: None,
        selected: None,
        meta_photo: None,
        meta_forms: Default::default(),
        meta_shown: None,
        meta_all: Vec::new(),
        comparison: Arc::default(),
        association_types: Vec::new(),
        scanners: Vec::new(),
        scan_folder: None,
        scan_pages: 0,
        scan_albums: Vec::new(),
        scan_chosen: None,
        scanning: false,
        scan_stop: Arc::default(),
        chosen: false,
        shift_from: None,
        showing: true,
        duplicates: None,
        narrow: None,
        folded: HashSet::new(),
        person_names: HashMap::new(),
        group_keys: Vec::new(),
        organizing: organize::Organizing::new(store),
        opener,
        programs: actions::Programs::default(),
        targets: Vec::new(),
        counters,
        requests,
        #[cfg(feature = "faces")]
        faces: faces::State::new(face_events),
        side: split::Side::new(),
        map: map::Map::new(),
        #[cfg(feature = "music")]
        music: music::State::new(),
        #[cfg(feature = "books")]
        books: books::State::new(),
        #[cfg(feature = "medical")]
        measuring: measuring::Measuring::default(),
        #[cfg(feature = "ocr")]
        ocr: ocr::State::new(),
        #[cfg(feature = "subject")]
        subject: jobs::Job::default(),
        #[cfg(feature = "translate")]
        translation: translate::State::new(),
        printing: None,
        canvas: None,
        canvases: 0,
        compared: std::cell::RefCell::default(),
        comparing: std::cell::RefCell::default(),
        aligning: std::cell::RefCell::default(),
        dropped: Vec::new(),
        to_trash: Vec::new(),
        trashing: HashSet::new(),
    }));
    state.borrow_mut().show_tree(ui);
    ui.set_browser_lines(ModelRc::from(state.borrow().lines.clone()));
    wire_browse(ui, &state);
    wire_gallery(ui, &state);
    wire_files(ui, &state);
    commands::wire(ui, &state);
    actions::wire(ui, &state);
    selection::wire(ui, &state);
    cine::wire(ui, &state);
    #[cfg(feature = "medical")]
    contrast::wire(ui, &state);
    #[cfg(feature = "medical")]
    planes::wire(ui, &state);
    info::wire(ui);
    share::wire(ui, &state);
    printing::wire(ui, &state);
    signing::wire(ui, &state);
    canvas::wire(ui, &state);
    #[cfg(feature = "faces")]
    faces::wire(ui, &state);
    pixels::wire(ui, &state);
    #[cfg(feature = "medical")]
    measuring::wire(ui, &state);
    organize::wire(ui, &state);
    split::wire(ui, &state);
    map::wire(ui, &state);
    #[cfg(feature = "music")]
    music::wire(ui, &state);
    #[cfg(feature = "books")]
    books::wire(ui, &state);
    #[cfg(feature = "ocr")]
    ocr::wire(ui, &state);
    #[cfg(feature = "subject")]
    subject::wire(ui, &state);
    #[cfg(feature = "books")]
    shrink::wire(ui, &state);
    pdf_pictures::wire(ui, &state);
    made::wire(ui, &state);
    aligning::wire(ui, &state);
    #[cfg(feature = "medical")]
    patient::wire(ui, &state);
    #[cfg(feature = "medical")]
    discs::wire(ui, &state);
    #[cfg(feature = "translate")]
    translate::wire(ui, &state);
    #[cfg(feature = "ai-chat")]
    assistant::wire(ui, &state);
    state.borrow_mut().start_albums(ui);
    // One book or track given at start, as the desktop gives the file it opens with Medley,
    // opens in its own mode.
    let only = match paths.as_slice() {
        [only]
            if files::kind_of(only).is_some_and(|kind| {
                matches!(kind, files::FileKind::Book | files::FileKind::Music)
            }) =>
        {
            // A name relative to where Medley started, so its folder lists.
            std::path::absolute(only).ok()
        }
        _ => None,
    };
    if !paths.is_empty() {
        state.borrow().send(ui, Request::Files(1, paths));
    }
    if let Some(only) = only {
        state.borrow_mut().open_file(ui, only);
    }
    let weak = ui.as_weak();
    let timer = Timer::default();
    timer.start(TimerMode::Repeated, Duration::from_millis(30), move || {
        let Some(ui) = weak.upgrade() else { return };
        // Thumbnails arrive in bursts; a time budget keeps the window responsive meanwhile.
        let started = Instant::now();
        let turns = crate::turns::Seen::now();
        let mut all = true;
        for event in incoming.try_iter() {
            state.borrow_mut().event(&ui, event);
            if started.elapsed() > EVENT_BUDGET {
                all = false;
                break;
            }
        }
        let mut library = state.borrow_mut();
        library.follow_window(&ui);
        library.side_tick(&ui);
        // Pictures made of a video before it was saved are taken first, as they still need the
        // turn that the file says itself now.
        if all {
            library.turns_tick(&ui, turns);
        }
        library.map_tick(&ui);
        #[cfg(feature = "music")]
        library.music_tick(&ui);
        #[cfg(feature = "books")]
        library.books_tick(&ui);
        #[cfg(feature = "ocr")]
        library.ocr_tick(&ui);
        #[cfg(feature = "translate")]
        library.translate_tick(&ui);
        library.settle(&ui);
    });
    Ok(timer)
}
/// The longest the window spends on the workers' results per timer tick.
const EVENT_BUDGET: Duration = Duration::from_millis(12);
/// Connects the gallery's lines, the filmstrip and line-wise moves.
fn wire_gallery(ui: &Main, state: &Rc<RefCell<Library>>) {
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_browser_lines_wanted(move |metrics, top, visible| {
        if let Some(ui) = weak.upgrade() {
            library.borrow_mut().viewport(&ui, metrics, top, visible);
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_browser_strip_shown(move |first, count| {
        if let Some(ui) = weak.upgrade() {
            library.borrow_mut().strip(&ui, first, count);
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_browser_go_lines(move |lines, pages| {
        if let Some(ui) = weak.upgrade() {
            library.borrow_mut().go_lines(&ui, lines, pages);
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_browser_subfolders_switched(move || {
        let Some(ui) = weak.upgrade() else { return };
        let on = ui.get_browser_subfolders();
        let s = library.borrow();
        if s.counters.subfolders.swap(on, Ordering::Relaxed) == on {
            return;
        }
        if let Some(folder) = s.open_folder.clone() {
            s.send(&ui, Request::Folder(s.next_scan(), folder));
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_browser_fold(move |group| {
        if let Some(ui) = weak.upgrade() {
            library.borrow_mut().fold(&ui, group);
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_thumbnail_cache_switched(move || {
        if let Some(ui) = weak.upgrade() {
            files::thumbnails::switch(ui.get_thumbnail_cache());
            library.borrow_mut().hold_thumbnails(&ui);
        }
    });
}
fn wire_browse(ui: &Main, state: &Rc<RefCell<Library>>) {
    let (weak, library) = (ui.as_weak(), state.clone());
    // The files of one drop come one by one; they are taken together once the drop is over.
    ui.on_browser_drop(move |path| {
        let Some(ui) = weak.upgrade() else { return };
        let first = {
            let mut s = library.borrow_mut();
            s.dropped.push(PathBuf::from(path.as_str()));
            s.dropped.len() == 1
        };
        if first {
            let (weak, library) = (ui.as_weak(), library.clone());
            Timer::single_shot(std::time::Duration::from_millis(50), move || {
                if let Some(ui) = weak.upgrade() {
                    library.borrow_mut().take_drop(&ui);
                }
            });
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    // A listed book, track or video, double-clicked or chosen with Enter, opens in its mode.
    ui.on_browser_open_file(move |index| {
        let Some(ui) = weak.upgrade() else { return };
        let path = {
            let s = library.borrow();
            usize::try_from(index)
                .ok()
                .and_then(|i| s.visible.get(i))
                .map(|&item| s.items[item].path().to_path_buf())
        };
        if let Some(path) = path {
            library.borrow_mut().open_file(&ui, path);
        }
    });
    // A video in Preview plays here.
    let library = state.clone();
    playback::wire(ui, move |ui| {
        let path = library.try_borrow().ok()?.chosen_path(ui)?;
        (files::kind_of(&path) == Some(files::FileKind::Video)).then_some(path)
    });
    ui.global::<Playback>().set_available(playback::available());
    turning::wire(ui, state);
    batch::wire(ui, state);
    // The video chosen alone plays in its thumbnail.
    let library = state.clone();
    if playback::available() {
        playback::peek::wire(ui, move |ui| {
            let library = library.try_borrow().ok()?;
            let path = library.chosen_path(ui)?;
            // A file the listing chose by itself does not play.
            let alone = library.chosen && library.marked().len() < 2;
            (alone && files::kind_of(&path) == Some(files::FileKind::Video)).then_some(path)
        });
    }
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_open_recent(move |index| {
        let Some(ui) = weak.upgrade() else { return };
        let taken = usize::try_from(index).ok().and_then(super::recent::take);
        match taken {
            Some(Ok(item)) if item.kind == crate::recent::Kind::Folder => {
                let s = library.borrow();
                s.send(&ui, Request::Folder(s.next_scan(), item.path));
            }
            Some(Ok(item)) => {
                // The opener makes a window, which may read the library: no borrow is held.
                let opener = library.borrow().opener.clone();
                super::recent::opened(crate::recent::Kind::Photo, &item.path);
                opener(item.path);
            }
            Some(Err(message)) => ui.set_browser_status(message.into()),
            None => {}
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_open_folder(move || {
        if let Some(ui) = weak.upgrade() {
            let s = library.borrow();
            s.send(&ui, Request::Pick(s.next_scan(), Pick::Folder));
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_browser_add(move || {
        if let Some(ui) = weak.upgrade() {
            let s = library.borrow();
            s.send(&ui, Request::Pick(s.scan_id(), Pick::Add));
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_open_photo(move || {
        if let Some(ui) = weak.upgrade() {
            let s = library.borrow();
            s.send(&ui, Request::Pick(s.scan_id(), Pick::Open));
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_trash_copies(move || {
        if let Some(ui) = weak.upgrade() {
            let s = library.borrow();
            let extra = extra_copies(s.duplicates.as_deref().unwrap_or_default())
                .into_iter()
                .map(|(keep, path)| (Some(keep), path))
                .collect();
            ui.set_browser_status("Moving the extra copies to the trash…".into());
            s.send(&ui, Request::Trash(extra, Trashing::Copies));
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_move_to_trash(move || {
        let Some(ui) = weak.upgrade() else { return };
        let mut s = library.borrow_mut();
        let paths = s.targets();
        if paths.is_empty() {
            return;
        }
        if super::preferences::ask_trash() {
            let n = paths.len();
            ui.set_trash_title(
                format!("Move {} to the trash?", organize::count(n, "file", "files")).into(),
            );
            let lines: Vec<slint::SharedString> =
                paths.iter().map(|p| files::label(p).into()).collect();
            ui.set_trash_lines(ModelRc::new(VecModel::from(lines)));
            s.to_trash = paths;
            ui.invoke_show_trash_files();
        } else {
            trash_files(&ui, &mut s, paths);
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_preview_place_changed(move || {
        if let Some(ui) = weak.upgrade()
            && let Ok(mut s) = library.try_borrow_mut()
        {
            if !s.preview_ready {
                s.show_stand_in(&ui);
            }
            s.move_at_once(&ui);
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_trash_files(move || {
        if let Some(ui) = weak.upgrade() {
            let mut s = library.borrow_mut();
            let paths = std::mem::take(&mut s.to_trash);
            trash_files(&ui, &mut s, paths);
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_find_duplicates(move || {
        if let Some(ui) = weak.upgrade() {
            let s = library.borrow();
            // Two or more selected photos, else every listed photo, shown or not.
            let paths = if s.marked().len() > 1 {
                s.targets()
            } else {
                s.items
                    .iter()
                    .map(|item| item.path().to_path_buf())
                    .collect()
            };
            s.send(&ui, Request::Duplicates(s.scan_id(), paths));
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_clear_filter(move || {
        if let Some(ui) = weak.upgrade() {
            let mut s = library.borrow_mut();
            s.duplicates = None;
            s.narrow = None;
            s.refresh(&ui);
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_folder_select(move |i| {
        if let Some(ui) = weak.upgrade() {
            let s = library.borrow();
            if let Some(path) = usize::try_from(i)
                .ok()
                .and_then(|i| s.tree.shown.get(i))
                .cloned()
            {
                s.send(&ui, Request::Folder(s.next_scan(), path));
            }
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_folder_toggle(move |i| {
        if let Some(ui) = weak.upgrade()
            && let Ok(row) = usize::try_from(i)
        {
            let mut s = library.borrow_mut();
            s.tree.toggle(row);
            s.show_tree(&ui);
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_browser_select(move |i| {
        if let Some(ui) = weak.upgrade() {
            library.borrow_mut().select(&ui, i);
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_browser_filter(move || {
        if let Some(ui) = weak.upgrade() {
            library.borrow_mut().refresh(&ui);
        }
    });
}
/// Puts public text on the clipboard and says so in the status line.
/// Returns whether the clipboard took the text.
pub(super) fn copy_text(ui: &Main, text: &str, done: &str) -> bool {
    // Slint 1.19 offers the clipboard through its pinned context API.
    match slint::private_unstable_api::ensure_context() {
        Ok(context) => {
            context
                .platform()
                .set_clipboard_text(text, slint::platform::Clipboard::DefaultClipboard);
            ui.set_browser_status(done.into());
            true
        }
        Err(error) => {
            ui.set_browser_status(format!("Cannot use the clipboard: {error}").into());
            false
        }
    }
}
fn wire_files(ui: &Main, state: &Rc<RefCell<Library>>) {
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_copy_path(move || {
        let Some(ui) = weak.upgrade() else { return };
        let Some(path) = library.borrow().selected.clone() else {
            return;
        };
        let text = path.to_string_lossy().into_owned();
        copy_text(
            &ui,
            &text,
            &format!("Copied the path of {}.", files::label(&path)),
        );
    });
    let weak = ui.as_weak();
    ui.on_copy_text(move |text| {
        if let Some(ui) = weak.upgrade() {
            copy_text(&ui, &text, "Copied to the clipboard.");
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_rename_file(move |name| {
        let Some(ui) = weak.upgrade() else {
            return "".into();
        };
        match library.borrow_mut().rename(&ui, name.as_str()) {
            Ok(()) => "".into(),
            Err(error) => error.into(),
        }
    });
}
#[cfg(test)]
mod checks;
mod playback;
#[cfg(test)]
pub(super) use checks::check_immediate_preview;

/// Preview or full screen, where a photo shows large.
fn large_view(ui: &Main) -> bool {
    ui.get_workspace() == 0 && (ui.get_browser_view() == 3 || ui.get_full_photo())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn search_matches_names_and_session_tags() {
        let mut item = catalogue::Item::new("Photo.jpg".into());
        item.tags = vec!["Travel".into()];
        assert!(order::matches(&item, "photo"));
        assert!(order::matches(&item, "travel"));
        assert!(!order::matches(&item, "beach"));
        let set = vec![
            PathBuf::from("/p/photo (1).jpg"),
            PathBuf::from("/p/photo.jpg"),
            PathBuf::from("/q/photo.jpg"),
        ];
        let plan = extra_copies(&[set]);
        assert_eq!(plan.len(), 2);
        assert!(
            plan.iter()
                .all(|(keep, _)| keep == &PathBuf::from("/p/photo.jpg"))
        );
    }
}
