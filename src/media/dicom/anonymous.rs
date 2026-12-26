//! A DICOM file written again without what tells who the patient is. What is kept is listed,
//! not what is removed: the picture, its coding, its geometry and the numbers of how it was
//! made. Every text, name, date, private element, drawing over the picture and embedded paper
//! goes, so an element nobody thought of goes too. The unique numbers that tie files together
//! are replaced by others, the same for the same number within one saving, so a series stays a
//! series and cannot be traced back. What is drawn into the picture itself stays, except under
//! the boxes given, which are painted over in every frame.
mod kept;
mod pictures;
mod same;

use super::{Header, INSTANCE, PHOTOMETRIC, SERIES, SYNTAX, Tag, tags};
use kept::{Keeping, Part, parts};
use pictures::Kept;
use sha2::{Digest, Sha256};

const BURNED: Tag = (0x0028, 0x0301);
const REMOVED: Tag = (0x0012, 0x0062);
const PIXEL_DATA: Tag = super::PIXEL_DATA;
const STUDY: Tag = (0x0020, 0x000D);
/// Medley as the writer of the file: a number of the free kind, made of a UUID.
const WRITER: &str = "2.25.98436127304518723649017235498123671054";
const UNPACKED: &str = "1.2.840.10008.1.2.1";
/// The most characters of the name put in the patient's place.
const MOST_NAME: usize = 64;

/// What ties the new numbers of one saving together, random for each.
pub type Salt = [u8; 32];

/// A box of the picture, in its pixels: left, top, width and height.
pub type Cover = [u32; 4];

/// Whether the file says that the patient's data is drawn into the picture itself; most do not
/// say, and an ultrasound or a photographed screen has it as a rule.
pub fn burned(bytes: &[u8]) -> Option<bool> {
    match Header::read(bytes).ok()?.text(BURNED)?.as_str() {
        "YES" => Some(true),
        "NO" => Some(false),
        _ => None,
    }
}

/// What a copy leaves out, for a person to see: each value by its name, those of the patient
/// first and the rest in the file's order; nothing once `still` says so.
pub fn going(bytes: &[u8], still: &dyn Fn() -> bool) -> Vec<(String, String)> {
    const MOST: usize = 200;
    let Ok(header) = Header::read(bytes) else {
        return Vec::new();
    };
    let how = Keeping {
        salt: &[0; 32],
        explicit: header.syntax.explicit(),
        still,
    };
    // What the copy says again itself.
    let again = |tag, value: &str| {
        (tag == kept::CLASS && kept::class(value) == value) || (tag == REMOVED && value == "YES")
    };
    let mut rows: Vec<(bool, String, String)> = parts(&header.values, &how, 0)
        .filter(|(element, part)| element.tag.1 != 0 && part.is_none())
        .filter_map(|(element, _)| {
            if !still() || again(element.tag, &super::text(element.value.unwrap_or_default())) {
                return None;
            }
            let kind = element.kind.or_else(|| tags::kind(element.tag));
            let value = match element.value {
                Some([]) => return None,
                Some(value) => tags::shown(value, kind, header.little),
                None => "a list of values".to_owned(),
            };
            let named = tags::name(element.tag);
            let name = if tags::kind(element.tag).is_some() {
                named.to_owned()
            } else {
                format!("{named} ({:04X},{:04X})", element.tag.0, element.tag.1)
            };
            (!value.trim().is_empty()).then_some((element.tag.0 != 0x0010, name, value))
        })
        .collect();
    rows.sort_by_key(|(other, _, _)| *other);
    rows.truncate(MOST);
    rows.into_iter()
        .map(|(_, name, value)| (name, value))
        .collect()
}

/// What a copy is made with.
pub struct How<'a> {
    /// What stands in the place of the patient's name.
    pub name: &'a str,
    pub salt: &'a Salt,
    pub covers: &'a [Cover],
    /// Whether to go on, asked before each picture.
    pub still: &'a dyn Fn() -> bool,
}

