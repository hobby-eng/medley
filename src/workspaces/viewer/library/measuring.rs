//! Tools → Measure and mark: lengths, angles and areas drawn over the large photo, arrows and
//! notes. They are kept for each photo and each of its frames, apart from the file, which stays
//! as it is; the worker gives the scale and the values of the frame shown.
mod kept;
use super::{Library, Main, Request, copy_text, io::Content};
use crate::files;
use crate::medical::drawing::Drawn;
use crate::medical::figures::{Figure, Kind, MOST_POINTS, Point, held_within, straight};
use crate::medical::gauge::Gauge;
use crate::medical::marks::{MOST_FIGURES, one_line};
use crate::medical::scale::{Scale, Unit, parse_length};
use crate::workspaces::viewer::{Measure, MeasureFigure, MeasureHandle, PixelInfo};
use slint::{ComponentHandle, VecModel};
use std::{
    cell::RefCell,
    collections::HashMap,
    path::{Path, PathBuf},
    rc::Rc,
};

/// A frame of a photo, from 0.
type Place = (PathBuf, usize);

/// What the window measures.
#[derive(Default)]
pub(super) struct Measuring {
    figures: HashMap<Place, Vec<Figure>>,
    /// The scales the person set, each for every frame of its photo.
    own: HashMap<PathBuf, Scale>,
    /// What each photo held as it was measured; another picture under its name has none of its
    /// figures.
    held_then: HashMap<PathBuf, Content>,
    /// The photo chosen is still being read.
    waiting: bool,
    /// The frame shown and its size in pixels.
    at: Option<(Place, (f64, f64))>,
    /// Its scale and values, once the worker read them, or why it could not.
    gauge: Option<Result<Box<Gauge>, String>>,
    draft: Option<Draft>,
    held: Option<Held>,
    chosen: Option<usize>,
    /// A figure was drawn that the frame has no room for.
    full: bool,
    /// What is kept between runs.
    kept: kept::Kept,
}

/// A figure being drawn.
struct Draft {
    figure: Figure,
    /// Where the pointer went down for the point being placed, while it has not moved away: a
    /// click leaves the line hanging on the pointer, a drag draws it whole.
    pressed: Option<Point>,
    /// The last point follows the pointer; else it stands and the next press starts a line.
    hangs: bool,
    /// How many times further apart an outline's points are kept than at first, doubled each
    /// time a long one is thinned, so all of it is as fine.
    apart: f64,
}

/// What the pointer holds: a figure's handle, this far from the pointer, or the whole of it,
/// from this point.
enum Held {
    Handle(usize, usize, Point),
    Whole(usize, Point),
}

fn apart(a: Point, b: Point) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

/// One figure as the window draws it, its photo of this size.
fn shown(
    figure: &Figure,
    (width, height): (f64, f64),
    label: String,
    chosen: bool,
) -> MeasureFigure {
    let path = figure
        .lines()
        .iter()
        .flat_map(|line| line.iter().enumerate())
        .map(|(n, (x, y))| format!("{} {x:.2} {y:.2} ", if n == 0 { "M" } else { "L" }))
        .collect::<String>();
    let (x, y) = figure.label_place().unwrap_or_default();
    MeasureFigure {
        path: path.into(),
        label: label.into(),
        x: share(x, width),
        y: share(y, height),
        chosen,
    }
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "a share of the photo, 0 to 1"
)]
fn share(at: f64, side: f64) -> f32 {
    (at / side.max(1.0)) as f32
}

impl Measuring {
    fn list(&self) -> &[Figure] {
        self.at
            .as_ref()
            .and_then(|(place, _)| self.figures.get(place))
            .map_or(&[], Vec::as_slice)
    }

    fn list_mut(&mut self) -> Option<&mut Vec<Figure>> {
        let (place, _) = self.at.as_ref()?;
        Some(self.figures.entry(place.clone()).or_default())
    }

    fn size(&self) -> Option<(f64, f64)> {
        self.at.as_ref().map(|(_, size)| *size)
    }

    fn read(&self) -> Option<&Gauge> {
        self.gauge.as_ref()?.as_ref().ok().map(|gauge| &**gauge)
    }

    /// The scale in force: the person's, else the file's.
    fn scale(&self) -> Scale {
        self.at
            .as_ref()
            .and_then(|((path, _), _)| self.own.get(path))
            .or_else(|| self.read().map(|gauge| &gauge.scale))
            .cloned()
            .unwrap_or_default()
    }

    fn unit_of_values(&self) -> &str {
        self.read().map_or("", |gauge| gauge.values.unit.as_str())
    }

    /// Works out what the pixels within figure `n` come to, once their values are read.
    fn sum_up(&mut self, n: usize) {
        let gauge = match self.gauge.take() {
            Some(Ok(gauge)) => gauge,
            other => {
                self.gauge = other;
                return;
            }
        };
        let height = usize::try_from(gauge.size.1).unwrap_or(0);
        if let Some(figure) = self.list_mut().and_then(|list| list.get_mut(n)) {
            figure.read(&gauge.values, height);
        }
        self.gauge = Some(Ok(gauge));
    }

    /// Works out what the pixels within each figure that lacks it come to.
    fn sum_missing(&mut self) {
        for n in 0..self.list().len() {
            if self.list()[n].stats.is_none() {
                self.sum_up(n);
            }
        }
    }

