//! Faces in the viewer: Browse, People groups the faces of the listed photos into people; Find
//! photos with this face shows the photos where the chosen photo's face appears; Rotate, Auto by
//! content turns a photo so its faces stand upright; Tools, Face models… fetches the models.
//! Name… names the person shown on their photos, kept in `people::People` beside the albums,
//! never in the photos: People then lists them by name, recognizes them again, and the search
//! box finds them; Take out and Forget name undo it. The work runs on the faces thread
//! (`io::faces`); names are not read or written while StegoCode is open.
use super::io::Event;
use super::io::faces::{Faces, Found, Group, Indexed, Job, Said};
use super::order::Narrow;
use super::organize::Pane;
use super::{Command, Library, Main, Organizer};
use crate::fields::Kept;
use crate::media::faces::{self as model, SAME_PERSON, likeness};
use crate::media::xmp::split_tags;
use crate::people::{People, Person};
use slint::{ComponentHandle, ModelRc, VecModel};
use std::collections::{BTreeMap, BTreeSet, HashMap};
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
    /// The people the People list shows, in its order.
    people: Vec<Shown>,
    /// The groups of faces the last search for people made, to show them again as names change.
    groups: Vec<Group>,
    /// Everyone named, as last read.
    named: People,
    /// The person the list of photos shows, whom Name…, Take out and Forget act on.
    naming: Option<Naming>,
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
            groups: Vec::new(),
            named: People::default(),
            naming: None,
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

/// A person in the People list: their photos among those listed, their face, and their name,
/// if they have one. A name, not a place in the file, so that another window's changes never
/// make a row another person's.
#[derive(Clone, Debug, PartialEq)]
struct Shown {
    photos: BTreeSet<PathBuf>,
    face: Vec<f32>,
    named: Option<String>,
}

/// The person a list of photos shows: their face, and their name if they have one.
#[derive(Clone, Debug, PartialEq)]
struct Naming {
    face: Vec<f32>,
    name: Option<String>,
}

/// The People list: each named person whose face the groups show or who was named on a listed
/// photo, by name; then the groups no one is, most photos first. A photo taken out of a person
/// joins the others with the group's face, so that it can be named as someone else.
fn shown(named: &People, groups: &[Group], listed: &BTreeSet<PathBuf>) -> Vec<Shown> {
    let mut known: BTreeMap<usize, Shown> = BTreeMap::new();
    let mut strangers = Vec::new();
    let mut add = |at: usize, face: &[f32], photos: &mut dyn Iterator<Item = PathBuf>| {
        known
            .entry(at)
            .or_insert_with(|| Shown {
                photos: BTreeSet::new(),
                face: face.to_vec(),
                named: Some(named.people[at].name()),
            })
            .photos
            .extend(photos);
    };
    for group in groups {
        let Some(at) = named.recognize(&group.face) else {
            strangers.push(Shown {
                photos: group.photos.clone(),
                face: group.face.clone(),
                named: None,
            });
            continue;
        };
        let (out, kept): (BTreeSet<PathBuf>, BTreeSet<PathBuf>) = group
            .photos
            .iter()
            .cloned()
            .partition(|photo| named.people[at].out.contains(photo));
        add(at, &group.face, &mut kept.into_iter());
        // A photo taken out and named as someone else shows under that name alone.
        let out: BTreeSet<PathBuf> = out
            .into_iter()
            .filter(|photo| {
                !named
                    .people
                    .iter()
                    .any(|other| other.photos.contains(photo))
            })
            .collect();
        if !out.is_empty() {
            // No face: the group's is the person's, and would make whoever is named on these
            // photos recognized for the whole group.
            strangers.push(Shown {
                photos: out,
                face: Vec::new(),
                named: None,
            });
        }
    }
    for (at, person) in named.people.iter().enumerate() {
        let face = person.faces.first().cloned().unwrap_or_default();
        add(at, &face, &mut person.photos.intersection(listed).cloned());
    }
    let mut rows: Vec<Shown> = known
        .into_values()
        .filter(|row| !row.photos.is_empty())
        .collect();
    rows.sort_by_key(|row| row.named.as_deref().map(str::to_lowercase));
    strangers.sort_by_key(|row| std::cmp::Reverse(row.photos.len()));
    rows.extend(strangers);
    rows
}

