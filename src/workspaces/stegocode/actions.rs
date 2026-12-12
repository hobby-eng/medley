//! UI requests and explicit file destinations.

use super::*;

pub(super) fn operation(ui: &Main) -> u8 {
    if ui.get_tab() == 0 {
        2
    } else if ui.get_read_behind() {
        4
    } else {
        3
    }
}

pub(super) fn wire_jobs(
    ui: &Main,
    state: &Rc<RefCell<State>>,
    events: &mpsc::Sender<tasks::Event>,
) {
    for role in [2, 3] {
        let weak = ui.as_weak();
        let picked = events.clone();
        let callback = move || {
            if let Some(ui) = weak.upgrade()
                && !ui.get_busy()
            {
                choose(&ui, &picked, role, 2);
            }
        };
        if role == 2 {
            ui.on_pick_payload(callback);
        } else {
            ui.on_pick_decoy(callback);
        }
    }
    let weak = ui.as_weak();
    let changed = Rc::clone(state);
    let picked = events.clone();
    let (output_ui, output_state) = (ui.as_weak(), Rc::clone(state));
    ui.on_choose_output(move || {
        let Some(ui) = output_ui.upgrade() else {
            return;
        };
        let mut state = output_state.borrow_mut();
        if ui.get_busy() || state.pending_output.is_some() {
            return;
        }
        let operation = operation(&ui);
        if choose(&ui, &picked, 8, i32::from(operation)) {
            state.pending_output = Some((operation, state.fit_generation));
        }
    });
    let events = events.clone();
    ui.on_save(move || {
        let Some(ui) = weak.upgrade() else { return };
        let mut state = changed.borrow_mut();
        if state.pending_output.is_some() {
            state.leave_after_save = None;
            ui.set_toast("Finish the open output chooser first.".into());
            return;
        }
        if let Err(error) = ready_to_run(&ui, &state) {
            state.leave_after_save = None;
            ui.invoke_show_operation_error(error.clone().into());
            ui.set_toast(error.into());
            return;
        }
        let operation = operation(&ui);
        if let Some((selected_operation, output)) = state.output.clone()
            && selected_operation == operation
        {
            if let Err(error) = start_job(&ui, &mut state, output) {
                state.leave_after_save = None;
                ui.invoke_show_operation_error(error.clone().into());
                ui.set_toast(error.into());
            }
            return;
        }
        ui.set_toast(
            if operation == 2 {
                if ui.get_photo_count() == 1 {
                    "Save a new JPEG file"
                } else {
                    "Name a new folder for the written photos"
                }
            } else {
                "Name a new file for what is read"
            }
            .into(),
        );
        if choose(&ui, &events, PICK_OUTPUT, i32::from(operation)) {
            state.pending_output = Some((operation, state.fit_generation));
        } else {
            state.leave_after_save = None;
        }
    });
    let weak = ui.as_weak();
    let changed = Rc::clone(state);
    ui.on_stop(move || {
        if let Some(ui) = weak.upgrade()
            && let Some(cancellation) = &changed.borrow().cancellation
        {
            let text = if cancellation.request() {
                "Stopping at the core's next checkpoint…"
            } else {
                "The result is being saved; it can no longer stop"
            };
            ui.set_toast(text.into());
        }
    });
    let weak = ui.as_weak();
    let changed = Rc::clone(state);
    ui.window().on_close_requested(move || {
        if let Some(ui) = weak.upgrade() {
            entry::request_leave(&ui, &mut changed.borrow_mut(), entry::Target::Application);
            slint::CloseRequestResponse::KeepWindowShown
        } else {
            slint::CloseRequestResponse::HideWindow
        }
    });
}

fn ready_to_run(ui: &Main, state: &State) -> Result<(), String> {
    if !state.worker_ready || state.requests.is_none() {
        return Err("The core's worker is not ready yet".into());
    }
    if ui.get_busy() {
        return Err("A job is running".into());
    }
    if !state.pending.is_empty() {
        return Err("Wait until the selected photos finish loading.".into());
    }
    if state.photos.is_empty() {
        return Err("Add photos first".into());
    }
    if ui.get_tab() == 0 {
        sizing::check_threshold(&settings_of(ui, state.photos.len()), state.photos.len())?;
        if ui.get_kind() == 1 && state.payload.is_none() {
            return Err("Choose the secret file first.".into());
        }
        if ui.get_mode_i() != 0 && ui.get_decoy_kind() == 1 && state.decoy_file.is_none() {
            return Err("Choose the decoy file first.".into());
        }
    }
    Ok(())
}

pub(super) fn accept_output(ui: &Main, state: &mut State) -> Result<(), String> {
    let current = (operation(ui), state.fit_generation);
    if state.pending_output.take() == Some(current) {
        Ok(())
    } else {
        Err(
            "Choices changed while the output chooser was open. Choose the destination again."
                .into(),
        )
    }
}

