//! Tools → Batch actions: many photos through one chain of steps, in the window's own workspace.
//! What the steps are and do is `media::batch`'s; here are the photos, the step chosen, the
//! presets and what the window shows of them. The preview has a thread of its own (`preview`),
//! and so has the saving (`writing`), which goes on when the window is left.
use super::{Library, Main, io::thumbnails, jobs::Job};
use crate::files;
use crate::media::batch::{
    Act, Chain, KINDS, MOST_STEPS, Value, What, kind,
    presets::{self, Preset},
    shown,
};
use crate::workspaces::viewer::{Batch, BatchField, BatchStep};
use slint::{ComponentHandle, Image, Model, ModelRc, SharedString, VecModel};
use std::{cell::RefCell, collections::HashMap, path::PathBuf, rc::Rc};

mod kept;
mod preview;
mod writing;

use preview::{Preview, Want};
use writing::{Item, Named, Work};

/// The workspace the batch takes, as ui/app.slint numbers it.
const WORKSPACE: i32 = 5;

/// A photo of the batch.
struct Photo {
    path: PathBuf,
    date: String,
    pixels: u64,
    skipped: bool,
    /// Its own steps, where it does not go through everyone's.
    own: Option<Vec<Act>>,
}

/// The batch open in the window.
struct Open {
    photos: Vec<Photo>,
    /// The photo that shows.
    at: usize,
    chain: Chain,
    /// The step whose settings show; the one after the last is the files'.
    chosen: usize,
    /// Nothing was changed since it was saved.
    saved: bool,
    preview: Preview,
    steps: Rc<VecModel<BatchStep>>,
    fields: Rc<VecModel<BatchField>>,
}

/// The batch and what stays of it when it closes.
#[derive(Default)]
pub(super) struct Batching {
    open: Option<Open>,
    /// The steps of the last time, which Combine steps… starts with.
    last: Option<Chain>,
    /// The photos skipped then, and those with steps of their own, unless it was saved.
    apart: HashMap<PathBuf, (bool, Option<Vec<Act>>)>,
    /// `None` where the file of presets does not read, which is then left as it is.
    presets: Option<Vec<Preset>>,
    job: Rc<Job>,
}

impl Open {
    /// The steps the photo that shows goes through.
    fn acts(&self) -> &[Act] {
        self.photos[self.at]
            .own
            .as_ref()
            .unwrap_or(&self.chain.acts)
    }

    fn acts_mut(&mut self) -> &mut Vec<Act> {
        match &mut self.photos[self.at].own {
            Some(own) => own,
            None => &mut self.chain.acts,
        }
    }

    fn act(&self) -> &Act {
        self.acts().get(self.chosen).unwrap_or(&self.chain.output)
    }

    /// Changes the step whose settings show.
    fn act_mut(&mut self) -> &mut Act {
        let chosen = self.chosen;
        if chosen < self.acts().len() {
            &mut self.acts_mut()[chosen]
        } else {
            &mut self.chain.output
        }
    }

    /// Keeps the row of the step called `before` chosen once the photo goes through other steps:
    /// the files' stays theirs, and where there is no such step the files' is chosen, which
    /// Delete leaves alone.
    fn follow(&mut self, before: &str) {
        if self.act().kind.name != before {
            let there = self.acts().iter().position(|act| act.kind.name == before);
            self.chosen = there.unwrap_or(self.acts().len());
        }
    }

    /// The photo at `at` as its new file is named.
    fn named(&self, at: usize) -> Named {
        let photo = &self.photos[at];
        Named {
            path: photo.path.clone(),
            date: photo.date.clone(),
            before: self.photos[..at].iter().filter(|p| !p.skipped).count(),
        }
    }

    fn want(&self) -> Want {
        Want {
            photo: self.named(self.at),
            chain: Chain {
                acts: self.acts().to_vec(),
                output: self.chain.output.clone(),
            },
        }
    }

    fn ask(&mut self) {
        let want = self.want();
        self.preview.ask(want);
    }

