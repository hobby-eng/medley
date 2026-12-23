//! Every tag of an EXIF block as text, for Edit metadata's list of all tags, and text read back
//! into a value of the tag's own type, which the block takes through `rebuild_setting`.
use super::rewrite::{self, Dir, Value, unit};
use super::{Entry, Tiff, width};

/// One tag of a block as the list shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tag {
    pub dir: Dir,
    pub tag: u16,
    /// The TIFF type and the number of values, which an edit keeps.
    pub kind: u16,
    pub count: u32,
    pub name: String,
    pub value: String,
    /// The value can be changed: none of the maker's notes, the thumbnail's tags, a text with
    /// several parts, or a value too long to show whole, and only in a block written anew whole.
    pub editable: bool,
}

/// The maker's notes, whose offsets a rewrite would break; a copy leaves them out.
pub const MAKER_NOTE: u16 = 0x927C;
/// The user's comment: eight bytes naming its code, then the text.
const USER_COMMENT: u16 = 0x9286;
/// The most values of one tag shown; a longer one shows its count and stays as it is.
const MOST_VALUES: usize = 64;
/// The most bytes of an undefined value or a text shown.
const MOST_BYTES: usize = 1024;
/// The most characters of a longer text shown, and the most of its bytes looked at: every tag
/// of a crafted file may point at the same long text.
const MOST_SHOWN: usize = 4096;
const MOST_READ: usize = 16 * 1024;

/// Every tag of the block, directory by directory, in the block's order.
pub fn listing(block: &[u8]) -> Vec<Tag> {
    let Some(tiff) = Tiff::new(block) else {
        return Vec::new();
    };
    let Some(found) = rewrite::read(&tiff) else {
        return Vec::new();
    };
    let mut tags = Vec::new();
    for (dir, entries) in &found.dirs {
        for entry in entries {
            let (value, whole) = shown(&tiff, entry);
            // A number twice in one directory names two tags no change can tell apart.
            let once = entries.iter().filter(|e| e.tag == entry.tag).count() == 1;
            let editable = found.whole
                && whole
                && once
                && *dir != Dir::Thumbnail
                && !(*dir == Dir::Exif && entry.tag == MAKER_NOTE);
            tags.push(Tag {
                dir: *dir,
                tag: entry.tag,
                kind: entry.kind,
                count: entry.count,
                name: name(*dir, entry.tag),
                value,
                editable,
            });
        }
    }
    tags
}