    /// Lets go of the figure being drawn and of what is held or chosen.
    fn let_go(&mut self) {
        self.draft = None;
        self.held = None;
        self.chosen = None;
        self.drop_unsaid();
    }

    /// A note nothing was written in goes.
    fn drop_unsaid(&mut self) {
        let unsaid = |figure: &Figure| figure.kind == Kind::Note && figure.words.is_empty();
        if self.list().iter().any(unsaid) {
            self.chosen = None;
            if let Some(list) = self.list_mut() {
                list.retain(|figure| !unsaid(figure));
            }
        }
    }

    /// Writes `words` beside the figure chosen; a note without any goes.
    fn write(&mut self, words: &str) {
        let Some(n) = self.chosen else {
            return;
        };
        if let Some(figure) = self.list_mut().and_then(|list| list.get_mut(n)) {
            figure.words = one_line(words);
            self.kept.changed = true;
        }
        self.drop_unsaid();
    }

    /// The frames of the photo shown that have figures, in their order.
    fn marked(&self) -> Vec<(usize, usize)> {
        let Some(((path, _), _)) = self.at.as_ref() else {
            return Vec::new();
        };
        let mut frames: Vec<(usize, usize)> = self
            .figures
            .iter()
            .filter(|((of, _), list)| of == path && !list.is_empty())
            .map(|((_, frame), list)| (*frame, list.len()))
            .collect();
        frames.sort_unstable();
        frames
    }

    /// The pointer went down at `at`, `slack` being how near counts as touching.
    fn press(&mut self, kind: Kind, at: Point, slack: f64, straight_on: bool) {
        let Some(size) = self.size() else {
            return;
        };
        if let Some(draft) = self.draft.as_mut() {
            if draft.hangs {
                draft.lead(at, straight_on, size);
                draft.pressed = None;
            } else {
                draft.figure.points.extend([at, at]);
                draft.pressed = Some(at);
                draft.hangs = true;
            }
            return;
        }
        let list = self.list();
        // The chosen figure's points first, then the ends of any other, then any line.
        let of = |n: usize| list.get(n).map(|figure| (n, figure));
        let near = |(n, figure): (usize, &Figure)| {
            figure
                .handles()
                .iter()
                .enumerate()
                .find(|&(_, &handle)| apart(handle, at) <= slack)
                .map(|(place, handle)| (n, place, (handle.0 - at.0, handle.1 - at.1)))
        };
        let handle = self.chosen.and_then(of).and_then(near).or_else(|| {
            list.iter()
                .enumerate()
                .rev()
                // The corners of an ellipse's box lie off its line and show only when chosen.
                .filter(|(_, figure)| figure.kind != Kind::Ellipse)
                .find_map(near)
        });
        let whole = || {
            list.iter()
                .enumerate()
                .rev()
                .find(|(_, figure)| figure.touches(at, slack))
                .map(|(n, _)| n)
        };
        if let Some((n, handle, off)) = handle {
            self.held = Some(Held::Handle(n, handle, off));
            self.chosen = Some(n);
        } else if let Some(n) = whole() {
            self.held = Some(Held::Whole(n, at));
            self.chosen = Some(n);
        } else {
            self.chosen = None;
            let points = if matches!(kind, Kind::Outline | Kind::Note) {
                vec![at]
            } else {
                vec![at, at]
            };
            self.draft = Some(Draft {
                figure: Figure::new(kind, points),
                pressed: Some(at),
                hangs: true,
                apart: 1.0,
            });
        }
    }

    /// The pointer moved to `at`, its button `down` or not; whether anything changed.
    fn moved(&mut self, at: Point, slack: f64, straight_on: bool, down: bool) -> bool {
        let Some(size) = self.size() else {
            return false;
        };
        // The button went up where the window did not see it, as when the photo was zoomed
        // under the pointer: what was held stays where it is.
        if !down && self.let_drop() {
            return true;
        }
        if let Some(draft) = self.draft.as_mut() {
            if draft.figure.kind == Kind::Outline {
                let points = &mut draft.figure.points;
                let far = points
                    .last()
                    .is_none_or(|&last| apart(last, at) >= (slack / 6.0).max(0.5) * draft.apart);
                if far {
                    points.push(at);
                }
                // A long one goes on with every other of its points.
                if points.len() > MOST_POINTS {
                    let mut n = 0;
                    points.retain(|_| {
                        n += 1;
                        n % 2 == 1
                    });
                    draft.apart *= 2.0;
                }
                return far;
            }
            if draft.hangs {
                draft.lead(at, straight_on, size);
            }
            return draft.hangs;
        }
        match self.held {
            Some(Held::Handle(n, handle, off)) => {
                let at = within((at.0 + off.0, at.1 + off.1), size);
                let Some(figure) = self.list_mut().and_then(|list| list.get_mut(n)) else {
                    return false;
                };
                let to = match figure.across(handle).filter(|_| straight_on) {
                    Some(from) => held_within(from, straight(from, at), size),
                    None => at,
                };
                figure.put(handle, to);
                true
            }
            Some(Held::Whole(n, from)) => {
                let by = (at.0 - from.0, at.1 - from.1);
                let Some(figure) = self.list_mut().and_then(|list| list.get_mut(n)) else {
                    return false;
                };
                // A click that only chooses it moves nothing.
                if by != (0.0, 0.0) {
                    figure.shift(by, size);
                    self.held = Some(Held::Whole(n, at));
                }
                true
            }
            None => false,
        }
    }

