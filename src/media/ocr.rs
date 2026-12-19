//! Text in photos and scans, read on the computer: PaddleOCR's PP-OCRv6 small finds the lines,
//! its recogniser reads English, German, French, Italian, Spanish and Chinese, and the eslav
//! PP-OCRv5 recogniser reads Cyrillic lines the first reads poorly. This is the one file that
//! knows the models; the rest of Medley sees lines of text with where they are.
//!
//! The models, under the Apache License 2.0, are files in `$XDG_DATA_HOME/medley/models`,
//! fetched on a click from PaddlePaddle's repositories at fixed commits (see [`MODELS`]) and
//! checked by SHA-256 each time they load, so a changed file never runs.
use super::models::{ModelFile, model_folder, sha256_hex};
use image::{RgbImage, imageops::FilterType};
use rten::Model;
use rten_tensor::NdTensor;
use rten_tensor::prelude::*;
use std::path::Path;

/// The line finder, the recogniser and its alphabet, and the Cyrillic recogniser and its
/// alphabet.
pub const MODELS: [ModelFile; 5] = [
    ModelFile {
        name: "PP-OCRv6 small line finder",
        file: "ppocr-v6-small-det.onnx",
        address: "https://huggingface.co/PaddlePaddle/PP-OCRv6_small_det_onnx/resolve/28fe5895c24fd108c19eb3e8479f4ab385fbfc62/inference.onnx",
        size: 9_880_512,
        sha256: "d73e0058b7a8086bbd57f3d10b8bcd4ff95363f67e06e2762b5e814fe9c9410e",
    },
    ModelFile {
        name: "PP-OCRv6 small reader",
        file: "ppocr-v6-small-rec.onnx",
        address: "https://huggingface.co/PaddlePaddle/PP-OCRv6_small_rec_onnx/resolve/b8f84f0b80c529de40b4fbb3544b84fa7233a513/inference.onnx",
        size: 21_159_378,
        sha256: "5435fd747c9e0efe15a96d0b378d5bd157e9492ed8fd80edf08f30d02fa24634",
    },
    ModelFile {
        name: "PP-OCRv6 small alphabet",
        file: "ppocr-v6-small-rec.yml",
        address: "https://huggingface.co/PaddlePaddle/PP-OCRv6_small_rec_onnx/resolve/b8f84f0b80c529de40b4fbb3544b84fa7233a513/inference.yml",
        size: 150_579,
        sha256: "ab078671bb49f06228eadccd34f1bb501e157f7a047095ffb943ba81512c77d1",
    },
    ModelFile {
        name: "PP-OCRv5 Cyrillic reader",
        file: "ppocr-v5-eslav-rec.onnx",
        address: "https://huggingface.co/PaddlePaddle/eslav_PP-OCRv5_mobile_rec_onnx/resolve/9a32171fc5718746875e1a261818884517975013/inference.onnx",
        size: 7_887_627,
        sha256: "b3018ef2b09a0250b6e0c8e871c927098363e5fd4df890cc68e8358eb0aaf1bd",
    },
    ModelFile {
        name: "PP-OCRv5 Cyrillic alphabet",
        file: "ppocr-v5-eslav-rec.yml",
        address: "https://huggingface.co/PaddlePaddle/eslav_PP-OCRv5_mobile_rec_onnx/resolve/9a32171fc5718746875e1a261818884517975013/inference.yml",
        size: 4_538,
        sha256: "025039bac23eb4a308efcefa4d58eab3af440767815c6ba6938468bf6353ee5a",
    },
];

/// The longest side the line finder sees; it wants sides in steps of 32.
const DETECT_SIDE: u32 = 1280;
/// The line finder's ImageNet colour settings, for blue, green and red.
const MEAN: [f32; 3] = [0.485, 0.456, 0.406];
const STD: [f32; 3] = [0.229, 0.224, 0.225];
/// PaddleOCR's DB post-processing: a pixel belongs to text above `TEXT`; a line is kept when the
/// mean over its box is above `BOX`; it grows by `UNCLIP`.
const TEXT: f32 = 0.3;
const BOX: f32 = 0.6;
const UNCLIP: f32 = 1.5;
/// The most lines read in one photo, as PaddleOCR caps them.
const MOST_LINES: usize = 1000;
/// A line read less surely than this is no text, as PaddleOCR drops it.
const SURE: f32 = 0.5;
/// The recogniser's narrowest input: shorter lines are padded to it, as PaddleOCR does.
const LINE_NARROWEST: u32 = 320;
/// The recogniser's line height and widest line.
const LINE_HEIGHT: u32 = 48;
const LINE_WIDEST: u32 = 3200;
/// How much more the Cyrillic reader must find to replace the first reader's line.
const MARGIN: f32 = 1.1;

