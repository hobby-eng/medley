//! Tools → Recognize text…: the selected photo's text, read by `media::ocr` on a thread of its
//! own, which also fetches the models on a click, checking each file before it keeps it. The
//! models load once and stay; nothing is read or fetched while StegoCode is open. The text can be
//! saved as a new text file, which never replaces one.
use super::{Library, Main, TextRecognition, io::thumbnails};
use crate::files;
use crate::media::{
    models::model_folder,
    ocr::{self, Engine},
};
use slint::ComponentHandle;
use std::{
    cell::RefCell,
    path::PathBuf,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
};

use crate::media::ocr::READ_SIDE;

enum Job {
    Fetch(Arc<AtomicBool>),
    Read(PathBuf, Arc<AtomicBool>),
    /// A PDF read page by page into a searchable copy beside it.
    #[cfg(feature = "books")]
    Pdf(PathBuf, Arc<AtomicBool>),
}

enum News {
    /// A line about the fetch; with `Some`, the fetch ended and the models are there or not.
    Fetching(String, Option<bool>),
    /// The lines of a photo, or why they could not be read, and whether the models failed
    /// their check, so they are fetched again.
    Read(PathBuf, Result<Vec<ocr::Line>, String>, bool),
    Saved(Result<PathBuf, String>),
    /// How far the reading of a PDF has come.
    #[cfg(feature = "books")]
    Pages(PathBuf, String),
    /// A PDF read: the searchable copy with the pages read and those that had text already, and
    /// the text read; or why not; and whether the models failed their check.
    #[cfg(feature = "books")]
    Searchable(PathBuf, Result<Searchable, String>, bool),
}

/// A searchable copy made.
#[cfg(feature = "books")]
struct Searchable {
    copy: PathBuf,
    read: usize,
    had_text: usize,
    /// The pages that could not be drawn or read, left as they were.
    failed: Vec<usize>,
    text: String,
}

/// Recognize text of one window.
pub(super) struct State {
    jobs: Option<mpsc::Sender<Job>>,
    news: mpsc::Sender<News>,
    heard: mpsc::Receiver<News>,
    stop: Arc<AtomicBool>,
    /// The photo whose text was asked for last.
    reading: Option<PathBuf>,
    /// The lines read last, with the photo they were read on, for On the photo….
    #[cfg_attr(not(feature = "translate"), allow(dead_code))]
    lines: Option<(PathBuf, Vec<ocr::Line>)>,
}

impl State {
    pub(super) fn new() -> Self {
        let (news, heard) = mpsc::channel();
        Self {
            jobs: None,
            news,
            heard,
            stop: Arc::default(),
            reading: None,
            lines: None,
        }
    }

    /// The reading thread, started once, and again when it ended.
    fn submit(&mut self, job: Job) -> Result<(), String> {
        let job = match &self.jobs {
            Some(jobs) => match jobs.send(job) {
                Ok(()) => return Ok(()),
                Err(mpsc::SendError(job)) => job,
            },
            None => job,
        };
        let (jobs, taken) = mpsc::channel();
        let news = self.news.clone();
        std::thread::Builder::new()
            .name("viewer-text".into())
            .spawn(move || work(&taken, &news))
            .map_err(|e| format!("Recognize text could not start: {e}"))?;
        jobs.send(job)
            .map_err(|_| "Recognize text stopped.".to_owned())?;
        self.jobs = Some(jobs);
        Ok(())
    }
}

/// The reading thread: fetches the models, loads them once, and reads photos. A panic in a
/// decoder or a model ends the job, never the thread.
fn work(jobs: &mpsc::Receiver<Job>, news: &mpsc::Sender<News>) {
    let mut engine: Option<Engine> = None;
    while let Ok(job) = jobs.recv() {
        thumbnails::wait_while_held();
        // A reading that panics reports for its photo; a fetch that panics, as a fetch.
        let reading = match &job {
            Job::Read(path, _) => Some(path.clone()),
            #[cfg(feature = "books")]
            Job::Pdf(path, _) => Some(path.clone()),
            Job::Fetch(_) => None,
        };
        let said = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            do_job(job, &mut engine, news)
        }))
        .unwrap_or_else(|_| {
            engine = None;
            match reading {
                Some(path) => {
                    News::Read(path, Err("This photo broke the text reader.".into()), false)
                }
                None => News::Fetching(
                    "The download broke off.".into(),
                    Some(ocr::models_present()),
                ),
            }
        });
        if news.send(said).is_err() {
            return;
        }
    }
}