/// The file at `bytes` written again without the patient's data.
pub fn anonymous(bytes: &[u8], how: &How<'_>) -> Result<Vec<u8>, String> {
    let header = Header::read(bytes)?;
    let pixels = header
        .pixels
        .as_ref()
        .ok_or("The DICOM file holds no picture, so there is nothing of it to keep.")?;
    let explicit = header.syntax.explicit();
    let keeping = Keeping {
        salt: how.salt,
        explicit,
        still: how.still,
    };
    let mut parts: Vec<Part> = parts(&header.values, &keeping, 0)
        .filter_map(|(_, part)| part)
        .collect();
    let pictures = pictures::kept(&header, pixels, how)?;
    let mut state = |tag, kind: [u8; 2], value: Vec<u8>| {
        parts.retain(|part| part.tag != tag);
        parts.push(Part { tag, kind, value });
    };
    for (tag, kind, value) in pictures.said {
        state(tag, kind, value);
    }
    let class = kept::class(&header.text(kept::CLASS).unwrap_or_default());
    // A file that names no number of its own, its study's or its series' still needs one, apart
    // from every other file's.
    let mut whole: Option<String> = None;
    let mut number = |tag: Tag| {
        let own = header.text(tag).unwrap_or_else(|| {
            whole
                .get_or_insert_with(|| {
                    let hash = Sha256::digest(bytes);
                    hash.iter().map(|byte| format!("{byte:02x}")).collect()
                })
                .clone()
        });
        fresh(&own, how.salt)
    };
    let (instance, study, series) = (number(INSTANCE), number(STUDY), number(SERIES));
    // What every picture must state, empty where it would tell of the patient.
    let name = in_place(how.name);
    let utf8 = !name.is_ascii();
    for (tag, kind, value) in [
        (
            (0x0008, 0x0005),
            b"CS",
            if utf8 { "ISO_IR 192" } else { "" },
        ),
        (kept::CLASS, b"UI", class.as_str()),
        (INSTANCE, b"UI", instance.as_str()),
        (STUDY, b"UI", study.as_str()),
        (SERIES, b"UI", series.as_str()),
        (super::STUDY_DATE, b"DA", ""),
        (super::STUDY_TIME, b"TM", ""),
        ((0x0008, 0x0050), b"SH", ""),
        (super::MANUFACTURER, b"LO", ""),
        ((0x0008, 0x0090), b"PN", ""),
        (super::PATIENT, b"PN", name.as_str()),
        (super::PATIENT_ID, b"LO", ""),
        (super::BIRTH_DATE, b"DA", ""),
        (super::SEX, b"CS", ""),
        (REMOVED, b"CS", "YES"),
        (
            (0x0012, 0x0063),
            b"LO",
            "Medley: only the picture and its geometry were kept",
        ),
        ((0x0020, 0x0010), b"SH", ""),
        ((0x0028, 0x0303), b"CS", "REMOVED"),
    ] {
        if tag == (0x0008, 0x0005) && !utf8 {
            continue;
        }
        state(tag, *kind, even(value.as_bytes().to_vec(), *kind));
    }
    parts.sort_by_key(|part| part.tag);
    let mut out = Writer {
        out: vec![0; 128],
        little: true,
        explicit: true,
    };
    out.out.extend_from_slice(b"DICM");
    let mut meta = Writer {
        out: Vec::new(),
        little: true,
        explicit: true,
    };
    meta.element((0x0002, 0x0001), *b"OB", &[0, 1])?;
    for (tag, value) in [
        ((0x0002, 0x0002), class.as_str()),
        ((0x0002, 0x0003), instance.as_str()),
        (SYNTAX, pictures.syntax.as_str()),
        ((0x0002, 0x0012), WRITER),
    ] {
        meta.element(tag, *b"UI", &even(value.as_bytes().to_vec(), *b"UI"))?;
    }
    let length = u32::try_from(meta.out.len()).map_err(|e| e.to_string())?;
    out.element((0x0002, 0x0000), *b"UL", &length.to_le_bytes())?;
    out.out.append(&mut meta.out);
    out.little = header.little;
    out.explicit = explicit;
    for part in &parts {
        out.element(part.tag, part.kind, &part.value)?;
    }
    out.pixels(&pictures.data, pictures.kept)?;
    // Read back as any program would: what does not show the same picture is not handed out.
    let copy = Header::read(&out.out)?;
    let shown = parts
        .iter()
        .find(|part| part.tag == PHOTOMETRIC)
        .map(|part| super::text(&part.value));
    if (copy.rows, copy.columns) != (header.rows, header.columns)
        || copy.pixels.is_none()
        || shown.is_none()
        || copy.text(PHOTOMETRIC) != shown
    {
        return Err("The DICOM file's picture cannot be kept without the rest of it.".into());
    }
    if let Some(what) = same::differs((bytes, &header), (&out.out, &copy)) {
        return Err(format!(
            "A copy without the patient's data would not say {what} as this DICOM file does, so \
             none was made. Save it as a picture instead."
        ));
    }
    pictures::going(how.still)?;
    Ok(out.out)
}

