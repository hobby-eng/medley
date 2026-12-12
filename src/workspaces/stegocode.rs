//! The public viewer and editor. The shared dependency owns the protected workspace.
mod desktop;
mod host;
mod photos;
mod viewer;

use slint::{ComponentHandle, ModelRc, SharedString, Timer, TimerMode, VecModel};
use std::time::Duration;

slint::slint! {
    #[edition = "1.19"]
    import { Main, PhotoRow, FolderRow, Cell, Theme, EditBox } from "../../ui/app.slint";
    export { Main, PhotoRow, FolderRow, Cell, Theme, EditBox }
}

pub fn run(mut desktop: ::stegocode::Desktop) -> Result<(), slint::PlatformError> {
    let ui = Main::new()?;
    let _viewer = viewer::wire(&ui, desktop.take_paths()).map_err(slint::PlatformError::Other)?;
    let _drops = desktop::wire(&ui);
    host::show(&ui, desktop)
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
