//! Deterministic GUI-state regressions; no native window or private input is needed.
use super::*;
use slint::platform::{
    Platform, WindowAdapter,
    software_renderer::{MinimalSoftwareWindow, RepaintBufferType},
};

struct TestPlatform(Rc<MinimalSoftwareWindow>, Rc<RefCell<String>>);
impl Platform for TestPlatform {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        Ok(self.0.clone())
    }
    fn clipboard_text(&self, clipboard: slint::platform::Clipboard) -> Option<String> {
        matches!(clipboard, slint::platform::Clipboard::DefaultClipboard)
            .then(|| self.1.borrow().clone())
    }
    fn set_clipboard_text(&self, text: &str, clipboard: slint::platform::Clipboard) {
        assert!(matches!(
            clipboard,
            slint::platform::Clipboard::DefaultClipboard
        ));
        *self.1.borrow_mut() = text.into();
    }
}
fn photo(n: u8) -> Photo {
    Photo {
        path: PathBuf::from(format!("public-{n}.jpg")),
        facts: Facts {
            ok: true,
            ..Default::default()
        },
        preview: Image::default(),
        thumb: Image::default(),
        hash: [n; 32],
        bytes: Arc::new(Vec::new()),
        room: None,
    }
}
fn fit() -> sizing::Estimate {
    sizing::Estimate {
        fit: stego_core::Fit {
            secret: stego_core::Room {
                needed: 3,
                recommended: 100,
                maximum: 200,
                limiting: None,
            },
            decoy: None,
            may_lose: 0,
        },
        rooms: vec![Some(100)],
        used: 3,
        complete: true,
        known: true,
        outer_used: 0,
    }
}
#[test]
fn asynchronous_results_and_destination_keep_the_current_state()
-> Result<(), Box<dyn std::error::Error>> {
    let clipboard = Rc::new(RefCell::new(String::new()));
    slint::platform::set_platform(Box::new(TestPlatform(
        MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer),
        Rc::clone(&clipboard),
    )))?;
    let ui = Main::new()?;
    assert_eq!(ui.get_capacity_unit(), 2);
    ui.set_capacity_unit(1);
    assert_eq!(ui.get_workspace(), 0);
    viewer::check_immediate_preview(&ui);
    #[cfg(target_os = "linux")]
    desktop::check_stale_drop(&ui);
    for (i, model) in CostModel::ALL.into_iter().enumerate() {
        ui.set_model_i(i as i32);
        assert_eq!(settings_of(&ui, 1).cost_model, model);
    }
    ui.set_model_i(0);
    passwords::check_editing(&ui, &clipboard)?;
    editor::check_editing(&ui, &clipboard)?;
    let layout_output = std::env::var_os("PHOTOVIEW_LAYOUT_OUTPUT").map(PathBuf::from);
    layout_check::check(&ui, layout_output.as_deref())?;
    for role in [PICK_OUTPUT, 8] {
        let mut state = State {
            pending_output: Some((2, 0)),
            ..Default::default()
        };
        handle_event(
            &ui,
            &mut state,
            tasks::Event::Picked(
                role,
                ui.get_session_epoch(),
                Err("Synthetic chooser failure".into()),
            ),
        );
        assert!(state.pending_output.is_none());
    }
    for count in [1, 2] {
        let mut destination = State {
            photos: (0..count).map(photo).collect(),
            output: Some((2, "/public/out.jpg".into())),
            output_is_file: count != 1,
            ..Default::default()
        };
        refresh(&ui, &mut destination, false);
        assert!(destination.output.is_none());
    }
    let mut switching = State {
        photos: vec![photo(1)],
        pending: vec![PathBuf::from("public-late.jpg")],
        ..Default::default()
    };
    ui.set_tab(0);
    let old_epoch = switching.load_epoch;
    presentation::switch_tab(&ui, &mut switching, 1);
    assert!(switching.photos.is_empty());
    assert!(switching.pending.is_empty());
    assert_eq!(ui.get_photo_count(), 0);
    assert_eq!(ui.get_selected(), -1);
    assert_ne!(old_epoch, switching.load_epoch);
    switching.photos.push(photo(2));
    presentation::switch_tab(&ui, &mut switching, 0);
    assert!(switching.photos.is_empty());
    let mut capacity_state = State {
        capacity: Some((800, 4096)),
        ..Default::default()
    };
    ui.set_tab(0);
    presentation::show_capacity(&ui, &capacity_state);
    assert!(ui.get_secret_overflow());
    capacity_state.capacity = Some((5000, 4096));
    presentation::show_capacity(&ui, &capacity_state);
    assert!(!ui.get_secret_overflow());
    for reversed in [false, true] {
        let mut state = State {
            photos: vec![photo(1)],
            fit_generation: 9,
            ..Default::default()
        };
        let mut answers = vec![
            Tell::Fit(8, Err("Stale result".into())),
            Tell::Fit(9, Ok(fit())),
        ];
        if reversed {
            answers.reverse();
        }
        handle_answers(&ui, &mut state, answers);
        assert!(ui.get_fits());
        assert!(ui.get_fit_text().contains("Fits at selected rate"));
        assert_eq!(state.photos[0].room, Some(100));
    }
    // Merely selecting a photo and receiving its passport must not dirty saved inputs.
    ui.set_selected(0);
    let settings = settings_of(&ui, 1);
    let mut saved = State {
        photos: vec![photo(1)],
        fit_generation: 9,
        saved_generation: Some(9),
        capacity: Some((100, 3)),
        asked: Some((0, settings)),
        ..Default::default()
    };
    saved.photos[0].room = Some(100);
    handle_answers(
        &ui,
        &mut saved,
        vec![Tell::Answer(0, settings, [1; 32], Answer::default())],
    );
    assert_eq!(saved.fit_generation, 9);
    assert_eq!(saved.capacity, Some((100, 3)));
    assert!(!entry::unsaved(&saved));
    // Empty payload capacity is visible but never authorizes writing an empty record.
    let mut empty = fit();
    empty.used = 0;
    empty.complete = false;
    let mut empty_state = State::default();
    sizing::show(&ui, &mut empty_state, Ok(empty));
    assert!(!ui.get_fits());
    assert_eq!(ui.get_capacity_total(), "100 B");
    assert_eq!(ui.get_capacity_used(), "0 B");
    let mut missing = fit();
    missing.complete = false;
    missing.known = false;
    missing.rooms = vec![None];
    empty_state.photos = vec![photo(1)];
    sizing::show(&ui, &mut empty_state, Ok(missing));
    assert_eq!(ui.get_capacity_total(), "—");
    assert!(empty_state.photos[0].room.is_none());
    assert!(ui.get_capacity_note().contains("Enter the decoy"));
    sizing::show(&ui, &mut empty_state, Err("Refused public fixture".into()));
    assert_eq!(ui.get_capacity_total(), "—");
    assert!(ui.get_capacity_note().contains("Refused public fixture"));
    let mut paired = fit();
    paired.fit.decoy = Some(stego_core::Room {
        needed: 20,
        recommended: 80,
        maximum: 100,
        limiting: None,
    });
    paired.outer_used = 20;
    sizing::show(&ui, &mut empty_state, Ok(paired));
    assert_eq!(ui.get_capacity_total(), "100 B");
    assert_eq!(ui.get_outer_capacity_total(), "80 B");
    assert_eq!(ui.get_outer_capacity_used(), "20 B");
    assert_eq!(ui.get_outer_capacity_free(), "60 B");
    ui.set_capacity_unit(0);
    presentation::show_capacity(&ui, &empty_state);
    assert_eq!(ui.get_outer_capacity_total(), "640 bit");
    ui.set_capacity_unit(1);
    sizing::schedule(&ui, &mut empty_state);
    assert_eq!(ui.get_outer_capacity_total(), "—");
    assert!(empty_state.photos[0].room.is_none());
    let state = Rc::new(RefCell::new(State {
        photos: vec![photo(1)],
        ..Default::default()
    }));
    wire_settings(&ui, &state);
    ui.set_tab(1);
    ui.invoke_settings_changed();
    state.borrow_mut().fit_due = Some(std::time::Instant::now() - Duration::from_secs(1));
    sizing::poll(&ui, &mut state.borrow_mut());
    assert!(state.borrow().fit_due.is_none());
    ui.set_tab(0);
    ui.invoke_settings_changed();
    assert!(state.borrow().fit_due.is_some());
    {
        let mut state = state.borrow_mut();
        state.pending_output = Some((2, state.fit_generation));
        state.fit_generation += 1;
        assert!(actions::accept_output(&ui, &mut state).is_err());
        state.pending_output = Some((2, state.fit_generation));
        ui.set_tab(1);
        assert!(actions::accept_output(&ui, &mut state).is_err());
        state.pending_output = Some((3, state.fit_generation));
        assert!(actions::accept_output(&ui, &mut state).is_ok());
        assert!(actions::accept_output(&ui, &mut state).is_err());
        drop(state);
    }
    ui.set_pim_i(17);
    ui.set_level(3);
    ui.set_decoy_pim(23);
    ui.set_decoy_level(6);
    let job = actions::job_of(&ui, &state.borrow(), 4);
    assert_eq!((job.pim.as_str(), job.memory), ("17", 3));
    assert_eq!((job.decoy_pim.as_str(), job.decoy_memory), ("23", 6));
    ui.set_tab(0);
    ui.set_spread(0);
    ui.set_threshold(5);
    ui.set_selected(4);
    let state = Rc::new(RefCell::new(State {
        photos: (0..5).map(photo).collect(),
        ..Default::default()
    }));
    let (send, _receive) = mpsc::channel();
    wire_photos(&ui, &state, &send);
    ui.invoke_remove_selected();
    assert_eq!(state.borrow().photos.len(), 5);
    assert_eq!(ui.get_threshold(), 5);
    assert!(ui.get_toast().contains("Lower k"));
    ui.set_threshold(4);
    ui.invoke_remove_selected();
    assert_eq!(state.borrow().photos.len(), 4);
    ui.set_threshold(5);
    assert!(sizing::check_threshold(&settings_of(&ui, 4), 4).is_err());
    ui.set_threshold(2);
    assert!(sizing::check_threshold(&settings_of(&ui, 17), 17).is_err());
    assert!(sizing::check_threshold(&settings_of(&ui, 2), 2).is_ok());
    // Late file-dialog results and carrier loads must not repopulate a closed session.
    ui.set_workspace(2);
    let mut closing = State {
        photos: vec![photo(7)],
        pending: vec!["public-7.jpg".into()],
        ..Default::default()
    };
    let old_epoch = ui.get_session_epoch();
    ui.set_msg_shown("Public test text".into());
    entry::clear(&ui, &mut closing);
    assert!(closing.photos.is_empty());
    assert!(closing.fields.is_none());
    assert!(ui.get_msg_shown().is_empty());
    assert_eq!(ui.get_photo_count(), 0);
    handle_event(
        &ui,
        &mut closing,
        tasks::Event::Picked(PICK_PHOTOS, old_epoch, Ok(vec!["public-7.jpg".into()])),
    );
    assert!(closing.pending.is_empty());
    closing.pending.push("public-7.jpg".into());
    let old_load = closing.load_epoch.wrapping_sub(1);
    handle_answers(
        &ui,
        &mut closing,
        vec![Tell::Failed(
            old_load,
            "public-7.jpg".into(),
            "stale failure".into(),
        )],
    );
    assert_eq!(closing.pending.len(), 1);
    assert!(!ui.get_toast().contains("stale failure"));
    assert!(job.strict);
    // Cancellation must not hide an unconfirmed worker termination.
    for close_pending in [false, true] {
        let cancellation = Arc::new(tasks::Cancellation::default());
        assert!(cancellation.request());
        let mut cancelling = State {
            close_pending,
            cancellation: Some(cancellation),
            ..Default::default()
        };
        ui.set_workspace(2);
        handle_event(
            &ui,
            &mut cancelling,
            tasks::Event::Finished(Err(crate::jobs::WORKER_END_ERROR.into())),
        );
        if close_pending {
            assert_eq!(ui.get_workspace(), 0);
            assert!(ui.get_operation_error().is_empty());
            assert_eq!(ui.get_browser_status(), crate::jobs::WORKER_END_ERROR);
        } else {
            assert!(ui.get_toast().contains("did not confirm termination"));
        }
    }

    // Entry checks memory before opening any secret fields; closing the prompt preserves the viewer.
    let mut admission = State::default();
    handle_event(&ui, &mut admission, tasks::Event::Ready(Ok(())));
    assert!(admission.worker_ready);
    assert!(admission.fields.is_none());
    ui.show()?;
    ui.set_workspace(0);
    entry::enter(
        &ui,
        &mut admission,
        Err("Synthetic low memlock limit".into()),
    );
    assert_eq!(ui.get_workspace(), 0);
    assert!(ui.get_memory_prompt_visible());
    assert!(admission.fields.is_none());
    // Send real toolkit key events while the popup's memory input holds focus.
    use slint::platform::{Key, WindowEvent};
    for event in [
        WindowEvent::KeyPressed {
            text: Key::Control.into(),
        },
        WindowEvent::KeyPressed {
            text: Key::F5.into(),
        },
        WindowEvent::KeyReleased {
            text: Key::F5.into(),
        },
        WindowEvent::KeyReleased {
            text: Key::Control.into(),
        },
    ] {
        ui.window().dispatch_event(event);
    }
    assert!(!ui.get_memory_prompt_visible());
    assert!(admission.fields.is_none());
    assert!(!ui.get_memory_preparing());
    // With adequate limits, normal entry still creates protected fields.
    entry::enter(&ui, &mut admission, Ok(()));
    assert_eq!(ui.get_workspace(), 2);
    assert!(admission.fields.is_some());
    assert!(!ui.get_memory_prompt_visible());
    entry::clear(&ui, &mut admission);
    ui.set_workspace(0);
    admission.protection = Some("Synthetic unavailable protection".into());
    entry::enter(
        &ui,
        &mut admission,
        Err("Synthetic low memlock limit".into()),
    );
    assert!(!ui.get_memory_prompt_visible());
    assert!(admission.fields.is_none());

    // Leaving never drops unsaved private state without a choice; failed saving stays open.
    let leaving = Rc::new(RefCell::new(State {
        photos: vec![photo(1)],
        fit_generation: 19,
        ..Default::default()
    }));
    entry::wire(&ui, &leaving);
    let (events, _events_rx) = mpsc::channel();
    wire_jobs(&ui, &leaving, &events);
    ui.set_workspace(2);
    ui.invoke_close_private();
    assert!(ui.get_leave_prompt_visible());
    assert_eq!(ui.get_workspace(), 2);
    ui.invoke_hide_leave_prompt();
    ui.invoke_leave_choice(0);
    assert_eq!(ui.get_workspace(), 2);
    assert_eq!(leaving.borrow().photos.len(), 1);
    ui.invoke_close_private();
    ui.invoke_hide_leave_prompt();
    ui.invoke_leave_choice(2); // startup not ready: no successful save, no exit
    assert_eq!(ui.get_workspace(), 2);
    assert!(leaving.borrow().leave_after_save.is_none());
    ui.invoke_close_private();
    ui.invoke_hide_leave_prompt();
    ui.invoke_leave_choice(1);
    assert_eq!(ui.get_workspace(), 0);
    assert!(leaving.borrow().photos.is_empty());
    for success in [false, true] {
        let mut state = State {
            photos: vec![photo(1)],
            fit_generation: 20,
            running_generation: Some(20),
            leave_after_save: Some(entry::Target::Viewer),
            ..Default::default()
        };
        ui.set_workspace(2);
        let result = if success {
            Ok(tasks::Completion {
                report: "Saved fixture".into(),
                published: true,
            })
        } else {
            Err("Public test refusal".into())
        };
        handle_event(&ui, &mut state, tasks::Event::Finished(result));
        assert_eq!(ui.get_workspace(), if success { 0 } else { 2 });
        assert!(state.leave_after_save.is_none());
    }
    let mut cancelled = State {
        pending_output: Some((2, 1)),
        leave_after_save: Some(entry::Target::Viewer),
        ..Default::default()
    };
    ui.set_workspace(2);
    handle_event(
        &ui,
        &mut cancelled,
        tasks::Event::Picked(PICK_OUTPUT, ui.get_session_epoch(), Ok(Vec::new())),
    );
    assert!(cancelled.leave_after_save.is_none());
    assert_eq!(ui.get_workspace(), 2);

    // A diagnostic result is not a successful save. Pending/new inputs also keep the session.
    for (published, pending, changed) in [
        (false, false, false),
        (true, true, false),
        (true, false, true),
    ] {
        let mut state = State {
            photos: vec![photo(1)],
            fit_generation: if changed { 31 } else { 30 },
            running_generation: Some(30),
            leave_after_save: Some(entry::Target::Viewer),
            pending: if pending {
                vec!["public-loading.jpg".into()]
            } else {
                Vec::new()
            },
            ..Default::default()
        };
        ui.set_workspace(2);
        handle_event(
            &ui,
            &mut state,
            tasks::Event::Finished(Ok(tasks::Completion {
                report: "No record or incomplete set".into(),
                published,
            })),
        );
        assert_eq!(ui.get_workspace(), 2);
        assert!(entry::unsaved(&state));
    }
    // Refusal to confirm worker termination also refuses a pending discard-and-leave.
    let mut refused = State {
        photos: vec![photo(1)],
        leave_after_stop: Some(entry::Target::Viewer),
        ..Default::default()
    };
    ui.set_workspace(2);
    handle_event(
        &ui,
        &mut refused,
        tasks::Event::Finished(Err(crate::jobs::WORKER_END_ERROR.into())),
    );
    assert_eq!(ui.get_workspace(), 2);
    assert_eq!(refused.photos.len(), 1);

    Ok(())
}
