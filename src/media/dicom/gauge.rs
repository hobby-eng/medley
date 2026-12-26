//! What a DICOM file says for measuring one of its frames: how large a pixel is in the body, and
//! each pixel's value with its unit. A frame's own numbers, in a file of many, come before those
//! all its frames share, and those before the file's.
use super::{
    BITS_ALLOCATED, Element, Elements, Header, ITEM, Items, MODALITY, Meant, RESCALE_INTERCEPT,
    RESCALE_SLOPE, Reader, SAMPLES, Syntax, Tag, item, stored_frame, text, values, walk,
};
use crate::media::contrast::Units;
use crate::medical::scale::{Part, Scale, Source, plausible};
use crate::medical::values::Values;

const IMAGE_TYPE: Tag = (0x0008, 0x0008);
/// The kind of file, and those of a CT's own slices.
const KIND: Tag = (0x0008, 0x0016);
const CT_IMAGE: &str = "1.2.840.10008.5.1.4.1.1.2";
const ENHANCED_CT: &str = "1.2.840.10008.5.1.4.1.1.2.1";
const MAGNIFICATION: Tag = (0x0018, 0x1114);
const DETECTOR_SPACING: Tag = (0x0018, 0x1164);
const FILM_SPACING: Tag = (0x0018, 0x2010);
const REGIONS: Tag = (0x0018, 0x6011);
const REGION_KIND: Tag = (0x0018, 0x6012);
/// A region's edges in pixels: left, top, right and bottom.
const REGION_EDGES: [Tag; 4] = [
    (0x0018, 0x6018),
    (0x0018, 0x601A),
    (0x0018, 0x601C),
    (0x0018, 0x601E),
];
/// What a region counts across and down, and how much of it one pixel is.
const REGION_UNITS: [Tag; 2] = [(0x0018, 0x6024), (0x0018, 0x6026)];
const REGION_STEPS: [Tag; 2] = [(0x0018, 0x602C), (0x0018, 0x602E)];
pub(super) const SPACING: Tag = (0x0028, 0x0030);
const ASPECT: Tag = (0x0028, 0x0034);
const CALIBRATION: Tag = (0x0028, 0x0A02);
const RESCALE_TYPE: Tag = (0x0028, 0x1054);
const PET_UNITS: Tag = (0x0054, 0x1001);
pub(super) const SHARED_GROUPS: Tag = (0x5200, 0x9229);
pub(super) const FRAME_GROUPS: Tag = (0x5200, 0x9230);
pub(super) const PIXEL_MEASURES: Tag = (0x0028, 0x9110);
pub(super) const TRANSFORMATION: Tag = (0x0028, 0x9145);
pub(super) const FRAME_WINDOW: Tag = (0x0028, 0x9132);
/// What says how stored values become the ones the file means.
const RESCALE: [Tag; 3] = [RESCALE_INTERCEPT, RESCALE_SLOPE, RESCALE_TYPE];

/// The most elements of one item of a sequence kept: a frame's has a few dozen.
const MOST_OF_ITEM: usize = 4096;

/// The most pictures within one ultrasound screen looked at.
const MOST_REGIONS: usize = 64;

/// What the values of a file count where they name no unit themselves.
#[derive(Clone, Copy)]
pub(super) enum Unnamed {
    Pet(&'static str),
    Ct,
    Unknown,
}

impl Unnamed {
    /// What the values count, rescaled as `rescaled` says; empty where nothing says it.
    pub fn unit(self, rescaled: &Elements<'_>) -> &'static str {
        match (rescaled.text(RESCALE_TYPE).as_deref(), self) {
            (Some("HU"), _) | (None, Self::Ct) => "HU",
            (Some("BQML"), _) => "Bq/ml",
            (Some("GML"), _) => "g/ml",
            // "US" stands for unspecified.
            (None | Some("US"), Self::Pet(unit)) => unit,
            _ => "",
        }
    }
}

impl<'a> Elements<'a> {
    /// Item `n` of the sequence `tag`, from 0.
    pub(super) fn item(&self, tag: Tag, n: usize) -> Option<Elements<'a>> {
        self.some_items(tag, n, 1).pop()
    }

    /// Up to `most` items of the sequence `tag` after the first `passed`.
    fn some_items(&self, tag: Tag, passed: usize, most: usize) -> Vec<Elements<'a>> {
        let mut found = Vec::new();
        self.each_item(tag, passed, most, &mut |item| found.push(item));
        found
    }

