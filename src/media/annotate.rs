//! Edit → Edit metadata…: the description, author, copyright, date taken, keywords and place of
//! a JPEG or PNG, written into a new copy as the Metadata Working Group pairs them:
//! ImageDescription with dc:description, Artist with dc:creator, Copyright with dc:rights,
//! DateTimeOriginal with photoshop:DateCreated, keywords in dc:subject, and the place as EXIF
//! GPS coordinates. Both standards are written, or one of them on its own from its tab. A photo's
//! own XMP is updated where it holds these properties and kept as it is everywhere else, other
//! languages included; a new packet is made only when it has none. The image data is copied byte
//! for byte. Rewriting the camera data leaves out the maker's own notes, whose offsets would no
//! longer hold.
use super::container;
use super::exif::{self, Dir, Value};
use super::xmp;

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
    /// Latitude and longitude in degrees, `48.8584, 2.2945`, south and west negative; kept in
    /// EXIF only.
    pub place: String,
}

impl Fields {
    /// These fields as `base` holds them, with each the person changed from `opened` to `now`
    /// taken from `now`: a field left alone keeps what `base` holds, such as a value changed in
    /// Edit metadata's list.
    pub fn with_changes(base: &Self, now: &Self, opened: &Self) -> Self {
        let pick = |base: &String, now: &String, opened: &String| {
            if now == opened {
                base.clone()
            } else {
                now.clone()
            }
        };
        Self {
            description: pick(&base.description, &now.description, &opened.description),
            author: pick(&base.author, &now.author, &opened.author),
            copyright: pick(&base.copyright, &now.copyright, &opened.copyright),
            taken: pick(&base.taken, &now.taken, &opened.taken),
            keywords: pick(&base.keywords, &now.keywords, &opened.keywords),
            place: pick(&base.place, &now.place, &opened.place),
        }
    }
}

/// The fields of a standard as the file holds them.
pub fn fields_in(bytes: &[u8], target: Target) -> Result<Fields, String> {
    let found = read(bytes)?;
    Ok(match target {
        Target::Both => found.fields,
        Target::Exif => found.exif,
        Target::Xmp => found.xmp.unwrap_or_default(),
    })
}

/// Which standards a save writes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Target {
    /// Both, kept consistent.
    #[default]
    Both,
    /// The camera data (EXIF) only.
    Exif,
    /// XMP only.
    Xmp,
}

/// What the window shows of a photo before editing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Found {
    /// What the photo says, each field from its camera data, else its XMP.
    pub fields: Fields,
    /// The camera data's fields, and the XMP's when it has XMP.
    pub exif: Fields,
    pub xmp: Option<Fields>,
    /// The photo has an XMP packet, which a save updates.
    pub has_xmp: bool,
    /// Every value Edit metadata lists, in the tab of its standard.
    pub all: Vec<super::tags::Item>,
}

const DESCRIPTION: u16 = 0x010E;
const ARTIST: u16 = 0x013B;
const COPYRIGHT: u16 = 0x8298;
const TAKEN: u16 = 0x9003;
/// OffsetTimeOriginal and SubSecTimeOriginal, which belong to the date taken.
const TAKEN_ZONE: u16 = 0x9011;
const TAKEN_FRACTION: u16 = 0x9291;
/// The longest text of one field, in characters.
const LONGEST: usize = 2000;
const XMP_HEADER: &[u8] = b"http://ns.adobe.com/xap/1.0/\0";

/// Whether a PNG keeps XMP in a form Medley does not read: a compressed iTXt chunk, or the
/// older tEXt and zTXt chunks. Its XMP is then never written over.
pub(crate) fn unreadable_xmp(bytes: &[u8]) -> bool {
    let Ok((chunks, _)) = container::png_chunks(bytes) else {
        return false;
    };
    chunks.iter().any(|chunk| match &chunk.kind {
        b"iTXt" => chunk
            .data
            .strip_prefix(b"XML:com.adobe.xmp\0")
            .is_some_and(|rest| rest.first() != Some(&0)),
        b"tEXt" | b"zTXt" => chunk.data.starts_with(b"XML:com.adobe.xmp\0"),
        _ => false,
    })
}

