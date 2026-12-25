//! NRRD volumes: a text header, `.nrrd` with the values after it or `.nhdr` naming the file that
//! holds them beside it; raw or gzipped values.
use super::axes::{Axes, Direction, unit};
use super::scale::{Scale, Source, millimetres_in};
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

/// The names a field lists, such as `"mm" "mm" "s"`, in quotes or apart by spaces.
fn names(text: Option<&str>) -> Vec<&str> {
    let text = text.unwrap_or_default();
    if text.contains('"') {
        text.split('"').skip(1).step_by(2).map(str::trim).collect()
    } else {
        text.split_whitespace().collect()
    }
}

/// The millimetres in an axis's unit and whether the file names it: a size of no named unit is
/// taken as millimetres, and one of a unit that is no length, or not known, as nothing.
fn millimetres(name: Option<&&str>) -> Option<(f64, bool)> {
    match name.copied().unwrap_or_default() {
        "" | "???" | "none" => Some((1.0, false)),
        name => millimetres_in(name).map(|by| (by, true)),
    }
}

/// The vectors of the directions in space, one text for each axis.
fn vectors(text: &str) -> Vec<String> {
    text.replace(") (", ")\n(")
        .replace("none", "\nnone\n")
        .lines()
        .map(|vector| vector.trim().to_owned())
        .filter(|vector| !vector.is_empty())
        .collect()
}

/// The numbers of a vector, `None` for an axis that has none.
fn numbers(vector: &str) -> Option<Vec<f64>> {
    vector
        .strip_prefix('(')?
        .strip_suffix(')')?
        .split(',')
        .map(|n| n.trim().parse().ok())
        .collect()
}

/// How the three axes from `first` lie in the body: by their directions in the space the file
/// names, else their sizes alone.
fn axes<'a>(field: impl Fn(&str) -> Option<&'a str> + Copy, first: usize) -> Axes {
    let sizes = sizes(field);
    let size = |axis: usize| Some(sizes.as_ref()?.get(first + axis).copied()??.0);
    let steps = [0, 1, 2].map(|axis| size(axis).unwrap_or_default());
    // What the space counts towards, turned to the left, the back and the head.
    let signs = match field("space")
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "right-anterior-superior" | "ras" => Some([-1.0, -1.0, 1.0]),
        "left-anterior-superior" | "las" => Some([1.0, -1.0, 1.0]),
        "left-posterior-superior" | "lps" => Some([1.0, 1.0, 1.0]),
        _ => None,
    };
    let towards = signs.and_then(|signs| {
        let vectors = vectors(field("space directions")?);
        let way = |axis: usize| -> Option<Direction> {
            let numbers = numbers(vectors.get(first + axis)?)?;
            let three: Direction = numbers.try_into().ok()?;
            unit(std::array::from_fn(|n| three[n] * signs[n]))
        };
        Some([way(0)?, way(1)?, way(2)?])
    });
    Axes::sized(steps, towards)
}

/// The length of a step along every axis, and whether its unit is named: from the directions in
/// space or the plain spacings, in the unit named for each axis.
fn sizes<'a>(field: impl Fn(&str) -> Option<&'a str>) -> Option<Vec<Option<(f64, bool)>>> {
    // A step in time or along a list is no length, whatever its number.
    let kinds = names(field("kinds"));
    let length = |axis: usize| {
        kinds.get(axis).is_none_or(|kind| {
            matches!(
                kind.to_ascii_lowercase().as_str(),
                "domain" | "space" | "none" | "???"
            )
        })
    };
    let spaces = names(field("space units"));
    let units = names(field("units"));
    let sizes: Vec<Option<(f64, bool)>> = field("space directions")
        .map(|text| {
            vectors(text)
                .iter()
                .map(|vector| {
                    // Each number of a direction goes along one axis of the space, in its unit.
                    numbers(vector)?
                        .into_iter()
                        .enumerate()
                        .try_fold((0.0, true), |(squares, named), (axis, n)| {
                            if n == 0.0 {
                                return Some((squares, named));
                            }
                            let (by, own) = millimetres(spaces.get(axis))?;
                            Some((squares + (n * by) * (n * by), named && own))
                        })
                        .map(|(squares, named)| (squares.sqrt(), named))
                })
                .collect()
        })
        .or_else(|| {
            // A unit named for the space alone does not say what plain spacings count.
            if !spaces.is_empty() && units.is_empty() {
                return None;
            }
            Some(
                field("spacings")?
                    .split_whitespace()
                    .enumerate()
                    .map(|(axis, n)| {
                        let (by, named) = millimetres(units.get(axis))?;
                        Some((n.parse::<f64>().ok()?.abs() * by, named))
                    })
                    .collect(),
            )
        })?;
    Some(
        sizes
            .into_iter()
            .enumerate()
            .map(|(axis, size)| size.filter(|_| length(axis)))
            .collect(),
    )
}

