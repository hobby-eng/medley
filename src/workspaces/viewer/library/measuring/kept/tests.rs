//! Windows that draw and take away marks while others do, while pictures are still read, while
//! writing fails and files get other names: nothing drawn is lost, and nothing taken away is back.
use super::*;
use crate::medical::figures::{Figure, Kind};
use crate::medical::marks::{Known, tests::FOLDER};
use crate::workspaces::viewer::library::io::{
    Event,
    keeping::{Pictures, Source},
};
use std::cell::RefCell;
use std::collections::{BTreeSet, VecDeque};
use std::rc::Rc;
use std::sync::{atomic::Ordering, mpsc};

fn line(to: u32) -> Figure {
    Figure::new(Kind::Length, vec![(0.0, 0.0), (f64::from(to), 0.0)])
}

/// One running Medley: the thread that keeps marks, and what it is still to do for its windows.
#[derive(Default)]
struct Running {
    pictures: Pictures,
    tasks: VecDeque<(mpsc::Sender<Event>, Task)>,
}

type Medley = Rc<RefCell<Running>>;

/// Has the first task done; writing `fails` or not.
fn work(medley: &Medley, fails: bool) {
    let medley = &mut *medley.borrow_mut();
    let Some((events, task)) = medley.tasks.pop_front() else {
        return;
    };
    let there = FOLDER.with_borrow(Clone::clone);
    if fails && task.writes() {
        FOLDER.set(None);
    }
    keeping::run(&events, task, &mut medley.pictures);
    FOLDER.set(there);
}

/// Has everything done, and heard by the windows.
fn settle(medley: &Medley, windows: &mut [Window]) {
    while !medley.borrow().tasks.is_empty() {
        work(medley, false);
        for window in &mut *windows {
            while window.hear() {}
        }
    }
}

/// A window with one picture, as the library drives it.
struct Window {
    measuring: Measuring,
    path: PathBuf,
    shown: bool,
    selection: Arc<AtomicU64>,
    events: (mpsc::Sender<Event>, mpsc::Receiver<Event>),
    medley: Medley,
}

impl Window {
    fn new(path: &Path, medley: &Medley) -> Self {
        Self {
            measuring: Measuring::default(),
            path: path.to_path_buf(),
            shown: false,
            selection: Arc::default(),
            events: mpsc::channel(),
            medley: medley.clone(),
        }
    }

    fn give(&self, task: Task) {
        let task = (self.events.0.clone(), task);
        self.medley.borrow_mut().tasks.push_back(task);
    }

    fn ask(&mut self) {
        let chosen = (
            self.selection.load(Ordering::Relaxed),
            self.selection.clone(),
        );
        match self.measuring.reading(&self.path, chosen) {
            Ok(task) => self.give(task),
            Err(_) => assert_eq!(self.measuring.held_then[&self.path], ELSEWHERE),
        }
    }

    fn write(&mut self, path: &Path) {
        // Unread and under another name since, it is written once it was read.
        if let Ok(task) = self.measuring.writing(path) {
            self.give(task);
        }
    }

    /// Chooses the picture, which is at `path` now.
    fn select(&mut self, path: &Path) {
        if self.shown {
            return;
        }
        self.shown = true;
        self.path = path.to_path_buf();
        let content = Opened::at(path).unwrap().content().unwrap();
        let before = self.measuring.held_then.insert(self.path.clone(), content);
        if before.is_some_and(|before| before != content) {
            self.measuring.forget(path);
        }
        self.ask();
    }

    fn leave(&mut self) {
        self.shown = false;
        self.selection.fetch_add(1, Ordering::Relaxed);
        let sheets = self.measuring.kept.sheets.iter();
        let unkept: Vec<_> = sheets
            .filter(|(_, sheet)| sheet.unkept)
            .map(|(path, _)| path.clone())
            .collect();
        for path in unkept {
            self.write(&path);
        }
    }

