//! The marks of a picture as they are kept between runs: read once it shows, given to be written
//! after each change. One thread does both, one after the other, so nothing waits and nothing
//! overtakes; it also knows what was written, so marks that another window drew or took away
//! meanwhile are told from those of this one.
use super::super::{
    Library, Main,
    io::{
        Content,
        keeping::{self, Picture, Reading, Taken, Task, Wanted},
    },
};
use super::{Held, Measuring};
use crate::medical::figures::Figure;
use crate::medical::marks::{Marks, Opened, merged, same};
use crate::workspaces::viewer::Measure;
use slint::ComponentHandle;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
};

/// What no file holds: the picture that shows is not in its file any more.
pub(super) const ELSEWHERE: Content = (u64::MAX, std::time::UNIX_EPOCH);

/// What is known of the marks kept.
#[derive(Default)]
pub(super) struct Kept {
    sheets: HashMap<PathBuf, Sheet>,
    /// Marks of the picture that shows were changed.
    pub changed: bool,
}

/// The marks of one picture as they are kept.
struct Sheet {
    picture: Picture,
    /// The marks last read, which those the window has are made of.
    taken: Taken,
    /// How many times over they are being read.
    asked: u32,
    /// They were read, or why they cannot be, which is said once some are drawn.
    read: Option<Result<(), String>>,
    /// What the picture is known by was read, or its files were given for that along with marks.
    opened: bool,
    /// They are to be read even if another picture is chosen meanwhile.
    needed: Arc<AtomicBool>,
    /// The window has others than were given to be written, or they could not be.
    unkept: bool,
}

impl Default for Sheet {
    fn default() -> Self {
        Self {
            picture: Picture::new(),
            taken: Taken::default(),
            asked: 0,
            read: None,
            opened: false,
            needed: Arc::default(),
            unkept: false,
        }
    }
}

impl Drop for Sheet {
    fn drop(&mut self) {
        keeping::forget(self.picture);
    }
}

impl Kept {
    /// The file at `path` holds something else now.
    pub fn forget(&mut self, path: &Path) {
        self.sheets.remove(path);
    }

    /// Follows files to their new names.
    pub fn follow(&mut self, now: impl Fn(PathBuf) -> PathBuf) {
        self.sheets = std::mem::take(&mut self.sheets)
            .into_iter()
            .map(|(path, sheet)| (now(path), sheet))
            .collect();
    }

    fn sheet(&mut self, path: &Path) -> &mut Sheet {
        self.sheets.entry(path.to_path_buf()).or_default()
    }

    /// Where the picture lies now; `None` once its file holds something else.
    fn path_of(&self, picture: Picture) -> Option<PathBuf> {
        let mut sheets = self.sheets.iter();
        sheets
            .find(|(_, sheet)| sheet.picture == picture)
            .map(|(path, _)| path.clone())
    }
}

/// The files of the picture at `path`, which held this as it was read.
fn open(path: &Path, content: Option<Content>) -> Result<Opened, String> {
    let files = Opened::at(path)?;
    if content.is_some_and(|content| files.content().is_some_and(|now| now != content)) {
        return Err("The photo's file holds something else than what shows".into());
    }
    Ok(files)
}

impl Measuring {
    /// All marks of the picture at `path`.
    fn marks_of(&self, path: &Path) -> Marks {
        Marks {
            frames: self
                .figures
                .iter()
                .filter(|((of, _), list)| of == path && !list.is_empty())
                .map(|((_, frame), list)| (*frame, list.clone()))
                .collect(),
            scale: self.own.get(path).cloned(),
        }
    }

    /// Puts `marks` in place of those the picture at `path` has.
    fn put_marks(&mut self, path: &Path, marks: Marks) {
        self.figures.retain(|(of, _), _| of != path);
        for (frame, list) in marks.frames {
            self.figures.insert((path.to_path_buf(), frame), list);
        }
        match marks.scale {
            Some(scale) => self.own.insert(path.to_path_buf(), scale),
            None => self.own.remove(path),
        };
    }

    /// The marks of the picture at `path` are to be read.
    fn reading(&mut self, path: &Path, chosen: (u64, Arc<AtomicU64>)) -> Result<Task, String> {
        let files = open(path, self.held_then.get(path).copied())?;
        let sheet = self.kept.sheet(path);
        sheet.asked += 1;
        let needed = sheet.needed.clone();
        Ok(Task::Read(sheet.picture, files, Wanted { chosen, needed }))
    }