/// The title of each row: a named person's name, else "Person" and a number among the others.
fn titles(rows: &[Shown]) -> Vec<String> {
    let mut stranger = 0;
    rows.iter()
        .map(|row| match &row.named {
            Some(name) => name.clone(),
            None => {
                stranger += 1;
                format!("Person {stranger}")
            }
        })
        .collect()
}

/// The names the search box finds photos by, lowercase: each photo a person was named on or is
/// shown with.
fn names_of(named: &People, rows: &[Shown]) -> HashMap<PathBuf, String> {
    let mut names: HashMap<PathBuf, String> = HashMap::new();
    let mut add = |photo: &PathBuf, name: String| {
        let entry = names.entry(photo.clone()).or_default();
        if !entry.contains(&name) {
            entry.push('\n');
            entry.push_str(&name);
        }
    };
    for person in &named.people {
        for photo in &person.photos {
            add(photo, person.name().to_lowercase());
        }
    }
    for row in rows {
        if let Some(name) = &row.named {
            for photo in &row.photos {
                add(photo, name.to_lowercase());
            }
        }
    }
    names
}

impl Library {
    /// The photos of a set that the list still holds, none moved or trashed since.
    fn listed_of(&self, photos: &BTreeSet<PathBuf>) -> BTreeSet<PathBuf> {
        self.photo_paths()
            .into_iter()
            .filter(|photo| photos.contains(photo))
            .collect()
    }

    /// Another folder or album: the faces found in the last one, and the people they made, go.
    pub(super) fn forget_found(&mut self) {
        self.faces.groups.clear();
        self.faces.people.clear();
        self.faces.naming = None;
    }

    /// Where the names are kept, beside the albums.
    fn people_file(&self) -> Option<PathBuf> {
        self.organizing
            .store()
            .ok()
            .map(|store| store.root().join("people.txt"))
    }

    /// Reads the names again, as another window may have changed them; not while StegoCode is
    /// open, which no file is read under.
    pub(super) fn read_names(&mut self) {
        if super::io::thumbnails::held() {
            return;
        }
        if let Some(file) = self.people_file()
            && let Ok(named) = People::load(&file)
        {
            self.faces.named = named;
        }
        self.person_names = names_of(&self.faces.named, &self.faces.people);
    }

    /// Shows the People list from the last search's groups and the names known.
    fn show_people_rows(&mut self, ui: &Main) {
        let listed: BTreeSet<PathBuf> = self.photo_paths().into_iter().collect();
        self.faces.people = shown(&self.faces.named, &self.faces.groups, &listed);
        self.person_names = names_of(&self.faces.named, &self.faces.people);
        let rows: Vec<_> = titles(&self.faces.people)
            .into_iter()
            .zip(&self.faces.people)
            .map(|(name, row)| super::super::CountRow {
                name: name.into(),
                count: i32::try_from(row.photos.len()).unwrap_or(i32::MAX),
                depth: 0,
                branch: false,
                open: false,
            })
            .collect();
        let note = match rows.len() {
            0 => "No one is shown.".to_owned(),
            1 => "1 person.".to_owned(),
            n => format!("{n} people."),
        };
        let organizer = ui.global::<Organizer>();
        organizer.set_people(ModelRc::new(VecModel::from(rows)));
        organizer.set_people_note(note.into());
    }

    /// Whether the list shows one person's photos, and whether they have a name.
    pub(super) fn show_naming(&self, ui: &Main) {
        let organizer = ui.global::<Organizer>();
        let open = matches!(self.narrow, Some(Narrow::Person(..))) && self.faces.naming.is_some();
        organizer.set_person_open(open);
        organizer.set_person_named(
            open && self
                .faces
                .naming
                .as_ref()
                .is_some_and(|naming| naming.name.is_some()),
        );
    }