    /// The steps in the window, the files' last.
    fn show_steps(&self, ui: &Main) {
        let rows: Vec<_> = self
            .acts()
            .iter()
            .chain([&self.chain.output])
            .map(|act| BatchStep {
                title: act.kind.title.into(),
                says: act.says().into(),
                on: act.on,
            })
            .collect();
        if rows.len() == self.steps.row_count() {
            for (at, row) in rows.into_iter().enumerate() {
                if self.steps.row_data(at).as_ref() != Some(&row) {
                    self.steps.set_row_data(at, row);
                }
            }
        } else {
            self.steps.set_vec(rows);
        }
        let batch = ui.global::<Batch>();
        batch.set_chosen(i32::try_from(self.chosen).unwrap_or(0));
        batch.set_over_offered(may_go_over(&self.chain.output));
    }

    /// The settings of the step chosen; `fresh` where they are another step's, or were set by
    /// something else than their own fields, which else keep what is typed in them.
    fn show_fields(&self, ui: &Main, fresh: bool) {
        let act = self.act();
        let rows = act
            .kind
            .fields
            .iter()
            .enumerate()
            .filter(|(_, field)| (field.shown)(act))
            .filter_map(|(place, _)| field_row(act, place));
        if fresh {
            self.fields.set_vec(rows.collect::<Vec<_>>());
        } else {
            // Only the rows that come and go: the others keep the keyboard.
            let rows: Vec<_> = rows.collect();
            for (at, row) in rows.iter().enumerate() {
                while self
                    .fields
                    .row_data(at)
                    .is_some_and(|there| there.place < row.place)
                {
                    self.fields.remove(at);
                }
                if self
                    .fields
                    .row_data(at)
                    .is_none_or(|there| there.place != row.place)
                {
                    self.fields.insert(at, row.clone());
                }
            }
            while self.fields.row_count() > rows.len() {
                self.fields.remove(rows.len());
            }
        }
        show_model(ui, act);
    }

    fn show_photo(&self, ui: &Main) {
        let batch = ui.global::<Batch>();
        let photo = &self.photos[self.at];
        batch.set_name(files::label(&photo.path).into());
        batch.set_at(i32::try_from(self.at).unwrap_or(i32::MAX));
        batch.set_skipped(photo.skipped);
        batch.set_own(photo.own.is_some());
        let own = self.photos.iter().filter(|p| p.own.is_some()).count();
        let going = self.going();
        batch.set_going(i32::try_from(going).unwrap_or(i32::MAX));
        let mut line = match self.photos.len() {
            1 => "1 photo".to_owned(),
            many => format!("{many} photos"),
        };
        if going < self.photos.len() {
            line.push_str(&format!(", {} skipped", self.photos.len() - going));
        }
        if own > 0 {
            line.push_str(&format!(", {own} with steps of their own"));
        }
        batch.set_line(line.into());
    }

    /// How many photos are not skipped.
    fn going(&self) -> usize {
        self.photos.iter().filter(|photo| !photo.skipped).count()
    }

    fn show(&self, ui: &Main) {
        self.show_steps(ui);
        self.show_fields(ui, true);
        self.show_photo(ui);
    }

    fn work(&self, over: bool) -> Work {
        let items = (0..self.photos.len())
            .filter(|at| !self.photos[*at].skipped)
            .map(|at| Item {
                photo: self.named(at),
                pixels: self.photos[at].pixels,
                acts: self.photos[at]
                    .own
                    .as_ref()
                    .unwrap_or(&self.chain.acts)
                    .clone(),
            })
            .collect();
        Work {
            items,
            output: self.chain.output.clone(),
            over,
        }
    }
}

/// Whether the files' settings are ones Save into the photos themselves can follow: their own
/// format and name.
fn may_go_over(output: &Act) -> bool {
    output.number("format") == 0 && output.text("name").trim() == "{name}"
}