    /// Writes the picture's file, whatever it holds, with other metadata; the window hears of it
    /// later.
    fn rewrite(&mut self, bytes: &str) {
        let source = |bytes: &[u8]| Source::of(&self.path, Known::holding(bytes)).unwrap();
        let from = source(&std::fs::read(&self.path).unwrap());
        replace(&self.path, bytes);
        self.give(Task::Rewrote(from, source(bytes.as_bytes())));
        let replaced = Event::Replaced(self.path.clone(), 0, true);
        self.events.0.send(replaced).unwrap();
    }

    /// Follows the picture to its new name.
    fn renamed(&mut self, to: &Path) {
        let from = std::mem::replace(&mut self.path, to.to_path_buf());
        self.measuring.follow_renames(&[(from, to.to_path_buf())]);
    }

    fn list(&mut self) -> &mut Vec<Figure> {
        let place = (self.path.clone(), 0);
        self.measuring.figures.entry(place).or_default()
    }

    /// The marks it has, by where they end.
    fn ends(&mut self) -> Vec<u32> {
        let ends = self.list().iter().map(|line| line.points[1].0);
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "drawn from a whole number"
        )]
        ends.map(|end| end.round() as u32).collect()
    }

    fn draw(&mut self, to: u32) {
        self.list().push(line(to));
        self.write(&self.path.clone());
    }

    fn remove(&mut self, to: u32) {
        let place = self.ends().iter().position(|end| *end == to).unwrap();
        self.list().remove(place);
        self.write(&self.path.clone());
    }

    /// Hears the next of what came of its tasks; whether there was any.
    fn hear(&mut self) -> bool {
        let Ok(event) = self.events.1.try_recv() else {
            return false;
        };
        match event {
            Event::MarksNotKept(picture, known) => self.measuring.not_kept(picture, known),
            Event::MarksElsewhere(picture) => {
                if let Some(path) = self.measuring.kept.path_of(picture) {
                    self.measuring.elsewhere(&path);
                    self.ask();
                }
            }
            Event::Replaced(path, ..) => {
                if self.measuring.held_then.get(&path) != Some(&ELSEWHERE) {
                    self.measuring.held_then.remove(&path);
                }
                // Gone under another name since, its marks stay as they are.
                if self.shown && self.path == path && path.exists() {
                    self.ask();
                }
            }
            Event::Marks(picture, read) => {
                let Some(path) = self.measuring.kept.path_of(picture) else {
                    return true;
                };
                let sheet = self.measuring.kept.sheet(&path);
                sheet.asked -= 1;
                let again = sheet.asked == 0 && sheet.read.is_none();
                match read {
                    Some(read) => {
                        if self.measuring.take(&path, read.unwrap()) {
                            self.write(&path);
                        }
                    }
                    None if again && self.shown && path == self.path => self.ask(),
                    None => {}
                }
            }
            _ => {}
        }
        true
    }
}

/// Puts a file that holds this in place of the one at `path`.
fn replace(path: &Path, bytes: &str) {
    let made = path.with_extension("made");
    std::fs::write(&made, bytes).unwrap();
    std::fs::rename(&made, path).unwrap();
}

/// A folder with a picture, and where its marks are kept.
fn place(name: &str) -> (PathBuf, PathBuf) {
    let home = crate::files::scratch_folder(&format!("kept-{name}"));
    let picture = home.join("a.dcm");
    std::fs::write(&picture, name).unwrap();
    FOLDER.set(Some(home.join("marks")));
    (home, picture)
}

/// The marks kept of the picture, by where they end.
fn kept(picture: &Path) -> BTreeSet<u32> {
    let medley = Medley::default();
    let mut window = Window::new(picture, &medley);
    window.select(picture);
    settle(&medley, std::slice::from_mut(&mut window));
    window.ends().into_iter().collect()
}

