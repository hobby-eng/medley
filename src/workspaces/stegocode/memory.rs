//! Replace the current window only after protected startup has been confirmed.
use super::*;
enum Event {
    Ready,
    Finished(Result<(), String>),
}

pub(super) fn wire(ui: &Main, state: &Rc<RefCell<State>>) -> Timer {
    ui.set_memory_limits(crate::security::memory::limits_text().into());
    let (sent, received) = mpsc::channel();
    let (weak, preparing) = (ui.as_weak(), state.clone());
    ui.on_prepare_memory(move |mib| {
        let Some(ui) = weak.upgrade() else { return };
        if ui.get_memory_preparing() || ui.get_busy() { return; }
        if entry::unsaved(&preparing.borrow()) || ui.get_workspace() == 1 {
            ui.set_memory_result("Save or clear the current work before restarting with a new memory limit.".into());
            return;
        }
        let Ok(mib) = u64::try_from(mib) else { return };
        let sent = sent.clone();
        match std::thread::Builder::new().name("memory-launch".into()).spawn(move || {
            let ready = sent.clone();
            let result = crate::security::memory::launch(mib, move || { let _ = ready.send(Event::Ready); });
            let _ = sent.send(Event::Finished(result));
        }) {
            Ok(_) => {
                ui.set_memory_preparing(true);
                ui.set_memory_result("Authorizing and checking the protected window. This window closes only after StegoCode is ready.".into());
            }
            Err(_) => ui.set_memory_result("Cannot start memory preparation.".into()),
        }
    });
    let (weak, closing) = (ui.as_weak(), state.clone());
    let timer = Timer::default();
    timer.start(TimerMode::Repeated, Duration::from_millis(50), move || {
        let Some(ui) = weak.upgrade() else { return };
        for event in received.try_iter() {
            match event {
                Event::Ready => {
                    ui.set_memory_preparing(false);
                    ui.invoke_hide_memory_preparation();
                    entry::request_leave(
                        &ui,
                        &mut closing.borrow_mut(),
                        entry::Target::Application,
                    );
                }
                Event::Finished(result) => {
                    ui.set_memory_preparing(false);
                    if let Err(error) = result {
                        ui.set_memory_result(error.into());
                    }
                }
            }
        }
    });
    timer
}
