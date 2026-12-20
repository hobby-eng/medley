//! HEIF pictures, as phones take them (HEIC), and AVIF, decoded by FFmpeg where it is installed
//! (`platform::video::still`); Medley reads their boxes itself for what FFmpeg leaves out: the
//! main picture's size, the turns and mirroring that make a picture of tiles upright, and the
//! camera's EXIF block, wherever the file keeps it.
use super::{exif, picture::Facts};
use std::path::Path;

/// File name extensions of HEIF and AVIF pictures, in lowercase.
pub const HEIF_EXTENSIONS: &[&str] = &["heic", "heif", "hif"];
pub const AVIF_EXTENSIONS: &[&str] = &["avif"];

/// How much of a file is read for its boxes, which come first.
const HEAD: u64 = 256 * 1024;
/// The largest EXIF block read.
const MOST_EXIF: u64 = 1024 * 1024;

/// Whether the path names a HEIF or AVIF picture.
pub fn is_heif(path: &Path) -> bool {
    crate::files::extension_of(path).is_some_and(|extension| {
        HEIF_EXTENSIONS.contains(&extension.as_str())
            || AVIF_EXTENSIONS.contains(&extension.as_str())
    })
}

/// A turn or a mirroring of the main picture; the turn comes first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Transform {
    /// Quarter turns anticlockwise, 1 to 3.
    Turn(u8),
    /// As the file's `imir` axis says: 0 (`false`) swaps top and bottom, 1 (`true`) left and
    /// right, as FFmpeg and libavif read it.
    Mirror(bool),
}

/// What the file's boxes say of its main picture.
#[derive(Debug, Default, PartialEq, Eq)]
struct Primary {
    /// Its width and height before any turn.
    size: Option<(u32, u32)>,
    /// Its turn, then its mirroring.
    transforms: Vec<Transform>,
    /// Where the EXIF item lies: from the file's start, or inside the `idat` box.
    exif: Option<Place>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    File(u64, u64),
    Inside(usize, usize),
}

/// The facts of the picture at `path`, read from its boxes.
pub fn facts(path: &Path) -> Facts {
    let Ok(head) = crate::files::read_head(path, HEAD) else {
        return Facts::default();
    };
    let Some(primary) = primary(&head) else {
        return Facts::default();
    };
    let turned = primary
        .transforms
        .iter()
        .filter(|transform| matches!(transform, Transform::Turn(1 | 3)))
        .count()
        % 2
        == 1;
    let block = match primary.exif {
        Some(Place::File(offset, length)) => {
            crate::files::read_range(path, offset, length.min(MOST_EXIF)).ok()
        }
        Some(Place::Inside(start, length)) => start
            .checked_add(length)
            .and_then(|end| head.get(start..end))
            .map(<[u8]>::to_vec),
        None => None,
    };
    // The picture's own turns make it upright; the EXIF orientation, which HEIF readers pass
    // over, would turn it again.
    let exif = block.as_deref().and_then(exif_item).map(|exif| exif::Exif {
        orientation: None,
        ..exif
    });
    Facts {
        exif,
        // As the picture shows, turned upright; the EXIF orientation then has nothing left to do.
        size: primary.size.map(|(width, height)| {
            if turned {
                (height, width)
            } else {
                (width, height)
            }
        }),
    }
}

/// The turns and mirroring of the main picture of the file at `path`.
pub fn transforms(path: &Path) -> Vec<Transform> {
    crate::files::read_head(path, HEAD)
        .ok()
        .and_then(|head| primary(&head))
        .map(|primary| primary.transforms)
        .unwrap_or_default()
}

/// The camera's facts an EXIF item holds: the offset to its TIFF block, then the block.
fn exif_item(item: &[u8]) -> Option<exif::Exif> {
    let offset = usize::try_from(u32::from_be_bytes(item.get(..4)?.try_into().ok()?)).ok()?;
    exif::parse(item.get(4usize.checked_add(offset)?..)?)
}