#[test]
fn what_was_taken_away_stays_away_after_writing_failed() {
    let (home, picture) = place("failed");
    let medley = Medley::default();
    let mut window = Window::new(&picture, &medley);
    window.select(&picture);
    window.draw(1);
    settle(&medley, std::slice::from_mut(&mut window));
    assert_eq!(kept(&picture), [1].into());
    window.remove(1);
    work(&medley, true);
    while window.hear() {}
    assert_eq!(kept(&picture), [1].into(), "that was not written");
    // Shown again, it is not back, and its going is written now.
    window.leave();
    window.select(&picture);
    settle(&medley, std::slice::from_mut(&mut window));
    assert!(window.ends().is_empty() && kept(&picture).is_empty());
    std::fs::remove_dir_all(home).unwrap();
}

#[test]
fn a_mark_changed_back_after_writing_failed_is_kept() {
    let (home, picture) = place("back");
    let medley = Medley::default();
    let mut window = Window::new(&picture, &medley);
    window.select(&picture);
    window.draw(1);
    settle(&medley, std::slice::from_mut(&mut window));
    // It becomes another while it is read again, and then what it was, but for a failed writing.
    window.leave();
    window.select(&picture);
    window.list().clear();
    window.draw(2);
    work(&medley, false);
    work(&medley, false);
    while window.hear() {}
    work(&medley, true);
    while window.hear() {}
    assert_eq!(kept(&picture), [2].into());
    window.list().clear();
    window.draw(1);
    settle(&medley, std::slice::from_mut(&mut window));
    assert_eq!(kept(&picture), [1].into());
    std::fs::remove_dir_all(home).unwrap();
}

#[test]
fn a_mark_another_window_took_away_is_not_written_back() {
    let (home, picture) = place("away");
    let (medley, another) = (Medley::default(), Medley::default());
    let mut window = Window::new(&picture, &medley);
    window.select(&picture);
    window.draw(1);
    window.leave();
    work(&medley, false);
    work(&medley, false);
    let mut other = Window::new(&picture, &another);
    other.select(&picture);
    settle(&another, std::slice::from_mut(&mut other));
    other.remove(1);
    work(&another, false);
    // The first draws another before it has read them again.
    window.select(&picture);
    window.draw(2);
    settle(&medley, std::slice::from_mut(&mut window));
    assert_eq!(window.ends(), [2]);
    assert_eq!(kept(&picture), [2].into());
    std::fs::remove_dir_all(home).unwrap();
}

#[test]
fn marks_are_kept_of_a_file_another_window_renamed() {
    let (home, picture) = place("renamed");
    let medley = Medley::default();
    let mut window = Window::new(&picture, &medley);
    window.select(&picture);
    settle(&medley, std::slice::from_mut(&mut window));
    let to = home.join("b.dcm");
    std::fs::rename(&picture, &to).unwrap();
    window.draw(1);
    work(&medley, true);
    while window.hear() {}
    window.leave();
    settle(&medley, std::slice::from_mut(&mut window));
    assert_eq!(kept(&to), [1].into());
    std::fs::remove_dir_all(home).unwrap();
}

#[test]
fn marks_of_every_window_go_along_with_other_metadata() {
    let (home, picture) = place("along");
    let copy = home.join("copy.dcm");
    std::fs::copy(&picture, &copy).unwrap();
    let medley = Medley::default();
    let mut windows = [(); 2].map(|()| Window::new(&picture, &medley));
    for window in &mut windows {
        window.select(&picture);
    }
    settle(&medley, &mut windows);
    windows[1].draw(1);
    settle(&medley, &mut windows);
    // The first has not heard of that one; the disk is full as it gives them.
    windows[0].rewrite("with tags");
    work(&medley, true);
    settle(&medley, &mut windows);
    windows[1].draw(2);
    windows[0].leave();
    settle(&medley, &mut windows);
    assert_eq!(kept(&picture), [1, 2].into());
    assert_eq!(kept(&copy), [1].into(), "drawn while it held the same");
    windows[1].draw(3);
    settle(&medley, &mut windows);
    assert_eq!(kept(&picture), [1, 2, 3].into());
    assert_eq!(kept(&copy), [1].into());
    // Without the tags again, it does not get back what was taken away meanwhile.
    windows[0].select(&picture);
    settle(&medley, &mut windows);
    windows[0].remove(1);
    settle(&medley, &mut windows);
    windows[0].rewrite("along");
    settle(&medley, &mut windows);
    assert_eq!(kept(&picture), [2, 3].into());
    std::fs::remove_dir_all(home).unwrap();
}

