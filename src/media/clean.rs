//! Metadata removal that copies the image data unchanged, so the photo loses no quality. A JPEG
//! keeps its tables, frame and scans; a PNG keeps its image chunks. What goes is chosen by group
//! (the place, the camera, the dates, …); the camera data block is written again without the
//! tags of the chosen groups. `plain` writes the plainest JPEG StegoCode takes.

use super::container::{self, Part};
use super::exif::{self, Dir};

/// The groups of metadata a person can remove, in the order the window lists them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Group {
    /// The GPS position.
    Location,
    /// Camera and lens: maker, model, serial numbers and the exposure settings.
    Camera,
    /// When the photo was taken, digitised and last changed.
    Dates,
    /// Who made the photo, its copyright and its owner.
    Author,
    /// Descriptions, comments, titles, keywords, text notes and IPTC data.
    Captions,
    /// The programs that wrote the file and its unique id.
    Software,
    /// The camera maker's own records.
    MakerNotes,
    /// Small copies of the photo: thumbnails, extra images and data after the image.
    Previews,
    /// XMP, which may repeat any of the groups above.
    Xmp,
    /// The ICC colour profile.
    Profile,
    /// The remaining technical tags and application data.
    Other,
}

impl Group {
    /// Every group, in the window's order.
    pub const ALL: [Self; 11] = [
        Self::Location,
        Self::Camera,
        Self::Dates,
        Self::Author,
        Self::Captions,
        Self::Software,
        Self::MakerNotes,
        Self::Previews,
        Self::Xmp,
        Self::Profile,
        Self::Other,
    ];

    /// What the window calls the group.
    pub fn label(self) -> &'static str {
        match self {
            Self::Location => "Location (GPS)",
            Self::Camera => "Camera, lens and exposure",
            Self::Dates => "Dates and times",
            Self::Author => "Author, copyright and owner",
            Self::Captions => "Captions, comments and keywords",
            Self::Software => "Software and history",
            Self::MakerNotes => "Maker notes",
            Self::Previews => "Previews and extra images",
            Self::Xmp => "XMP",
            Self::Profile => "Colour profile (ICC)",
            Self::Other => "Other technical data",
        }
    }

    /// Whether the window offers to remove it at first: every group but the colour profile,
    /// which keeps the colours as they were.
    pub fn removed_at_first(self) -> bool {
        self != Self::Profile
    }

    fn bit(self) -> u16 {
        1 << (self as u16)
    }
}

/// A set of groups.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Groups(u16);

impl Groups {
    /// Every group.
    #[cfg(test)]
    pub fn all() -> Self {
        Group::ALL.into_iter().collect()
    }
    pub fn contains(self, group: Group) -> bool {
        self.0 & group.bit() != 0
    }
}

impl FromIterator<Group> for Groups {
    fn from_iter<I: IntoIterator<Item = Group>>(groups: I) -> Self {
        Self(groups.into_iter().fold(0, |bits, group| bits | group.bit()))
    }
}

/// What a file holds besides its pixels.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Survey {
    /// The groups found, in the window's order, each with the bytes of its own segments; 0 for a
    /// group that lives inside the camera data block only.
    pub groups: Vec<(Group, usize)>,
    /// The EXIF orientation when it turns or mirrors the photo.
    pub orientation: Option<u16>,
    /// True when the file has a colour profile.
    pub profile: bool,
    /// Part of the camera data cannot be read tag by tag: a block this reader does not follow
    /// whole, or a raw profile of it in a PNG text chunk. It goes whole with any of its groups.
    pub whole: bool,
}

impl Survey {
    fn has(&self, group: Group) -> bool {
        self.groups.iter().any(|(g, _)| *g == group)
    }

    /// What the window adds to a group's row, where it needs more than its size.
    pub fn note(&self, group: Group) -> Option<&'static str> {
        match group {
            Group::MakerNotes => Some("Go with any change to the camera data."),
            Group::Location if self.has(Group::Xmp) || self.has(Group::Captions) => {
                Some("XMP and IPTC captions can repeat the place: tick them too.")
            }
            Group::Other if self.whole => Some(
                "Part of the camera data cannot be read tag by tag; it goes whole with any of \
                 its groups.",
            ),
            _ => None,
        }
    }
}

/// The groups the camera data block can hold; removing any of them touches the block.
const CAMERA_GROUPS: [Group; 10] = [
    Group::Location,
    Group::Camera,
    Group::Dates,
    Group::Author,
    Group::Captions,
    Group::Software,
    Group::MakerNotes,
    Group::Previews,
    Group::Xmp,
    Group::Other,
];

/// What cleaning removes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Choice {
    pub remove: Groups,
    /// Keep the orientation tag even when the other technical data goes, so the photo stays
    /// upright.
    pub orientation: bool,
}

impl Choice {
    /// Everything goes, the orientation too.
    #[cfg(test)]
    pub fn everything() -> Self {
        Self {
            remove: Groups::all(),
            orientation: false,
        }
    }
}