/// The largest side a photo is read at; text this small in a larger photo is still legible.
/// The areas of the lines read are in the pixels of the photo at this size.
pub const READ_SIDE: u32 = 4000;

/// A line of text: what it says, how sure the reader is, and where it lies in the photo.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub text: String,
    pub confidence: f32,
    /// Left, top, width and height in the photo's pixels.
    pub area: [u32; 4],
    /// The row of the page it stands in, counted from the top.
    pub row: usize,
}

/// A reading's worth: its letters and digits times how sure the reader is.
fn weight(text: &str, confidence: f32) -> f32 {
    #[expect(clippy::cast_precision_loss, reason = "a count of letters")]
    let letters = text.chars().filter(|c| c.is_alphanumeric()).count() as f32;
    letters * confidence
}

/// The alphabet of a recogniser from its settings file: the `character_dict` list.
fn alphabet(yml: &str) -> Vec<String> {
    let mut letters = Vec::new();
    let mut inside = false;
    for line in yml.lines() {
        if line.trim_start().starts_with("character_dict:") {
            inside = true;
            continue;
        }
        if !inside {
            continue;
        }
        let Some(item) = line.trim_start().strip_prefix("- ") else {
            if !line.trim().is_empty() {
                break;
            }
            continue;
        };
        letters.push(yaml_scalar(item));
    }
    letters
}

/// One YAML scalar as PyYAML writes it: plain, in single quotes with `''` for a quote, or in
/// double quotes with backslash escapes.
fn yaml_scalar(item: &str) -> String {
    if let Some(inner) = item.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')) {
        return inner.replace("''", "'");
    }
    if let Some(inner) = item.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
        let mut out = String::new();
        let mut chars = inner.chars();
        while let Some(c) = chars.next() {
            if c != '\\' {
                out.push(c);
                continue;
            }
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some('r') => out.push('\r'),
                Some('0') => out.push('\0'),
                Some('a') => out.push('\u{7}'),
                Some('b') => out.push('\u{8}'),
                Some('e') => out.push('\u{1b}'),
                Some('f') => out.push('\u{c}'),
                Some('v') => out.push('\u{b}'),
                Some('_') => out.push('\u{a0}'),
                Some('N') => out.push('\u{85}'),
                Some('L') => out.push('\u{2028}'),
                Some('P') => out.push('\u{2029}'),
                Some(hex @ ('x' | 'u' | 'U')) => {
                    let digits = match hex {
                        'x' => 2,
                        'u' => 4,
                        _ => 8,
                    };
                    let code: String = chars.by_ref().take(digits).collect();
                    if let Some(c) = u32::from_str_radix(&code, 16).ok().and_then(char::from_u32) {
                        out.push(c);
                    }
                }
                Some(other) => out.push(other),
                None => {}
            }
        }
        return out;
    }
    item.trim_end().to_owned()
}

/// A recogniser with its alphabet.
struct Reader {
    model: Model,
    letters: Vec<String>,
}

impl Reader {
    /// Reads one line image; returns the text and its mean confidence.
    fn read(&self, line: &RgbImage) -> Result<(String, f32), String> {
        let (w, h) = line.dimensions();
        if w == 0 || h == 0 {
            return Ok((String::new(), 0.0));
        }
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a width of a few thousand pixels"
        )]
        let width = ((f64::from(LINE_HEIGHT) * f64::from(w) / f64::from(h)).ceil() as u32)
            .clamp(16, LINE_WIDEST);
        let scaled = image::imageops::resize(line, width, LINE_HEIGHT, FilterType::Triangle);
        // Padding reads as 0, the middle of the scale, as in PaddleOCR.
        let padded = width.max(LINE_NARROWEST);
        let plane = (padded * LINE_HEIGHT) as usize;
        let mut data = vec![0.0_f32; 3 * plane];
        for (x, y, p) in scaled.enumerate_pixels() {
            let i = (y * padded + x) as usize;
            // Blue, green and red planes, from -1 to 1.
            for (c, channel) in [2, 1, 0].into_iter().enumerate() {
                data[c * plane + i] = f32::from(p[channel]) / 127.5 - 1.0;
            }
        }
        let input = NdTensor::from_data([1, 3, LINE_HEIGHT as usize, padded as usize], data);
        let output = self
            .model
            .run_one(input.view().into(), None)
            .map_err(|e| format!("The text reader: {e}"))?;
        let output = NdTensor::<f32, 3>::try_from(output)
            .map_err(|_| "The text reader gave no numbers.".to_owned())?;
        let [_, steps, classes] = output.shape();
        // The blank, the letters and perhaps the space: anything else is the wrong alphabet.
        if classes != self.letters.len() + 1 && classes != self.letters.len() + 2 {
            return Err(
                "The text reader and its alphabet do not match; get the text models again.".into(),
            );
        }
        let mut text = String::new();
        let (mut sure, mut kept) = (0.0_f32, 0_u32);
        let mut previous = 0;
        for t in 0..steps {
            let (mut best, mut chance) = (0, f32::MIN);
            for c in 0..classes {
                let p = output[[0, t, c]];
                if p > chance {
                    (best, chance) = (c, p);
                }
            }
            // Class 0 is the blank; a class repeated in a row is one letter.
            if best != 0 && best != previous {
                let letter = match self.letters.get(best - 1) {
                    Some(letter) => letter.as_str(),
                    // A class past the alphabet is the space PaddleOCR adds.
                    None => " ",
                };
                text.push_str(letter);
                sure += chance;
                kept += 1;
            }
            previous = best;
        }
        #[expect(clippy::cast_precision_loss, reason = "a count of letters")]
        let confidence = if kept == 0 { 0.0 } else { sure / kept as f32 };
        Ok((text.trim().to_owned(), confidence))
    }
}

