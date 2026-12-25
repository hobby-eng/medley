//! The slices of a DICOM series put in their order through the body: the frames of one file
//! that says where each lies, or the files beside it that belong to the same series.
use super::axes::{Axes, across, cross};
use super::body::{Stop, Take};
use super::sets::{Lying, Slice, by_number, of_the_chosen};
use crate::media::contrast::{Contrast, Greys};
use crate::media::dicom::{
    self,
    gauge::GreyFrames,
    place::{self, Frames, Placed, placed},
};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The most files of a folder looked at, and the most of its series put together.
const MOST_LOOKED_AT: usize = 50_000;
const MOST_FILES: usize = 5_000;
/// How much of a file is read for what it says before its pixels: most say it in the first.
const HEADS: [u64; 3] = [64 * 1024, dicom::FACTS, 16 * 1024 * 1024];

/// The slices of a volume in their order.
pub struct Stack {
    pub slices: Vec<(Arc<PathBuf>, usize)>,
    /// The columns and rows of each.
    pub size: (usize, usize),
    pub axes: Axes,
    /// The files say where the slices lie, and so to which side they follow one another.
    pub lie: bool,
    /// The number of the slice that was chosen.
    pub chosen: usize,
    /// The lowest value is the lightest.
    pub light: bool,
    pub greys: Greys,
    pub notes: Vec<String>,
    /// The file last read, for the next of its frames.
    last: Option<(Arc<PathBuf>, Vec<u8>)>,
}

impl Stack {
    /// Hands `take` the values of each slice in turn, row after row.
    pub(super) fn read(&mut self, take: &mut Take<'_>) -> Result<(), Stop> {
        for of_file in self.slices.chunk_by(|(a, _), (b, _)| a == b) {
            let path = &of_file[0].0;
            if self.last.as_ref().is_none_or(|(last, _)| last != path) {
                let bytes = whole(path)?;
                self.last = Some((path.clone(), bytes));
            }
            let problem = || {
                format!(
                    "{} could not be read as grey values.",
                    crate::files::label(path)
                )
            };
            let frames = self
                .last
                .as_ref()
                .and_then(|(_, bytes)| GreyFrames::of(bytes))
                .ok_or_else(problem)?;
            for (_, frame) in of_file {
                take(frames.values(*frame).ok_or_else(problem)?.into_numbers())?;
            }
        }
        Ok(())
    }
}

/// The bytes of a file with all its frames, as far as Medley reads one, whatever its name.
fn whole(path: &Path) -> Result<Vec<u8>, String> {
    crate::files::read_head(path, crate::media::picture::MOST_OF_FRAMES)
}

/// What the file at `path` says of its frames, from as little of it as says it, or only which
/// series it is of; `None` for a file that is not DICOM or cannot be read.
fn look(path: &Path) -> Option<Result<Frames, String>> {
    let mark = crate::files::read_range(path, 0, 132).ok()?;
    if !dicom::is_dicom(&mark) {
        return None;
    }
    let mut series = None;
    for most in HEADS {
        let bytes = crate::files::read_head(path, most).ok()?;
        if let Some(frames) = placed(&bytes).ok().filter(|frames| frames.whole) {
            return Some(Ok(frames));
        }
        series = place::series(&bytes).or(series);
        if (bytes.len() as u64) < most {
            break;
        }
    }
    series.map(Err)
}

/// The slices beside a file that belong to its series.
#[derive(Default)]
struct Beside {
    slices: Vec<Slice>,
    /// Files that are copies of others, and those of no use for a volume.
    copies: usize,
    others: usize,
    /// The folder has more files than are looked at.
    cut: bool,
}

