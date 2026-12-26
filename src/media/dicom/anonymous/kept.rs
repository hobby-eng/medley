//! What a copy without the patient keeps of a file's elements: each by its number, with the
//! type it is of and the most values it has. A number is kept only as a number and a word only
//! where the standard knows it, so nothing written into an element meant for something else
//! comes along.
use super::super::{
    Element, Elements, ITEM, Items, MOST_DEPTH, MOST_ITEMS, Reader, Tag, item, text, walk,
};
use super::{Salt, Writer, even, fresh};
use std::collections::HashSet;

/// The kind of picture a file is, which its own group names too.
pub(super) const CLASS: Tag = (0x0008, 0x0016);
const IMAGE_TYPE: Tag = (0x0008, 0x0008);
const ORIENTATION: Tag = (0x0020, 0x0020);
const FRAME_OF_REFERENCE: Tag = (0x0020, 0x0052);
const RESCALE_TYPE: Tag = (0x0028, 0x1054);
/// What values are counted in, where nothing says it.
/// It may name others than those the standard lists; its own word for none, "US", sends a reader
/// of a PET scan on to the unit named elsewhere.
const UNSPECIFIED: &str = "UNKNOWN";
/// As many values as the element holds.
const MANY: usize = 1_000_000;

/// The elements kept of each group: the number, the types it may be of, the most values.
type Kept = (u16, &'static str, usize);
const KEPT: &[(u16, &[Kept])] = &[
    (
        0x0008,
        &[
            (0x0008, "CS", 16),
            (0x0018, "UI", 1),
            (0x0060, "CS", 1),
            (0x0064, "CS", 1),
            (0x2142, "IS", 1),
            (0x2143, "IS", 1),
            (0x2144, "IS", 1),
            (0x9205, "CS", 1),
            (0x9206, "CS", 1),
            (0x9207, "CS", 1),
            (0x9208, "CS", 1),
        ],
    ),
    (
        0x0018,
        &[
            (0x0015, "CS", 1),
            (0x0020, "CS", 4),
            (0x0021, "CS", 8),
            (0x0023, "CS", 1),
            (0x0040, "IS", 1),
            (0x0050, "DS", 1),
            (0x0060, "DS", 1),
            (0x0080, "DS", 1),
            (0x0081, "DS", 1),
            (0x0082, "DS", 1),
            (0x0083, "DS", 1),
            (0x0084, "DS", 1),
            (0x0086, "IS", 64),
            (0x0087, "DS", 1),
            (0x0088, "DS", 1),
            (0x0089, "IS", 1),
            (0x0090, "DS", 1),
            (0x0091, "IS", 1),
            (0x0093, "DS", 1),
            (0x0094, "DS", 1),
            (0x0095, "DS", 1),
            (0x1063, "DS", 1),
            (0x1065, "DS", MANY),
            (0x1066, "DS", 1),
            (0x1100, "DS", 1),
            (0x1110, "DS", 1),
            (0x1111, "DS", 1),
            (0x1114, "DS", 1),
            (0x1120, "DS", 1),
            (0x1130, "DS", 1),
            (0x1140, "CS", 1),
            (0x1150, "IS", 1),
            (0x1151, "IS", 1),
            (0x1152, "IS", 1),
            (0x1153, "IS", 1),
            (0x1164, "DS", 2),
            (0x1190, "DS", 4),
            (0x1310, "US", 4),
            (0x1312, "CS", 1),
            (0x1314, "DS", 1),
            (0x1405, "IS", 1),
            (0x1510, "DS", 1),
            (0x1511, "DS", 1),
            (0x1600, "CS", 3),
            (0x1602, "IS", 1),
            (0x1604, "IS", 1),
            (0x1606, "IS", 1),
            (0x1608, "IS", 1),
            (0x1610, "IS", 2),
            (0x1612, "IS", 1),
            (0x1620, "IS", 1024),
            (0x1622, "US", 1),
            (0x2010, "DS", 2),
            (0x5100, "CS", 1),
            (0x5101, "CS", 1),
            (0x6011, "SQ", 1),
            (0x6012, "US", 1),
            (0x6014, "US", 1),
            (0x6016, "UL", 1),
            (0x6018, "UL", 1),
            (0x601A, "UL", 1),
            (0x601C, "UL", 1),
            (0x601E, "UL", 1),
            (0x6020, "SL", 1),
            (0x6022, "SL", 1),
            (0x6024, "US", 1),
            (0x6026, "US", 1),
            (0x6028, "FD", 1),
            (0x602A, "FD", 1),
            (0x602C, "FD", 1),
            (0x602E, "FD", 1),
            (0x6030, "UL", 1),
            (0x6032, "UL", 1),
            (0x9075, "CS", 1),
            (0x9076, "SQ", 1),
            (0x9082, "FD", 1),
            (0x9087, "FD", 1),
            (0x9089, "FD", 3),
            (0x9114, "SQ", 1),
            (0x9117, "SQ", 1),
            (0x9306, "FD", 1),
            (0x9307, "FD", 1),
            (0x9311, "FD", 1),
            (0x9345, "FD", 1),
        ],
    ),
    (
        0x0020,
        &[
            (0x000D, "UI", 1),
            (0x000E, "UI", 1),
            (0x0011, "IS", 1),
            (0x0012, "IS", 1),
            (0x0013, "IS", 1),
            (0x0020, "CS", 2),
            (0x0030, "DS", 3),
            (0x0032, "DS", 3),
            (0x0035, "DS", 6),
            (0x0037, "DS", 6),
            (0x0052, "UI", 1),
            (0x0060, "CS", 1),
            (0x0062, "CS", 1),
            (0x0100, "IS", 1),
            (0x0105, "IS", 1),
            (0x1002, "IS", 1),
            (0x1041, "DS", 1),
            (0x9057, "UL", 1),
            (0x9111, "SQ", 1),
            (0x9113, "SQ", 1),
            (0x9116, "SQ", 1),
            (0x9128, "UL", 1),
            (0x9156, "US", 1),
            (0x9157, "UL", 16),
            (0x9164, "UI", 1),
            (0x9165, "AT", 1),
            (0x9167, "AT", 1),
            (0x9221, "SQ", 1),
            (0x9222, "SQ", 1),
            (0x9228, "UL", 1),
            (0x9301, "FD", 3),
            (0x9302, "FD", 6),
            (0x930E, "SQ", 1),
            (0x930F, "SQ", 1),
            (0x9311, "CS", 1),
        ],
    ),
    (
        0x0028,
        &[
            (0x0002, "US", 1),
            (0x0004, "CS", 1),
            (0x0006, "US", 1),
            (0x0008, "IS", 1),
            (0x0009, "AT", 4),
            (0x0010, "US", 1),
            (0x0011, "US", 1),
            (0x0014, "US", 1),
            (0x0030, "DS", 2),
            (0x0034, "IS", 2),
            (0x0100, "US", 1),
            (0x0101, "US", 1),
            (0x0102, "US", 1),
            (0x0103, "US", 1),
            (0x0106, "US SS", 1),
            (0x0107, "US SS", 1),
            (0x0108, "US SS", 1),
            (0x0109, "US SS", 1),
            (0x0120, "US SS", 1),
            (0x0121, "US SS", 1),
            (0x0301, "CS", 1),
            (0x0A02, "CS", 1),
            (0x1040, "CS", 1),
            (0x1041, "SS", 1),
            (0x1050, "DS", 64),
            (0x1051, "DS", 64),
            (0x1052, "DS", 1),
            (0x1053, "DS", 1),
            (0x1054, "LO", 1),
            (0x1056, "CS", 1),
            (0x1101, "US SS", 3),
            (0x1102, "US SS", 3),
            (0x1103, "US SS", 3),
            (0x1201, "OW US", MANY),
            (0x1202, "OW US", MANY),
            (0x1203, "OW US", MANY),
            (0x2002, "CS", 1),
            (0x2110, "CS", 1),
            (0x2112, "DS", 16),
            (0x2114, "CS", 16),
            (0x3000, "SQ", 1),
            (0x3002, "US SS", 3),
            (0x3006, "OW US SS", MANY),
            (0x3010, "SQ", 1),
            (0x6100, "SQ", 1),
            (0x6101, "CS", 1),
            (0x6102, "US", 256),
            (0x6110, "US", 256),
            (0x6112, "US", 1),
            (0x6114, "FL", 2),
            (0x9001, "UL", 1),
            (0x9002, "UL", 1),
            (0x9110, "SQ", 1),
            (0x9132, "SQ", 1),
            (0x9145, "SQ", 1),
        ],
    ),
    // Where a part of a slide lies on it.
    (
        0x0040,
        &[(0x072A, "DS", 1), (0x073A, "DS", 1), (0x074A, "DS", 1)],
    ),
    (
        0x0048,
        &[
            (0x0001, "FL", 1),
            (0x0002, "FL", 1),
            (0x0003, "FL", 1),
            (0x0006, "UL", 1),
            (0x0007, "UL", 1),
            (0x0008, "SQ", 1),
            (0x0010, "CS", 1),
            (0x0102, "DS", 6),
            (0x021A, "SQ", 1),
            (0x021E, "SL", 1),
            (0x021F, "SL", 1),
        ],
    ),
    (
        0x0054,
        &[
            (0x0022, "SQ", 1),
            (0x0081, "US", 1),
            (0x1000, "CS", 2),
            (0x1001, "CS", 1),
            (0x1102, "CS", 1),
            (0x1300, "DS", 1),
            (0x1321, "DS", 1),
            (0x1330, "US", 1),
        ],
    ),
    (0x2050, &[(0x0020, "CS", 1)]),
    (
        0x3004,
        &[(0x0002, "CS", 1), (0x000C, "DS", MANY), (0x000E, "DS", 1)],
    ),
    (0x5200, &[(0x9229, "SQ", 1), (0x9230, "SQ", 1)]),
];

/// The words an element of this number may hold.
fn words(tag: Tag) -> &'static [&'static str] {
    match tag {
        IMAGE_TYPE => &[
            "ORIGINAL",
            "DERIVED",
            "MIXED",
            "PRIMARY",
            "SECONDARY",
            "AXIAL",
            "LOCALIZER",
            "SINGLE PLANE",
            "BIPLANE A",
            "BIPLANE B",
            "PROJECTION IMAGE",
            "TRANSVERSE",
            "SAGITTAL",
            "CORONAL",
            "OBLIQUE",
            "VOLUME",
            "MPR",
            "MIP",
            "REFORMATTED",
            "RESAMPLED",
            "AVERAGE",
            "MAXIMUM",
            "MINIMUM",
            "SUBTRACTION",
            "STATIC",
            "DYNAMIC",
            "GATED",
            "WHOLE BODY",
            "DIFFUSION",
            "ADC",
            "FA",
            "TRACEW",
            "M",
            "P",
            "R",
            "I",
            "FFE",
            "SE",
            "IR",
            "M_FFE",
            "M_SE",
            "M_IR",
            "ND",
            "NORM",
            "DIS2D",
            "DIS3D",
            "MFSPLIT",
            "FM",
            "OTHER",
            "NONE",
        ],
        super::super::MODALITY => &[
            "AR", "BI", "BMD", "CR", "CT", "DG", "DX", "ECG", "ES", "FID", "GM", "HD", "IO",
            "IVOCT", "IVUS", "KER", "LEN", "LS", "MG", "MR", "NM", "OAM", "OCT", "OP", "OPM",
            "OPT", "OPV", "OSS", "OT", "PT", "PX", "RF", "RG", "RTDOSE", "RTIMAGE", "SC", "SEG",
            "SM", "TG", "US", "VA", "XA", "XC", // Those of older standards.
            "AS", "CD", "CF", "CP", "CS", "DD", "DF", "DM", "DS", "EC", "FA", "FS", "LP", "MA",
            "MS", "ST", "TH", "VF",
        ],
        (0x0008, 0x0064) => &["DV", "DI", "DF", "WSD", "SD", "SI", "DRW", "SYN"],
        (0x0008, 0x9205) => &["COLOR", "MONOCHROME", "MIXED", "TRUE_COLOR"],
        (0x0008, 0x9206) => &["VOLUME", "SAMPLED", "DISTORTED", "MIXED"],
        (0x0008, 0x9207) => &[
            "NONE",
            "MAX_IP",
            "MIN_IP",
            "VOLUME_RENDER",
            "SURFACE_RENDER",
            "MPR",
            "CURVED_MPR",
            "MIXED",
        ],
        (0x0008, 0x9208) => &["MAGNITUDE", "PHASE", "REAL", "IMAGINARY", "MIXED"],
        super::super::BODY_PART => &[
            "ABDOMEN",
            "ABDOMENPELVIS",
            "ADRENAL",
            "ANKLE",
            "AORTA",
            "ARM",
            "AXILLA",
            "BACK",
            "BLADDER",
            "BRAIN",
            "BREAST",
            "BRONCHUS",
            "BUTTOCK",
            "CALCANEUS",
            "CALF",
            "CAROTID",
            "CEREBELLUM",
            "CERVIX",
            "CHEEK",
            "CHEST",
            "CHESTABDOMEN",
            "CHESTABDPELVIS",
            "CLAVICLE",
            "COCCYX",
            "COLON",
            "CSPINE",
            "CTSPINE",
            "DUODENUM",
            "EAR",
            "ELBOW",
            "ESOPHAGUS",
            "EXTREMITY",
            "EYE",
            "FACE",
            "FEMUR",
            "FINGER",
            "FOOT",
            "FOREARM",
            "GALLBLADDER",
            "HAND",
            "HEAD",
            "HEADNECK",
            "HEART",
            "HIP",
            "HUMERUS",
            "ILIUM",
            "IAC",
            "JAW",
            "KIDNEY",
            "KNEE",
            "LARYNX",
            "LEG",
            "LIVER",
            "LSPINE",
            "LSSPINE",
            "LUNG",
            "MAXILLA",
            "MANDIBLE",
            "MEDIASTINUM",
            "NECK",
            "NECKCHEST",
            "NOSE",
            "ORBIT",
            "OVARY",
            "PANCREAS",
            "PAROTID",
            "PATELLA",
            "PELVIS",
            "PROSTATE",
            "RECTUM",
            "RIB",
            "SCALP",
            "SCAPULA",
            "SELLA",
            "SHOULDER",
            "SINUS",
            "SKULL",
            "SPINE",
            "SPLEEN",
            "SSPINE",
            "STERNUM",
            "STOMACH",
            "THIGH",
            "THUMB",
            "THYMUS",
            "THYROID",
            "TIBIA",
            "TLSPINE",
            "TOE",
            "TRACHEA",
            "TSPINE",
            "TMJ",
            "UTERUS",
            "WHOLEBODY",
            "WRIST",
            "ZYGOMA",
        ],
        (0x0018, 0x0020) => &["SE", "IR", "GR", "EP", "RM"],
        (0x0018, 0x0021) => &["SK", "MTC", "SS", "TRSS", "SP", "MP", "OSP", "NONE"],
        (0x0018, 0x0023) => &["2D", "3D"],
        (0x0018, 0x1140) => &["CW", "CC"],
        (0x0018, 0x1312) => &["ROW", "COL", "COLUMN"],
        (0x0018, 0x1600) => &["RECTANGULAR", "CIRCULAR", "POLYGONAL"],
        (0x0018, 0x5100) => &[
            "HFP", "HFS", "HFDR", "HFDL", "FFDR", "FFDL", "FFP", "FFS", "LFP", "LFS", "RFP", "RFS",
            "AFDR", "AFDL", "PFDR", "PFDL", "SITTING",
        ],
        (0x0018, 0x5101) => &[
            "AP", "PA", "LL", "RL", "RLD", "LLD", "RLO", "LLO", "LAT", "CC", "MLO",
        ],
        (0x0018, 0x9075) => &["DIRECTIONAL", "BMATRIX", "ISOTROPIC", "NONE"],
        (0x0020, 0x0060 | 0x0062) => &["R", "L", "U", "B"],
        super::super::PHOTOMETRIC => &[
            "MONOCHROME1",
            "MONOCHROME2",
            "PALETTE COLOR",
            "RGB",
            "YBR_FULL",
            "YBR_FULL_422",
            "YBR_PARTIAL_420",
            "YBR_ICT",
            "YBR_RCT",
        ],
        (0x0020, 0x9311) => &["3D", "3D_TEMPORAL", "TILED_FULL", "TILED_SPARSE"],
        (0x0028, 0x0301) | (0x0048, 0x0010) => &["YES", "NO"],
        (0x0028, 0x0A02) => &["GEOMETRY", "FIDUCIAL"],
        (0x0028, 0x1040) => &["LIN", "LOG", "DISP"],
        super::super::WINDOW_CURVE => &["LINEAR", "LINEAR_EXACT", "SIGMOID"],
        (0x0028, 0x2002) => &["SRGB", "ADOBERGB", "ROMMRGB", "DISPLAYP3"],
        (0x0028, 0x2110) => &["00", "01"],
        (0x0028, 0x2114) => &[
            "ISO_10918_1",
            "ISO_14495_1",
            "ISO_15444_1",
            "ISO_15444_15",
            "ISO_13818_2",
            "ISO_14496_10",
            "ISO_23008_2",
        ],
        (0x0028, 0x6101) => &["NONE", "AVG_SUB", "TID", "REV_TID"],
        (0x0054, 0x1000) => &[
            "STATIC",
            "DYNAMIC",
            "GATED",
            "WHOLE BODY",
            "IMAGE",
            "REPROJECTION",
        ],
        (0x0054, 0x1001) => &[
            "CNTS",
            "NONE",
            "CM2",
            "PCNT",
            "CPS",
            "BQML",
            "MGMINML",
            "UMOLMINML",
            "MLMING",
            "MLG",
            "1CM",
            "UMOLML",
            "PROPCNTS",
            "PROPCPS",
            "MLMINML",
            "MLML",
            "GML",
            "STDDEV",
        ],
        (0x0054, 0x1102) => &["NONE", "START", "ADMIN"],
        (0x2050, 0x0020) => &["IDENTITY", "INVERSE"],
        (0x3004, 0x0002) => &["GY", "RELATIVE"],
        // What the values are counted in.
        RESCALE_TYPE => &[
            "HU", "OD", "US", "MGML", "PCT", "ED", "Z_EFF", "HU_MOD", "EDW",
            // Those of a PET scan, and how some programs write them.
            "BQML", "GML", "CNTS", "CPS", "CM2ML", "PROPCNTS", "PROPCPS", "SUV", "Bq/ml", "BQ/ML",
            "g/ml",
        ],
        _ => &[],
    }
}

