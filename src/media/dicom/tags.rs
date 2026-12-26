//! Every element of a DICOM file as text, for Properties: its name where the standard's usual
//! ones hold it, its number, and its value; a sequence's elements follow it, set in by depth.
use super::{Element, Header, ITEM, Items, MOST_DEPTH, Reader, Tag, item, text, walk};

/// One element as Properties lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// What the elements around it are about, such as `Patient`.
    pub group: String,
    /// Its name and number, as `Modality (0008,0060)`.
    pub label: String,
    pub value: String,
}

/// The most elements listed; the last row says so where a file holds more.
const MOST_ROWS: usize = 5000;
/// The most characters of a value shown.
const MOST_TEXT: usize = 1024;
/// The most numbers of a value shown.
const MOST_NUMBERS: usize = 32;

/// The usual elements: number, type and name.
#[rustfmt::skip]
const NAMES: &[(Tag, &[u8; 2], &str)] = &[
    ((0x0002, 0x0000), b"UL", "Meta information length"),
    ((0x0002, 0x0001), b"OB", "Meta information version"),
    ((0x0002, 0x0002), b"UI", "Media storage SOP class"),
    ((0x0002, 0x0003), b"UI", "Media storage SOP instance"),
    ((0x0002, 0x0010), b"UI", "Transfer syntax"),
    ((0x0002, 0x0012), b"UI", "Implementation class"),
    ((0x0002, 0x0013), b"SH", "Implementation version"),
    ((0x0002, 0x0016), b"AE", "Source application"),
    ((0x0008, 0x0005), b"CS", "Specific character set"),
    ((0x0008, 0x0008), b"CS", "Image type"),
    ((0x0008, 0x0012), b"DA", "Instance creation date"),
    ((0x0008, 0x0013), b"TM", "Instance creation time"),
    ((0x0008, 0x0014), b"UI", "Instance creator"),
    ((0x0008, 0x0016), b"UI", "SOP class"),
    ((0x0008, 0x0018), b"UI", "SOP instance"),
    ((0x0008, 0x0020), b"DA", "Study date"),
    ((0x0008, 0x0021), b"DA", "Series date"),
    ((0x0008, 0x0022), b"DA", "Acquisition date"),
    ((0x0008, 0x0023), b"DA", "Content date"),
    ((0x0008, 0x002A), b"DT", "Acquisition date and time"),
    ((0x0008, 0x0030), b"TM", "Study time"),
    ((0x0008, 0x0031), b"TM", "Series time"),
    ((0x0008, 0x0032), b"TM", "Acquisition time"),
    ((0x0008, 0x0033), b"TM", "Content time"),
    ((0x0008, 0x0050), b"SH", "Accession number"),
    ((0x0008, 0x0060), b"CS", "Modality"),
    ((0x0008, 0x0064), b"CS", "Conversion type"),
    ((0x0008, 0x0068), b"CS", "Presentation intent"),
    ((0x0008, 0x0070), b"LO", "Manufacturer"),
    ((0x0008, 0x0080), b"LO", "Institution"),
    ((0x0008, 0x0081), b"ST", "Institution address"),
    ((0x0008, 0x0090), b"PN", "Referring physician"),
    ((0x0008, 0x0100), b"SH", "Code value"),
    ((0x0008, 0x0102), b"SH", "Coding scheme"),
    ((0x0008, 0x0104), b"LO", "Code meaning"),
    ((0x0008, 0x0201), b"SH", "Time zone offset from UTC"),
    ((0x0008, 0x1010), b"SH", "Station"),
    ((0x0008, 0x1030), b"LO", "Study description"),
    ((0x0008, 0x1032), b"SQ", "Procedure code"),
    ((0x0008, 0x103E), b"LO", "Series description"),
    ((0x0008, 0x1040), b"LO", "Department"),
    ((0x0008, 0x1048), b"PN", "Physicians of record"),
    ((0x0008, 0x1050), b"PN", "Performing physician"),
    ((0x0008, 0x1060), b"PN", "Reading physician"),
    ((0x0008, 0x1070), b"PN", "Operators"),
    ((0x0008, 0x1080), b"LO", "Admitting diagnoses"),
    ((0x0008, 0x1090), b"LO", "Manufacturer's model"),
    ((0x0008, 0x1110), b"SQ", "Referenced study"),
    ((0x0008, 0x1111), b"SQ", "Referenced procedure step"),
    ((0x0008, 0x1115), b"SQ", "Referenced series"),
    ((0x0008, 0x1140), b"SQ", "Referenced image"),
    ((0x0008, 0x1150), b"UI", "Referenced SOP class"),
    ((0x0008, 0x1155), b"UI", "Referenced SOP instance"),
    ((0x0008, 0x2111), b"ST", "Derivation description"),
    ((0x0008, 0x2112), b"SQ", "Source image"),
    ((0x0008, 0x2144), b"IS", "Recommended display rate, frames a second"),
    ((0x0008, 0x2218), b"SQ", "Anatomic region"),
    ((0x0010, 0x0010), b"PN", "Patient's name"),
    ((0x0010, 0x0020), b"LO", "Patient ID"),
    ((0x0010, 0x0021), b"LO", "Issuer of patient ID"),
    ((0x0010, 0x0022), b"CS", "Type of patient ID"),
    ((0x0010, 0x0030), b"DA", "Birth date"),
    ((0x0010, 0x0032), b"TM", "Birth time"),
    ((0x0010, 0x0040), b"CS", "Sex"),
    ((0x0010, 0x1000), b"LO", "Other patient IDs"),
    ((0x0010, 0x1001), b"PN", "Other patient names"),
    ((0x0010, 0x1002), b"SQ", "Other patient IDs"),
    ((0x0010, 0x1010), b"AS", "Age"),
    ((0x0010, 0x1020), b"DS", "Height, m"),
    ((0x0010, 0x1030), b"DS", "Weight, kg"),
    ((0x0010, 0x1040), b"LO", "Address"),
    ((0x0010, 0x2110), b"LO", "Allergies"),
    ((0x0010, 0x2154), b"SH", "Telephone"),
    ((0x0010, 0x2160), b"SH", "Ethnic group"),
    ((0x0010, 0x21B0), b"LT", "Additional history"),
    ((0x0010, 0x21C0), b"US", "Pregnancy status"),
    ((0x0010, 0x4000), b"LT", "Patient comments"),
    ((0x0012, 0x0062), b"CS", "Identity removed"),
    ((0x0012, 0x0063), b"LO", "How the identity was removed"),
    ((0x0018, 0x0010), b"LO", "Contrast agent"),
    ((0x0018, 0x0015), b"CS", "Body part"),
    ((0x0018, 0x0020), b"CS", "Scanning sequence"),
    ((0x0018, 0x0021), b"CS", "Sequence variant"),
    ((0x0018, 0x0022), b"CS", "Scan options"),
    ((0x0018, 0x0023), b"CS", "MR acquisition type"),
    ((0x0018, 0x0024), b"SH", "Sequence name"),
    ((0x0018, 0x0025), b"CS", "Angio"),
    ((0x0018, 0x0040), b"IS", "Cine rate, frames a second"),
    ((0x0018, 0x0050), b"DS", "Slice thickness, mm"),
    ((0x0018, 0x0060), b"DS", "Tube voltage, kV"),
    ((0x0018, 0x0080), b"DS", "Repetition time, ms"),
    ((0x0018, 0x0081), b"DS", "Echo time, ms"),
    ((0x0018, 0x0082), b"DS", "Inversion time, ms"),
    ((0x0018, 0x0083), b"DS", "Averages"),
    ((0x0018, 0x0084), b"DS", "Imaging frequency, MHz"),
    ((0x0018, 0x0085), b"SH", "Imaged nucleus"),
    ((0x0018, 0x0086), b"IS", "Echo number"),
    ((0x0018, 0x0087), b"DS", "Field strength, T"),
    ((0x0018, 0x0088), b"DS", "Spacing between slices, mm"),
    ((0x0018, 0x0089), b"IS", "Phase encoding steps"),
    ((0x0018, 0x0090), b"DS", "Data collection diameter, mm"),
    ((0x0018, 0x0091), b"IS", "Echo train length"),
    ((0x0018, 0x0093), b"DS", "Percent sampling"),
    ((0x0018, 0x0094), b"DS", "Percent phase field of view"),
    ((0x0018, 0x0095), b"DS", "Pixel bandwidth, Hz"),
    ((0x0018, 0x1000), b"LO", "Device serial number"),
    ((0x0018, 0x1016), b"LO", "Capture device manufacturer"),
    ((0x0018, 0x1018), b"LO", "Capture device model"),
    ((0x0018, 0x1020), b"LO", "Software version"),
    ((0x0018, 0x1030), b"LO", "Protocol"),
    ((0x0018, 0x1040), b"LO", "Contrast route"),
    ((0x0018, 0x1050), b"DS", "Spatial resolution, mm"),
    ((0x0018, 0x1060), b"DS", "Trigger time, ms"),
    ((0x0018, 0x1063), b"DS", "Frame time, ms"),
    ((0x0018, 0x1065), b"DS", "Frame times, ms"),
    ((0x0018, 0x1066), b"DS", "Frame delay, ms"),
    ((0x0018, 0x1088), b"IS", "Heart rate"),
    ((0x0018, 0x1100), b"DS", "Reconstruction diameter, mm"),
    ((0x0018, 0x1110), b"DS", "Source to detector, mm"),
    ((0x0018, 0x1111), b"DS", "Source to patient, mm"),
    ((0x0018, 0x1114), b"DS", "Estimated magnification"),
    ((0x0018, 0x1120), b"DS", "Gantry tilt, degrees"),
    ((0x0018, 0x1130), b"DS", "Table height, mm"),
    ((0x0018, 0x1140), b"CS", "Rotation direction"),
    ((0x0018, 0x1150), b"IS", "Exposure time, ms"),
    ((0x0018, 0x1151), b"IS", "Tube current, mA"),
    ((0x0018, 0x1152), b"IS", "Exposure, mAs"),
    ((0x0018, 0x1160), b"SH", "Filter type"),
    ((0x0018, 0x1164), b"DS", "Imager pixel spacing, mm"),
    ((0x0018, 0x1170), b"IS", "Generator power, kW"),
    ((0x0018, 0x1190), b"DS", "Focal spots, mm"),
    ((0x0018, 0x1200), b"DA", "Last calibration date"),
    ((0x0018, 0x1210), b"SH", "Convolution kernel"),
    ((0x0018, 0x1250), b"SH", "Receive coil"),
    ((0x0018, 0x1251), b"SH", "Transmit coil"),
    ((0x0018, 0x1310), b"US", "Acquisition matrix"),
    ((0x0018, 0x1312), b"CS", "Phase encoding direction"),
    ((0x0018, 0x1314), b"DS", "Flip angle, degrees"),
    ((0x0018, 0x1316), b"DS", "SAR, W/kg"),
    ((0x0018, 0x1400), b"LO", "Processing description"),
    ((0x0018, 0x2010), b"DS", "Scanned pixel spacing, mm"),
    ((0x0018, 0x5100), b"CS", "Patient position"),
    ((0x0018, 0x5101), b"CS", "View position"),
    ((0x0018, 0x6011), b"SQ", "Ultrasound regions"),
    ((0x0018, 0x6012), b"US", "Region format"),
    ((0x0018, 0x6014), b"US", "Region data"),
    ((0x0018, 0x6016), b"UL", "Region flags"),
    ((0x0018, 0x6018), b"UL", "Region left"),
    ((0x0018, 0x601A), b"UL", "Region top"),
    ((0x0018, 0x601C), b"UL", "Region right"),
    ((0x0018, 0x601E), b"UL", "Region bottom"),
    ((0x0018, 0x6020), b"SL", "Reference pixel across"),
    ((0x0018, 0x6022), b"SL", "Reference pixel down"),
    ((0x0018, 0x6024), b"US", "Units across"),
    ((0x0018, 0x6026), b"US", "Units down"),
    ((0x0018, 0x6028), b"FD", "Value at the reference across"),
    ((0x0018, 0x602A), b"FD", "Value at the reference down"),
    ((0x0018, 0x602C), b"FD", "Size of a pixel across"),
    ((0x0018, 0x602E), b"FD", "Size of a pixel down"),
    ((0x0018, 0x9087), b"FD", "Diffusion weighting, s/mm²"),
    ((0x0020, 0x000D), b"UI", "Study instance"),
    ((0x0020, 0x000E), b"UI", "Series instance"),
    ((0x0020, 0x0010), b"SH", "Study ID"),
    ((0x0020, 0x0011), b"IS", "Series number"),
    ((0x0020, 0x0012), b"IS", "Acquisition number"),
    ((0x0020, 0x0013), b"IS", "Instance number"),
    ((0x0020, 0x0020), b"CS", "Patient orientation"),
    ((0x0020, 0x0032), b"DS", "Image position, mm"),
    ((0x0020, 0x0037), b"DS", "Image orientation"),
    ((0x0020, 0x0052), b"UI", "Frame of reference"),
    ((0x0020, 0x0060), b"CS", "Laterality"),
    ((0x0020, 0x0062), b"CS", "Image laterality"),
    ((0x0020, 0x0100), b"IS", "Temporal position"),
    ((0x0020, 0x0105), b"IS", "Temporal positions"),
    ((0x0020, 0x1002), b"IS", "Images in the acquisition"),
    ((0x0020, 0x1040), b"LO", "Position reference"),
    ((0x0020, 0x1041), b"DS", "Slice location, mm"),
    ((0x0020, 0x4000), b"LT", "Image comments"),
    ((0x0020, 0x9057), b"UL", "Position in the stack"),
    ((0x0020, 0x9111), b"SQ", "Frame content"),
    ((0x0020, 0x9113), b"SQ", "Plane position"),
    ((0x0020, 0x9116), b"SQ", "Plane orientation"),
    ((0x0020, 0x9128), b"UL", "Temporal position of the frame"),
    ((0x0020, 0x9157), b"UL", "Dimension indexes"),
    ((0x0028, 0x0002), b"US", "Samples per pixel"),
    ((0x0028, 0x0004), b"CS", "Photometric interpretation"),
    ((0x0028, 0x0006), b"US", "Planar configuration"),
    ((0x0028, 0x0008), b"IS", "Frames"),
    ((0x0028, 0x0009), b"AT", "Frame increment pointer"),
    ((0x0028, 0x0010), b"US", "Rows"),
    ((0x0028, 0x0011), b"US", "Columns"),
    ((0x0028, 0x0030), b"DS", "Pixel spacing, mm"),
    ((0x0028, 0x0034), b"IS", "Pixel aspect ratio"),
    ((0x0028, 0x0100), b"US", "Bits allocated"),
    ((0x0028, 0x0101), b"US", "Bits stored"),
    ((0x0028, 0x0102), b"US", "High bit"),
    ((0x0028, 0x0103), b"US", "Pixel representation"),
    ((0x0028, 0x0106), b"US", "Smallest pixel value"),
    ((0x0028, 0x0107), b"US", "Largest pixel value"),
    ((0x0028, 0x0120), b"US", "Pixel padding value"),
    ((0x0028, 0x0301), b"CS", "Burned-in annotation"),
    ((0x0028, 0x0303), b"CS", "Dates and times"),
    ((0x0028, 0x0A02), b"CS", "Pixel spacing calibration"),
    ((0x0028, 0x1040), b"CS", "Pixel intensity relationship"),
    ((0x0028, 0x1050), b"DS", "Window centre"),
    ((0x0028, 0x1051), b"DS", "Window width"),
    ((0x0028, 0x1052), b"DS", "Rescale intercept"),
    ((0x0028, 0x1053), b"DS", "Rescale slope"),
    ((0x0028, 0x1054), b"LO", "Rescale type"),
    ((0x0028, 0x1055), b"LO", "Window explanation"),
    ((0x0028, 0x1056), b"CS", "Window curve"),
    ((0x0028, 0x1101), b"US", "Red palette descriptor"),
    ((0x0028, 0x1102), b"US", "Green palette descriptor"),
    ((0x0028, 0x1103), b"US", "Blue palette descriptor"),
    ((0x0028, 0x1201), b"OW", "Red palette"),
    ((0x0028, 0x1202), b"OW", "Green palette"),
    ((0x0028, 0x1203), b"OW", "Blue palette"),
    ((0x0028, 0x2110), b"CS", "Lossy compression"),
    ((0x0028, 0x2112), b"DS", "Lossy compression ratio"),
    ((0x0028, 0x3002), b"US", "Lookup table descriptor"),
    ((0x0028, 0x3006), b"OW", "Lookup table"),
    ((0x0028, 0x3010), b"SQ", "VOI lookup table"),
    ((0x0028, 0x9110), b"SQ", "Pixel measures"),
    ((0x0028, 0x9132), b"SQ", "Frame window"),
    ((0x0028, 0x9145), b"SQ", "Pixel value transformation"),
    ((0x0032, 0x1032), b"PN", "Requesting physician"),
    ((0x0032, 0x1033), b"LO", "Requesting service"),
    ((0x0032, 0x1060), b"LO", "Requested procedure"),
    ((0x0040, 0x0244), b"DA", "Procedure step start date"),
    ((0x0040, 0x0245), b"TM", "Procedure step start time"),
    ((0x0040, 0x0253), b"SH", "Procedure step ID"),
    ((0x0040, 0x0254), b"LO", "Procedure step description"),
    ((0x0040, 0x0275), b"SQ", "Request attributes"),
    ((0x0040, 0x1001), b"SH", "Requested procedure ID"),
    ((0x0054, 0x1001), b"CS", "Units"),
    ((0x0088, 0x0140), b"UI", "Storage media file set"),
    ((0x2050, 0x0020), b"CS", "Presentation shape"),
    ((0x3004, 0x0002), b"CS", "Dose units"),
    ((0x3004, 0x000C), b"DS", "Offsets of the frames, mm"),
    ((0x3004, 0x000E), b"DS", "Dose of a value"),
    ((0x5200, 0x9229), b"SQ", "Shared by all frames"),
    ((0x5200, 0x9230), b"SQ", "Of each frame"),
];

