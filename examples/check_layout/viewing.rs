//! Screens of the photo list: the filter bar, the Sort menu with its second order, the groups by
//! year, and Split view side by side and top and bottom.
use super::{
    BookRow, Books, Command, Filters, Main, MapMark, MapTile, MapView, MarkRow, Music, Organizer,
    PhotoGroup, Screen, SideTile, Split, TrackRow,
};
use slint::{
    ComponentHandle, LogicalPosition, Model, ModelRc, VecModel,
    platform::{PointerEventButton, WindowEvent},
};

/// A left click at a window position, with the popups it opens settled.
pub(super) fn click(ui: &Main, x: f32, y: f32) {
    let position = LogicalPosition::new(x, y);
    let button = PointerEventButton::Left;
    ui.window()
        .dispatch_event(WindowEvent::PointerPressed { position, button });
    ui.window()
        .dispatch_event(WindowEvent::PointerReleased { position, button });
    slint::platform::update_timers_and_animations();
}

/// The middle of the Sort button, from the window's width and the panels' widths in viewer.slint.
fn sort_button(ui: &Main) -> (f32, f32) {
    let width = ui
        .window()
        .size()
        .to_logical(ui.window().scale_factor())
        .width;
    let (details, group, sort) = if width < 1200.0 {
        (244.0, 128.0, 184.0)
    } else {
        (272.0, 148.0, 264.0)
    };
    // The window's title (64), the menu bar (32), the padding (16) and half the row (16).
    (width - details - 16.0 - group - 12.0 - sort / 2.0, 128.0)
}

/// Split view in `mode`, its second gallery showing the main side's photos under another name.
fn split(ui: &Main, mode: i32) {
    let tiles: Vec<SideTile> = ui
        .get_browser_rows()
        .iter()
        .enumerate()
        .map(|(i, row)| SideTile {
            thumb: row.thumb,
            name: row.name,
            detail: row.size,
            marked: i == 1 || i == 2,
        })
        .collect();
    let side = ui.global::<Split>();
    side.set_tiles(ModelRc::new(VecModel::from(tiles)));
    side.set_name("Holiday 2025".into());
    side.set_place("/home/user/Pictures/Holiday 2025".into());
    side.set_current(2);
    side.set_marked(2);
    side.set_can_give(true);
    side.set_mode(mode);
}

/// Browse → Map with tiles in two shades and three marks; `online` shows the source line, else
/// the card that offers OpenStreetMap.
fn map(ui: &Main, online: bool) {
    let tile = |shade: u8| {
        let mut pixels = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(256, 256);
        for (i, pixel) in pixels.make_mut_slice().iter_mut().enumerate() {
            let water = (i % 256) + (i / 256) < 200;
            *pixel = if water {
                slint::Rgba8Pixel::new(170, 211, 223, 255)
            } else {
                slint::Rgba8Pixel::new(shade, shade, 230, 255)
            };
        }
        slint::Image::from_rgba8(pixels)
    };
    let tiles: Vec<MapTile> = (0..20)
        .map(|i| MapTile {
            x: (i % 5) as f32 * 256.0 - 60.0,
            y: (i / 5) as f32 * 256.0 - 40.0,
            size: 256.0,
            image: if online {
                tile(if i % 2 == 0 { 242 } else { 236 })
            } else {
                slint::Image::default()
            },
        })
        .collect();
    let marks = vec![
        MapMark {
            x: 220.0,
            y: 180.0,
            count: 14,
        },
        MapMark {
            x: 260.0,
            y: 210.0,
            count: 3,
        },
        MapMark {
            x: 470.0,
            y: 330.0,
            count: 128,
        },
    ];
    let view = ui.global::<MapView>();
    view.set_tiles(ModelRc::new(VecModel::from(tiles)));
    view.set_marks(ModelRc::new(VecModel::from(marks)));
    view.set_can_go_online(true);
    view.set_online(online);
    view.set_note("145 of 212 photos have a GPS position.".into());
    ui.global::<Organizer>().set_browse(6);
}

/// Browse → Music with an album listed and its third track playing.
fn music(ui: &Main) {
    let row = |title: &str, length: &str| TrackRow {
        title: title.into(),
        artist: "The Public Band".into(),
        album: "Harbour Lights".into(),
        year: "2024".into(),
        length: length.into(),
    };
    let tracks = vec![
        row("Morning Ferry", "3:41"),
        row("Salt and Rope", "4:02"),
        row("Lanterns on the Quay", "5:17"),
        row("Low Tide", "2:58"),
        row("A Long Way Home", "6:30"),
    ];
    let music = ui.global::<Music>();
    music.set_tracks(ModelRc::new(VecModel::from(tracks)));
    music.set_source("Harbour Lights".into());
    music.set_selected(2);
    music.set_playing(2);
    music.set_active(true);
    music.set_albums(ModelRc::new(VecModel::from(vec![
        slint::SharedString::from("New album"),
        "Harbour Lights".into(),
    ])));
    music.set_album_choice(1);
    music.set_now_title("Lanterns on the Quay".into());
    music.set_now_artist("The Public Band — Harbour Lights".into());
    music.set_progress(0.35);
    music.set_times("1:51 / 5:17".into());
    ui.global::<Organizer>().set_browse(7);
}

