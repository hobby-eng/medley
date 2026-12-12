//! The StegoCode workspace: the window's carriers, secret fields, recovery and passport, wired to
//! the core's isolated worker. Photos are public and read here; secrets stay in the fields until a
//! job takes them to the worker.

mod actions;
mod desktop;
mod editor;
mod entry;
mod fields;
mod imports;
#[cfg(test)]
mod layout_check;
mod memory;
mod passport;
mod passwords;
mod photos;
mod presentation;
mod progress;
mod sizing;
mod tasks;
#[cfg(test)]
mod tests;
mod viewer;

use std::{
    cell::RefCell,
    path::PathBuf,
    rc::Rc,
    sync::{Arc, mpsc},
    time::Duration,
};

use slint::{ComponentHandle, Image, ModelRc, SharedString, Timer, TimerMode, VecModel};
use stego_core::{CostModel, Length, Mode, Rate, Settings, SiteRule};

use crate::{files, jobs::Job};
use actions::{start_job, wire_jobs};
use fields::{DECOY_PASSWORD, DECOY_TEXT, Fields, PASSWORD, TEXT};
use photos::{Answer, Facts};

slint::slint! {
    #[edition = "1.19"]
    import { Main, PhotoRow, FolderRow, Cell, Theme, EditorTools, EditorGlyph, EditorLayout, EditorPosition } from "../../ui/app.slint";
    export { Main, PhotoRow, FolderRow, Cell, Theme, EditorTools, EditorGlyph, EditorLayout, EditorPosition }
}

/// The rates the window offers, in thousandths of a bit per non-zero AC coefficient.
const RATES: [u16; 6] = [10, 20, 50, 100, 200, 400];
/// File choices: photos to add, a new output.
const PICK_PHOTOS: i32 = 0;
const PICK_OUTPUT: i32 = 4;

struct Photo {
    path: PathBuf,
    facts: Facts,
    preview: Image,
    thumb: Image,
    hash: [u8; 32],
    bytes: Arc<Vec<u8>>,
    room: Option<usize>,
}

/// Work for the thread that reads photos and asks the core about them, so the window never waits.
enum Ask {
    Load(u64, PathBuf),
    Answer(usize, Settings, [u8; 32], Arc<Vec<u8>>),
    Fit(sizing::Request),
}

enum Tell {
    Folder(u64, PathBuf, Result<Vec<PathBuf>, String>),
    Loaded(u64, PathBuf, Box<photos::Photo>),
    Failed(u64, PathBuf, String),
    Answer(usize, Settings, [u8; 32], Answer),
    Fit(u64, Result<sizing::Estimate, String>),
}

#[derive(Default)]
struct State {
    progress: progress::Display,
    drop_regions: Rc<RefCell<desktop::Regions>>,
    photos: Vec<Photo>,
    pending: Vec<PathBuf>,
    fields: Option<Fields>,
    protection: Option<String>,
    worker_ready: bool,
    self_test: String,
    cancellation: Option<Arc<tasks::Cancellation>>,
    requests: Option<mpsc::Sender<tasks::Request>>,
    asks: Option<mpsc::Sender<Ask>>,
    answer: Option<(usize, Settings, Answer)>,
    asked: Option<(usize, Settings)>,
    report: Option<String>,
    payload: Option<PathBuf>,
    decoy_file: Option<PathBuf>,
    fit_due: Option<std::time::Instant>,
    fit_generation: u64,
    pending_output: Option<(u8, u64)>,
    output: Option<(u8, PathBuf)>,
    output_is_file: bool,
    capacity: Option<(usize, usize)>,
    outer_capacity: Option<(usize, usize)>,
    close_pending: bool,
    saved_generation: Option<u64>,
    running_generation: Option<u64>,
    leave_prompt: Option<entry::Target>,
    leave_after_save: Option<entry::Target>,
    leave_after_stop: Option<entry::Target>,
    load_epoch: u64,
    fit_clock: Arc<std::sync::atomic::AtomicU64>,
}