pub(super) fn job_of(ui: &Main, state: &State, operation: u8) -> Job {
    let settings = settings_of(ui, state.photos.len());
    let (pim, level) = work_of(ui);
    let to_u8 = |level: u32| u8::try_from(level).unwrap_or_default();
    let place = |all: &[_], value| usize::try_from(index(all, &value)).unwrap_or_default();
    Job {
        operation,
        strict: true,
        tuning: settings.tuning.to_string(),
        mode: place(&Mode::ALL, settings.mode),
        cost: usize::try_from(index(&CostModel::ALL, &settings.cost_model)).unwrap_or_default(),
        site: usize::try_from(index(&SiteRule::ALL, &settings.site_rule)).unwrap_or_default(),
        length: usize::try_from(index(&Length::ALL, &settings.length)).unwrap_or_default(),
        rate: format!("{:.3}", f64::from(settings.rate.thousandths()) / 1000.0),
        threshold: settings
            .needed
            .map_or_else(String::new, |needed| needed.to_string()),
        pim: pim.to_string(),
        decoy_pim: ui.get_decoy_pim().clamp(0, 1023).to_string(),
        memory: to_u8(level),
        decoy_memory: ui.get_decoy_level().clamp(0, 29) as u8,
        payload_kind: u8::from(ui.get_kind() == 1),
        decoy_kind: u8::from(ui.get_decoy_kind() == 1),
        use_decoy: settings.mode != Mode::Standard,
        ..Job::default()
    }
}

/// Which fields a job takes: password, text, decoy password, decoy text.
fn fields_for(job: &Job) -> [bool; 4] {
    match job.operation {
        2 => [
            true,
            job.payload_kind == 0,
            job.use_decoy,
            job.use_decoy && job.decoy_kind == 0,
        ],
        4 => [true, false, true, false],
        _ => [true, false, false, false],
    }
}

fn active_memory_kib(job: &Job) -> Result<u32, String> {
    let main = stego_core::WorkFactor::new(0, u32::from(job.memory)).map_err(|e| e.to_string())?;
    let second = if fields_for(job)[2] {
        stego_core::WorkFactor::new(0, u32::from(job.decoy_memory))
            .map_err(|e| e.to_string())?
            .memory_kib()
    } else {
        0
    };
    Ok(main.memory_kib().max(second))
}

pub(super) fn start_job(ui: &Main, state: &mut State, output: PathBuf) -> Result<(), String> {
    ready_to_run(ui, state)?;
    ui.invoke_close_generator();
    passwords::hide_passwords(ui, state);
    let operation = operation(ui);
    let job = job_of(ui, state, operation);
    crate::security::memory::check_work(active_memory_kib(&job)?)?;
    let active = fields_for(&job);
    let fields = state
        .fields
        .as_mut()
        .ok_or_else(|| "The secret fields are closed".to_owned())?;
    // Hiding keeps the text for another try; reading takes the password out of the window.
    let secrets = if operation == 2 {
        fields.snapshot(active)?
    } else {
        let taken = fields.take(active)?;
        show_fields(ui, fields);
        taken
    };
    let request = tasks::Request {
        job,
        sources: files::Sources {
            covers: state
                .photos
                .iter()
                .map(|photo| photo.path.clone())
                .collect(),
            payload: if operation == 2 && ui.get_kind() == 1 {
                state.payload.clone()
            } else {
                None
            },
            decoy: if operation == 2 && ui.get_decoy_kind() == 1 {
                state.decoy_file.clone()
            } else {
                None
            },
            cover_hashes: state.photos.iter().map(|photo| photo.hash).collect(),
            output: Some(output),
            ..files::Sources::default()
        },
        secrets,
        cancellation: Arc::new(tasks::Cancellation::default()),
    };
    let cancellation = Arc::clone(&request.cancellation);
    state
        .requests
        .as_ref()
        .ok_or_else(|| "The job thread closed".to_owned())?
        .send(request)
        .map_err(|_| "The job thread closed".to_owned())?;
    state.cancellation = Some(cancellation);
    state.running_generation = Some(state.fit_generation);
    state.progress.start();
    state.progress.refresh(ui);
    ui.set_busy(true);
    ui.set_toast("Working in the core's isolated worker…".into());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recovery_ignores_an_inactive_decoy_memory_level() {
        let mut job = Job {
            operation: 3,
            use_decoy: true,
            memory: 0,
            decoy_memory: 29,
            ..Default::default()
        };
        assert_eq!(active_memory_kib(&job).unwrap(), 128 * 1024);
        job.operation = 4;
        assert_eq!(
            active_memory_kib(&job).unwrap(),
            stego_core::WorkFactor::new(0, 29).unwrap().memory_kib()
        );
        job.operation = 2;
        assert!(active_memory_kib(&job).unwrap() > 128 * 1024);
        job.use_decoy = false;
        assert_eq!(active_memory_kib(&job).unwrap(), 128 * 1024);
    }
    #[test]
    fn nested_recovery_keeps_both_passwords() {
        assert_eq!(
            fields_for(&Job {
                operation: 4,
                ..Default::default()
            }),
            [true, false, true, false]
        );
    }
    #[test]
    fn file_jobs_do_not_copy_hidden_text_fields() {
        let job = Job {
            operation: 2,
            use_decoy: true,
            payload_kind: 1,
            decoy_kind: 1,
            ..Default::default()
        };
        assert_eq!(fields_for(&job), [true, false, true, false]);
    }
}
