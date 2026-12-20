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
    const MAX_TAGS: usize = crate::media::xmp::MAX_TAGS;
    /// The longest text of tags typed at once, in bytes.
    const MAX_TAGS_TEXT: usize = 4096;

    /// Tags typed with commas between them, and for one photo a caption. Several selected photos
    /// each get the tags they lack; one photo gets exactly these tags and this caption. They are
    /// kept beside each photo in its sidecar: the worker makes each change against what the
    /// sidecar holds then and reports what it holds afterwards, which the list then shows.
    fn tag(&mut self, ui: &Main, text: &str, caption: &str) {
        if text.len() > Self::MAX_TAGS_TEXT {
            let limit = Self::MAX_TAGS_TEXT;
            ui.set_browser_status(format!("Tags are limited to {limit} bytes.").into());
            return;
        }
        let typed: Vec<String> = crate::media::xmp::split_tags(text)
            .into_iter()
            .take(Self::MAX_TAGS)
            .collect();
        let mut changes = Vec::new();
        if self.has_selection() {
            if typed.is_empty() {
                return;
            }
            for item in self.marked() {
                let entry = &mut self.items[item];
                for tag in &typed {
                    if !entry.tags.contains(tag) && entry.tags.len() < Self::MAX_TAGS {
                        entry.tags.push(tag.clone());
                    }
                }
                changes.push((
                    entry.path().to_owned(),
                    crate::media::xmp::Change::Add(typed.clone()),
                ));
            }
        } else if let Some(item) = self.selected.clone().and_then(|p| self.items.get_mut(&p)) {
            // The dialog showed what the sidecar holds only once it was read.
            if !item.known {
                ui.set_browser_status(
                    "The photo's tags are still being read; try again in a moment.".into(),
                );
                return;
            }
            let caption: String = caption
                .trim()
                .chars()
                .take(crate::media::xmp::MAX_CAPTION)
                .collect();
            if item.tags != typed || item.caption != caption {
                item.tags = typed.clone();
                item.caption = caption.clone();
                changes.push((
                    item.path().to_owned(),
                    crate::media::xmp::Change::Set(crate::media::xmp::Labels {
                        tags: typed,
                        caption,
                        ..Default::default()
                    }),
                ));
            }
        }
        self.keep_labels(ui, changes);
        self.refresh(ui);
    }

    /// Edit metadata's changed fields, kept beside the photo in its sidecar.
    pub(super) fn keep_meta(
        &mut self,
        ui: &Main,
        photo: PathBuf,
        labels: crate::media::xmp::Labels,
        which: crate::media::xmp::Which,
    ) {
        if which == crate::media::xmp::Which::default() {
            ui.set_browser_status(
                "Nothing kept beside the photo changed; a place lives in the photo's camera data, \
                 so Save a copy writes it."
                    .into(),
            );
            return;
        }
        self.keep_labels(
            ui,
            vec![(photo, crate::media::xmp::Change::Meta(labels, which))],
        );
    }

    /// Sends the changes to the worker; until it reports, these photos are not renamed.
    fn keep_labels(&mut self, ui: &Main, changes: Vec<(PathBuf, crate::media::xmp::Change)>) {
        if changes.is_empty() {
            return;
        }
        for (path, _) in &changes {
            *self.labelling.entry(path.clone()).or_default() += 1;
        }
        self.send(ui, super::Request::WriteLabels(changes));
    }

    /// What the sidecars hold after a change: the list shows it, whatever was typed, and facts
    /// read before it no longer replace it.
    pub(super) fn labelled(&mut self, ui: &Main, labels: Vec<super::io::Labelled>, message: &str) {
        for done in labels {
            if let Some(count) = self.labelling.get_mut(&done.photo) {
                *count = count.saturating_sub(1);
                if *count == 0 {
                    self.labelling.remove(&done.photo);
                }
            }
            if let Some(item) = self.items.get_mut(&done.photo) {
                // A sidecar not looked at (StegoCode was open) leaves the facts to say what it
                // holds.
                if let Some(now) = done.now {
                    item.tags = now.tags;
                    item.caption = now.caption;
                    item.labels_settled = true;
                }
                item.foreign |= done.foreign;
            }
        }
        self.refresh(ui);
        ui.set_browser_status(message.into());
    }

    /// Whether any of these photos waits for its tags to be written.
    pub(super) fn still_labelling(&self, paths: impl IntoIterator<Item = PathBuf>) -> bool {
        paths
            .into_iter()
            .any(|path| self.labelling.contains_key(&path))
    }

    /// Takes every tag off the selected photos, else off the current photo; the caption stays.
    fn untag(&mut self, ui: &Main) {
        let mut changes = Vec::new();
        for path in self.targets() {
            if let Some(item) = self.items.get_mut(&path)
                && !item.tags.is_empty()
            {
                item.tags.clear();
                changes.push((path, crate::media::xmp::Change::ClearTags));
            }
        }
        let untagged = changes.len();
        self.keep_labels(ui, changes);
        self.refresh(ui);
        if untagged == 0 {
            ui.set_browser_status("The photo has no tags to remove.".into());
        }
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
        let (find, with) = (ui.get_rename_find(), ui.get_rename_with());
        let pattern = batch::Pattern {
            template: template.as_str(),
            start: u32::try_from(ui.get_rename_start()).unwrap_or(1),
            digits: usize::try_from(ui.get_rename_digits()).unwrap_or(1),
            find: batch::Find {
                text: find.as_str(),
                with: with.as_str(),
                regex: ui.get_rename_regex(),
                case: ui.get_rename_case(),
            },
            letters: match ui.get_rename_letters() {
                1 => batch::Letters::Small,
                2 => batch::Letters::Capital,
                _ => batch::Letters::AsTheyAre,
            },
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
        if self.still_labelling(plan.iter().map(|(from, _)| from.clone())) {
            ui.set_browser_status(
                "Tags are still being written beside these photos; try again in a moment.".into(),
            );
            return;
        }
        let (done, problem) = match batch::apply(&plan) {
            Ok(done) => (done, None),
            Err((done, problem)) => (done, Some(problem)),
        };
        let stayed = crate::files::follow_sidecars(&done);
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
        for part in [problem.map(|p| format!("Stopped: {p}")), relink, stayed]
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
    ui.on_tags_save(move |text, caption| {
        if let Some(ui) = weak.upgrade() {
            library.borrow_mut().tag(&ui, &text, &caption);
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_rename_preview(move || {
        if let Some(ui) = weak.upgrade() {
            library.borrow().preview_rename(&ui);
        }
    });
    // A ready rule fills Find and Replace with as a regular expression, to use or change.
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_rename_rule(move |place| {
        let Some(ui) = weak.upgrade() else { return };
        let Some((_, find, with, case)) = usize::try_from(place)
            .ok()
            .and_then(|at| at.checked_sub(1))
            .and_then(|at| batch::RULES.get(at))
        else {
            return;
        };
        ui.set_rename_find((*find).into());
        ui.set_rename_with((*with).into());
        ui.set_rename_regex(true);
        ui.set_rename_case(*case);
        library.borrow().preview_rename(&ui);
    });
    let names: Vec<slint::SharedString> = std::iter::once("Choose a ready rule…")
        .chain(batch::RULES.iter().map(|(name, ..)| *name))
        .map(Into::into)
        .collect();
    ui.set_rename_rules(slint::ModelRc::new(slint::VecModel::from(names)));
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_rename_all(move || {
        if let Some(ui) = weak.upgrade() {
            library.borrow_mut().rename_all(&ui);
        }
    });
}
