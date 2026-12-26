//! What a photo shows, told apart from what is behind it, on the computer: a model looks at the
//! photo and says how much each point belongs to the subject, and the photo's own edges then
//! draw the line. This is the one file that knows the models; the rest of Medley sees a mask.
//!
//! The models are files in `$XDG_DATA_HOME/medley/models`, fetched on a click at fixed commits
//! (see [`Finder::file`]) and checked by SHA-256 each time they load, so a changed file never
//! runs.
use super::matte::boxed;
use super::models::{ModelFile, model_folder};
use image::{GrayImage, Luma, RgbImage, imageops::FilterType};
use rten::Model;
use rten_tensor::NdTensor;
use rten_tensor::prelude::*;
use std::{
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};

/// U²-Net small, under the Apache License 2.0: any subject, in about a second.
const QUICK: ModelFile = ModelFile {
    name: "U²-Net small",
    file: "u2netp.onnx",
    address: "https://huggingface.co/BritishWerewolf/U-2-Netp/resolve/7112208dbac3a3642496c8d54e2f0f9bb3dc1dc8/onnx/model.onnx",
    size: 4_574_861,
    sha256: "309c8469258dda742793dce0ebea8e6dd393174f89934733ecc8b14c76f4ddd8",
};
/// MODNet, under the Apache License 2.0: people, with their hair.
const PEOPLE: ModelFile = ModelFile {
    name: "MODNet",
    file: "modnet.onnx",
    address: "https://huggingface.co/Xenova/modnet/resolve/fa2fa546052fba4c08921230a26cc69a333fca12/onnx/model.onnx",
    size: 25_888_640,
    sha256: "07c308cf0fc7e6e8b2065a12ed7fc07e1de8febb7dc7839d7b7f15dd66584df9",
};
/// BiRefNet lite, under the MIT License: any subject, finely, with much memory.
const BEST: ModelFile = ModelFile {
    name: "BiRefNet lite",
    file: "birefnet-lite.onnx",
    address: "https://huggingface.co/onnx-community/BiRefNet_lite-ONNX/resolve/de15b22ba131738a16dff04aab8bdf8dc32e3ac1/onnx/model.onnx",
    size: 224_005_088,
    sha256: "5600024376f572a557870a5eb0afb1e5961636bef4e1e22132025467d0f03333",
};

/// ImageNet's colours, which U²-Net and BiRefNet were taught with.
const IMAGENET: ([f32; 3], [f32; 3]) = ([0.485, 0.456, 0.406], [0.229, 0.224, 0.225]);
/// How far the photo's own edges pull the mask's, as a share of its shorter side.
const REACH: f32 = 0.015;
/// How plain a part of the photo is to have no edge of its own there, in grey from 0 to 1.
const PLAIN: f32 = 1e-3;

/// The models whose file was not the expected one when it last loaded: Download gets it again.
static REFUSED: [AtomicBool; Finder::ALL.len()] = [const { AtomicBool::new(false) }; 3];

/// Which model looks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Finder {
    #[default]
    Quick,
    People,
    Best,
}

impl Finder {
    pub const ALL: [Self; 3] = [Self::Quick, Self::People, Self::Best];

    pub fn from_index(index: i32) -> Self {
        usize::try_from(index)
            .ok()
            .and_then(|index| Self::ALL.get(index).copied())
            .unwrap_or_default()
    }

    /// The model's file and where it comes from.
    pub fn file(self) -> &'static ModelFile {
        match self {
            Self::Quick => &QUICK,
            Self::People => &PEOPLE,
            Self::Best => &BEST,
        }
    }

    /// The memory the model takes while it looks, in bytes.
    pub fn memory(self) -> u64 {
        match self {
            Self::Quick | Self::People => 1 << 30,
            Self::Best => 8 << 30,
        }
    }

    /// Whether the model's file is in its folder with its size, and was not refused for its bytes
    /// when it last loaded.
    pub fn present(self) -> bool {
        // Without the network the right file is put there by hand, and is tried again.
        if cfg!(feature = "network") && REFUSED[self as usize].load(Ordering::Relaxed) {
            return false;
        }
        model_folder().is_some_and(|folder| self.file().present(&folder))
    }

    /// The size the model sees a photo of `width` × `height` at.
    fn sees(self, width: u32, height: u32) -> (u32, u32) {
        match self {
            Self::Quick => (320, 320),
            Self::Best => (1024, 1024),
            // The shorter side at 512, both in steps of 32; a strip is not seen longer than 1024.
            Self::People => {
                let scale = 512.0 / f64::from(width.min(height).max(1));
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "a side of a few hundred pixels"
                )]
                let side =
                    |side: u32| ((f64::from(side) * scale / 32.0).round().min(32.0) as u32) * 32;
                (side(width).max(32), side(height).max(32))
            }
        }
    }
}

