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
    import { Main, PhotoRow, PhotoGroup, PhotoLine, LineMetrics, FolderRow, Cell, Theme, EditBox, Command, Organizer, AlbumRow, CollectionRow, CountRow, AlbumPick, ShelfRow, Filters, Panels, Info, PropertyRow, System, MenuState, MenuItem, MenuRows, Choices, KeyRow, CleanRow, PhotoGrid, PixelInfo, PickedColour, Measure, MeasureFigure, MeasureHandle, Tone, EffectLook, LevelSettings, ReplaceSettings, CurvePoint, ManualRow, ToolbarRow, Quad, MetaFields, MetaTag, TextSettings, DrawSettings, StrokeBox, ComparePhoto, CompareView, SelectSettings, JoinSettings, ScanSettings, AssociationRow, Split, SideTile, MapView, MapTile, MapMark, Music, TrackRow, Books, BookRow, MarkRow, ContentsRow, ShelfCount, TextRecognition, Translation, Colours, EffectSettings, Playback, Frames, ScanContrast, Planes, PlaneView, Assistant, ChatLine, InkRun, SignatureTile, PdfShrink, PdfPages, PhotosPdf, WithoutPatient, CoverBox, GoingRow, HospitalDisc, StudyRow, Aligning, AlignMark, MadePicture, MadeRow, TurnVideos, Subject, Batch, BatchField, BatchStep } from "../../ui/app.slint";
    export { Main, PhotoRow, PhotoGroup, PhotoLine, LineMetrics, FolderRow, Cell, Theme, EditBox, Command, Organizer, AlbumRow, CollectionRow, CountRow, AlbumPick, ShelfRow, Filters, Panels, Info, PropertyRow, System, MenuState, MenuItem, MenuRows, Choices, KeyRow, CleanRow, PhotoGrid, PixelInfo, PickedColour, Measure, MeasureFigure, MeasureHandle, Tone, EffectLook, LevelSettings, ReplaceSettings, CurvePoint, ManualRow, ToolbarRow, Quad, MetaFields, MetaTag, TextSettings, DrawSettings, StrokeBox, ComparePhoto, CompareView, SelectSettings, JoinSettings, ScanSettings, AssociationRow, Split, SideTile, MapView, MapTile, MapMark, Music, TrackRow, Books, BookRow, MarkRow, ContentsRow, ShelfCount, TextRecognition, Translation, Colours, EffectSettings, Playback, Frames, ScanContrast, Planes, PlaneView, Assistant, ChatLine, InkRun, SignatureTile, PdfShrink, PdfPages, PhotosPdf, WithoutPatient, CoverBox, GoingRow, HospitalDisc, StudyRow, Aligning, AlignMark, MadePicture, MadeRow, TurnVideos, Subject, Batch, BatchField, BatchStep }
}

/// The main window with its library, opened on `paths`, and what keeps them working.
struct Opened {
    ui: Main,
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
    library::offer_fonts(&ui);
    let windows = windows::Windows::default();
    windows.set_main(&ui);
    let albums = crate::albums::Store::default_location().ok();
    commands::wire(&ui);
    slides::wire(&ui);
    let viewer = library::wire(&ui, paths, windows.opener(&ui), albums)
        .map_err(slint::PlatformError::Other)?;
    let drops = desktop::wire(&ui);
    wire_exit(&ui, &windows);
    preferences::offer_associations(&ui);
    Ok(Opened {
        ui,
        windows,
        _viewer: viewer,
        _drops: drops,
    })
}

/// Exit hides the window; Medley ends with its last window, not when its windows hide while
/// StegoCode runs. The windows of single photos stay until they close. Closing the window asks
/// first when edits are unsaved.
fn wire_exit(ui: &Main, windows: &Windows) {
    let (weak, others) = (ui.as_weak(), windows.clone());
    ui.on_quit_viewer(move || {
        let Some(ui) = weak.upgrade() else { return };
        ui.global::<Measure>().invoke_leave();
        if let Err(error) = ui.hide() {
            ui.set_browser_status(error.to_string().into());
            return;
        }
        // A hidden window reads nothing aloud.
        ui.global::<Books>().invoke_stop_reading();
        if !others.any_open() {
            let _ = slint::quit_event_loop();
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

/// Runs the viewer on the paths of the command line; with StegoCode built in, its key sequence
/// opens StegoCode in a process of its own.
pub fn run(paths: Vec<PathBuf>) -> Result<(), slint::PlatformError> {
    let opened = open(paths)?;
    crate::files::drop_old_drafts(crate::files::MAKING);
    #[cfg(feature = "stegocode")]
    super::stegocode::show(&opened.ui, opened.windows.clone())?;
    #[cfg(not(feature = "stegocode"))]
    opened.ui.show()?;
    let _windows = opened.windows;
    let ran = slint::run_event_loop_until_quit();
    library::finish_saving();
    ran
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
        Ok(())
    }
}
