//! View → Three planes: a scan of many slices cut from below, from the front and from the side
//! through one place, and seen through as a whole. A thread of its own holds the volume and
//! draws what was asked for last, so the window never waits; leaving, or StegoCode opening,
//! stops it and frees the volume, which is read again once StegoCode is closed.
use super::io::{Request, thumbnails};
use super::{Library, Main, made::Made};
use crate::media::contrast::{Contrast, Greys, Units, Window};
use crate::medical::{
    body::{self, Body},
    planes::{How, PLANES, Through, sheet},
};
use crate::workspaces::viewer::{PlaneView, Planes, ScanContrast};
use image::GrayImage;
use slint::{ComponentHandle, Image, Model, ModelRc, Rgba8Pixel, SharedPixelBuffer, VecModel};
use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc, Condvar, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
    time::Duration,
};

/// The workspace the planes take, as ui/app.slint numbers it.
const WORKSPACE: i32 = 4;
/// The view that is seen through, after the three planes.
const THROUGH: usize = PLANES.len();
const VIEWS: usize = THROUGH + 1;
/// How long the thread waits at once, so that it stops soon after StegoCode opens.
const NAP: Duration = Duration::from_millis(100);
/// How far the view that turns by itself goes with each picture, in degrees.
const TURN: f64 = 3.0;

/// What the person looks at.
#[derive(Clone, Debug, Default, PartialEq)]
struct Want {
    /// Steps to the left, the back and the head; `None` before the volume is read.
    place: Option<[usize; 3]>,
    how: Option<How>,
    /// How much is brought together, in millimetres.
    thickness: f64,
    contrast: Contrast,
    /// How far the view seen through is turned, in degrees.
    angle: f64,
}

/// What a picture was drawn from; it is drawn again once that differs.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Key {
    Plane {
        at: usize,
        thick: Option<(How, f64)>,
        window: Window,
    },
    Through {
        how: How,
        angle: f64,
        window: Option<Window>,
    },
}

impl Want {
    /// What view `view` of `body` is to be drawn from.
    fn key(&self, view: usize, body: &Body, place: [usize; 3]) -> Key {
        match PLANES.get(view) {
            Some(plane) => Key::Plane {
                at: place[plane.through()],
                thick: self.how.map(|how| (how, self.thickness)),
                window: body.window(&self.contrast),
            },
            None => Key::Through {
                how: self.how.unwrap_or_default(),
                angle: self.angle,
                window: self.contrast.window(
                    body.greys.units,
                    &body.greys.series,
                    body.greys.range,
                ),
            },
        }
    }
}

/// What is known of a volume once it is read.
#[derive(Clone, Debug)]
struct Facts {
    steps: [usize; 3],
    sizes: [f64; 3],
    /// The sizes are millimetres.
    real: bool,
    /// The file says which side of the body is which.
    sided: bool,
    greys: Greys,
    notes: Vec<String>,
}

/// What the window and the thread leave for each other.
#[derive(Default)]
struct Board {
    want: Want,
    /// How many slices are read, of how many.
    read: (usize, usize),
    facts: Option<Facts>,
    pictures: [Option<GrayImage>; VIEWS],
    value: Option<f32>,
    /// How far the view seen through is turned in its newest picture.
    turned: Option<f64>,
    failed: Option<String>,
}

#[derive(Default)]
struct Shared {
    board: Mutex<Board>,
    changed: Condvar,
    stop: AtomicBool,
}

impl Shared {
    fn board(&self) -> MutexGuard<'_, Board> {
        self.board.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn goes_on(&self) -> bool {
        !self.stop.load(Ordering::Relaxed) && !thumbnails::held()
    }
}

/// The planes open in the window; dropping them stops the thread.
pub(super) struct Open {
    path: PathBuf,
    frame: usize,
    shared: Arc<Shared>,
    thread: JoinHandle<()>,
    want: Want,
    facts: Option<Facts>,
    /// What shows, to be saved.
    pictures: [Option<GrayImage>; VIEWS],
    views: Rc<VecModel<PlaneView>>,
    /// The contrast the photo is drawn in, which follows the one chosen here as the planes
    /// close, and what it came to there.
    asked: Contrast,
    pub greys: Option<Greys>,
}

impl Drop for Open {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        self.shared.changed.notify_all();
    }
}

