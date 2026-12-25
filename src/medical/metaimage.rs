//! MetaImage volumes, as ITK writes them: a text header, `.mha` with the values after it or
//! `.mhd` naming the file that holds them beside it; raw or zlib-compressed values.
use super::axes::{Axes, unit as unit_of};
use super::scale::{Scale, Source, millimetres_in};
use super::volume::{Packing, Volume, Voxel};
use std::path::Path;

/// The most of a file read for its header.
const HEADER: u64 = 64 * 1024;

/// The header of the volume at `path`.
pub fn read(path: &Path) -> Result<Volume, String> {
    let start = crate::files::read_head(path, HEADER)?;
    let length = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    parse(&start, path, |data| {
        if data == path {
            Ok(length)
        } else {
            std::fs::metadata(data)
                .map(|meta| meta.len())
                .map_err(|e| e.to_string())
        }
    })
}

/// The value of a type MetaImage names.
fn voxel(name: &str) -> Option<Voxel> {
    Some(match name {
        "MET_UCHAR" => Voxel::U8,
        "MET_CHAR" => Voxel::I8,
        "MET_USHORT" => Voxel::U16,
        "MET_SHORT" => Voxel::I16,
        "MET_UINT" => Voxel::U32,
        "MET_INT" => Voxel::I32,
        "MET_ULONG_LONG" => Voxel::U64,
        "MET_LONG_LONG" => Voxel::I64,
        "MET_FLOAT" => Voxel::F32,
        "MET_DOUBLE" => Voxel::F64,
        _ => return None,
    })
}