/// An element kept, in its file's own byte order.
pub(super) struct Part {
    pub tag: Tag,
    pub kind: [u8; 2],
    pub value: Vec<u8>,
}

/// How elements are kept.
pub(super) struct Keeping<'a> {
    pub salt: &'a Salt,
    /// Whether the copy writes the types of its elements out.
    pub explicit: bool,
    /// Whether to go on, asked before each item of a sequence.
    pub still: &'a dyn Fn() -> bool,
}

/// What is said of an element that is kept, unless it goes.
fn listed((group, number): Tag) -> Option<&'static Kept> {
    KEPT.iter()
        .find(|(of, _)| *of == group)?
        .1
        .iter()
        .find(|(known, _, _)| *known == number)
}

/// Each of the elements with how it is kept, `None` where it goes: of one named twice every
/// program reads the first.
pub(super) fn parts<'a, 'b>(
    elements: &'b Elements<'a>,
    how: &'b Keeping<'_>,
    depth: usize,
) -> impl Iterator<Item = (&'b Element<'a>, Option<Part>)> {
    let mut seen = HashSet::new();
    elements.list.iter().map(move |element| {
        let part = listed(element.tag)
            .filter(|_| seen.insert(element.tag))
            .and_then(|kept| keep(element, kept, elements, how, depth));
        (element, part)
    })
}

