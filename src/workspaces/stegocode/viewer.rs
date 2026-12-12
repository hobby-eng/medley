//! Public library state. Never reads private carriers, passwords or operation reports.
mod commands;
mod export;
mod io;
mod session;
use super::{Cell, FolderRow, Main, PhotoRow};
use crate::files;
use io::{Counters, Event, Request};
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
struct Library {
    rows: Rc<VecModel<PhotoRow>>,
    preview_ready: bool,
    items: Vec<Item>,
    visible: Vec<usize>,
    folders: Vec<PathBuf>,
    selected: Option<PathBuf>,
    counters: Counters,
    requests: mpsc::Sender<Request>,
}
/// How many folders above the current one the tree shows.
const PARENTS_SHOWN: usize = 3;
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
        let query = ui.get_query().to_lowercase();
        self.visible = self
            .items
            .iter()
            .enumerate()
            .filter(|(_, item)| matches_query(item, &query))
            .map(|(i, _)| i)
            .collect();
        let sort = ui.get_browser_sort();
        self.visible.sort_by(|a, b| {
            let a = &self.items[*a];
            let b = &self.items[*b];
            let group = if ui.get_browser_group() == 1 {
                a.path.parent().cmp(&b.path.parent())
            } else {
                std::cmp::Ordering::Equal
            };
            let name = || a.row.name.to_lowercase().cmp(&b.row.name.to_lowercase());
            group.then_with(|| match sort {
                1 => a.date.cmp(&b.date).then_with(name),
                2 => a.size_bytes.cmp(&b.size_bytes).then_with(name),
                3 => a.row.format.cmp(&b.row.format).then_with(name),
                _ => name(),
            })
        });
        self.rows.set_vec(
            self.visible
                .iter()
                .map(|i| self.items[*i].row.clone())
                .collect::<Vec<_>>(),
        );
        ui.set_browser_rows(ModelRc::from(self.rows.clone()));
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
    fn show_folder(&mut self, ui: &Main, path: &std::path::Path, children: Vec<PathBuf>) {
        self.items.clear();
        self.refresh(ui);
        let mut parents: Vec<PathBuf> = path.ancestors().map(PathBuf::from).collect();
        parents.reverse();
        let skip = parents.len().saturating_sub(PARENTS_SHOWN + 1);
        self.folders = parents.split_off(skip);
        let depth = self.folders.len();
        self.folders.extend(children);
        let rows = self
            .folders
            .iter()
            .enumerate()
            .map(|(i, p)| FolderRow {
                name: files::label(p).into(),
                path: p.to_string_lossy().into_owned().into(),
                depth: i32::try_from(i.min(depth)).unwrap_or_default(),
                selected: p == path,
            })
            .collect::<Vec<_>>();
        ui.set_folders(ModelRc::new(VecModel::from(rows)));
        ui.set_browser_location(path.to_string_lossy().into_owned().into());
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
        item.row.status = thumb.date.clone().into();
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
            Event::Folder(g, path, children) if g == self.scan_id() => {
                self.show_folder(ui, &path, children);
            }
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
            Event::Listed(g, paths) if g == self.scan_id() => self.add_listed(ui, paths),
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
    /// Gives the selected file a new name on disk and in the list.
    fn rename(&mut self, ui: &Main, name: &str) -> Result<(), String> {
        let path = self.selected.clone().ok_or("Select a photo first.")?;
        let renamed = files::rename_file(&path, name)?;
        if let Some(item) = self.items.iter_mut().find(|i| i.path == path) {
            item.row.name = files::label(&renamed).into();
            item.path = renamed.clone();
        }
        self.selected = Some(renamed.clone());
        ui.set_browser_path(renamed.to_string_lossy().into_owned().into());
        self.refresh(ui);
        ui.set_browser_status(format!("Renamed to {}.", files::label(&renamed)).into());
        Ok(())
    }
}
/// Clears what was shown about the previous selection until the worker answers.
fn forget_selection(ui: &Main) {
    ui.set_browser_path("".into());
    ui.set_browser_facts(ModelRc::new(VecModel::<Cell>::default()));
    ui.set_clean_found(ModelRc::new(VecModel::default()));
    ui.set_clean_profile(false);
    ui.set_clean_orientation(false);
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
}
fn matches_query(item: &Item, query: &str) -> bool {
    item.row.name.to_lowercase().contains(query)
        || item.tags.iter().any(|t| t.to_lowercase().contains(query))
}

pub(super) fn wire(ui: &Main, paths: Vec<PathBuf>) -> Result<Timer, String> {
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
        folders: Vec::new(),
        selected: None,
        counters,
        requests,
    }));
    wire_browse(ui, &state);
    wire_files(ui, &state);
    commands::wire(ui, &state);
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
            s.send(&ui, Request::Pick(s.next_scan(), true));
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_browser_add(move || {
        if let Some(ui) = weak.upgrade() {
            let s = library.borrow();
            s.send(&ui, Request::Pick(s.scan_id(), false));
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_folder_select(move |i| {
        if let Some(ui) = weak.upgrade() {
            let s = library.borrow();
            if let Some(path) = usize::try_from(i)
                .ok()
                .and_then(|i| s.folders.get(i))
                .cloned()
            {
                s.send(&ui, Request::Folder(s.next_scan(), path));
            }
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
fn wire_files(ui: &Main, state: &Rc<RefCell<Library>>) {
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_copy_path(move || {
        let Some(ui) = weak.upgrade() else { return };
        let Some(path) = library.borrow().selected.clone() else {
            return;
        };
        let text = path.to_string_lossy().into_owned();
        // Slint 1.19 offers the clipboard through its pinned context API.
        match slint::private_unstable_api::ensure_context() {
            Ok(context) => {
                context
                    .platform()
                    .set_clipboard_text(&text, slint::platform::Clipboard::DefaultClipboard);
                ui.set_browser_status(
                    format!("Copied the path of {}.", files::label(&path)).into(),
                );
            }
            Err(error) => {
                ui.set_browser_status(format!("Cannot use the clipboard: {error}").into())
            }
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
        folders: Vec::new(),
        selected: None,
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
    library.event(ui, Event::Folder(1, "public-folder".into(), Vec::new()));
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
        assert!(matches_query(&item, "photo"));
        assert!(matches_query(&item, "travel"));
        assert!(!matches_query(&item, "beach"));
    }
}
