//! DICOM files, as hospitals keep scans and X-rays, shown as an ordinary picture: a frame of it,
//! the first unless another is asked for, its grey levels set by the window asked for or the one
//! the file names (else by its own darkest and lightest values), MONOCHROME1 shown light on dark as it is meant. Pixel data stored as it is, packed
//! with DICOM's RLE, or as a baseline JPEG is read; other compressions are named and refused.
//! Medley is not a medical device: this is a viewer and an organizer, never for diagnosis.
//! Every length a file states is checked against the bytes there, and the memory the picture
//! needs against the limit.
#[cfg(feature = "medical")]
pub mod anonymous;
#[cfg(feature = "medical")]
pub mod disc;
#[cfg(feature = "medical")]
pub mod gauge;
#[cfg(feature = "medical")]
pub mod place;
pub mod tags;

use super::contrast::{Contrast, Greys, Units, Window};
use image::{DynamicImage, GrayImage, RgbImage};
use std::time::Duration;

/// File name extensions of DICOM files, in lowercase.
pub const EXTENSIONS: &[&str] = &["dcm", "dicom"];

/// How much of a file is read for its facts: everything before the pixels, in practice.
pub const FACTS: u64 = 1024 * 1024;

/// Whether the bytes are a DICOM file: a 128-byte preamble, then "DICM".
pub fn is_dicom(bytes: &[u8]) -> bool {
    bytes.get(128..132) == Some(b"DICM")
}

/// The width and height the file's header gives.
pub fn size(bytes: &[u8]) -> Option<(u32, u32)> {
    let header = Header::read(bytes).ok()?;
    Some((u32::from(header.columns?), u32::from(header.rows?)))
}

/// The facts a list shows of a DICOM file, as a camera's: when the study was made, by what
/// machine, and its description.
pub fn exif(bytes: &[u8]) -> Option<super::exif::Exif> {
    fn digits(text: &str, from: usize, to: usize) -> Option<&str> {
        text.get(from..to)
            .filter(|part| part.bytes().all(|b| b.is_ascii_digit()))
    }
    let header = Header::read(bytes).ok()?;
    let date = header
        .text(STUDY_DATE)
        .or_else(|| header.text(CONTENT_DATE))
        .unwrap_or_default();
    let time = header
        .text(STUDY_TIME)
        .or_else(|| header.text(CONTENT_TIME))
        .unwrap_or_default();
    let taken = match (
        digits(&date, 0, 4),
        digits(&date, 4, 6),
        digits(&date, 6, 8),
    ) {
        (Some(year), Some(month), Some(day)) => {
            let part = |from| digits(&time, from, from + 2).unwrap_or("00");
            Some(format!(
                "{year}:{month}:{day} {}:{}:{}",
                part(0),
                part(2),
                part(4)
            ))
        }
        _ => None,
    };
    Some(super::exif::Exif {
        taken,
        make: header.text(MANUFACTURER),
        model: header.text(MODEL),
        description: header.text(STUDY_DESCRIPTION),
        ..super::exif::Exif::default()
    })
}

/// What Properties shows of a DICOM file: the patient, the study and the picture's coding. The
/// patient's name stays on this computer, as every fact Properties shows does.
pub fn details(bytes: &[u8]) -> Vec<(String, String)> {
    let Ok(header) = Header::read(bytes) else {
        return Vec::new();
    };
    let mut lines = Vec::new();
    for (label, tag) in [
        ("Patient", PATIENT),
        ("Patient ID", PATIENT_ID),
        ("Born", BIRTH_DATE),
        ("Sex", SEX),
        ("Modality", MODALITY),
        ("Body part", BODY_PART),
        ("Study", STUDY_DESCRIPTION),
        ("Series", SERIES_DESCRIPTION),
        ("Institution", INSTITUTION),
        ("Frames", FRAMES),
    ] {
        if let Some(value) = header.text(tag) {
            // A person's name keeps its parts apart with carets.
            lines.push((label.to_owned(), value.replace('^', " ").trim().to_owned()));
        }
    }
    if let (Some(centre), Some(width)) = (header.number(WINDOW_CENTRE), header.number(WINDOW_WIDTH))
    {
        lines.push(("Window".into(), format!("{centre} / {width}")));
    }
    lines.push(("Coding".into(), header.syntax.name().into()));
    lines
}

/// How many frames the file says it holds, as far as the bytes read hold them.
pub fn frames(bytes: &[u8]) -> usize {
    Header::read(bytes).map_or(1, |header| held_frames(&header))
}

/// How many frames the file says it holds.
fn said_frames(header: &Header<'_>) -> usize {
    header
        .number(FRAMES)
        .filter(|frames| *frames >= 1.0)
        .map_or(1, |frames| {
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "at least 1, at most a million"
            )]
            let frames = frames.min(1e6) as usize;
            frames
        })
}

/// Those of them that are there.
fn held_frames(header: &Header<'_>) -> usize {
    let said = said_frames(header);
    let Some(pixels) = header.pixels.as_ref() else {
        return 1;
    };
    let held = match header.syntax {
        Syntax::Native { .. } => {
            let area =
                usize::from(header.rows.unwrap_or(0)) * usize::from(header.columns.unwrap_or(0));
            let samples = usize::from(header.number_u16(SAMPLES).unwrap_or(1));
            let bits = usize::from(header.number_u16(BITS_ALLOCATED).unwrap_or(8));
            let frame = area * samples * bits / 8;
            pixels.data.len().checked_div(frame).unwrap_or(1)
        }
        Syntax::Rle => fragments(pixels).take(said).count(),
        // A JPEG frame ends with its end marker.
        Syntax::Jpeg => fragments(pixels)
            .filter(|piece| {
                piece
                    .strip_suffix(&[0])
                    .unwrap_or(piece)
                    .ends_with(&[0xFF, 0xD9])
            })
            .take(said)
            .count(),
        Syntax::Other(_) => 1,
    };
    said.min(held).max(1)
}

/// The first frame of a DICOM file as a picture, at most `side` pixels each way and `memory`
/// bytes while decoding.
pub fn decode(bytes: &[u8], side: u32, memory: u64) -> Result<DynamicImage, String> {
    decode_frame(bytes, 0, (side, memory), &Contrast::File).map(|(picture, _)| picture)
}

/// How long the file has each of its frames show, where it says.
pub fn pace(bytes: &[u8]) -> Option<Duration> {
    let header = Header::read(bytes).ok()?;
    let positive = |tag| header.number(tag).filter(|number| *number > 0.0);
    // Each frame's own time after the one before it, the mean of them.
    let mean = || {
        let times = text(header.values.value(FRAME_TIMES)?);
        let times: Vec<f64> = times
            .split('\\')
            .filter_map(|time| time.trim().parse().ok())
            .filter(|time: &f64| time.is_finite() && *time > 0.0)
            .collect();
        #[expect(clippy::cast_precision_loss, reason = "a count of frames")]
        let count = times.len() as f64;
        (count > 0.0).then(|| times.iter().sum::<f64>() / count)
    };
    let seconds = positive(FRAME_TIME)
        .or_else(mean)
        .map(|milliseconds| milliseconds / 1000.0)
        .or_else(|| {
            [CINE_RATE, SHOWN_RATE]
                .into_iter()
                .find_map(positive)
                .map(|rate| 1.0 / rate)
        })?;
    Duration::try_from_secs_f64(seconds).ok()
}

