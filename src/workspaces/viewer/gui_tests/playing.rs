//! The chosen video plays in its thumbnail, one at a time.
use super::super::{Command, Main, Playback};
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

/// Rotate on videos: they show turned at once, in the list and as they play, Save puts the turn
/// into the file, and several turn together.
#[test]
#[cfg_attr(not(target_os = "linux"), ignore = "videos play on Linux so far")]
fn videos_turn_where_they_show_and_save_the_turn() -> Outcome {
    if !crate::platform::video::can_play() {
        return Ok(());
    }
    match slint::platform::set_platform(Box::new(super::Headless)) {
        Ok(()) | Err(slint::platform::SetPlatformError::AlreadySet) => {}
        Err(error) => return Err(error.into()),
    }
    let base = crate::files::scratch_folder("turning");
    for name in ["a.mp4", "b.mp4"] {
        let made = std::process::Command::new("/usr/bin/ffmpeg")
            .args(["-v", "error", "-f", "lavfi", "-i"])
            .arg("testsrc=size=640x480:rate=10:duration=6")
            .arg(base.join(name))
            .status()?
            .success();
        assert!(made, "a test video");
    }
    let row = |ui: &Main, at: usize| ui.get_browser_rows().row_data(at).unwrap_or_default();
    let thumb = move |ui: &Main, at: usize| {
        let size = row(ui, at).thumb.size();
        (size.width, size.height)
    };
    let result = (|| -> Outcome {
        let (ui, _viewer) = super::wired(None, Some(slint::PhysicalSize::new(1200, 800)))?;
        ui.show()?;
        ui.invoke_browser_drop(base.to_string_lossy().as_ref().into());
        wait(&ui, "the videos' thumbnails and sizes", |ui| {
            ui.get_browser_rows().row_count() == 2
                && (0..2).all(|at| thumb(ui, at) == (256, 192))
                && row(ui, 1).dims == "640 × 480 video"
                && row(ui, 0).dims == "640 × 480 video"
        })?;
        ui.invoke_browser_pick(0, false, false);
        assert!(!(ui.get_turned_videos() > 0));
        ui.invoke_run(Command::RotateRight);
        assert_eq!(ui.get_workspace(), 0, "the editor does not open on a video");
        assert_eq!(thumb(&ui, 0), (192, 256), "turned at once");
        assert_eq!(row(&ui, 0).dims, "480 × 640 video");
        assert_eq!(thumb(&ui, 1), (256, 192), "the other stays");
        assert!((ui.get_turned_videos() > 0));
        // Played in Preview, its frames are turned too; one more turn shows at once.
        let playback = ui.global::<Playback>();
        ui.invoke_run(Command::ViewPreview);
        playback.invoke_toggle();
        let frame = |ui: &Main| {
            let size = ui.global::<Playback>().get_frame().size();
            (size.width, size.height)
        };
        wait(&ui, "a turned frame", |ui| frame(ui) == (480, 640))?;
        wait(&ui, "the turned picture", |ui| {
            let size = ui.get_browser_preview().size();
            size.height > size.width
        })?;
        playback.invoke_rotate();
        assert!(playback.get_offered());
        assert_eq!(playback.get_turn(), 180);
        wait(&ui, "a frame upside down", |ui| frame(ui) == (640, 480))?;
        playback.invoke_toggle();
        ui.invoke_run(Command::RotateLeft);
        assert_eq!(frame(&ui), (480, 640), "a frame that stands turns");
        // Saved, the file says the turn itself, and what shows stays.
        ui.invoke_save_turns(true, false);
        wait(&ui, "the turn in the file", |ui| {
            ui.get_browser_status()
                .starts_with("Saved the turn into a.mp4")
        })?;
        let turn = |name: &str| crate::media::video::facts(&base.join(name)).map(|f| f.turn);
        assert_eq!(turn("a.mp4"), Some(90));
        assert!(!(ui.get_turned_videos() > 0) && !playback.get_offered());
        pass(Duration::from_millis(300));
        assert_eq!(thumb(&ui, 0), (192, 256));
        assert_eq!(row(&ui, 0).dims, "480 × 640 video");
        let size = ui.get_browser_preview().size();
        assert!(size.height > size.width, "{size:?}");
        playback.invoke_toggle();
        wait(&ui, "the saved video to play", |ui| {
            let playback = ui.global::<Playback>();
            playback.get_position() > 0.0 && !playback.get_paused()
        })?;
        pass(Duration::from_millis(300));
        assert_eq!(frame(&ui), (480, 640), "not turned twice");
        // One more turn and a save after a save count from the file as it is now.
        ui.invoke_run(Command::RotateHalf);
        assert_eq!(ui.get_turned_videos(), 1);
        assert_eq!(ui.get_turned_video(), "a.mp4");
        ui.invoke_run(Command::RotateHalf);
        assert_eq!(ui.get_turned_videos(), 0, "back as the file has it");
        // Several marked turn and are saved together.
        ui.invoke_run(Command::ViewGrid);
        ui.invoke_run(Command::SelectAll);
        ui.invoke_run(Command::RotateRight);
        assert_eq!((thumb(&ui, 0), thumb(&ui, 1)), ((256, 192), (192, 256)));
        ui.invoke_save_turns(true, false);
        wait(&ui, "both turns in the files", |ui| {
            ui.get_browser_status()
                .starts_with("Saved the turns into 2")
        })?;
        assert_eq!((turn("a.mp4"), turn("b.mp4")), (Some(180), Some(90)));
        pass(Duration::from_millis(300));
        assert_eq!((thumb(&ui, 0), thumb(&ui, 1)), ((256, 192), (192, 256)));
        // The one playing in its thumbnail turns there too.
        ui.invoke_run(Command::SelectNone);
        ui.invoke_browser_pick(1, false, false);
        let peek = |ui: &Main| {
            let size = ui.global::<Playback>().get_peek_frame().size();
            (size.width, size.height)
        };
        wait(&ui, "the video in its thumbnail", |ui| {
            ui.global::<Playback>().get_peek() == 1 && peek(ui) == (360, 480)
        })?;
        ui.invoke_run(Command::RotateLeft);
        assert_eq!(peek(&ui), (480, 360));
        pass(Duration::from_millis(200));
        assert_eq!(peek(&ui), (480, 360), "the frames to come too");
        Ok(())
    })();
    std::fs::remove_dir_all(&base)?;
    result
}

