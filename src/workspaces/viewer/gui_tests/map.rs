//! Browse → Map in the real window, offline: photos with GPS positions in Paris and New York make
//! two marks at the fitted view, the photo without a position is counted out, a click on the Paris
//! mark lists its two photos, and the map never goes online until allowed.
use super::super::{Command, Main, MapView, Organizer, library};
use super::{Headless, Outcome, names, wait};
use slint::{ComponentHandle, Model};
use std::error::Error;
use std::rc::Rc;

/// A small JPEG photo whose EXIF holds a GPS position, north and east positive.
fn photo_at(position: Option<(f64, f64)>) -> Result<Vec<u8>, Box<dyn Error>> {
    let image = image::RgbImage::from_fn(32, 24, |x, y| image::Rgb([x as u8 * 8, y as u8 * 8, 90]));
    let mut jpeg = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(image).write_to(&mut jpeg, image::ImageFormat::Jpeg)?;
    let jpeg = jpeg.into_inner();
    let Some((latitude, longitude)) = position else {
        return Ok(jpeg);
    };
    // Big-endian TIFF: IFD0 with the GPS pointer at 8, the GPS directory at 26, then the
    // latitude's and longitude's three rationals each.
    let mut tiff = b"MM\0\x2A\0\0\0\x08".to_vec();
    let entry = |tiff: &mut Vec<u8>, tag: u16, kind: u16, count: u32, value: [u8; 4]| {
        tiff.extend(tag.to_be_bytes());
        tiff.extend(kind.to_be_bytes());
        tiff.extend(count.to_be_bytes());
        tiff.extend(value);
    };
    tiff.extend(1_u16.to_be_bytes());
    entry(&mut tiff, 0x8825, 4, 1, 26_u32.to_be_bytes());
    tiff.extend(0_u32.to_be_bytes());
    tiff.extend(4_u16.to_be_bytes());
    let side = |positive: bool, yes: u8, no: u8| [if positive { yes } else { no }, 0, 0, 0];
    entry(&mut tiff, 1, 2, 2, side(latitude >= 0.0, b'N', b'S'));
    entry(&mut tiff, 2, 5, 3, 80_u32.to_be_bytes());
    entry(&mut tiff, 3, 2, 2, side(longitude >= 0.0, b'E', b'W'));
    entry(&mut tiff, 4, 5, 3, 104_u32.to_be_bytes());
    tiff.extend(0_u32.to_be_bytes());
    for degrees in [latitude.abs(), longitude.abs()] {
        // Degrees, minutes and seconds in ten-thousandths.
        let whole = degrees.trunc();
        let minutes = (degrees - whole) * 60.0;
        let seconds = (minutes - minutes.trunc()) * 60.0;
        for (top, bottom) in [
            (whole as u32, 1_u32),
            (minutes.trunc() as u32, 1),
            ((seconds * 10_000.0).round() as u32, 10_000),
        ] {
            tiff.extend(top.to_be_bytes());
            tiff.extend(bottom.to_be_bytes());
        }
    }
    assert_eq!(tiff.len(), 128);
    let mut app1 = b"Exif\0\0".to_vec();
    app1.extend(&tiff);
    let length = u16::try_from(app1.len() + 2)?;
    let mut out = jpeg[..2].to_vec();
    out.extend([0xFF, 0xE1]);
    out.extend(length.to_be_bytes());
    out.extend(app1);
    out.extend(&jpeg[2..]);
    Ok(out)
}

#[test]
fn the_map_marks_where_photos_were_taken_and_opens_a_place() -> Outcome {
    match slint::platform::set_platform(Box::new(Headless)) {
        Ok(()) | Err(slint::platform::SetPlatformError::AlreadySet) => {}
        Err(error) => return Err(error.into()),
    }
    let mut nonce = [0_u8; 8];
    getrandom::fill(&mut nonce)?;
    let base = std::env::temp_dir().join(format!("medley-map-{:x}", u64::from_le_bytes(nonce)));
    std::fs::create_dir(&base)?;
    let result = (|| -> Outcome {
        std::fs::write(base.join("eiffel.jpg"), photo_at(Some((48.8584, 2.2945)))?)?;
        std::fs::write(base.join("louvre.jpg"), photo_at(Some((48.8606, 2.3376)))?)?;
        std::fs::write(
            base.join("liberty.jpg"),
            photo_at(Some((40.6892, -74.0445)))?,
        )?;
        std::fs::write(base.join("home.jpg"), photo_at(None)?)?;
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
        let map = ui.global::<MapView>();
        assert!(!map.get_online(), "offline until allowed");
        ui.invoke_browser_drop(base.to_string_lossy().as_ref().into());
        wait(&ui, "the listing", |ui| {
            ui.get_browser_rows().row_count() == 4
        })?;
        ui.invoke_run(Command::BrowseMap);
        assert_eq!(ui.global::<Organizer>().get_browse(), 6);
        map.invoke_resized(800.0, 600.0);
        wait(&ui, "the marks", |ui| {
            ui.global::<MapView>().get_note().as_str() == "3 of 4 photos have a GPS position."
        })?;
        let counts: Vec<i32> = map.get_marks().iter().map(|mark| mark.count).collect();
        let mut sorted = counts.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, [1, 2], "Paris joins at the fitted view: {counts:?}");
        assert!(map.get_tiles().row_count() > 0, "the grid shows");
        // Zooming in on the middle and out again keeps the marks.
        map.invoke_zoomed(1, 400.0, 300.0);
        map.invoke_zoomed(-1, 400.0, 300.0);
        map.invoke_dragged(10.0, -5.0);
        let paris = map
            .get_marks()
            .iter()
            .position(|mark| mark.count == 2)
            .ok_or("no Paris mark")?;
        map.invoke_open(i32::try_from(paris)?);
        assert_eq!(ui.global::<Organizer>().get_browse(), 0);
        let mut listed = names(&ui);
        listed.sort();
        assert_eq!(listed, ["eiffel.jpg", "louvre.jpg"]);
        assert_eq!(
            ui.get_browser_filter_label().as_str(),
            "Photos taken at this place"
        );
        Ok(())
    })();
    std::fs::remove_dir_all(&base)?;
    result
}