/// Tags of the first and the Exif directory, by group. The other tags count as `Other`.
const TAGS: &[(u16, Group)] = &[
    (0x000B, Group::Software),
    (0x010E, Group::Captions),
    (0x010F, Group::Camera),
    (0x0110, Group::Camera),
    (0x0131, Group::Software),
    (0x0132, Group::Dates),
    (0x013B, Group::Author),
    (0x013C, Group::Software),
    (0x02BC, Group::Xmp),
    (0x8298, Group::Author),
    (0x83BB, Group::Captions),
    (0x8649, Group::Captions),
    (0x829A, Group::Camera),
    (0x829D, Group::Camera),
    (0x8822, Group::Camera),
    (0x8827, Group::Camera),
    (0x882A, Group::Dates),
    (0x8830, Group::Camera),
    (0x8832, Group::Camera),
    (0x9003, Group::Dates),
    (0x9004, Group::Dates),
    (0x9010, Group::Dates),
    (0x9011, Group::Dates),
    (0x9012, Group::Dates),
    (0x9201, Group::Camera),
    (0x9202, Group::Camera),
    (0x9203, Group::Camera),
    (0x9204, Group::Camera),
    (0x9205, Group::Camera),
    (0x9206, Group::Camera),
    (0x9207, Group::Camera),
    (0x9208, Group::Camera),
    (0x9209, Group::Camera),
    (0x920A, Group::Camera),
    (0x927C, Group::MakerNotes),
    (0x9286, Group::Captions),
    (0x9290, Group::Dates),
    (0x9291, Group::Dates),
    (0x9292, Group::Dates),
    (0x9C9B, Group::Captions),
    (0x9C9C, Group::Captions),
    (0x9C9D, Group::Author),
    (0x9C9E, Group::Captions),
    (0x9C9F, Group::Captions),
    (0xA20E, Group::Camera),
    (0xA20F, Group::Camera),
    (0xA210, Group::Camera),
    (0xA215, Group::Camera),
    (0xA217, Group::Camera),
    (0xA401, Group::Camera),
    (0xA402, Group::Camera),
    (0xA403, Group::Camera),
    (0xA404, Group::Camera),
    (0xA405, Group::Camera),
    (0xA406, Group::Camera),
    (0xA407, Group::Camera),
    (0xA408, Group::Camera),
    (0xA409, Group::Camera),
    (0xA40A, Group::Camera),
    (0xA40C, Group::Camera),
    (0xA420, Group::Software),
    (0xA430, Group::Author),
    (0xA431, Group::Camera),
    (0xA432, Group::Camera),
    (0xA433, Group::Camera),
    (0xA434, Group::Camera),
    (0xA435, Group::Camera),
    (0xC62F, Group::Camera),
    (0xFDE8, Group::Author),
    (0xFDE9, Group::Author),
    (0xFDEA, Group::Author),
];

/// The orientation tag of the first directory.
const ORIENTATION: u16 = 0x0112;

/// The group of a tag of an EXIF block.
fn tag_group(dir: Dir, tag: u16) -> Group {
    match dir {
        Dir::Gps => Group::Location,
        Dir::Thumbnail => Group::Previews,
        Dir::Interop => Group::Other,
        Dir::Main | Dir::Exif => TAGS
            .iter()
            .find(|(t, _)| *t == tag)
            .map_or(Group::Other, |(_, group)| *group),
    }
}

/// Kinds of JPEG segments and PNG chunks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Image,
    Jfif,
    Exif,
    Xmp,
    Profile,
    Pictures,
    Photoshop,
    Adobe,
    Comment,
    Text,
    Time,
    Other,
    /// A whole camera data record kept as text, such as a PNG's raw EXIF profile.
    Whole,
    /// A GPS value kept as text, as some programs write `exif:GPSLatitude` into a PNG.
    Place,
}

impl Kind {
    /// The group a segment of this kind belongs to whole; `None` for image data, the JFIF and
    /// Adobe headers and the camera data, which is sorted tag by tag.
    fn group(self) -> Option<Group> {
        Some(match self {
            Kind::Xmp => Group::Xmp,
            Kind::Profile => Group::Profile,
            Kind::Pictures => Group::Previews,
            Kind::Photoshop | Kind::Comment | Kind::Text => Group::Captions,
            Kind::Time => Group::Dates,
            Kind::Place => Group::Location,
            Kind::Other => Group::Other,
            Kind::Image | Kind::Jfif | Kind::Exif | Kind::Adobe | Kind::Whole => return None,
        })
    }
}

