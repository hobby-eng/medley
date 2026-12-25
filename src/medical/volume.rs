//! A volume of slices as the medical formats hold one: its size, the type of its values and where
//! they lie, and one slice of it as a picture, its values brought into view by a window shared by
//! every slice of the volume.
use super::axes::Axes;
use super::scale::Scale;
use super::values::Values;
use crate::media::contrast::{Contrast, Greys, Units, Window};
use image::{DynamicImage, GrayImage, RgbImage};
use std::io::Read;
use std::path::{Path, PathBuf};

/// The type of one value of a volume.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Voxel {
    U8,
    I8,
    U16,
    I16,
    U32,
    I32,
    U64,
    I64,
    F32,
    F64,
    /// Three bytes, red, green and blue, shown as they are.
    Rgb,
}

impl Voxel {
    /// The bytes of one value.
    pub fn size(self) -> usize {
        match self {
            Voxel::U8 | Voxel::I8 => 1,
            Voxel::U16 | Voxel::I16 => 2,
            Voxel::Rgb => 3,
            Voxel::U32 | Voxel::I32 | Voxel::F32 => 4,
            Voxel::U64 | Voxel::I64 | Voxel::F64 => 8,
        }
    }

    /// The value at the start of `bytes`, as a number.
    fn value(self, bytes: &[u8], big: bool) -> f64 {
        macro_rules! read {
            ($type:ty, $n:expr) => {{
                let mut raw = [0u8; $n];
                raw.copy_from_slice(&bytes[..$n]);
                if big {
                    <$type>::from_be_bytes(raw)
                } else {
                    <$type>::from_le_bytes(raw)
                }
            }};
        }
        match self {
            Voxel::U8 | Voxel::Rgb => f64::from(bytes[0]),
            Voxel::I8 => f64::from(bytes[0].cast_signed()),
            Voxel::U16 => f64::from(read!(u16, 2)),
            Voxel::I16 => f64::from(read!(i16, 2)),
            Voxel::U32 => f64::from(read!(u32, 4)),
            Voxel::I32 => f64::from(read!(i32, 4)),
            #[expect(clippy::cast_precision_loss, reason = "a value shown in 256 greys")]
            Voxel::U64 => read!(u64, 8) as f64,
            #[expect(clippy::cast_precision_loss, reason = "a value shown in 256 greys")]
            Voxel::I64 => read!(i64, 8) as f64,
            Voxel::F32 => f64::from(read!(f32, 4)),
            Voxel::F64 => read!(f64, 8),
        }
    }
}

/// How the values are stored after the header.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Packing {
    Raw,
    /// gzip, one member or more.
    Gzip,
    /// zlib, as MetaImage compresses.
    Zlib,
}

/// What a header says of its volume.
#[derive(Clone, Debug, PartialEq)]
pub struct Volume {
    /// Width, height, slices, and the volumes of a series in time (1 for one).
    pub size: [usize; 4],
    pub voxel: Voxel,
    pub big_endian: bool,
    /// A value shown is `slope × stored + intercept`.
    pub slope: f64,
    pub intercept: f64,
    /// The window the file asks for, its lowest and highest value shown, when it asks for one.
    pub window: Option<(f64, f64)>,
    /// The file holding the values, where in it their packed stream starts, and how many
    /// bytes of that stream, unpacked, come before the first value.
    pub data: PathBuf,
    pub offset: u64,
    pub inner: u64,
    pub packing: Packing,
    /// Rows run upward, as NIfTI keeps them, so the first is shown at the bottom.
    pub upward: bool,
    /// How large a value of a slice is in the body.
    pub scale: Scale,
    /// How its rows, columns and slices lie in the body.
    pub axes: Axes,
}

/// The largest volume Medley reads slices of: its values, as many bytes as they take; a packed
/// one is unpacked from its start up to the slice shown, so it may hold less.
const MOST_BYTES: u64 = 8 << 30;
const MOST_PACKED: u64 = 4 << 30;
/// The largest slice read at once, in bytes, and the most values it may hold.
const MOST_SLICE: u64 = 64 << 20;
const MOST_VALUES: u64 = 16 << 20;
/// The most values the window is found from, taken evenly across the middle slice.
const SAMPLE: usize = 1 << 20;