fn do_job(job: Job, engine: &mut Option<Engine>, news: &mpsc::Sender<News>) -> News {
    match job {
        Job::Fetch(stop) => {
            let fetched = fetch(&stop, news);
            *engine = None;
            News::Fetching(
                match &fetched {
                    Ok(()) => "The text models are ready.".to_owned(),
                    Err(error) => error.clone(),
                },
                Some(ocr::models_present()),
            )
        }
        Job::Read(path, stop) => {
            let mut bad_models = false;
            let read = (|| -> Result<Vec<ocr::Line>, String> {
                if engine.is_none() {
                    let folder = model_folder().ok_or("There is no folder for the models.")?;
                    *engine = Some(Engine::load(&folder).inspect_err(|_| bad_models = true)?);
                }
                let engine = engine.as_ref().ok_or("The text models did not load.")?;
                let photo = super::io::read_upright(&path, READ_SIDE)?;
                // Stop, or StegoCode opening, ends the reading between lines.
                let stopped = || stop.load(Ordering::Relaxed) || thumbnails::held();
                engine.read(&photo, &stopped)
            })();
            News::Read(path, read, bad_models)
        }
        #[cfg(feature = "books")]
        Job::Pdf(path, stop) => {
            let mut bad_models = false;
            let made = (|| -> Result<Searchable, String> {
                if engine.is_none() {
                    let folder = model_folder().ok_or("There is no folder for the models.")?;
                    *engine = Some(Engine::load(&folder).inspect_err(|_| bad_models = true)?);
                }
                let engine = engine.as_ref().ok_or("The text models did not load.")?;
                read_pdf(engine, &path, &stop, news)
            })();
            News::Searchable(path, made, bad_models)
        }
    }
}

/// Reads each page of a PDF that shows no text yet, drawn at about 300 dots an inch, and writes
/// a copy beside it with the lines read laid on the pages as text a reader finds.
#[cfg(feature = "books")]
fn read_pdf(
    engine: &Engine,
    path: &std::path::Path,
    stop: &AtomicBool,
    news: &mpsc::Sender<News>,
) -> Result<Searchable, String> {
    use crate::media::pdf_text::{self, Line};
    let stopped = || stop.load(Ordering::Relaxed) || thumbnails::held();
    let bytes = files::read_document(path, super::books::LARGEST_PDF)?;
    let pages = pdf_text::survey(&bytes)?;
    if pages.is_empty() {
        return Err("This PDF has no pages.".into());
    }
    let had_text = pages.iter().filter(|page| page.has_text).count();
    if had_text == pages.len() {
        return Err("Every page of this PDF has text already: there is nothing to read.".into());
    }
    let mut read = Vec::new();
    let mut text = String::new();
    // A page that cannot be drawn or read is left as it is; the others still go in.
    let mut failed = Vec::new();
    for (index, page) in pages.iter().enumerate() {
        if page.has_text {
            continue;
        }
        if stopped() {
            return Err("The reading was stopped; no copy was written.".into());
        }
        let number = index + 1;
        let _ = news.send(News::Pages(
            path.to_path_buf(),
            format!("Reading page {number} of {}…", pages.len()),
        ));
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "pixels"
        )]
        let side = (page.width / 72.0 * 300.0).clamp(800.0, f64::from(READ_SIDE)) as u32;
        let picture = crate::platform::books::pdf_page(path, number, side).and_then(|png| {
            image::load_from_memory(&png)
                .map(|picture| picture.to_rgb8())
                .map_err(|e| e.to_string())
        });
        let Ok(picture) = picture else {
            failed.push(number);
            continue;
        };
        let (w, h) = (f64::from(picture.width()), f64::from(picture.height()));
        let lines = match engine.read(&picture, &stopped) {
            Ok(lines) => lines,
            Err(_) if stopped() => {
                return Err("The reading was stopped; no copy was written.".into());
            }
            Err(_) => {
                failed.push(number);
                continue;
            }
        };
        if !lines.is_empty() {
            text.push_str(&ocr::text_of(&lines));
            text.push_str("\n\n");
        }
        let lines: Vec<Line> = lines
            .into_iter()
            .map(|line| {
                let [left, top, width, height] = line.area.map(f64::from);
                Line {
                    text: line.text,
                    area: [left / w, top / h, width / w, height / h],
                }
            })
            .collect();
        read.push((number, lines));
    }
    let pages_read = read.len();
    let out = pdf_text::add_text(bytes, &read)?;
    let stem = files::free_name(path, "ocr", "pdf")
        .file_stem()
        .map_or_else(|| "ocr".into(), |s| s.to_string_lossy().into_owned());
    let copy = files::write_draft(&stem, "pdf", &out)?;
    Ok(Searchable {
        copy,
        read: pages_read,
        had_text,
        failed,
        text: text.trim_end().to_owned(),
    })
}

