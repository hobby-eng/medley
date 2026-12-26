//! Render the actual Slint components with synthetic images, without a display server.
//!
//! `check_layout OUTPUT [WIDTH HEIGHT [THEME]]` writes one PNG per screen and theme into the new
//! folder OUTPUT: the views, the Browse lists, the menus, the dialogs, the slideshow and every
//! editor tool.
use slint::{
    ComponentHandle, Image, Model, ModelRc, PhysicalSize, PlatformError, Rgba8Pixel,
    SharedPixelBuffer, SharedString, VecModel,
    platform::{
        Platform, WindowAdapter,
        software_renderer::{MinimalSoftwareWindow, RepaintBufferType},
    },
};
use std::{cell::RefCell, path::Path, rc::Rc};
slint::slint! {
    #[edition = "1.19"]
    import { CanvasLayer, CanvasShape, Main, PhotoRow, PhotoGroup, PhotoLine, LineMetrics, FolderRow, Cell, Theme, Command, EditBox, Organizer, AlbumRow, CollectionRow, CountRow, AlbumPick, ShelfRow, Filters, Panels, Info, PropertyRow, System, MenuState, MenuItem, MenuRows, Choices, KeyRow, CleanRow, PhotoGrid, PixelInfo, PickedColour, Frames, ScanContrast, Planes, PlaneView, Measure, MeasureFigure, MeasureHandle, Tone, EffectLook, LevelSettings, ReplaceSettings, CurvePoint, ManualRow, ToolbarRow, Quad, MetaFields, MetaTag, TextSettings, DrawSettings, StrokeBox, ComparePhoto, CompareView, SelectSettings, JoinSettings, ScanSettings, AssociationRow, Split, SideTile, MapView, MapTile, MapMark, Music, TrackRow, Books, BookRow, MarkRow, ContentsRow, ShelfCount, TextRecognition, Translation, Colours, EffectSettings, Playback, Assistant, ChatLine, InkRun, SignatureTile, PdfShrink, PdfPages, PhotosPdf, WithoutPatient, CoverBox, GoingRow, HospitalDisc, StudyRow, Aligning, AlignMark, MadePicture, MadeRow, TurnVideos, Subject, Batch, BatchField, BatchStep } from "../ui/app.slint";
    export { CanvasLayer, CanvasShape, Main, PhotoRow, PhotoGroup, PhotoLine, LineMetrics, FolderRow, Cell, Theme, Command, EditBox, Organizer, AlbumRow, CollectionRow, CountRow, AlbumPick, ShelfRow, Filters, Panels, Info, PropertyRow, System, MenuState, MenuItem, MenuRows, Choices, KeyRow, CleanRow, PhotoGrid, PixelInfo, PickedColour, Frames, ScanContrast, Planes, PlaneView, Measure, MeasureFigure, MeasureHandle, Tone, EffectLook, LevelSettings, ReplaceSettings, CurvePoint, ManualRow, ToolbarRow, Quad, MetaFields, MetaTag, TextSettings, DrawSettings, StrokeBox, ComparePhoto, CompareView, SelectSettings, JoinSettings, ScanSettings, AssociationRow, Split, SideTile, MapView, MapTile, MapMark, Music, TrackRow, Books, BookRow, MarkRow, ContentsRow, ShelfCount, TextRecognition, Translation, Colours, EffectSettings, Playback, Assistant, ChatLine, InkRun, SignatureTile, PdfShrink, PdfPages, PhotosPdf, WithoutPatient, CoverBox, GoingRow, HospitalDisc, StudyRow, Aligning, AlignMark, MadePicture, MadeRow, TurnVideos, Subject, Batch, BatchField, BatchStep }
}

// Screens of the photo list's order and filters, of the photo's details and of Send to.
#[path = "check_layout/details.rs"]
mod details;
#[path = "check_layout/share.rs"]
mod share;
#[path = "check_layout/viewing.rs"]
mod viewing;

// The viewer's command registry, so that the menus show the rows Medley builds and the dialogs
// open through the same commands. Its key handling goes unused here.
#[allow(
    dead_code,
    reason = "the key handling and the window's own commands go unused here"
)]
#[path = "../src/workspaces/viewer/commands.rs"]
mod commands;

// The editor's colour parsing, so that Replace colour's swatches show what Medley shows; it
// finds the colour arithmetic as `super::colour`.
#[allow(dead_code, reason = "only what the colour parsing needs is used here")]
#[path = "../src/media/colour.rs"]
mod colour;
#[allow(dead_code, reason = "the replacement itself goes unused here")]
#[path = "../src/media/replace.rs"]
mod replace;

// The viewer's own layout of the gallery's lines, so that the screens show what Medley shows.
// Moves and reveals of the viewer go unused here.
#[allow(dead_code, reason = "moves and reveals of the viewer go unused here")]
#[path = "../src/workspaces/viewer/library/lines.rs"]
mod lines;

/// A batch of photos with its steps, the one at `chosen` with its settings beside it.
fn batch(ui: &Main, chosen: i32) {
    let step = |title: &str, says: &str, on| BatchStep {
        title: title.into(),
        says: says.into(),
        on,
    };
    let named = |kind, label: &str| BatchField {
        kind,
        label: label.into(),
        ..BatchField::default()
    };
    let choice = |label: &str, options: &[&str], number| BatchField {
        options: ModelRc::new(VecModel::from_iter(
            options.iter().map(|option| SharedString::from(*option)),
        )),
        number,
        ..named(1, label)
    };
    let number = |label: &str, number, (least, most, per), unit: &str| BatchField {
        number,
        least,
        most,
        per,
        unit: unit.into(),
        ..named(0, label)
    };
    let text = |kind, label: &str, text: &str| BatchField {
        text: text.into(),
        ..named(kind, label)
    };
    let tick = |label: &str, on| BatchField {
        number: i32::from(on),
        ..named(5, label)
    };
    let mut fields = match chosen {
        0 => vec![
            choice("Resize to", &["Longest side", "Width", "Height"], 0),
            number("Pixels", 2048, (1, 30_000, 1), "px"),
            tick("Smaller photos grow too", false),
        ],
        1 => vec![
            number("Exposure", 35, (-300, 300, 100), "EV"),
            number("Contrast", 12, (-100, 100, 1), ""),
            number("Saturation", 0, (-100, 100, 1), ""),
            number("Temperature", -8, (-100, 100, 1), ""),
        ],
        2 => vec![
            text(4, "Text", "© {year} Ann Lee"),
            choice("Place", &["Bottom right", "Middle", "Repeated"], 0),
            number("Size", 35, (5, 300, 10), "%"),
            text(2, "Colour", "#ffffff"),
            number("Opacity", 80, (1, 100, 1), "%"),
        ],
        3 => vec![
            choice("Model", &["Quick", "People", "Best"], 0),
            choice("Behind it", &["Clear", "A colour", "Blurred photo"], 0),
        ],
        _ => vec![
            choice("Format", &["As the photo", "JPEG", "PNG"], 1),
            number("Quality", 90, (1, 100, 1), "%"),
            text(3, "Name", "{date}_{n}"),
            number("First number", 1, (0, 999_999, 1), ""),
            tick("Keep the camera data", true),
            tick("Keep the place", false),
        ],
    };
    for (place, field) in (0..).zip(&mut fields) {
        field.place = place;
    }
    let names = |names: &[&str]| {
        ModelRc::new(VecModel::from_iter(
            names.iter().map(|name| SharedString::from(*name)),
        ))
    };
    let batch = ui.global::<Batch>();
    batch.set_steps(ModelRc::new(VecModel::from(vec![
        step("Resize", "Longest side 2048", true),
        step("Light and colour", "Exposure 0.35 EV, Contrast 12", true),
        step("Text or watermark", "© {year} Ann Lee, Bottom right", true),
        step("Remove background", "Quick, clear", false),
        step("Files", "JPEG, Quality 90%, {date}_{n}", true),
    ])));
    batch.set_chosen(chosen);
    batch.set_fields(ModelRc::new(VecModel::from(fields)));
    batch.set_kinds(names(&[
        "Resize",
        "Rotate",
        "Rotate by an angle",
        "Flip",
        "Shape",
        "Frame",
        "Cut off even borders",
        "Remove background",
        "Auto level",
        "Light and colour",
        "Levels",
        "Curve",
        "Filter",
        "Effect",
        "Sharpen",
        "Replace colour",
        "Text or watermark",
        "Clear parts on a colour",
        "Set DPI",
    ]));
    batch.set_presets(names(&["No preset", "For the web", "Print, 300 DPI"]));
    batch.set_preset(1);
    batch.set_preset_name("For the web".into());
    batch.set_count(24);
    batch.set_going(22);
    batch.set_line("24 photos, 2 skipped".into());
    batch.set_at(2);
    batch.set_name("DSC_0412.JPG".into());
    batch.set_size("6000 × 4000".into());
    batch.set_result("2026-03-15_3.jpg, 2048 × 1365".into());
    batch.set_before(picture(1200, 800, 40));
    batch.set_after(picture(1200, 800, 90));
    batch.set_online(true);
    batch.set_missing(if chosen == 3 { "4.7 MB" } else { "" }.into());
    batch.set_over_offered(true);
    batch.on_shown(|number, per| (f64::from(number) / f64::from(per)).to_string().into());
    ui.set_workspace(5);
}

