//! Preferences of a viewer window: the theme, the fold of the further details, the menu bar and
//! the StegoCode key sequence. The main window reads them at start; every window writes them when
//! they change.
//! A build without StegoCode keeps the saved sequence as it found it and offers no keys for it.
use super::{Books, Filters, Main, MapView, Measure, Panels, PhotoGrid, Theme};
use crate::settings::{Bars, Online, Settings};
#[cfg(feature = "stegocode")]
use crate::workspaces::stegocode::shortcut;
use slint::ComponentHandle;
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};

/// Browse → Map may show OpenStreetMap: one choice for every window, as saved. A build without
/// the network keeps the saved choice as it found it and never goes online.
static MAP_ALLOWED: AtomicBool = AtomicBool::new(false);

/// Records the choice of OpenStreetMap for every window; each window's map follows it.
pub(super) fn allow_map(allowed: bool) {
    MAP_ALLOWED.store(allowed, Ordering::Relaxed);
}

pub(super) fn map_allowed() -> bool {
    MAP_ALLOWED.load(Ordering::Relaxed)
}

/// File associations was offered once, at a first start; never again after.
static ASSOCIATIONS_OFFERED: AtomicBool = AtomicBool::new(false);

/// At a first start where the system lets Medley open files, File associations shows once, so
/// the person may choose what Medley opens; nothing changes without that choice. The settings
/// are saved then, as there is no file yet that they could replace.
pub(super) fn offer_associations(ui: &Main) {
    if ASSOCIATIONS_OFFERED.load(Ordering::Relaxed) || !crate::platform::features().associations {
        return;
    }
    ASSOCIATIONS_OFFERED.store(true, Ordering::Relaxed);
    if let Err(error) = current(ui).save() {
        ui.set_browser_status(format!("Settings were not saved: {error}").into());
    }
    let weak = ui.as_weak();
    slint::Timer::single_shot(std::time::Duration::from_secs(1), move || {
        if let Some(ui) = weak.upgrade() {
            ui.invoke_show_associations();
        }
    });
}

/// Whether Move to trash and Save over the original ask first, for every window: Do not ask
/// again in one stops it in all.
static ASK_TRASH: AtomicBool = AtomicBool::new(true);
static ASK_REPLACE: AtomicBool = AtomicBool::new(true);

/// Whether an animation moves as soon as it shows large, for every window.
static PLAY_ANIMATIONS: AtomicBool = AtomicBool::new(true);

pub(super) fn play_animations() -> bool {
    PLAY_ANIMATIONS.load(Ordering::Relaxed)
}

/// Whether the orders, groupings and filter of scans show, for every window.
static SCAN_FIELDS: AtomicBool = AtomicBool::new(false);

pub(super) fn scan_fields() -> bool {
    SCAN_FIELDS.load(Ordering::Relaxed)
}

pub(super) fn ask_trash() -> bool {
    ASK_TRASH.load(Ordering::Relaxed)
}

pub(super) fn ask_replace() -> bool {
    ASK_REPLACE.load(Ordering::Relaxed)
}

/// The sequence a build starts with: StegoCode's default, or none without StegoCode.
fn built_in() -> &'static str {
    #[cfg(feature = "stegocode")]
    let keys = shortcut::built_in();
    #[cfg(not(feature = "stegocode"))]
    let keys = "";
    keys
}

thread_local! {
    /// The StegoCode sequence of this process, shared by every window: a sequence saved in one
    /// window works in all of them, and no window writes back an older one.
    static KEYS: RefCell<String> = RefCell::new(built_in().to_owned());
}

fn shared_keys() -> String {
    KEYS.with(|keys| keys.borrow().clone())
}

thread_local! {
    /// Translate online as Settings chose it, shared by every window, with how many times it
    /// changed, so that each window shows the newest. A build that does not go online keeps the
    /// saved choice as it found it.
    static ONLINE: RefCell<(u64, Online)> = RefCell::new((0, Online::default()));
}

/// Translate online as chosen.
pub(super) fn online() -> Online {
    ONLINE.with(|online| online.borrow().1.clone())
}

