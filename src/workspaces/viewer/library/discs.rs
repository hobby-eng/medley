//! File → Import from hospital disc…: the studies of a CD, a DVD, a stick or a folder of scans,
//! read from the disc's own list or from the files themselves, and the ones ticked copied into a
//! folder with a name for each patient's study and series. The disc never changes, no file is
//! replaced, and nothing is read or written while StegoCode is open.
use super::{
    Library, Main,
    io::{Request, thumbnails},
    jobs::{Job, Report},
};
use crate::albums::folder_name;
use crate::files;
use crate::media::dicom::{
    self,
    disc::{self, Belongs},
};
use crate::workspaces::viewer::{HospitalDisc, StudyRow};
use slint::{ComponentHandle, Model, ModelRc, VecModel};
use std::{
    cell::RefCell,
    collections::HashMap,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
};

/// The most files of a disc without a list looked at, and how deep they lie.
const REACH: files::walk::Reach = files::walk::Reach {
    deepest: 16,
    folders: 20_000,
    mounted: false,
};
const MOST_FILES: usize = 500_000;

/// The pictures of a series, in the order of the disc's list or their numbers.
struct Series {
    name: String,
    files: Vec<PathBuf>,
}

/// A study of a patient, as the window lists it.
struct Study {
    title: String,
    detail: String,
    /// The name of its folder.
    name: String,
    series: Vec<Series>,
}

/// What the window lists, shared with the threads that read it and copy from it.
type Studies = Arc<Mutex<Arc<Vec<Study>>>>;

fn held(studies: &Studies) -> Arc<Vec<Study>> {
    studies
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
}

fn put(studies: &Studies, list: Vec<Study>) {
    *studies.lock().unwrap_or_else(PoisonError::into_inner) = Arc::new(list);
}

/// The discs and sticks put in that have a list of scans at their top.
fn found() -> Vec<PathBuf> {
    crate::platform::mounts::discs()
        .into_iter()
        .filter(|top| list_of(top).is_some())
        .collect()
}

/// The list at the top of a disc, whatever the case of its name.
fn list_of(top: &Path) -> Option<PathBuf> {
    disc::Finder::default().find(top, disc::NAME)
}

