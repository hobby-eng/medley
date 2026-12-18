//! Tools → Join images…'s canvas: the photos chosen, laid on a sheet as the dialog's layout puts
//! them. Each is moved, resized, stacked, turned, flipped, made see-through and cropped on its
//! small copy, which is shaped again here as it changes; Save hands the sheet and its layers to
//! the worker, which puts them together at full size.
use super::io::{CanvasOpened, Request};
use super::{Library, Main};
use crate::media::canvas::{Layer, MOST_CROP, Shape, Sheet, covered, fits};
use crate::media::replace::{hex, parse};
use crate::workspaces::viewer::{CanvasLayer, CanvasShape};
use image::{DynamicImage, RgbaImage};
use slint::{ComponentHandle, Image, Model, ModelRc, Rgba8Pixel, SharedPixelBuffer, VecModel};
use std::{cell::RefCell, rc::Rc};

/// The workspace the canvas takes, as ui/app.slint numbers it.
const CANVAS: i32 = 3;
/// Why a sheet cannot be made as the window gives it.
const UNFIT: &str = "Give the sheet a background as #RRGGBB and a size within the limits.";

/// The open canvas: its number, its layers bottom first with each one's small unshaped copy,
/// whether it is written as a JPEG, and what the window shows of them.
pub(super) struct Canvas {
    number: u64,
    layers: Vec<Layer>,
    previews: Vec<RgbaImage>,
    jpeg: bool,
    model: Rc<VecModel<CanvasLayer>>,
}

/// What the window shows of a layer: its small copy as shaped, and its place.
fn shown(layer: &Layer, preview: &RgbaImage) -> CanvasLayer {
    let shaped = layer
        .shape
        .apply(&DynamicImage::ImageRgba8(preview.clone()))
        .to_rgba8();
    let buffer = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(
        shaped.as_raw(),
        shaped.width(),
        shaped.height(),
    );
    CanvasLayer {
        picture: Image::from_rgba8(buffer),
        name: crate::files::label(&layer.path).into(),
        ..placed(layer, CanvasLayer::default())
    }
}

/// A shown layer at the layer's place, its picture kept.
#[expect(clippy::cast_possible_truncation, reason = "sheet pixels")]
fn placed(layer: &Layer, row: CanvasLayer) -> CanvasLayer {
    CanvasLayer {
        x: layer.x as f32,
        y: layer.y as f32,
        w: layer.w as f32,
        h: layer.h as f32,
        opacity: layer.opacity,
        ..row
    }
}

/// The chosen layer's opacity and crop, edge by edge as it shows, as the panel shows them, in
/// percent.
fn shape_of(layer: &Layer) -> CanvasShape {
    let [left, top, right, bottom] = layer.shape.shown_crop().map(|c| c * 100.0);
    CanvasShape {
        opacity: layer.opacity * 100.0,
        left,
        top,
        right,
        bottom,
    }
}

/// A sheet size the window keeps, in pixels.
fn side(v: u32) -> i32 {
    i32::try_from(v).unwrap_or(i32::MAX)
}

impl Library {
    /// Join images' canvas opened: the window turns to it, or says why it could not.
    pub(super) fn open_canvas(&mut self, ui: &Main, opened: Result<Box<CanvasOpened>, String>) {
        let opened = match opened {
            Ok(opened) => opened,
            Err(error) => {
                ui.set_browser_status(error.into());
                return;
            }
        };
        // The window moved on while the photos were read: the editor's edits or Compare stay.
        if ui.get_workspace() != 0 {
            ui.set_browser_status(
                "Join images' canvas did not open: leave this view first.".into(),
            );
            return;
        }
        let rows: Vec<CanvasLayer> = opened
            .layers
            .iter()
            .zip(&opened.previews)
            .map(|(layer, preview)| shown(layer, preview))
            .collect();
        let model = Rc::new(VecModel::from(rows));
        ui.set_canvas_layers(ModelRc::from(model.clone()));
        ui.set_canvas_selected(-1);
        ui.set_canvas_width(side(opened.sheet.width));
        ui.set_canvas_height(side(opened.sheet.height));
        ui.set_canvas_saving(false);
        let [r, g, b, alpha] = opened.sheet.background;
        ui.set_canvas_jpeg(opened.jpeg);
        ui.set_canvas_clear(alpha == 0);
        ui.set_canvas_background(hex([r, g, b]).into());
        self.canvases += 1;
        self.canvas = Some(Canvas {
            number: self.canvases,
            layers: opened.layers,
            previews: opened.previews,
            jpeg: opened.jpeg,
            model,
        });
        ui.set_workspace(CANVAS);
        ui.set_browser_status("Drag a photo to move it, and its corner to resize it.".into());
    }