/// A setting for the window.
fn field_row(act: &Act, place: usize) -> Option<BatchField> {
    let field = act.kind.fields.get(place)?;
    let (number, text) = match act.value(place)? {
        Value::Number(number) => (*number, SharedString::new()),
        Value::Text(text) => (0, text.as_str().into()),
    };
    let mut row = BatchField {
        place: i32::try_from(place).ok()?,
        label: field.label.into(),
        number,
        text,
        ..BatchField::default()
    };
    match &field.what {
        What::Number {
            least,
            most,
            unit,
            per,
            ..
        } => {
            row.kind = 0;
            (row.least, row.most, row.per) = (*least, *most, *per);
            row.unit = (*unit).into();
            row.text = shown(number, *per).into();
        }
        What::Choice(options) => {
            row.kind = 1;
            row.options = super::super::names(options.iter().map(|words| (*words).to_owned()));
        }
        What::Colour(_) => row.kind = 2,
        What::Text(_, hint, lines) => {
            row.kind = if *lines { 4 } else { 3 };
            row.hint = (*hint).into();
        }
        What::Tick(_) => row.kind = 5,
    }
    Some(row)
}

/// Says which model the step chosen needs and does not have yet.
fn show_model(ui: &Main, act: &Act) {
    #[cfg(feature = "subject")]
    let missing = (act.kind.name == "background")
        .then(|| crate::media::subject::Finder::from_index(act.number("model")))
        .filter(|finder| !finder.present())
        .map(|finder| files::size_text(finder.file().size))
        .unwrap_or_default();
    #[cfg(not(feature = "subject"))]
    let missing = {
        let _ = act;
        String::new()
    };
    ui.global::<Batch>().set_missing(missing.into());
}

/// What the saving says, in the window of the batch or, once that is left, under the photos.
fn said(ui: &Main, busy: bool, line: &str) {
    let batch = ui.global::<Batch>();
    batch.set_busy(busy);
    batch.set_status(line.into());
    if !busy {
        batch.set_progress(0.0);
    }
    if ui.get_workspace() != WORKSPACE && !line.is_empty() {
        ui.set_browser_status(line.into());
        batch.set_unseen(!busy);
    }
}

/// The steps a menu row starts with, and which of them is chosen.
fn begun(start: i32, last: Option<&Chain>) -> (Chain, usize) {
    let mut chain = Chain::default();
    let first = match start {
        1 => "size",
        2 => "turn",
        3 => "text",
        4 => {
            // Another format, with nothing done on the way.
            chain.output.set_named("format", Value::Number(1));
            return (chain, 0);
        }
        _ => return (last.cloned().unwrap_or_default(), 0),
    };
    chain.acts.extend(kind(first).map(Act::new));
    (chain, 0)
}

impl Library {
    /// Opens the batch on the photos marked, else on every one that shows.
    fn open_batch(&mut self, ui: &Main, start: i32) {
        if ui.get_workspace() != 0 || thumbnails::held() {
            return;
        }
        let photos: Vec<_> = self
            .batch_items()
            .iter()
            .map(|item| {
                let item = &self.items[*item];
                let (skipped, own) = (start == 0)
                    .then(|| self.batching.apart.get(item.path()).cloned())
                    .flatten()
                    .unwrap_or_default();
                Photo {
                    path: item.path().to_path_buf(),
                    date: item.date.clone(),
                    pixels: item.pixels.map_or(0, |(w, h)| u64::from(w) * u64::from(h)),
                    skipped,
                    own,
                }
            })
            .collect();
        if photos.is_empty() {
            ui.set_browser_status("There are no photos here.".into());
            return;
        }
        // The photo chosen shows first, where it is one of them.
        let at = photos
            .iter()
            .position(|photo| Some(&photo.path) == self.selected.as_ref())
            .unwrap_or(0);
        let (chain, chosen) = begun(start, self.batching.last.as_ref());
        let preview = match Preview::start() {
            Ok(preview) => preview,
            Err(error) => {
                ui.set_browser_status(error.into());
                return;
            }
        };
        self.stop_frames(ui);
        let mut open = Open {
            photos,
            at,
            chain,
            chosen,
            saved: false,
            preview,
            steps: Rc::default(),
            fields: Rc::default(),
        };
        open.ask();
        let batch = ui.global::<Batch>();
        batch.set_steps(ModelRc::from(open.steps.clone()));
        batch.set_fields(ModelRc::from(open.fields.clone()));
        batch.set_kinds(super::super::names(
            KINDS.iter().map(|kind| kind.title.to_owned()),
        ));
        batch.set_count(i32::try_from(open.photos.len()).unwrap_or(i32::MAX));
        batch.set_problem("".into());
        batch.set_said("".into());
        // What a saving that ended meanwhile came to is still to be seen.
        if !batch.get_busy() && !batch.get_unseen() {
            batch.set_status("".into());
            batch.set_saved_in("".into());
            batch.set_problems(ModelRc::default());
        }
        batch.set_unseen(false);
        blank(ui);
        open.show(ui);
        self.batching.open = Some(open);
        self.load_presets(ui);
        ui.set_workspace(WORKSPACE);
    }