/// A value as text, and whether that text is the whole value, so that writing it back keeps it.
fn shown(tiff: &Tiff<'_>, entry: &Entry) -> (String, bool) {
    let Some(size) = width(entry.kind) else {
        return (String::new(), false);
    };
    let length = u64::from(entry.count) * size;
    let Some(bytes) = usize::try_from(length)
        .ok()
        .and_then(|n| tiff.data.get(entry.at..entry.at.checked_add(n)?))
    else {
        return (String::new(), false);
    };
    if entry.tag == USER_COMMENT && matches!(entry.kind, 1 | 7) {
        if bytes.len() > MOST_READ {
            return (format!("({} bytes)", bytes.len()), false);
        }
        // A comment of several lines shows on one, so it stays as it is.
        let lines = tiff
            .comment_text(entry)
            .is_some_and(|text| text.contains(['\n', '\r']));
        return match tiff.comment(entry) {
            Some(text) => (text, bytes.len() <= MOST_BYTES + 8 && !lines),
            None if bytes.iter().all(|b| *b == 0 || *b == b' ') => (String::new(), true),
            None => (format!("({} bytes)", bytes.len()), false),
        };
    }
    match entry.kind {
        2 => {
            // Cameras pad their texts with zero bytes; those end the text.
            let read = &bytes[..bytes.len().min(MOST_READ)];
            let end = read.iter().rposition(|b| *b != 0).map_or(0, |at| at + 1);
            if read.len() < bytes.len() || end > MOST_SHOWN {
                let shown = String::from_utf8_lossy(&read[..end.min(MOST_SHOWN)]);
                let shown = shown.replace('\0', " | ");
                return (format!("{shown}… ({} bytes)", bytes.len()), false);
            }
            let text = &read[..end];
            let one = !text.contains(&0) && text.len() <= MOST_BYTES;
            let shown = String::from_utf8_lossy(text).replace('\0', " | ");
            let whole = one && std::str::from_utf8(text).is_ok() && !shown.contains(['\n', '\r']);
            (shown, whole)
        }
        7 => {
            if bytes.len() > MOST_BYTES {
                return (format!("({} bytes)", bytes.len()), false);
            }
            if !bytes.is_empty()
                && bytes.iter().all(|b| (0x20..0x7F).contains(b))
                && !looks_hex(bytes)
            {
                (String::from_utf8_lossy(bytes).into_owned(), true)
            } else {
                let hex: Vec<String> = bytes.iter().map(|b| format!("{b:02X}")).collect();
                (hex.join(" "), true)
            }
        }
        _ => {
            let unit_size = unit(entry.kind);
            let count = usize::try_from(entry.count).unwrap_or(usize::MAX);
            if count > MOST_VALUES {
                return (format!("({count} values)"), false);
            }
            let read = |at: usize| -> Vec<u8> {
                let mut part = bytes[at..at + unit_size].to_vec();
                if tiff.little {
                    part.reverse();
                }
                part
            };
            let mut values = Vec::with_capacity(count);
            let step = usize::try_from(size).unwrap_or(1);
            for i in 0..count {
                let at = i * step;
                values.push(match entry.kind {
                    1 => bytes[at].to_string(),
                    6 => i8::from_be_bytes([bytes[at]]).to_string(),
                    3 => u16::from_be_bytes(read(at).try_into().unwrap_or([0; 2])).to_string(),
                    8 => i16::from_be_bytes(read(at).try_into().unwrap_or([0; 2])).to_string(),
                    4 | 13 => u32::from_be_bytes(read(at).try_into().unwrap_or([0; 4])).to_string(),
                    9 => i32::from_be_bytes(read(at).try_into().unwrap_or([0; 4])).to_string(),
                    5 => {
                        let n = u32::from_be_bytes(read(at).try_into().unwrap_or([0; 4]));
                        let d = u32::from_be_bytes(read(at + 4).try_into().unwrap_or([0; 4]));
                        format!("{n}/{d}")
                    }
                    10 => {
                        let n = i32::from_be_bytes(read(at).try_into().unwrap_or([0; 4]));
                        let d = i32::from_be_bytes(read(at + 4).try_into().unwrap_or([0; 4]));
                        format!("{n}/{d}")
                    }
                    11 => f32::from_be_bytes(read(at).try_into().unwrap_or([0; 4])).to_string(),
                    12 => f64::from_be_bytes(read(at).try_into().unwrap_or([0; 8])).to_string(),
                    _ => return (String::new(), false),
                });
            }
            (values.join(" "), entry.kind != 13)
        }
    }
}

/// Bytes that read as hexadecimal pairs separated by spaces, which an undefined value typed as
/// text would be taken for; such a value shows as hexadecimal itself.
fn looks_hex(bytes: &[u8]) -> bool {
    hex_bytes(&String::from_utf8_lossy(bytes)).is_some()
}

/// `0A 1B FF`, as bytes.
fn hex_bytes(text: &str) -> Option<Vec<u8>> {
    let parts: Vec<&str> = text.split_whitespace().collect();
    if parts.is_empty() || parts.iter().any(|p| p.len() != 2) {
        return None;
    }
    parts
        .iter()
        .map(|p| u8::from_str_radix(p, 16).ok())
        .collect()
}

