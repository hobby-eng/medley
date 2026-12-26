//! The photo itself, or files, on the system clipboard, through `arboard`: the X11 clipboard on Linux, the
//! Windows clipboard and the macOS pasteboard. Under Wayland the image reaches Wayland programs
//! only where the compositor shares the X11 clipboard with them, as GNOME and KDE Plasma do;
//! `arboard`'s own Wayland support is not built in. Text keeps going through Slint's clipboard.
//!
//! Grants (CORE-55): while Medley holds the clipboard, any program of the desktop session can
//! read the image, as with any copy; on Linux `arboard` serves it from a thread of its own for as
//! long as the clipboard handle lives, and may hand it to a clipboard manager, which keeps it
//! after Medley exits. Only the public photo, with the editor's edits, is copied. Nothing is
//! copied while StegoCode is open, since the viewer windows are hidden then.
use image::DynamicImage;
use std::{borrow::Cow, cell::RefCell, path::PathBuf};

thread_local! {
    /// One clipboard handle per thread that copies, kept so that the image stays served.
    static CLIPBOARD: RefCell<Option<arboard::Clipboard>> = const { RefCell::new(None) };
}

/// Puts the image on the clipboard as RGBA pixels; programs that paste get it as PNG.
pub fn copy_image(image: &DynamicImage) -> Result<(), String> {
    let pixels = image.to_rgba8();
    let (width, height) = pixels.dimensions();
    // Medley builds for 64-bit and 32-bit systems, where a u32 always fits a usize.
    let data = arboard::ImageData {
        width: width as usize,
        height: height as usize,
        bytes: Cow::Owned(pixels.into_raw()),
    };
    with("image", |clipboard| clipboard.set_image(data))
}

/// Puts these files on the clipboard, as a file manager's Copy does: pasted in a folder they are
/// copied there.
pub fn copy_files(paths: &[PathBuf]) -> Result<(), String> {
    with("files", |clipboard| clipboard.set().file_list(paths))
}

/// Has the clipboard take `what` by `copy`, or says that it did not.
fn with(
    what: &str,
    copy: impl FnOnce(&mut arboard::Clipboard) -> Result<(), arboard::Error>,
) -> Result<(), String> {
    let refused = |error: arboard::Error| format!("The clipboard did not take the {what}: {error}");
    CLIPBOARD.with(|held| {
        let mut held = held.borrow_mut();
        let mut clipboard = match held.take() {
            Some(clipboard) => clipboard,
            None => arboard::Clipboard::new().map_err(refused)?,
        };
        let copied = copy(&mut clipboard).map_err(refused);
        *held = Some(clipboard);
        copied
    })
}
