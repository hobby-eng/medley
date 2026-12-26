//! The editor's and the save dialogs' callbacks: they turn the window's numbers into requests for
//! the image worker. Crop geometry is computed here so that the window and the tests agree.
use super::{Library, Main, Request, session};
use crate::media::{
    clean::{Choice, Group, Groups},
    curves::{self, Curve},
    edit::{self, Adjust, Levels, Rect},
    replace::{Replace, hex, parse},
};
use crate::workspaces::viewer::{
    CleanRow, CurvePoint, EditBox, EffectLook, LevelSettings, MetaFields, ReplaceSettings, Tone,
};
use slint::{ComponentHandle, Model};
use std::{cell::RefCell, rc::Rc, sync::atomic::Ordering};

/// Shows the edit's size, step count and undo state; a text size kept as a share of the photo
/// becomes its pixels. True when the size is new and the Text tool has text, which is then to be
/// laid again from the panel, whose size and place are in the photo's pixels: the caller sends
/// it, as the library is held here.
pub(super) fn show_status(ui: &Main, status: session::Status) -> bool {
    let (width, height) = (
        i32::try_from(status.width).unwrap_or(i32::MAX),
        i32::try_from(status.height).unwrap_or(i32::MAX),
    );
    let resized =
        !ui.get_edit_size_known() || (width, height) != (ui.get_edit_width(), ui.get_edit_height());
    ui.set_edit_width(width);
    ui.set_edit_height(height);
    ui.set_edit_size_known(true);
    ui.set_edit_steps(i32::try_from(status.steps).unwrap_or(i32::MAX));
    ui.set_edit_can_undo(status.undo);
    ui.set_edit_can_redo(status.redo);
    ui.set_edit_alpha(status.alpha);
    let mut settings = ui.get_text_settings();
    if settings.size <= 0 && width > 0 && height > 0 {
        settings.size = shared_size(settings.size, width.min(height));
        ui.set_text_settings(settings.clone());
    }
    resized && text_open(ui, &settings)
}

/// Whether the Text tool is open with text to lay.
pub(super) fn text_open(ui: &Main, settings: &crate::workspaces::viewer::TextSettings) -> bool {
    ui.get_workspace() == 1
        && ui.get_edit_tool() == crate::workspaces::viewer::commands::TOOL_TEXT
        && !settings.text.trim().is_empty()
}

/// A text size not yet in pixels as a share of the shorter side, in millionths: 0 for a
/// twentieth, -40 000 for four percent.
fn size_share(size: i32) -> u32 {
    if size == 0 {
        50_000
    } else {
        u32::try_from(-i64::from(size))
            .unwrap_or(50_000)
            .clamp(500, 500_000)
    }
}

thread_local! {
    /// The last share laid out in pixels and the pixels it gave, so that the next photo takes
    /// that same share again rather than one rounded through pixels.
    static LAID_SHARE: std::cell::Cell<(i32, i32)> = const { std::cell::Cell::new((0, 0)) };
}

/// A text size kept as a share, in pixels of a photo whose shorter side is `shorter`.
#[expect(clippy::cast_possible_truncation, reason = "within the photo")]
fn shared_size(size: i32, shorter: i32) -> i32 {
    let pixels = (f64::from(shorter) * f64::from(size_share(size)) / 1_000_000.0)
        .round()
        .max(1.0) as i32;
    LAID_SHARE.set((pixels, size));
    pixels
}

/// Lets go of the live text's place, which was in another photo's pixels; its size keeps its
/// share of the photo until the next photo's size is known: the share it was laid from, while
/// it is unchanged.
pub(super) fn forget_text_place(ui: &Main) {
    let mut settings = ui.get_text_settings();
    settings.placed = false;
    let shorter = i64::from(ui.get_edit_width().min(ui.get_edit_height()));
    if settings.size > 0 && ui.get_edit_size_known() && shorter > 0 {
        let (pixels, share) = LAID_SHARE.get();
        settings.size = if pixels == settings.size && share <= 0 {
            share
        } else {
            let share = ((i64::from(settings.size) * 1_000_000 + shorter / 2) / shorter)
                .clamp(500, 500_000);
            -i32::try_from(share).unwrap_or(50_000)
        };
    }
    ui.set_text_settings(settings);
    ui.set_edit_size_known(false);
}

