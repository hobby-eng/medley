//! Where the frames of a DICOM file lie in the body, so that the files of a series, or the
//! frames of one file, come together as a volume. Directions and places are the standard's:
//! towards the patient's left, back and head, in millimetres.
use super::gauge::{FRAME_GROUPS, PIXEL_MEASURES, SHARED_GROUPS, SPACING};
use super::{
    BITS_ALLOCATED, Elements, Header, INSTANCE, PHOTOMETRIC, SAMPLES, SERIES, Syntax, Tag,
    held_frames, said_frames, text,
};
use crate::medical::axes::{Direction, across, cross, unit};
use crate::medical::scale::plausible;

const THICKNESS: Tag = (0x0018, 0x0050);
const APART: Tag = (0x0018, 0x0088);
const ECHO: Tag = (0x0018, 0x0086);
const DIFFUSION: Tag = (0x0018, 0x9087);
const ACQUISITION: Tag = (0x0020, 0x0012);
const NUMBER: Tag = (0x0020, 0x0013);
const POSITION: Tag = (0x0020, 0x0032);
const ORIENTATION: Tag = (0x0020, 0x0037);
const TIME: Tag = (0x0020, 0x0100);
const LOCATION: Tag = (0x0020, 0x1041);
/// How far each frame of a dose lies from the first, along the way through them.
const OFFSETS: Tag = (0x3004, 0x000C);
const PLANE_POSITION: Tag = (0x0020, 0x9113);
const PLANE_ORIENTATION: Tag = (0x0020, 0x9116);
/// What a frame says of its own of its acquisition and its time, its echo and its weighting.
const FRAME_CONTENT: Tag = (0x0020, 0x9111);
const FRAME_ACQUISITION: Tag = (0x0020, 0x9156);
const FRAME_TIME_INDEX: Tag = (0x0020, 0x9128);
const FRAME_ECHO: Tag = (0x0018, 0x9114);
const ECHO_TIME: Tag = (0x0018, 0x9082);
const FRAME_DIFFUSION: Tag = (0x0018, 0x9117);

/// One frame's size and place.
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    /// Its number in the file, from 0.
    pub frame: usize,
    /// Its columns and rows.
    pub size: (usize, usize),
    /// The millimetres from one value to the next along a row and down a column.
    pub spacing: Option<(f64, f64)>,
    /// Where a row and where a column run.
    pub towards: Option<[Direction; 2]>,
    /// Where its first value lies.
    pub at: Option<Direction>,
    /// How far along the direction through the slices it lies, as the file says it itself.
    pub location: Option<f64>,
    /// The millimetres to the next slice, as the file says it itself.
    pub apart: Option<f64>,
    /// What tells it from others at its place, in thousandths: its acquisition, its time, its
    /// echo and its weighting by diffusion.
    pub kin: [i64; 4],
    pub number: f64,
}

impl Placed {
    /// How far along the direction through the slices it lies.
    pub fn along(&self) -> Option<f64> {
        self.towards
            .zip(self.at)
            .map(|([right, down], at)| across(cross(right, down), at))
    }
}

/// What a file says of the frames it holds, for a volume.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Frames {
    /// The series the file belongs to; empty where it names none.
    pub series: String,
    /// The number that tells this file from every other but a copy of it; empty where none is.
    pub instance: String,
    /// The frames are grey and keep their values, not a picture of them.
    pub grey: bool,
    /// The bytes read reach the pixels, so nothing before them is missing.
    pub whole: bool,
    /// The lowest value is the lightest.
    pub light: bool,
    /// How many frames the file says it holds; `placed` has those that are there.
    pub said: usize,
    pub placed: Vec<Placed>,
}

impl Elements<'_> {
    /// The numbers a value lists, `N` of them.
    fn numbers<const N: usize>(&self, tag: Tag) -> Option<[f64; N]> {
        let written = text(self.value(tag)?);
        let mut numbers = written
            .split('\\')
            .map(|number| number.trim().parse::<f64>().ok().filter(|n| n.is_finite()));
        let mut found = [0.0; N];
        for number in &mut found {
            *number = numbers.next()??;
        }
        Some(found)
    }

    fn towards(&self) -> Option<[Direction; 2]> {
        let [a, b, c, d, e, f] = self.numbers::<6>(ORIENTATION)?;
        let (right, down) = (unit([a, b, c])?, unit([d, e, f])?);
        // A row and a column stand upright on each other, but for how the numbers are rounded.
        (across(right, down).abs() < 0.01).then_some([right, down])
    }

    fn apart(&self) -> Option<f64> {
        [APART, THICKNESS]
            .into_iter()
            .find_map(|tag| self.number(tag).filter(|apart| plausible(*apart)))
    }
}