/// The type an element is kept as, of the `kinds` it may be: the one written, else the usual one
/// where none is written, where what is written says that the type is unknown, or where it reads
/// the same way. What the value holds is looked at by that type.
fn meant(written: Option<[u8; 2]>, kinds: &str, little: bool) -> Option<[u8; 2]> {
    let kinds: Vec<[u8; 2]> = kinds
        .split(' ')
        .filter_map(|kind| kind.as_bytes().try_into().ok())
        .collect();
    let usual = *kinds.first()?;
    let Some(written) = written.filter(|written| !kinds.contains(written)) else {
        return Some(written.unwrap_or(usual));
    };
    let reads = |kind: &[u8; 2]| match kind {
        b"US" | b"SS" | b"OW" => 2,
        b"UL" | b"SL" => 4,
        b"SQ" | b"AT" | b"FL" | b"FD" | b"OB" | b"UN" => 0,
        _ => 1,
    };
    let alike = reads(&usual) != 0 && reads(&usual) == reads(&written);
    // In which order the bytes of an unknown value stand is only sure in a file that has them
    // all the usual way.
    let unknown = little && matches!(&written, b"UN" | b"OB");
    (alike || unknown).then_some(usual)
}

/// A decimal number as the standard has it written, in up to 16 letters: as it stands where it
/// is, else, where a program wrote more digits than that, the nearest that is.
fn decimal(one: &str) -> Option<String> {
    const MOST: usize = 16;
    let written = one
        .bytes()
        .all(|byte| byte.is_ascii_digit() || b"+-.eE".contains(&byte));
    let number: f64 = one
        .parse()
        .ok()
        .filter(|n: &f64| written && n.is_finite())?;
    if one.len() <= MOST {
        return Some(one.to_owned());
    }
    // A whole number of so many digits counts nothing here.
    if !one.contains('.') || one.len() > 4 * MOST {
        return None;
    }
    let off = |text: &String| text.parse().map_or(f64::MAX, |n: f64| (n - number).abs());
    // Of two as near, the one written plainly.
    let plain = (0..MOST)
        .filter(|_| number.abs() < 1e16)
        .map(|digits| format!("{number:.digits$}"));
    let short = (0..MOST).map(|digits| format!("{number:.digits$e}"));
    plain
        .chain(short)
        .filter(|text| text.len() <= MOST)
        .min_by(|a, b| off(a).total_cmp(&off(b)))
}

