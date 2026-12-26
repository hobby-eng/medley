//! Tools → Batch actions in the real window: a menu row opens the page with its step, the photo
//! shows after its steps, fields and keys change them, a photo is skipped or gets steps of its
//! own, and the steps are there again the next time.
use super::super::{Batch, Command, Main};
use super::{Headless, Outcome, click, press, render, wait};
use slint::platform::{Key, PointerEventButton};
use slint::{ComponentHandle, Model};

fn titles(ui: &Main) -> Vec<String> {
    let steps = ui.global::<Batch>().get_steps();
    steps.iter().map(|step| step.title.into()).collect()
}

/// Waits until the photo that shows is this one after its steps.
fn shows(ui: &Main, result: &str) -> Outcome {
    wait(ui, result, |ui: &Main| {
        ui.global::<Batch>().get_result() == result
    })
    .map_err(|error| {
        let batch = ui.global::<Batch>();
        let (there, problem) = (batch.get_result(), batch.get_problem());
        format!("{error}: “{there}” shows, “{problem}”").into()
    })
}

/// The page open on three photos, in a window of 1280 × 900.
fn opened(base: &std::path::Path) -> Result<(Main, slint::Timer), Box<dyn std::error::Error>> {
    match slint::platform::set_platform(Box::new(Headless)) {
        Ok(()) | Err(slint::platform::SetPlatformError::AlreadySet) => {}
        Err(error) => return Err(error.into()),
    }
    for name in ["a", "b", "c"] {
        image::RgbImage::from_pixel(120, 80, image::Rgb([200, 60, 20]))
            .save(base.join(format!("{name}.png")))?;
    }
    let (ui, viewer) = super::wired(None, Some(slint::PhysicalSize::new(1280, 900)))?;
    ui.invoke_browser_drop(base.to_string_lossy().as_ref().into());
    wait(&ui, "the photos", |ui: &Main| {
        ui.get_browser_rows().row_count() == 3
    })?;
    Ok((ui, viewer))
}

/// The place of the setting called `label` among the step's own.
fn place(ui: &Main, label: &str) -> Result<i32, String> {
    let fields = ui.global::<Batch>().get_fields();
    fields
        .iter()
        .find(|field| field.label == label)
        .map(|field| field.place)
        .ok_or_else(|| {
            let there: Vec<_> = fields.iter().map(|field| field.label).collect();
            format!("no {label} among {there:?}")
        })
}

