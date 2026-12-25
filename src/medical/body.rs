//! A whole volume held in memory, so that it can be cut any way: read from a file of slices, or
//! from the files of a DICOM series beside the one chosen. Values are kept in two bytes where
//! they fit, and a volume larger than Medley holds is made smaller across its slices.
use super::axes::{Axes, Laid};
use super::scale::Source;
use super::{series, volume};
use crate::media::contrast::{Contrast, Greys, Window};
use std::path::Path;

/// The most memory the values of a volume take.
const MOST_BYTES: usize = 512 << 20;

/// The values, each slice after the one before it, row after row.
#[derive(Clone, Debug, PartialEq)]
pub enum Store {
    /// Whole numbers that fit, as most scans have them.
    Narrow(Vec<i16>),
    Wide(Vec<f32>),
}

impl Store {
    pub fn get(&self, at: usize) -> f32 {
        match self {
            Self::Narrow(values) => values.get(at).map_or(f32::NAN, |&value| f32::from(value)),
            Self::Wide(values) => values.get(at).copied().unwrap_or(f32::NAN),
        }
    }
}

/// The values do not fit two bytes each, and four are more than Medley holds.
struct TooWide;

/// Why the reading of a volume ended early.
pub(super) enum Stop {
    /// It is read again with four bytes for each value.
    TooWide,
    Failed(String),
}

impl From<String> for Stop {
    fn from(error: String) -> Self {
        Self::Failed(error)
    }
}

/// A volume as it is filled, slice by slice.
struct Filling {
    store: Store,
    /// Columns, rows and slices kept.
    size: [usize; 3],
    /// How many columns, and rows, of the file one kept is the mean of.
    by: usize,
    /// The lowest and the highest value of all slices so far.
    range: (f64, f64),
}

/// The value in two bytes, where it is a whole number that fits.
fn short(value: f32) -> Option<i16> {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "one that is not kept whole does not come back"
    )]
    let short = value as i16;
    (f32::from(short) == value).then_some(short)
}

impl Filling {
    /// Room for `size` values, `wide` where four bytes each are known to be needed.
    fn new([width, height, slices]: [usize; 3], wide: bool) -> Result<Self, String> {
        let each = if wide { 4 } else { 2 };
        let fits = |by: usize| {
            let (width, height) = (width.div_ceil(by), height.div_ceil(by));
            [width, height, slices]
                .iter()
                .try_fold(each, |all: usize, &n| all.checked_mul(n))
                .is_some_and(|all| all <= MOST_BYTES)
        };
        let by = (1..=64)
            .find(|&by| fits(by))
            .ok_or("The volume is larger than Medley holds at once.")?;
        Ok(Self {
            store: if wide {
                Store::Wide(Vec::new())
            } else {
                Store::Narrow(Vec::new())
            },
            size: [width.div_ceil(by), height.div_ceil(by), slices],
            by,
            range: (f64::INFINITY, f64::NEG_INFINITY),
        })
    }

    /// Adds the slice of these values, `width` in a row.
    fn add(&mut self, width: usize, values: Vec<f32>) -> Result<(), TooWide> {
        for value in values.iter().copied().filter(|value| value.is_finite()) {
            self.range.0 = self.range.0.min(f64::from(value));
            self.range.1 = self.range.1.max(f64::from(value));
        }
        if let Store::Narrow(kept) = &self.store
            && values.iter().any(|&value| short(value).is_none())
        {
            if self.size.iter().product::<usize>().saturating_mul(4) > MOST_BYTES {
                return Err(TooWide);
            }
            self.store = Store::Wide(kept.iter().map(|&value| f32::from(value)).collect());
        }
        let values = if self.by == 1 {
            values
        } else {
            self.smaller(width, &values)
        };
        match &mut self.store {
            // The mean of such values, rounded, is one of them.
            Store::Narrow(kept) => {
                kept.extend(values.iter().map(|&value| short(value).unwrap_or_default()));
            }
            Store::Wide(kept) => kept.extend(values),
        }
        Ok(())
    }

    /// The means of the squares of `by` values each way.
    fn smaller(&self, width: usize, values: &[f32]) -> Vec<f32> {
        let rows: Vec<&[f32]> = values.chunks(width.max(1)).collect();
        rows.chunks(self.by)
            .flat_map(|rows| {
                (0..width).step_by(self.by).map(|from| {
                    let to = (from + self.by).min(width);
                    let (mut sum, mut count) = (0.0_f64, 0_u32);
                    for value in rows.iter().flat_map(|row| &row[from..to.min(row.len())]) {
                        if value.is_finite() {
                            sum += f64::from(*value);
                            count += 1;
                        }
                    }
                    #[expect(clippy::cast_possible_truncation, reason = "a mean of such values")]
                    let mean = (sum / f64::from(count)) as f32;
                    // Whole numbers stay whole, and so in two bytes.
                    if matches!(self.store, Store::Narrow(_)) {
                        mean.round()
                    } else {
                        mean
                    }
                })
            })
            .collect()
    }
}

