//! Edit → Edit metadata…: the description, author, copyright, date taken and keywords of a JPEG,
//! written into a new copy as the Metadata Working Group pairs them: ImageDescription with
//! dc:description, Artist with dc:creator, Copyright with dc:rights, DateTimeOriginal with
//! photoshop:DateCreated, and keywords in dc:subject. The image data is copied byte for byte.
//! An XMP packet is written only when the photo has none: one it has is kept as it is, since
//! this module does not read XMP. Rewriting the camera data leaves out the maker's own notes,
//! whose offsets would no longer hold.
use super::container::{self, Part};
use super::exif::{self, Dir};

/// The fields the window edits; an empty one is removed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Fields {
    pub description: String,
    /// One or more names, separated by `;`.
    pub author: String,
    pub copyright: String,
    /// `YYYY-MM-DD`, with ` HH:MM` or ` HH:MM:SS` after it, or empty.
    pub taken: String,
    /// Keywords separated by `,`; kept in XMP only.
    pub keywords: String,
}

/// What the window shows of a photo before editing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Found {
    pub fields: Fields,
    /// The photo has an XMP packet, which a copy keeps unchanged.
    pub has_xmp: bool,
}

const DESCRIPTION: u16 = 0x010E;
const ARTIST: u16 = 0x013B;
const COPYRIGHT: u16 = 0x8298;
const TAKEN: u16 = 0x9003;
/// OffsetTimeOriginal and SubSecTimeOriginal, which belong to the date taken.
const TAKEN_ZONE: u16 = 0x9011;
const TAKEN_FRACTION: u16 = 0x9291;
const MAKER_NOTE: u16 = 0x927C;
/// The longest text of one field, in characters.
const LONGEST: usize = 2000;
const XMP_HEADER: &[u8] = b"http://ns.adobe.com/xap/1.0/\0";

/// The fields a JPEG holds now.
pub fn read(bytes: &[u8]) -> Result<Found, String> {
    if !container::is_jpeg(bytes) {
        return Err("Edit metadata works on JPEG photos.".into());
    }
    let parts = container::jpeg_parts(bytes)?;
    let has_xmp = parts.iter().any(is_xmp);
    let facts = container::exif_block(bytes)
        .and_then(exif::parse)
        .unwrap_or_default();
    let taken = facts
        .original
        .as_deref()
        .and_then(shown_date)
        .unwrap_or_default();
    Ok(Found {
        fields: Fields {
            description: facts.description.unwrap_or_default(),
            author: facts.artist.unwrap_or_default(),
            copyright: facts.copyright.unwrap_or_default(),
            taken,
            keywords: String::new(),
        },
        has_xmp,
    })
}