/// A model, loaded.
pub struct Engine {
    finder: Finder,
    model: Model,
}

impl Engine {
    /// Loads the model from `folder`, refusing a file whose bytes are not the expected ones.
    pub fn load(folder: &Path, finder: Finder) -> Result<Self, String> {
        let file = finder.file();
        let read = file.read(folder, || {
            format!("{} is not there yet: Download gets it.", file.name)
        });
        REFUSED[finder as usize].store(read.is_err(), Ordering::Relaxed);
        let bytes = read?;
        Ok(Self {
            finder,
            model: Model::load(bytes).map_err(|e| format!("{}: {e}", file.name))?,
        })
    }

    /// How much each pixel of `photo` belongs to its subject, 0 to 255, at the photo's size.
    pub fn find(&self, photo: &RgbImage) -> Result<GrayImage, String> {
        let (width, height) = photo.dimensions();
        if width == 0 || height == 0 {
            return Err("The photo is empty.".into());
        }
        let (w, h) = self.finder.sees(width, height);
        let small = image::imageops::resize(photo, w, h, FilterType::Triangle);
        let input =
            NdTensor::from_data([1, 3, h as usize, w as usize], planes(&small, self.finder));
        let output = self
            .model
            .run_one(input.view().into(), None)
            .map_err(|e| format!("{}: {e}", self.finder.file().name))?;
        let output = NdTensor::<f32, 4>::try_from(output)
            .map_err(|_| "The model gave no mask.".to_owned())?;
        let [_, _, rows, columns] = output.shape();
        let mask = grey(&output.to_vec(), columns, rows, self.finder)?;
        let mask = image::imageops::resize(&mask, width, height, FilterType::Triangle);
        Ok(along_edges(&mask, photo))
    }
}

/// The photo as the model wants its colours: a plane of red, of green and of blue.
fn planes(photo: &RgbImage, finder: Finder) -> Vec<f32> {
    let (mean, spread) = match finder {
        Finder::Quick | Finder::Best => IMAGENET,
        Finder::People => ([0.5; 3], [0.5; 3]),
    };
    // U²-Net was taught with each photo's brightest value as white.
    let white = match finder {
        Finder::Quick => f32::from(photo.iter().copied().max().unwrap_or(255).max(1)),
        _ => 255.0,
    };
    let plane = photo.width() as usize * photo.height() as usize;
    let mut data = vec![0.0_f32; 3 * plane];
    for (at, pixel) in photo.pixels().enumerate() {
        for c in 0..3 {
            data[c * plane + at] = (f32::from(pixel[c]) / white - mean[c]) / spread[c];
        }
    }
    data
}