/// Browse → Books reading a comic at its third page, with a bookmark and a note.
fn books(ui: &Main, text: bool) {
    let mut pixels = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(600, 900);
    for (i, pixel) in pixels.make_mut_slice().iter_mut().enumerate() {
        let (x, y) = (i % 600, i / 600);
        let panel = (x / 300 + y / 300) % 2 == 0;
        *pixel = if x % 300 < 8 || y % 300 < 8 {
            slint::Rgba8Pixel::new(20, 20, 20, 255)
        } else if panel {
            slint::Rgba8Pixel::new(250, 236, 200, 255)
        } else {
            slint::Rgba8Pixel::new(200, 225, 250, 255)
        };
    }
    let books = ui.global::<Books>();
    books.set_rows(ModelRc::new(VecModel::from(vec![BookRow {
        name: "Harbour Tales.cbz".into(),
        kind: "Comic".into(),
        place: "Continue at page 3".into(),
    }])));
    books.set_reading(true);
    books.set_title(
        if text {
            "The Long Voyage.epub"
        } else {
            "Harbour Tales.cbz"
        }
        .into(),
    );
    books.set_page(3);
    books.set_pages(if text { 24 } else { 48 });
    books.set_page_entry("3".into());
    books.set_is_text(text);
    books.set_picture(slint::Image::from_rgba8(pixels));
    books.set_text(
        "Chapter Three\n\nThe ferry left before the light. Nobody on the quay looked up when \
         the horn sounded twice, and the gulls went on with their quarrel over the nets.\n\n\
         By noon the coast was a grey line, and then not even that."
            .into(),
    );
    books.set_marks(ModelRc::new(VecModel::from(vec![
        MarkRow {
            page: 2,
            text: "Page 2".into(),
            note: false,
            colour: 0,
            from: -1,
            to: -1,
        },
        MarkRow {
            page: 3,
            text: "The lighthouse keeper's first line".into(),
            note: true,
            colour: 0,
            from: -1,
            to: -1,
        },
        MarkRow {
            page: 3,
            text: "“the gulls went on with their quarrel” — the sound of the harbour".into(),
            note: true,
            colour: 2,
            from: 40,
            to: 76,
        },
    ])));
    ui.global::<Organizer>().set_browse(8);
}

pub(super) const SCREENS: &[Screen] = &[
    Screen {
        name: "books-comic",
        setup: |ui| books(ui, false),
    },
    Screen {
        name: "books-epub",
        setup: |ui| books(ui, true),
    },
    Screen {
        name: "music",
        setup: music,
    },
    Screen {
        name: "map-online",
        setup: |ui| map(ui, true),
    },
    Screen {
        name: "map-offline",
        setup: |ui| map(ui, false),
    },
    Screen {
        name: "split-side-by-side",
        setup: |ui| split(ui, 1),
    },
    Screen {
        name: "split-top-and-bottom",
        setup: |ui| split(ui, 2),
    },
    Screen {
        name: "filter-bar",
        setup: |ui| {
            let bar = ui.global::<Filters>();
            bar.set_visible(true);
            bar.set_format(1);
            bar.set_from("2026-04".into());
            bar.set_largest("4,5".into());
            bar.set_total(48);
            ui.set_query("holiday".into());
            ui.set_browser_descending(true);
            ui.set_browser_sort(1);
            ui.set_browser_then(2);
        },
    },
    Screen {
        name: "filter-bar-problem",
        setup: |ui| {
            let bar = ui.global::<Filters>();
            bar.set_visible(true);
            bar.set_from("May".into());
            bar.set_total(48);
            bar.set_problem("Dates read 2024, 2024-05 or 2024-05-31.".into());
        },
    },
    Screen {
        name: "menu-sort",
        setup: |ui| {
            let (x, y) = sort_button(ui);
            click(ui, x, y);
        },
    },
    Screen {
        name: "menu-sort-then",
        setup: |ui| {
            ui.set_browser_then(1);
            let (x, y) = sort_button(ui);
            click(ui, x, y);
            // The popup's top, then If equal, by below six orders, three more, two directions and
            // three rules (28 and 9 pixels each, 6 of padding).
            let top = y + 16.0 + 4.0;
            click(ui, x, top + 6.0 + 11.0 * 28.0 + 3.0 * 9.0 + 14.0);
        },
    },
    Screen {
        name: "grid-years",
        setup: |ui| {
            ui.invoke_run(Command::GroupYear);
            let group = |title: &str, first, count| PhotoGroup {
                title: title.into(),
                first,
                count,
                folded: false,
            };
            ui.set_browser_groups(ModelRc::new(VecModel::from(vec![
                group("2025", 0, 4),
                group("2026", 4, 8),
            ])));
        },
    },
];