#[test]
fn many_photos_go_through_the_steps_chosen() -> Outcome {
    let base = crate::files::scratch_folder("batch");
    let result = (|| -> Outcome {
        let (ui, _viewer) = opened(&base)?;
        ui.invoke_run(Command::BatchRotate);
        assert_eq!(ui.get_workspace(), 5);
        render(&ui)?;
        let batch = ui.global::<Batch>();
        assert_eq!(titles(&ui), ["Rotate", "Files"]);
        assert_eq!(batch.get_line(), "3 photos");
        shows(&ui, "a.png, 80 × 120")?;
        assert_eq!(batch.get_size(), "120 × 80");
        let shown = |ui: &Main| ui.global::<Batch>().get_after().size();
        assert_eq!((shown(&ui).width, shown(&ui).height), (80, 120));

        // The next photo, by a key, and a second step after the first.
        press(&ui, &[], Key::RightArrow);
        assert_eq!((batch.get_at(), batch.get_name()), (1, "b.png".into()));
        shows(&ui, "b.png, 80 × 120")?;
        let size = batch.get_kinds().iter().position(|kind| kind == "Resize");
        batch.invoke_add(i32::try_from(size.ok_or("no Resize")?)?);
        assert_eq!(titles(&ui), ["Rotate", "Resize", "Files"]);
        assert_eq!(batch.get_chosen(), 1);
        batch.invoke_number(place(&ui, "Pixels")?, 60);
        shows(&ui, "b.png, 40 × 60")?;
        // Moved to the front, and off.
        press(&ui, &[Key::Alt], Key::UpArrow);
        assert_eq!(titles(&ui), ["Resize", "Rotate", "Files"]);
        assert_eq!(batch.get_chosen(), 0);
        batch.invoke_toggle(1);
        shows(&ui, "b.png, 60 × 40")?;

        // This photo goes its own way; the others do not follow.
        batch.invoke_apart();
        press(&ui, &[], Key::Delete);
        assert_eq!(titles(&ui), ["Rotate", "Files"]);
        shows(&ui, "b.png, 120 × 80")?;
        assert_eq!(batch.get_line(), "3 photos, 1 with steps of their own");
        press(&ui, &[], Key::RightArrow);
        assert_eq!(titles(&ui), ["Resize", "Rotate", "Files"]);
        shows(&ui, "c.png, 60 × 40")?;
        batch.invoke_skip();
        assert_eq!((batch.get_going(), batch.get_skipped()), (2, true));

        // Files: another format and name. Save, into the photos themselves, is not for those.
        press(&ui, &[], Key::DownArrow);
        press(&ui, &[], Key::DownArrow);
        assert_eq!(batch.get_chosen(), 2);
        assert!(batch.get_over_offered());
        batch.invoke_text(place(&ui, "Name")?, "{name}-{n}".into());
        assert!(!batch.get_over_offered());
        batch.invoke_number(place(&ui, "Format")?, 1);
        // The third photo's number, with the one skipped before it not counted.
        shows(&ui, "c-003.jpg, 60 × 40")?;
        batch.invoke_text(place(&ui, "Name")?, "a/b".into());
        wait(&ui, "why the name cannot be", |ui: &Main| {
            !ui.global::<Batch>().get_problem().is_empty()
        })?;
        // That name is refused before a folder is asked for.
        batch.invoke_save(false);
        assert!(!batch.get_busy());
        assert!(!batch.get_status().is_empty());

        // The last steps are there again, and typing into a field keeps the keys to itself.
        press(&ui, &[], Key::Escape);
        assert_eq!(ui.get_workspace(), 0);
        render(&ui)?;
        assert_eq!(batch.get_steps().row_count(), 0);
        ui.invoke_run(Command::Batch);
        render(&ui)?;
        assert_eq!(titles(&ui), ["Resize", "Rotate", "Files"]);
        let light = batch
            .get_kinds()
            .iter()
            .position(|kind| kind.starts_with("Light"));
        batch.invoke_add(i32::try_from(light.ok_or("no Light")?)?);
        render(&ui)?;
        click(&ui, 500.0, 217.0, PointerEventButton::Left);
        press(&ui, &[Key::Control], "a");
        for letter in ["1", ".", "5"] {
            press(&ui, &[], letter);
        }
        press(&ui, &[], Key::LeftArrow);
        assert_eq!(batch.get_at(), 0, "the arrow moved in the text");
        batch.invoke_choose(0);
        batch.invoke_choose(1);
        let first = batch.get_fields().row_data(0).ok_or("no settings")?;
        assert_eq!(
            (first.label.as_str(), first.text.as_str()),
            ("Exposure", "1.50")
        );
        Ok(())
    })();
    std::fs::remove_dir_all(&base)?;
    result
}

