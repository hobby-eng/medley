//! Tools → Translate…: text translated by `media::translate` on a thread of its own, which also
//! fetches the chosen languages' models on a click, checking each file before it keeps it.
//! Engines load once and stay; nothing is fetched or translated while StegoCode is open, and
//! Stop ends a translation between paragraphs. Recognize text hands its text over, or its lines
//! for Lay on the photo, which writes their translation over them on a copy; the book reader
//! hands over the text chosen or the page. Translate online (`online`) sends the text on a click
//! to the service chosen in Settings instead.
use super::{Library, Main, Translation, io::thumbnails};
#[cfg(feature = "network")]
use crate::files;
#[cfg(feature = "network")]
use crate::media::models::model_folder;
use crate::media::translate::{self, Failure, LANGUAGES, Translator};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
#[cfg(feature = "network")]
mod online;

use std::{
    cell::RefCell,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
};

/// A translation asked for: request `g`'s text, from one language into another, by this
/// computer or, with a choice, online; `stop` ends it.
struct Asked {
    g: u64,
    text: String,
    from: &'static str,
    to: &'static str,
    #[cfg(feature = "network")]
    online: Option<(crate::network::translate::Choice, bool)>,
    stop: Arc<AtomicBool>,
}

enum Job {
    Fetch(&'static str, &'static str, Arc<AtomicBool>),
    Translate(Asked),
}

enum News {
    /// A line about the fetch; with `true`, it ended.
    Fetching(String, bool),
    /// The translation of request `g`, or why it failed, and what to say of it.
    Translated(u64, Result<String, Failure>, String),
    /// A key kept (`true`) or taken out of the keyring for a service, or why not.
    #[cfg(feature = "network")]
    Key(crate::network::translate::Service, bool, Result<(), String>),
}

/// Translate of one window.
pub(super) struct State {
    jobs: Option<mpsc::Sender<Job>>,
    news: mpsc::Sender<News>,
    heard: mpsc::Receiver<News>,
    /// Ends the translation under way.
    stop: Arc<AtomicBool>,
    /// Ends the download under way, apart from translations, so that new text or languages
    /// never break off a download.
    fetching: Arc<AtomicBool>,
    /// The newest request; older results are dropped.
    asked: u64,
    /// A translation is under way (not a download).
    translating: bool,
    /// The language the translation asked last is into.
    #[cfg(feature = "ocr")]
    into: &'static str,
    /// The photo whose lines the source holds, one a paragraph, and where each lies on it.
    #[cfg(feature = "ocr")]
    photo: Option<PhotoText>,
    /// The change of Translate online's choice this window shows.
    #[cfg(feature = "network")]
    online_shown: u64,
}

/// A photo's lines as Translate holds them: the photo, each line's area and the source text
/// they make, which the result must still answer.
#[cfg(feature = "ocr")]
struct PhotoText {
    path: std::path::PathBuf,
    areas: Vec<[u32; 4]>,
    source: String,
}

impl State {
    pub(super) fn new() -> Self {
        let (news, heard) = mpsc::channel();
        Self {
            jobs: None,
            news,
            heard,
            stop: Arc::default(),
            fetching: Arc::default(),
            asked: 0,
            translating: false,
            #[cfg(feature = "ocr")]
            into: "en",
            #[cfg(feature = "ocr")]
            photo: None,
            #[cfg(feature = "network")]
            online_shown: 0,
        }
    }

    /// The translating thread, started once, and again when it ended.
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
            .name("viewer-translate".into())
            .spawn(move || work(&taken, &news))
            .map_err(|e| format!("Translate could not start: {e}"))?;
        jobs.send(job)
            .map_err(|_| "Translate stopped.".to_owned())?;
        self.jobs = Some(jobs);
        Ok(())
    }
}