    fn load_presets(&mut self, ui: &Main) {
        self.batching.presets = match kept::load() {
            Ok(presets) => Some(presets),
            Err(error) => {
                ui.global::<Batch>().set_status(error.into());
                None
            }
        };
        self.show_presets(ui, "");
    }

    /// The presets' names, with the one called `now` chosen.
    fn show_presets(&self, ui: &Main, now: &str) {
        let presets = self.batching.presets.as_deref().unwrap_or_default();
        let batch = ui.global::<Batch>();
        let first = "No preset".to_owned();
        batch.set_presets(super::super::names(
            std::iter::once(first).chain(presets.iter().map(|preset| preset.name.clone())),
        ));
        let at = presets.iter().position(|preset| preset.name == now);
        batch.set_preset(at.and_then(|at| i32::try_from(at + 1).ok()).unwrap_or(0));
        batch.set_preset_name(now.into());
    }

    /// Puts the steps of the preset at `at` in place of those there are; 0 is none.
    fn choose_preset(&mut self, ui: &Main, at: i32) {
        let chosen = usize::try_from(at - 1).ok();
        let presets = self.batching.presets.as_deref().unwrap_or_default();
        let Some(open) = &mut self.batching.open else {
            return;
        };
        let (name, chain) = match chosen.and_then(|at| presets.get(at)) {
            None => ("", Ok(Chain::default())),
            Some(preset) => (preset.name.as_str(), preset.chain()),
        };
        let batch = ui.global::<Batch>();
        match chain {
            Ok(chain) => {
                batch.set_preset_name(name.into());
                open.photos[open.at].own = None;
                open.chain = chain;
                open.chosen = 0;
                open.saved = false;
                open.ask();
                open.show(ui);
                batch.set_status("".into());
            }
            Err(error) => {
                batch.set_status(error.into());
                // The steps are still those of the preset chosen before.
                self.show_presets(ui, &batch.get_preset_name());
            }
        }
    }

    /// Keeps the steps under `name`, in place of the preset of that name if there is one.
    fn save_preset(&mut self, ui: &Main, name: &str) -> String {
        let name = presets::tidy(name);
        let Some(open) = &self.batching.open else {
            return String::new();
        };
        if name.is_empty() {
            return "Type a name for the preset.".into();
        }
        // Another window may have kept one since.
        let mut presets = match kept::load() {
            Ok(presets) => presets,
            Err(error) => return error,
        };
        let preset = Preset::of(&name, &open.want().chain);
        match presets.iter().position(|kept| kept.name == name) {
            Some(at) => presets[at] = preset,
            None if presets.len() == presets::MOST => {
                return format!("There are {} presets already.", presets::MOST);
            }
            None => presets.push(preset),
        }
        if let Err(error) = kept::save(&presets) {
            return error;
        }
        self.batching.presets = Some(presets);
        self.show_presets(ui, &name);
        String::new()
    }

    /// Takes the preset chosen out of the list; the steps stay as they are.
    fn remove_preset(&mut self, ui: &Main) {
        let batch = ui.global::<Batch>();
        let at = usize::try_from(batch.get_preset() - 1).ok();
        let shown = self.batching.presets.as_deref().unwrap_or_default();
        let Some(gone) = at.and_then(|at| shown.get(at)).map(|it| it.name.clone()) else {
            return;
        };
        let removed = kept::load().and_then(|mut presets| {
            presets.retain(|preset| preset.name != gone);
            kept::save(&presets).map(|()| presets)
        });
        batch.set_status(
            match removed {
                Ok(presets) => {
                    self.batching.presets = Some(presets);
                    self.show_presets(ui, "");
                    format!("The preset {gone} is removed.")
                }
                Err(error) => error,
            }
            .into(),
        );
    }