/// The name put in the patient's place, without what a name may not hold.
fn in_place(name: &str) -> String {
    let name: String = name
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, '\\' | '^' | '='))
        .take(MOST_NAME)
        .collect();
    let name = name.trim();
    if name.is_empty() { "Anonymous" } else { name }.to_owned()
}

/// Another unique number for `uid`, the same within one saving.
fn fresh(uid: &str, salt: &Salt) -> String {
    let mut hash = Sha256::new();
    hash.update(salt);
    hash.update(uid.as_bytes());
    let hash = hash.finalize();
    let mut sixteen = [0; 16];
    sixteen.copy_from_slice(&hash[..16]);
    // The version and the variant of a random UUID.
    let number = u128::from_be_bytes(sixteen) & !(0xF << 76) & !(0x3 << 62);
    format!("2.25.{}", number | (0x4 << 76) | (0x2 << 62))
}

/// A value made an even number of bytes, as every value of a file is.
fn even(mut value: Vec<u8>, kind: [u8; 2]) -> Vec<u8> {
    if !value.len().is_multiple_of(2) {
        let text = matches!(
            &kind,
            b"AE"
                | b"AS"
                | b"CS"
                | b"DA"
                | b"DS"
                | b"DT"
                | b"IS"
                | b"LO"
                | b"LT"
                | b"PN"
                | b"SH"
                | b"ST"
                | b"TM"
                | b"UC"
                | b"UR"
                | b"UT"
        );
        value.push(if text { b' ' } else { 0 });
    }
    value
}

/// Writes elements after one another.
struct Writer {
    out: Vec<u8>,
    little: bool,
    explicit: bool,
}

impl Writer {
    fn two(&mut self, value: u16) {
        self.out.extend_from_slice(&if self.little {
            value.to_le_bytes()
        } else {
            value.to_be_bytes()
        });
    }

    fn four(&mut self, value: u32) {
        self.out.extend_from_slice(&if self.little {
            value.to_le_bytes()
        } else {
            value.to_be_bytes()
        });
    }

    fn tag(&mut self, (group, number): Tag) {
        self.two(group);
        self.two(number);
    }

    /// The start of an element of `length` bytes.
    fn head(&mut self, tag: Tag, kind: [u8; 2], length: u32) -> Result<(), String> {
        self.tag(tag);
        if !self.explicit {
            self.four(length);
            return Ok(());
        }
        self.out.extend_from_slice(&kind);
        if super::long(&kind) {
            self.out.extend_from_slice(&[0, 0]);
            self.four(length);
        } else {
            self.two(u16::try_from(length).map_err(|_| "A DICOM value is too long.")?);
        }
        Ok(())
    }

