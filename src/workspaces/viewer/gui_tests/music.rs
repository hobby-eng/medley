//! Browse → Music in the real window: a folder's two tracks list in order, Edit tags saves a
//! tagged copy that lists with them, and, where PipeWire or ALSA's player is installed, the
//! player plays a track silently to its end and goes on to the next.
use super::super::{Command, Main, Music, Organizer, library};
use super::{Headless, Outcome, wait};
use slint::{ComponentHandle, Model};
use std::rc::Rc;

/// A WAV file of `tenths` tenths of a second of a quiet tone, 8 kHz mono.
fn wav(tenths: u32) -> Vec<u8> {
    let rate = 8000_u32;
    let samples = rate * tenths / 10;
    let mut bytes = b"RIFF".to_vec();
    bytes.extend((36 + samples * 2).to_le_bytes());
    bytes.extend(b"WAVEfmt ");
    bytes.extend(16_u32.to_le_bytes());
    for value in [1_u16, 1] {
        bytes.extend(value.to_le_bytes());
    }
    bytes.extend(rate.to_le_bytes());
    bytes.extend((rate * 2).to_le_bytes());
    for value in [2_u16, 16] {
        bytes.extend(value.to_le_bytes());
    }
    bytes.extend(b"data");
    bytes.extend((samples * 2).to_le_bytes());
    bytes.extend(std::iter::repeat_n(
        0_u8,
        usize::try_from(samples * 2).unwrap_or(0),
    ));
    bytes
}

fn titles(ui: &Main) -> Vec<String> {
    ui.global::<Music>()
        .get_tracks()
        .iter()
        .map(|track| track.title.to_string())
        .collect()
}

#[test]
fn music_lists_tags_a_copy_and_plays_through() -> Outcome {
    match slint::platform::set_platform(Box::new(Headless)) {
        Ok(()) | Err(slint::platform::SetPlatformError::AlreadySet) => {}
        Err(error) => return Err(error.into()),
    }
    let mut nonce = [0_u8; 8];
    getrandom::fill(&mut nonce)?;
    let base =
        std::env::temp_dir().join(format!("medley-music-gui-{:x}", u64::from_le_bytes(nonce)));
    std::fs::create_dir(&base)?;
    let result = (|| -> Outcome {
        std::fs::write(base.join("b-second.wav"), wav(3))?;
        std::fs::write(base.join("a-first.wav"), wav(3))?;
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
        let music = ui.global::<Music>();
        ui.invoke_browser_drop(base.to_string_lossy().as_ref().into());
        let folder = base.to_string_lossy().into_owned();
        // The status names the folder, or the first of its files once one is chosen.
        wait(&ui, "the folder", |ui| {
            ui.get_browser_status().starts_with(folder.as_str())
        })?;
        ui.invoke_run(Command::BrowseMusic);
        assert_eq!(ui.global::<Organizer>().get_browse(), 7);
        wait(&ui, "the tracks", |ui| titles(ui).len() == 2)?;
        music.set_sort(5);
        music.invoke_order_changed();
        assert_eq!(titles(&ui), ["a-first.wav", "b-second.wav"]);
        // Edit tags saves a tagged copy, which lists beside the tracks.
        music.set_selected(0);
        music.invoke_edit_tags();
        assert!(music.get_editing());
        music.set_edit_title("First light".into());
        music.set_edit_artist("Medley".into());
        music.set_edit_year("2026".into());
        music.invoke_save_tags();
        let saved = wait(&ui, "the tagged copy", |ui| {
            !ui.global::<Music>().get_editing()
        });
        assert!(saved.is_ok(), "{}", music.get_edit_problem());
        wait(&ui, "the copy", |ui| titles(ui).len() == 3)?;
        assert!(titles(&ui).contains(&"First light".to_owned()));
        let original = std::fs::read(base.join("a-first.wav"))?;
        assert_eq!(original, wav(3), "the track itself stays");
        let player = ["/usr/bin/pw-cat", "/usr/bin/aplay"]
            .iter()
            .any(|path| std::path::Path::new(path).is_file());
        if player {
            // Silent: the volume is 0.
            music.set_volume(0.0);
            music.set_sort(5);
            music.invoke_order_changed();
            music.invoke_play(0);
            assert_eq!(music.get_playing(), 0);
            // A machine whose sound server or device does not answer says so and plays nothing.
            wait(&ui, "the next track or a sound problem", |ui| {
                ui.global::<Music>().get_playing() == 1 || !ui.global::<Music>().get_active()
            })?;
            music.invoke_stop();
            assert_eq!(music.get_playing(), -1);
        }
        Ok(())
    })();
    std::fs::remove_dir_all(&base)?;
    result
}