/// Reads the volume and draws it until nobody looks any more.
fn work(path: &Path, frame: usize, shared: &Shared) -> Result<(), String> {
    let still = || shared.goes_on();
    let body = body::read(path, frame, &still, &|n, all| {
        shared.board().read = (n, all)
    })?;
    {
        let mut board = shared.board();
        board.want.place.get_or_insert_with(|| body.start());
        board.facts = Some(Facts {
            steps: body.steps(),
            sizes: body.sizes(),
            real: body.axes.real,
            sided: body.sided,
            greys: body.greys.clone(),
            notes: body.notes.clone(),
        });
    }
    let mut drawn: [Option<Key>; VIEWS] = [None; VIEWS];
    let mut valued = None;
    let mut through: Option<Through> = None;
    while still() {
        let want = shared.board().want.clone();
        let place = want.place.unwrap_or_else(|| body.start());
        if valued != Some(place) {
            valued = Some(place);
            shared.board().value = Some(body.value(place));
        }
        // The planes before the view through them, which takes the longest.
        let next = (0..VIEWS)
            .map(|view| (view, want.key(view, &body, place)))
            .find(|(view, key)| drawn[*view] != Some(*key));
        let Some((view, key)) = next else {
            let board = shared.board();
            if board.want == want {
                drop(shared.changed.wait_timeout(board, NAP));
            }
            continue;
        };
        let picture = match key {
            Key::Plane { at, thick, window } => body.plane(PLANES[view], at, thick, window),
            Key::Through { how, angle, window } => {
                if through.as_ref().is_none_or(|through| through.how() != how) {
                    // The one before it goes first: both would take twice the memory.
                    drop(through.take());
                }
                through
                    .get_or_insert_with(|| Through::of(&body, how))
                    .picture(angle, window)
            }
        };
        drawn[view] = Some(key);
        let mut board = shared.board();
        board.pictures[view] = Some(picture);
        if let Key::Through { angle, .. } = key {
            board.turned = Some(angle);
        }
    }
    Ok(())
}

impl Open {
    fn start(
        path: PathBuf,
        frame: usize,
        want: Want,
    ) -> Result<(Arc<Shared>, JoinHandle<()>), String> {
        let shared = Arc::new(Shared::default());
        shared.board().want = want;
        let theirs = shared.clone();
        let thread = std::thread::Builder::new()
            .name("viewer-planes".into())
            .spawn(move || {
                if let Err(error) = work(&path, frame, &theirs)
                    && theirs.goes_on()
                {
                    theirs.board().failed = Some(error);
                }
            })
            .map_err(|e| format!("The three planes cannot be shown: {e}"))?;
        Ok((shared, thread))
    }

    /// Asks the thread for what the person looks at now.
    fn ask(&self) {
        self.shared.board().want = self.want.clone();
        self.shared.changed.notify_all();
    }

    /// The line over a view: which slice it shows, of how many, and how thick.
    fn says(&self, view: usize, facts: &Facts) -> String {
        let Some(plane) = PLANES.get(view) else {
            return format!("{:.0}°", self.want.angle);
        };
        let place = self.want.place.unwrap_or_default();
        let way = plane.through();
        format!("{} / {}", place[way] + 1, facts.steps[way])
    }

    /// Puts the lines, the numbers and the sides of every view in the window.
    fn show(&self, ui: &Main, facts: &Facts) {
        let place = self.want.place.unwrap_or_default();
        for view in 0..VIEWS {
            let Some(mut row) = self.views.row_data(view) else {
                continue;
            };
            row.says = self.says(view, facts).into();
            if let Some(plane) = PLANES.get(view) {
                (row.across, row.down) = plane.shows(facts.steps, place);
                if facts.sided {
                    let [left, right, top, bottom] = plane.sides();
                    (row.left, row.right) = (left.into(), right.into());
                    (row.top, row.bottom) = (top.into(), bottom.into());
                }
            }
            self.views.set_row_data(view, row);
        }
        ui.global::<Planes>().set_ready(true);
    }
}

/// The views before anything is drawn.
fn empty() -> Vec<PlaneView> {
    ["Axial", "Coronal", "Sagittal", "Seen through"]
        .map(|name| PlaneView {
            name: name.into(),
            ..PlaneView::default()
        })
        .into()
}

/// A value under the lines, as short as it means something.
fn valued(value: f32, units: Units) -> String {
    if value.is_nan() {
        return "no value here".into();
    }
    let short = if value.fract() == 0.0 {
        format!("{value:.0}")
    } else {
        format!("{value:.3}")
    };
    match units {
        Units::Hounsfield => format!("{short} HU"),
        Units::Unsaid | Units::Other => short,
    }
}

/// The volume's steps and their size.
fn sized(facts: &Facts) -> String {
    let [a, b, c] = facts.steps;
    let steps = format!("{a} × {b} × {c}");
    if !facts.real {
        return format!("{steps}, no scale in the file");
    }
    let short = |size: f64| {
        let text = format!("{size:.2}");
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    };
    let [x, y, z] = facts.sizes.map(short);
    format!("{steps}, {x} × {y} × {z} mm each")
}