    /// Lets go of a figure held where it is, which changed it; whether there was one.
    fn put_down(&mut self) -> bool {
        let Some(Held::Handle(n, ..) | Held::Whole(n, _)) = self.held.take() else {
            return false;
        };
        self.sum_up(n);
        self.kept.changed = true;
        true
    }

    /// Lets go of a figure held, or of an outline being drawn, where it is; whether there was
    /// one.
    fn let_drop(&mut self) -> bool {
        if self.put_down() {
            return true;
        }
        let drawn = self
            .draft
            .take_if(|draft| draft.figure.kind == Kind::Outline);
        let dropped = drawn.is_some();
        if let Some(draft) = drawn {
            self.finish(draft.figure);
        }
        dropped
    }

    /// The pointer was let go at `at`.
    fn release(&mut self, at: Point, slack: f64, straight_on: bool) {
        let Some(size) = self.size() else {
            return;
        };
        if self.held.is_some() {
            self.moved(at, slack, straight_on, true);
        }
        if self.let_drop() {
            return;
        }
        let Some(mut draft) = self.draft.take() else {
            return;
        };
        let Some(most) = draft.figure.kind.points() else {
            return;
        };
        if !draft.hangs {
            self.draft = Some(draft);
            return;
        }
        if draft.figure.kind == Kind::Note {
            draft.lead(at, false, size);
            self.finish(draft.figure);
            return;
        }
        // A click only starts the line: its end hangs on the pointer until the next one.
        if draft
            .pressed
            .take()
            .is_some_and(|from| apart(from, at) < slack)
        {
            self.draft = Some(draft);
            return;
        }
        draft.lead(at, straight_on, size);
        if draft.figure.points.len() == most {
            self.finish(draft.figure);
            return;
        }
        if draft.figure.kind == Kind::Lines {
            // The first line stands; the next press starts the other.
            draft.hangs = false;
        } else if let Some(&last) = draft.figure.points.last() {
            draft.figure.points.push(last);
        }
        self.draft = Some(draft);
    }

    /// Keeps a figure drawn whole, and chooses it; one of no size goes.
    fn finish(&mut self, mut figure: Figure) {
        figure.settle();
        if !figure.whole() {
            return;
        }
        let full = self.list().len() >= MOST_FIGURES;
        let Some(list) = self.list_mut().filter(|_| !full) else {
            self.full = full;
            return;
        };
        list.push(figure);
        let n = list.len() - 1;
        self.chosen = Some(n);
        self.sum_up(n);
        self.kept.changed = true;
    }

    fn remove(&mut self) -> bool {
        let Some(n) = self.chosen.take() else {
            return false;
        };
        self.held = None;
        let Some(list) = self.list_mut().filter(|list| n < list.len()) else {
            return false;
        };
        list.remove(n);
        self.kept.changed = true;
        true
    }

    /// Follows files to the names they were given, all at once: in a swap one takes the name
    /// another leaves.
    pub(super) fn follow_renames(&mut self, moves: &[(PathBuf, PathBuf)]) {
        let moves: HashMap<&PathBuf, &PathBuf> =
            moves.iter().map(|(from, to)| (from, to)).collect();
        // A file that takes the name of one long gone has nothing of that one's.
        for to in moves.values().filter(|to| !moves.contains_key(*to)) {
            self.forget(to);
            self.held_then.remove(*to);
        }
        let now = |path: PathBuf| moves.get(&path).map_or(path, |to| (*to).clone());
        self.own = std::mem::take(&mut self.own)
            .into_iter()
            .map(|(path, scale)| (now(path), scale))
            .collect();
        self.held_then = std::mem::take(&mut self.held_then)
            .into_iter()
            .map(|(path, content)| (now(path), content))
            .collect();
        self.figures = std::mem::take(&mut self.figures)
            .into_iter()
            .map(|((path, frame), list)| ((now(path), frame), list))
            .collect();
        self.kept.follow(now);
        if let Some(((path, _), _)) = self.at.as_mut() {
            *path = now(std::mem::take(path));
        }
    }

    /// Lets go of what was measured on a file whose picture was replaced.
    pub(super) fn forget(&mut self, path: &Path) {
        self.figures.retain(|(kept, _), _| kept != path);
        self.own.remove(path);
        self.kept.forget(path);
        if self
            .at
            .as_ref()
            .is_some_and(|((shown, _), _)| shown == path)
        {
            self.let_go();
        }
    }
}

impl Draft {
    /// Puts the last point at `at` in a photo of `size`, straight from the one before where
    /// asked.
    fn lead(&mut self, at: Point, straight_on: bool, size: (f64, f64)) {
        let kind = self.figure.kind;
        let points = &mut self.figure.points;
        let count = points.len();
        let to = match (points.get(count.wrapping_sub(2)), straight_on) {
            (Some(&from), true) if !kind.is_area() => held_within(from, straight(from, at), size),
            _ => at,
        };
        if let Some(last) = points.last_mut() {
            *last = to;
        }
    }
}

/// `at` held within a photo of this size.
fn within((x, y): Point, (width, height): (f64, f64)) -> Point {
    (x.clamp(0.0, width), y.clamp(0.0, height))
}

