//! Preferences kept between runs in `$XDG_CONFIG_HOME/medley/settings.txt` (by default
//! `~/.config/medley/settings.txt`): plain `key = value` lines that a person can read and edit.
//! Nothing about photos, sessions or StegoCode content is stored here.
use crate::files;
use std::path::PathBuf;

/// The preferences Medley keeps.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    /// 3 Graphite, 4 Light, 1 Night, 5 Ocean.
    pub theme: i32,
    /// Photo details shows its further details (the camera's settings, the file's structure);
    /// they fold away otherwise.
    pub more_details: bool,
    /// The left panels' width in pixels as dragged; 0 follows the window's width.
    pub sidebar_width: i32,
    pub menu_visible: bool,
    /// Seconds between slides, 2 to 60.
    pub slide_seconds: i32,
    /// The slideshow shuffles the list, starts again at its end, and shows the file's name.
    pub slide_random: bool,
    pub slide_repeat: bool,
    pub slide_names: bool,
    /// The key sequence that opens StegoCode, such as `Ctrl+F5, P`.
    pub stegocode_keys: String,
    /// Thumbnails are read from and kept in the shared freedesktop cache. Off unless chosen: the
    /// cache's files name the photos shown and stay after them.
    pub thumbnail_cache: bool,
    /// The bars of the viewer that View shows or hides.
    pub bars: Bars,
    /// File → Recent keeps the folders and photos opened; off empties it.
    pub remember_recent: bool,
    /// Move to trash, and Save over the original, ask first; off once Do not ask again was
    /// ticked.
    pub ask_trash: bool,
    pub ask_replace: bool,
    /// An animated GIF, PNG or WebP moves as soon as it shows large.
    pub play_animations: bool,
    /// The orders, groupings and filter of scans by patient, study and series show.
    pub scan_fields: bool,
    /// View → Grid: shown or not, and its spacing in photo pixels, 2 to 1024.
    pub grid: bool,
    pub grid_size: i32,
    /// The editor shows the photo before editing beside the result.
    pub compare: bool,
    /// Measure gives lengths in 0 millimetres, 1 centimetres or 2 inches.
    pub measure_unit: i32,
    /// The toolbar's buttons in their order, as names (`grid list … slideshow`); empty for the
    /// default, `none` for no button. The viewer checks the names.
    pub toolbar_buttons: String,
    /// Browse → Map loads its background from OpenStreetMap's tile servers. Off until the person
    /// allows it in the map or in Settings.
    pub map_tiles: bool,
    /// A folder lists the files of its subfolders too.
    pub subfolders: bool,
    /// File associations was offered once, at a first start.
    pub associations_offered: bool,
    /// The book reader's text: its size in pixels, 12 to 32, and its theme: 0 as Medley, 1
    /// light, 2 sepia, 3 dark.
    pub reader_font: i32,
    pub reader_theme: i32,
    /// Read aloud: the voice, as Speech Dispatcher's module and voice (`rhvoice/Elena`), empty
    /// for its own default, and the speed, -100 to 100.
    pub reader_voice: String,
    pub reader_rate: i32,
    /// Translate online: the service chosen and what it needs besides its key.
    pub online: Online,
}

/// The services online as Settings chose them: Translate online's, and the assistant's model.
/// The keys themselves stay in the system keyring; this only marks the services it keeps one
/// for (`anthropic` for the assistant's).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Online {
    /// The service's name (`deepl`, `google`, `microsoft`, `libretranslate`); empty for none.
    pub service: String,
    /// LibreTranslate's address.
    pub address: String,
    /// The region of a Microsoft Translator resource that is not global.
    pub region: String,
    /// The services the keyring keeps a key for, between spaces.
    pub keys: String,
    /// The assistant's model; empty for the one Medley names.
    pub model: String,
}

