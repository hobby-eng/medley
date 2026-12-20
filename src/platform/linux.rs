//! The Linux backend of every system feature: Zenity for the file chooser, GLib's `gio` and
//! `gdbus` for programs, the file manager and the trash, the programs Send to finds, and the
//! GNOME and KDE Plasma background.
// Loaded through a path attribute, this file finds its parts by path too.
#[path = "linux/associations.rs"]
pub mod associations;
#[cfg(feature = "music")]
#[path = "linux/audio.rs"]
pub mod audio;
#[path = "linux/background.rs"]
pub mod background;
#[cfg(feature = "books")]
#[path = "linux/books.rs"]
pub mod books;
#[path = "linux/chooser.rs"]
pub mod chooser;
#[path = "linux/desktop.rs"]
pub mod desktop;
#[path = "linux/fonts.rs"]
pub mod fonts;
#[path = "linux/mounts.rs"]
pub mod mounts;
#[path = "linux/print.rs"]
pub mod print;
#[path = "linux/scanner.rs"]
pub mod scanner;
#[cfg(all(feature = "network", any(feature = "translate", feature = "ai-chat")))]
#[path = "linux/secrets.rs"]
pub mod secrets;
#[path = "linux/share.rs"]
pub mod share;
#[cfg(feature = "books")]
#[path = "linux/speech.rs"]
pub mod speech;
#[path = "linux/tools.rs"]
mod tools;
pub use tools::{held as tools_held, helper, hold as hold_tools};
#[path = "linux/trash.rs"]
pub mod trash;
#[path = "linux/video.rs"]
pub mod video;

/// Every feature has a backend; the background needs GNOME or KDE Plasma.
pub fn features() -> super::Features {
    super::Features {
        chooser: true,
        open_with: true,
        reveal: true,
        trash: true,
        send: true,
        background: background::available(),
        hex: desktop::hex_editor().is_some(),
        web: std::path::Path::new("/usr/bin/gio").exists(),
        // The portal answers on the session bus; without it, or when it refuses, CUPS prints.
        print: std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_some()
            || std::path::Path::new("/usr/bin/lp").is_file(),
        scanner: scanner::available(),
        associations: associations::available(),
    }
}
