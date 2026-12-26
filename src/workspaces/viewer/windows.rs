//! Photos opened on their own: each one gets a viewer window of its own beside the main one, so
//! the open folder stays as it is. Closing such a window drops its viewer.
use super::{Main, Measure, Theme, desktop, library};
use slint::{ComponentHandle, PlatformError, Timer};
use std::{cell::RefCell, path::PathBuf, rc::Rc};

/// One extra window with the timers that keep its viewer and its file drops running.
struct Extra {
    id: u64,
    ui: Main,
    _viewer: Timer,
    _drops: Timer,
}

#[derive(Default)]
struct List {
    next: u64,
    open: Vec<Extra>,
    /// The main window, through which every window opens StegoCode.
    main: Option<slint::Weak<Main>>,
}

/// The extra windows of this process.
#[derive(Clone, Default)]
pub(in crate::workspaces) struct Windows(Rc<RefCell<List>>);

impl Windows {
    /// Whether a window of a single photo is open.
    pub fn any_open(&self) -> bool {
        !self.0.borrow().open.is_empty()
    }

    /// Records the main window; StegoCode always opens there, whichever window asks.
    pub fn set_main(&self, ui: &Main) {
        self.0.borrow_mut().main = Some(ui.as_weak());
    }

    /// An opener for the viewer of `parent`: new windows take its theme and its fold of the
    /// further details.
    pub fn opener(&self, parent: &Main) -> library::Opener {
        let windows = Rc::downgrade(&self.0);
        let parent = parent.as_weak();
        Rc::new(move |path: PathBuf| {
            let (Some(list), Some(parent)) = (windows.upgrade(), parent.upgrade()) else {
                return;
            };
            let name = crate::files::label(&path);
            if let Err(error) = Windows(list).open(&parent, path) {
                parent.set_browser_status(format!("Could not open {name}: {error}").into());
            }
        })
    }

    fn open(&self, parent: &Main, path: PathBuf) -> Result<(), PlatformError> {
        let ui = Main::new()?;
        ui.global::<Theme>().set_v(parent.global::<Theme>().get_v());
        ui.set_details_more(parent.get_details_more());
        ui.set_menu_visible(parent.get_menu_visible());
        super::preferences::copy_bars(parent, &ui);
        ui.set_thumbnail_cache(parent.get_thumbnail_cache());
        ui.set_browser_subfolders(parent.get_browser_subfolders());
        ui.set_browser_view(3);
        ui.set_folders_visible(false);
        // Every window keeps its albums in the same files, read again before each change.
        let albums = crate::albums::Store::default_location().ok();
        super::commands::wire(&ui);
        let viewer = library::wire(&ui, vec![path], self.opener(&ui), albums)
            .map_err(PlatformError::Other)?;
        let drops = desktop::wire(&ui);
        let id = {
            let mut list = self.0.borrow_mut();
            list.next += 1;
            list.next
        };
        let windows = Rc::downgrade(&self.0);
        ui.on_quit_viewer(move || {
            let Some(list) = windows.upgrade() else {
                return;
            };
            if let Some(extra) = list.borrow().open.iter().find(|extra| extra.id == id) {
                extra.ui.global::<Measure>().invoke_leave();
                let _ = extra.ui.hide();
            }
            // The window is dropped after its own callback has returned.
            let later = Rc::downgrade(&list);
            Timer::single_shot(std::time::Duration::ZERO, move || {
                if let Some(list) = later.upgrade() {
                    list.borrow_mut().open.retain(|extra| extra.id != id);
                    // The last window closed ends Medley, once the main window has gone.
                    let list = list.borrow();
                    let main_gone = list
                        .main
                        .as_ref()
                        .and_then(slint::Weak::upgrade)
                        .is_none_or(|main| !main.window().is_visible());
                    if list.open.is_empty() && main_gone {
                        let _ = slint::quit_event_loop();
                    }
                }
            });
        });
        let weak = ui.as_weak();
        ui.window().on_close_requested(move || {
            if let Some(ui) = weak.upgrade() {
                ui.invoke_request_exit();
            }
            slint::CloseRequestResponse::KeepWindowShown
        });
        // StegoCode always opens from the main window, which hides this one meanwhile.
        let main = self
            .0
            .borrow()
            .main
            .clone()
            .unwrap_or_else(|| parent.as_weak());
        ui.on_enter_private(move || {
            if let Some(main) = main.upgrade() {
                main.invoke_run(super::Command::Stegocode);
            }
        });
        ui.set_stegocode_keys(parent.get_stegocode_keys());
        ui.set_slide_seconds(parent.get_slide_seconds());
        ui.set_slide_random(parent.get_slide_random());
        ui.set_slide_repeat(parent.get_slide_repeat());
        ui.set_slide_names(parent.get_slide_names());
        super::slides::wire(&ui);
        super::preferences::wire(&ui);
        ui.show()?;
        self.0.borrow_mut().open.push(Extra {
            id,
            ui,
            _viewer: viewer,
            _drops: drops,
        });
        Ok(())
    }

    /// Hides every extra window while the StegoCode window is open.
    #[cfg(feature = "stegocode")]
    pub fn hide_all(&self) {
        for extra in &self.0.borrow().open {
            let _ = extra.ui.hide();
        }
    }

    /// Shows the extra windows again after StegoCode closes.
    #[cfg(feature = "stegocode")]
    pub fn show_all(&self) {
        for extra in &self.0.borrow().open {
            let _ = extra.ui.show();
        }
    }
}
