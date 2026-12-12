//! The real window with its viewer and image worker, driven without a display: a folder opens by
//! drop, photos are selected, grouped and searched for duplicates, keys switch views and panels,
//! and the editor's steps undo, redo and reset. Only synthetic public photos are used.
use super::{Command, Main, viewer};
use slint::{
    ComponentHandle, Model,
    platform::{
        Key, Platform, WindowAdapter, WindowEvent,
        software_renderer::{MinimalSoftwareWindow, RepaintBufferType},
    },
};
use std::{
    cell::RefCell,
    error::Error,
    path::{Path, PathBuf},
    rc::Rc,
    time::{Duration, Instant},
};

struct Headless;
impl Platform for Headless {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        Ok(MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer))
    }
}

type Outcome = Result<(), Box<dyn Error>>;

/// Runs the window's timers until `ready` holds; the image worker answers through them.
fn wait(ui: &Main, what: &str, ready: impl Fn(&Main) -> bool) -> Outcome {
    let started = Instant::now();
    while !ready(ui) {
        if started.elapsed() > Duration::from_secs(30) {
            return Err(format!("timed out waiting for {what}").into());
        }
        slint::platform::update_timers_and_animations();
        std::thread::sleep(Duration::from_millis(5));
    }
    Ok(())
}

/// A key press with modifiers, as the window receives it from the system.
fn press(ui: &Main, modifiers: &[Key], text: impl Into<slint::SharedString>) {
    let text = text.into();
    for key in modifiers {
        ui.window().dispatch_event(WindowEvent::KeyPressed {
            text: (*key).into(),
        });
    }
    ui.window()
        .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
    ui.window()
        .dispatch_event(WindowEvent::KeyReleased { text });
    for key in modifiers.iter().rev() {
        ui.window().dispatch_event(WindowEvent::KeyReleased {
            text: (*key).into(),
        });
    }
}

/// A new folder of three small JPEG photos, two of them identical, and a subfolder.
fn folder() -> Result<PathBuf, Box<dyn Error>> {
    let mut nonce = [0_u8; 8];
    getrandom::fill(&mut nonce)?;
    let base = std::env::temp_dir().join(format!("medley-gui-{:x}", u64::from_le_bytes(nonce)));
    std::fs::create_dir(&base)?;
    std::fs::create_dir(base.join("Album"))?;
    let photo = |seed: u8| -> Result<Vec<u8>, Box<dyn Error>> {
        let image = image::RgbImage::from_fn(64, 48, |x, y| {
            image::Rgb([(x as u8).wrapping_mul(seed), y as u8 * 4, seed])
        });
        let mut bytes = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(image).write_to(&mut bytes, image::ImageFormat::Jpeg)?;
        Ok(bytes.into_inner())
    };
    std::fs::write(base.join("beach.jpg"), photo(3)?)?;
    std::fs::write(base.join("beach copy.jpg"), photo(3)?)?;
    std::fs::write(base.join("forest.jpg"), photo(7)?)?;
    Ok(base)
}

fn names(ui: &Main) -> Vec<String> {
    let rows = ui.get_browser_rows();
    (0..rows.row_count())
        .filter_map(|i| rows.row_data(i))
        .map(|row| row.name.to_string())
        .collect()
}

