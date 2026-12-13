//! The desktop trash through GLib's `gio`.
//!
//! Grants (CORE-55): `gio` runs by absolute path with no terminal, gets one path after `--`, and
//! moves only that file to the trash of its volume, from where it can be restored.
use std::path::Path;

/// Moves a file to the desktop trash.
pub fn trash(path: &Path) -> Result<(), String> {
    let result = std::process::Command::new("/usr/bin/gio")
        .stdin(std::process::Stdio::null())
        .arg("trash")
        .arg("--")
        .arg(path)
        .output()
        .map_err(|e| format!("Moving to the trash needs gio: {e}"))?;
    if result.status.success() {
        Ok(())
    } else {
        Err(format!(
            "{} could not be moved to the trash: {}",
            crate::files::label(path),
            String::from_utf8_lossy(&result.stderr).trim()
        ))
    }
}