    /// The marks of the picture at `path` as they are now are to be written.
    fn writing(&mut self, path: &Path) -> Result<Task, String> {
        let marks = self.marks_of(path).said();
        let content = self.held_then.get(path).copied();
        let sheet = self.kept.sheet(path);
        sheet.unkept = true;
        if let Some(Err(why)) = &sheet.read {
            return Err(why.clone());
        }
        let files = (!sheet.opened).then(|| open(path, content));
        let files = match files {
            None => None,
            Some(Ok(files)) => Some(files),
            // It has another name or other metadata since, but is being read still.
            Some(Err(_)) if sheet.asked > 0 => {
                sheet.needed.store(true, Ordering::Relaxed);
                None
            }
            Some(Err(error)) => return Err(format!("The marks were not kept: {error}")),
        };
        (sheet.opened, sheet.unkept) = (true, false);
        Ok(Task::Keep(sheet.picture, files, marks, sheet.taken.clone()))
    }

    /// The file at `path` holds another picture than the one drawn on, which may still show:
    /// nothing drawn on that goes with the other, until its file shows again.
    fn elsewhere(&mut self, path: &Path) {
        self.forget(path);
        let held_then = self.held_then.entry(path.to_path_buf());
        held_then.or_insert(ELSEWHERE);
    }

    /// The marks of the picture could not be written, though it may be `known` what it is known
    /// by: they are given again with the next change, as another picture is chosen, and as the
    /// window closes.
    pub(in crate::workspaces::viewer::library) fn not_kept(
        &mut self,
        picture: Picture,
        known: bool,
    ) {
        if let Some(path) = self.kept.path_of(picture) {
            let sheet = self.kept.sheet(&path);
            (sheet.opened, sheet.unkept) = (known, true);
        }
    }

    /// Takes the marks read of the picture at `path` together with those the window has; `true`
    /// where they are others now than are kept.
    fn take(&mut self, path: &Path, read: Reading) -> bool {
        let here = self.marks_of(path);
        let sheet = self.kept.sheet(path);
        let before = read.before.known_by(&sheet.taken);
        let all = merged(&before.marks, &read.there.marks, &here);
        sheet.unkept = !all.clone().said().alike(&read.there.marks);
        sheet.taken = read.there.heard_after(&sheet.taken, &before);
        (sheet.read, sheet.opened) = (Some(Ok(())), true);
        sheet.needed.store(false, Ordering::Relaxed);
        let unkept = sheet.unkept;
        if all != here {
            self.put_marks(path, all);
        }
        unkept
    }

    /// Finds the figure that was chosen among those there are now. One that words are being typed
    /// beside is there again if another window took it away, and `true` then.
    fn choose_again(&mut self, figure: Option<Figure>, typing: bool) -> bool {
        let place = |list: &[Figure], figure: &Figure| list.iter().rposition(|o| same(o, figure));
        let mut now = figure.as_ref().and_then(|one| place(self.list(), one));
        let again = figure.filter(|_| now.is_none() && typing);
        let back = again.is_some();
        if let Some((figure, list)) = again.zip(self.list_mut()) {
            now = Some(list.len());
            list.push(figure);
        }
        // What the pointer holds is the figure chosen.
        self.held = now.zip(self.held.take()).map(|(now, held)| match held {
            Held::Handle(_, handle, off) => Held::Handle(now, handle, off),
            Held::Whole(_, from) => Held::Whole(now, from),
        });
        self.chosen = now;
        back
    }
}

impl Library {
    /// Asks for the marks kept of the picture that shows.
    pub(super) fn ask_marks(&mut self, ui: &Main) {
        if let Some((path, Err(error))) = self.try_marks() {
            self.refuse_marks(ui, &path, error);
        }
    }

    /// Asks for them, and says of which file and whether it could be opened.
    fn try_marks(&mut self) -> Option<(PathBuf, Result<(), String>)> {
        let ((path, _), _) = self.measuring.at.as_ref()?;
        let path = path.clone();
        let chosen = (self.selection_id(), self.counters.selection.clone());
        let given = self
            .measuring
            .reading(&path, chosen)
            .and_then(|task| keeping::give(&self.events, task));
        Some((path, given))
    }

    /// Asks for the marks kept of the picture that shows unless they were read, are being read or
    /// cannot be.
    pub(super) fn ask_unread_marks(&mut self, ui: &Main) {
        let at = self.measuring.at.as_ref();
        let sheet = at.and_then(|((path, _), _)| self.measuring.kept.sheets.get(path));
        if sheet.is_none_or(|sheet| sheet.asked == 0 && sheet.read.is_none()) {
            self.ask_marks(ui);
        }
    }