    /// Calls `each` for up to `most` items of the sequence `tag` after the first `passed`, read
    /// in one pass; of the elements of each no more than `MOST_OF_ITEM` are kept.
    pub(super) fn each_item(
        &self,
        tag: Tag,
        passed: usize,
        most: usize,
        each: &mut dyn FnMut(Elements<'a>),
    ) {
        let Some(inside) = self.items(tag) else {
            return;
        };
        let mut reader = Reader {
            data: inside.data,
            at: 0,
            little: inside.little,
        };
        for n in 0..passed.saturating_add(most) {
            let mut list = Vec::new();
            let read = item(&mut reader).and_then(|length| {
                walk(
                    &mut reader,
                    length,
                    inside.explicit,
                    1,
                    &mut |element: &Element<'a>| {
                        if n >= passed && list.len() < MOST_OF_ITEM {
                            list.push(*element);
                        }
                    },
                )
            });
            if read.is_none() {
                break;
            }
            if n >= passed {
                each(Elements {
                    list,
                    little: inside.little,
                });
            }
        }
    }

    /// The items of the sequence `tag`; where the file writes no types out, or this one as
    /// unknown, one of a stated length was read as a plain value that starts with an item.
    fn items(&self, tag: Tag) -> Option<Items<'a>> {
        let element = self.list.iter().find(|element| element.tag == tag)?;
        element.inside.or_else(|| {
            let unknown = element.kind.is_none() || (self.little && element.kind == Some(*b"UN"));
            let data = element.value.filter(|_| unknown)?;
            let look = Reader {
                data,
                at: 0,
                little: self.little,
            };
            (look.peek_tag() == Some(ITEM)).then_some(Items {
                data,
                explicit: false,
                little: self.little,
            })
        })
    }

    /// Two numbers written as text: the first is down, the second across.
    pub(super) fn pair(&self, tag: Tag) -> Option<(f64, f64)> {
        let written = text(self.value(tag)?);
        let mut numbers = written.split('\\').map(|n| n.trim().parse::<f64>());
        let (down, across) = (numbers.next()?.ok()?, numbers.next()?.ok()?);
        (plausible(down) && plausible(across)).then_some((across, down))
    }

    pub(super) fn two(&self, tag: Tag) -> Option<u16> {
        let two: [u8; 2] = self.value(tag)?.get(..2)?.try_into().ok()?;
        Some(if self.little {
            u16::from_le_bytes(two)
        } else {
            u16::from_be_bytes(two)
        })
    }

    pub(super) fn four(&self, tag: Tag) -> Option<u32> {
        let four: [u8; 4] = self.value(tag)?.get(..4)?.try_into().ok()?;
        Some(if self.little {
            u32::from_le_bytes(four)
        } else {
            u32::from_be_bytes(four)
        })
    }

    pub(super) fn eight(&self, tag: Tag) -> Option<f64> {
        let eight: [u8; 8] = self.value(tag)?.get(..8)?.try_into().ok()?;
        Some(if self.little {
            f64::from_le_bytes(eight)
        } else {
            f64::from_be_bytes(eight)
        })
    }
}

