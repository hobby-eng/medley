//! Commands that hand a photo to the desktop or rename files: open with another program, show
//! in the file manager, remove tags, and rename the whole list by a pattern.
use super::{Library, Main};
use crate::files::{self, batch, desktop};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use std::{cell::RefCell, collections::HashMap, path::PathBuf, rc::Rc};

/// The programs offered for the selected photo, and those already looked up per type.
#[derive(Default)]
pub(super) struct Programs {
    current: Vec<desktop::App>,
    by_type: HashMap<&'static str, Vec<desktop::App>>,
}

impl Library {
    /// Lists the programs for the selected photo's type; each type is asked once.
    pub(super) fn update_programs(&mut self, ui: &Main) {
        let mime = self.selected.as_deref().and_then(desktop::mime);
        let apps = match mime {
            Some(mime) => self
                .programs
                .by_type
                .entry(mime)
                .or_insert_with(|| desktop::apps_for(mime))
                .clone(),
            None => Vec::new(),
        };
        let names = apps
            .iter()
            .map(|a| SharedString::from(a.name.as_str()))
            .collect::<Vec<_>>();
        ui.set_open_with_apps(ModelRc::new(VecModel::from(names)));
        self.programs.current = apps;
    }

    /// The paths and dates of the shown photos, in the order shown.
    fn shown(&self) -> Vec<(PathBuf, String)> {
        self.visible
            .iter()
            .map(|i| {
                (
                    self.items[*i].path().to_path_buf(),
                    self.items[*i].date.clone(),
                )
            })
            .collect()
    }

    /// The rename plan for the pattern in the dialog.
    fn rename_plan(&self, ui: &Main) -> Result<Vec<(PathBuf, PathBuf)>, String> {
        let shown = self.shown();
        let photos = shown
            .iter()
            .map(|(path, date)| batch::Photo { path, date })
            .collect::<Vec<_>>();
        let template = ui.get_rename_template();
        let pattern = batch::Pattern {
            template: template.as_str(),
            start: u32::try_from(ui.get_rename_start()).unwrap_or(1),
            digits: usize::try_from(ui.get_rename_digits()).unwrap_or(1),
        };
        batch::plan(&photos, &pattern)
    }

    /// Shows the first new names, or why the pattern cannot be used.
    fn preview_rename(&self, ui: &Main) {
        let (lines, problem) = match self.rename_plan(ui) {
            Ok(plan) => (
                plan.iter()
                    .take(40)
                    .map(|(from, to)| format!("{}  →  {}", files::label(from), files::label(to)))
                    .collect::<Vec<_>>(),
                String::new(),
            ),
            Err(problem) => (Vec::new(), problem),
        };
        ui.set_rename_lines(super::super::names(lines.into_iter()));
        ui.set_rename_problem(problem.into());
    }

    /// Renames every shown photo by the pattern and updates the list.
    fn rename_all(&mut self, ui: &Main) {
        let plan = match self.rename_plan(ui) {
            Ok(plan) => plan,
            Err(problem) => {
                ui.set_browser_status(problem.into());
                return;
            }
        };
        let (done, problem) = match batch::apply(&plan) {
            Ok(done) => (done, None),
            Err((done, problem)) => (done, Some(problem)),
        };
        // The pairs hold at once: in a swap, one photo takes the name another one leaves.
        self.items.rename_all(&done);
        let moved: HashMap<&PathBuf, &PathBuf> = done.iter().map(|(from, to)| (from, to)).collect();
        let renamed: Vec<PathBuf> = done.iter().map(|(_, to)| to.clone()).collect();
        self.relist_unknown(&renamed);
        for set in self.duplicates.iter_mut().flatten() {
            for entry in set.iter_mut() {
                if let Some(to) = moved.get(entry) {
                    *entry = (*to).clone();
                }
            }
        }
        if let Some(to) = self.selected.as_ref().and_then(|from| moved.get(from)) {
            let to = (*to).clone();
            ui.set_browser_path(to.to_string_lossy().into_owned().into());
            self.selected = Some(to);
        }
        self.refresh(ui);
        let changed = done.len();
        let summary = format!(
            "Renamed {changed} {}.",
            if changed == 1 { "photo" } else { "photos" }
        );
        ui.set_browser_status(
            match problem {
                Some(problem) => format!("{summary} Stopped: {problem}"),
                None => summary,
            }
            .into(),
        );
    }
}

pub(super) fn wire(ui: &Main, state: &Rc<RefCell<Library>>) {
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_open_app(move |index| {
        let Some(ui) = weak.upgrade() else { return };
        let s = library.borrow();
        let app = usize::try_from(index)
            .ok()
            .and_then(|i| s.programs.current.get(i));
        if let (Some(app), Some(path)) = (app, s.selected.as_ref()) {
            let message = match desktop::launch(app, path) {
                Ok(()) => format!("Opened {} in {}.", files::label(path), app.name),
                Err(error) => error,
            };
            ui.set_browser_status(message.into());
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_show_in_folder(move || {
        let Some(ui) = weak.upgrade() else { return };
        if let Some(path) = library.borrow().selected.as_ref()
            && let Err(error) = desktop::show_in_folder(path)
        {
            ui.set_browser_status(error.into());
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_remove_tags(move || {
        let Some(ui) = weak.upgrade() else { return };
        let mut s = library.borrow_mut();
        let path = s.selected.clone();
        if let Some(item) = path.and_then(|path| s.items.get_mut(&path)) {
            item.tags.clear();
        }
        s.refresh(&ui);
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_rename_preview(move || {
        if let Some(ui) = weak.upgrade() {
            library.borrow().preview_rename(&ui);
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_rename_all(move || {
        if let Some(ui) = weak.upgrade() {
            library.borrow_mut().rename_all(&ui);
        }
    });
}
