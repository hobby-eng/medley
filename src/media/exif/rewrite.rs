//! A new EXIF block with chosen tags left out. Only this block is written again, in the byte
//! order it had; the image data of the JPEG or PNG around it never moves. Values are copied as
//! stored and the offsets that point at them are worked out anew, so a tag whose value holds
//! offsets of its own (a maker note) must be left out whenever anything moves. A block this
//! reader cannot follow whole is not rebuilt (`readable`): the caller drops it instead.
use super::{Entry, Tiff, width};
use std::ops::Range;

/// The directories of an EXIF block.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Dir {
    /// The first directory (IFD0): the image's own tags.
    Main,
    /// The Exif directory: capture settings, dates, lens, comments, maker notes.
    Exif,
    /// The GPS directory: the place.
    Gps,
    /// The interoperability directory inside the Exif one.
    Interop,
    /// The second directory (IFD1) with its embedded JPEG preview.
    Thumbnail,
}

const EXIF_POINTER: u16 = 0x8769;
const GPS_POINTER: u16 = 0x8825;
const INTEROP_POINTER: u16 = 0xA005;
/// IFD1's offset and length of its JPEG preview.
const PREVIEW_OFFSET: u16 = 0x0201;
const PREVIEW_LENGTH: u16 = 0x0202;
/// IFD1's offsets of uncompressed strips, which this writer does not move.
const STRIP_OFFSETS: u16 = 0x0111;
/// Tags whose values hold offsets into the block that this writer does not follow: SubIFDs,
/// strip and tile offsets, DNG private data, a JPEG preview outside IFD1. A block with one is
/// not rebuilt.
const OFFSETS: [u16; 6] = [
    0x014A,
    STRIP_OFFSETS,
    0x0144,
    0xC634,
    PREVIEW_OFFSET,
    PREVIEW_LENGTH,
];
/// Bytes of one directory entry: tag, type, count and value or offset.
const ENTRY: usize = 12;
/// The TIFF type LONG, which a pointer to a directory takes.
const LONG: u16 = 4;
/// The TIFF type ASCII, of text.
const ASCII: u16 = 2;
/// What a rebuilt block may take beyond the original: new pointers and word alignment. A block
/// whose entries share values would grow past it; it is refused rather than written.
const GROWTH: usize = 1024;

/// The directories a block holds, in the order this writer puts them.
pub(super) struct Found {
    pub(super) dirs: Vec<(Dir, Vec<Entry>)>,
    /// Where IFD1's JPEG preview lies in the block, when IFD1 is one this writer can move.
    preview: Option<Range<usize>>,
    /// Every directory and entry was read: none cut off, of an unknown type, out of the block,
    /// past the entry limit, and IFD1, if there is one, movable.
    pub(super) whole: bool,
}

impl Found {
    fn entries(&self, dir: Dir) -> impl Iterator<Item = &Entry> {
        self.dirs
            .iter()
            .filter(move |(d, _)| *d == dir)
            .flat_map(|(_, entries)| entries.iter())
    }
}

/// The tags of a block, directory by directory; IFD1 counts only with a preview it can move.
pub fn tags(block: &[u8]) -> Vec<(Dir, u16)> {
    let Some(found) = Tiff::new(block).and_then(|tiff| read(&tiff)) else {
        return Vec::new();
    };
    found
        .dirs
        .iter()
        .flat_map(|(dir, entries)| entries.iter().map(move |e| (*dir, e.tag)))
        .collect()
}

/// Whether this reader follows every directory and entry of the block, so that `tags` lists all
/// it holds and `rebuild` can leave out exactly what is asked.
pub fn readable(block: &[u8]) -> bool {
    Tiff::new(block)
        .and_then(|tiff| read(&tiff))
        .is_some_and(|found| found.whole)
}