impl Volume {
    /// The volume checked: a size each way, a slice no larger than Medley shows, and no more
    /// values than it reads.
    pub fn checked(self, side: u32) -> Result<Self, String> {
        let [width, height, slices, times] = self.size;
        if self.size.contains(&0) {
            return Err("The volume holds no values.".into());
        }
        let most = usize::try_from(side).unwrap_or(usize::MAX);
        if width > most || height > most {
            return Err(format!(
                "The slices are {width} × {height} values; Medley shows up to {side}."
            ));
        }
        let most = if self.packing == Packing::Raw {
            MOST_BYTES
        } else {
            MOST_PACKED
        };
        [width, height, slices, times, self.voxel.size()]
            .iter()
            .try_fold(1u64, |all, &n| all.checked_mul(n as u64))
            .and_then(|all| all.checked_add(self.inner))
            .filter(|&all| all <= most)
            .ok_or("The volume is larger than Medley reads.")?;
        let values = (width as u64).saturating_mul(height as u64);
        if values > MOST_VALUES || values.saturating_mul(self.voxel.size() as u64) > MOST_SLICE {
            return Err("The slices are larger than Medley shows.".into());
        }
        if !(self.slope.is_finite() && self.intercept.is_finite()) {
            return Err("The volume's scaling is not a number.".into());
        }
        Ok(self)
    }

    /// The slices Medley steps through: every slice of every volume in time.
    pub fn slices(&self) -> usize {
        self.size[2].saturating_mul(self.size[3])
    }

    /// The slice shown first and whose values set the window: the middle slice of the middle
    /// volume in time, within the slices Medley steps through.
    pub fn middle(&self) -> usize {
        let [_, _, slices, times] = self.size;
        let shown = self.slices().min(crate::media::frames::MOST);
        ((times / 2)
            .saturating_mul(slices)
            .saturating_add(slices / 2))
        .min(shown.saturating_sub(1))
    }

    /// The bytes of one slice.
    fn slice_bytes(&self) -> usize {
        self.size[0] * self.size[1] * self.voxel.size()
    }

    /// The stored bytes of slice `n`, from 0; `still` is asked as compressed data is passed over
    /// and stops the reading when it says no.
    fn read_slice(&self, n: usize, still: &dyn Fn() -> bool) -> Result<Vec<u8>, String> {
        let length = self.slice_bytes();
        let skip = (n as u64)
            .checked_mul(length as u64)
            .and_then(|skip| skip.checked_add(self.inner))
            .ok_or("No such slice.")?;
        if self.packing == Packing::Raw {
            let at = self.offset.checked_add(skip).ok_or("No such slice.")?;
            let bytes = crate::files::read_range(&self.data, at, length as u64)?;
            return if bytes.len() == length {
                Ok(bytes)
            } else {
                Err("The file ends before that slice.".into())
            };
        }
        let mut unpacked = self.unpacked()?;
        self.pass(&mut unpacked, skip, still)?;
        let mut bytes = vec![0; length];
        unpacked
            .read_exact(&mut bytes)
            .map_err(|_| "The file ends before that slice.".to_owned())?;
        Ok(bytes)
    }

    /// The stream of a packed volume, unpacked, from its start.
    fn unpacked(&self) -> Result<Box<dyn Read + Send>, String> {
        let (mut file, _) = crate::files::open_regular(&self.data)?;
        std::io::Seek::seek(&mut file, std::io::SeekFrom::Start(self.offset))
            .map_err(|e| self.failed(&e))?;
        let file = std::io::BufReader::new(file);
        Ok(match self.packing {
            Packing::Gzip => Box::new(flate2::bufread::MultiGzDecoder::new(file)),
            _ => Box::new(flate2::bufread::ZlibDecoder::new(file)),
        })
    }

    fn failed(&self, error: &std::io::Error) -> String {
        format!("{}: {error}", crate::files::label(&self.data))
    }