/// The picture for the window.
fn grey(picture: &GrayImage) -> Image {
    let (width, height) = picture.dimensions();
    let mut pixels = SharedPixelBuffer::<Rgba8Pixel>::new(width, height);
    for (pixel, shade) in pixels.make_mut_slice().iter_mut().zip(picture.as_raw()) {
        *pixel = Rgba8Pixel::new(*shade, *shade, *shade, 255);
    }
    Image::from_rgba8(pixels)
}

impl Library {
    /// Opens the planes on the scan that shows.
    fn open_planes(&mut self, ui: &Main) {
        let Some(path) = self.selected.clone() else {
            return;
        };
        if ui.get_workspace() != 0 || thumbnails::held() || self.keeps_edits(ui) {
            return;
        }
        self.stop_frames(ui);
        let global = ui.global::<Planes>();
        let want = Want {
            how: How::from_index(global.get_how()),
            thickness: f64::from(global.get_thickness()),
            contrast: self.contrast.asked.clone(),
            ..Want::default()
        };
        let frame = self.frames.0;
        let (shared, thread) = match Open::start(path.clone(), frame, want.clone()) {
            Ok(started) => started,
            Err(error) => {
                ui.set_browser_status(error.into());
                return;
            }
        };
        let views = Rc::new(VecModel::from(empty()));
        global.set_views(ModelRc::from(views.clone()));
        global.set_title(crate::files::label(&path).into());
        global.set_ready(false);
        global.set_turning(false);
        global.set_alone(-1);
        global.set_progress(0.0);
        global.set_problem("".into());
        global.set_facts("".into());
        global.set_notes("".into());
        global.set_value("".into());
        self.planes = Some(Open {
            path,
            frame,
            shared,
            thread,
            want,
            facts: None,
            pictures: [const { None }; VIEWS],
            views,
            asked: self.contrast.asked.clone(),
            greys: self.contrast.greys.clone(),
        });
        ui.set_workspace(WORKSPACE);
    }

    /// The planes closed, however they did: the photo shows in the contrast chosen there.
    fn planes_left(&mut self, ui: &Main) {
        let Some(open) = self.planes.take() else {
            return;
        };
        let global = ui.global::<Planes>();
        global.set_turning(false);
        global.set_views(ModelRc::default());
        self.show_contrast(ui, open.greys.clone());
        if self.contrast.asked != open.asked {
            let asked = self.contrast.asked.clone();
            // Told also where no scan shows now, for the ones that come.
            self.send(ui, Request::Contrast(asked.clone()));
            self.ask_contrast(ui, asked);
        }
    }

    /// Shows the planes in the window `asked`.
    pub(super) fn planes_contrast(&mut self, ui: &Main, asked: Contrast) {
        let Some(open) = &mut self.planes else {
            return;
        };
        open.want.contrast = asked.clone();
        open.ask();
        let greys = open.facts.as_ref().map(|facts| Greys {
            window: asked
                .window(facts.greys.units, &facts.greys.series, facts.greys.range)
                .unwrap_or(facts.greys.window),
            ..facts.greys.clone()
        });
        self.contrast.asked = asked;
        self.put_contrast(ui, greys);
    }

    /// Changes what is looked at, and asks for it.
    fn look(&mut self, ui: &Main, change: impl FnOnce(&mut Want, &Facts)) {
        let Some(open) = &mut self.planes else {
            return;
        };
        let Some(facts) = open.facts.clone() else {
            return;
        };
        let before = open.want.clone();
        change(&mut open.want, &facts);
        if open.want != before {
            open.ask();
            open.show(ui, &facts);
        }
    }

