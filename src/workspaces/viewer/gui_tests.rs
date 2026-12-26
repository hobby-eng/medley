//! The real window with its viewer and image worker, driven without a display: a folder opens by
//! drop, photos are selected, grouped and searched for duplicates, keys switch views and panels,
//! and the editor's steps undo, redo and reset. A folder of thousands of photos keeps the window's
//! elements and thumbnails bounded. Only synthetic public photos are used.
mod batch;
#[cfg(feature = "books")]
mod books;
mod details;
#[cfg(feature = "faces")]
mod faces;
mod frames;
mod lists;
mod made;
mod map;
mod menus;
#[cfg(feature = "music")]
mod music;
#[cfg(feature = "ocr")]
mod ocr;
#[cfg(feature = "medical")]
mod planes;
mod playing;
#[cfg(all(feature = "music", feature = "books"))]
mod shelves;
mod split;
#[cfg(feature = "translate")]
mod translate;
use super::{Command, Filters, Main, MenuRows, Organizer, PhotoGrid, PixelInfo, Theme, library};
use slint::{
    ComponentHandle, Model, PhysicalSize,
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

/// The window shown, at `size` when given, with its commands and viewer wired and its albums
/// kept in `store`, if any; the viewer's timer lives as long as it is held.
fn wired(
    store: Option<&Path>,
    size: Option<PhysicalSize>,
) -> Result<(Main, slint::Timer), Box<dyn Error>> {
    let ui = Main::new()?;
    ui.set_thumbnail_cache(false);
    if let Some(size) = size {
        ui.window().set_size(size);
    }
    ui.show()?;
    super::commands::wire(&ui);
    let viewer = library::wire(
        &ui,
        Vec::new(),
        Rc::new(|_| {}),
        store.map(|store| crate::albums::Store::at(store.to_path_buf())),
    )?;
    Ok((ui, viewer))
}

/// A click of `button` at a point of the window.
fn click(ui: &Main, x: f32, y: f32, button: slint::platform::PointerEventButton) {
    let position = slint::LogicalPosition::new(x, y);
    ui.window()
        .dispatch_event(WindowEvent::PointerMoved { position });
    ui.window()
        .dispatch_event(WindowEvent::PointerPressed { position, button });
    ui.window()
        .dispatch_event(WindowEvent::PointerReleased { position, button });
    slint::platform::update_timers_and_animations();
}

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

/// The wheel turned once over the middle of the window, `up` away from the person, with
/// modifier keys held.
fn wheel(ui: &Main, modifiers: &[Key], up: bool) {
    let size = ui.window().size().to_logical(ui.window().scale_factor());
    let position = slint::LogicalPosition::new(size.width / 2.0, size.height / 2.0);
    for key in modifiers {
        ui.window().dispatch_event(WindowEvent::KeyPressed {
            text: (*key).into(),
        });
    }
    ui.window()
        .dispatch_event(WindowEvent::PointerMoved { position });
    ui.window().dispatch_event(WindowEvent::PointerScrolled {
        position,
        delta_x: 0.0,
        delta_y: if up { 120.0 } else { -120.0 },
    });
    for key in modifiers.iter().rev() {
        ui.window().dispatch_event(WindowEvent::KeyReleased {
            text: (*key).into(),
        });
    }
}

/// A new folder of three small JPEG photos, two of them identical, and a subfolder.
fn folder() -> Result<PathBuf, Box<dyn Error>> {
    let base = crate::files::scratch_folder("gui");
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
    // A photo in a subfolder, listed only with the subfolders.
    std::fs::write(base.join("Album").join("lake.jpg"), photo(5)?)?;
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
    // View, Include subfolders lists the subfolder's photo too, under its own heading, and off
    // again lists the folder's own.
    ui.invoke_run(Command::IncludeSubfolders);
    assert!(ui.get_browser_subfolders());
    wait(ui, "the subfolder's photo", |ui| names(ui).len() == 4)?;
    ui.invoke_run(Command::GroupFolder);
    let titles: Vec<String> = ui
        .get_browser_groups()
        .iter()
        .map(|g| g.title.to_string())
        .collect();
    assert!(titles.contains(&"Album".to_owned()), "{titles:?}");
    ui.invoke_run(Command::GroupNone);
    ui.invoke_run(Command::IncludeSubfolders);
    assert!(!ui.get_browser_subfolders());
    wait(ui, "the folder's own photos", |ui| names(ui).len() == 3)?;
    ui.invoke_browser_select(2);
    wait(ui, "the selected photo", |ui| ui.get_edit_width() == 64)?;
    assert!(ui.get_browser_path().ends_with("forest.jpg"));
    ui.invoke_run(Command::GroupFolder);
    let groups = ui.get_browser_groups();
    assert_eq!(groups.row_count(), 1);
    assert_eq!(groups.row_data(0).map(|g| g.count), Some(3));
    // A heading folds its group away and unfolds it; Collapse all and Expand all do it for
    // every group, and a folded group stays folded under another grouping and back.
    ui.invoke_browser_fold(0);
    assert_eq!(
        ui.get_browser_rows().row_count(),
        0,
        "the folded group shows no photo"
    );
    assert_eq!(
        ui.get_browser_groups()
            .row_data(0)
            .map(|g| (g.count, g.folded)),
        Some((3, true))
    );
    ui.invoke_run(Command::GroupFormat);
    assert_eq!(
        ui.get_browser_rows().row_count(),
        3,
        "another grouping's groups are open"
    );
    ui.invoke_run(Command::GroupFolder);
    assert_eq!(
        ui.get_browser_rows().row_count(),
        0,
        "and the folder's stays folded"
    );
    ui.invoke_run(Command::GroupsExpand);
    assert_eq!(ui.get_browser_rows().row_count(), 3);
    // Drawn, the gallery reports its size and gets its lines.
    render(ui)?;
    ui.invoke_run(Command::GroupsCollapse);
    assert_eq!(ui.get_browser_rows().row_count(), 0);
    render(ui)?;
    assert!(
        ui.get_browser_lines()
            .iter()
            .any(|line| line.heading && line.folded),
        "the folded heading still shows, to unfold it"
    );
    ui.invoke_browser_fold(0);
    assert_eq!(
        ui.get_browser_rows().row_count(),
        3,
        "a second click unfolds it"
    );
    // A folded group hid the selected photo, as a filter does; it is chosen again.
    ui.invoke_browser_select(2);
    wait(ui, "the selected photo again", |ui| {
        ui.get_browser_path().ends_with("forest.jpg")
    })?;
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
    wheel(ui, &[Key::Control], true);
    assert!(ui.get_photo_zoom() > 0.0, "Ctrl and the wheel zoom in");
    press(ui, &[], "f");
    let grid = ui.global::<PhotoGrid>();
    grid.set_shown(true);
    let size = grid.get_size();
    wheel(ui, &[Key::Alt], true);
    assert_eq!(
        grid.get_size(),
        size * 2,
        "Alt and the wheel make the grid larger"
    );
    wheel(ui, &[Key::Alt], false);
    assert_eq!(grid.get_size(), size);
    grid.set_shown(false);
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
    // A round from photo 2 shows every photo once, the first one last, then stops there.
    ui.set_slide_repeat(false);
    let count = slint::Model::row_count(&ui.get_browser_rows());
    for _ in 0..count {
        press(ui, &[], Key::RightArrow);
    }
    assert!(ui.get_slide_ended() && ui.get_slide_paused(), "the end");
    assert_eq!(ui.get_browser_selected(), 0, "photo 1 came last");
    // Space after the end starts a new round from the list's start.
    press(ui, &[], " ");
    assert!(!ui.get_slide_ended() && !ui.get_slide_paused());
    assert_eq!(ui.get_browser_selected(), 0);
    press(ui, &[], Key::RightArrow);
    assert_eq!(ui.get_browser_selected(), 1);
    ui.set_slide_repeat(true);
    press(ui, &[], Key::Escape);
    assert!(!ui.get_slideshow() && !ui.get_full_photo(), "Esc leaves it");
    press(ui, &[Key::Control], "m");
    assert!(!ui.get_menu_visible(), "Ctrl+M hides the menu bar");
    press(ui, &[Key::Control], "m");
    ui.invoke_run(Command::ToggleFolders);
    ui.invoke_run(Command::ViewGrid);
    check_menus(ui)
}

/// The menus come from the command registry as they open: rows that cannot run now are greyed
/// out, a submenu ticks the window's choice, and Shift with a key no command claims counts as
/// that key alone.
fn check_menus(ui: &Main) -> Outcome {
    let menus = ui.global::<MenuRows>();
    menus.invoke_open_menu(2);
    let edit = global_rows(menus.get_top());
    let row = |command| edit.iter().find(|r| r.command == command).cloned();
    assert!(
        row(Command::Undo).is_some_and(|r| !r.enabled),
        "Undo is greyed out in the viewer"
    );
    assert!(row(Command::SelectAll).is_some_and(|r| r.enabled && r.keys == "Ctrl+A"));
    menus.invoke_open_menu(3);
    let photos_as = global_rows(menus.get_top())
        .into_iter()
        .find(|r| r.command == Command::PhotosAs)
        .ok_or("View has no Photos as")?;
    assert!(photos_as.sub && photos_as.enabled);
    menus.invoke_open_sub(photos_as);
    let views = global_rows(menus.get_sub());
    assert_eq!(
        views
            .iter()
            .filter(|r| r.checked)
            .map(|r| r.command)
            .collect::<Vec<_>>(),
        [Command::ViewGrid],
        "the Grid view is ticked"
    );
    ui.invoke_run(Command::ShowAllBars);
    assert!(
        ui.global::<Filters>().get_visible(),
        "Show all shows the filter bar too"
    );
    ui.set_details_visible(false);
    ui.invoke_run(Command::ResetBars);
    assert!(
        ui.get_details_visible() && ui.get_folders_visible() && ui.get_menu_visible(),
        "Reset to default shows the panels Medley starts with"
    );
    assert!(
        !ui.global::<Filters>().get_visible(),
        "and hides the filter bar"
    );
    let folders = ui.get_folders_visible();
    press(ui, &[Key::Shift], Key::F9);
    assert_eq!(ui.get_folders_visible(), !folders, "Shift+F9 works as F9");
    press(ui, &[], Key::F9);
    assert_eq!(ui.get_folders_visible(), folders);
    Ok(())
}

/// View → Theme, chosen in the menu, switches the colours of the window and comes back.
fn check_theme(ui: &Main) -> Outcome {
    let menus = ui.global::<MenuRows>();
    let mut backgrounds = Vec::new();
    for (command, v) in [
        (Command::ThemeLight, 4),
        (Command::ThemeNight, 1),
        (Command::ThemeOcean, 5),
        (Command::ThemeGraphite, 3),
    ] {
        menus.invoke_open_menu(3);
        let theme = global_rows(menus.get_top())
            .into_iter()
            .find(|r| r.command == Command::Theme)
            .ok_or("View has no Theme")?;
        menus.invoke_open_sub(theme);
        let row = global_rows(menus.get_sub())
            .into_iter()
            .find(|r| r.command == command)
            .ok_or("Theme lacks a theme")?;
        assert!(row.enabled && !row.checked, "{command:?} can be chosen");
        menus.invoke_chosen(row);
        assert_eq!(
            ui.global::<Theme>().get_v(),
            v,
            "{command:?} sets the theme"
        );
        backgrounds.push(ui.global::<Theme>().get_bg());
    }
    assert!(
        backgrounds[0] != backgrounds[1] && backgrounds[1] != backgrounds[2],
        "each theme has its own colours"
    );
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
    ui.set_tone(super::Tone {
        brightness: 40.0,
        exposure: 120.0,
        gamma: 150.0,
        ..Default::default()
    });
    ui.invoke_run(Command::ResetEdits);
    wait(ui, "the reset", |ui| ui.get_edit_steps() == 0)?;
    assert_eq!(
        ui.get_tone().brightness,
        0.0,
        "reset also clears the colour sliders"
    );
    let tone = ui.get_tone();
    assert!(
        tone.exposure == 0.0 && tone.gamma == 100.0,
        "every slider returns to rest, gamma to 1.00"
    );
    ui.invoke_run(Command::FlipHorizontal);
    wait(ui, "the flip", |ui| ui.get_edit_steps() == 1)?;
    ui.invoke_run(Command::FilterSepia);
    wait(ui, "the sepia filter", |ui| ui.get_edit_steps() == 2)?;
    // Live text placed with a click is laid again from the panel's pixels when a turn changes
    // the photo's size under it: its box stays where it was.
    ui.invoke_run(Command::AddText);
    let mut text = ui.get_text_settings();
    text.text = "Hi".into();
    text.size = 8;
    (text.placed, text.x, text.y) = (true, 8, 8);
    ui.set_text_settings(text);
    ui.invoke_edit_text();
    wait(ui, "the text's box", |ui| ui.get_edit_text_box().place >= 0)?;
    let before = ui.get_edit_text_box();
    ui.invoke_run(Command::RotateRight);
    wait(ui, "the turn under the text", |ui| {
        let after = ui.get_edit_text_box();
        ui.get_edit_steps() == 3
            && ui.get_edit_width() == 48
            && (after.x, after.y, after.place) == (before.x, before.y, before.place)
    })?;
    ui.invoke_run(Command::Undo);
    wait(ui, "the turn taken back", |ui| ui.get_edit_steps() == 2)?;
    let mut text = ui.get_text_settings();
    text.text = "".into();
    ui.set_text_settings(text);
    ui.invoke_edit_text();
    wait(ui, "the text gone", |ui| ui.get_edit_text_box().place < 0)?;
    // Ctrl and the wheel zoom the photo being edited; holding \ shows it before editing.
    wheel(ui, &[Key::Control], true);
    assert!(ui.get_edit_zoom() > 1.0, "the editor zooms");
    ui.window()
        .dispatch_event(WindowEvent::KeyPressed { text: "\\".into() });
    assert!(ui.get_edit_peek(), "held, the photo before editing shows");
    ui.window()
        .dispatch_event(WindowEvent::KeyReleased { text: "\\".into() });
    assert!(!ui.get_edit_peek(), "let go, the result shows again");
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

fn check_signature(ui: &Main) -> Outcome {
    // Two signatures drawn on the pad are kept, each in its ink, as a list.
    ui.invoke_run(Command::Signature);
    assert_eq!(ui.get_signature_mode(), 0, "opened to keep signatures");
    assert_eq!(ui.get_signature_chosen(), -1, "none kept: a new one");
    ui.set_signature_path("M 10 10 L 100 60 M 20 60 L 110 10".into());
    ui.set_signature_ink(1);
    ui.invoke_signature_lifted(ui.get_signature_path(), 1);
    assert!(
        ui.get_signature_inked().row_count() > 0,
        "drawn as a pen leaves it"
    );
    let kept = ui.invoke_signature_keep(ui.get_signature_path(), 1);
    assert_eq!(kept, "");
    assert_eq!(ui.get_signature_list().row_count(), 1);
    ui.invoke_signature_choose(-1);
    assert!(ui.get_signature_path().is_empty(), "a new one starts empty");
    ui.set_signature_path("M 5 50 L 60 20 L 120 55".into());
    assert_eq!(ui.invoke_signature_keep(ui.get_signature_path(), 3), "");
    assert_eq!(ui.get_signature_list().row_count(), 2, "two kept");
    assert_eq!(ui.get_signature_chosen(), 1, "the new one chosen");
    // Chosen again, a signature comes back on the pad in its ink, and can be changed.
    ui.invoke_signature_choose(0);
    assert!(ui.get_signature_path().starts_with("M "));
    assert_eq!(ui.get_signature_ink(), 1);
    assert!(ui.get_signature_points() >= 4, "its points counted");
    assert_eq!(ui.invoke_signature_keep(ui.get_signature_path(), 4), "");
    assert_eq!(ui.get_signature_list().row_count(), 2, "changed, not added");
    ui.invoke_close_signature();
    let steps = ui.get_edit_steps();
    // From another tool with a live turn, which goes as the controls show.
    ui.invoke_open_editor(1);
    ui.set_edit_angle(5.0);
    ui.invoke_edit_live();
    // Add signature opens the list; the one chosen is laid on the photo.
    ui.invoke_run(Command::AddSignature);
    assert_eq!(ui.get_signature_mode(), 1, "opened to add one");
    ui.invoke_signature_choose(1);
    assert_eq!(
        ui.invoke_signature_use(ui.get_signature_path(), ui.get_signature_ink()),
        ""
    );
    assert_eq!(ui.get_edit_tool(), 11, "in the Draw tool");
    assert_eq!(ui.get_draw_settings().mode, 1, "ready to move it");
    assert_eq!(ui.get_edit_angle(), 0.0, "the live turn let go");
    wait(ui, "the signature laid and chosen", |ui| {
        ui.get_edit_steps() == steps + 1 && ui.get_edit_chosen().place == steps
    })?;
    ui.invoke_run(Command::Undo);
    wait(ui, "the signature taken back", |ui| {
        ui.get_edit_steps() == steps
    })?;
    // Deleted, a signature leaves the list; the last one gone leaves the pad empty.
    ui.invoke_run(Command::Signature);
    ui.invoke_signature_delete(0);
    assert_eq!(ui.get_signature_list().row_count(), 1);
    assert_eq!(ui.get_signature_ink(), 3, "the one left, in red");
    ui.invoke_signature_delete(0);
    assert_eq!(ui.get_signature_list().row_count(), 0);
    assert!(ui.get_signature_path().is_empty() && ui.get_signature_chosen() == -1);
    // Nothing drawn, nothing to use.
    assert_eq!(
        ui.invoke_signature_use("".into(), 0),
        "Sign on the pad first."
    );
    ui.invoke_close_signature();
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
    ui.invoke_tags_save("Holiday, Sea".into(), "Under the trees".into());
    assert_eq!(ui.get_tags().row_count(), 2);
    // The tags and caption are kept beside the photo, which stays as it was.
    let sidecar = base.join("trees.jpg.xmp");
    wait(ui, "the sidecar", |_| sidecar.is_file())?;
    let kept = crate::media::xmp::read_sidecar(&base.join("trees.jpg")).unwrap_or_default();
    assert_eq!(kept.tags, ["Holiday", "Sea"]);
    assert_eq!(kept.caption, "Under the trees");
    assert_eq!(ui.get_browser_caption(), "Under the trees");
    ui.set_query("sea".into());
    ui.invoke_browser_filter();
    assert_eq!(names(ui), ["trees.jpg"]);
    ui.set_query("".into());
    ui.invoke_browser_filter();
    ui.set_browser_status("".into());
    ui.invoke_remove_tags();
    // Renames wait until the worker has written the change beside the photo.
    // The tag list follows the message on a busy computer.
    wait(ui, "the tags taken off beside the photo", |ui| {
        ui.get_browser_status().contains("Tags kept beside") && ui.get_tags().row_count() == 0
    })?;
    assert_eq!(
        ui.get_browser_caption(),
        "Under the trees",
        "Remove tags leaves the caption"
    );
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
    // The sidecar went with its photo: the caption is beside the photo's new name.
    assert!(!sidecar.exists());
    let followed = ["trip-01.jpg", "trip-02.jpg", "trip-03.jpg"]
        .iter()
        .filter(|name| {
            crate::media::xmp::read_sidecar(&base.join(name))
                .is_some_and(|labels| labels.caption == "Under the trees")
        })
        .count();
    assert_eq!(followed, 1, "the sidecar follows its photo's new name");
    ui.set_rename_template("same".into());
    ui.invoke_rename_preview();
    assert!(
        !ui.get_rename_problem().is_empty(),
        "two photos may not get one name"
    );
    Ok(())
}

fn marked(ui: &Main) -> Vec<String> {
    let rows = ui.get_browser_rows();
    (0..rows.row_count())
        .filter_map(|i| rows.row_data(i))
        .filter(|row| row.marked)
        .map(|row| row.name.to_string())
        .collect()
}

/// Ctrl+click, Shift+click, Select all, Invert selection and Esc; tags and a batch rename on
/// the selected photos only.
fn check_selection(ui: &Main) -> Outcome {
    ui.invoke_run(Command::SortName);
    assert_eq!(names(ui), ["trip-01.jpg", "trip-02.jpg", "trip-03.jpg"]);
    ui.invoke_browser_pick(0, false, false);
    ui.invoke_browser_pick(2, true, false);
    assert_eq!(
        marked(ui),
        ["trip-01.jpg", "trip-03.jpg"],
        "Ctrl+click adds to the first photo"
    );
    assert_eq!(ui.get_browser_marked(), 2);
    ui.set_query("trip-01".into());
    ui.invoke_browser_filter();
    assert_eq!(
        ui.get_browser_marked(),
        1,
        "a hidden photo leaves the selection"
    );
    ui.set_query("".into());
    ui.invoke_browser_filter();
    assert_eq!(marked(ui), ["trip-01.jpg"], "and does not come back");
    ui.invoke_browser_pick(2, true, false);
    ui.set_browser_status("".into());
    ui.invoke_tags_save("Sea".into(), "".into());
    wait(ui, "the tags beside the selected photos", |ui| {
        ui.get_browser_status().contains("Tags kept beside")
    })?;
    ui.set_query("sea".into());
    ui.invoke_browser_filter();
    assert_eq!(
        names(ui),
        ["trip-01.jpg", "trip-03.jpg"],
        "the tag went to both"
    );
    ui.set_query("".into());
    ui.invoke_browser_filter();
    press(ui, &[], Key::Escape);
    assert!(marked(ui).is_empty(), "Esc selects none");
    ui.invoke_browser_pick(0, false, false);
    ui.invoke_browser_pick(2, false, true);
    assert_eq!(marked(ui).len(), 3, "Shift+click selects the run");
    press(ui, &[Key::Control, Key::Shift], "I");
    assert!(marked(ui).is_empty(), "inverting every mark leaves none");
    ui.invoke_browser_select(1);
    press(ui, &[Key::Control, Key::Shift], "I");
    assert_eq!(
        marked(ui),
        ["trip-01.jpg", "trip-03.jpg"],
        "all but the current photo"
    );
    press(ui, &[Key::Control], "a");
    assert_eq!(ui.get_browser_marked(), 3, "Ctrl+A selects all");
    ui.invoke_browser_pick(1, false, false);
    assert!(marked(ui).is_empty(), "a plain click chooses one photo");
    ui.invoke_browser_pick(0, false, false);
    ui.invoke_browser_select(1);
    ui.invoke_browser_pick(2, true, true);
    assert_eq!(
        marked(ui).len(),
        3,
        "Ctrl+Shift+click marks the run from the photo clicked last, not the current one"
    );
    ui.invoke_browser_pick(1, false, false);
    ui.invoke_browser_pick(2, true, false);
    ui.set_rename_template("pick-{n}".into());
    ui.invoke_rename_preview();
    assert_eq!(
        ui.get_rename_lines().row_count(),
        2,
        "only the selection is renamed"
    );
    ui.invoke_rename_all();
    assert_eq!(names(ui), ["pick-01.jpg", "pick-02.jpg", "trip-01.jpg"]);
    ui.invoke_run(Command::SelectNone);
    for (command, sort) in [
        (Command::SortPath, 4),
        (Command::SortModified, 5),
        (Command::SortAspect, 8),
    ] {
        ui.invoke_run(command);
        assert_eq!(ui.get_browser_sort(), sort);
        assert_eq!(names(ui).len(), 3);
    }
    ui.invoke_run(Command::SortName);
    Ok(())
}

/// Join images opens a canvas of the chosen photos, where each moves, turns and goes up the
/// stack, and the sheet fits them.
fn check_canvas(ui: &Main) -> Outcome {
    ui.set_workspace(0);
    ui.invoke_browser_pick(0, false, false);
    ui.invoke_browser_pick(1, true, false);
    let mut settings = ui.get_join_settings();
    (settings.layout, settings.gap) = (0, 0);
    ui.set_join_settings(settings);
    ui.invoke_join_images();
    wait(ui, "the canvas", |ui| {
        ui.get_workspace() == 3 && ui.get_canvas_layers().row_count() == 2
    })?;
    // A row of two 64 × 48 photos.
    assert_eq!((ui.get_canvas_width(), ui.get_canvas_height()), (128, 48));
    let layer = |i: usize| ui.get_canvas_layers().row_data(i).unwrap();
    assert_eq!((layer(1).x, layer(1).w, layer(1).h), (64.0, 64.0, 48.0));
    ui.invoke_canvas_select(0);
    assert_eq!(ui.get_canvas_selected(), 0);
    ui.invoke_canvas_place(0, 10.0, 5.0, 32.0);
    assert_eq!(
        (layer(0).x, layer(0).y, layer(0).w, layer(0).h),
        (10.0, 5.0, 32.0, 24.0)
    );
    ui.invoke_canvas_turn(0, 1);
    assert_eq!(
        (layer(0).w, layer(0).h),
        (24.0, 32.0),
        "turned about its middle"
    );
    let name = layer(0).name;
    ui.invoke_canvas_order(0, 2);
    assert_eq!(
        (layer(1).name, ui.get_canvas_selected()),
        (name, 1),
        "on top"
    );
    let mut shape = ui.get_canvas_shape();
    shape.opacity = 50.0;
    ui.set_canvas_shape(shape);
    ui.invoke_canvas_shaped(1);
    assert_eq!(layer(1).opacity, 0.5);
    ui.invoke_canvas_fit_sheet();
    // The turned photo's left edge, at 14, starts the sheet now.
    assert_eq!((ui.get_canvas_width(), ui.get_canvas_height()), (114, 48));
    assert_eq!((layer(0).x, layer(1).x), (50.0, 0.0), "both moved with it");
    ui.invoke_canvas_remove(0);
    ui.invoke_canvas_remove(0);
    assert_eq!(ui.get_canvas_layers().row_count(), 1, "one photo stays");
    // A crop as the photo shows, then leaving drops the canvas.
    ui.invoke_canvas_select(0);
    let mut shape = ui.get_canvas_shape();
    shape.left = 25.0;
    ui.set_canvas_shape(shape);
    ui.invoke_canvas_shaped(0);
    let cropped = layer(0);
    assert!(
        cropped.w < 64.0 && cropped.x > 0.0,
        "the right edge stays: {}",
        cropped.x
    );
    ui.set_canvas_background("#12345".into());
    ui.invoke_canvas_sheet_changed();
    assert!(
        ui.get_browser_status().contains("#RRGGBB"),
        "a bad colour is told"
    );
    ui.set_workspace(0);
    wait(ui, "the canvas let go as the view leaves it", |ui| {
        ui.get_canvas_layers().row_count() == 0
    })?;
    Ok(())
}

/// View → Compare opens on two marked photos and reads them with their difference; Esc and the
/// ticked row go back.
fn check_compare(ui: &Main) -> Outcome {
    ui.invoke_browser_pick(0, false, false);
    ui.invoke_run(Command::Compare);
    assert_eq!(ui.get_workspace(), 2);
    wait(ui, "the chosen photo alone", |ui| {
        ui.get_compare_photos().row_count() == 1
    })?;
    render(ui)?;
    // The second photo is the one clicked in the strip, never one not chosen; the same photo
    // again says so.
    ui.invoke_compare_add(0);
    assert_eq!(ui.get_compare_note(), "This photo is already here.");
    ui.invoke_compare_add(1);
    wait(ui, "the photo added", |ui| {
        ui.get_compare_photos().row_count() == 2
    })?;
    assert_eq!(ui.get_compare_note(), "");
    let shown = global_rows(ui.get_compare_photos());
    ui.invoke_compare_remove(0);
    wait(ui, "the first photo out", |ui| {
        ui.get_compare_photos().row_count() == 1
    })?;
    assert_eq!(global_rows(ui.get_compare_photos())[0].name, shown[1].name);
    ui.invoke_leave_compare();
    ui.invoke_browser_pick(1, true, false);
    ui.invoke_run(Command::Compare);
    assert_eq!(ui.get_workspace(), 2);
    wait(ui, "the compared photos", |ui| {
        ui.get_compare_photos().row_count() == 2
    })?;
    let photos = global_rows(ui.get_compare_photos());
    assert_eq!(photos[0].name, "pick-01.jpg");
    assert!(
        photos[0].info.starts_with("64 × 48 · "),
        "{}",
        photos[0].info
    );
    assert_eq!(ui.get_compare_difference().size().width, 64);
    ui.set_compare_mode(3);
    ui.window().set_size(PhysicalSize::new(1060, 800));
    render(ui)?;
    press(ui, &[], Key::Escape);
    assert_eq!(ui.get_workspace(), 0, "Esc leaves Compare");
    ui.invoke_run(Command::Compare);
    assert_eq!(ui.get_workspace(), 2);
    ui.invoke_run(Command::Compare);
    assert_eq!(ui.get_workspace(), 0, "the ticked row goes back");
    ui.invoke_run(Command::SelectNone);
    Ok(())
}

fn global_rows<T: Clone + 'static>(model: slint::ModelRc<T>) -> Vec<T> {
    (0..model.row_count())
        .filter_map(|i| model.row_data(i))
        .collect()
}

/// The row of the Albums list with this name.
fn album_row(ui: &Main, name: &str) -> Result<i32, Box<dyn Error>> {
    let rows = global_rows(ui.global::<Organizer>().get_albums());
    let row = rows
        .iter()
        .position(|r| r.name.as_str() == name)
        .ok_or("no such album")?;
    Ok(i32::try_from(row)?)
}

/// Fills the name dialog that a command opened and presses Enter in it, which saves and closes it.
fn name_it(ui: &Main, name: &str, categories: &str) -> Outcome {
    let organizer = ui.global::<Organizer>();
    organizer.set_name(name.into());
    organizer.set_categories(categories.into());
    slint::platform::update_timers_and_animations();
    press(ui, &[], "\n");
    let problem = organizer.get_problem();
    if problem.is_empty() {
        Ok(())
    } else {
        Err(problem.to_string().into())
    }
}

/// The star, Browse → Tags and Dates on the folder's photos.
fn check_favorites_and_browse(ui: &Main) -> Outcome {
    let organizer = ui.global::<Organizer>();
    let picks = global_rows(organizer.get_picks());
    assert_eq!(picks.len(), 1, "every store starts with Favorites");
    assert!(picks[0].favorites);
    assert_eq!(
        global_rows(picks[0].albums.clone()),
        ["Travel", "Family", "Nature"]
    );
    ui.invoke_browser_pick(0, false, false);
    press(ui, &[], ".");
    assert!(
        ui.get_browser_rows()
            .row_data(0)
            .is_some_and(|r| r.favorite),
        "the star shows"
    );
    assert!(organizer.get_starred());
    press(ui, &[Key::Alt], "4");
    assert_eq!(organizer.get_browse(), 3, "Alt+4 lists the tags");
    let tags = global_rows(organizer.get_tags());
    assert_eq!(
        tags.iter()
            .map(|t| (t.name.to_string(), t.count))
            .collect::<Vec<_>>(),
        [("Sea".to_string(), 2)]
    );
    organizer.invoke_open_tag(0);
    assert_eq!(organizer.get_browse(), 0);
    assert_eq!(ui.get_browser_filter_label().as_str(), "Tagged Sea");
    assert_eq!(names(ui), ["pick-02.jpg", "trip-01.jpg"]);
    ui.invoke_clear_filter();
    press(ui, &[Key::Alt], "5");
    let years = global_rows(organizer.get_dates());
    assert_eq!(years.len(), 1, "every photo was written this year");
    assert_eq!(years[0].count, 3);
    organizer.invoke_toggle_date(0);
    let open = global_rows(organizer.get_dates());
    assert!(
        open.len() >= 2 && open[1].depth == 1,
        "an open year lists its months"
    );
    organizer.invoke_open_date(1);
    assert_eq!(names(ui).len(), 3);
    assert!(ui.get_browser_filter_label().starts_with("Photos of "));
    ui.invoke_clear_filter();
    Ok(())
}

/// Albums from the selection, Add to album, a collection, links that follow a rename, missing
/// photos, All favorites, and deleting an album; every list file stays in `store`.
fn check_albums(ui: &Main, base: &Path, store: &Path) -> Outcome {
    let organizer = ui.global::<Organizer>();
    ui.invoke_browser_pick(1, false, false);
    ui.invoke_browser_pick(2, true, false);
    organizer.set_choice_collection(-1);
    ui.invoke_run(Command::NewAlbum);
    name_it(ui, "Holiday", "Sea, Summer")?;
    ui.invoke_browser_pick(0, false, false);
    organizer.set_choice_collection(0);
    organizer.set_choice_album(0);
    ui.invoke_run(Command::AddToAlbum);
    // The chosen photo dragged from the list onto an album of the side panel goes into it.
    let shelf = global_rows(organizer.get_shelf());
    let nature = shelf
        .iter()
        .position(|row| row.album && row.name.as_str() == "Nature")
        .ok_or("no Nature row on the shelf")?;
    organizer.invoke_drag_started(0);
    organizer.invoke_drop_on_shelf(i32::try_from(nature)?);
    assert!(
        ui.get_browser_status()
            .starts_with("Added 1 file to Nature"),
        "{}",
        ui.get_browser_status()
    );
    organizer.invoke_drag_started(0);
    organizer.invoke_drop_on_shelf(i32::try_from(nature)?);
    assert!(ui.get_browser_status().contains("already"), "once only");
    press(ui, &[Key::Alt], "2");
    assert_eq!(organizer.get_browse(), 1, "Alt+2 lists the albums");
    let rows = global_rows(organizer.get_albums());
    assert_eq!(
        rows.iter().map(|r| r.name.to_string()).collect::<Vec<_>>(),
        ["Family", "Holiday", "Nature", "Travel"]
    );
    let holiday = &rows[1];
    assert!(holiday.detail.starts_with("2 photos") && holiday.categories.as_str() == "Sea, Summer");
    assert!(
        rows[3].detail.starts_with("1 photo"),
        "Travel holds the photo added to it"
    );
    organizer.invoke_open_album(album_row(ui, "Holiday")?);
    // The worker checks the links first.
    wait(ui, "the album", |ui| {
        ui.get_browser_location().as_str() == "Holiday"
    })?;
    assert_eq!(organizer.get_browse(), 0);
    assert!(organizer.get_in_album());
    assert_eq!(ui.get_browser_location().as_str(), "Holiday");
    assert_eq!(names(ui), ["pick-02.jpg", "trip-01.jpg"]);
    ui.invoke_browser_select(0);
    assert!(ui.invoke_rename_file("sea.jpg".into()).is_empty());
    let lists: Vec<String> = std::fs::read_dir(store.join("albums"))?
        .filter_map(|e| std::fs::read_to_string(e.ok()?.path()).ok())
        .collect();
    assert!(
        lists.iter().any(|t| t.contains("/sea.jpg")),
        "the album follows the rename"
    );
    assert!(!lists.iter().any(|t| t.contains("/pick-02.jpg")));
    std::fs::rename(
        base.join("trip-01.jpg"),
        base.join("Album").join("trip-01.jpg"),
    )?;
    press(ui, &[Key::Alt], "2");
    organizer.invoke_open_album(album_row(ui, "Holiday")?);
    wait(ui, "the album again", |ui| {
        ui.global::<Organizer>().get_missing() == 1
    })?;
    assert_eq!(
        organizer.get_missing(),
        1,
        "a file moved outside Medley shows as missing"
    );
    let missing = global_rows(ui.get_browser_rows());
    assert!(
        missing
            .iter()
            .any(|r| r.name.as_str() == "trip-01.jpg" && r.dims.as_str() == "Missing")
    );
    ui.invoke_browser_select(0);
    ui.invoke_run(Command::RemoveFromAlbum);
    assert_eq!(
        names(ui),
        ["trip-01.jpg"],
        "taken out of the album, the file stays"
    );
    assert!(base.join("sea.jpg").is_file());
    // A file dropped on the open album goes into it and shows at once, with no Save.
    ui.invoke_browser_drop(base.join("sea.jpg").to_string_lossy().as_ref().into());
    wait(ui, "the dropped file in the album", |ui| {
        names(ui).len() == 2
    })?;
    assert!(names(ui).iter().any(|n| n == "sea.jpg"));
    assert!(organizer.get_in_album(), "the album still shows");
    let lists: Vec<String> = std::fs::read_dir(store.join("albums"))?
        .filter_map(|e| std::fs::read_to_string(e.ok()?.path()).ok())
        .collect();
    assert!(
        lists.iter().any(|t| t.contains("/sea.jpg")),
        "the album keeps the dropped file"
    );
    check_collections(ui)
}

/// A new collection, an album moved into it, All favorites, the Collections panel and a deleted
/// album.
fn check_collections(ui: &Main) -> Outcome {
    let organizer = ui.global::<Organizer>();
    press(ui, &[Key::Alt], "3");
    assert_eq!(organizer.get_browse(), 2, "Alt+3 lists the collections");
    ui.invoke_run(Command::NewCollection);
    name_it(ui, "Trips", "")?;
    let collections = global_rows(organizer.get_collections());
    assert_eq!(
        collections
            .iter()
            .map(|c| c.name.to_string())
            .collect::<Vec<_>>(),
        ["Favorites", "Trips"]
    );
    assert!(
        !collections[0].menu,
        "Favorites cannot be renamed or deleted"
    );
    press(ui, &[Key::Alt], "2");
    assert!(organizer.invoke_album_menu(1, album_row(ui, "Holiday")?));
    organizer.set_choice_collection(1);
    ui.invoke_run(Command::PlaceAlbum);
    let shelf = global_rows(organizer.get_shelf());
    let trips = shelf
        .iter()
        .position(|r| r.name.as_str() == "Trips")
        .ok_or("no Trips row")?;
    assert_eq!(
        shelf[trips + 1].name.as_str(),
        "Holiday",
        "the panel lists the album under it"
    );
    assert_eq!(shelf[trips + 1].depth, 1);
    organizer.invoke_open_collection(0);
    let favorites = global_rows(organizer.get_albums());
    assert_eq!(favorites[0].name.as_str(), "All favorites");
    organizer.invoke_open_album(0);
    wait(ui, "every favorite", |ui| {
        ui.get_browser_location().as_str() == "All favorites"
    })?;
    assert_eq!(
        names(ui),
        ["pick-01.jpg"],
        "every starred photo, with or without a category"
    );
    press(ui, &[], Key::F8);
    assert!(
        !ui.get_collections_visible(),
        "F8 hides the Collections panel"
    );
    press(ui, &[], Key::F8);
    press(ui, &[Key::Alt], "1");
    assert_eq!(organizer.get_browse(), 0);
    // The Library menu lists the shelf's albums, each with its collection, and its commands act
    // on the one chosen there.
    let listed = global_rows(organizer.invoke_library_list(false));
    let holiday = listed
        .iter()
        .position(|name| name == "Holiday — Trips")
        .ok_or_else(|| format!("no Holiday in {listed:?}"))?;
    assert!(organizer.invoke_library_choose(false, i32::try_from(holiday)?));
    assert!(
        global_rows(organizer.get_places())
            .iter()
            .any(|name| name == "Trips"),
        "the collections it can move to"
    );
    assert!(!organizer.invoke_library_choose(false, 99), "no such row");
    let listed = global_rows(organizer.invoke_library_list(true));
    assert!(
        listed.iter().any(|name| name == "Trips") && !listed.iter().any(|name| name == "Favorites"),
        "{listed:?}"
    );
    // Last, as the plan dialog stays open when the test confirms in its place.
    press(ui, &[Key::Alt], "2");
    assert!(organizer.invoke_album_menu(1, album_row(ui, "Holiday")?));
    ui.invoke_run(Command::DeleteAlbum);
    assert!(organizer.get_plan_title().contains("Holiday"));
    organizer.invoke_confirm_plan();
    assert!(
        album_row(ui, "Holiday").is_err(),
        "the album's list is gone"
    );
    Ok(())
}

/// Ctrl+' shows the grid, the Grid menu ticks its size, and Ctrl+[ and Ctrl+] halve and double
/// it within its range; the Russian layout's keys work alike.
fn check_grid(ui: &Main) -> Outcome {
    let grid = ui.global::<PhotoGrid>();
    assert!(!grid.get_shown(), "the grid starts hidden");
    press(ui, &[Key::Control], "'");
    assert!(grid.get_shown(), "Ctrl+' shows the grid");
    ui.invoke_run(Command::Grid16);
    assert_eq!(grid.get_size(), 16);
    press(ui, &[Key::Control], "[");
    assert_eq!(grid.get_size(), 8, "Ctrl+[ halves the grid");
    press(ui, &[Key::Control], "ъ");
    assert_eq!(grid.get_size(), 16, "Ctrl+] doubles it, in either layout");
    let menus = ui.global::<MenuRows>();
    menus.invoke_open_menu(3);
    let grid_row = global_rows(menus.get_top())
        .into_iter()
        .find(|r| r.command == Command::GridSize)
        .ok_or("View has no Grid")?;
    menus.invoke_open_sub(grid_row);
    let ticked: Vec<_> = global_rows(menus.get_sub())
        .into_iter()
        .filter(|r| r.checked)
        .map(|r| r.command)
        .collect();
    assert_eq!(ticked, [Command::ShowGrid, Command::Grid16]);
    grid.set_size(2);
    ui.invoke_run(Command::GridSmaller);
    assert_eq!(grid.get_size(), 2, "never below two pixels");
    grid.set_size(1024);
    ui.invoke_run(Command::GridLarger);
    assert_eq!(grid.get_size(), 1024, "never above 1024 pixels");
    assert_eq!(
        (grid.get_smallest(), grid.get_largest()),
        crate::settings::GRID_RANGE,
        "the window and the settings file keep the same range"
    );
    press(ui, &[Key::Control], "э");
    assert!(!grid.get_shown(), "Ctrl+' hides it again");
    grid.set_size(32);
    Ok(())
}

/// The window's sliders at rest are the editor's neutral settings: what Slint starts from and
/// what Rust takes as "no change" are the same.
fn check_rest_values(ui: &Main) {
    use crate::media::edit::{Adjust, Levels};
    use library::{adjust_of, levels_of};
    assert_eq!(adjust_of(&ui.get_tone()), Adjust::default());
    assert_eq!(levels_of(&ui.get_levels()), Levels::default());
    assert_eq!(ui.get_replacing().tolerance, 20.0);
}

/// P turns the eyedropper on over the large photo; the pointer reads a pixel, a click keeps it.
fn check_pixel_info(ui: &Main) -> Outcome {
    let view = ui.get_browser_view();
    ui.invoke_browser_select(0);
    wait(ui, "the photo's own width", |ui| ui.get_photo_width() > 0)?;
    let info = ui.global::<PixelInfo>();
    press(ui, &[], "p");
    assert!(
        info.get_on() && ui.get_browser_view() == 3,
        "P shows the large photo"
    );
    info.invoke_probe(0.5, 0.5);
    let text = info.get_text();
    assert!(text.starts_with("x ") && text.contains(" · #"), "{text}");
    info.invoke_probe(1.5, 0.5);
    assert_eq!(info.get_text(), "", "nothing outside the photo");
    info.invoke_pick(0.25, 0.25);
    info.invoke_pick(0.25, 0.25);
    assert_eq!(
        info.get_picked().row_count(),
        1,
        "the same colour is kept once"
    );
    press(ui, &[], "з");
    assert!(!info.get_on(), "P in the Russian layout turns it off");
    ui.set_browser_view(view);
    Ok(())
}

/// M measures on the large photo: a line drawn with the pointer, its scale set by hand, and
/// Delete that takes the line and never the file.
#[cfg(feature = "medical")]
fn check_measure(ui: &Main, base: &Path) -> Outcome {
    use super::Measure;
    let view = ui.get_browser_view();
    ui.set_browser_view(3);
    ui.invoke_browser_select(1);
    ui.global::<PixelInfo>().set_on(true);
    let measure = ui.global::<Measure>();
    press(ui, &[], "m");
    assert!(measure.get_on(), "M opens the tools");
    assert!(
        !ui.global::<PixelInfo>().get_on(),
        "one tool at a time takes the pointer"
    );
    wait(ui, "the scale", |ui| {
        let measure = ui.global::<Measure>();
        measure.get_ready() && measure.get_scale().contains("in pixels")
    })?;
    assert_eq!((measure.get_width(), measure.get_height()), (64.0, 48.0));
    // Dragged with the pointer itself, over the middle of the photo.
    let size = ui.window().size().to_logical(ui.window().scale_factor());
    let at = |by: f32| slint::LogicalPosition::new(size.width / 2.0 + by, size.height / 2.0);
    let button = slint::platform::PointerEventButton::Left;
    let window = ui.window();
    window.dispatch_event(WindowEvent::PointerMoved {
        position: at(-40.0),
    });
    window.dispatch_event(WindowEvent::PointerPressed {
        position: at(-40.0),
        button,
    });
    window.dispatch_event(WindowEvent::PointerMoved { position: at(40.0) });
    window.dispatch_event(WindowEvent::PointerReleased {
        position: at(40.0),
        button,
    });
    assert_eq!(measure.get_figures().row_count(), 1, "one line was drawn");
    let label = || {
        measure
            .get_figures()
            .row_data(0)
            .map(|figure| figure.label.to_string())
            .unwrap_or_default()
    };
    assert!(label().ends_with(" px"), "{}", label());
    assert!(measure.get_length_chosen(), "a line just drawn is chosen");
    measure.set_asking(true);
    measure.set_known("nothing".into());
    measure.invoke_set_scale();
    assert!(measure.get_asking() && !measure.get_problem().is_empty());
    measure.set_known("5 cm".into());
    measure.invoke_set_scale();
    assert!(!measure.get_asking() && measure.get_own_scale());
    assert_eq!(label(), "50.0 mm");
    // Another photo has no figures; back at the first, they are there again.
    ui.invoke_browser_select(2);
    assert!(
        measure.get_over() && !measure.get_ready(),
        "the tools stay while the next photo is read"
    );
    press(ui, &[], Key::Delete);
    assert_eq!(
        ui.get_browser_rows().row_count(),
        3,
        "and Delete stays theirs"
    );
    wait(ui, "the next photo", |ui| {
        ui.global::<Measure>().get_ready()
    })?;
    assert_eq!(measure.get_figures().row_count(), 0);
    assert!(
        !measure.get_own_scale(),
        "the scale is the first photo's own"
    );
    ui.invoke_browser_select(1);
    wait(ui, "the measured photo", |ui| {
        ui.global::<Measure>().get_ready()
    })?;
    assert_eq!(label(), "50.0 mm");
    // Chosen by a press on it, it goes with Delete, and the file stays.
    window.dispatch_event(WindowEvent::PointerPressed {
        position: at(10.0),
        button,
    });
    window.dispatch_event(WindowEvent::PointerReleased {
        position: at(10.0),
        button,
    });
    assert!(measure.get_chosen(), "a press on the line chooses it");
    for _ in 0..2 {
        press(ui, &[], Key::Delete);
        assert_eq!(measure.get_figures().row_count(), 0);
    }
    assert_eq!(ui.get_browser_rows().row_count(), 3);
    assert!(
        base.join("beach.jpg").exists(),
        "Delete never means the file"
    );
    measure.invoke_reset_scale();
    // An arrow asks for its words at once; a note without any goes.
    let drag = |from: f32, to: f32| {
        window.dispatch_event(WindowEvent::PointerPressed {
            position: at(from),
            button,
        });
        window.dispatch_event(WindowEvent::PointerMoved { position: at(to) });
        window.dispatch_event(WindowEvent::PointerReleased {
            position: at(to),
            button,
        });
    };
    measure.invoke_pick(5);
    drag(-40.0, 40.0);
    assert!(measure.get_writing(), "an arrow is there for its words");
    measure.set_words("a gull".into());
    measure.invoke_written();
    assert_eq!((label().as_str(), measure.get_writing()), ("a gull", false));
    measure.invoke_pick(6);
    drag(90.0, 90.0);
    assert!(measure.get_writing() && measure.get_figures().row_count() == 2);
    // Drawn, the line for the words has the keys, and Esc there leaves only it.
    ui.window().take_snapshot()?;
    press(ui, &[], Key::Escape);
    assert!(!measure.get_writing() && measure.get_on());
    assert_eq!(measure.get_figures().row_count(), 1);
    press(ui, &[], Key::Escape);
    press(ui, &[], Key::Escape);
    assert!(!measure.get_on(), "Esc closes the tools");
    assert_eq!(measure.get_marks(), "1 mark");
    measure.invoke_show_marks();
    assert!(measure.get_on());
    measure.invoke_clear();
    measure.invoke_pick(0);
    press(ui, &[], Key::Escape);
    assert!(!measure.get_on() && measure.get_marks().is_empty());
    ui.set_browser_view(view);
    Ok(())
}

/// File → Recent lists the opened folder, and Clear list empties it.
fn check_recent(ui: &Main, base: &Path) -> Outcome {
    let menus = ui.global::<MenuRows>();
    let recent = || {
        menus.invoke_open_menu(1);
        global_rows(menus.get_top())
            .into_iter()
            .find(|r| r.command == Command::Recent)
    };
    let row = recent().ok_or("File has no Recent")?;
    assert!(row.sub && row.enabled, "the opened folder is in Recent");
    menus.invoke_open_sub(row);
    let rows = global_rows(menus.get_sub());
    let name = base.file_name().ok_or("no folder name")?.to_string_lossy();
    assert!(rows[0].text.ends_with(name.as_ref()), "{:?}", rows[0].text);
    assert_eq!(rows.last().map(|r| r.command), Some(Command::ClearRecent));
    // A photo that is gone is marked and can leave the list.
    super::recent::opened(crate::recent::Kind::Photo, &base.join("gone.jpg"));
    menus.invoke_open_sub(recent().ok_or("File has no Recent")?);
    let gone = global_rows(menus.get_sub())
        .into_iter()
        .next()
        .ok_or("Recent is empty")?;
    assert!(
        gone.sub && gone.text.ends_with("gone.jpg (not found)"),
        "{:?}",
        gone.text
    );
    menus.invoke_open_leaf(gone);
    let remove = global_rows(menus.get_leaf())
        .into_iter()
        .next()
        .ok_or("no Remove from list")?;
    assert_eq!(remove.text, "Remove from list");
    menus.invoke_chosen(remove);
    assert_eq!(
        ui.invoke_recent_files().row_count(),
        1,
        "only the folder is left"
    );
    ui.invoke_run(Command::ClearRecent);
    assert!(
        recent().is_some_and(|r| !r.enabled),
        "an empty Recent is greyed out"
    );
    Ok(())
}

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "the menus differ where the system features have no backend yet"
)]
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
        // Laid out at a desk size, so the wheel finds the photo under the pointer.
        ui.window().set_size(slint::LogicalSize::new(1200.0, 800.0));
        ui.set_thumbnail_cache(false);
        // A hidden window pauses its thumbnail and facts threads.
        ui.show()?;
        // Album lists go to a hidden folder of the test folder, never to the person's own.
        let store = base.join(".medley-albums");
        super::commands::wire(&ui);
        super::slides::wire(&ui);
        super::preferences::wire_recent(&ui);
        let _viewer = library::wire(
            &ui,
            Vec::new(),
            Rc::new(move |path| seen.borrow_mut().push(path)),
            Some(crate::albums::Store::at(store.clone())),
        )?;
        check_rest_values(&ui);
        check_theme(&ui)?;
        check_listing_and_grouping(&ui, &base)?;
        check_recent(&ui, &base)?;
        check_grid(&ui)?;
        check_pixel_info(&ui)?;
        #[cfg(feature = "medical")]
        check_measure(&ui, &base)?;
        lists::check_sorting(&ui)?;
        lists::check_filters(&ui)?;
        details::check_bars(&ui)?;
        details::check_features(&ui)?;
        details::check_properties(&ui)?;
        check_keys(&ui)?;
        check_editing(&ui)?;
        check_signature(&ui)?;
        check_rename(&ui, &base)?;
        details::check_properties_after_rename(&ui)?;
        check_selection(&ui)?;
        check_compare(&ui)?;
        check_canvas(&ui)?;
        check_favorites_and_browse(&ui)?;
        check_albums(&ui, &base, &store)?;
        details::check_properties_key(&ui)?;
        Ok(())
    })();
    std::fs::remove_dir_all(&base)?;
    assert!(
        opened.borrow().is_empty(),
        "nothing opened a window by itself"
    );
    result
}

