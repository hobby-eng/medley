//! Public library state. Never reads private carriers, passwords or operation reports.
mod export;
mod io;
use super::{FolderRow, Main, PhotoRow};
use crate::files;
use io::{Event, Request};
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
    pending: bool,
}
struct Library {
    rows: Rc<VecModel<PhotoRow>>,
    preview_ready: bool,
    items: Vec<Item>,
    visible: Vec<usize>,
    folders: Vec<PathBuf>,
    selected: Option<PathBuf>,
    scan: Arc<AtomicU64>,
    selection: Arc<AtomicU64>,
    requests: mpsc::Sender<Request>,
}
impl Library {
    fn send(&self, ui: &Main, request: Request) {
        if self.requests.send(request).is_err() {
            ui.set_browser_status("The image worker stopped.".into());
        }
    }
    fn scan_id(&self) -> u64 {
        self.scan.load(Ordering::Relaxed)
    }
    fn selection_id(&self) -> u64 {
        self.selection.load(Ordering::Relaxed)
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
        let id = self.selection.fetch_add(1, Ordering::Relaxed) + 1;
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
        if let Some(path) = &self.selected {
            ui.set_browser_status(path.to_string_lossy().into_owned().into());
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
        self.visible.sort_by(|a, b| {
            let a = &self.items[*a];
            let b = &self.items[*b];
            let group = if ui.get_browser_group() == 1 {
                a.path.parent().cmp(&b.path.parent())
            } else {
                std::cmp::Ordering::Equal
            };
            group.then_with(|| match ui.get_browser_sort() {
                1 => a.size_bytes.cmp(&b.size_bytes),
                2 => a
                    .row
                    .format
                    .cmp(&b.row.format)
                    .then_with(|| a.row.name.cmp(&b.row.name)),
                _ => a.row.name.cmp(&b.row.name),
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
        tags.sort();
        tags.dedup();
        ui.set_tags(super::names(tags.into_iter()));
        self.details(ui);
    }
    fn event(&mut self, ui: &Main, event: Event) {
        match event {
            Event::Folder(g, path, children) if g == self.scan_id() => {
                self.items.clear();
                self.refresh(ui);
                self.folders = path.ancestors().map(PathBuf::from).collect();
                self.folders.reverse();
                let parent_count = self.folders.len();
                self.folders.extend(children);
                let rows = self
                    .folders
                    .iter()
                    .enumerate()
                    .map(|(i, p)| FolderRow {
                        name: files::label(p).into(),
                        path: p.to_string_lossy().into_owned().into(),
                        depth: i.min(parent_count).saturating_sub(1).min(4) as i32,
                        selected: *p == path,
                    })
                    .collect::<Vec<_>>();
                ui.set_folders(ModelRc::new(VecModel::from(rows)));
                ui.set_browser_location(path.to_string_lossy().into_owned().into());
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
            Event::Listed(g, paths) if g == self.scan_id() => {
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
                        pending: true,
                    });
                }
                self.refresh(ui);
            }
            Event::Photo(g, path, dims, size, format, pixels, size_bytes)
                if g == self.scan_id() =>
            {
                let Some(index) = self.items.iter().position(|item| item.path == path) else {
                    return;
                };
                let item = &mut self.items[index];
                item.row.thumb = Image::from_rgba8(pixels);
                item.row.dims = dims.into();
                item.row.size = size.into();
                item.row.format = format.into();
                item.size_bytes = size_bytes;
                item.pending = false;
                if self.selected.as_ref() == Some(&path) && !self.preview_ready {
                    ui.set_browser_preview(item.row.thumb.clone());
                }
                if ui.get_browser_sort() == 1 {
                    self.refresh(ui);
                } else if let Some(visible) = self.visible.iter().position(|i| *i == index) {
                    self.rows.set_row_data(visible, item.row.clone());
                }
            }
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
            Event::Native(g, native) if g == self.selection_id() => {
                ui.set_browser_native_preview(native);
            }
            Event::Details(g, structure) if g == self.selection_id() => {
                if let Some(item) = self
                    .items
                    .iter_mut()
                    .find(|i| Some(&i.path) == self.selected.as_ref())
                {
                    item.structure = structure;
                }
                self.details(ui);
            }
            Event::Preview(g, pixels, original) if g == self.selection_id() => {
                let image = Image::from_rgba8(pixels);
                if original {
                    self.preview_ready = true;
                    ui.set_browser_preview(image.clone());
                }
                ui.set_edit_preview(image);
            }
            Event::Message(message) => ui.set_browser_status(message.into()),
            _ => {}
        }
    }
}
fn matches_query(item: &Item, query: &str) -> bool {
    item.row.name.to_lowercase().contains(query)
        || item.tags.iter().any(|t| t.to_lowercase().contains(query))
}

pub(super) fn wire(ui: &Main, paths: Vec<PathBuf>) -> Result<Timer, String> {
    let (events, incoming) = mpsc::channel();
    let scan = Arc::new(AtomicU64::new(1));
    let selection = Arc::new(AtomicU64::new(0));
    let requests = io::start(events, scan.clone(), selection.clone()).map_err(|e| e.to_string())?;
    let state = Rc::new(RefCell::new(Library {
        rows: Rc::new(VecModel::default()),
        preview_ready: false,
        items: Vec::new(),
        visible: Vec::new(),
        folders: Vec::new(),
        selected: None,
        scan,
        selection,
        requests,
    }));
    wire_browse(ui, &state);
    wire_edit(ui, &state);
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
                let generation = s.scan.fetch_add(1, Ordering::Relaxed) + 1;
                Request::Folder(generation, path)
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
            let g = s.scan.fetch_add(1, Ordering::Relaxed) + 1;
            s.send(&ui, Request::Pick(g, true));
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
            let mut s = library.borrow_mut();
            if i < 0 {
                ui.set_query("".into());
                s.refresh(&ui);
                return;
            }
            if let Some(path) = usize::try_from(i)
                .ok()
                .and_then(|i| s.folders.get(i))
                .cloned()
            {
                let g = s.scan.fetch_add(1, Ordering::Relaxed) + 1;
                s.send(&ui, Request::Folder(g, path));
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
fn wire_edit(ui: &Main, state: &Rc<RefCell<Library>>) {
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_edit_change(move |tool, value| {
        if let Some(ui) = weak.upgrade() {
            let s = library.borrow();
            s.send(&ui, Request::Edit(s.selection_id(), tool, value));
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_edit_reset(move || {
        if let Some(ui) = weak.upgrade() {
            let s = library.borrow();
            if let Some(path) = &s.selected {
                s.send(&ui, Request::Select(s.selection_id(), path.clone()));
            }
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_edit_save(move || {
        if let Some(ui) = weak.upgrade() {
            let s = library.borrow();
            s.send(
                &ui,
                Request::Save(
                    s.selection_id(),
                    ui.get_export_mode(),
                    ui.get_export_value(),
                ),
            );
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
            pending: false,
        }],
        visible: vec![0],
        folders: Vec::new(),
        selected: None,
        scan: Arc::new(AtomicU64::new(1)),
        selection: Arc::new(AtomicU64::new(0)),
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
        Event::Photo(
            1,
            "new.jpg".into(),
            "4 × 3".into(),
            "1 KiB".into(),
            "JPEG".into(),
            slint::SharedPixelBuffer::new(4, 3),
            1024,
        ),
    );
    assert_eq!(ui.get_browser_rows(), model);
    assert_eq!(ui.get_browser_preview().size().width, 4);
    library.event(
        ui,
        Event::Failed(1, "broken.png".into(), "Invalid public fixture".into()),
    );
    assert_eq!(library.items[1].row.dims.as_str(), "Unavailable");
    library.event(
        ui,
        Event::Photo(
            0,
            "new.jpg".into(),
            "stale".into(),
            "".into(),
            "".into(),
            slint::SharedPixelBuffer::new(1, 1),
            0,
        ),
    );
    assert_eq!(library.items[0].row.dims.as_str(), "4 × 3");
    check_interrupted_listing(ui, library, receive);
}

#[cfg(test)]
fn check_interrupted_listing(ui: &Main, library: &mut Library, receive: &mpsc::Receiver<Request>) {
    library.event(ui, Event::Listed(1, vec!["pending.jpg".into()]));
    library.scan.store(2, Ordering::Relaxed);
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
            pending: false,
        };
        assert!(matches_query(&item, "photo"));
        assert!(matches_query(&item, "travel"));
        assert!(!matches_query(&item, "beach"));
    }
}