#[test]
fn marks_go_along_under_other_names_too() {
    let (home, picture) = place("names");
    let medley = Medley::default();
    let mut windows = [(); 2].map(|()| Window::new(&picture, &medley));
    for window in &mut windows {
        window.select(&picture);
    }
    settle(&medley, &mut windows);
    // The first gives it another name and other metadata, and another name again; the second
    // hears of none of that.
    let names = ["b.dcm", "c.dcm"].map(|name| home.join(name));
    for (name, tags) in names.iter().zip(["one", "two"]) {
        std::fs::rename(&windows[0].path, name).unwrap();
        windows[0].renamed(name);
        windows[0].rewrite(tags);
        settle(&medley, &mut windows);
    }
    windows[1].draw(1);
    settle(&medley, &mut windows);
    assert_eq!(kept(&names[1]), [1].into());
    std::fs::remove_dir_all(home).unwrap();
}

#[test]
fn marks_do_not_go_to_another_picture_put_there_before_metadata_was_written() {
    let (home, picture) = place("whole");
    let old = home.join("old.dcm");
    let medley = Medley::default();
    let mut window = Window::new(&picture, &medley);
    window.select(&picture);
    window.draw(1);
    settle(&medley, std::slice::from_mut(&mut window));
    std::fs::copy(&picture, &old).unwrap();
    replace(&picture, "cropped");
    // The window still shows what was there; the tags are written into what is there now.
    window.rewrite("cropped, with tags");
    window.draw(2);
    settle(&medley, std::slice::from_mut(&mut window));
    assert_eq!((window.ends(), kept(&picture)), (vec![], [].into()));
    assert_eq!(kept(&old), [1, 2].into(), "drawn on what still showed");
    window.draw(3);
    settle(&medley, std::slice::from_mut(&mut window));
    assert_eq!(kept(&picture), [].into(), "drawn on what still showed");
    window.leave();
    window.select(&picture);
    window.draw(4);
    settle(&medley, std::slice::from_mut(&mut window));
    assert_eq!((window.ends(), kept(&picture)), (vec![4], [4].into()));
    std::fs::remove_dir_all(home).unwrap();
}

#[test]
fn marks_drawn_on_a_picture_are_not_kept_with_another_under_its_name() {
    let (home, picture) = place("other");
    let mut window = Window::new(&picture, &Medley::default());
    let content = Opened::at(&picture).unwrap().content().unwrap();
    window.measuring.held_then.insert(picture.clone(), content);
    assert!(window.measuring.writing(&picture).is_ok());
    window.measuring.kept.forget(&picture);
    std::fs::write(&picture, "something else, and longer").unwrap();
    assert!(window.measuring.writing(&picture).is_err());
    assert!(window.measuring.kept.sheet(&picture).unkept);
    std::fs::remove_dir_all(home).unwrap();
}

#[test]
fn a_figure_words_are_typed_beside_stays_though_another_window_took_it_away() {
    let place = (PathBuf::from("a.dcm"), 0);
    let mut measuring = Measuring {
        at: Some((place.clone(), (100.0, 100.0))),
        ..Measuring::default()
    };
    let (one, two) = (line(1), line(2));
    // The one before it went: what is chosen and held is counted anew.
    measuring.figures.insert(place.clone(), vec![two.clone()]);
    (measuring.chosen, measuring.held) = (Some(1), Some(Held::Whole(1, (0.0, 0.0))));
    assert!(!measuring.choose_again(Some(two.clone()), true));
    assert_eq!(measuring.chosen, Some(0));
    assert!(matches!(measuring.held, Some(Held::Whole(0, _))));
    assert!(measuring.choose_again(Some(one.clone()), true));
    assert_eq!(measuring.chosen, Some(1));
    assert_eq!(measuring.figures[&place], [two, one]);
    assert!(!measuring.choose_again(Some(line(3)), false));
    assert!(measuring.chosen.is_none() && measuring.held.is_none());
}

