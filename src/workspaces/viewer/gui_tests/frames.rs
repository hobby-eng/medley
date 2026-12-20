//! A picture of many frames in the real window: it says which frame shows, of how many, and
//! Page Down and Page Up step through them, also with the large photo clicked, when the gallery
//! has the keys.
use super::super::Main;
use super::{Headless, Outcome, press, wait};
use image::{Delay, Frame, RgbaImage};
use slint::platform::Key;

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
        assert_eq!(ui.get_photo_frame(), 0);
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
