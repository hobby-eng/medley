//! A picture of many frames in the real window: it says which frame shows, of how many, and
//! Page Down and Page Up step through them, also with the large photo clicked, when the gallery
//! has the keys.
use super::super::{Frames, Main};
use super::{Headless, Outcome, press, wait};
use image::{Delay, Frame, RgbaImage};
use slint::{ComponentHandle, platform::Key};

/// A folder holding five photos and one GIF of three frames, red, green and blue, after them.
fn folder() -> Result<std::path::PathBuf, Box<dyn std::error::Error>> {
    let base = crate::files::scratch_folder("frames");
    let mut bytes = Vec::new();
    {
        let mut encoder = image::codecs::gif::GifEncoder::new(&mut bytes);
        for colour in [[255, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255]] {
            let picture = RgbaImage::from_pixel(8, 6, image::Rgba(colour));
            encoder.encode_frame(Frame::from_parts(
                picture,
                0,
                0,
                Delay::from_numer_denom_ms(100, 1),
            ))?;
        }
    }
    std::fs::write(base.join("moving.gif"), bytes)?;
    for name in ["a1", "a2", "a3", "a4", "a5"] {
        image::RgbImage::from_pixel(8, 6, image::Rgb([9, 9, 9]))
            .save(base.join(format!("{name}.png")))?;
    }
    Ok(base)
}

