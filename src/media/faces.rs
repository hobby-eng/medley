//! Faces: YuNet finds them and SFace describes each as 128 numbers, so that two faces of one
//! person lie close together. This is the one file that knows the models; the rest of Medley
//! sees faces, their descriptions and how alike two are.
//!
//! The models are files in `$XDG_DATA_HOME/medley/models`, fetched on a click (see
//! [`MODELS`]) and checked by SHA-256 each time they load, so a changed file never runs.
use image::RgbImage;
use rten::Model;
use rten_tensor::NdTensor;
use rten_tensor::prelude::*;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

/// A model file: what it is, where it comes from, and the bytes it must have. YuNet is under
/// the MIT licence and SFace under Apache-2.0, as the face models must be (decision 24).
pub struct ModelFile {
    pub name: &'static str,
    pub file: &'static str,
    /// Read only by the fetch, which a build without `network` leaves out.
    #[cfg_attr(not(feature = "network"), allow(dead_code))]
    pub address: &'static str,
    pub size: u64,
    pub sha256: &'static str,
}

/// The face finder and the face describer, from the OpenCV Zoo.
pub const MODELS: [ModelFile; 2] = [
    ModelFile {
        name: "YuNet face finder",
        file: "face_detection_yunet_2023mar.onnx",
        address: "https://github.com/opencv/opencv_zoo/raw/main/models/face_detection_yunet/face_detection_yunet_2023mar.onnx",
        size: 232_589,
        sha256: "8f2383e4dd3cfbb4553ea8718107fc0423210dc964f9f4280604804ed2552fa4",
    },
    ModelFile {
        name: "SFace face describer",
        file: "face_recognition_sface_2021dec.onnx",
        address: "https://github.com/opencv/opencv_zoo/raw/main/models/face_recognition_sface/face_recognition_sface_2021dec.onnx",
        size: 38_696_353,
        sha256: "0ba9fbfa01b5270c96627c4ef784da859931e02f04419c829e83484087c34e79",
    },
];

/// YuNet's input side: the photo is shrunk to fit it and padded.
const SIDE: u32 = 640;
const STRIDES: [u32; 3] = [8, 16, 32];
/// A detection scoring less is not a face. The OpenCV Zoo's demo asks 0.9; photos taken in
/// passing score lower than portraits, so Medley asks a little less.
const SCORE: f32 = 0.8;
/// Two boxes that overlap more than this, as intersection over union, are one face.
const OVERLAP: f32 = 0.3;
/// Faces narrower than this many of the photo's pixels are too small to tell apart.
const SMALLEST: f32 = 24.0;
/// The aligned face SFace reads, and where the eyes, the nose and the mouth corners go in it.
const ALIGNED: u32 = 112;
const REFERENCE: [[f32; 2]; 5] = [
    [38.2946, 51.6963],
    [73.5318, 51.5014],
    [56.0252, 71.7366],
    [41.5493, 92.3655],
    [70.7299, 92.2041],
];
/// Two descriptions at least this alike, as a cosine, are one person: SFace's own threshold.
pub const SAME_PERSON: f32 = 0.363;

/// A face found in a photo.
#[derive(Clone, Debug, PartialEq)]
pub struct Face {
    pub score: f32,
    /// Left, top, width and height in the photo's pixels.
    pub area: [f32; 4],
    /// The eyes, the nose tip and the mouth corners, in the photo's pixels.
    pub points: [[f32; 2]; 5],
}

/// The folder the models are kept in.
pub fn model_folder() -> Option<PathBuf> {
    crate::files::base_folder(crate::files::BaseFolder::Data)
        .map(|data| data.join("medley").join("models"))
}

/// Whether both model files are in their folder with their sizes; their hashes are checked when
/// they load.
pub fn models_present() -> bool {
    model_folder().is_some_and(|folder| {
        MODELS.iter().all(|m| {
            std::fs::metadata(folder.join(m.file))
                .is_ok_and(|meta| meta.is_file() && meta.len() == m.size)
        })
    })
}

/// The SHA-256 of bytes, as lowercase hex.
pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The models, loaded.
pub struct Models {
    finder: Model,
    describer: Model,
}

impl Models {
    /// Loads both models from `folder`, refusing a file whose bytes are not the expected ones.
    pub fn load(folder: &Path) -> Result<Self, String> {
        let read = |m: &ModelFile| -> Result<Model, String> {
            let path = folder.join(m.file);
            let bytes = std::fs::read(&path).map_err(|_| {
                "The face models are not there yet: Tools → Face models… gets them.".to_owned()
            })?;
            if sha256_hex(&bytes) != m.sha256 {
                return Err(format!(
                    "{} is not the expected file; get the face models again.",
                    m.file
                ));
            }
            Model::load(bytes).map_err(|e| format!("{}: {e}", m.name))
        };
        Ok(Self {
            finder: read(&MODELS[0])?,
            describer: read(&MODELS[1])?,
        })
    }