/// The series the file names, though it may say nothing else.
pub fn series(bytes: &[u8]) -> Option<String> {
    Header::read(bytes).ok()?.text(SERIES)
}

/// The frames of the file, each with its place: the one of its own, else the one they share,
/// else the file's.
pub fn placed(bytes: &[u8]) -> Result<Frames, String> {
    let header = Header::read(bytes)?;
    let (rows, columns) = header
        .rows
        .zip(header.columns)
        .ok_or("The DICOM file names no picture size.")?;
    let file = &header.values;
    let bits = header.number_u16(BITS_ALLOCATED).unwrap_or(8);
    let shared = file.item(SHARED_GROUPS, 0);
    let groups = [PIXEL_MEASURES, PLANE_POSITION, PLANE_ORIENTATION];
    let shared = groups.map(|tag| shared.as_ref()?.item(tag, 0));
    let [measures, place, turn] = shared.each_ref().map(|own| own.as_ref().unwrap_or(file));
    #[expect(clippy::cast_possible_truncation, reason = "clamped first")]
    let thousandths =
        |number: Option<f64>| (number.unwrap_or(0.0) * 1000.0).clamp(-1e15, 1e15) as i64;
    let count = held_frames(&header).min(crate::media::frames::MOST);
    // What every frame has that says nothing of its own.
    let common = Placed {
        frame: 0,
        size: (usize::from(columns), usize::from(rows)),
        spacing: measures.pair(SPACING),
        towards: turn.towards(),
        at: place.numbers::<3>(POSITION),
        // What the file says once is not where each of its frames lies.
        location: file.number(LOCATION).filter(|_| count == 1),
        apart: measures.apart().or_else(|| file.apart()),
        kin: [
            thousandths(file.number(ACQUISITION)),
            thousandths(file.number(TIME)),
            thousandths(file.number(ECHO)),
            thousandths(file.eight(DIFFUSION).filter(|weight| weight.is_finite())),
        ],
        number: file.number(NUMBER).unwrap_or(0.0),
    };
    let mut placed = Vec::new();
    file.each_item(FRAME_GROUPS, 0, count, &mut |own| {
        let [measures, place, turn] = groups.map(|tag| own.item(tag, 0));
        let [content, echo, weighting] =
            [FRAME_CONTENT, FRAME_ECHO, FRAME_DIFFUSION].map(|tag| own.item(tag, 0));
        let own_kin = [
            content
                .as_ref()
                .and_then(|own| own.two(FRAME_ACQUISITION))
                .map(f64::from),
            content
                .as_ref()
                .and_then(|own| own.four(FRAME_TIME_INDEX))
                .map(f64::from),
            echo.and_then(|own| own.eight(ECHO_TIME)),
            weighting.and_then(|own| own.eight(DIFFUSION)),
        ];
        let mut kin = common.kin;
        for (kin, own) in kin.iter_mut().zip(own_kin) {
            if let Some(own) = own.filter(|own| own.is_finite()) {
                *kin = thousandths(Some(own));
            }
        }
        #[expect(clippy::cast_precision_loss, reason = "at most ten thousand")]
        let number = placed.len() as f64;
        placed.push(Placed {
            frame: placed.len(),
            spacing: measures
                .as_ref()
                .map_or(common.spacing, |own| own.pair(SPACING)),
            towards: turn.as_ref().map_or(common.towards, Elements::towards),
            at: place
                .as_ref()
                .map_or(common.at, |own| own.numbers::<3>(POSITION)),
            apart: measures.as_ref().and_then(Elements::apart).or(common.apart),
            kin,
            number,
            ..common.clone()
        });
    });
    // Where each lies from the first, in a file that says it once for all of them.
    let offsets = file
        .value(OFFSETS)
        .filter(|_| placed.is_empty() && count > 1)
        .map(|value| {
            text(value)
                .split('\\')
                .map_while(|offset| offset.trim().parse::<f64>().ok())
                .filter(|offset| offset.is_finite())
                .collect::<Vec<_>>()
        })
        .filter(|offsets| offsets.len() >= count);
    for frame in placed.len()..count {
        let mut next = Placed {
            frame,
            ..common.clone()
        };
        if count > 1 {
            #[expect(clippy::cast_precision_loss, reason = "at most ten thousand")]
            let number = frame as f64;
            next.number = number;
        }
        if let (Some(offsets), Some([right, down]), Some(at)) =
            (&offsets, next.towards, &mut next.at)
        {
            let (way, by) = (cross(right, down), offsets[frame] - offsets[0]);
            for (at, way) in at.iter_mut().zip(way) {
                *at += way * by;
            }
        }
        placed.push(next);
    }
    Ok(Frames {
        series: header.text(SERIES).unwrap_or_default(),
        instance: header.text(INSTANCE).unwrap_or_default(),
        grey: header.number_u16(SAMPLES).unwrap_or(1) == 1
            && matches!(bits, 8 | 16)
            && matches!(header.syntax, Syntax::Native { .. } | Syntax::Rle),
        whole: header.pixels.is_some(),
        light: header.text(PHOTOMETRIC).as_deref() == Some("MONOCHROME1"),
        said: said_frames(&header),
        placed,
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::super::tests::{ds, element, file, us};
    use super::*;

    /// A sequence of `items`, each its elements one after another.
    pub fn sequence(group: u16, number: u16, items: &[Vec<u8>]) -> Vec<u8> {
        let mut inside = Vec::new();
        for item in items {
            inside.extend([0xFE, 0xFF, 0x00, 0xE0]);
            inside.extend(u32::try_from(item.len()).unwrap().to_le_bytes());
            inside.extend(item);
        }
        element(group, number, b"SQ", &inside)
    }

    /// A CT slice of 2 by 2 values, all `value`, half a millimetre apart, of the series
    /// "1.2.3", lying across the body `height` millimetres up.
    pub fn slice(number: u16, height: f64, value: i16, more: &[Vec<u8>]) -> Vec<u8> {
        let mut elements = vec![
            element(0x0008, 0x0060, b"CS", b"CT"),
            element(0x0020, 0x000E, b"UI", b"1.2.3 "),
            ds(0x0020, 0x0013, &number.to_string()),
            ds(0x0020, 0x0032, &format!("-10\\-20\\{height}")),
            ds(0x0020, 0x0037, "1\\0\\0\\0\\1\\0"),
            us(0x0028, 0x0002, 1),
            element(0x0028, 0x0004, b"CS", b"MONOCHROME2 "),
            us(0x0028, 0x0010, 2),
            us(0x0028, 0x0011, 2),
            ds(0x0028, 0x0030, "0.5\\0.5"),
            us(0x0028, 0x0100, 16),
            us(0x0028, 0x0103, 1),
            ds(0x0028, 0x1052, "0"),
            ds(0x0028, 0x1053, "1"),
            element(0x0028, 0x1054, b"LO", b"HU"),
        ];
        // What is said again counts once, as the files have it: the later element goes.
        elements.retain(|own| more.iter().all(|more| more[..4] != own[..4]));
        elements.extend_from_slice(more);
        file(
            "1.2.840.10008.1.2.1",
            &elements,
            element(0x7FE0, 0x0010, b"OW", &value.to_le_bytes().repeat(4)),
        )
    }

    #[test]
    fn a_file_says_where_its_slice_lies() {
        let found = placed(&slice(7, 12.5, 40, &[ds(0x0018, 0x0088, "2.5")])).unwrap();
        assert_eq!(
            (found.series.as_str(), found.grey, found.whole),
            ("1.2.3", true, true)
        );
        let [one] = found.placed.as_slice() else {
            panic!("one frame");
        };
        assert_eq!((one.size, one.spacing), ((2, 2), Some((0.5, 0.5))));
        assert_eq!(
            (one.along(), one.apart, one.number),
            (Some(12.5), Some(2.5), 7.0)
        );
        // Rows and columns that do not stand upright on each other are no plane.
        let bent = slice(1, 0.0, 0, &[ds(0x0020, 0x0037, "1\\0\\0\\1\\0\\0")]);
        assert_eq!(placed(&bent).unwrap().placed[0].along(), None);
        let broken = slice(1, 0.0, 0, &[ds(0x0020, 0x0032, "1\\2")]);
        assert_eq!(placed(&broken).unwrap().placed[0].at, None);
    }

    #[test]
    fn a_file_of_a_million_frames_is_looked_at_only_so_far() {
        let mut elements = vec![
            element(0x0028, 0x0008, b"IS", b"1000000 "),
            us(0x0028, 0x0010, 1),
            us(0x0028, 0x0011, 1),
            us(0x0028, 0x0100, 8),
        ];
        elements.extend((0..20_000).map(|_| us(0x0028, 0x0006, 0)));
        let pixels = element(0x7FE0, 0x0010, b"OB", &vec![0; 1_000_000]);
        let found = placed(&file("1.2.840.10008.1.2.1", &elements, pixels)).unwrap();
        assert_eq!(found.said, 1_000_000);
        assert_eq!(found.placed.len(), crate::media::frames::MOST);
    }

    #[test]
    fn a_frame_says_its_own_echo_time_and_weighting() {
        let frame = |echo: f64, weight: f64, time: u32| {
            [
                sequence(
                    0x0018,
                    0x9114,
                    &[element(0x0018, 0x9082, b"FD", &echo.to_le_bytes())],
                ),
                sequence(
                    0x0018,
                    0x9117,
                    &[element(0x0018, 0x9087, b"FD", &weight.to_le_bytes())],
                ),
                sequence(
                    0x0020,
                    0x9111,
                    &[[
                        element(0x0020, 0x9128, b"UL", &time.to_le_bytes()),
                        us(0x0020, 0x9156, 3),
                    ]
                    .concat()],
                ),
            ]
            .concat()
        };
        let bytes = file(
            "1.2.840.10008.1.2.1",
            &[
                element(0x0028, 0x0008, b"IS", b"2 "),
                us(0x0028, 0x0010, 1),
                us(0x0028, 0x0011, 1),
                us(0x0028, 0x0100, 8),
                sequence(0x5200, 0x9230, &[frame(4.5, 0.0, 1), frame(9.0, 1000.0, 2)]),
            ],
            element(0x7FE0, 0x0010, b"OB", &[1, 2]),
        );
        let found = placed(&bytes).unwrap().placed;
        assert_eq!(found[0].kin, [3000, 1000, 4500, 0]);
        assert_eq!(found[1].kin, [3000, 2000, 9000, 1_000_000]);
        assert_eq!((found[0].number, found[1].number), (0.0, 1.0));
    }

    #[test]
    fn frames_of_one_file_have_places_of_their_own() {
        let place = |height: &str| {
            let position = ds(0x0020, 0x0032, &format!("0\\0\\{height}"));
            sequence(0x0020, 0x9113, &[position])
        };
        let shared = [
            sequence(0x0020, 0x9116, &[ds(0x0020, 0x0037, "1\\0\\0\\0\\1\\0")]),
            sequence(
                0x0028,
                0x9110,
                &[[ds(0x0018, 0x0050, "3"), ds(0x0028, 0x0030, "0.7\\0.6")].concat()],
            ),
        ]
        .concat();
        let bytes = file(
            "1.2.840.10008.1.2.1",
            &[
                element(0x0028, 0x0008, b"IS", b"3 "),
                us(0x0028, 0x0010, 1),
                us(0x0028, 0x0011, 2),
                us(0x0028, 0x0100, 8),
                sequence(0x5200, 0x9229, &[shared]),
                sequence(0x5200, 0x9230, &[place("9"), place("6")]),
            ],
            element(0x7FE0, 0x0010, b"OB", &[1, 2, 3, 4, 5, 6]),
        );
        let found = placed(&bytes).unwrap().placed;
        let along: Vec<_> = found.iter().map(Placed::along).collect();
        assert_eq!(along, [Some(9.0), Some(6.0), None], "the last says nothing");
        assert!(
            found
                .iter()
                .all(|one| one.spacing == Some((0.6, 0.7)) && one.apart == Some(3.0))
        );
    }
}
