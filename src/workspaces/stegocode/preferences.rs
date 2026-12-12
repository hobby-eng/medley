//! Preferences of a viewer window: the theme, the detail level, the menu bar and the StegoCode
//! key sequence. The main window reads them at start; every window writes them when they change.
use super::{Main, Theme, shortcut};
use crate::settings::Settings;
use slint::ComponentHandle;
use std::{cell::RefCell, rc::Rc};

thread_local! {
    /// The StegoCode sequence of this process, shared by every window: a sequence saved in one
    /// window works in all of them, and no window writes back an older one.
    static KEYS: RefCell<String> = RefCell::new(shortcut::built_in().to_owned());
}

fn shared_keys() -> String {
    KEYS.with(|keys| keys.borrow().clone())
}

/// Applies the saved preferences to the main window.
pub(super) fn load(ui: &Main) {
    let settings = Settings::load(Settings::new(shortcut::built_in()));
    ui.global::<Theme>().set_v(settings.theme);
    ui.set_depth(settings.depth);
    ui.set_menu_visible(settings.menu_visible);
    ui.set_slide_seconds(settings.slide_seconds);
    crate::files::thumbnails::switch(settings.thumbnail_cache);
    ui.set_thumbnail_cache(settings.thumbnail_cache);
    // A saved sequence that a newer Medley uses for itself falls back to the default, and says so.
    let keys = shortcut::check(&settings.stegocode_keys).unwrap_or_else(|problem| {
        ui.set_browser_status(
            format!("The saved StegoCode keys are not used: {problem} Settings records new ones.")
                .into(),
        );
        shortcut::built_in().into()
    });
    KEYS.with(|shared| *shared.borrow_mut() = keys.clone());
    ui.set_stegocode_keys(keys.into());
}

fn current(ui: &Main) -> Settings {
    Settings {
        theme: ui.global::<Theme>().get_v(),
        depth: ui.get_depth(),
        menu_visible: ui.get_menu_visible(),
        slide_seconds: ui.get_slide_seconds(),
        stegocode_keys: shared_keys(),
        thumbnail_cache: crate::files::thumbnails::switched_on(),
    }
}

/// Connects key recognition, the settings dialog and saving to a window.
pub(super) fn wire(ui: &Main) {
    let matcher = Rc::new(RefCell::new((
        shared_keys(),
        shortcut::Matcher::new(&shared_keys()),
    )));
    let keys = matcher.clone();
    let weak = ui.as_weak();
    ui.on_shortcut_step(move |text, ctrl, alt, shift| {
        let mut held = keys.borrow_mut();
        let current = shared_keys();
        if held.0 != current {
            // Another window saved a new sequence.
            *held = (current.clone(), shortcut::Matcher::new(&current));
            if let Some(ui) = weak.upgrade() {
                ui.set_stegocode_keys(current.into());
            }
        }
        match held.1.press(&text, ctrl, alt, shift) {
            shortcut::Outcome::Other => 1,
            shortcut::Outcome::Partial => 2,
            shortcut::Outcome::Complete => 3,
        }
    });
    ui.on_describe_key(|text, ctrl, alt, shift| shortcut::describe(&text, ctrl, alt, shift).into());
    ui.on_check_shortcut(|keys| match shortcut::check(&keys) {
        Ok(_) => "".into(),
        Err(problem) => problem.into(),
    });
    let weak = ui.as_weak();
    ui.on_save_shortcut(move |keys| {
        let Some(ui) = weak.upgrade() else {
            return "".into();
        };
        let keys = match shortcut::check(&keys) {
            Ok(keys) => keys,
            Err(problem) => return problem.into(),
        };
        KEYS.with(|shared| *shared.borrow_mut() = keys.clone());
        *matcher.borrow_mut() = (keys.clone(), shortcut::Matcher::new(&keys));
        ui.set_stegocode_keys(keys.clone().into());
        match current(&ui).save() {
            Ok(()) => {
                ui.set_browser_status(format!("StegoCode now opens with {keys}.").into());
                "".into()
            }
            Err(error) => format!("The shortcut works now but was not saved: {error}").into(),
        }
    });
    ui.set_default_stegocode_keys(shortcut::built_in().into());
    let weak = ui.as_weak();
    ui.on_preferences_changed(move || {
        if let Some(ui) = weak.upgrade()
            && let Err(error) = current(&ui).save()
        {
            ui.set_browser_status(format!("Settings were not saved: {error}").into());
        }
    });
}
