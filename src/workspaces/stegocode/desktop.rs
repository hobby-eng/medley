//! Native file drops and full-screen transitions; public paths never enter password fields.
use super::*;
#[cfg(target_os = "linux")]
mod wayland;
use slint::winit_030::{EventResult, WinitWindowAccessor, winit::event::WindowEvent};

pub(super) fn wire(ui: &Main, state: &Rc<RefCell<State>>) -> Timer {
    let regions = Rc::clone(&state.borrow().drop_regions);
    ui.on_report_drop_area(move |id, x, y, width, height| {
        let mut regions = regions.borrow_mut();
        if let Some(rect) = regions.0.get_mut(id as usize)
            && *rect != [x, y, width, height]
        {
            *rect = [x, y, width, height];
            regions.1 = regions.1.wrapping_add(1);
        }
    });
    let timer = Timer::default();
    #[cfg(target_os = "linux")]
    wire_wayland(&timer, ui, state);
    let (weak, state) = (ui.as_weak(), Rc::clone(state));
    let mut position = None;
    ui.window().on_winit_window_event(move |window, event| {
        if let WindowEvent::CursorMoved { position: at, .. } = event {
            let p = at.to_logical::<f64>(f64::from(window.scale_factor()));
            position = Some((p.x, p.y));
        }
        let WindowEvent::DroppedFile(path) = event else {
            return EventResult::Propagate;
        };
        if let Some(ui) = weak.upgrade() {
            dispatch_drop(&ui, &mut state.borrow_mut(), vec![path.clone()], position);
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

#[derive(Default)]
pub(super) struct Regions([[f32; 4]; 6], u64);
impl Regions {
    fn contains(&self, id: usize, point: (f64, f64)) -> bool {
        let [x, y, w, h] = self.0[id].map(f64::from);
        point.0 >= x && point.0 < x + w && point.1 >= y && point.1 < y + h && w > 0. && h > 0.
    }
    fn target(&self, point: (f64, f64)) -> Option<usize> {
        (1..=3).find(|id| {
            self.contains(*id, point) && self.contains(if *id == 1 { 4 } else { 5 }, point)
        })
    }
}
fn dispatch_drop(ui: &Main, state: &mut State, paths: Vec<PathBuf>, position: Option<(f64, f64)>) {
    if ui.get_memory_preparing() {
        return;
    }
    if ui.get_workspace() != 2 {
        for path in paths {
            if let Some(path) = path.to_str() {
                ui.invoke_browser_drop(path.into());
            }
        }
        return;
    }
    if ui.get_busy() {
        ui.set_toast("Wait for the operation before adding files.".into());
        return;
    }
    let target = position.and_then(|point| state.drop_regions.borrow().target(point));
    match target {
        Some(1) => {
            if paths.iter().any(|p| !p.is_dir() && !imports::jpeg(p)) {
                ui.set_toast(
                    "Carriers accept JPEG photos or folders containing JPEG photos.".into(),
                );
                return;
            }
            for path in paths {
                ask_load(state, path);
            }
            ui.set_toast("Loading dropped JPEG photos…".into());
        }
        Some(id @ (2 | 3))
            if ui.get_tab() == 0
                && (if id == 2 {
                    ui.get_kind() == 1
                } else {
                    ui.get_decoy_kind() == 1 && ui.get_mode_i() != 0
                }) =>
        {
            if paths.len() != 1 {
                ui.set_toast("Drop one payload file into this field.".into());
                return;
            }
            if let Some(path) = paths.into_iter().next() {
                assign_payload(ui, state, id as i32, path);
            }
        }
        _ => ui.set_toast("Drop into Carriers, Secret File, or Decoy File.".into()),
    }
}
#[cfg(target_os = "linux")]
fn wire_wayland(timer: &Timer, ui: &Main, state: &Rc<RefCell<State>>) {
    let (weak, state) = (ui.as_weak(), Rc::clone(state));
    let owner = match wayland::display_owner() {
        Ok(owner) => owner,
        Err(error) => {
            ui.set_toast(format!("File drop unavailable: {error}").into());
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
        let context = drop_context(&ui, &state.borrow());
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
            held_owner = None;
            match result {
                Ok(value) => receiver = value,
                Err(error) => {
                    ui.set_browser_status(format!("File drop unavailable: {error}").into());
                    ui.set_toast(format!("File drop unavailable: {error}").into());
                }
            }
        }
        if let Some(receiver) = receiver.as_mut() {
            match receiver.poll(context) {
                Ok(Some(batch)) => dispatch_batch(&ui, &state, batch),
                Ok(None) => {}
                Err(error) => {
                    ui.set_browser_status(error.clone().into());
                    ui.set_toast(error.into());
                }
            }
        }
    });
}

#[cfg(target_os = "linux")]
fn drop_context(ui: &Main, state: &State) -> wayland::Context {
    wayland::Context {
        workspace: ui.get_workspace(),
        epoch: state.load_epoch,
        routing: state.drop_regions.borrow().1,
        mode: ui.get_mode_i(),
        tab: ui.get_tab(),
        kind: ui.get_kind(),
        decoy_kind: ui.get_decoy_kind(),
    }
}
#[cfg(target_os = "linux")]
fn dispatch_batch(ui: &Main, state: &Rc<RefCell<State>>, batch: wayland::Batch) {
    let current = drop_context(ui, &state.borrow());
    if current == batch.context {
        dispatch_drop(
            ui,
            &mut state.borrow_mut(),
            batch.paths,
            Some(batch.position),
        );
    }
}
#[cfg(all(test, target_os = "linux"))]
pub(super) fn check_stale_drop(ui: &Main) {
    let state = Rc::new(RefCell::new(State {
        load_epoch: 2,
        ..Default::default()
    }));
    let called = Rc::new(std::cell::Cell::new(false));
    let observed = called.clone();
    ui.on_browser_drop(move |_| observed.set(true));
    ui.set_workspace(0);
    dispatch_batch(
        ui,
        &state,
        wayland::Batch {
            position: (0., 0.),
            context: wayland::Context {
                workspace: 2,
                epoch: 1,
                ..Default::default()
            },
            paths: vec!["/tmp/private-carrier.jpg".into()],
        },
    );
    assert!(!called.get());
    ui.set_workspace(2);
    dispatch_batch(
        ui,
        &state,
        wayland::Batch {
            position: (0., 0.),
            context: wayland::Context {
                workspace: 2,
                epoch: 1,
                ..Default::default()
            },
            paths: vec!["/tmp/private-carrier.jpg".into()],
        },
    );
    assert!(state.borrow().pending.is_empty());
    ui.set_workspace(0);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn drop_targets_respect_both_field_and_viewport_bounds() {
        let mut regions = Regions::default();
        regions.0[1] = [0., 20., 100., 100.];
        regions.0[4] = [0., 20., 100., 70.];
        regions.0[2] = [110., 20., 100., 40.];
        regions.0[3] = [110., 70., 100., 40.];
        regions.0[5] = [110., 20., 100., 80.];
        assert_eq!(regions.target((10., 30.)), Some(1));
        assert_eq!(regions.target((120., 30.)), Some(2));
        assert_eq!(regions.target((120., 80.)), Some(3));
        assert_eq!(regions.target((120., 105.)), None);
        assert_eq!(regions.target((10., 100.)), None);
        assert_eq!(regions.target((105., 30.)), None);
    }
}