/// The thread: fetches models and translates; a panic ends the job, never the thread.
fn work(jobs: &mpsc::Receiver<Job>, news: &mpsc::Sender<News>) {
    let mut translator = Translator::default();
    while let Ok(job) = jobs.recv() {
        thumbnails::wait_while_held();
        let asked = match &job {
            Job::Translate(asked) => Some(asked.g),
            Job::Fetch(..) => None,
        };
        let said = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match job {
            Job::Fetch(from, to, stop) => {
                let fetched = fetch(from, to, &stop, news);
                News::Fetching(
                    match fetched {
                        Ok(()) => format!(
                            "The models from {} to {} are ready.",
                            translate::name(from),
                            translate::name(to)
                        ),
                        Err(error) => error,
                    },
                    true,
                )
            }
            Job::Translate(asked) => {
                let stop = asked.stop.clone();
                let stopped = || stop.load(Ordering::Relaxed) || thumbnails::held();
                #[cfg(feature = "network")]
                if let Some((choice, keyed)) = &asked.online {
                    let translated = online::translate(
                        choice,
                        *keyed,
                        &asked.text,
                        asked.from,
                        asked.to,
                        &stopped,
                    );
                    return News::Translated(
                        asked.g,
                        translated.map_err(Failure::Other),
                        format!("Translated by {}.", choice.service.name()),
                    );
                }
                News::Translated(
                    asked.g,
                    translator.translate(&asked.text, asked.from, asked.to, &stopped),
                    "Translated on this computer.".into(),
                )
            }
        }))
        .unwrap_or_else(|_| {
            translator = Translator::default();
            match asked {
                Some(g) => News::Translated(
                    g,
                    Err(Failure::Other("The text broke the translator.".into())),
                    String::new(),
                ),
                None => News::Fetching("The download broke off.".into(), true),
            }
        });
        if news.send(said).is_err() {
            return;
        }
    }
}

/// Fetches the files of the directions a translation needs that are missing or not the expected
/// ones.
#[cfg(feature = "network")]
fn fetch(from: &str, to: &str, stop: &AtomicBool, news: &mpsc::Sender<News>) -> Result<(), String> {
    let root = model_folder().ok_or("There is no folder for the models.")?;
    for pair in translate::route(from, to)? {
        let folder = pair.folder(&root);
        files::owner::folder(&folder)?;
        // Parts a download left a day ago or more, when Medley stopped in the middle.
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
        for file in pair.files {
            let into = folder.join(file.name);
            let present = std::fs::metadata(&into).is_ok_and(|m| m.len() == file.size)
                && std::fs::read(&into)
                    .is_ok_and(|bytes| crate::media::models::sha256_hex(&bytes) == file.sha256);
            if present {
                continue;
            }
            let wanted = crate::network::Wanted {
                address: file.address,
                size: file.size,
                sha256: file.sha256,
            };
            let mut shown = u64::MAX;
            crate::network::fetch(&wanted, &into, stop, |received| {
                if received / 1_048_576 != shown {
                    shown = received / 1_048_576;
                    let _ = news.send(News::Fetching(
                        format!(
                            "{} to {}: {} of {} MB…",
                            translate::name(pair.from),
                            translate::name(pair.to),
                            received / 1_048_576,
                            file.size.div_ceil(1_048_576)
                        ),
                        false,
                    ));
                }
            })?;
        }
    }
    Ok(())
}

#[cfg(not(feature = "network"))]
fn fetch(_: &str, _: &str, _: &AtomicBool, _: &mpsc::Sender<News>) -> Result<(), String> {
    Err("This Medley does not go online: put the models in the folder by hand.".into())
}

/// The language codes the window chose.
fn chosen(ui: &Main) -> (&'static str, &'static str) {
    let translation = ui.global::<Translation>();
    let code = |i: i32| {
        usize::try_from(i)
            .ok()
            .and_then(|i| LANGUAGES.get(i))
            .map_or("en", |(code, _)| *code)
    };
    (code(translation.get_from()), code(translation.get_to()))
}

/// Shows whether the chosen languages' models are here, and how large the missing ones are.
fn show_models(ui: &Main) {
    let (from, to) = chosen(ui);
    let translation = ui.global::<Translation>();
    let route = translate::route(from, to).unwrap_or_default();
    let missing: u64 = route
        .iter()
        .filter(|p| !p.present())
        .map(|p| p.size())
        .sum();
    translation.set_ready(missing == 0);
    translation.set_missing(format!("about {} MB", missing.div_ceil(1_000_000)).into());
}

