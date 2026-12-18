//! The shelves in the real window: a track goes into a new album on the Music shelf and a book
//! into one on the Books shelf, each shelf counts its files, a click on a shelf shows its
//! collections, and an album of music opens in Music.
use super::super::{Books, Command, Main, Music, Organizer, library};
use super::{Headless, Outcome, wait};
use slint::{ComponentHandle, Model};
use std::rc::Rc;

/// A WAV file of a tenth of a second of silence, 8 kHz mono.
fn wav() -> Vec<u8> {
    let samples = 800_u32;
    let mut bytes = b"RIFF".to_vec();
    bytes.extend((36 + samples * 2).to_le_bytes());
    bytes.extend(b"WAVEfmt ");
    bytes.extend(16_u32.to_le_bytes());
    bytes.extend(1_u16.to_le_bytes());
    bytes.extend(1_u16.to_le_bytes());
    bytes.extend(8000_u32.to_le_bytes());
    bytes.extend(16000_u32.to_le_bytes());
    bytes.extend(2_u16.to_le_bytes());
    bytes.extend(16_u16.to_le_bytes());
    bytes.extend(b"data");
    bytes.extend((samples * 2).to_le_bytes());
    bytes.extend(std::iter::repeat_n(0_u8, 1600));
    bytes
}

fn counts(ui: &Main) -> Vec<(String, i32)> {
    ui.global::<Organizer>()
        .get_shelves()
        .iter()
        .map(|shelf| (shelf.name.to_string(), shelf.count))
        .collect()
}

#[test]
fn files_go_onto_their_shelves_which_count_them() -> Outcome {
    match slint::platform::set_platform(Box::new(Headless)) {
        Ok(()) | Err(slint::platform::SetPlatformError::AlreadySet) => {}
        Err(error) => return Err(error.into()),
    }
    let mut nonce = [0_u8; 8];
    getrandom::fill(&mut nonce)?;
    let base = std::env::temp_dir().join(format!("medley-shelves-{:x}", u64::from_le_bytes(nonce)));
    std::fs::create_dir(&base)?;
    let result = (|| -> Outcome {
        std::fs::write(base.join("song.wav"), wav())?;
        std::fs::write(base.join("story.pdf"), b"%PDF-1.4 not drawn here")?;
        let ui = Main::new()?;
        ui.set_thumbnail_cache(false);
        ui.show()?;
        super::super::commands::wire(&ui);
        let _viewer = library::wire(
            &ui,
            Vec::new(),
            Rc::new(|_| {}),
            Some(crate::albums::Store::at(base.join("data"))),
        )?;
        let organizer = ui.global::<Organizer>();
        wait(&ui, "the shelves", |ui| counts(ui).len() == 4)?;
        assert_eq!(
            counts(&ui),
            [
                ("Photos".into(), 0),
                ("Video".into(), 0),
                ("Music".into(), 0),
                ("Books".into(), 0)
            ]
        );
        let folder = base.to_string_lossy().into_owned();
        ui.invoke_browser_drop(folder.as_str().into());
        // The status names the folder, or the first of its files once one is chosen.
        wait(&ui, "the folder", |ui| {
            ui.get_browser_status().starts_with(folder.as_str())
        })?;
        // A track into a new album of the Music shelf.
        ui.invoke_run(Command::BrowseMusic);
        let music = ui.global::<Music>();
        wait(&ui, "the track", |ui| {
            ui.global::<Music>().get_tracks().row_count() == 1
        })?;
        assert_eq!(music.get_albums().row_count(), 1, "only New album");
        music.set_selected(0);
        music.set_album_choice(0);
        music.invoke_add_to_album();
        assert!(
            ui.get_browser_status().contains("on the Music shelf"),
            "{}",
            ui.get_browser_status()
        );
        assert_eq!(
            music.get_albums().row_count(),
            2,
            "the new album is offered"
        );
        // New album again finds the album of that name instead of failing on it.
        music.set_album_choice(0);
        music.invoke_add_to_album();
        assert!(
            ui.get_browser_status().contains("holds this already"),
            "{}",
            ui.get_browser_status()
        );
        // A book into a new album of the Books shelf.
        ui.invoke_run(Command::BrowseBooks);
        let books = ui.global::<Books>();
        wait(&ui, "the book", |ui| {
            ui.global::<Books>().get_rows().row_count() == 1
        })?;
        books.set_album_choice(0);
        books.invoke_add_to_album(0);
        assert_eq!(
            counts(&ui),
            [
                ("Photos".into(), 0),
                ("Video".into(), 0),
                ("Music".into(), 1),
                ("Books".into(), 1)
            ]
        );
        // The Music shelf shows its collection; its album opens in Music.
        organizer.invoke_open_media(2);
        organizer.invoke_act(Command::BrowseCollections);
        assert_eq!(organizer.get_media(), 2);
        assert_eq!(organizer.get_browse(), 2, "the shelf's collections");
        let collections: Vec<String> = organizer
            .get_collections()
            .iter()
            .map(|c| c.name.to_string())
            .collect();
        assert_eq!(collections, ["Music"]);
        let rows: Vec<(String, bool)> = organizer
            .get_shelf()
            .iter()
            .map(|r| (r.name.to_string(), r.album))
            .collect();
        let album = rows
            .iter()
            .position(|(_, album)| *album)
            .ok_or("no album on the Music shelf")?;
        organizer.invoke_open_shelf(i32::try_from(album)?);
        assert_eq!(
            organizer.get_browse(),
            7,
            "an album of music opens in Music"
        );
        wait(&ui, "the album's track", |ui| {
            let music = ui.global::<Music>();
            music.get_tracks().row_count() == 1 && !music.get_source().is_empty()
        })?;
        assert!(music.get_in_album());
        // The track leaves the album; the file stays.
        music.set_selected(0);
        music.invoke_remove_from_album();
        wait(&ui, "the emptied album", |ui| {
            ui.global::<Music>().get_tracks().row_count() == 0
        })?;
        assert!(base.join("song.wav").is_file());
        assert_eq!(counts(&ui)[2], ("Music".into(), 0));
        // The photos' shelf keeps Favorites.
        organizer.invoke_open_media(0);
        let collections: Vec<String> = organizer
            .get_collections()
            .iter()
            .map(|c| c.name.to_string())
            .collect();
        assert_eq!(collections, ["Favorites"]);
        Ok(())
    })();
    std::fs::remove_dir_all(&base)?;
    result
}