/// A click at a place of the window.
fn click(ui: &Main, x: f32, y: f32) {
    let position = slint::LogicalPosition::new(x, y);
    let button = slint::platform::PointerEventButton::Left;
    for event in [
        slint::platform::WindowEvent::PointerMoved { position },
        slint::platform::WindowEvent::PointerPressed { position, button },
        slint::platform::WindowEvent::PointerReleased { position, button },
    ] {
        ui.window().dispatch_event(event);
    }
}

/// The three planes of a body made of rings.
fn planes(ui: &Main) {
    let picture = |width: u32, height: u32| {
        let mut pixels = SharedPixelBuffer::<Rgba8Pixel>::new(width, height);
        for (at, pixel) in (0_u32..).zip(pixels.make_mut_slice()) {
            let part = |at: u32, of: u32| f64::from(at) / f64::from(of) * 2.0 - 1.0;
            let far = part(at % width, width).hypot(part(at / width, height));
            let shade = match far {
                far if far > 0.95 => 0,
                far if far > 0.85 => 235,
                far if far < 0.2 => 60,
                _ => 130,
            };
            *pixel = Rgba8Pixel::new(shade, shade, shade, 255);
        }
        Image::from_rgba8(pixels)
    };
    let view = |name: &str, says: &str, picture, sides: [&str; 4]| PlaneView {
        name: name.into(),
        says: says.into(),
        picture,
        across: 0.4,
        down: 0.6,
        left: sides[0].into(),
        right: sides[1].into(),
        top: sides[2].into(),
        bottom: sides[3].into(),
    };
    let views = vec![
        view("Axial", "97 / 240", picture(400, 320), ["R", "L", "A", "P"]),
        view(
            "Coronal",
            "205 / 512",
            picture(400, 480),
            ["R", "L", "S", "I"],
        ),
        view(
            "Sagittal",
            "180 / 512",
            picture(320, 480),
            ["A", "P", "S", "I"],
        ),
        view("Seen through", "35°", picture(520, 480), [""; 4]),
    ];
    let planes = ui.global::<Planes>();
    planes.set_views(ModelRc::new(VecModel::from(views)));
    planes.set_title("CT chest 0001.dcm".into());
    planes.set_facts("512 × 512 × 240, 0.7 × 0.7 × 1 mm each".into());
    planes.set_notes(
        "The scanner was tilted by 11°: the planes across the slices lean as much.".into(),
    );
    planes.set_value("43 HU".into());
    planes.set_real(true);
    planes.set_how(0);
    planes.set_alone(-1);
    planes.set_ready(true);
    let contrast = ui.global::<ScanContrast>();
    contrast.set_available(true);
    contrast.set_shown("Soft tissue  50 / 400".into());
}

/// Measure's tools with a figure of each kind over the photo, the ellipse chosen.
fn measuring(ui: &Main) {
    let figure = |path: &str, label: &str, (x, y): (f32, f32), chosen: bool| MeasureFigure {
        path: path.into(),
        label: label.into(),
        x,
        y,
        chosen,
    };
    let handle = |x: f32, y: f32, chosen: bool| MeasureHandle { x, y, chosen };
    let oval: String = (0..=72)
        .map(|step| {
            let angle = f64::from(step) * std::f64::consts::TAU / 72.0;
            let point = (700.0 + 110.0 * angle.cos(), 250.0 + 80.0 * angle.sin());
            let letter = if step == 0 { 'M' } else { 'L' };
            format!("{letter} {:.1} {:.1} ", point.0, point.1)
        })
        .collect();
    let measure = ui.global::<Measure>();
    measure.set_on(true);
    measure.set_ready(true);
    measure.set_width(1000.0);
    measure.set_height(750.0);
    measure.set_tool(3);
    measure.set_scale("No scale in the file: lengths are in pixels. Draw a line over a known length, then press Set scale.".into());
    measure.set_figures(ModelRc::new(VecModel::from(vec![
        figure("M 100 600 L 420 540", "159 mm", (0.42, 0.72), false),
        figure("M 120 120 L 200 330 L 380 260", "89.4°", (0.2, 0.44), false),
        figure(
            "M 640 640 L 560 470 M 560 470 L 563 496 M 560 470 L 582 484",
            "a small shadow",
            (0.64, 0.853),
            false,
        ),
        figure(
            &oval,
            "6590 mm² (107 × 78 mm)\nMean 41.2 HU ± 12.6, 3 to 88",
            (0.81, 0.33),
            true,
        ),
    ])));
    measure.set_handles(ModelRc::new(VecModel::from(vec![
        handle(0.1, 0.8, false),
        handle(0.42, 0.72, false),
        handle(0.12, 0.16, false),
        handle(0.2, 0.44, false),
        handle(0.38, 0.347, false),
        handle(0.64, 0.853, false),
        handle(0.56, 0.627, false),
        handle(0.59, 0.227, true),
        handle(0.81, 0.44, true),
    ])));
    measure.set_chosen(true);
}

/// The gallery's layout and the view it last reported.
type Served = Rc<RefCell<(lines::Layout, Option<(LineMetrics, f32, f32)>)>>;

/// Answers the gallery as the viewer does: the lines near the view, from all rows and groups.
fn serve_lines(ui: &Main) -> Served {
    let served: Served = Rc::new(RefCell::new((lines::Layout::default(), None)));
    let (weak, state) = (ui.as_weak(), served.clone());
    ui.on_browser_lines_wanted(move |metrics, top, visible| {
        state.borrow_mut().1 = Some((metrics, top, visible));
        if let Some(ui) = weak.upgrade() {
            answer(&ui, &state);
        }
    });
    served
}

/// Lays the current rows and groups out for the view last reported, as a refresh does.
fn answer(ui: &Main, served: &Served) {
    let mut served = served.borrow_mut();
    let Some((metrics, top, visible)) = served.1.clone() else {
        return;
    };
    let layout = &mut served.0;
    let groups: Vec<PhotoGroup> = ui.get_browser_groups().iter().collect();
    layout.set_groups(&groups, ui.get_browser_rows().row_count());
    layout.set_view(metrics, top, visible);
    ui.set_browser_lines(ModelRc::new(VecModel::from(layout.shown())));
    ui.set_browser_lines_height(layout.height());
}

/// Translate online as Settings shows it with DeepL chosen and no key kept yet.
fn translate_online(ui: &Main) {
    let translation = ui.global::<Translation>();
    translation.set_languages(ModelRc::from(
        ["English", "German"].map(SharedString::from).as_slice(),
    ));
    translation.set_online(true);
    translation.set_service(1);
    translation.set_service_name("DeepL".into());
    translation.set_key_needed(true);
    translation.set_terms(
        "Translate online sends the text to DeepL in Germany. With a free key (one ending in :fx) \
         DeepL's terms let it keep the text and use it to improve its service; with a Pro key it \
         keeps the text only while it translates. A key comes from your DeepL account."
            .into(),
    );
    translation.set_key_status("The key for DeepL is kept in the system keyring.".into());
}

/// Every component gets a window of its own, so popups never carry over between screens.
struct SnapshotPlatform;
impl Platform for SnapshotPlatform {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        Ok(MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer))
    }
}

/// View → Compare with three photos in layout `mode`.
fn compare(ui: &Main, mode: i32) {
    let photos: Vec<ComparePhoto> = [(4000, 3000, 3), (4000, 3000, 7), (3000, 4000, 11)]
        .iter()
        .enumerate()
        .map(|(i, &(w, h, seed))| ComparePhoto {
            image: picture(w / 10, h / 10, seed),
            name: format!("IMG_20{}.jpg", 40 + i).into(),
            info: format!("{w} × {h} · 3.{i} MB").into(),
        })
        .collect();
    ui.set_compare_photos(ModelRc::new(VecModel::from(photos)));
    ui.set_compare_difference(picture(400, 300, 1));
    ui.set_compare_changed("12.5 % of the pixels differ noticeably".into());
    ui.set_compare_mode(mode);
    ui.set_workspace(2);
}

/// A smooth synthetic picture; `seed` changes its colours.
fn picture(width: u32, height: u32, seed: u8) -> Image {
    let mut buffer = SharedPixelBuffer::<Rgba8Pixel>::new(width, height);
    for (i, p) in buffer.make_mut_slice().iter_mut().enumerate() {
        let x = (i as u32 % width) * 255 / width;
        let y = (i as u32 / width) * 255 / height;
        *p = Rgba8Pixel::new(
            (x as u8).wrapping_add(seed.wrapping_mul(40)),
            (y as u8).wrapping_add(seed.wrapping_mul(17)),
            110u8.wrapping_add(seed.wrapping_mul(29)),
            255,
        );
    }
    Image::from_rgba8(buffer)
}

/// The tint over what is not the subject, a round one in the middle.
fn shade(width: u32, height: u32) -> Image {
    let mut buffer = SharedPixelBuffer::<Rgba8Pixel>::new(width, height);
    for (i, p) in buffer.make_mut_slice().iter_mut().enumerate() {
        let (x, y) = (i as u32 % width, i as u32 / width);
        let (dx, dy) = (x.abs_diff(width / 2), y.abs_diff(height / 2));
        let inside = dx * dx + dy * dy < (height / 3).pow(2);
        *p = Rgba8Pixel::new(230, 30, 60, if inside { 0 } else { 150 });
    }
    Image::from_rgba8(buffer)
}

