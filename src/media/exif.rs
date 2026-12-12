//! A small EXIF reader for the details panel: date, camera, exposure, position and orientation.
//! It follows only the first directory and its Exif and GPS directories; every offset is
//! checked against the block.

/// The facts the details panel shows. Missing tags stay `None`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Exif {
    /// 1 to 8; 1 is upright.
    pub orientation: Option<u16>,
    /// When the photo was taken, as the camera wrote it: `YYYY:MM:DD HH:MM:SS`.
    pub taken: Option<String>,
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
}

/// Reads an EXIF block that starts with its TIFF header.
pub fn parse(block: &[u8]) -> Option<Exif> {
    let tiff = Tiff::new(block)?;
    let first = tiff.u32(4)?;
    let mut exif = Exif::default();
    let mut sub = None;
    let mut gps = None;
    for entry in tiff.entries(first)? {
        match entry.tag {
            0x010F => exif.make = tiff.text(&entry),
            0x0110 => exif.model = tiff.text(&entry),
            0x0112 => exif.orientation = tiff.short(&entry).filter(|o| (1..=8).contains(o)),
            0x0132 => exif.taken = exif.taken.take().or_else(|| tiff.text(&entry)),
            0x8769 => sub = tiff.long(&entry),
            0x8825 => gps = tiff.long(&entry),
            _ => {}
        }
    }
    if let Some(offset) = sub {
        for entry in tiff.entries(offset).unwrap_or_default() {
            match entry.tag {
                0x829A => exif.exposure = tiff.rational(&entry, 0),
                0x829D => exif.aperture = tiff.rational(&entry, 0),
                0x8827 => exif.iso = tiff.short(&entry).map(u32::from),
                // The original capture time wins over the file's last-change time.
                0x9003 => exif.taken = tiff.text(&entry).or(exif.taken.take()),
                0x920A => exif.focal = tiff.rational(&entry, 0),
                0xA434 => exif.lens = tiff.text(&entry),
                _ => {}
            }
        }
    }
    if let Some(offset) = gps {
        exif.gps = true;
        exif.position = position(&tiff, offset);
    }
    Some(exif)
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
        let start = usize::try_from(offset).ok()?;
        let count = usize::from(self.u16(start)?).min(512);
        let mut entries = Vec::with_capacity(count);
        for index in 0..count {
            let at = start + 2 + index * 12;
            let (tag, kind, count) = (self.u16(at)?, self.u16(at + 2)?, self.u32(at + 4)?);
            let width = match kind {
                1 | 2 | 6 | 7 => 1,
                3 | 8 => 2,
                4 | 9 => 4,
                5 | 10 => 8,
                _ => continue,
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
            }
        }
        Some(entries)
    }
    fn text(&self, entry: &Entry) -> Option<String> {
        if entry.kind != 2 {
            return None;
        }
        let length = usize::try_from(entry.count).ok()?.min(256);
        let bytes = self.data.get(entry.at..entry.at + length)?;
        let bytes = bytes.split(|b| *b == 0).next().unwrap_or_default();
        let text: String = String::from_utf8_lossy(bytes)
            .chars()
            .filter(|c| !c.is_control())
            .collect();
        let text = text.trim();
        (!text.is_empty()).then(|| text.to_owned())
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
    /// Label and value pairs for the details panel, in reading order.
    pub fn facts(&self) -> Vec<(String, String)> {
        let mut facts = Vec::new();
        if let Some(taken) = &self.taken {
            facts.push(("Taken".into(), date(taken)));
        }
        let camera = match (&self.make, &self.model) {
            (Some(make), Some(model)) if model.starts_with(make.as_str()) => Some(model.clone()),
            (Some(make), Some(model)) => Some(format!("{make} {model}")),
            (make, model) => make.clone().or_else(|| model.clone()),
        };
        if let Some(camera) = camera {
            facts.push(("Camera".into(), camera));
        }
        if let Some(lens) = &self.lens {
            facts.push(("Lens".into(), lens.clone()));
        }
        let exposure: Vec<String> = [
            self.exposure.map(seconds),
            self.aperture
                .map(|(top, bottom)| format!("f/{}", decimal(f64::from(top) / f64::from(bottom)))),
            self.iso.map(|iso| format!("ISO {iso}")),
        ]
        .into_iter()
        .flatten()
        .collect();
        if !exposure.is_empty() {
            facts.push(("Exposure".into(), exposure.join(" · ")));
        }
        if let Some((top, bottom)) = self.focal {
            let focal = decimal(f64::from(top) / f64::from(bottom));
            facts.push(("Focal length".into(), format!("{focal} mm")));
        }
        match self.position {
            Some((latitude, longitude)) => {
                facts.push(("GPS".into(), format!("{latitude:.5}, {longitude:.5}")));
            }
            None if self.gps => facts.push(("GPS".into(), "Present, no position".into())),
            None => {}
        }
        if let Some(turn) = self.orientation.and_then(orientation_text) {
            facts.push(("Orientation".into(), turn.into()));
        }
        facts
    }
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
        let facts = exif.facts();
        let value = |label: &str| {
            facts
                .iter()
                .find(|(l, _)| l == label)
                .map(|(_, v)| v.clone())
        };
        assert_eq!(value("Taken").as_deref(), Some("2024-06-01 14:03"));
        assert_eq!(value("Camera").as_deref(), Some("Canon EOS R6"));
        assert_eq!(
            value("Exposure").as_deref(),
            Some("1/250 s · f/2.8 · ISO 400")
        );
        assert_eq!(value("Focal length").as_deref(), Some("50 mm"));
        assert_eq!(value("GPS").as_deref(), Some("-33.86000, 151.21000"));
        assert_eq!(
            value("Orientation").as_deref(),
            Some("Turned 90° clockwise")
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