/// The XMP packet of a JPEG (its standard segment) or a PNG (an uncompressed iTXt chunk).
pub(crate) fn own_xmp(bytes: &[u8]) -> Option<String> {
    if container::is_jpeg(bytes) {
        return container::jpeg_parts(bytes)
            .ok()?
            .into_iter()
            .find_map(|part| match part {
                container::Part::Segment {
                    marker: 0xE1,
                    payload,
                    ..
                } => payload
                    .strip_prefix(XMP_HEADER)
                    .map(|packet| String::from_utf8_lossy(packet).into_owned()),
                _ => None,
            });
    }
    let (chunks, _) = container::png_chunks(bytes).ok()?;
    chunks.into_iter().find_map(|chunk| {
        let text = container::png_text(&chunk)?;
        (&chunk.kind == b"iTXt" && text.keyword == b"XML:com.adobe.xmp" && !text.compressed)
            .then(|| String::from_utf8_lossy(text.text).into_owned())
    })
}

/// The fields a JPEG or PNG holds now.
pub fn read(bytes: &[u8]) -> Result<Found, String> {
    if !container::is_jpeg(bytes) && !container::is_png(bytes) {
        return Err("Edit metadata works on JPEG and PNG photos.".into());
    }
    if container::is_jpeg(bytes) {
        container::jpeg_parts(bytes)?;
    } else {
        container::png_chunks(bytes)?;
    }
    let facts = container::exif_block(bytes)
        .and_then(exif::parse)
        .unwrap_or_default();
    let exif = Fields {
        description: facts.description.unwrap_or_default(),
        author: facts.artist.unwrap_or_default(),
        copyright: facts.copyright.unwrap_or_default(),
        taken: facts
            .original
            .as_deref()
            .and_then(shown_date)
            .unwrap_or_default(),
        keywords: String::new(),
        place: facts
            .position
            .map(|(lat, lon)| format!("{lat:.6}, {lon:.6}"))
            .unwrap_or_default(),
    };
    let packet = own_xmp(bytes);
    let xmp = packet.as_deref().map(|packet| {
        let props = xmp::props(packet);
        Fields {
            description: props.description,
            author: props.creator,
            copyright: props.rights,
            taken: xmp_date_shown(&props.date),
            keywords: props.subject,
            place: String::new(),
        }
    });
    let either = |a: &str, b: Option<&str>| {
        if a.is_empty() {
            b.unwrap_or("").to_owned()
        } else {
            a.to_owned()
        }
    };
    let x = xmp.as_ref();
    let fields = Fields {
        description: either(&exif.description, x.map(|f| f.description.as_str())),
        author: either(&exif.author, x.map(|f| f.author.as_str())),
        copyright: either(&exif.copyright, x.map(|f| f.copyright.as_str())),
        taken: either(&exif.taken, x.map(|f| f.taken.as_str())),
        keywords: x.map(|f| f.keywords.clone()).unwrap_or_default(),
        place: exif.place.clone(),
    };
    Ok(Found {
        fields,
        exif,
        has_xmp: xmp.is_some(),
        xmp,
        all: super::tags::read(bytes),
    })
}

/// An XMP date as the window shows it: `2026-12-16T14:30:00` as `2026-12-16 14:30:00`; a time
/// zone or fraction after it is left out, and anything else shows as it is.
fn xmp_date_shown(date: &str) -> String {
    let date = date.trim();
    match date.get(..19) {
        Some(head) if date.len() >= 19 && head.as_bytes().get(10) == Some(&b'T') => {
            head.replacen('T', " ", 1)
        }
        _ => date.replacen('T', " ", 1),
    }
}