fn names(items: &[&str]) -> ModelRc<SharedString> {
    ModelRc::new(VecModel::from(
        items
            .iter()
            .map(|s| SharedString::from(*s))
            .collect::<Vec<_>>(),
    ))
}

/// The first row a video.
fn video_row(ui: &Main) {
    let rows = ui.get_browser_rows();
    if let Some(mut row) = rows.row_data(0) {
        row.name = "beach.mp4".into();
        row.format = "MP4".into();
        row.kind = 3;
        rows.set_row_data(0, row);
    }
}

/// A signature drawn as a pen leaves it, in a box `width` × `height` of path units: a wave in
/// widths from thin to full.
fn ink_runs(width: f32, height: f32) -> ModelRc<InkRun> {
    let runs: Vec<InkRun> = (0..6)
        .map(|step| {
            let (x0, x1) = (
                width * 0.1 + width * 0.13 * step as f32,
                width * 0.1 + width * 0.13 * (step as f32 + 1.0),
            );
            let (y0, y1) = (
                height * (0.3 + 0.08 * (step % 3) as f32),
                height * (0.7 - 0.08 * (step % 2) as f32),
            );
            InkRun {
                path: format!("M {x0} {y0} L {x1} {y1}").into(),
                width: height / 25.0 * (0.5 + 0.15 * step as f32),
            }
        })
        .collect();
    ModelRc::new(VecModel::from(runs))
}

/// The same synthetic folder for every screen.
fn fill(ui: &Main) {
    let rows = (0..12)
        .map(|n| PhotoRow {
            name: format!("holiday-{:02}.jpg", n + 1).into(),
            thumb: picture(240, 160, n),
            format: "JPEG".into(),
            dims: "4032 × 3024".into(),
            size: format!("{}.{} MiB", 2 + n % 4, n % 10).into(),
            date: format!("2026-0{}-1{} 10:3{}", 4 + n / 6, n % 9, n % 6).into(),
            marked: false,
            favorite: false,
            kind: 0,
        })
        .collect::<Vec<_>>();
    ui.set_browser_rows(ModelRc::new(VecModel::from(rows)));
    ui.set_browser_selected(0);
    let folder = |name: &str, depth, selected, expanded| FolderRow {
        name: name.into(),
        path: format!("/public/{name}").into(),
        depth,
        selected,
        expanded,
        expandable: true,
    };
    ui.set_folders(ModelRc::new(VecModel::from(vec![
        folder("Pictures", 0, false, true),
        folder("2025", 1, false, false),
        folder("2026", 1, false, true),
        folder("Garden", 2, false, false),
        folder("Holiday", 2, true, false),
        folder("Home", 0, false, false),
        folder("Computer", 0, false, false),
    ])));
    ui.set_tags(names(&["Landscape", "Travel", "Family"]));
    ui.set_browser_location("Holiday".into());
    ui.set_browser_path("/public/Pictures/2026/Holiday/holiday-01.jpg".into());
    ui.set_browser_status("/public/Pictures/2026/Holiday/holiday-01.jpg".into());
    ui.set_browser_tags("Travel, Family".into());
    let fact = |label: &str, value: &str| Cell {
        label: label.into(),
        value: value.into(),
        ..Default::default()
    };
    ui.set_browser_facts(ModelRc::new(VecModel::from(vec![
        fact("Taken", "2026-04-10 10:30"),
        fact("Camera make", "Public Camera"),
        fact("Camera model", "X100"),
    ])));
    ui.set_browser_more_facts(ModelRc::new(VecModel::from(vec![
        fact("Exposure time", "1/250 s"),
        fact("Aperture", "f/5.6"),
        fact("ISO", "200"),
        fact("Flash", "Did not fire, auto"),
    ])));
    ui.set_browser_structure("File: 2.1 MiB\nFormat: JPEG\n        0  SOI\n        2  APP1 · 12.0 KiB · Exif\n    12290  DQT · 132 B\n    12424  SOF0 · 17 B\n    12443  SOS · 2.1 MiB".into());
    // The groups the Clean tool lists, as `clean::Group::ALL` numbers them.
    let clean = |group, label: &str, detail: &str, remove| CleanRow {
        group,
        label: label.into(),
        detail: detail.into(),
        remove,
    };
    ui.set_clean_rows(model(vec![
        clean(0, "Location (GPS)", "", true),
        clean(1, "Camera, lens and exposure", "", true),
        clean(2, "Dates and times", "", true),
        clean(
            6,
            "Maker notes",
            "Go with any change to the camera data.",
            true,
        ),
        clean(7, "Previews and extra images", "8.1 KiB", true),
        clean(9, "Colour profile (ICC)", "3.1 KiB", false),
    ]));
    ui.set_clean_profile(true);
    ui.set_clean_jpeg(true);
    ui.set_clean_orientation(true);
    ui.set_clean_supported(true);
    let photo = picture(800, 600, 3);
    ui.set_browser_preview(photo.clone());
    ui.set_edit_preview(photo);
    ui.set_browser_native_preview(true);
    ui.set_edit_width(4032);
    ui.set_edit_height(3024);
    ui.set_edit_steps(2);
    ui.set_edit_can_undo(true);
    ui.set_app_version("0.1.0".into());
    let colours = ui.global::<Colours>();
    colours.on_of(|text| match replace::parse(&text) {
        Some([r, g, b]) => slint::Color::from_rgb_u8(r, g, b),
        None => slint::Color::from_argb_u8(0, 0, 0, 0),
    });
    colours.on_valid(|text| replace::parse(&text).is_some());
    colours.on_code(|c| replace::hex([c.red(), c.green(), c.blue()]).into());
    ui.set_project_page(env!("CARGO_PKG_REPOSITORY").into());
    ui.set_issue_page(concat!(env!("CARGO_PKG_REPOSITORY"), "/issues").into());
    ui.set_support_facts(
        "Medley 0.1.0 (with StegoCode)\nSystem: Ubuntu 26.04 LTS (linux x86_64)\nDesktop: GNOME, wayland"
            .into(),
    );
    // The editor asks for its first crop box: the whole photo.
    ui.on_crop_initial(|_, _, w, h| EditBox { x: 0, y: 0, w, h });
    fill_organizer(ui);
}

fn model<T: Clone + 'static>(rows: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(rows))
}

/// The same albums, collections, tags and dates for every screen.
fn fill_organizer(ui: &Main) {
    let organizer = ui.global::<Organizer>();
    let pick = |name: &str, albums: &[&str], favorites| AlbumPick {
        name: name.into(),
        albums: names(albums),
        favorites,
    };
    organizer.set_picks(model(vec![
        pick("Favorites", &["Travel", "Family", "Nature"], true),
        pick("Trips", &["Alps 2025", "Sea 2026"], false),
    ]));
    organizer.set_loose(names(&["City walks"]));
    let shelf = |name: &str, depth, album, current| ShelfRow {
        name: name.into(),
        depth,
        album,
        current,
    };
    organizer.set_shelves(model(
        [
            ("Photos", 1240),
            ("Video", 36),
            ("Music", 312),
            ("Books", 45),
        ]
        .iter()
        .map(|(name, count)| ShelfCount {
            name: (*name).into(),
            count: *count,
        })
        .collect(),
    ));
    organizer.set_shelf(model(vec![
        shelf("Favorites", 0, false, false),
        shelf("Travel", 1, true, false),
        shelf("Family", 1, true, false),
        shelf("Nature", 1, true, false),
        shelf("Trips", 0, false, false),
        shelf("Alps 2025", 1, true, false),
        shelf("Sea 2026", 1, true, true),
        shelf("City walks", 0, true, false),
    ]));
    let album = |name: &str, detail: &str, categories: &str, heading: &str| AlbumRow {
        name: name.into(),
        detail: detail.into(),
        categories: categories.into(),
        heading: heading.into(),
        menu: true,
    };
    organizer.set_albums(model(vec![
        album(
            "Alps 2025",
            "48 photos · Alps · made 2025-08-20",
            "Hiking, Mountains",
            "Hiking",
        ),
        album(
            "Sea 2026",
            "126 photos · Holiday · made 2026-06-02",
            "Sea, Summer",
            "Sea",
        ),
        album(
            "City walks",
            "12 photos · Pictures · made 2026-02-01",
            "",
            "No category",
        ),
        album("Family", "30 photos · 2026 · made 2026-12-12", "", ""),
        album("Nature", "9 photos · Garden · made 2026-12-12", "", ""),
        album("Travel", "17 photos · Holiday · made 2026-12-12", "", ""),
    ]));
    let collection = |name: &str, detail: &str, menu| CollectionRow {
        name: name.into(),
        detail: detail.into(),
        menu,
    };
    organizer.set_collections(model(vec![
        collection("Favorites", "3 categories: Travel, Family, Nature", false),
        collection("Trips", "2 albums: Alps 2025, Sea 2026", true),
    ]));
    let count = |name: &str, count, depth, branch, open| CountRow {
        name: name.into(),
        count,
        depth,
        branch,
        open,
    };
    organizer.set_tags(model(vec![
        count("Family", 4, 0, false, false),
        count("Landscape", 7, 0, false, false),
        count("Travel", 12, 0, false, false),
    ]));
    organizer.set_dates(model(vec![
        count("2025", 48, 0, true, false),
        count("2026", 144, 0, true, true),
        count("April 2026", 6, 1, true, true),
        count("10 April 2026", 2, 2, false, false),
        count("13 April 2026", 4, 2, false, false),
        count("May 2026", 6, 1, true, false),
        count("June 2026", 132, 1, true, false),
        count("No date", 3, 0, false, false),
    ]));
    let rows = ui.get_browser_rows();
    for n in [0, 3] {
        if let Some(mut row) = rows.row_data(n) {
            row.favorite = true;
            rows.set_row_data(n, row);
        }
    }
}

