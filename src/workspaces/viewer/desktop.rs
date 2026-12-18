//! Native file drops, full-screen transitions, and Ctrl with a letter on any keyboard layout;
//! public paths never enter password fields.
use super::*;
#[cfg(target_os = "linux")]
mod wayland;
use slint::winit_030::winit::event::{KeyEvent, WindowEvent};
use slint::winit_030::winit::keyboard::{Key, KeyCode, ModifiersState, PhysicalKey};
use slint::winit_030::{EventResult, WinitWindowAccessor};

pub(super) fn wire(ui: &Main) -> Timer {
    let timer = Timer::default();
    #[cfg(target_os = "linux")]
    wire_wayland(&timer, ui);
    let weak = ui.as_weak();
    let mut held = ModifiersState::empty();
    ui.window()
        .on_winit_window_event(move |window, event| match event {
            WindowEvent::ModifiersChanged(modifiers) => {
                held = modifiers.state();
                EventResult::Propagate
            }
            // Ctrl with a letter of another alphabet, such as Ctrl+С on a Russian layout, comes
            // as the Latin letter of the same key: shortcuts, and Copy, Paste, Cut and Select all
            // in a text field, work whatever the layout.
            // A key the system reports as held when the window gains the focus is no press.
            WindowEvent::KeyboardInput {
                event,
                is_synthetic: false,
                ..
            } if held.control_key() && !held.alt_key() => {
                let Some(letter) = latin_letter(event, held.shift_key()) else {
                    return EventResult::Propagate;
                };
                let text = slint::SharedString::from(letter);
                window.dispatch_event(if !event.state.is_pressed() {
                    slint::platform::WindowEvent::KeyReleased { text }
                } else if event.repeat {
                    slint::platform::WindowEvent::KeyPressRepeated { text }
                } else {
                    slint::platform::WindowEvent::KeyPressed { text }
                });
                EventResult::PreventDefault
            }
            WindowEvent::DroppedFile(path) => {
                if let Some(ui) = weak.upgrade()
                    && ui.window().is_visible()
                {
                    drop_file(&ui, path);
                }
                EventResult::PreventDefault
            }
            _ => EventResult::Propagate,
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

/// The Latin letter at the place of a key that typed a letter of another alphabet, upper case
/// with Shift; none for a Latin letter or another key.
fn latin_letter(event: &KeyEvent, shift: bool) -> Option<String> {
    const LETTERS: [(KeyCode, char); 26] = [
        (KeyCode::KeyA, 'a'),
        (KeyCode::KeyB, 'b'),
        (KeyCode::KeyC, 'c'),
        (KeyCode::KeyD, 'd'),
        (KeyCode::KeyE, 'e'),
        (KeyCode::KeyF, 'f'),
        (KeyCode::KeyG, 'g'),
        (KeyCode::KeyH, 'h'),
        (KeyCode::KeyI, 'i'),
        (KeyCode::KeyJ, 'j'),
        (KeyCode::KeyK, 'k'),
        (KeyCode::KeyL, 'l'),
        (KeyCode::KeyM, 'm'),
        (KeyCode::KeyN, 'n'),
        (KeyCode::KeyO, 'o'),
        (KeyCode::KeyP, 'p'),
        (KeyCode::KeyQ, 'q'),
        (KeyCode::KeyR, 'r'),
        (KeyCode::KeyS, 's'),
        (KeyCode::KeyT, 't'),
        (KeyCode::KeyU, 'u'),
        (KeyCode::KeyV, 'v'),
        (KeyCode::KeyW, 'w'),
        (KeyCode::KeyX, 'x'),
        (KeyCode::KeyY, 'y'),
        (KeyCode::KeyZ, 'z'),
    ];
    let Key::Character(typed) = &event.logical_key else {
        return None;
    };
    if typed.is_ascii() {
        return None;
    }
    let PhysicalKey::Code(code) = event.physical_key else {
        return None;
    };
    let letter = LETTERS.iter().find(|(key, _)| *key == code)?.1;
    Some(
        if shift {
            letter.to_ascii_uppercase()
        } else {
            letter
        }
        .to_string(),
    )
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
