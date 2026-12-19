//! Faces in the real window, on portraits named by `MEDLEY_FACE_PHOTOS` (two of one person, then
//! one of another), with the face models in their folder: People makes two people, Find photos
//! with this face finds the first person's two photos, and Auto by content turns a photo lying on
//! its side upright. Started by hand: it needs the models and the portraits.
use super::super::{Command, Organizer};
use super::{Headless, Outcome, wait};
use slint::{ComponentHandle, Model};

#[test]
#[ignore = "needs the face models and portraits; start it by hand"]
fn people_find_face_and_auto_rotate_work_on_portraits() -> Outcome {
    match slint::platform::set_platform(Box::new(Headless)) {
        Ok(()) | Err(slint::platform::SetPlatformError::AlreadySet) => {}
        Err(error) => return Err(error.into()),
    }
    let list = std::env::var("MEDLEY_FACE_PHOTOS")?;
    let photos: Vec<&str> = list.split(':').collect();
    let base = std::env::temp_dir().join(format!("medley-faces-{}", std::process::id()));
    std::fs::create_dir_all(&base)?;
    for (i, photo) in photos.iter().enumerate() {
        std::fs::copy(photo, base.join(format!("{i}.jpg")))?;
    }
    // The first photo again, lying on its side.
    image::open(photos[0])?
        .rotate270()
        .save(base.join("3-side.jpg"))?;
    let result = (|| -> Outcome {
        let (ui, _viewer) = super::wired(&base.join(".medley-albums"), None)?;
        ui.invoke_browser_drop(base.to_string_lossy().as_ref().into());
        wait(&ui, "the listing", |ui| {
            ui.get_browser_rows().row_count() == 4
        })?;
        ui.invoke_run(Command::BrowsePeople);
        wait(&ui, "the people", |ui| {
            ui.global::<Organizer>().get_people().row_count() > 0
        })?;
        let people: Vec<(String, i32)> = ui
            .global::<Organizer>()
            .get_people()
            .iter()
            .map(|r| (r.name.to_string(), r.count))
            .collect();
        // The photo on its side shows no face until it is turned.
        assert_eq!(people, [("Person 1".into(), 2), ("Person 2".into(), 1)]);
        ui.global::<Organizer>().invoke_open_person(0);
        assert_eq!(
            ui.get_browser_rows().row_count(),
            2,
            "Person 1 shows two photos"
        );
        // Named on its photos, the person shows by name; the search box finds them by it, and
        // the name kept beside the albums recognizes them in the next search.
        let organizer = ui.global::<Organizer>();
        assert!(organizer.get_person_open() && !organizer.get_person_named());
        organizer.invoke_person_act(0);
        organizer.set_person_first("Ann".into());
        organizer.set_person_last("Lee".into());
        organizer.invoke_person_save();
        assert!(organizer.get_person_named());
        assert_eq!(ui.get_browser_filter_label().as_str(), "Ann Lee");
        let kept = std::fs::read_to_string(base.join(".medley-albums").join("people.txt"))?;
        assert!(kept.contains("Ann\tLee"), "{kept}");
        ui.invoke_clear_filter();
        ui.set_query("ann lee".into());
        ui.invoke_browser_filter();
        assert_eq!(
            ui.get_browser_rows().row_count(),
            2,
            "the search finds them by name"
        );
        ui.set_query("".into());
        ui.invoke_browser_filter();
        ui.invoke_run(Command::BrowsePeople);
        wait(&ui, "the people again", |ui| {
            ui.global::<Organizer>()
                .get_people()
                .iter()
                .any(|r| r.name.as_str() == "Ann Lee")
        })?;
        ui.global::<Organizer>().invoke_open_person(0);
        ui.invoke_clear_filter();
        ui.invoke_browser_select(2);
        ui.invoke_run(Command::FindFace);
        wait(&ui, "the photos with the face", |ui| {
            ui.get_browser_filter_label().as_str() == "Photos with this face"
        })?;
        assert_eq!(
            ui.get_browser_rows().row_count(),
            1,
            "the other person is alone"
        );
        ui.invoke_clear_filter();
        ui.invoke_browser_select(3);
        ui.invoke_run(Command::RotateAuto);
        wait(&ui, "the turn", |ui| {
            ui.get_browser_status().contains("upright")
        })?;
        assert!(
            ui.get_browser_status().starts_with("Turned"),
            "{}",
            ui.get_browser_status()
        );
        Ok(())
    })();
    std::fs::remove_dir_all(&base)?;
    result
}