/// An album with two photos that are no longer where it says.
fn album_with_missing(ui: &Main) {
    let organizer = ui.global::<Organizer>();
    organizer.set_in_album(true);
    organizer.set_missing(2);
    ui.set_browser_location("Sea 2026".into());
    let rows = ui.get_browser_rows();
    for n in [4, 5] {
        if let Some(mut row) = rows.row_data(n) {
            row.thumb = Image::default();
            row.dims = "Missing".into();
            rows.set_row_data(n, row);
        }
    }
}

/// One screen: `setup` turns a fresh window into the state to draw.
struct Screen {
    name: &'static str,
    setup: fn(&Main),
}

fn group_by_month(ui: &Main) {
    ui.set_browser_group(2);
    let group = |title: &str, first, count| PhotoGroup {
        title: title.into(),
        first,
        count,
        folded: false,
    };
    ui.set_browser_groups(ModelRc::new(VecModel::from(vec![
        group("April 2026", 0, 6),
        group("May 2026", 6, 6),
    ])));
}

/// Three photos of the selection besides the current one.
fn select_some(ui: &Main) {
    let rows = ui.get_browser_rows();
    for n in [1, 2, 5] {
        if let Some(mut row) = rows.row_data(n) {
            row.marked = true;
            rows.set_row_data(n, row);
        }
    }
    ui.set_browser_marked(3);
}

fn editor(ui: &Main, tool: i32) {
    ui.set_workspace(1);
    ui.set_edit_tool(tool);
}

