//! Public library state. Never reads private carriers, passwords or operation reports.
mod actions;
mod commands;
mod export;
mod io;
mod order;
mod session;
mod tree;
use super::{Cell, FolderRow, Main, PhotoGroup, PhotoRow};
use crate::files;
use io::{Counters, Event, Pick, Request};
use slint::{ComponentHandle, Image, Model, ModelRc, Timer, TimerMode, VecModel};
use std::{
    cell::RefCell,
    path::PathBuf,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    time::Duration,
};
struct Item {
    path: PathBuf,
    row: PhotoRow,
    tags: Vec<String>,
    structure: String,
    size_bytes: u64,
    /// `YYYY-MM-DD HH:MM`; sorts as text.
    date: String,
    pending: bool,
}
/// Opens a photo in a new viewer window.
pub(super) type Opener = Rc<dyn Fn(PathBuf)>;
pub(super) use commands::latin;
struct Library {
    rows: Rc<VecModel<PhotoRow>>,
    preview_ready: bool,
    items: Vec<Item>,
    visible: Vec<usize>,
    /// The folder tree and the folder open in it.
    tree: tree::Tree,
    open_folder: Option<PathBuf>,
    selected: Option<PathBuf>,
    /// Sets of identical files while a duplicate search is shown.
    duplicates: Option<Vec<Vec<PathBuf>>>,
    /// Shows one photo in a window of its own.
    opener: Opener,
    /// Programs that can open the selected photo.
    programs: actions::Programs,
    counters: Counters,
    requests: mpsc::Sender<Request>,
}
impl Library {
    fn send(&self, ui: &Main, request: Request) {
        if self.requests.send(request).is_err() {
            ui.set_browser_status("The image worker stopped.".into());
        }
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
    fn select_mode(&mut self, ui: &Main, index: i32, interactive: bool) {
        let path = usize::try_from(index)
            .ok()
            .and_then(|i| self.visible.get(i))
            .map(|i| self.items[*i].path.clone());
        ui.set_browser_selected(index);
        if self.selected == path {
            if interactive
                && !self.preview_ready
                && let Some(path) = path
            {
                self.send(ui, Request::Select(self.selection_id(), path));
            }
            return;
        }
        self.selected = path;
        self.preview_ready = false;
        self.update_programs(ui);
        let id = self.counters.selection.fetch_add(1, Ordering::Relaxed) + 1;
        ui.set_browser_native_preview(false);
        // A catalogue thumbnail is already available; never blank the preview while
        // the selected image waits for its full-resolution decode.
        let thumbnail = self
            .items
            .iter()
            .find(|item| Some(&item.path) == self.selected.as_ref())
            .map(|item| item.row.thumb.clone())
            .unwrap_or_default();
        ui.set_browser_preview(thumbnail);
        ui.set_edit_preview(Image::default());
        ui.set_edit_before(false);
        forget_selection(ui);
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
        }
        self.details(ui);
    }
    fn details(&self, ui: &Main) {
        let item = self
            .items
            .iter()
            .find(|i| Some(&i.path) == self.selected.as_ref());
        ui.set_browser_tags(item.map(|i| i.tags.join(", ")).unwrap_or_default().into());
        ui.set_browser_structure(item.map(|i| i.structure.clone()).unwrap_or_default().into());
    }
    fn refresh(&mut self, ui: &Main) {
        let text = ui.get_query().to_lowercase();
        let query = order::Query {
            text: &text,
            sort: ui.get_browser_sort(),
            grouping: ui.get_browser_group(),
            duplicates: self.duplicates.as_deref(),
        };
        let (visible, groups) = order::order(&self.items, &query);
        self.visible = visible;
        self.rows.set_vec(
            self.visible
                .iter()
                .map(|i| self.items[*i].row.clone())
                .collect::<Vec<_>>(),
        );
        ui.set_browser_rows(ModelRc::from(self.rows.clone()));
        ui.set_browser_groups(ModelRc::new(VecModel::from(groups)));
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
        ui.set_browser_filter_label(
            if self.duplicates.is_some() {
                "Exact duplicates"
            } else {
                ""
            }
            .into(),
        );
        let selected = self
            .visible
            .iter()
            .position(|i| Some(&self.items[*i].path) == self.selected.as_ref());
        let index = selected
            .or(if self.visible.is_empty() {
                None
            } else {
                Some(0)
            })
            .and_then(|i| i32::try_from(i).ok())
            .unwrap_or(-1);
        self.select_mode(ui, index, false);
        let mut tags = self
            .items
            .iter()
            .flat_map(|i| i.tags.iter().cloned())
            .collect::<Vec<_>>();
        tags.sort_by_key(|t| t.to_lowercase());
        tags.dedup();
        ui.set_tags(super::names(tags.into_iter()));
        self.details(ui);
    }
    /// Shows the folder tree with the open folder highlighted.
    fn show_tree(&mut self, ui: &Main) {
        let rows = self.tree.rows(self.open_folder.as_deref());
        ui.set_folders(ModelRc::new(VecModel::from(rows)));
    }
    /// Lists a newly opened folder. Its subfolders come from the tree, which reads them itself.
    fn show_folder(&mut self, ui: &Main, path: &std::path::Path) {
        self.items.clear();
        self.duplicates = None;
        self.refresh(ui);
        self.open_folder = Some(path.to_path_buf());
        self.tree.reveal(path);
        self.show_tree(ui);
        ui.set_browser_location(files::label(path).into());
        ui.set_browser_status(path.to_string_lossy().into_owned().into());
    }
    fn add_listed(&mut self, ui: &Main, paths: Vec<PathBuf>) {
        for path in paths {
            if self.items.len() >= io::MAX_IMAGES {
                break;
            }
            if self.items.iter().any(|item| item.path == path) {
                continue;
            }
            let format = path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("Image")
                .to_uppercase();
            self.items.push(Item {
                row: PhotoRow {
                    name: files::label(&path).into(),
                    format: format.into(),
                    dims: "Loading…".into(),
                    size: "—".into(),
                    ..Default::default()
                },
                path,
                tags: Vec::new(),
                structure: "Waiting for thumbnails…".into(),
                size_bytes: 0,
                date: String::new(),
                pending: true,
            });
        }
        self.refresh(ui);
    }
    fn show_thumb(&mut self, ui: &Main, thumb: io::Thumb) {
        let Some(index) = self.items.iter().position(|item| item.path == thumb.path) else {
            return;
        };
        let item = &mut self.items[index];
        item.row.thumb = Image::from_rgba8(thumb.pixels);
        item.row.dims = thumb.dims.into();
        item.row.size = thumb.size.into();
        item.row.format = thumb.format.into();
        item.row.date = thumb.date.clone().into();
        item.size_bytes = thumb.size_bytes;
        item.date = thumb.date;
        item.pending = false;
        if self.selected.as_ref() == Some(&thumb.path) && !self.preview_ready {
            ui.set_browser_preview(item.row.thumb.clone());
        }
        if matches!(ui.get_browser_sort(), 1 | 2) {
            self.refresh(ui);
        } else if let Some(visible) = self.visible.iter().position(|i| *i == index) {
            self.rows.set_row_data(visible, item.row.clone());
        }
    }
    fn event(&mut self, ui: &Main, event: Event) {
        let selection = self.selection_id();
        match event {
            Event::Folder(g, path) if g == self.scan_id() => self.show_folder(ui, &path),
            Event::ScanAborted(g, message) if g == self.scan_id() => {
                let paths = self
                    .items
                    .iter()
                    .filter(|item| item.pending)
                    .map(|item| item.path.clone())
                    .collect::<Vec<_>>();
                if !paths.is_empty() {
                    self.send(ui, Request::Files(g, paths));
                }
                ui.set_browser_status(message.into());
            }
            Event::Open(path) => (self.opener)(path),
            Event::Trashed(g, moved, error) if g == self.scan_id() => {
                self.trashed(ui, &moved, error)
            }
            Event::Listed(g, paths) if g == self.scan_id() => self.add_listed(ui, paths),
            Event::Duplicates(g, sets) if g == self.scan_id() => self.show_duplicates(ui, sets),
            Event::Photo(g, thumb) if g == self.scan_id() => self.show_thumb(ui, *thumb),
            Event::Failed(g, path, error) if g == self.scan_id() => {
                if let Some(index) = self.items.iter().position(|item| item.path == path) {
                    self.items[index].pending = false;
                    self.items[index].row.dims = "Unavailable".into();
                    self.items[index].structure = error.clone();
                    if let Some(visible) = self.visible.iter().position(|i| *i == index) {
                        self.rows
                            .set_row_data(visible, self.items[index].row.clone());
                    }
                    self.details(ui);
                }
                ui.set_browser_status(format!("{}: {error}", files::label(&path)).into());
            }
            Event::Native(g, native) if g == selection => {
                ui.set_browser_native_preview(native);
            }
            Event::Details(g, structure) if g == selection => {
                if let Some(item) = self
                    .items
                    .iter_mut()
                    .find(|i| Some(&i.path) == self.selected.as_ref())
                {
                    item.structure = structure;
                }
                self.details(ui);
            }
            Event::Preview(g, pixels, original) if g == selection => {
                let image = Image::from_rgba8(pixels);
                if original {
                    self.preview_ready = true;
                    ui.set_browser_preview(image.clone());
                }
                ui.set_edit_preview(image);
            }
            Event::Inspected(g, inspection) if g == selection => show_inspection(ui, *inspection),
            Event::Edited(g, status) if g == selection => commands::show_status(ui, status),
            Event::Message(message) => ui.set_browser_status(message.into()),
            _ => {}
        }
    }
    /// Shows only the sets of identical files, or says that there are none.
    fn show_duplicates(&mut self, ui: &Main, sets: Vec<Vec<PathBuf>>) {
        let photos: usize = sets.iter().map(Vec::len).sum();
        let message = match sets.len() {
            0 => format!("No exact duplicates among {} photos.", self.items.len()),
            1 => {
                format!("{photos} photos have identical bytes. Show all photos to leave this view.")
            }
            n => format!(
                "{photos} photos in {n} sets have identical bytes. Show all photos to leave this view."
            ),
        };
        ui.set_browser_status(message.into());
        self.duplicates = (!sets.is_empty()).then_some(sets);
        self.refresh(ui);
    }
    /// Drops the files moved to the trash from the list and from the duplicate search.
    fn trashed(&mut self, ui: &Main, moved: &[PathBuf], error: Option<String>) {
        self.items.retain(|item| !moved.contains(&item.path));
        if let Some(sets) = self.duplicates.as_mut() {
            for set in sets.iter_mut() {
                set.retain(|path| !moved.contains(path));
            }
            sets.retain(|set| set.len() > 1);
        }
        if self.duplicates.as_ref().is_some_and(Vec::is_empty) {
            self.duplicates = None;
        }
        self.refresh(ui);
        let done = match moved.len() {
            1 => "Moved 1 copy to the trash.".to_owned(),
            n => format!("Moved {n} copies to the trash."),
        };
        ui.set_browser_status(
            match error {
                Some(error) => format!("{done} {error}"),
                None => done,
            }
            .into(),
        );
    }
    /// Gives the selected file a new name on disk and in the list.
    fn rename(&mut self, ui: &Main, name: &str) -> Result<(), String> {
        let path = self.selected.clone().ok_or("Select a photo first.")?;
        let renamed = files::rename_file(&path, name)?;
        if let Some(item) = self.items.iter_mut().find(|i| i.path == path) {
            item.row.name = files::label(&renamed).into();
            item.path = renamed.clone();
        }
        for set in self.duplicates.iter_mut().flatten() {
            for entry in set.iter_mut().filter(|entry| **entry == path) {
                *entry = renamed.clone();
            }
        }
        self.selected = Some(renamed.clone());
        ui.set_browser_path(renamed.to_string_lossy().into_owned().into());
        self.refresh(ui);
        ui.set_browser_status(format!("Renamed to {}.", files::label(&renamed)).into());
        Ok(())
    }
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
/// Clears what was shown about the previous selection until the worker answers.
fn forget_selection(ui: &Main) {
    ui.set_browser_path("".into());
    ui.set_browser_facts(ModelRc::new(VecModel::<Cell>::default()));
    ui.set_clean_found(ModelRc::new(VecModel::default()));
    ui.set_clean_profile(false);
    ui.set_clean_orientation(false);
    ui.set_clean_supported(false);
    commands::forget_edit(ui);
}
fn show_inspection(ui: &Main, inspection: io::Inspection) {
    let facts = inspection
        .facts
        .into_iter()
        .map(|(label, value)| Cell {
            label: label.into(),
            value: value.into(),
            note: "".into(),
            warn: false,
        })
        .collect::<Vec<_>>();
    ui.set_browser_facts(ModelRc::new(VecModel::from(facts)));
    ui.set_clean_found(super::names(inspection.survey.found.into_iter()));
    ui.set_clean_profile(inspection.survey.profile);
    ui.set_clean_orientation(inspection.survey.orientation.is_some());
    ui.set_clean_supported(inspection.cleanable);
}
pub(super) fn wire(ui: &Main, paths: Vec<PathBuf>, opener: Opener) -> Result<Timer, String> {
    let (events, incoming) = mpsc::channel();
    let counters = Counters {
        scan: Arc::new(AtomicU64::new(1)),
        selection: Arc::new(AtomicU64::new(0)),
        tone: Arc::new(AtomicU64::new(0)),
    };
    let requests = io::start(events, &counters).map_err(|e| e.to_string())?;
    let state = Rc::new(RefCell::new(Library {
        rows: Rc::new(VecModel::default()),
        preview_ready: false,
        items: Vec::new(),
        visible: Vec::new(),
        tree: tree::Tree::new(),
        open_folder: None,
        selected: None,
        duplicates: None,
        opener,
        programs: actions::Programs::default(),
        counters,
        requests,
    }));
    state.borrow_mut().show_tree(ui);
    wire_browse(ui, &state);
    wire_files(ui, &state);
    commands::wire(ui, &state);
    actions::wire(ui, &state);
    if !paths.is_empty() {
        state.borrow().send(ui, Request::Files(1, paths));
    }
    let weak = ui.as_weak();
    let timer = Timer::default();
    timer.start(TimerMode::Repeated, Duration::from_millis(30), move || {
        let Some(ui) = weak.upgrade() else { return };
        for event in incoming.try_iter().take(8) {
            state.borrow_mut().event(&ui, event);
        }
    });
    Ok(timer)
}
fn wire_browse(ui: &Main, state: &Rc<RefCell<Library>>) {
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_browser_drop(move |path| {
        if let Some(ui) = weak.upgrade() {
            let s = library.borrow();
            let path = PathBuf::from(path.as_str());
            let request = if path.is_dir() {
                Request::Folder(s.next_scan(), path)
            } else {
                Request::Files(s.scan_id(), vec![path])
            };
            s.send(&ui, request);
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
                .map(|(_, extra)| extra)
                .collect();
            ui.set_browser_status("Moving the extra copies to the trash…".into());
            s.send(&ui, Request::Trash(s.scan_id(), extra));
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_find_duplicates(move || {
        if let Some(ui) = weak.upgrade() {
            let s = library.borrow();
            let paths = s.items.iter().map(|item| item.path.clone()).collect();
            s.send(&ui, Request::Duplicates(s.scan_id(), paths));
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_clear_filter(move || {
        if let Some(ui) = weak.upgrade() {
            let mut s = library.borrow_mut();
            s.duplicates = None;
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
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_tags_save(move |text| {
        if let Some(ui) = weak.upgrade() {
            if text.len() > 4096 {
                ui.set_browser_status("Tags are limited to 4096 bytes.".into());
                return;
            }
            let mut s = library.borrow_mut();
            let path = s.selected.clone();
            if let Some(item) = s.items.iter_mut().find(|i| Some(&i.path) == path.as_ref()) {
                item.tags = text
                    .split(',')
                    .map(str::trim)
                    .filter(|t| !t.is_empty())
                    .take(32)
                    .map(str::to_owned)
                    .collect();
            }
            s.refresh(&ui);
        }
    });
}
/// Puts public text on the clipboard and says so in the status line.
fn copy_text(ui: &Main, text: &str, done: &str) {
    // Slint 1.19 offers the clipboard through its pinned context API.
    match slint::private_unstable_api::ensure_context() {
        Ok(context) => {
            context
                .platform()
                .set_clipboard_text(text, slint::platform::Clipboard::DefaultClipboard);
            ui.set_browser_status(done.into());
        }
        Err(error) => ui.set_browser_status(format!("Cannot use the clipboard: {error}").into()),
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
pub(super) fn check_immediate_preview(ui: &Main) {
    let (requests, receive) = mpsc::channel();
    let thumbnail = Image::from_rgba8(slint::SharedPixelBuffer::new(4, 3));
    let mut library = Library {
        rows: Rc::new(VecModel::default()),
        preview_ready: false,
        items: vec![Item {
            path: "public.jpg".into(),
            row: PhotoRow {
                thumb: thumbnail,
                ..Default::default()
            },
            tags: Vec::new(),
            structure: String::new(),
            size_bytes: 0,
            date: String::new(),
            pending: false,
        }],
        visible: vec![0],
        tree: tree::Tree::default(),
        open_folder: None,
        selected: None,
        duplicates: None,
        opener: Rc::new(|_| {}),
        programs: actions::Programs::default(),
        counters: Counters {
            scan: Arc::new(AtomicU64::new(1)),
            selection: Arc::new(AtomicU64::new(0)),
            tone: Arc::new(AtomicU64::new(0)),
        },
        requests,
    };
    library.select(ui, 0);
    assert_eq!(
        (
            ui.get_browser_preview().size().width,
            ui.get_browser_preview().size().height
        ),
        (4, 3)
    );
    assert!(!ui.get_browser_native_preview());
    assert!(matches!(receive.try_recv(), Ok(Request::Select(1, _))));
    library.event(
        ui,
        Event::Preview(0, slint::SharedPixelBuffer::new(8, 6), true),
    );
    assert_eq!(
        (
            ui.get_browser_preview().size().width,
            ui.get_browser_preview().size().height
        ),
        (4, 3)
    );
    library.event(
        ui,
        Event::Preview(1, slint::SharedPixelBuffer::new(8, 6), true),
    );
    assert_eq!(
        (
            ui.get_browser_preview().size().width,
            ui.get_browser_preview().size().height
        ),
        (8, 6)
    );
    check_listing(ui, &mut library, &receive);
}

#[cfg(test)]
fn thumb(path: &str, dims: &str, date: &str, size_bytes: u64) -> Box<io::Thumb> {
    Box::new(io::Thumb {
        path: path.into(),
        dims: dims.into(),
        size: "1 KiB".into(),
        format: "JPEG".into(),
        pixels: slint::SharedPixelBuffer::new(4, 3),
        size_bytes,
        date: date.into(),
    })
}

#[cfg(test)]
fn check_listing(ui: &Main, library: &mut Library, receive: &mpsc::Receiver<Request>) {
    library.event(ui, Event::Folder(1, "public-folder".into()));
    library.event(
        ui,
        Event::Listed(1, vec!["new.jpg".into(), "broken.png".into()]),
    );
    assert_eq!(ui.get_browser_rows().row_count(), 2);
    assert_eq!(library.items[0].row.dims.as_str(), "Loading…");
    assert!(matches!(
        receive.try_recv(),
        Ok(Request::BackgroundSelect(_, _))
    ));
    library.select(ui, 1);
    assert!(matches!(receive.try_recv(), Ok(Request::Select(_, _))));
    let model = ui.get_browser_rows();
    library.event(
        ui,
        Event::Photo(1, thumb("new.jpg", "4 × 3", "2024-01-02 10:00", 1024)),
    );
    assert_eq!(ui.get_browser_rows(), model);
    assert_eq!(ui.get_browser_preview().size().width, 4);
    library.event(
        ui,
        Event::Failed(1, "broken.png".into(), "Invalid public fixture".into()),
    );
    assert_eq!(library.items[1].row.dims.as_str(), "Unavailable");
    library.event(ui, Event::Photo(0, thumb("new.jpg", "stale", "", 0)));
    assert_eq!(library.items[0].row.dims.as_str(), "4 × 3");
    check_sorting(ui, library);
    check_interrupted_listing(ui, library, receive);
}

#[cfg(test)]
fn check_sorting(ui: &Main, library: &mut Library) {
    library.event(ui, Event::Listed(1, vec!["a-late.jpg".into()]));
    library.event(
        ui,
        Event::Photo(1, thumb("a-late.jpg", "1 × 1", "2025-05-05 05:05", 9)),
    );
    let first = |ui: &Main| ui.get_browser_rows().row_data(0).map(|row| row.name);
    ui.set_browser_sort(0);
    library.refresh(ui);
    assert_eq!(first(ui).as_deref(), Some("a-late.jpg"));
    ui.set_browser_sort(1);
    library.refresh(ui);
    assert_eq!(
        first(ui).as_deref(),
        Some("broken.png"),
        "no date sorts first"
    );
    ui.set_browser_sort(2);
    library.refresh(ui);
    assert_eq!(first(ui).as_deref(), Some("broken.png"));
    ui.set_query("late".into());
    library.refresh(ui);
    assert_eq!(ui.get_browser_rows().row_count(), 1);
    ui.set_query("".into());
    ui.set_browser_sort(0);
    library.refresh(ui);
}

#[cfg(test)]
fn check_interrupted_listing(ui: &Main, library: &mut Library, receive: &mpsc::Receiver<Request>) {
    while receive.try_recv().is_ok() {}
    library.event(ui, Event::Listed(1, vec!["pending.jpg".into()]));
    while receive.try_recv().is_ok() {}
    library.counters.scan.store(2, Ordering::Relaxed);
    library.event(ui, Event::ScanAborted(1, "stale cancellation".into()));
    assert!(receive.try_recv().is_err());
    library.event(
        ui,
        Event::ScanAborted(2, "Folder selection cancelled".into()),
    );
    match receive.try_recv().unwrap() {
        Request::Files(2, paths) => assert_eq!(paths, vec![PathBuf::from("pending.jpg")]),
        _ => panic!("Pending thumbnails must resume in the current generation"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn search_matches_names_and_session_tags() {
        let item = Item {
            path: "photo.jpg".into(),
            row: PhotoRow {
                name: "Photo.jpg".into(),
                ..Default::default()
            },
            tags: vec!["Travel".into()],
            structure: String::new(),
            size_bytes: 0,
            date: String::new(),
            pending: false,
        };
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