/// Frame `number` of a DICOM file, from 0, as a picture of at most `side` pixels each way made
/// within `memory` bytes; a grey one in the window `contrast` asks for, with what that came to.
pub fn decode_frame(
    bytes: &[u8],
    number: usize,
    (side, memory): (u32, u64),
    contrast: &Contrast,
) -> Result<(DynamicImage, Option<Greys>), String> {
    let header = Header::read(bytes)?;
    let (rows, columns) = header
        .rows
        .zip(header.columns)
        .ok_or("The DICOM file names no picture size.")?;
    let (width, height) = (u32::from(columns), u32::from(rows));
    if width == 0 || height == 0 || width > side || height > side {
        return Err(format!(
            "The picture is {width} × {height} pixels; Medley shows up to {side}."
        ));
    }
    let pixels = header
        .pixels
        .as_ref()
        .ok_or("The DICOM file holds no picture.")?;
    let samples = usize::from(header.number_u16(SAMPLES).unwrap_or(1));
    let bits = usize::from(header.number_u16(BITS_ALLOCATED).unwrap_or(8));
    let photometric = header
        .text(PHOTOMETRIC)
        .unwrap_or_else(|| "MONOCHROME2".into());
    if !matches!(samples, 1 | 3) || !matches!(bits, 8 | 16) || (samples == 3 && bits != 8) {
        return Err(format!(
            "Medley does not read DICOM pictures of {samples} samples of {bits} bits."
        ));
    }
    // Colour kept in ways Medley does not turn back into RGB is named, not shown wrong.
    let native = !matches!(header.syntax, Syntax::Jpeg);
    if photometric == "PALETTE COLOR"
        || (native && samples == 3 && !matches!(photometric.as_str(), "RGB" | "YBR_FULL"))
    {
        return Err(format!(
            "Medley does not read DICOM colour kept as {photometric}."
        ));
    }
    let area = usize::from(rows) * usize::from(columns);
    let frame = area * samples * bits / 8;
    // The frame as stored, and the picture made: grey, or colour twice where it is turned.
    let made = if samples == 3 { 6 } else { 1 };
    if (frame as u64).saturating_add(area as u64 * made) > memory {
        return Err("The picture needs more memory than Medley gives one photo.".into());
    }
    if header.syntax == Syntax::Jpeg {
        // Read as a JPEG and nothing else, so a piece can never lead back here.
        let jpeg = jpeg_frame(pixels, number)?;
        let mut picture = super::picture::decode_as(&jpeg, image::ImageFormat::Jpeg, side, memory)?;
        if photometric == "MONOCHROME1" {
            picture.invert();
        }
        return Ok((picture, None));
    }
    let (stored, planar) = stored_frame(&header, pixels, number, (area, samples, bits))?;
    if samples == 3 {
        let colour = |i: usize, c: usize| {
            if planar {
                stored[c * area + i]
            } else {
                stored[i * 3 + c]
            }
        };
        let ybr = photometric == "YBR_FULL";
        let rgb: Vec<u8> = (0..area)
            .flat_map(|i| {
                let (a, b, c) = (colour(i, 0), colour(i, 1), colour(i, 2));
                if ybr { from_ybr(a, b, c) } else { [a, b, c] }
            })
            .collect();
        return RgbImage::from_raw(width, height, rgb)
            .map(|picture| (picture.into(), None))
            .ok_or_else(|| "The DICOM picture could not be made.".to_owned());
    }
    let meant = header.meant(number);
    let (picture, greys) = grey(
        &values(&stored, &header, bits, meant.rescale),
        &header,
        &meant,
        (width, height),
        contrast,
        photometric == "MONOCHROME1",
    )?;
    Ok((picture, Some(greys)))
}

/// What the file says of the values of one frame.
struct Meant {
    /// The slope and the intercept that make a stored value the one meant.
    rescale: (f64, f64),
    window: Option<Window>,
    curve: Curve,
    units: Units,
}

/// How the values of a window go from black to white.
#[derive(Clone, Copy)]
enum Curve {
    /// In a line, as DICOM counts it: from half a value below the centre.
    Linear,
    /// In a line around the centre itself.
    Exact,
    /// In an S around it, which reaches beyond the window.
    Sigmoid,
}

impl Elements<'_> {
    /// The window these elements name, the first of several.
    fn window(&self) -> Option<Window> {
        Some(Window {
            centre: self.number(WINDOW_CENTRE)?,
            width: self.number(WINDOW_WIDTH).filter(|width| *width > 0.0)?,
        })
    }

    fn curve(&self) -> Curve {
        match self.text(WINDOW_CURVE).as_deref() {
            Some("SIGMOID") => Curve::Sigmoid,
            Some("LINEAR_EXACT") => Curve::Exact,
            _ => Curve::Linear,
        }
    }
}

#[cfg(not(feature = "medical"))]
impl Header<'_> {
    /// What the file says of the values of every frame.
    fn meant(&self, _frame: usize) -> Meant {
        Meant {
            rescale: self.values.rescale(),
            window: self.values.window(),
            curve: self.values.curve(),
            units: Units::Other,
        }
    }
}

/// Frame `number` as its values are stored, `area` pixels of so many samples of so many bits,
/// and whether each sample's values lie in a plane of their own; not of a JPEG.
fn stored_frame(
    header: &Header<'_>,
    pixels: &Pixels<'_>,
    number: usize,
    (area, samples, bits): (usize, usize, usize),
) -> Result<(Vec<u8>, bool), String> {
    let frame = area * samples * bits / 8;
    let (mut stored, planar) = match header.syntax {
        Syntax::Native { .. } => {
            let start = number.checked_mul(frame).ok_or(SHORT)?;
            (
                pixels
                    .data
                    .get(start..start.checked_add(frame).ok_or(SHORT)?)
                    .ok_or("The DICOM file's picture is short.")?
                    .to_vec(),
                header.number_u16(PLANAR).unwrap_or(0) == 1,
            )
        }
        Syntax::Rle => {
            let piece = fragments(pixels)
                .nth(number)
                .ok_or("The DICOM file has no such frame.")?;
            (rle(piece, area, samples, bits)?, true)
        }
        Syntax::Jpeg | Syntax::Other(_) => {
            return Err(format!(
                "The DICOM file is packed in a way Medley does not read ({}).",
                header.syntax.name()
            ));
        }
    };
    // Bytes kept as 16-bit words in a big-endian file come in swapped pairs.
    if !header.little && bits == 8 && pixels.words {
        for pair in stored.as_chunks_mut::<2>().0 {
            pair.swap(0, 1);
        }
    }
    Ok((stored, planar))
}

