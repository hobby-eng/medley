//! The faces thread: it fetches the face models on a click, finds and describes the faces of
//! listed photos for People and Find photos with this face, and judges which way is up for
//! Rotate, Auto by content. It runs apart from the image worker, so a long search never holds a
//! preview. The descriptions of each photo are kept in `$XDG_DATA_HOME/medley/faces.txt`, read
//! and written by this account alone, so a photo is read only once while it stays the same.
use super::{Event, send};
use crate::files::owner;
use crate::media::faces::{self, Face, Models};
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, mpsc};

/// The longest side a photo is read at for its faces; larger photos are shrunk first.
const READ_SIDE: u32 = 1600;
/// The largest face cache read back.
const CACHE_LIMIT: u64 = 256 * 1024 * 1024;

/// A face of a photo: where it is and its description.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::workspaces::viewer) struct Found {
    /// Left, top, width and height as parts of the photo's width and height.
    pub area: [f32; 4],
    pub description: Vec<f32>,
}

/// Work for the faces thread.
pub(in crate::workspaces::viewer) enum Job {
    /// Fetches the models that are missing; the flag stops it.
    Fetch(Arc<AtomicBool>),
    /// Finds the faces of the photos for search `g`.
    Index(u64, Vec<PathBuf>),
    /// Judges which way is up for the photo of edit `g`.
    Upright(u64, PathBuf),
    /// Forgets every face found: deletes the cache.
    Forget,
}

/// The faces of each photo of a search, and the people they make, the person with the most
/// photos first.
pub(in crate::workspaces::viewer) struct Indexed {
    pub found: Vec<(PathBuf, Vec<Found>)>,
    pub people: Vec<Group>,
}

/// A person the faces of a search make: the photos, each counted once, and the face, the
/// average of the faces' descriptions.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::workspaces::viewer) struct Group {
    pub photos: BTreeSet<PathBuf>,
    pub face: Vec<f32>,
}

/// What the faces thread tells the window.
pub(in crate::workspaces::viewer) enum Said {
    /// How far a fetch is, as a line for the dialog; `done` once it ended, with whether the
    /// models are all there.
    Fetching { line: String, done: Option<bool> },
    /// Photos read so far of `total` for search `g`.
    Reading(u64, usize, usize),
    /// The faces of each photo of search `g`, or why there are none.
    Indexed(u64, Result<Indexed, String>),
    /// Quarter turns to the right that make the photo of edit `g` upright.
    Upright(u64, PathBuf, Result<Option<u8>, String>),
    /// The models are missing or not the expected files, and why.
    Unready(String),
}

/// The handle the window keeps.
pub(in crate::workspaces::viewer) struct Faces {
    jobs: mpsc::Sender<Job>,
    /// The search in force; an older one stops.
    pub search: Arc<AtomicU64>,
}

impl Faces {
    pub fn start(events: mpsc::Sender<Event>) -> std::io::Result<Self> {
        let (jobs, receive) = mpsc::channel();
        let search = Arc::new(AtomicU64::new(0));
        let current = search.clone();
        std::thread::Builder::new()
            .name("viewer-faces".into())
            .spawn(move || {
                let mut models: Option<Models> = None;
                while let Ok(job) = receive.recv() {
                    let said = run(job, &mut models, &current, &events);
                    if let Some(said) = said
                        && send(&events, Event::Faces(said)).is_err()
                    {
                        break;
                    }
                }
            })?;
        Ok(Self { jobs, search })
    }

    pub fn submit(&self, job: Job) {
        let _ = self.jobs.send(job);
    }
}