/// The type of the element of this number, for files that write none out.
#[cfg(feature = "medical")]
pub(super) fn kind(tag: Tag) -> Option<[u8; 2]> {
    NAMES
        .iter()
        .find(|(known, _, _)| *known == tag)
        .map(|(_, kind, _)| **kind)
}

/// The elements of the file in its order, up to the pixels, whose size the last row gives.
pub fn list(bytes: &[u8]) -> Vec<Row> {
    let Ok(header) = Header::read(bytes) else {
        return Vec::new();
    };
    let mut rows = Vec::new();
    for element in header.meta.iter().chain(&header.values.list) {
        add(&mut rows, element, header.little, &group(element.tag), 0);
    }
    if let Some(pixels) = &header.pixels {
        rows.push(Row {
            group: group(super::PIXEL_DATA),
            label: label(super::PIXEL_DATA, "Pixel data", 0),
            value: format!("({} bytes)", pixels.data.len()),
        });
    }
    rows
}

/// What an element of this number is.
pub(super) fn name(tag: Tag) -> &'static str {
    match NAMES.iter().find(|(known, _, _)| *known == tag) {
        Some((_, _, name)) => name,
        None if tag.1 == 0 => "Group length",
        None if tag.0 % 2 == 1 && (0x10..=0xFF).contains(&tag.1) => "Private creator",
        None if tag.0 % 2 == 1 => "Private",
        None => "Element",
    }
}