/// The other files of the folder of `path` that belong to the same series as it, whose `own`
/// frames it is given.
fn beside(path: &Path, own: &Frames, still: &dyn Fn() -> bool) -> Result<Beside, String> {
    let folder = path.parent().unwrap_or(Path::new("."));
    let entries =
        std::fs::read_dir(folder).map_err(|e| format!("{}: {e}", crate::files::label(folder)))?;
    let mut found = Beside::default();
    // A copy lies where its file does and has its number: files that were made to name no
    // patient may all have one identity.
    let same = |frames: &Frames| {
        let first = frames.placed.first();
        let bits = |numbers: Option<[f64; 3]>| numbers.map(|own| own.map(f64::to_bits));
        (
            frames.instance.clone(),
            bits(first.and_then(|placed| placed.at)),
            first.map(|placed| placed.number.to_bits()),
        )
    };
    let mut seen = HashSet::from([same(own)]);
    for (n, entry) in entries.flatten().enumerate() {
        if !still() {
            return Err("The planes were closed.".into());
        }
        if n == MOST_LOOKED_AT {
            found.cut = true;
            break;
        }
        let other = entry.path();
        if other == path || !entry.file_type().is_ok_and(|kind| kind.is_file()) {
            continue;
        }
        let frames = match look(&other) {
            Some(Ok(frames)) if frames.series == own.series => frames,
            Some(Err(series)) if series == own.series => {
                found.others += 1;
                continue;
            }
            _ => continue,
        };
        if !frames.instance.is_empty() && !seen.insert(same(&frames)) {
            found.copies += 1;
            continue;
        }
        // A file of many frames is a volume of its own.
        let [placed] = frames.placed.as_slice() else {
            found.others += 1;
            continue;
        };
        if !frames.grey || frames.said != 1 {
            found.others += 1;
            continue;
        }
        if found.slices.len() + 1 >= MOST_FILES {
            return Err("The series has more files than Medley puts together.".into());
        }
        found.slices.push(Slice {
            path: Arc::new(other),
            placed: placed.clone(),
        });
    }
    Ok(found)
}

impl Beside {
    /// What to say of the files that are left out, `unlike` ones of the slices among them.
    fn notes(&self, unlike: usize) -> Vec<String> {
        let mut notes = Vec::new();
        match self.copies {
            0 => {}
            1 => notes.push("1 file is a copy of another and is left out.".into()),
            n => notes.push(format!("{n} files are copies of others and are left out.")),
        }
        let why = "of another size, cut another way or kept in a way Medley does not read";
        match self.others + unlike {
            0 => {}
            1 => notes.push(format!(
                "1 more file of the series is left out: it is {why}."
            )),
            n => notes.push(format!(
                "{n} more files of the series are left out: they are {why}."
            )),
        }
        if self.cut {
            notes.push(format!(
                "The folder holds more than {MOST_LOOKED_AT} files: slices may be missing."
            ));
        }
        notes
    }
}

/// How far apart two slices lie at least: places a rounding apart are one, and a microscope's
/// slices lie closer than a scanner's.
fn hair(placed: &Placed) -> f64 {
    placed
        .spacing
        .map_or(0.01, |(across, down)| across.min(down) * 0.1)
        .min(0.01)
}

/// Whether both frames are cut the same way and are of one size.
fn alike(a: &Placed, b: &Placed) -> bool {
    let turned = match (a.towards, b.towards) {
        (Some(a), Some(b)) => a.iter().zip(&b).all(|(a, b)| across(*a, *b) > 0.999),
        (None, None) => true,
        _ => false,
    };
    a.size == b.size && turned
}

/// Whether the DICOM file has frames that lie in the body, or is a slice of a series of such.
pub fn may_be(bytes: &[u8]) -> bool {
    placed(bytes).is_ok_and(|frames| {
        let mut places = frames.placed.iter().map(Placed::along);
        let first = places.next().flatten();
        frames.grey
            && match (first, frames.said) {
                (first, 1) => first.is_some() && !frames.series.is_empty(),
                // Frames all at one place are one slice again and again.
                (Some(first), _) => places.any(|place| {
                    place.is_some_and(|place| (place - first).abs() >= hair(&frames.placed[0]))
                }),
                // Those that follow one another in time, as an ultrasound's, make no body.
                (None, _) => frames.placed.len() > 1 && dicom::pace(bytes).is_none(),
            }
    })
}