#[test]
fn boxes_fields_and_keys_follow_the_photo_that_shows() -> Outcome {
    let base = crate::files::scratch_folder("batch-boxes");
    let result = (|| -> Outcome {
        let (ui, _viewer) = opened(&base)?;
        ui.invoke_run(Command::BatchRotate);
        let batch = ui.global::<Batch>();
        let sharpen = batch.get_kinds().iter().position(|kind| kind == "Sharpen");
        batch.invoke_add(i32::try_from(sharpen.ok_or("no Sharpen")?)?);
        render(&ui)?;
        shows(&ui, "a.png, 80 × 120")?;
        // Whether the box at this place shows a tick, once it has faded in or out.
        let ticked = |x: u32, y: u32| -> Result<bool, slint::PlatformError> {
            for _ in 0..2 {
                slint::platform::update_timers_and_animations();
                ui.window().take_snapshot()?;
                std::thread::sleep(std::time::Duration::from_millis(200));
            }
            slint::platform::update_timers_and_animations();
            let shot = ui.window().take_snapshot()?;
            let at = (y * shot.width() + x) as usize;
            Ok(shot.as_slice()[at].b > 180)
        };
        let left = |x, y| click(&ui, x, y, PointerEventButton::Left);
        const SKIP: (u32, u32) = (612, 782);
        const ROWS: [(u32, u32); 2] = [(28, 219), (28, 267)];

        // A box says what is so of the photo that shows, not of the one before.
        assert!(!ticked(SKIP.0, SKIP.1)?);
        left(617.0, 787.0);
        assert!(batch.get_skipped() && ticked(SKIP.0, SKIP.1)?);
        left(730.0, 179.0);
        assert_eq!((batch.get_at(), batch.get_skipped()), (1, false));
        assert!(!ticked(SKIP.0, SKIP.1)?);
        left(622.0, 179.0);
        assert!(batch.get_skipped() && ticked(SKIP.0, SKIP.1)?);
        // And of the step in its row, also as the steps change places.
        left(33.0, 224.0);
        assert!(!ticked(ROWS[0].0, ROWS[0].1)? && ticked(ROWS[1].0, ROWS[1].1)?);
        press(&ui, &[Key::Alt], Key::UpArrow);
        assert_eq!(titles(&ui), ["Sharpen", "Rotate", "Files"]);
        assert!(ticked(ROWS[0].0, ROWS[0].1)? && !ticked(ROWS[1].0, ROWS[1].1)?);

        // A number typed and its slider follow each other.
        let says = || batch.get_steps().row_data(0).map(|step| step.says);
        left(490.0, 217.0);
        press(&ui, &[Key::Control], "a");
        for digit in ["8", "0"] {
            press(&ui, &[], digit);
        }
        assert_eq!(says().ok_or("no step")?, "80 %");
        left(340.0, 246.0);
        let slid = says().ok_or("no step")?;
        assert!(slid.len() == 4 && slid != "80 %", "{slid}");
        render(&ui)?;
        left(490.0, 217.0);
        press(&ui, &[], Key::End);
        press(&ui, &[], Key::Backspace);
        assert_eq!(says().ok_or("no step")?, format!("{} %", &slid[..1]));

        // The keys are the page's again once something else is clicked, or by Esc, which only
        // then leaves the page.
        left(120.0, 272.0);
        assert_eq!(batch.get_chosen(), 1);
        press(&ui, &[], Key::RightArrow);
        assert_eq!(batch.get_at(), 1);
        batch.invoke_choose(0);
        render(&ui)?;
        left(490.0, 217.0);
        press(&ui, &[], Key::Escape);
        assert_eq!(ui.get_workspace(), 5);

        // Files stays chosen beside a photo with fewer steps; another step does not take the
        // place of one that is not there.
        batch.invoke_apart();
        batch.invoke_remove(0);
        assert_eq!(titles(&ui), ["Rotate", "Files"]);
        batch.invoke_choose(1);
        batch.invoke_photo(2);
        assert_eq!((titles(&ui).len(), batch.get_chosen()), (3, 2));
        batch.invoke_choose(0);
        batch.invoke_photo(1);
        assert_eq!(batch.get_chosen(), 1, "Files, not Rotate");

        // Left and come back to, the photos skipped and those with steps of their own are so
        // still.
        let line = batch.get_line();
        assert_eq!(line, "3 photos, 1 skipped, 1 with steps of their own");
        press(&ui, &[], Key::Escape);
        assert_eq!(ui.get_workspace(), 0);
        render(&ui)?;
        ui.invoke_run(Command::Batch);
        assert_eq!(batch.get_line(), line);
        press(&ui, &[], Key::Escape);
        render(&ui)?;
        ui.invoke_run(Command::BatchRotate);
        assert_eq!(batch.get_line(), "3 photos");

        // A mark without words is told of before anything is saved.
        press(&ui, &[], Key::Escape);
        render(&ui)?;
        ui.invoke_run(Command::BatchWatermark);
        batch.invoke_save(false);
        assert!(!batch.get_busy());
        assert!(batch.get_status().contains("type the text"));
        Ok(())
    })();
    std::fs::remove_dir_all(&base)?;
    result
}
