//! The windows that tell about the selected photo: Properties shows the facts the image worker
//! gathered, and a click on a value copies it.
use super::{
    Info, Library, Main, PropertyRow, Request,
    io::properties::{FILE, IMAGE, Line},
};
use slint::{ComponentHandle, Model, ModelRc, VecModel};
use std::{
    path::{Path, PathBuf},
    sync::atomic::Ordering,
};

impl Library {
    /// Inspects the selected photo again when a rename or a move in `done` gave it a new path, so
    /// that Properties and the details panel describe the file where it is now. `before` is the
    /// path it had; another photo selected meanwhile was inspected when it was selected.
    pub(super) fn reinspect(
        &mut self,
        ui: &Main,
        before: Option<&Path>,
        done: &[(PathBuf, PathBuf)],
    ) {
        let Some(path) = self.selected.clone() else {
            return;
        };
        if !done
            .iter()
            .any(|(from, to)| Some(from.as_path()) == before && *to == path)
        {
            return;
        }
        forget(ui);
        self.forget_subject(ui);
        let id = self.counters.selection.fetch_add(1, Ordering::Relaxed) + 1;
        self.send(ui, Request::Select(id, path));
    }
}

/// The tab of a photo's structure, shown as text.
const STRUCTURE: &str = "Structure";

/// Shows the facts of the newly inspected photo; the tab open stays open where it has one of
/// the same name.
pub(super) fn show(ui: &Main, lines: Vec<Line>) {
    let mut tabs: Vec<&str> = Vec::new();
    for line in &lines {
        if !tabs.contains(&line.tab) {
            tabs.push(line.tab);
        }
    }
    if tabs.contains(&IMAGE) {
        tabs.push(STRUCTURE);
    }
    let info = ui.global::<Info>();
    // While a photo is read there are no tabs, so the one open is kept by name.
    let open = info.get_open();
    let at = tabs.iter().position(|tab| open == *tab).unwrap_or(0);
    let rows: Vec<PropertyRow> = lines
        .into_iter()
        .map(|line| PropertyRow {
            tab: line.tab.into(),
            heading: line.heading,
            label: line.label.into(),
            value: line.value.into(),
        })
        .collect();
    info.set_tabs(super::super::names(tabs.into_iter().map(str::to_owned)));
    info.set_tab(i32::try_from(at).unwrap_or(0));
    info.set_rows(ModelRc::new(VecModel::from(rows)));
    filter(ui);
}

/// Fills the list with the rows of the open tab that hold what is typed in Find, in their
/// names or their values, each group's heading before those found of it.
fn filter(ui: &Main) {
    let info = ui.global::<Info>();
    let tabs = info.get_tabs();
    let Some(tab) = usize::try_from(info.get_tab())
        .ok()
        .and_then(|at| tabs.row_data(at))
    else {
        info.set_shown(ModelRc::default());
        return;
    };
    let find = info.get_find().trim().to_lowercase();
    let mut shown: Vec<PropertyRow> = Vec::new();
    let mut heading = None;
    for row in info.get_rows().iter().filter(|row| row.tab == tab) {
        if row.heading {
            // The tab's own name says it already.
            heading = (row.label != tab).then_some(row);
        } else if find.is_empty()
            || row.label.to_lowercase().contains(&find)
            || row.value.to_lowercase().contains(&find)
        {
            shown.extend(heading.take());
            shown.push(row);
        }
    }
    info.set_open(tab);
    info.set_shown(ModelRc::new(VecModel::from(shown)));
}

/// Adds the file's SHA-256 at the end of the File section of Properties, once.
pub(super) fn add_hash(ui: &Main, hash: String) {
    let info = ui.global::<Info>();
    let mut rows: Vec<PropertyRow> = info.get_rows().iter().collect();
    if rows.is_empty()
        || rows
            .iter()
            .any(|row| row.tab == FILE && row.label == "SHA-256")
    {
        return;
    }
    // The File tab's rows come first.
    let end = rows
        .iter()
        .position(|row| row.tab != FILE)
        .unwrap_or(rows.len());
    rows.insert(
        end,
        PropertyRow {
            tab: FILE.into(),
            heading: false,
            label: "SHA-256".into(),
            value: hash.into(),
        },
    );
    info.set_rows(ModelRc::new(VecModel::from(rows)));
    if info.get_open() == FILE {
        filter(ui);
    }
}

/// Clears the facts of the photo that was selected until the new one is inspected.
pub(super) fn forget(ui: &Main) {
    let info = ui.global::<Info>();
    info.set_rows(ModelRc::default());
    info.set_shown(ModelRc::default());
    info.set_tabs(ModelRc::default());
}

/// The tabs and Find of Properties, and the copying of a value.
pub(super) fn wire(ui: &Main) {
    let weak = ui.as_weak();
    ui.global::<Info>().on_filter(move || {
        if let Some(ui) = weak.upgrade() {
            filter(&ui);
        }
    });
    let weak = ui.as_weak();
    ui.global::<Info>().on_copy(move |value| {
        weak.upgrade()
            .is_some_and(|ui| super::copy_text(&ui, &value, "Copied to the clipboard."))
    });
}
