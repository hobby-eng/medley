//! NRRD volumes: a text header, `.nrrd` with the values after it or `.nhdr` naming the file that
//! holds them beside it; raw or gzipped values.
use super::volume::{Packing, Volume, Voxel};
use std::path::Path;

/// The most of a file read for its header.
const HEADER: u64 = 64 * 1024;

/// The header of the volume at `path`.
pub fn read(path: &Path) -> Result<Volume, String> {
    let start = crate::files::read_head(path, HEADER)?;
    parse(&start, path)
}

/// The value of a type NRRD names.
fn voxel(name: &str) -> Option<Voxel> {
    Some(match name {
        "signed char" | "int8" | "int8_t" => Voxel::I8,
        "uchar" | "unsigned char" | "uint8" | "uint8_t" => Voxel::U8,
        "short" | "short int" | "signed short" | "signed short int" | "int16" | "int16_t" => {
            Voxel::I16
        }
        "ushort" | "unsigned short" | "unsigned short int" | "uint16" | "uint16_t" => Voxel::U16,
        "int" | "signed int" | "int32" | "int32_t" => Voxel::I32,
        "uint" | "unsigned int" | "uint32" | "uint32_t" => Voxel::U32,
        "longlong"
        | "long long"
        | "long long int"
        | "signed long long"
        | "signed long long int"
        | "int64"
        | "int64_t" => Voxel::I64,
        "ulonglong" | "unsigned long long" | "unsigned long long int" | "uint64" | "uint64_t" => {
            Voxel::U64
        }
        "float" => Voxel::F32,
        "double" => Voxel::F64,
        _ => return None,
    })
}