fn run(
    job: Job,
    models: &mut Option<Models>,
    current: &AtomicU64,
    events: &mpsc::Sender<Event>,
) -> Option<Said> {
    match job {
        Job::Fetch(stop) => {
            let done = fetch(&stop, events);
            // Files fetched again load again.
            *models = None;
            Some(Said::Fetching {
                line: match &done {
                    Ok(()) => "The face models are ready.".to_owned(),
                    Err(error) => error.clone(),
                },
                done: Some(faces::models_present()),
            })
        }
        Job::Index(g, paths) => Some(match loaded(models) {
            Ok(m) => Said::Indexed(
                g,
                index(m, g, &paths, current, events).map(|found| Indexed {
                    people: people(&found),
                    found,
                }),
            ),
            Err(error) => Said::Unready(error),
        }),
        Job::Upright(g, path) => Some(match loaded(models) {
            Ok(m) => {
                super::thumbnails::wait_while_held();
                let turns = read(&path).and_then(|photo| m.upright_turns(&photo));
                Said::Upright(g, path, turns)
            }
            Err(error) => Said::Unready(error),
        }),
        Job::Forget => Some(Said::Fetching {
            line: match cache_file().map(std::fs::remove_file) {
                Some(Err(error)) if error.kind() != std::io::ErrorKind::NotFound => {
                    format!("Could not forget the faces: {error}")
                }
                _ => "Medley forgot every face it had found.".to_owned(),
            },
            done: None,
        }),
    }
}

/// The models, loaded once.
fn loaded(models: &mut Option<Models>) -> Result<&Models, String> {
    if models.is_none() {
        let folder = faces::model_folder().ok_or("There is no folder for the face models.")?;
        *models = Some(Models::load(&folder)?);
    }
    models
        .as_ref()
        .ok_or_else(|| "The face models did not load.".to_owned())
}