/// The slices of the volume that frame `frame` of the DICOM file at `path` belongs to.
pub fn of(path: &Path, frame: usize, still: &dyn Fn() -> bool) -> Result<Stack, String> {
    let bytes = whole(path)?;
    if !dicom::is_dicom(&bytes) {
        return Err("The three planes are for scans of many slices.".into());
    }
    let frames = placed(&bytes)?;
    if !frames.grey {
        return Err(
            "The three planes need grey values, which this file does not keep in a way Medley \
             reads."
                .into(),
        );
    }
    let limits = (super::SIDE, u64::MAX);
    let (_, greys) = dicom::decode_frame(&bytes, frame, limits, &Contrast::File)?;
    let greys = greys.ok_or("The three planes need grey values.")?;
    let mut notes = Vec::new();
    if frames.said > frames.placed.len() {
        notes.push(format!(
            "The file says it holds {} slices; the first {} are shown.",
            frames.said,
            frames.placed.len()
        ));
    }
    let own = Arc::new(path.to_path_buf());
    let mut slices: Vec<Slice> = frames
        .placed
        .iter()
        .map(|placed| Slice {
            path: own.clone(),
            placed: placed.clone(),
        })
        .collect();
    let chosen = slices.get(frame).ok_or("No such frame.")?.clone();
    if frames.said == 1 && frames.series.is_empty() {
        return Err("This is one slice, and its file names no series it belongs to.".into());
    }
    let mut others = if frames.said == 1 {
        beside(path, &frames, still)?
    } else {
        Beside::default()
    };
    slices.append(&mut others.slices);
    let all = slices.len();
    slices.retain(|slice| alike(&slice.placed, &chosen.placed));
    notes.extend(others.notes(all - slices.len()));
    let order = ordered(slices, &chosen)?;
    notes.extend(order.notes);
    let (slices, chosen_at) = (order.slices, order.chosen);
    let axes = laid(&chosen.placed, order.step);
    if let Some(lean) = lean(&slices).filter(|_| order.lie)
        && lean > 3.0
    {
        notes.push(format!(
            "The scanner was tilted by {lean:.0}°: the planes across the slices lean as much."
        ));
    }
    Ok(Stack {
        chosen: chosen_at,
        slices: slices
            .into_iter()
            .map(|slice| (slice.path, slice.placed.frame))
            .collect(),
        size: chosen.placed.size,
        axes,
        lie: order.lie,
        light: frames.light,
        greys,
        notes,
        last: Some((own, bytes)),
    })
}

/// Slices in their order through the body.
struct Order {
    slices: Vec<Slice>,
    /// Which of them was chosen.
    chosen: usize,
    /// The millimetres from one to the next.
    step: Option<f64>,
    /// The files say where they lie, so which side the first is on is known.
    lie: bool,
    /// What is odd about them.
    notes: Vec<String>,
}

/// Puts the slices in their order: by where the files say they lie, else by how far apart they
/// say they are, else by their numbers. The slice chosen always stays.
fn ordered(slices: Vec<Slice>, chosen: &Slice) -> Result<Order, String> {
    /// What says how far along the way through them a slice lies.
    type Place = fn(&Placed) -> Option<f64>;
    let ways: [Place; 2] = [Placed::along, |placed| placed.location];
    // One slice without its place does not take it from the others.
    let known = ways.into_iter().position(|place| {
        let count = slices
            .iter()
            .filter(|slice| place(&slice.placed).is_some())
            .count();
        place(&chosen.placed).is_some() && count > 1 && 2 * count >= slices.len()
    });
    let Some(way) = known else {
        return by_numbers(slices, chosen);
    };
    let (lie, place) = (way == 0, ways[way]);
    let all = slices.len();
    let slices: Vec<Lying> = slices
        .into_iter()
        .filter_map(|slice| {
            Some(Lying {
                along: place(&slice.placed)?,
                slice,
            })
        })
        .collect();
    let mut notes = Vec::new();
    match all - slices.len() {
        0 => {}
        1 => notes.push("1 slice does not say where it lies and is left out.".into()),
        n => notes.push(format!(
            "{n} slices do not say where they lie and are left out."
        )),
    }
    if !lie {
        notes.push(
            "The files say how far apart the slices lie, not to which side: the sides of the \
             body are not named."
                .into(),
        );
    }
    let hair = hair(&chosen.placed);
    let (slices, said) = of_the_chosen(slices, chosen, hair);
    notes.extend(said);
    let mut gaps: Vec<f64> = slices
        .windows(2)
        .map(|pair| pair[1].along - pair[0].along)
        .collect();
    let slices = enough(slices.into_iter().map(|one| one.slice).collect())?;
    gaps.sort_by(f64::total_cmp);
    let step = gaps[gaps.len() / 2];
    let odd = gaps
        .iter()
        .any(|gap| (gap - step).abs() > (step * 0.1).max(2.0 * hair));
    if odd {
        notes.push(
            "The slices are not evenly apart, or some are missing: the planes across them are \
             not to scale there."
                .into(),
        );
    }
    Ok(Order {
        chosen: slices.iter().position(|one| one.is(chosen)).unwrap_or(0),
        slices,
        step: Some(step),
        lie,
        notes,
    })
}