impl Library {
    /// Lets go of what was being drawn, as another picture shows or the tools close; what was
    /// typed so far beside a mark is meant.
    fn leave_marks(&mut self, ui: &Main) {
        self.take_words(ui);
        self.measuring.put_down();
        self.keep_marks(ui);
        self.measuring.let_go();
    }

    /// Lets go of the picture that shows, as another is chosen or the window closes: what was
    /// drawn on it is kept.
    fn leave_picture(&mut self, ui: &Main) {
        self.leave_marks(ui);
        if let Some(((path, _), _)) = self.measuring.at.clone() {
            self.keep_unkept(ui, Some(&path));
        }
    }

    /// The frame that now shows, of a file that held this as it was read: its figures show, and
    /// its scale is asked for.
    pub(super) fn measure_frame(&mut self, ui: &Main, frame: usize, content: Option<Content>) {
        let Some((path, (width, height))) = self.selected.clone().zip(self.photo_size) else {
            return;
        };
        self.leave_marks(ui);
        self.measuring.waiting = false;
        // Another picture was put there since: what was measured was on the one before.
        if let Some(content) = content
            && self
                .measuring
                .held_then
                .insert(path.clone(), content)
                .is_some_and(|before| before != content)
        {
            self.measuring.forget(&path);
        }
        // The marks of another frame of the same photo are there already.
        let anew = self
            .measuring
            .at
            .as_ref()
            .is_none_or(|((before, _), _)| *before != path);
        self.measuring.at = Some(((path, frame), (f64::from(width), f64::from(height))));
        self.measuring.gauge = None;
        if anew {
            self.ask_marks(ui);
        } else {
            self.ask_unread_marks(ui);
        }
        self.ask_gauge(ui);
        self.show_figures(ui);
    }

    /// Another file is chosen: nothing can be measured until its picture shows.
    pub(super) fn measure_nothing(&mut self, ui: &Main) {
        self.leave_picture(ui);
        self.measuring.at = None;
        self.measuring.gauge = None;
        self.measuring.waiting = self
            .selected
            .as_deref()
            .is_some_and(|path| files::kind_of(path) == Some(files::FileKind::Photo));
        self.show_figures(ui);
    }

    /// The photo chosen could not be read: there is nothing to measure.
    pub(super) fn measure_no_picture(&mut self, ui: &Main) {
        self.measuring.waiting = false;
        self.show_figures(ui);
    }

    /// The file at `path` was written over: with another `picture`, which has none of the
    /// figures drawn on the one before, or with other metadata only, which leaves them. What it
    /// held stays known in the first case, so what is drawn on the picture before, while it
    /// still shows, goes with it.
    pub(super) fn measured_replaced(&mut self, ui: &Main, path: &Path, picture: bool) {
        if picture {
            self.measuring.forget(path);
            self.show_figures(ui);
        } else {
            // It holds other metadata now, and its marks went along.
            let held_then = &mut self.measuring.held_then;
            if held_then.get(path) != Some(&kept::ELSEWHERE) {
                held_then.remove(path);
            }
            self.marks_moved(path);
        }
    }

    /// Asks for the scale and the values of the frame shown, while Measure is on.
    fn ask_gauge(&self, ui: &Main) {
        if let Some(((_, frame), _)) = self.measuring.at.as_ref()
            && self.measuring.gauge.is_none()
            && ui.global::<Measure>().get_on()
        {
            self.send(ui, Request::Gauge(self.selection_id(), *frame));
        }
    }

    /// The scale and the values of the frame asked for arrived.
    pub(super) fn gauged(&mut self, ui: &Main, frame: usize, gauge: Result<Box<Gauge>, String>) {
        let measuring = &mut self.measuring;
        if measuring.at.as_ref().map(|((_, shown), _)| *shown) != Some(frame) {
            return;
        }
        measuring.gauge = Some(gauge);
        measuring.sum_missing();
        self.show_figures(ui);
    }

    /// Measure was turned on or off.
    fn measure_switched(&mut self, ui: &Main) {
        self.leave_marks(ui);
        if ui.global::<Measure>().get_on() {
            // One tool at a time takes the pointer over the photo.
            ui.global::<PixelInfo>().set_on(false);
            self.ask_gauge(ui);
            self.say_refused(ui);
        } else {
            // The values of a large photo are let go with the tools.
            self.measuring.gauge = None;
        }
        self.show_figures(ui);
    }