/// The volume an NRRD header at the start of `bytes` describes; `path` is the header's file.
fn parse(bytes: &[u8], path: &Path) -> Result<Volume, String> {
    if !bytes.starts_with(b"NRRD000") {
        return Err("This is not an NRRD file.".into());
    }
    // The header ends at its first empty line; the values may follow it.
    // Whichever comes first, as either may also stand in the values after it.
    let end = [
        bytes
            .windows(2)
            .position(|pair| pair == b"\n\n")
            .map(|at| at + 2),
        bytes
            .windows(4)
            .position(|w| w == b"\r\n\r\n")
            .map(|at| at + 4),
    ]
    .into_iter()
    .flatten()
    .min();
    let text = String::from_utf8_lossy(&bytes[..end.unwrap_or(bytes.len())]);
    let mut fields = std::collections::HashMap::new();
    for line in text.lines().skip(1) {
        let line = line.trim_end_matches('\r');
        if line.starts_with('#') {
            continue;
        }
        // `key:=value` pairs are the file's own notes, not fields.
        if let Some((key, value)) = line.split_once(": ")
            && !key.ends_with(':')
            && !key.contains(":=")
        {
            fields.insert(key.trim().to_ascii_lowercase(), value.trim().to_owned());
        }
    }
    let field = |key: &str| fields.get(key).map(String::as_str);
    let mut voxel = field("type")
        .map(str::to_ascii_lowercase)
        .as_deref()
        .and_then(voxel)
        .ok_or("NRRD values of that type are not shown.")?;
    let sizes: Vec<usize> = field("sizes")
        .ok_or("The NRRD header gives no sizes.")?
        .split_whitespace()
        .map(str::parse)
        .collect::<Result<_, _>>()
        .map_err(|_| "The NRRD header's sizes are not numbers.".to_owned())?;
    let dimension: usize = field("dimension")
        .and_then(|n| n.parse().ok())
        .ok_or("The NRRD header gives no dimension.")?;
    if sizes.len() != dimension || !(2..=4).contains(&dimension) {
        return Err("NRRD volumes of that dimension are not shown.".into());
    }
    // Colour of three bytes along the first axis.
    let mut axes = sizes.as_slice();
    // The first axis may hold the parts of one value, colour or a vector: only RGB of bytes is
    // shown; the others would show as slices a few values wide.
    let first = field("kinds")
        .and_then(|kinds| kinds.split_whitespace().next())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    match first.as_str() {
        "rgb-color" | "3-color" if voxel == Voxel::U8 && axes[0] == 3 => {
            voxel = Voxel::Rgb;
            axes = &axes[1..];
        }
        "" | "domain" | "space" | "time" | "none" | "???" | "scalar" | "stub" | "list" => {}
        _ => return Err("NRRD values of many parts are not shown.".into()),
    }
    let mut size = [1usize; 4];
    if axes.len() < 2 {
        return Err("NRRD volumes of that dimension are not shown.".into());
    }
    size[..axes.len()].copy_from_slice(axes);
    let packing = match field("encoding").map(str::to_ascii_lowercase).as_deref() {
        Some("raw") => Packing::Raw,
        Some("gzip" | "gz") => Packing::Gzip,
        _ => return Err("NRRD values kept as text or with that compression are not shown.".into()),
    };
    let big_endian = match field("endian") {
        Some("big") => true,
        Some("little") => false,
        None if voxel.size() == 1 || voxel == Voxel::Rgb => false,
        _ => return Err("The NRRD header does not say the byte order.".into()),
    };
    if field("line skip").is_some_and(|n| n != "0") {
        return Err("NRRD files that skip lines are not read.".into());
    }
    let skip: u64 = match field("byte skip") {
        None | Some("0") => 0,
        Some(n) if packing == Packing::Raw => n
            .parse()
            .map_err(|_| "NRRD files that skip to the end are not read.".to_owned())?,
        Some(_) => return Err("Gzipped NRRD files that skip bytes are not read.".into()),
    };
    let (data, offset) = match field("data file").or_else(|| field("datafile")) {
        Some(name) => {
            if name.split_whitespace().count() != 1 {
                return Err("NRRD files kept in many pieces are not read.".into());
            }
            (super::volume::beside(path, name)?, skip)
        }
        None => {
            let end = end.ok_or("The NRRD header has no end.")?;
            let offset = (end as u64)
                .checked_add(skip)
                .ok_or("The NRRD header skips past any file.")?;
            (path.to_path_buf(), offset)
        }
    };
    Ok(Volume {
        size,
        voxel,
        big_endian,
        slope: 1.0,
        intercept: 0.0,
        window: None,
        data,
        offset,
        inner: 0,
        packing,
        upward: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_nrrd_header_is_read() {
        let attached = b"NRRD0004\n# a note\ntype: short\ndimension: 3\nsizes: 4 3 2\n\
            endian: big\nencoding: gzip\nspace: left-posterior-superior\nmy note:=x\n\nDATA";
        let volume = parse(attached, Path::new("/s/a.nrrd")).unwrap();
        assert_eq!(volume.size, [4, 3, 2, 1]);
        assert_eq!(volume.voxel, Voxel::I16);
        assert!(volume.big_endian);
        assert_eq!(volume.packing, Packing::Gzip);
        assert_eq!(volume.data, Path::new("/s/a.nrrd"));
        assert_eq!(volume.offset, attached.len() as u64 - 4);
        let detached = b"NRRD0004\ntype: uchar\ndimension: 4\nsizes: 3 5 4 2\nkinds: RGB-color \
            domain domain domain\nencoding: raw\nbyte skip: 10\ndata file: a.raw\n";
        let volume = parse(detached, Path::new("/s/a.nhdr")).unwrap();
        assert_eq!(volume.voxel, Voxel::Rgb);
        assert_eq!(volume.size, [5, 4, 2, 1]);
        assert_eq!(volume.data, Path::new("/s/a.raw"));
        assert_eq!(volume.offset, 10);
        for refused in [
            &b"NRRD0004\ntype: short\ndimension: 3\nsizes: 4 3 2\nencoding: raw\n\n"[..],
            b"NRRD0004\ntype: block\ndimension: 2\nsizes: 4 3\nencoding: raw\n\n",
            b"NRRD0004\ntype: uchar\ndimension: 2\nsizes: 4 3\nencoding: ascii\n\n",
            b"NRRD0004\ntype: uchar\ndimension: 2\nsizes: 4 3\nencoding: raw\ndata file: ../x\n",
            b"NRRD0004\ntype: uchar\ndimension: 3\nsizes: 4 3\nencoding: raw\n\n",
            b"NRRD0004\ntype: float\ndimension: 3\nsizes: 3 4 3\nkinds: RGB-color domain \
              domain\nendian: little\nencoding: raw\n\n",
            b"NRRD0004\ntype: uchar\ndimension: 3\nsizes: 4 4 3\nkinds: RGBA-color domain \
              domain\nencoding: raw\n\n",
            b"NRRD0004\ntype: uchar\ndimension: 2\nsizes: 4 3\nencoding: raw\n\
              byte skip: 18446744073709551615\n\n",
            b"not nrrd",
        ] {
            assert!(parse(refused, Path::new("/s/a.nrrd")).is_err());
        }
    }
}