    fn element(&mut self, tag: Tag, kind: [u8; 2], value: &[u8]) -> Result<(), String> {
        self.head(
            tag,
            kind,
            u32::try_from(value.len()).map_err(|e| e.to_string())?,
        )?;
        self.out.extend_from_slice(value);
        Ok(())
    }

    /// The pictures.
    fn pixels(&mut self, data: &[u8], kept: Kept) -> Result<(), String> {
        let kind = if kept == Kept::Words { *b"OW" } else { *b"OB" };
        let length = if kept == Kept::Packed {
            u32::MAX
        } else {
            u32::try_from(data.len().next_multiple_of(2)).map_err(|e| e.to_string())?
        };
        self.head(PIXEL_DATA, kind, length)?;
        self.out.extend_from_slice(data);
        if !data.len().is_multiple_of(2) {
            self.out.push(0);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{ds, element, file, grey, us};
    use super::*;

    const SALT: Salt = [7; 32];

    fn made(bytes: &[u8], covers: &[Cover]) -> Vec<u8> {
        let how = How {
            name: "",
            salt: &SALT,
            covers,
            still: &|| true,
        };
        anonymous(bytes, &how).unwrap()
    }

    fn holds(bytes: &[u8], words: &str) -> bool {
        bytes
            .windows(words.len())
            .any(|part| part == words.as_bytes())
    }

    /// The picture's shades.
    fn shades(bytes: &[u8]) -> Vec<u8> {
        super::super::decode(bytes, 100, 1 << 20)
            .unwrap()
            .to_luma8()
            .into_raw()
    }

    #[test]
    fn nothing_of_the_patient_is_left_and_the_picture_stays() {
        let private = element(0x0009, 0x0010, b"LO", b"SECRETS ");
        let mut inside = vec![0xFE, 0xFF, 0x00, 0xE0];
        let inner = [
            element(0x0010, 0x0010, b"PN", b"Doe^Jane"),
            ds(0x0028, 0x0030, "0.5\\0.5"),
        ]
        .concat();
        inside.extend(u32::try_from(inner.len()).unwrap().to_le_bytes());
        inside.extend(inner);
        let bytes = grey(
            &[
                private,
                element(0x0018, 0x1030, b"LO", b"KNEE of Jane"),
                element(0x0018, 0x0015, b"CS", b"KNEE"),
                element(0x0020, 0x000D, b"UI", b"1.2.33"),
                element(0x0020, 0x000E, b"UI", b"1.2.34"),
                element(0x0020, 0x0010, b"SH", b"JANE12"),
                element(0x0020, 0x4000, b"LT", b"Jane, left"),
                element(0x0028, 0x9110, b"SQ", &inside),
                ds(0x0028, 0x1050, "150"),
                ds(0x0028, 0x1051, "201"),
            ],
            "MONOCHROME2",
        );
        let copy = made(&bytes, &[]);
        for words in ["Jane", "JANE", "Doe", "SECRETS", "20240531", "1.2.34"] {
            assert!(holds(&bytes, words), "{words} was there");
            assert!(!holds(&copy, words), "{words} is left");
        }
        assert_eq!(shades(&copy), shades(&bytes));
        let (before, after) = (Header::read(&bytes).unwrap(), Header::read(&copy).unwrap());
        assert_eq!(
            after.text(super::super::PATIENT).as_deref(),
            Some("Anonymous")
        );
        assert_eq!(after.text(super::super::BODY_PART).as_deref(), Some("KNEE"));
        assert_eq!(after.text((0x0012, 0x0062)).as_deref(), Some("YES"));
        let measures = after.values.item((0x0028, 0x9110), 0).unwrap();
        assert_eq!(measures.text((0x0028, 0x0030)).as_deref(), Some("0.5"));
        assert_eq!(measures.list.len(), 1);
        // The same series twice is one series still; under another salt it is another.
        let series = after.text(super::super::SERIES).unwrap();
        assert!(series.starts_with("2.25.") && series.len() <= 64);
        assert_eq!(series, fresh("1.2.34", &SALT));
        assert_ne!(series, fresh("1.2.34", &[8; 32]));
        assert_ne!(before.text(super::super::SERIES), Some(series));
        // Every element stands in its order, as a file must have them.
        let tags: Vec<Tag> = after.values.list.iter().map(|one| one.tag).collect();
        assert!(tags.is_sorted_by(|a, b| a < b), "{tags:?}");
        assert_eq!(burned(&bytes), None);
    }

    #[test]
    fn a_copy_measures_as_its_file_does_or_is_not_made() {
        let how = How {
            name: "",
            salt: &SALT,
            covers: &[],
            still: &|| true,
        };
        // Written in ways the standard does not allow and programs do all the same.
        let bytes = grey(
            &[
                us(0x0028, 0x0103, 0),
                element(
                    0x0028,
                    0x0030,
                    b"UN",
                    b"0.46679687500000006\\0.4667968750000001 ",
                ),
                ds(0x0028, 0x1050, "40.000000000000001"),
                ds(0x0028, 0x1051, "400"),
                ds(0x0028, 0x1052, "-1024.0000000000001"),
                ds(0x0028, 0x1053, "1"),
            ],
            "MONOCHROME2",
        );
        let copy = made(&bytes, &[]);
        let scale = |bytes: &[u8]| super::super::gauge::scale(bytes, 0).pixel;
        assert_eq!(scale(&copy), Some((0.466_796_875, 0.466_796_875)));
        assert_eq!(shades(&copy), shades(&bytes));
        // What cannot be kept is not left out without a word.
        for (part, what) in [
            (ds(0x0028, 0x1052, "5\\Jane"), "what its values mean"),
            (ds(0x0018, 0x1063, "40\\Jane"), "how fast it plays"),
            (ds(0x0020, 0x1041, "7\\Jane"), "where its frames lie"),
        ] {
            let said = anonymous(&grey(&[part], "MONOCHROME2"), &how).unwrap_err();
            assert!(said.contains(what), "{said}");
        }
    }

    #[test]
    fn a_name_in_place_is_written_as_it_may_be() {
        assert_eq!(in_place(" Case^12\\\n "), "Case12");
        assert_eq!(in_place("^^"), "Anonymous");
        let how = How {
            name: "Случай 3",
            salt: &SALT,
            covers: &[],
            still: &|| true,
        };
        let copy = anonymous(&grey(&[], "MONOCHROME2"), &how).unwrap();
        let header = Header::read(&copy).unwrap();
        assert_eq!(
            header.text(super::super::PATIENT).as_deref(),
            Some("Случай 3")
        );
        assert_eq!(header.text((0x0008, 0x0005)).as_deref(), Some("ISO_IR 192"));
    }

    #[test]
    fn what_is_covered_is_painted_over() {
        // The darkest value covers the lightest, at the right below.
        let bytes = grey(&[], "MONOCHROME2");
        assert_eq!(shades(&bytes), [0, 85, 170, 255]);
        let copy = made(&bytes, &[[1, 1, 1, 1]]);
        assert_eq!(shades(&copy), [0, 128, 255, 0]);
        // Shown light on dark, the highest value is the dark one.
        let copy = made(&grey(&[], "MONOCHROME1"), &[[0, 0, 1, 1]]);
        assert_eq!(shades(&copy), [0, 255, 128, 0]);
        // A JPEG within a file is unpacked for it, and its comment goes without that too.
        let picture = image::RgbImage::from_pixel(16, 16, image::Rgb([200, 40, 40]));
        let mut jpeg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 95)
            .encode_image(&picture)
            .unwrap();
        let comment = [&[0xFF, 0xFE, 0, 10][..], b"Jane Doe"].concat();
        jpeg.splice(2..2, comment);
        if !jpeg.len().is_multiple_of(2) {
            jpeg.push(0);
        }
        let mut pixels = element(0x7FE0, 0x0010, b"OB", &[]);
        let length = pixels.len();
        pixels[length - 4..].copy_from_slice(&u32::MAX.to_le_bytes());
        pixels.extend([0xFE, 0xFF, 0x00, 0xE0, 0, 0, 0, 0, 0xFE, 0xFF, 0x00, 0xE0]);
        pixels.extend(u32::try_from(jpeg.len()).unwrap().to_le_bytes());
        pixels.extend(&jpeg);
        pixels.extend([0xFE, 0xFF, 0xDD, 0xE0, 0, 0, 0, 0]);
        let elements = [
            us(0x0028, 0x0002, 3),
            element(0x0028, 0x0004, b"CS", b"YBR_FULL_422"),
            us(0x0028, 0x0010, 16),
            us(0x0028, 0x0011, 16),
            us(0x0028, 0x0100, 8),
        ];
        let jpeg_pixels = pixels.clone();
        let bytes = file("1.2.840.10008.1.2.4.50", &elements, pixels);
        let show = |bytes: &[u8]| super::super::decode(bytes, 100, 1 << 20).unwrap().to_rgb8();
        let copy = made(&bytes, &[]);
        assert!(holds(&bytes, "Jane Doe") && !holds(&copy, "Jane Doe"));
        assert_eq!(show(&copy), show(&bytes));
        let copy = made(&bytes, &[[0, 0, 16, 4]]);
        let (before, after) = (show(&bytes), show(&copy));
        assert_eq!(after.get_pixel(3, 3).0, [0; 3]);
        assert_eq!(after.get_pixel(3, 4), before.get_pixel(3, 4));
        // One that is larger than the file says shows less than it holds, and one that may
        // hold a drawing in the bits its picture does not use is not known to be free of it.
        let refused = |change: &dyn Fn(&mut Vec<Vec<u8>>)| {
            let mut elements = elements.to_vec();
            change(&mut elements);
            let bytes = file("1.2.840.10008.1.2.4.50", &elements, jpeg_pixels.clone());
            let how = How {
                name: "",
                salt: &SALT,
                covers: &[],
                still: &|| true,
            };
            anonymous(&bytes, &how).unwrap_err()
        };
        let smaller = refused(&|all| all[2] = us(0x0028, 0x0010, 8));
        assert!(smaller.contains("another size"), "{smaller}");
        let drawn = refused(&|all| {
            all.push(us(0x0028, 0x0101, 7));
            all.push(us(0x6000, 0x0102, 7));
        });
        assert!(drawn.contains("a drawing within"), "{drawn}");
    }

    #[test]
    fn files_without_written_types_and_other_byte_orders_keep_their_picture() {
        // Implicit types: what has no name here goes, the picture's coding stays.
        let implicit = |group: u16, number: u16, value: &[u8]| {
            let mut bytes = group.to_le_bytes().to_vec();
            bytes.extend(number.to_le_bytes());
            bytes.extend(u32::try_from(value.len()).unwrap().to_le_bytes());
            bytes.extend(value);
            bytes
        };
        let elements = [
            implicit(0x0010, 0x0010, b"Doe^Jane"),
            implicit(0x0018, 0x9999, b"Jane"),
            implicit(0x0028, 0x0004, b"MONOCHROME2 "),
            implicit(0x0028, 0x0010, &[1, 0]),
            implicit(0x0028, 0x0011, &[2, 0]),
            implicit(0x0028, 0x0100, &[8, 0]),
        ];
        let bytes = file(
            "1.2.840.10008.1.2",
            &elements,
            implicit(0x7FE0, 0x0010, &[3, 9]),
        );
        let copy = made(&bytes, &[]);
        assert!(!holds(&copy, "Jane"));
        assert_eq!(shades(&copy), shades(&bytes));
        // Broken off before the end of its picture, it is not handed on as if whole.
        let short = &bytes[..bytes.len() - 1];
        let how = How {
            name: "",
            salt: &SALT,
            covers: &[],
            still: &|| true,
        };
        assert!(anonymous(short, &how).is_err());
        assert!(anonymous(b"nothing", &how).is_err());
    }
}