/// A copy of the JPEG with the fields written; everything else stays, the maker's notes aside.
/// A field left as `read` gave it keeps its tag as stored, so text an older camera wrote in
/// another code, or longer than the window shows, is not changed by a save.
pub fn write(bytes: &[u8], fields: &Fields) -> Result<Vec<u8>, String> {
    let before = read(bytes)?.fields;
    let fields = checked(fields, &before)?;
    // A date left alone is not parsed: a camera's `0000:00:00` stays and only XMP leaves it out.
    let exif_date = if fields.taken == before.taken {
        date(&fields.taken).ok().flatten()
    } else {
        date(&fields.taken)?
    };
    let old = container::exif_block(bytes).unwrap_or(exif::EMPTY);
    let mut set: Vec<(Dir, u16, &str)> = Vec::new();
    for (tag, now, was) in [
        (DESCRIPTION, &fields.description, &before.description),
        (ARTIST, &fields.author, &before.author),
        (COPYRIGHT, &fields.copyright, &before.copyright),
    ] {
        if now != was {
            set.push((Dir::Main, tag, now.as_str()));
        }
    }
    if fields.taken != before.taken {
        let new_date = exif_date.as_ref().map_or("", |(exif, _)| exif.as_str());
        set.push((Dir::Exif, TAKEN, new_date));
        // The old time zone and fraction of a second belonged to the old time.
        set.push((Dir::Exif, TAKEN_ZONE, ""));
        set.push((Dir::Exif, TAKEN_FRACTION, ""));
    }
    let keep = |dir: Dir, tag: u16| !(dir == Dir::Exif && tag == MAKER_NOTE);
    // Whether any tag would be left: none means a copy without camera data, while a rewrite
    // that fails with tags left is refused rather than dropping them.
    let named = |dir: Dir, tag: u16| set.iter().any(|(d, t, _)| *d == dir && *t == tag);
    let left = exif::tags(old)
        .into_iter()
        .any(|(dir, tag)| keep(dir, tag) && !named(dir, tag))
        || set.iter().any(|(_, _, text)| !text.is_empty());
    let block = match exif::rebuild_setting(old, keep, &set) {
        Some(block) => Some(block),
        None if !left && (old == exif::EMPTY || exif::readable(old)) => None,
        None => {
            return Err(
                "This photo's camera data cannot be rewritten safely, so nothing was written."
                    .into(),
            );
        }
    };
    let exif_segment = match block {
        Some(block) => segment(0xE1, b"Exif\0\0", &block)
            .ok_or("The camera data would not fit in one JPEG segment.")?,
        None => Vec::new(),
    };
    let parts = container::jpeg_parts(bytes)?;
    let has_xmp = parts.iter().any(is_xmp);
    let xmp_segment = if has_xmp {
        None
    } else {
        let packet = xmp(&fields, exif_date.as_ref().map(|(_, xmp)| xmp.as_str()));
        match packet {
            Some(packet) => Some(
                segment(0xE1, XMP_HEADER, packet.as_bytes())
                    .ok_or("The XMP would not fit in one JPEG segment.")?,
            ),
            None => None,
        }
    };
    let mut out = Vec::with_capacity(bytes.len() + exif_segment.len());
    out.extend_from_slice(&[0xFF, 0xD8]);
    let mut placed = false;
    for part in parts {
        match part {
            // JFIF stays first; the new camera data and XMP follow it.
            Part::Segment {
                marker: 0xE0,
                payload,
                raw,
            } if payload.starts_with(b"JFIF\0") && !placed => out.extend_from_slice(raw),
            Part::Segment {
                marker: 0xE1,
                payload,
                ..
            } if payload.starts_with(b"Exif\0\0") => {}
            Part::Segment { raw, .. }
            | Part::Scan(raw)
            | Part::Standalone(raw)
            | Part::End(raw)
            | Part::Trailer(raw) => {
                if !placed {
                    out.extend_from_slice(&exif_segment);
                    if let Some(xmp) = &xmp_segment {
                        out.extend_from_slice(xmp);
                    }
                    placed = true;
                }
                out.extend_from_slice(raw);
            }
        }
    }
    Ok(out)
}

fn is_xmp(part: &Part<'_>) -> bool {
    matches!(part, Part::Segment { marker: 0xE1, payload, .. } if payload.starts_with(b"http://ns.adobe.com/x"))
}

/// A JPEG segment with its marker, length and header, or `None` when too long for one.
fn segment(marker: u8, header: &[u8], body: &[u8]) -> Option<Vec<u8>> {
    let length = u16::try_from(header.len() + body.len() + 2).ok()?;
    let mut segment = vec![0xFF, marker];
    segment.extend_from_slice(&length.to_be_bytes());
    segment.extend_from_slice(header);
    segment.extend_from_slice(body);
    Some(segment)
}

/// The fields trimmed, refused when a control character or an over-long text is in one.
/// Only the fields that differ from `before` are checked: one left as the photo had it is kept
/// whatever it holds.
fn checked(fields: &Fields, before: &Fields) -> Result<Fields, String> {
    let clean = |name: &str, text: &str, was: &str| -> Result<String, String> {
        if text == was {
            return Ok(text.to_owned());
        }
        let text = text.trim();
        // Characters that hide or turn text, or that XML forbids, would not read back the same.
        let strange = |c: char| {
            c.is_control()
                || ('\u{FDD0}'..='\u{FDEF}').contains(&c)
                || (u32::from(c) & 0xFFFE) == 0xFFFE
        };
        let hidden = !text.is_empty() && exif::tidy(text).as_deref() != Some(text);
        if text.chars().any(strange) || hidden {
            return Err(format!(
                "{name} may not hold line breaks, control or invisible characters."
            ));
        }
        if text.chars().count() > LONGEST {
            return Err(format!("{name} is longer than {LONGEST} characters."));
        }
        Ok(text.to_owned())
    };
    Ok(Fields {
        description: clean("Description", &fields.description, &before.description)?,
        author: clean("Author", &fields.author, &before.author)?,
        copyright: clean("Copyright", &fields.copyright, &before.copyright)?,
        taken: clean("Date taken", &fields.taken, &before.taken)?,
        keywords: clean("Keywords", &fields.keywords, &before.keywords)?,
    })
}