/// A whole number as the standard has it written; one some program wrote with a point, too.
fn whole(one: &str) -> Option<String> {
    // Some programs count beyond what the standard has room for; a longer number is rather a
    // date and a time.
    let held = |one: &str| {
        one.parse::<i64>()
            .is_ok_and(|n| i32::try_from(n).is_ok() || u32::try_from(n).is_ok())
    };
    if one.len() <= 12 && held(one) {
        return Some(one.to_owned());
    }
    let number: f64 = decimal(one)?.parse().ok()?;
    let one = format!("{number:.0}");
    (number.fract() == 0.0 && held(&one)).then_some(one)
}

/// Whether the standard knows this word for this element.
fn known(tag: Tag, one: &str) -> bool {
    // Which way the picture's rows and columns run in the body.
    let way =
        || (1..=3).contains(&one.len()) && one.bytes().all(|letter| b"APRLHF".contains(&letter));
    words(tag).contains(&one) || (tag == ORIENTATION && way())
}

/// The element as it is kept among those `beside` it, or `None` where it goes.
fn keep(
    element: &Element<'_>,
    &(_, kinds, most): &Kept,
    beside: &Elements<'_>,
    how: &Keeping<'_>,
    depth: usize,
) -> Option<Part> {
    let tag = element.tag;
    let kind = meant(element.kind, kinds, beside.little)?;
    let part = |value| Some(Part { tag, kind, value });
    if kind == *b"SQ" {
        let items = element.inside.or_else(|| {
            Some(Items {
                data: element.value?,
                explicit: false,
                little: beside.little,
            })
        })?;
        return part(sequence(&items, how, depth)?);
    }
    let value = element.value?;
    // Every value as `kept` has it, where it has all of them.
    let every = |kept: &dyn Fn(&str) -> Option<String>| {
        // Counted before anything is made of them: a file may name any number.
        if value.iter().filter(|byte| **byte == b'\\').count() >= most {
            return None;
        }
        let text = text(value);
        let values: Vec<&str> = text.split('\\').map(str::trim).collect();
        let values: Option<Vec<String>> = values
            .into_iter()
            .enumerate()
            .map(|(n, one)| match one {
                _ if n.is_multiple_of(4096) && !(how.still)() => None,
                "" => Some(String::new()),
                one => kept(one),
            })
            .collect();
        Some(even(values?.join("\\").into_bytes(), kind))
    };
    let word = |one: &str| known(tag, one).then(|| one.to_owned());
    match &kind {
        b"DS" => part(every(&decimal)?),
        // How many pictures a second, which many programs write as a fraction though it may be none.
        b"IS" if matches!(tag, super::super::CINE_RATE | super::super::SHOWN_RATE) => {
            part(every(&|one| whole(one).or_else(|| decimal(one)))?)
        }
        b"IS" => part(every(&whole)?),
        // What kind of picture it is starts with words every program knows and may end in a
        // program's own, which go.
        b"CS" if tag == IMAGE_TYPE => {
            let text = text(value);
            let known: Vec<&str> = text
                .split('\\')
                .map(str::trim)
                .take_while(|one| words(tag).contains(one))
                .take(most)
                .collect();
            let known = if known.len() < 2 {
                "DERIVED\\SECONDARY".to_owned()
            } else {
                known.join("\\")
            };
            part(even(known.into_bytes(), kind))
        }
        // Values counted in what the standard has no word for are not in the usual unit either,
        // which a file that says nothing is taken to mean.
        b"LO" if tag == RESCALE_TYPE => part(every(&|one| {
            Some(word(one).unwrap_or_else(|| UNSPECIFIED.to_owned()))
        })?),
        b"CS" | b"LO" => part(every(&word)?),
        b"UI" => {
            let uid = text(value);
            let uid = uid.trim();
            let new = if uid.is_empty() || (tag == FRAME_OF_REFERENCE && atlas(uid)) {
                uid.to_owned()
            } else {
                fresh(uid, how.salt)
            };
            part(even(new.into_bytes(), kind))
        }
        b"OW" => fits(value, tag, beside).then(|| part(value.to_vec()))?,
        _ if most == MANY => fits(value, tag, beside).then(|| part(value.to_vec()))?,
        _ => {
            let size = match &kind {
                b"US" | b"SS" => 2,
                b"FD" => 8,
                _ => 4,
            };
            let count = value.len() / size;
            (count > 0 && count <= most && value.len().is_multiple_of(size))
                .then(|| part(value.to_vec()))?
        }
    }
}