pub fn run(
    protection: Result<(), String>,
    paths: impl IntoIterator<Item = PathBuf>,
    prepared: bool,
) -> Result<(), slint::PlatformError> {
    slint::BackendSelector::new()
        .backend_name("winit".into())
        .renderer_name("software".into())
        .select()?;
    let ui = Main::new()?;
    set_options(&ui);
    ui.set_rows(ModelRc::new(VecModel::<PhotoRow>::default()));
    ui.set_count_text("No photos yet".into());
    ui.set_toast("Add photos to hide in or to read from".into());
    ui.set_fit_text("Type the secret text".into());

    let (events, incoming) = mpsc::channel();
    let (tells, told) = mpsc::channel();
    let state = Rc::new(RefCell::new(State {
        protection: protection.clone().err(),
        self_test: "running".into(),
        asks: start_reader(tells).ok(),
        ..State::default()
    }));
    if protection.is_ok() {
        match tasks::start(events.clone()) {
            Ok(requests) => state.borrow_mut().requests = Some(requests),
            Err(error) => ui.set_toast(format!("The job thread could not start: {error}").into()),
        }
    }
    show_protection(&ui, &state.borrow());
    let _viewer_timer =
        viewer::wire(&ui, paths.into_iter().collect()).map_err(slint::PlatformError::Other)?;
    entry::wire(&ui, &state);
    let _memory_timer = memory::wire(&ui, &state);

    wire_photos(&ui, &state, &events);
    wire_fields(&ui, &state);
    editor::wire(&ui, &state);
    wire_jobs(&ui, &state, &events);
    wire_settings(&ui, &state);
    presentation::wire(&ui, &state);
    passwords::wire(&ui, &state);
    let _desktop_timer = desktop::wire(&ui, &state);

    if prepared {
        if let Some(error) = &state.borrow().protection {
            return Err(slint::PlatformError::Other(error.clone()));
        }
        if state.borrow().requests.is_none() {
            return Err(slint::PlatformError::Other(
                "Protected worker could not start.".into(),
            ));
        }
        let ready = incoming
            .recv_timeout(Duration::from_secs(60))
            .map_err(|_| {
                slint::PlatformError::Other("Protected startup did not complete.".into())
            })?;
        let ready_state = Rc::clone(&state);
        let mut state = state.borrow_mut();
        handle_event(&ui, &mut state, ready);
        entry::enter(
            &ui,
            &mut state,
            crate::security::memory::check_work(stego_core::WorkFactor::default().memory_kib()),
        );
        if ui.get_workspace() != 2 || state.fields.is_none() || !state.worker_ready {
            return Err(slint::PlatformError::Other(
                "Protected startup checks refused entry.".into(),
            ));
        }
        let weak = ui.as_weak();
        Timer::single_shot(Duration::from_millis(150), move || {
            if let Some(ui) = weak.upgrade()
                && (ui.get_workspace() != 2
                    || ready_state.borrow().fields.is_none()
                    || !ready_state.borrow().worker_ready
                    || crate::security::memory::notify_ready().is_err())
            {
                let _ = ui.hide();
            }
        });
    }

    let weak = ui.as_weak();
    let waiting = Rc::clone(&state);
    let timer = Timer::default();
    timer.start(TimerMode::Repeated, Duration::from_millis(30), move || {
        let Some(ui) = weak.upgrade() else { return };
        let mut state = waiting.borrow_mut();
        let events: Vec<tasks::Event> = incoming.try_iter().collect();
        for event in events {
            handle_event(&ui, &mut state, event);
        }
        sizing::poll(&ui, &mut state);
        if ui.get_busy() {
            state.progress.refresh(&ui);
        }
        let answers: Vec<Tell> = told.try_iter().collect();
        if !answers.is_empty() {
            handle_answers(&ui, &mut state, answers);
        }
    });
    refresh(&ui, &mut state.borrow_mut(), false);
    ui.run()
}

fn wire_settings(ui: &Main, state: &Rc<RefCell<State>>) {
    let weak = ui.as_weak();
    let changed = Rc::clone(state);
    ui.on_settings_changed(move || {
        if let Some(ui) = weak.upgrade() {
            refresh(&ui, &mut changed.borrow_mut(), true);
        }
    });
}