/// A date as typed, `YYYY-MM-DD` with ` HH:MM` or ` HH:MM:SS`, as EXIF (`YYYY:MM:DD HH:MM:SS`)
/// and as XMP (`YYYY-MM-DDTHH:MM:SS`); `None` for an empty field.
fn date(text: &str) -> Result<Option<(String, String)>, String> {
    if text.is_empty() {
        return Ok(None);
    }
    let wrong = || format!("Date taken \"{text}\" is not a date such as 2026-12-16 14:30.");
    let (day, time) = text.split_once(' ').unwrap_or((text, "00:00:00"));
    let numbers = |part: &str, separator: char, count: usize| -> Option<Vec<u32>> {
        let values: Vec<u32> = part
            .split(separator)
            .map(|n| {
                (n.len() <= 4 && n.chars().all(|c| c.is_ascii_digit())).then(|| n.parse().ok())?
            })
            .collect::<Option<_>>()?;
        (values.len() == count || (separator == ':' && values.len() == 2)).then_some(values)
    };
    let d = numbers(day, '-', 3).ok_or_else(wrong)?;
    let t = numbers(time.trim(), ':', 3).ok_or_else(wrong)?;
    let (second, valid_day) = (
        t.get(2).copied().unwrap_or(0),
        d[2] >= 1 && d[2] <= days(d[0], d[1]),
    );
    if !(1000..=9999).contains(&d[0])
        || !(1..=12).contains(&d[1])
        || !valid_day
        || t[0] > 23
        || t[1] > 59
        || second > 59
    {
        return Err(wrong());
    }
    Ok(Some((
        format!(
            "{:04}:{:02}:{:02} {:02}:{:02}:{second:02}",
            d[0], d[1], d[2], t[0], t[1]
        ),
        format!(
            "{:04}-{:02}-{:02}T{:02}:{:02}:{second:02}",
            d[0], d[1], d[2], t[0], t[1]
        ),
    )))
}

/// The days of a month.
fn days(year: u32, month: u32) -> u32 {
    match month {
        2 if year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400)) => {
            29
        }
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// An EXIF date as the window shows it, `YYYY-MM-DD HH:MM:SS`.
fn shown_date(value: &str) -> Option<String> {
    // Only plain ASCII is cut, so a cut never falls inside a character.
    let value = value.trim().get(..19).filter(|v| v.is_ascii())?;
    let bytes = value.as_bytes();
    (bytes[4] == b':' && bytes[7] == b':').then(|| {
        format!(
            "{}-{}-{}{}",
            &value[..4],
            &value[5..7],
            &value[8..10],
            &value[10..19]
        )
    })
}