/// Whether a number names one of the atlases of the brain the standard lists, which many files
/// lie in: it says nothing of whose picture it is.
fn atlas(uid: &str) -> bool {
    uid.strip_prefix("1.2.840.10008.1.4.")
        .is_some_and(|rest| short(rest, 2))
}

/// Whether `text` is up to `most` numbers of up to three digits, apart by dots.
fn short(text: &str, most: usize) -> bool {
    let parts: Vec<&str> = text.split('.').collect();
    parts.len() <= most
        && parts.iter().all(|part| {
            (1..=3).contains(&part.len()) && part.bytes().all(|byte| byte.is_ascii_digit())
        })
}

/// The kind of picture a copy says it is: the file's own where the standard gives it, else a
/// captured picture, which any picture may be.
pub(super) fn class(said: &str) -> String {
    const PICTURES: &str = "1.2.840.10008.5.1.4.1.1.";
    match said.strip_prefix(PICTURES) {
        Some(rest) if short(rest, 5) => said.to_owned(),
        _ => format!("{PICTURES}7"),
    }
}

/// Whether the colours of a palette, or the steps of a curve, are as many as the element before
/// them says, with nothing after them.
fn fits(value: &[u8], (group, number): Tag, beside: &Elements<'_>) -> bool {
    let said = match number {
        0x3006 => 0x3002,
        colours => colours - 0x0100,
    };
    let Some([low, high, ..]) = beside.value((group, said)) else {
        return false;
    };
    let count = if beside.little {
        u16::from_le_bytes([*low, *high])
    } else {
        u16::from_be_bytes([*low, *high])
    };
    // 65,536 of them do not fit the number, which is 0 then.
    let count = if count == 0 {
        65536
    } else {
        usize::from(count)
    };
    value.len() == count * 2 || value.len() == count.next_multiple_of(2)
}