/// Shows the effects' previews in the Effects tool.
pub(super) fn show_looks(
    ui: &Main,
    looks: Vec<(&'static str, slint::SharedPixelBuffer<slint::Rgba8Pixel>)>,
) {
    let rows: Vec<EffectLook> = looks
        .into_iter()
        .enumerate()
        .map(|(index, (name, pixels))| {
            // The looks come in the tool's order.
            let effect = i32::try_from(index)
                .ok()
                .and_then(crate::media::effects::Effect::from_index);
            EffectLook {
                name: name.into(),
                preview: slint::Image::from_rgba8(pixels),
                sized: effect.is_some_and(|e| e.sized()),
                counted: effect.is_some_and(|e| e.counted()),
            }
        })
        .collect();
    ui.set_effect_looks(slint::ModelRc::new(slint::VecModel::from(rows)));
}

/// A new selection starts without edits; its size arrives with its preview.
pub(super) fn forget_edit(ui: &Main) {
    ui.set_edit_steps(0);
    ui.set_edit_alpha(false);
    ui.set_edit_can_undo(false);
    ui.set_edit_can_redo(false);
    ui.set_tone(neutral_tone());
    ui.set_edit_histogram(slint::Image::default());
    ui.set_replacing(no_replacing());
    show_curve(ui, Curve::default().points());
    ui.set_levels(LevelSettings {
        white: 255.0,
        gamma: 100.0,
        out_white: 255.0,
        ..LevelSettings::default()
    });
}

pub(super) fn send_change(ui: &Main, library: &Rc<RefCell<Library>>, change: session::Change) {
    let library = library.borrow();
    if library.selected.is_none() {
        return;
    }
    library.send(ui, Request::Edit(library.selection_id(), change));
}

/// The Select tool's soft edge, in thousandths of the photo's shorter side; the window keeps
/// percent.
pub(super) fn feather(settings: &crate::workspaces::viewer::SelectSettings) -> u16 {
    (settings.feather * 10.0).round().clamp(0.0, 100.0) as u16
}

/// An outline drawn with the Select tool, by its shape's number and its points as the window
/// keeps them; its edge is sharp and its inside is chosen.
pub(super) fn outlined(points: &str, shape: i32) -> Option<session::Outlined> {
    let points = points
        .split(';')
        .filter_map(|point| {
            let (x, y) = point.split_once(',')?;
            Some((x.trim().parse().ok()?, y.trim().parse().ok()?))
        })
        .collect();
    Some(session::Outlined {
        kind: crate::media::select::Kind::from_index(shape)?,
        points: crate::media::draw::thinned(points),
        feather: 0,
        invert: false,
    })
}

/// What the Select tool has chosen: the subject a model found, or the outline drawn.
fn chosen(ui: &Main) -> Option<session::Outlined> {
    #[cfg(feature = "subject")]
    if ui
        .global::<crate::workspaces::viewer::Subject>()
        .get_found()
    {
        return Some(session::Outlined {
            kind: crate::media::select::Kind::Found,
            points: Vec::new(),
            feather: 0,
            invert: false,
        });
    }
    outlined(&ui.get_select_outline(), ui.get_select_shape())
}

pub(super) fn wire(ui: &Main, state: &Rc<RefCell<Library>>) {
    ui.set_app_version(env!("CARGO_PKG_VERSION").into());
    ui.set_support_facts(crate::support::facts().into());
    ui.set_issue_page(crate::support::ISSUES.into());
    ui.set_project_page(env!("CARGO_PKG_REPOSITORY").into());
    wire_steps(ui, state);
    wire_output(ui, state);
    wire_geometry(ui);
}

fn wire_steps(ui: &Main, state: &Rc<RefCell<Library>>) {
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_edit_step(move |kind, a, b, c, d| {
        if let Some(ui) = weak.upgrade() {
            send_change(&ui, &library, session::Change::Step(kind, [a, b, c, d]));
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_edit_tone(move |_| {
        if let Some(ui) = weak.upgrade() {
            send_live(&ui, &library);
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_edit_levels(move || {
        if let Some(ui) = weak.upgrade() {
            send_live(&ui, &library);
        }
    });
    ui.on_edit_apply_levels(on_change(ui, state, session::Change::ApplyLevels));
    ui.on_edit_apply_replace(on_change(ui, state, session::Change::ApplyReplace));
    ui.on_edit_apply_straighten(on_change(ui, state, session::Change::ApplyStraighten));
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_edit_draw(move |points| {
        if let Some(ui) = weak.upgrade() {
            let settings = ui.get_draw_settings();
            let Some(shape) = crate::media::draw::Shape::from_index(settings.shape) else {
                return;
            };
            let points: Vec<(u32, u32)> = points
                .split(';')
                .filter_map(|point| {
                    let (x, y) = point.split_once(',')?;
                    Some((x.trim().parse().ok()?, y.trim().parse().ok()?))
                })
                .collect();
            let points = crate::media::draw::thinned(points);
            let colour = parse(&settings.colour).unwrap_or([255, 0, 0]);
            // The window keeps percent of the shorter side; the stroke thousandths.
            let width = (settings.width * 10.0).round().clamp(1.0, 100.0) as u16;
            let opacity = settings.opacity.round().clamp(1.0, 100.0) as u8;
            // The eraser, the freehand's fifth tip, takes away the strokes it touches.
            let erase = shape == crate::media::draw::Shape::Pen && settings.tip == 4;
            let change = if erase {
                session::Change::Erase(points, width)
            } else {
                let look = crate::media::draw::Look {
                    width,
                    colour,
                    opacity,
                    tip: crate::media::draw::Tip::from_index(settings.tip),
                    fill: crate::media::draw::Fill::from_index(settings.fill),
                };
                session::Change::Draw(shape, points, look)
            };
            send_change(&ui, &library, change);
            // The session made the live colour settings steps before a stroke, not an erasing.
            if !erase {
                ui.invoke_reset_live();
            }
        }
    });
    let pixel = |v: i32| u32::try_from(v).unwrap_or(0);
    let place = |v: i32| usize::try_from(v).ok();
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_edit_find_stroke(move |x, y, slack| {
        if let Some(ui) = weak.upgrade() {
            let change = session::Change::FindStroke(pixel(x), pixel(y), pixel(slack));
            send_change(&ui, &library, change);
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_edit_move_stroke(move |at, x, y| {
        if let (Some(ui), Some(at)) = (weak.upgrade(), place(at)) {
            send_change(&ui, &library, session::Change::MoveStroke(at, x, y));
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_edit_fit_stroke(move |at, x, y, w, h| {
        if let (Some(ui), Some(at)) = (weak.upgrade(), place(at)) {
            let into = (pixel(x), pixel(y), pixel(w), pixel(h));
            send_change(&ui, &library, session::Change::FitStroke(at, into));
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_edit_remove_stroke(move |at| {
        if let (Some(ui), Some(at)) = (weak.upgrade(), place(at)) {
            show_stroke(&ui, None);
            send_change(&ui, &library, session::Change::RemoveStroke(at));
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_join_images(move || {
        let Some(ui) = weak.upgrade() else { return };
        let settings = ui.get_join_settings();
        let jpeg = settings.format == 1;
        // A clear sheet keeps the colour typed, for when it is made opaque on the canvas.
        let clear = settings.clear && !jpeg;
        let background = match (parse(&settings.colour), clear) {
            (Some([r, g, b]), _) => [r, g, b, if clear { 0 } else { 255 }],
            (None, true) => [255, 255, 255, 0],
            (None, false) => {
                ui.set_browser_status("Type the background as #RRGGBB.".into());
                return;
            }
        };
        let sheet = crate::media::join::Sheet {
            layout: crate::media::join::Layout::from_index(settings.layout),
            gap: u32::try_from(settings.gap.clamp(0, 400)).unwrap_or(0),
            background,
        };
        let library = library.borrow();
        let paths: Vec<_> = library.join_paths();
        if !(2..=crate::media::join::MOST).contains(&paths.len()) {
            ui.set_browser_status(
                format!("Select 2 to {} photos to join.", crate::media::join::MOST).into(),
            );
            return;
        }
        ui.set_browser_status(format!("Laying {} photos on the canvas…", paths.len()).into());
        library.send(&ui, Request::OpenCanvas(paths, sheet, jpeg));
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_edit_select(move |action| {
        let Some(ui) = weak.upgrade() else { return };
        let settings = ui.get_select_settings();
        let Some(mut outlined) = chosen(&ui) else {
            return;
        };
        outlined.feather = feather(&settings);
        outlined.invert = settings.invert;
        let strength = settings.strength.round().clamp(1.0, 100.0) as u8;
        let using = match action {
            0 => session::Use::CutOut(settings.trim && !settings.invert),
            1 => match parse(&settings.colour) {
                Some(colour) => session::Use::Fill(colour),
                None => return,
            },
            3 => session::Use::Hide(crate::media::select::Hide::Blur, strength),
            4 => session::Use::Hide(crate::media::select::Hide::Squares, strength),
            _ => {
                let library = library.borrow();
                library.send(
                    &ui,
                    Request::CopySelection(library.selection_id(), outlined),
                );
                return;
            }
        };
        send_change(&ui, &library, session::Change::Select(outlined, using));
        // The session made the live colour settings steps before the selection's.
        ui.invoke_reset_live();
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_edit_apply_text(move || {
        if let Some(ui) = weak.upgrade() {
            // Blank text applies nothing and leaves the live settings as they are.
            if text_mark(&ui).is_none() {
                ui.set_browser_status("Type the text to add.".into());
                return;
            }
            send_change(&ui, &library, session::Change::ApplyText);
            ui.invoke_reset_live();
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_edit_text(move || {
        if let Some(ui) = weak.upgrade() {
            let mark = text_mark(&ui);
            send_change(&ui, &library, session::Change::Text(mark));
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_edit_perspective(move |quad| {
        if let Some(ui) = weak.upgrade() {
            let at = |x: i32, y: i32| {
                (
                    u32::try_from(x.max(0)).unwrap_or(0),
                    u32::try_from(y.max(0)).unwrap_or(0),
                )
            };
            let corners = [
                at(quad.ax, quad.ay),
                at(quad.bx, quad.by),
                at(quad.cx, quad.cy),
                at(quad.dx, quad.dy),
            ];
            send_change(&ui, &library, session::Change::Perspective(corners));
        }
    });
    ui.on_edit_find_borders(on_change(ui, state, session::Change::Borders));
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_meta_save(move |over| {
        if let Some(ui) = weak.upgrade() {
            let library = library.borrow();
            // The photo the dialog was filled from, while it is still the one selected.
            let Some(photo) = library
                .meta_photo
                .clone()
                .filter(|photo| library.selected.as_ref() == Some(photo))
            else {
                ui.set_browser_status(
                    "Another photo was selected meanwhile. Nothing was written.".into(),
                );
                return;
            };
            // Every change of every tab goes into the one copy: the values changed in the
            // lists, each with the item as the dialog showed it, which the worker checks against
            // the file as it is then; then the fields of each form the person changed.
            let rows = ui.get_meta_tags();
            let changes: Vec<_> = library
                .meta_all
                .iter()
                .enumerate()
                .filter_map(|(i, item)| {
                    let now = rows.row_data(i)?.value.to_string();
                    (now != item.value).then(|| (i, item.clone(), now))
                })
                .collect();
            let shown = library.meta_shown.clone().unwrap_or_default();
            let forms: Vec<_> = [
                (
                    fields_of(&ui.get_meta()),
                    shown,
                    crate::media::annotate::Target::Both,
                ),
                (
                    fields_of(&ui.get_meta_exif()),
                    library.meta_forms.0.clone(),
                    crate::media::annotate::Target::Exif,
                ),
                (
                    fields_of(&ui.get_meta_xmp()),
                    library.meta_forms.1.clone(),
                    crate::media::annotate::Target::Xmp,
                ),
            ]
            .into_iter()
            .filter(|(now, opened, _)| now != opened)
            .collect();
            if changes.is_empty() && forms.is_empty() {
                ui.set_browser_status("No value was changed; nothing was written.".into());
                return;
            }
            library.send(&ui, Request::WriteTags(photo, over, changes, forms));
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    // All tags' camera data values are read for their tags before the dialog closes, so a
    // typo costs nothing typed.
    ui.on_meta_check(move || {
        let (Some(ui), Ok(library)) = (weak.upgrade(), library.try_borrow()) else {
            return slint::SharedString::default();
        };
        // Every tab's values are saved, so every one is checked, whichever tab is shown.
        let rows = ui.get_meta_tags();
        for (i, item) in library.meta_all.iter().enumerate() {
            let Some(row) = rows.row_data(i) else {
                continue;
            };
            if let crate::media::tags::Key::Exif(_, tag, kind, count) = item.key
                && row.value.as_str() != item.value
                && let Err(error) =
                    crate::media::exif::value_of(tag, kind, count, &item.value, &row.value)
            {
                return format!("{}: {error}", item.name).into();
            }
        }
        slint::SharedString::default()
    });
    let weak = ui.as_weak();
    ui.on_meta_tag_edited(move |index, value| {
        if let Some(ui) = weak.upgrade()
            && let Ok(index) = usize::try_from(index)
        {
            let rows = ui.get_meta_tags();
            if let Some(mut row) = rows.row_data(index) {
                row.value = value;
                rows.set_row_data(index, row);
            }
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    // Edit metadata's fields kept beside the photo in its sidecar instead of in a copy.
    ui.on_meta_save_beside(move || {
        if let Some(ui) = weak.upgrade() {
            let mut library = library.borrow_mut();
            let Some(photo) = library
                .meta_photo
                .clone()
                .filter(|photo| library.selected.as_ref() == Some(photo))
            else {
                ui.set_browser_status(
                    "Another photo was selected meanwhile. Nothing was written.".into(),
                );
                return;
            };
            let shown = library.meta_shown.clone().unwrap_or_default();
            let fields = fields_of(&ui.get_meta());
            match crate::media::annotate::for_sidecar(&fields, &shown) {
                Ok((labels, which)) => library.keep_meta(&ui, photo, labels, which),
                Err(error) => ui.set_browser_status(error.into()),
            }
        }
    });
    let byte = |fraction: f32| (fraction * 255.0).round().clamp(0.0, 255.0) as u8;
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_curve_press(move |fx, fy| {
        let Some(ui) = weak.upgrade() else { return -1 };
        let (index, changed) = curve_press(&ui, byte(fx), byte(1.0 - fy));
        if changed {
            send_live(&ui, &library);
        }
        index
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_curve_drag(move |index, fx, fy| {
        if let (Some(ui), Ok(index)) = (weak.upgrade(), usize::try_from(index)) {
            curve_drag(&ui, index, byte(fx), byte(1.0 - fy));
            send_live(&ui, &library);
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_curve_remove(move |fx, fy| {
        if let Some(ui) = weak.upgrade()
            && curve_remove(&ui, byte(fx), byte(1.0 - fy))
        {
            send_live(&ui, &library);
        }
    });
    let weak = ui.as_weak();
    ui.on_curve_clear(move || {
        if let Some(ui) = weak.upgrade() {
            show_curve(&ui, Curve::default().points());
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_curve_reset(move || {
        if let Some(ui) = weak.upgrade() {
            show_curve(&ui, Curve::default().points());
            send_live(&ui, &library);
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_edit_live(move || {
        if let Some(ui) = weak.upgrade() {
            send_live(&ui, &library);
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_edit_pick(move |x, y| {
        if let (Some(ui), Ok(x), Ok(y)) = (weak.upgrade(), u32::try_from(x), u32::try_from(y)) {
            send_change(&ui, &library, session::Change::Pick(x, y));
        }
    });
    let colours = ui.global::<super::super::Colours>();
    colours.on_of(|text| match parse(&text) {
        Some([r, g, b]) => slint::Color::from_rgb_u8(r, g, b),
        None => slint::Color::from_argb_u8(0, 0, 0, 0),
    });
    colours.on_valid(|text| parse(&text).is_some());
    colours.on_code(|colour| {
        crate::media::replace::hex([colour.red(), colour.green(), colour.blue()]).into()
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_edit_histogram_wanted(move |wanted| {
        if let Some(ui) = weak.upgrade() {
            send_change(&ui, &library, session::Change::Histogram(wanted));
        }
    });
    ui.on_edit_apply_tone(on_change(ui, state, session::Change::ApplyTone));
    ui.on_edit_looks(on_change(ui, state, session::Change::Looks));
    ui.on_edit_undo(on_change(ui, state, session::Change::Undo));
    ui.on_edit_redo(on_change(ui, state, session::Change::Redo));
    ui.on_edit_reset(on_change(ui, state, session::Change::Reset));
    ui.on_edit_discard(on_change(ui, state, session::Change::Discard));
}

/// A callback that sends one fixed change.
fn on_change(
    ui: &Main,
    state: &Rc<RefCell<Library>>,
    change: session::Change,
) -> impl FnMut() + 'static {
    let (weak, library) = (ui.as_weak(), state.clone());
    move || {
        if let Some(ui) = weak.upgrade() {
            send_change(&ui, &library, change.clone());
        }
    }
}

fn wire_output(ui: &Main, state: &Rc<RefCell<Library>>) {
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_edit_save(move || {
        let Some(ui) = weak.upgrade() else { return };
        let purpose = ui.get_save_purpose();
        let request = session::SaveRequest {
            format: ui.get_export_format(),
            mode: ui.get_export_mode(),
            value: ui.get_export_value(),
            megabytes: ui.get_export_megabytes(),
            compression: ui.get_export_compression(),
            resize: ui.get_export_resize(),
            side: ui.get_export_side(),
            percent: ui.get_export_percent(),
            keep_profile: ui.get_export_keep_profile(),
            keep: crate::media::carry::Keep {
                camera: ui.get_export_keep_camera(),
                author: ui.get_export_keep_author(),
                tags: ui.get_export_keep_tags(),
                place: ui.get_export_keep_place(),
            },
            steps: if purpose == 2 {
                session::BatchSteps {
                    turn: ui.get_export_turn(),
                    flip: ui.get_export_flip(),
                    auto_level: ui.get_export_auto_level(),
                    // The window counts "No filter" as 0.
                    filter: ui.get_export_filter() - 1,
                    watermark: if ui.get_export_watermark() {
                        match batch_watermark(&ui) {
                            Some(mark) => Some(mark),
                            None => return,
                        }
                    } else {
                        None
                    },
                }
            } else {
                session::BatchSteps::default()
            },
        };
        let library = library.borrow();
        if purpose == 2 {
            let paths = library.batch_paths();
            if paths.is_empty() {
                ui.set_browser_status("There are no photos here to convert.".into());
                return;
            }
            ui.set_browser_status("Choose the folder for the converted photos…".into());
            library.send(&ui, Request::Convert(library.scan_id(), paths, request));
        } else if library.selected.is_some() && purpose == 1 {
            // Save keeps what the file holds: its camera data, author, place and colours.
            let request = session::SaveRequest {
                keep_profile: true,
                keep: crate::media::carry::Keep {
                    camera: true,
                    author: true,
                    tags: false,
                    place: true,
                },
                ..request
            };
            library.send(&ui, Request::SaveOver(library.selection_id(), request));
        } else if library.selected.is_some() {
            ui.set_browser_status("Choose a name for the new file…".into());
            library.send(&ui, Request::Save(library.selection_id(), request));
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_clean_metadata(move |over| {
        let Some(ui) = weak.upgrade() else { return };
        let remove = ui
            .get_clean_rows()
            .iter()
            .filter(|row| row.remove)
            .filter_map(|row| usize::try_from(row.group).ok())
            .filter_map(|index| Group::ALL.get(index).copied())
            .collect::<Vec<Group>>();
        if remove.is_empty() {
            ui.set_browser_status("Tick at least one group to remove first.".into());
            return;
        }
        let choice = Choice {
            remove: remove.into_iter().collect(),
            orientation: ui.get_keep_orientation(),
        };
        let library = library.borrow();
        if library.selected.is_some() {
            if !over {
                ui.set_browser_status("Choose a name for the cleaned copy…".into());
            }
            library.send(&ui, Request::Clean(library.selection_id(), choice, over));
        }
    });
    // Every group goes by default but the colour profile, which keeps colours true.
    let rows: Vec<CleanRow> = Group::ALL
        .iter()
        .enumerate()
        .map(|(index, group)| CleanRow {
            group: i32::try_from(index).unwrap_or(0),
            label: group.label().into(),
            detail: "".into(),
            remove: *group != Group::Profile,
        })
        .collect();
    ui.set_batch_clean_rows(slint::ModelRc::new(slint::VecModel::from(rows)));
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_batch_clean(move || {
        let Some(ui) = weak.upgrade() else { return };
        let remove = ui
            .get_batch_clean_rows()
            .iter()
            .filter(|row| row.remove)
            .filter_map(|row| usize::try_from(row.group).ok())
            .filter_map(|index| Group::ALL.get(index).copied())
            .collect();
        let choice = Choice {
            remove,
            orientation: ui.get_batch_clean_orientation(),
        };
        if choice.remove == Groups::default() {
            ui.set_browser_status("Tick at least one group to remove; nothing was written.".into());
            return;
        }
        let library = library.borrow();
        let paths = library.batch_paths();
        if paths.is_empty() {
            ui.set_browser_status("There are no photos here to clean.".into());
            return;
        }
        ui.set_browser_status("Choose the folder for the cleaned photos…".into());
        library.send(&ui, Request::CleanAll(library.scan_id(), paths, choice));
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_clean_plain(move || {
        let Some(ui) = weak.upgrade() else { return };
        let library = library.borrow();
        if library.selected.is_some() {
            ui.set_browser_status("Choose a name for the plain JPEG…".into());
            library.send(&ui, Request::Plain(library.selection_id()));
        }
    });
}

fn number(value: i32) -> u32 {
    u32::try_from(value).unwrap_or(0)
}

fn shown(rect: Rect) -> EditBox {
    let int = |value: u32| i32::try_from(value).unwrap_or(i32::MAX);
    EditBox {
        x: int(rect.x),
        y: int(rect.y),
        w: int(rect.w),
        h: int(rect.h),
    }
}

fn wire_geometry(ui: &Main) {
    ui.on_crop_drag(|ax, ay, bx, by, preset, portrait, width, height| {
        shown(edit::drag_box(
            (number(ax), number(ay)),
            (number(bx), number(by)),
            preset,
            portrait,
            number(width),
            number(height),
        ))
    });
    ui.on_crop_typed(|b, preset, portrait, width, height, height_leads| {
        let rect = Rect {
            x: number(b.x),
            y: number(b.y),
            w: number(b.w),
            h: number(b.h),
        };
        shown(edit::typed_box(
            rect,
            preset,
            portrait,
            number(width),
            number(height),
            height_leads,
        ))
    });
    ui.on_crop_initial(|preset, portrait, width, height| {
        shown(edit::initial_box(
            preset,
            portrait,
            number(width),
            number(height),
        ))
    });
    ui.on_key_letter(|text| super::super::commands::latin(text.as_str()).into());
}

/// Sends the live settings, numbered so that older ones are skipped.
fn send_live(ui: &Main, library: &Rc<RefCell<Library>>) {
    live_to(ui, &library.borrow());
}

/// Sends the window's live settings to the edit of `library`.
pub(super) fn live_to(ui: &Main, library: &Library) {
    if library.selected.is_none() {
        return;
    }
    let serial = library.counters.tone.fetch_add(1, Ordering::Relaxed) + 1;
    let replacing = ui.get_replacing();
    let replace = match (parse(&replacing.from), parse(&replacing.to)) {
        (Some(from), Some(to)) => Some(Replace {
            from,
            to,
            // A slider value 0 to 100.
            tolerance: replacing.tolerance.round().clamp(0.0, 100.0) as u8,
            keep_shading: !replacing.flat,
        }),
        _ => None,
    };
    let levels = levels_of(&ui.get_levels());
    // Tenths of a degree; the window keeps degrees.
    let angle = (ui.get_edit_angle() * 10.0).round().clamp(-450.0, 450.0) as i16;
    let effect = ui.get_effect_settings();
    let look = crate::media::effects::Effect::from_index(effect.choice).map(|effect_kind| {
        // Sliders 1 to 100.
        let level = |value: f32| value.round().clamp(1.0, 100.0) as u8;
        session::Look {
            effect: effect_kind,
            strength: level(effect.strength),
            size: level(effect.size),
        }
    });
    let live = session::Live {
        angle,
        tone: adjust_of(&ui.get_tone()),
        levels,
        curve: Curve::new(levels.channel, &curve_points(ui)),
        replace,
        mark: replace.is_some() && replacing.mark,
        look,
    };
    library.send(
        ui,
        Request::Edit(library.selection_id(), session::Change::Tone(serial, live)),
    );
}

/// The curve's points as the window holds them.
fn curve_points(ui: &Main) -> Vec<(u8, u8)> {
    let byte = |value: i32| u8::try_from(value.clamp(0, 255)).unwrap_or(0);
    ui.get_curve_points()
        .iter()
        .map(|point| (byte(point.x), byte(point.y)))
        .collect()
}

/// Shows the curve's points, its line and whether it changes anything.
fn show_curve(ui: &Main, points: &[(u8, u8)]) {
    let curve = Curve::new(0, points);
    let rows: Vec<CurvePoint> = curve
        .points()
        .iter()
        .map(|&(x, y)| CurvePoint {
            x: i32::from(x),
            y: i32::from(y),
        })
        .collect();
    ui.set_curve_points(slint::ModelRc::new(slint::VecModel::from(rows)));
    ui.set_curve_path(curve.path().into());
    ui.set_curve_changed(!curve.is_neutral());
}

/// The point nearest `x`, `y` within a few values, the two ends left out when `inner`.
fn nearest(points: &[(u8, u8)], x: u8, y: u8, inner: bool) -> Option<usize> {
    let last = points.len().saturating_sub(1);
    points
        .iter()
        .enumerate()
        .filter(|&(i, _)| !inner || (i != 0 && i != last))
        .filter(|&(_, &(px, py))| px.abs_diff(x) <= 8 && py.abs_diff(y) <= 12)
        .min_by_key(|&(_, &(px, py))| {
            let (dx, dy) = (u32::from(px.abs_diff(x)), u32::from(py.abs_diff(y)));
            dx * dx + dy * dy
        })
        .map(|(i, _)| i)
}

/// A press on the curve at `x`, `y` (0 to 255, y upwards): the nearest point within a few
/// values is taken, else a new point is put there. Its index, or -1 when the curve holds no
/// more, and whether the curve changed.
fn curve_press(ui: &Main, x: u8, y: u8) -> (i32, bool) {
    let mut points = Curve::new(0, &curve_points(ui)).points().to_vec();
    if let Some(index) = nearest(&points, x, y, false) {
        return (i32::try_from(index).unwrap_or(-1), false);
    }
    if points.len() >= curves::MAX_POINTS || points.iter().any(|&(px, _)| px == x) {
        return (-1, false);
    }
    points.push((x, y));
    points.sort_by_key(|&(px, _)| px);
    let index = points.iter().position(|&point| point == (x, y));
    show_curve(ui, &points);
    (
        index.and_then(|i| i32::try_from(i).ok()).unwrap_or(-1),
        true,
    )
}

/// Moves point `index` to `x`, `y`: between its neighbours, and the two ends up and down only.
fn curve_drag(ui: &Main, index: usize, x: u8, y: u8) {
    let mut points = Curve::new(0, &curve_points(ui)).points().to_vec();
    let last = points.len().saturating_sub(1);
    let Some(&(old_x, _)) = points.get(index) else {
        return;
    };
    let x = if index == 0 || index == last {
        old_x
    } else {
        x.clamp(points[index - 1].0 + 1, points[index + 1].0 - 1)
    };
    points[index] = (x, y);
    show_curve(ui, &points);
}

/// Takes out the inner point nearest `x`, `y`, if one is within reach; the ends stay. True when
/// one went.
fn curve_remove(ui: &Main, x: u8, y: u8) -> bool {
    let mut points = Curve::new(0, &curve_points(ui)).points().to_vec();
    if let Some(index) = nearest(&points, x, y, true) {
        points.remove(index);
        show_curve(ui, &points);
        return true;
    }
    false
}

/// The watermark the batch dialog asks for: its text in white with a shadow, a twenty-fifth of
/// the shorter side high, at half opacity, in the place chosen; `None`, with the reason shown,
/// when there is no text or no font.
fn batch_watermark(ui: &Main) -> Option<std::sync::Arc<crate::media::text::TextMark>> {
    let text = ui.get_export_watermark_text().trim().to_string();
    if text.is_empty() {
        ui.set_browser_status("Type the watermark's text, or untick Add a watermark.".into());
        return None;
    }
    let font = match crate::platform::fonts::sans() {
        Ok(font) => font,
        Err(error) => {
            ui.set_browser_status(error.into());
            return None;
        }
    };
    // The dialog's places in order: bottom left, bottom middle, bottom right, middle.
    let place = match ui.get_export_watermark_place() {
        0 => 6,
        1 => 7,
        3 => 4,
        _ => 8,
    };
    let mark = crate::media::text::TextMark {
        text,
        size: 40_000,
        colour: [255, 255, 255],
        opacity: 50,
        place,
        at: None,
        shadow: true,
        style: crate::media::text::Style::default(),
        font,
        face: 0,
    };
    match mark.checked() {
        Ok(mark) => Some(std::sync::Arc::new(mark)),
        Err(error) => {
            ui.set_browser_status(format!("The watermark: {error} Nothing was converted.").into());
            None
        }
    }
}

/// The text the Text tool shows, while it is open and has text; a problem goes to the status.
pub(super) fn text_mark(ui: &Main) -> Option<std::sync::Arc<crate::media::text::TextMark>> {
    let settings = ui.get_text_settings();
    if !text_open(ui, &settings) {
        return None;
    }
    // The usual sans first, the family fontconfig gives for sans-serif, then the system's
    // families by name; the watermark's font while the list is still being read.
    let family = match settings.font {
        _ if !crate::platform::fonts::ready() => None,
        0 => crate::platform::fonts::usual_family(),
        n => usize::try_from(n - 1)
            .ok()
            .and_then(|at| crate::platform::fonts::families().get(at))
            .map(|(name, _)| name.as_str()),
    };
    let found =
        crate::platform::fonts::face(family.unwrap_or_default(), settings.bold, settings.italic);
    let (font, make_bold, make_italic) = match found {
        Ok(found) => found,
        Err(error) => {
            ui.set_browser_status(error.into());
            return None;
        }
    };
    let colour = parse(&settings.colour).unwrap_or([255, 255, 255]);
    let place = settings.row.clamp(0, 2) * 3 + settings.column.clamp(0, 2);
    // The window keeps the size in the photo's pixels, or as a share of its shorter side until
    // that is known, and the place in its pixels; the mark keeps millionths of the photo. Until
    // the photo's size is known the text takes its share, or a twentieth, and its corner.
    let (edit_w, edit_h) = (ui.get_edit_width(), ui.get_edit_height());
    let known = ui.get_edit_size_known() && edit_w > 0 && edit_h > 0;
    let (width, height) = (f64::from(edit_w.max(1)), f64::from(edit_h.max(1)));
    let millionths = |part: f64| (part * 1_000_000.0).round().clamp(0.0, 1_000_000.0) as u32;
    let mut settings = settings;
    // A size kept as a share is shown in the panel as the pixels it is.
    if settings.size <= 0 && known {
        settings.size = shared_size(settings.size, edit_w.min(edit_h));
        ui.set_text_settings(settings.clone());
    }
    let size = match (settings.size, known) {
        (pixels, true) => millionths(f64::from(pixels) / width.min(height)),
        (share, false) if share <= 0 => size_share(share),
        _ => 50_000,
    };
    // A place beyond the photo, as after a crop, is drawn at its last pixel.
    let at = (settings.placed && known).then(|| {
        (
            millionths(f64::from(settings.x.clamp(0, edit_w - 1)) / width),
            millionths(f64::from(settings.y.clamp(0, edit_h - 1)) / height),
        )
    });
    let mark = crate::media::text::TextMark {
        text: settings.text.to_string(),
        size,
        colour,
        opacity: settings.opacity.round().clamp(1.0, 100.0) as u8,
        place: u8::try_from(place).unwrap_or(8),
        at,
        shadow: settings.shadow,
        style: crate::media::text::Style {
            underline: settings.underline,
            align: crate::media::text::Align::from_index(settings.align),
            make_bold,
            make_italic,
        },
        font,
        face: 0,
    };
    match mark.checked() {
        Ok(mark) => Some(std::sync::Arc::new(mark)),
        Err(error) => {
            ui.set_browser_status(error.into());
            None
        }
    }
}

/// The fields as the window holds them.
fn fields_of(meta: &MetaFields) -> crate::media::annotate::Fields {
    crate::media::annotate::Fields {
        description: meta.description.to_string(),
        author: meta.author.to_string(),
        copyright: meta.copyright.to_string(),
        taken: meta.taken.to_string(),
        keywords: meta.keywords.to_string(),
        place: meta.place.to_string(),
    }
}

/// The fields for the window.
fn meta_fields(fields: &crate::media::annotate::Fields, has_xmp: bool) -> MetaFields {
    MetaFields {
        description: fields.description.as_str().into(),
        author: fields.author.as_str().into(),
        copyright: fields.copyright.as_str().into(),
        taken: fields.taken.as_str().into(),
        keywords: fields.keywords.as_str().into(),
        place: fields.place.as_str().into(),
        has_xmp,
    }
}

/// All tags' rows: each value with the kind it starts when it is the first of its kind.
/// The tab that lists a value: 0 camera data, 1 XMP, 2 other.
fn kind_of(item: &crate::media::tags::Item) -> i32 {
    match item.standard() {
        crate::media::tags::Standard::Exif => 0,
        crate::media::tags::Standard::Xmp => 1,
        crate::media::tags::Standard::Other => 2,
    }
}

/// How many values each tab lists: camera data, XMP, other.
fn meta_counts(items: &[crate::media::tags::Item]) -> [i32; 3] {
    let mut counts = [0; 3];
    for item in items {
        if let Some(count) = usize::try_from(kind_of(item))
            .ok()
            .and_then(|at| counts.get_mut(at))
        {
            *count += 1;
        }
    }
    counts
}

fn meta_tags(items: &[crate::media::tags::Item]) -> Vec<crate::workspaces::viewer::MetaTag> {
    let mut previous = None;
    items
        .iter()
        .map(|item| {
            let heading = if previous == Some(item.group.as_str()) {
                String::new()
            } else {
                item.group.clone()
            };
            previous = Some(item.group.as_str());
            crate::workspaces::viewer::MetaTag {
                heading: heading.into(),
                name: item.name.as_str().into(),
                value: item.value.as_str().into(),
                editable: item.editable,
                kind: kind_of(item),
            }
        })
        .collect()
}

/// A box for the window: a place, or -1, with left, top, width and height in pixels.
fn stroke_box(
    shown: Option<(usize, (u32, u32, u32, u32))>,
) -> crate::workspaces::viewer::StrokeBox {
    let number = |v: u32| i32::try_from(v).unwrap_or(i32::MAX);
    match shown {
        Some((place, (x, y, w, h))) => crate::workspaces::viewer::StrokeBox {
            place: i32::try_from(place).unwrap_or(-1),
            x: number(x),
            y: number(y),
            w: number(w),
            h: number(h),
        },
        None => crate::workspaces::viewer::StrokeBox {
            place: -1,
            ..Default::default()
        },
    }
}

/// Shows where the live text lies on the photo, or that there is none.
pub(super) fn show_text_box(ui: &Main, shown: Option<(u32, u32, u32, u32)>) {
    ui.set_edit_text_box(stroke_box(shown.map(|b| (0, b))));
}

/// Lists the system's font families for the Text tool, read on a thread of its own, the usual
/// sans first.
pub(in super::super) fn offer_fonts(ui: &Main) {
    let weak = ui.as_weak();
    let _ = std::thread::Builder::new()
        .name("viewer-font-list".into())
        .spawn(move || {
            let names: Vec<String> = crate::platform::fonts::families()
                .iter()
                .map(|(name, _)| name.clone())
                .collect();
            // Read here too, so that the window never waits for fontconfig.
            let _ = crate::platform::fonts::usual_family();
            let _ = weak.upgrade_in_event_loop(move |ui| {
                let mut list: Vec<slint::SharedString> = vec!["Usual sans".into()];
                list.extend(names.into_iter().map(Into::into));
                ui.set_text_fonts(slint::ModelRc::new(slint::VecModel::from(list)));
                // Text typed while the list was read was drawn in the watermark's font.
                if text_open(&ui, &ui.get_text_settings()) {
                    ui.invoke_edit_text();
                }
            });
        });
}

/// Shows the stroke Select of Draw chose, or none.
pub(super) fn show_stroke(ui: &Main, chosen: Option<(usize, (u32, u32, u32, u32))>) {
    ui.set_edit_chosen(stroke_box(chosen));
}

/// Opens Edit metadata with the photo's fields, both standards and each on its own, or says why
/// it cannot; `beside` says whether the photo's sidecar is Medley's to write.
pub(super) fn show_meta(
    ui: &Main,
    found: Result<Box<crate::media::annotate::Found>, String>,
    beside: bool,
) {
    match found {
        Ok(found) => {
            ui.set_meta(meta_fields(&found.fields, found.has_xmp));
            ui.set_meta_exif(meta_fields(&found.exif, found.has_xmp));
            ui.set_meta_xmp(meta_fields(
                &found.xmp.clone().unwrap_or_default(),
                found.has_xmp,
            ));
            ui.set_meta_tab(0);
            ui.set_meta_beside(beside);
            ui.set_meta_tags(slint::ModelRc::new(slint::VecModel::from(meta_tags(
                &found.all,
            ))));
            ui.set_meta_counts(slint::ModelRc::new(slint::VecModel::from(
                meta_counts(&found.all).to_vec(),
            )));
            ui.invoke_show_metadata();
        }
        Err(error) => ui.set_browser_status(error.into()),
    }
}

/// Puts the crop box on the area inside the photo's border for a check, or says there is none.
pub(super) fn show_borders(ui: &Main, area: Option<Rect>) {
    match area {
        Some(area) => {
            let number = |value: u32| i32::try_from(value).unwrap_or(i32::MAX);
            ui.set_crop_preset(0);
            ui.set_crop_x(number(area.x));
            ui.set_crop_y(number(area.y));
            ui.set_crop_w(number(area.w));
            ui.set_crop_h(number(area.h));
            ui.set_browser_status(
                "The box shows the photo inside its border; Apply crop cuts it.".into(),
            );
        }
        None => ui.set_browser_status("No even border was found around the photo.".into()),
    }
}

/// Takes a colour picked on the photo as the one to replace.
pub(super) fn picked(ui: &Main, library: &Library, rgb: [u8; 3]) {
    let mut replacing = ui.get_replacing();
    replacing.from = hex(rgb).into();
    ui.set_replacing(replacing);
    live_to(ui, library);
}

/// The Replace colour tool's settings at rest.
pub(super) fn no_replacing() -> ReplaceSettings {
    ReplaceSettings {
        tolerance: 20.0,
        ..ReplaceSettings::default()
    }
}

/// The Levels tool's settings as the editor's, each rounded and within its range.
pub(in crate::workspaces::viewer) fn levels_of(levels: &LevelSettings) -> Levels {
    // Slider values: whole steps in 0..=500 after rounding and clamping.
    let byte = |value: f32| value.round().clamp(0.0, 255.0) as u8;
    Levels {
        channel: u8::try_from(levels.channel.clamp(0, 3)).unwrap_or(0),
        black: byte(levels.black),
        white: byte(levels.white),
        gamma: levels.gamma.round().clamp(10.0, 500.0) as u16,
        out_black: byte(levels.out_black),
        out_white: byte(levels.out_white),
    }
    .clamped()
}

/// Draws the histogram of the Levels tool: a bar for each value, tallest at the most common,
/// in the colour of the channel.
pub(super) fn show_histogram(ui: &Main, channel: u8, counts: &[u32; 256]) {
    const HEIGHT: u32 = 80;
    let colour = match channel {
        1 => [230, 80, 80],
        2 => [80, 200, 100],
        3 => [90, 140, 240],
        _ => [190, 190, 196],
    };
    let most = counts.iter().copied().max().unwrap_or(0).max(1);
    let mut pixels = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(256, HEIGHT);
    let width = 256_usize;
    for (x, &count) in counts.iter().enumerate() {
        // A square root, so the rare values still show beside a high peak.
        let share = (f64::from(count) / f64::from(most)).sqrt();
        let bar = (share * f64::from(HEIGHT)).round() as u32;
        for y in HEIGHT.saturating_sub(bar)..HEIGHT {
            let at = usize::try_from(y).unwrap_or(0) * width + x;
            pixels.make_mut_slice()[at] = slint::Rgba8Pixel {
                r: colour[0],
                g: colour[1],
                b: colour[2],
                a: 255,
            };
        }
    }
    ui.set_edit_histogram(slint::Image::from_rgba8(pixels));
}

/// The colour tool's sliders as the editor's settings, each rounded to a whole step.
pub(in crate::workspaces::viewer) fn adjust_of(tone: &Tone) -> Adjust {
    // The sliders give whole steps within ranges far inside i32; `clamped` keeps the ranges.
    let whole = |value: f32| value.round() as i32;
    Adjust {
        brightness: whole(tone.brightness),
        contrast: whole(tone.contrast),
        saturation: whole(tone.saturation),
        gamma: whole(tone.gamma),
        sharpen: whole(tone.sharpen),
        exposure: whole(tone.exposure),
        highlights: whole(tone.highlights),
        shadows: whole(tone.shadows),
        temperature: whole(tone.temperature),
        tint: whole(tone.tint),
        vibrance: whole(tone.vibrance),
    }
    .clamped()
}

/// The sliders at rest.
pub(super) fn neutral_tone() -> Tone {
    Tone {
        gamma: 100.0,
        ..Tone::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn slider_values_round_and_stay_in_range() {
        let tone = Tone {
            exposure: 450.4,
            brightness: -12.6,
            gamma: 100.0,
            ..Tone::default()
        };
        let adjust = adjust_of(&tone);
        assert_eq!((adjust.exposure, adjust.brightness), (300, -13));
        let levels = levels_of(&LevelSettings {
            channel: 9,
            black: 300.0,
            white: 10.0,
            gamma: 900.0,
            out_black: -5.0,
            out_white: 255.4,
        });
        assert_eq!(levels.channel, 3);
        assert!(levels.black == 254 && levels.white == 255, "{levels:?}");
        assert_eq!(
            (levels.gamma, levels.out_black, levels.out_white),
            (500, 0, 255)
        );
    }

    #[test]
    fn a_negative_number_counts_as_zero() {
        assert_eq!(number(-5), 0);
    }
}
