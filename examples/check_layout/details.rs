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
fn properties(ui: &Main) {
    let heading = |label: &str| PropertyRow {
        heading: true,
        label: label.into(),
        value: "".into(),
    };
    let row = |label: &str, value: &str| PropertyRow {
        heading: false,
        label: label.into(),
        value: value.into(),
    };
    ui.global::<Info>()
        .set_rows(ModelRc::new(VecModel::from(vec![
            heading("File"),
            row("Name", "holiday-01.jpg"),
            row("Folder", "/public/Pictures/2026/Holiday"),
            row("Size", "2.31 MiB (2 421 337 bytes)"),
            row("Modified", "2026-04-10 10:31 UTC"),
            row("Created", "2026-04-10 10:31 UTC"),
            row("Permissions", "rw-r--r-- (644)"),
            row("Owner", "ann (1000)"),
            heading("Image"),
            row("Dimensions", "4032 × 3024 px (12.2 MP)"),
            row("Format", "JPEG"),
            row("JFIF", "1.01"),
            row("Coding", "Baseline DCT, Huffman"),
            row("Bits per sample", "8"),
            row("Colour", "YCbCr, 3 components"),
            row("Chroma subsampling", "4:2:0"),
            row("Colour profile", "Embedded"),
            heading("Camera"),
            row("Camera make", "Public Camera"),
            row("Camera model", "X100 Mark II"),
            row("Exposure time", "1/250 s"),
            heading("Location"),
            row("GPS latitude", "46.94809° N"),
            row("GPS longitude", "7.44744° E"),
            heading("Author and comments"),
            row(
                "Comment",
                "Harbour at dawn, with the fishing boats coming back before the market opens",
            ),
        ])));
}

pub(super) const SCREENS: &[Screen] = &[
    Screen {
        name: "details-every-fact",
        setup: every_fact,
    },
    Screen {
        name: "dialog-properties",
        setup: |ui| {
            properties(ui);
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