/// The models, loaded.
pub struct Engine {
    finder: Model,
    reader: Reader,
    cyrillic: Reader,
}

/// Whether every model file is in its folder with its size; hashes are checked when they load.
pub fn models_present() -> bool {
    model_folder().is_some_and(|folder| {
        MODELS.iter().all(|m| {
            std::fs::metadata(folder.join(m.file))
                .is_ok_and(|meta| meta.is_file() && meta.len() == m.size)
        })
    })
}

impl Engine {
    /// Loads the models from `folder`, refusing a file whose bytes are not the expected ones.
    pub fn load(folder: &Path) -> Result<Self, String> {
        let bytes = |m: &ModelFile| -> Result<Vec<u8>, String> {
            let bytes = std::fs::read(folder.join(m.file)).map_err(|_| {
                "The text models are not there yet: Download in Tools → Recognize text… gets them."
                    .to_owned()
            })?;
            if sha256_hex(&bytes) != m.sha256 {
                return Err(format!(
                    "{} is not the expected file; get the text models again.",
                    m.file
                ));
            }
            Ok(bytes)
        };
        let model = |m: &ModelFile| -> Result<Model, String> {
            Model::load(bytes(m)?).map_err(|e| format!("{}: {e}", m.name))
        };
        let letters = |m: &ModelFile| -> Result<Vec<String>, String> {
            let letters = alphabet(&String::from_utf8_lossy(&bytes(m)?));
            if letters.is_empty() {
                return Err(format!("{} lists no letters.", m.file));
            }
            Ok(letters)
        };
        Ok(Self {
            finder: model(&MODELS[0])?,
            reader: Reader {
                model: model(&MODELS[1])?,
                letters: letters(&MODELS[2])?,
            },
            cyrillic: Reader {
                model: model(&MODELS[3])?,
                letters: letters(&MODELS[4])?,
            },
        })
    }

    /// The lines of text of a photo, top to bottom and left to right; `stop` answering true
    /// ends the reading between lines.
    pub fn read(&self, photo: &RgbImage, stop: &dyn Fn() -> bool) -> Result<Vec<Line>, String> {
        let mut lines = Vec::new();
        for (area, row) in self.find(photo)?.into_iter().take(MOST_LINES) {
            if stop() {
                return Err("The reading was stopped.".into());
            }
            let [x, y, w, h] = area;
            let crop = image::imageops::crop_imm(photo, x, y, w, h).to_image();
            // Both readers read the line, and the one that finds more letters, as sure as it
            // is, wins: the first reads Cyrillic as punctuation, the second ß as B.
            let (mut text, mut confidence) = self.reader.read(&crop)?;
            let (other, sure) = self.cyrillic.read(&crop)?;
            if weight(&other, sure) > weight(&text, confidence) * MARGIN {
                (text, confidence) = (other, sure);
            }
            // A speck read as punctuation alone, or read unsurely, is no line.
            if confidence >= SURE && text.chars().any(char::is_alphanumeric) {
                lines.push(Line {
                    text,
                    confidence,
                    area,
                    row,
                });
            }
        }
        Ok(lines)
    }

