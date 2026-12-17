//! Faces in the viewer: Browse, People groups the faces of the listed photos into people; Find
//! photos with this face shows the photos where the chosen photo's face appears; Rotate, Auto by
//! content turns a photo so its faces stand upright; Tools, Face models… fetches the models. The
//! work runs on the faces thread (`io::faces`).
use super::io::Event;
use super::io::faces::{Faces, Found, Indexed, Job, Said};
use super::order::Narrow;
use super::organize::Pane;
use super::{Command, Library, Main, Organizer};
use crate::media::faces::{self as model, SAME_PERSON, likeness};
use slint::{ComponentHandle, ModelRc, VecModel};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};

/// What a face search is for.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Intent {
    People,
    /// The photos with the largest face of this photo.
    Face(PathBuf),
}

/// The window's face state.
pub(super) struct State {
    events: mpsc::Sender<Event>,
    /// Started on the first use, so a window that never looks for faces holds no thread.
    thread: Option<Faces>,
    /// The photos of each person found, most photos first.
    people: Vec<BTreeSet<PathBuf>>,
    intent: Option<Intent>,
    /// Stops a fetch of the models.
    stop: Arc<AtomicBool>,
    /// The Auto by content request in force.
    upright: u64,
    /// The photos a search was made for; when the list holds others by the time it ends, the
    /// search is dropped.
    listing: Vec<PathBuf>,
}

impl State {
    pub fn new(events: mpsc::Sender<Event>) -> Self {
        Self {
            events,
            thread: None,
            people: Vec::new(),
            intent: None,
            stop: Arc::default(),
            upright: 0,
            listing: Vec::new(),
        }
    }

    fn thread(&mut self) -> Result<&Faces, String> {
        if self.thread.is_none() {
            self.thread = Some(Faces::start(self.events.clone()).map_err(|e| e.to_string())?);
        }
        self.thread
            .as_ref()
            .ok_or_else(|| "The faces thread did not start.".to_owned())
    }
}

impl Library {
    /// The models are there; else the Face models dialog opens and this says why.
    fn face_models_ready(&self, ui: &Main) -> bool {
        if model::models_present() {
            return true;
        }
        ui.set_face_models_ready(false);
        ui.set_face_models_status(
            "Finding faces needs two model files, 39 MB in all, kept on this computer.".into(),
        );
        ui.invoke_show_face_models();
        false
    }

    /// Browse, People: groups the faces of the listed photos.
    pub(super) fn show_people(&mut self, ui: &Main) {
        let organizer = ui.global::<Organizer>();
        organizer.set_people(ModelRc::default());
        if !self.face_models_ready(ui) {
            organizer.set_people_note("Get the face models first: Tools → Face models….".into());
            return;
        }
        self.search_faces(ui, Intent::People);
    }

    /// Looks for faces in every listed photo, for `intent`.
    fn search_faces(&mut self, ui: &Main, intent: Intent) {
        let paths: Vec<PathBuf> = self
            .items
            .iter()
            .map(|item| item.path().to_path_buf())
            .collect();
        if paths.is_empty() {
            ui.global::<Organizer>()
                .set_people_note("Open a folder or an album to find the people in it.".into());
            return;
        }
        let note = format!(
            "Looking for faces in {} photo{}…",
            paths.len(),
            if paths.len() == 1 { "" } else { "s" }
        );
        ui.global::<Organizer>()
            .set_people_note(note.clone().into());
        ui.set_browser_status(note.into());
        self.faces.intent = Some(intent);
        self.faces.listing.clone_from(&paths);
        match self.faces.thread() {
            Ok(thread) => {
                let g = thread.search.fetch_add(1, Ordering::Relaxed) + 1;
                thread.submit(Job::Index(g, paths));
            }
            Err(error) => ui.set_browser_status(error.into()),
        }
    }

    /// Carries out a face command of the menus.
    pub(super) fn face_act(&mut self, ui: &Main, command: Command) {
        match command {
            Command::FindFace => {
                let Some(photo) = self.selected.clone() else {
                    ui.set_browser_status("Choose a photo with a face first.".into());
                    return;
                };
                if self.face_models_ready(ui) {
                    self.search_faces(ui, Intent::Face(photo));
                }
            }
            Command::RotateAuto => {
                let Some(photo) = self.selected.clone() else {
                    ui.set_browser_status("Choose a photo first.".into());
                    return;
                };
                if !self.face_models_ready(ui) {
                    return;
                }
                ui.set_browser_status("Looking which way is up…".into());
                self.faces.upright += 1;
                let g = self.faces.upright;
                match self.faces.thread() {
                    Ok(thread) => thread.submit(Job::Upright(g, photo)),
                    Err(error) => ui.set_browser_status(error.into()),
                }
            }
            _ => {}
        }
    }