    /// The marks kept of a picture arrived.
    pub(in crate::workspaces::viewer::library) fn marks_read(
        &mut self,
        ui: &Main,
        picture: Picture,
        read: keeping::Read,
    ) {
        let Some(path) = self.measuring.kept.path_of(picture) else {
            return;
        };
        let sheet = self.measuring.kept.sheet(&path);
        sheet.asked = sheet.asked.saturating_sub(1);
        let read = match read {
            Some(Ok(read)) => read,
            // Another picture was chosen before they were read: they are asked for again with it.
            None => return self.ask_unread_marks(ui),
            Some(Err(error)) => return self.refuse_marks(ui, &path, error),
        };
        let shows = self
            .measuring
            .at
            .as_ref()
            .is_some_and(|((at, _), _)| *at == path);
        let chosen = self.measuring.chosen.filter(|_| shows);
        let figure = chosen.and_then(|n| self.measuring.list().get(n).cloned());
        let mut unkept = self.measuring.take(&path, read);
        if shows {
            let typing = ui.global::<Measure>().get_writing();
            unkept |= self.measuring.choose_again(figure, typing);
        }
        if unkept {
            self.write_marks(ui, &path);
        }
        if shows {
            self.measuring.sum_missing();
            self.show_figures(ui);
        }
    }

    /// The marks of the picture at `path` cannot be kept.
    fn refuse_marks(&mut self, ui: &Main, path: &Path, why: String) {
        self.measuring.kept.sheet(path).read = Some(Err(why));
        if ui.global::<Measure>().get_on() {
            self.say_refused(ui);
        }
    }

    /// Says why the marks of the picture that shows cannot be kept, where they cannot.
    pub(super) fn say_refused(&self, ui: &Main) {
        let at = self.measuring.at.as_ref();
        let sheet = at.and_then(|((path, _), _)| self.measuring.kept.sheets.get(path));
        if let Some(Err(why)) = sheet.and_then(|sheet| sheet.read.as_ref()) {
            ui.set_browser_status(why.into());
        }
    }

    /// Keeps the marks of the picture that shows, where they were changed.
    pub(super) fn keep_marks(&mut self, ui: &Main) {
        if !std::mem::take(&mut self.measuring.kept.changed) {
            return;
        }
        let Some(((path, _), _)) = self.measuring.at.as_ref() else {
            return;
        };
        let path = path.clone();
        self.ask_unread_marks(ui);
        self.write_marks(ui, &path);
    }

    /// Gives the marks of the picture at `path` to be written.
    fn write_marks(&mut self, ui: &Main, path: &Path) {
        let task = match self.measuring.writing(path) {
            Ok(task) => task,
            Err(error) => return ui.set_browser_status(error.into()),
        };
        if let Err(error) = keeping::give(&self.events, task) {
            let picture = self.measuring.kept.sheet(path).picture;
            self.measuring.not_kept(picture, false);
            ui.set_browser_status(error.into());
        }
    }

    /// Gives the marks again that could not be written: those of the picture at `path`, or of
    /// every one.
    pub(super) fn keep_unkept(&mut self, ui: &Main, path: Option<&Path>) {
        let sheets = self.measuring.kept.sheets.iter();
        let unkept: Vec<PathBuf> = sheets
            .filter(|(at, sheet)| {
                let refused = matches!(sheet.read, Some(Err(_)));
                sheet.unkept && !refused && path.is_none_or(|path| path == at.as_path())
            })
            .map(|(at, _)| at.clone())
            .collect();
        for path in unkept {
            self.write_marks(ui, &path);
        }
    }

    /// The file at `path` was written with other metadata, which its marks went along with: they
    /// are read again, which tells whether it was the picture that shows.
    pub(super) fn marks_moved(&mut self, path: &Path) {
        if let Some(sheet) = self.measuring.kept.sheets.get_mut(path) {
            // What kept them from being kept may have gone with it.
            sheet.read = sheet.read.take().filter(Result::is_ok);
        }
        let shown = self.measuring.at.as_ref();
        if shown.is_some_and(|((shown, _), _)| shown == path) {
            // Gone under another name since, it keeps its marks as they are.
            let _ = self.try_marks();
        }
    }

    /// The file of the picture holds another one now, though nothing told: what was drawn stays
    /// kept with the one before.
    pub(in crate::workspaces::viewer::library) fn marks_elsewhere(
        &mut self,
        ui: &Main,
        picture: Picture,
    ) {
        let Some(path) = self.measuring.kept.path_of(picture) else {
            return;
        };
        self.measuring.elsewhere(&path);
        self.ask_unread_marks(ui);
        self.show_figures(ui);
    }
}

#[cfg(test)]
mod tests;
