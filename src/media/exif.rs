//! A small EXIF reader for the details panel: date, camera, exposure, flash, position,
//! orientation, author, software and comments. It follows only the first directory and its Exif
//! and GPS directories; every offset is checked against the block.

/// The longest text a short tag gives, in bytes.
const MAX_TEXT: usize = 256;
/// The longest description, copyright or comment, in bytes.
const MAX_LONG_TEXT: usize = 4096;
/// The character code that starts a UserComment value.
const COMMENT_CODE: usize = 8;

mod listing;
mod rewrite;
pub use listing::{MAKER_NOTE, listing, value_of};
pub use rewrite::{Dir, EMPTY, Value, readable, rebuild, rebuild_setting, tags};

/// The facts the details panel shows. Missing tags stay `None`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Exif {
    /// 1 to 8; 1 is upright.
    pub orientation: Option<u16>,
    /// When the photo was taken, as the camera wrote it: `YYYY:MM:DD HH:MM:SS`; the file's
    /// last change (DateTime) when the original time is missing.
    pub taken: Option<String>,
    /// DateTimeOriginal alone, without that fallback.
    pub original: Option<String>,
    /// Camera maker.
    pub make: Option<String>,
    /// Camera model.
    pub model: Option<String>,
    /// Lens model.
    pub lens: Option<String>,
    /// Exposure time in seconds, as a fraction.
    pub exposure: Option<(u32, u32)>,
    /// Aperture as an f-number fraction.
    pub aperture: Option<(u32, u32)>,
    /// ISO sensitivity.
    pub iso: Option<u32>,
    /// Focal length in millimetres, as a fraction.
    pub focal: Option<(u32, u32)>,
    /// Latitude and longitude in degrees, south and west negative.
    pub position: Option<(f64, f64)>,
    /// True when the file has a GPS directory, even an empty one.
    pub gps: bool,
    /// The Flash tag's bits: fired, return light, mode, function and red-eye reduction.
    pub flash: Option<u16>,
    /// Exposure compensation in EV, as a signed fraction.
    pub exposure_bias: Option<(i32, i32)>,
    /// Who made the photo.
    pub artist: Option<String>,
    /// The copyright notice; photographer and editor notices are joined by "; ".
    pub copyright: Option<String>,
    /// The program that wrote the file.
    pub software: Option<String>,
    /// ImageDescription.
    pub description: Option<String>,
    /// UserComment, in ASCII, Unicode or an undefined code read as UTF-8.
    pub user_comment: Option<String>,
    /// XResolution and YResolution in dots per inch, as stored (not turned upright), when both
    /// are given, plausible, and the unit is the inch (2, also when absent) or the centimetre (3).
    pub resolution: Option<(f64, f64)>,
}

/// Reads an EXIF block that starts with its TIFF header.
pub fn parse(block: &[u8]) -> Option<Exif> {
    let tiff = Tiff::new(block)?;
    let mut exif = Exif::default();
    let (sub, gps) = camera(&tiff, tiff.u32(4)?, &mut exif)?;
    if let Some(offset) = sub {
        picture(&tiff, offset, &mut exif);
    }
    if let Some(offset) = gps {
        exif.gps = true;
        exif.position = position(&tiff, offset);
    }
    Some(exif)
}

/// The first EXIF block in some bytes, as a file that is neither a JPEG nor a TIFF keeps one: its
/// "Exif" mark, then the TIFF block it reads.
pub fn find_in(bytes: &[u8]) -> Option<Exif> {
    let at = bytes.windows(6).position(|mark| mark == b"Exif\0\0")?;
    parse(bytes.get(at + 6..)?)
}

/// Reads the three directories a file keeps apart, as Canon's CR3 does, each a TIFF block of its
/// own: the camera's, the picture's and the place's.
pub fn parse_parts(main: &[u8], sub: Option<&[u8]>, gps: Option<&[u8]>) -> Option<Exif> {
    let tiff = Tiff::new(main)?;
    let mut exif = Exif::default();
    camera(&tiff, tiff.u32(4)?, &mut exif)?;
    if let Some(sub) = sub.and_then(Tiff::new)
        && let Some(offset) = sub.u32(4)
    {
        picture(&sub, offset, &mut exif);
    }
    if let Some(gps) = gps.and_then(Tiff::new)
        && let Some(offset) = gps.u32(4)
    {
        exif.gps = true;
        exif.position = position(&gps, offset);
    }
    Some(exif)
}

