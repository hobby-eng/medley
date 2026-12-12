//! Verify the file-drop adapter binds on the real compositor without switching to X11.
#[cfg(target_os = "linux")]
#[path = "../src/workspaces/stegocode/desktop/wayland.rs"]
mod wayland;
#[cfg(target_os = "linux")]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use slint::{ComponentHandle, Timer, TimerMode, winit_030::WinitWindowAccessor};
    use std::{
        cell::RefCell,
        rc::Rc,
        time::{Duration, Instant},
    };
    slint::slint! { #[edition = "1.19"] export component Probe inherits Window { width: 360px; height: 140px; title: "Medley file-drop check"; Text { text: "Checking Wayland file-drop connection"; } } }
    slint::BackendSelector::new()
        .backend_name("winit".into())
        .renderer_name("software".into())
        .select()?;
    let ui = Probe::new()?;
    ui.show()?;
    let outcome = Rc::new(RefCell::new(None));
    let result = outcome.clone();
    let weak = ui.as_weak();
    let mut receiver = None;
    let owner = wayland::display_owner()?;
    let context = wayland::Context {
        workspace: 0,
        epoch: 0,
        ..Default::default()
    };
    let started = Instant::now();
    let timer = Timer::default();
    timer.start(TimerMode::Repeated, Duration::from_millis(20), move || {
        let Some(ui) = weak.upgrade() else {
            return;
        };
        let attempt = (|| -> Result<bool, String> {
            if receiver.is_none() {
                let Ok(owner) = owner.try_recv() else {
                    return Ok(false);
                };
                let Some(value) = ui
                    .window()
                    .with_winit_window(|window| wayland::Receiver::new(window, owner, context))
                else {
                    return Ok(false);
                };
                receiver = value?;
                if receiver.is_none() {
                    return Err("This check requires a Wayland window.".into());
                }
            }
            let adapter = receiver.as_mut().ok_or("No receiver")?;
            if let Some(batch) = adapter.poll(context)? {
                assert_eq!(batch.context, context);
                assert!(batch.paths.len() <= 256);
                assert!(batch.position.0.is_finite() && batch.position.1.is_finite());
            }
            Ok(adapter.ready())
        })();
        let done = match attempt {
            Ok(true) => Some(Ok(())),
            Ok(false) if started.elapsed() >= Duration::from_secs(5) => Some(Err(
                "Wayland data-device initialization timed out.".to_owned(),
            )),
            Ok(false) => None,
            Err(error) => Some(Err(error)),
        };
        if let Some(done) = done {
            *result.borrow_mut() = Some(done);
            let _ = slint::quit_event_loop();
        }
    });
    ui.run()?;
    timer.stop();
    outcome.borrow_mut().take().ok_or("No result")??;
    println!("Wayland file-drop manager and seat bound on the native winit display.");
    Ok(())
}
#[cfg(not(target_os = "linux"))]
fn main() {
    println!("Wayland check applies to Linux only.");
}