/// The three-letter codes some books name their language with, and the two-letter ones.
const LONG_CODES: [(&str, &str); 10] = [
    ("eng", "en"),
    ("deu", "de"),
    ("ger", "de"),
    ("fra", "fr"),
    ("fre", "fr"),
    ("ita", "it"),
    ("spa", "es"),
    ("rus", "ru"),
    ("zho", "zh"),
    ("chi", "zh"),
];

/// The place of a language in `LANGUAGES`, from a code such as `ru`, `en-GB`, `zh` or `rus`.
fn language_index(code: &str) -> Option<i32> {
    let base = crate::platform::primary_language(code);
    let base = LONG_CODES
        .iter()
        .find(|(long, _)| *long == base)
        .map_or(base.as_str(), |(_, short)| short);
    LANGUAGES
        .iter()
        .position(|(known, _)| known.split('-').next() == Some(base))
        .and_then(|at| i32::try_from(at).ok())
}

impl Library {
    /// Hands text to Translate from `language`, as a book names it, into the person's own,
    /// as far as Translate knows them.
    #[cfg_attr(not(feature = "books"), allow(dead_code))]
    pub(super) fn translate_from(&mut self, ui: &Main, text: &str, language: Option<&str>) {
        let translation = ui.global::<Translation>();
        let known = language.and_then(language_index);
        if let Some(from) = known {
            translation.set_from(from);
        }
        if let Some(to) = language_index(&crate::platform::user_language()) {
            translation.set_to(to);
        }
        // Never into the language it is in: English, or from English German.
        if translation.get_to() == translation.get_from() {
            translation.set_to(i32::from(translation.get_from() == 0));
        }
        self.translate_text(ui, text);
        if let Some(language) = language.filter(|_| known.is_none()) {
            translation.set_status(
                format!(
                    "Translate does not know the book's language ({language}); choose the \
                     language the text is in."
                )
                .into(),
            );
        }
    }

    /// Hands text to Translate, as Recognize text does.
    #[cfg_attr(not(any(feature = "ocr", feature = "books")), allow(dead_code))]
    pub(super) fn translate_text(&mut self, ui: &Main, text: &str) {
        self.forget_translation(ui);
        let translation = ui.global::<Translation>();
        #[cfg(feature = "ocr")]
        {
            self.translation.photo = None;
            translation.set_photo(false);
        }
        translation.set_source(text.into());
        translation.set_result("".into());
        show_models(ui);
        ui.invoke_show_translation();
    }

    /// Hands a photo's lines to Translate, one a paragraph, so that Lay on the photo can write
    /// each line's translation where the line stands.
    #[cfg(feature = "ocr")]
    pub(super) fn translate_photo(
        &mut self,
        ui: &Main,
        path: std::path::PathBuf,
        lines: Vec<([u32; 4], String)>,
    ) {
        let source = lines
            .iter()
            .map(|(_, text)| text.replace('\n', " "))
            .collect::<Vec<_>>()
            .join("\n\n");
        self.translate_text(ui, &source);
        self.translation.photo = Some(PhotoText {
            path,
            areas: lines.into_iter().map(|(area, _)| area).collect(),
            source,
        });
        ui.global::<Translation>().set_photo(true);
    }

    /// Lay on the photo: a copy of the photo with each line's translation written over it.
    #[cfg(feature = "ocr")]
    fn lay_on_photo(&mut self, ui: &Main) {
        let translation = ui.global::<Translation>();
        let Some(photo) = &self.translation.photo else {
            return;
        };
        if translation.get_source().as_str() != photo.source {
            translation.set_status(
                "The text changed: read the photo again to lay its translation on it.".into(),
            );
            return;
        }
        let result = translation.get_result().to_string();
        let parts: Vec<&str> = result.split("\n\n").collect();
        if result.trim().is_empty() || parts.len() != photo.areas.len() {
            translation.set_status(
                "The translation does not keep the photo's lines apart; translate it again.".into(),
            );
            return;
        }
        let lines = photo
            .areas
            .iter()
            .copied()
            .zip(parts.into_iter().map(str::to_owned))
            .collect();
        let path = photo.path.clone();
        // The language as fontconfig names it: Chinese written in its simplified letters.
        let language = match self.translation.into {
            "zh-Hans" => "zh-cn",
            code => code,
        }
        .to_owned();
        translation.set_laying(true);
        translation.set_status("Writing the translation on a copy of the photo…".into());
        let sent = self.send(
            ui,
            super::io::Request::LayText(self.scan_id(), path, lines, language),
        );
        if !sent {
            translation.set_laying(false);
            translation.set_status("The image worker stopped; nothing was written.".into());
        }
    }