impl<'a> Header<'a> {
    /// The group `tag` of facts about frame `frame`: its own, else the one all frames share.
    fn group(&self, tag: Tag, frame: usize) -> Option<Elements<'a>> {
        self.values
            .item(FRAME_GROUPS, frame)
            .and_then(|own| own.item(tag, 0))
            .or_else(|| self.values.item(SHARED_GROUPS, 0)?.item(tag, 0))
    }

    /// What the file says of the values of frame `frame`: its own facts, else those of the file.
    pub(super) fn meant(&self, frame: usize) -> Meant {
        let own = self.group(TRANSFORMATION, frame);
        let rescaled = own.as_ref().unwrap_or(&self.values);
        let shown = self.group(FRAME_WINDOW, frame);
        let shown = shown
            .as_ref()
            .filter(|shown| shown.window().is_some())
            .unwrap_or(&self.values);
        Meant {
            rescale: rescaled.rescale(),
            window: shown.window(),
            curve: shown.curve(),
            units: if self.unit(rescaled) == "HU" {
                Units::Hounsfield
            } else {
                Units::Other
            },
        }
    }

    /// The values of a grey frame, rescaled as `own` says, else as the file does.
    fn grey(&self, frame: usize, own: Option<&Elements<'_>>) -> Option<Values> {
        let area = usize::from(self.rows?) * usize::from(self.columns?);
        let samples = self.number_u16(SAMPLES).unwrap_or(1);
        let bits = usize::from(self.number_u16(BITS_ALLOCATED).unwrap_or(8));
        if samples != 1 || !matches!(bits, 8 | 16) || self.syntax == Syntax::Jpeg {
            return None;
        }
        let (stored, _) = stored_frame(self, self.pixels.as_ref()?, frame, (area, 1, bits)).ok()?;
        let rescaled = own.unwrap_or(&self.values);
        let value = values(&stored, self, bits, rescaled.rescale());
        #[expect(
            clippy::cast_possible_truncation,
            reason = "values of 16 bits, scaled; seven digits are kept"
        )]
        let wide = (0..area).map(|at| value(at) as f32).collect();
        Some(Values::wide(
            usize::from(self.columns?),
            wide,
            self.unit(rescaled).into(),
        ))
    }

    /// What the values count, rescaled as `rescaled` says; empty where the file does not say.
    fn unit(&self, rescaled: &Elements<'_>) -> &'static str {
        self.unnamed().unit(rescaled)
    }

    /// What values count that name no unit themselves.
    pub(super) fn unnamed(&self) -> Unnamed {
        if self.text(MODALITY).as_deref() == Some("PT") {
            Unnamed::Pet(match self.text(PET_UNITS).as_deref() {
                Some("BQML") => "Bq/ml",
                Some("GML") => "g/ml",
                _ => "",
            })
        } else if self.scanned_by_ct() {
            Unnamed::Ct
        } else {
            Unnamed::Unknown
        }
    }

    /// Whether the values are a CT scan's own, which the standard has in Hounsfield units though
    /// the file names none: not a localizer's, nor a report's or a capture's filed with a CT.
    /// A file of the CT kind itself must name any other unit, also one made from other slices.
    fn scanned_by_ct(&self) -> bool {
        let kind = self.values.value(IMAGE_TYPE).map(text).unwrap_or_default();
        let mut kind = kind.split('\\').map(str::trim);
        let (first, third) = (kind.next(), kind.nth(1));
        self.text(MODALITY).as_deref() == Some("CT")
            && (first == Some("ORIGINAL")
                || matches!(self.text(KIND).as_deref(), Some(CT_IMAGE | ENHANCED_CT)))
            && third != Some("LOCALIZER")
            && [RESCALE_SLOPE, RESCALE_INTERCEPT]
                .iter()
                .all(|&tag| self.number(tag).is_some())
            && self.number(RESCALE_SLOPE) != Some(0.0)
    }

    /// The pictures within an ultrasound's screen that show the body, with their scales.
    fn regions(&self) -> Vec<Part> {
        const TISSUE: u16 = 1;
        const CENTIMETRES: u16 = 3;
        self.values
            .some_items(REGIONS, 0, MOST_REGIONS)
            .into_iter()
            .filter(|region| region.number_u16(REGION_KIND) == Some(TISSUE))
            .filter(|region| {
                REGION_UNITS
                    .iter()
                    .all(|&unit| region.number_u16(unit) == Some(CENTIMETRES))
            })
            .filter_map(|region| {
                let mut edges = [0.0; 4];
                for (edge, tag) in edges.iter_mut().zip(REGION_EDGES) {
                    *edge = f64::from(region.four(tag)?);
                }
                let [x, y] = REGION_STEPS.map(|tag| region.eight(tag).map(|cm| cm.abs() * 10.0));
                let pixel = (x.filter(|x| plausible(*x))?, y.filter(|y| plausible(*y))?);
                Some(Part { edges, pixel })
            })
            .collect()
    }
}