/// Adds an element, and after a sequence the elements of its items, all under `group`.
fn add(rows: &mut Vec<Row>, element: &Element<'_>, little: bool, group: &str, depth: usize) {
    if rows.len() > MOST_ROWS {
        return;
    }
    if rows.len() == MOST_ROWS {
        rows.push(Row {
            group: group.to_owned(),
            label: "Note".into(),
            value: format!("The file holds more than the {MOST_ROWS} elements listed."),
        });
        return;
    }
    // The meta group is little-endian whatever the rest is.
    let little = little || element.tag.0 == 0x0002;
    let known = NAMES.iter().find(|(tag, _, _)| *tag == element.tag);
    let name = name(element.tag);
    let kind = element.kind.or(known.map(|(_, kind, _)| **kind));
    // Where the file writes no types out, a sequence of a stated length is known by its name,
    // or by starting with an item's own mark.
    let unnamed = element.value.filter(|value| {
        element.kind.is_none()
            && (kind == Some(*b"SQ") || known.is_none() && starts_item(value, little))
    });
    let items = unnamed.map(|data| Items {
        data,
        explicit: false,
        little,
    });
    let inside = element.inside.as_ref().or(items.as_ref());
    let at = rows.len();
    rows.push(Row {
        group: group.to_owned(),
        label: label(element.tag, name, depth),
        value: element
            .value
            .filter(|_| inside.is_none())
            .map(|value| shown(value, kind, little))
            .unwrap_or_default(),
    });
    let Some(inside) = inside else {
        return;
    };
    let mut reader = Reader {
        data: inside.data,
        at: 0,
        little: inside.little,
    };
    let mut items = 0_usize;
    if depth < MOST_DEPTH {
        while rows.len() <= MOST_ROWS {
            let Some(length) = item(&mut reader) else {
                break;
            };
            items += 1;
            let before = rows.len();
            if walk(
                &mut reader,
                length,
                inside.explicit,
                depth,
                &mut |element| {
                    add(rows, element, inside.little, group, depth + 1);
                },
            )
            .is_none()
            {
                break;
            }
            // Where an item starts, its first element says which it is.
            if let Some(first) = rows.get_mut(before) {
                first.label = format!("{} · item {items}", first.label);
            }
        }
    }
    rows[at].value = match items {
        0 => "(empty sequence)".into(),
        1 => "(1 item)".into(),
        items => format!("({items} items)"),
    };
}