pub(super) fn read(tiff: &Tiff<'_>) -> Option<Found> {
    let first = tiff.u32(4)?;
    let (main, mut whole) = tiff.directory(first)?;
    let pointer = |entries: &[Entry], tag| {
        let entry = entries.iter().find(|e| e.tag == tag)?;
        Some(tiff.long(entry).and_then(|at| tiff.directory(at)))
    };
    // A pointer that leads outside the block leaves the block not followed whole.
    let mut follow = |found: Option<Option<(Vec<Entry>, bool)>>| match found {
        Some(Some((entries, complete))) => {
            whole &= complete;
            Some(entries)
        }
        Some(None) => {
            whole = false;
            None
        }
        None => None,
    };
    let exif = follow(pointer(&main, EXIF_POINTER));
    let interop = follow(
        exif.as_deref()
            .and_then(|entries| pointer(entries, INTEROP_POINTER)),
    );
    let gps = follow(pointer(&main, GPS_POINTER));
    // Every pointer once and in its own directory, and no offsets this writer does not follow:
    // anything else would hold data that `tags` does not list.
    let times = |entries: &[Entry], tag| entries.iter().filter(|e| e.tag == tag).count();
    let only = |entries: &[Entry], allowed: &[u16]| {
        [EXIF_POINTER, GPS_POINTER, INTEROP_POINTER]
            .into_iter()
            .all(|tag| times(entries, tag) <= usize::from(allowed.contains(&tag)))
            && !entries.iter().any(|e| OFFSETS.contains(&e.tag))
    };
    whole &= only(&main, &[EXIF_POINTER, GPS_POINTER]);
    whole &= exif
        .as_deref()
        .is_none_or(|entries| only(entries, &[INTEROP_POINTER]));
    whole &= gps.as_deref().is_none_or(|entries| only(entries, &[]));
    whole &= interop.as_deref().is_none_or(|entries| only(entries, &[]));
    // IFD1 follows the last entry of IFD0, counted as the block counts them.
    let start = usize::try_from(first).ok()?;
    let count = usize::from(tiff.u16(start)?);
    let next_field = count
        .checked_mul(ENTRY)
        .and_then(|bytes| bytes.checked_add(start + 2))?;
    let next = tiff.u32(next_field).unwrap_or(0);
    let second = (next != 0).then(|| tiff.directory(next));
    let (thumbnail, preview) = match second {
        None => (None, None),
        Some(Some((entries, complete))) => match preview(tiff, &entries) {
            Some(range) if complete && last(tiff, next, entries.len()) && ifd1(&entries) => {
                (Some(entries), Some(range))
            }
            _ => {
                whole = false;
                (None, None)
            }
        },
        Some(None) => {
            whole = false;
            (None, None)
        }
    };
    let mut dirs = vec![(Dir::Main, without_pointers(main))];
    for (dir, entries) in [
        (Dir::Exif, exif),
        (Dir::Interop, interop),
        (Dir::Gps, gps),
        (Dir::Thumbnail, thumbnail),
    ] {
        if let Some(entries) = entries {
            dirs.push((dir, without_pointers(entries)));
        }
    }
    Some(Found {
        dirs,
        preview,
        whole,
    })
}

/// Whether the directory at `at` with `count` entries links to no further directory.
fn last(tiff: &Tiff<'_>, at: u32, count: usize) -> bool {
    let field = usize::try_from(at)
        .ok()
        .and_then(|start| start.checked_add(2 + count * ENTRY));
    field.and_then(|field| tiff.u32(field)) == Some(0)
}

/// Whether IFD1 holds no pointer and no offsets but its preview's.
fn ifd1(entries: &[Entry]) -> bool {
    entries.iter().all(|e| {
        ![
            EXIF_POINTER,
            GPS_POINTER,
            INTEROP_POINTER,
            0x014A,
            0x0144,
            0xC634,
        ]
        .contains(&e.tag)
    })
}

/// The entries without the pointers to other directories, which the writer sets anew.
fn without_pointers(entries: Vec<Entry>) -> Vec<Entry> {
    entries
        .into_iter()
        .filter(|e| ![EXIF_POINTER, GPS_POINTER, INTEROP_POINTER].contains(&e.tag))
        .collect()
}

