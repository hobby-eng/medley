//! The windows that tell about the selected photo: Properties shows the facts the image worker
//! gathered, and a click on a value copies it.
use super::{Info, Library, Main, PropertyRow, Request, io::properties::Line};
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
        let id = self.counters.selection.fetch_add(1, Ordering::Relaxed) + 1;
        self.send(ui, Request::Select(id, path));
    }
}

/// Shows the facts of the newly inspected photo.
pub(super) fn show(ui: &Main, lines: Vec<Line>) {
    let rows: Vec<PropertyRow> = lines
        .into_iter()
        .map(|line| PropertyRow {
            heading: line.heading,
            label: line.label.into(),
            value: line.value.into(),
        })
        .collect();
    ui.global::<Info>()
        .set_rows(ModelRc::new(VecModel::from(rows)));
}

/// Adds the file's SHA-256 at the end of the File section of Properties, once.
pub(super) fn add_hash(ui: &Main, hash: String) {
    let info = ui.global::<Info>();
    let mut rows: Vec<PropertyRow> = info.get_rows().iter().collect();
    if rows.is_empty() || rows.iter().any(|row| row.label == "SHA-256") {
        return;
    }
    // The File section runs from its heading to the next heading.
    let end = rows
        .iter()
        .skip(1)
        .position(|row| row.heading)
        .map_or(rows.len(), |at| at + 1);
    rows.insert(
        end,
        PropertyRow {
            heading: false,
            label: "SHA-256".into(),
            value: hash.into(),
        },
    );
    info.set_rows(ModelRc::new(VecModel::from(rows)));
}

/// Clears the facts of the photo that was selected until the new one is inspected.
pub(super) fn forget(ui: &Main) {
    ui.global::<Info>()
        .set_rows(ModelRc::new(VecModel::<PropertyRow>::default()));
}

/// Copies a value of Properties to the clipboard.
pub(super) fn wire(ui: &Main) {
    let weak = ui.as_weak();
    ui.global::<Info>().on_copy(move |value| {
        weak.upgrade()
            .is_some_and(|ui| super::copy_text(&ui, &value, "Copied to the clipboard."))
    });
}