/// A grey picture of the values, in the window `contrast` asks for, else the file's own, else
/// from the darkest to the lightest; `inverted` light on dark.
fn grey(
    value: &dyn Fn(usize) -> f64,
    header: &Header<'_>,
    meant: &Meant,
    (width, height): (u32, u32),
    contrast: &Contrast,
    inverted: bool,
) -> Result<(DynamicImage, Greys), String> {
    let area = width as usize * height as usize;
    let range = (0..area)
        .map(value)
        .filter(|value| value.is_finite())
        .fold((f64::MAX, f64::MIN), |(low, high), v| {
            (low.min(v), high.max(v))
        });
    let range = if range.0 <= range.1 {
        range
    } else {
        (0.0, 0.0)
    };
    let series = header.series();
    let asked = contrast.window(meant.units, &series, range);
    let named = asked.is_none() && meant.window.is_some();
    let (window, curve) = match (asked, meant.window) {
        (Some(window), _) => (window, Curve::Exact),
        // The line DICOM counts by whole values has no meaning within less than one of them.
        (None, Some(window)) if window.width < 1.0 && matches!(meant.curve, Curve::Linear) => {
            (window, Curve::Exact)
        }
        (None, Some(window)) => (window, meant.curve),
        (None, None) => (Window::over(range), Curve::Exact),
    };
    let Window {
        centre,
        width: wide,
    } = window;
    let share = |value: f64| match curve {
        // One value wide, there is no line, only black up to the centre and white from it.
        Curve::Linear if value <= centre - 0.5 - (wide - 1.0) / 2.0 => 0.0,
        Curve::Linear if value > centre - 0.5 + (wide - 1.0) / 2.0 => 1.0,
        Curve::Linear => (value - (centre - 0.5)) / (wide - 1.0) + 0.5,
        Curve::Exact => (value - centre) / wide.max(f64::MIN_POSITIVE) + 0.5,
        Curve::Sigmoid => 1.0 / (1.0 + (-4.0 * (value - centre) / wide).exp()),
    };
    let grey: Vec<u8> = (0..area)
        .map(|i| {
            let share = share(value(i)).clamp(0.0, 1.0);
            let level = if inverted { 1.0 - share } else { share };
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "0 to 255"
            )]
            let byte = (level * 255.0).round() as u8;
            byte
        })
        .collect();
    let picture = GrayImage::from_raw(width, height, grey)
        .ok_or_else(|| "The DICOM picture could not be made.".to_owned())?;
    let greys = Greys {
        window,
        range,
        units: meant.units,
        series,
        named,
    };
    Ok((picture.into(), greys))
}

/// Each pixel's value as the file means it, by its number: its stored bits, signed where it
/// says, times the slope plus the intercept of `rescale`.
fn values<'a>(
    stored: &'a [u8],
    header: &Header<'_>,
    bits: usize,
    (slope, intercept): (f64, f64),
) -> impl Fn(usize) -> f64 + 'a {
    let kept = u32::from(header.number_u16(BITS_STORED).unwrap_or(16).clamp(1, 16))
        .min(u32::try_from(bits).unwrap_or(16));
    // The highest bit used says how far up the stored bits lie: old files keep 12 of them at
    // the top of 16.
    let up = header
        .number_u16(HIGH_BIT)
        .map(u32::from)
        .filter(|&high| (high as usize) < bits)
        .map_or(0, |high| (high + 1).saturating_sub(kept));
    let signed = header.number_u16(PIXEL_SIGN) == Some(1);
    let little = header.little;
    move |i| {
        let raw = if bits == 8 {
            u32::from(stored[i])
        } else {
            let pair = [stored[i * 2], stored[i * 2 + 1]];
            u32::from(if little {
                u16::from_le_bytes(pair)
            } else {
                u16::from_be_bytes(pair)
            })
        };
        let value = (raw >> up) & ((1_u32 << kept) - 1);
        let value = if signed && value >> (kept - 1) & 1 == 1 {
            f64::from(value) - f64::from(1_u32 << kept)
        } else {
            f64::from(value)
        };
        value * slope + intercept
    }
}

/// A pixel of YCbCr as DICOM's YBR_FULL keeps it, in RGB.
fn from_ybr(y: u8, cb: u8, cr: u8) -> [u8; 3] {
    let (y, cb, cr) = (f64::from(y), f64::from(cb) - 128.0, f64::from(cr) - 128.0);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped to 0 to 255"
    )]
    let byte = |v: f64| v.round().clamp(0.0, 255.0) as u8;
    [
        byte(y + 1.402 * cr),
        byte(y - 0.344_136 * cb - 0.714_136 * cr),
        byte(y + 1.772 * cb),
    ]
}

/// The first frame of RLE data, its segments put back into the stored layout: for each sample,
/// its most significant bytes, then the rest; planes of each sample one after another.
fn rle(fragment: &[u8], area: usize, samples: usize, bits: usize) -> Result<Vec<u8>, String> {
    let bad = || "The DICOM file's RLE picture is broken.".to_owned();
    let word = |at: usize| -> Option<usize> {
        usize::try_from(u32::from_le_bytes(
            fragment.get(at..at + 4)?.try_into().ok()?,
        ))
        .ok()
    };
    let count = word(0).ok_or_else(bad)?;
    let bytes = bits / 8;
    if count != samples * bytes || count > 15 {
        return Err(bad());
    }
    let mut segments = Vec::with_capacity(count);
    for index in 0..count {
        let start = word(4 + index * 4).ok_or_else(bad)?;
        let end = if index + 1 < count {
            word(8 + index * 4).ok_or_else(bad)?
        } else {
            fragment.len()
        };
        let mut plane = Vec::with_capacity(area);
        super::packbits::unpack(fragment.get(start..end).ok_or_else(bad)?, area, &mut plane)
            .ok_or_else(bad)?;
        segments.push(plane);
    }
    // Back to the stored layout: a 16-bit sample's bytes little-endian, as the header is read.
    let mut stored = vec![0_u8; area * samples * bytes];
    for sample in 0..samples {
        for byte in 0..bytes {
            let plane = &segments[sample * bytes + byte];
            for (i, value) in plane.iter().enumerate() {
                // Segments come most significant first; the stored layout is little-endian.
                let at = (sample * area + i) * bytes + (bytes - 1 - byte);
                stored[at] = *value;
            }
        }
    }
    Ok(stored)
}

/// The pieces of encapsulated pixel data after its offset table, as far as the file holds
/// them; a piece cut by the end of what was read ends them.
struct Fragments<'a> {
    reader: Reader<'a>,
    count: usize,
}