/// The slices of the kind of the one chosen in the order of their numbers, where nothing says
/// how they lie.
fn by_numbers(mut slices: Vec<Slice>, chosen: &Slice) -> Result<Order, String> {
    let all = slices.len();
    let kin = chosen.placed.kin;
    slices.retain(|slice| slice.placed.kin[1..] == kin[1..]);
    slices.sort_by(by_number);
    // Numbers that begin anew with each acquisition tell the slices of one.
    let again = |slices: &[Slice]| {
        slices.windows(2).any(|pair| {
            pair[0].placed.number.total_cmp(&pair[1].placed.number) == std::cmp::Ordering::Equal
        })
    };
    if again(&slices) {
        slices.retain(|slice| slice.placed.kin[0] == kin[0]);
    }
    let mut notes = vec![
        "The files do not say where the slices lie: they are in the order of their numbers, and \
         the sides of the body are not named."
            .to_owned(),
    ];
    match all - slices.len() {
        0 => {}
        1 => notes.push("1 more slice of the series is of another kind and is left out.".into()),
        n => notes.push(format!(
            "{n} more slices of the series are of another kind and are left out."
        )),
    }
    let slices = enough(slices)?;
    Ok(Order {
        chosen: slices.iter().position(|one| one.is(chosen)).unwrap_or(0),
        slices,
        step: chosen.placed.apart,
        lie: false,
        notes,
    })
}

fn enough(slices: Vec<Slice>) -> Result<Vec<Slice>, String> {
    if slices.len() < 2 {
        return Err(
            "This is one slice: the folder holds no others of its series cut the same way, at \
             other places."
                .into(),
        );
    }
    Ok(slices)
}

/// The axes of the slices, `step` apart: they are taken to follow one another away from whoever
/// looks at them from the feet, or the front or the side, which only their places tell.
fn laid(chosen: &Placed, step: Option<f64>) -> Axes {
    let towards = chosen
        .towards
        .map(|[right, down]| [right, down, cross(right, down)]);
    let (x, y) = chosen.spacing.unwrap_or((0.0, 0.0));
    let axes = Axes::sized([x, y, step.unwrap_or(0.0)], towards);
    // Without sizes the ways still hold.
    Axes {
        towards: axes.towards.or(towards),
        ..axes
    }
}