    fn show_figures(&self, ui: &Main) {
        let window = ui.global::<Measure>();
        let measuring = &self.measuring;
        let size = measuring.size();
        window.set_ready(size.is_some());
        window.set_waiting(size.is_none() && measuring.waiting);
        let (width, height) = size.unwrap_or((1.0, 1.0));
        #[expect(clippy::cast_possible_truncation, reason = "a photo's size in pixels")]
        {
            window.set_width(width as f32);
            window.set_height(height as f32);
        }
        let unit = Unit::from_index(window.get_unit());
        let scale = measuring.scale();
        let values = measuring.unit_of_values();
        let chosen = measuring.chosen;
        let draft = measuring.draft.as_ref().map(|draft| &draft.figure);
        let list: Vec<MeasureFigure> = measuring
            .list()
            .iter()
            .enumerate()
            .map(|(n, figure)| (figure, Some(n) == chosen))
            .chain(draft.map(|figure| (figure, true)))
            .map(|(figure, on)| {
                shown(
                    figure,
                    (width, height),
                    figure.label(&scale, unit, values),
                    on,
                )
            })
            .collect();
        let handles: Vec<MeasureHandle> = measuring
            .list()
            .iter()
            .enumerate()
            .map(|(n, figure)| (figure, Some(n) == chosen))
            .chain(draft.map(|figure| (figure, true)))
            .filter(|(figure, on)| *on || figure.kind != Kind::Ellipse)
            .flat_map(|(figure, on)| {
                figure
                    .handles()
                    .into_iter()
                    .map(move |(x, y)| MeasureHandle {
                        x: share(x, width),
                        y: share(y, height),
                        chosen: on,
                    })
            })
            .collect();
        window.set_figures(Rc::new(VecModel::from(list)).into());
        window.set_handles(Rc::new(VecModel::from(handles)).into());
        let kind = chosen
            .and_then(|n| measuring.list().get(n))
            .map(|figure| figure.kind);
        window.set_chosen(kind.is_some());
        if kind.is_none() {
            window.set_writing(false);
        }
        window.set_marks(self.said_marks().into());
        window.set_length_chosen(kind == Some(Kind::Length));
        if kind != Some(Kind::Length) {
            window.set_asking(false);
        }
        let own = measuring
            .at
            .as_ref()
            .is_some_and(|((path, _), _)| measuring.own.contains_key(path));
        window.set_own_scale(own);
        window.set_scale(
            match &measuring.gauge {
                None if !own => "Reading the scale from the file…".to_owned(),
                Some(Err(error)) if !own => {
                    format!("The scale could not be read, so lengths are in pixels: {error}")
                }
                _ => scale.text(),
            }
            .into(),
        );
    }

    /// How many marks the photo has and where, for the button that shows them.
    fn said_marks(&self) -> String {
        let marked = self.measuring.marked();
        let count: usize = marked.iter().map(|(_, count)| count).sum();
        let mut said = match count {
            0 => return String::new(),
            1 => "1 mark".to_owned(),
            _ => format!("{count} marks"),
        };
        if self.frames.1 > 1 {
            const NAMED: usize = 4;
            let named: Vec<String> = marked
                .iter()
                .take(NAMED)
                .map(|(frame, _)| (frame + 1).to_string())
                .collect();
            let more = if marked.len() > NAMED { "…" } else { "" };
            said.push_str(&format!(" on {}{more}", named.join(", ")));
        }
        said
    }

    /// Shows the marks of the photo: with the tools, on this frame or the next that has some.
    fn switch_marks(&mut self, ui: &Main) {
        ui.global::<Measure>().set_on(true);
        self.measure_switched(ui);
        let marked = self.measuring.marked();
        let here = self.frames.0;
        if let Some((next, _)) = marked
            .iter()
            .find(|(frame, _)| *frame >= here)
            .or(marked.first())
            && *next != here
        {
            self.go_to_frame(ui, *next);
        }
    }

    /// Asks for the words beside the figure chosen.
    fn ask_words(&self, ui: &Main) {
        let window = ui.global::<Measure>();
        let measuring = &self.measuring;
        if let Some(figure) = measuring.chosen.and_then(|n| measuring.list().get(n)) {
            window.set_words(figure.words.as_str().into());
            window.set_asking(false);
            window.set_writing(true);
        }
    }

    /// Takes what was written beside the figure chosen, while it is asked for.
    fn take_words(&mut self, ui: &Main) {
        let window = ui.global::<Measure>();
        if window.get_writing() {
            window.set_writing(false);
            self.measuring.write(&window.get_words());
        }
    }

    /// What the lengths drawn rest on, where that would mislead unsaid.
    fn caution(&self) -> Option<String> {
        self.measuring
            .list()
            .iter()
            .any(|figure| figure.kind.measures())
            .then(|| self.measuring.scale().caution())
            .flatten()
    }

    /// Takes the length typed for the line chosen as the photo's scale.
    fn set_measure_scale(&mut self, ui: &Main) {
        let window = ui.global::<Measure>();
        let measuring = &mut self.measuring;
        let line = measuring
            .chosen
            .and_then(|n| measuring.list().get(n))
            .filter(|figure| figure.kind == Kind::Length)
            .map(|figure| (figure.points[0], figure.points[1]));
        let typed = parse_length(&window.get_known(), Unit::from_index(window.get_unit()));
        let Some(length) = typed else {
            window.set_problem("Type a length, such as 50 mm, 5 cm or 2 in.".into());
            return;
        };
        let set = line.and_then(|(from, to)| measuring.scale().set_by(from, to, length));
        match (set, measuring.at.as_ref()) {
            (Some(scale), Some(((path, _), _))) => {
                measuring.own.insert(path.clone(), scale);
                measuring.kept.changed = true;
                window.set_asking(false);
                self.show_figures(ui);
            }
            _ => window.set_problem("That length cannot be this line's.".into()),
        }
    }