    /// The batch closed, however it did: its steps stay for the next time.
    fn batch_left(&mut self, ui: &Main) {
        if let Some(open) = self.batching.open.take() {
            self.batching.last = Some(open.chain);
            self.batching.apart = open
                .photos
                .into_iter()
                .filter(|photo| !open.saved && (photo.skipped || photo.own.is_some()))
                .map(|photo| (photo.path, (photo.skipped, photo.own)))
                .collect();
        }
        let batch = ui.global::<Batch>();
        batch.set_steps(ModelRc::default());
        batch.set_fields(ModelRc::default());
        blank(ui);
    }

    /// Puts up what the thread has drawn since the last time.
    fn batch_tick(&mut self, ui: &Main) {
        let Some(open) = &mut self.batching.open else {
            return;
        };
        let batch = ui.global::<Batch>();
        let news = open.preview.news();
        match news.before {
            Some(Ok(before)) => {
                batch.set_size(sized(before.size).into());
                batch.set_before(Image::from_rgba8(before.picture));
                batch.set_after(Image::default());
                batch.set_result("".into());
                batch.set_problem("".into());
            }
            Some(Err(error)) => {
                blank(ui);
                batch.set_problem(error.into());
            }
            None => {}
        }
        match news.after {
            Some(Ok(after)) => {
                batch.set_result(after.says().into());
                batch.set_after(Image::from_rgba8(after.picture));
                batch.set_problem("".into());
            }
            Some(Err(error)) => {
                batch.set_after(Image::default());
                batch.set_result("".into());
                batch.set_problem(error.into());
            }
            None => {}
        }
        if news.settled {
            batch.set_said("".into());
        } else if let Some(said) = news.said {
            batch.set_said(said.into());
        }
        // StegoCode was open meanwhile: the photo is read again.
        if open.preview.ended() && !thumbnails::held() {
            match Preview::start() {
                Ok(preview) => {
                    open.preview = preview;
                    open.ask();
                }
                Err(error) => batch.set_problem(error.into()),
            }
        }
    }

    /// Changes the batch and shows it; `fresh` where the settings that show are others then.
    fn change_batch(&mut self, ui: &Main, fresh: bool, change: impl FnOnce(&mut Open)) {
        let Some(open) = &mut self.batching.open else {
            return;
        };
        let before = open.want();
        change(open);
        open.chosen = open.chosen.min(open.acts().len());
        if open.want() != before {
            open.saved = false;
            open.ask();
        }
        open.show_steps(ui);
        open.show_fields(ui, fresh);
        open.show_photo(ui);
    }

    /// Shows another photo of the batch.
    fn go_to_batch_photo(&mut self, ui: &Main, at: usize) {
        self.change_batch(ui, true, |open| {
            if at < open.photos.len() && at != open.at {
                let step = open.act().kind.name;
                open.at = at;
                open.follow(step);
                // The one before does not stay under this one's name.
                blank(ui);
                ui.global::<Batch>().set_problem("".into());
            }
        });
    }

    /// Everything there is to save, or why it cannot be.
    fn batch_work(&self, over: bool) -> Result<Work, String> {
        let open = self.batching.open.as_ref().ok_or("The batch is closed.")?;
        let work = open.work(over);
        if work.items.is_empty() {
            return Err("Every photo is skipped.".into());
        }
        if over && !may_go_over(&work.output) {
            return Err(
                "Into the photos themselves goes only their own format under their own name."
                    .into(),
            );
        }
        // What no photo could get through is told of before a folder is asked for.
        let empty =
            |act: &Act| act.on && act.kind.name == "text" && act.text("text").trim().is_empty();
        if work.items.iter().all(|item| item.acts.iter().any(empty)) {
            return Err("Text or watermark: type the text to add.".into());
        }
        if !over && let Some(item) = work.items.first() {
            let mut photo = item.photo.clone();
            if photo.date.is_empty() {
                // It is read from the file later.
                photo.date = "2000-01-01 00:00".into();
            }
            photo.file_name(&work.output, super::export::Format::Jpeg)?;
        }
        Ok(work)
    }