    /// Canvas number `number` written, or why not; Save comes back once the canvas open is the
    /// one written.
    pub(super) fn canvas_saved(&mut self, ui: &Main, number: u64, message: &str) {
        if self
            .canvas
            .as_ref()
            .is_some_and(|canvas| canvas.number == number)
        {
            ui.set_canvas_saving(false);
        }
        ui.set_browser_status(message.into());
    }
}

impl Canvas {
    /// The layer at `i` changed; the window shows it anew, shaped again when `reshape`.
    fn show(&self, i: usize, reshape: bool) {
        let (Some(layer), Some(preview)) = (self.layers.get(i), self.previews.get(i)) else {
            return;
        };
        let row = if reshape {
            shown(layer, preview)
        } else {
            match self.model.row_data(i) {
                Some(row) => placed(layer, row),
                None => return,
            }
        };
        self.model.set_row_data(i, row);
    }

    /// Moves the layer at `from` to `to` in the stack, bottom first.
    fn reorder(&mut self, from: usize, to: usize) {
        let layer = self.layers.remove(from);
        self.layers.insert(to, layer);
        let preview = self.previews.remove(from);
        self.previews.insert(to, preview);
        let row = self.model.remove(from);
        self.model.insert(to, row);
    }

    /// The sheet as the window now gives it; `None` with a colour that does not read or a size
    /// past the limits.
    fn sheet_of(&self, ui: &Main) -> Option<Sheet> {
        let (width, height) = (
            u32::try_from(ui.get_canvas_width()).ok()?,
            u32::try_from(ui.get_canvas_height()).ok()?,
        );
        let background = if ui.get_canvas_clear() && !self.jpeg {
            [0, 0, 0, 0]
        } else {
            let [r, g, b] = parse(&ui.get_canvas_background())?;
            [r, g, b, 255]
        };
        fits(width, height).then_some(Sheet {
            width,
            height,
            background,
        })
    }
}