/// The scale of frame `frame`, from 0: none where the file gives none that can be meant.
pub fn scale(bytes: &[u8], frame: usize) -> Scale {
    let Ok(header) = Header::read(bytes) else {
        return Scale::default();
    };
    let file = &header.values;
    if let Some(scale) = header
        .group(PIXEL_MEASURES, frame)
        .and_then(|measures| measures.pair(SPACING))
        .and_then(|pixel| Scale::whole(pixel, Source::File))
    {
        return scale;
    }
    let parts = header.regions();
    if !parts.is_empty() {
        return Scale {
            parts,
            source: Source::Regions,
            ..Scale::default()
        };
    }
    // An X-ray's shadow falls on the detector behind the body, larger than the body is. A file
    // that repeats the detector's or the film's spacing as the picture's has not corrected it,
    // whatever made the picture; one that differs, or names how it was calibrated, has.
    let (detector, film) = (file.pair(DETECTOR_SPACING), file.pair(FILM_SPACING));
    let shadow = matches!(
        file.text(MODALITY).as_deref(),
        Some("CR" | "DX" | "MG" | "RF" | "XA" | "IO" | "PX" | "RG" | "DF" | "DS" | "CF" | "VF")
    );
    if let Some(pixel) = file.pair(SPACING) {
        let repeats = |other: Option<(f64, f64)>| {
            other.is_some_and(|(x, y)| {
                // Within what rounding one of them to a few digits makes.
                (x - pixel.0).abs() / x <= 0.01 && (y - pixel.1).abs() / y <= 0.01
            })
        };
        let calibrated = matches!(
            file.text(CALIBRATION).as_deref(),
            Some("GEOMETRY" | "FIDUCIAL")
        );
        let corrected = !repeats(detector)
            && !repeats(film)
            && (!shadow || detector.is_some() || film.is_some());
        if calibrated || corrected {
            return Scale::whole(pixel, Source::File).unwrap_or_default();
        }
    }
    let shadowed = || file.pair(SPACING).filter(|_| shadow && film.is_none());
    if let Some((x, y)) = detector.or_else(shadowed) {
        let enlarged = file
            .number(MAGNIFICATION)
            .filter(|by| (1.0..=20.0).contains(by));
        return match enlarged {
            Some(by) => Scale::whole((x / by, y / by), Source::Magnified(by)),
            None => Scale::whole((x, y), Source::Detector),
        }
        .unwrap_or_default();
    }
    if let Some(scale) = film.and_then(|pixel| Scale::whole(pixel, Source::Film)) {
        return scale;
    }
    Scale {
        shape: file.pair(ASPECT).unwrap_or((1.0, 1.0)),
        ..Scale::default()
    }
}

/// The values of a grey frame as the file means them, such as a CT's Hounsfield units; `None`
/// where the file keeps none, as in colour or in a JPEG, whose picture is all there is.
pub fn grey_values(bytes: &[u8], frame: usize) -> Option<Values> {
    let header = Header::read(bytes).ok()?;
    let own = header.group(TRANSFORMATION, frame);
    header.grey(frame, own.as_ref())
}

/// The grey values of many frames of a file, whose header is read once for all of them.
pub struct GreyFrames<'a> {
    header: Header<'a>,
    /// What each frame says of its values, and what all of them share.
    own: Vec<Option<Elements<'a>>>,
    shared: Option<Elements<'a>>,
}

impl<'a> GreyFrames<'a> {
    pub fn of(bytes: &'a [u8]) -> Option<Self> {
        let header = Header::read(bytes).ok()?;
        let mut own = Vec::new();
        let most = crate::media::frames::MOST;
        header
            .values
            .each_item(FRAME_GROUPS, 0, most, &mut |group| {
                // Only what tells the values, since that of every frame is kept.
                own.push(group.item(TRANSFORMATION, 0).map(|mut own| {
                    own.list.retain(|own| RESCALE.contains(&own.tag));
                    own.list.truncate(2 * RESCALE.len());
                    own.list.shrink_to_fit();
                    own
                }));
            });
        let shared = header
            .values
            .item(SHARED_GROUPS, 0)
            .and_then(|group| group.item(TRANSFORMATION, 0));
        Some(Self {
            header,
            own,
            shared,
        })
    }