    /// The faces of an upright photo, best first.
    pub fn find(&self, photo: &RgbImage) -> Result<Vec<Face>, String> {
        let (width, height) = photo.dimensions();
        if width == 0 || height == 0 {
            return Ok(Vec::new());
        }
        let scale = (SIDE as f32 / width as f32).min(SIDE as f32 / height as f32);
        let small = image::imageops::resize(
            photo,
            ((width as f32 * scale).round() as u32).clamp(1, SIDE),
            ((height as f32 * scale).round() as u32).clamp(1, SIDE),
            image::imageops::FilterType::Triangle,
        );
        let plane = (SIDE * SIDE) as usize;
        let mut data = vec![0.0_f32; 3 * plane];
        for (x, y, p) in small.enumerate_pixels() {
            let i = (y * SIDE + x) as usize;
            // Blue, green and red planes, from 0 to 255.
            data[i] = f32::from(p[2]);
            data[plane + i] = f32::from(p[1]);
            data[2 * plane + i] = f32::from(p[0]);
        }
        let input = NdTensor::from_data([1, 3, SIDE as usize, SIDE as usize], data);
        let node = |name: &str| {
            self.finder
                .find_node(name)
                .ok_or_else(|| format!("The face finder has no {name}."))
        };
        let input_node = node("input")?;
        let mut outputs = Vec::new();
        for kind in ["cls", "obj", "bbox", "kps"] {
            for stride in STRIDES {
                outputs.push(node(&format!("{kind}_{stride}"))?);
            }
        }
        let values = self
            .finder
            .run(vec![(input_node, input.view().into())], &outputs, None)
            .map_err(|e| format!("The face finder: {e}"))?;
        let tensors = values
            .into_iter()
            .map(|value| {
                NdTensor::<f32, 3>::try_from(value)
                    .map_err(|_| "The face finder gave no numbers.".to_owned())
            })
            .collect::<Result<Vec<_>, _>>()?;
        let mut faces = Vec::new();
        for (s, stride) in STRIDES.iter().enumerate() {
            let (class, object, area, points) = (
                &tensors[s],
                &tensors[3 + s],
                &tensors[6 + s],
                &tensors[9 + s],
            );
            let columns = (SIDE / stride) as usize;
            let stride = *stride as f32;
            for i in 0..class.size(1) {
                let score =
                    (class[[0, i, 0]].clamp(0.0, 1.0) * object[[0, i, 0]].clamp(0.0, 1.0)).sqrt();
                if score < SCORE {
                    continue;
                }
                let (column, row) = ((i % columns) as f32, (i / columns) as f32);
                let middle = [
                    (column + area[[0, i, 0]]) * stride,
                    (row + area[[0, i, 1]]) * stride,
                ];
                let size = [
                    area[[0, i, 2]].exp() * stride,
                    area[[0, i, 3]].exp() * stride,
                ];
                let mut found = [[0.0; 2]; 5];
                for (n, point) in found.iter_mut().enumerate() {
                    *point = [
                        (points[[0, i, 2 * n]] + column) * stride / scale,
                        (points[[0, i, 2 * n + 1]] + row) * stride / scale,
                    ];
                }
                let face = Face {
                    score,
                    area: [
                        (middle[0] - size[0] / 2.0) / scale,
                        (middle[1] - size[1] / 2.0) / scale,
                        size[0] / scale,
                        size[1] / scale,
                    ],
                    points: found,
                };
                if face.area[2] >= SMALLEST {
                    faces.push(face);
                }
            }
        }
        Ok(keep_best(faces))
    }

    /// The face's 128 numbers, of length 1.
    pub fn describe(&self, photo: &RgbImage, face: &Face) -> Result<Vec<f32>, String> {
        let aligned = align(photo, &face.points);
        let plane = (ALIGNED * ALIGNED) as usize;
        let mut data = vec![0.0_f32; 3 * plane];
        for (x, y, p) in aligned.enumerate_pixels() {
            let i = (y * ALIGNED + x) as usize;
            data[i] = f32::from(p[0]);
            data[plane + i] = f32::from(p[1]);
            data[2 * plane + i] = f32::from(p[2]);
        }
        let input = NdTensor::from_data([1, 3, ALIGNED as usize, ALIGNED as usize], data);
        let output = self
            .describer
            .run_one(input.view().into(), None)
            .map_err(|e| format!("The face describer: {e}"))?;
        let output = NdTensor::<f32, 2>::try_from(output)
            .map_err(|_| "The face describer gave no numbers.".to_owned())?;
        Ok(unit(output.iter().copied().collect()))
    }