/// Photos of the large folder; each month of 2024 gets 250.
const MANY: usize = 3000;

/// A new folder of `MANY` tiny JPEG photos, photo `n` taken in month `n % 12 + 1` of 2024.
fn many_photos() -> Result<PathBuf, Box<dyn Error>> {
    use crate::media::exif::tests::{text, tiff};
    let base = crate::files::scratch_folder("many");
    let mut plain = std::io::Cursor::new(Vec::new());
    image::DynamicImage::new_rgb8(16, 12).write_to(&mut plain, image::ImageFormat::Jpeg)?;
    let plain = plain.into_inner();
    for n in 0..MANY {
        let taken = format!("2024:{:02}:10 10:00:00", n % 12 + 1);
        let block = tiff(&[vec![(0x0132, text(&taken))]]);
        let mut file = plain[..2].to_vec();
        file.extend([0xFF, 0xE1]);
        file.extend(u16::try_from(block.len() + 8)?.to_be_bytes());
        file.extend(b"Exif\0\0");
        file.extend(&block);
        file.extend(&plain[2..]);
        std::fs::write(base.join(format!("photo-{n:04}.jpg")), file)?;
    }
    Ok(base)
}

/// Draws the window once, which builds what shows and lets the gallery report its view.
fn render(ui: &Main) -> Outcome {
    slint::platform::update_timers_and_animations();
    ui.window().take_snapshot()?;
    Ok(())
}