/// The text typed for a tag of type `kind` that held `count` values shown as `before`, as a
/// value of that type: as many numbers as before, separated by spaces, or bytes in hexadecimal
/// when they showed so. An empty text removes the tag.
pub fn value_of(
    tag: u16,
    kind: u16,
    count: u32,
    before: &str,
    text: &str,
) -> Result<Value, String> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(Value::Remove);
    }
    if tag == USER_COMMENT && matches!(kind, 1 | 7) {
        return Ok(Value::Comment(text.to_owned()));
    }
    let words: Vec<&str> = text.split_whitespace().collect();
    let bad = |what: &str| format!("“{text}” is not {what}.");
    let mut out: Vec<u8> = Vec::new();
    match kind {
        2 => return Ok(Value::Text(text.to_owned())),
        // Bytes that showed in hexadecimal take hexadecimal; those that showed as text, text.
        7 => {
            let bytes = if hex_bytes(before).is_some() {
                hex_bytes(text).ok_or_else(|| bad("bytes in hexadecimal, such as 01 02 03 00"))?
            } else {
                text.as_bytes().to_vec()
            };
            return Ok(Value::Typed(7, bytes));
        }
        _ if count > 0 && words.len() != usize::try_from(count).unwrap_or(usize::MAX) => {
            return Err(format!(
                "“{text}” has {} values; this tag takes {count}, separated by spaces.",
                words.len()
            ));
        }
        1 => {
            for w in &words {
                out.push(
                    w.parse::<u8>()
                        .map_err(|_| bad("whole numbers from 0 to 255"))?,
                );
            }
        }
        6 => {
            for w in &words {
                out.extend(
                    w.parse::<i8>()
                        .map_err(|_| bad("whole numbers from −128 to 127"))?
                        .to_be_bytes(),
                );
            }
        }
        3 => {
            for w in &words {
                out.extend(
                    w.parse::<u16>()
                        .map_err(|_| bad("whole numbers from 0 to 65535"))?
                        .to_be_bytes(),
                );
            }
        }
        8 => {
            for w in &words {
                out.extend(
                    w.parse::<i16>()
                        .map_err(|_| bad("whole numbers from −32768 to 32767"))?
                        .to_be_bytes(),
                );
            }
        }
        4 => {
            for w in &words {
                out.extend(
                    w.parse::<u32>()
                        .map_err(|_| bad("whole numbers of 0 or more"))?
                        .to_be_bytes(),
                );
            }
        }
        9 => {
            for w in &words {
                out.extend(
                    w.parse::<i32>()
                        .map_err(|_| bad("whole numbers"))?
                        .to_be_bytes(),
                );
            }
        }
        5 | 10 => {
            for w in &words {
                let (n, d) =
                    fraction(w).ok_or_else(|| bad("fractions such as 28/10 or numbers"))?;
                if kind == 5 {
                    let n = u32::try_from(n).map_err(|_| bad("fractions of 0 or more"))?;
                    let d = u32::try_from(d).map_err(|_| bad("fractions of 0 or more"))?;
                    out.extend(n.to_be_bytes());
                    out.extend(d.to_be_bytes());
                } else {
                    let n = i32::try_from(n).map_err(|_| bad("fractions"))?;
                    let d = i32::try_from(d).map_err(|_| bad("fractions"))?;
                    out.extend(n.to_be_bytes());
                    out.extend(d.to_be_bytes());
                }
            }
        }
        11 => {
            for w in &words {
                out.extend(w.parse::<f32>().map_err(|_| bad("numbers"))?.to_be_bytes());
            }
        }
        12 => {
            for w in &words {
                out.extend(w.parse::<f64>().map_err(|_| bad("numbers"))?.to_be_bytes());
            }
        }
        _ => return Err("This tag's type cannot be written.".into()),
    }
    Ok(Value::Typed(kind, out))
}

/// `28/10`, or a number such as `2.8` as a fraction with the fewest decimals it needs.
fn fraction(word: &str) -> Option<(i64, i64)> {
    if let Some((n, d)) = word.split_once('/') {
        let (n, d) = (n.trim().parse().ok()?, d.trim().parse().ok()?);
        return Some((n, d));
    }
    let value: f64 = word.parse().ok()?;
    if !value.is_finite() {
        return None;
    }
    let mut denominator: i64 = 1;
    while (value * denominator as f64).fract().abs() > 1e-9 && denominator < 1_000_000 {
        denominator *= 10;
    }
    #[expect(
        clippy::cast_possible_truncation,
        reason = "rounded, then checked by the type"
    )]
    let numerator = (value * denominator as f64).round() as i64;
    Some((numerator, denominator))
}

