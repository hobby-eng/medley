//! Keep the viewer alive while the shared StegoCode window owns the desktop.
use crate::workspaces::viewer::{Main, Theme, Windows, hold_all_thumbnails};
use ::stegocode::{Appearance, Desktop, Workspace};
use slint::{ComponentHandle, PlatformError};
use std::{cell::RefCell, rc::Rc};

fn appearance(ui: &Main) -> Appearance {
    Appearance {
        theme: ui.global::<Theme>().get_v(),
        advanced: ui.get_depth() == 1,
        menu_visible: ui.get_menu_visible(),
    }
}

fn restore(ui: &Main, style: Appearance) -> Result<(), PlatformError> {
    ui.global::<Theme>().set_v(style.theme);
    ui.set_depth(i32::from(style.advanced));
    ui.set_menu_visible(style.menu_visible);
    ui.show()
}

fn enter(
    ui: &Main,
    desktop: &mut Desktop,
    active: &Rc<RefCell<Option<Workspace>>>,
    windows: &Windows,
) -> Result<(), PlatformError> {
    if active.borrow().is_some() {
        return Ok(());
    }
    // A choice made later in a chooser left open would act on the viewer during the session.
    if crate::files::chooser_open() {
        return Err(PlatformError::Other(
            "close the open file dialog first, then open StegoCode again".into(),
        ));
    }
    let weak = ui.as_weak();
    let session = Rc::downgrade(active);
    let extra = windows.clone();
    // No thumbnail work of any viewer window runs or touches the cache while StegoCode is open.
    hold_all_thumbnails(true);
    windows.hide_all();
    let opened = desktop.open(ui.window(), appearance(ui), move |style| {
        let viewer = weak
            .upgrade()
            .ok_or_else(|| PlatformError::Other("The viewer closed.".into()))?;
        restore(&viewer, style)?;
        extra.show_all();
        hold_all_thumbnails(false);
        if let Some(active) = session.upgrade() {
            active.borrow_mut().take();
        }
        Ok(())
    });
    let screen = match opened {
        Ok(screen) => screen,
        Err(error) => {
            // Nothing opened: the viewer windows come back as they were.
            windows.show_all();
            hold_all_thumbnails(false);
            return Err(error);
        }
    };
    *active.borrow_mut() = Some(screen);
    Ok(())
}

pub(in crate::workspaces) fn show(
    ui: &Main,
    mut desktop: Desktop,
    windows: Windows,
) -> Result<(), PlatformError> {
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
    let active = Rc::new(RefCell::new(None));
    if desktop.prepared() {
        enter(ui, &mut desktop, &active, &windows)?;
    } else {
        ui.show()?;
    }
    let desktop = RefCell::new(desktop);
    let weak = ui.as_weak();
    ui.on_enter_private(move || {
        if let Some(ui) = weak.upgrade()
            && let Err(error) = enter(&ui, &mut desktop.borrow_mut(), &active, &windows)
        {
            ui.set_browser_status(format!("Could not open StegoCode: {error}").into());
        }
    });
    slint::run_event_loop()
}

#[cfg(test)]
pub(in crate::workspaces) fn check_return(ui: &Main) -> Result<(), PlatformError> {
    let selected = ui.get_browser_selected();
    let preview = ui.get_browser_preview();
    let style = Appearance {
        theme: 4,
        advanced: true,
        menu_visible: false,
    };
    restore(ui, style)?;
    assert_eq!(appearance(ui), style);
    assert_eq!(ui.get_browser_selected(), selected);
    assert_eq!(ui.get_browser_preview(), preview);
    ui.hide()
}