    /// A photo of the list saved over by the batch.
    fn batch_replaced(&mut self, ui: &Main, path: &std::path::Path) {
        #[cfg(feature = "medical")]
        self.measured_replaced(ui, path, true);
        self.replaced(ui, path, 0);
        if let Some(open) = &mut self.batching.open
            && open.photos[open.at].path == path
        {
            // It is read again: the steps now go over what they made.
            open.ask();
        }
    }
}

/// No photo shows until one is read.
fn blank(ui: &Main) {
    let batch = ui.global::<Batch>();
    batch.set_before(Image::default());
    batch.set_after(Image::default());
    batch.set_size("".into());
    batch.set_result("".into());
}

fn sized((width, height): (u32, u32)) -> String {
    format!("{width} × {height}")
}

fn save(ui: &Main, state: &Rc<RefCell<Library>>, over: bool) {
    let batch = ui.global::<Batch>();
    if batch.get_busy() {
        return;
    }
    let (work, job) = {
        let library = state.borrow();
        (library.batch_work(over), library.batching.job.clone())
    };
    match work {
        Ok(work) => {
            if let Some(open) = &mut state.borrow_mut().batching.open {
                open.saved = true;
            }
            batch.set_problems(ModelRc::default());
            batch.set_saved_in("".into());
            job.start(ui, "viewer-batch", said, move |stop, report| {
                writing::save(&work, stop, report)
            });
        }
        Err(error) => batch.set_status(error.into()),
    }
}

/// Fetches the model the step chosen needs.
#[cfg(feature = "subject")]
fn fetch(ui: &Main, state: &Rc<RefCell<Library>>) {
    if ui.global::<Batch>().get_busy() {
        return;
    }
    let library = state.borrow();
    let Some(open) = &library.batching.open else {
        return;
    };
    let finder = crate::media::subject::Finder::from_index(open.act().number("model"));
    let job = library.batching.job.clone();
    drop(library);
    job.start(ui, "viewer-batch", said, move |stop, report| {
        super::subject::fetch(finder, stop, &|line| report.line(line))?;
        report.show(|ui| ui.global::<Batch>().invoke_fetched());
        Ok(String::new())
    });
}