/// Where IFD1's JPEG preview lies, when IFD1 names one inside the block and has no strips.
fn preview(tiff: &Tiff<'_>, entries: &[Entry]) -> Option<Range<usize>> {
    if entries.iter().any(|e| e.tag == STRIP_OFFSETS) {
        return None;
    }
    let value = |tag| {
        entries
            .iter()
            .find(|e| e.tag == tag)
            .and_then(|e| tiff.long(e))
    };
    let start = usize::try_from(value(PREVIEW_OFFSET)?).ok()?;
    let end = start.checked_add(usize::try_from(value(PREVIEW_LENGTH)?).ok()?)?;
    (end <= tiff.data.len()).then_some(start..end)
}

/// One entry as written: copied from the block, a pointer the writer fills in, or a new value.
enum Out<'a> {
    Copy(&'a Entry),
    Pointer(u16, Dir),
    /// A new value: its tag, TIFF type, count and bytes in the block's byte order.
    New(u16, u16, u32, Vec<u8>),
}

impl Out<'_> {
    fn tag(&self) -> u16 {
        match self {
            Out::Copy(entry) => entry.tag,
            Out::Pointer(tag, _) | Out::New(tag, ..) => *tag,
        }
    }
}

/// A value `rebuild_setting` writes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    /// Text as the TIFF type ASCII, in UTF-8 as the Metadata Working Group allows, ending in
    /// NUL; an empty text removes the tag.
    Text(String),
    /// Bytes, as the type BYTE.
    Bytes(Vec<u8>),
    /// Fractions, as the type RATIONAL.
    Rationals(Vec<(u32, u32)>),
    /// Values of a TIFF type, each in big-endian order, turned for a little-endian block.
    Typed(u16, Vec<u8>),
    /// A UserComment's text, under the code ASCII when it is, else UNICODE in the block's order.
    Comment(String),
    /// The tag goes.
    Remove,
}

/// The bytes of one value of a TIFF type that turn around in the other byte order: a rational
/// is two longs.
pub(super) fn unit(kind: u16) -> usize {
    match kind {
        3 | 8 => 2,
        4 | 5 | 9 | 10 | 11 | 13 => 4,
        12 => 8,
        _ => 1,
    }
}

const BYTE: u16 = 1;
const RATIONAL: u16 = 5;

impl Value {
    /// The entry's type, count and bytes in the given byte order; `None` for no entry.
    fn entry(&self, little: bool) -> Option<(u16, u32, Vec<u8>)> {
        let u32_bytes = |v: u32| {
            if little {
                v.to_le_bytes()
            } else {
                v.to_be_bytes()
            }
        };
        match self {
            Value::Text(text) if !text.is_empty() => {
                let mut bytes = text.as_bytes().to_vec();
                bytes.push(0);
                Some((ASCII, u32::try_from(bytes.len()).ok()?, bytes))
            }
            Value::Bytes(bytes) if !bytes.is_empty() => {
                Some((BYTE, u32::try_from(bytes.len()).ok()?, bytes.clone()))
            }
            Value::Typed(kind, bytes) if !bytes.is_empty() => {
                let size = usize::try_from(width(*kind)?).ok()?;
                if bytes.len() % size != 0 {
                    return None;
                }
                let mut bytes = bytes.clone();
                if little {
                    for part in bytes.chunks_mut(unit(*kind)) {
                        part.reverse();
                    }
                }
                Some((*kind, u32::try_from(bytes.len() / size).ok()?, bytes))
            }
            Value::Comment(text) if !text.is_empty() => {
                let mut bytes = Vec::new();
                if text.is_ascii() {
                    bytes.extend_from_slice(b"ASCII\0\0\0");
                    bytes.extend_from_slice(text.as_bytes());
                } else {
                    bytes.extend_from_slice(b"UNICODE\0");
                    for unit in text.encode_utf16() {
                        bytes.extend(if little {
                            unit.to_le_bytes()
                        } else {
                            unit.to_be_bytes()
                        });
                    }
                }
                Some((7, u32::try_from(bytes.len()).ok()?, bytes))
            }
            Value::Rationals(values) if !values.is_empty() => Some((
                RATIONAL,
                u32::try_from(values.len()).ok()?,
                values
                    .iter()
                    .flat_map(|(n, d)| u32_bytes(*n).into_iter().chain(u32_bytes(*d)))
                    .collect(),
            )),
            _ => None,
        }
    }
}