/// A reader of big-endian numbers that fails, never panics, at the end of the bytes.
struct Reader<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, length: usize) -> Option<&'a [u8]> {
        let taken = self.data.get(self.at..self.at.checked_add(length)?)?;
        self.at += length;
        Some(taken)
    }
    /// A number of `size` bytes, 0 to 8.
    fn number(&mut self, size: usize) -> Option<u64> {
        Some(
            self.take(size)?
                .iter()
                .fold(0, |n, &b| n << 8 | u64::from(b)),
        )
    }
    fn u8(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
    }
    fn u16(&mut self) -> Option<u32> {
        self.number(2).and_then(|n| u32::try_from(n).ok())
    }
    fn u32(&mut self) -> Option<u32> {
        self.number(4).and_then(|n| u32::try_from(n).ok())
    }
    /// A full box's version, its flags dropped.
    fn version(&mut self) -> Option<u8> {
        let version = self.u8()?;
        self.take(3)?;
        Some(version)
    }
}

/// The boxes in `bytes`, each its type, its contents and where they start; a box that runs
/// past the bytes ends the list.
fn boxes(bytes: &[u8]) -> Vec<([u8; 4], &[u8], usize)> {
    let mut found = Vec::new();
    let mut at = 0_usize;
    while let Some(header) = bytes.get(at..at + 8) {
        let kind: [u8; 4] = [header[4], header[5], header[6], header[7]];
        let (start, end) = match u32::from_be_bytes([header[0], header[1], header[2], header[3]]) {
            0 => (at + 8, bytes.len()),
            1 => {
                let Some(large) = bytes.get(at + 8..at + 16) else {
                    break;
                };
                let size = u64::from_be_bytes(large.try_into().unwrap_or_default());
                let Some(end) = usize::try_from(size)
                    .ok()
                    .and_then(|size| at.checked_add(size))
                else {
                    break;
                };
                (at + 16, end)
            }
            size => (at + 8, at + size as usize),
        };
        let Some(contents) = bytes.get(start..end) else {
            break;
        };
        found.push((kind, contents, start));
        if end <= at {
            break;
        }
        at = end;
    }
    found
}

/// The main picture's facts from the `meta` box at the file's start.
fn primary(head: &[u8]) -> Option<Primary> {
    let (_, meta, meta_start) = boxes(head).into_iter().find(|(kind, ..)| kind == b"meta")?;
    // `meta` is a full box: its children follow its version and flags.
    let children = boxes(meta.get(4..)?);
    let child = |name: &[u8; 4]| children.iter().find(|(kind, ..)| kind == name);
    let main = {
        let (_, pitm, _) = child(b"pitm")?;
        let mut pitm = Reader { data: pitm, at: 0 };
        if pitm.version()? == 0 {
            pitm.u16()?
        } else {
            pitm.u32()?
        }
    };
    let mut found = Primary::default();
    let (mut turn, mut mirror) = (None, None);
    if let Some((_, iprp, _)) = child(b"iprp") {
        let properties = boxes(iprp);
        let ipco = properties
            .iter()
            .find(|(kind, ..)| kind == b"ipco")
            .map(|(_, contents, _)| boxes(contents))
            .unwrap_or_default();
        if let Some((_, ipma, _)) = properties.iter().find(|(kind, ..)| kind == b"ipma") {
            for index in associations(ipma, main).unwrap_or_default() {
                let Some((kind, property, _)) = index.checked_sub(1).and_then(|at| ipco.get(at))
                else {
                    continue;
                };
                let mut property = Reader {
                    data: property,
                    at: 0,
                };
                match kind {
                    b"ispe" => {
                        property.version();
                        found.size = property.u32().zip(property.u32());
                    }
                    b"irot" => {
                        turn =
                            Some(property.u8().unwrap_or(0) & 3).filter(|&quarters| quarters > 0);
                    }
                    b"imir" => mirror = Some(property.u8().unwrap_or(0) & 1 == 1),
                    _ => {}
                }
            }
        }
    }
    // The turn, then the mirroring, as HEIF sets them and FFmpeg follows, whatever the order the
    // file lists them in.
    found.transforms = turn
        .map(Transform::Turn)
        .into_iter()
        .chain(mirror.map(Transform::Mirror))
        .collect();
    // The EXIF item: its number from `iinf`, where it lies from `iloc`.
    let exif = child(b"iinf").and_then(|(_, iinf, _)| exif_number(iinf));
    let idat = child(b"idat").map(|(_, _, start)| meta_start + 4 + start);
    found.exif = exif.and_then(|number| {
        let (_, iloc, _) = child(b"iloc")?;
        place(iloc, number, idat)
    });
    Some(found)
}