/// The scale of the two axes from `first`.
fn scale<'a>(field: impl Fn(&str) -> Option<&'a str>, first: usize) -> Scale {
    let sizes = sizes(field);
    let size = |axis: usize| sizes.as_ref()?.get(axis).copied().flatten();
    size(first)
        .zip(size(first + 1))
        .and_then(|((x, x_named), (y, y_named))| {
            let source = if x_named && y_named {
                Source::File
            } else {
                Source::Unnamed
            };
            Scale::whole((x, y), source)
        })
        .unwrap_or_default()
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
    let mut parts = sizes.as_slice();
    // The first axis may hold the parts of one value, colour or a vector: only RGB of bytes is
    // shown; the others would show as slices a few values wide.
    let first = field("kinds")
        .and_then(|kinds| kinds.split_whitespace().next())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    match first.as_str() {
        "rgb-color" | "3-color" if voxel == Voxel::U8 && parts[0] == 3 => {
            voxel = Voxel::Rgb;
            parts = &parts[1..];
        }
        "" | "domain" | "space" | "time" | "none" | "???" | "scalar" | "stub" | "list" => {}
        _ => return Err("NRRD values of many parts are not shown.".into()),
    }
    let mut size = [1usize; 4];
    if parts.len() < 2 {
        return Err("NRRD volumes of that dimension are not shown.".into());
    }
    size[..parts.len()].copy_from_slice(parts);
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
        scale: scale(field, dimension - parts.len()),
        axes: axes(field, dimension - parts.len()),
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
        assert_eq!(volume.scale, Scale::default());
        let scale = |header: &str| {
            let text = format!(
                "NRRD0004\ntype: uchar\ndimension: 3\nsizes: 4 3 2\nencoding: raw\n{header}\n\n"
            );
            let scale = parse(text.as_bytes(), Path::new("/s/a.nrrd"))
                .unwrap()
                .scale;
            (scale.pixel, scale.source)
        };
        assert_eq!(
            scale("space: left-posterior-superior\nspace directions: (0.3,0.4,0) (0,2,0) (0,0,3)"),
            (Some((0.5, 2.0)), Source::Unnamed)
        );
        // A unit is taken as it is named, however it is written, and never as another.
        let turned = |unit: &str| {
            scale(&format!(
                "space: left-posterior-superior\nspace directions: (500,0,0) (0,500,0) (0,0,9)\n\
                 space units: \"{unit}\" \"{unit}\" \"mm\""
            ))
        };
        for micro in ["um", "micrometers", "Microns", "µm"] {
            assert_eq!(turned(micro), (Some((0.5, 0.5)), Source::File), "{micro}");
        }
        assert_eq!(turned("furlong"), (None, Source::Nowhere));
        assert_eq!(
            scale("spacings: 2 1 1\nunits: \"in\" \"MM\" \"mm\""),
            (Some((50.8, 1.0)), Source::File)
        );
        // Each axis in its own unit, and a step in time is no length; nor is a spacing beside
        // units of the space alone.
        for time in [
            "spacings: 325 325 1000\nspace units: \"nm\" \"nm\" \"nm\"",
            "spacings: 2.5 1 1\nunits: \"s\" \"mm\" \"mm\"",
            "spacings: 2.5 1 1\nkinds: time domain domain",
        ] {
            assert_eq!(scale(time), (None, Source::Nowhere), "{time}");
        }
        assert_eq!(
            scale("spacings: 0.5 0.25 nan"),
            (Some((0.5, 0.25)), Source::Unnamed)
        );
        assert_eq!(
            scale("spacings: 5 2 1\nunits: \"um\" \"um\" \"s\""),
            (Some((0.005, 0.002)), Source::File)
        );
        assert_eq!(
            scale("space directions: none (0,2,0) (0,0,3)"),
            (None, Source::Nowhere)
        );
        assert_eq!(scale("spacings: x y"), (None, Source::Nowhere));
        let axes = |header: &str| {
            let text = format!(
                "NRRD0004\ntype: uchar\ndimension: 3\nsizes: 4 3 2\nencoding: raw\n{header}\n\n"
            );
            parse(text.as_bytes(), Path::new("/s/a.nrrd")).unwrap().axes
        };
        let ways = "space directions: (0.5,0,0) (0,0.5,0) (0,0,3)";
        let left = axes(&format!("space: left-posterior-superior\n{ways}"));
        assert_eq!(left.steps, [0.5, 0.5, 3.0]);
        assert_eq!(left.laid(false), [(0, false), (1, false), (2, false)]);
        let right = axes(&format!("space: RAS\n{ways}"));
        assert_eq!(right.laid(false), [(0, true), (1, true), (2, false)]);
        // A space of no known meaning keeps the sizes and says nothing of the body.
        let scanner = axes(&format!("space: scanner-xyz\n{ways}"));
        assert_eq!((scanner.steps, scanner.towards), ([0.5, 0.5, 3.0], None));
        assert_eq!(axes("spacings: 1 2 3").steps, [1.0, 2.0, 3.0]);
        assert_eq!(axes("spacings: 1 2 nan"), Axes::default());
        let detached = b"NRRD0004\ntype: uchar\ndimension: 4\nsizes: 3 5 4 2\nkinds: RGB-color \
            domain domain domain\nspace directions: none (2,0,0) (0,3,0) (0,0,4)\n\
            space units: \"cm\" \"cm\" \"cm\"\nencoding: raw\nbyte skip: 10\ndata file: a.raw\n";
        let volume = parse(detached, Path::new("/s/a.nhdr")).unwrap();
        assert_eq!(volume.voxel, Voxel::Rgb);
        assert_eq!(volume.size, [5, 4, 2, 1]);
        assert_eq!(volume.data, Path::new("/s/a.raw"));
        assert_eq!(volume.offset, 10);
        assert_eq!(volume.scale.pixel, Some((20.0, 30.0)));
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