impl Online {
    /// Takes one line of the settings file, if it is one of these; values that could split a
    /// line or name nothing are passed over.
    fn take(&mut self, key: &str, value: &str) -> bool {
        let names = |value: &str| value.chars().all(|c| c.is_ascii_lowercase() || c == ' ');
        match key {
            "translate-online" if value.len() <= 20 && names(value) => {
                value.clone_into(&mut self.service);
            }
            "translate-keys" if value.len() <= 200 && names(value) => {
                value.clone_into(&mut self.keys);
            }
            "translate-address"
                if value.len() <= 300 && value.chars().all(|c| c.is_ascii_graphic()) =>
            {
                value.clone_into(&mut self.address);
            }
            "translate-region"
                if value.len() <= 40
                    && value.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') =>
            {
                value.clone_into(&mut self.region);
            }
            "assistant-model"
                if value.len() <= 100
                    && value.chars().all(|c| {
                        c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_' | ':' | '@')
                    }) =>
            {
                value.clone_into(&mut self.model);
            }
            _ => return key.starts_with("translate-") || key.starts_with("assistant-"),
        }
        true
    }

    /// The lines of the file, one for each value set.
    fn text(&self) -> String {
        [
            ("translate-online", &self.service),
            ("translate-address", &self.address),
            ("translate-region", &self.region),
            ("translate-keys", &self.keys),
            ("assistant-model", &self.model),
        ]
        .into_iter()
        .filter(|(_, value)| !value.is_empty())
        .map(|(key, value)| format!("{key} = {value}\n"))
        .collect()
    }
}

/// The bars of the viewer that View shows or hides; all show on a first run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bars {
    /// The search field with the Sort and Group choices.
    pub search: bool,
    /// The view buttons below the photos.
    pub toolbar: bool,
    pub filmstrip: bool,
    pub status: bool,
    /// The Shelves panel at the bottom of the sidebar.
    pub shelves: bool,
}

impl Default for Bars {
    fn default() -> Self {
        Self {
            search: true,
            toolbar: true,
            filmstrip: true,
            status: true,
            shelves: true,
        }
    }
}

/// The smallest and largest grid, in photo pixels; `PhotoGrid` in ui/common/grid.slint keeps
/// the same pair.
pub const GRID_RANGE: (i32, i32) = (2, 1024);

/// Measure's units as the file names them, in the order the window offers them.
const MEASURE_UNITS: [&str; 3] = ["mm", "cm", "in"];

/// The settings keys of the bars, in the order of `Bars`.
const BAR_KEYS: [&str; 4] = ["search-bar", "toolbar", "filmstrip", "status-bar"];

impl Settings {
    /// The preferences of a first run.
    pub fn new(stegocode_keys: &str) -> Self {
        Self {
            theme: 3,
            more_details: true,
            sidebar_width: 0,
            menu_visible: true,
            slide_seconds: 5,
            slide_random: false,
            slide_repeat: true,
            slide_names: true,
            stegocode_keys: stegocode_keys.to_owned(),
            thumbnail_cache: false,
            bars: Bars::default(),
            remember_recent: true,
            ask_trash: true,
            ask_replace: true,
            play_animations: true,
            scan_fields: false,
            grid: false,
            grid_size: 32,
            compare: true,
            measure_unit: 0,
            toolbar_buttons: String::new(),
            map_tiles: false,
            subfolders: false,
            associations_offered: false,
            reader_font: 16,
            reader_theme: 0,
            reader_voice: String::new(),
            reader_rate: 0,
            online: Online::default(),
        }
    }

    /// Reads the file over `defaults`; unknown keys and broken lines are skipped.
    pub fn load(defaults: Self) -> Self {
        // At most 64 KiB, from a regular file; a settings file kept elsewhere through a link
        // (a dotfile manager) is read where it lies.
        match file().and_then(|path| files::read_small_text(&path, 64 * 1024)) {
            Some(text) => Self::parse(&text, defaults),
            None => defaults,
        }
    }