/// The property numbers, from 1, that `ipma` gives `item`, in their order.
fn associations(ipma: &[u8], item: u32) -> Option<Vec<usize>> {
    let mut ipma = Reader { data: ipma, at: 0 };
    let version = ipma.u8()?;
    let flags = ipma.number(3)?;
    let entries = ipma.u32()?;
    for _ in 0..entries {
        let id = if version < 1 {
            ipma.u16()?
        } else {
            ipma.u32()?
        };
        let count = ipma.u8()?;
        let mut indices = Vec::with_capacity(usize::from(count));
        for _ in 0..count {
            let index = if flags & 1 == 1 {
                ipma.u16()? & 0x7FFF
            } else {
                u32::from(ipma.u8()? & 0x7F)
            };
            indices.push(usize::try_from(index).ok()?);
        }
        if id == item {
            return Some(indices);
        }
    }
    None
}

/// The number of the file's first EXIF item, from `iinf`.
fn exif_number(iinf: &[u8]) -> Option<u32> {
    let mut reader = Reader { data: iinf, at: 0 };
    let version = reader.version()?;
    let _count = if version == 0 {
        reader.u16()?
    } else {
        reader.u32()?
    };
    boxes(iinf.get(reader.at..)?)
        .into_iter()
        .filter(|(kind, ..)| kind == b"infe")
        .find_map(|(_, infe, _)| {
            let mut infe = Reader { data: infe, at: 0 };
            let version = infe.version()?;
            if version < 2 {
                return None;
            }
            let id = if version == 2 {
                infe.u16()?
            } else {
                infe.u32()?
            };
            infe.take(2)?;
            (infe.take(4)? == b"Exif").then_some(id)
        })
}

