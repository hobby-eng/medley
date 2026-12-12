//! The public viewer and editor. The shared dependency owns the protected workspace.
mod desktop;
#[cfg(test)]
mod gui_tests;
mod host;
mod photos;
mod preferences;
mod shortcut;
mod viewer;
mod windows;

use slint::{ComponentHandle, ModelRc, SharedString, Timer, TimerMode, VecModel};
use std::time::Duration;

slint::slint! {
    #[edition = "1.19"]
    import { Main, PhotoRow, PhotoGroup, PhotoLine, LineMetrics, FolderRow, Cell, Theme, EditBox, Command, Organizer, AlbumRow, CollectionRow, CountRow, AlbumPick, ShelfRow, Filters, Panels, Info, PropertyRow } from "../../ui/app.slint";
    export { Main, PhotoRow, PhotoGroup, PhotoLine, LineMetrics, FolderRow, Cell, Theme, EditBox, Command, Organizer, AlbumRow, CollectionRow, CountRow, AlbumPick, ShelfRow, Filters, Panels, Info, PropertyRow }
}

pub fn run(mut desktop: ::stegocode::Desktop) -> Result<(), slint::PlatformError> {
    let ui = Main::new()?;
    preferences::load(&ui);
    preferences::wire(&ui);
    let windows = windows::Windows::default();
    windows.set_main(&ui);
    let albums = crate::albums::Store::default_location().ok();
    let _viewer = viewer::wire(&ui, desktop.take_paths(), windows.opener(&ui), albums)
        .map_err(slint::PlatformError::Other)?;
    let _drops = desktop::wire(&ui);
    host::show(&ui, desktop, windows)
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
        viewer::check_immediate_preview(&ui);
        host::check_return(&ui)?;
        Ok(())
    }
}
