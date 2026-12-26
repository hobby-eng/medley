//! Remove background and Find the subject in the editor's Select tool: a model looks at the photo
//! as edited, on a thread of its own, and what it finds becomes the selection. The model is
//! fetched on a click the first time. Nothing is read or fetched while StegoCode is open.
use super::{Library, Main, Request, commands::send_change, io::thumbnails, session};
use crate::media::{
    models,
    subject::{Engine, Finder},
};
use crate::workspaces::viewer::Subject;
use image::RgbImage;
use session::{Asked, Search, Told};
use slint::{ComponentHandle, Image};
use std::{
    cell::RefCell,
    rc::Rc,
    sync::{
        Mutex, MutexGuard, TryLockError,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Duration,
};

/// Connects the Select tool's subject.
pub(super) fn wire(ui: &Main, state: &Rc<RefCell<Library>>) {
    let window = ui.global::<Subject>();
    window.set_offered(true);
    window.set_online(cfg!(feature = "network"));
    show_model(ui);
    let weak = ui.as_weak();
    window.on_chosen(move || {
        if let Some(ui) = weak.upgrade() {
            ui.global::<Subject>().set_status("".into());
            show_model(&ui);
        }
    });
    let library = state.clone();
    let weak = ui.as_weak();
    window.on_stop(move || {
        library.borrow().subject.stop();
        if let Some(ui) = weak.upgrade() {
            ui.global::<Subject>().set_status("Stopping…".into());
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    window.on_find(move || {
        if let Some(ui) = weak.upgrade() {
            // The edge and the side as the window shows them now, which a photo opened since they
            // were set has not heard of.
            for asked in [edges(&ui), Asked::Look(search(&ui))] {
                send_change(&ui, &library, session::Change::Subject(asked));
            }
        }
    });
    let ask = |ui: &Main, asked: fn(&Main) -> Asked| {
        let (weak, library) = (ui.as_weak(), state.clone());
        move || {
            if let Some(ui) = weak.upgrade() {
                let asked = asked(&ui);
                send_change(&ui, &library, session::Change::Subject(asked));
            }
        }
    };
    window.on_back(ask(ui, |_| Asked::Back));
    window.on_forget(ask(ui, |_| Asked::Forget));
    window.on_edges(ask(ui, edges));
    let (weak, library) = (ui.as_weak(), state.clone());
    window.on_mend(move |points, shape, add| {
        let Some(ui) = weak.upgrade() else { return };
        if let Some(outlined) = super::commands::outlined(&points, shape) {
            let asked = Asked::Mend(outlined, add);
            send_change(&ui, &library, session::Change::Subject(asked));
        }
    });
}

/// The soft edge and the side chosen, for the tint.
fn edges(ui: &Main) -> Asked {
    let settings = ui.get_select_settings();
    Asked::Shade(super::commands::feather(&settings), settings.invert)
}

/// The search the panel offers now: only a click on Download fetches.
fn search(ui: &Main) -> Search {
    Search {
        finder: finder(ui),
        fetching: !ui.global::<Subject>().get_ready(),
    }
}

fn finder(ui: &Main) -> Finder {
    Finder::from_index(ui.global::<Subject>().get_finder())
}

/// Says whether the chosen model is here, and how large it is to fetch.
fn show_model(ui: &Main) {
    let window = ui.global::<Subject>();
    let finder = finder(ui);
    window.set_ready(finder.present());
    window.set_size(crate::files::size_text(finder.file().size).into());
}

/// Shows what the edit says of its subject, and has the model look at the photo it hands over.
pub(super) fn told(ui: &Main, library: &Library, told: Told) {
    let window = ui.global::<Subject>();
    match told {
        Told::Photo(search, number, photo) => look(ui, library, search, number, photo),
        Told::Shade(Some((shade, mended))) => {
            window.set_shade(Image::from_rgba8(shade));
            window.set_mended(mended);
            window.set_found(true);
            window.set_outcome(
                "Tinted red is what goes: draw on the photo to add a part or take one away.".into(),
            );
        }
        Told::Refused(why) => window.set_outcome(why.into()),
        Told::Shade(None) => forget(ui),
    }
}

/// Nothing is chosen by a model any more, as when another photo opens.
pub(super) fn forget(ui: &Main) {
    let window = ui.global::<Subject>();
    window.set_found(false);
    window.set_mended(false);
    window.set_shade(Image::default());
    window.set_outcome("".into());
    // A search under way was told to stop, which it does once its model has looked.
    window.set_status(if window.get_busy() { "Stopping…" } else { "" }.into());
}

fn show(ui: &Main, busy: bool, line: &str) {
    let window = ui.global::<Subject>();
    window.set_busy(busy);
    window.set_status(line.into());
    if !busy && !line.is_empty() {
        // Why it ended is said before what became of an earlier search.
        window.set_outcome("".into());
    }
    if !busy {
        show_model(ui);
    }
}

fn look(ui: &Main, library: &Library, search: Search, number: u64, photo: RgbImage) {
    let (requests, selection) = (library.requests.clone(), library.selection_id());
    ui.global::<Subject>().set_outcome("".into());
    library
        .subject
        .start(ui, "viewer-subject", show, move |stop, report| {
            let mask = find(search, &photo, stop, &|line| report.line(line))?;
            hand_over(&requests, selection, Asked::Found(number, mask))?;
            // What became of it the edit says.
            Ok(String::new())
        });
}

/// Gives what was found to the edit it was found on.
fn hand_over(requests: &mpsc::Sender<Request>, selection: u64, asked: Asked) -> Result<(), String> {
    requests
        .send(Request::Edit(selection, session::Change::Subject(asked)))
        .map_err(|_| "The image worker stopped.".to_owned())
}

/// One model looks at a time: two of them would take the memory of both.
static LOOKING: Mutex<()> = Mutex::new(());

/// The mask of the photo's subject by a model, which with `fetching` is fetched first when it is
/// not here or not the expected file.
pub(super) fn find(
    Search { finder, fetching }: Search,
    photo: &RgbImage,
    stop: &AtomicBool,
    say: &dyn Fn(String),
) -> Result<image::GrayImage, String> {
    if fetching && !finder.present() {
        fetch(finder, stop, say)?;
    }
    let still = || !stop.load(Ordering::Relaxed);
    Looker::default().look(finder, photo, &still, say)
}

/// Fetches a model, not one that could not look then.
pub(super) fn fetch(finder: Finder, stop: &AtomicBool, say: &dyn Fn(String)) -> Result<(), String> {
    thumbnails::wait_while_held();
    enough_memory(finder)?;
    models::fetch(&folder()?, [finder.file()], stop, |model, here, all| {
        say(format!("{}: {here} of {all} MB…", model.name));
    })
}

fn folder() -> Result<std::path::PathBuf, String> {
    models::model_folder().ok_or_else(|| "There is no folder for the models.".into())
}

/// A model that looks at one photo or, kept loaded, at one after another; while there is one no
/// other has a model.
#[derive(Default)]
pub(super) struct Looker(Option<Loaded>);

struct Loaded {
    finder: Finder,
    engine: Engine,
    _alone: MutexGuard<'static, ()>,
}

impl Looker {
    /// The mask of a photo's subject, as long as `still` says that someone waits for it.
    pub fn look(
        &mut self,
        finder: Finder,
        photo: &RgbImage,
        still: &dyn Fn() -> bool,
        say: &dyn Fn(String),
    ) -> Result<image::GrayImage, String> {
        if self.0.as_ref().is_none_or(|kept| kept.finder != finder) {
            // The one before goes first, with its place.
            self.0 = None;
            let alone = alone(still, say)?;
            enough_memory(finder)?;
            thumbnails::wait_while_held();
            self.0 = Some(Loaded {
                finder,
                engine: Engine::load(&folder()?, finder)?,
                _alone: alone,
            });
        }
        let Some(kept) = &self.0 else {
            return Err("No model is loaded.".into());
        };
        say("Looking for the subject…".into());
        go_on(still)?;
        let mask = kept.engine.find(photo)?;
        go_on(still)?;
        Ok(mask)
    }
}

/// Whether the search still has someone to look for.
fn go_on(still: &dyn Fn() -> bool) -> Result<(), String> {
    if !still() || thumbnails::held() {
        return Err("The search was stopped.".into());
    }
    Ok(())
}

/// Waits until no other search has a model in memory.
fn alone(
    still: &dyn Fn() -> bool,
    say: &dyn Fn(String),
) -> Result<MutexGuard<'static, ()>, String> {
    let mut said = false;
    loop {
        match LOOKING.try_lock() {
            Ok(alone) => return Ok(alone),
            Err(TryLockError::Poisoned(broken)) => return Ok(broken.into_inner()),
            Err(TryLockError::WouldBlock) => {}
        }
        if !said {
            say("Waiting until the search before this one ends…".into());
            said = true;
        }
        std::thread::sleep(Duration::from_millis(100));
        go_on(still)?;
    }
}

/// Refuses a model that needs more memory than the computer has free, where the system says it.
fn enough_memory(finder: Finder) -> Result<(), String> {
    let needed = finder.memory();
    match crate::platform::free_memory() {
        Some(here) if here < needed => Err(format!(
            "{} needs about {} of free memory, and this computer has {} free now. Close other \
             programs{}.",
            finder.file().name,
            crate::files::size_text(needed),
            crate::files::size_text(here),
            match finder {
                Finder::Best => " or choose Quick or People",
                Finder::Quick | Finder::People => "",
            },
        )),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_search_waits_for_another_and_can_be_stopped_there() {
        let stop = AtomicBool::new(false);
        let still = || !stop.load(Ordering::Relaxed);
        let first = alone(&still, &|_| ()).unwrap();
        let heard = std::cell::Cell::new(0);
        let waited = alone(&still, &|_| {
            heard.set(heard.get() + 1);
            stop.store(true, Ordering::Relaxed);
        });
        assert!(waited.is_err());
        assert_eq!(heard.get(), 1);
        drop(first);
        stop.store(false, Ordering::Relaxed);
        assert!(alone(&still, &|_| ()).is_ok());
    }

    /// Runs a model on the photo named by `MEDLEY_SUBJECT_PHOTO`, with the model in its folder.
    #[test]
    #[ignore = "needs a model and a photo; start it by hand"]
    fn a_model_finds_the_subject() -> Result<(), String> {
        let path = std::env::var("MEDLEY_SUBJECT_PHOTO").map_err(|e| e.to_string())?;
        let photo = image::open(path).map_err(|e| e.to_string())?.to_rgb8();
        let stop = AtomicBool::new(false);
        let search = Search {
            finder: Finder::Quick,
            fetching: false,
        };
        let mask = find(search, &photo, &stop, &|line| println!("{line}"))?;
        let kept = mask.iter().filter(|part| **part > 128).count();
        assert!(kept > 0 && kept < mask.len());
        Ok(())
    }
}