    /// How many quarter turns to the right make the photo upright, judged by its faces: the
    /// turn whose best face scores highest. `None` when no turn shows a face.
    pub fn upright_turns(&self, photo: &RgbImage) -> Result<Option<u8>, String> {
        let mut best: Option<(f32, u8)> = None;
        let mut turned = photo.clone();
        for turns in 0..4_u8 {
            if turns > 0 {
                turned = image::imageops::rotate90(&turned);
            }
            if let Some(face) = self.find(&turned)?.first()
                && best.is_none_or(|(score, _)| face.score > score)
            {
                best = Some((face.score, turns));
            }
        }
        Ok(best.map(|(_, turns)| turns))
    }
}

/// The faces with every weaker one that overlaps a stronger dropped, strongest first.
fn keep_best(mut faces: Vec<Face>) -> Vec<Face> {
    faces.sort_by(|a, b| b.score.total_cmp(&a.score));
    let mut kept: Vec<Face> = Vec::new();
    for face in faces {
        if kept.iter().all(|k| overlap(&k.area, &face.area) <= OVERLAP) {
            kept.push(face);
        }
    }
    kept
}

/// The numbers scaled to length 1.
fn unit(mut numbers: Vec<f32>) -> Vec<f32> {
    let length = numbers.iter().map(|x| x * x).sum::<f32>().sqrt();
    if length > f32::EPSILON {
        numbers.iter_mut().for_each(|x| *x /= length);
    }
    numbers
}

/// How alike two descriptions are, as a cosine: 1 the same, 0 unrelated.
pub fn likeness(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

/// Puts faces into people: each face joins the first person whose average description is at
/// least [`SAME_PERSON`] alike, else starts a new one. Returns the person of each face; people
/// are numbered from 0 in the order their first face came.
pub fn group(descriptions: &[Vec<f32>]) -> Vec<usize> {
    // Each person's sum of descriptions, and that sum scaled to length 1.
    let mut sums: Vec<Vec<f32>> = Vec::new();
    let mut means: Vec<Vec<f32>> = Vec::new();
    descriptions
        .iter()
        .map(|description| {
            let found = means
                .iter()
                .enumerate()
                .map(|(i, mean)| (i, likeness(mean, description)))
                .filter(|(_, alike)| *alike >= SAME_PERSON)
                .max_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(i, _)| i);
            match found {
                Some(i) => {
                    sums[i]
                        .iter_mut()
                        .zip(description)
                        .for_each(|(s, d)| *s += d);
                    means[i] = unit(sums[i].clone());
                    i
                }
                None => {
                    sums.push(description.clone());
                    means.push(unit(description.clone()));
                    sums.len() - 1
                }
            }
        })
        .collect()
}

fn overlap(a: &[f32; 4], b: &[f32; 4]) -> f32 {
    let x = (a[0] + a[2]).min(b[0] + b[2]) - a[0].max(b[0]);
    let y = (a[1] + a[3]).min(b[1] + b[3]) - a[1].max(b[1]);
    let both = x.max(0.0) * y.max(0.0);
    both / (a[2] * a[3] + b[2] * b[3] - both).max(f32::EPSILON)
}

/// The face turned, scaled and moved so its five points fall nearest SFace's, by least squares.
pub fn align(photo: &RgbImage, points: &[[f32; 2]; 5]) -> RgbImage {
    let mean = |p: &[[f32; 2]; 5]| {
        let s = p.iter().fold([0.0, 0.0], |m, q| [m[0] + q[0], m[1] + q[1]]);
        [s[0] / 5.0, s[1] / 5.0]
    };
    let (from, to) = (mean(points), mean(&REFERENCE));
    let (mut along, mut across, mut spread) = (0.0, 0.0, 0.0);
    for (s, d) in points.iter().zip(&REFERENCE) {
        let (sx, sy) = (s[0] - from[0], s[1] - from[1]);
        let (dx, dy) = (d[0] - to[0], d[1] - to[1]);
        along += sx * dx + sy * dy;
        across += sx * dy - sy * dx;
        spread += sx * sx + sy * sy;
    }
    let spread = spread.max(f32::EPSILON);
    // The turn and scale as a + bi, and the shift.
    let (a, b) = (along / spread, across / spread);
    let shift = [
        to[0] - (a * from[0] - b * from[1]),
        to[1] - (b * from[0] + a * from[1]),
    ];
    let k = (a * a + b * b).max(f32::EPSILON);
    RgbImage::from_fn(ALIGNED, ALIGNED, |u, v| {
        let (u, v) = (u as f32 - shift[0], v as f32 - shift[1]);
        sample(photo, (a * u + b * v) / k, (a * v - b * u) / k)
    })
}

