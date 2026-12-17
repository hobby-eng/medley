//! Commands that hand a photo to the desktop, tag photos or rename files: open with another
//! program, show in the file manager, add and remove tags, and rename the selection or the whole
//! list by a pattern.
use super::{Library, Main};
use crate::files::{self, batch};
use crate::platform::{self, App, desktop};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use std::{cell::RefCell, collections::HashMap, path::PathBuf, rc::Rc};

/// The programs offered for the selected photo, and those already looked up per type.
#[derive(Default)]
pub(super) struct Programs {
    current: Vec<App>,
    by_type: HashMap<&'static str, Vec<App>>,
}

impl Library {
    /// Lists the programs for the selected photo's type; each type is asked once.
    pub(super) fn update_programs(&mut self, ui: &Main) {
        let mime = self.selected.as_deref().and_then(platform::mime);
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

    /// Most tags of one photo.
    const MAX_TAGS: usize = 32;
    /// The longest text of tags typed at once, in bytes.
    const MAX_TAGS_TEXT: usize = 4096;

    /// Session tags typed with commas between them. Several selected photos each get the tags
    /// they lack; one photo gets exactly these tags.
    fn tag(&mut self, ui: &Main, text: &str) {
        if text.len() > Self::MAX_TAGS_TEXT {
            let limit = Self::MAX_TAGS_TEXT;
            ui.set_browser_status(format!("Tags are limited to {limit} bytes.").into());
            return;
        }
        let typed: Vec<String> = text
            .split(',')
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .take(Self::MAX_TAGS)
            .map(str::to_owned)
            .collect();
        if self.has_selection() {
            for item in self.marked() {
                let tags = &mut self.items[item].tags;
                for tag in &typed {
                    if !tags.contains(tag) && tags.len() < Self::MAX_TAGS {
                        tags.push(tag.clone());
                    }
                }
            }
        } else if let Some(item) = self.selected.clone().and_then(|p| self.items.get_mut(&p)) {
            item.tags = typed;
        }
        self.refresh(ui);
    }

    /// Takes every tag off the selected photos, else off the current photo.
    fn untag(&mut self, ui: &Main) {
        let mut untagged = 0;
        for path in self.targets() {
            if let Some(item) = self.items.get_mut(&path)
                && !item.tags.is_empty()
            {
                item.tags.clear();
                untagged += 1;
            }
        }
        self.refresh(ui);
        ui.set_browser_status(
            match untagged {
                0 => "The photo has no tags to remove.".to_owned(),
                1 => "Removed the tags of 1 photo.".to_owned(),
                n => format!("Removed the tags of {n} photos."),
            }
            .into(),
        );
    }

    /// The paths and dates of the photos a batch rename acts on: the selection, else the shown
    /// photos, in the order shown.
    fn batch_photos(&self) -> Vec<(PathBuf, String)> {
        self.batch_items()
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
        let shown = self.batch_photos();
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
        let before = self.selected.clone();
        // The pairs hold at once: in a swap, one photo takes the name another one leaves.
        self.items.rename_all(&done);
        self.follow_renames(&done);
        let relink = self.relink_albums(ui, &done);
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
        self.reinspect(ui, before.as_deref(), &done);
        let changed = done.len();
        let summary = format!(
            "Renamed {changed} {}.",
            if changed == 1 { "photo" } else { "photos" }
        );
        let mut message = summary;
        for part in [problem.map(|p| format!("Stopped: {p}")), relink]
            .into_iter()
            .flatten()
        {
            message.push(' ');
            message.push_str(&part);
        }
        ui.set_browser_status(message.into());
    }
}

pub(super) fn wire(ui: &Main, state: &Rc<RefCell<Library>>) {
    let (weak, library) = (ui.as_weak(), state.clone());
    // Opens the selected photo in a program the desktop offers for its type.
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
        if let Some(path) = library.borrow().selected.as_ref() {
            let status = match desktop::show_in_folder(path) {
                Ok(()) => format!("Showing {} in its folder.", crate::files::label(path)),
                Err(error) => error,
            };
            ui.set_browser_status(status.into());
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_remove_tags(move || {
        if let Some(ui) = weak.upgrade() {
            library.borrow_mut().untag(&ui);
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_tags_save(move |text| {
        if let Some(ui) = weak.upgrade() {
            library.borrow_mut().tag(&ui, &text);
        }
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