/// A file listed under two names turns under both, and saved under one it shows right under both,
/// though Save was not asked for the other.
#[cfg(unix)]
#[test]
#[cfg_attr(not(target_os = "linux"), ignore = "videos play on Linux so far")]
fn another_name_of_a_saved_video_shows_it_as_saved() -> Outcome {
    if !crate::platform::video::can_play() {
        return Ok(());
    }
    match slint::platform::set_platform(Box::new(super::Headless)) {
        Ok(()) | Err(slint::platform::SetPlatformError::AlreadySet) => {}
        Err(error) => return Err(error.into()),
    }
    let base = crate::files::scratch_folder("turning-names");
    let made = std::process::Command::new("/usr/bin/ffmpeg")
        .args(["-v", "error", "-f", "lavfi", "-i"])
        .arg("testsrc=size=640x480:rate=10:duration=2")
        .arg(base.join("a.mp4"))
        .status()?
        .success();
    assert!(made, "a test video");
    std::fs::hard_link(base.join("a.mp4"), base.join("b.mp4"))?;
    let shown = |ui: &Main, at: usize| {
        let row = ui.get_browser_rows().row_data(at).unwrap_or_default();
        let size = row.thumb.size();
        (row.dims.to_string(), size.width, size.height)
    };
    let result = (|| -> Outcome {
        let (ui, _viewer) = super::wired(None, Some(slint::PhysicalSize::new(1200, 800)))?;
        ui.show()?;
        ui.invoke_browser_drop(base.to_string_lossy().as_ref().into());
        let lying = ("640 × 480 video".to_owned(), 256, 192);
        let upright = ("480 × 640 video".to_owned(), 192, 256);
        wait(&ui, "the thumbnails", |ui| {
            ui.get_browser_rows().row_count() == 2 && (0..2).all(|at| shown(ui, at) == lying)
        })?;
        ui.invoke_browser_pick(0, false, false);
        ui.invoke_run(Command::RotateRight);
        assert_eq!(
            [shown(&ui, 0), shown(&ui, 1)],
            [(); 2].map(|()| upright.clone())
        );
        ui.invoke_save_turns(true, false);
        wait(&ui, "the turn in the file", |ui| {
            ui.get_browser_status()
                .starts_with("Saved the turn into a.mp4")
        })?;
        pass(Duration::from_millis(500));
        assert_eq!(
            [shown(&ui, 0), shown(&ui, 1)],
            [(); 2].map(|()| upright.clone())
        );
        ui.invoke_run(Command::SelectAll);
        assert_eq!(ui.get_turned_videos(), 0);
        Ok(())
    })();
    std::fs::remove_dir_all(&base)?;
    result
}