#[cfg(feature = "network")]
fn fetch(stop: &AtomicBool, events: &mpsc::Sender<Event>) -> Result<(), String> {
    let folder = faces::model_folder().ok_or("There is no folder for the face models.")?;
    owner::folder(&folder)?;
    // Parts a download left when Medley stopped in the middle.
    if let Ok(entries) = std::fs::read_dir(&folder) {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name.starts_with(".medley-") && name.ends_with(".part") {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
    for model in &faces::MODELS {
        let into = folder.join(model.file);
        if std::fs::metadata(&into).is_ok_and(|m| m.len() == model.size)
            && std::fs::read(&into).is_ok_and(|bytes| faces::sha256_hex(&bytes) == model.sha256)
        {
            continue;
        }
        let wanted = crate::network::Wanted {
            address: model.address,
            size: model.size,
            sha256: model.sha256,
        };
        let mut shown = 0;
        crate::network::fetch(&wanted, &into, stop, |received| {
            // A line each megabyte is enough.
            if received / 1_048_576 != shown {
                shown = received / 1_048_576;
                let _ = send(
                    events,
                    Event::Faces(Said::Fetching {
                        line: format!(
                            "{}: {} of {} MB…",
                            model.name,
                            received / 1_048_576,
                            model.size.div_ceil(1_048_576)
                        ),
                        done: None,
                    }),
                );
            }
        })?;
    }
    Ok(())
}

#[cfg(not(feature = "network"))]
fn fetch(_: &AtomicBool, _: &mpsc::Sender<Event>) -> Result<(), String> {
    Err(
        "This Medley was built without going online: put the face models in the folder by hand."
            .into(),
    )
}

/// The people the faces make, people with the most photos first. A photo counts once per person.
fn people(found: &[(PathBuf, Vec<Found>)]) -> Vec<Group> {
    let faces: Vec<(&PathBuf, &Found)> = found
        .iter()
        .flat_map(|(path, faces)| faces.iter().map(move |face| (path, face)))
        .collect();
    let descriptions: Vec<Vec<f32>> = faces.iter().map(|(_, f)| f.description.clone()).collect();
    let mut people: Vec<(BTreeSet<PathBuf>, Vec<&[f32]>)> = Vec::new();
    for ((path, face), person) in faces.iter().zip(faces::group(&descriptions)) {
        if people.len() <= person {
            people.resize_with(person + 1, Default::default);
        }
        people[person].0.insert((*path).clone());
        people[person].1.push(&face.description);
    }
    let mut people: Vec<Group> = people
        .into_iter()
        .map(|(photos, faces)| Group {
            photos,
            face: faces::mean(faces),
        })
        .collect();
    people.sort_by_key(|group| std::cmp::Reverse(group.photos.len()));
    people
}

/// A photo upright, shrunk to at most [`READ_SIDE`].
fn read(path: &Path) -> Result<image::RgbImage, String> {
    super::read_upright(path, READ_SIDE)
}

/// The faces of each photo, from the cache when the file is unchanged.
fn index(
    models: &Models,
    g: u64,
    paths: &[PathBuf],
    current: &AtomicU64,
    events: &mpsc::Sender<Event>,
) -> Result<Vec<(PathBuf, Vec<Found>)>, String> {
    let file = cache_file();
    let mut cache = file
        .as_deref()
        .and_then(|f| owner::read(f, CACHE_LIMIT).ok())
        .map(|bytes| parse(&String::from_utf8_lossy(&bytes)))
        .unwrap_or_default();
    let mut found = Vec::with_capacity(paths.len());
    let mut changed = false;
    let save = |cache: &Cache| -> Result<(), String> {
        if let Some(file) = &file {
            if let Some(folder) = file.parent() {
                owner::folder(folder)?;
            }
            owner::replace(file, write(cache).as_bytes(), owner::Flush::Cached)?;
        }
        Ok(())
    };
    for (n, path) in paths.iter().enumerate() {
        super::thumbnails::wait_while_held();
        if current.load(Ordering::Relaxed) != g {
            // What was read so far is kept, so the next search goes on from there.
            if changed {
                save(&cache)?;
            }
            return Err("A newer face search started.".into());
        }
        let stamp = stamp(path);
        let faces = match cache.get(path) {
            Some((was, faces)) if Some(*was) == stamp => faces.clone(),
            // A photo that cannot be read now, as on a drive that went away, has no faces for
            // this search and is tried again in the next.
            _ => match read(path).and_then(|photo| describe(models, &photo)) {
                Ok(faces) => {
                    // A video's frame, kept only for one search, is not remembered.
                    let passing = path
                        .parent()
                        .is_some_and(|folder| folder.ends_with("face-frames"));
                    if let Some(stamp) = stamp.filter(|_| !passing) {
                        cache.insert(path.clone(), (stamp, faces.clone()));
                        changed = true;
                    }
                    faces
                }
                Err(_) => Vec::new(),
            },
        };
        found.push((path.clone(), faces));
        if n % 4 == 3 {
            send(events, Event::Faces(Said::Reading(g, n + 1, paths.len())))?;
        }
    }
    if changed {
        super::thumbnails::wait_while_held();
        save(&cache)?;
    }
    Ok(found)
}

/// Every face of an upright photo with its description.
fn describe(models: &Models, photo: &image::RgbImage) -> Result<Vec<Found>, String> {
    let (width, height) = (photo.width() as f32, photo.height() as f32);
    models
        .find(photo)?
        .iter()
        .map(|face: &Face| {
            Ok(Found {
                area: [
                    face.area[0] / width,
                    face.area[1] / height,
                    face.area[2] / width,
                    face.area[3] / height,
                ],
                description: models.describe(photo, face)?,
            })
        })
        .collect()
}

fn cache_file() -> Option<PathBuf> {
    crate::files::base_folder(crate::files::BaseFolder::Data)
        .map(|data| data.join("medley").join("faces.txt"))
}

/// A file's size and modification time, which say it is unchanged.
type Stamp = (u64, u64);
type Cache = HashMap<PathBuf, (Stamp, Vec<Found>)>;

fn stamp(path: &Path) -> Option<Stamp> {
    let meta = std::fs::metadata(path).ok()?;
    let modified = meta
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?;
    Some((meta.len(), modified.as_secs()))
}

/// The cache as text: a `P` line per photo with its stamp, then an `F` line per face with its
/// area and description. Paths with a tab or a line break are not kept.
fn write(cache: &Cache) -> String {
    let mut text = String::from("# Medley face descriptions; delete this file to forget them.\n");
    let mut paths: Vec<&PathBuf> = cache.keys().collect();
    paths.sort();
    for path in paths {
        let Some(shown) = path.to_str().filter(|p| !p.contains(['\t', '\n', '\r'])) else {
            continue;
        };
        let ((size, time), faces) = &cache[path];
        text.push_str(&format!("P\t{shown}\t{size}\t{time}\n"));
        for face in faces {
            let numbers = |values: &[f32]| {
                values
                    .iter()
                    .map(|v| format!("{v:.5}"))
                    .collect::<Vec<_>>()
                    .join(" ")
            };
            text.push_str(&format!(
                "F\t{}\t{}\n",
                numbers(&face.area),
                numbers(&face.description)
            ));
        }
    }
    text
}

fn parse(text: &str) -> Cache {
    let mut cache = Cache::new();
    let mut last: Option<PathBuf> = None;
    for line in text.lines() {
        let fields: Vec<&str> = line.split('\t').collect();
        match fields.as_slice() {
            ["P", path, size, time] => {
                let (Ok(size), Ok(time)) = (size.parse(), time.parse()) else {
                    last = None;
                    continue;
                };
                let path = PathBuf::from(path);
                cache.insert(path.clone(), ((size, time), Vec::new()));
                last = Some(path);
            }
            ["F", area, description] => {
                let numbers = |text: &str| -> Option<Vec<f32>> {
                    text.split(' ').map(|n| n.parse().ok()).collect()
                };
                let (Some(area), Some(description)) = (numbers(area), numbers(description)) else {
                    continue;
                };
                if let (Ok(area), Some(path)) = (<[f32; 4]>::try_from(area), &last)
                    && description.len() == 128
                    && let Some((_, faces)) = cache.get_mut(path)
                {
                    faces.push(Found { area, description });
                }
            }
            _ => {}
        }
    }
    cache
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(x: f32, size: f32, description: [f32; 2]) -> Found {
        let length = (description[0] * description[0] + description[1] * description[1]).sqrt();
        Found {
            area: [x, 0.0, size, size],
            description: vec![description[0] / length, description[1] / length],
        }
    }

    #[test]
    fn people_with_more_photos_come_first_and_a_photo_counts_once() {
        let (a, b) = ([1.0, 0.0], [0.0, 1.0]);
        let index = vec![
            (PathBuf::from("1.jpg"), vec![found(0.0, 0.2, b)]),
            (
                PathBuf::from("2.jpg"),
                vec![found(0.0, 0.2, a), found(0.5, 0.1, a)],
            ),
            (PathBuf::from("3.jpg"), vec![found(0.0, 0.2, a)]),
        ];
        let people = people(&index);
        assert_eq!(people.len(), 2);
        assert_eq!(
            people[0].photos,
            BTreeSet::from([PathBuf::from("2.jpg"), PathBuf::from("3.jpg")])
        );
        assert_eq!(people[1].photos, BTreeSet::from([PathBuf::from("1.jpg")]));
        assert_eq!(people[0].face, vec![1.0, 0.0], "the faces' average");
    }

    #[test]
    fn the_cache_reads_back_what_it_wrote_and_skips_odd_paths() {
        let face = Found {
            area: [0.1, 0.2, 0.3, 0.4],
            description: (0..128).map(|i| i as f32 / 256.0).collect(),
        };
        let mut cache = Cache::new();
        cache.insert(PathBuf::from("/p/a.jpg"), ((10, 20), vec![face.clone()]));
        cache.insert(PathBuf::from("/p/none.jpg"), ((1, 2), Vec::new()));
        cache.insert(PathBuf::from("/p/tab\tname.jpg"), ((1, 2), Vec::new()));
        let back = parse(&write(&cache));
        assert_eq!(back.len(), 2);
        assert_eq!(back[Path::new("/p/none.jpg")], ((1, 2), Vec::new()));
        let (stamp, faces) = &back[Path::new("/p/a.jpg")];
        assert_eq!(*stamp, (10, 20));
        assert_eq!(faces.len(), 1);
        assert!(
            faces[0]
                .description
                .iter()
                .zip(&face.description)
                .all(|(a, b)| (a - b).abs() < 1e-4)
        );
        assert!(parse("P\t/x\tnope\t1\nF\t1 2 3 4\t5\n").is_empty());
    }
}