/// A copy of the JPEG with the fields written into both standards.
#[cfg(test)]
pub fn write(bytes: &[u8], fields: &Fields) -> Result<Vec<u8>, String> {
    write_to(bytes, fields, Target::Both)
}

/// A copy of the JPEG or PNG with the fields written into the chosen standards; everything else
/// stays, the maker's notes aside. A field left as `read` showed it is not written, so text an
/// older camera wrote in another code, or longer than the window shows, keeps its bytes.
pub fn write_to(bytes: &[u8], fields: &Fields, target: Target) -> Result<Vec<u8>, String> {
    let found = read(bytes)?;
    let before = match target {
        Target::Both => found.fields.clone(),
        Target::Exif => found.exif.clone(),
        Target::Xmp => found.xmp.clone().unwrap_or_default(),
    };
    let fields = checked(fields, &before)?;
    // A date left alone is not parsed: a camera's `0000:00:00` stays and only XMP leaves it out.
    let dates = if fields.taken == before.taken {
        date(&fields.taken).ok().flatten()
    } else {
        date(&fields.taken)?
    };
    let place = if fields.place == before.place {
        None
    } else {
        Some(place(&fields.place)?)
    };
    if target != Target::Exif && container::is_png(bytes) && unreadable_xmp(bytes) {
        return Err(
            "This PNG keeps its XMP compressed or in an older form, which Medley does not \
             change; edit the camera data on its own in the Camera data (EXIF) tab."
                .into(),
        );
    }
    let mut out = bytes.to_vec();
    if target != Target::Xmp {
        out = write_exif(&out, &fields, &before, dates.as_ref(), place.as_ref())?;
    }
    if target != Target::Exif {
        // A new or emptied place also takes the old position out of XMP in Both.
        let place_changed = target == Target::Both && place.is_some();
        out = write_xmp(
            &out,
            &fields,
            &before,
            dates.as_ref(),
            found.has_xmp,
            place_changed,
        )?;
    }
    Ok(out)
}

/// The camera data with the changed fields set.
fn write_exif(
    bytes: &[u8],
    fields: &Fields,
    before: &Fields,
    dates: Option<&(String, String)>,
    place: Option<&Option<(f64, f64)>>,
) -> Result<Vec<u8>, String> {
    let mut set: Vec<(Dir, u16, Value)> = Vec::new();
    for (tag, now, was) in [
        (DESCRIPTION, &fields.description, &before.description),
        (ARTIST, &fields.author, &before.author),
        (COPYRIGHT, &fields.copyright, &before.copyright),
    ] {
        if now != was {
            set.push((Dir::Main, tag, Value::Text(now.clone())));
        }
    }
    if fields.taken != before.taken {
        let new_date = dates.map_or(String::new(), |(exif, _)| exif.clone());
        set.push((Dir::Exif, TAKEN, Value::Text(new_date)));
        // The old time zone and fraction of a second belonged to the old time.
        set.push((Dir::Exif, TAKEN_ZONE, Value::Remove));
        set.push((Dir::Exif, TAKEN_FRACTION, Value::Remove));
    }
    // A new place replaces the whole GPS directory, and an empty one takes it out: altitude,
    // direction, time and the area's name belonged to the old place.
    let clear_gps = place.is_some();
    if let Some(Some((lat, lon))) = place {
        let dms = |degrees: f64| -> Vec<(u32, u32)> {
            // In hundredths of a second, so a rounding up carries into the minutes and degrees.
            let hundredths = (degrees.abs() * 360_000.0).round() as u64;
            let (whole, rest) = (hundredths / 360_000, hundredths % 360_000);
            let (minute, seconds) = (rest / 6_000, rest % 6_000);
            let part = |value: u64| u32::try_from(value).unwrap_or(u32::MAX);
            vec![(part(whole), 1), (part(minute), 1), (part(seconds), 100)]
        };
        set.push((Dir::Gps, 0x0000, Value::Bytes(vec![2, 3, 0, 0])));
        set.push((
            Dir::Gps,
            0x0001,
            Value::Text(if *lat < 0.0 { "S" } else { "N" }.into()),
        ));
        set.push((Dir::Gps, 0x0002, Value::Rationals(dms(*lat))));
        set.push((
            Dir::Gps,
            0x0003,
            Value::Text(if *lon < 0.0 { "W" } else { "E" }.into()),
        ));
        set.push((Dir::Gps, 0x0004, Value::Rationals(dms(*lon))));
    }
    with_exif(bytes, &set, clear_gps)
}