pub(super) fn wire(ui: &Main, state: &Rc<RefCell<Library>>) {
    let batch = ui.global::<Batch>();
    batch.set_online(cfg!(feature = "network"));
    /// Handles a callback with the window and the library.
    macro_rules! on {
        ($on:ident, |$ui:ident, $library:ident $(, $argument:ident)*| $does:expr) => {
            let (weak, library) = (ui.as_weak(), state.clone());
            batch.$on(move |$($argument),*| {
                if let Some($ui) = weak.upgrade() {
                    let $library = &mut *library.borrow_mut();
                    $does;
                }
            });
        };
    }
    on!(on_open, |ui, library, start| library.open_batch(&ui, start));
    on!(on_left, |ui, library| library.batch_left(&ui));
    on!(on_tick, |ui, library| library.batch_tick(&ui));
    on!(on_choose, |ui, library, step| {
        library.change_batch(&ui, true, |open| open.chosen = place(step));
    });
    on!(on_toggle, |ui, library, step| {
        library.change_batch(&ui, false, |open| {
            if let Some(act) = open.acts_mut().get_mut(place(step)) {
                act.on = !act.on;
            }
        });
    });
    on!(on_shift, |ui, library, step, by| {
        library.change_batch(&ui, false, |open| {
            let from = place(step);
            let to = from.saturating_add_signed(isize::try_from(by).unwrap_or(0));
            let acts = open.acts_mut();
            if from < acts.len() && to < acts.len() && from != to {
                let act = acts.remove(from);
                acts.insert(to, act);
                if open.chosen == from {
                    open.chosen = to;
                }
            }
        });
    });
    on!(on_remove, |ui, library, step| {
        library.change_batch(&ui, true, |open| {
            let step = place(step);
            if step < open.acts().len() {
                open.acts_mut().remove(step);
                if open.chosen > step {
                    open.chosen -= 1;
                }
            }
        });
    });
    on!(on_add, |ui, library, number| {
        let Some(kind) = usize::try_from(number).ok().and_then(|n| KINDS.get(n)) else {
            return;
        };
        let full = library
            .batching
            .open
            .as_ref()
            .is_some_and(|open| open.acts().len() >= MOST_STEPS);
        if full {
            let batch = ui.global::<Batch>();
            batch.set_status(format!("A photo goes through {MOST_STEPS} steps at most.").into());
            return;
        }
        library.change_batch(&ui, true, |open| {
            // After the step chosen; at the end where the files' row is.
            let at = (open.chosen + 1).min(open.acts().len());
            open.acts_mut().insert(at, Act::new(kind));
            open.chosen = at;
        });
    });
    on!(on_number, |ui, library, field, number| {
        library.change_batch(&ui, false, |open| {
            open.act_mut().set(place(field), Value::Number(number));
        });
    });
    on!(on_text, |ui, library, field, text| {
        library.change_batch(&ui, false, |open| {
            open.act_mut().set(place(field), Value::Text(text.into()));
        });
    });
    batch.on_shown(|number, per| shown(number, per).into());
    on!(on_photo, |ui, library, at| library
        .go_to_batch_photo(&ui, place(at)));
    on!(on_skip, |ui, library| {
        library.change_batch(&ui, false, |open| {
            let photo = &mut open.photos[open.at];
            photo.skipped = !photo.skipped;
            open.saved = false;
        });
    });
    on!(on_apart, |ui, library| {
        library.change_batch(&ui, true, |open| {
            let (step, shared) = (open.act().kind.name, open.chain.acts.clone());
            let photo = &mut open.photos[open.at];
            photo.own = match photo.own {
                Some(_) => None,
                None => Some(shared),
            };
            open.follow(step);
        });
    });
    on!(on_for_all, |ui, library| {
        library.change_batch(&ui, true, |open| {
            if let Some(own) = open.photos[open.at].own.take() {
                open.chain.acts = own;
            }
        });
    });
    on!(on_choose_preset, |ui, library, at| library
        .choose_preset(&ui, at));
    let (weak, library) = (ui.as_weak(), state.clone());
    batch.on_save_preset(move |name| {
        weak.upgrade()
            .map(|ui| library.borrow_mut().save_preset(&ui, &name))
            .unwrap_or_default()
            .into()
    });
    on!(on_remove_preset, |ui, library| library.remove_preset(&ui));
    on!(on_replaced, |ui, library, path| {
        library.batch_replaced(&ui, std::path::Path::new(path.as_str()));
    });
    on!(on_fetched, |ui, library| {
        if let Some(open) = &mut library.batching.open {
            open.show_fields(&ui, false);
            open.ask();
        }
    });
    on!(on_stop, |ui, library| {
        library.batching.job.stop();
        ui.global::<Batch>().set_status("Stopping…".into());
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    batch.on_save(move |over| {
        if let Some(ui) = weak.upgrade() {
            save(&ui, &library, over);
        }
    });
    #[cfg(feature = "subject")]
    {
        let (weak, library) = (ui.as_weak(), state.clone());
        batch.on_fetch(move || {
            if let Some(ui) = weak.upgrade() {
                fetch(&ui, &library);
            }
        });
    }
}

/// A place in a list as the window counts it.
fn place(number: i32) -> usize {
    usize::try_from(number).unwrap_or(usize::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_menu_row_starts_with_its_step_and_combine_with_the_last_ones() {
        let names = |chain: &Chain| {
            chain
                .acts
                .iter()
                .map(|act| act.kind.name)
                .collect::<Vec<_>>()
        };
        assert_eq!(names(&begun(1, None).0), ["size"]);
        assert_eq!(names(&begun(2, None).0), ["turn"]);
        assert_eq!(names(&begun(3, None).0), ["text"]);
        let (converted, chosen) = begun(4, None);
        assert_eq!((names(&converted).len(), chosen), (0, 0));
        assert_eq!(converted.output.number("format"), 1);
        assert!(!may_go_over(&converted.output));
        assert!(names(&begun(0, None).0).is_empty());
        let last = begun(1, None).0;
        assert_eq!(begun(0, Some(&last)).0, last);
        assert_eq!(
            names(&begun(2, Some(&last)).0),
            ["turn"],
            "not the last ones"
        );
        assert!(may_go_over(&last.output));
    }
}