/// A sequence with only what is kept of its items, each with its length; `None` where nothing is.
fn sequence(items: &Items<'_>, how: &Keeping<'_>, depth: usize) -> Option<Vec<u8>> {
    if depth >= MOST_DEPTH {
        return None;
    }
    let mut reader = Reader {
        data: items.data,
        at: 0,
        little: items.little,
    };
    let writer = || Writer {
        out: Vec::new(),
        little: items.little,
        explicit: how.explicit,
    };
    let mut out = writer();
    let mut any = false;
    for _ in 0..MOST_ITEMS {
        if !(how.still)() {
            return None;
        }
        let Some(length) = item(&mut reader) else {
            break;
        };
        let mut held = Elements {
            list: Vec::new(),
            little: items.little,
        };
        // An item may name the same element any number of times; only the first counts.
        let mut seen = HashSet::new();
        walk(&mut reader, length, items.explicit, depth, &mut |element| {
            if listed(element.tag).is_some() && seen.insert(element.tag) {
                held.list.push(*element);
            }
        })?;
        let mut inner = writer();
        for (_, part) in parts(&held, how, depth + 1) {
            if let Some(part) = part {
                any = true;
                inner.element(part.tag, part.kind, &part.value).ok()?;
            }
        }
        // An item stays where it was, though empty: the frames of a file are counted by them.
        out.tag(ITEM);
        out.four(u32::try_from(inner.out.len()).ok()?);
        out.out.append(&mut inner.out);
    }
    any.then_some(out.out)
}