    /// Name…, Take out and Forget on the person shown: 0, 1 and 2. Nothing is read or written
    /// while StegoCode is open.
    fn person_act(&mut self, ui: &Main, act: i32) {
        let Some(naming) = self.faces.naming.clone() else {
            return;
        };
        if super::io::thumbnails::held() {
            ui.set_browser_status("Names wait while StegoCode is open.".into());
            return;
        }
        match act {
            0 => {
                let person = naming
                    .name
                    .as_deref()
                    .and_then(|name| self.faces.named.named(name))
                    .and_then(|at| self.faces.named.people.get(at))
                    .cloned()
                    .unwrap_or_default();
                let organizer = ui.global::<Organizer>();
                organizer.set_person_first(person.first.into());
                organizer.set_person_last(person.last.into());
                organizer.set_person_comment(person.comment.into());
                organizer.set_person_tags(person.tags.join(", ").into());
                organizer
                    .set_person_photos(i32::try_from(self.batch_paths().len()).unwrap_or(i32::MAX));
                ui.invoke_show_person();
            }
            1 | 2 => {
                let Some(name) = naming.name else { return };
                let Some(file) = self.people_file() else {
                    ui.set_browser_status("There is no folder to keep names in.".into());
                    return;
                };
                // The photos marked, else the one selected.
                let taken: BTreeSet<PathBuf> = if act == 1 {
                    self.targets().into_iter().collect()
                } else {
                    BTreeSet::new()
                };
                if act == 1 && taken.is_empty() {
                    ui.set_browser_status("Choose the photos to take out first.".into());
                    return;
                }
                // The groups of faces whose photos shown here are all taken out: their faces
                // brought the photos in wrongly.
                let shown_here: BTreeSet<PathBuf> = match &self.narrow {
                    Some(Narrow::Person(_, photos)) => self.listed_of(photos),
                    _ => BTreeSet::new(),
                };
                let wrong: Vec<Vec<f32>> = self
                    .faces
                    .groups
                    .iter()
                    .filter(|group| {
                        let here: Vec<&PathBuf> = group.photos.intersection(&shown_here).collect();
                        !here.is_empty() && here.iter().all(|photo| taken.contains(*photo))
                    })
                    .map(|group| group.face.clone())
                    .collect();
                let mut found = false;
                let changed = People::update(&file, |people| {
                    let Some(at) = people.named(&name) else {
                        return;
                    };
                    found = true;
                    if act == 1 {
                        let person = &mut people.people[at];
                        person.photos.retain(|photo| !taken.contains(photo));
                        person.out.extend(taken.iter().cloned());
                        // The faces that recognized those groups as the person no longer do, if
                        // the person keeps another.
                        let kept: Vec<Vec<f32>> = person
                            .faces
                            .iter()
                            .filter(|known| {
                                !wrong
                                    .iter()
                                    .any(|face| likeness(known, face) >= SAME_PERSON)
                            })
                            .cloned()
                            .collect();
                        if !kept.is_empty() {
                            person.faces = kept;
                        }
                    } else {
                        people.people.remove(at);
                    }
                });
                match changed {
                    // Another window forgot the name: the person shows nameless.
                    Ok(named) if !found => {
                        self.faces.named = named;
                        if let Some(naming) = &mut self.faces.naming {
                            naming.name = None;
                        }
                        ui.set_browser_status(format!("No one is named {name} any more.").into());
                        self.refresh(ui);
                    }
                    Ok(named) => {
                        self.faces.named = named;
                        self.show_people_rows(ui);
                        if act == 1 {
                            if let Some(Narrow::Person(_, photos)) = &mut self.narrow {
                                photos.retain(|photo| !taken.contains(photo));
                            }
                            ui.set_browser_status(
                                format!(
                                    "Took {} out of {name}.",
                                    super::organize::count(taken.len(), "photo", "photos")
                                )
                                .into(),
                            );
                        } else {
                            self.faces.naming = None;
                            self.narrow = None;
                            ui.global::<Organizer>().set_browse(Pane::People as i32);
                            ui.set_browser_status(format!("Forgot the name {name}.").into());
                        }
                        self.refresh(ui);
                    }
                    Err(error) => ui.set_browser_status(error.into()),
                }
            }
            _ => {}
        }
    }