/// The file with `set` written into its camera data, the maker's own notes left out, and with
/// `clear_gps` every old GPS tag too. A rewrite that cannot be made safely writes nothing.
pub(crate) fn with_exif(
    bytes: &[u8],
    set: &[(Dir, u16, Value)],
    clear_gps: bool,
) -> Result<Vec<u8>, String> {
    let old = container::exif_block(bytes).unwrap_or(exif::EMPTY);
    if set.is_empty() && !clear_gps {
        return Ok(bytes.to_vec());
    }
    let keep = |dir: Dir, tag: u16| {
        !(dir == Dir::Exif && tag == exif::MAKER_NOTE) && !(dir == Dir::Gps && clear_gps)
    };
    // Whether any tag would be left: none means a copy without camera data, while a rewrite
    // that fails with tags left is refused rather than dropping them.
    let named = |dir: Dir, tag: u16| set.iter().any(|(d, t, _)| *d == dir && *t == tag);
    let left = exif::tags(old)
        .into_iter()
        .any(|(dir, tag)| keep(dir, tag) && !named(dir, tag))
        || set.iter().any(|(_, _, value)| {
            !matches!(value, Value::Remove) && *value != Value::Text(String::new())
        });
    match exif::rebuild_setting(old, keep, set) {
        Some(block) => super::carry::into(bytes, &block)
            .ok_or_else(|| "The camera data would not fit in one JPEG segment.".to_owned()),
        None if !left && (old == exif::EMPTY || exif::readable(old)) => Ok(without_exif(bytes)),
        None => Err(
            "This photo's camera data cannot be rewritten safely, so nothing was written.".into(),
        ),
    }
}

/// The file without its camera data: the JPEG's Exif segment or the PNG's eXIf chunk.
fn without_exif(bytes: &[u8]) -> Vec<u8> {
    if container::is_jpeg(bytes) {
        let Ok(parts) = container::jpeg_parts(bytes) else {
            return bytes.to_vec();
        };
        let mut out = vec![0xFF, 0xD8];
        for part in parts {
            match part {
                container::Part::Segment {
                    marker: 0xE1,
                    payload,
                    ..
                } if payload.starts_with(b"Exif\0\0") => {}
                container::Part::Segment { raw, .. }
                | container::Part::Scan(raw)
                | container::Part::Standalone(raw)
                | container::Part::End(raw)
                | container::Part::Trailer(raw) => out.extend_from_slice(raw),
            }
        }
        return out;
    }
    let Ok((chunks, rest)) = container::png_chunks(bytes) else {
        return bytes.to_vec();
    };
    let mut out = bytes[..8].to_vec();
    for chunk in chunks.iter().filter(|chunk| &chunk.kind != b"eXIf") {
        out.extend_from_slice(chunk.raw);
    }
    out.extend_from_slice(rest);
    out
}