#[cfg(test)]
mod tests {
    use super::super::super::tests::{ds, element, us};
    use super::super::super::{Header, tests::file};
    use super::*;

    /// What is kept of one element among others.
    fn kept(elements: &[Vec<u8>], tag: Tag) -> Option<String> {
        let bytes = file("1.2.840.10008.1.2.1", elements, Vec::new());
        let header = Header::read(&bytes).ok()?;
        let how = Keeping {
            salt: &[1; 32],
            explicit: true,
            still: &|| true,
        };
        let (_, part) = parts(&header.values, &how, 0).find(|(one, _)| one.tag == tag)?;
        part.map(|part| text(&part.value))
    }

    #[test]
    fn a_word_is_kept_only_where_the_standard_knows_it() {
        let cs = |number: u16, value: &str| {
            kept(
                &[element(0x0018, number, b"CS", value.as_bytes())],
                (0x0018, number),
            )
        };
        assert_eq!(cs(0x0015, "KNEE").as_deref(), Some("KNEE"));
        assert_eq!(cs(0x0015, "DOE JANE 1970010"), None);
        assert_eq!(cs(0x1508, "DOE_JANE"), None, "an element nobody listed");
        let kind = |value: &[u8]| kept(&[element(0x0008, 0x0008, b"CS", value)], (0x0008, 0x0008));
        assert_eq!(
            kind(b"ORIGINAL\\PRIMARY\\AXIAL\\DOE_JANE ").as_deref(),
            Some("ORIGINAL\\PRIMARY\\AXIAL")
        );
        assert_eq!(kind(b"DOE\\JANE").as_deref(), Some("DERIVED\\SECONDARY"));
        let way = |value: &[u8]| kept(&[element(0x0020, 0x0020, b"CS", value)], ORIENTATION);
        assert_eq!(way(b"L\\PF").as_deref(), Some("L\\PF"));
        assert_eq!(way(b"L\\JANE"), None);
        let unit = |value: &[u8]| kept(&[element(0x0028, 0x1054, b"LO", value)], RESCALE_TYPE);
        assert_eq!(unit(b"HU").as_deref(), Some("HU"));
        assert_eq!(unit(b"SUV ").as_deref(), Some("SUV"));
        assert_eq!(unit(b"Jane").as_deref(), Some("UNKNOWN"));
    }