/// Connects the canvas's callbacks.
pub(super) fn wire(ui: &Main, state: &Rc<RefCell<Library>>) {
    macro_rules! on {
        ($name:ident, |$canvas:ident, $ui:ident $(, $arg:ident)*| $body:expr) => {{
            let (weak, state) = (ui.as_weak(), state.clone());
            ui.$name(move |$($arg),*| {
                let Some($ui) = weak.upgrade() else { return };
                let library = &mut *state.borrow_mut();
                let Some($canvas) = library.canvas.as_mut() else { return };
                $body;
            });
        }};
    }
    let at = |i: i32| usize::try_from(i).ok();
    on!(on_canvas_select, |canvas, ui, i| {
        let chosen = at(i).filter(|&i| i < canvas.layers.len());
        ui.set_canvas_selected(chosen.map_or(-1, |_| i));
        if let Some(layer) = chosen.and_then(|i| canvas.layers.get(i)) {
            ui.set_canvas_shape(shape_of(layer));
        }
    });
    on!(on_canvas_place, |canvas, ui, i, x, y, w| {
        let _ = ui;
        if let Some((i, layer)) = at(i).and_then(|i| canvas.layers.get(i).map(|l| (i, l))) {
            canvas.layers[i] = layer.placed(f64::from(x), f64::from(y), f64::from(w));
            canvas.show(i, false);
        }
    });
    on!(on_canvas_order, |canvas, ui, i, step| {
        let Some(from) = at(i).filter(|&i| i < canvas.layers.len()) else {
            return;
        };
        let last = canvas.layers.len() - 1;
        let to = match step {
            -2 => 0,
            -1 => from.saturating_sub(1),
            1 => (from + 1).min(last),
            _ => last,
        };
        canvas.reorder(from, to);
        ui.set_canvas_selected(i32::try_from(to).unwrap_or(-1));
    });
    on!(on_canvas_turn, |canvas, ui, i, quarters| {
        if let Some(i) = at(i).filter(|&i| i < canvas.layers.len()) {
            let layer = &canvas.layers[i];
            let turns = (u32::from(layer.shape.turns)
                + u32::try_from(quarters.rem_euclid(4)).unwrap_or(0))
                % 4;
            let shape = Shape {
                turns: u8::try_from(turns).unwrap_or(0),
                ..layer.shape
            };
            canvas.layers[i] = layer.reshaped(shape);
            canvas.show(i, true);
            // The crop as it shows moved round with the photo.
            ui.set_canvas_shape(shape_of(&canvas.layers[i]));
        }
    });
    on!(on_canvas_flip, |canvas, ui, i, vertical| {
        if let Some(i) = at(i).filter(|&i| i < canvas.layers.len()) {
            let mut shape = canvas.layers[i].shape;
            // A flip goes on the photo as it shows, turned or not.
            if vertical == (shape.turns % 2 == 0) {
                shape.flip_v = !shape.flip_v;
            } else {
                shape.flip_h = !shape.flip_h;
            }
            canvas.layers[i] = canvas.layers[i].reshaped(shape);
            canvas.show(i, true);
            ui.set_canvas_shape(shape_of(&canvas.layers[i]));
        }
    });
    on!(on_canvas_shaped, |canvas, ui, i| {
        let Some(i) = at(i).filter(|&i| i < canvas.layers.len()) else {
            return;
        };
        let wanted = ui.get_canvas_shape();
        let share = |percent: f32| (percent / 100.0).clamp(0.0, MOST_CROP);
        let shown = [
            share(wanted.left),
            share(wanted.top),
            share(wanted.right),
            share(wanted.bottom),
        ];
        let layer = &canvas.layers[i];
        let reshape = shown != layer.shape.shown_crop();
        let mut changed = if reshape {
            layer.cropped(shown)
        } else {
            layer.clone()
        };
        changed.opacity = (wanted.opacity / 100.0).clamp(0.01, 1.0);
        canvas.layers[i] = changed;
        canvas.show(i, reshape);
    });
    on!(on_canvas_remove, |canvas, ui, i| {
        let Some(i) = at(i).filter(|&i| i < canvas.layers.len()) else {
            return;
        };
        if canvas.layers.len() == 1 {
            ui.set_browser_status("The canvas keeps at least one photo.".into());
            return;
        }
        canvas.layers.remove(i);
        canvas.previews.remove(i);
        canvas.model.remove(i);
        ui.set_canvas_selected(-1);
    });
    on!(on_canvas_sheet_changed, |canvas, ui| {
        if canvas.sheet_of(&ui).is_none() {
            ui.set_browser_status(UNFIT.into());
        }
    });
    on!(on_canvas_fit_sheet, |canvas, ui| {
        let Some((left, top, width, height)) = covered(&canvas.layers) else {
            return;
        };
        let (width, height) = (width.ceil().max(1.0), height.ceil().max(1.0));
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "checked against the limits"
        )]
        let size = (width as u32, height as u32);
        if !(width < f64::from(u32::MAX) && height < f64::from(u32::MAX) && fits(size.0, size.1)) {
            ui.set_browser_status("The photos cover more than a sheet may be.".into());
            return;
        }
        for i in 0..canvas.layers.len() {
            let layer = &canvas.layers[i];
            canvas.layers[i] = layer.placed(layer.x - left, layer.y - top, layer.w);
            canvas.show(i, false);
        }
        ui.set_canvas_width(side(size.0));
        ui.set_canvas_height(side(size.1));
    });
    {
        let (weak, state) = (ui.as_weak(), state.clone());
        ui.on_canvas_save(move || {
            let Some(ui) = weak.upgrade() else { return };
            let library = state.borrow();
            let Some(canvas) = library.canvas.as_ref() else {
                return;
            };
            let Some(sheet) = canvas.sheet_of(&ui) else {
                ui.set_browser_status(UNFIT.into());
                return;
            };
            ui.set_canvas_saving(true);
            ui.set_browser_status("Choose where the sheet goes…".into());
            library.send(
                &ui,
                Request::SaveCanvas(canvas.number, sheet, canvas.layers.clone(), canvas.jpeg),
            );
        });
    }
    // The window left the canvas, by Back or otherwise: the photos' copies go.
    let (weak, state) = (ui.as_weak(), state.clone());
    ui.on_canvas_left(move || {
        let Some(ui) = weak.upgrade() else { return };
        state.borrow_mut().canvas = None;
        ui.set_canvas_layers(ModelRc::default());
        ui.set_canvas_selected(-1);
        ui.set_canvas_saving(false);
    });
}