#[test]
fn a_picture_of_many_frames_steps_through_them() -> Outcome {
    match slint::platform::set_platform(Box::new(Headless)) {
        Ok(()) | Err(slint::platform::SetPlatformError::AlreadySet) => {}
        Err(error) => return Err(error.into()),
    }
    let base = folder()?;
    let result = (|| -> Outcome {
        let (ui, _viewer) = super::wired(None, Some(slint::PhysicalSize::new(1280, 900)))?;
        ui.invoke_browser_drop(base.to_string_lossy().as_ref().into());
        wait(&ui, "the listing", |ui| {
            slint::Model::row_count(&ui.get_browser_rows()) == 6
        })?;
        // The GIF large, its photo clicked so the gallery has the keys, as after a click.
        ui.invoke_browser_select(5);
        ui.set_browser_view(3);
        wait(&ui, "the count of frames", |ui: &Main| {
            ui.get_photo_frames() == 3
        })?;
        super::render(&ui)?;
        super::click(&ui, 650.0, 450.0, slint::platform::PointerEventButton::Left);
        // It moves by itself, round and round, until Space stops it.
        let playing = |ui: &Main| ui.global::<Frames>().get_playing();
        assert!(playing(&ui), "an animation moves as it shows large");
        wait(&ui, "the last frame", |ui: &Main| ui.get_photo_frame() == 2)?;
        wait(&ui, "the first again", |ui: &Main| {
            ui.get_photo_frame() == 0
        })?;
        press(&ui, &[], " ");
        assert!(!playing(&ui), "Space stops it");
        // The plain wheel steps: down on, up back.
        let at = slint::LogicalPosition::new(650.0, 450.0);
        let turn = |delta_y| {
            ui.window()
                .dispatch_event(slint::platform::WindowEvent::PointerScrolled {
                    position: at,
                    delta_x: 0.0,
                    delta_y,
                });
        };
        turn(-60.0);
        wait(&ui, "the wheel's second frame", |ui: &Main| {
            ui.get_photo_frame() == 1
        })?;
        turn(60.0);
        wait(&ui, "the first by the wheel", |ui: &Main| {
            ui.get_photo_frame() == 0
        })?;
        press(&ui, &[], Key::PageUp);
        assert_eq!(ui.get_photo_frame(), 0, "nothing before the first");
        assert_eq!(ui.get_browser_selected(), 5, "the photo stays");
        press(&ui, &[], Key::PageDown);
        wait(&ui, "the second frame", |ui: &Main| {
            ui.get_photo_frame() == 1
        })?;
        press(&ui, &[], Key::PageDown);
        wait(&ui, "the third frame", |ui: &Main| {
            ui.get_photo_frame() == 2
        })?;
        press(&ui, &[], Key::PageUp);
        wait(&ui, "back to the second", |ui: &Main| {
            ui.get_photo_frame() == 1
        })?;
        assert_eq!(ui.get_browser_selected(), 5, "the photo stays");
        // Space plays on from there; a step by hand stops at the next.
        press(&ui, &[], " ");
        wait(&ui, "the third frame again", |ui: &Main| {
            ui.get_photo_frame() == 2
        })?;
        press(&ui, &[], Key::PageUp);
        assert!(!playing(&ui), "a step by hand stops it");
        wait(&ui, "a frame at rest", |ui: &Main| {
            ui.get_photo_frame() < 2 && !ui.get_browser_preview_pending()
        })?;
        // Turning the picture while it plays turns the frame that shows, which stays, and is
        // not lost to another frame.
        press(&ui, &[], " ");
        wait(&ui, "a frame that played", |ui: &Main| {
            ui.get_photo_frame() == 2
        })?;
        press(&ui, &[Key::Control], "r");
        assert!(!playing(&ui), "an edit stops it");
        wait(&ui, "the turn", |ui: &Main| ui.get_edit_steps() == 1)?;
        // Blue, as the third frame is, and no longer 8 by 6.
        let turned = ui.get_edit_preview().to_rgba8().ok_or("no picture")?;
        assert_eq!((turned.width(), turned.height()), (6, 8));
        assert!(turned.as_slice().iter().all(|p| (p.r, p.b) == (0, 255)));
        ui.set_workspace(0);
        press(&ui, &[], Key::PageUp);
        press(&ui, &[], " ");
        assert!(!playing(&ui), "the edit keeps its frame");
        for _ in 0..40 {
            slint::platform::update_timers_and_animations();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!((ui.get_photo_frame(), ui.get_edit_steps()), (2, 1));
        // Another photo starts at its one frame.
        ui.invoke_browser_select(0);
        wait(&ui, "a photo of one frame", |ui: &Main| {
            ui.get_photo_frames() == 1
        })?;
        Ok(())
    })();
    std::fs::remove_dir_all(&base)?;
    result
}

/// A CT of two frames, its values 0, 100, 200 and 300 Hounsfield units in the first.
#[cfg(feature = "medical")]
fn scan() -> Vec<u8> {
    use crate::media::dicom::tests::{ds, element, file, us};
    let values: Vec<u8> = [0_u16, 100, 200, 300, 300, 200, 100, 0]
        .iter()
        .flat_map(|value| value.to_le_bytes())
        .collect();
    file(
        "1.2.840.10008.1.2.1",
        &[
            element(0x0008, 0x0060, b"CS", b"CT"),
            element(0x0020, 0x000E, b"UI", b"1.2 "),
            us(0x0028, 0x0002, 1),
            element(0x0028, 0x0004, b"CS", b"MONOCHROME2 "),
            element(0x0028, 0x0008, b"IS", b"2 "),
            us(0x0028, 0x0010, 2),
            us(0x0028, 0x0011, 2),
            us(0x0028, 0x0100, 16),
            us(0x0028, 0x0101, 12),
            ds(0x0028, 0x1050, "150"),
            ds(0x0028, 0x1051, "301"),
            ds(0x0028, 0x1052, "0"),
            ds(0x0028, 0x1053, "1"),
            element(0x0028, 0x1054, b"LO", b"HU"),
        ],
        element(0x7FE0, 0x0010, b"OW", &values),
    )
}

#[cfg(feature = "medical")]
#[test]
fn a_ct_shows_in_the_window_of_a_tissue_or_a_drag() -> Outcome {
    use super::super::ScanContrast;
    use slint::platform::{PointerEventButton, WindowEvent};
    match slint::platform::set_platform(Box::new(Headless)) {
        Ok(()) | Err(slint::platform::SetPlatformError::AlreadySet) => {}
        Err(error) => return Err(error.into()),
    }
    let base = crate::files::scratch_folder("contrast");
    std::fs::write(base.join("ct.dcm"), scan())?;
    let result = (|| -> Outcome {
        let (ui, _viewer) = super::wired(None, Some(slint::PhysicalSize::new(1280, 900)))?;
        ui.set_browser_view(3);
        ui.invoke_browser_drop(base.to_string_lossy().as_ref().into());
        let greys = |ui: &Main| -> Vec<u8> {
            ui.get_browser_preview()
                .to_rgba8()
                .map(|pixels| pixels.as_slice().iter().map(|p| p.r).collect())
                .unwrap_or_default()
        };
        let contrast = ui.global::<ScanContrast>();
        wait(&ui, "the scan", |ui: &Main| {
            ui.global::<ScanContrast>().get_available() && ui.get_photo_frames() == 2
        })?;
        assert!(contrast.get_hounsfield());
        assert_eq!(contrast.get_shown(), "File  150 / 301");
        assert_eq!(ui.global::<Frames>().get_motion(), 1);
        assert!(
            !ui.global::<Frames>().get_playing(),
            "a scan waits to be played"
        );
        wait(&ui, "the file's window", |ui: &Main| {
            greys(ui) == [0, 85, 170, 255]
        })?;
        // Brain, 0 to 80: water is black, everything denser white; the next frame too.
        contrast.invoke_choose(4);
        wait(&ui, "the brain's window", |ui: &Main| {
            greys(ui) == [0, 255, 255, 255]
        })?;
        assert_eq!(contrast.get_chosen(), 4);
        assert_eq!(contrast.get_shown(), "Brain  40 / 80");
        press(&ui, &[], Key::PageDown);
        wait(&ui, "the next frame", |ui: &Main| {
            greys(ui) == [255, 255, 255, 0]
        })?;
        // Dragging downwards brightens; a double click goes back to the file's.
        contrast.set_dragging(true);
        super::render(&ui)?;
        let window = ui.window();
        let at = |y| slint::LogicalPosition::new(640.0, y);
        let button = PointerEventButton::Left;
        window.dispatch_event(WindowEvent::PointerMoved {
            position: at(400.0),
        });
        window.dispatch_event(WindowEvent::PointerPressed {
            position: at(400.0),
            button,
        });
        window.dispatch_event(WindowEvent::PointerMoved {
            position: at(440.0),
        });
        window.dispatch_event(WindowEvent::PointerReleased {
            position: at(440.0),
            button,
        });
        wait(&ui, "the window by hand", |ui: &Main| {
            ui.global::<ScanContrast>().get_chosen() == -1
        })?;
        assert!(contrast.get_shown().starts_with("By hand  "));
        assert_eq!(ui.get_photo_frame(), 1, "the frame stays");
        assert!(greys(&ui)[3] > 0, "brighter");
        super::click(&ui, 640.0, 400.0, button);
        super::click(&ui, 640.0, 400.0, button);
        wait(&ui, "the file's window again", |ui: &Main| {
            ui.global::<ScanContrast>().get_chosen() == 0 && greys(ui) == [255, 170, 85, 0]
        })?;
        // Played, it comes round again.
        press(&ui, &[], " ");
        wait(&ui, "the first frame", |ui: &Main| {
            ui.get_photo_frame() == 0
        })?;
        wait(&ui, "the second again", |ui: &Main| {
            ui.get_photo_frame() == 1
        })?;
        press(&ui, &[], " ");
        assert!(!ui.global::<Frames>().get_playing());
        Ok(())
    })();
    std::fs::remove_dir_all(&base)?;
    result
}
