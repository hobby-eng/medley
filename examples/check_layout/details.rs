//! Screens of the photo's details: every EXIF row in the details panel, Properties, and the
//! viewer with its bars hidden.
use super::{Cell, Command, Info, Main, Panels, PropertyRow, Screen};
use slint::{ComponentHandle, ModelRc, VecModel};

/// The facts of a photo with every row the details panel knows.
fn every_fact(ui: &Main) {
    let fact = |label: &str, value: &str| Cell {
        label: label.into(),
        value: value.into(),
        ..Default::default()
    };
    ui.set_browser_facts(ModelRc::new(VecModel::from(vec![
        fact("Taken", "2026-04-10 10:30"),
        fact("Camera make", "Public Camera"),
        fact("Camera model", "X100 Mark II"),
        fact("Lens", "23 mm f/2"),
        fact("Exposure time", "1/250 s"),
        fact("Aperture", "f/5.6"),
        fact("ISO", "200"),
        fact("Exposure bias", "-0.7 EV"),
        fact("Flash", "Fired, auto, red-eye reduction"),
        fact("Focal length", "23 mm"),
        fact("GPS latitude", "46.94809° N"),
        fact("GPS longitude", "7.44744° E"),
        fact("Artist", "Ann Example"),
        fact("Copyright", "Ann Example; Studio Example"),
        fact("Software", "Public Camera 2.1"),
        fact("Comment", "Harbour at dawn"),
        fact("Modified", "2026-04-10 10:31 UTC"),
    ])));
}

/// Properties of the selected photo, as the image worker sends them.
fn properties(ui: &Main, open: &str) {
    let heading = |tab: &str, label: &str| PropertyRow {
        tab: tab.into(),
        heading: true,
        label: label.into(),
        value: "".into(),
    };
    let row = |tab: &str, label: &str, value: &str| PropertyRow {
        tab: tab.into(),
        heading: false,
        label: label.into(),
        value: value.into(),
    };
    let rows = match open {
        "DICOM" => vec![
            heading("DICOM", "Patient"),
            row("DICOM", "Patient's name (0010,0010)", "Doe^Jane"),
            row("DICOM", "Birth date (0010,0030)", "19700131"),
            heading("DICOM", "Acquisition"),
            row("DICOM", "Slice thickness, mm (0018,0050)", "5.000000"),
            row(
                "DICOM",
                "› Referenced SOP instance (0008,1155) · item 1",
                "1.3.6.1.4.1.5962.1.1.1.1.1.20040119072730.12322.1.2.840.113619.2.1.1",
            ),
            row(
                "DICOM",
                "Pixel spacing, mm (0028,0030)",
                "0.661468\\0.661468",
            ),
        ],
        _ => vec![
            heading("Image", "Image"),
            row("Image", "Dimensions", "4032 × 3024 px (12.2 MP)"),
            row("Image", "Format", "JPEG"),
            row("Image", "Coding", "Baseline DCT, Huffman"),
            row("Image", "Chroma subsampling", "4:2:0"),
            row("Image", "Colour profile", "Embedded"),
            heading("Image", "Camera"),
            row("Image", "Camera make", "Public Camera"),
            row("Image", "Exposure time", "1/250 s"),
            heading("Image", "Location"),
            row("Image", "GPS latitude", "46.94809° N"),
            row("Image", "GPS longitude", "7.44744° E"),
            heading("Image", "Author and comments"),
            row(
                "Image",
                "Comment",
                "Harbour at dawn, with the fishing boats coming back before the market opens",
            ),
        ],
    };
    // The tab's own heading is left out, as Medley does.
    let shown: Vec<PropertyRow> = rows
        .iter()
        .filter(|row| !(row.heading && row.label == open))
        .cloned()
        .collect();
    let tabs: Vec<slint::SharedString> = match open {
        "DICOM" => vec!["File", "Image", "DICOM", "Structure"],
        _ => vec!["File", "Image", "EXIF", "XMP", "Other", "Structure"],
    }
    .into_iter()
    .map(Into::into)
    .collect();
    let info = ui.global::<Info>();
    info.set_tab(tabs.iter().position(|tab| tab == open).unwrap_or(0) as i32);
    info.set_tabs(ModelRc::new(VecModel::from(tabs)));
    info.set_open(open.into());
    info.set_rows(ModelRc::new(VecModel::from(rows)));
    info.set_shown(ModelRc::new(VecModel::from(shown)));
}

pub(super) const SCREENS: &[Screen] = &[
    Screen {
        name: "details-every-fact",
        setup: every_fact,
    },
    Screen {
        name: "dialog-properties",
        setup: |ui| {
            properties(ui, "Image");
            ui.invoke_run(Command::Properties);
        },
    },
    Screen {
        name: "dialog-properties-dicom",
        setup: |ui| {
            properties(ui, "DICOM");
            ui.invoke_run(Command::Properties);
        },
    },
    Screen {
        name: "preview-no-bars",
        setup: |ui| {
            let panels = ui.global::<Panels>();
            panels.set_search(false);
            panels.set_toolbar(false);
            panels.set_filmstrip(false);
            panels.set_status(false);
            ui.set_browser_view(3);
        },
    },
    Screen {
        name: "menu-view-bars",
        setup: |ui| {
            ui.global::<Panels>().set_toolbar(false);
            ui.set_open_menu(3);
        },
    },
];