/// The XMP with the changed fields: the photo's own packet updated, else a new one.
fn write_xmp(
    bytes: &[u8],
    fields: &Fields,
    before: &Fields,
    dates: Option<&(String, String)>,
    has_xmp: bool,
    place: bool,
) -> Result<Vec<u8>, String> {
    let which = xmp::Which {
        description: fields.description != before.description,
        creator: fields.author != before.author,
        rights: fields.copyright != before.copyright,
        subject: fields.keywords != before.keywords,
        date: fields.taken != before.taken,
    };
    let packet = match own_xmp(bytes).filter(|_| has_xmp) {
        Some(packet) => {
            if which == xmp::Which::default() && !place {
                return Ok(bytes.to_vec());
            }
            let new = xmp::Props {
                description: fields.description.clone(),
                creator: fields.author.clone(),
                rights: fields.copyright.clone(),
                subject: fields.keywords.clone(),
                date: dates.map_or(String::new(), |(_, xmp)| xmp.clone()),
            };
            xmp::update(&packet, &new, which, place).ok_or(
                "This photo's XMP cannot be updated safely, so nothing was written.".to_owned(),
            )?
        }
        None => match xmp(fields, dates.map(|(_, xmp)| xmp.as_str())) {
            Some(packet) => packet,
            None => return Ok(bytes.to_vec()),
        },
    };
    super::carry::xmp_into(bytes, &packet)
        .ok_or_else(|| "The XMP would not fit in one JPEG segment.".to_owned())
}

/// The fields as a sidecar keeps them, with which of them differ from `before`; the date is
/// checked, as a copy's would be.
pub fn for_sidecar(fields: &Fields, before: &Fields) -> Result<(xmp::Labels, xmp::Which), String> {
    let fields = checked(fields, before)?;
    let taken = if fields.taken == before.taken {
        date(&fields.taken).ok().flatten()
    } else {
        date(&fields.taken)?
    };
    let labels = xmp::Labels {
        tags: xmp::split_tags(&fields.keywords),
        caption: fields.description.clone(),
        author: fields.author.clone(),
        rights: fields.copyright.clone(),
        taken: taken.map(|(_, xmp)| xmp).unwrap_or_default(),
    };
    let which = xmp::Which {
        description: fields.description != before.description,
        creator: fields.author != before.author,
        rights: fields.copyright != before.copyright,
        subject: fields.keywords != before.keywords,
        date: fields.taken != before.taken,
    };
    Ok((labels, which))
}