    /// Names the person shown on the marked photos, or on every photo shown: a new person, or
    /// under a name someone has, that person; a person named before takes the new name.
    fn person_save(&mut self, ui: &Main) {
        let Some(naming) = self.faces.naming.clone() else {
            return;
        };
        if super::io::thumbnails::held() {
            ui.set_browser_status("Names wait while StegoCode is open.".into());
            return;
        }
        let organizer = ui.global::<Organizer>();
        let marked = self.marked().len();
        let named_on: BTreeSet<PathBuf> = self.batch_paths().into_iter().collect();
        if named_on.is_empty() {
            ui.set_browser_status("No photo shows to name.".into());
            return;
        }
        // Every photo of the person shown, whatever a search or a fold hides.
        let whole = match &self.narrow {
            Some(Narrow::Person(_, photos)) => named_on == self.listed_of(photos),
            _ => false,
        };
        let person = Person {
            first: organizer.get_person_first().trim().to_owned(),
            last: organizer.get_person_last().trim().to_owned(),
            comment: organizer.get_person_comment().trim().to_owned(),
            tags: split_tags(&organizer.get_person_tags()),
            // The face shown is the person's only when they are named on every photo shown: a
            // few photos marked may be someone else, who would take the face's whole group.
            faces: if naming.face.is_empty() || !whole {
                Vec::new()
            } else {
                vec![naming.face.clone()]
            },
            photos: named_on,
            out: BTreeSet::new(),
        };
        let name = person.name();
        if name.is_empty() {
            ui.set_browser_status("Type a first or a last name.".into());
            return;
        }
        let Some(file) = self.people_file() else {
            ui.set_browser_status("There is no folder to keep names in.".into());
            return;
        };
        let photos = person.photos.len();
        let chosen = marked > 0;
        let changed = People::update(&file, |people| {
            // A person named before is renamed: their faces and photos go with the new name.
            let earlier = naming
                .name
                .as_deref()
                .and_then(|was| people.named(was))
                .map(|at| people.people.remove(at));
            let mut person = person;
            if let Some(mut earlier) = earlier {
                // Every photo shown, nothing marked: those taken out stay out.
                if !chosen {
                    person.photos.retain(|photo| !earlier.out.contains(photo));
                }
                earlier.first.clone_from(&person.first);
                earlier.last.clone_from(&person.last);
                earlier.comment.clone_from(&person.comment);
                earlier.tags.clone_from(&person.tags);
                earlier.take_in(Person {
                    faces: std::mem::take(&mut person.faces),
                    photos: std::mem::take(&mut person.photos),
                    ..Person::default()
                });
                person = earlier;
            }
            people.name(person);
        });
        match changed {
            Ok(named) => {
                self.faces.named = named;
                self.faces.naming = Some(Naming {
                    face: naming.face,
                    name: Some(name.clone()),
                });
                self.show_people_rows(ui);
                if let Some(Narrow::Person(title, _)) = &mut self.narrow {
                    title.clone_from(&name);
                }
                ui.set_browser_status(
                    format!(
                        "Named {} {name}.",
                        super::organize::count(photos, "photo", "photos")
                    )
                    .into(),
                );
                self.refresh(ui);
            }
            Err(error) => ui.set_browser_status(error.into()),
        }
    }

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
        let listed = self.photo_paths();
        let mut paths = listed.clone();
        // A video's frame, kept apart, is looked through with the photos, though the list does
        // not hold it.
        if let Intent::Face(photo) = &intent
            && !paths.contains(photo)
        {
            paths.push(photo.clone());
        }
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
        self.faces.listing = listed;
        match self.faces.thread() {
            Ok(thread) => {
                let g = thread.search.fetch_add(1, Ordering::Relaxed) + 1;
                thread.submit(Job::Index(g, paths));
            }
            Err(error) => ui.set_browser_status(error.into()),
        }
    }

    /// Find photos with this face for a video's frame, kept apart: the listed photos with the
    /// frame's largest face.
    pub(super) fn find_face_in(&mut self, ui: &Main, frame: PathBuf) {
        self.search_faces(ui, Intent::Face(frame));
    }

    /// Carries out a face command of the menus.
    pub(super) fn face_act(&mut self, ui: &Main, command: Command) {
        match command {
            Command::FindFace => {
                let Some(photo) = self.selected.clone() else {
                    ui.set_browser_status("Choose a photo with a face first.".into());
                    return;
                };
                if !self.face_models_ready(ui) {
                    return;
                }
                // A video's face is looked for in the frame shown: where it stands when it plays
                // or is paused, else a second in.
                if crate::files::kind_of(&photo) == Some(crate::files::FileKind::Video) {
                    let playback = ui.global::<crate::workspaces::viewer::Playback>();
                    let at = if playback.get_playing() {
                        f64::from(playback.get_position())
                    } else {
                        1.0
                    };
                    ui.set_browser_status("Taking the frame to look for its face…".into());
                    self.send(ui, super::io::Request::FaceFrame(photo, at));
                    return;
                }
                self.search_faces(ui, Intent::Face(photo));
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
                if self.photo_paths() != self.faces.listing {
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
        // Either search groups the faces of the photos listed: Take out and People use them. A
        // video's frame kept apart is no photo of the list, and no group holds it.
        let listed = self.photo_paths();
        self.faces.groups = indexed
            .people
            .iter()
            .map(|group| super::io::faces::Group {
                photos: group
                    .photos
                    .iter()
                    .filter(|p| listed.contains(p))
                    .cloned()
                    .collect(),
                face: group.face.clone(),
            })
            .filter(|group| !group.photos.is_empty())
            .collect();
        match intent {
            Some(Intent::People) => {
                self.read_names();
                self.show_people_rows(ui);
                let faces: usize = found.iter().map(|(_, faces)| faces.len()).sum();
                let note = match self.faces.people.len() {
                    0 => "No faces were found in these photos.".to_owned(),
                    n => format!(
                        "{n} {} in {faces} face{}.",
                        if n == 1 { "person" } else { "people" },
                        if faces == 1 { "" } else { "s" }
                    ),
                };
                let organizer = ui.global::<Organizer>();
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
                let listed = self.photo_paths();
                let photos: BTreeSet<PathBuf> = found
                    .iter()
                    // A video's frame kept apart is no photo of the list.
                    .filter(|(path, _)| *path != photo || listed.contains(path))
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
                self.read_names();
                let name = self
                    .faces
                    .named
                    .recognize(&face.description)
                    // A photo taken out of the person is not theirs, whatever the face says.
                    .filter(|at| !self.faces.named.people[*at].out.contains(&photo))
                    .map(|at| self.faces.named.people[at].name());
                self.faces.naming = Some(Naming {
                    face: face.description.clone(),
                    name: name.clone(),
                });
                self.show_people_rows(ui);
                let title = name.unwrap_or_else(|| "Photos with this face".to_owned());
                self.narrow_to_person(ui, title, photos);
            }
            None => {}
        }
    }

    /// Opens a row of the People list: the photos of that person.
    pub(super) fn open_person(&mut self, ui: &Main, row: i32) {
        let Some(at) = usize::try_from(row).ok() else {
            return;
        };
        let (Some(shown), Some(title)) = (
            self.faces.people.get(at).cloned(),
            titles(&self.faces.people).get(at).cloned(),
        ) else {
            return;
        };
        self.faces.naming = Some(Naming {
            face: shown.face,
            name: shown.named,
        });
        self.narrow_to_person(ui, title, shown.photos);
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
            library.faces.groups.clear();
            library.faces.naming = None;
            library.faces.intent = None;
            ui.global::<Organizer>().set_people(ModelRc::default());
            ui.global::<Organizer>().set_people_note("".into());
            // The photos of a person shown are no longer known.
            if matches!(library.narrow, Some(Narrow::Person(..))) {
                library.narrow = None;
                library.refresh(&ui);
            }
            // The faces kept with the names go too; the names stay.
            // Only a file that holds a face is written: forgetting writes no new one.
            let faces_kept = library
                .faces
                .named
                .people
                .iter()
                .any(|person| !person.faces.is_empty());
            if let Some(file) = library
                .people_file()
                .filter(|file| faces_kept && file.exists() && !super::io::thumbnails::held())
                && let Err(error) = People::update(&file, |people| {
                    for person in &mut people.people {
                        person.faces.clear();
                    }
                })
            {
                ui.set_browser_status(error.into());
            }
            library
                .faces
                .named
                .people
                .iter_mut()
                .for_each(|person| person.faces.clear());
            library.person_names = names_of(&library.faces.named, &[]);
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
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.global::<Organizer>().on_person_act(move |act| {
        if let Some(ui) = weak.upgrade() {
            library.borrow_mut().person_act(&ui, act);
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.global::<Organizer>().on_person_save(move || {
        if let Some(ui) = weak.upgrade() {
            library.borrow_mut().person_save(&ui);
        }
    });
    // The names known before any search, so that the search box finds the photos named.
    state.borrow_mut().read_names();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn photos(names: &[&str]) -> BTreeSet<PathBuf> {
        names
            .iter()
            .map(|name| PathBuf::from(format!("/p/{name}")))
            .collect()
    }

    #[test]
    fn named_people_come_first_by_name_with_their_photos_and_without_those_taken_out() {
        let (ann, bob, someone) = (vec![1.0, 0.0], vec![0.0, 1.0], vec![-1.0, 0.0]);
        let mut named = People::default();
        named.name(Person {
            first: "Zoe".into(),
            faces: vec![bob.clone()],
            photos: photos(&["named-on.jpg", "elsewhere.jpg"]),
            out: photos(&["b2.jpg"]),
            ..Person::default()
        });
        named.name(Person {
            first: "Ann".into(),
            faces: vec![ann.clone()],
            ..Person::default()
        });
        let groups = [
            Group {
                photos: photos(&["a1.jpg", "a2.jpg", "a3.jpg"]),
                face: ann,
            },
            Group {
                photos: photos(&["s1.jpg", "s2.jpg"]),
                face: someone,
            },
            Group {
                photos: photos(&["b1.jpg", "b2.jpg"]),
                face: bob,
            },
        ];
        let listed = photos(&[
            "a1.jpg",
            "a2.jpg",
            "a3.jpg",
            "s1.jpg",
            "s2.jpg",
            "b1.jpg",
            "b2.jpg",
            "named-on.jpg",
        ]);
        let rows = shown(&named, &groups, &listed);
        assert_eq!(titles(&rows), ["Ann", "Zoe", "Person 1", "Person 2"]);
        assert_eq!(
            rows[3].photos,
            photos(&["b2.jpg"]),
            "taken out, b2 shows apart, to name"
        );
        assert_eq!(
            rows[1].photos,
            photos(&["b1.jpg", "named-on.jpg"]),
            "b2 is out; elsewhere is not listed"
        );
        let names = names_of(&named, &rows);
        assert_eq!(
            names.get(&PathBuf::from("/p/a2.jpg")).map(|n| n.trim()),
            Some("ann")
        );
        assert!(
            names.contains_key(&PathBuf::from("/p/elsewhere.jpg")),
            "named on, listed or not"
        );
        assert!(!names.contains_key(&PathBuf::from("/p/s1.jpg")));
    }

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
