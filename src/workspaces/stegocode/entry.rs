//! Entry is a UI concealment gesture, not password authentication or binary concealment.
use super::*;
pub(super) fn wire(ui: &Main, state: &Rc<RefCell<State>>) {
    let (weak, state) = (ui.as_weak(), state.clone());
    let entering = state.clone();
    ui.on_enter_private(move || {
        let Some(ui) = weak.upgrade() else { return };
        if ui.get_memory_preparing() {
            return;
        }
        let mut state = entering.borrow_mut();
        enter(
            &ui,
            &mut state,
            crate::security::memory::check_work(stego_core::WorkFactor::default().memory_kib()),
        );
    });
    let (weak, closing) = (ui.as_weak(), state.clone());
    ui.on_close_private(move || {
        if let Some(ui) = weak.upgrade() {
            request_leave(&ui, &mut closing.borrow_mut(), Target::Viewer);
        }
    });
    let (weak, choosing) = (ui.as_weak(), state.clone());
    ui.on_leave_choice(move |choice| {
        let Some(ui) = weak.upgrade() else { return };
        let mut state = choosing.borrow_mut();
        let Some(target) = state.leave_prompt.take() else {
            return;
        };
        match choice {
            1 => discard(&ui, &mut state, target),
            2 if !ui.get_busy() => {
                state.leave_after_save = Some(target);
                drop(state);
                ui.invoke_save();
            }
            _ => {}
        }
    });
    let (weak, clearing) = (ui.as_weak(), state.clone());
    ui.on_clear_private(move || {
        let Some(ui) = weak.upgrade() else { return };
        if ui.get_busy() {
            return;
        }
        clear(&ui, &mut clearing.borrow_mut());
        ui.set_workspace(0);
        ui.invoke_enter_private();
    });
}
/// Admission runs before allocating or opening private input fields.
pub(super) fn enter(ui: &Main, state: &mut State, memory_check: Result<(), String>) {
    if ui.get_workspace() == 2 {
        return;
    }
    if ui.get_memory_prompt_visible() {
        ui.invoke_hide_memory_preparation();
        return;
    }
    if !state.worker_ready || state.protection.is_some() {
        ui.set_browser_status(
            "Protected operation unavailable; startup checks have not passed.".into(),
        );
        return;
    }
    if let Err(error) = memory_check {
        ui.set_full_photo(false);
        ui.window().set_fullscreen(false);
        ui.set_memory_limits(crate::security::memory::limits_text().into());
        if !ui.get_memory_preparing() {
            ui.set_memory_result(error.into());
        }
        ui.invoke_show_memory_preparation();
        return;
    }
    match Fields::new() {
        Ok(fields) => {
            state.fields = Some(fields);
            ui.set_full_photo(false);
            ui.window().set_fullscreen(false);
            ui.set_workspace(2);
            ui.set_toast("Add carrier photos to begin".into());
            show_protection(ui, state);
        }
        Err(error) => ui.set_browser_status(error.into()),
    }
}

pub(super) fn clear(ui: &Main, state: &mut State) {
    ui.set_active_record(-1);
    ui.invoke_hide_operation_error();
    ui.invoke_hide_memory_preparation();
    ui.invoke_hide_leave_prompt();
    state.saved_generation = None;
    state.running_generation = None;
    state.leave_prompt = None;
    state.leave_after_save = None;
    state.leave_after_stop = None;
    ui.invoke_close_generator();
    passwords::hide_passwords(ui, state);
    state.fields = None;
    state.load_epoch = state.load_epoch.wrapping_add(1);
    ui.set_session_epoch(ui.get_session_epoch().wrapping_add(1));
    state.photos.clear();
    state.pending.clear();
    state.payload = None;
    state.decoy_file = None;
    state.answer = None;
    state.asked = None;
    state.report = None;
    state.pending_output = None;
    state.output = None;
    state.capacity = None;
    state.outer_capacity = None;
    ui.set_capacity_note("".into());
    ui.set_output_label("Save to…".into());
    presentation::show_capacity(ui, state);
    state.fit_due = None;
    state.fit_generation += 1;
    state
        .fit_clock
        .store(state.fit_generation, std::sync::atomic::Ordering::Relaxed);
    state.close_pending = false;
    ui.set_pw_dots("".into());
    ui.set_decoy_pw_dots("".into());
    ui.set_msg_shown("".into());
    ui.set_message_text("".into());
    ui.set_decoy_text("".into());
    ui.set_spread(1);
    ui.set_threshold(2);
    ui.set_message_lines(ModelRc::new(VecModel::default()));
    ui.set_decoy_lines(ModelRc::new(VecModel::default()));
    ui.set_generated_lines(ModelRc::new(VecModel::default()));
    ui.set_decoy_shown("".into());
    ui.set_payload_label("Choose a file".into());
    ui.set_decoy_label("Choose a decoy file".into());
    ui.set_preview(Image::default());
    ui.set_preview_caption("".into());
    ui.set_selected(-1);
    ui.set_photo_cells(ModelRc::new(VecModel::default()));
    ui.set_job_cells(ModelRc::new(VecModel::default()));
    ui.set_toast("".into());
    ui.set_fit_text("Type the secret text".into());
    show_rows(ui, state);
    show_protection(ui, state);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Target {
    Viewer,
    Application,
}

pub(super) fn unsaved(state: &State) -> bool {
    let populated = !state.photos.is_empty()
        || state.payload.is_some()
        || state.decoy_file.is_some()
        || state.fields.as_ref().is_some_and(|f| {
            [PASSWORD, TEXT, DECOY_PASSWORD, DECOY_TEXT]
                .into_iter()
                .any(|i| f.len(i) > 0)
        });
    !state.pending.is_empty() || populated && state.saved_generation != Some(state.fit_generation)
}
pub(super) fn request_leave(ui: &Main, state: &mut State, target: Target) {
    if state.leave_prompt.is_some() {
        return;
    }
    if ui.get_workspace() == 2 && (ui.get_busy() || unsaved(state)) {
        state.leave_prompt = Some(target);
        ui.invoke_close_generator();
        ui.invoke_show_leave_prompt();
    } else {
        finish(ui, state, target);
    }
}
fn finish(ui: &Main, state: &mut State, target: Target) {
    clear(ui, state);
    ui.set_workspace(0);
    if target == Target::Application
        && let Err(error) = ui.hide()
    {
        ui.set_browser_status(format!("Could not close window: {error}").into());
    }
}
fn discard(ui: &Main, state: &mut State, target: Target) {
    if ui.get_busy() {
        state.leave_after_stop = Some(target);
        let stopping = state.cancellation.as_ref().is_some_and(|c| c.request());
        ui.set_toast(
            if stopping {
                "Stopping before leaving…"
            } else {
                "Waiting for output publication before leaving…"
            }
            .into(),
        );
    } else {
        finish(ui, state, target);
    }
}
pub(super) fn after_operation(
    ui: &Main,
    state: &mut State,
    succeeded: bool,
    terminated: bool,
) -> bool {
    let discard = state.leave_after_stop.take();
    let save = state.leave_after_save.take();
    if !terminated {
        return false;
    }
    let target = discard.or(save.filter(|_| {
        succeeded
            && state.pending.is_empty()
            && state.saved_generation == Some(state.fit_generation)
    }));
    if let Some(target) = target {
        finish(ui, state, target);
        true
    } else {
        false
    }
}