fn names(items: impl Iterator<Item = String>) -> ModelRc<SharedString> {
    ModelRc::new(VecModel::from(
        items.map(SharedString::from).collect::<Vec<_>>(),
    ))
}

fn index<T: PartialEq>(items: &[T], wanted: &T) -> i32 {
    items
        .iter()
        .position(|item| item == wanted)
        .and_then(|at| i32::try_from(at).ok())
        .unwrap_or_default()
}

/// The pickers' lists and the choice the window starts with: a decoy under J-UNIWARD and grow1.
fn set_options(ui: &Main) {
    ui.set_mode_options(names(Mode::ALL.iter().map(|mode| mode.name().to_owned())));
    ui.set_model_options(names(
        CostModel::ALL.iter().map(|model| model.name().to_owned()),
    ));
    ui.set_rule_options(names(
        SiteRule::ALL.iter().map(|rule| rule.name().to_owned()),
    ));
    ui.set_rate_options(names(
        RATES
            .iter()
            .map(|rate| format!("{:.3}", f64::from(*rate) / 1000.0)),
    ));
    ui.set_length_options(names(
        Length::ALL.iter().map(|length| length.name().to_owned()),
    ));
    ui.set_memory_options(names((0..30).map(|level| {
        let kib = stego_core::WorkFactor::new(0, level)
            .map(|w| w.memory_kib())
            .unwrap_or(0);
        format!("{level} · {} MiB", kib / 1024)
    })));
    ui.set_mode_i(index(&Mode::ALL, &Mode::Decoy));
    ui.set_rule_i(index(&SiteRule::ALL, &SiteRule::Grow1));
    ui.set_rate_i(index(&RATES, &Rate::RECOMMENDED.thousandths()));
    ui.set_length_i(index(&Length::ALL, &Length::WhenNeeded));
}

fn pick<T: Copy>(items: &[T], at: i32) -> T {
    let at = usize::try_from(at).unwrap_or_default();
    items[at.min(items.len() - 1)]
}

fn settings_of(ui: &Main, _photos: usize) -> Settings {
    Settings {
        mode: pick(&Mode::ALL, ui.get_mode_i()),
        cost_model: pick(&CostModel::ALL, ui.get_model_i()),
        site_rule: pick(&SiteRule::ALL, ui.get_rule_i()),
        rate: Rate::from_thousandths(pick(&RATES, ui.get_rate_i())).unwrap_or(Rate::RECOMMENDED),
        length: pick(&Length::ALL, ui.get_length_i()),
        needed: (ui.get_spread() == 0).then(|| u8::try_from(ui.get_threshold()).unwrap_or(2)),
        tuning: stego_core::Tuning::parse(&format!(
            "sigma={}",
            if pick(&CostModel::ALL, ui.get_model_i()) == CostModel::JUniward {
                ui.get_sigma_exponent()
            } else {
                -6
            }
        ))
        .unwrap_or_default(),
        ..Settings::default()
    }
}

fn work_of(ui: &Main) -> (u32, u32) {
    (
        ui.get_pim_i().clamp(0, 1023) as u32,
        ui.get_level().clamp(0, 29) as u32,
    )
}

// ---------------------------------------------------------------------------------------------
// Photos.

fn start_reader(tells: mpsc::Sender<Tell>) -> std::io::Result<mpsc::Sender<Ask>> {
    let (asks, asked) = mpsc::channel::<Ask>();
    std::thread::Builder::new()
        .name("stegocode-photos".into())
        .spawn(move || {
            for ask in asked {
                let tell = match ask {
                    Ask::Load(epoch, path) if path.is_dir() => {
                        let result = imports::folder(&path);
                        Tell::Folder(epoch, path, result)
                    }
                    Ask::Load(epoch, path) => match read(&path) {
                        Ok(bytes) => {
                            let name = files::label(&path);
                            Tell::Loaded(epoch, path, Box::new(photos::load(name, bytes)))
                        }
                        Err(error) => Tell::Failed(epoch, path, error),
                    },
                    Ask::Answer(at, settings, hash, bytes) => {
                        Tell::Answer(at, settings, hash, photos::answer(&bytes, &settings))
                    }
                    Ask::Fit(request) => {
                        if request.stale() {
                            continue;
                        }
                        Tell::Fit(request.generation, sizing::calculate(&request))
                    }
                };
                if tells.send(tell).is_err() {
                    return;
                }
            }
        })?;
    Ok(asks)
}