    fn parse(text: &str, mut settings: Self) -> Self {
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let value = value.trim();
            match key.trim() {
                "theme" => {
                    if let Ok(theme @ (1 | 3 | 4 | 5)) = value.parse() {
                        settings.theme = theme;
                    }
                }
                // The detail level of earlier versions is gone: every control shows.
                "more-details" => settings.more_details = value != "hidden",
                "sidebar-width" => {
                    if let Ok(width @ (0 | 150..=480)) = value.parse() {
                        settings.sidebar_width = width;
                    }
                }
                "menu" => settings.menu_visible = value != "hidden",
                "slide-seconds" => {
                    if let Ok(seconds @ 2..=60) = value.parse() {
                        settings.slide_seconds = seconds;
                    }
                }
                "slide-order" => settings.slide_random = value == "random",
                "slide-end" => settings.slide_repeat = value != "stop",
                "slide-names" => settings.slide_names = value != "hidden",
                "stegocode-keys" if !value.is_empty() => settings.stegocode_keys = value.to_owned(),
                "thumbnail-cache" => settings.thumbnail_cache = value == "shared",
                "recent" => settings.remember_recent = value != "off",
                "ask-before-trash" => settings.ask_trash = value != "off",
                "ask-before-replace" => settings.ask_replace = value != "off",
                "play-animations" => settings.play_animations = value != "off",
                "scan-fields" => settings.scan_fields = value == "on",
                "grid" => settings.grid = value == "shown",
                "shelves-panel" => settings.bars.shelves = value != "hidden",
                "map-tiles" => settings.map_tiles = value == "openstreetmap",
                "folders" => settings.subfolders = value == "with-subfolders",
                "associations-offered" => settings.associations_offered = value == "yes",
                "reader-font-size" => {
                    if let Ok(size @ 12..=32) = value.parse::<i32>() {
                        settings.reader_font = size;
                    }
                }
                // A module and a voice name with no control characters, so no line can be split
                // by it.
                "reader-voice" if value.len() <= 120 && !value.chars().any(char::is_control) => {
                    settings.reader_voice = value.to_owned();
                }
                "reader-rate" => {
                    if let Ok(rate @ -100..=100) = value.parse::<i32>() {
                        settings.reader_rate = rate;
                    }
                }
                "reader-theme" => {
                    settings.reader_theme = match value {
                        "light" => 1,
                        "sepia" => 2,
                        "dark" => 3,
                        _ => 0,
                    };
                }
                "editor-view" => settings.compare = value != "single",
                "measure-unit" => {
                    if let Some(unit) = MEASURE_UNITS.iter().position(|unit| *unit == value) {
                        settings.measure_unit = i32::try_from(unit).unwrap_or(0);
                    }
                }
                // Names of letters, digits and dashes only, so no line can be split by it.
                "toolbar-buttons"
                    if value.len() <= 400
                        && value.chars().all(|c| {
                            c.is_ascii_lowercase() || c.is_ascii_digit() || " -".contains(c)
                        }) =>
                {
                    settings.toolbar_buttons = value.to_owned();
                }
                "grid-size" => {
                    if let Ok(size) = value.parse::<i32>()
                        && (GRID_RANGE.0..=GRID_RANGE.1).contains(&size)
                    {
                        settings.grid_size = size;
                    }
                }
                key if settings.online.take(key, value) => {}
                key if BAR_KEYS.contains(&key) => {
                    let shown = value != "hidden";
                    let bars = &mut settings.bars;
                    match key {
                        "search-bar" => bars.search = shown,
                        "toolbar" => bars.toolbar = shown,
                        "filmstrip" => bars.filmstrip = shown,
                        _ => bars.status = shown,
                    }
                }
                _ => {}
            }
        }
        settings
    }

    fn text(&self) -> String {
        let shown = |on: bool| if on { "shown" } else { "hidden" };
        let bars = [
            self.bars.search,
            self.bars.toolbar,
            self.bars.filmstrip,
            self.bars.status,
        ];
        let bars: String = BAR_KEYS
            .iter()
            .zip(bars)
            .map(|(key, on)| format!("{key} = {}\n", shown(on)))
            .collect();
        // A build without StegoCode has no sequence and writes no line for it, but keeps one that a
        // build with StegoCode saved.
        let keys = if self.stegocode_keys.is_empty() {
            String::new()
        } else {
            format!("stegocode-keys = {}\n", self.stegocode_keys)
        };
        let buttons = if self.toolbar_buttons.is_empty() {
            String::new()
        } else {
            format!("toolbar-buttons = {}\n", self.toolbar_buttons)
        };
        format!(
            "# Medley preferences; edit while Medley is closed.\ntheme = {}\nmore-details = {}\nsidebar-width = {}\nmenu = {}\nslide-seconds = {}\nslide-order = {}\nslide-end = {}\nslide-names = {}\n{keys}thumbnail-cache = {}\nrecent = {}\nask-before-trash = {}\nask-before-replace = {}\nplay-animations = {}\nscan-fields = {}\ngrid = {}\ngrid-size = {}\neditor-view = {}\nmeasure-unit = {}\n{buttons}{bars}shelves-panel = {}\nmap-tiles = {}\nfolders = {}\nassociations-offered = {}\nreader-font-size = {}\nreader-theme = {}\nreader-voice = {}\nreader-rate = {}\n{}",
            self.theme,
            shown(self.more_details),
            self.sidebar_width,
            shown(self.menu_visible),
            self.slide_seconds,
            if self.slide_random {
                "random"
            } else {
                "in-order"
            },
            if self.slide_repeat { "repeat" } else { "stop" },
            shown(self.slide_names),
            if self.thumbnail_cache {
                "shared"
            } else {
                "off"
            },
            if self.remember_recent { "on" } else { "off" },
            if self.ask_trash { "on" } else { "off" },
            if self.ask_replace { "on" } else { "off" },
            if self.play_animations { "on" } else { "off" },
            if self.scan_fields { "on" } else { "off" },
            shown(self.grid),
            self.grid_size,
            if self.compare {
                "before-and-after"
            } else {
                "single"
            },
            usize::try_from(self.measure_unit)
                .ok()
                .and_then(|unit| MEASURE_UNITS.get(unit))
                .unwrap_or(&MEASURE_UNITS[0]),
            shown(self.bars.shelves),
            if self.map_tiles {
                "openstreetmap"
            } else {
                "off"
            },
            if self.subfolders {
                "with-subfolders"
            } else {
                "own"
            },
            if self.associations_offered {
                "yes"
            } else {
                "no"
            },
            self.reader_font,
            match self.reader_theme {
                1 => "light",
                2 => "sepia",
                3 => "dark",
                _ => "medley",
            },
            self.reader_voice,
            self.reader_rate,
            self.online.text()
        )
    }

    /// Writes the file: a new file beside the old one replaces it in one step.
    ///
    /// Grants (CORE-55): the folder and the file are created for the owner only (0700, 0600)
    /// through `files::owner`, so other local accounts cannot read the StegoCode sequence or
    /// plant settings. Anyone who runs as this account can still read and change them; the
    /// sequence is no secret.
    pub fn save(&self) -> Result<(), String> {
        let path = file().ok_or("No home folder for the settings.")?;
        // A settings file kept elsewhere through a link (a dotfile manager) stays a link: the new
        // file replaces its target.
        let path = match std::fs::symlink_metadata(&path) {
            Ok(info) if info.file_type().is_symlink() => {
                std::fs::canonicalize(&path).map_err(|e| e.to_string())?
            }
            _ => path,
        };
        if let Some(folder) = path.parent() {
            files::owner::folder(folder)?;
        }
        files::owner::replace(&path, self.text().as_bytes(), files::owner::Flush::Synced)
    }
}