impl<'a> Iterator for Fragments<'a> {
    type Item = &'a [u8];
    fn next(&mut self) -> Option<&'a [u8]> {
        loop {
            if self.reader.tag()? != ITEM {
                return None;
            }
            let length = usize::try_from(self.reader.u32()?).ok()?;
            let item = self.reader.take(length)?;
            self.count += 1;
            if self.count > MOST_ITEMS {
                return None;
            }
            // The first item is the offset table, often empty.
            if self.count > 1 {
                return Some(item);
            }
        }
    }
}

fn fragments<'a>(pixels: &Pixels<'a>) -> Fragments<'a> {
    Fragments {
        reader: Reader {
            data: pixels.data,
            at: 0,
            little: true,
        },
        count: 0,
    }
}

/// JPEG frame `number`: the pieces of each frame joined until one ends its picture.
fn jpeg_frame(pixels: &Pixels<'_>, number: usize) -> Result<Vec<u8>, String> {
    let mut jpeg = Vec::new();
    let mut frame = 0;
    for piece in fragments(pixels) {
        if frame == number {
            jpeg.extend_from_slice(piece);
        }
        // A piece may end with a padding zero after the end marker.
        if piece
            .strip_suffix(&[0])
            .unwrap_or(piece)
            .ends_with(&[0xFF, 0xD9])
        {
            if frame == number {
                break;
            }
            frame += 1;
        }
    }
    if jpeg.is_empty() {
        return Err("The DICOM file has no such frame.".into());
    }
    Ok(jpeg)
}

const SHORT: &str = "The DICOM file ends early.";
/// The most elements, items and nested sequences one file may have.
const MOST_ELEMENTS: usize = 200_000;
const MOST_ITEMS: usize = 100_000;
const MOST_DEPTH: usize = 16;

type Tag = (u16, u16);
const ITEM: Tag = (0xFFFE, 0xE000);
const ITEM_END: Tag = (0xFFFE, 0xE00D);
const SEQUENCE_END: Tag = (0xFFFE, 0xE0DD);
const SYNTAX: Tag = (0x0002, 0x0010);
const PIXEL_DATA: Tag = (0x7FE0, 0x0010);
const INSTANCE: Tag = (0x0008, 0x0018);
const STUDY_DATE: Tag = (0x0008, 0x0020);
const SHOWN_RATE: Tag = (0x0008, 0x2144);
const CONTENT_DATE: Tag = (0x0008, 0x0023);
const STUDY_TIME: Tag = (0x0008, 0x0030);
const CONTENT_TIME: Tag = (0x0008, 0x0033);
const MODALITY: Tag = (0x0008, 0x0060);
const MANUFACTURER: Tag = (0x0008, 0x0070);
const INSTITUTION: Tag = (0x0008, 0x0080);
const STUDY_DESCRIPTION: Tag = (0x0008, 0x1030);
const SERIES_DESCRIPTION: Tag = (0x0008, 0x103E);
const MODEL: Tag = (0x0008, 0x1090);
const PATIENT: Tag = (0x0010, 0x0010);
const PATIENT_ID: Tag = (0x0010, 0x0020);
const BIRTH_DATE: Tag = (0x0010, 0x0030);
const SEX: Tag = (0x0010, 0x0040);
const BODY_PART: Tag = (0x0018, 0x0015);
const CINE_RATE: Tag = (0x0018, 0x0040);
const FRAME_TIME: Tag = (0x0018, 0x1063);
const FRAME_TIMES: Tag = (0x0018, 0x1065);
const SERIES: Tag = (0x0020, 0x000E);
const SAMPLES: Tag = (0x0028, 0x0002);
const PHOTOMETRIC: Tag = (0x0028, 0x0004);
const PLANAR: Tag = (0x0028, 0x0006);
const FRAMES: Tag = (0x0028, 0x0008);
const ROWS: Tag = (0x0028, 0x0010);
const COLUMNS: Tag = (0x0028, 0x0011);
const BITS_ALLOCATED: Tag = (0x0028, 0x0100);
const BITS_STORED: Tag = (0x0028, 0x0101);
const HIGH_BIT: Tag = (0x0028, 0x0102);
const PIXEL_SIGN: Tag = (0x0028, 0x0103);
const WINDOW_CENTRE: Tag = (0x0028, 0x1050);
const WINDOW_WIDTH: Tag = (0x0028, 0x1051);
const RESCALE_INTERCEPT: Tag = (0x0028, 0x1052);
const RESCALE_SLOPE: Tag = (0x0028, 0x1053);
const WINDOW_CURVE: Tag = (0x0028, 0x1056);

/// How the file's data set is coded.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Syntax {
    /// Pixels stored as they are; each element's type written out or not.
    Native {
        explicit: bool,
    },
    Rle,
    Jpeg,
    Other(String),
}

impl Syntax {
    fn of(uid: &str) -> (Self, bool) {
        match uid {
            "1.2.840.10008.1.2" => (Self::Native { explicit: false }, true),
            "1.2.840.10008.1.2.1" => (Self::Native { explicit: true }, true),
            "1.2.840.10008.1.2.2" => (Self::Native { explicit: true }, false),
            "1.2.840.10008.1.2.5" => (Self::Rle, true),
            "1.2.840.10008.1.2.4.50" => (Self::Jpeg, true),
            other => (Self::Other(other.to_owned()), true),
        }
    }

    fn explicit(&self) -> bool {
        !matches!(self, Self::Native { explicit: false })
    }

    fn name(&self) -> &str {
        match self {
            Self::Native { explicit: false } => "uncompressed, implicit types",
            Self::Native { explicit: true } => "uncompressed",
            Self::Rle => "RLE",
            Self::Jpeg => "JPEG baseline",
            Self::Other(uid) => uid,
        }
    }
}

/// The pixel data element: its bytes as far as the file holds them, and whether it is kept as
/// 16-bit words (OW).
struct Pixels<'a> {
    data: &'a [u8],
    words: bool,
    /// The length the file states; `None` for pictures packed in pieces.
    #[cfg_attr(
        not(feature = "medical"),
        allow(dead_code, reason = "only a copy without patient data asks")
    )]
    stated: Option<u32>,
}

/// The file's top-level elements up to its pixels.
struct Header<'a> {
    syntax: Syntax,
    little: bool,
    /// The file's own group, and everything else before the pixels.
    meta: Vec<Element<'a>>,
    values: Elements<'a>,
    rows: Option<u16>,
    columns: Option<u16>,
    pixels: Option<Pixels<'a>>,
}

