//! Native file drops and full-screen transitions; public paths never enter password fields.
use super::*;
#[cfg(target_os = "linux")]
mod wayland;
use slint::winit_030::{EventResult, WinitWindowAccessor, winit::event::WindowEvent};

pub(super) fn wire(ui: &Main) -> Timer {
    let timer = Timer::default();
    #[cfg(target_os = "linux")]
    wire_wayland(&timer, ui);
    let weak = ui.as_weak();
    ui.window().on_winit_window_event(move |_, event| {
        let WindowEvent::DroppedFile(path) = event else {
            return EventResult::Propagate;
        };
        if let Some(ui) = weak.upgrade()
            && ui.window().is_visible()
        {
            drop_file(&ui, path);
        }
        EventResult::PreventDefault
    });
    let weak = ui.as_weak();
    ui.on_window_control(move |action| {
        if let Some(ui) = weak.upgrade() {
            match action {
                0 => ui.window().set_minimized(true),
                1 => ui.window().set_maximized(!ui.window().is_maximized()),
                _ => {}
            }
        }
    });
    let weak = ui.as_weak();
    ui.on_browser_fullscreen(move |active| {
        if let Some(ui) = weak.upgrade() {
            ui.window().set_fullscreen(active);
        }
    });
    timer
}

fn drop_file(ui: &Main, path: &std::path::Path) {
    if let Some(path) = path.to_str() {
        ui.invoke_browser_drop(path.into());
    } else {
        ui.set_browser_status("Choose a UTF-8 file path.".into());
    }
}

#[cfg(target_os = "linux")]
fn wire_wayland(timer: &Timer, ui: &Main) {
    use slint::TimerMode;
    use std::time::Duration;
    let weak = ui.as_weak();
    let owner = match wayland::display_owner() {
        Ok(owner) => owner,
        Err(error) => {
            ui.set_browser_status(format!("File drop unavailable: {error}").into());
            return;
        }
    };
    let mut held_owner = None;
    let mut initialized = false;
    let mut receiver: Option<wayland::Receiver> = None;
    timer.start(TimerMode::Repeated, Duration::from_millis(20), move || {
        let Some(ui) = weak.upgrade() else {
            return;
        };
        // Slint can recreate the viewer's native surface after the workspace returns.
        if !ui.window().is_visible() {
            receiver = None;
            initialized = false;
            return;
        }
        let context = wayland::Context {
            workspace: ui.get_workspace(),
            ..Default::default()
        };
        if !initialized {
            if held_owner.is_none() {
                held_owner = owner.try_recv().ok();
            }
            let Some(owner) = held_owner.as_ref() else {
                return;
            };
            let Some(result) = ui
                .window()
                .with_winit_window(|window| wayland::Receiver::new(window, owner.clone(), context))
            else {
                return;
            };
            initialized = true;
            match result {
                Ok(value) => receiver = value,
                Err(error) => {
                    ui.set_browser_status(format!("File drop unavailable: {error}").into());
                }
            }
        }
        if let Some(receiver) = receiver.as_mut() {
            match receiver.poll(context) {
                Ok(Some(batch))
                    if batch.context == context
                        && batch.position.0.is_finite()
                        && batch.position.1.is_finite() =>
                {
                    for path in batch.paths {
                        drop_file(&ui, &path);
                    }
                }
                Ok(_) => {}
                Err(error) => ui.set_browser_status(error.into()),
            }
        }
    });
}