/// Fetches the models that are missing or not the expected ones.
#[cfg(feature = "network")]
fn fetch(stop: &AtomicBool, news: &mpsc::Sender<News>) -> Result<(), String> {
    let folder = model_folder().ok_or("There is no folder for the text models.")?;
    files::owner::folder(&folder)?;
    // Parts a download left a day ago or more, when Medley stopped in the middle; a part of a
    // fetch still under way, as in another window, stays.
    if let Ok(entries) = std::fs::read_dir(&folder) {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            let old = entry
                .metadata()
                .ok()
                .and_then(|meta| meta.modified().ok())
                .and_then(|time| std::time::SystemTime::now().duration_since(time).ok())
                .is_some_and(|age| age > std::time::Duration::from_secs(24 * 3600));
            if old && name.starts_with(".medley-") && name.ends_with(".part") {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
    for model in &ocr::MODELS {
        let into = folder.join(model.file);
        let present = std::fs::metadata(&into).is_ok_and(|m| m.len() == model.size)
            && std::fs::read(&into)
                .is_ok_and(|bytes| crate::media::models::sha256_hex(&bytes) == model.sha256);
        if present {
            continue;
        }
        let wanted = crate::network::Wanted {
            address: model.address,
            size: model.size,
            sha256: model.sha256,
        };
        let mut shown = u64::MAX;
        crate::network::fetch(&wanted, &into, stop, |received| {
            if received / 1_048_576 != shown {
                shown = received / 1_048_576;
                let _ = news.send(News::Fetching(
                    format!(
                        "{}: {} of {} MB…",
                        model.name,
                        received / 1_048_576,
                        model.size.div_ceil(1_048_576)
                    ),
                    None,
                ));
            }
        })?;
    }
    Ok(())
}

#[cfg(not(feature = "network"))]
fn fetch(_: &AtomicBool, _: &mpsc::Sender<News>) -> Result<(), String> {
    Err("This Medley does not go online: put the text models in the folder by hand.".into())
}

impl Library {
    /// Reads the selected photo, when the models are there.
    fn read_text(&mut self, ui: &Main) {
        let recognition = ui.global::<TextRecognition>();
        recognition.set_ready(ocr::models_present());
        recognition.set_text("".into());
        recognition.set_status("".into());
        let Some(path) = self.selected.clone() else {
            recognition.set_name("".into());
            recognition.set_status("Select a photo first.".into());
            return;
        };
        recognition.set_name(files::label(&path).into());
        if !recognition.get_ready() {
            return;
        }
        recognition.set_busy(true);
        recognition.set_text("".into());
        recognition.set_status("Reading the text…".into());
        self.ocr.reading = Some(path.clone());
        // A reading still under way stops; its result would be dropped anyway.
        self.ocr.stop.store(true, Ordering::Relaxed);
        self.ocr.stop = Arc::default();
        // A PDF is read page by page into a searchable copy.
        #[cfg(feature = "books")]
        let job = if files::extension_of(&path).is_some_and(|e| e.eq_ignore_ascii_case("pdf")) {
            Job::Pdf(path, self.ocr.stop.clone())
        } else {
            Job::Read(path, self.ocr.stop.clone())
        };
        #[cfg(not(feature = "books"))]
        let job = Job::Read(path, self.ocr.stop.clone());
        if let Err(error) = self.ocr.submit(job) {
            recognition.set_busy(false);
            recognition.set_status(error.into());
        }
    }

    /// Takes what the reading thread reports; on the window's timer.
    pub(super) fn ocr_tick(&mut self, ui: &Main) {
        let heard: Vec<News> = self.ocr.heard.try_iter().collect();
        let recognition = ui.global::<TextRecognition>();
        for news in heard {
            match news {
                News::Fetching(line, done) => {
                    recognition.set_status(line.into());
                    if done == Some(false) {
                        recognition.set_busy(false);
                    }
                    if let Some(ready) = done {
                        recognition.set_busy(false);
                        recognition.set_ready(ready);
                        if ready {
                            self.read_text(ui);
                        }
                    }
                }
                News::Read(path, read, bad_models) if self.ocr.reading.as_ref() == Some(&path) => {
                    recognition.set_busy(false);
                    // Models that failed their check are offered for download again.
                    if bad_models {
                        recognition.set_ready(false);
                    }
                    let read = read.map(|lines| {
                        let text = ocr::text_of(&lines);
                        self.ocr.lines = Some((path.clone(), lines));
                        text
                    });
                    match read {
                        Ok(text) if text.is_empty() => {
                            recognition.set_status("No text was found in this photo.".into());
                        }
                        Ok(text) => {
                            let lines = text.lines().count();
                            recognition.set_status(
                                format!(
                                    "{} read on this computer.",
                                    if lines == 1 {
                                        "1 line".to_owned()
                                    } else {
                                        format!("{lines} lines")
                                    }
                                )
                                .into(),
                            );
                            recognition.set_text(text.into());
                        }
                        Err(error) => recognition.set_status(error.into()),
                    }
                }
                News::Read(..) => {}
                #[cfg(feature = "books")]
                News::Pages(path, line) if self.ocr.reading.as_ref() == Some(&path) => {
                    recognition.set_status(line.into());
                }
                #[cfg(feature = "books")]
                News::Searchable(path, made, bad_models)
                    if self.ocr.reading.as_ref() == Some(&path) =>
                {
                    recognition.set_busy(false);
                    if bad_models {
                        recognition.set_ready(false);
                    }
                    match made {
                        Ok(made) => {
                            let mut skipped = match made.had_text {
                                0 => String::new(),
                                1 => ", 1 page had text already".to_owned(),
                                n => format!(", {n} pages had text already"),
                            };
                            if !made.failed.is_empty() {
                                let pages: Vec<String> =
                                    made.failed.iter().map(ToString::to_string).collect();
                                skipped.push_str(&format!(
                                    "; could not read page {}",
                                    pages.join(", ")
                                ));
                            }
                            // The searchable copy opens to look at, Save putting it in the PDF's
                            // place and Save as… where the person chooses.
                            ui.invoke_open_draft(
                                made.copy.to_string_lossy().as_ref().into(),
                                files::free_name(&path, "ocr", "pdf")
                                    .to_string_lossy()
                                    .as_ref()
                                    .into(),
                                path.to_string_lossy().as_ref().into(),
                            );
                            recognition.set_status(
                                format!(
                                    "Made {} searchable, {} read on this computer{skipped}: it is open to look at.",
                                    files::label(&path),
                                    if made.read == 1 {
                                        "1 page".to_owned()
                                    } else {
                                        format!("{} pages", made.read)
                                    }
                                )
                                .into(),
                            );
                            recognition.set_text(made.text.into());
                        }
                        Err(error) => recognition.set_status(error.into()),
                    }
                }
                #[cfg(feature = "books")]
                News::Pages(..) | News::Searchable(..) => {}
                News::Saved(Ok(path)) => {
                    recognition.set_status(format!("Saved {}.", files::label(&path)).into());
                }
                News::Saved(Err(error)) => recognition.set_status(error.into()),
            }
        }
    }
}

/// Connects Recognize text's window.
pub(super) fn wire(ui: &Main, state: &Rc<RefCell<Library>>) {
    let recognition = ui.global::<TextRecognition>();
    recognition.set_online(cfg!(feature = "network"));
    recognition.set_can_translate(cfg!(feature = "translate"));
    #[cfg(feature = "translate")]
    {
        let (weak, library) = (ui.as_weak(), state.clone());
        recognition.on_translate(move || {
            if let Some(ui) = weak.upgrade() {
                let text = ui.global::<TextRecognition>().get_text().to_string();
                library.borrow_mut().translate_text(&ui, &text);
            }
        });
        let (weak, library) = (ui.as_weak(), state.clone());
        recognition.on_translate_photo(move || {
            if let Some(ui) = weak.upgrade() {
                let mut library = library.borrow_mut();
                match library.ocr.lines.clone() {
                    Some((path, lines)) if !lines.is_empty() => {
                        let lines = lines
                            .into_iter()
                            .map(|line| (line.area, line.text))
                            .collect();
                        library.translate_photo(&ui, path, lines);
                    }
                    _ => ui
                        .global::<TextRecognition>()
                        .set_status("Read the photo's text first.".into()),
                }
            }
        });
    }
    recognition.set_ready(ocr::models_present());
    let (weak, library) = (ui.as_weak(), state.clone());
    recognition.on_read(move || {
        if let Some(ui) = weak.upgrade() {
            library.borrow_mut().read_text(&ui);
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    recognition.on_fetch(move || {
        if let Some(ui) = weak.upgrade() {
            let library = &mut *library.borrow_mut();
            library.ocr.stop = Arc::default();
            let stop = library.ocr.stop.clone();
            let recognition = ui.global::<TextRecognition>();
            recognition.set_busy(true);
            recognition.set_status("Starting the download…".into());
            if let Err(error) = library.ocr.submit(Job::Fetch(stop)) {
                recognition.set_busy(false);
                recognition.set_status(error.into());
            }
        }
    });
    let library = state.clone();
    recognition.on_stop(move || {
        if let Ok(library) = library.try_borrow() {
            library.ocr.stop.store(true, Ordering::Relaxed);
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    recognition.on_save(move || {
        let Some(ui) = weak.upgrade() else { return };
        let recognition = ui.global::<TextRecognition>();
        let text = recognition.get_text().to_string();
        let library = library.borrow();
        let initial = library
            .ocr
            .reading
            .clone()
            .map(|path| path.with_extension("txt"))
            .unwrap_or_else(|| PathBuf::from("text.txt"));
        let news = library.ocr.news.clone();
        let _ = std::thread::Builder::new()
            .name("viewer-text-save".into())
            .spawn(move || {
                let chosen = match files::choose_new_kind("txt", "text", &initial) {
                    Ok(Some(chosen)) => chosen,
                    Ok(None) => return,
                    Err(error) => {
                        let _ = news.send(News::Saved(Err(error)));
                        return;
                    }
                };
                let written = std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&chosen)
                    .and_then(|mut file| {
                        use std::io::Write;
                        let written = file
                            .write_all(text.as_bytes())
                            .and_then(|()| file.sync_all());
                        if written.is_err() {
                            let _ = std::fs::remove_file(&chosen);
                        }
                        written
                    })
                    .map(|()| chosen.clone())
                    .map_err(|e| format!("{}: {e}", files::label(&chosen)));
                let _ = news.send(News::Saved(written));
            });
    });
}