/// How many times Translate online's choice changed.
#[cfg_attr(
    not(all(feature = "network", feature = "translate")),
    allow(dead_code, reason = "only Translate online changes it")
)]
pub(super) fn online_changes() -> u64 {
    ONLINE.with(|online| online.borrow().0)
}

/// Makes `chosen` the choice of every window.
pub(super) fn set_online(chosen: Online) {
    ONLINE.with(|online| {
        let mut online = online.borrow_mut();
        online.0 += 1;
        online.1 = chosen;
    });
}

/// Applies the saved preferences to the main window.
pub(super) fn load(ui: &Main) {
    let settings = Settings::load(Settings::new(built_in()));
    ui.global::<Theme>().set_v(settings.theme);
    ui.set_details_more(settings.more_details);
    ui.set_sidebar_width(f32_of(settings.sidebar_width));
    ui.set_menu_visible(settings.menu_visible);
    ui.set_slide_seconds(settings.slide_seconds);
    ui.set_slide_random(settings.slide_random);
    ui.set_slide_repeat(settings.slide_repeat);
    ui.set_slide_names(settings.slide_names);
    crate::files::thumbnails::switch(settings.thumbnail_cache);
    ui.set_thumbnail_cache(settings.thumbnail_cache);
    ui.set_browser_subfolders(settings.subfolders);
    // Offered only at a first start, where no settings file is there yet to be replaced: a
    // Medley that ran before here, or a file that could not be read, keeps what is there.
    ASSOCIATIONS_OFFERED.store(
        settings.associations_offered || crate::settings::stored(),
        Ordering::Relaxed,
    );
    // Off since the last run: the list stays empty; a file written meanwhile goes.
    if let Err(error) = super::recent::remember(settings.remember_recent) {
        ui.set_browser_status(error.into());
    }
    ui.set_remember_recent(settings.remember_recent);
    ASK_TRASH.store(settings.ask_trash, Ordering::Relaxed);
    ASK_REPLACE.store(settings.ask_replace, Ordering::Relaxed);
    ui.set_ask_trash(settings.ask_trash);
    ui.set_ask_replace(settings.ask_replace);
    PLAY_ANIMATIONS.store(settings.play_animations, Ordering::Relaxed);
    ui.set_play_animations(settings.play_animations);
    SCAN_FIELDS.store(settings.scan_fields, Ordering::Relaxed);
    let filters = ui.global::<Filters>();
    filters.set_scans_built(cfg!(feature = "medical"));
    filters.set_scans(settings.scan_fields && cfg!(feature = "medical"));
    let grid = ui.global::<PhotoGrid>();
    grid.set_shown(settings.grid);
    grid.set_size(settings.grid_size);
    ui.set_edit_compare(settings.compare);
    ui.global::<Measure>().set_unit(settings.measure_unit);
    let books = ui.global::<Books>();
    books.set_font_size(settings.reader_font);
    books.set_theme(settings.reader_theme);
    books.set_voice_key(settings.reader_voice.as_str().into());
    books.set_rate(settings.reader_rate);
    allow_map(settings.map_tiles);
    let map = ui.global::<MapView>();
    map.set_can_go_online(cfg!(feature = "network"));
    map.set_online(settings.map_tiles && cfg!(feature = "network"));
    let panels = ui.global::<Panels>();
    panels.set_search(settings.bars.search);
    panels.set_toolbar(settings.bars.toolbar);
    panels.set_filmstrip(settings.bars.filmstrip);
    panels.set_status(settings.bars.status);
    panels.set_shelves(settings.bars.shelves);
    super::toolbar::show(
        ui,
        &super::toolbar::Layout::parse(&settings.toolbar_buttons),
    );
    set_online(settings.online);
    load_keys(ui, &settings.stegocode_keys);
}

/// Takes the saved sequence: checked and shown with StegoCode, kept as it is without it.
fn load_keys(ui: &Main, saved: &str) {
    #[cfg(feature = "stegocode")]
    let keys = shortcut::check(saved).unwrap_or_else(|problem| {
        // A saved sequence that a newer Medley uses for itself falls back to the default.
        ui.set_browser_status(
            format!("The saved StegoCode keys are not used: {problem} Settings records new ones.")
                .into(),
        );
        shortcut::built_in().into()
    });
    #[cfg(not(feature = "stegocode"))]
    let keys = saved.to_owned();
    KEYS.with(|shared| *shared.borrow_mut() = keys.clone());
    ui.set_stegocode_keys(keys.into());
}

