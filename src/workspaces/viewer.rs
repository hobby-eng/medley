//! The public viewer and editor: the window, its photo library and its preferences. The shared
//! StegoCode dependency owns the protected workspace, which `super::stegocode` opens in a build
//! with StegoCode.
mod commands;
mod desktop;
#[cfg(test)]
mod gui_tests;
mod library;
mod photos;
mod preferences;
mod recent;
mod slides;
mod toolbar;
mod windows;

#[cfg(feature = "stegocode")]
pub(in crate::workspaces) use commands::latin;
#[cfg(feature = "stegocode")]
pub(in crate::workspaces) use library::hold_all_thumbnails;
pub(in crate::workspaces) use windows::Windows;

use slint::{ComponentHandle, ModelRc, SharedString, Timer, VecModel};
use std::path::PathBuf;

slint::slint! {
    #[edition = "1.19"]
    import { Main, PhotoRow, PhotoGroup, PhotoLine, LineMetrics, FolderRow, Cell, Theme, EditBox, Command, Organizer, AlbumRow, CollectionRow, CountRow, AlbumPick, ShelfRow, Filters, Panels, Info, PropertyRow, System, MenuState, MenuItem, MenuRows, Choices, KeyRow, CleanRow, PhotoGrid, PixelInfo, PickedColour, Tone, EffectLook, LevelSettings, ReplaceSettings, CurvePoint, ManualRow, ToolbarRow, Quad, MetaFields, TextSettings, DrawSettings, ComparePhoto, SelectSettings, JoinSettings, ScanSettings, AssociationRow, Split, SideTile, MapView, MapTile, MapMark, Music, TrackRow, Books, BookRow, MarkRow, ShelfCount, TextRecognition, Translation } from "../../ui/app.slint";
    export { Main, PhotoRow, PhotoGroup, PhotoLine, LineMetrics, FolderRow, Cell, Theme, EditBox, Command, Organizer, AlbumRow, CollectionRow, CountRow, AlbumPick, ShelfRow, Filters, Panels, Info, PropertyRow, System, MenuState, MenuItem, MenuRows, Choices, KeyRow, CleanRow, PhotoGrid, PixelInfo, PickedColour, Tone, EffectLook, LevelSettings, ReplaceSettings, CurvePoint, ManualRow, ToolbarRow, Quad, MetaFields, TextSettings, DrawSettings, ComparePhoto, SelectSettings, JoinSettings, ScanSettings, AssociationRow, Split, SideTile, MapView, MapTile, MapMark, Music, TrackRow, Books, BookRow, MarkRow, ShelfCount, TextRecognition, Translation }
}

/// The main window with its library, opened on `paths`, and what keeps them working.
struct Opened {
    ui: Main,
    #[cfg_attr(
        not(feature = "stegocode"),
        expect(
            dead_code,
            reason = "kept so the windows of single photos live as long as the loop"
        )
    )]
    windows: Windows,
    _viewer: Timer,
    _drops: Timer,
}

fn open(paths: Vec<PathBuf>) -> Result<Opened, slint::PlatformError> {
    // The font Add text uses is found on a thread of its own, so its first use never waits.
    let _ = std::thread::Builder::new()
        .name("viewer-fonts".into())
        .spawn(|| {
            let _ = crate::platform::fonts::sans();
        });
    let ui = Main::new()?;
    // The desktop finds Medley's entry and icon by this name, for the dock and the window list.
    slint::set_xdg_app_id(crate::platform::APP_ID)?;
    // Where the icon or the entry cannot be written, the windows keep the desktop's own icon.
    let _ = crate::platform::associations::describe();
    preferences::load(&ui);
    preferences::wire(&ui);
    let windows = windows::Windows::default();
    windows.set_main(&ui);
    let albums = crate::albums::Store::default_location().ok();
    commands::wire(&ui);
    slides::wire(&ui);
    let viewer = library::wire(&ui, paths, windows.opener(&ui), albums)
        .map_err(slint::PlatformError::Other)?;
    let drops = desktop::wire(&ui);
    wire_exit(&ui);
    Ok(Opened {
        ui,
        windows,
        _viewer: viewer,
        _drops: drops,
    })
}

/// Exit hides the window, which ends the event loop; closing the window asks first when edits
/// are unsaved.
fn wire_exit(ui: &Main) {
    let weak = ui.as_weak();
    ui.on_quit_viewer(move || {
        if let Some(ui) = weak.upgrade()
            && let Err(error) = ui.hide()
        {
            ui.set_browser_status(error.to_string().into());
        }
    });
    let weak = ui.as_weak();
    ui.window().on_close_requested(move || {
        if let Some(ui) = weak.upgrade()
            && ui.window().is_visible()
        {
            ui.invoke_request_exit();
        }
        slint::CloseRequestResponse::KeepWindowShown
    });
}

/// Runs the viewer with StegoCode, which a prepared process opens at once.
#[cfg(feature = "stegocode")]
pub fn run(mut desktop: ::stegocode::Desktop) -> Result<(), slint::PlatformError> {
    let opened = open(desktop.take_paths())?;
    super::stegocode::show(&opened.ui, desktop, opened.windows)
}

/// Runs the viewer alone, on the paths of the command line.
#[cfg(not(feature = "stegocode"))]
pub fn run(paths: Vec<PathBuf>) -> Result<(), slint::PlatformError> {
    let opened = open(paths)?;
    opened.ui.show()?;
    slint::run_event_loop()
}

fn names(items: impl Iterator<Item = String>) -> ModelRc<SharedString> {
    ModelRc::new(VecModel::from(
        items.map(SharedString::from).collect::<Vec<_>>(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use slint::platform::{
        Platform, WindowAdapter,
        software_renderer::{MinimalSoftwareWindow, RepaintBufferType},
    };
    use std::rc::Rc;

    struct PlatformStub;
    impl Platform for PlatformStub {
        fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
            Ok(MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer))
        }
    }

    #[test]
    fn viewer_keeps_selection_and_style() -> Result<(), Box<dyn std::error::Error>> {
        slint::platform::set_platform(Box::new(PlatformStub))?;
        let ui = Main::new()?;
        library::check_immediate_preview(&ui);
        #[cfg(feature = "stegocode")]
        crate::workspaces::stegocode::check_return(&ui)?;
        Ok(())
    }
}