    /// Fetches the models the dialog lists.
    fn fetch_face_models(&mut self, ui: &Main) {
        self.faces.stop = Arc::default();
        let stop = self.faces.stop.clone();
        ui.set_face_models_busy(true);
        ui.set_face_models_status("Starting the download…".into());
        match self.faces.thread() {
            Ok(thread) => thread.submit(Job::Fetch(stop)),
            Err(error) => {
                ui.set_face_models_busy(false);
                ui.set_face_models_status(error.into());
            }
        }
    }

    /// News from the faces thread.
    pub(super) fn heard_faces(&mut self, ui: &Main, said: Said) {
        match said {
            Said::Fetching { line, done } => {
                ui.set_face_models_status(line.into());
                if let Some(ready) = done {
                    ui.set_face_models_busy(false);
                    ui.set_face_models_ready(ready);
                }
            }
            Said::Reading(g, done, total) if self.current_search(g) => {
                let note = format!("Looking for faces: {done} of {total} photos…");
                ui.global::<Organizer>()
                    .set_people_note(note.clone().into());
                ui.set_browser_status(note.into());
            }
            Said::Indexed(g, found) if self.current_search(g) => {
                let intent = self.faces.intent.take();
                // Another folder or album opened while the search ran.
                let listed = self.items.iter().map(|item| item.path());
                if !listed.eq(self.faces.listing.iter().map(PathBuf::as_path)) {
                    let note = "The list changed while Medley looked for faces; open People again.";
                    ui.global::<Organizer>().set_people_note(note.into());
                    ui.set_browser_status(note.into());
                    return;
                }
                match found {
                    Ok(found) => self.show_found(ui, intent, found),
                    Err(error) => {
                        ui.global::<Organizer>()
                            .set_people_note(error.clone().into());
                        ui.set_browser_status(error.into());
                    }
                }
            }
            Said::Unready(error) => {
                self.faces.intent = None;
                ui.set_face_models_ready(false);
                ui.set_face_models_status(error.clone().into());
                ui.global::<Organizer>()
                    .set_people_note(error.clone().into());
                ui.set_browser_status(error.into());
            }
            // Another photo was chosen meanwhile: the turn is not for it.
            Said::Upright(_, path, _) if self.selected.as_ref() != Some(&path) => {}
            Said::Upright(g, _, turns) if g == self.faces.upright => match turns {
                Ok(Some(0)) => ui.set_browser_status("The photo is already upright.".into()),
                Ok(Some(turns)) => {
                    // The turns run once this news is handled: they reach the library, which is
                    // busy until then.
                    let weak = ui.as_weak();
                    slint::Timer::single_shot(std::time::Duration::ZERO, move || {
                        if let Some(ui) = weak.upgrade() {
                            for _ in 0..turns {
                                ui.invoke_run(Command::RotateRight);
                            }
                            ui.set_browser_status(
                                "Turned the photo so its faces stand upright; save to keep it."
                                    .into(),
                            );
                        }
                    });
                }
                Ok(None) => ui.set_browser_status(
                    "No face shows which way is up; turn the photo with Rotate left or right."
                        .into(),
                ),
                Err(error) => ui.set_browser_status(error.into()),
            },
            _ => {}
        }
    }

    fn current_search(&self, g: u64) -> bool {
        self.faces
            .thread
            .as_ref()
            .is_some_and(|thread| thread.search.load(Ordering::Relaxed) == g)
    }