    #[test]
    fn a_number_is_kept_only_as_one_and_as_many_as_it_should_be() {
        let one = |part: Vec<u8>, tag| kept(&[part], tag);
        let spacing = (0x0028, 0x0030);
        assert_eq!(
            one(ds(spacing.0, spacing.1, " 0.5\\0.25"), spacing).as_deref(),
            Some("0.5\\0.25")
        );
        for wrong in [
            "0.5\\0.5\\19700101",
            "Jane",
            "inf",
            "1e999",
            "12345678901234567",
        ] {
            assert_eq!(
                one(ds(spacing.0, spacing.1, wrong), spacing),
                None,
                "{wrong}"
            );
        }
        // More digits than the standard allows are cut to the nearest number it does.
        for (long, short) in [
            ("0.46679687500000006\\0.5", "0.466796875\\0.5"),
            ("-1024.0000000000001", "-1024"),
            ("0.000012345678901234", "1.23456789012e-5"),
        ] {
            let kept = one(ds(spacing.0, spacing.1, long), spacing);
            assert_eq!(kept.as_deref(), Some(short), "{long}");
        }
        let frames = (0x0028, 0x0008);
        let count = |value: &[u8]| one(element(frames.0, frames.1, b"IS", value), frames);
        assert_eq!(count(b"2.0 ").as_deref(), Some("2"));
        assert_eq!(count(b"2.5 "), None);
        assert_eq!(count(b"4294967295").as_deref(), Some("4294967295"));
        assert_eq!(count(b"20241203101010"), None, "a date and a time");
        let rate = (0x0018, 0x0040);
        let rate = |value: &[u8]| one(element(rate.0, rate.1, b"IS", value), rate);
        assert_eq!(rate(b"29.97 ").as_deref(), Some("29.97"));
        assert_eq!(rate(b"Jane"), None);
        let numbers = element(0x0020, 0x1070, b"IS", b"197001");
        assert_eq!(one(numbers, (0x0020, 0x1070)), None);
        let rows = element(0x0028, 0x0010, b"US", b"Jane");
        assert_eq!(one(rows, (0x0028, 0x0010)), None, "two values of one");
        let named = element(0x0028, 0x0010, b"LO", b"Ja");
        assert_eq!(one(named, (0x0028, 0x0010)), None, "of another type");
        // A type that is unknown, or reads the same way, is the one it must be.
        for (kind, value) in [(b"UN", b"0.5\\0.5 "), (b"LO", b"0.5\\0.5 ")] {
            let kept = one(element(spacing.0, spacing.1, kind, value), spacing);
            assert_eq!(kept.as_deref(), Some("0.5\\0.5"));
        }
        let named = element(spacing.0, spacing.1, b"UN", b"Jane Doe");
        assert_eq!(one(named, spacing), None);
        let rows = element(0x0028, 0x0010, b"SS", b"a\0");
        assert_eq!(one(rows, (0x0028, 0x0010)).as_deref(), Some("a"));
        // Of one named twice the first counts, though it goes.
        let twice = [
            ds(spacing.0, spacing.1, "Jane"),
            ds(spacing.0, spacing.1, "1\\1"),
        ];
        assert_eq!(kept(&twice, spacing), None);
        assert_eq!(
            one(
                element(0x0028, 0x2000, b"OB", b"a profile of Jane "),
                (0x0028, 0x2000)
            ),
            None
        );
    }

    #[test]
    fn a_palette_is_kept_as_long_as_it_says() {
        let said = element(0x0028, 0x1101, b"US", &[2, 0, 0, 0, 16, 0]);
        let colours = |value: &[u8]| {
            kept(
                &[said.clone(), element(0x0028, 0x1201, b"OW", value)],
                (0x0028, 0x1201),
            )
            .is_some()
        };
        assert!(colours(&[1, 1, 2, 2]));
        assert!(!colours(b"\x01\x01\x02\x02Jane"));
        assert_eq!(kept(&[us(0x0028, 0x1201, 7)], (0x0028, 0x1201)), None);
    }

    #[test]
    fn unique_numbers_become_others_and_a_kind_of_picture_is_a_known_one() {
        let frame =
            |uid: &[u8]| kept(&[element(0x0020, 0x0052, b"UI", uid)], (0x0020, 0x0052)).unwrap();
        assert_eq!(frame(b"1.2.840.10008.1.4.1.1\0"), "1.2.840.10008.1.4.1.1");
        assert!(frame(b"1.2.840.10008.Jane Doe").starts_with("2.25."));
        assert!(frame(b"1.2.840.10008.1.4.19700101").starts_with("2.25."));
        assert_eq!(
            class("1.2.840.10008.5.1.4.1.1.77.1.5.1"),
            "1.2.840.10008.5.1.4.1.1.77.1.5.1"
        );
        for odd in ["Jane Doe", "1.2.840.113619.4.30", ""] {
            assert_eq!(class(odd), "1.2.840.10008.5.1.4.1.1.7", "{odd}");
        }
    }
}