fn read(path: &std::path::Path) -> Result<Vec<u8>, String> {
    if !imports::jpeg(path) {
        return Err("Choose a JPEG carrier (.jpg or .jpeg).".into());
    }
    files::read_preview(path)
}

fn ask_load(state: &mut State, path: PathBuf) {
    if (!path.is_dir() && !imports::jpeg(&path))
        || state.photos.len() + state.pending.len() >= files::MAX_PHOTOS
    {
        return;
    }
    if state.photos.iter().any(|photo| photo.path == path) || state.pending.contains(&path) {
        return;
    }
    if let Some(asks) = &state.asks
        && asks.send(Ask::Load(state.load_epoch, path.clone())).is_ok()
    {
        state.pending.push(path);
    }
}

fn wire_photos(ui: &Main, state: &Rc<RefCell<State>>, events: &mpsc::Sender<tasks::Event>) {
    let weak = ui.as_weak();
    let events = events.clone();
    ui.on_add_files(move || {
        if let Some(ui) = weak.upgrade() {
            choose(&ui, &events, PICK_PHOTOS, 0);
            ui.set_toast("Choose photos in the window that opens; several at once work".into());
        }
    });
    let weak = ui.as_weak();
    let changed = Rc::clone(state);
    ui.on_select(move |at| {
        if let Some(ui) = weak.upgrade() {
            select(&ui, &mut changed.borrow_mut(), at);
        }
    });
    let weak = ui.as_weak();
    let changed = Rc::clone(state);
    ui.on_remove_selected(move || {
        let Some(ui) = weak.upgrade() else { return };
        let mut state = changed.borrow_mut();
        let Ok(at) = usize::try_from(ui.get_selected()) else {
            return;
        };
        if at >= state.photos.len() || ui.get_busy() {
            return;
        }
        if ui.get_spread() == 0 && state.photos.len() <= ui.get_threshold() as usize {
            ui.set_toast("Lower k or choose All photos before removing this carrier.".into());
            return;
        }
        let gone = state.photos.remove(at);
        state.answer = None;
        state.asked = None;
        ui.set_toast(
            format!(
                "Removed {} from the set; the file on disk stays",
                gone.facts.name
            )
            .into(),
        );
        let left = state.photos.len();
        show_rows(&ui, &state);
        if left > 0 {
            select(
                &ui,
                &mut state,
                i32::try_from(at.min(left - 1)).unwrap_or_default(),
            );
        } else {
            ui.set_selected(-1);
            ui.set_photo_cells(ModelRc::new(VecModel::<Cell>::default()));
            ui.set_preview(Image::default());
            ui.set_preview_caption("".into());
        }
        refresh(&ui, &mut state, true);
    });
    let weak = ui.as_weak();
    let changed = Rc::clone(state);
    ui.on_rename_selected(move |name| {
        let Some(ui) = weak.upgrade() else { return };
        let mut state = changed.borrow_mut();
        let name = name.trim().to_owned();
        let Some(photo) = usize::try_from(ui.get_selected())
            .ok()
            .and_then(|at| state.photos.get_mut(at))
        else {
            return;
        };
        if name.is_empty() {
            return;
        }
        photo.facts.name.clone_from(&name);
        ui.set_preview_caption(caption(photo).into());
        ui.set_toast(format!("The photo will be listed as {name}").into());
        show_rows(&ui, &state);
    });
}

/// Shows photo `at` large and in the passport.
fn select(ui: &Main, state: &mut State, at: i32) {
    ui.set_selected(at);
    if let Some(photo) = usize::try_from(at).ok().and_then(|at| state.photos.get(at)) {
        ui.set_preview(photo.preview.clone());
        ui.set_preview_caption(caption(photo).into());
        ui.set_rename_text(photo.facts.name.clone().into());
    }
    refresh(ui, state, false);
}