/// Two copies of one video, alike in size and date, are one to the list of turns: marked together
/// they turn once, one alone takes the other along, and each file takes its turn once.
#[test]
#[cfg_attr(not(target_os = "linux"), ignore = "videos play on Linux so far")]
fn copies_alike_turn_together_and_save_once() -> Outcome {
    if !crate::platform::video::can_play() {
        return Ok(());
    }
    match slint::platform::set_platform(Box::new(super::Headless)) {
        Ok(()) | Err(slint::platform::SetPlatformError::AlreadySet) => {}
        Err(error) => return Err(error.into()),
    }
    let base = crate::files::scratch_folder("turning-twins");
    let made = std::process::Command::new("/usr/bin/ffmpeg")
        .args(["-v", "error", "-f", "lavfi", "-i"])
        .arg("testsrc=size=640x480:rate=10:duration=2")
        .arg(base.join("a.mp4"))
        .status()?
        .success();
    assert!(made, "a test video");
    let bytes = std::fs::read(base.join("a.mp4"))?;
    let date = std::fs::metadata(base.join("a.mp4"))?.modified()?;
    std::fs::write(base.join("b.mp4"), bytes)?;
    std::fs::File::options()
        .write(true)
        .open(base.join("b.mp4"))?
        .set_modified(date)?;
    let dims = |ui: &Main, at: usize| {
        let row = ui.get_browser_rows().row_data(at).unwrap_or_default();
        row.dims.to_string()
    };
    let result = (|| -> Outcome {
        let (ui, _viewer) = super::wired(None, Some(slint::PhysicalSize::new(1200, 800)))?;
        ui.show()?;
        ui.invoke_browser_drop(base.to_string_lossy().as_ref().into());
        wait(&ui, "the videos' sizes", |ui| {
            ui.get_browser_rows().row_count() == 2
                && (0..2).all(|at| dims(ui, at) == "640 × 480 video")
        })?;
        // Another window of Medley on the same folder follows.
        let (other, _other) = super::wired(None, Some(slint::PhysicalSize::new(1200, 800)))?;
        other.show()?;
        other.invoke_browser_drop(base.to_string_lossy().as_ref().into());
        let thumb = |ui: &Main, at: usize| {
            let row = ui.get_browser_rows().row_data(at).unwrap_or_default();
            (row.thumb.size().width, row.thumb.size().height)
        };
        wait(&other, "the other window's thumbnails", |other| {
            other.get_browser_rows().row_count() == 2
                && (0..2).all(|at| thumb(other, at) == (256, 192))
                && dims(other, 1) == "640 × 480 video"
        })?;
        ui.invoke_run(Command::SelectAll);
        ui.invoke_run(Command::RotateRight);
        let upright = ["480 × 640 video"; 2];
        assert_eq!([dims(&ui, 0), dims(&ui, 1)], upright);
        pass(Duration::from_millis(100));
        assert_eq!([dims(&other, 0), dims(&other, 1)], upright);
        assert_eq!(
            (thumb(&other, 0), thumb(&other, 1)),
            ((192, 256), (192, 256))
        );
        assert_eq!(crate::turns::of(&base.join("a.mp4")), 1, "once, not twice");
        ui.invoke_save_turns(true, false);
        wait(&ui, "both turns in the files", |ui| {
            ui.get_browser_status()
                .starts_with("Saved the turns into 2")
        })?;
        for name in ["a.mp4", "b.mp4"] {
            let facts = crate::media::video::facts(&base.join(name));
            assert_eq!(facts.map(|f| f.turn), Some(90));
        }
        pass(Duration::from_millis(500));
        for ui in [&ui, &other] {
            assert_eq!([dims(ui, 0), dims(ui, 1)], upright);
            assert_eq!((thumb(ui, 0), thumb(ui, 1)), ((192, 256), (192, 256)));
            assert_eq!(ui.get_turned_videos(), 0);
        }
        // They are alike still, so one turned alone takes the other along.
        ui.invoke_run(Command::SelectNone);
        ui.invoke_browser_pick(0, false, false);
        ui.invoke_run(Command::RotateRight);
        assert_eq!([dims(&ui, 0), dims(&ui, 1)], ["640 × 480 video"; 2]);
        Ok(())
    })();
    std::fs::remove_dir_all(&base)?;
    result
}