/// A volume and what is known of it.
#[derive(Clone, Debug)]
pub struct Body {
    /// Its columns, rows and slices, as they are kept.
    pub size: [usize; 3],
    pub store: Store,
    pub axes: Axes,
    /// Which axis runs towards the left, the back and the head.
    pub laid: Laid,
    /// The files say to which side of the body each axis runs.
    pub sided: bool,
    /// The slice that was chosen.
    pub chosen: usize,
    /// The lowest value is the lightest, as the file means it.
    pub light: bool,
    /// How the frame chosen shows by itself and whether the values are Hounsfield units; the
    /// range is that of all slices.
    pub greys: Greys,
    /// What the person should know of how it was put together.
    pub notes: Vec<String>,
}

/// A volume to be read: where each slice's values come from.
trait Slices {
    fn size(&self) -> [usize; 3];
    /// Hands `take` the values of each slice in turn, row after row.
    fn each(&mut self, still: &dyn Fn() -> bool, take: &mut Take<'_>) -> Result<(), Stop>;
}

/// What takes the values of a slice.
pub(super) type Take<'a> = dyn FnMut(Vec<f32>) -> Result<(), Stop> + 'a;

struct FromVolume<'a> {
    volume: &'a volume::Volume,
    slices: volume::Slices,
    /// The first slice of the volume in time that is read.
    from: usize,
}

impl Slices for FromVolume<'_> {
    fn size(&self) -> [usize; 3] {
        let [width, height, slices, _] = self.volume.size;
        [width, height, slices]
    }

    fn each(&mut self, still: &dyn Fn() -> bool, take: &mut Take<'_>) -> Result<(), Stop> {
        for n in 0..self.size()[2] {
            let bytes = self.slices.bytes(self.from + n, still)?;
            take(self.volume.numbers(&bytes))?;
        }
        Ok(())
    }
}

impl Slices for series::Stack {
    fn size(&self) -> [usize; 3] {
        [self.size.0, self.size.1, self.slices.len()]
    }

    fn each(&mut self, _: &dyn Fn() -> bool, take: &mut Take<'_>) -> Result<(), Stop> {
        self.read(take)
    }
}

/// Reads every slice; `progress` hears how many of them are in.
fn fill(
    slices: &mut dyn Slices,
    wide: bool,
    still: &dyn Fn() -> bool,
    progress: &dyn Fn(usize, usize),
) -> Result<Filling, String> {
    let size = slices.size();
    let mut wide = wide;
    loop {
        let mut filling = Filling::new(size, wide)?;
        let mut n = 0;
        progress(0, size[2]);
        let read = slices.each(still, &mut |values| {
            if !still() {
                return Err(Stop::Failed("The planes were closed.".into()));
            }
            if values.len() != size[0] * size[1] {
                return Err(Stop::Failed(
                    "A slice is not as large as the others.".into(),
                ));
            }
            filling
                .add(size[0], values)
                .map_err(|TooWide| Stop::TooWide)?;
            n += 1;
            progress(n, size[2]);
            Ok(())
        });
        match read {
            Ok(()) => return Ok(filling),
            Err(Stop::TooWide) if !wide => wide = true,
            Err(Stop::TooWide) => {
                return Err("The volume is larger than Medley holds at once.".into());
            }
            Err(Stop::Failed(error)) => return Err(error),
        }
    }
}

/// Whether the grey picture of `frames` frames that the file holds may be cut in three planes:
/// a volume, or a DICOM file whose frames lie in the body, or that belongs to a series of such.
pub fn may_be(path: &Path, bytes: &[u8], frames: usize) -> bool {
    super::is_volume(path) && frames > 1
        || crate::media::dicom::is_dicom(bytes) && series::may_be(bytes)
}