const SCREENS: &[Screen] = &[
    Screen {
        name: "grid",
        setup: |_| {},
    },
    Screen {
        name: "grid-groups",
        setup: |ui| group_by_month(ui),
    },
    Screen {
        name: "browse-albums",
        setup: |ui| {
            ui.global::<Organizer>().set_album_sort(3);
            ui.global::<Organizer>().set_browse(1);
        },
    },
    Screen {
        name: "browse-favorites",
        setup: |ui| {
            let organizer = ui.global::<Organizer>();
            organizer.set_collection("Favorites".into());
            organizer.set_in_favorites(true);
            let row = |name: &str, detail: &str, menu| AlbumRow {
                name: name.into(),
                detail: detail.into(),
                menu,
                ..Default::default()
            };
            organizer.set_albums(model(vec![
                row("All favorites", "41 photos with a star", false),
                row("Family", "30 photos · 2026 · made 2026-12-12", true),
                row("Nature", "9 photos · Garden · made 2026-12-12", true),
                row("Travel", "17 photos · Holiday · made 2026-12-12", true),
            ]));
            organizer.set_browse(1);
        },
    },
    Screen {
        name: "join-canvas",
        setup: |ui| {
            let layer = |seed, x: f32, y: f32, w: f32, h: f32, opacity: f32| CanvasLayer {
                picture: picture(160, 120, seed),
                x,
                y,
                w,
                h,
                opacity,
                name: format!("holiday-0{seed}.jpg").into(),
            };
            ui.set_canvas_layers(model(vec![
                layer(1, 20.0, 20.0, 800.0, 600.0, 1.0),
                layer(2, 840.0, 20.0, 800.0, 600.0, 1.0),
                layer(3, 600.0, 380.0, 480.0, 360.0, 0.7),
            ]));
            ui.set_canvas_width(1660);
            ui.set_canvas_height(760);
            ui.set_canvas_background("#FFFFFF".into());
            ui.set_canvas_selected(2);
            ui.set_canvas_shape(CanvasShape {
                opacity: 70.0,
                left: 0.0,
                top: 5.0,
                right: 0.0,
                bottom: 0.0,
            });
            ui.set_workspace(3);
        },
    },
    Screen {
        name: "books-text-sepia",
        setup: |ui| {
            let books = ui.global::<Books>();
            books.set_title("A Story.epub".into());
            books.set_reading(true);
            books.set_is_text(true);
            books.set_page(2);
            books.set_pages(12);
            books.set_page_entry("2".into());
            books.set_text(
                "Chapter Two\n\nThe harbour was quiet in the early light. Boats rocked at their \
                 moorings, and the smell of salt and tar hung over the water.\n\nShe walked along \
                 the quay, counting the masts, as her father had taught her when she was small."
                    .into(),
            );
            books.set_theme(2);
            books.set_font_size(18);
            books.set_finding(true);
            books.set_find_text("harbour".into());
            ui.global::<Organizer>().set_browse(8);
        },
    },
    Screen {
        name: "books-pages",
        setup: |ui| {
            let books = ui.global::<Books>();
            books.set_title("A Story.epub".into());
            books.set_reading(true);
            books.set_is_text(true);
            books.set_page(2);
            books.set_pages(12);
            books.set_page_entry("2".into());
            let paragraph = "The harbour was quiet in the early light. Boats rocked at their moorings, \
                             and the smell of salt and tar hung over the water. She walked along the \
                             quay, counting the masts, as her father had taught her when she was small.";
            books.set_text(vec![paragraph; 14].join("\n\n").into());
            books.set_font_size(17);
            books.set_mode(1);
            ui.global::<Organizer>().set_browse(8);
        },
    },
    Screen {
        name: "books-continuous",
        setup: |ui| {
            let books = ui.global::<Books>();
            books.set_title("A Story.epub".into());
            books.set_reading(true);
            books.set_is_text(true);
            books.set_page(2);
            books.set_pages(12);
            books.set_text_page(2);
            books.set_page_entry("2".into());
            books.set_before("The end of the first chapter: the boats came home.".into());
            books.set_text("Chapter Two\n\nThe harbour was quiet in the early light.".into());
            books.set_after("Chapter Three\n\nBy noon the wind had turned.".into());
            books.set_font_size(17);
            books.set_mode(2);
            ui.global::<Organizer>().set_browse(8);
        },
    },
    Screen {
        name: "books-signing",
        setup: |ui| {
            let books = ui.global::<Books>();
            books.set_title("Lease agreement.pdf".into());
            books.set_reading(true);
            books.set_page(3);
            books.set_pages(4);
            books.set_page_entry("3".into());
            books.set_picture(picture(600, 840, 9));
            books.set_can_sign(true);
            books.set_sign_runs(ink_runs(1000.0, 222.0));
            books.set_sign_aspect(4.5);
            books.set_sign_ink(slint::Color::from_rgb_u8(22, 46, 128));
            books.set_sign_x(0.58);
            books.set_sign_y(0.25);
            books.set_sign_w(0.32);
            books.set_signing(true);
            ui.global::<Organizer>().set_browse(8);
        },
    },
    Screen {
        name: "browse-collections",
        setup: |ui| ui.global::<Organizer>().set_browse(2),
    },
    Screen {
        name: "browse-tags",
        setup: |ui| ui.global::<Organizer>().set_browse(3),
    },
    Screen {
        name: "browse-dates",
        setup: |ui| ui.global::<Organizer>().set_browse(4),
    },
    Screen {
        name: "album-missing",
        setup: |ui| album_with_missing(ui),
    },
    Screen {
        name: "menu-browse",
        setup: |ui| ui.set_open_menu(7),
    },
    Screen {
        name: "dialog-new-album",
        setup: |ui| {
            let organizer = ui.global::<Organizer>();
            organizer.set_dialog(1);
            organizer.set_name("Sea 2026".into());
            organizer.set_categories("Sea, Summer".into());
            ui.invoke_show_names();
        },
    },
    Screen {
        name: "dialog-move",
        setup: |ui| {
            let organizer = ui.global::<Organizer>();
            organizer.set_plan_title("Move 2 photos to Garden?".into());
            organizer.set_plan_text("The files move on the disk. Albums that list them follow them; a name taken in the folder is never replaced.".into());
            organizer.set_plan_lines(names(&[
                "holiday-02.jpg  ·  from /public/Pictures/2026/Holiday",
                "holiday-03.jpg  ·  from /public/Pictures/2026/Holiday",
                "holiday-04.jpg stays: that name is taken in the folder.",
            ]));
            organizer.set_plan_confirm("Move photos".into());
            ui.invoke_show_plan();
        },
    },
    Screen {
        name: "grid-selection",
        setup: |ui| select_some(ui),
    },
    Screen {
        name: "table-selection",
        setup: |ui| {
            ui.set_browser_view(1);
            select_some(ui);
        },
    },
    Screen {
        name: "list",
        setup: |ui| ui.set_browser_view(0),
    },
    Screen {
        name: "table",
        setup: |ui| {
            ui.set_browser_view(1);
            group_by_month(ui);
        },
    },
    Screen {
        name: "preview",
        setup: |ui| ui.set_browser_view(3),
    },
    Screen {
        name: "preview-video",
        setup: |ui| {
            ui.set_browser_view(3);
            video_row(ui);
            ui.global::<Playback>().set_available(true);
        },
    },
    Screen {
        name: "preview-video-playing",
        setup: |ui| {
            ui.set_browser_view(3);
            video_row(ui);
            let playback = ui.global::<Playback>();
            playback.set_available(true);
            playback.set_playing(true);
            playback.set_paused(false);
            playback.set_frame(picture(1280, 720, 5));
            playback.set_position(62.0);
            playback.set_duration(225.0);
            playback.set_time("1:02 / 3:45".into());
        },
    },
    Screen {
        name: "preview-video-turned",
        setup: |ui| {
            ui.set_browser_view(3);
            video_row(ui);
            let playback = ui.global::<Playback>();
            playback.set_available(true);
            playback.set_playing(true);
            playback.set_frame(picture(720, 1280, 5));
            playback.set_duration(225.0);
            playback.set_time("0:00 / 3:45".into());
            playback.set_turn(270);
            playback.set_offered(true);
        },
    },
    Screen {
        name: "preview-grid",
        setup: |ui| {
            ui.set_browser_view(3);
            ui.global::<PhotoGrid>().set_shown(true);
            ui.global::<PhotoGrid>().set_size(256);
            ui.set_photo_width(4032);
        },
    },
    Screen {
        name: "preview-grid-zoomed",
        setup: |ui| {
            ui.set_browser_view(3);
            ui.set_photo_zoom(2.0);
            ui.global::<PhotoGrid>().set_shown(true);
            ui.global::<PhotoGrid>().set_size(256);
            ui.set_photo_width(4032);
        },
    },
    Screen {
        name: "preview-pixel-info",
        setup: |ui| {
            ui.set_browser_view(3);
            let info = ui.global::<PixelInfo>();
            info.set_on(true);
            info.set_text("x 2016 y 1512 · #A1B2C3 · RGB 161 178 195 · HSL 210° 22% 70%".into());
            info.set_colour(slint::Color::from_rgb_u8(161, 178, 195));
            let picked: Vec<PickedColour> = [(161, 178, 195), (230, 40, 90), (20, 200, 120)]
                .into_iter()
                .map(|(r, g, b)| PickedColour {
                    hex: format!("#{r:02X}{g:02X}{b:02X}").into(),
                    colour: slint::Color::from_rgb_u8(r, g, b),
                })
                .collect();
            info.set_picked(ModelRc::new(VecModel::from(picked)));
        },
    },
    Screen {
        name: "preview-measure",
        setup: |ui| {
            ui.set_browser_view(3);
            measuring(ui);
        },
    },
    Screen {
        name: "preview-measure-words",
        setup: |ui| {
            ui.set_browser_view(3);
            measuring(ui);
            let measure = ui.global::<Measure>();
            measure.set_tool(5);
            measure.set_writing(true);
            measure.set_words("a small shadow".into());
        },
    },
    Screen {
        name: "preview-marked",
        setup: |ui| {
            ui.set_browser_view(3);
            ui.global::<Measure>().set_marks("3 marks".into());
        },
    },
    Screen {
        name: "preview-scan",
        setup: |ui| {
            ui.set_browser_view(3);
            ui.set_photo_frame(117);
            ui.set_photo_frames(240);
            ui.global::<Frames>().set_motion(1);
            let contrast = ui.global::<ScanContrast>();
            contrast.set_available(true);
            contrast.set_hounsfield(true);
            contrast.set_chosen(5);
            contrast.set_shown("Soft tissue  50 / 400".into());
            contrast.set_body(true);
        },
    },
    Screen {
        name: "planes-reading",
        setup: |ui| {
            ui.set_workspace(4);
            planes(ui);
            let planes = ui.global::<Planes>();
            planes.set_ready(false);
            planes.set_progress(0.4);
        },
    },
    Screen {
        name: "planes",
        setup: |ui| {
            ui.set_workspace(4);
            planes(ui);
        },
    },
    Screen {
        name: "planes-one",
        setup: |ui| {
            ui.set_workspace(4);
            planes(ui);
            let planes = ui.global::<Planes>();
            planes.set_how(1);
            planes.set_alone(1);
        },
    },
    Screen {
        name: "preview-measure-scale",
        setup: |ui| {
            ui.set_browser_view(3);
            measuring(ui);
            let measure = ui.global::<Measure>();
            measure.set_asking(true);
            measure.set_known("a coin".into());
            measure.set_problem("Type a length, such as 50 mm, 5 cm or 2 in.".into());
        },
    },
    Screen {
        name: "large",
        setup: |ui| ui.set_browser_view(4),
    },
    Screen {
        name: "more-details-folded",
        setup: |ui| ui.set_details_more(false),
    },
    Screen {
        name: "no-menu-no-panels",
        setup: |ui| {
            ui.set_menu_visible(false);
            ui.set_folders_visible(false);
            ui.set_details_visible(false);
        },
    },
    Screen {
        name: "empty",
        setup: |ui| {
            ui.set_browser_rows(ModelRc::default());
            ui.set_browser_selected(-1);
        },
    },
    Screen {
        name: "full-screen",
        setup: |ui| {
            ui.set_photo_full(true);
            ui.set_full_photo(true);
        },
    },
    Screen {
        name: "slideshow",
        setup: |ui| {
            ui.set_slideshow(true);
            ui.set_full_photo(true);
        },
    },
    Screen {
        name: "menu-file",
        setup: |ui| ui.set_open_menu(1),
    },
    Screen {
        name: "menu-edit",
        setup: |ui| ui.set_open_menu(2),
    },
    Screen {
        name: "menu-view",
        setup: |ui| ui.set_open_menu(3),
    },
    Screen {
        name: "menu-image",
        setup: |ui| ui.set_open_menu(4),
    },
    Screen {
        name: "menu-tools",
        setup: |ui| ui.set_open_menu(5),
    },
    Screen {
        name: "menu-help",
        setup: |ui| ui.set_open_menu(6),
    },
    Screen {
        name: "dialog-save",
        setup: |ui| ui.invoke_run(Command::SaveCopy),
    },
    Screen {
        name: "dialog-rename",
        setup: |ui| ui.invoke_run(Command::Rename),
    },
    Screen {
        name: "dialog-tags",
        setup: |ui| ui.invoke_run(Command::EditTags),
    },
    Screen {
        name: "batch",
        setup: |ui| batch(ui, 1),
    },
    Screen {
        name: "batch-both",
        setup: |ui| {
            batch(ui, 0);
            let batch = ui.global::<Batch>();
            batch.set_view(1);
            batch.set_own(true);
            batch.set_line("24 photos, 2 skipped, 1 with steps of their own".into());
            batch.set_busy(true);
            batch.set_progress(0.4);
            batch.set_status("9 of 22: DSC_0412.JPG".into());
        },
    },
    Screen {
        name: "batch-text",
        setup: |ui| {
            batch(ui, 2);
            let batch = ui.global::<Batch>();
            batch.set_skipped(true);
            batch.set_problem("The text is empty: type one, or take the step out.".into());
            batch.set_after(Image::default());
        },
    },
    Screen {
        name: "batch-files",
        setup: |ui| {
            batch(ui, 4);
            let batch = ui.global::<Batch>();
            batch.set_status(
                "Saved 20 photos into /home/ann/Pictures/For the site. 2 photos failed.".into(),
            );
            batch.set_saved_in("/home/ann/Pictures/For the site".into());
            batch.set_problems(ModelRc::new(VecModel::from(vec![
                "DSC_0420.JPG: The file is no picture.".into(),
                "DSC_0421.JPG: There is no room on the disk.".into(),
            ])));
            batch.set_over_offered(false);
        },
    },
    Screen {
        name: "batch-failed",
        setup: |ui| {
            batch(ui, 1);
            ui.global::<Batch>()
                .set_problems(ModelRc::new(VecModel::from(vec![
                    "DSC_0420.JPG: The file is no picture.".into(),
                    "DSC_0421.JPG: There is no room on the disk.".into(),
                ])));
            click(ui, 773.0, 742.0);
        },
    },
    Screen {
        name: "batch-add",
        setup: |ui| {
            batch(ui, 3);
            click(ui, 224.0, 180.0);
        },
    },
    Screen {
        name: "batch-preset",
        setup: |ui| {
            batch(ui, 0);
            click(ui, 994.0, 126.0);
        },
    },
    Screen {
        name: "dialog-scan",
        setup: |ui| {
            ui.set_scan_names(ModelRc::new(VecModel::from(vec![SharedString::from(
                "Canon LiDE 300",
            )])));
            ui.invoke_show_scan();
            // After three pages, into an album, with their strip.
            ui.set_scan_album_names(ModelRc::new(VecModel::from(vec![
                SharedString::from("No album"),
                SharedString::from("Letters"),
            ])));
            ui.set_scan_album(1);
            ui.set_scan_pages(3);
            let page = slint::Image::from_rgba8(slint::SharedPixelBuffer::clone_from_slice(
                &[235u8; 4 * 113 * 160],
                113,
                160,
            ));
            ui.set_scan_thumbs(ModelRc::new(VecModel::from(vec![page; 3])));
            ui.set_scan_status(
                "Scanned 1 page into Scans. Scan the next page, or Done to see them. Added 1 \
                 page to Letters; only links are kept, the files stay where they are."
                    .into(),
            );
        },
    },
    Screen {
        name: "dialog-assistant",
        setup: |ui| {
            let assistant = ui.global::<Assistant>();
            assistant.set_available(true);
            assistant.set_keyed(true);
            let lines = [
                (0, "Which photos from the beach in July have a place?"),
                (2, "Claude used list files."),
                (
                    1,
                    "Twelve photos of July were taken at the beach; nine of them have a place.",
                ),
                (0, "Put them into the album Summer."),
            ]
            .map(|(who, text)| ChatLine {
                who,
                text: text.into(),
            });
            assistant.set_lines(ModelRc::new(VecModel::from(lines.to_vec())));
            assistant.set_asking(
                "Add 9 files to the album Summer (as links; the files stay where they are)".into(),
            );
            assistant.set_busy(true);
            assistant.set_status("Claude is answering…".into());
            ui.invoke_show_assistant();
        },
    },
    Screen {
        name: "dialog-settings-assistant",
        setup: |ui| {
            let assistant = ui.global::<Assistant>();
            assistant.set_available(true);
            assistant.set_default_model("claude-opus-5-5".into());
            assistant.set_terms("The assistant sends your messages and what its tools read to Anthropic, with your own key.".into());
            ui.invoke_show_settings();
        },
    },
    Screen {
        name: "dialog-associations",
        setup: |ui| {
            let rows: Vec<AssociationRow> = [
                ("JPEG", "Image Viewer", false),
                ("PNG", "", true),
                ("WebP", "Image Viewer", false),
                ("TIFF", "GIMP", false),
                ("GIF", "Image Viewer", false),
                ("BMP", "Image Viewer", false),
                ("ICO", "Image Viewer", false),
                ("TGA", "", false),
                ("PSD", "GIMP", false),
                ("HEIF", "Image Viewer", false),
                ("AVIF", "Image Viewer", false),
                ("DICOM", "", false),
                ("Font", "Fonts", false),
                ("Camera raw", "darktable", false),
            ]
            .iter()
            .map(|&(name, program, medley)| AssociationRow {
                name: name.into(),
                program: program.into(),
                medley,
                ticked: !medley && !["PSD", "DICOM", "Font", "Camera raw"].contains(&name),
            })
            .collect();
            ui.invoke_show_associations();
            ui.set_association_rows(ModelRc::new(VecModel::from(rows)));
            ui.set_association_earlier(true);
            ui.set_association_busy(false);
        },
    },
    Screen {
        name: "dialog-join",
        setup: |ui| ui.invoke_run(Command::JoinImages),
    },
    Screen {
        name: "dialog-structure",
        setup: |ui| ui.invoke_run(Command::FileStructure),
    },
    Screen {
        name: "dialog-shortcuts",
        setup: |ui| ui.invoke_run(Command::Shortcuts),
    },
    Screen {
        name: "dialog-batch-clean",
        setup: |ui| {
            let rows: Vec<CleanRow> = [
                "Location (GPS)",
                "Camera, lens and exposure",
                "Dates",
                "Colour profile (ICC)",
            ]
            .iter()
            .enumerate()
            .map(|(i, label)| CleanRow {
                group: i as i32,
                label: (*label).into(),
                detail: "".into(),
                remove: i < 3,
            })
            .collect();
            ui.set_batch_clean_rows(ModelRc::new(VecModel::from(rows)));
            ui.invoke_run(Command::BatchClean);
        },
    },
    Screen {
        name: "dialog-metadata",
        setup: |ui| {
            ui.set_meta(MetaFields {
                place: "43.2965, 5.3698".into(),
                description: "Harbour at dawn".into(),
                author: "A. Painter".into(),
                copyright: "© 2026 A. Painter".into(),
                taken: "2026-04-10 10:30:00".into(),
                keywords: "sea, boats".into(),
                has_xmp: false,
            });
            ui.set_meta_beside(true);
            ui.invoke_show_metadata();
        },
    },
    Screen {
        name: "dialog-metadata-all",
        setup: |ui| {
            let row = |heading: &str, name: &str, value: &str, editable: bool| MetaTag {
                heading: heading.into(),
                name: name.into(),
                value: value.into(),
                editable,
                kind: if name.starts_with("dc:") {
                    1
                } else if name == "Comment" {
                    2
                } else {
                    0
                },
            };
            let rows = vec![
                row("EXIF · Image", "Make", "Public Camera", true),
                row("", "Model", "X100", true),
                row("", "Orientation", "1", true),
                row("", "XResolution", "300/1", true),
                row("EXIF · Exif", "ExposureTime", "1/250", true),
                row("", "FNumber", "56/10", true),
                row("", "MakerNote", "(4096 bytes)", false),
                row("", "UserComment", "Harbour at dawn", true),
                row("EXIF · GPS", "GPSLatitudeRef", "N", true),
                row("", "GPSLatitude", "43/1 17/1 4740/100", true),
                row("XMP", "dc:title[x-default]", "Harbour", true),
                row("", "dc:subject[1]", "sea", true),
                row("JPEG comment", "Comment", "", true),
            ];
            ui.set_meta_tags(ModelRc::new(VecModel::from(rows)));
            ui.set_meta_counts(ModelRc::new(VecModel::from(vec![10, 2, 1])));
            ui.set_meta_exif(MetaFields {
                taken: "2026-04-10 10:30:00".into(),
                ..MetaFields::default()
            });
            // The camera data tab: its fields, then every camera data value.
            ui.set_meta_tab(1);
            ui.invoke_show_metadata();
        },
    },
    Screen {
        name: "dialog-signature",
        setup: |ui| {
            let inks = [
                (16, 16, 20),
                (24, 72, 190),
                (22, 46, 128),
                (190, 30, 36),
                (24, 110, 56),
                (96, 44, 150),
            ]
            .map(|(r, g, b)| slint::Color::from_rgb_u8(r, g, b));
            ui.set_signature_inks(ModelRc::new(VecModel::from(inks.to_vec())));
            let names =
                ["Black", "Blue", "Dark blue", "Red", "Green", "Violet"].map(SharedString::from);
            ui.set_signature_ink_names(ModelRc::new(VecModel::from(names.to_vec())));
            let tiles: Vec<SignatureTile> = [1, 3, 0]
                .iter()
                .map(|&ink| SignatureTile {
                    runs: ink_runs(1000.0, 222.0),
                    aspect: 4.5,
                    ink: inks[ink],
                })
                .collect();
            ui.set_signature_list(ModelRc::new(VecModel::from(tiles)));
            ui.set_signature_chosen(0);
            ui.set_signature_mode(2);
            ui.set_signature_path("M 40 150 L 520 60".into());
            ui.set_signature_inked(ink_runs(580.0, 220.0));
            ui.set_signature_ink(1);
            ui.invoke_open_signature();
        },
    },
    Screen {
        name: "dialog-toolbar",
        setup: |ui| {
            let titles = [
                "Grid",
                "List",
                "Table",
                "Preview",
                "Large",
                "Space",
                "Fit",
                "100%",
                "Zoom out",
                "Zoom in",
                "Full screen",
                "Slideshow",
                "Rotate left",
                "Rotate right",
                "Edit",
                "Copy image",
                "Print…",
                "Properties",
            ];
            // The default and Edit, then the hidden ones.
            let order: [usize; 18] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 14, 12, 13, 15, 16, 17];
            let rows: Vec<ToolbarRow> = order
                .iter()
                .enumerate()
                .map(|(row, &i)| ToolbarRow {
                    id: i as i32,
                    title: titles[i].into(),
                    shown: row < 13,
                })
                .collect();
            ui.set_toolbar_rows(ModelRc::new(VecModel::from(rows)));
            ui.global::<Panels>()
                .set_buttons(ModelRc::new(VecModel::from(
                    order[..13].iter().map(|&i| i as i32).collect::<Vec<i32>>(),
                )));
            ui.invoke_run(Command::CustomizeToolbar);
        },
    },
    Screen {
        name: "dialog-manual",
        setup: |ui| ui.invoke_run(Command::Manual),
    },
    Screen {
        name: "dialog-support",
        setup: |ui| ui.invoke_run(Command::Support),
    },
    Screen {
        name: "dialog-about",
        setup: |ui| ui.invoke_run(Command::About),
    },
    Screen {
        name: "compare-one",
        setup: |ui| {
            compare(ui, 0);
            let one = ui.get_compare_photos().row_data(0);
            ui.set_compare_photos(ModelRc::new(VecModel::from_iter(one)));
        },
    },
    Screen {
        name: "compare-side",
        setup: |ui| compare(ui, 0),
    },
    Screen {
        name: "compare-points",
        setup: |ui| {
            compare(ui, 0);
            let photos = ui.get_compare_photos();
            let two = VecModel::from_iter(photos.iter().take(2));
            ui.set_compare_photos(ModelRc::new(two));
            let mark = |photo, number, x, y| AlignMark {
                photo,
                number,
                x,
                y,
            };
            let aligning = ui.global::<Aligning>();
            aligning.set_marking(true);
            aligning.set_marks(ModelRc::new(VecModel::from(vec![
                mark(0, 1, 0.2, 0.3),
                mark(0, 2, 0.8, 0.35),
                mark(1, 1, 0.25, 0.4),
            ])));
        },
    },
    Screen {
        name: "compare-aligned",
        setup: |ui| {
            compare(ui, 2);
            let aligning = ui.global::<Aligning>();
            aligning.set_aligned(true);
            aligning.set_second(true);
        },
    },
    Screen {
        name: "compare-above",
        setup: |ui| compare(ui, 1),
    },
    Screen {
        name: "compare-slider",
        setup: |ui| compare(ui, 2),
    },
    Screen {
        name: "compare-difference",
        setup: |ui| compare(ui, 3),
    },
    Screen {
        name: "edit-crop",
        setup: |ui| editor(ui, 0),
    },
    Screen {
        name: "edit-crop-zoomed",
        setup: |ui| {
            editor(ui, 0);
            ui.set_edit_zoom(3.0);
        },
    },
    Screen {
        name: "edit-rotate",
        setup: |ui| {
            editor(ui, 1);
            ui.set_edit_angle(-2.5);
        },
    },
    Screen {
        name: "edit-perspective",
        setup: |ui| {
            editor(ui, 9);
            ui.set_edit_quad(Quad {
                ax: 400,
                ay: 300,
                bx: 3700,
                by: 100,
                cx: 3900,
                cy: 2900,
                dx: 200,
                dy: 2700,
            });
        },
    },
    Screen {
        name: "edit-text",
        setup: |ui| {
            editor(ui, 10);
            ui.set_text_settings(TextSettings {
                text: "Holiday 2026\nby the sea".into(),
                size: 180,
                colour: "#FFFFFF".into(),
                opacity: 100.0,
                row: 2,
                column: 1,
                shadow: true,
                bold: true,
                align: 1,
                ..Default::default()
            });
        },
    },
    Screen {
        name: "edit-draw",
        setup: |ui| editor(ui, 11),
    },
    Screen {
        name: "edit-draw-box",
        setup: |ui| {
            let mut settings = ui.get_draw_settings();
            settings.shape = 3;
            settings.fill = 2;
            ui.set_draw_settings(settings);
            editor(ui, 11);
        },
    },
    Screen {
        name: "edit-draw-chosen",
        setup: |ui| {
            let mut settings = ui.get_draw_settings();
            settings.mode = 1;
            ui.set_draw_settings(settings);
            editor(ui, 11);
            ui.set_edit_chosen(StrokeBox {
                place: 0,
                x: 800,
                y: 600,
                w: 1600,
                h: 900,
            });
        },
    },
    Screen {
        name: "edit-select",
        setup: |ui| {
            let mut settings = ui.get_select_settings();
            settings.shape = 1;
            ui.set_select_settings(settings);
            editor(ui, 12);
        },
    },
    Screen {
        name: "edit-select-subject",
        setup: |ui| {
            let subject = ui.global::<Subject>();
            subject.set_offered(true);
            subject.set_online(true);
            subject.set_ready(true);
            subject.set_found(true);
            subject.set_mended(true);
            subject.set_shade(shade(600, 400));
            subject.set_outcome(
                "Tinted red is what goes: draw on the photo to add a part or take one away.".into(),
            );
            editor(ui, 12);
        },
    },
    Screen {
        name: "edit-select-download",
        setup: |ui| {
            let subject = ui.global::<Subject>();
            subject.set_offered(true);
            subject.set_online(true);
            subject.set_finder(2);
            subject.set_size("214 MB".into());
            editor(ui, 12);
        },
    },
    Screen {
        name: "edit-resize",
        setup: |ui| editor(ui, 2),
    },
    Screen {
        name: "edit-colours",
        setup: |ui| {
            editor(ui, 3);
            ui.set_tone(Tone {
                brightness: 20.0,
                exposure: 50.0,
                gamma: 100.0,
                ..Default::default()
            });
        },
    },
    Screen {
        name: "edit-curves",
        setup: |ui| {
            editor(ui, 7);
            ui.set_edit_curves_shown(true);
            let points = [(0, 0), (70, 50), (180, 210), (255, 255)];
            let rows: Vec<CurvePoint> = points.iter().map(|&(x, y)| CurvePoint { x, y }).collect();
            ui.set_curve_points(ModelRc::new(VecModel::from(rows)));
            ui.set_curve_path("M 0 255 C 60 220 120 120 180 45 S 230 10 255 0".into());
            ui.set_curve_changed(true);
        },
    },
    Screen {
        name: "edit-replace",
        setup: |ui| {
            editor(ui, 8);
            ui.set_replacing(ReplaceSettings {
                from: "#A1B2C3".into(),
                to: "200, 40, 60".into(),
                tolerance: 25.0,
                ..Default::default()
            });
        },
    },
    Screen {
        name: "edit-levels",
        setup: |ui| {
            editor(ui, 7);
            ui.set_levels(LevelSettings {
                black: 20.0,
                white: 230.0,
                gamma: 120.0,
                out_white: 255.0,
                ..Default::default()
            });
            let mut bars = SharedPixelBuffer::<Rgba8Pixel>::new(256, 80);
            for (i, p) in bars.make_mut_slice().iter_mut().enumerate() {
                let (x, y) = (i % 256, i / 256);
                let height = 80 - (40.0 + 35.0 * ((x as f32) / 30.0).sin()) as usize;
                if y >= height {
                    *p = Rgba8Pixel {
                        r: 190,
                        g: 190,
                        b: 196,
                        a: 255,
                    };
                }
            }
            ui.set_edit_histogram(Image::from_rgba8(bars));
        },
    },
    Screen {
        name: "edit-effects",
        setup: |ui| {
            editor(ui, 6);
            let names = [
                "Warmer",
                "Cooler",
                "Darker edges",
                "Blurred edges",
                "Vintage",
                "Lomo",
                "Infrared",
                "Film grain",
                "Fade",
                "Duotone",
                "Pencil sketch",
                "Pixelate",
                "Tilt-shift",
                "Halftone",
                "Coloured edges",
                "Oil paint",
                "Watercolour",
                "Colour pencil",
                "Raindrops",
            ];
            let looks: Vec<EffectLook> = names
                .iter()
                .enumerate()
                .map(|(i, name)| EffectLook {
                    name: (*name).into(),
                    preview: picture(120, 90, i as u8),
                    sized: i >= 15,
                    counted: i == 18,
                })
                .collect();
            ui.set_effect_looks(ModelRc::new(VecModel::from(looks)));
        },
    },
    Screen {
        name: "edit-red-eye",
        setup: |ui| editor(ui, 4),
    },
    Screen {
        name: "dialog-compress-pdf",
        setup: |ui| {
            let shrink = ui.global::<PdfShrink>();
            shrink.set_name("handbook.pdf".into());
            shrink.set_size("48.2 MB".into());
            shrink.set_mode(2);
            shrink
                .set_status("Saved handbook-compressed.pdf: 48.2 MB → 9.6 MB, 80% smaller.".into());
            ui.invoke_show_compress_pdf();
        },
    },
    Screen {
        name: "dialog-pdf-pages",
        setup: |ui| {
            let dialog = ui.global::<PdfPages>();
            dialog.set_name("handbook.pdf".into());
            dialog.set_pages(212);
            dialog.set_chosen("1-3, 5, 8-".into());
            dialog.set_status("Saving page 9 (5 of 207)…".into());
            dialog.set_busy(true);
            ui.invoke_show_pdf_pages();
        },
    },
    Screen {
        name: "dialog-made",
        setup: |ui| {
            let made = |title: &str, line: &str, shown| MadeRow {
                title: title.into(),
                line: line.into(),
                shown,
                ..MadeRow::default()
            };
            let dialog = ui.global::<MadePicture>();
            dialog.set_waiting(slint::ModelRc::new(slint::VecModel::from(vec![
                made(
                    "Panorama",
                    "9120 × 2040 px · of 5 photos",
                    picture(1000, 224, 5),
                ),
                made("Frame of the video", "1920 × 1080 px", picture(640, 360, 6)),
            ])));
            dialog.set_leaving(true);
        },
    },
    Screen {
        name: "dialog-turn-videos",
        setup: |ui| {
            let dialog = ui.global::<TurnVideos>();
            dialog.set_videos(12);
            dialog.set_way(2);
            dialog.set_write(true);
            ui.invoke_show_turn_videos();
        },
    },
    Screen {
        name: "dialog-without-patient",
        setup: |ui| {
            let dialog = ui.global::<WithoutPatient>();
            dialog.set_name("US 0007.dcm".into());
            dialog.set_picture(picture(640, 480, 5));
            dialog.set_film(true);
            dialog.set_can_mp4(true);
            dialog.set_burned(true);
            dialog.set_format(4);
            let going = [
                ("Patient's name", "DOE^JANE"),
                ("Patient ID", "0012345"),
                ("Birth date", "1970-01-01"),
                (
                    "Institution",
                    "St. Example's Hospital, Department of Radiology",
                ),
                ("Study date", "2026-03-04"),
                ("Referring physician", "ROE^RICHARD"),
            ]
            .map(|(label, value)| GoingRow {
                label: label.into(),
                value: value.into(),
            });
            dialog.set_going(ModelRc::new(VecModel::from(going.to_vec())));
            dialog.set_covers(ModelRc::new(VecModel::from(vec![CoverBox {
                x: 0.02,
                y: 0.02,
                w: 0.45,
                h: 0.1,
            }])));
            dialog.set_status(
                "The file says that the patient's data is written in the picture: draw a box over \
                 it."
                .into(),
            );
            ui.invoke_show_without_patient();
        },
    },
    Screen {
        name: "dialog-hospital-disc",
        setup: |ui| {
            let dialog = ui.global::<HospitalDisc>();
            dialog.set_place("/media/disc".into());
            let study = |title: &str, detail: &str, chosen| StudyRow {
                title: title.into(),
                detail: detail.into(),
                chosen,
            };
            dialog.set_studies(ModelRc::new(VecModel::from(vec![
                study(
                    "Doe Jane, 2026-03-04, CT of the chest",
                    "3 series, 612 files, 318 MB",
                    true,
                ),
                study(
                    "Doe Jane, 2026-03-11, MRI of the head",
                    "8 series, 1240 files, 402 MB",
                    false,
                ),
            ])));
            dialog.set_status("Tick what to copy.".into());
            ui.invoke_show_disc();
        },
    },
    Screen {
        name: "dialog-photos-pdf",
        setup: |ui| {
            let dialog = ui.global::<PhotosPdf>();
            dialog.set_photos(12);
            dialog.set_status("Saved holiday-01-photos.pdf with 12 pages.".into());
            ui.invoke_show_photos_pdf();
        },
    },
    Screen {
        name: "dialog-rename-all",
        setup: |ui| {
            ui.set_rename_lines(names(&[
                "holiday-01.jpg  →  trip-001.jpg",
                "holiday-02.jpg  →  trip-002.jpg",
            ]));
            ui.set_rename_template("trip-{n}".into());
            ui.invoke_run(Command::RenameAll);
        },
    },
    Screen {
        name: "menu-context",
        setup: |ui| {
            use slint::platform::{PointerEventButton, WindowEvent};
            let position = slint::LogicalPosition::new(330.0, 300.0);
            ui.window().dispatch_event(WindowEvent::PointerPressed {
                position,
                button: PointerEventButton::Right,
            });
            ui.window().dispatch_event(WindowEvent::PointerReleased {
                position,
                button: PointerEventButton::Right,
            });
        },
    },
    Screen {
        name: "menu-add-to-album",
        setup: |ui| {
            use slint::platform::{PointerEventButton, WindowEvent};
            let click = |x: f32, y: f32, button| {
                let position = slint::LogicalPosition::new(x, y);
                ui.window()
                    .dispatch_event(WindowEvent::PointerPressed { position, button });
                ui.window()
                    .dispatch_event(WindowEvent::PointerReleased { position, button });
                slint::platform::update_timers_and_animations();
            };
            click(330.0, 300.0, PointerEventButton::Right);
            click(405.0, 542.0, PointerEventButton::Left);
            click(700.0, 541.0, PointerEventButton::Left);
        },
    },
    Screen {
        name: "dialog-settings",
        setup: |ui| ui.invoke_run(Command::Settings),
    },
    Screen {
        name: "filters-scans",
        setup: |ui| {
            let filters = ui.global::<Filters>();
            filters.set_visible(true);
            filters.set_scans(true);
            filters.set_scan("doe knee".into());
        },
    },
    Screen {
        name: "dialog-settings-online",
        setup: |ui| {
            translate_online(ui);
            ui.invoke_run(Command::Settings);
        },
    },
    Screen {
        name: "dialog-translate-online",
        setup: |ui| {
            translate_online(ui);
            let translation = ui.global::<Translation>();
            translation.set_ready(true);
            translation.set_source("The weather is nice today.".into());
            translation.set_result("Das Wetter ist heute schön.".into());
            translation.set_status("Translated by DeepL.".into());
            ui.invoke_show_translation();
        },
    },
    Screen {
        name: "edit-clean",
        setup: |ui| editor(ui, 5),
    },
    Screen {
        name: "dialog-save-png",
        setup: |ui| {
            ui.invoke_run(Command::SaveCopy);
            ui.set_export_format(1);
            ui.set_export_resize(1);
        },
    },
];

