//! Split view in the real window: the second gallery starts in the main side's folder with
//! thumbnails, keeps a selection of its own, copies its photos across to the main side's folder,
//! takes the main side's photos after the move plan is confirmed, and closes again.
use super::super::{Command, Main, Organizer, Split, library};
use super::{Headless, Outcome, folder, names, wait};
use slint::{ComponentHandle, Model};
use std::rc::Rc;

fn tiles(ui: &Main) -> Vec<String> {
    let tiles = ui.global::<Split>().get_tiles();
    tiles.iter().map(|tile| tile.name.to_string()).collect()
}

#[test]
fn split_view_shows_a_second_folder_and_moves_photos_between_the_sides() -> Outcome {
    match slint::platform::set_platform(Box::new(Headless)) {
        Ok(()) | Err(slint::platform::SetPlatformError::AlreadySet) => {}
        Err(error) => return Err(error.into()),
    }
    let base = folder()?;
    let other = base.join("Album");
    std::fs::copy(base.join("forest.jpg"), other.join("lake.jpg"))?;
    let result = (|| -> Outcome {
        let ui = Main::new()?;
        ui.set_thumbnail_cache(false);
        ui.show()?;
        super::super::commands::wire(&ui);
        let _viewer = library::wire(
            &ui,
            Vec::new(),
            Rc::new(|_| {}),
            Some(crate::albums::Store::at(base.join(".medley-albums"))),
        )?;
        let split = ui.global::<Split>();
        ui.invoke_browser_drop(base.to_string_lossy().as_ref().into());
        wait(&ui, "the listing", |ui| {
            ui.get_browser_rows().row_count() == 3
        })?;
        ui.invoke_run(Command::SplitHorizontal);
        assert_eq!(split.get_mode(), 1, "side by side");
        wait(&ui, "the second gallery", |ui| tiles(ui).len() == 3)?;
        assert_eq!(tiles(&ui), ["beach copy.jpg", "beach.jpg", "forest.jpg"]);
        assert!(
            !split.get_can_give() && !split.get_can_take(),
            "nothing goes across while both sides show one folder"
        );
        split.invoke_shown(0, 3);
        wait(&ui, "the thumbnails of the second gallery", |ui| {
            ui.global::<Split>()
                .get_tiles()
                .iter()
                .all(|tile| tile.thumb.size().width > 0)
        })?;
        // Its own order and selection.
        split.set_sort(2);
        split.set_descending(true);
        split.invoke_order_changed();
        split.set_sort(0);
        split.set_descending(false);
        split.invoke_order_changed();
        split.invoke_click(0, false, false);
        split.invoke_click(2, false, true);
        assert_eq!(split.get_marked(), 3, "a Shift+click marks the run");
        split.invoke_click(1, true, false);
        assert_eq!(split.get_marked(), 2, "a Ctrl+click takes one out");
        assert_eq!(ui.get_menu_state().marked, 0, "the main side keeps its own");
        // The main side opens the subfolder; the second gallery stays where it was.
        ui.invoke_browser_drop(other.to_string_lossy().as_ref().into());
        wait(&ui, "the subfolder", |ui| names(ui) == ["lake.jpg"])?;
        assert!(split.get_can_give() && split.get_can_take());
        split.invoke_copy_across();
        wait(&ui, "the copies on the main side", |ui| {
            ui.get_browser_rows().row_count() == 3
        })?;
        assert!(base.join("forest.jpg").is_file(), "a copy leaves the photo");
        assert!(other.join("beach copy.jpg").is_file());
        // The main side's photo goes across after its plan.
        ui.invoke_browser_select(
            names(&ui)
                .iter()
                .position(|name| name == "lake.jpg")
                .and_then(|i| i32::try_from(i).ok())
                .ok_or("no lake.jpg")?,
        );
        ui.invoke_run(Command::MoveAcross);
        let organizer = ui.global::<Organizer>();
        assert!(
            organizer.get_plan_title().contains("Move 1 photo"),
            "{}",
            organizer.get_plan_title()
        );
        organizer.invoke_confirm_plan();
        wait(&ui, "the moved photo in the second gallery", |ui| {
            tiles(ui).contains(&"lake.jpg".to_owned())
        })?;
        wait(&ui, "the main side without it", |ui| {
            !names(ui).contains(&"lake.jpg".to_owned())
        })?;
        assert!(base.join("lake.jpg").is_file());
        ui.invoke_run(Command::SplitHorizontal);
        assert_eq!(split.get_mode(), 0, "the ticked row closes the split");
        Ok(())
    })();
    std::fs::remove_dir_all(&base)?;
    result
}