/// The words that are there, one after another.
pub(super) fn joined(parts: &[&str], between: &str) -> String {
    parts
        .iter()
        .filter(|part| !part.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join(between)
}

/// What a series is called: its number, what it is of and how it was taken.
pub(super) fn series_name(belongs: &Belongs) -> String {
    let number = match belongs.series_number.parse::<u32>() {
        Ok(number) => format!("{number:02}"),
        Err(_) => String::new(),
    };
    let about = if belongs.series.is_empty() {
        joined(&[&belongs.modality, &belongs.body_part], " ")
    } else {
        belongs.series.to_string()
    };
    match joined(&[&number, &about], " ") {
        name if name.is_empty() => "Series".into(),
        name => name,
    }
}

/// The files put together by study and series, in the order they first come.
fn sorted(files: Vec<(PathBuf, Belongs)>) -> Vec<Study> {
    struct Found {
        first: Belongs,
        series: Vec<(Belongs, Vec<(PathBuf, f64)>)>,
        places: HashMap<Arc<str>, usize>,
    }
    let (mut found, mut places): (Vec<Found>, HashMap<_, usize>) = (Vec::new(), HashMap::new());
    for (path, belongs) in files {
        let key = (
            belongs.patient_id.clone(),
            belongs.patient.clone(),
            belongs.study_uid.clone(),
        );
        let at = *places.entry(key).or_insert_with(|| {
            found.push(Found {
                first: belongs.clone(),
                series: Vec::new(),
                places: HashMap::new(),
            });
            found.len() - 1
        });
        let study = &mut found[at];
        let number = belongs.number.parse::<f64>().unwrap_or(0.0);
        let count = study.series.len();
        let at = *study
            .places
            .entry(belongs.series_uid.clone())
            .or_insert(count);
        if at == count {
            study.series.push((belongs, Vec::new()));
        }
        study.series[at].1.push((path, number));
    }
    found
        .into_iter()
        .map(|study| {
            let about = &study.first;
            let patient = if about.patient.is_empty() {
                "No name"
            } else {
                &about.patient
            };
            let what = if about.study.is_empty() {
                joined(&[&about.modality, &about.body_part], " ")
            } else {
                about.study.to_string()
            };
            let pictures: usize = study.series.iter().map(|(_, files)| files.len()).sum();
            let many = |n: usize, one: &str, more: &str| match n {
                1 => format!("1 {one}"),
                n => format!("{n} {more}"),
            };
            Study {
                title: joined(&[patient, &about.date, &what], ", "),
                detail: joined(
                    &[
                        &about.modality,
                        &many(study.series.len(), "series", "series"),
                        &many(pictures, "file", "files"),
                    ],
                    " · ",
                ),
                name: folder_name(&joined(&[patient, &about.date, &what], " ")),
                series: study
                    .series
                    .iter()
                    .map(|(about, files)| {
                        let mut files = files.clone();
                        files.sort_by(|a, b| a.1.total_cmp(&b.1));
                        Series {
                            name: folder_name(&series_name(about)),
                            files: files.into_iter().map(|(path, _)| path).collect(),
                        }
                    })
                    .collect(),
            }
        })
        .collect()
}

/// What the file at `path` says it belongs to; `None` for one that is no scan.
fn belongs(path: &Path) -> Option<Belongs> {
    let mark = files::read_range(path, 0, 132).ok()?;
    dicom::is_dicom(&mark).then(|| Belongs::at(path)).flatten()
}

/// The studies on the disc or in the folder at `top`, and what to say of them.
fn read(top: &Path, stop: &AtomicBool, report: &Report) -> Result<(Vec<Study>, String), String> {
    let still = || !stop.load(Ordering::Relaxed) && !thumbnails::held();
    if let Some(list) = list_of(top) {
        let listed = files::read_document(&list, disc::MOST_BYTES).and_then(|b| disc::read(&b));
        if let Ok(list) = listed {
            let cut = list.cut;
            let mut finder = disc::Finder::default();
            let (mut files, mut missing) = (Vec::new(), 0_usize);
            for one in list.files {
                if !still() {
                    return Err("Stopped.".into());
                }
                match finder.find(top, &one.steps) {
                    Some(path) => files.push((path, one.belongs)),
                    None => missing += 1,
                }
            }
            for (n, steps) in list.strays.iter().enumerate() {
                if !still() {
                    return Err("Stopped.".into());
                }
                if n.is_multiple_of(100) {
                    report.line(format!("Looked at {n} of {} files…", list.strays.len()));
                }
                match finder.find(top, steps) {
                    // A disc has reports and programs too, which belong to nobody.
                    Some(path) => files.extend(belongs(&path).map(|belongs| (path, belongs))),
                    None => missing += 1,
                }
            }
            if !files.is_empty() {
                let studies = sorted(files);
                let said = match missing {
                    _ if cut => "Medley could not read all of the disc's list: some files may be \
                                 missing."
                        .to_owned(),
                    0 => String::new(),
                    n => format!("{n} files that the disc's list names are not on it."),
                };
                return Ok((studies, said));
            }
        }
    }
    // No list, or none that leads to a file: the files say it themselves.
    let mut files = Vec::new();
    let (mut looked, mut cut) = (0_usize, false);
    let walked = files::walk::walk(top, &REACH, &still, &mut |entry| {
        looked += 1;
        if looked.is_multiple_of(100) {
            report.line(format!(
                "Looked at {looked} files, {} scans among them…",
                files.len()
            ));
        }
        let path = entry.path();
        if let Some(belongs) = belongs(&path)
            && !path
                .file_name()
                .is_some_and(|name| name.eq_ignore_ascii_case(disc::NAME))
        {
            files.push((path, belongs));
        }
        cut = looked == MOST_FILES;
        !cut
    })
    .map_err(|error| format!("{}: {error}", files::label(top)))?;
    if walked.stopped {
        return Err("Stopped.".into());
    }
    if files.is_empty() {
        return Err(
            "There are no scans here: no list of a hospital's disc and no DICOM files.".into(),
        );
    }
    let said = if cut || walked.cut {
        "There are more files here than Medley looks through: some may be missing."
    } else {
        ""
    };
    Ok((sorted(files), said.into()))
}

/// A folder of this name in `parent` that is not there yet, made.
fn new_folder(parent: &Path, name: &str) -> Result<PathBuf, String> {
    for n in 1..1000 {
        let path = parent.join(if n == 1 {
            name.to_owned()
        } else {
            format!("{name} ({n})")
        });
        match std::fs::create_dir(&path) {
            Ok(()) => return Ok(path),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(format!("{}: {error}", path.display())),
        }
    }
    Err(format!(
        "{} has too many folders of one name.",
        parent.display()
    ))
}

/// Copies the studies at these places into `folder`; gives the first folder of pictures made
/// and what to say.
fn copy(
    studies: &[Study],
    chosen: &[usize],
    folder: &Path,
    stop: &AtomicBool,
    report: &Report,
) -> Result<(PathBuf, String), String> {
    let still = || !stop.load(Ordering::Relaxed) && !thumbnails::held();
    let chosen: Vec<&Study> = chosen.iter().filter_map(|&n| studies.get(n)).collect();
    let of: usize = chosen
        .iter()
        .flat_map(|study| &study.series)
        .map(|series| series.files.len())
        .sum();
    let (mut done, mut first, mut problem) = (0_usize, None, None);
    'all: for study in &chosen {
        let mut into = None;
        for series in &study.series {
            // A disk that is full by now still leaves what was copied before.
            let into = into
                .get_or_insert_with(|| new_folder(folder, &study.name))
                .clone()
                .and_then(|into| new_folder(&into, &series.name));
            let into = match into {
                Ok(into) => into,
                Err(error) => {
                    problem.get_or_insert(error);
                    break 'all;
                }
            };
            first.get_or_insert_with(|| into.clone());
            for (n, path) in series.files.iter().enumerate() {
                if !still() {
                    problem = Some("it was stopped".to_owned());
                    break 'all;
                }
                if done.is_multiple_of(10) {
                    report.line(format!("Copying {} of {of}…", done + 1));
                }
                // Discs name their files without an extension, which nothing would open.
                let target = into.join(format!("{:04}.dcm", n + 1));
                let copied = std::fs::File::open(path)
                    .map_err(|error| error.to_string())
                    .and_then(|mut from| {
                        files::publish_copy_with(&target, path, |file| {
                            std::io::copy(&mut from, file).map(|_| ())
                        })
                    });
                match copied {
                    Ok(()) => done += 1,
                    Err(error) => {
                        problem.get_or_insert(format!("{}: {error}", files::label(path)));
                    }
                }
            }
        }
    }
    let first = first.ok_or_else(|| {
        problem
            .clone()
            .unwrap_or_else(|| "Tick a study first.".into())
    })?;
    let said = format!("Copied {done} of {of} files into {}.", folder.display());
    Ok((
        first,
        match problem {
            Some(problem) => format!("{said} First problem: {problem}."),
            None => said,
        },
    ))
}