fn caption(photo: &Photo) -> String {
    format!("{} · {}", photo.facts.name, photo.facts.dims)
}

fn row(photo: &Photo, unit: i32) -> PhotoRow {
    PhotoRow {
        thumb: photo.thumb.clone(),
        name: photo.facts.name.clone().into(),
        format: photo.facts.format.clone().into(),
        size: photo.facts.size.clone().into(),
        dims: photo.facts.dims.clone().into(),
        room: photo
            .room
            .map_or_else(|| "—".to_owned(), |n| presentation::units(n, unit))
            .into(),
        status: photo.facts.status.clone().into(),
        ok: photo.facts.ok,
        out: !photo.facts.ok,
    }
}

fn show_rows(ui: &Main, state: &State) {
    ui.set_photo_count(i32::try_from(state.photos.len()).unwrap_or(0));
    let rows: Vec<PhotoRow> = state
        .photos
        .iter()
        .map(|p| row(p, ui.get_capacity_unit()))
        .collect();
    ui.set_rows(ModelRc::new(VecModel::from(rows)));
    let ready = state.photos.iter().filter(|photo| photo.facts.ok).count();
    ui.set_count_text(format!("{} photos · {ready} ready", state.photos.len()).into());
    let chips: Vec<SharedString> = state
        .photos
        .iter()
        .filter(|photo| photo.facts.ok)
        .take(3)
        .map(|photo| photo.facts.name.clone().into())
        .collect();
    ui.set_chips(ModelRc::new(VecModel::from(chips)));
    let largest = state.photos.iter().map(|photo| photo.facts.memory).max();
    let free = secret_protection_core::available_memory().unwrap_or(0);
    ui.set_memory_text(
        match largest {
            Some(largest) => format!(
                "Largest job about {:.1} GB of memory · {:.1} GB free",
                gigabytes(largest),
                gigabytes(free)
            ),
            None => format!("{:.1} GB of memory free", gigabytes(free)),
        }
        .into(),
    );
}

fn gigabytes(bytes: u64) -> f64 {
    // A display figure: two decimals of a gigabyte are all the window shows.
    #[allow(clippy::cast_precision_loss, reason = "a rounded figure for display")]
    let bytes = bytes as f64;
    bytes / 1e9
}

fn handle_answers(ui: &Main, state: &mut State, answers: Vec<Tell>) {
    let mut rows_changed = false;
    let mut again = false;
    let mut inputs_changed = false;
    for tell in answers {
        match tell {
            Tell::Folder(epoch, path, result) => {
                if epoch != state.load_epoch || !state.pending.contains(&path) {
                    continue;
                }
                state.pending.retain(|p| *p != path);
                match result {
                    Ok(paths)
                        if paths.len() + state.photos.len() + state.pending.len()
                            <= files::MAX_PHOTOS =>
                    {
                        if paths.is_empty() {
                            ui.set_toast("No JPEG photos in this folder.".into());
                        }
                        for path in paths {
                            ask_load(state, path);
                        }
                    }
                    Ok(_) => ui.set_toast("Choose at most 256 JPEG photos in total.".into()),
                    Err(error) => ui.set_toast(error.into()),
                }
            }
            Tell::Loaded(epoch, path, photo) => {
                if epoch != state.load_epoch {
                    continue;
                }
                if !state.pending.contains(&path) {
                    continue;
                }
                state.pending.retain(|pending| *pending != path);
                if let Some(same) = state.photos.iter().find(|known| known.hash == photo.hash) {
                    ui.set_toast(
                        format!(
                            "{} is the same file as {}: counted once",
                            photo.facts.name, same.facts.name
                        )
                        .into(),
                    );
                    continue;
                }
                let photos::Photo {
                    facts,
                    preview,
                    thumb,
                    bytes,
                    hash,
                    ..
                } = *photo;
                let preview = preview.map(Image::from_rgba8).unwrap_or_default();
                let thumb = thumb.map(Image::from_rgba8).unwrap_or_default();
                ui.set_toast(format!("Added {}", facts.name).into());
                state.photos.push(Photo {
                    path,
                    facts,
                    preview,
                    thumb,
                    hash,
                    bytes: Arc::new(bytes),
                    room: None,
                });
                if state.photos.len() == 1 {
                    select(ui, state, 0);
                }
                rows_changed = true;
                inputs_changed = true;
                again = true;
            }
            Tell::Fit(generation, result) => {
                if generation == state.fit_generation {
                    sizing::show(ui, state, result);
                }
            }
            Tell::Failed(epoch, path, error) => {
                if epoch != state.load_epoch {
                    continue;
                }
                state.pending.retain(|pending| *pending != path);
                ui.set_toast(format!("{}: {error}", files::label(&path)).into());
            }
            Tell::Answer(at, settings, hash, answer) => {
                if state.asked == Some((at, settings))
                    && state.photos.get(at).is_some_and(|p| p.hash == hash)
                {
                    state.answer = Some((at, settings, answer));
                    state.asked = None;
                    again = true;
                }
            }
        }
    }
    if rows_changed {
        show_rows(ui, state);
    }
    if again {
        refresh(ui, state, inputs_changed);
    }
}