/// The tag's name as EXIF names it, or its number.
pub fn name(dir: Dir, tag: u16) -> String {
    let named = match dir {
        Dir::Gps => GPS.iter().find(|(t, _)| *t == tag),
        Dir::Interop => INTEROP.iter().find(|(t, _)| *t == tag),
        _ => TIFF.iter().find(|(t, _)| *t == tag),
    };
    named.map_or_else(|| format!("Tag 0x{tag:04X}"), |(_, n)| (*n).to_owned())
}

/// The names of the tags of the main, Exif and thumbnail directories.
const TIFF: &[(u16, &str)] = &[
    (0x000B, "ProcessingSoftware"),
    (0x00FE, "SubfileType"),
    (0x0100, "ImageWidth"),
    (0x0101, "ImageHeight"),
    (0x0102, "BitsPerSample"),
    (0x0103, "Compression"),
    (0x0106, "PhotometricInterpretation"),
    (0x010D, "DocumentName"),
    (0x010E, "ImageDescription"),
    (0x010F, "Make"),
    (0x0110, "Model"),
    (0x0112, "Orientation"),
    (0x0115, "SamplesPerPixel"),
    (0x011A, "XResolution"),
    (0x011B, "YResolution"),
    (0x011C, "PlanarConfiguration"),
    (0x0128, "ResolutionUnit"),
    (0x012D, "TransferFunction"),
    (0x0131, "Software"),
    (0x0132, "DateTime"),
    (0x013B, "Artist"),
    (0x013C, "HostComputer"),
    (0x013E, "WhitePoint"),
    (0x013F, "PrimaryChromaticities"),
    (0x0201, "JPEGInterchangeFormat"),
    (0x0202, "JPEGInterchangeFormatLength"),
    (0x0211, "YCbCrCoefficients"),
    (0x0212, "YCbCrSubSampling"),
    (0x0213, "YCbCrPositioning"),
    (0x0214, "ReferenceBlackWhite"),
    (0x4746, "Rating"),
    (0x4749, "RatingPercent"),
    (0x8298, "Copyright"),
    (0x829A, "ExposureTime"),
    (0x829D, "FNumber"),
    (0x8822, "ExposureProgram"),
    (0x8824, "SpectralSensitivity"),
    (0x8827, "ISOSpeedRatings"),
    (0x8828, "OECF"),
    (0x8830, "SensitivityType"),
    (0x8831, "StandardOutputSensitivity"),
    (0x8832, "RecommendedExposureIndex"),
    (0x8833, "ISOSpeed"),
    (0x9000, "ExifVersion"),
    (0x9003, "DateTimeOriginal"),
    (0x9004, "DateTimeDigitized"),
    (0x9010, "OffsetTime"),
    (0x9011, "OffsetTimeOriginal"),
    (0x9012, "OffsetTimeDigitized"),
    (0x9101, "ComponentsConfiguration"),
    (0x9102, "CompressedBitsPerPixel"),
    (0x9201, "ShutterSpeedValue"),
    (0x9202, "ApertureValue"),
    (0x9203, "BrightnessValue"),
    (0x9204, "ExposureBiasValue"),
    (0x9205, "MaxApertureValue"),
    (0x9206, "SubjectDistance"),
    (0x9207, "MeteringMode"),
    (0x9208, "LightSource"),
    (0x9209, "Flash"),
    (0x920A, "FocalLength"),
    (0x9214, "SubjectArea"),
    (0x927C, "MakerNote"),
    (0x9286, "UserComment"),
    (0x9290, "SubSecTime"),
    (0x9291, "SubSecTimeOriginal"),
    (0x9292, "SubSecTimeDigitized"),
    (0x9400, "Temperature"),
    (0x9401, "Humidity"),
    (0x9402, "Pressure"),
    (0x9403, "WaterDepth"),
    (0x9404, "Acceleration"),
    (0x9405, "CameraElevationAngle"),
    (0x9C9B, "XPTitle"),
    (0x9C9C, "XPComment"),
    (0x9C9D, "XPAuthor"),
    (0x9C9E, "XPKeywords"),
    (0x9C9F, "XPSubject"),
    (0xA000, "FlashpixVersion"),
    (0xA001, "ColorSpace"),
    (0xA002, "PixelXDimension"),
    (0xA003, "PixelYDimension"),
    (0xA004, "RelatedSoundFile"),
    (0xA20B, "FlashEnergy"),
    (0xA20C, "SpatialFrequencyResponse"),
    (0xA20E, "FocalPlaneXResolution"),
    (0xA20F, "FocalPlaneYResolution"),
    (0xA210, "FocalPlaneResolutionUnit"),
    (0xA214, "SubjectLocation"),
    (0xA215, "ExposureIndex"),
    (0xA217, "SensingMethod"),
    (0xA300, "FileSource"),
    (0xA301, "SceneType"),
    (0xA302, "CFAPattern"),
    (0xA401, "CustomRendered"),
    (0xA402, "ExposureMode"),
    (0xA403, "WhiteBalance"),
    (0xA404, "DigitalZoomRatio"),
    (0xA405, "FocalLengthIn35mmFilm"),
    (0xA406, "SceneCaptureType"),
    (0xA407, "GainControl"),
    (0xA408, "Contrast"),
    (0xA409, "Saturation"),
    (0xA40A, "Sharpness"),
    (0xA40B, "DeviceSettingDescription"),
    (0xA40C, "SubjectDistanceRange"),
    (0xA420, "ImageUniqueID"),
    (0xA430, "CameraOwnerName"),
    (0xA431, "BodySerialNumber"),
    (0xA432, "LensSpecification"),
    (0xA433, "LensMake"),
    (0xA434, "LensModel"),
    (0xA435, "LensSerialNumber"),
    (0xA460, "CompositeImage"),
    (0xA500, "Gamma"),
    (0xC4A5, "PrintImageMatching"),
    (0xEA1C, "Padding"),
];