fn snapshot(ui: &Main, path: &Path) -> Result<(), Box<dyn std::error::Error>> {
    // Change handlers and popups settle before the frame is drawn.
    slint::platform::update_timers_and_animations();
    let _ = ui.window().take_snapshot()?;
    slint::platform::update_timers_and_animations();
    let pixels = ui.window().take_snapshot()?;
    image::save_buffer(
        path,
        pixels.as_bytes(),
        pixels.width(),
        pixels.height(),
        image::ColorType::Rgba8,
    )?;
    Ok(())
}

/// Ctrl+F5 asks the host for the shared window and leaves the viewer as it was.
fn check_private_shortcut(size: PhysicalSize) -> Result<(), Box<dyn std::error::Error>> {
    use slint::platform::{Key, WindowEvent};
    let ui = Main::new()?;
    ui.window().set_size(size);
    commands::wire(&ui);
    let opened = Rc::new(std::cell::Cell::new(false));
    let seen = opened.clone();
    ui.on_enter_private(move || seen.set(true));
    ui.show()?;
    assert_eq!(ui.get_workspace(), 0, "startup must be the viewer");
    for event in [
        WindowEvent::KeyPressed {
            text: Key::Control.into(),
        },
        WindowEvent::KeyPressed {
            text: Key::F5.into(),
        },
        WindowEvent::KeyReleased {
            text: Key::F5.into(),
        },
        WindowEvent::KeyReleased {
            text: Key::Control.into(),
        },
    ] {
        ui.window().dispatch_event(event);
    }
    assert!(opened.get(), "Ctrl+F5 must request the shared window");
    assert_eq!(ui.get_workspace(), 0, "the host stays on its current view");
    ui.hide()?;
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    if std::env::args().nth(1).as_deref() == Some("--native-frame") {
        return native_frame();
    }
    let output = std::env::args_os()
        .nth(1)
        .map(std::path::PathBuf::from)
        .ok_or("Pass a new output directory")?;
    std::fs::create_dir(&output)?;
    let number = |n: usize, default: u32| -> Result<u32, Box<dyn std::error::Error>> {
        Ok(match std::env::args().nth(n) {
            Some(value) => value.parse::<u32>()?,
            None => default,
        })
    };
    let (width, height) = (number(2, 1060)?, number(3, 800)?);
    if !(960..=4096).contains(&width) || !(640..=2160).contains(&height) {
        return Err("Width must be 960–4096 and height 640–2160".into());
    }
    let only = std::env::args().nth(4);
    slint::platform::set_platform(Box::new(SnapshotPlatform))?;
    let size = PhysicalSize::new(width, height);
    check_private_shortcut(size)?;
    for (theme, name) in [(3, "gray"), (4, "light"), (1, "night"), (5, "ocean")] {
        if only.as_deref().is_some_and(|selected| selected != name) {
            continue;
        }
        for screen in SCREENS
            .iter()
            .chain(viewing::SCREENS)
            .chain(details::SCREENS)
            .chain(share::SCREENS)
        {
            let ui = Main::new()?;
            ui.window().set_size(size);
            commands::wire(&ui);
            fill(&ui);
            let served = serve_lines(&ui);
            ui.global::<Theme>().set_v(theme);
            ui.show()?;
            (screen.setup)(&ui);
            answer(&ui, &served);
            snapshot(&ui, &output.join(format!("{name}-{}.png", screen.name)))?;
            ui.hide()?;
        }
    }
    Ok(())
}