fn show(ui: &Main, busy: bool, line: &str) {
    let window = ui.global::<HospitalDisc>();
    window.set_busy(busy);
    window.set_status(line.into());
}

/// Lists what is on the disc or in the folder at `top`, and says what of it is odd.
fn list(
    top: &Path,
    studies: &Studies,
    stop: &AtomicBool,
    report: &Report,
) -> Result<String, String> {
    let place = top.to_string_lossy().into_owned();
    report.show(move |ui| ui.global::<HospitalDisc>().set_place(place.into()));
    report.line("Reading what is there…".into());
    let (found, said) = read(top, stop, report)?;
    // One study is what the person came for.
    let only = found.len() == 1;
    let rows: Vec<StudyRow> = found
        .iter()
        .map(|study| StudyRow {
            title: study.title.as_str().into(),
            detail: study.detail.as_str().into(),
            chosen: only,
        })
        .collect();
    put(studies, found);
    report.show(move |ui| {
        ui.global::<HospitalDisc>()
            .set_studies(ModelRc::new(VecModel::from(rows)));
    });
    Ok(if said.is_empty() && !only {
        "Tick the studies to copy.".into()
    } else {
        said
    })
}

/// Empties the window's list before it is filled anew.
fn emptied(ui: &Main, studies: &Studies) {
    let window = ui.global::<HospitalDisc>();
    window.set_studies(ModelRc::default());
    window.set_place("".into());
    put(studies, Vec::new());
}

impl Library {
    /// Opens the folder the scans were copied into.
    fn open_copied(&mut self, ui: &Main, folder: &str) {
        let g = self.next_scan();
        self.send(ui, Request::Folder(g, folder.into()));
    }
}