/// Whether a value starts as the items of a sequence do.
fn starts_item(value: &[u8], little: bool) -> bool {
    let mut reader = Reader {
        data: value,
        at: 0,
        little,
    };
    reader.peek_tag() == Some(ITEM) && reader.take(8).is_some()
}

fn label((group, number): Tag, name: &str, depth: usize) -> String {
    format!(
        "{}{name} ({group:04X},{number:04X})",
        "› ".repeat(depth.min(4))
    )
}

/// What the elements of a group are about.
fn group((group, _): Tag) -> String {
    match group {
        0x0002 => "The file".into(),
        0x0008 => "Study".into(),
        0x0010 => "Patient".into(),
        0x0012 => "Clinical trial".into(),
        0x0018 => "Acquisition".into(),
        0x0020 => "Position in the series".into(),
        0x0028 | 0x7FE0 => "Picture".into(),
        0x0032 | 0x0040 => "Procedure".into(),
        0x0054 => "Nuclear medicine".into(),
        0x2050 => "Presentation".into(),
        group if group % 2 == 1 => format!("Private {group:04X}"),
        group => format!("Group {group:04X}"),
    }
}

/// A value as text: numbers by their type, text as it is, anything else by its size.
pub(super) fn shown(value: &[u8], kind: Option<[u8; 2]>, little: bool) -> String {
    /// The numbers of `N` bytes each, as `one` reads them from little-endian bytes.
    fn numbers<const N: usize, T: ToString>(
        value: &[u8],
        little: bool,
        one: impl Fn([u8; N]) -> T,
    ) -> String {
        let (all, _) = value.as_chunks::<N>();
        let count = all.len();
        let mut shown: Vec<String> = all
            .iter()
            .take(MOST_NUMBERS)
            .map(|bytes| {
                let mut bytes = *bytes;
                if !little {
                    bytes.reverse();
                }
                one(bytes).to_string()
            })
            .collect();
        if count > MOST_NUMBERS {
            shown.push(format!("… ({count} values)"));
        }
        shown.join(", ")
    }
    match kind.as_ref() {
        Some(b"US") => numbers(value, little, u16::from_le_bytes),
        Some(b"SS") => numbers(value, little, i16::from_le_bytes),
        Some(b"UL") => numbers(value, little, u32::from_le_bytes),
        Some(b"SL") => numbers(value, little, i32::from_le_bytes),
        Some(b"UV") => numbers(value, little, u64::from_le_bytes),
        Some(b"SV") => numbers(value, little, i64::from_le_bytes),
        Some(b"FL") => numbers(value, little, f32::from_le_bytes),
        Some(b"FD") => numbers(value, little, f64::from_le_bytes),
        // Another element's number, a group then an element.
        Some(b"AT") => {
            let pairs: Vec<String> = value
                .as_chunks::<4>()
                .0
                .iter()
                .take(MOST_NUMBERS)
                .map(|p| {
                    let of = |a: u8, b: u8| {
                        if little {
                            u16::from_le_bytes([a, b])
                        } else {
                            u16::from_be_bytes([a, b])
                        }
                    };
                    format!("({:04X},{:04X})", of(p[0], p[1]), of(p[2], p[3]))
                })
                .collect();
            pairs.join(", ")
        }
        Some(b"OB" | b"OW" | b"OD" | b"OF" | b"OL" | b"OV") => {
            format!("({} bytes)", value.len())
        }
        Some(b"UN") | None => {
            let plain = value
                .strip_suffix(&[0])
                .unwrap_or(value)
                .iter()
                .all(|b| (0x20..0x7F).contains(b));
            if plain {
                words(value)
            } else {
                format!("({} bytes)", value.len())
            }
        }
        Some(_) => words(value),
    }
}

