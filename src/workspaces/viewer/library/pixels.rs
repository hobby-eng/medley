//! Tools → Pixel info: the colour under the pointer in the preview, as RGB, HEX and HSL, with its
//! position in the photo's own pixels.
use super::{Library, Main, copy_text};
use crate::workspaces::viewer::{PickedColour, PixelInfo};
use slint::{ComponentHandle, Model, Rgba8Pixel, SharedPixelBuffer, VecModel};
use std::{cell::RefCell, rc::Rc};

/// The most colours the picked list keeps: as many as its row under the photo shows.
const MAX_PICKED: usize = 7;

/// One pixel the pointer is over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Probe {
    /// Its position in the photo's own pixels.
    pub x: u32,
    pub y: u32,
    pub rgb: [u8; 3],
}

impl Probe {
    /// The colour as `#RRGGBB`.
    pub fn hex(&self) -> String {
        let [r, g, b] = self.rgb;
        format!("#{r:02X}{g:02X}{b:02X}")
    }

    /// The line the window shows: position, HEX, RGB and HSL.
    pub fn text(&self) -> String {
        let [r, g, b] = self.rgb;
        let (h, s, l) = hsl(self.rgb);
        format!(
            "x {} y {} · {} · RGB {r} {g} {b} · HSL {h}° {s}% {l}%",
            self.x,
            self.y,
            self.hex()
        )
    }
}

/// The pixel at `fx`, `fy` (0 to 1 across the shown photo) of `pixels`, the preview of a photo
/// of `photo` pixels; `None` outside it. A preview smaller than the photo gives the colour of the
/// preview's pixel and the position in the photo's pixels.
pub(super) fn probe(
    pixels: &SharedPixelBuffer<Rgba8Pixel>,
    (photo_width, photo_height): (u32, u32),
    fx: f32,
    fy: f32,
) -> Option<Probe> {
    let (width, height) = (pixels.width(), pixels.height());
    if width == 0 || height == 0 || !(0.0..1.0).contains(&fx) || !(0.0..1.0).contains(&fy) {
        return None;
    }
    let at = |fraction: f32, side: u32| {
        // Within 0..side: the fraction is below 1, and the float's rounding is clamped.
        ((f64::from(fraction) * f64::from(side)).floor() as u32).min(side - 1)
    };
    let (px, py) = (at(fx, width), at(fy, height));
    let pixel = pixels.as_slice()
        [usize::try_from(py).ok()? * usize::try_from(width).ok()? + usize::try_from(px).ok()?];
    Some(Probe {
        x: at(fx, photo_width.max(1)),
        y: at(fy, photo_height.max(1)),
        rgb: [pixel.r, pixel.g, pixel.b],
    })
}