/// How far the way from the first slice to the last lies from upright on them, in degrees.
fn lean(slices: &[Slice]) -> Option<f64> {
    let (first, last) = (slices.first()?, slices.last()?);
    let [right, down] = first.placed.towards?;
    let (a, b) = (first.placed.at?, last.placed.at?);
    let way = super::axes::unit([b[0] - a[0], b[1] - a[1], b[2] - a[2]])?;
    Some(
        across(way, cross(right, down))
            .abs()
            .clamp(0.0, 1.0)
            .acos()
            .to_degrees(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::dicom::place::tests::slice;
    use crate::media::dicom::tests::{ds, element};

    /// Files of these names in a new folder, which goes once `look` is done.
    fn among(name: &str, files: &[(&str, Vec<u8>)], look: impl FnOnce(&Path)) {
        let folder = crate::files::scratch_folder(name);
        for (name, bytes) in files {
            std::fs::write(folder.join(name), bytes).unwrap();
        }
        look(&folder);
        std::fs::remove_dir_all(folder).unwrap();
    }

    fn firsts(stack: &mut Stack) -> Vec<f32> {
        let mut firsts = Vec::new();
        let read = stack.read(&mut |values| {
            firsts.push(values[0]);
            Ok(())
        });
        assert!(read.is_ok());
        firsts
    }

    #[test]
    fn a_series_comes_together_by_the_places_of_its_slices() {
        let files = [
            // Named and numbered in no order.
            ("a.dcm", slice(1, 4.0, 40, &[])),
            ("b.dcm", slice(2, 0.0, 0, &[])),
            ("c", slice(9, 2.0, 20, &[])),
            ("d.dcm", slice(4, 6.0, 60, &[])),
            // The same place taken again later, another series, a slice cut another way and
            // files that are no slices.
            ("e.dcm", slice(5, 2.0, 99, &[ds(0x0020, 0x0012, "2")])),
            (
                "f.dcm",
                slice(6, 8.0, 99, &[element(0x0020, 0x000E, b"UI", b"1.2.4 ")]),
            ),
            (
                "g.dcm",
                slice(7, 8.0, 99, &[ds(0x0020, 0x0037, "0\\1\\0\\0\\0\\1")]),
            ),
            ("h.txt", b"nothing".to_vec()),
        ];
        among("series", &files, |folder| {
            let mut stack = of(&folder.join("a.dcm"), 0, &|| true).unwrap();
            assert_eq!(firsts(&mut stack), [0.0, 20.0, 40.0, 60.0]);
            assert_eq!((stack.size, stack.chosen), ((2, 2), 2));
            assert_eq!(stack.axes.steps, [0.5, 0.5, 2.0]);
            assert_eq!(stack.axes.laid(false), [(0, false), (1, false), (2, false)]);
            assert_eq!(stack.notes.len(), 2, "{:?}", stack.notes);
            assert!(stack.notes[0].starts_with("1 more file of the series"));
            assert!(stack.notes[1].starts_with("1 more slice of the series"));
            // Of the two at one place, the one taken with the slice chosen.
            let mut again = of(&folder.join("e.dcm"), 0, &|| true).unwrap();
            assert_eq!(firsts(&mut again), [0.0, 99.0, 40.0, 60.0]);
            assert!(of(&folder.join("a.dcm"), 0, &|| false).is_err(), "stopped");
            let alone = of(&folder.join("f.dcm"), 0, &|| true).err().unwrap();
            assert!(alone.starts_with("This is one slice"), "{alone}");
        });
    }

    #[test]
    fn what_is_odd_about_a_series_is_said() {
        let files = [
            ("a.dcm", slice(1, 0.0, 0, &[])),
            ("b.dcm", slice(2, 1.0, 1, &[])),
            ("c.dcm", slice(3, 2.0, 2, &[])),
            ("d.dcm", slice(4, 5.0, 3, &[])),
        ];
        among("series-gap", &files, |folder| {
            let stack = of(&folder.join("a.dcm"), 0, &|| true).unwrap();
            assert_eq!(stack.axes.steps[2], 1.0);
            assert!(stack.notes[0].contains("not evenly apart"));
        });
        // No places: the numbers order them, and the picture still has its sizes across.
        let bare = |number, value| {
            let nowhere = [ds(0x0020, 0x0032, ""), ds(0x0020, 0x0037, "")];
            slice(number, 0.0, value, &nowhere)
        };
        let files = [
            ("a.dcm", bare(3, 3)),
            ("b.dcm", bare(1, 1)),
            ("c.dcm", bare(2, 2)),
        ];
        among("series-bare", &files, |folder| {
            let mut stack = of(&folder.join("a.dcm"), 0, &|| true).unwrap();
            assert_eq!(firsts(&mut stack), [1.0, 2.0, 3.0]);
            assert_eq!((stack.chosen, stack.lie), (2, false));
            assert!(stack.notes[0].contains("in the order of their numbers"));
        });
        // A gantry tilted: each slice lies a little further to the front than the one below.
        let tilted = |number: u16, up: f64| {
            let at = format!("0\\{}\\{up}", up * 0.2);
            slice(number, 0.0, 0, &[ds(0x0020, 0x0032, &at)])
        };
        let files = [("a.dcm", tilted(1, 0.0)), ("b.dcm", tilted(2, 5.0))];
        among("series-tilt", &files, |folder| {
            let stack = of(&folder.join("a.dcm"), 0, &|| true).unwrap();
            assert!(
                stack.notes[0].contains("tilted by 11°"),
                "{:?}",
                stack.notes
            );
        });
    }

    #[test]
    fn a_scan_of_a_body_is_known() {
        assert!(may_be(&slice(1, 0.0, 0, &[])));
        let alone = slice(1, 0.0, 0, &[element(0x0020, 0x000E, b"UI", b"")]);
        assert!(!may_be(&alone), "of no series");
        assert!(!may_be(&slice(1, 0.0, 0, &[ds(0x0020, 0x0032, "")])));
        assert!(!may_be(b"nothing"));
        // Frames of one place, again and again, are no body; a dose says how far apart its lie.
        let frames = |more: &[Vec<u8>]| {
            let mut own = vec![element(0x0028, 0x0008, b"IS", b"2 ")];
            own.extend_from_slice(more);
            let mut bytes = slice(1, 0.0, 5, &own);
            bytes.truncate(bytes.len() - 12);
            bytes.extend([16, 0, 0, 0]);
            bytes.extend(5_i16.to_le_bytes().repeat(8));
            bytes
        };
        assert!(!may_be(&frames(&[])));
        let dose = frames(&[ds(0x3004, 0x000C, "0\\2.5")]);
        assert!(may_be(&dose));
        let lie: Vec<_> = placed(&dose)
            .unwrap()
            .placed
            .iter()
            .map(Placed::along)
            .collect();
        assert_eq!(lie, [Some(0.0), Some(2.5)]);
    }

    #[test]
    fn the_volume_of_the_slice_chosen_is_shown() {
        // Two weightings, one after the other, all of one acquisition.
        let files: Vec<(String, Vec<u8>)> = (0..8_u16)
            .map(|n| {
                let value = i16::try_from(n + if n < 4 { 0 } else { 1000 }).unwrap();
                let bytes = slice(n + 1, f64::from(n % 4), value, &[]);
                (format!("{n}.dcm"), bytes)
            })
            .collect();
        let files: Vec<(&str, Vec<u8>)> = files
            .iter()
            .map(|(name, bytes)| (name.as_str(), bytes.clone()))
            .collect();
        among("series-kinds", &files, |folder| {
            let mut stack = of(&folder.join("7.dcm"), 0, &|| true).unwrap();
            assert_eq!(firsts(&mut stack), [1004.0, 1005.0, 1006.0, 1007.0]);
            assert_eq!(stack.chosen, 3);
            assert!(stack.notes[0].contains("number 2,"), "{:?}", stack.notes);
            let mut stack = of(&folder.join("1.dcm"), 0, &|| true).unwrap();
            assert_eq!(firsts(&mut stack), [0.0, 1.0, 2.0, 3.0]);
        });
    }

    #[test]
    fn sides_are_named_only_where_every_slice_says_where_it_lies() {
        // Numbered from the head down; one of them has no place.
        let nowhere = [ds(0x0020, 0x0032, "")];
        let files = [
            ("a.dcm", slice(1, 40.0, 4, &[])),
            ("b.dcm", slice(2, 30.0, 3, &[])),
            ("c.dcm", slice(3, 0.0, 9, &nowhere)),
            ("d.dcm", slice(4, 10.0, 1, &[])),
        ];
        among("series-nowhere", &files, |folder| {
            let mut stack = of(&folder.join("a.dcm"), 0, &|| true).unwrap();
            assert_eq!(firsts(&mut stack), [1.0, 3.0, 4.0]);
            assert!(stack.lie);
            assert!(stack.notes[0].contains("left out"), "{:?}", stack.notes);
            // The one without a place chosen: only the numbers order them all.
            let mut stack = of(&folder.join("c.dcm"), 0, &|| true).unwrap();
            assert_eq!(firsts(&mut stack), [4.0, 3.0, 9.0, 1.0]);
            assert_eq!((stack.lie, stack.chosen), (false, 2));
        });
        // How far apart, but not to which side.
        let location = |number: u16, at: &str, value: i16| {
            let more = [ds(0x0020, 0x0032, ""), ds(0x0020, 0x1041, at)];
            slice(number, 0.0, value, &more)
        };
        let files = [
            ("a.dcm", location(1, "6", 1)),
            ("b.dcm", location(2, "3", 2)),
            ("c.dcm", location(3, "0", 3)),
        ];
        among("series-location", &files, |folder| {
            let mut stack = of(&folder.join("a.dcm"), 0, &|| true).unwrap();
            assert_eq!(firsts(&mut stack), [3.0, 2.0, 1.0]);
            assert_eq!((stack.lie, stack.axes.steps[2]), (false, 3.0));
            assert!(stack.notes[0].contains("not named"), "{:?}", stack.notes);
        });
    }

    #[test]
    fn slices_a_few_thousandths_apart_are_slices_still() {
        let fine = ds(0x0028, 0x0030, "0.009\\0.009");
        let files: Vec<(String, Vec<u8>)> = (0..6_u16)
            .map(|n| {
                let bytes = slice(
                    n,
                    f64::from(n) * 0.009,
                    i16::try_from(n).unwrap(),
                    std::slice::from_ref(&fine),
                );
                (format!("{n}.dcm"), bytes)
            })
            .collect();
        let files: Vec<(&str, Vec<u8>)> = files
            .iter()
            .map(|(name, bytes)| (name.as_str(), bytes.clone()))
            .collect();
        among("series-fine", &files, |folder| {
            let stack = of(&folder.join("0.dcm"), 0, &|| true).unwrap();
            assert_eq!(stack.slices.len(), 6);
            assert!((stack.axes.steps[2] - 0.009).abs() < 1e-9);
            assert!(stack.notes.is_empty(), "{:?}", stack.notes);
        });
    }

    #[test]
    fn copies_and_files_of_no_use_are_said() {
        let named = |number: u16, uid: &[u8], more: &[Vec<u8>]| {
            let mut all = vec![element(0x0008, 0x0018, b"UI", uid)];
            all.extend_from_slice(more);
            slice(
                number,
                f64::from(number),
                i16::try_from(number).unwrap(),
                &all,
            )
        };
        let long = element(0x0009, 0x0010, b"UN", &vec![0; 2_000_000]);
        let files = [
            ("1.dcm", named(1, b"1.1 ", &[])),
            ("2.dcm", named(2, b"1.2 ", &[])),
            ("2 (copy).dcm", named(2, b"1.2 ", &[])),
            ("3.dcm", named(3, b"1.3 ", &[long])),
            // Of another size, and with no plane at all.
            ("4.dcm", named(4, b"1.4 ", &[ds(0x0020, 0x0037, "1\\0\\0")])),
        ];
        among("series-copies", &files, |folder| {
            for chosen in ["2.dcm", "2 (copy).dcm"] {
                let mut stack = of(&folder.join(chosen), 0, &|| true).unwrap();
                assert_eq!(firsts(&mut stack), [1.0, 2.0, 3.0]);
                assert_eq!(stack.notes.len(), 2, "{:?}", stack.notes);
                assert!(stack.notes[0].contains("copy of another"));
                assert!(stack.notes[1].starts_with("1 more file"));
            }
        });
    }

    #[test]
    fn files_that_all_have_one_identity_are_no_copies() {
        let uid = element(0x0008, 0x0018, b"UI", b"1.1 ");
        let file = |n: u16| {
            let value = i16::try_from(n).unwrap();
            slice(n, f64::from(n), value, std::slice::from_ref(&uid))
        };
        let files = [("1.dcm", file(1)), ("2.dcm", file(2)), ("3.dcm", file(3))];
        among("series-one-identity", &files, |folder| {
            let mut stack = of(&folder.join("2.dcm"), 0, &|| true).unwrap();
            assert_eq!(firsts(&mut stack), [1.0, 2.0, 3.0]);
            assert!(stack.notes.is_empty(), "{:?}", stack.notes);
        });
    }
}