    /// Passes over `left` bytes of the stream, in steps, so another photo or slice asked for
    /// stops it.
    fn pass(
        &self,
        unpacked: &mut dyn Read,
        mut left: u64,
        still: &dyn Fn() -> bool,
    ) -> Result<(), String> {
        let step = 16u64 << 20;
        while left > 0 {
            if !still() {
                return Err("Another photo was chosen.".into());
            }
            let now = left.min(step);
            let passed = std::io::copy(&mut (&mut *unpacked).take(now), &mut std::io::sink())
                .map_err(|e| self.failed(&e))?;
            if passed < now {
                return Err("The file ends before that slice.".into());
            }
            left -= now;
        }
        Ok(())
    }

    /// The value at place `at` of a slice as shown, scaled.
    fn value(&self, bytes: &[u8], at: usize) -> f64 {
        let size = self.voxel.size();
        self.slope * self.voxel.value(&bytes[at * size..], self.big_endian) + self.intercept
    }

    /// Whether every value is a whole number that two bytes may well hold.
    pub fn whole(&self) -> bool {
        matches!(self.voxel, Voxel::U8 | Voxel::I8 | Voxel::U16 | Voxel::I16)
            && self.slope.fract() == 0.0
            && self.intercept.fract() == 0.0
    }

    /// The values of a slice's bytes in the order they are stored.
    pub fn numbers(&self, bytes: &[u8]) -> Vec<f32> {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "seven digits of a value are enough to show it"
        )]
        (0..bytes.len() / self.voxel.size())
            .map(|at| self.value(bytes, at) as f32)
            .collect()
    }

    /// The values of a slice's bytes, row after row as it is shown; `None` for colours.
    fn values(&self, bytes: &[u8]) -> Option<Values> {
        if self.voxel == Voxel::Rgb {
            return None;
        }
        let (width, height) = (self.size[0], self.size[1]);
        #[expect(
            clippy::cast_possible_truncation,
            reason = "seven digits of a value are enough to sum up an area"
        )]
        let numbers = (0..height)
            .flat_map(|row| {
                let kept = if self.upward { height - 1 - row } else { row };
                kept * width..(kept + 1) * width
            })
            .map(|at| self.value(bytes, at) as f32)
            .collect();
        Some(Values::wide(width, numbers, String::new()))
    }

    /// What every slice is shown by: the file's own window, else the values of `middle` from
    /// its 0.5th to its 99.5th percentile, so a few bright or dark values do not grey the rest;
    /// and whether the values may be a CT's.
    fn shown_by(&self, middle: &[u8]) -> Found {
        let own = self.window.filter(|(low, high)| low < high);
        let count = middle.len() / self.voxel.size();
        let step = count.div_ceil(SAMPLE).max(1);
        let mut values: Vec<f64> = (0..count)
            .step_by(step)
            .map(|at| self.value(middle, at))
            .filter(|value| value.is_finite())
            .collect();
        if values.is_empty() {
            return Found {
                window: own.unwrap_or((0.0, 1.0)),
                units: Units::Other,
            };
        }
        let least = values.iter().copied().fold(f64::MAX, f64::min);
        let mut at = |share: f64| {
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                clippy::cast_precision_loss,
                reason = "a place among the values"
            )]
            let place = ((values.len() - 1) as f64 * share).round() as usize;
            *values.select_nth_unstable_by(place, f64::total_cmp).1
        };
        let (low, high) = (at(0.005), at(0.995));
        Found {
            window: own.unwrap_or(if low < high {
                (low, high)
            } else {
                (low, low + 1.0)
            }),
            // These formats name no unit. A CT holds values below water's 0, which an MRI, the
            // strength of a signal, does not.
            units: if self.voxel != Voxel::Rgb && least < 0.0 {
                Units::Unsaid
            } else {
                Units::Other
            },
        }
    }

    /// The lowest and the highest value of a slice.
    fn range(&self, bytes: &[u8]) -> (f64, f64) {
        let (low, high) = (0..bytes.len() / self.voxel.size())
            .map(|at| self.value(bytes, at))
            .filter(|value| value.is_finite())
            .fold((f64::MAX, f64::MIN), |(low, high), value| {
                (low.min(value), high.max(value))
            });
        if low <= high { (low, high) } else { (0.0, 0.0) }
    }

    /// A slice as a picture in the window `contrast` asks for, else in the one `found` for all
    /// of them, with what that came to; colours have none.
    fn shown(
        &self,
        bytes: &[u8],
        found: Found,
        contrast: &Contrast,
        series: &str,
    ) -> (DynamicImage, Option<Greys>) {
        if self.voxel == Voxel::Rgb {
            return (self.picture(bytes, found.window), None);
        }
        let range = self.range(bytes);
        let asked = contrast.window(found.units, series, range);
        let window = asked.unwrap_or_else(|| Window::between(found.window.0, found.window.1));
        let greys = Greys {
            window,
            range,
            units: found.units,
            series: series.to_owned(),
            named: asked.is_none() && self.window.is_some(),
        };
        (self.picture(bytes, window.ends()), Some(greys))
    }

    /// Slice `n` as a picture, its values within `window` shown from black to white.
    fn picture(&self, bytes: &[u8], window: (f64, f64)) -> DynamicImage {
        let (width, height) = (self.size[0], self.size[1]);
        let (Ok(w), Ok(h)) = (u32::try_from(width), u32::try_from(height)) else {
            return DynamicImage::new_luma8(1, 1);
        };
        let mut picture = if self.voxel == Voxel::Rgb {
            DynamicImage::ImageRgb8(
                RgbImage::from_raw(w, h, bytes.to_vec()).unwrap_or_else(|| RgbImage::new(w, h)),
            )
        } else {
            let (low, high) = window;
            let grey = |value: f64| {
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "clamped to 0–255 first"
                )]
                let shade = ((value - low) / (high - low) * 255.0)
                    .clamp(0.0, 255.0)
                    .round() as u8;
                if value.is_nan() { 0 } else { shade }
            };
            let shades = (0..bytes.len() / self.voxel.size())
                .map(|at| grey(self.value(bytes, at)))
                .collect();
            DynamicImage::ImageLuma8(
                GrayImage::from_raw(w, h, shades).unwrap_or_else(|| GrayImage::new(w, h)),
            )
        };
        if self.upward {
            picture = picture.flipv();
        }
        picture
    }
}