/// Connects the eyedropper to the preview the library holds.
pub(super) fn wire(ui: &Main, state: &Rc<RefCell<Library>>) {
    let info = ui.global::<PixelInfo>();
    let picked = Rc::new(VecModel::<PickedColour>::default());
    info.set_picked(picked.clone().into());
    let kept = picked.clone();
    let reading = {
        let (weak, library) = (ui.as_weak(), state.clone());
        move |fx: f32, fy: f32| {
            let ui = weak.upgrade()?;
            // A move while the library is busy is skipped; the next one reads.
            let library = library.try_borrow().ok()?;
            let pixels = library.preview_pixels.as_ref()?;
            // Until the photo's own size is known, the preview's stands in for it.
            let size = library
                .photo_size
                .unwrap_or((pixels.width(), pixels.height()));
            probe(pixels, size, fx, fy).map(|found| (ui, found))
        }
    };
    let read = reading.clone();
    let weak = ui.as_weak();
    info.on_probe(move |fx, fy| match read(fx, fy) {
        Some((ui, found)) => show(&ui, Some(found)),
        None => {
            if let Some(ui) = weak.upgrade() {
                show(&ui, None);
            }
        }
    });
    info.on_pick(move |fx, fy| {
        let Some((ui, found)) = reading(fx, fy) else {
            return;
        };
        show(&ui, Some(found));
        let hex = found.hex();
        copy_text(&ui, &hex, &format!("Copied {hex}."));
        let [r, g, b] = found.rgb;
        let colour = PickedColour {
            hex: hex.into(),
            colour: slint::Color::from_rgb_u8(r, g, b),
        };
        if picked
            .row_data(0)
            .is_some_and(|first| first.hex == colour.hex)
        {
            return;
        }
        picked.insert(0, colour);
        if picked.row_count() > MAX_PICKED {
            picked.remove(MAX_PICKED);
        }
    });
    let weak = ui.as_weak();
    info.on_left(move || {
        if let Some(ui) = weak.upgrade() {
            show(&ui, None);
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    info.on_save(move || {
        let Some(ui) = weak.upgrade() else { return };
        let colours: Vec<[u8; 3]> = kept
            .iter()
            .filter_map(|c| crate::media::replace::parse(&c.hex))
            .collect();
        let library = library.borrow();
        let folder = library
            .selected
            .as_deref()
            .and_then(std::path::Path::parent)
            .map(std::path::Path::to_path_buf)
            .or_else(|| std::env::var_os("HOME").map(std::path::PathBuf::from))
            .unwrap_or_default();
        library.send(&ui, super::Request::SaveColours(colours, folder));
    });
    let weak = ui.as_weak();
    info.on_copy(move |hex| {
        if let Some(ui) = weak.upgrade() {
            copy_text(&ui, &hex, &format!("Copied {hex}."));
        }
    });
}

/// Clears the reading: the photo or its preview changed under a still pointer.
pub(super) fn forget(ui: &Main) {
    show(ui, None);
}

/// Asks for a text file and writes the picked colours to it, one a line with HEX, RGB and HSL;
/// on the image worker, so the chooser never holds the window.
pub(super) fn save_colours(
    events: &std::sync::mpsc::Sender<super::io::Event>,
    colours: &[[u8; 3]],
    folder: &std::path::Path,
) -> Result<(), String> {
    use super::io::{Event, send};
    let suggested = crate::files::free_name_in(folder, "colours", "txt");
    let Some(path) = crate::files::choose_new_kind("txt", "text", &suggested)? else {
        return Ok(());
    };
    let text = colours_text(colours);
    // An ordinary text file: readable by others as far as the umask allows.
    let message = match crate::files::fresh::new_file_granting(&path, 0o666, |file| {
        std::io::Write::write_all(file, text.as_bytes())
    }) {
        Ok(()) => format!(
            "Saved {} colours to {}.",
            colours.len(),
            crate::files::label(&path)
        ),
        Err(error) => format!("The colours were not saved: {error}"),
    };
    send(events, Event::Message(message))
}

/// The colours as text, newest first as the row shows them.
fn colours_text(colours: &[[u8; 3]]) -> String {
    let mut text = String::from("# Colours picked with Medley's Pixel info\n");
    for &rgb in colours {
        let [r, g, b] = rgb;
        let (h, s, l) = hsl(rgb);
        text.push_str(&format!(
            "#{r:02X}{g:02X}{b:02X}  RGB {r} {g} {b}  HSL {h}° {s}% {l}%\n"
        ));
    }
    text
}

/// Shows a reading, or none while the pointer is off the photo.
fn show(ui: &Main, found: Option<Probe>) {
    let info = ui.global::<PixelInfo>();
    match found {
        Some(found) => {
            let [r, g, b] = found.rgb;
            info.set_text(found.text().into());
            info.set_colour(slint::Color::from_rgb_u8(r, g, b));
        }
        None => info.set_text("".into()),
    }
}

/// Hue in degrees, saturation and lightness in percent, rounded.
pub(super) fn hsl(rgb: [u8; 3]) -> (u32, u32, u32) {
    let (hue, saturation, light) = crate::media::colour::hsl(rgb);
    // Rounded to 360 only just below a full turn; that is red again.
    let degrees = hue.round() as u32 % 360;
    (degrees, percent(saturation), percent(light))
}

fn percent(value: f64) -> u32 {
    (value * 100.0).round().clamp(0.0, 100.0) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_colours_are_written_one_a_line() {
        let text = colours_text(&[[161, 178, 195], [255, 0, 0]]);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[1], "#A1B2C3  RGB 161 178 195  HSL 210° 22% 70%");
        assert_eq!(lines[2], "#FF0000  RGB 255 0 0  HSL 0° 100% 50%");
    }

    #[test]
    fn colours_read_as_hex_and_hsl() {
        assert_eq!(hsl([255, 0, 0]), (0, 100, 50));
        assert_eq!(hsl([0, 255, 0]), (120, 100, 50));
        assert_eq!(hsl([0, 0, 255]), (240, 100, 50));
        assert_eq!(hsl([255, 255, 255]), (0, 0, 100));
        assert_eq!(hsl([128, 128, 128]), (0, 0, 50));
        assert_eq!(hsl([161, 178, 195]), (210, 22, 70));
        let probe = Probe {
            x: 3,
            y: 4,
            rgb: [161, 178, 195],
        };
        assert_eq!(probe.hex(), "#A1B2C3");
        assert_eq!(
            probe.text(),
            "x 3 y 4 · #A1B2C3 · RGB 161 178 195 · HSL 210° 22% 70%"
        );
    }

    #[test]
    fn the_pointer_maps_to_the_preview_and_the_photo() {
        let mut pixels = SharedPixelBuffer::<Rgba8Pixel>::new(4, 2);
        pixels.make_mut_slice()[5] = Rgba8Pixel {
            r: 9,
            g: 8,
            b: 7,
            a: 255,
        };
        // The pixel at column 1, row 1 of the preview; the photo is ten times wider.
        let probe = probe(&pixels, (40, 20), 0.3, 0.75).unwrap();
        assert_eq!(probe.rgb, [9, 8, 7]);
        assert_eq!((probe.x, probe.y), (12, 15));
        assert_eq!(super::probe(&pixels, (40, 20), 1.0, 0.5), None, "outside");
        assert_eq!(super::probe(&pixels, (40, 20), -0.1, 0.5), None);
        assert_eq!(
            super::probe(&SharedPixelBuffer::new(0, 0), (40, 20), 0.5, 0.5),
            None
        );
        let last = super::probe(&pixels, (4, 2), 0.9999, 0.9999).unwrap();
        assert_eq!((last.x, last.y), (3, 1));
    }
}
