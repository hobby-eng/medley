//! A series of slices in three planes in the real window: the files beside the one chosen come
//! together, a click moves the place the planes meet at, and the contrast chosen there stays
//! for the photo.
use super::super::{Command, Main, PlaneView, Planes, ScanContrast};
use super::{Headless, Outcome, press, render, wait};
use crate::media::dicom::place::tests::slice;
use slint::platform::{Key, PointerEventButton};
use slint::{ComponentHandle, Model};

fn view(ui: &Main, view: usize) -> PlaneView {
    ui.global::<Planes>()
        .get_views()
        .row_data(view)
        .unwrap_or_default()
}

/// The greys of a view's picture, row after row.
fn greys(ui: &Main, number: usize) -> Vec<u8> {
    view(ui, number)
        .picture
        .to_rgba8()
        .map(|pixels| pixels.as_slice().iter().map(|p| p.r).collect())
        .unwrap_or_default()
}

fn drawn(ui: &Main) -> bool {
    (0..4).all(|number| !greys(ui, number).is_empty())
}

#[test]
fn a_series_shows_in_three_planes() -> Outcome {
    match slint::platform::set_platform(Box::new(Headless)) {
        Ok(()) | Err(slint::platform::SetPlatformError::AlreadySet) => {}
        Err(error) => return Err(error.into()),
    }
    let base = crate::files::scratch_folder("planes");
    // Four slices half a millimetre apart, as their values are: 0, 100, 200 and 300 units.
    for (n, name) in ["a", "b", "c", "d"].into_iter().enumerate() {
        let n = u16::try_from(n)?;
        let bytes = slice(n, f64::from(n) * 0.5, i16::try_from(n * 100)?, &[]);
        std::fs::write(base.join(format!("{name}.dcm")), bytes)?;
    }
    let result = (|| -> Outcome {
        let (ui, _viewer) = super::wired(None, Some(slint::PhysicalSize::new(1280, 900)))?;
        ui.set_browser_view(3);
        ui.invoke_browser_drop(base.to_string_lossy().as_ref().into());
        wait(&ui, "the scan", |ui: &Main| {
            ui.global::<ScanContrast>().get_body() && ui.get_browser_rows().row_count() == 4
        })?;
        ui.invoke_browser_select(2);
        wait(&ui, "the third slice", |ui: &Main| {
            ui.global::<ScanContrast>().get_body() && ui.get_browser_selected() == 2
        })?;
        ui.invoke_run(Command::ThreePlanes);
        assert_eq!(ui.get_workspace(), 4);
        render(&ui)?;
        wait(&ui, "the planes", |ui: &Main| drawn(ui))?;
        let planes = ui.global::<Planes>();
        assert_eq!(planes.get_facts(), "2 × 2 × 4, 0.5 × 0.5 × 0.5 mm each");
        assert_eq!(planes.get_notes(), "");
        // They meet at the slice chosen.
        assert_eq!(view(&ui, 0).says, "3 / 4");
        assert_eq!(
            (view(&ui, 0).left, view(&ui, 0).top),
            ("R".into(), "A".into())
        );
        wait(&ui, "the value", |ui: &Main| {
            ui.global::<Planes>().get_value() == "200 HU"
        })?;
        // The whole range, asked for there: the head, at the top, is white.
        let contrast = ui.global::<ScanContrast>();
        contrast.invoke_choose(5);
        assert_eq!(contrast.get_shown(), "Soft tissue  50 / 400");
        wait(&ui, "the window of a tissue", |ui: &Main| {
            greys(ui, 1) == [255, 255, 223, 223, 159, 159, 96, 96]
                || greys(ui, 1) == [255, 255, 223, 223, 159, 159, 95, 95]
        })?;
        // A click low in the coronal view, at the left of the lower row: the feet.
        render(&ui)?;
        super::click(&ui, 330.0, 790.0, PointerEventButton::Left);
        wait(&ui, "the lowest slice", |ui: &Main| {
            view(ui, 0).says == "1 / 4" && ui.global::<Planes>().get_value() == "0 HU"
        })?;
        // The keys go through that view's own slices from there on.
        let says = view(&ui, 1).says;
        press(&ui, &[], Key::UpArrow);
        press(&ui, &[], Key::PageUp);
        assert_eq!(
            view(&ui, 1).says,
            "2 / 2",
            "from {says}, and never past the last"
        );
        // The brightest of all that lies within ten millimetres is the uppermost slice's.
        planes.set_how(1);
        planes.invoke_changed();
        wait(&ui, "the brightest", |ui: &Main| greys(ui, 0) == [255; 4])?;
        press(&ui, &[], " ");
        assert!(planes.get_turning());
        wait(&ui, "a turn", |ui: &Main| view(ui, 3).says != "0°")?;
        press(&ui, &[], " ");
        press(&ui, &[], "1");
        assert_eq!(planes.get_alone(), 0);
        press(&ui, &[], Key::Escape);
        assert_eq!((planes.get_alone(), ui.get_workspace()), (-1, 4));
        press(&ui, &[], Key::Escape);
        assert_eq!(ui.get_workspace(), 0);
        // The photo shows in the window chosen for the planes.
        wait(&ui, "the slice in the tissue's window", |ui: &Main| {
            let shown = ui.get_browser_preview().to_rgba8();
            shown.is_some_and(|pixels| pixels.as_slice().iter().all(|p| (222..=224).contains(&p.r)))
        })?;
        assert_eq!(ui.global::<ScanContrast>().get_chosen(), 5);
        assert_eq!(ui.global::<Planes>().get_views().row_count(), 0);
        planes.set_how(0);
        Ok(())
    })();
    std::fs::remove_dir_all(&base)?;
    result
}