/// The block with only the tags `keep` accepts, or `None` when nothing is left, the block is not
/// `readable`, or the new block would grow past the old one by more than `GROWTH`. IFD1 and its
/// preview stay together: `keep(Dir::Thumbnail, PREVIEW_OFFSET)` decides for both.
pub fn rebuild(block: &[u8], keep: impl Fn(Dir, u16) -> bool) -> Option<Vec<u8>> {
    rebuild_setting(block, keep, &[])
}

/// A block of no tags, for `rebuild_setting` when a photo has none.
pub const EMPTY: &[u8] = b"MM\0\x2A\0\0\0\x08\0\0\0\0\0\0";

/// `rebuild`, with the values of `set` written into the Main, Exif or GPS directory: each
/// replaces a tag of the same number there, and an empty value removes it. A GPS directory the
/// block lacks is made for them.
pub fn rebuild_setting(
    block: &[u8],
    keep: impl Fn(Dir, u16) -> bool,
    set: &[(Dir, u16, Value)],
) -> Option<Vec<u8>> {
    let tiff = Tiff::new(block)?;
    let found = read(&tiff).filter(|found| found.whole)?;
    let named = |dir: Dir, tag: u16| set.iter().any(|(d, t, _)| *d == dir && *t == tag);
    let kept = |dir: Dir| -> Vec<Out<'_>> {
        let mut entries: Vec<Out<'_>> = found
            .entries(dir)
            .filter(|e| keep(dir, e.tag) && !named(dir, e.tag))
            .map(Out::Copy)
            .collect();
        for (_, tag, value) in set.iter().filter(|(d, _, _)| *d == dir) {
            if let Some((kind, count, bytes)) = value.entry(tiff.little) {
                entries.push(Out::New(*tag, kind, count, bytes));
            }
        }
        entries
    };
    let mut main = kept(Dir::Main);
    let mut exif = kept(Dir::Exif);
    let interop = kept(Dir::Interop);
    let gps = kept(Dir::Gps);
    let preview = found
        .preview
        .clone()
        .filter(|_| keep(Dir::Thumbnail, PREVIEW_OFFSET));
    let thumbnail: Vec<Out<'_>> = match preview {
        Some(_) => found.entries(Dir::Thumbnail).map(Out::Copy).collect(),
        None => Vec::new(),
    };
    if !interop.is_empty() {
        exif.push(Out::Pointer(INTEROP_POINTER, Dir::Interop));
    }
    if !exif.is_empty() {
        main.push(Out::Pointer(EXIF_POINTER, Dir::Exif));
    }
    if !gps.is_empty() {
        main.push(Out::Pointer(GPS_POINTER, Dir::Gps));
    }
    if main.is_empty() && thumbnail.is_empty() {
        return None;
    }
    let plan: Vec<(Dir, Vec<Out<'_>>)> = [
        (Dir::Main, main),
        (Dir::Exif, exif),
        (Dir::Interop, interop),
        (Dir::Gps, gps),
        (Dir::Thumbnail, thumbnail),
    ]
    .into_iter()
    .filter(|(dir, entries)| *dir == Dir::Main || !entries.is_empty())
    .collect();
    // The new texts may add their own bytes, an entry each and a NUL and alignment byte.
    let added: usize = set
        .iter()
        .map(|(_, _, value)| value.entry(tiff.little).map_or(0, |(_, _, b)| b.len()) + ENTRY + 2)
        .sum();
    let limit = block.len().checked_add(GROWTH)?.checked_add(added)?;
    write(&tiff, plan, preview.map(|range| &block[range]), limit)
}