/// The names of the GPS directory's tags.
const GPS: &[(u16, &str)] = &[
    (0x0000, "GPSVersionID"),
    (0x0001, "GPSLatitudeRef"),
    (0x0002, "GPSLatitude"),
    (0x0003, "GPSLongitudeRef"),
    (0x0004, "GPSLongitude"),
    (0x0005, "GPSAltitudeRef"),
    (0x0006, "GPSAltitude"),
    (0x0007, "GPSTimeStamp"),
    (0x0008, "GPSSatellites"),
    (0x0009, "GPSStatus"),
    (0x000A, "GPSMeasureMode"),
    (0x000B, "GPSDOP"),
    (0x000C, "GPSSpeedRef"),
    (0x000D, "GPSSpeed"),
    (0x000E, "GPSTrackRef"),
    (0x000F, "GPSTrack"),
    (0x0010, "GPSImgDirectionRef"),
    (0x0011, "GPSImgDirection"),
    (0x0012, "GPSMapDatum"),
    (0x0013, "GPSDestLatitudeRef"),
    (0x0014, "GPSDestLatitude"),
    (0x0015, "GPSDestLongitudeRef"),
    (0x0016, "GPSDestLongitude"),
    (0x0017, "GPSDestBearingRef"),
    (0x0018, "GPSDestBearing"),
    (0x0019, "GPSDestDistanceRef"),
    (0x001A, "GPSDestDistance"),
    (0x001B, "GPSProcessingMethod"),
    (0x001C, "GPSAreaInformation"),
    (0x001D, "GPSDateStamp"),
    (0x001E, "GPSDifferential"),
    (0x001F, "GPSHPositioningError"),
];