    /// The copy Lay on the photo wrote: said in Translate and the status bar, and listed when
    /// the list shows its folder still.
    #[cfg(feature = "ocr")]
    pub(super) fn laid(
        &mut self,
        ui: &Main,
        g: u64,
        laid: Result<(String, std::path::PathBuf), String>,
    ) {
        let translation = ui.global::<Translation>();
        translation.set_laying(false);
        let said = match laid {
            Ok((said, copy)) => {
                if g == self.scan_id() && self.open_folder.as_deref() == copy.parent() {
                    self.add_listed(ui, vec![copy]);
                }
                said
            }
            Err(error) => error,
        };
        translation.set_status(said.as_str().into());
        ui.set_browser_status(said.into());
    }

    /// Drops a translation under way: new text or languages make its result stale.
    fn forget_translation(&mut self, ui: &Main) {
        self.translation.stop.store(true, Ordering::Relaxed);
        self.translation.asked += 1;
        let translation = ui.global::<Translation>();
        if self.translation.translating {
            self.translation.translating = false;
            translation.set_busy(false);
        }
        // What was said of the text or languages left goes with them; a download keeps its line.
        if !translation.get_busy() {
            translation.set_status("".into());
        }
    }

    /// Takes what the thread reports; on the window's timer.
    pub(super) fn translate_tick(&mut self, ui: &Main) {
        let heard: Vec<News> = self.translation.heard.try_iter().collect();
        let translation = ui.global::<Translation>();
        for news in heard {
            match news {
                News::Fetching(line, done) => {
                    translation.set_status(line.into());
                    if done {
                        translation.set_busy(false);
                        show_models(ui);
                    }
                }
                News::Translated(g, result, said) if g == self.translation.asked => {
                    self.translation.translating = false;
                    translation.set_busy(false);
                    match result {
                        Ok(text) => {
                            translation.set_status(said.into());
                            translation.set_result(text.into());
                        }
                        // Missing or damaged files are offered for download again.
                        Err(Failure::Models(error)) => {
                            translation.set_ready(false);
                            translation.set_status(error.into());
                        }
                        Err(Failure::Other(error)) => translation.set_status(error.into()),
                    }
                }
                News::Translated(..) => {}
                #[cfg(feature = "network")]
                News::Key(service, keeps, done) => {
                    online::key_changed(ui, service, keeps, done);
                    self.translation.online_shown = super::super::preferences::online_changes();
                }
            }
        }
        // Another window changed Translate online's choice: what this one said of the key may
        // no longer hold.
        #[cfg(feature = "network")]
        {
            let changes = super::super::preferences::online_changes();
            if changes != self.translation.online_shown {
                self.translation.online_shown = changes;
                translation.set_key_status("".into());
                online::show(ui);
            }
        }
    }

    /// Starts translating the text Translate holds, on this computer or, `online`, by the
    /// service chosen in Settings.
    fn start_translation(&mut self, ui: &Main, online: bool) {
        let (from, to) = chosen(ui);
        let translation = ui.global::<Translation>();
        let text = translation.get_source().to_string();
        if text.trim().is_empty() || from == to {
            return;
        }
        #[cfg(feature = "network")]
        let online = match online.then(online::chosen) {
            Some(None) => return,
            chosen => chosen.flatten(),
        };
        #[cfg(not(feature = "network"))]
        if online {
            return;
        }
        self.translation.stop.store(true, Ordering::Relaxed);
        self.translation.stop = Arc::default();
        self.translation.asked += 1;
        self.translation.translating = true;
        #[cfg(feature = "ocr")]
        {
            self.translation.into = to;
        }
        translation.set_busy(true);
        translation.set_result("".into());
        translation.set_status(
            {
                #[cfg(feature = "network")]
                let said = match &online {
                    Some((choice, _)) => format!("Sending the text to {}…", choice.service.name()),
                    None => "Translating…".to_owned(),
                };
                #[cfg(not(feature = "network"))]
                let said = "Translating…".to_owned();
                said
            }
            .into(),
        );
        let job = Job::Translate(Asked {
            g: self.translation.asked,
            text,
            from,
            to,
            #[cfg(feature = "network")]
            online,
            stop: self.translation.stop.clone(),
        });
        if let Err(error) = self.translation.submit(job) {
            self.translation.translating = false;
            translation.set_busy(false);
            translation.set_status(error.into());
        }
    }
}