impl<'a> Header<'a> {
    fn read(bytes: &'a [u8]) -> Result<Self, String> {
        if !is_dicom(bytes) {
            return Err("This is not a DICOM file.".into());
        }
        // The file's meta group: always explicit types, little-endian.
        let mut reader = Reader {
            data: bytes,
            at: 132,
            little: true,
        };
        let mut uid = String::new();
        let mut meta = Vec::new();
        while reader.peek_group() == Some(0x0002) {
            if meta.len() > MOST_ELEMENTS {
                return Err("The DICOM file has too many elements.".into());
            }
            let element = reader.element(true, 0)?.ok_or(SHORT)?;
            if element.tag == SYNTAX {
                uid = text(element.value.unwrap_or_default());
            }
            meta.push(element);
        }
        let (syntax, little) = Syntax::of(&uid);
        reader.little = little;
        let explicit = syntax.explicit();
        let mut header = Self {
            syntax,
            little,
            meta,
            values: Elements {
                list: Vec::new(),
                little,
            },
            rows: None,
            columns: None,
            pixels: None,
        };
        let mut count = 0;
        while reader.at < bytes.len() {
            count += 1;
            if count > MOST_ELEMENTS {
                return Err("The DICOM file has too many elements.".into());
            }
            // The pixels, which the file may hold only in part.
            if reader.peek_tag() == Some(PIXEL_DATA) {
                header.pixels = reader.pixels(explicit).ok();
                break;
            }
            // What was read before an element cut by the end of the bytes read stays.
            let Ok(Some(element)) = reader.element(explicit, 0) else {
                break;
            };
            header.values.list.push(element);
        }
        header.rows = header.number_u16(ROWS);
        header.columns = header.number_u16(COLUMNS);
        Ok(header)
    }

    fn text(&self, tag: Tag) -> Option<String> {
        self.values.text(tag)
    }

    /// The series the file belongs to; a file that names none is one of its own.
    fn series(&self) -> String {
        use std::hash::Hasher;
        self.text(SERIES)
            .or_else(|| self.text(INSTANCE))
            .unwrap_or_else(|| {
                let mut all = std::hash::DefaultHasher::new();
                for element in &self.values.list {
                    all.write(element.value.unwrap_or_default());
                }
                all.write(self.pixels.as_ref().map_or(&[], |pixels| pixels.data));
                format!("{:016x}", all.finish())
            })
    }

    fn number(&self, tag: Tag) -> Option<f64> {
        self.values.number(tag)
    }

    fn number_u16(&self, tag: Tag) -> Option<u16> {
        self.values.number_u16(tag)
    }
}

/// The elements of a data set, or of one item of a sequence.
struct Elements<'a> {
    list: Vec<Element<'a>>,
    little: bool,
}

impl<'a> Elements<'a> {
    fn value(&self, tag: Tag) -> Option<&'a [u8]> {
        self.list
            .iter()
            .filter(|element| element.tag == tag)
            .find_map(|element| element.value)
    }

    /// A text value, trimmed, the first of several.
    fn text(&self, tag: Tag) -> Option<String> {
        let value = text(self.value(tag)?);
        let first = value
            .split('\\')
            .next()
            .unwrap_or_default()
            .trim()
            .to_owned();
        (!first.is_empty()).then_some(first)
    }

    /// A number written as text (DS, IS), the first of several.
    fn number(&self, tag: Tag) -> Option<f64> {
        self.text(tag)?.parse().ok().filter(|n: &f64| n.is_finite())
    }

    /// A 16-bit number (US).
    fn number_u16(&self, tag: Tag) -> Option<u16> {
        let value = self.value(tag)?;
        let pair: [u8; 2] = value.get(..2)?.try_into().ok()?;
        Some(if self.little {
            u16::from_le_bytes(pair)
        } else {
            u16::from_be_bytes(pair)
        })
    }

    /// The rescale slope and intercept, which make a stored value the one meant.
    fn rescale(&self) -> (f64, f64) {
        (
            self.number(RESCALE_SLOPE)
                .filter(|slope| *slope != 0.0)
                .unwrap_or(1.0),
            self.number(RESCALE_INTERCEPT).unwrap_or(0.0),
        )
    }
}

/// Text as DICOM keeps it: UTF-8 where it is, else each byte its Latin-1 letter; padding gone.
fn text(value: &[u8]) -> String {
    let text = match std::str::from_utf8(value) {
        Ok(text) => text.to_owned(),
        Err(_) => value.iter().map(|&b| char::from(b)).collect(),
    };
    text.trim_end_matches(['\0', ' '])
        .chars()
        .filter(|c| !c.is_control())
        .collect()
}

/// One element read.
#[derive(Clone, Copy)]
struct Element<'a> {
    tag: Tag,
    /// Its type, where the file writes types out.
    kind: Option<[u8; 2]>,
    /// Its value; `None` for a sequence.
    value: Option<&'a [u8]>,
    /// The items of a sequence, passed over.
    inside: Option<Items<'a>>,
}

/// Whether the length of a value of this type takes four bytes.
fn long(kind: &[u8; 2]) -> bool {
    matches!(
        kind,
        b"OB"
            | b"OD"
            | b"OF"
            | b"OL"
            | b"OV"
            | b"OW"
            | b"SQ"
            | b"UC"
            | b"UN"
            | b"UR"
            | b"UT"
            | b"SV"
            | b"UV"
    )
}

/// The bytes of a sequence's items and how they are coded.
#[derive(Clone, Copy)]
struct Items<'a> {
    data: &'a [u8],
    explicit: bool,
    little: bool,
}

/// A reader of a DICOM data set that fails, never panics, at the end of the bytes.
struct Reader<'a> {
    data: &'a [u8],
    at: usize,
    little: bool,
}