/// The rows whose thumbnail is held, by position.
fn held(ui: &Main) -> Vec<usize> {
    let rows = ui.get_browser_rows();
    (0..rows.row_count())
        .filter(|i| rows.row_data(*i).is_some_and(|r| r.thumb.size().width > 0))
        .collect()
}

/// The photos of the lines Slint builds now.
fn built(ui: &Main) -> Vec<usize> {
    let lines = ui.get_browser_lines();
    (0..lines.row_count())
        .filter_map(|i| lines.row_data(i))
        .filter(|line| !line.heading)
        .flat_map(|line| {
            let first = usize::try_from(line.first).unwrap_or_default();
            first..first + usize::try_from(line.count).unwrap_or_default()
        })
        .collect()
}

/// At most this many thumbnails stay in memory for the large folder: a few screens of tiles.
const HELD_LIMIT: usize = 200;

#[test]
fn a_folder_of_thousands_of_photos_keeps_elements_and_thumbnails_bounded() -> Outcome {
    match slint::platform::set_platform(Box::new(Headless)) {
        Ok(()) | Err(slint::platform::SetPlatformError::AlreadySet) => {}
        Err(error) => return Err(error.into()),
    }
    let base = many_photos()?;
    let result = (|| -> Outcome {
        let (ui, _viewer) = wired(None, Some(PhysicalSize::new(1280, 900)))?;
        ui.invoke_browser_drop(base.to_string_lossy().as_ref().into());
        wait(&ui, "the listing", |ui| {
            ui.get_browser_rows().row_count() == MANY
        })?;
        ui.invoke_run(Command::GroupMonth);
        wait(&ui, "the dates of all photos", |ui| {
            ui.get_browser_groups().row_count() == 12
        })?;
        render(&ui)?;
        check_top_of_folder(&ui)?;
        check_end_of_folder(&ui)?;
        check_line_moves(&ui)?;
        Ok(())
    })();
    std::fs::remove_dir_all(&base)?;
    result
}