/// The volume a MetaImage header at the start of `bytes` describes; `path` is the header's
/// file, and `length` gives a data file's length, for values kept at its end.
fn parse(
    bytes: &[u8],
    path: &Path,
    length: impl Fn(&Path) -> Result<u64, String>,
) -> Result<Volume, String> {
    let mut fields = std::collections::HashMap::new();
    let mut end = None;
    let mut at = 0;
    for line in bytes.split_inclusive(|&b| b == b'\n') {
        at += line.len();
        let text = String::from_utf8_lossy(line);
        let Some((key, value)) = text.split_once('=') else {
            if fields.is_empty() {
                return Err("This is not a MetaImage file.".into());
            }
            continue;
        };
        let key = key.trim().to_ascii_lowercase();
        fields.insert(key.clone(), value.trim().to_owned());
        // The data file is the header's last field; the values may follow it.
        if key == "elementdatafile" {
            end = Some(at);
            break;
        }
    }
    let end = end.ok_or("The MetaImage header names no data file.")?;
    let field = |key: &str| fields.get(key).map(String::as_str);
    if field("objecttype").is_some_and(|kind| !kind.eq_ignore_ascii_case("image")) {
        return Err("This MetaImage file holds no image.".into());
    }
    if field("binarydata").is_some_and(|binary| binary.eq_ignore_ascii_case("false")) {
        return Err("MetaImage values kept as text are not shown.".into());
    }
    let mut voxel = field("elementtype")
        .and_then(voxel)
        .ok_or("MetaImage values of that type are not shown.")?;
    match field("elementnumberofchannels").unwrap_or("1") {
        "1" => {}
        "3" if voxel == Voxel::U8 => voxel = Voxel::Rgb,
        _ => return Err("MetaImage values of that many channels are not shown.".into()),
    }
    let sizes: Vec<usize> = field("dimsize")
        .ok_or("The MetaImage header gives no size.")?
        .split_whitespace()
        .map(str::parse)
        .collect::<Result<_, _>>()
        .map_err(|_| "The MetaImage header's size is not numbers.".to_owned())?;
    let dims: usize = field("ndims")
        .and_then(|n| n.parse().ok())
        .unwrap_or(sizes.len());
    if sizes.len() != dims || !(2..=4).contains(&dims) {
        return Err("MetaImage volumes of that dimension are not shown.".into());
    }
    let mut size = [1usize; 4];
    size[..dims].copy_from_slice(&sizes);
    // The steps between the values, else the size of each, in the unit the file names, which
    // MetaIO writes as um, mm or cm and as ? where it is not known.
    let unit = match field("distanceunits").unwrap_or_default() {
        "" | "?" => Some((1.0, Source::Unnamed)),
        name => millimetres_in(name).map(|by| (by, Source::File)),
    };
    let numbers = |text: &str| -> Vec<f64> {
        text.split_whitespace()
            .map_while(|n| n.parse().ok())
            .collect()
    };
    let steps = field("elementspacing")
        .or_else(|| field("elementsize"))
        .map(numbers)
        .unwrap_or_default();
    let (by, source) = unit.unwrap_or((0.0, Source::Nowhere));
    let step = |axis: usize| steps.get(axis).map_or(0.0, |step| step.abs() * by);
    let scale = Scale::whole((step(0), step(1)), source).unwrap_or_default();
    // The way each axis goes, one row of the matrix for each, towards the left, back and head.
    let towards = ["transformmatrix", "rotation", "orientation"]
        .into_iter()
        .find_map(field)
        .map(numbers)
        .filter(|matrix| dims >= 3 && matrix.len() == dims * dims)
        .and_then(|matrix| {
            let way = |axis: usize| unit_of([0, 1, 2].map(|n| matrix[axis * dims + n]));
            Some([way(0)?, way(1)?, way(2)?])
        });
    let axes = Axes::sized([step(0), step(1), step(2)], towards);
    let yes = |key: &str| field(key).is_some_and(|value| value.eq_ignore_ascii_case("true"));
    let big_endian = yes("binarydatabyteordermsb") || yes("elementbyteordermsb");
    let packing = if yes("compresseddata") {
        Packing::Zlib
    } else {
        Packing::Raw
    };
    let name = field("elementdatafile").unwrap_or_default();
    let data = if name.eq_ignore_ascii_case("local") {
        path.to_path_buf()
    } else if name.split_whitespace().count() != 1 || name.eq_ignore_ascii_case("list") {
        return Err("MetaImage files kept in many pieces are not read.".into());
    } else {
        super::volume::beside(path, name)?
    };
    let start = if data == path { end as u64 } else { 0 };
    let offset = match field("headersize").map(str::parse::<i64>) {
        None => start,
        Some(Ok(-1)) if packing == Packing::Raw => {
            // The values fill the end of the file.
            let values = size
                .iter()
                .try_fold(voxel.size() as u64, |all, &n| all.checked_mul(n as u64))
                .ok_or("The volume is larger than Medley reads.")?;
            length(&data)?
                .checked_sub(values)
                .ok_or("The file is shorter than its values.")?
        }
        Some(Ok(skip)) => {
            start
                + u64::try_from(skip)
                    .map_err(|_| "The MetaImage header size is not read.".to_owned())?
        }
        Some(Err(_)) => return Err("The MetaImage header size is not a number.".into()),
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
        scale,
        axes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_metaimage_header_is_read() {
        let local = b"ObjectType = Image\nNDims = 3\nDimSize = 4 3 2\nElementType = MET_SHORT\n\
            BinaryDataByteOrderMSB = False\nCompressedData = True\nElementDataFile = LOCAL\nDATA";
        let volume = parse(local, Path::new("/s/a.mha"), |_| Ok(0)).unwrap();
        assert_eq!(volume.size, [4, 3, 2, 1]);
        assert_eq!(volume.voxel, Voxel::I16);
        assert!(!volume.big_endian);
        assert_eq!(volume.packing, Packing::Zlib);
        assert_eq!(volume.offset, local.len() as u64 - 4);
        assert_eq!(volume.scale, Scale::default());
        let turned = b"NDims = 3\nDimSize = 4 3 2\nTransformMatrix = 0 1 0 0 0 -1 -1 0 0\n\
            ElementSpacing = 1 2 3\nElementType = MET_UCHAR\nElementDataFile = LOCAL\n";
        let axes = parse(turned, Path::new("/s/a.mha"), |_| Ok(0))
            .unwrap()
            .axes;
        assert_eq!(axes.steps, [1.0, 2.0, 3.0]);
        assert_eq!(axes.laid(false), [(2, true), (0, false), (1, true)]);
        let apart = b"NDims = 2\nDimSize = 5 4\nElementType = MET_UCHAR\n\
            ElementSpacing = 0.5 0.75\n\
            ElementNumberOfChannels = 3\nHeaderSize = -1\nElementDataFile = a.raw\n";
        let volume = parse(apart, Path::new("/s/a.mhd"), |_| Ok(100)).unwrap();
        assert_eq!(volume.voxel, Voxel::Rgb);
        assert_eq!(volume.scale.pixel, Some((0.5, 0.75)));
        assert_eq!(volume.scale.source, Source::Unnamed);
        let with = |unit: &str| {
            let mut bytes = format!("DistanceUnits = {unit}\n").into_bytes();
            bytes.extend(apart);
            let scale = parse(&bytes, Path::new("/s/a.mhd"), |_| Ok(100))
                .unwrap()
                .scale;
            (scale.pixel, scale.source)
        };
        assert_eq!(with("um"), (Some((0.0005, 0.00075)), Source::File));
        assert_eq!(with("cm"), (Some((5.0, 7.5)), Source::File));
        assert_eq!(with("?"), (Some((0.5, 0.75)), Source::Unnamed));
        assert_eq!(with("parsec"), (None, Source::Nowhere));
        assert_eq!(volume.data, Path::new("/s/a.raw"));
        assert_eq!(volume.offset, 40, "the values at the end of the file");
        for refused in [
            &b"NDims = 3\nDimSize = 4 3 2\nElementType = MET_SHORT\n"[..],
            b"NDims = 2\nDimSize = 4 3\nElementType = MET_STRING\nElementDataFile = LOCAL\n",
            b"NDims = 2\nDimSize = 4 3\nElementType = MET_UCHAR\nElementDataFile = ../x.raw\n",
            b"NDims = 2\nDimSize = 4 3\nElementType = MET_UCHAR\nElementDataFile = LIST\n",
            b"ObjectType = Scene\nNDims = 2\nDimSize = 4 3\nElementType = MET_UCHAR\n\
              ElementDataFile = LOCAL\n",
            b"NDims = 2\nDimSize = 4 3\nElementType = MET_UCHAR\nBinaryData = False\n\
              ElementDataFile = LOCAL\n",
            b"\x89PNG",
        ] {
            assert!(parse(refused, Path::new("/s/a.mha"), |_| Ok(0)).is_err());
        }
    }
}