/// The first directory's facts: the camera, the orientation and the resolution; and where the
/// picture's and the place's directories are.
fn camera(tiff: &Tiff<'_>, first: u32, exif: &mut Exif) -> Option<(Option<u32>, Option<u32>)> {
    let mut sub = None;
    let mut gps = None;
    let (mut x, mut y, mut unit) = (None, None, 2);
    for entry in tiff.entries(first)? {
        match entry.tag {
            // RATIONAL only: a signed value read as unsigned would be billions of dots.
            0x011A if entry.kind == 5 => x = tiff.rational(&entry, 0),
            0x011B if entry.kind == 5 => y = tiff.rational(&entry, 0),
            0x0128 => unit = tiff.short(&entry).unwrap_or(2),
            0x010E => exif.description = tiff.text_up_to(&entry, MAX_LONG_TEXT),
            0x010F => exif.make = tiff.text(&entry),
            0x0110 => exif.model = tiff.text(&entry),
            0x0112 => exif.orientation = tiff.short(&entry).filter(|o| (1..=8).contains(o)),
            0x0131 => exif.software = tiff.text(&entry),
            0x0132 => exif.taken = exif.taken.take().or_else(|| tiff.text(&entry)),
            0x013B => exif.artist = tiff.text(&entry),
            0x8298 => exif.copyright = tiff.copyright(&entry),
            0x8769 => sub = tiff.long(&entry),
            0x8825 => gps = tiff.long(&entry),
            _ => {}
        }
    }
    let per_inch = match unit {
        2 => Some(1.0),
        3 => Some(2.54),
        _ => None,
    };
    if let (Some((xt, xb)), Some((yt, yb)), Some(scale)) = (x, y, per_inch) {
        let dpi = |top: u32, bottom: u32| f64::from(top) / f64::from(bottom) * scale;
        exif.resolution = Some((dpi(xt, xb), dpi(yt, yb)))
            .filter(|(a, b)| super::resolution::plausible(*a) && super::resolution::plausible(*b));
    }
    Some((sub, gps))
}

/// The picture's directory: the exposure, the lens and when the picture was taken.
fn picture(tiff: &Tiff<'_>, offset: u32, exif: &mut Exif) {
    for entry in tiff.entries(offset).unwrap_or_default() {
        match entry.tag {
            0x829A => exif.exposure = tiff.rational(&entry, 0),
            0x829D => exif.aperture = tiff.rational(&entry, 0),
            0x8827 => exif.iso = tiff.short(&entry).map(u32::from),
            // The original capture time wins over the file's last-change time.
            0x9003 => {
                exif.original = tiff.text(&entry);
                exif.taken = exif.original.clone().or(exif.taken.take());
            }
            0x9204 => exif.exposure_bias = tiff.signed_rational(&entry),
            0x9209 => exif.flash = tiff.short(&entry),
            0x920A => exif.focal = tiff.rational(&entry, 0),
            0x9286 => exif.user_comment = tiff.comment(&entry),
            0xA434 => exif.lens = tiff.text(&entry),
            _ => {}
        }
    }
}

/// Latitude and longitude from a GPS directory.
fn position(tiff: &Tiff<'_>, offset: u32) -> Option<(f64, f64)> {
    let (mut north, mut east) = (true, true);
    let (mut latitude, mut longitude) = (None, None);
    for entry in tiff.entries(offset)? {
        match entry.tag {
            1 => north = tiff.text(&entry).as_deref() != Some("S"),
            2 => latitude = tiff.degrees(&entry),
            3 => east = tiff.text(&entry).as_deref() != Some("W"),
            4 => longitude = tiff.degrees(&entry),
            _ => {}
        }
    }
    let latitude = latitude.filter(|v| *v <= 90.0)?;
    let longitude = longitude.filter(|v| *v <= 180.0)?;
    Some((
        if north { latitude } else { -latitude },
        if east { longitude } else { -longitude },
    ))
}