    /// The figures of the frame shown, as they are drawn on a picture for good.
    fn drawn(&self, ui: &Main) -> Vec<Drawn> {
        let unit = Unit::from_index(ui.global::<Measure>().get_unit());
        let scale = self.measuring.scale();
        let values = self.measuring.unit_of_values();
        let (width, height) = self.measuring.size().unwrap_or((1.0, 1.0));
        let ring = width.min(height) * 0.006;
        self.measuring
            .list()
            .iter()
            .map(|figure| Drawn {
                lines: match figure.points[..] {
                    // The window shows a note's place by a round point.
                    [(x, y)] => {
                        let corners = [(x - ring, y - ring), (x + ring, y + ring)];
                        Figure::new(Kind::Ellipse, corners.to_vec()).lines()
                    }
                    _ => figure.lines(),
                },
                label: figure.label(&scale, unit, values),
                place: figure.label_place().unwrap_or_default(),
            })
            .collect()
    }
}

/// Connects the tools over the photo to what the library measures.
pub(super) fn wire(ui: &Main, state: &Rc<RefCell<Library>>) {
    let window = ui.global::<Measure>();
    // Runs `act` on the library and shows what came of it.
    let acting = {
        let (weak, library) = (ui.as_weak(), state.clone());
        move |act: &dyn Fn(&mut Library, &Main) -> bool| -> bool {
            let Some(ui) = weak.upgrade() else {
                return false;
            };
            let mut library = library.borrow_mut();
            let changed = act(&mut library, &ui);
            if changed {
                library.show_figures(&ui);
            }
            library.keep_marks(&ui);
            if std::mem::take(&mut library.measuring.full) {
                let said = format!("One photo or frame keeps up to {MOST_FIGURES} marks.");
                ui.set_browser_status(said.into());
            }
            changed
        }
    };
    let at = |library: &Library, x: f32, y: f32, near: f32| {
        let (width, height) = library.measuring.size()?;
        let point = (f64::from(x) * width, f64::from(y) * height);
        // Across a window of no width yet, the shares are no numbers.
        (point.0.is_finite() && point.1.is_finite())
            .then(|| (within(point, (width, height)), f64::from(near) * width))
    };
    let act = acting.clone();
    window.on_pressed(move |x, y, near, shift| {
        act(&|library, ui| {
            let kind = Kind::from_index(ui.global::<Measure>().get_tool());
            let Some(((point, slack), kind)) = at(library, x, y, near).zip(kind) else {
                return false;
            };
            // What was typed so far is meant.
            library.take_words(ui);
            library.measuring.drop_unsaid();
            library.measuring.press(kind, point, slack, shift);
            true
        });
    });
    let act = acting.clone();
    window.on_moved(move |x, y, near, shift, down| {
        act(&|library, _| match at(library, x, y, near) {
            Some((point, slack)) => library.measuring.moved(point, slack, shift, down),
            None => false,
        });
    });
    let act = acting.clone();
    window.on_released(move |x, y, near, shift| {
        act(&|library, ui| {
            let Some((point, slack)) = at(library, x, y, near) else {
                return false;
            };
            let before = library.measuring.list().len();
            library.measuring.release(point, slack, shift);
            // A note is nothing without its words, and an arrow is there for them.
            let drawn = library.measuring.list().len() > before;
            if drawn && !library.measuring.list()[before].kind.measures() {
                library.ask_words(ui);
            }
            true
        });
    });
    let act = acting.clone();
    window.on_tool_picked(move || {
        act(&|library, _| {
            library.measuring.draft = None;
            true
        });
    });
    let act = acting.clone();
    window.on_unit_picked(move || {
        act(&|_, ui| {
            ui.invoke_preferences_changed();
            true
        });
    });
    let act = acting.clone();
    window.on_remove(move || {
        act(&|library, _| library.measuring.remove());
    });
    let act = acting.clone();
    window.on_clear(move || {
        act(&|library, _| {
            library.measuring.let_go();
            if let Some(list) = library.measuring.list_mut() {
                list.clear();
            }
            library.measuring.kept.changed = true;
            true
        });
    });
    let act = acting.clone();
    window.on_set_scale(move || {
        act(&|library, ui| {
            library.set_measure_scale(ui);
            false
        });
    });
    let act = acting.clone();
    window.on_reset_scale(move || {
        act(&|library, _| {
            let path = library.measuring.at.as_ref().map(|((path, _), _)| path);
            if let Some(path) = path.cloned() {
                library.measuring.own.remove(&path);
                library.measuring.kept.changed = true;
            }
            true
        });
    });
    let act = acting.clone();
    window.on_copy(move || {
        act(&|library, ui| {
            let unit = Unit::from_index(ui.global::<Measure>().get_unit());
            let scale = library.measuring.scale();
            let values = library.measuring.unit_of_values();
            let text: String = library
                .measuring
                .list()
                .iter()
                .map(|figure| figure.sentence(&scale, unit, values) + "\n")
                .chain(library.caution())
                .collect();
            let count = library.measuring.list().len();
            let done = if count == 1 {
                "Copied the text of the mark.".to_owned()
            } else {
                format!("Copied the text of {count} marks.")
            };
            copy_text(ui, text.trim_end(), &done);
            false
        });
    });
    let act = acting.clone();
    window.on_write(move || {
        act(&|library, ui| {
            library.ask_words(ui);
            false
        });
    });
    let act = acting.clone();
    window.on_written(move || {
        act(&|library, ui| {
            library.take_words(ui);
            true
        });
    });
    let act = acting.clone();
    window.on_leave(move || {
        act(&|library, ui| {
            library.leave_picture(ui);
            library.keep_unkept(ui, None);
            false
        });
    });
    let act = acting.clone();
    window.on_unwritten(move || {
        act(&|library, ui| {
            ui.global::<Measure>().set_writing(false);
            library.measuring.drop_unsaid();
            true
        });
    });
    let act = acting.clone();
    window.on_show_marks(move || {
        act(&|library, ui| {
            library.switch_marks(ui);
            false
        });
    });
    let act = acting.clone();
    window.on_save(move || {
        act(&|library, ui| {
            if let Some(((_, frame), _)) = library.measuring.at.as_ref() {
                let request = Request::SaveMeasured(
                    library.selection_id(),
                    *frame,
                    library.drawn(ui),
                    library.caution(),
                );
                library.send(ui, request);
            }
            false
        });
    });
    let act = acting.clone();
    window.on_switched(move || {
        act(&|library, ui| {
            library.measure_switched(ui);
            false
        });
    });
    window.on_key(move |key| {
        let key = key.to_string();
        let is = |wanted: slint::platform::Key| key == slint::SharedString::from(wanted).as_str();
        use slint::platform::Key;
        if is(Key::Delete) || is(Key::Backspace) {
            // Taken also with nothing chosen: over the measured photo it never means the file.
            acting(&|library, _| {
                library.measuring.draft = None;
                library.measuring.remove();
                true
            });
            return true;
        }
        if !is(Key::Escape) {
            return false;
        }
        // Esc goes back one step at a time: the figure being drawn, the one chosen, the tools.
        acting(&|library, ui| {
            let window = ui.global::<Measure>();
            library.measuring.put_down();
            if window.get_asking() {
                window.set_asking(false);
            } else if window.get_writing() {
                window.set_writing(false);
                library.measuring.drop_unsaid();
            } else if library.measuring.draft.take().is_none()
                && library.measuring.chosen.take().is_none()
            {
                window.set_on(false);
                library.measure_switched(ui);
            }
            true
        })
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn measuring() -> Measuring {
        Measuring {
            at: Some((("scan.dcm".into(), 0), (200.0, 100.0))),
            ..Measuring::default()
        }
    }

    /// Presses at the first point, moves through the others and lets go at the last.
    fn drag(measuring: &mut Measuring, kind: Kind, points: &[Point]) {
        measuring.press(kind, points[0], 3.0, false);
        for &point in &points[1..] {
            measuring.moved(point, 3.0, false, true);
        }
        measuring.release(points[points.len() - 1], 3.0, false);
    }

    /// A press and a release in one place, the pointer brought there first.
    fn click(measuring: &mut Measuring, kind: Kind, at: Point) {
        measuring.moved(at, 3.0, false, false);
        drag(measuring, kind, &[at]);
    }

    #[test]
    fn a_line_is_drawn_by_a_drag_or_by_two_clicks() {
        let mut one = measuring();
        drag(&mut one, Kind::Length, &[(10.0, 10.0), (50.0, 10.0)]);
        let mut two = measuring();
        click(&mut two, Kind::Length, (10.0, 10.0));
        assert!(two.list().is_empty() && two.draft.is_some(), "hanging");
        click(&mut two, Kind::Length, (50.0, 10.0));
        for drawn in [&one, &two] {
            assert_eq!(drawn.list().len(), 1);
            assert_eq!(drawn.list()[0].points, [(10.0, 10.0), (50.0, 10.0)]);
            assert_eq!(drawn.chosen, Some(0));
            assert!(drawn.draft.is_none());
        }
        // Shift draws it straight.
        one.press(Kind::Length, (10.0, 50.0), 3.0, true);
        one.release((60.0, 53.0), 3.0, true);
        let points = &one.list()[1].points;
        assert!((points[1].1 - 50.0).abs() < 1e-9, "{points:?}");
    }

    #[test]
    fn angles_and_two_lines_take_their_points_by_clicks_and_drags() {
        let mut angle = measuring();
        for at in [(10.0, 10.0), (50.0, 10.0), (50.0, 60.0)] {
            click(&mut angle, Kind::Angle, at);
        }
        let corner = [(10.0, 10.0), (50.0, 10.0), (50.0, 60.0)];
        assert_eq!(angle.list()[0].points, corner);
        // The first arm dragged, the other end clicked.
        let mut angle = measuring();
        drag(&mut angle, Kind::Angle, &corner[..2]);
        assert!(angle.list().is_empty(), "the other arm is still to come");
        click(&mut angle, Kind::Angle, corner[2]);
        assert_eq!(angle.list()[0].points, corner);

        let ends = [(10.0, 10.0), (90.0, 20.0), (10.0, 80.0), (90.0, 60.0)];
        let mut dragged = measuring();
        drag(&mut dragged, Kind::Lines, &ends[..2]);
        assert!(
            !dragged.moved((30.0, 30.0), 3.0, false, false),
            "the first stands"
        );
        drag(&mut dragged, Kind::Lines, &ends[2..]);
        let mut clicked = measuring();
        for at in ends {
            click(&mut clicked, Kind::Lines, at);
        }
        for drawn in [&dragged, &clicked] {
            assert_eq!(drawn.list().len(), 1);
            assert_eq!(drawn.list()[0].points, ends);
        }
    }

    #[test]
    fn a_figure_is_chosen_moved_changed_and_removed() {
        let mut m = measuring();
        drag(&mut m, Kind::Length, &[(10.0, 10.0), (50.0, 10.0)]);
        drag(&mut m, Kind::Length, &[(10.0, 60.0), (50.0, 60.0)]);
        // Taken by its middle a little beside the line, the whole moves by as much as the
        // pointer does.
        drag(&mut m, Kind::Length, &[(30.0, 12.0), (40.0, 22.0)]);
        assert_eq!(m.list()[0].points, [(20.0, 20.0), (60.0, 20.0)]);
        assert_eq!((m.chosen, m.list().len()), (Some(0), 2));
        // Taken by an end, that end alone moves, and does not jump to the pointer.
        drag(&mut m, Kind::Length, &[(61.0, 21.0), (81.0, 21.0)]);
        assert_eq!(m.list()[0].points, [(20.0, 20.0), (80.0, 20.0)]);
        // Nothing leaves the picture.
        drag(&mut m, Kind::Length, &[(50.0, 20.0), (50.0, -90.0)]);
        assert_eq!(m.list()[0].points, [(20.0, 0.0), (80.0, 0.0)]);
        assert!(m.remove() && !m.remove(), "one goes, then none is chosen");
        assert_eq!(m.list().len(), 1);
        // A press and release with no size leaves no figure, and an outline needs an area.
        drag(&mut m, Kind::Outline, &[(100.0, 50.0), (101.0, 50.0)]);
        assert_eq!(m.list().len(), 1);
        drag(
            &mut m,
            Kind::Outline,
            &[(100.0, 20.0), (140.0, 20.0), (140.0, 60.0), (100.0, 60.0)],
        );
        assert_eq!(m.list().len(), 2);
        assert!((m.list()[1].points.len()) >= 4);
    }

    #[test]
    fn figures_and_a_set_scale_follow_a_renamed_file() {
        let mut m = measuring();
        drag(&mut m, Kind::Length, &[(10.0, 10.0), (50.0, 10.0)]);
        let set = m.scale().set_by((10.0, 10.0), (50.0, 10.0), 20.0);
        m.own.insert("scan.dcm".into(), set.unwrap());
        // All at once: another file takes the name this one leaves, with nothing of its own.
        m.follow_renames(&[
            ("a.dcm".into(), "scan.dcm".into()),
            ("scan.dcm".into(), "knee.dcm".into()),
        ]);
        // The name a file long gone had comes with none of its scale.
        m.own.insert("old.dcm".into(), Scale::default());
        m.follow_renames(&[("b.dcm".into(), "old.dcm".into())]);
        assert_eq!(m.own.keys().collect::<Vec<_>>(), [Path::new("knee.dcm")]);
        assert_eq!(m.list().len(), 1);
        let label = m.list()[0].label(&m.scale(), Unit::Millimetres, "");
        assert_eq!(label, "20.0 mm");
        m.forget(Path::new("knee.dcm"));
        assert!(m.list().is_empty() && m.own.is_empty());
    }

    #[test]
    fn a_figure_is_let_go_when_the_button_went_up_unseen() {
        let mut m = measuring();
        drag(&mut m, Kind::Length, &[(10.0, 10.0), (50.0, 10.0)]);
        m.press(Kind::Length, (30.0, 10.0), 3.0, false);
        assert!(m.moved((30.0, 20.0), 3.0, false, true));
        m.moved((90.0, 90.0), 3.0, false, false);
        m.moved((95.0, 95.0), 3.0, false, false);
        assert_eq!(m.list()[0].points, [(10.0, 20.0), (50.0, 20.0)]);
        // An outline ends there.
        m.press(Kind::Outline, (100.0, 20.0), 3.0, false);
        for at in [(140.0, 20.0), (140.0, 60.0)] {
            m.moved(at, 3.0, false, true);
        }
        m.moved((150.0, 90.0), 3.0, false, false);
        assert!(m.draft.is_none());
        assert_eq!(m.list()[1].points.len(), 3);
    }

    #[test]
    fn a_long_outline_goes_on_to_its_end() {
        let mut m = measuring();
        // Round a box of 180 × 80 again and again, a step of half a pixel at a time.
        let mut round: Vec<Point> = Vec::new();
        for _ in 0..12 {
            round.extend((0..360).map(|n| (10.0 + f64::from(n) / 2.0, 10.0)));
            round.extend((0..160).map(|n| (190.0, 10.0 + f64::from(n) / 2.0)));
            round.extend((0..360).map(|n| (190.0 - f64::from(n) / 2.0, 90.0)));
            round.extend((0..160).map(|n| (10.0, 90.0 - f64::from(n) / 2.0)));
        }
        drag(&mut m, Kind::Outline, &round);
        let figure = &m.list()[0];
        assert!(figure.points.len() <= MOST_POINTS);
        let label = figure.label(&Scale::default(), Unit::Millimetres, "");
        let area: f64 = label.split(' ').next().unwrap().parse().unwrap();
        assert!((area - 14_400.0).abs() < 150.0, "{label}");
    }

    #[test]
    fn a_failed_reading_stays_said_after_a_figure_is_drawn() {
        let mut m = measuring();
        m.gauge = Some(Err("gone".into()));
        drag(&mut m, Kind::Length, &[(10.0, 10.0), (50.0, 10.0)]);
        assert_eq!(m.gauge, Some(Err("gone".into())));
    }
}