/// Connects Translate's window.
pub(super) fn wire(ui: &Main, state: &Rc<RefCell<Library>>) {
    #[cfg(feature = "ocr")]
    {
        let (weak, library) = (ui.as_weak(), state.clone());
        ui.global::<Translation>().on_lay_on_photo(move || {
            if let Some(ui) = weak.upgrade() {
                library.borrow_mut().lay_on_photo(&ui);
            }
        });
    }
    let translation = ui.global::<Translation>();
    let names: Vec<SharedString> = LANGUAGES.iter().map(|(_, name)| (*name).into()).collect();
    translation.set_languages(ModelRc::new(VecModel::from(names)));
    translation.set_online(cfg!(feature = "network"));
    show_models(ui);
    let (weak, library) = (ui.as_weak(), state.clone());
    translation.on_languages_changed(move || {
        if let Some(ui) = weak.upgrade() {
            library.borrow_mut().forget_translation(&ui);
            show_models(&ui);
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    translation.on_fetch(move || {
        let Some(ui) = weak.upgrade() else { return };
        let library = &mut *library.borrow_mut();
        let (from, to) = chosen(&ui);
        library.translation.fetching = Arc::default();
        let translation = ui.global::<Translation>();
        translation.set_busy(true);
        translation.set_status("Starting the download…".into());
        let job = Job::Fetch(from, to, library.translation.fetching.clone());
        if let Err(error) = library.translation.submit(job) {
            translation.set_busy(false);
            translation.set_status(error.into());
        }
    });
    let library = state.clone();
    translation.on_stop(move || {
        if let Ok(library) = library.try_borrow() {
            library.translation.stop.store(true, Ordering::Relaxed);
            library.translation.fetching.store(true, Ordering::Relaxed);
        }
    });
    for online in [false, true] {
        let (weak, library) = (ui.as_weak(), state.clone());
        let start = move || {
            if let Some(ui) = weak.upgrade() {
                library.borrow_mut().start_translation(&ui, online);
            }
        };
        if online {
            translation.on_translate_online(start);
        } else {
            translation.on_translate(start);
        }
    }
    #[cfg(feature = "network")]
    wire_online(ui, state);
}

/// Connects Translate online's choice and key in Settings.
#[cfg(feature = "network")]
fn wire_online(ui: &Main, state: &Rc<RefCell<Library>>) {
    online::show(ui);
    let translation = ui.global::<Translation>();
    let (weak, library) = (ui.as_weak(), state.clone());
    translation.on_choice_changed(move |save| {
        if let Some(ui) = weak.upgrade() {
            online::choice_changed(&ui, save);
            library.borrow_mut().translation.online_shown =
                super::super::preferences::online_changes();
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    translation.on_keep_key(move |key| {
        if let Some(ui) = weak.upgrade() {
            online::change_key(&ui, Some(&key), &library.borrow().translation.news);
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    translation.on_forget_key(move || {
        if let Some(ui) = weak.upgrade() {
            online::change_key(&ui, None, &library.borrow().translation.news);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_book_language_finds_its_place() {
        assert_eq!(language_index("en"), Some(0));
        assert_eq!(language_index("ru"), Some(5));
        assert_eq!(language_index("de-AT"), Some(1));
        assert_eq!(language_index("ZH"), Some(6));
        assert_eq!(language_index("rus"), Some(5));
        assert_eq!(language_index("ger"), Some(1));
        assert_eq!(language_index("pl"), None);
    }
}