/// Where `iloc` says item `item` lies: its first extent, from the file's start or, built from
/// `idat`, inside it.
fn place(iloc: &[u8], item: u32, idat: Option<usize>) -> Option<Place> {
    let mut iloc = Reader { data: iloc, at: 0 };
    let version = iloc.version()?;
    let sizes = iloc.u8()?;
    let (offset_size, length_size) = (usize::from(sizes >> 4), usize::from(sizes & 15));
    let more = iloc.u8()?;
    let (base_size, index_size) = (
        usize::from(more >> 4),
        if version == 0 {
            0
        } else {
            usize::from(more & 15)
        },
    );
    let count = if version < 2 {
        iloc.u16()?
    } else {
        iloc.u32()?
    };
    for _ in 0..count {
        let id = if version < 2 {
            iloc.u16()?
        } else {
            iloc.u32()?
        };
        let method = if version == 0 { 0 } else { iloc.u16()? & 15 };
        iloc.take(2)?;
        let base = iloc.number(base_size)?;
        let extents = iloc.u16()?;
        let mut first = None;
        for _ in 0..extents {
            iloc.take(index_size)?;
            let offset = iloc.number(offset_size)?;
            let length = iloc.number(length_size)?;
            first.get_or_insert((base.checked_add(offset)?, length));
        }
        if id != item {
            continue;
        }
        let (offset, length) = first?;
        return match method {
            0 => Some(Place::File(offset, length)),
            1 => Some(Place::Inside(
                idat?.checked_add(usize::try_from(offset).ok()?)?,
                usize::try_from(length).ok()?,
            )),
            _ => None,
        };
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A box of `kind` holding `contents`.
    fn boxed(kind: &[u8; 4], contents: &[u8]) -> Vec<u8> {
        let mut bytes = u32::try_from(contents.len() + 8)
            .unwrap()
            .to_be_bytes()
            .to_vec();
        bytes.extend_from_slice(kind);
        bytes.extend_from_slice(contents);
        bytes
    }

    /// The start of a HEIF file whose main picture, item 1, is `width` by `height`, turned and
    /// mirrored as given, with an EXIF item 2 kept in `idat` saying `orientation`.
    fn heif(width: u32, height: u32, turn: u8, mirror: Option<u8>, orientation: u16) -> Vec<u8> {
        let pitm = boxed(b"pitm", &[0, 0, 0, 0, 0, 1]);
        let mut infe = vec![2, 0, 0, 0, 0, 2, 0, 0];
        infe.extend_from_slice(b"Exif");
        let mut iinf = vec![0, 0, 0, 0, 0, 1];
        iinf.extend(boxed(b"infe", &infe));
        let mut tiff = b"\0\0\0\x06Exif\0\0II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0".to_vec();
        tiff.extend_from_slice(&orientation.to_le_bytes());
        tiff.extend_from_slice(&[0; 6]);
        // Version 1, 4-byte offsets and lengths, item 2 built from idat.
        let mut iloc = vec![1, 0, 0, 0, 0x44, 0x00, 0, 1, 0, 2, 0, 1, 0, 0, 0, 1];
        iloc.extend_from_slice(&0_u32.to_be_bytes());
        iloc.extend_from_slice(&u32::try_from(tiff.len()).unwrap().to_be_bytes());
        let mut ispe = vec![0, 0, 0, 0];
        ispe.extend_from_slice(&width.to_be_bytes());
        ispe.extend_from_slice(&height.to_be_bytes());
        let mut ipco = boxed(b"ispe", &ispe);
        ipco.extend(boxed(b"irot", &[turn]));
        let mut indices = vec![0x81, 0x02];
        if let Some(axis) = mirror {
            ipco.extend(boxed(b"imir", &[axis]));
            indices.push(0x03);
        }
        let mut ipma = vec![
            0,
            0,
            0,
            0,
            0,
            0,
            0,
            1,
            0,
            1,
            u8::try_from(indices.len()).unwrap(),
        ];
        ipma.extend(indices);
        let mut iprp = boxed(b"ipco", &ipco);
        iprp.extend(boxed(b"ipma", &ipma));
        let mut meta = vec![0, 0, 0, 0];
        for part in [
            pitm,
            boxed(b"iinf", &iinf),
            boxed(b"iloc", &iloc),
            boxed(b"iprp", &iprp),
            boxed(b"idat", &tiff),
        ] {
            meta.extend(part);
        }
        let mut file = boxed(b"ftyp", b"heic\0\0\0\0mif1heic");
        file.extend(boxed(b"meta", &meta));
        file
    }

    #[test]
    fn the_main_picture_is_found_with_its_turns_and_its_facts() {
        let file = heif(4032, 3024, 1, Some(0), 6);
        let main = primary(&file).expect("a main picture");
        assert_eq!(main.size, Some((4032, 3024)));
        assert_eq!(
            main.transforms,
            [Transform::Turn(1), Transform::Mirror(false)]
        );
        let Some(Place::Inside(start, length)) = main.exif else {
            panic!("the EXIF item inside idat: {:?}", main.exif);
        };
        let exif = exif_item(&file[start..start + length]).expect("the EXIF block");
        assert_eq!(exif.orientation, Some(6));
        let plain = primary(&heif(640, 480, 0, None, 1)).expect("a main picture");
        assert!(plain.transforms.is_empty());
        assert_eq!(primary(b"....ftypheic"), None);
        // Cut anywhere, the boxes give no picture or a partial one, never a panic.
        for cut in 0..file.len() {
            let _ = primary(&file[..cut]);
        }
        assert!(is_heif(Path::new("/a/IMG_1.HEIC")) && is_heif(Path::new("b.avif")));
        assert!(!is_heif(Path::new("c.jpg")));
    }
}
