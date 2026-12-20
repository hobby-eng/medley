//! The desktop background on GNOME and KDE Plasma. The photo is copied to
//! `$XDG_DATA_HOME/backgrounds` first, so that moving or deleting it later keeps the background.
//!
//! Grants (CORE-55): `gsettings` and `gdbus` run by absolute path through `desktop::detached`.
//! On GNOME `gsettings` writes the two keys `picture-uri` and `picture-uri-dark` of
//! `org.gnome.desktop.background`; on KDE Plasma one `evaluateScript` call to
//! `org.kde.plasmashell` on the session bus sets the image of every desktop. The script holds
//! only a percent-encoded `file://` URI, so a file name cannot change what it does; whoever owns
//! that bus name learns the background's path. The backgrounds folder is made for the owner only
//! when Medley makes it; the desktop shell, running as the same account, reads the copy.
use super::desktop::{detached, file_uri};
use std::path::{Path, PathBuf};

/// The desktops whose background Medley can set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Desktop {
    Gnome,
    Kde,
}

/// The desktop named in `XDG_CURRENT_DESKTOP`, a colon-separated list such as `ubuntu:GNOME`.
fn desktop_from(value: &str) -> Option<Desktop> {
    value
        .split(':')
        .find_map(|name| match name.to_ascii_uppercase().as_str() {
            "GNOME" | "GNOME-CLASSIC" | "UNITY" => Some(Desktop::Gnome),
            "KDE" => Some(Desktop::Kde),
            _ => None,
        })
}

fn desktop() -> Option<Desktop> {
    desktop_from(&std::env::var("XDG_CURRENT_DESKTOP").ok()?)
}

/// Whether Medley can set the background of the running desktop.
pub fn available() -> bool {
    desktop().is_some()
}

/// The folder where desktops keep backgrounds the person chose.
fn backgrounds() -> Result<PathBuf, String> {
    crate::files::base_folder(crate::files::BaseFolder::Data)
        .map(|data| data.join("backgrounds"))
        .ok_or_else(|| "No home folder for the background.".into())
}

/// True when both files hold the same bytes.
fn same_bytes(a: &Path, b: &Path) -> bool {
    match (std::fs::metadata(a), std::fs::metadata(b)) {
        (Ok(x), Ok(y)) if x.len() == y.len() => {
            matches!((std::fs::read(a), std::fs::read(b)), (Ok(x), Ok(y)) if x == y)
        }
        _ => false,
    }
}

/// The copy of `photo` in the backgrounds folder: an identical file of the same name there
/// already, else a new copy.
fn background_copy(photo: &Path) -> Result<PathBuf, String> {
    let folder = backgrounds()?;
    crate::files::owner::folder(&folder)?;
    // A photo a desktop shows as it is (JPEG, PNG, WebP, GIF, BMP, TIFF) is copied; any other
    // gives the picture Medley shows: a camera raw file's preview as a JPEG, else a PNG.
    if !crate::media::picture::is_own(photo) || !desktop_shows(photo) {
        let (shown, extension) = shown(photo)?;
        let stem = photo.file_stem().map_or_else(
            || "background".into(),
            |stem| stem.to_string_lossy().into_owned(),
        );
        let named = folder.join(format!("{stem}.{extension}"));
        if std::fs::read(&named).is_ok_and(|bytes| bytes == shown) {
            return Ok(named);
        }
        let target = crate::files::free_name_in(&folder, &stem, extension);
        crate::files::publish_copy(&target, &shown, photo)?;
        return Ok(target);
    }
    if let Some(name) = photo.file_name() {
        let existing = folder.join(name);
        if same_bytes(photo, &existing) {
            return Ok(existing);
        }
    }
    crate::files::copies::copy_into(photo, &folder)
}

/// Whether desktops show a photo of this kind as it is.
fn desktop_shows(photo: &Path) -> bool {
    crate::files::extension_of(photo)
        .and_then(|extension| crate::files::photo_format(&extension))
        .is_some_and(|format| ["JPEG", "PNG", "WebP", "GIF", "BMP", "TIFF"].contains(&format.name))
}