fn check_listing_and_grouping(ui: &Main, base: &Path) -> Outcome {
    ui.invoke_browser_drop(base.to_string_lossy().as_ref().into());
    wait(ui, "the listing", |ui| {
        ui.get_browser_rows().row_count() == 3
    })?;
    wait(ui, "the thumbnails", |ui| {
        let rows = ui.get_browser_rows();
        (0..rows.row_count()).all(|i| {
            rows.row_data(i)
                .is_some_and(|r| r.dims.as_str() == "64 × 48")
        })
    })?;
    assert_eq!(names(ui), ["beach copy.jpg", "beach.jpg", "forest.jpg"]);
    assert!(ui.get_folders().iter().any(|f| f.name.as_str() == "Album"));
    ui.invoke_browser_select(2);
    wait(ui, "the selected photo", |ui| ui.get_edit_width() == 64)?;
    assert!(ui.get_browser_path().ends_with("forest.jpg"));
    ui.invoke_run(Command::GroupFolder);
    let groups = ui.get_browser_groups();
    assert_eq!(groups.row_count(), 1);
    assert_eq!(groups.row_data(0).map(|g| g.count), Some(3));
    ui.invoke_run(Command::SortSize);
    ui.invoke_run(Command::GroupNone);
    assert_eq!(
        ui.get_browser_groups()
            .row_data(0)
            .map(|g| g.title.to_string()),
        Some(String::new())
    );
    ui.invoke_run(Command::SortName);
    assert_eq!(
        ui.get_browser_rows()
            .row_data(usize::try_from(ui.get_browser_selected())?)
            .map(|r| r.name.to_string()),
        Some("forest.jpg".into()),
        "sorting keeps the selected photo"
    );
    ui.invoke_run(Command::Duplicates);
    wait(ui, "the duplicate search", |ui| {
        ui.get_browser_filter_label().as_str() == "Exact duplicates"
    })?;
    assert_eq!(names(ui), ["beach copy.jpg", "beach.jpg"]);
    assert_eq!(
        ui.get_duplicate_plan().row_count(),
        1,
        "the shorter name stays"
    );
    assert!(
        ui.get_duplicate_plan()
            .row_data(0)
            .is_some_and(|line| line.contains("beach copy.jpg"))
    );
    ui.invoke_clear_filter();
    assert_eq!(ui.get_browser_rows().row_count(), 3);
    assert_eq!(ui.get_duplicate_plan().row_count(), 0);
    Ok(())
}

fn check_keys(ui: &Main) -> Outcome {
    press(ui, &[Key::Control], "3");
    assert_eq!(ui.get_browser_view(), 1, "Ctrl+3 shows the table");
    press(ui, &[], Key::F9);
    assert!(!ui.get_folders_visible(), "F9 hides the folders panel");
    press(ui, &[Key::Control], "i");
    assert!(!ui.get_details_visible(), "Ctrl+I hides the details panel");
    press(ui, &[Key::Control], "ш");
    assert!(ui.get_details_visible(), "the same key on a Russian layout");
    press(ui, &[], "\n");
    assert_eq!(ui.get_browser_view(), 3, "Enter opens the photo in Preview");
    wait(ui, "the full-size preview", |ui| {
        ui.get_browser_native_preview()
    })?;
    press(ui, &[], "1");
    assert_eq!(ui.get_photo_zoom(), 1.0, "1 shows the actual size");
    press(ui, &[Key::Control], "=");
    assert_eq!(ui.get_photo_zoom(), 1.5);
    press(ui, &[], "f");
    assert_eq!(ui.get_photo_zoom(), 0.0, "F fits the photo again");
    press(ui, &[], Key::Home);
    assert_eq!(ui.get_browser_selected(), 0);
    press(ui, &[], Key::RightArrow);
    assert_eq!(ui.get_browser_selected(), 1);
    press(ui, &[], Key::F5);
    assert!(
        ui.get_slideshow() && ui.get_full_photo(),
        "F5 starts the slideshow"
    );
    press(ui, &[], " ");
    assert!(ui.get_slide_paused(), "Space pauses it");
    press(ui, &[], Key::Escape);
    assert!(!ui.get_slideshow() && !ui.get_full_photo(), "Esc leaves it");
    press(ui, &[Key::Control], "m");
    assert!(!ui.get_menu_visible(), "Ctrl+M hides the menu bar");
    press(ui, &[Key::Control], "m");
    ui.invoke_run(Command::ToggleFolders);
    ui.invoke_run(Command::ViewGrid);
    Ok(())
}