fn check_top_of_folder(ui: &Main) -> Outcome {
    let groups = ui.get_browser_groups();
    assert!(groups.iter().all(|g| g.count == 250), "250 photos a month");
    assert_eq!(
        groups.row_data(0).map(|g| g.title.to_string()),
        Some("January 2024".into())
    );
    let lines = ui.get_browser_lines();
    assert!(
        lines.row_data(0).is_some_and(|l| l.heading),
        "the first line is a heading"
    );
    assert!(lines.row_count() < 40, "{} lines built", lines.row_count());
    let shown = built(ui);
    wait(ui, "the thumbnails in view", |ui| {
        let held = held(ui);
        shown.iter().take(6).all(|photo| held.contains(photo))
    })?;
    assert!(held(ui).len() <= HELD_LIMIT);
    Ok(())
}

fn check_end_of_folder(ui: &Main) -> Outcome {
    press(ui, &[], Key::End);
    assert_eq!(ui.get_browser_selected(), 2999);
    render(ui)?;
    assert!(
        ui.get_browser_scroll() < -10_000.0,
        "the view moved to the end"
    );
    assert!(built(ui).contains(&2999), "the last photo's line is built");
    assert!(ui.get_browser_lines().row_count() < 40);
    wait(ui, "the last thumbnail", |ui| held(ui).contains(&2999))?;
    wait(ui, "the first thumbnails to go", |ui| {
        !held(ui).contains(&0)
    })?;
    let held = held(ui);
    assert!(held.len() <= HELD_LIMIT, "{} thumbnails held", held.len());
    assert!(
        held.iter().all(|photo| *photo > 2500),
        "only those near the view stay"
    );
    // A search from the end of the folder leaves few photos: the view comes back to them.
    ui.set_query("photo-00".into());
    ui.invoke_browser_filter();
    assert_eq!(ui.get_browser_rows().row_count(), 100);
    assert!(
        ui.get_browser_lines().row_count() > 0,
        "the found photos are built"
    );
    assert!(ui.get_browser_scroll() > -ui.get_browser_lines_height());
    ui.set_query("".into());
    ui.invoke_browser_filter();
    press(ui, &[], Key::Home);
    assert_eq!(ui.get_browser_selected(), 0);
    render(ui)?;
    assert!(ui.get_browser_scroll() > -1.0, "back at the top");
    Ok(())
}

