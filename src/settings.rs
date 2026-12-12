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
    /// The key sequence that opens StegoCode, such as `Ctrl+F5, P`.
    pub stegocode_keys: String,
}

impl Settings {
    /// The preferences of a first run.
    pub fn new(stegocode_keys: &str) -> Self {
        Self {
            theme: 3,
            depth: 0,
            menu_visible: true,
            stegocode_keys: stegocode_keys.to_owned(),
        }
    }

    /// Reads the file over `defaults`; unknown keys and broken lines are skipped.
    pub fn load(defaults: Self) -> Self {
        match file().and_then(|path| std::fs::read_to_string(path).ok()) {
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
                "stegocode-keys" if !value.is_empty() => settings.stegocode_keys = value.to_owned(),
                _ => {}
            }
        }
        settings
    }

    fn text(&self) -> String {
        format!(
            "# Medley preferences; edit while Medley is closed.\ntheme = {}\ndetail = {}\nmenu = {}\nstegocode-keys = {}\n",
            self.theme,
            if self.depth == 1 {
                "advanced"
            } else {
                "simple"
            },
            if self.menu_visible { "shown" } else { "hidden" },
            self.stegocode_keys
        )
    }

    /// Writes the file: a new file beside the old one replaces it in one step.
    pub fn save(&self) -> Result<(), String> {
        let path = file().ok_or("No home folder for the settings.")?;
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
        }
        let staged = path.with_extension("txt.new");
        std::fs::write(&staged, self.text()).map_err(|e| e.to_string())?;
        std::fs::rename(&staged, &path).map_err(|e| e.to_string())
    }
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
        settings.stegocode_keys = "Ctrl+F5, P".into();
        let text = settings.text();
        assert_eq!(Settings::parse(&text, Settings::new("Ctrl+F5")), settings);
        let odd = Settings::parse(
            "theme = 9\nnonsense\nfuture = 1\n",
            Settings::new("Ctrl+F5"),
        );
        assert_eq!(odd, Settings::new("Ctrl+F5"));
    }
}