/// Every cell from the settings in force and the selected photo; asks the core about the photo
/// when the settings or the photo changed, and for every photo's room when `rooms` is set.
fn refresh(ui: &Main, state: &mut State, rooms: bool) {
    if state
        .output
        .as_ref()
        .is_some_and(|(operation, _)| *operation == 2)
        && state.output_is_file != (state.photos.len() == 1)
    {
        state.output = None;
        ui.set_output_label("Save to…".into());
    }
    let settings = settings_of(ui, state.photos.len());
    if rooms {
        sizing::schedule(ui, state);
    }
    let (method, profile) = passport::method(&settings);
    ui.set_method_cells(ModelRc::new(VecModel::from(if ui.get_tab() == 0 {
        method
    } else {
        passport::recovery_method()
    })));
    ui.set_profile_text(profile.into());
    let protection = ui.get_protection().to_string();
    ui.set_key_cells(ModelRc::new(VecModel::from(passport::keys(
        &settings,
        work_of(ui),
        (ui.get_decoy_pim(), ui.get_decoy_level()),
        &state.self_test,
        &protection,
        ui.get_tab() != 0,
        if ui.get_tab() == 0 {
            settings.mode != Mode::Standard
        } else {
            ui.get_read_behind()
        },
    ))));
    ui.set_job_cells(ModelRc::new(VecModel::from(passport::job(
        state.report.as_deref(),
    ))));
    ui.set_room_title(
        if settings.mode == Mode::Standard {
            "Est. room"
        } else {
            "Est. secret"
        }
        .into(),
    );
    show_photo_passport(ui, state);
}

fn show_photo_passport(ui: &Main, state: &mut State) {
    let settings = settings_of(ui, state.photos.len());
    let Some(at) = usize::try_from(ui.get_selected()).ok() else {
        return;
    };
    let Some(photo) = state.photos.get(at) else {
        return;
    };
    let fresh = state
        .answer
        .as_ref()
        .filter(|answer| answer.0 == at && answer.1 == settings)
        .map(|answer| &answer.2);
    ui.set_photo_cells(ModelRc::new(VecModel::from(passport::photo(
        &photo.facts,
        fresh,
        &photo.room.filter(|_| ui.get_tab() == 0).map_or_else(
            || "—".into(),
            |n| presentation::units(n, ui.get_capacity_unit()),
        ),
    ))));
    if fresh.is_none()
        && state.asked != Some((at, settings))
        && let Some(asks) = &state.asks
        && asks
            .send(Ask::Answer(
                at,
                settings,
                photo.hash,
                Arc::clone(&photo.bytes),
            ))
            .is_ok()
    {
        state.asked = Some((at, settings));
    }
}

// ---------------------------------------------------------------------------------------------
// Secret fields.