/// Writes the planned directories, each followed by its values, then the preview; `None` past
/// `limit` bytes.
fn write(
    tiff: &Tiff<'_>,
    mut plan: Vec<(Dir, Vec<Out<'_>>)>,
    preview: Option<&[u8]>,
    limit: usize,
) -> Option<Vec<u8>> {
    let mut out = Writer {
        data: Vec::new(),
        little: tiff.little,
        limit,
    };
    out.put(if tiff.little {
        b"II\x2A\0"
    } else {
        b"MM\0\x2A"
    })?;
    out.u32(8)?;
    let mut starts: Vec<(Dir, usize)> = Vec::new();
    // Where each pointer, the next-directory field of IFD0 and the preview offset are to go.
    let mut pointers: Vec<(usize, Dir)> = Vec::new();
    let mut next_field = None;
    let mut preview_field = None;
    for (dir, entries) in &mut plan {
        entries.sort_by_key(Out::tag);
        starts.push((*dir, out.data.len()));
        out.u16(u16::try_from(entries.len()).ok()?)?;
        let mut values: Vec<(usize, &[u8])> = Vec::new();
        for entry in entries.iter() {
            match entry {
                Out::Pointer(tag, target) => {
                    out.u16(*tag)?;
                    out.u16(LONG)?;
                    out.u32(1)?;
                    pointers.push((out.data.len(), *target));
                    out.u32(0)?;
                }
                Out::New(tag, kind, count, bytes) => {
                    out.u16(*tag)?;
                    out.u16(*kind)?;
                    out.u32(*count)?;
                    if bytes.len() <= 4 {
                        let mut field = [0_u8; 4];
                        field[..bytes.len()].copy_from_slice(bytes);
                        out.put(&field)?;
                    } else {
                        values.push((out.data.len(), bytes.as_slice()));
                        out.u32(0)?;
                    }
                }
                Out::Copy(e) => {
                    out.u16(e.tag)?;
                    out.u16(e.kind)?;
                    out.u32(e.count)?;
                    let length = usize::try_from(u64::from(e.count) * width(e.kind)?).ok()?;
                    let field = out.data.len();
                    if *dir == Dir::Thumbnail && e.tag == PREVIEW_OFFSET {
                        preview_field = Some(field);
                        out.u32(0)?;
                    } else if length <= 4 {
                        out.put(tiff.data.get(e.at..e.at.checked_add(4)?)?)?;
                    } else {
                        values.push((field, tiff.data.get(e.at..e.at.checked_add(length)?)?));
                        out.u32(0)?;
                    }
                }
            }
        }
        if *dir == Dir::Main {
            next_field = Some(out.data.len());
        }
        out.u32(0)?;
        for (field, value) in values {
            // TIFF values start on a word boundary.
            out.align()?;
            let at = u32::try_from(out.data.len()).ok()?;
            out.set_u32(field, at);
            out.put(value)?;
        }
        out.align()?;
    }
    let start_of = |dir: Dir| starts.iter().find(|(d, _)| *d == dir).map(|(_, at)| *at);
    for (field, target) in pointers {
        out.set_u32(field, u32::try_from(start_of(target)?).ok()?);
    }
    if let (Some(field), Some(thumbnail)) = (next_field, start_of(Dir::Thumbnail)) {
        out.set_u32(field, u32::try_from(thumbnail).ok()?);
    }
    if let (Some(field), Some(bytes)) = (preview_field, preview) {
        out.set_u32(field, u32::try_from(out.data.len()).ok()?);
        out.put(bytes)?;
    }
    Some(out.data)
}

/// A TIFF block being written in one byte order, never past `limit` bytes.
struct Writer {
    data: Vec<u8>,
    little: bool,
    limit: usize,
}

impl Writer {
    /// Appends bytes; `None` past the limit, checked before anything grows.
    fn put(&mut self, bytes: &[u8]) -> Option<()> {
        if self.data.len().checked_add(bytes.len())? > self.limit {
            return None;
        }
        self.data.extend_from_slice(bytes);
        Some(())
    }
    fn align(&mut self) -> Option<()> {
        if self.data.len() % 2 == 1 {
            self.put(&[0])
        } else {
            Some(())
        }
    }
    fn u16(&mut self, value: u16) -> Option<()> {
        let bytes = if self.little {
            value.to_le_bytes()
        } else {
            value.to_be_bytes()
        };
        self.put(&bytes)
    }
    fn u32(&mut self, value: u32) -> Option<()> {
        let bytes = self.ordered(value);
        self.put(&bytes)
    }
    fn ordered(&self, value: u32) -> [u8; 4] {
        if self.little {
            value.to_le_bytes()
        } else {
            value.to_be_bytes()
        }
    }
    /// Fills a field written before; the field lies inside what was written.
    fn set_u32(&mut self, at: usize, value: u32) {
        let bytes = self.ordered(value);
        if let Some(field) = self.data.get_mut(at..at + 4) {
            field.copy_from_slice(&bytes);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::parse;
    use super::super::tests::{Value, short, text, tiff};
    use super::*;

    /// IFD0 with make, orientation and the two pointers, an Exif directory with a date, a lens
    /// and a maker note, and a GPS directory with a latitude reference.
    fn block() -> Vec<u8> {
        tiff(&[
            vec![
                (0x010F, text("Public Camera")),
                (0x0112, short(6)),
                (0x8769, Value::Link(1)),
                (0x8825, Value::Link(2)),
            ],
            vec![
                (0x9003, text("2026:04:10 10:30:00")),
                (0xA434, text("Public Lens 50 mm")),
                (0x927C, Value::Bytes(7, 8, b"MAKERNTE".to_vec())),
            ],
            vec![(0x0001, text("N"))],
        ])
    }

    #[test]
    fn a_rebuilt_block_keeps_only_the_accepted_tags_and_reads_back() {
        let rebuilt =
            rebuild(&block(), |dir, tag| dir != Dir::Gps && tag != 0x010F).expect("tags are left");
        let facts = parse(&rebuilt).expect("the new block reads");
        assert_eq!(facts.make, None);
        assert_eq!(facts.orientation, Some(6));
        assert_eq!(facts.lens.as_deref(), Some("Public Lens 50 mm"));
        assert_eq!(facts.taken.as_deref(), Some("2026:04:10 10:30:00"));
        assert!(!facts.gps, "the GPS directory is gone");
        let left = tags(&rebuilt);
        assert!(left.contains(&(Dir::Exif, 0x927C)));
        assert!(!left.iter().any(|(dir, _)| *dir == Dir::Gps));
    }

    #[test]
    fn a_block_with_nothing_kept_gives_nothing_and_a_broken_one_too() {
        assert_eq!(rebuild(&block(), |_, _| false), None);
        assert_eq!(rebuild(b"MM\0\x2A\0\0\0\x08", |_, _| true), None);
        assert_eq!(rebuild(b"not a tiff", |_, _| true), None);
        assert!(tags(b"II").is_empty());
    }

    #[test]
    fn only_the_orientation_can_stay() {
        let rebuilt = rebuild(&block(), |dir, tag| dir == Dir::Main && tag == 0x0112)
            .expect("the orientation is left");
        assert_eq!(tags(&rebuilt), [(Dir::Main, 0x0112)]);
        assert_eq!(parse(&rebuilt).and_then(|e| e.orientation), Some(6));
    }

    #[test]
    fn a_preview_moves_with_its_directory_or_goes_with_it() {
        // IFD0 with one tag, then IFD1 pointing at a 6-byte preview after the directories.
        let mut data = b"MM\0\x2A\0\0\0\x08".to_vec();
        data.extend([0, 1, 0x01, 0x12, 0, 3, 0, 0, 0, 1, 0, 1, 0, 0]);
        data.extend(26_u32.to_be_bytes());
        // IFD1 at 26: offset and length of the preview, at 26 + 2 + 24 + 4 = 56.
        data.extend([0, 2]);
        data.extend([0x02, 0x01, 0, 4, 0, 0, 0, 1]);
        data.extend(56_u32.to_be_bytes());
        data.extend([0x02, 0x02, 0, 4, 0, 0, 0, 1]);
        data.extend(6_u32.to_be_bytes());
        data.extend([0; 4]);
        data.extend(b"\xFF\xD8PREV");
        let kept = rebuild(&data, |_, _| true).expect("everything stays");
        assert!(tags(&kept).contains(&(Dir::Thumbnail, PREVIEW_OFFSET)));
        assert!(
            kept.ends_with(b"\xFF\xD8PREV"),
            "the preview follows the directories"
        );
        let gone = rebuild(&data, |dir, _| dir != Dir::Thumbnail).expect("IFD0 stays");
        assert!(!tags(&gone).iter().any(|(dir, _)| *dir == Dir::Thumbnail));
        assert!(
            !gone.windows(6).any(|w| w == b"\xFF\xD8PREV"),
            "the preview is gone"
        );
    }

    /// A big-endian IFD0 of `entries` (tag, type, count, value field) and nothing else.
    fn directory(entries: &[(u16, u16, u32, u32)]) -> Vec<u8> {
        let mut data = b"MM\0\x2A\0\0\0\x08".to_vec();
        data.extend(u16::try_from(entries.len()).unwrap().to_be_bytes());
        for (tag, kind, count, value) in entries {
            data.extend(tag.to_be_bytes());
            data.extend(kind.to_be_bytes());
            data.extend(count.to_be_bytes());
            data.extend(value.to_be_bytes());
        }
        data.extend([0; 4]);
        data
    }

    #[test]
    fn a_block_read_only_in_part_is_never_rebuilt() {
        let cut = &block()[..20];
        assert!(!readable(cut));
        assert_eq!(rebuild(cut, |_, _| true), None);
        let unknown = directory(&[(0x010F, 99, 1, 0)]);
        assert!(!readable(&unknown), "an unknown type");
        let outside = directory(&[(0x010F, 2, 64, 0x7FFF_0000)]);
        assert!(!readable(&outside), "a value outside the block");
        let many: Vec<_> = (0..513).map(|i| (0x1000 + i, 3, 1, 0)).collect();
        assert!(
            !readable(&directory(&many)),
            "more entries than the reader takes"
        );
        assert!(readable(&block()));
    }

    #[test]
    fn entries_sharing_one_value_cannot_grow_the_block() {
        // 300 entries of 4,000 bytes each, all the same bytes: written apart they would take
        // 1.2 MB from a block of a few kilobytes.
        let mut entries: Vec<_> = (0..300).map(|i| (0x1000 + i, 1, 4000, 8)).collect();
        entries.push((0x0112, 3, 1, 0x0006_0000));
        let mut data = directory(&entries);
        data.resize(data.len() + 4000, 0xAB);
        assert!(readable(&data));
        assert_eq!(rebuild(&data, |_, tag| tag != 0x0112), None);
        let upright = rebuild(&data, |_, tag| tag == 0x0112).expect("one short value fits");
        assert_eq!(parse(&upright).and_then(|e| e.orientation), Some(6));
    }

    #[test]
    fn a_little_endian_block_stays_little_endian() {
        let mut data = b"II\x2A\0\x08\0\0\0".to_vec();
        data.extend(2_u16.to_le_bytes());
        data.extend(0x010F_u16.to_le_bytes());
        data.extend(2_u16.to_le_bytes());
        data.extend(6_u32.to_le_bytes());
        data.extend(38_u32.to_le_bytes());
        data.extend(0x0112_u16.to_le_bytes());
        data.extend(3_u16.to_le_bytes());
        data.extend(1_u32.to_le_bytes());
        data.extend([8, 0, 0, 0]);
        data.extend([0; 4]);
        data.extend(b"Maker\0");
        let rebuilt = rebuild(&data, |_, tag| tag == 0x0112).expect("the orientation stays");
        assert!(rebuilt.starts_with(b"II\x2A\0"));
        assert_eq!(parse(&rebuilt).and_then(|e| e.orientation), Some(8));
        assert_eq!(parse(&rebuilt).and_then(|e| e.make), None);
    }

    #[test]
    fn a_second_or_misplaced_pointer_leaves_the_block_unread() {
        let twice = tiff(&[
            vec![(0x8825, Value::Link(1)), (0x8825, Value::Link(2))],
            vec![],
            vec![(0x0001, text("N"))],
        ]);
        assert!(!readable(&twice), "a second GPS pointer");
        let inside = tiff(&[
            vec![(0x8769, Value::Link(1))],
            vec![(0x8825, Value::Link(2))],
            vec![(0x0001, text("N"))],
        ]);
        assert!(
            !readable(&inside),
            "a GPS pointer inside the Exif directory"
        );
        let strips = tiff(&[vec![(
            0x0111,
            Value::Bytes(4, 1, 8_u32.to_be_bytes().to_vec()),
        )]]);
        assert!(!readable(&strips), "strip offsets in IFD0");
    }
}