/// Numbers that look like chance and are the same in every run.
struct Chance(u64);

impl Chance {
    fn below(&mut self, most: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        usize::try_from(self.0 >> 33).unwrap() % most
    }
}

/// Draws the mark `n` in the window or takes one away there; `drawn` are those that should be.
fn draw_or_remove(window: &mut Window, chance: &mut Chance, drawn: &mut BTreeSet<u32>, n: u32) {
    if chance.below(3) > 0 {
        drawn.insert(n);
        window.draw(n);
        return;
    }
    let ends = window.ends();
    if !ends.is_empty() {
        let gone = ends[chance.below(ends.len())];
        window.remove(gone);
        drawn.remove(&gone);
    }
}

#[test]
fn no_mark_is_lost_or_comes_back_whatever_the_order() {
    for seed in 0..200 {
        let (home, mut picture) = place(&format!("chance-{seed}"));
        let mut chance = Chance(seed);
        let (medley, another) = (Medley::default(), Medley::default());
        let mut windows = [&medley, &medley, &another].map(|of| Window::new(&picture, of));
        let mut wanted = BTreeSet::new();
        for step in 0..120 {
            let window = &mut windows[chance.below(3)];
            match chance.below(12) {
                0 | 1 => window.select(&picture),
                2 => window.leave(),
                3..=5 if window.shown => {
                    draw_or_remove(window, &mut chance, &mut wanted, step);
                }
                6..=8 => work(&window.medley, chance.below(4) == 0),
                9 | 10 => {
                    window.hear();
                }
                11 if chance.below(5) == 0 => {
                    let to = home.join(format!("{step}.dcm"));
                    std::fs::rename(&picture, &to).unwrap();
                    // Only the window it was done in hears of it.
                    if window.path == picture {
                        window.renamed(&to);
                    }
                    picture = to;
                }
                _ => {}
            }
        }
        // Every window is closed; what is left to do goes well.
        for _ in 0..3 {
            for window in &mut windows {
                while window.hear() {}
                window.leave();
            }
            settle(&medley, &mut windows);
            settle(&another, &mut windows);
        }
        assert_eq!(kept(&picture), wanted, "seed {seed}");
        std::fs::remove_dir_all(home).unwrap();
    }
}

#[test]
fn no_mark_is_left_behind_whatever_window_writes_metadata() {
    for seed in 0..200 {
        let (home, mut picture) = place(&format!("tags-{seed}"));
        let mut chance = Chance(seed);
        let medley = Medley::default();
        let mut windows = [(); 2].map(|()| Window::new(&picture, &medley));
        let mut wanted = BTreeSet::new();
        for step in 0..120 {
            let window = &mut windows[chance.below(2)];
            match chance.below(12) {
                0 | 1 => window.select(&picture),
                2 => window.leave(),
                3..=5 if window.shown => {
                    draw_or_remove(window, &mut chance, &mut wanted, step);
                }
                6..=8 => work(&medley, false),
                9 | 10 => {
                    window.hear();
                }
                // Only the window either is done in hears of it.
                11 if window.shown && window.path == picture => {
                    if chance.below(3) == 0 {
                        let to = home.join(format!("{step}.dcm"));
                        std::fs::rename(&picture, &to).unwrap();
                        window.renamed(&to);
                        picture = to;
                    } else {
                        window.rewrite(&format!("{seed} with {step} tags"));
                    }
                }
                _ => {}
            }
        }
        for _ in 0..3 {
            for window in &mut windows {
                while window.hear() {}
                window.leave();
            }
            settle(&medley, &mut windows);
        }
        assert_eq!(kept(&picture), wanted, "seed {seed}");
        std::fs::remove_dir_all(home).unwrap();
    }
}