/// Connects Import from hospital disc…'s window.
pub(super) fn wire(ui: &Main, state: &Rc<RefCell<Library>>) {
    let job = Rc::new(Job::default());
    let studies = Studies::default();
    let window = ui.global::<HospitalDisc>();
    let (weak, reading, listed) = (ui.as_weak(), job.clone(), studies.clone());
    window.on_open(move || {
        let Some(ui) = weak.upgrade() else { return };
        ui.invoke_show_disc();
        emptied(&ui, &listed);
        let studies = listed.clone();
        reading.start(&ui, "viewer-disc", show, move |stop, report| {
            thumbnails::wait_while_held();
            report.line("Looking for a disc…".into());
            match found().first() {
                Some(top) => list(top, &studies, stop, report),
                None => Ok(
                    "No hospital's disc is in the computer: put it in and look again, or \
                            choose a folder."
                        .into(),
                ),
            }
        });
    });
    let (weak, reading, listed) = (ui.as_weak(), job.clone(), studies.clone());
    window.on_choose(move || {
        let Some(ui) = weak.upgrade() else { return };
        let studies = listed.clone();
        reading.start(&ui, "viewer-disc", show, move |stop, report| {
            report.line("Choose the disc or the folder…".into());
            let Some(top) = files::choose(files::role::DISC_FROM, 0)?.into_iter().next() else {
                return Ok(String::new());
            };
            thumbnails::wait_while_held();
            // What was listed before stays until another place is chosen.
            put(&studies, Vec::new());
            report.show(|ui| ui.global::<HospitalDisc>().set_studies(ModelRc::default()));
            list(Path::new(&top), &studies, stop, report)
        });
    });
    let stopping = job.clone();
    window.on_stop(move || stopping.stop());
    let weak = ui.as_weak();
    window.on_tick(move |n, chosen| {
        let Some(ui) = weak.upgrade() else { return };
        let rows = ui.global::<HospitalDisc>().get_studies();
        if let Some((n, mut row)) = usize::try_from(n)
            .ok()
            .and_then(|n| Some((n, rows.row_data(n)?)))
        {
            row.chosen = chosen;
            rows.set_row_data(n, row);
        }
    });
    let weak = ui.as_weak();
    window.on_import(move || {
        let Some(ui) = weak.upgrade() else { return };
        let chosen: Vec<usize> = ui
            .global::<HospitalDisc>()
            .get_studies()
            .iter()
            .enumerate()
            .filter(|(_, row)| row.chosen)
            .map(|(n, _)| n)
            .collect();
        if chosen.is_empty() {
            show(&ui, false, "Tick a study first.");
            return;
        }
        let studies = studies.clone();
        job.start(&ui, "viewer-disc", show, move |stop, report| {
            report.line("Choose the folder the scans go into…".into());
            let Some(folder) = files::choose(files::role::DISC, 0)?.into_iter().next() else {
                return Ok("Nothing was copied.".into());
            };
            thumbnails::wait_while_held();
            let (first, said) = copy(&held(&studies), &chosen, Path::new(&folder), stop, report)?;
            report.show(move |ui| {
                ui.global::<HospitalDisc>()
                    .invoke_copied(first.to_string_lossy().as_ref().into());
            });
            Ok(said)
        });
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    window.on_copied(move |folder| {
        if let (Some(ui), Ok(mut library)) = (weak.upgrade(), library.try_borrow_mut()) {
            library.open_copied(&ui, &folder);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn belongs(patient: &str, study: &str, series: &str, number: &str) -> Belongs {
        Belongs {
            patient: patient.into(),
            study_uid: study.into(),
            series_uid: series.into(),
            series_number: series.into(),
            date: "2024-05-03".into(),
            study: "CT chest / abdomen".into(),
            modality: "CT".into(),
            number: number.into(),
            ..Belongs::default()
        }
    }

    #[test]
    fn files_come_together_by_study_and_series() {
        let files = [
            ("a", belongs("DOE JANE", "1", "1", "2")),
            ("b", belongs("DOE JANE", "1", "2", "1")),
            ("c", belongs("DOE JANE", "1", "1", "1")),
            ("d", belongs("", "2", "1", "")),
        ];
        let studies = sorted(
            files
                .map(|(path, belongs)| (PathBuf::from(path), belongs))
                .into(),
        );
        assert_eq!(studies.len(), 2);
        assert_eq!(studies[0].title, "DOE JANE, 2024-05-03, CT chest / abdomen");
        assert_eq!(studies[0].detail, "CT · 2 series · 3 files");
        assert_eq!(studies[0].name, "DOE JANE 2024-05-03 CT chest - abdomen");
        assert_eq!(studies[0].series[0].files, ["c", "a"].map(PathBuf::from));
        assert_eq!(studies[0].series[1].name, "02 CT");
        assert!(studies[1].title.starts_with("No name"));
    }

    #[test]
    fn a_study_is_copied_beside_one_of_its_name() -> Result<(), String> {
        let base = files::scratch_folder("disc-copy");
        let source = base.join("IM1");
        std::fs::write(&source, b"scan").map_err(|e| e.to_string())?;
        let studies = sorted(vec![(source.clone(), belongs("DOE JANE", "1", "3", "1"))]);
        let (report, _) = super::super::jobs::gathered();
        let go = AtomicBool::new(false);
        let (first, said) = copy(&studies, &[0], &base, &go, &report)?;
        let (second, _) = copy(&studies, &[0], &base, &go, &report)?;
        let bytes = std::fs::read(first.join("0001.dcm")).map_err(|e| e.to_string())?;
        std::fs::remove_dir_all(&base).map_err(|e| e.to_string())?;
        assert_eq!(bytes, b"scan");
        assert!(said.starts_with("Copied 1 of 1 files"), "{said}");
        assert_ne!(first, second, "nothing is put into a folder that was there");
        assert!(first.ends_with("DOE JANE 2024-05-03 CT chest - abdomen/03 CT"));
        Ok(())
    }
}