// Inspect the real backend decorations; an offscreen render cannot establish their absence.
fn native_frame() -> Result<(), Box<dyn std::error::Error>> {
    use slint::winit_030::WinitWindowAccessor;
    let output = std::env::args_os()
        .nth(2)
        .map(std::path::PathBuf::from)
        .ok_or("Pass a new output directory")?;
    std::fs::create_dir(&output)?;
    slint::BackendSelector::new()
        .backend_name("winit".into())
        .renderer_name("software".into())
        .select()?;
    let ui = Main::new()?;
    let closed = Rc::new(std::cell::Cell::new(false));
    let close_seen = closed.clone();
    ui.window().on_close_requested(move || {
        close_seen.set(true);
        slint::CloseRequestResponse::KeepWindowShown
    });
    let result = Rc::new(std::cell::RefCell::new(None));
    let outcome = result.clone();
    let weak = ui.as_weak();
    slint::Timer::single_shot(std::time::Duration::from_millis(500), move || {
        let check = || -> Result<(), String> {
            let ui = weak.upgrade().ok_or("Window disappeared")?;
            if ui.window().with_winit_window(|w| w.is_decorated()) != Some(false) {
                return Err("Native window decorations are still enabled".into());
            }
            let pixels = ui.window().take_snapshot().map_err(|e| e.to_string())?;
            image::save_buffer(
                output.join("native-window.png"),
                pixels.as_bytes(),
                pixels.width(),
                pixels.height(),
                image::ColorType::Rgba8,
            )
            .map_err(|e| e.to_string())?;
            ui.window()
                .dispatch_event_with_result(slint::platform::WindowEvent::CloseRequested)
                .map_err(|e| e.to_string())?;
            if !closed.get() || !ui.window().is_visible() {
                return Err("Close request bypassed its veto handler".into());
            }
            Ok(())
        };
        *outcome.borrow_mut() = Some(check());
        let _ = slint::quit_event_loop();
    });
    ui.run()?;
    result
        .borrow_mut()
        .take()
        .ok_or("Native check did not run")??;
    println!("Native decorations disabled; close-request veto preserved.");
    Ok(())
}