/// The volume the file at `path` holds or belongs to, frame `frame` of it, from 0, chosen.
pub fn read(
    path: &Path,
    frame: usize,
    still: &dyn Fn() -> bool,
    progress: &dyn Fn(usize, usize),
) -> Result<Body, String> {
    let (filling, mut axes, upward, chosen, light, sided, mut greys, mut notes) =
        if super::is_volume(path) {
            let volume = super::header(path)?;
            if volume.voxel == volume::Voxel::Rgb {
                return Err("The three planes need grey values; this volume is in colour.".into());
            }
            let [_, _, slices, times] = volume.size;
            let time = (frame / slices.max(1)).min(times - 1);
            let (_, greys) = volume::slice(path, &volume, frame, &Contrast::File, still)?;
            let greys = greys.ok_or("The three planes need grey values.")?;
            let mut from = FromVolume {
                volume: &volume,
                slices: volume::Slices::new(path, volume.clone(), Contrast::File),
                from: time * slices,
            };
            let filling = fill(&mut from, !volume.whole(), still, progress)?;
            let mut notes = Vec::new();
            if times > 1 {
                notes.push(format!("Volume {} of {times} in time.", time + 1));
            }
            if volume.scale.source == Source::Unnamed {
                notes.push("The file names no unit of length: millimetres, as is usual.".into());
            }
            let chosen = frame % slices.max(1);
            let (axes, upward) = (volume.axes, volume.upward);
            let sided = axes.towards.is_some();
            (filling, axes, upward, chosen, false, sided, greys, notes)
        } else {
            let mut stack = series::of(path, frame, still)?;
            let filling = fill(&mut stack, false, still, progress)?;
            let (axes, chosen, light) = (stack.axes, stack.chosen, stack.light);
            let sided = stack.lie && axes.towards.is_some();
            let mut greys = stack.greys;
            // Where the file names no window, its picture goes from its own darkest value to its
            // lightest; the planes go over those of every slice.
            if !greys.named && filling.range.0 <= filling.range.1 {
                greys.window = Window::over(filling.range);
            }
            (
                filling,
                axes,
                false,
                chosen,
                light,
                sided,
                greys,
                stack.notes,
            )
        };
    if filling.range.0 <= filling.range.1 {
        greys.range = filling.range;
    }
    if filling.size.iter().any(|&n| n < 2) {
        return Err("There are not enough slices for three planes.".into());
    }
    if filling.by > 1 {
        #[expect(clippy::cast_precision_loss, reason = "at most 64")]
        let by = filling.by as f64;
        axes.steps[0] *= by;
        axes.steps[1] *= by;
        notes.push(format!(
            "Shown at 1/{by} of its size across the slices, to fit the memory."
        ));
    }
    let aslant = axes.aslant();
    if aslant > 10.0 {
        notes.push(format!(
            "The scan lies aslant by {aslant:.0}°: the planes follow it, not the body."
        ));
    }
    Ok(Body {
        size: filling.size,
        store: filling.store,
        axes,
        laid: axes.laid(upward),
        sided,
        chosen,
        light,
        greys,
        notes,
    })
}

impl Body {
    /// The window `asked` comes to here.
    pub fn window(&self, asked: &Contrast) -> Window {
        asked
            .window(self.greys.units, &self.greys.series, self.greys.range)
            .unwrap_or(self.greys.window)
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::media::contrast::Units;

    /// A body of `size` whose axes run to the left, the back and the head by `steps`, of
    /// the values `value` gives.
    pub fn of(
        size: [usize; 3],
        steps: [f64; 3],
        value: impl Fn(usize, usize, usize) -> i16,
    ) -> Body {
        let mut values = Vec::new();
        for z in 0..size[2] {
            for y in 0..size[1] {
                values.extend((0..size[0]).map(|x| value(x, y, z)));
            }
        }
        let towards = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        let axes = Axes::sized(steps, Some(towards));
        Body {
            size,
            store: Store::Narrow(values),
            axes,
            laid: axes.laid(false),
            sided: true,
            chosen: 0,
            light: false,
            greys: Greys {
                window: Window::between(0.0, 100.0),
                range: (0.0, 100.0),
                units: Units::Other,
                series: String::new(),
                named: true,
            },
            notes: Vec::new(),
        }
    }

    #[test]
    fn values_are_kept_in_two_bytes_until_one_does_not_fit() {
        let mut filling = Filling::new([2, 2, 3], false).unwrap();
        let mut add = |values: [f32; 4]| filling.add(2, values.to_vec()).is_ok();
        assert!(add([0.0, -1000.0, 3000.0, 1.0]));
        assert!(add([1.0, 2.0, 0.5, 4.0]));
        assert!(add([1e6, f32::NAN, 0.0, 0.0]));
        let Store::Wide(kept) = &filling.store else {
            panic!("half a value is kept as it is");
        };
        assert_eq!(kept[..8], [0.0, -1000.0, 3000.0, 1.0, 1.0, 2.0, 0.5, 4.0]);
        assert_eq!(kept.len(), 12);
        // More than Medley holds is made smaller, and what then needs more room is read anew.
        let large = Filling::new([2048, 2048, 100], false).unwrap();
        assert_eq!((large.by, large.size), (2, [1024, 1024, 100]));
        let mut full = Filling::new([1000, 1000, 200], false).unwrap();
        assert_eq!(full.by, 1);
        assert!(full.add(1000, vec![0.5; 1_000_000]).is_err());
        // A part of a whole is not rounded away as a volume is made smaller.
        let mut large = Filling::new([2048, 2048, 100], false).unwrap();
        assert!(large.add(2048, vec![0.25; 2048 * 2048]).is_ok());
        assert_eq!(large.store.get(7), 0.25);
        let mut small = Filling::new([4, 2, 2], false).unwrap();
        small.by = 2;
        small.size = [2, 1, 2];
        assert!(small.add(4, vec![1.0; 8]).is_ok());
        assert!(small.add(4, vec![0.25; 8]).is_ok());
        assert_eq!(small.store, Store::Wide(vec![1.0, 1.0, 0.25, 0.25]));
        assert_eq!(small.range, (0.25, 1.0));
        assert!(Filling::new([usize::MAX, 2, 2], false).is_err());
    }

    #[test]
    fn a_smaller_slice_is_the_mean_of_the_larger() {
        let mut filling = Filling::new([3, 3, 1], true).unwrap();
        filling.by = 2;
        let values = [1.0, 3.0, 10.0, 5.0, 7.0, 20.0, 1.0, f32::NAN, 9.0];
        assert_eq!(filling.smaller(3, &values), [4.0, 15.0, 1.0, 9.0]);
    }
}