/// The colour at a point between pixels, black outside the photo.
fn sample(photo: &RgbImage, x: f32, y: f32) -> image::Rgb<u8> {
    let (width, height) = photo.dimensions();
    let at = |px: f32, py: f32| -> [f32; 3] {
        if px < 0.0 || py < 0.0 || px >= width as f32 || py >= height as f32 {
            return [0.0; 3];
        }
        let p = photo.get_pixel(px as u32, py as u32);
        [f32::from(p[0]), f32::from(p[1]), f32::from(p[2])]
    };
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (x - x0, y - y0);
    let corners = [
        at(x0, y0),
        at(x0 + 1.0, y0),
        at(x0, y0 + 1.0),
        at(x0 + 1.0, y0 + 1.0),
    ];
    let mut out = [0_u8; 3];
    for (c, value) in out.iter_mut().enumerate() {
        let top = corners[0][c] + (corners[1][c] - corners[0][c]) * fx;
        let bottom = corners[2][c] + (corners[3][c] - corners[2][c]) * fx;
        *value = (top + (bottom - top) * fy).round().clamp(0.0, 255.0) as u8;
    }
    image::Rgb(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn face(score: f32, area: [f32; 4]) -> Face {
        Face {
            score,
            area,
            points: [[0.0; 2]; 5],
        }
    }

    #[test]
    fn of_overlapping_boxes_only_the_strongest_stays() {
        let kept = keep_best(vec![
            face(0.7, [10.0, 10.0, 100.0, 100.0]),
            face(0.9, [12.0, 12.0, 100.0, 100.0]),
            face(0.8, [300.0, 10.0, 100.0, 100.0]),
        ]);
        let scores: Vec<f32> = kept.iter().map(|f| f.score).collect();
        assert_eq!(scores, [0.9, 0.8]);
    }

    #[test]
    fn alike_descriptions_make_one_person_and_others_their_own() {
        let a = unit(vec![1.0, 0.0, 0.0]);
        let a2 = unit(vec![0.9, 0.2, 0.0]);
        let b = unit(vec![0.0, 1.0, 0.0]);
        let c = unit(vec![0.0, 0.1, 1.0]);
        assert_eq!(group(&[a, b.clone(), a2, c, b]), [0, 1, 0, 2, 1]);
    }

    #[test]
    fn aligning_puts_the_five_points_on_the_reference() {
        // A photo whose points are the reference turned a quarter, doubled and moved: a bright
        // dot at the first point must come out at the first reference point.
        let turn = |p: [f32; 2]| [300.0 - 2.0 * p[1], 50.0 + 2.0 * p[0]];
        let points = REFERENCE.map(turn);
        let mut photo = RgbImage::new(400, 400);
        let [x, y] = points[0];
        for dx in -2..=2 {
            for dy in -2..=2 {
                photo.put_pixel(
                    (x as i32 + dx) as u32,
                    (y as i32 + dy) as u32,
                    image::Rgb([255; 3]),
                );
            }
        }
        let aligned = align(&photo, &points);
        let [rx, ry] = REFERENCE[0];
        assert!(aligned.get_pixel(rx.round() as u32, ry.round() as u32)[0] > 200);
        assert_eq!(aligned.get_pixel(100, 10)[0], 0);
    }

    #[test]
    fn the_model_list_names_the_opencv_zoo_files_with_their_hashes() {
        for m in &MODELS {
            assert!(
                m.address
                    .starts_with("https://github.com/opencv/opencv_zoo/")
            );
            assert_eq!(m.sha256.len(), 64);
        }
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    /// Runs the models on photos named by `MEDLEY_FACE_PHOTOS` (same person first two, another
    /// third), with the models in their folder.
    #[test]
    #[ignore = "needs the face models and portraits; start it by hand"]
    fn the_models_tell_one_person_from_another() -> Result<(), String> {
        let folder = model_folder().ok_or("no data folder")?;
        let models = Models::load(&folder)?;
        let list = std::env::var("MEDLEY_FACE_PHOTOS").map_err(|e| e.to_string())?;
        let mut described = Vec::new();
        for path in list.split(':') {
            let photo = image::open(path).map_err(|e| e.to_string())?.to_rgb8();
            let faces = models.find(&photo)?;
            assert_eq!(faces.len(), 1, "{path}");
            described.push(models.describe(&photo, &faces[0])?);
            let turned = image::imageops::rotate270(&photo);
            assert_eq!(
                models.upright_turns(&turned)?,
                Some(1),
                "{path} turned left"
            );
        }
        assert!(likeness(&described[0], &described[1]) >= SAME_PERSON);
        assert!(likeness(&described[0], &described[2]) < SAME_PERSON);
        Ok(())
    }
}