/// The kind of a JPEG marker segment.
fn jpeg_kind(marker: u8, payload: &[u8]) -> Kind {
    match marker {
        0xE0 if payload.starts_with(b"JFIF\0") => Kind::Jfif,
        // A JFIF extension holds a thumbnail.
        0xE0 if payload.starts_with(b"JFXX\0") => Kind::Pictures,
        0xE1 if payload.starts_with(b"Exif\0\0") => Kind::Exif,
        0xE1 if payload.starts_with(b"http://ns.adobe.com/x") => Kind::Xmp,
        0xE2 if payload.starts_with(b"ICC_PROFILE\0") => Kind::Profile,
        0xE2 if payload.starts_with(b"MPF\0") => Kind::Pictures,
        0xED if payload.starts_with(b"Photoshop 3.0\0") => Kind::Photoshop,
        0xEE if payload.starts_with(b"Adobe") => Kind::Adobe,
        0xE0..=0xEF => Kind::Other,
        0xFE => Kind::Comment,
        _ => Kind::Image,
    }
}

/// The kind of a PNG chunk; image and display chunks count as image, and a text chunk by its
/// keyword.
fn png_kind(kind: &[u8; 4], data: &[u8]) -> Kind {
    match kind {
        b"IHDR" | b"PLTE" | b"IDAT" | b"IEND" | b"tRNS" | b"gAMA" | b"cHRM" | b"sRGB" | b"sBIT"
        | b"pHYs" | b"bKGD" | b"cICP" | b"mDCv" | b"cLLi" | b"acTL" | b"fcTL" | b"fdAT" => {
            Kind::Image
        }
        b"iCCP" => Kind::Profile,
        b"eXIf" => Kind::Exif,
        b"tEXt" | b"zTXt" | b"iTXt" => {
            text_kind(data.split(|b| *b == 0).next().unwrap_or_default())
        }
        b"tIME" => Kind::Time,
        _ => Kind::Other,
    }
}

/// The kind of a PNG text chunk by its keyword: XMP, a whole camera record, a date, or text.
fn text_kind(keyword: &[u8]) -> Kind {
    match keyword {
        b"XML:com.adobe.xmp" | b"Raw profile type xmp" => Kind::Xmp,
        b"Raw profile type exif" | b"Raw profile type APP1" => Kind::Whole,
        b"Creation Time" => Kind::Time,
        _ if keyword.starts_with(b"exif:GPS") => Kind::Place,
        _ => Kind::Text,
    }
}

/// Bytes of a JFIF header without a thumbnail.
const JFIF_FIXED: usize = 14;

/// True when a JFIF header carries a thumbnail after its fixed bytes.
fn jfif_thumbnail(payload: &[u8]) -> bool {
    payload.len() > JFIF_FIXED
}

/// Lists the metadata of a JPEG or PNG file by group.
pub fn survey(bytes: &[u8]) -> Result<Survey, String> {
    let mut found: Vec<(Group, usize)> = Vec::new();
    let mut note = |group: Group, size: usize| match found.iter_mut().find(|(g, _)| *g == group) {
        Some((_, total)) => *total += size,
        None => found.push((group, size)),
    };
    let mut blocks: Vec<&[u8]> = Vec::new();
    let mut whole = false;
    if container::is_jpeg(bytes) {
        for part in container::jpeg_parts(bytes)? {
            match part {
                Part::Segment {
                    marker,
                    payload,
                    raw,
                } => match jpeg_kind(marker, payload) {
                    Kind::Jfif if jfif_thumbnail(payload) => note(Group::Previews, raw.len()),
                    Kind::Exif => blocks.push(payload.get(EXIF_HEADER.len()..).unwrap_or_default()),
                    kind => {
                        if let Some(group) = kind.group() {
                            note(group, raw.len());
                        }
                    }
                },
                Part::Trailer(rest) => note(Group::Previews, rest.len()),
                _ => {}
            }
        }
    } else if container::is_png(bytes) {
        let (chunks, rest) = container::png_chunks(bytes)?;
        for chunk in chunks {
            match png_kind(&chunk.kind, chunk.data) {
                Kind::Exif => blocks.push(chunk.data),
                Kind::Whole => {
                    whole = true;
                    note(Group::Other, chunk.raw.len());
                }
                kind => {
                    if let Some(group) = kind.group() {
                        note(group, chunk.raw.len());
                    }
                }
            }
        }
        if !rest.is_empty() {
            note(Group::Previews, rest.len());
        }
    } else {
        return Err("Metadata can be removed from JPEG and PNG files only.".into());
    }
    for block in &blocks {
        for (dir, tag) in exif::tags(block) {
            note(tag_group(dir, tag), 0);
        }
        if !exif::readable(block) {
            whole = true;
            note(Group::Other, 0);
        }
    }
    let mut groups: Vec<(Group, usize)> = Vec::new();
    for group in Group::ALL {
        if let Some(found) = found.iter().find(|(g, _)| *g == group) {
            groups.push(*found);
        }
    }
    let exif = blocks.first().and_then(|block| exif::parse(block));
    Ok(Survey {
        profile: groups.iter().any(|(group, _)| *group == Group::Profile),
        groups,
        orientation: exif.and_then(|e| e.orientation).filter(|value| *value != 1),
        whole,
    })
}