    /// Shows the people found, or the photos with the chosen face.
    fn show_found(&mut self, ui: &Main, intent: Option<Intent>, indexed: Indexed) {
        let found = &indexed.found;
        match intent {
            Some(Intent::People) => {
                self.faces.people = indexed.people;
                let rows: Vec<_> = self
                    .faces
                    .people
                    .iter()
                    .enumerate()
                    .map(|(i, photos)| super::super::CountRow {
                        name: format!("Person {}", i + 1).into(),
                        count: i32::try_from(photos.len()).unwrap_or(i32::MAX),
                        depth: 0,
                        branch: false,
                        open: false,
                    })
                    .collect();
                let faces: usize = found.iter().map(|(_, faces)| faces.len()).sum();
                let note = match rows.len() {
                    0 => "No faces were found in these photos.".to_owned(),
                    n => format!(
                        "{n} {} in {faces} face{}.",
                        if n == 1 { "person" } else { "people" },
                        if faces == 1 { "" } else { "s" }
                    ),
                };
                let organizer = ui.global::<Organizer>();
                organizer.set_people(ModelRc::new(VecModel::from(rows)));
                organizer.set_people_note(note.clone().into());
                ui.set_browser_status(note.into());
            }
            Some(Intent::Face(photo)) => {
                let Some(face) = found
                    .iter()
                    .find(|(path, _)| *path == photo)
                    .and_then(|(_, faces)| largest(faces))
                else {
                    ui.set_browser_status("No face was found in this photo.".into());
                    return;
                };
                let photos: BTreeSet<PathBuf> = found
                    .iter()
                    .filter(|(_, faces)| {
                        faces
                            .iter()
                            .any(|f| likeness(&f.description, &face.description) >= SAME_PERSON)
                    })
                    .map(|(path, _)| path.clone())
                    .collect();
                ui.set_browser_status(
                    format!(
                        "This face appears in {} of the listed photos.",
                        photos.len()
                    )
                    .into(),
                );
                self.narrow_to_person(ui, "Photos with this face".to_owned(), photos);
            }
            None => {}
        }
    }

    /// Opens a row of the People list: the photos of that person.
    pub(super) fn open_person(&mut self, ui: &Main, row: i32) {
        let Some(photos) = usize::try_from(row)
            .ok()
            .and_then(|row| self.faces.people.get(row))
            .cloned()
        else {
            return;
        };
        self.narrow_to_person(ui, format!("Person {}", row + 1), photos);
    }

    fn narrow_to_person(&mut self, ui: &Main, name: String, photos: BTreeSet<PathBuf>) {
        self.narrow = Some(Narrow::Person(name, photos));
        ui.global::<Organizer>().set_browse(Pane::Photos as i32);
        self.refresh(ui);
    }
}

/// The largest face.
fn largest(faces: &[Found]) -> Option<&Found> {
    faces
        .iter()
        .max_by(|a, b| (a.area[2] * a.area[3]).total_cmp(&(b.area[2] * b.area[3])))
}

/// Connects the Face models dialog, the People list and the face commands.
pub(super) fn wire(ui: &Main, state: &std::rc::Rc<std::cell::RefCell<Library>>) {
    ui.set_face_models_ready(model::models_present());
    ui.set_face_models_online(cfg!(feature = "network"));
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_face_models_fetch(move || {
        if let Some(ui) = weak.upgrade() {
            library.borrow_mut().fetch_face_models(&ui);
        }
    });
    let library = state.clone();
    ui.on_face_models_stop(move || {
        library.borrow().faces.stop.store(true, Ordering::Relaxed);
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_face_forget(move || {
        if let Some(ui) = weak.upgrade() {
            let mut library = library.borrow_mut();
            library.faces.people.clear();
            library.faces.intent = None;
            ui.global::<Organizer>().set_people(ModelRc::default());
            ui.global::<Organizer>().set_people_note("".into());
            // The photos of a person shown are no longer known.
            if matches!(library.narrow, Some(Narrow::Person(..))) {
                library.narrow = None;
                library.refresh(&ui);
            }
            match library.faces.thread() {
                Ok(thread) => {
                    // A search under way stops, so it does not write the faces back.
                    thread.search.fetch_add(1, Ordering::Relaxed);
                    thread.submit(Job::Forget);
                }
                Err(error) => ui.set_face_models_status(error.into()),
            }
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_face_act(move |command| {
        if let Some(ui) = weak.upgrade() {
            library.borrow_mut().face_act(&ui, command);
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.global::<Organizer>().on_open_person(move |row| {
        if let Some(ui) = weak.upgrade() {
            library.borrow_mut().open_person(&ui, row);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_largest_face_is_the_widest_and_tallest() {
        let face = |size: f32| Found {
            area: [0.0, 0.0, size, size],
            description: Vec::new(),
        };
        assert_eq!(
            largest(&[face(0.1), face(0.3), face(0.2)]).map(|f| f.area[2]),
            Some(0.3)
        );
        assert!(largest(&[]).is_none());
    }
}