fn check_editing(ui: &Main) -> Outcome {
    ui.invoke_browser_select(2);
    wait(ui, "the photo to edit", |ui| ui.get_edit_width() == 64)?;
    ui.invoke_run(Command::RotateRight);
    assert_eq!(ui.get_workspace(), 1, "turning a photo opens the editor");
    wait(ui, "the turn", |ui| {
        ui.get_edit_steps() == 1 && ui.get_edit_width() == 48
    })?;
    ui.invoke_run(Command::Undo);
    wait(ui, "the undo", |ui| {
        ui.get_edit_steps() == 0 && ui.get_edit_can_redo()
    })?;
    ui.invoke_run(Command::Redo);
    wait(ui, "the redo", |ui| ui.get_edit_steps() == 1)?;
    ui.set_tone_brightness(40.0);
    ui.invoke_run(Command::ResetEdits);
    wait(ui, "the reset", |ui| ui.get_edit_steps() == 0)?;
    assert_eq!(
        ui.get_tone_brightness(),
        0.0,
        "reset also clears the colour sliders"
    );
    ui.invoke_run(Command::FlipHorizontal);
    wait(ui, "the flip", |ui| ui.get_edit_steps() == 1)?;
    ui.invoke_run(Command::FilterSepia);
    wait(ui, "the sepia filter", |ui| ui.get_edit_steps() == 2)?;
    ui.invoke_run(Command::Clean);
    assert_eq!(
        ui.get_edit_tool(),
        5,
        "Clean metadata opens the editor tool"
    );
    assert!(
        ui.get_clean_supported(),
        "a JPEG can be cleaned byte for byte"
    );
    ui.invoke_run(Command::ViewGrid);
    assert_eq!(
        ui.get_workspace(),
        1,
        "view commands do not leave unsaved edits"
    );
    Ok(())
}

fn check_rename(ui: &Main, base: &Path) -> Outcome {
    ui.set_workspace(0);
    ui.invoke_browser_select(2);
    let refused = ui.invoke_rename_file("beach.jpg".into());
    assert!(!refused.is_empty(), "a taken name is refused");
    assert!(ui.invoke_rename_file("trees.jpg".into()).is_empty());
    assert!(base.join("trees.jpg").is_file() && !base.join("forest.jpg").exists());
    assert_eq!(names(ui), ["beach copy.jpg", "beach.jpg", "trees.jpg"]);
    ui.invoke_tags_save("Holiday, Sea".into());
    assert_eq!(ui.get_tags().row_count(), 2);
    ui.set_query("sea".into());
    ui.invoke_browser_filter();
    assert_eq!(names(ui), ["trees.jpg"]);
    ui.set_query("".into());
    ui.invoke_browser_filter();
    ui.invoke_remove_tags();
    assert_eq!(
        ui.get_tags().row_count(),
        0,
        "Remove tags clears the photo's tags"
    );
    ui.set_rename_template("trip-{n}".into());
    ui.set_rename_digits(2);
    ui.invoke_rename_preview();
    assert_eq!(ui.get_rename_lines().row_count(), 3);
    assert!(ui.get_rename_problem().is_empty());
    ui.invoke_rename_all();
    assert_eq!(names(ui), ["trip-01.jpg", "trip-02.jpg", "trip-03.jpg"]);
    assert!(base.join("trip-03.jpg").is_file());
    ui.set_rename_template("same".into());
    ui.invoke_rename_preview();
    assert!(
        !ui.get_rename_problem().is_empty(),
        "two photos may not get one name"
    );
    Ok(())
}

#[test]
fn the_viewer_works_on_a_real_folder() -> Outcome {
    match slint::platform::set_platform(Box::new(Headless)) {
        Ok(()) | Err(slint::platform::SetPlatformError::AlreadySet) => {}
        Err(error) => return Err(error.into()),
    }
    let base = folder()?;
    let opened = Rc::new(RefCell::new(Vec::new()));
    let seen = opened.clone();
    let result = (|| -> Outcome {
        let ui = Main::new()?;
        let _viewer = viewer::wire(
            &ui,
            Vec::new(),
            Rc::new(move |path| seen.borrow_mut().push(path)),
        )?;
        check_listing_and_grouping(&ui, &base)?;
        check_keys(&ui)?;
        check_editing(&ui)?;
        check_rename(&ui, &base)?;
        Ok(())
    })();
    std::fs::remove_dir_all(&base)?;
    assert!(
        opened.borrow().is_empty(),
        "nothing opened a window by itself"
    );
    result
}