impl<'a> Reader<'a> {
    fn take(&mut self, length: usize) -> Option<&'a [u8]> {
        let taken = self.data.get(self.at..self.at.checked_add(length)?)?;
        self.at += length;
        Some(taken)
    }
    fn u16(&mut self) -> Option<u16> {
        let pair: [u8; 2] = self.take(2)?.try_into().ok()?;
        Some(if self.little {
            u16::from_le_bytes(pair)
        } else {
            u16::from_be_bytes(pair)
        })
    }
    fn u32(&mut self) -> Option<u32> {
        let four: [u8; 4] = self.take(4)?.try_into().ok()?;
        Some(if self.little {
            u32::from_le_bytes(four)
        } else {
            u32::from_be_bytes(four)
        })
    }
    fn tag(&mut self) -> Option<Tag> {
        Some((self.u16()?, self.u16()?))
    }
    fn peek_tag(&self) -> Option<Tag> {
        let mut look = Reader {
            data: self.data,
            at: self.at,
            little: self.little,
        };
        look.tag()
    }
    fn peek_group(&self) -> Option<u16> {
        self.peek_tag().map(|(group, _)| group)
    }

    /// One element; a sequence is passed over whole.
    fn element(&mut self, explicit: bool, depth: usize) -> Result<Option<Element<'a>>, String> {
        let Some(tag) = self.tag() else {
            return Ok(None);
        };
        let (kind, length) = if explicit && tag.0 != 0xFFFE {
            let kind: [u8; 2] = self.take(2).ok_or(SHORT)?.try_into().map_err(|_| SHORT)?;
            let length = if long(&kind) {
                self.take(2).ok_or(SHORT)?;
                self.u32().ok_or(SHORT)?
            } else {
                u32::from(self.u16().ok_or(SHORT)?)
            };
            (Some(kind), length)
        } else {
            (None, self.u32().ok_or(SHORT)?)
        };
        if length == u32::MAX && kind == Some(*b"UN") {
            // Unknown contents of no stated length are implicit little-endian, whatever the
            // file's own coding.
            let little = std::mem::replace(&mut self.little, true);
            let from = self.at;
            let read = self.sequence(false, length, depth);
            self.little = little;
            read?;
            return Ok(Some(self.passed(tag, kind, from, false, true)));
        }
        if length == u32::MAX || kind == Some(*b"SQ") {
            let from = self.at;
            self.sequence(explicit, length, depth)?;
            return Ok(Some(self.passed(tag, kind, from, explicit, self.little)));
        }
        let length = usize::try_from(length).map_err(|_| SHORT.to_owned())?;
        Ok(Some(Element {
            tag,
            kind,
            value: Some(self.take(length).ok_or(SHORT)?),
            inside: None,
        }))
    }

    /// The sequence `tag` whose items ran from `from` to here.
    fn passed(
        &self,
        tag: Tag,
        kind: Option<[u8; 2]>,
        from: usize,
        explicit: bool,
        little: bool,
    ) -> Element<'a> {
        Element {
            tag,
            kind,
            value: None,
            inside: Some(Items {
                data: self.data.get(from..self.at).unwrap_or_default(),
                explicit,
                little,
            }),
        }
    }

    /// A sequence passed over: of `length` bytes, or with no length to its end mark.
    fn sequence(&mut self, explicit: bool, length: u32, depth: usize) -> Result<(), String> {
        if depth > MOST_DEPTH {
            return Err("The DICOM file nests its sequences too deep.".into());
        }
        if length != u32::MAX {
            self.take(usize::try_from(length).map_err(|_| SHORT.to_owned())?)
                .ok_or(SHORT)?;
            return Ok(());
        }
        for _ in 0..MOST_ITEMS {
            let tag = self.tag().ok_or(SHORT)?;
            let item_length = self.u32().ok_or(SHORT)?;
            match tag {
                SEQUENCE_END => return Ok(()),
                ITEM if item_length != u32::MAX => {
                    self.take(usize::try_from(item_length).map_err(|_| SHORT.to_owned())?)
                        .ok_or(SHORT)?;
                }
                ITEM => loop {
                    if self.peek_tag() == Some(ITEM_END) {
                        self.take(8).ok_or(SHORT)?;
                        break;
                    }
                    self.element(explicit, depth + 1)?.ok_or(SHORT)?;
                },
                _ => return Err("The DICOM file's sequence is broken.".into()),
            }
        }
        Err("The DICOM file's sequence has too many items.".into())
    }

    /// The pixel data element; its bytes as far as the file holds them.
    fn pixels(&mut self, explicit: bool) -> Result<Pixels<'a>, String> {
        self.tag().ok_or(SHORT)?;
        let mut words = false;
        let length = if explicit {
            let kind = self.take(2).ok_or(SHORT)?;
            words = kind == b"OW";
            if kind == b"OB" || kind == b"OW" || kind == b"UN" {
                self.take(2).ok_or(SHORT)?;
                self.u32().ok_or(SHORT)?
            } else {
                u32::from(self.u16().ok_or(SHORT)?)
            }
        } else {
            self.u32().ok_or(SHORT)?
        };
        let rest = self.data.get(self.at..).unwrap_or_default();
        let held = if length == u32::MAX {
            rest
        } else {
            let length = usize::try_from(length).unwrap_or(usize::MAX);
            &rest[..rest.len().min(length)]
        };
        Ok(Pixels {
            data: held,
            words,
            stated: (length != u32::MAX).then_some(length),
        })
    }
}

/// The length of the next item of a sequence, `None` at its end.
fn item(reader: &mut Reader<'_>) -> Option<u32> {
    let tag = reader.tag()?;
    let length = reader.u32()?;
    (tag == ITEM).then_some(length)
}