fn wire_fields(ui: &Main, state: &Rc<RefCell<State>>) {
    for (field, register) in [
        (PASSWORD, Main::on_pw_key as fn(&Main, _)),
        (TEXT, Main::on_msg_key),
        (DECOY_TEXT, Main::on_decoy_key),
        (DECOY_PASSWORD, Main::on_decoy_pw_key),
    ] {
        let weak = ui.as_weak();
        let changed = Rc::clone(state);
        register(ui, move |key: SharedString| {
            let Some(ui) = weak.upgrade() else {
                return false;
            };
            let mut state = changed.borrow_mut();
            if ui.get_busy() {
                return false;
            }
            let Some(fields) = state.fields.as_mut() else {
                return false;
            };
            let taken = fields.key(field, key.as_str()).unwrap_or_else(|error| {
                ui.set_toast(error.into());
                false
            });
            if taken && matches!(field, PASSWORD | DECOY_PASSWORD) {
                ui.invoke_close_generator();
            }
            show_fields(&ui, fields);
            if taken {
                sizing::schedule(&ui, &mut state);
            }
            taken
        });
    }
}

fn show_fields(ui: &Main, fields: &Fields) {
    ui.set_pw_dots(fields.password_shown(PASSWORD, ui.get_password_visible()));
    ui.set_msg_shown(fields.shown(TEXT).into());
    ui.set_message_lines(fields.display_lines(TEXT));
    ui.set_message_text(fields.display_text(TEXT));
    ui.set_decoy_text(fields.display_text(DECOY_TEXT));
    ui.set_decoy_lines(fields.display_lines(DECOY_TEXT));
    ui.set_decoy_shown(fields.shown(DECOY_TEXT).into());
    ui.set_decoy_pw_dots(fields.password_shown(DECOY_PASSWORD, ui.get_decoy_password_visible()));
}

fn show_protection(ui: &Main, state: &State) {
    let (text, ok) = match (&state.protection, state.worker_ready) {
        (Some(error), _) => (format!("Not protected: {error}"), false),
        (None, false) => ("Starting the core's isolated worker…".to_owned(), false),
        (None, true) => (
            "Window: no swap · no dumps · startup untraced. Worker checks passed; strict memory is checked per operation.".to_owned(),
            true,
        ),
    };
    ui.set_protection(text.into());
    ui.set_protected(ok);
    ui.set_secrets_open(ok && state.fields.is_some());
    ui.set_self_test(format!("Self-test {}", state.self_test).into());
    ui.set_self_test_ok(state.worker_ready);
}

// ---------------------------------------------------------------------------------------------
// Jobs.

fn choose(ui: &Main, events: &mpsc::Sender<tasks::Event>, role: i32, operation: i32) -> bool {
    let operation =
        if matches!(role, PICK_OUTPUT | 8) && operation == 2 && ui.get_photo_count() == 1 {
            1
        } else {
            operation
        };
    let events = events.clone();
    let epoch = ui.get_session_epoch();
    if let Err(error) = std::thread::Builder::new()
        .name("stegocode-picker".into())
        .spawn(move || {
            let _ = events.send(tasks::Event::Picked(
                role,
                epoch,
                files::choose(role, operation),
            ));
        })
    {
        ui.set_toast(format!("The file chooser could not start: {error}").into());
        return false;
    }
    true
}

