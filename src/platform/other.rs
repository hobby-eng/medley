//! A system without a backend yet (Windows and macOS for now): no feature is offered, the window
//! hides their menu rows, and a call that comes anyway says that the feature is missing here.
//! Windows and macOS backends come later.
use super::{App, Features, Target};
use std::path::{Path, PathBuf};

/// What every missing feature says.
const MISSING: &str = "This feature is not available on this system yet.";

/// No feature has a backend here.
pub fn features() -> Features {
    Features::default()
}

pub mod chooser {
    use super::MISSING;
    use std::path::Path;

    /// No chooser is ever open here.
    #[cfg(feature = "stegocode")]
    pub fn any_open() -> bool {
        false
    }

    pub fn choose(_role: i32, _operation: i32) -> Result<Vec<String>, String> {
        Err(MISSING.into())
    }

    pub fn choose_new(
        _title: &str,
        _initial: &Path,
        _filter: &str,
    ) -> Result<Option<String>, String> {
        Err(MISSING.into())
    }
}

pub mod desktop {
    use super::{App, MISSING, Path};

    pub fn apps_for(_mime: &str) -> Vec<App> {
        Vec::new()
    }

    /// No hex editor is looked for here yet.
    pub fn hex_editor() -> Option<App> {
        None
    }

    pub fn launch(_app: &App, _photo: &Path) -> Result<(), String> {
        Err(MISSING.into())
    }

    pub fn show_in_folder(_photo: &Path) -> Result<(), String> {
        Err(MISSING.into())
    }

    pub fn open_web(_address: &str) -> Result<(), String> {
        Err(MISSING.into())
    }
}

pub mod trash {
    use super::{MISSING, Path};

    pub fn trash(_path: &Path) -> Result<(), String> {
        Err(MISSING.into())
    }
}

pub mod share {
    use super::{MISSING, PathBuf, Target};

    /// No target exists here, so no way to one either.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub enum Way {}

    /// The most photos one Send to hands over.
    pub const MAX_PHOTOS: usize = 200;

    pub fn targets() -> Vec<Target> {
        Vec::new()
    }

    pub fn send(_target: &Target, _photos: &[PathBuf]) -> Result<String, String> {
        Err(MISSING.into())
    }
}

pub mod background {
    use super::{MISSING, Path, PathBuf};

    pub fn set(_photo: &Path) -> Result<PathBuf, String> {
        Err(MISSING.into())
    }
}

pub mod print {
    use super::MISSING;

    pub fn print(
        _title: &str,
        _make: impl FnOnce(crate::media::pdf::Page) -> Option<Vec<u8>>,
    ) -> Result<String, String> {
        Err(MISSING.into())
    }
}

pub mod fonts {
    use super::MISSING;

    pub fn sans() -> Result<std::sync::Arc<Vec<u8>>, String> {
        Err(MISSING.into())
    }
}
