//! The chosen video plays in its thumbnail, one at a time.
use super::super::{Command, Playback};
use super::{Outcome, wait};
use slint::{ComponentHandle, Model};
use std::time::{Duration, Instant};

/// Lets the window's timers run for a while.
fn pass(time: Duration) {
    let started = Instant::now();
    while started.elapsed() < time {
        slint::platform::update_timers_and_animations();
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
#[cfg_attr(not(target_os = "linux"), ignore = "videos play on Linux so far")]
fn the_video_chosen_alone_plays_in_its_thumbnail() -> Outcome {
    if !crate::platform::video::can_play() {
        return Ok(());
    }
    match slint::platform::set_platform(Box::new(super::Headless)) {
        Ok(()) | Err(slint::platform::SetPlatformError::AlreadySet) => {}
        Err(error) => return Err(error.into()),
    }
    let base = crate::files::scratch_folder("peek");
    for name in ["a.mkv", "b.mkv"] {
        let made = std::process::Command::new("/usr/bin/ffmpeg")
            .args(["-v", "error", "-f", "lavfi", "-i"])
            .arg("testsrc=size=640x480:rate=10:duration=6")
            .arg(base.join(name))
            .status()?
            .success();
        assert!(made, "a test video");
    }
    let result = (|| -> Outcome {
        let (ui, _viewer) = super::wired(None, Some(slint::PhysicalSize::new(1200, 800)))?;
        ui.show()?;
        ui.invoke_browser_drop(base.to_string_lossy().as_ref().into());
        wait(&ui, "the videos", |ui| {
            ui.get_browser_rows().row_count() == 2
        })?;
        let playback = ui.global::<Playback>();
        pass(Duration::from_millis(1500));
        assert_eq!(playback.get_peek(), -1, "nothing plays until one is chosen");
        // A click on the file the listing chose by itself plays it, but not under a list of
        // albums.
        ui.invoke_browser_pick(0, false, false);
        wait(&ui, "the file the listing chose to play", |ui| {
            ui.global::<Playback>().get_peek() == 0
        })?;
        ui.invoke_run(Command::BrowseAlbums);
        wait(&ui, "the playing to stop under the albums", |ui| {
            ui.global::<Playback>().get_peek() == -1
        })?;
        ui.invoke_run(Command::BrowsePhotos);
        ui.invoke_browser_pick(1, false, false);
        assert_eq!(playback.get_peek(), -1, "nor at once");
        wait(&ui, "the second video to play", |ui| {
            ui.global::<Playback>().get_peek() == 1
        })?;
        let size = playback.get_peek_frame().size();
        assert_eq!((size.width, size.height), (480, 360));
        // Another choice moves the playing there, never two at once.
        ui.invoke_browser_pick(0, false, false);
        assert_eq!(playback.get_peek(), -1);
        wait(&ui, "the first video to play", |ui| {
            ui.global::<Playback>().get_peek() == 0
        })?;
        // With both marked, none plays.
        ui.invoke_run(Command::SelectAll);
        wait(&ui, "the playing to stop", |ui| {
            ui.global::<Playback>().get_peek() == -1
        })?;
        pass(Duration::from_millis(1500));
        assert_eq!(playback.get_peek(), -1);
        Ok(())
    })();
    std::fs::remove_dir_all(&base)?;
    result
}