/// The operation the main button runs: hide (2) or read (3), in the worker's numbering.
fn handle_event(ui: &Main, state: &mut State, event: tasks::Event) {
    if let tasks::Event::Picked(_, epoch, _) = &event
        && *epoch != ui.get_session_epoch()
    {
        return;
    }
    match event {
        tasks::Event::Ready(result) => {
            match result {
                Ok(()) => {
                    state.worker_ready = true;
                    state.self_test = "passed".into();
                }
                Err(error) => {
                    state.worker_ready = false;
                    state.requests = None;
                    state.self_test = "failed".into();
                    entry::clear(ui, state);
                    ui.set_busy(false);
                    ui.set_workspace(0);
                    ui.set_browser_status(error.clone().into());
                    ui.set_toast(error.into());
                }
            }
            show_protection(ui, state);
            refresh(ui, state, false);
        }
        tasks::Event::Progress(at) => {
            if ui.get_busy() {
                state.progress.update(at);
                state.progress.refresh(ui);
            }
        }
        tasks::Event::Publishing => {
            if ui.get_busy() {
                state.progress.publishing();
                state.progress.refresh(ui);
            }
        }
        tasks::Event::Finished(result) => {
            let stopped = state
                .cancellation
                .take()
                .is_some_and(|stop| stop.requested());
            ui.set_busy(false);
            let succeeded = result.as_ref().is_ok_and(|done| done.published) && !stopped;
            let terminated = result
                .as_ref()
                .err()
                .is_none_or(|e| e != crate::jobs::WORKER_END_ERROR);
            let generation = state.running_generation.take();
            if succeeded {
                state.saved_generation = generation;
            }
            let failed = result
                .as_ref()
                .err()
                .filter(|error| !stopped || **error != stego_core::StegoError::Stopped.to_string());
            if let Some(error) = failed {
                ui.invoke_show_operation_error(error.clone().into());
            }
            let public_failure = failed.map(|error| {
                if error == crate::jobs::WORKER_END_ERROR {
                    crate::jobs::WORKER_END_ERROR
                } else {
                    "The previous operation ended with an error."
                }
            });
            let report = match result {
                Err(error) if stopped && error == stego_core::StegoError::Stopped.to_string() => {
                    "Stopped; nothing was saved.".to_owned()
                }
                Err(error) => format!("Did not complete: {error}"),
                Ok(done) => done.report,
            };
            ui.set_toast(report.lines().last().unwrap_or_default().into());
            state.report = Some(report);
            if entry::after_operation(ui, state, succeeded, terminated) {
                return;
            }
            if state.close_pending {
                entry::clear(ui, state);
                ui.set_workspace(0);
                if let Some(message) = public_failure {
                    ui.set_browser_status(message.into());
                }
            } else {
                refresh(ui, state, false);
            }
        }
        tasks::Event::Picked(role, _, Err(error)) => {
            if matches!(role, PICK_OUTPUT | 8) {
                state.leave_after_save = None;
                state.pending_output = None;
            }
            ui.set_toast(error.into());
        }
        tasks::Event::Picked(PICK_PHOTOS, _, Ok(paths)) => {
            if ui.get_workspace() != 2 {
                return;
            }
            for path in paths {
                ask_load(state, PathBuf::from(path));
            }
        }
        tasks::Event::Picked(8, _, Ok(paths)) => {
            if let Some(path) = paths.into_iter().next() {
                if actions::accept_output(ui, state).is_ok() {
                    let path = PathBuf::from(path);
                    ui.set_output_label(format!("Output: {}", path.display()).into());
                    state.output_is_file = state.photos.len() == 1;
                    state.output = Some((actions::operation(ui), path));
                } else {
                    ui.set_toast("Settings changed; choose the output again.".into());
                }
            } else {
                state.pending_output = None;
            }
        }
        tasks::Event::Picked(PICK_OUTPUT, _, Ok(paths)) => {
            if let Some(output) = paths.into_iter().next() {
                let result = actions::accept_output(ui, state)
                    .and_then(|()| start_job(ui, state, PathBuf::from(output)));
                if let Err(error) = result {
                    state.leave_after_save = None;
                    ui.set_toast(error.into());
                }
            } else {
                state.leave_after_save = None;
                state.pending_output = None;
            }
        }
        tasks::Event::Picked(role @ (2 | 3), _, Ok(paths)) => {
            if ui.get_workspace() == 2
                && !ui.get_busy()
                && let Some(path) = paths.first()
            {
                assign_payload(ui, state, role, PathBuf::from(path));
            }
        }
        tasks::Event::Picked(..) => {}
    }
}

fn assign_payload(ui: &Main, state: &mut State, role: i32, path: PathBuf) {
    match files::payload_size(&path) {
        Ok(bytes) => {
            ui.set_active_record(if role == 2 { 0 } else { 1 });
            let label = format!("{} · {}", files::label(&path), photos::bytes_text(bytes));
            if role == 2 {
                state.payload = Some(path);
                ui.set_payload_label(label.into());
            } else {
                state.decoy_file = Some(path);
                ui.set_decoy_label(label.into());
            }
            refresh(ui, state, true);
        }
        Err(error) => ui.set_toast(error.into()),
    }
}
