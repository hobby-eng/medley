//! A volume of slices as the medical formats hold one: its size, the type of its values and where
//! they lie, and one slice of it as a picture, its values brought into view by a window shared by
//! every slice of the volume.
use super::scale::Scale;
use super::values::Values;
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
        let label = crate::files::label(&self.data);
        let error = |e: std::io::Error| format!("{label}: {e}");
        let (mut file, _) = crate::files::open_regular(&self.data)?;
        std::io::Seek::seek(&mut file, std::io::SeekFrom::Start(self.offset)).map_err(error)?;
        let file = std::io::BufReader::new(file);
        let mut unpacked: Box<dyn Read> = match self.packing {
            Packing::Gzip => Box::new(flate2::bufread::MultiGzDecoder::new(file)),
            _ => Box::new(flate2::bufread::ZlibDecoder::new(file)),
        };
        // Passed over in steps, so another photo or slice asked for stops it.
        let mut left = skip;
        let step = 16u64 << 20;
        while left > 0 {
            if !still() {
                return Err("Another photo was chosen.".into());
            }
            let now = left.min(step);
            let passed = std::io::copy(&mut (&mut unpacked).take(now), &mut std::io::sink())
                .map_err(error)?;
            if passed < now {
                return Err("The file ends before that slice.".into());
            }
            left -= now;
        }
        let mut bytes = vec![0; length];
        unpacked
            .read_exact(&mut bytes)
            .map_err(|_| "The file ends before that slice.".to_owned())?;
        Ok(bytes)
    }

    /// The value at place `at` of a slice as shown, scaled.
    fn value(&self, bytes: &[u8], at: usize) -> f64 {
        let size = self.voxel.size();
        self.slope * self.voxel.value(&bytes[at * size..], self.big_endian) + self.intercept
    }

    /// The values of slice `n`, from 0, row after row as it is shown; `None` for colours.
    pub fn values(&self, n: usize, still: &dyn Fn() -> bool) -> Result<Option<Values>, String> {
        if n >= self.slices() {
            return Err("No such slice.".into());
        }
        if self.voxel == Voxel::Rgb {
            return Ok(None);
        }
        let bytes = self.read_slice(n, still)?;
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
            .map(|at| self.value(&bytes, at) as f32)
            .collect();
        Ok(Some(Values::wide(width, numbers, String::new())))
    }

    /// The window for every slice: the file's own, else the values of `middle` from its
    /// 0.5th to its 99.5th percentile, so a few bright or dark values do not grey the rest.
    fn window(&self, middle: &[u8]) -> (f64, f64) {
        if let Some((low, high)) = self.window.filter(|(low, high)| low < high) {
            return (low, high);
        }
        let count = middle.len() / self.voxel.size();
        let step = count.div_ceil(SAMPLE).max(1);
        let mut values: Vec<f64> = (0..count)
            .step_by(step)
            .map(|at| self.value(middle, at))
            .filter(|value| value.is_finite())
            .collect();
        if values.is_empty() {
            return (0.0, 1.0);
        }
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
        if low < high {
            (low, high)
        } else {
            (low, low + 1.0)
        }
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

/// The window found for a volume, and its header and data files as they were then.
#[derive(Clone, PartialEq)]
struct Stamp {
    path: PathBuf,
    header: Option<(u64, std::time::SystemTime)>,
    data: Option<(u64, std::time::SystemTime)>,
}

/// The windows last found, the newest last, so stepping through a volume's slices keeps the
/// brightness its middle one set while thumbnails of others are made.
static WINDOWS: std::sync::Mutex<Vec<(Stamp, (f64, f64))>> = std::sync::Mutex::new(Vec::new());

/// How many windows are kept.
const KEPT: usize = 8;

/// Slice `n` of the volume at `path`, from 0, as a picture.
pub fn slice(
    path: &Path,
    volume: &Volume,
    n: usize,
    still: &dyn Fn() -> bool,
) -> Result<DynamicImage, String> {
    if n >= volume.slices() {
        return Err("No such slice.".into());
    }
    let stamp_of = |file: &Path| {
        std::fs::metadata(file)
            .and_then(|meta| Ok((meta.len(), meta.modified()?)))
            .ok()
    };
    let stamp = Stamp {
        path: path.to_path_buf(),
        header: stamp_of(path),
        data: stamp_of(&volume.data),
    };
    // A window used moves to the end, so the volume being stepped through keeps its own while
    // thumbnails of others are made.
    let kept = WINDOWS.lock().ok().and_then(|mut kept| {
        let at = kept.iter().position(|(known, _)| *known == stamp)?;
        let found = kept.remove(at);
        let window = found.1;
        kept.push(found);
        Some(window)
    });
    let middle = volume.middle();
    // The middle slice is read for the window and let go before the slice shown is read.
    let (window, bytes) = match kept {
        Some(window) => (window, None),
        None => {
            let read = volume.read_slice(middle, still)?;
            let window = volume.window(&read);
            if let Ok(mut kept) = WINDOWS.lock() {
                kept.retain(|(known, _)| known.path != path);
                if kept.len() >= KEPT {
                    kept.remove(0);
                }
                kept.push((stamp, window));
            }
            (window, (n == middle).then_some(read))
        }
    };
    let bytes = match bytes {
        Some(bytes) => bytes,
        None => volume.read_slice(n, still)?,
    };
    Ok(volume.picture(&bytes, window))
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
        let window = v.window(&bytes);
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
        assert_eq!(v.window(&bytes), (10.0, 20.0), "the file's own window");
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