/// A text value, cut where it is long.
fn words(value: &[u8]) -> String {
    // Four bytes a character at most.
    let long = value.len() > MOST_TEXT * 4;
    let whole = text(&value[..value.len().min(MOST_TEXT * 4)]);
    if long || whole.chars().count() > MOST_TEXT {
        let cut: String = whole.chars().take(MOST_TEXT).collect();
        format!("{cut}… ({} bytes)", value.len())
    } else {
        whole
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_and_texts_show_by_their_type() {
        assert_eq!(shown(&[1, 0, 2, 0], Some(*b"US"), true), "1, 2");
        assert_eq!(shown(&[0, 1, 0, 2], Some(*b"US"), false), "1, 2");
        assert_eq!(shown(&1.5_f64.to_le_bytes(), Some(*b"FD"), true), "1.5");
        assert_eq!(
            shown(&[0x18, 0, 0x63, 0x10], Some(*b"AT"), true),
            "(0018,1063)"
        );
        assert_eq!(shown(b"Hello ", None, true), "Hello");
        assert_eq!(shown(&[1, 2, 3], None, true), "(3 bytes)");
        assert_eq!(shown(&[0; 6], Some(*b"OW"), true), "(6 bytes)");
        assert!(shown(&[0; 200], Some(*b"US"), true).ends_with("… (100 values)"));
        assert!(shown(&[b'x'; 5000], Some(*b"LT"), true).ends_with("… (5000 bytes)"));
    }

    /// `MEDLEY_DICOM=folder cargo test dicom_samples -- --ignored --nocapture` prints what is
    /// listed of the files of a folder.
    #[test]
    #[ignore = "reads the files of a folder named in MEDLEY_DICOM"]
    #[expect(clippy::print_stdout, reason = "a listing to read")]
    fn dicom_samples_list() -> Result<(), Box<dyn std::error::Error>> {
        for entry in std::fs::read_dir(std::env::var("MEDLEY_DICOM")?)? {
            let path = entry?.path();
            println!("== {}", path.display());
            for row in list(&std::fs::read(&path)?) {
                println!("{} | {} | {}", row.group, row.label, row.value);
            }
        }
        Ok(())
    }

    #[test]
    fn a_sequence_of_a_stated_length_is_followed_without_written_types() {
        let implicit = |tag: Tag, value: &[u8]| {
            let mut bytes = tag.0.to_le_bytes().to_vec();
            bytes.extend(tag.1.to_le_bytes());
            bytes.extend(u32::try_from(value.len()).unwrap().to_le_bytes());
            bytes.extend(value);
            bytes
        };
        let instance = implicit((0x0008, 0x1155), b"1.2.3\0");
        let mut file = vec![0_u8; 128];
        file.extend(b"DICM");
        file.extend([2, 0, 0x10, 0]);
        file.extend(b"UI");
        file.extend(18_u16.to_le_bytes());
        file.extend(b"1.2.840.10008.1.2\0");
        // One the names hold, and a private one known by its item.
        file.extend(implicit((0x0008, 0x1140), &implicit(ITEM, &instance)));
        file.extend(implicit((0x0009, 0x1001), &implicit(ITEM, &instance)));
        let rows: Vec<(String, String)> = list(&file)
            .into_iter()
            .skip(1)
            .map(|row| (row.label, row.value))
            .collect();
        let row = |label: &str, value: &str| (label.to_owned(), value.to_owned());
        assert_eq!(
            rows,
            [
                row("Referenced image (0008,1140)", "(1 item)"),
                row("› Referenced SOP instance (0008,1155) · item 1", "1.2.3"),
                row("Private (0009,1001)", "(1 item)"),
                row("› Referenced SOP instance (0008,1155) · item 1", "1.2.3"),
            ]
        );
    }

    #[test]
    fn the_names_are_each_given_once_in_order() {
        assert!(NAMES.windows(2).all(|pair| pair[0].0 < pair[1].0));
    }
}