/// A size as people read it.
pub fn size_text(bytes: usize) -> String {
    if bytes >= 1 << 20 {
        format!("{:.1} MiB", bytes as f64 / 1_048_576.0)
    } else if bytes >= 1024 {
        format!("{:.1} KiB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

/// A copy of the file without the chosen groups. Image data is copied byte for byte.
pub fn clean(bytes: &[u8], choice: Choice) -> Result<Vec<u8>, String> {
    if container::is_jpeg(bytes) {
        clean_jpeg(bytes, choice)
    } else if container::is_png(bytes) {
        clean_png(bytes, choice)
    } else {
        Err("Metadata can be removed from JPEG and PNG files only.".into())
    }
}

/// Whether the choice touches the camera data block at all.
fn touches_camera_data(choice: Choice) -> bool {
    CAMERA_GROUPS
        .iter()
        .any(|group| choice.remove.contains(*group))
}

/// The camera data block without the chosen groups: unchanged when no tag of it goes, else
/// written again, without the maker notes, whose offsets would no longer hold. A block this
/// reader does not follow whole goes whole with any of its groups, the orientation alone kept
/// when asked; so does one that would not fit again.
fn clean_exif(block: &[u8], choice: Choice) -> Option<Vec<u8>> {
    let goes = |dir: Dir, tag: u16| {
        choice.remove.contains(tag_group(dir, tag))
            && !(choice.orientation && dir == Dir::Main && tag == ORIENTATION)
    };
    if !exif::readable(block) {
        return if touches_camera_data(choice) {
            upright(block, choice)
        } else {
            Some(block.to_vec())
        };
    }
    if !exif::tags(block)
        .into_iter()
        .any(|(dir, tag)| goes(dir, tag))
    {
        return Some(block.to_vec());
    }
    exif::rebuild(block, |dir, tag| {
        !goes(dir, tag) && tag_group(dir, tag) != Group::MakerNotes
    })
    .or_else(|| upright(block, choice))
}

/// A block with the orientation alone, when the choice keeps it and the photo is turned.
fn upright(block: &[u8], choice: Choice) -> Option<Vec<u8>> {
    let value = exif::parse(block)?
        .orientation
        .filter(|value| *value != 1)?;
    choice.orientation.then(|| orientation_block(value))
}

/// A big-endian TIFF block with one tag: the orientation.
fn orientation_block(value: u16) -> Vec<u8> {
    let mut tiff = b"MM\0\x2A\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01".to_vec();
    tiff.extend_from_slice(&value.to_be_bytes());
    tiff.extend_from_slice(&[0, 0, 0, 0, 0, 0]);
    tiff
}

/// What a JPEG APP1 segment of camera data starts with.
const EXIF_HEADER: &[u8] = b"Exif\0\0";

/// A JPEG APP1 segment holding an EXIF block, or `None` when the block is too large for one.
fn exif_segment(block: &[u8]) -> Option<Vec<u8>> {
    let length = u16::try_from(block.len() + EXIF_HEADER.len() + 2).ok()?;
    let mut segment = vec![0xFF, 0xE1];
    segment.extend_from_slice(&length.to_be_bytes());
    segment.extend_from_slice(EXIF_HEADER);
    segment.extend_from_slice(block);
    Some(segment)
}

/// A JFIF header without its thumbnail.
fn bare_jfif(payload: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = vec![0xFF, 0xE0, 0x00, 0x10];
    out.extend_from_slice(payload.get(..12).ok_or("A JFIF header is too short.")?);
    out.extend_from_slice(&[0, 0]);
    Ok(out)
}

fn clean_jpeg(bytes: &[u8], choice: Choice) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(bytes.len());
    out.extend_from_slice(&[0xFF, 0xD8]);
    let previews = choice.remove.contains(Group::Previews);
    for part in container::jpeg_parts(bytes)? {
        match part {
            Part::Segment {
                marker,
                payload,
                raw,
            } => match jpeg_kind(marker, payload) {
                Kind::Jfif if previews && jfif_thumbnail(payload) => {
                    out.extend(bare_jfif(payload)?);
                }
                Kind::Exif => {
                    let block = payload.get(6..).unwrap_or_default();
                    if let Some(segment) = clean_exif(block, choice).and_then(|b| exif_segment(&b))
                    {
                        out.extend(segment);
                    }
                }
                kind => match kind.group() {
                    Some(group) if choice.remove.contains(group) => {}
                    _ => out.extend_from_slice(raw),
                },
            },
            Part::Scan(raw) | Part::Standalone(raw) | Part::End(raw) => out.extend_from_slice(raw),
            Part::Trailer(raw) if !previews => out.extend_from_slice(raw),
            Part::Trailer(_) => {}
        }
    }
    Ok(out)
}

fn clean_png(bytes: &[u8], choice: Choice) -> Result<Vec<u8>, String> {
    let (chunks, rest) = container::png_chunks(bytes)?;
    let mut out = Vec::with_capacity(bytes.len());
    out.extend_from_slice(&container::PNG_SIGNATURE);
    for chunk in chunks {
        match png_kind(&chunk.kind, chunk.data) {
            Kind::Exif => {
                if let Some(block) = clean_exif(chunk.data, choice) {
                    out.extend(container::png_chunk(b"eXIf", &block)?);
                }
            }
            Kind::Whole if touches_camera_data(choice) => {}
            kind => match kind.group() {
                Some(group) if choice.remove.contains(group) => {}
                _ => out.extend_from_slice(chunk.raw),
            },
        }
    }
    if !choice.remove.contains(Group::Previews) {
        out.extend_from_slice(rest);
    }
    Ok(out)
}

/// Markers a plain JPEG keeps: baseline and extended sequential frames, Huffman and
/// quantization tables, the restart interval and the scan.
const PLAIN_MARKERS: [u8; 6] = [0xC0, 0xC1, 0xC4, 0xDB, 0xDD, 0xDA];

/// Why a JPEG cannot be written plain without decoding it.
fn plain_refusal(marker: u8, payload: &[u8]) -> Option<&'static str> {
    match marker {
        0xC2 => Some(
            "This JPEG is progressive. A plain JPEG needs one sequential scan, which only \
             re-encoding gives: save a copy as JPEG first.",
        ),
        0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCC | 0xCD..=0xCF => Some(
            "A plain JPEG is baseline coded; this one is lossless, hierarchical or arithmetic.",
        ),
        0xC0 | 0xC1 if payload.first() != Some(&8) => {
            Some("A plain JPEG has 8-bit samples; this one has another precision.")
        }
        0xC0 | 0xC1 if !matches!(payload.get(5), Some(1 | 3)) => Some(
            "A plain JPEG has one or three colour components; this one has a different number.",
        ),
        0xDC => {
            Some("This JPEG states its height after the scan (DNL), which a plain JPEG does not.")
        }
        // Adobe's transform byte: 0 stores RGB or CMYK, 2 YCCK; dropping the header would change
        // the colours.
        0xEE if payload.starts_with(b"Adobe") && payload.get(11).is_some_and(|t| *t != 1) => {
            Some("This JPEG stores RGB or CMYK colours that only its Adobe header explains.")
        }
        _ => None,
    }
}

/// The plainest JPEG StegoCode takes, written without decoding: the start and end markers, a
/// JFIF header without a thumbnail, the quantization and Huffman tables, the restart interval,
/// one 8-bit baseline or extended frame of one or three components and its one scan; nothing
/// after the end. Everything else goes, the orientation and the colour profile too. Refused:
/// progressive or other codings, another precision or number of components, a height stated
/// after the scan, colours that only an Adobe header explains, and a file that does not hold
/// exactly one frame, one scan and its tables.
pub fn plain(bytes: &[u8]) -> Result<Vec<u8>, String> {
    if !container::is_jpeg(bytes) {
        return Err("Only a JPEG becomes a plain JPEG for StegoCode.".into());
    }
    let mut out = Vec::with_capacity(bytes.len());
    out.extend_from_slice(&[0xFF, 0xD8]);
    let (mut frames, mut scans, mut quantization, mut huffman) = (0, 0, false, false);
    for part in container::jpeg_parts(bytes)? {
        match part {
            Part::Segment {
                marker,
                payload,
                raw,
            } => {
                if let Some(reason) = plain_refusal(marker, payload) {
                    return Err(reason.into());
                }
                if jpeg_kind(marker, payload) == Kind::Jfif {
                    out.extend(bare_jfif(payload)?);
                } else if PLAIN_MARKERS.contains(&marker) {
                    frames += usize::from(matches!(marker, 0xC0 | 0xC1));
                    scans += usize::from(marker == 0xDA);
                    quantization |= marker == 0xDB;
                    huffman |= marker == 0xC4;
                    if scans > 1 {
                        return Err("This JPEG has several scans; a plain JPEG has one.".into());
                    }
                    out.extend_from_slice(raw);
                }
            }
            Part::Scan(raw) | Part::End(raw) => out.extend_from_slice(raw),
            Part::Standalone(_) | Part::Trailer(_) => {}
        }
    }
    if frames != 1 || scans != 1 || !quantization || !huffman {
        return Err("This JPEG lacks one frame, one scan or its tables.".into());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::exif::tests::{Value, short, text, tiff};
    use image::{DynamicImage, ImageFormat, Rgb, RgbImage};
    use std::io::Cursor;

    fn encoded(format: ImageFormat) -> Vec<u8> {
        let image = DynamicImage::ImageRgb8(RgbImage::from_fn(32, 16, |x, y| {
            Rgb([(x * 8) as u8, (y * 16) as u8, 77])
        }));
        let mut bytes = Cursor::new(Vec::new());
        image.write_to(&mut bytes, format).unwrap();
        bytes.into_inner()
    }

    fn segment(marker: u8, payload: &[u8]) -> Vec<u8> {
        let mut out = vec![0xFF, marker];
        out.extend(((payload.len() + 2) as u16).to_be_bytes());
        out.extend(payload);
        out
    }

    /// Camera data with a maker, the orientation, a date, an author, a maker note and GPS.
    fn camera_data() -> Vec<u8> {
        tiff(&[
            vec![
                (0x010F, text("Maker")),
                (0x0112, short(6)),
                (0x013B, text("Someone")),
                (0x8769, Value::Link(1)),
                (0x8825, Value::Link(2)),
            ],
            vec![
                (0x9003, text("2026:04:10 10:30:00")),
                (0x927C, Value::Bytes(7, 8, b"MAKERNTE".to_vec())),
            ],
            vec![(1, text("N"))],
        ])
    }

    /// A JPEG with camera data, a profile, XMP, a comment and a trailer added after SOI.
    fn tagged_jpeg() -> Vec<u8> {
        let plain = encoded(ImageFormat::Jpeg);
        let mut file = plain[..2].to_vec();
        file.extend(segment(
            0xE1,
            &[b"Exif\0\0".as_slice(), &camera_data()].concat(),
        ));
        file.extend(segment(0xE1, b"http://ns.adobe.com/xap/1.0/\0<x/>"));
        file.extend(segment(0xE2, b"ICC_PROFILE\0\x01\x01profile"));
        file.extend(segment(0xFE, b"a private comment"));
        file.extend(&plain[2..]);
        file.extend(b"trailing video");
        file
    }

    fn scans(bytes: &[u8]) -> Vec<Vec<u8>> {
        container::jpeg_parts(bytes)
            .unwrap()
            .into_iter()
            .filter_map(|part| match part {
                Part::Scan(raw) => Some(raw.to_vec()),
                _ => None,
            })
            .collect()
    }

    fn groups(survey: &Survey) -> Vec<Group> {
        survey.groups.iter().map(|(group, _)| *group).collect()
    }

    fn only(groups: &[Group]) -> Choice {
        Choice {
            remove: groups.iter().copied().collect(),
            orientation: false,
        }
    }

    #[test]
    fn a_survey_lists_every_group_in_the_window_order() {
        let survey = survey(&tagged_jpeg()).unwrap();
        assert_eq!(
            groups(&survey),
            [
                Group::Location,
                Group::Camera,
                Group::Dates,
                Group::Author,
                Group::Captions,
                Group::MakerNotes,
                Group::Previews,
                Group::Xmp,
                Group::Profile,
                Group::Other,
            ]
        );
        assert_eq!(survey.orientation, Some(6));
        assert!(survey.profile);
        let comment = survey.groups.iter().find(|(g, _)| *g == Group::Captions);
        assert_eq!(
            comment.map(|(_, size)| *size),
            Some(21),
            "the comment segment's bytes"
        );
    }

    #[test]
    fn everything_goes_and_the_image_data_stays() {
        let file = tagged_jpeg();
        let cleaned = clean(&file, Choice::everything()).unwrap();
        assert_eq!(scans(&cleaned), scans(&file));
        let left = survey(&cleaned).unwrap();
        assert!(left.groups.is_empty(), "{:?}", left.groups);
        assert_eq!(left.orientation, None);
        let original = image::load_from_memory(&file).unwrap();
        assert_eq!(image::load_from_memory(&cleaned).unwrap(), original);
        let kept = clean(
            &file,
            Choice {
                remove: Group::ALL
                    .into_iter()
                    .filter(|g| *g != Group::Profile)
                    .collect(),
                orientation: true,
            },
        )
        .unwrap();
        let left = survey(&kept).unwrap();
        assert_eq!(left.orientation, Some(6));
        assert_eq!(groups(&left), [Group::Profile, Group::Other]);
        let exif = container::exif_block(&kept).and_then(exif::parse).unwrap();
        assert_eq!((exif.make, exif.gps), (None, false));
    }

    #[test]
    fn removing_the_place_keeps_the_camera_and_drops_the_maker_notes() {
        let cleaned = clean(&tagged_jpeg(), only(&[Group::Location])).unwrap();
        let left = groups(&survey(&cleaned).unwrap());
        assert!(!left.contains(&Group::Location));
        assert!(
            !left.contains(&Group::MakerNotes),
            "maker notes go whenever the block moves"
        );
        for group in [
            Group::Camera,
            Group::Dates,
            Group::Author,
            Group::Xmp,
            Group::Previews,
        ] {
            assert!(left.contains(&group), "{group:?} stays");
        }
        let exif = container::exif_block(&cleaned)
            .and_then(exif::parse)
            .unwrap();
        assert_eq!(exif.make.as_deref(), Some("Maker"));
        assert_eq!(exif.artist.as_deref(), Some("Someone"));
        assert!(!exif.gps);
    }

    #[test]
    fn a_group_outside_the_camera_data_leaves_that_block_as_it_was() {
        let file = tagged_jpeg();
        let cleaned = clean(&file, only(&[Group::Xmp, Group::Previews])).unwrap();
        assert_eq!(
            container::exif_block(&cleaned),
            container::exif_block(&file)
        );
        assert!(!cleaned.ends_with(b"trailing video"));
        let left = groups(&survey(&cleaned).unwrap());
        assert!(left.contains(&Group::MakerNotes) && !left.contains(&Group::Xmp));
    }

    #[test]
    fn png_text_and_exif_go_and_image_chunks_stay() {
        let plain = encoded(ImageFormat::Png);
        let (chunks, _) = container::png_chunks(&plain).unwrap();
        let mut file = container::PNG_SIGNATURE.to_vec();
        file.extend_from_slice(chunks[0].raw);
        file.extend(container::png_chunk(b"tEXt", b"Author\0Someone").unwrap());
        file.extend(container::png_chunk(b"eXIf", &tiff(&[vec![(0x0112, short(8))]])).unwrap());
        for chunk in &chunks[1..] {
            file.extend_from_slice(chunk.raw);
        }
        let found = survey(&file).unwrap();
        assert_eq!(found.orientation, Some(8));
        assert!(groups(&found).contains(&Group::Captions));
        let cleaned = clean(&file, Choice::everything()).unwrap();
        assert!(survey(&cleaned).unwrap().groups.is_empty());
        assert_eq!(
            image::load_from_memory(&cleaned).unwrap(),
            image::load_from_memory(&plain).unwrap()
        );
        let upright = clean(
            &file,
            Choice {
                remove: Groups::all(),
                orientation: true,
            },
        )
        .unwrap();
        assert_eq!(survey(&upright).unwrap().orientation, Some(8));
        assert!(clean(b"GIF89a", Choice::everything()).is_err());
    }

    #[test]
    fn a_plain_jpeg_keeps_only_its_image_and_a_basic_header() {
        let file = tagged_jpeg();
        let plain = plain(&file).unwrap();
        assert_eq!(scans(&plain), scans(&file));
        assert_eq!(
            image::load_from_memory(&plain).unwrap(),
            image::load_from_memory(&file).unwrap()
        );
        assert!(survey(&plain).unwrap().groups.is_empty());
        // StegoCode's own reading of the result: nothing but the plain segments, nothing after.
        #[cfg(feature = "stegocode")]
        {
            let inspection = stego_core::inspect(&plain);
            assert_eq!(inspection.trailing_bytes, 0);
            let names: Vec<&str> = inspection.segments.iter().map(|s| s.name).collect();
            let plain_names = ["SOI", "APP0", "DQT", "SOF0", "DHT", "SOS", "EOI"];
            assert!(
                names.iter().all(|name| plain_names.contains(name)),
                "{names:?}"
            );
        }
    }

    #[test]
    fn a_progressive_or_cmyk_jpeg_is_refused_plain() {
        let file = encoded(ImageFormat::Jpeg);
        let progressive: Vec<u8> = file
            .windows(2)
            .position(|w| w == [0xFF, 0xC0])
            .map(|at| {
                let mut bytes = file.clone();
                bytes[at + 1] = 0xC2;
                bytes
            })
            .unwrap();
        assert!(plain(&progressive).unwrap_err().contains("progressive"));
        let mut adobe = file[..2].to_vec();
        adobe.extend(segment(0xEE, b"Adobe\0\x64\0\0\0\0\0"));
        adobe.extend(&file[2..]);
        assert!(plain(&adobe).unwrap_err().contains("Adobe"));
        assert!(plain(b"\x89PNG").is_err());
    }

    fn jpeg_with(segments: &[Vec<u8>]) -> Vec<u8> {
        let plain = encoded(ImageFormat::Jpeg);
        let mut file = plain[..2].to_vec();
        for segment in segments {
            file.extend(segment);
        }
        file.extend(&plain[2..]);
        file
    }

    #[test]
    fn camera_data_read_only_in_part_goes_whole_with_any_of_its_groups() {
        let cut = &camera_data()[..30];
        let file = jpeg_with(&[segment(0xE1, &[b"Exif\0\0".as_slice(), cut].concat())]);
        let found = survey(&file).unwrap();
        assert!(found.whole);
        assert!(
            found
                .note(Group::Other)
                .is_some_and(|n| n.contains("whole"))
        );
        let cleaned = clean(&file, only(&[Group::Location])).unwrap();
        assert_eq!(
            container::exif_block(&cleaned),
            None,
            "the block goes, place and all"
        );
        let kept = clean(&file, only(&[Group::Profile])).unwrap();
        assert_eq!(
            container::exif_block(&kept),
            Some(cut),
            "untouched when none of it goes"
        );
    }

    #[test]
    fn a_place_repeated_in_xmp_or_iptc_is_pointed_out() {
        let found = survey(&tagged_jpeg()).unwrap();
        assert!(
            found
                .note(Group::Location)
                .is_some_and(|n| n.contains("XMP"))
        );
        let gps = tiff(&[vec![(0x8825, Value::Link(1))], vec![(1, text("N"))]]);
        let alone = jpeg_with(&[segment(0xE1, &[b"Exif\0\0".as_slice(), &gps].concat())]);
        assert_eq!(survey(&alone).unwrap().note(Group::Location), None);
    }

    #[test]
    fn a_jfif_extension_thumbnail_counts_as_a_preview() {
        let file = jpeg_with(&[segment(0xE0, b"JFXX\0\x10thumbnail")]);
        assert_eq!(groups(&survey(&file).unwrap()), [Group::Previews]);
        let cleaned = clean(&file, only(&[Group::Previews])).unwrap();
        assert!(survey(&cleaned).unwrap().groups.is_empty());
    }

    #[test]
    fn png_text_chunks_count_by_their_keyword() {
        let plain = encoded(ImageFormat::Png);
        let (chunks, _) = container::png_chunks(&plain).unwrap();
        let mut file = container::PNG_SIGNATURE.to_vec();
        file.extend_from_slice(chunks[0].raw);
        file.extend(container::png_chunk(b"iTXt", b"XML:com.adobe.xmp\0\0\0\0\0<x/>").unwrap());
        file.extend(container::png_chunk(b"zTXt", b"Raw profile type exif\0\0data").unwrap());
        file.extend(container::png_chunk(b"tEXt", b"Creation Time\x002026").unwrap());
        for chunk in &chunks[1..] {
            file.extend_from_slice(chunk.raw);
        }
        let found = survey(&file).unwrap();
        assert_eq!(groups(&found), [Group::Dates, Group::Xmp, Group::Other]);
        assert!(
            found.whole,
            "a raw profile is camera data that cannot be read tag by tag"
        );
        let cleaned = clean(&file, only(&[Group::Location])).unwrap();
        let left = groups(&survey(&cleaned).unwrap());
        assert_eq!(
            left,
            [Group::Dates, Group::Xmp],
            "the raw profile goes with the place"
        );
    }

    #[test]
    fn a_plain_jpeg_needs_eight_bits_one_frame_one_scan_and_no_dnl() {
        let file = encoded(ImageFormat::Jpeg);
        let frame = file.windows(2).position(|w| w == [0xFF, 0xC0]).unwrap();
        let mut twelve_bit = file.clone();
        twelve_bit[frame + 1] = 0xC1;
        twelve_bit[frame + 4] = 12;
        assert!(plain(&twelve_bit).unwrap_err().contains("8-bit"));
        let mut dnl = file.clone();
        let end = dnl.len() - 2;
        dnl.splice(end..end, [0xFF, 0xDC, 0, 4, 0, 16]);
        assert!(plain(&dnl).is_err());
        let scan = file.windows(2).position(|w| w == [0xFF, 0xDA]).unwrap();
        let mut no_scan = file[..scan].to_vec();
        no_scan.extend([0xFF, 0xD9]);
        assert!(plain(&no_scan).unwrap_err().contains("one scan"));
    }

    #[test]
    fn an_unreadable_block_keeps_only_the_orientation_when_asked() {
        // IFD0 reads, with the orientation, but its GPS pointer leads outside the block.
        let mut block = tiff(&[vec![(0x0112, short(6)), (0x8825, Value::Link(0))]]);
        let pointer = block.len() - 8;
        block[pointer..pointer + 4].copy_from_slice(&0x7FFF_0000_u32.to_be_bytes());
        let file = jpeg_with(&[segment(0xE1, &[b"Exif\0\0".as_slice(), &block].concat())]);
        assert!(survey(&file).unwrap().whole);
        let upright = clean(
            &file,
            Choice {
                remove: Groups::all(),
                orientation: true,
            },
        )
        .unwrap();
        let left = container::exif_block(&upright).expect("an orientation block");
        assert_eq!(exif::tags(left), [(Dir::Main, ORIENTATION)]);
        let gone = clean(&file, Choice::everything()).unwrap();
        assert_eq!(container::exif_block(&gone), None);
    }

    #[test]
    fn a_gps_value_written_as_png_text_counts_as_the_place() {
        let plain = encoded(ImageFormat::Png);
        let (chunks, _) = container::png_chunks(&plain).unwrap();
        let mut file = container::PNG_SIGNATURE.to_vec();
        file.extend_from_slice(chunks[0].raw);
        file.extend(container::png_chunk(b"tEXt", b"exif:GPSLatitude\x0048/1").unwrap());
        for chunk in &chunks[1..] {
            file.extend_from_slice(chunk.raw);
        }
        assert_eq!(groups(&survey(&file).unwrap()), [Group::Location]);
        assert!(
            survey(&clean(&file, only(&[Group::Location])).unwrap())
                .unwrap()
                .groups
                .is_empty()
        );
    }
}