    /// Puts up what the thread has drawn since the last time.
    fn planes_tick(&mut self, ui: &Main) {
        let Some(open) = &mut self.planes else {
            return;
        };
        let global = ui.global::<Planes>();
        let (read, facts, pictures, value, turned, failed) = {
            let mut board = open.shared.board();
            // What the thread chose itself: where the planes first meet.
            if open.want.place.is_none() {
                open.want.place = board.want.place;
            }
            (
                board.read,
                board.facts.take(),
                std::mem::take(&mut board.pictures),
                board.value.take(),
                board.turned,
                board.failed.take(),
            )
        };
        if let Some(error) = failed {
            open.facts = None;
            global.set_ready(false);
            global.set_turning(false);
            global.set_problem(error.into());
            return;
        }
        let mut opened = false;
        if let Some(facts) = facts {
            global.set_facts(sized(&facts).into());
            global.set_real(facts.real);
            global.set_notes(facts.notes.join(" ").into());
            open.show(ui, &facts);
            open.facts = Some(facts);
            opened = true;
        } else if open.facts.is_none() {
            #[expect(
                clippy::cast_precision_loss,
                reason = "a share of a few thousand slices"
            )]
            let share = read.0 as f32 / read.1.max(1) as f32;
            global.set_progress(share);
        }
        if let Some((value, facts)) = value.zip(open.facts.as_ref()) {
            global.set_value(valued(value, facts.greys.units).into());
        }
        for (view, picture) in pictures.into_iter().enumerate() {
            if let Some(picture) = picture
                && let Some(mut row) = open.views.row_data(view)
            {
                row.picture = grey(&picture);
                open.views.set_row_data(view, row);
                open.pictures[view] = Some(picture);
            }
        }
        // StegoCode was open meanwhile: the volume is read again, for the same place.
        if open.thread.is_finished() && !thumbnails::held() {
            open.facts = None;
            global.set_ready(false);
            global.set_progress(0.0);
            match Open::start(open.path.clone(), open.frame, open.want.clone()) {
                Ok((shared, thread)) => (open.shared, open.thread) = (shared, thread),
                Err(error) => global.set_problem(error.into()),
            }
            return;
        }
        if opened {
            let asked = open.want.contrast.clone();
            self.planes_contrast(ui, asked);
        }
        // The next step of a turn follows the picture of the one before it.
        let turned = turned == self.planes.as_ref().map(|open| open.want.angle);
        if turned && global.get_turning() {
            self.look(ui, |want, _| want.angle = (want.angle + TURN) % 360.0);
        }
    }

    /// Shows the picture of a view, or, at -1, one of all four, to be saved.
    fn save_planes(&mut self, ui: &Main, view: i32) {
        let Some(open) = &self.planes else {
            return;
        };
        let (picture, suffix) = match usize::try_from(view) {
            Ok(view) => (
                open.pictures.get(view).cloned().flatten(),
                ["axial", "coronal", "sagittal", "through"]
                    .get(view)
                    .copied()
                    .unwrap_or("plane"),
            ),
            // As the window lays them out.
            Err(_) => {
                let [axial, coronal, sagittal, through] = open.pictures.each_ref();
                let all = match (axial, coronal, sagittal, through) {
                    (Some(axial), Some(coronal), Some(sagittal), Some(through)) => {
                        Some(sheet([axial, through, coronal, sagittal]))
                    }
                    _ => None,
                };
                (all, "planes")
            }
        };
        if let Some(picture) = picture {
            let title = if view < 0 {
                "Four views"
            } else {
                "View of the scan"
            };
            let made = Made::new(title, &open.path, suffix, &picture.into(), true, "");
            super::made::show(ui, made);
        } else {
            ui.set_browser_status("The pictures are still being drawn.".into());
        }
    }
}

pub(super) fn wire(ui: &Main, state: &Rc<RefCell<Library>>) {
    let global = ui.global::<Planes>();
    /// Handles a callback with the window and the library.
    macro_rules! on {
        ($on:ident, |$ui:ident, $library:ident $(, $argument:ident)*| $does:expr) => {
            let (weak, library) = (ui.as_weak(), state.clone());
            global.$on(move |$($argument),*| {
                if let Some($ui) = weak.upgrade() {
                    let mut $library = library.borrow_mut();
                    $does;
                }
            });
        };
    }
    global.on_letter(|text| crate::workspaces::viewer::commands::latin(&text).into());
    on!(on_open, |ui, library| library.open_planes(&ui));
    on!(on_left, |ui, library| library.planes_left(&ui));
    on!(on_tick, |ui, library| library.planes_tick(&ui));
    on!(on_save, |ui, library, view| library.save_planes(&ui, view));
    on!(on_changed, |ui, library| {
        let global = ui.global::<Planes>();
        let (how, thickness) = (global.get_how(), global.get_thickness());
        library.look(&ui, |want, _| {
            want.how = How::from_index(how);
            want.thickness = f64::from(thickness);
        });
    });
    on!(on_pointed, |ui, library, view, across, down| {
        library.look(&ui, |want, facts| {
            if let Some((plane, place)) = plane_of(view).zip(want.place) {
                want.place = Some(plane.pointed(facts.steps, place, (across, down)));
            }
        });
    });
    on!(on_step, |ui, library, view, steps| {
        library.look(&ui, |want, facts| {
            if let Some((plane, mut place)) = plane_of(view).zip(want.place) {
                let way = plane.through();
                let last = facts.steps[way].saturating_sub(1);
                place[way] = place[way]
                    .saturating_add_signed(isize::try_from(steps).unwrap_or(0))
                    .min(last);
                want.place = Some(place);
            }
        });
    });
    on!(on_turned, |ui, library, degrees| {
        library.look(&ui, |want, _| {
            want.angle = (want.angle + f64::from(degrees)).rem_euclid(360.0);
        });
    });
}

/// The plane a view shows; `None` for the one seen through.
fn plane_of(view: i32) -> Option<crate::medical::planes::Plane> {
    PLANES.get(usize::try_from(view).ok()?).copied()
}

/// Whether the photo that shows can be cut, for the window's menus.
pub(super) fn offer(ui: &Main, body: bool) {
    ui.global::<ScanContrast>().set_body(body);
}