/// Whether a settings file is there, read or not: none means Medley's first start here.
pub fn stored() -> bool {
    file().is_none_or(|path| {
        !matches!(path.symlink_metadata(), Err(error) if error.kind() == std::io::ErrorKind::NotFound)
    })
}

fn file() -> Option<PathBuf> {
    let base = files::base_folder(files::BaseFolder::Config)?;
    Some(base.join("medley").join("settings.txt"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn settings_read_back_and_ignore_what_they_do_not_know() {
        let mut settings = Settings::new("Ctrl+F5");
        settings.theme = 4;
        settings.more_details = false;
        settings.sidebar_width = 260;
        settings.menu_visible = false;
        settings.slide_seconds = 9;
        settings.slide_random = true;
        settings.slide_repeat = false;
        settings.slide_names = false;
        settings.stegocode_keys = "Ctrl+F5, P".into();
        settings.thumbnail_cache = true;
        settings.remember_recent = false;
        settings.ask_trash = false;
        settings.ask_replace = false;
        settings.play_animations = false;
        settings.scan_fields = true;
        settings.grid = true;
        settings.grid_size = 48;
        settings.compare = false;
        settings.measure_unit = 1;
        settings.toolbar_buttons = "list grid space slideshow".into();
        settings.map_tiles = true;
        settings.subfolders = true;
        settings.associations_offered = true;
        settings.reader_font = 20;
        settings.reader_theme = 2;
        settings.reader_voice = "rhvoice/Elena".into();
        settings.reader_rate = -20;
        settings.online = Online {
            service: "libretranslate".into(),
            address: "https://lt.example.org".into(),
            region: "westeurope".into(),
            keys: "deepl google anthropic".into(),
            model: "claude-sonnet-5-5".into(),
        };
        let text = settings.text();
        assert!(text.contains("translate-online = libretranslate\n"));
        assert!(text.contains("assistant-model = claude-sonnet-5-5\n"));
        assert_eq!(
            Settings::parse(&text, Settings::new("")).online,
            settings.online,
            "read back as written"
        );
        assert!(
            !Settings::new("").text().contains("translate-"),
            "no service, no lines"
        );
        let planted = Settings::parse(
            "translate-address = https://a b\ntranslate-region = west/europe\n\
             assistant-model = a b\n",
            Settings::new(""),
        );
        assert_eq!(
            planted.online,
            Online::default(),
            "only values that keep to one line"
        );
        assert!(text.contains("toolbar-buttons = list grid space slideshow\n"));
        assert!(text.contains("map-tiles = openstreetmap\n"));
        assert!(
            !Settings::new("").map_tiles,
            "the map stays offline until allowed"
        );
        let read = Settings::parse(&text, Settings::new(""));
        assert!(read.slide_random && !read.slide_repeat && !read.slide_names);
        assert!(read.subfolders, "a folder with its subfolders is kept");
        assert!(read.associations_offered, "offered once");
        assert!(!Settings::new("").associations_offered);
        assert!(!read.more_details, "a folded panel stays folded");
        assert_eq!(
            (read.reader_font, read.reader_theme),
            (20, 2),
            "the reader's look"
        );
        assert_eq!(
            (read.reader_voice.as_str(), read.reader_rate),
            ("rhvoice/Elena", -20),
            "and its voice"
        );
        assert_eq!(read.sidebar_width, 260);
        assert!(
            !read.ask_trash && !read.ask_replace,
            "Do not ask again holds"
        );
        assert!(!read.play_animations, "animations stay still");
        assert!(read.scan_fields);
        assert!(Settings::new("").play_animations);
        let earlier = Settings::parse("detail = advanced\ntheme = 4\n", Settings::new(""));
        assert!(
            earlier.more_details && earlier.theme == 4,
            "the old detail level is passed over and the further details show"
        );
        assert_eq!(read.toolbar_buttons, "list grid space slideshow");
        let planted = Settings::parse("toolbar-buttons = grid\rtheme = 1", Settings::new(""));
        assert_eq!(
            planted.toolbar_buttons, "",
            "only names of letters, digits and dashes"
        );
        assert!(
            !Settings::new("").text().contains("toolbar-buttons"),
            "default, no line"
        );
        assert!(text.contains("thumbnail-cache = shared"));
        assert!(text.contains("recent = off"));
        assert!(text.contains("editor-view = single"));
        assert!(
            !Settings::new("").text().contains("stegocode"),
            "no sequence, no line"
        );
        assert!(
            Settings::new("Ctrl+F5").remember_recent,
            "File → Recent starts on"
        );
        assert!(
            !Settings::new("Ctrl+F5").thumbnail_cache,
            "the shared cache starts off"
        );
        assert_eq!(Settings::parse(&text, Settings::new("Ctrl+F5")), settings);
        let odd = Settings::parse(
            "theme = 9\nnonsense\nfuture = 1\ngrid-size = 4096\ngrid-size = 1\ngrid-size = 0\n",
            Settings::new("Ctrl+F5"),
        );
        assert_eq!(odd, Settings::new("Ctrl+F5"));
    }

    #[test]
    fn bars_are_kept_shown_or_hidden() {
        let mut settings = Settings::new("Ctrl+F5");
        assert_eq!(settings.bars, Bars::default());
        settings.bars.toolbar = false;
        settings.bars.status = false;
        let text = settings.text();
        assert!(text.contains("toolbar = hidden\n") && text.contains("search-bar = shown\n"));
        assert_eq!(Settings::parse(&text, Settings::new("Ctrl+F5")), settings);
        let read = Settings::parse("filmstrip = hidden\n", Settings::new("Ctrl+F5"));
        assert!(!read.bars.filmstrip && read.bars.search);
    }
}