/// The picture Medley shows of `photo` as a file a desktop shows, and its extension.
fn shown(photo: &Path) -> Result<(Vec<u8>, &'static str), String> {
    let bytes = crate::media::picture::read(photo)?;
    if crate::media::container::is_jpeg(&bytes) {
        return Ok((bytes, "jpg"));
    }
    if crate::media::container::is_png(&bytes) {
        return Ok((bytes, "png"));
    }
    let picture = crate::media::picture::decode(&bytes, 32_768, 512 * 1024 * 1024)?;
    let mut png = Vec::new();
    picture
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok((png, "png"))
}

/// The Plasma script that shows `uri` on every desktop.
fn plasma_script(uri: &str) -> String {
    format!(
        "var all = desktops(); for (var i = 0; i < all.length; i++) {{ var d = all[i]; \
         d.wallpaperPlugin = 'org.kde.image'; \
         d.currentConfigGroup = Array('Wallpaper', 'org.kde.image', 'General'); \
         d.writeConfig('Image', '{uri}'); }}"
    )
}

/// Runs a desktop helper and waits for it.
fn run(program: &str, arguments: &[&str]) -> Result<(), String> {
    let status = detached(program)
        .args(arguments)
        .status()
        .map_err(|e| format!("Setting the background needs {program}: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err("The desktop did not take the background.".into())
    }
}

/// Copies the photo to the backgrounds folder and shows it as the desktop background; returns
/// the copy.
pub fn set(photo: &Path) -> Result<PathBuf, String> {
    let desktop = desktop().ok_or("Medley sets the desktop background on GNOME and KDE Plasma.")?;
    let copy = background_copy(photo)?;
    let uri = file_uri(&copy);
    match desktop {
        Desktop::Gnome => {
            let set = |key: &str| {
                run(
                    "/usr/bin/gsettings",
                    &["set", "org.gnome.desktop.background", key, &uri],
                )
            };
            set("picture-uri")?;
            // GNOME before 42 and Unity have no dark-style key; the background is set already.
            let _ = set("picture-uri-dark");
        }
        Desktop::Kde => run(
            "/usr/bin/gdbus",
            &[
                "call",
                "--session",
                "--timeout",
                "10",
                "--dest",
                "org.kde.plasmashell",
                "--object-path",
                "/PlasmaShell",
                "--method",
                "org.kde.PlasmaShell.evaluateScript",
                &plasma_script(&uri),
            ],
        )?,
    }
    Ok(copy)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktops_and_the_plasma_script_follow_their_formats() {
        assert_eq!(desktop_from("ubuntu:GNOME"), Some(Desktop::Gnome));
        assert_eq!(desktop_from("KDE"), Some(Desktop::Kde));
        assert_eq!(desktop_from("XFCE"), None);
        assert_eq!(desktop_from(""), None);
        let uri = file_uri(Path::new("/p/it's a photo.jpg"));
        let script = plasma_script(&uri);
        assert!(script.contains("'file:///p/it%27s%20a%20photo.jpg'"));
        assert_eq!(script.matches('\'').count(), 12, "the path adds no quote");
    }

    #[test]
    fn identical_files_are_recognised() -> Result<(), String> {
        let folder = crate::files::scratch_folder("background");
        let (a, b, c) = (folder.join("a"), folder.join("b"), folder.join("c"));
        std::fs::write(&a, b"same").map_err(|e| e.to_string())?;
        std::fs::write(&b, b"same").map_err(|e| e.to_string())?;
        std::fs::write(&c, b"diff").map_err(|e| e.to_string())?;
        assert!(same_bytes(&a, &b) && !same_bytes(&a, &c) && !same_bytes(&a, &folder.join("d")));
        std::fs::remove_dir_all(&folder).map_err(|e| e.to_string())
    }
}