    /// Where the lines of text are, as areas of the photo in reading order with their rows.
    fn find(&self, photo: &RgbImage) -> Result<Vec<([u32; 4], usize)>, String> {
        let (pw, ph) = photo.dimensions();
        if pw < 8 || ph < 8 {
            return Ok(Vec::new());
        }
        let scale = f64::from(DETECT_SIDE) / f64::from(pw.max(ph));
        let scale = scale.min(1.0);
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "sides below 4,000 pixels"
        )]
        let side = |v: u32| (((f64::from(v) * scale) / 32.0).round().max(1.0) as u32) * 32;
        let (w, h) = (side(pw), side(ph));
        let small = image::imageops::resize(photo, w, h, FilterType::Triangle);
        let plane = (w * h) as usize;
        let mut data = vec![0.0_f32; 3 * plane];
        for (x, y, p) in small.enumerate_pixels() {
            let i = (y * w + x) as usize;
            for (c, channel) in [2, 1, 0].into_iter().enumerate() {
                data[c * plane + i] = (f32::from(p[channel]) / 255.0 - MEAN[c]) / STD[c];
            }
        }
        let input = NdTensor::from_data([1, 3, h as usize, w as usize], data);
        let output = self
            .finder
            .run_one(input.view().into(), None)
            .map_err(|e| format!("The line finder: {e}"))?;
        let map = NdTensor::<f32, 4>::try_from(output)
            .map_err(|_| "The line finder gave no numbers.".to_owned())?;
        let [_, _, mh, mw] = map.shape();
        let probability: Vec<f32> = map.iter().copied().collect();
        #[expect(clippy::cast_precision_loss, reason = "map sides")]
        let to_photo = (f64::from(pw) / mw as f64, f64::from(ph) / mh as f64);
        let mut areas: Vec<[u32; 4]> = regions(&probability, mw, mh)
            .into_iter()
            .filter(|region| region.score() >= BOX)
            .filter_map(|region| region.area(to_photo, (pw, ph)))
            .collect();
        Ok(order(&mut areas))
    }
}

/// A connected run of text pixels of the probability map.
struct Region {
    left: usize,
    top: usize,
    right: usize,
    bottom: usize,
    sum: f32,
    pixels: usize,
}

impl Region {
    /// The mean probability over the region's own pixels: a tilted line's upright box would
    /// hold mostly background and fall below the score of a level one.
    fn score(&self) -> f32 {
        #[expect(clippy::cast_precision_loss, reason = "pixel counts")]
        let mean = self.sum / self.pixels.max(1) as f32;
        mean
    }

    /// The region grown as DB post-processing grows it and scaled to the photo; none when it is
    /// too small to hold a letter.
    fn area(&self, scale: (f64, f64), photo: (u32, u32)) -> Option<[u32; 4]> {
        let (w, h) = (self.right - self.left + 1, self.bottom - self.top + 1);
        if h < 3 || w < 3 {
            return None;
        }
        #[expect(clippy::cast_precision_loss, reason = "pixel counts")]
        let (wf, hf) = (w as f64, h as f64);
        let grow = wf * hf * f64::from(UNCLIP) / (2.0 * (wf + hf));
        #[expect(clippy::cast_precision_loss, reason = "pixel counts")]
        let (left, top) = (self.left as f64 - grow, self.top as f64 - grow);
        let (right, bottom) = (left + wf + 2.0 * grow, top + hf + 2.0 * grow);
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "clamped to the photo"
        )]
        let clamp = |v: f64, max: u32| (v.max(0.0) as u32).min(max);
        let (x0, y0) = (
            clamp(left * scale.0, photo.0),
            clamp(top * scale.1, photo.1),
        );
        let (x1, y1) = (
            clamp(right * scale.0, photo.0),
            clamp(bottom * scale.1, photo.1),
        );
        (x1 > x0 + 2 && y1 > y0 + 2).then_some([x0, y0, x1 - x0, y1 - y0])
    }
}

/// The connected regions of text pixels, with four neighbours.
fn regions(probability: &[f32], width: usize, height: usize) -> Vec<Region> {
    let mut seen = vec![false; probability.len()];
    let mut found = Vec::new();
    let mut stack = Vec::new();
    for start in 0..probability.len() {
        if seen[start] || probability[start] <= TEXT {
            continue;
        }
        let mut region = Region {
            left: usize::MAX,
            top: usize::MAX,
            right: 0,
            bottom: 0,
            sum: 0.0,
            pixels: 0,
        };
        seen[start] = true;
        stack.push(start);
        while let Some(at) = stack.pop() {
            let (x, y) = (at % width, at / width);
            region.left = region.left.min(x);
            region.right = region.right.max(x);
            region.top = region.top.min(y);
            region.bottom = region.bottom.max(y);
            region.sum += probability[at];
            region.pixels += 1;
            let mut visit = |next: usize| {
                if !seen[next] && probability[next] > TEXT {
                    seen[next] = true;
                    stack.push(next);
                }
            };
            if x > 0 {
                visit(at - 1);
            }
            if x + 1 < width {
                visit(at + 1);
            }
            if y > 0 {
                visit(at - width);
            }
            if y + 1 < height {
                visit(at + width);
            }
        }
        found.push(region);
    }
    found
}

