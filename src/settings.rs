//! Preferences kept between runs in `$XDG_CONFIG_HOME/medley/settings.txt` (by default
//! `~/.config/medley/settings.txt`): plain `key = value` lines that a person can read and edit.
//! Nothing about photos, sessions or StegoCode content is stored here.
use std::path::PathBuf;

/// The preferences Medley keeps.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    /// 3 Graphite, 4 Light, 1 Night.
    pub theme: i32,
    /// 0 Simple, 1 Advanced.
    pub depth: i32,
    pub menu_visible: bool,
    /// Seconds between slides, 2 to 60.
    pub slide_seconds: i32,
    /// The key sequence that opens StegoCode, such as `Ctrl+F5, P`.
    pub stegocode_keys: String,
    /// Thumbnails are read from and kept in the shared freedesktop cache. Off unless chosen: the
    /// cache's files name the photos shown and stay after them.
    pub thumbnail_cache: bool,
}

impl Settings {
    /// The preferences of a first run.
    pub fn new(stegocode_keys: &str) -> Self {
        Self {
            theme: 3,
            depth: 0,
            menu_visible: true,
            slide_seconds: 5,
            stegocode_keys: stegocode_keys.to_owned(),
            thumbnail_cache: false,
        }
    }

    /// Reads the file over `defaults`; unknown keys and broken lines are skipped.
    pub fn load(defaults: Self) -> Self {
        match file().and_then(|path| read_bounded(&path)) {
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
                    if let Ok(theme @ (1 | 3 | 4)) = value.parse() {
                        settings.theme = theme;
                    }
                }
                "detail" => settings.depth = i32::from(value == "advanced"),
                "menu" => settings.menu_visible = value != "hidden",
                "slide-seconds" => {
                    if let Ok(seconds @ 2..=60) = value.parse() {
                        settings.slide_seconds = seconds;
                    }
                }
                "stegocode-keys" if !value.is_empty() => settings.stegocode_keys = value.to_owned(),
                "thumbnail-cache" => settings.thumbnail_cache = value == "shared",
                _ => {}
            }
        }
        settings
    }

    fn text(&self) -> String {
        format!(
            "# Medley preferences; edit while Medley is closed.\ntheme = {}\ndetail = {}\nmenu = {}\nslide-seconds = {}\nstegocode-keys = {}\nthumbnail-cache = {}\n",
            self.theme,
            if self.depth == 1 {
                "advanced"
            } else {
                "simple"
            },
            if self.menu_visible { "shown" } else { "hidden" },
            self.slide_seconds,
            self.stegocode_keys,
            if self.thumbnail_cache {
                "shared"
            } else {
                "off"
            }
        )
    }

    /// Writes the file: a new file beside the old one replaces it in one step.
    ///
    /// Grants (CORE-55): the folder and the file are created for the owner only (0700, 0600),
    /// so other local accounts cannot read the StegoCode sequence or plant settings. Anyone who
    /// runs as this account can still read and change them; the sequence is no secret.
    pub fn save(&self) -> Result<(), String> {
        use std::io::Write;
        use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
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
            std::fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(folder)
                .map_err(|e| e.to_string())?;
        }
        let staged = path.with_extension("txt.new");
        let _ = std::fs::remove_file(&staged);
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW)
            .open(&staged)
            .map_err(|e| e.to_string())?;
        file.write_all(self.text().as_bytes())
            .and_then(|()| file.sync_all())
            .map_err(|e| e.to_string())?;
        std::fs::rename(&staged, &path).map_err(|e| e.to_string())
    }
}

/// The settings text, at most 64 KiB, and only from a regular file.
fn read_bounded(path: &std::path::Path) -> Option<String> {
    use std::io::Read;
    if !std::fs::metadata(path).ok()?.is_file() {
        return None;
    }
    let mut text = String::new();
    std::fs::File::open(path)
        .ok()?
        .take(64 * 1024)
        .read_to_string(&mut text)
        .ok()?;
    Some(text)
}

fn file() -> Option<PathBuf> {
    let base = match std::env::var_os("XDG_CONFIG_HOME") {
        Some(dir) if !dir.is_empty() => PathBuf::from(dir),
        _ => PathBuf::from(std::env::var_os("HOME")?).join(".config"),
    };
    Some(base.join("medley").join("settings.txt"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn settings_read_back_and_ignore_what_they_do_not_know() {
        let mut settings = Settings::new("Ctrl+F5");
        settings.theme = 4;
        settings.depth = 1;
        settings.menu_visible = false;
        settings.slide_seconds = 9;
        settings.stegocode_keys = "Ctrl+F5, P".into();
        settings.thumbnail_cache = true;
        let text = settings.text();
        assert!(text.contains("thumbnail-cache = shared"));
        assert!(
            !Settings::new("Ctrl+F5").thumbnail_cache,
            "the shared cache starts off"
        );
        assert_eq!(Settings::parse(&text, Settings::new("Ctrl+F5")), settings);
        let odd = Settings::parse(
            "theme = 9\nnonsense\nfuture = 1\n",
            Settings::new("Ctrl+F5"),
        );
        assert_eq!(odd, Settings::new("Ctrl+F5"));
    }
}