/// The names of the interoperability directory's tags.
const INTEROP: &[(u16, &str)] = &[
    (0x0001, "InteroperabilityIndex"),
    (0x0002, "InteroperabilityVersion"),
    (0x1000, "RelatedImageFileFormat"),
    (0x1001, "RelatedImageWidth"),
    (0x1002, "RelatedImageLength"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_text_shows_its_start_and_stays_as_it_is() {
        // One directory with a description of 100 000 letters.
        let mut block = b"II*\0\x08\0\0\0\x01\0".to_vec();
        block.extend(0x010E_u16.to_le_bytes());
        block.extend(2_u16.to_le_bytes());
        block.extend(100_000_u32.to_le_bytes());
        block.extend(26_u32.to_le_bytes());
        block.extend(0_u32.to_le_bytes());
        block.resize(100_026, b'x');
        let tags = listing(&block);
        assert_eq!(tags.len(), 1);
        assert!(!tags[0].editable);
        assert!(tags[0].value.ends_with("x… (100000 bytes)"));
        assert!(tags[0].value.len() < 5000);
    }

    #[test]
    fn text_reads_back_as_a_value_of_the_tags_own_type() {
        assert_eq!(
            value_of(0x0112, 3, 1, "1", "6"),
            Ok(Value::Typed(3, vec![0, 6]))
        );
        assert_eq!(
            value_of(0x829D, 5, 1, "28/10", "2.8"),
            Ok(Value::Typed(5, vec![0, 0, 0, 28, 0, 0, 0, 10]))
        );
        assert_eq!(
            value_of(0x9204, 10, 1, "0/3", "-1/3"),
            Ok(Value::Typed(
                10,
                [(-1_i32).to_be_bytes(), 3_i32.to_be_bytes()].concat()
            ))
        );
        assert_eq!(
            value_of(0x9000, 7, 4, "0230", "0232"),
            Ok(Value::Typed(7, b"0232".to_vec()))
        );
        assert_eq!(
            value_of(0xA302, 7, 3, "00 01 02", "00 02 01"),
            Ok(Value::Typed(7, vec![0, 2, 1]))
        );
        assert_eq!(
            value_of(USER_COMMENT, 7, 8, "", "Привет"),
            Ok(Value::Comment("Привет".into()))
        );
        assert_eq!(value_of(0x010E, 2, 4, "Sea", "  "), Ok(Value::Remove));
        assert!(
            value_of(0x0112, 3, 1, "1", "70000").is_err(),
            "past a SHORT"
        );
        assert!(
            value_of(0x829D, 5, 1, "2/1", "-2").is_err(),
            "a RATIONAL has no sign"
        );
        assert!(
            value_of(0x829D, 5, 1, "28/10", "2,8").is_err(),
            "a decimal comma is no second value"
        );
        assert!(
            value_of(0x9101, 7, 4, "01 02 03 00", "01 02 03 0").is_err(),
            "bytes shown in hexadecimal take hexadecimal"
        );
        assert_eq!(
            value_of(0x9000, 7, 4, "0230", "AB"),
            Ok(Value::Typed(7, b"AB".to_vec())),
            "bytes shown as text take text, even text that looks like hexadecimal"
        );
    }

    #[test]
    fn a_value_written_reads_back_the_same_in_either_byte_order() {
        for block in [
            b"II\x2A\0\x08\0\0\0\0\0\0\0\0\0".as_slice(),
            super::super::EMPTY,
        ] {
            let set = [
                (Dir::Main, 0x0112, value_of(0x0112, 3, 1, "1", "8").unwrap()),
                (
                    Dir::Exif,
                    0x829D,
                    value_of(0x829D, 5, 1, "1/1", "28/10").unwrap(),
                ),
                (
                    Dir::Exif,
                    USER_COMMENT,
                    value_of(USER_COMMENT, 7, 8, "", "Привет").unwrap(),
                ),
            ];
            let written = rewrite::rebuild_setting(block, |_, _| true, &set).unwrap();
            let tags = listing(&written);
            let value = |tag: u16| tags.iter().find(|t| t.tag == tag).unwrap().value.clone();
            assert_eq!(value(0x0112), "8");
            assert_eq!(value(0x829D), "28/10");
            assert_eq!(value(USER_COMMENT), "Привет");
            assert!(tags.iter().all(|t| t.editable));
        }
    }
}