/// An XMP packet of the fields, or `None` when every field is empty.
fn xmp(fields: &Fields, taken: Option<&str>) -> Option<String> {
    // Characters XML forbids, which a field left as the photo had it may hold, are left out.
    let escape = |text: &str| {
        let allowed: String = text
            .chars()
            .filter(|&c| {
                !c.is_control()
                    && !('\u{FDD0}'..='\u{FDEF}').contains(&c)
                    && (u32::from(c) & 0xFFFE) != 0xFFFE
            })
            .collect();
        allowed
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
    };
    let list = |text: &str, separator: char| -> Vec<String> {
        text.split(separator)
            .map(str::trim)
            .filter(|item| !item.is_empty())
            .map(escape)
            .collect()
    };
    let alt = |name: &str, text: &str| {
        (!text.is_empty()).then(|| {
            format!(
                "<{name}><rdf:Alt><rdf:li xml:lang=\"x-default\">{}</rdf:li></rdf:Alt></{name}>",
                escape(text)
            )
        })
    };
    let items = |name: &str, kind: &str, values: Vec<String>| {
        (!values.is_empty()).then(|| {
            let lis: String = values
                .iter()
                .map(|v| format!("<rdf:li>{v}</rdf:li>"))
                .collect();
            format!("<{name}><rdf:{kind}>{lis}</rdf:{kind}></{name}>")
        })
    };
    let properties: Vec<String> = [
        alt("dc:description", &fields.description),
        items("dc:creator", "Seq", list(&fields.author, ';')),
        alt("dc:rights", &fields.copyright),
        items("dc:subject", "Bag", list(&fields.keywords, ',')),
        taken.map(|date| format!("<photoshop:DateCreated>{date}</photoshop:DateCreated>")),
    ]
    .into_iter()
    .flatten()
    .collect();
    if properties.is_empty() {
        return None;
    }
    Some(format!(
        "<?xpacket begin=\"\u{feff}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?><x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"><rdf:Description rdf:about=\"\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:photoshop=\"http://ns.adobe.com/photoshop/1.0/\">{}</rdf:Description></rdf:RDF></x:xmpmeta><?xpacket end=\"w\"?>",
        properties.concat()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jpeg() -> Vec<u8> {
        let mut bytes = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 80)
            .encode_image(&image::RgbImage::from_pixel(
                16,
                8,
                image::Rgb([20, 120, 220]),
            ))
            .unwrap();
        bytes
    }

    fn image_data(bytes: &[u8]) -> Vec<u8> {
        container::jpeg_parts(bytes)
            .unwrap()
            .into_iter()
            .filter_map(|part| match part {
                Part::Scan(raw) => Some(raw.to_vec()),
                Part::Segment {
                    marker: 0xC0..=0xCF | 0xDB | 0xDA,
                    raw,
                    ..
                } => Some(raw.to_vec()),
                _ => None,
            })
            .flatten()
            .collect()
    }

    #[test]
    fn fields_go_into_exif_and_a_new_xmp_and_read_back() {
        let original = jpeg();
        let fields = Fields {
            description: "Harbour at dawn".into(),
            author: "A. Painter; B. Helper".into(),
            copyright: "© 2026 A. Painter".into(),
            taken: "2026-12-16 07:45".into(),
            keywords: "sea, boats, <dawn>".into(),
        };
        let copy = write(&original, &fields).unwrap();
        assert_eq!(
            image_data(&copy),
            image_data(&original),
            "the image data byte for byte"
        );
        assert!(image::load_from_memory(&copy).is_ok());
        let found = read(&copy).unwrap();
        assert!(found.has_xmp);
        assert_eq!(found.fields.description, "Harbour at dawn");
        assert_eq!(found.fields.author, "A. Painter; B. Helper");
        assert_eq!(found.fields.copyright, "© 2026 A. Painter");
        assert_eq!(found.fields.taken, "2026-12-16 07:45:00");
        let text = String::from_utf8_lossy(&copy);
        assert!(text.contains("<rdf:li>B. Helper</rdf:li>"));
        assert!(text.contains("<rdf:li>&lt;dawn&gt;</rdf:li>"));
        assert!(
            text.contains("<photoshop:DateCreated>2026-12-16T07:45:00</photoshop:DateCreated>")
        );
        // A second edit keeps the XMP as it is and changes the camera data.
        let again = Fields {
            description: String::new(),
            ..found.fields
        };
        let second = write(&copy, &again).unwrap();
        let read_again = read(&second).unwrap();
        assert_eq!(
            read_again.fields.description, "",
            "an empty field is removed"
        );
        assert_eq!(read_again.fields.author, "A. Painter; B. Helper");
        assert_eq!(
            String::from_utf8_lossy(&second)
                .matches("x:xmpmeta xmlns")
                .count(),
            1
        );
    }

    /// A JPEG with this EXIF block in an APP1 segment after its start.
    fn with_exif(block: &[u8]) -> Vec<u8> {
        let plain = jpeg();
        let mut bytes = plain[..2].to_vec();
        bytes.extend(segment(0xE1, b"Exif\0\0", block).unwrap());
        bytes.extend_from_slice(&plain[2..]);
        bytes
    }

    #[test]
    fn odd_dates_in_a_photo_never_stop_the_reading_and_the_file_date_is_not_taken() {
        // DateTime (0x0132) only, and then a date taken with a two-byte character in it.
        let changed = exif::rebuild_setting(
            exif::EMPTY,
            |_, _| true,
            &[(Dir::Main, 0x0132, "2020:01:02 03:04:05")],
        )
        .unwrap();
        assert_eq!(
            read(&with_exif(&changed)).unwrap().fields.taken,
            "",
            "not the change date"
        );
        let odd = exif::rebuild_setting(
            exif::EMPTY,
            |_, _| true,
            &[(Dir::Exif, TAKEN, "2026:12:1é 00:00:00")],
        )
        .unwrap();
        assert_eq!(read(&with_exif(&odd)).unwrap().fields.taken, "");
    }

    #[test]
    fn a_field_left_alone_keeps_its_bytes_and_clearing_the_last_one_drops_the_block() {
        let block = exif::rebuild_setting(
            exif::EMPTY,
            |_, _| true,
            &[(Dir::Main, ARTIST, "Ann"), (Dir::Main, COPYRIGHT, "Old")],
        )
        .unwrap();
        let photo = with_exif(&block);
        let found = read(&photo).unwrap().fields;
        let copy = write(
            &photo,
            &Fields {
                copyright: String::new(),
                ..found.clone()
            },
        )
        .unwrap();
        let after = read(&copy).unwrap().fields;
        assert_eq!(
            (after.author.as_str(), after.copyright.as_str()),
            ("Ann", "")
        );
        let none = Fields {
            author: String::new(),
            copyright: String::new(),
            ..found
        };
        let bare = write(&photo, &none).unwrap();
        assert!(
            container::exif_block(&bare).is_none(),
            "no tag left, no camera data"
        );
        assert!(image::load_from_memory(&bare).is_ok());
        let hidden = Fields {
            author: "A\u{202E}B".into(),
            ..Fields::default()
        };
        assert!(write(&photo, &hidden).is_err(), "text that turns direction");
        let forbidden = Fields {
            author: "A\u{FFFE}".into(),
            ..Fields::default()
        };
        assert!(write(&photo, &forbidden).is_err());
        // A camera's empty date left alone does not block a save of another field.
        let zero = exif::rebuild_setting(
            exif::EMPTY,
            |_, _| true,
            &[
                (Dir::Exif, TAKEN, "0000:00:00 00:00:00"),
                (Dir::Main, ARTIST, "Ann"),
            ],
        )
        .unwrap();
        let zero_photo = with_exif(&zero);
        let found = read(&zero_photo).unwrap().fields;
        assert_eq!(found.taken, "0000-00-00 00:00:00");
        let renamed = Fields {
            author: "Bo".into(),
            ..found
        };
        let renamed = read(&write(&zero_photo, &renamed).unwrap()).unwrap().fields;
        assert_eq!(
            (renamed.author.as_str(), renamed.taken.as_str()),
            ("Bo", "0000-00-00 00:00:00")
        );
    }

    #[test]
    fn strange_input_is_refused_and_nothing_written_for_a_png() {
        let original = jpeg();
        let with = |taken: &str| Fields {
            taken: taken.into(),
            ..Fields::default()
        };
        for wrong in [
            "2026-02-30",
            "16.12.2026",
            "2026-12-16 25:00",
            "2026-1-1x",
            "99-01-01",
        ] {
            assert!(write(&original, &with(wrong)).is_err(), "{wrong}");
        }
        assert!(write(&original, &with("2024-02-29")).is_ok());
        let broken = Fields {
            author: "line\nbreak".into(),
            ..Fields::default()
        };
        assert!(write(&original, &broken).is_err());
        let mut png = Vec::new();
        image::DynamicImage::new_rgb8(2, 2)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        assert!(read(&png).is_err() && write(&png, &Fields::default()).is_err());
    }
}