/// The model's numbers as a mask of `columns` × `rows`.
fn grey(numbers: &[f32], columns: usize, rows: usize, finder: Finder) -> Result<GrayImage, String> {
    let wrong = || "The model gave a mask of another size.".to_owned();
    let numbers = numbers
        .get(..columns.checked_mul(rows).ok_or_else(wrong)?)
        .ok_or_else(wrong)?;
    if numbers.iter().any(|n| !n.is_finite()) {
        return Err("The model gave no mask of this photo.".into());
    }
    let (low, high) = numbers
        .iter()
        .fold((f32::MAX, f32::MIN), |(l, h), &n| (l.min(n), h.max(n)));
    // U²-Net's mask is stretched to its full range, unless it saw next to nothing.
    let stretch = finder == Finder::Quick && high > 0.1;
    let bytes = numbers
        .iter()
        .map(|&n| {
            let part = match finder {
                Finder::Quick if stretch => (n - low) / (high - low).max(f32::EPSILON),
                Finder::Quick | Finder::People => n,
                Finder::Best => 1.0 / (1.0 + (-n).exp()),
            };
            byte(part)
        })
        .collect();
    let side = |n: usize| u32::try_from(n).map_err(|_| wrong());
    GrayImage::from_raw(side(columns)?, side(rows)?, bytes).ok_or_else(wrong)
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a part from 0 to 1"
)]
fn byte(part: f32) -> u8 {
    (part.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// The mask with its soft border drawn along the photo's own edges, by He's guided filter: in
/// each small window the mask is taken as the photo's grey times a factor plus a constant.
fn along_edges(mask: &GrayImage, photo: &RgbImage) -> GrayImage {
    let (width, height) = mask.dimensions();
    let (w, h) = (width as usize, height as usize);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss,
        reason = "a few pixels"
    )]
    let radius = (width.min(height) as f32 * REACH).round().max(1.0) as usize;
    let guide: Vec<f32> = photo
        .pixels()
        .map(|p| {
            (0.299 * f32::from(p[0]) + 0.587 * f32::from(p[1]) + 0.114 * f32::from(p[2])) / 255.0
        })
        .collect();
    let wanted: Vec<f32> = mask.pixels().map(|p| f32::from(p.0[0]) / 255.0).collect();
    let mean = |values: &[f32]| boxed(values, w, h, radius);
    let product = |a: &[f32], b: &[f32]| a.iter().zip(b).map(|(a, b)| a * b).collect::<Vec<_>>();
    let both = mean(&product(&guide, &wanted));
    let square = mean(&product(&guide, &guide));
    let guide_mean = mean(&guide);
    let wanted_mean = mean(&wanted);
    let mut factor = Vec::with_capacity(guide.len());
    let mut constant = Vec::with_capacity(guide.len());
    for i in 0..guide.len() {
        let spread = square[i] - guide_mean[i] * guide_mean[i];
        let a = (both[i] - guide_mean[i] * wanted_mean[i]) / (spread + PLAIN);
        factor.push(a);
        constant.push(wanted_mean[i] - a * guide_mean[i]);
    }
    let (factor, constant) = (mean(&factor), mean(&constant));
    let mut out = GrayImage::new(width, height);
    for (i, pixel) in out.pixels_mut().enumerate() {
        // Where the model is sure, what it said stands.
        let sure = (wanted[i] - 0.5).abs() * 2.0;
        let drawn = factor[i] * guide[i] + constant[i];
        let part = if sure >= 0.98 { wanted[i] } else { drawn };
        *pixel = Luma([byte(part)]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rough_mask_follows_the_photos_edge() {
        // A white square on black, and a mask whose border is soft and a pixel or two off.
        let inside = |x: u32, y: u32| (101..299).contains(&x) && (101..299).contains(&y);
        let photo = RgbImage::from_fn(400, 400, |x, y| {
            image::Rgb([if inside(x, y) { 230 } else { 20 }; 3])
        });
        let rough = image::imageops::resize(
            &GrayImage::from_fn(200, 200, |x, y| {
                Luma([if inside(x * 2 + 1, y * 2 + 1) { 255 } else { 0 }])
            }),
            400,
            400,
            FilterType::Triangle,
        );
        let off = |mask: &GrayImage| -> u64 {
            mask.enumerate_pixels()
                .map(|(x, y, p)| u64::from(p.0[0].abs_diff(if inside(x, y) { 255 } else { 0 })))
                .sum()
        };
        let drawn = along_edges(&rough, &photo);
        assert!(
            off(&drawn) * 2 < off(&rough),
            "{} of {}",
            off(&drawn),
            off(&rough)
        );
        assert_eq!(drawn.get_pixel(200, 200).0, [255]);
        assert_eq!(drawn.get_pixel(20, 20).0, [0]);
    }

    #[test]
    fn each_model_sees_the_photo_at_the_size_it_was_taught() {
        assert_eq!(Finder::Quick.sees(6000, 4000), (320, 320));
        assert_eq!(Finder::Best.sees(400, 300), (1024, 1024));
        assert_eq!(Finder::People.sees(3000, 2000), (768, 512));
        assert_eq!(Finder::People.sees(10_000, 10), (1024, 512));
        assert_eq!(Finder::from_index(1), Finder::People);
        assert_eq!(Finder::from_index(-1), Finder::Quick);
    }

    #[test]
    fn numbers_become_a_mask_or_are_refused() {
        let mask = grey(&[0.0, 0.5, 0.25, 0.0], 2, 2, Finder::Quick).unwrap();
        assert_eq!(mask.into_raw(), [0, 255, 128, 0]);
        // Next to nothing seen is not stretched to a subject.
        let mask = grey(&[0.0, 0.01], 2, 1, Finder::Quick).unwrap();
        assert_eq!(mask.into_raw(), [0, 3]);
        let mask = grey(&[-50.0, 0.0, 50.0], 3, 1, Finder::Best).unwrap();
        assert_eq!(mask.into_raw(), [0, 128, 255]);
        assert!(grey(&[0.0; 3], 2, 2, Finder::Quick).is_err());
        assert!(grey(&[f32::NAN], 1, 1, Finder::People).is_err());
    }
}