/// Gives a new window the bars and the grid of the window it opens from, so that saving its
/// preferences keeps them.
pub(super) fn copy_bars(from: &Main, to: &Main) {
    super::toolbar::show(to, &super::toolbar::current(from));
    to.set_edit_compare(from.get_edit_compare());
    to.global::<Measure>()
        .set_unit(from.global::<Measure>().get_unit());
    let (filters, new_filters) = (from.global::<Filters>(), to.global::<Filters>());
    new_filters.set_scans_built(filters.get_scans_built());
    new_filters.set_scans(filters.get_scans());
    let (map, new_map) = (from.global::<MapView>(), to.global::<MapView>());
    new_map.set_can_go_online(map.get_can_go_online());
    new_map.set_online(map.get_online());
    let (grid, new_grid) = (from.global::<PhotoGrid>(), to.global::<PhotoGrid>());
    new_grid.set_shown(grid.get_shown());
    new_grid.set_size(grid.get_size());
    let (from, to) = (from.global::<Panels>(), to.global::<Panels>());
    to.set_search(from.get_search());
    to.set_toolbar(from.get_toolbar());
    to.set_filmstrip(from.get_filmstrip());
    to.set_status(from.get_status());
    to.set_shelves(from.get_shelves());
}

fn current(ui: &Main) -> Settings {
    Settings {
        theme: ui.global::<Theme>().get_v(),
        more_details: ui.get_details_more(),
        // Whole pixels; a width outside 150 to 480 is read back as following the window.
        #[expect(clippy::cast_possible_truncation, reason = "a panel's width in pixels")]
        sidebar_width: ui.get_sidebar_width().round() as i32,
        menu_visible: ui.get_menu_visible(),
        slide_seconds: ui.get_slide_seconds(),
        slide_random: ui.get_slide_random(),
        slide_repeat: ui.get_slide_repeat(),
        slide_names: ui.get_slide_names(),
        stegocode_keys: shared_keys(),
        thumbnail_cache: crate::files::thumbnails::switched_on(),
        remember_recent: super::recent::remembered(),
        ask_trash: ask_trash(),
        ask_replace: ask_replace(),
        play_animations: play_animations(),
        scan_fields: scan_fields(),
        grid: ui.global::<PhotoGrid>().get_shown(),
        grid_size: ui.global::<PhotoGrid>().get_size(),
        compare: ui.get_edit_compare(),
        measure_unit: ui.global::<Measure>().get_unit(),
        toolbar_buttons: super::toolbar::current(ui).text(),
        map_tiles: map_allowed(),
        subfolders: ui.get_browser_subfolders(),
        associations_offered: ASSOCIATIONS_OFFERED.load(Ordering::Relaxed),
        reader_font: ui.global::<Books>().get_font_size().clamp(12, 32),
        reader_theme: ui.global::<Books>().get_theme().clamp(0, 3),
        reader_voice: ui.global::<Books>().get_voice_key().to_string(),
        reader_rate: ui.global::<Books>().get_rate().clamp(-100, 100),
        online: online(),
        bars: Bars {
            search: ui.global::<Panels>().get_search(),
            toolbar: ui.global::<Panels>().get_toolbar(),
            filmstrip: ui.global::<Panels>().get_filmstrip(),
            status: ui.global::<Panels>().get_status(),
            shelves: ui.global::<Panels>().get_shelves(),
        },
    }
}