/// The most entries one directory is read with; a real one has a few dozen.
const MAX_ENTRIES: usize = 512;

/// The bytes of one value of a TIFF type, or `None` for a type this reader does not know: BYTE,
/// ASCII, SBYTE and UNDEFINED; SHORT and SSHORT; LONG, SLONG, FLOAT and IFD; RATIONAL,
/// SRATIONAL and DOUBLE.
fn width(kind: u16) -> Option<u64> {
    Some(match kind {
        1 | 2 | 6 | 7 => 1,
        3 | 8 => 2,
        4 | 9 | 11 | 13 => 4,
        5 | 10 | 12 => 8,
        _ => return None,
    })
}

/// One directory entry.
struct Entry {
    tag: u16,
    kind: u16,
    count: u32,
    /// Where the value starts: inside the entry when it fits in four bytes.
    at: usize,
}

/// A TIFF block in either byte order.
struct Tiff<'a> {
    data: &'a [u8],
    little: bool,
}

impl<'a> Tiff<'a> {
    fn new(data: &'a [u8]) -> Option<Self> {
        let little = match data.get(..4)? {
            [b'I', b'I', 42, 0] => true,
            [b'M', b'M', 0, 42] => false,
            _ => return None,
        };
        Some(Self { data, little })
    }
    fn u16(&self, at: usize) -> Option<u16> {
        let bytes: [u8; 2] = self.data.get(at..at.checked_add(2)?)?.try_into().ok()?;
        Some(if self.little {
            u16::from_le_bytes(bytes)
        } else {
            u16::from_be_bytes(bytes)
        })
    }
    fn u32(&self, at: usize) -> Option<u32> {
        let bytes: [u8; 4] = self.data.get(at..at.checked_add(4)?)?.try_into().ok()?;
        Some(if self.little {
            u32::from_le_bytes(bytes)
        } else {
            u32::from_be_bytes(bytes)
        })
    }
    fn entries(&self, offset: u32) -> Option<Vec<Entry>> {
        self.directory(offset).map(|(entries, _)| entries)
    }
    /// The entries of the directory at `offset` that can be read, and whether that is every one:
    /// false when the count passes `MAX_ENTRIES`, a type is unknown or a value lies outside the
    /// block. `None` when the directory itself lies outside it.
    fn directory(&self, offset: u32) -> Option<(Vec<Entry>, bool)> {
        let start = usize::try_from(offset).ok()?;
        let stated = usize::from(self.u16(start)?);
        let count = stated.min(MAX_ENTRIES);
        let mut complete = stated == count;
        let mut entries = Vec::with_capacity(count);
        for index in 0..count {
            let at = start + 2 + index * 12;
            let (tag, kind, count) = (self.u16(at)?, self.u16(at + 2)?, self.u32(at + 4)?);
            let Some(width) = width(kind) else {
                complete = false;
                continue;
            };
            let length = u64::from(count) * width;
            let at = if length <= 4 {
                at + 8
            } else {
                usize::try_from(self.u32(at + 8)?).ok()?
            };
            if (at as u64).saturating_add(length) <= self.data.len() as u64 {
                entries.push(Entry {
                    tag,
                    kind,
                    count,
                    at,
                });
            } else {
                complete = false;
            }
        }
        Some((entries, complete))
    }
    fn text(&self, entry: &Entry) -> Option<String> {
        self.text_up_to(entry, MAX_TEXT)
    }
    /// An ASCII value up to its first zero byte, read as UTF-8 since many programs write that.
    fn text_up_to(&self, entry: &Entry, limit: usize) -> Option<String> {
        let bytes = self.ascii(entry, limit)?;
        tidy(&String::from_utf8_lossy(
            bytes.split(|b| *b == 0).next().unwrap_or_default(),
        ))
    }
    /// The bytes of an ASCII value, at most `limit`.
    fn ascii(&self, entry: &Entry, limit: usize) -> Option<&[u8]> {
        if entry.kind != 2 {
            return None;
        }
        let length = usize::try_from(entry.count).ok()?.min(limit);
        self.data.get(entry.at..entry.at + length)
    }
    /// The copyright value: a photographer notice and an editor notice, each ending in a zero
    /// byte; an empty photographer notice is a single space.
    fn copyright(&self, entry: &Entry) -> Option<String> {
        let notices: Vec<String> = self
            .ascii(entry, MAX_LONG_TEXT)?
            .split(|b| *b == 0)
            .filter_map(|notice| tidy(&String::from_utf8_lossy(notice)))
            .collect();
        (!notices.is_empty()).then(|| notices.join("; "))
    }
    /// A UserComment: eight bytes naming the character code, then the text. Unicode follows the
    /// block's byte order; the JIS code is not read.
    fn comment(&self, entry: &Entry) -> Option<String> {
        tidy(&self.comment_text(entry)?)
    }
    /// A UserComment's text as stored, line breaks and outer spaces kept.
    fn comment_text(&self, entry: &Entry) -> Option<String> {
        if !matches!(entry.kind, 1 | 7) {
            return None;
        }
        let length = usize::try_from(entry.count)
            .ok()?
            .min(COMMENT_CODE + MAX_LONG_TEXT);
        let value = self.data.get(entry.at..entry.at + length)?;
        let (code, text) = value.split_at_checked(COMMENT_CODE)?;
        let text = match code {
            b"UNICODE\0" => {
                // A byte order mark wins over the block's byte order; programs differ here.
                let (little, text) = match text {
                    [0xFF, 0xFE, rest @ ..] => (true, rest),
                    [0xFE, 0xFF, rest @ ..] => (false, rest),
                    _ => (self.little, text),
                };
                let (pairs, _) = text.as_chunks::<2>();
                let units: Vec<u16> = pairs
                    .iter()
                    .map(|pair| {
                        if little {
                            u16::from_le_bytes(*pair)
                        } else {
                            u16::from_be_bytes(*pair)
                        }
                    })
                    .collect();
                String::from_utf16_lossy(&units)
            }
            code if code == b"ASCII\0\0\0" || code.iter().all(|b| *b == 0) => {
                String::from_utf8_lossy(text).into_owned()
            }
            _ => return None,
        };
        Some(text)
    }
    fn signed_rational(&self, entry: &Entry) -> Option<(i32, i32)> {
        if entry.kind != 10 || entry.count == 0 {
            return None;
        }
        let (top, bottom) = (self.u32(entry.at)?, self.u32(entry.at + 4)?);
        // SRATIONAL values are two's complement numbers in the same four bytes.
        let (top, bottom) = (top.cast_signed(), bottom.cast_signed());
        (bottom != 0).then_some((top, bottom))
    }
    fn short(&self, entry: &Entry) -> Option<u16> {
        match entry.kind {
            3 => self.u16(entry.at),
            4 => self.u32(entry.at).and_then(|v| u16::try_from(v).ok()),
            _ => None,
        }
    }
    fn long(&self, entry: &Entry) -> Option<u32> {
        match entry.kind {
            4 | 13 => self.u32(entry.at),
            _ => None,
        }
    }
    fn rational(&self, entry: &Entry, index: usize) -> Option<(u32, u32)> {
        if !matches!(entry.kind, 5 | 10) || index >= usize::try_from(entry.count).ok()? {
            return None;
        }
        let at = entry.at + index * 8;
        let (top, bottom) = (self.u32(at)?, self.u32(at + 4)?);
        (bottom != 0).then_some((top, bottom))
    }
    fn degrees(&self, entry: &Entry) -> Option<f64> {
        let part = |index| {
            self.rational(entry, index)
                .map(|(top, bottom)| f64::from(top) / f64::from(bottom))
        };
        Some(part(0)? + part(1).unwrap_or(0.0) / 60.0 + part(2).unwrap_or(0.0) / 3600.0)
    }
}