/// Puts areas in reading order with their rows: rows top to bottom, and within a row left to
/// right; an area joins a row when its middle lies within the row's first area and that one's
/// middle within it.
fn order(areas: &mut [[u32; 4]]) -> Vec<([u32; 4], usize)> {
    let mut rows = Vec::with_capacity(areas.len());
    areas.sort_by_key(|a| (a[1], a[0]));
    let mut i = 0;
    while i < areas.len() {
        let middle = |a: &[u32; 4]| a[1] + a[3] / 2;
        let first = areas[i];
        let mut end = i + 1;
        while end < areas.len()
            && middle(&areas[end]) < first[1] + first[3]
            && middle(&first) >= areas[end][1]
        {
            end += 1;
        }
        areas[i..end].sort_by_key(|a| a[0]);
        let row = rows
            .last()
            .map_or(0, |(_, row): &([u32; 4], usize)| row + 1);
        rows.extend(areas[i..end].iter().map(|area| (*area, row)));
        i = end;
    }
    rows
}

/// The lines as text: lines of one row joined by a space, rows by line breaks.
pub fn text_of(lines: &[Line]) -> String {
    let mut text = String::new();
    let mut previous: Option<usize> = None;
    for line in lines {
        match previous {
            Some(row) if row == line.row => text.push(' '),
            Some(_) => text.push('\n'),
            None => {}
        }
        text.push_str(&line.text);
        previous = Some(line.row);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_alphabet_reads_every_kind_of_yaml_item() {
        let yml = "PostProcess:\n  name: CTCLabelDecode\n  character_dict:\n  - '!'\n  - '\"'\n  - ''''\n  - $\n  - \"\\u3000\"\n  - ж\nOther: 1\n";
        assert_eq!(alphabet(yml), ["!", "\"", "'", "$", "\u{3000}", "ж"]);
    }

    #[test]
    fn regions_grow_and_lines_read_in_order() {
        // Two blobs of text on a 40 × 20 map, the right one first in memory order.
        let (w, h) = (40, 20);
        let mut map = vec![0.0_f32; w * h];
        for y in 5..9 {
            for x in 22..36 {
                map[y * w + x] = 0.9;
            }
            for x in 2..16 {
                map[y * w + x] = 0.9;
            }
        }
        map[w * 15 + 3] = 0.35; // one faint pixel: too small and too faint
        let found = regions(&map, w, h);
        assert_eq!(found.len(), 3);
        let mut areas: Vec<[u32; 4]> = found
            .iter()
            .filter(|r| r.score() >= BOX)
            .filter_map(|r| r.area((1.0, 1.0), (40, 20)))
            .collect();
        let rows = order(&mut areas);
        assert_eq!(rows.len(), 2);
        assert!(
            rows[0].0[0] < rows[1].0[0],
            "left first in one row: {rows:?}"
        );
        assert_eq!((rows[0].1, rows[1].1), (0, 0), "one row");
        assert!(rows[0].0[2] > 14, "grown beyond the blob: {rows:?}");
        let line = |text: &str, row| Line {
            text: text.into(),
            confidence: 1.0,
            area: [0, 0, 1, 1],
            row,
        };
        let lines = [line("Hello", 0), line("world", 0), line("Next", 1)];
        assert_eq!(text_of(&lines), "Hello world\nNext");
    }

    #[test]
    #[ignore = "needs the text models; start it by hand"]
    fn the_models_read_a_line_of_text() -> Result<(), Box<dyn std::error::Error>> {
        let folder = model_folder().ok_or("no model folder")?;
        let engine = Engine::load(&folder)?;
        let photo = std::env::var("MEDLEY_TEXT_PHOTO")?;
        let photo = image::open(photo)?.to_rgb8();
        let lines = engine.read(&photo, &|| false)?;
        let text = text_of(&lines);
        for line in &lines {
            println!(
                "{:?} {} {:?} row {}",
                line.text, line.confidence, line.area, line.row
            );
        }
        println!("{text}");
        assert!(!text.is_empty());
        Ok(())
    }
}