/// A place as typed, `latitude, longitude` in degrees; `None` for an empty field.
fn place(text: &str) -> Result<Option<(f64, f64)>, String> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    let wrong = || format!("Place \"{text}\" is not two numbers such as 48.8584, 2.2945.");
    let (lat, lon) = text.split_once(',').ok_or_else(wrong)?;
    let number = |value: &str| value.trim().parse::<f64>().ok().filter(|v| v.is_finite());
    let (lat, lon) = (
        number(lat).ok_or_else(wrong)?,
        number(lon).ok_or_else(wrong)?,
    );
    if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) {
        return Err(format!(
            "Place \"{text}\" is outside the earth: latitude goes to 90, longitude to 180."
        ));
    }
    Ok(Some((lat, lon)))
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
        place: clean("Place", &fields.place, &before.place)?,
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
    use crate::media::container::Part;

    /// A JPEG segment with its marker, length and header.
    fn segment(marker: u8, header: &[u8], body: &[u8]) -> Option<Vec<u8>> {
        let length = u16::try_from(header.len() + body.len() + 2).ok()?;
        let mut segment = vec![0xFF, marker];
        segment.extend_from_slice(&length.to_be_bytes());
        segment.extend_from_slice(header);
        segment.extend_from_slice(body);
        Some(segment)
    }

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
            place: String::new(),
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
            &[(Dir::Main, 0x0132, Value::Text("2020:01:02 03:04:05".into()))],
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
            &[(Dir::Exif, TAKEN, Value::Text("2026:12:1é 00:00:00".into()))],
        )
        .unwrap();
        assert_eq!(read(&with_exif(&odd)).unwrap().fields.taken, "");
    }

    #[test]
    fn a_field_left_alone_keeps_its_bytes_and_clearing_the_last_one_drops_the_block() {
        let block = exif::rebuild_setting(
            exif::EMPTY,
            |_, _| true,
            &[
                (Dir::Main, ARTIST, Value::Text("Ann".into())),
                (Dir::Main, COPYRIGHT, Value::Text("Old".into())),
            ],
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
                (Dir::Exif, TAKEN, Value::Text("0000:00:00 00:00:00".into())),
                (Dir::Main, ARTIST, Value::Text("Ann".into())),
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
        // A PNG takes the fields too, as eXIf and an iTXt XMP chunk.
        let fields = Fields {
            description: "Lake".into(),
            keywords: "Water, Hills".into(),
            place: "-33.856, 151.215".into(),
            ..Fields::default()
        };
        let copy = write(&png, &fields).unwrap();
        assert!(image::load_from_memory(&copy).is_ok());
        let found = read(&copy).unwrap();
        assert_eq!(found.fields.description, "Lake");
        assert_eq!(found.fields.keywords, "Water, Hills");
        assert_eq!(found.exif.place, "-33.856000, 151.215000");
        assert!(read(b"GIF89a").is_err());
    }

    #[test]
    fn a_photos_own_xmp_is_updated_and_keeps_the_rest() {
        let packet = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:xmp="http://ns.adobe.com/xap/1.0/" xmp:Rating="4"><dc:description><rdf:Alt><rdf:li xml:lang="x-default">Old</rdf:li><rdf:li xml:lang="de">Alt</rdf:li></rdf:Alt></dc:description><dc:subject><rdf:Bag><rdf:li>One</rdf:li></rdf:Bag></dc:subject></rdf:Description></rdf:RDF></x:xmpmeta>"#;
        let photo = crate::media::carry::xmp_into(&jpeg(), packet).unwrap();
        let found = read(&photo).unwrap();
        assert!(found.has_xmp);
        assert_eq!(found.fields.description, "Old");
        assert_eq!(found.fields.keywords, "One");
        let fields = Fields {
            description: "New".into(),
            author: "Ann; Tom".into(),
            ..found.fields.clone()
        };
        let copy = write(&photo, &fields).unwrap();
        let after = own_xmp(&copy).unwrap();
        assert!(after.contains(r#"xmp:Rating="4""#), "{after}");
        assert!(
            after.contains(r#"<rdf:li xml:lang="de">Alt</rdf:li>"#),
            "{after}"
        );
        let props = xmp::props(&after);
        assert_eq!(props.description, "New");
        assert_eq!(props.creator, "Ann; Tom");
        assert_eq!(props.subject, "One");
        // The camera data has them too; only XMP is written when asked.
        let read_back = read(&copy).unwrap();
        assert_eq!(read_back.exif.description, "New");
        let only_xmp = write_to(
            &photo,
            &Fields {
                description: "Only XMP".into(),
                ..read(&photo).unwrap().xmp.unwrap()
            },
            Target::Xmp,
        )
        .unwrap();
        let both = read(&only_xmp).unwrap();
        assert_eq!(both.exif.description, "");
        assert_eq!(both.xmp.unwrap().description, "Only XMP");
    }

    #[test]
    fn a_place_goes_into_gps_and_an_empty_one_takes_the_gps_out() {
        let photo = jpeg();
        let placed = write(
            &photo,
            &Fields {
                place: "48.8584, 2.2945".into(),
                ..Fields::default()
            },
        )
        .unwrap();
        let found = read(&placed).unwrap();
        assert_eq!(found.exif.place, "48.858400, 2.294500");
        let cleared = write(&placed, &Fields::default()).unwrap();
        let gone = container::exif_block(&cleared)
            .and_then(exif::parse)
            .unwrap_or_default();
        assert!(gone.position.is_none() && !gone.gps);
        assert!(place("91, 0").is_err() && place("1 2").is_err() && place("").unwrap().is_none());
    }
}