impl Exif {
    /// Label and value pairs for the details panel, in reading order. `jpeg_comment` is the text
    /// of the file's JPEG COM segment; the Comment row joins it with UserComment and
    /// ImageDescription, each different text once.
    pub fn facts(&self, jpeg_comment: Option<&str>) -> Vec<(String, String)> {
        let mut facts = Vec::new();
        let mut add = |label: &str, value: Option<String>| {
            if let Some(value) = value {
                facts.push((label.to_owned(), value));
            }
        };
        add("Taken", self.taken.as_deref().map(date));
        add("Camera make", self.make.clone());
        add("Camera model", self.model.clone());
        add("Lens", self.lens.clone());
        add("Exposure time", self.exposure.map(seconds));
        add(
            "Aperture",
            self.aperture
                .map(|(top, bottom)| format!("f/{}", decimal(f64::from(top) / f64::from(bottom)))),
        );
        add("ISO", self.iso.map(|iso| iso.to_string()));
        add("Exposure bias", self.exposure_bias.map(bias));
        add("Flash", self.flash.map(flash_text));
        add(
            "Focal length",
            self.focal
                .map(|(top, bottom)| format!("{} mm", decimal(f64::from(top) / f64::from(bottom)))),
        );
        match self.position {
            Some((latitude, longitude)) => {
                add("GPS latitude", Some(degrees(latitude, 'N', 'S')));
                add("GPS longitude", Some(degrees(longitude, 'E', 'W')));
            }
            None if self.gps => add("GPS", Some("Present, no position".into())),
            None => {}
        }
        add(
            "Orientation",
            self.orientation.and_then(orientation_text).map(Into::into),
        );
        add("Artist", self.artist.clone());
        add("Copyright", self.copyright.clone());
        add("Software", self.software.clone());
        let mut comments: Vec<&str> = Vec::new();
        for text in [
            self.user_comment.as_deref(),
            self.description.as_deref(),
            jpeg_comment,
        ]
        .into_iter()
        .flatten()
        {
            if !comments.contains(&text) {
                comments.push(text);
            }
        }
        add(
            "Comment",
            (!comments.is_empty()).then(|| comments.join("\n")),
        );
        facts
    }
}