fn check_line_moves(ui: &Main) -> Outcome {
    let lines = ui.get_browser_lines();
    let columns = lines
        .iter()
        .find(|line| !line.heading)
        .map_or(1, |line| usize::try_from(line.count).unwrap_or(1));
    assert!(columns > 1, "the grid has columns");
    ui.invoke_browser_select(1);
    ui.invoke_browser_go_lines(1, 0);
    assert_eq!(
        usize::try_from(ui.get_browser_selected())?,
        1 + columns,
        "down one line"
    );
    // The last line of January starts here; one line down is the first photo of February.
    let last = 250 - (249 % columns + 1);
    ui.invoke_browser_select(i32::try_from(last)?);
    ui.invoke_browser_go_lines(1, 0);
    assert_eq!(ui.get_browser_selected(), 250, "down across the heading");
    ui.invoke_browser_go_lines(-1, 0);
    assert_eq!(
        usize::try_from(ui.get_browser_selected())?,
        last,
        "and back up"
    );
    ui.invoke_browser_go_lines(0, 1);
    assert!(
        usize::try_from(ui.get_browser_selected())? > 250,
        "a page down"
    );
    let path = ui.get_browser_path();
    ui.invoke_run(Command::GroupNone);
    assert_eq!(
        ui.get_browser_path(),
        path,
        "the selection stays when the groups go"
    );
    assert!(ui.get_browser_lines().iter().all(|line| !line.heading));
    Ok(())
}