/// What a volume's middle slice says of all of them.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Found {
    window: (f64, f64),
    units: Units,
}

/// A volume's header and data files as they were when something of it was read.
#[derive(Clone, PartialEq)]
struct Stamp {
    path: PathBuf,
    header: Option<(u64, std::time::SystemTime)>,
    data: Option<(u64, std::time::SystemTime)>,
}

/// The windows last found, the newest last, so stepping through a volume's slices keeps the
/// brightness its middle one set while thumbnails of others are made.
static WINDOWS: std::sync::Mutex<Vec<(Stamp, Found)>> = std::sync::Mutex::new(Vec::new());

/// The slice of a packed volume last read, so that its window can be turned and its values
/// measured without unpacking everything before it again.
static LAST: std::sync::Mutex<Option<Unpacked>> = std::sync::Mutex::new(None);

/// A slice's stored bytes, of the volume with this stamp, by its number.
struct Unpacked {
    stamp: Stamp,
    slice: usize,
    bytes: std::sync::Arc<Vec<u8>>,
}

/// How many windows are kept.
const KEPT: usize = 8;

impl Stamp {
    fn of(path: &Path, volume: &Volume) -> Self {
        let stamp_of = |file: &Path| {
            std::fs::metadata(file)
                .and_then(|meta| Ok((meta.len(), meta.modified()?)))
                .ok()
        };
        Self {
            path: path.to_path_buf(),
            header: stamp_of(path),
            data: stamp_of(&volume.data),
        }
    }
}

/// What the volume at `path` is shown by, found once from its middle slice.
fn found(path: &Path, volume: &Volume, still: &dyn Fn() -> bool) -> Result<Found, String> {
    let stamp = Stamp::of(path, volume);
    // A window used moves to the end, so the volume being stepped through keeps its own while
    // thumbnails of others are made.
    let kept = WINDOWS.lock().ok().and_then(|mut kept| {
        let at = kept.iter().position(|(known, _)| *known == stamp)?;
        let found = kept.remove(at);
        let window = found.1;
        kept.push(found);
        Some(window)
    });
    if let Some(found) = kept {
        return Ok(found);
    }
    let found = volume.shown_by(&slice_bytes(path, volume, volume.middle(), still)?);
    if let Ok(mut kept) = WINDOWS.lock() {
        kept.retain(|(known, _)| known.path != path);
        if kept.len() >= KEPT {
            kept.remove(0);
        }
        kept.push((stamp, found));
    }
    Ok(found)
}