/// Text without control characters and outer spaces; `None` when nothing is left.
pub fn tidy(text: &str) -> Option<String> {
    let text: String = text
        .chars()
        .map(|c| if c == '\n' || c == '\t' { ' ' } else { c })
        .filter(|c| !c.is_control() && !invisible(*c))
        .collect();
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

/// Invisible characters that would reorder or hide text where it shows or is pasted: byte order
/// marks, zero-width characters and the marks and overrides of text direction.
fn invisible(c: char) -> bool {
    matches!(
        c,
        '\u{061C}' | '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2069}' | '\u{FEFF}'
    )
}

/// A coordinate as people read it: `33.86000° S`.
fn degrees(value: f64, positive: char, negative: char) -> String {
    let side = if value < 0.0 { negative } else { positive };
    format!("{:.5}° {side}", value.abs())
}

/// Exposure compensation with its sign: `+0.7 EV`, `-1 EV`, `0 EV`.
fn bias((top, bottom): (i32, i32)) -> String {
    let value = f64::from(top) / f64::from(bottom);
    let text = decimal(value.abs());
    match value {
        v if v > 0.0 && text != "0" => format!("+{text} EV"),
        v if v < 0.0 && text != "0" => format!("-{text} EV"),
        _ => "0 EV".into(),
    }
}

/// The Flash tag in words: whether it fired, its mode and red-eye reduction.
fn flash_text(value: u16) -> String {
    const FIRED: u16 = 0x01;
    const MODE_SHIFT: u16 = 3;
    const NO_FUNCTION: u16 = 0x20;
    const RED_EYE: u16 = 0x40;
    if value & NO_FUNCTION != 0 {
        return "No flash".into();
    }
    let mut text = String::from(if value & FIRED != 0 {
        "Fired"
    } else {
        "Did not fire"
    });
    match (value >> MODE_SHIFT) & 0b11 {
        1 => text.push_str(", forced"),
        2 => text.push_str(", off"),
        3 => text.push_str(", auto"),
        _ => {}
    }
    if value & RED_EYE != 0 {
        text.push_str(", red-eye reduction");
    }
    text
}

/// `2024:06:01 14:03:22` as `2024-06-01 14:03`.
pub fn date(value: &str) -> String {
    let mut text: String = value.chars().take(16).collect();
    if text.len() >= 10 && text.is_char_boundary(10) {
        let day = text[..10].replace(':', "-");
        text.replace_range(..10, &day);
    }
    text
}

/// An exposure time as people write it: `1/125 s` or `2 s`.
fn seconds((top, bottom): (u32, u32)) -> String {
    let value = f64::from(top) / f64::from(bottom);
    if value > 0.0 && value < 0.5 {
        format!("1/{} s", (1.0 / value).round())
    } else {
        format!("{} s", decimal(value))
    }
}

/// A number with at most one decimal and no trailing zero.
fn decimal(value: f64) -> String {
    let text = format!("{value:.1}");
    text.strip_suffix(".0").map(str::to_owned).unwrap_or(text)
}

/// How a viewer turns the stored pixels, when it turns them at all.
fn orientation_text(value: u16) -> Option<&'static str> {
    Some(match value {
        2 => "Mirrored",
        3 => "Turned 180°",
        4 => "Mirrored and turned 180°",
        5 => "Mirrored and turned 90° counter-clockwise",
        6 => "Turned 90° clockwise",
        7 => "Mirrored and turned 90° clockwise",
        8 => "Turned 90° counter-clockwise",
        _ => return None,
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A value in a test directory: raw bytes of a TIFF type, or a link to another directory.
    pub(crate) enum Value {
        Bytes(u16, u32, Vec<u8>),
        Link(usize),
    }

    /// A big-endian TIFF block. Directory 0 comes first; values follow all directories.
    pub(crate) fn tiff(directories: &[Vec<(u16, Value)>]) -> Vec<u8> {
        let mut offsets = Vec::new();
        let mut at = 8;
        for directory in directories {
            offsets.push(at as u32);
            at += 2 + 12 * directory.len() + 4;
        }
        let mut values = Vec::<u8>::new();
        let mut data = b"MM\0\x2A".to_vec();
        data.extend(offsets[0].to_be_bytes());
        for directory in directories {
            data.extend((directory.len() as u16).to_be_bytes());
            for (tag, value) in directory {
                data.extend(tag.to_be_bytes());
                match value {
                    Value::Link(index) => {
                        data.extend(4_u16.to_be_bytes());
                        data.extend(1_u32.to_be_bytes());
                        data.extend(offsets[*index].to_be_bytes());
                    }
                    Value::Bytes(kind, count, bytes) => {
                        data.extend(kind.to_be_bytes());
                        data.extend(count.to_be_bytes());
                        if bytes.len() <= 4 {
                            let mut inline = bytes.clone();
                            inline.resize(4, 0);
                            data.extend(inline);
                        } else {
                            data.extend(((at + values.len()) as u32).to_be_bytes());
                            values.extend(bytes);
                        }
                    }
                }
            }
            data.extend([0; 4]);
        }
        data.extend(values);
        data
    }

    pub(crate) fn text(value: &str) -> Value {
        let mut bytes = value.as_bytes().to_vec();
        bytes.push(0);
        Value::Bytes(2, bytes.len() as u32, bytes)
    }

    pub(crate) fn short(value: u16) -> Value {
        Value::Bytes(3, 1, value.to_be_bytes().to_vec())
    }

    fn rationals(values: &[(u32, u32)]) -> Value {
        let bytes = values
            .iter()
            .flat_map(|(a, b)| a.to_be_bytes().into_iter().chain(b.to_be_bytes()))
            .collect();
        Value::Bytes(5, values.len() as u32, bytes)
    }

    #[test]
    fn the_resolution_reads_in_dots_per_inch() {
        let block = |unit: Option<u16>| {
            let mut entries = vec![
                (0x011A, rationals(&[(300, 1)])),
                (0x011B, rationals(&[(600, 2)])),
            ];
            if let Some(unit) = unit {
                entries.push((0x0128, short(unit)));
            }
            parse(&tiff(&[entries])).and_then(|e| e.resolution)
        };
        assert_eq!(
            block(None),
            Some((300.0, 300.0)),
            "the inch when no unit is given"
        );
        assert_eq!(block(Some(2)), Some((300.0, 300.0)));
        let (x, _) = block(Some(3)).unwrap();
        assert!((x - 762.0).abs() < 1e-9, "per centimetre");
        assert_eq!(block(Some(1)), None, "no absolute unit");
    }

    #[test]
    fn reads_camera_facts_and_position() {
        let data = tiff(&[
            vec![
                (0x010F, text("Canon")),
                (0x0110, text("Canon EOS R6")),
                (0x0112, short(6)),
                (0x0132, text("2023:01:01 00:00:00")),
                (0x8769, Value::Link(1)),
                (0x8825, Value::Link(2)),
            ],
            vec![
                (0x829A, rationals(&[(1, 250)])),
                (0x829D, rationals(&[(28, 10)])),
                (0x8827, short(400)),
                (0x9003, text("2024:06:01 14:03:22")),
                (0x920A, rationals(&[(50, 1)])),
            ],
            vec![
                (1, text("S")),
                (2, rationals(&[(33, 1), (51, 1), (36, 1)])),
                (3, text("E")),
                (4, rationals(&[(151, 1), (12, 1), (36, 1)])),
            ],
        ]);
        let exif = parse(&data).unwrap();
        assert_eq!(exif.orientation, Some(6));
        assert_eq!(exif.taken.as_deref(), Some("2024:06:01 14:03:22"));
        assert_eq!(exif.iso, Some(400));
        let (latitude, longitude) = exif.position.unwrap();
        assert!((latitude + 33.86).abs() < 0.001 && (longitude - 151.21).abs() < 0.001);
        let facts = exif.facts(None);
        let value = |label: &str| {
            facts
                .iter()
                .find(|(l, _)| l == label)
                .map(|(_, v)| v.clone())
        };
        assert_eq!(value("Taken").as_deref(), Some("2024-06-01 14:03"));
        assert_eq!(value("Camera make").as_deref(), Some("Canon"));
        assert_eq!(value("Camera model").as_deref(), Some("Canon EOS R6"));
        assert_eq!(value("Exposure time").as_deref(), Some("1/250 s"));
        assert_eq!(value("Aperture").as_deref(), Some("f/2.8"));
        assert_eq!(value("ISO").as_deref(), Some("400"));
        assert_eq!(value("Focal length").as_deref(), Some("50 mm"));
        assert_eq!(value("GPS latitude").as_deref(), Some("33.86000° S"));
        assert_eq!(value("GPS longitude").as_deref(), Some("151.21000° E"));
        assert_eq!(
            value("Orientation").as_deref(),
            Some("Turned 90° clockwise")
        );
        assert_eq!(value("Flash"), None, "missing tags give no row");
    }

    fn signed(top: i32, bottom: i32) -> Value {
        let mut bytes = top.to_be_bytes().to_vec();
        bytes.extend(bottom.to_be_bytes());
        Value::Bytes(10, 1, bytes)
    }

    fn undefined(bytes: &[u8]) -> Value {
        Value::Bytes(7, bytes.len() as u32, bytes.to_vec())
    }

    #[test]
    fn reads_flash_bias_author_software_and_comments() {
        let mut unicode = b"UNICODE\0".to_vec();
        unicode.extend("Hi ☀".encode_utf16().flat_map(u16::to_be_bytes));
        let data = tiff(&[
            vec![
                (0x010E, text("Harbour at dawn")),
                (0x0131, text("Medley 0.1")),
                (0x013B, text("Ann Example")),
                (
                    0x8298,
                    Value::Bytes(2, 19, b"Ann\0Studio Example\0".to_vec()),
                ),
                (0x8769, Value::Link(1)),
            ],
            vec![
                (0x9204, signed(-2, 3)),
                (0x9209, short(0x19)),
                (0x9286, undefined(&unicode)),
            ],
        ]);
        let exif = parse(&data).unwrap();
        assert_eq!(exif.copyright.as_deref(), Some("Ann; Studio Example"));
        let facts = exif.facts(Some("Harbour at dawn"));
        let value = |label: &str| {
            facts
                .iter()
                .find(|(l, _)| l == label)
                .map(|(_, v)| v.as_str())
        };
        assert_eq!(value("Exposure bias"), Some("-0.7 EV"));
        assert_eq!(value("Flash"), Some("Fired, auto"));
        assert_eq!(value("Artist"), Some("Ann Example"));
        assert_eq!(value("Software"), Some("Medley 0.1"));
        assert_eq!(
            value("Comment"),
            Some("Hi ☀\nHarbour at dawn"),
            "the same text shows once"
        );
        let blank = tiff(&[
            vec![(0x8769, Value::Link(1))],
            vec![(0x9286, undefined(b"ASCII\0\0\0    \0\0"))],
        ]);
        assert_eq!(
            parse(&blank).unwrap().user_comment,
            None,
            "spaces are no comment"
        );
        let jis = tiff(&[
            vec![(0x8769, Value::Link(1))],
            vec![(0x9286, undefined(b"JIS\0\0\0\0\0abc"))],
        ]);
        assert_eq!(parse(&jis).unwrap().user_comment, None);
    }

    /// The facts of an Exif directory holding `entries`.
    fn exif_facts(entries: Vec<(u16, Value)>) -> Vec<(String, String)> {
        let data = tiff(&[vec![(0x8769, Value::Link(1))], entries]);
        parse(&data)
            .map(|exif| exif.facts(None))
            .unwrap_or_default()
    }

    fn fact(facts: &[(String, String)], label: &str) -> Option<String> {
        facts
            .iter()
            .find(|(l, _)| l == label)
            .map(|(_, v)| v.clone())
    }

    #[test]
    fn flash_modes_and_biases_read_as_words() {
        for (bits, words) in [
            (0x20, "No flash"),
            (0x10, "Did not fire, off"),
            (0x49, "Fired, forced, red-eye reduction"),
        ] {
            let facts = exif_facts(vec![(0x9209, short(bits))]);
            assert_eq!(fact(&facts, "Flash").as_deref(), Some(words));
        }
        for (top, bottom, shown) in [(0, 1, Some("0 EV")), (1, 3, Some("+0.3 EV")), (1, 0, None)] {
            let facts = exif_facts(vec![(0x9204, signed(top, bottom))]);
            assert_eq!(fact(&facts, "Exposure bias").as_deref(), shown);
        }
    }

    #[test]
    fn odd_comments_read_safely() {
        let mut little = b"UNICODE\0\xFF\xFE".to_vec();
        little.extend("Sea\u{202E}gnp".encode_utf16().flat_map(u16::to_le_bytes));
        little.push(b'!');
        let facts = exif_facts(vec![(0x9286, undefined(&little))]);
        assert_eq!(
            fact(&facts, "Comment").as_deref(),
            Some("Seagnp"),
            "the byte order mark wins, direction overrides and a lone byte go"
        );
        let short = exif_facts(vec![(0x9286, undefined(b"ASCII"))]);
        assert_eq!(
            fact(&short, "Comment"),
            None,
            "shorter than its character code"
        );
    }

    #[test]
    fn broken_blocks_give_nothing_or_partial_facts() {
        assert!(parse(b"").is_none());
        assert!(parse(b"XX\0\x2A\0\0\0\x08").is_none());
        let data = tiff(&[vec![
            (0x0112, short(3)),
            (0x010F, text("A long maker name")),
        ]]);
        assert_eq!(parse(&data).unwrap().orientation, Some(3));
        // A value that would run past the end is skipped, not read.
        let cut = &data[..data.len() - 4];
        let partial = parse(cut).unwrap();
        assert_eq!((partial.orientation, partial.make), (Some(3), None));
        assert_eq!(seconds((1, 2)), "0.5 s");
        assert_eq!(seconds((10, 1)), "10 s");
        assert_eq!(date("2024:06:01"), "2024-06-01");
    }
}