/// Connects key recognition, the settings dialog and saving to a window.
pub(super) fn wire(ui: &Main) {
    super::toolbar::wire(ui);
    #[cfg(feature = "stegocode")]
    wire_keys(ui);
    wire_recent(ui);
    let weak = ui.as_weak();
    ui.on_remember_recent_switched(move || {
        if let Some(ui) = weak.upgrade()
            && let Err(error) = super::recent::remember(ui.get_remember_recent())
        {
            ui.set_browser_status(error.into());
        }
    });
    let weak = ui.as_weak();
    ui.on_ask_trash_switched(move || {
        if let Some(ui) = weak.upgrade() {
            ASK_TRASH.store(ui.get_ask_trash(), Ordering::Relaxed);
        }
    });
    let weak = ui.as_weak();
    ui.on_ask_replace_switched(move || {
        if let Some(ui) = weak.upgrade() {
            ASK_REPLACE.store(ui.get_ask_replace(), Ordering::Relaxed);
        }
    });
    ui.on_asks_replace(ask_replace);
    let weak = ui.as_weak();
    ui.on_play_animations_switched(move || {
        if let Some(ui) = weak.upgrade() {
            PLAY_ANIMATIONS.store(ui.get_play_animations(), Ordering::Relaxed);
        }
    });
    let weak = ui.as_weak();
    ui.on_scan_fields_switched(move || {
        if let Some(ui) = weak.upgrade() {
            switch_scan_fields(&ui, ui.global::<Filters>().get_scans());
        }
    });
    let weak = ui.as_weak();
    ui.on_map_switched(move || {
        if let Some(ui) = weak.upgrade() {
            allow_map(ui.global::<MapView>().get_online());
        }
    });
    let weak = ui.as_weak();
    ui.on_preferences_changed(move || {
        if let Some(ui) = weak.upgrade()
            && let Err(error) = current(&ui).save()
        {
            ui.set_browser_status(format!("Settings were not saved: {error}").into());
        }
    });
}

/// Shows the orders, groupings and filter of scans, or takes them away with what they did to the
/// list.
fn switch_scan_fields(ui: &Main, on: bool) {
    SCAN_FIELDS.store(on, Ordering::Relaxed);
    if on {
        return;
    }
    if ui.get_browser_sort() >= FIRST_SCAN_SORT {
        ui.set_browser_sort(0);
    }
    if ui.get_browser_then() >= FIRST_SCAN_SORT {
        ui.set_browser_then(-1);
    }
    if ui.get_browser_group() >= FIRST_SCAN_GROUP {
        ui.set_browser_group(0);
    }
    ui.global::<Filters>().set_scan("".into());
    ui.invoke_browser_filter();
}

/// The first of the sort orders and of the groupings of scans, as `library::order` numbers them.
const FIRST_SCAN_SORT: i32 = 10;
const FIRST_SCAN_GROUP: i32 = 15;

/// Connects File → Recent's list, Clear list and the shared switches to a window.
pub(super) fn wire_recent(ui: &Main) {
    ui.on_recent_files(|| {
        let names: Vec<slint::SharedString> =
            super::recent::show().into_iter().map(Into::into).collect();
        slint::ModelRc::from(names.as_slice())
    });
    ui.on_has_recent(super::recent::any);
    ui.on_recent_gone(|index| usize::try_from(index).is_ok_and(super::recent::gone));
    let weak = ui.as_weak();
    ui.on_forget_recent(move |index| {
        if let Some(ui) = weak.upgrade()
            && let Ok(index) = usize::try_from(index)
            && let Err(error) = super::recent::forget(index)
        {
            ui.set_browser_status(error.into());
        }
    });
    let weak = ui.as_weak();
    ui.on_clear_recent(move || {
        if let Some(ui) = weak.upgrade() {
            let text = match super::recent::clear() {
                Ok(()) => "The Recent list is empty.".to_owned(),
                Err(error) => error,
            };
            ui.set_browser_status(text.into());
        }
    });
    let weak = ui.as_weak();
    ui.on_shared_settings(move || {
        if let Some(ui) = weak.upgrade() {
            ui.set_thumbnail_cache(crate::files::thumbnails::switched_on());
            ui.set_remember_recent(super::recent::remembered());
            ui.set_ask_trash(ask_trash());
            ui.set_ask_replace(ask_replace());
            ui.set_play_animations(play_animations());
        }
    });
}

/// Recognises the StegoCode sequence and lets Settings record and save a new one.
#[cfg(feature = "stegocode")]
fn wire_keys(ui: &Main) {
    use std::rc::Rc;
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
}

/// A whole number of pixels as the window takes a length.
#[expect(clippy::cast_precision_loss, reason = "a panel's width in pixels")]
fn f32_of(pixels: i32) -> f32 {
    pixels as f32
}