    pub fn values(&self, frame: usize) -> Option<Values> {
        let own = self.own.get(frame).and_then(Option::as_ref);
        self.header.grey(frame, own.or(self.shared.as_ref()))
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{ds, element, file, grey, us};
    use super::*;
    use crate::medical::figures::{Figure, Kind};
    use crate::medical::scale::Unit;

    /// A sequence `tag` of `items`, each its elements one after another.
    fn sequence(group: u16, number: u16, items: &[Vec<u8>]) -> Vec<u8> {
        let mut inside = Vec::new();
        for item in items {
            inside.extend([0xFE, 0xFF, 0x00, 0xE0]);
            inside.extend(u32::try_from(item.len()).unwrap().to_le_bytes());
            inside.extend(item);
        }
        element(group, number, b"SQ", &inside)
    }

    fn pixel(bytes: &[u8], frame: usize) -> Option<(f64, f64)> {
        scale(bytes, frame).pixel
    }

    #[test]
    fn the_spacing_is_read_down_first_then_across() {
        let bytes = grey(&[ds(0x0028, 0x0030, "0.5\\0.25")], "MONOCHROME2");
        let found = scale(&bytes, 0);
        assert_eq!(found.pixel, Some((0.25, 0.5)));
        assert_eq!(found.source, Source::File);
        // 4 pixels across and 4 down: 1 mm and 2 mm.
        let line = Figure::new(Kind::Length, vec![(0.0, 0.0), (4.0, 4.0)]);
        assert_eq!(line.label(&found, Unit::Millimetres, ""), "2.2 mm");
        for broken in ["0\\0", "-1\\1", "x\\1", "0.5", "", "1e99\\1", "nan\\nan"] {
            let bytes = grey(&[ds(0x0028, 0x0030, broken)], "MONOCHROME2");
            assert_eq!(scale(&bytes, 0), Scale::default(), "{broken}");
        }
    }

    /// A file of one modality with these elements after it.
    fn of(modality: &[u8; 2], elements: &[Vec<u8>]) -> Vec<u8> {
        let mut all = vec![element(0x0008, 0x0060, b"CS", modality)];
        all.extend_from_slice(elements);
        file("1.2.840.10008.1.2.1", &all, Vec::new())
    }

    #[test]
    fn an_x_ray_says_where_its_spacing_holds() {
        let at_detector = ds(0x0018, 0x1164, "0.2\\0.2");
        let found = scale(&of(b"DX", std::slice::from_ref(&at_detector)), 0);
        assert_eq!(
            (found.pixel, found.source),
            (Some((0.2, 0.2)), Source::Detector)
        );
        // The same number twice is the detector's still.
        let same = of(
            b"DX",
            &[at_detector.clone(), ds(0x0028, 0x0030, "0.2\\0.2")],
        );
        assert_eq!(scale(&same, 0).source, Source::Detector);
        let corrected = of(
            b"DX",
            &[at_detector.clone(), ds(0x0028, 0x0030, "0.16\\0.16")],
        );
        assert_eq!(scale(&corrected, 0).source, Source::File);
        assert_eq!(pixel(&corrected, 0), Some((0.16, 0.16)));
        let magnified = of(b"DX", &[ds(0x0018, 0x1114, "1.25"), at_detector]);
        assert_eq!(scale(&magnified, 0).source, Source::Magnified(1.25));
        assert_eq!(pixel(&magnified, 0), Some((0.16, 0.16)));
        let calibrated = of(
            b"CR",
            &[
                ds(0x0028, 0x0030, "0.1\\0.1"),
                element(0x0028, 0x0A02, b"CS", b"FIDUCIAL"),
            ],
        );
        assert_eq!(scale(&calibrated, 0).source, Source::File);
        let plain = of(b"CR", &[ds(0x0028, 0x0030, "0.1\\0.1")]);
        assert_eq!(scale(&plain, 0).source, Source::Detector);
        // An empty calibration names none.
        let empty = of(
            b"CR",
            &[
                ds(0x0018, 0x1164, "0.1\\0.1"),
                ds(0x0028, 0x0030, "0.1\\0.1"),
                element(0x0028, 0x0A02, b"CS", b""),
            ],
        );
        assert_eq!(scale(&empty, 0).source, Source::Detector);
        // Whatever made the picture, the detector's or the film's spacing repeated is theirs.
        for (tag, source) in [(0x1164, Source::Detector), (0x2010, Source::Film)] {
            let other = of(
                b"OT",
                &[ds(0x0018, tag, "0.2\\0.2"), ds(0x0028, 0x0030, "0.2\\0.2")],
            );
            assert_eq!(scale(&other, 0).source, source);
            let corrected = of(
                b"OT",
                &[ds(0x0018, tag, "0.2\\0.2"), ds(0x0028, 0x0030, "0.1\\0.1")],
            );
            assert_eq!(scale(&corrected, 0).source, Source::File);
        }
        let old = of(b"DF", &[ds(0x0028, 0x0030, "0.1\\0.1")]);
        assert_eq!(scale(&old, 0).source, Source::Detector);
        let film = of(b"SC", &[ds(0x0018, 0x2010, "0.3\\0.3")]);
        assert_eq!(scale(&film, 0).source, Source::Film);
        let shaped = of(b"OT", &[ds(0x0028, 0x0034, "2\\1")]);
        assert_eq!(scale(&shaped, 0).shape, (1.0, 2.0));
        assert_eq!(pixel(&shaped, 0), None);
    }

    #[test]
    fn a_frame_s_own_spacing_comes_before_the_shared_one() {
        let measures = |spacing: &str| sequence(0x0028, 0x9110, &[ds(0x0028, 0x0030, spacing)]);
        let shared = sequence(0x5200, 0x9229, &[measures("1\\1")]);
        let own = sequence(0x5200, 0x9230, &[Vec::new(), measures("0.5\\0.5")]);
        let bytes = of(b"CT", &[shared, own]);
        assert_eq!(pixel(&bytes, 0), Some((1.0, 1.0)));
        assert_eq!(pixel(&bytes, 1), Some((0.5, 0.5)));
        assert_eq!(pixel(&bytes, 2), Some((1.0, 1.0)), "a frame not described");
        // Cut anywhere, nothing panics.
        for end in 0..bytes.len() {
            scale(&bytes[..end], 1);
        }
    }

    #[test]
    fn a_frame_shows_in_its_own_window_and_scale() {
        use crate::media::contrast::{Contrast, Window};
        let facts = |centre: &str, slope: &str| {
            let mut item = sequence(
                0x0028,
                0x9132,
                &[[ds(0x0028, 0x1050, centre), ds(0x0028, 0x1051, "100")].concat()],
            );
            item.extend(sequence(
                0x0028,
                0x9145,
                &[[
                    ds(0x0028, 0x1052, "-1000"),
                    ds(0x0028, 0x1053, slope),
                    element(0x0028, 0x1054, b"LO", b"HU"),
                ]
                .concat()],
            ));
            item
        };
        let shared = sequence(0x5200, 0x9229, &[facts("40", "1")]);
        let own = sequence(0x5200, 0x9230, &[facts("60", "10")]);
        let shown = |elements: &[Vec<u8>], contrast: &Contrast| {
            let bytes = grey(elements, "MONOCHROME2");
            super::super::decode_frame(&bytes, 0, (100, 1 << 20), contrast)
                .unwrap()
                .1
                .unwrap()
        };
        let greys = shown(std::slice::from_ref(&shared), &Contrast::File);
        assert_eq!(
            (greys.window.centre, greys.range),
            (40.0, (-1000.0, -700.0))
        );
        assert_eq!((greys.units, greys.named), (Units::Hounsfield, true));
        let greys = shown(&[shared, own], &Contrast::File);
        assert_eq!(
            (greys.window.centre, greys.range),
            (60.0, (-1000.0, 2000.0))
        );
        // A tissue's window shows a CT and no other scan.
        let brain = Window {
            centre: 40.0,
            width: 80.0,
        };
        let tissue = Contrast::Tissue(brain);
        let ct = shown(&[sequence(0x5200, 0x9229, &[facts("40", "1")])], &tissue);
        assert_eq!((ct.window, ct.named), (brain, false));
        let mri = shown(&[ds(0x0028, 0x1050, "9"), ds(0x0028, 0x1051, "7")], &tissue);
        assert_eq!(mri.window.centre, 9.0);
    }

    #[test]
    fn an_ultrasound_measures_within_its_pictures() {
        let region = |kind: u16, unit: u16| {
            let mut item = us(0x0018, 0x6012, kind);
            for (tag, edge) in REGION_EDGES.iter().zip([10_u32, 20, 109, 119]) {
                item.extend(element(tag.0, tag.1, b"UL", &edge.to_le_bytes()));
            }
            for tag in REGION_UNITS {
                item.extend(us(tag.0, tag.1, unit));
            }
            for tag in REGION_STEPS {
                item.extend(element(tag.0, tag.1, b"FD", &0.01_f64.to_le_bytes()));
            }
            item
        };
        // A trace in seconds beside the picture has no size in the body.
        let bytes = of(
            b"US",
            &[sequence(0x0018, 0x6011, &[region(3, 4), region(1, 3)])],
        );
        let found = scale(&bytes, 0);
        assert_eq!(found.source, Source::Regions);
        assert_eq!(found.parts.len(), 1);
        let within = found.at(&[(10.0, 20.0), (60.0, 60.0)]);
        assert!(within.real && (within.x - 0.1).abs() < 1e-9);
        assert!(!found.at(&[(0.0, 0.0), (60.0, 60.0)]).real);
    }

    #[test]
    fn values_are_given_in_the_unit_the_file_means() {
        let made = |class: &[u8]| {
            let bytes = grey(
                &[
                    element(0x0008, 0x0016, b"UI", class),
                    element(0x0008, 0x0008, b"CS", b"DERIVED\\SECONDARY\\MPR"),
                    ds(0x0028, 0x1052, "-1024"),
                    ds(0x0028, 0x1053, "1"),
                ],
                "MONOCHROME2",
            );
            grey_values(&bytes, 0).unwrap().unit
        };
        assert_eq!(
            made(b"1.2.840.10008.5.1.4.1.1.2\0"),
            "HU",
            "slices made anew"
        );
        assert_eq!(made(b"1.2.840.10008.5.1.4.1.1.7\0"), "", "a capture");
        let of_kind = |kind: &[u8]| {
            grey(
                &[
                    element(0x0008, 0x0008, b"CS", kind),
                    ds(0x0028, 0x1052, "-1024"),
                    ds(0x0028, 0x1053, "2"),
                ],
                "MONOCHROME1",
            )
        };
        let bytes = of_kind(b"ORIGINAL\\PRIMARY\\AXIAL ");
        let values = grey_values(&bytes, 0).unwrap();
        assert_eq!(values.unit, "HU", "a CT's, though it names none");
        let stats = values.stats([(0, 0, 2), (1, 0, 2)].into_iter()).unwrap();
        assert_eq!(
            (stats.least, stats.most, stats.mean),
            (-1024.0, -424.0, -724.0)
        );
        // A capture filed with a CT, a localizer and a file that scales nothing name none.
        for other in [
            of_kind(b"DERIVED\\SECONDARY"),
            of_kind(b"ORIGINAL\\PRIMARY\\LOCALIZER "),
            grey(
                &[element(0x0008, 0x0008, b"CS", b"ORIGINAL\\PRIMARY\\AXIAL ")],
                "MONOCHROME2",
            ),
        ] {
            assert_eq!(grey_values(&other, 0).unwrap().unit, "");
        }
        let named = grey(&[element(0x0028, 0x1054, b"LO", b"OD")], "MONOCHROME2");
        assert_eq!(grey_values(&named, 0).unwrap().unit, "");
        assert!(grey_values(&bytes, 1).is_none(), "no such frame");
        for end in 0..bytes.len() {
            let _ = grey_values(&bytes[..end], 0);
        }
    }

    #[test]
    fn each_of_thousands_of_frames_has_its_own_values() {
        // Every frame says much more than its values, and doubles those of the one before it.
        const MANY: usize = 9_000;
        let frame = |n: usize| {
            let own = [
                ds(0x0028, 0x1052, "0"),
                ds(0x0028, 0x1053, if n.is_multiple_of(2) { "1" } else { "2" }),
                element(0x0028, 0x1054, b"LO", b"US"),
            ]
            .concat();
            let more = (0..25).map(|other| us(0x0021, other, 0));
            more.chain([sequence(0x0028, 0x9145, &[own])])
                .collect::<Vec<_>>()
                .concat()
        };
        let frames: Vec<Vec<u8>> = (0..MANY).map(frame).collect();
        let elements = [
            us(0x0028, 0x0002, 1),
            element(0x0028, 0x0008, b"IS", MANY.to_string().as_bytes()),
            us(0x0028, 0x0010, 1),
            us(0x0028, 0x0011, 1),
            us(0x0028, 0x0100, 16),
            sequence(0x5200, 0x9230, &frames),
        ];
        let pixels = element(0x7FE0, 0x0010, b"OW", &7_u16.to_le_bytes().repeat(MANY));
        let bytes = file("1.2.840.10008.1.2.1", &elements, pixels);
        let all = GreyFrames::of(&bytes).unwrap();
        for (n, wanted) in [(0, 7.0), (1, 14.0), (MANY - 2, 7.0), (MANY - 1, 14.0)] {
            assert_eq!(all.values(n).unwrap().into_numbers(), [wanted], "frame {n}");
        }
    }
}