/// Lets go of the slice kept, once another file shows or nothing of the person's may stay.
pub fn forget() {
    if let Ok(mut last) = LAST.lock() {
        *last = None;
    }
}

/// The stored bytes of slice `n`; those of a packed volume's slice last read are kept.
fn slice_bytes(
    path: &Path,
    volume: &Volume,
    n: usize,
    still: &dyn Fn() -> bool,
) -> Result<std::sync::Arc<Vec<u8>>, String> {
    if volume.packing == Packing::Raw {
        return volume.read_slice(n, still).map(std::sync::Arc::new);
    }
    let stamp = Stamp::of(path, volume);
    if let Ok(last) = LAST.lock()
        && let Some(last) = last.as_ref()
        && last.slice == n
        && last.stamp == stamp
    {
        return Ok(last.bytes.clone());
    }
    let bytes = std::sync::Arc::new(volume.read_slice(n, still)?);
    if let Ok(mut last) = LAST.lock() {
        *last = Some(Unpacked {
            stamp,
            slice: n,
            bytes: bytes.clone(),
        });
    }
    Ok(bytes)
}

/// Slice `n` of the volume at `path`, from 0, as a picture in the window `contrast` asks for,
/// with what that came to.
pub fn slice(
    path: &Path,
    volume: &Volume,
    n: usize,
    contrast: &Contrast,
    still: &dyn Fn() -> bool,
) -> Result<(DynamicImage, Option<Greys>), String> {
    if n >= volume.slices() {
        return Err("No such slice.".into());
    }
    let found = found(path, volume, still)?;
    let bytes = slice_bytes(path, volume, n, still)?;
    Ok(volume.shown(&bytes, found, contrast, &path.to_string_lossy()))
}

/// The values of slice `n`, from 0, row after row as it is shown; `None` for colours.
pub fn values(
    path: &Path,
    volume: &Volume,
    n: usize,
    still: &dyn Fn() -> bool,
) -> Result<Option<Values>, String> {
    if n >= volume.slices() {
        return Err("No such slice.".into());
    }
    Ok(volume.values(&slice_bytes(path, volume, n, still)?))
}

/// The slices of a volume one after another, as they play: a packed one is unpacked on from the
/// slice before, not from its start each time.
pub struct Slices {
    path: PathBuf,
    volume: Volume,
    contrast: Contrast,
    /// The unpacked stream of a packed volume, and the slice it stands before.
    stream: Option<(Box<dyn Read + Send>, usize)>,
}

impl Slices {
    pub fn new(path: &Path, volume: Volume, contrast: Contrast) -> Self {
        Self {
            path: path.to_path_buf(),
            volume,
            contrast,
            stream: None,
        }
    }

    /// Slice `n` as a picture.
    pub fn picture(
        &mut self,
        n: usize,
        still: &dyn Fn() -> bool,
    ) -> Result<(DynamicImage, Option<Greys>), String> {
        let found = found(&self.path, &self.volume, still)?;
        let bytes = self.bytes(n, still)?;
        let series = self.path.to_string_lossy();
        Ok(self.volume.shown(&bytes, found, &self.contrast, &series))
    }

    /// The stored bytes of slice `n`.
    pub fn bytes(&mut self, n: usize, still: &dyn Fn() -> bool) -> Result<Vec<u8>, String> {
        let volume = &self.volume;
        if volume.packing == Packing::Raw {
            return volume.read_slice(n, still);
        }
        let length = volume.slice_bytes();
        let (mut stream, at) = match self.stream.take() {
            Some((stream, at)) if at <= n => (stream, at),
            _ => {
                let mut stream = volume.unpacked()?;
                volume.pass(&mut stream, volume.inner, still)?;
                (stream, 0)
            }
        };
        volume.pass(&mut stream, ((n - at) * length) as u64, still)?;
        let mut bytes = vec![0; length];
        stream
            .read_exact(&mut bytes)
            .map_err(|_| "The file ends before that slice.".to_owned())?;
        self.stream = Some((stream, n + 1));
        Ok(bytes)
    }
}