/// Calls `each` for every element of an item of `length` bytes; `None` where it is broken.
fn walk<'a>(
    reader: &mut Reader<'a>,
    length: u32,
    explicit: bool,
    depth: usize,
    each: &mut dyn FnMut(&Element<'a>),
) -> Option<()> {
    if length == u32::MAX {
        while reader.peek_tag()? != ITEM_END {
            each(&reader.element(explicit, depth + 1).ok()??);
        }
        reader.take(8)?;
        return Some(());
    }
    let mut inner = Reader {
        data: reader.take(usize::try_from(length).ok()?)?,
        at: 0,
        little: reader.little,
    };
    while inner.at < inner.data.len() {
        each(&inner.element(explicit, depth + 1).ok()??);
    }
    Some(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// An element as an explicit little-endian data set writes it.
    pub fn element(group: u16, number: u16, kind: &[u8; 2], value: &[u8]) -> Vec<u8> {
        let mut bytes = group.to_le_bytes().to_vec();
        bytes.extend(number.to_le_bytes());
        bytes.extend(kind);
        if matches!(kind, b"OB" | b"OW" | b"SQ" | b"UN" | b"UT") {
            bytes.extend([0, 0]);
            bytes.extend(u32::try_from(value.len()).unwrap().to_le_bytes());
        } else {
            bytes.extend(u16::try_from(value.len()).unwrap().to_le_bytes());
        }
        bytes.extend(value);
        bytes
    }

    /// A DICOM file of `syntax` with `elements` then the pixel data `pixels`.
    pub fn file(syntax: &str, elements: &[Vec<u8>], pixels: Vec<u8>) -> Vec<u8> {
        let mut bytes = vec![0_u8; 128];
        bytes.extend(b"DICM");
        let mut uid = syntax.as_bytes().to_vec();
        if uid.len() % 2 == 1 {
            uid.push(0);
        }
        bytes.extend(element(0x0002, 0x0010, b"UI", &uid));
        for part in elements {
            bytes.extend(part);
        }
        bytes.extend(pixels);
        bytes
    }

    pub fn us(group: u16, number: u16, value: u16) -> Vec<u8> {
        element(group, number, b"US", &value.to_le_bytes())
    }

    pub fn ds(group: u16, number: u16, value: &str) -> Vec<u8> {
        let mut text = value.as_bytes().to_vec();
        if text.len() % 2 == 1 {
            text.push(b' ');
        }
        element(group, number, b"DS", &text)
    }

    /// A 2 by 2 picture of 16-bit values 0, 100, 200 and 300, with a sequence of no length
    /// before it to pass over.
    pub fn grey(extra: &[Vec<u8>], photometric: &str) -> Vec<u8> {
        let values: Vec<u8> = [0_u16, 100, 200, 300]
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect();
        let mut sequence = 0x0008_u16.to_le_bytes().to_vec();
        sequence.extend(0x1115_u16.to_le_bytes());
        sequence.extend(b"SQ\0\0");
        sequence.extend(u32::MAX.to_le_bytes());
        sequence.extend([0xFE, 0xFF, 0x00, 0xE0]);
        sequence.extend(u32::MAX.to_le_bytes());
        sequence.extend(element(0x0008, 0x1150, b"UI", b"1.2"));
        sequence.extend([0xFE, 0xFF, 0x0D, 0xE0, 0, 0, 0, 0]);
        sequence.extend([0xFE, 0xFF, 0xDD, 0xE0, 0, 0, 0, 0]);
        let mut photometric = photometric.as_bytes().to_vec();
        if photometric.len() % 2 == 1 {
            photometric.push(b' ');
        }
        let mut elements = vec![
            element(0x0008, 0x0020, b"DA", b"20240531"),
            element(0x0008, 0x0060, b"CS", b"CT"),
            sequence,
            element(0x0010, 0x0010, b"PN", b"Doe^Jane"),
            us(0x0028, 0x0002, 1),
            element(0x0028, 0x0004, b"CS", &photometric),
            us(0x0028, 0x0010, 2),
            us(0x0028, 0x0011, 2),
            us(0x0028, 0x0100, 16),
            us(0x0028, 0x0101, 12),
        ];
        elements.extend_from_slice(extra);
        file(
            "1.2.840.10008.1.2.1",
            &elements,
            element(0x7FE0, 0x0010, b"OW", &values),
        )
    }

    #[test]
    fn bits_kept_at_the_top_of_a_value_are_brought_down() {
        // 12 bits at the top of 16, as the high bit says: 0, 100, 200 and 300 with 4 idle bits.
        let mut high = grey(&[us(0x0028, 0x0102, 15)], "MONOCHROME2");
        let at = high.len() - 8;
        for (n, value) in [0_u16, 100, 200, 300].iter().enumerate() {
            high[at + 2 * n..at + 2 * n + 2].copy_from_slice(&((value << 4) | 7).to_le_bytes());
        }
        let shown = decode(&high, 100, 1 << 20).unwrap().to_luma8();
        assert_eq!(shown.as_raw(), &[0, 85, 170, 255]);
        let usual = grey(&[us(0x0028, 0x0102, 11)], "MONOCHROME2");
        let shown = decode(&usual, 100, 1 << 20).unwrap().to_luma8();
        assert_eq!(shown.as_raw(), &[0, 85, 170, 255]);
    }

    #[test]
    fn a_frame_shows_in_the_window_asked_for() {
        let bytes = grey(
            &[
                element(0x0020, 0x000E, b"UI", b"1.2.3 "),
                ds(0x0028, 0x1050, "150"),
                ds(0x0028, 0x1051, "201"),
            ],
            "MONOCHROME1",
        );
        let shown = |contrast: &Contrast| {
            let (picture, greys) = decode_frame(&bytes, 0, (100, 1 << 20), contrast).unwrap();
            (picture.to_luma8().into_raw(), greys.unwrap())
        };
        let (_, own) = shown(&Contrast::File);
        assert_eq!(
            own.window,
            Window {
                centre: 150.0,
                width: 201.0
            }
        );
        assert_eq!(own.range, (0.0, 300.0));
        assert_eq!((own.named, own.units), (true, Units::Other));
        assert_eq!(own.series, "1.2.3");
        // MONOCHROME1 is light on dark, whatever the window.
        let (whole, greys) = shown(&Contrast::Whole);
        assert_eq!(whole, [255, 170, 85, 0]);
        assert!(!greys.named);
        let window = Window::between(100.0, 200.0);
        let (by_hand, _) = shown(&Contrast::Own(window, "1.2.3".into()));
        assert_eq!(by_hand, [255, 255, 0, 0]);
        let (other, _) = shown(&Contrast::Own(window, "9".into()));
        assert_eq!(other, shown(&Contrast::File).0, "another series'");
        // Files that name no series are each one of their own.
        let series = |bytes: &[u8]| {
            let (_, greys) = decode_frame(bytes, 0, (100, 1 << 20), &Contrast::File).unwrap();
            greys.unwrap().series
        };
        let (one, two) = (
            grey(&[], "MONOCHROME1"),
            grey(&[us(0x0028, 0x0102, 11)], "MONOCHROME2"),
        );
        assert_eq!(series(&one), series(&one));
        assert_ne!(series(&one), series(&two));
        // A slope no scan has leaves no value, and the window can still be turned.
        let wild = grey(&[ds(0x0028, 0x1053, "1e308")], "MONOCHROME2");
        let (_, greys) = decode_frame(&wild, 0, (100, 1 << 20), &Contrast::File).unwrap();
        assert_eq!(greys.unwrap().range, (0.0, 0.0));
    }

    #[test]
    fn a_window_runs_in_the_curve_the_file_names() {
        let shown = |curve: &[u8], width: &str| {
            let bytes = grey(
                &[
                    ds(0x0028, 0x1050, "100"),
                    ds(0x0028, 0x1051, width),
                    element(0x0028, 0x1056, b"CS", curve),
                ],
                "MONOCHROME2",
            );
            decode(&bytes, 100, 1 << 20).unwrap().to_luma8().into_raw()
        };
        assert_eq!(shown(b"LINEAR_EXACT", "200"), [0, 128, 255, 255]);
        // 1 / (1 + e^2), a half, 1 / (1 + e^-2) and 1 / (1 + e^-4) of 255.
        assert_eq!(shown(b"SIGMOID ", "200"), [30, 128, 225, 250]);
        // Less than one value wide, where a line by whole values means nothing.
        assert_eq!(shown(b"LINEAR", "0.5 "), [0, 128, 255, 255]);
        assert_eq!(shown(b"LINEAR", "0 "), [0, 85, 170, 255], "no window");
        assert_eq!(shown(b"LINEAR", "1 "), [0, 255, 255, 255], "no line at all");
    }

    #[test]
    fn frames_are_paced_as_the_file_says() {
        let paced = |elements: &[Vec<u8>]| pace(&grey(elements, "MONOCHROME2"));
        assert_eq!(
            paced(&[ds(0x0018, 0x1063, "40")]),
            Some(Duration::from_millis(40))
        );
        assert_eq!(
            paced(&[ds(0x0018, 0x0040, "20")]),
            Some(Duration::from_millis(50))
        );
        assert_eq!(
            paced(&[ds(0x0018, 0x1065, "0\\30\\50")]),
            Some(Duration::from_millis(40))
        );
        for broken in ["0", "-5", "x", "1e-300"] {
            let found = paced(&[ds(0x0018, 0x0040, broken)]);
            assert_eq!(found, None, "{broken}");
        }
        assert_eq!(paced(&[]), None);
    }

    #[test]
    fn a_grey_picture_is_windowed_and_its_facts_read() -> Result<(), String> {
        let bytes = grey(&[], "MONOCHROME2");
        assert!(is_dicom(&bytes));
        assert_eq!(size(&bytes), Some((2, 2)));
        // No window named: the darkest value black, the lightest white.
        let picture = decode(&bytes, 100, 1 << 20)?.to_luma8();
        assert_eq!(picture.as_raw(), &[0, 85, 170, 255]);
        let windowed = grey(
            &[ds(0x0028, 0x1050, "150"), ds(0x0028, 0x1051, "201")],
            "MONOCHROME2",
        );
        assert_eq!(
            decode(&windowed, 100, 1 << 20)?.to_luma8().as_raw(),
            &[0, 64, 192, 255]
        );
        let inverted = decode(&grey(&[], "MONOCHROME1"), 100, 1 << 20)?.to_luma8();
        assert_eq!(inverted.as_raw(), &[255, 170, 85, 0]);
        let exif = exif(&bytes).expect("facts");
        assert_eq!(exif.taken.as_deref(), Some("2024:05:31 00:00:00"));
        let shown = details(&bytes);
        assert!(
            shown.contains(&("Patient".into(), "Doe Jane".into())),
            "{shown:?}"
        );
        assert!(shown.contains(&("Modality".into(), "CT".into())));
        let listed = tags::list(&bytes);
        let value = |label: &str| {
            listed
                .iter()
                .find(|row| row.label == label)
                .map(|row| (row.group.as_str(), row.value.as_str()))
        };
        assert_eq!(
            value("Patient's name (0010,0010)"),
            Some(("Patient", "Doe^Jane"))
        );
        assert_eq!(value("Rows (0028,0010)"), Some(("Picture", "2")));
        assert_eq!(
            value("Referenced series (0008,1115)"),
            Some(("Study", "(1 item)"))
        );
        assert_eq!(
            value("› Referenced SOP class (0008,1150) · item 1"),
            Some(("Study", "1.2"))
        );
        assert_eq!(
            value("Pixel data (7FE0,0010)"),
            Some(("Picture", "(8 bytes)"))
        );
        // Cut anywhere, what is whole is listed and nothing panics.
        for end in 0..bytes.len() {
            tags::list(&bytes[..end]);
        }
        Ok(())
    }

    #[test]
    fn rle_and_unknown_codings_are_read_or_named() -> Result<(), String> {
        // RLE: one segment of four 8-bit pixels, packed as one literal run.
        let mut fragment = vec![0_u8; 64];
        fragment[0] = 1;
        fragment[4] = 64;
        fragment.extend([3, 10, 20, 30, 40]);
        fragment.push(0);
        let mut pixels = 0x7FE0_u16.to_le_bytes().to_vec();
        pixels.extend(0x0010_u16.to_le_bytes());
        pixels.extend(b"OB\0\0");
        pixels.extend(u32::MAX.to_le_bytes());
        pixels.extend([0xFE, 0xFF, 0x00, 0xE0, 0, 0, 0, 0]);
        pixels.extend([0xFE, 0xFF, 0x00, 0xE0]);
        pixels.extend(u32::try_from(fragment.len()).unwrap().to_le_bytes());
        pixels.extend(&fragment);
        pixels.extend([0xFE, 0xFF, 0xDD, 0xE0, 0, 0, 0, 0]);
        let elements = [
            us(0x0028, 0x0002, 1),
            us(0x0028, 0x0010, 2),
            us(0x0028, 0x0011, 2),
            us(0x0028, 0x0100, 8),
            us(0x0028, 0x0101, 8),
        ];
        let rle = file("1.2.840.10008.1.2.5", &elements, pixels.clone());
        assert_eq!(
            decode(&rle, 100, 1 << 20)?.to_luma8().as_raw(),
            &[0, 85, 170, 255]
        );
        let lossless = file("1.2.840.10008.1.2.4.70", &elements, pixels);
        let said = decode(&lossless, 100, 1 << 20).unwrap_err();
        assert!(said.contains("1.2.840.10008.1.2.4.70"), "{said}");
        Ok(())
    }

    /// Encapsulated pixel data of `pieces` after an empty offset table.
    fn encapsulated(pieces: &[&[u8]]) -> Vec<u8> {
        let mut pixels = 0x7FE0_u16.to_le_bytes().to_vec();
        pixels.extend(0x0010_u16.to_le_bytes());
        pixels.extend(b"OB\0\0");
        pixels.extend(u32::MAX.to_le_bytes());
        pixels.extend([0xFE, 0xFF, 0x00, 0xE0, 0, 0, 0, 0]);
        for piece in pieces {
            pixels.extend([0xFE, 0xFF, 0x00, 0xE0]);
            pixels.extend(u32::try_from(piece.len()).unwrap().to_le_bytes());
            pixels.extend(*piece);
        }
        pixels.extend([0xFE, 0xFF, 0xDD, 0xE0, 0, 0, 0, 0]);
        pixels
    }

    #[test]
    fn a_jpeg_piece_is_read_as_a_jpeg_only() {
        let elements = [us(0x0028, 0x0010, 2), us(0x0028, 0x0011, 2)];
        // A piece that is itself a DICOM file of JPEG pieces leads nowhere.
        let mut nested = file("1.2.840.10008.1.2.4.50", &elements, Vec::new());
        for _ in 0..200 {
            nested = file(
                "1.2.840.10008.1.2.4.50",
                &elements,
                encapsulated(&[&nested]),
            );
        }
        assert!(decode(&nested, 100, 1 << 30).is_err());
        // Many pieces of zeros cost no more than one pass.
        let zeros = vec![0_u8; 64];
        let pieces: Vec<&[u8]> = (0..20_000).map(|_| zeros.as_slice()).collect();
        let many = file("1.2.840.10008.1.2.4.50", &elements, encapsulated(&pieces));
        let started = std::time::Instant::now();
        assert!(decode(&many, 100, 1 << 30).is_err());
        assert!(started.elapsed() < std::time::Duration::from_secs(5));
    }

    #[test]
    fn broken_or_crafted_files_are_refused() {
        let bytes = grey(&[], "MONOCHROME2");
        for cut in 0..bytes.len() {
            let _ = decode(&bytes[..cut], 100, 1 << 20);
            let _ = details(&bytes[..cut]);
        }
        assert!(
            decode(&bytes, 1, 1 << 20).is_err(),
            "larger than the side allowed"
        );
        assert!(decode(&bytes, 100, 4).is_err(), "more memory than allowed");
        assert!(decode(b"not a dicom file", 100, 1 << 20).is_err());
        // A sequence nested deeper than allowed.
        let mut deep = Vec::new();
        for _ in 0..40 {
            deep.extend(0x0008_u16.to_le_bytes());
            deep.extend(0x1115_u16.to_le_bytes());
            deep.extend(b"SQ\0\0");
            deep.extend(u32::MAX.to_le_bytes());
            deep.extend([0xFE, 0xFF, 0x00, 0xE0]);
            deep.extend(u32::MAX.to_le_bytes());
        }
        let nested = file("1.2.840.10008.1.2.1", &[deep], Vec::new());
        assert!(decode(&nested, 100, 1 << 20).is_err());
    }
}