/// The file a header names for its values: a plain name in the header's own folder, never one
/// elsewhere, so a header cannot show the bytes of another file of the person's as a picture.
pub fn beside(header: &Path, name: &str) -> Result<PathBuf, String> {
    let name = name.trim();
    // One plain part: no folder, no drive (`D:name` on Windows), nothing to climb.
    let mut parts = Path::new(name).components();
    let plain = matches!(parts.next(), Some(std::path::Component::Normal(_)))
        && parts.next().is_none()
        && !name.contains(['/', '\\', ':'])
        && !name.chars().any(char::is_control);
    if !plain {
        return Err("The header names its data file elsewhere, which Medley does not read.".into());
    }
    let data = header.with_file_name(name);
    // Nor through a link beside it to a file elsewhere.
    if std::fs::symlink_metadata(&data).is_ok_and(|meta| meta.file_type().is_symlink()) {
        return Err("The header's data file is a link, which Medley does not follow.".into());
    }
    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn volume(data: PathBuf, voxel: Voxel, packing: Packing) -> Volume {
        Volume {
            size: [2, 2, 3, 1],
            voxel,
            big_endian: false,
            slope: 1.0,
            intercept: 0.0,
            window: None,
            data,
            offset: 4,
            inner: 0,
            packing,
            upward: false,
            scale: Scale::default(),
            axes: Axes::default(),
        }
    }

    #[test]
    fn a_slice_is_read_raw_and_packed() {
        let dir = crate::files::scratch_folder("medical-volume");
        let values: Vec<u8> = (0u8..12).collect();
        let raw = dir.join("v.raw");
        std::fs::write(&raw, [&[9u8; 4][..], &values].concat()).unwrap();
        let v = volume(raw, Voxel::U8, Packing::Raw);
        assert_eq!(v.read_slice(1, &|| true).unwrap(), vec![4, 5, 6, 7]);
        assert!(v.read_slice(3, &|| true).is_err());
        let packed = dir.join("v.gz");
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        std::io::Write::write_all(&mut encoder, &values).unwrap();
        std::fs::write(
            &packed,
            [&[9u8; 4][..], &encoder.finish().unwrap()].concat(),
        )
        .unwrap();
        let v = volume(packed, Voxel::U8, Packing::Gzip);
        assert_eq!(v.read_slice(2, &|| true).unwrap(), vec![8, 9, 10, 11]);
        let zipped = dir.join("v.z");
        let mut encoder =
            flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        std::io::Write::write_all(&mut encoder, &values).unwrap();
        std::fs::write(
            &zipped,
            [&[9u8; 4][..], &encoder.finish().unwrap()].concat(),
        )
        .unwrap();
        let v = volume(zipped, Voxel::U8, Packing::Zlib);
        assert_eq!(v.read_slice(0, &|| true).unwrap(), vec![0, 1, 2, 3]);
        assert!(
            v.read_slice(1, &|| false).is_err(),
            "stopped when another is asked for"
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn values_are_scaled_windowed_and_flipped() {
        let mut v = volume(PathBuf::new(), Voxel::I16, Packing::Raw);
        v.slope = 2.0;
        v.intercept = -10.0;
        let bytes: Vec<u8> = [5i16, 10, 15, 20]
            .iter()
            .flat_map(|value| value.to_le_bytes())
            .collect();
        let values: Vec<f64> = (0..4).map(|at| v.value(&bytes, at)).collect();
        assert_eq!(values, vec![0.0, 10.0, 20.0, 30.0]);
        let window = v.shown_by(&bytes).window;
        assert_eq!(window, (0.0, 30.0));
        let picture = v.picture(&bytes, window).to_luma8();
        assert_eq!(picture.as_raw(), &vec![0, 85, 170, 255]);
        v.upward = true;
        let picture = v.picture(&bytes, window).to_luma8();
        assert_eq!(
            picture.as_raw(),
            &vec![170, 255, 0, 85],
            "the first row at the bottom"
        );
        v.window = Some((10.0, 20.0));
        assert_eq!(
            v.shown_by(&bytes).window,
            (10.0, 20.0),
            "the file's own window"
        );
    }

    #[test]
    fn a_volume_that_may_be_a_ct_shows_in_a_tissue_s_window_only_by_choice() {
        let dir = crate::files::scratch_folder("medical-ct");
        let path = dir.join("ct.raw");
        // Three slices of air, water, 100 and 200 more for each slice.
        let mut bytes = vec![0; 4];
        for slice in 0..3_i16 {
            for value in [-1000, 0, 100, 200 + slice] {
                bytes.extend(value.to_le_bytes());
            }
        }
        std::fs::write(&path, &bytes).unwrap();
        let ct = volume(path.clone(), Voxel::I16, Packing::Raw);
        let shown = |volume: &Volume, contrast| {
            let (picture, greys) = slice(&path, volume, 2, &contrast, &|| true).unwrap();
            (picture.to_luma8().into_raw(), greys.unwrap())
        };
        let window = Window::between(0.0, 200.0);
        let (_, greys) = shown(&ct, Contrast::Tissue(window));
        assert_eq!(greys.units, Units::Unsaid);
        assert_ne!(greys.window, window, "chosen for another scan");
        let (picture, greys) = shown(&ct, Contrast::Own(window, greys.series));
        assert_eq!(picture, [0, 0, 128, 255]);
        assert!(!greys.named);
        assert_eq!(greys.range, (-1000.0, 202.0));
        // An MRI holds nothing below nothing.
        let mut other = ct;
        other.intercept = 1000.0;
        std::fs::write(&path, [&bytes[..], &[0]].concat()).unwrap();
        let (_, greys) = shown(&other, Contrast::File);
        assert_eq!(greys.units, Units::Other);
        assert_eq!(greys.window, Window::between(0.0, 1201.0));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn slices_play_on_from_one_another_and_round() {
        let dir = crate::files::scratch_folder("medical-play");
        let values: Vec<u8> = (0..12).map(|v| v * 20).collect();
        for packing in [Packing::Raw, Packing::Gzip] {
            let path = dir.join(format!("{packing:?}"));
            let mut bytes = vec![9; 4];
            if packing == Packing::Raw {
                bytes.extend(&values);
            } else {
                let mut encoder =
                    flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
                std::io::Write::write_all(&mut encoder, &values).unwrap();
                bytes.extend(encoder.finish().unwrap());
            }
            std::fs::write(&path, bytes).unwrap();
            let volume = volume(path.clone(), Voxel::U8, packing);
            let mut slices = Slices::new(&path, volume.clone(), Contrast::File);
            for n in [1, 2, 0, 1] {
                let played = slices.picture(n, &|| true).unwrap().0;
                let stepped = slice(&path, &volume, n, &Contrast::File, &|| true)
                    .unwrap()
                    .0;
                assert_eq!(played.as_bytes(), stepped.as_bytes(), "{packing:?} {n}");
            }
            assert!(slices.picture(3, &|| true).is_err(), "past the last");
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_volume_too_large_or_empty_is_refused() {
        let mut v = volume(PathBuf::new(), Voxel::U8, Packing::Raw);
        assert!(v.clone().checked(100).is_ok());
        v.size = [200, 2, 1, 1];
        assert!(v.clone().checked(100).is_err());
        v.size = [2, 0, 1, 1];
        assert!(v.clone().checked(100).is_err());
        v.size = [30_000, 30_000, 30_000, 1];
        assert!(v.clone().checked(32_768).is_err());
        v.size = [8_192, 8_192, 1, 1];
        v.voxel = Voxel::F64;
        assert!(v.clone().checked(32_768).is_err(), "a slice of 512 MiB");
        v.size = [4, 4, 6, 4];
        assert_eq!(
            v.middle(),
            2 * 6 + 3,
            "the middle slice of the middle volume"
        );
    }

    #[test]
    fn a_data_file_lies_beside_its_header() {
        let header = Path::new("/scans/head.nhdr");
        assert_eq!(
            beside(header, "head.raw.gz").unwrap(),
            Path::new("/scans/head.raw.gz")
        );
        for name in [
            "../x",
            "/etc/passwd",
            "a/b",
            "..",
            "",
            "a\\b",
            "D:wallet.dat",
            ".",
        ] {
            assert!(beside(header, name).is_err(), "{name}");
        }
    }
}
