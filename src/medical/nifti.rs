//! NIfTI-1 and NIfTI-2 volumes in one file, `.nii`, or gzipped, `.nii.gz`: the header at the
//! start, the values from `vox_offset`.
use super::axes::{Axes, Direction, unit};
use super::scale::{Scale, Source};
use super::volume::{Packing, Volume, Voxel};
use std::io::Read;
use std::path::Path;

/// The largest header read: NIfTI-2's, 540 bytes.
const HEADER: usize = 540;

/// The header of the volume at `path`.
pub fn read(path: &Path) -> Result<Volume, String> {
    let gzipped = crate::files::extension_of(path).as_deref() == Some("nii.gz");
    let start = if gzipped {
        let (file, _) = crate::files::open_regular(path)?;
        let mut start = Vec::new();
        flate2::read::MultiGzDecoder::new(file)
            .take(HEADER as u64)
            .read_to_end(&mut start)
            .map_err(|e| e.to_string())?;
        start
    } else {
        crate::files::read_head(path, HEADER as u64)?
    };
    parse(
        &start,
        path,
        if gzipped { Packing::Gzip } else { Packing::Raw },
    )
}

/// The volume a NIfTI header describes, its values in `path`.
fn parse(bytes: &[u8], path: &Path, packing: Packing) -> Result<Volume, String> {
    let i32_at = |at: usize, big: bool| -> Option<i32> {
        let raw: [u8; 4] = bytes.get(at..at + 4)?.try_into().ok()?;
        Some(if big {
            i32::from_be_bytes(raw)
        } else {
            i32::from_le_bytes(raw)
        })
    };
    let not = || "This is not a NIfTI file.".to_owned();
    let (two, big) = match (i32_at(0, false), i32_at(0, true)) {
        (Some(348), _) => (false, false),
        (_, Some(348)) => (false, true),
        (Some(540), _) => (true, false),
        (_, Some(540)) => (true, true),
        _ => return Err(not()),
    };
    let field = |at: usize, n: usize| bytes.get(at..at + n).ok_or_else(not);
    let int = |at: usize, n: usize| -> Result<i64, String> {
        let raw = field(at, n)?;
        let mut wide = [0u8; 8];
        Ok(match (n, big) {
            (2, false) => i64::from(i16::from_le_bytes([raw[0], raw[1]])),
            (2, true) => i64::from(i16::from_be_bytes([raw[0], raw[1]])),
            (4, _) => i64::from(i32_at(at, big).ok_or_else(not)?),
            (_, false) => {
                wide.copy_from_slice(raw);
                i64::from_le_bytes(wide)
            }
            (_, true) => {
                wide.copy_from_slice(raw);
                i64::from_be_bytes(wide)
            }
        })
    };
    let float = |at: usize, n: usize| -> Result<f64, String> {
        let raw = field(at, n)?;
        Ok(if n == 4 {
            let raw: [u8; 4] = raw.try_into().map_err(|_| not())?;
            f64::from(if big {
                f32::from_be_bytes(raw)
            } else {
                f32::from_le_bytes(raw)
            })
        } else {
            let raw: [u8; 8] = raw.try_into().map_err(|_| not())?;
            if big {
                f64::from_be_bytes(raw)
            } else {
                f64::from_le_bytes(raw)
            }
        })
    };
    // Where each field lies in NIfTI-1 and in NIfTI-2, and its width there.
    let (magic, datatype, dims, dim_width, offset, slope, intercept, cal_max, cal_min, wide) =
        if two {
            (field(4, 4)?, 12, 16, 8, int(168, 8)?, 176, 184, 192, 200, 8)
        } else {
            #[expect(
                clippy::cast_possible_truncation,
                reason = "vox_offset is a whole number of bytes kept as a float"
            )]
            let offset = float(108, 4)? as i64;
            (field(344, 4)?, 70, 40, 2, offset, 112, 116, 124, 128, 4)
        };
    let offset = u64::try_from(offset)
        .ok()
        .filter(|&offset| offset >= if two { 544 } else { 352 } && offset <= 64 << 20)
        .ok_or("The NIfTI header puts its values before its end.")?;
    if !matches!(magic, b"n+1\0" | b"n+2\0") {
        return Err(
            "This NIfTI header keeps its values in a file of their own, which Medley does not \
             read."
                .into(),
        );
    }
    let voxel = match int(datatype, 2)? {
        2 => Voxel::U8,
        4 => Voxel::I16,
        8 => Voxel::I32,
        16 => Voxel::F32,
        64 => Voxel::F64,
        128 => Voxel::Rgb,
        256 => Voxel::I8,
        512 => Voxel::U16,
        768 => Voxel::U32,
        1024 => Voxel::I64,
        1280 => Voxel::U64,
        other => return Err(format!("NIfTI values of type {other} are not shown.")),
    };
    let ndims = int(dims, dim_width)?;
    if !(1..=7).contains(&ndims) {
        return Err("The NIfTI header gives no size.".into());
    }
    let mut size = [1usize; 4];
    for (axis, kept) in size.iter_mut().enumerate() {
        let at = dims + dim_width * (axis + 1);
        if i64::try_from(axis).is_ok_and(|axis| axis < ndims) {
            *kept = usize::try_from(int(at, dim_width)?)
                .map_err(|_| "The NIfTI header gives a size below zero.".to_owned())?;
        }
    }
    // Dimensions past the fourth must be 1: a volume of more is not stepped through.
    for axis in 4..usize::try_from(ndims).unwrap_or(0) {
        if int(dims + dim_width * (axis + 1), dim_width)? > 1 {
            return Err("The NIfTI volume has more than four dimensions.".into());
        }
    }
    let slope = float(slope, wide)?;
    let (slope, intercept) = if slope == 0.0 || !slope.is_finite() {
        (1.0, 0.0)
    } else {
        (slope, float(intercept, wide)?)
    };
    let (high, low) = (float(cal_max, wide)?, float(cal_min, wide)?);
    // The size of a value along each axis, and the unit it is in, whose low bits are space's.
    let (sizes, units) = if two { (104, 500) } else { (76, 123) };
    let unit = field(units, if two { 4 } else { 1 })?;
    let (by, source) = match unit[if two && big { 3 } else { 0 }] & 7 {
        1 => (1000.0, Source::File),
        2 => (1.0, Source::File),
        3 => (0.001, Source::File),
        _ => (1.0, Source::Unnamed),
    };
    let size_of = |axis: usize| float(sizes + wide * axis, wide).map(|size| size.abs() * by);
    let steps = [size_of(1)?, size_of(2)?, size_of(3)?];
    let scale = Scale::whole((steps[0], steps[1]), source).unwrap_or_default();
    // Where the axes go: by three rows of a matrix, else by a turn given as a quaternion.
    let (codes, code_width, turn, rows) = if two {
        (344, 4, 352, 400)
    } else {
        (252, 2, 256, 280)
    };
    let (turned, mapped) = (int(codes, code_width), int(codes + code_width, code_width));
    let row = |n: usize| -> Option<[f64; 3]> {
        let at = rows + 4 * wide * n;
        let mut row = [0.0; 3];
        for (axis, value) in row.iter_mut().enumerate() {
            *value = float(at + wide * axis, wide).ok()? * by;
        }
        Some(row)
    };
    let by_matrix = || {
        let (x, y, z) = (row(0)?, row(1)?, row(2)?);
        Axes::of_steps(std::array::from_fn(|axis| [-x[axis], -y[axis], z[axis]]))
    };
    let by_turn = || {
        let part = |n: usize| float(turn + wide * n, wide).ok();
        let mirrored = float(sizes, wide).ok()? < 0.0;
        Some(Axes::sized(
            steps,
            Some(ways([part(0)?, part(1)?, part(2)?], mirrored)?),
        ))
    };
    let axes = mapped
        .is_ok_and(|code| code > 0)
        .then(by_matrix)
        .flatten()
        .or_else(|| turned.is_ok_and(|code| code > 0).then(by_turn).flatten())
        .unwrap_or_else(|| Axes::sized(steps, None));
    Ok(Volume {
        size,
        voxel,
        big_endian: big,
        slope,
        intercept: if intercept.is_finite() {
            intercept
        } else {
            0.0
        },
        window: (low.is_finite() && high.is_finite() && low < high).then_some((low, high)),
        data: path.to_path_buf(),
        // A gzipped file is one stream from its start, the header in it.
        offset: if packing == Packing::Raw { offset } else { 0 },
        inner: if packing == Packing::Raw { 0 } else { offset },
        packing,
        upward: true,
        scale,
        axes,
    })
}

/// Where the axes go by the turn NIfTI keeps as the last three parts of a quaternion, the third
/// axis the other way where `mirrored`. NIfTI counts towards the right and the front.
fn ways([b, c, d]: [f64; 3], mirrored: bool) -> Option<[Direction; 3]> {
    let rest = 1.0 - (b * b + c * c + d * d);
    // A little below nothing is how the numbers are rounded.
    let a = if rest > -1e-4 {
        rest.max(0.0).sqrt()
    } else {
        return None;
    };
    let z = if mirrored { -1.0 } else { 1.0 };
    let ways = [
        [
            a * a + b * b - c * c - d * d,
            2.0 * (b * c + a * d),
            2.0 * (b * d - a * c),
        ],
        [
            2.0 * (b * c - a * d),
            a * a + c * c - b * b - d * d,
            2.0 * (c * d + a * b),
        ],
        [
            2.0 * (b * d + a * c) * z,
            2.0 * (c * d - a * b) * z,
            (a * a + d * d - c * c - b * b) * z,
        ],
    ];
    let [x, y, z] = ways.map(|[right, front, head]| unit([-right, -front, head]));
    Some([x?, y?, z?])
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    /// A NIfTI-1 header of a volume `size`, of 16-bit values, little-endian, values at 352.
    pub fn header(size: [i16; 3]) -> Vec<u8> {
        let mut bytes = vec![0u8; 352];
        bytes[..4].copy_from_slice(&348i32.to_le_bytes());
        bytes[40..42].copy_from_slice(&3i16.to_le_bytes());
        for (axis, n) in size.iter().enumerate() {
            bytes[42 + axis * 2..44 + axis * 2].copy_from_slice(&n.to_le_bytes());
        }
        bytes[70..72].copy_from_slice(&4i16.to_le_bytes());
        bytes[72..74].copy_from_slice(&16i16.to_le_bytes());
        bytes[108..112].copy_from_slice(&352f32.to_le_bytes());
        bytes[344..348].copy_from_slice(b"n+1\0");
        bytes
    }

    #[test]
    fn a_nifti_header_is_read() {
        let bytes = header([4, 3, 5]);
        let volume = parse(&bytes, Path::new("a.nii"), Packing::Raw).unwrap();
        assert_eq!(volume.size, [4, 3, 5, 1]);
        assert_eq!(volume.voxel, Voxel::I16);
        assert_eq!(volume.offset, 352);
        assert_eq!((volume.slope, volume.intercept), (1.0, 0.0));
        assert!(volume.upward && !volume.big_endian && volume.window.is_none());
        assert_eq!(volume.scale, Scale::default(), "no size of a value given");
        let mut sized = bytes.clone();
        sized[80..84].copy_from_slice(&0.25f32.to_le_bytes());
        sized[84..88].copy_from_slice(&(-0.5f32).to_le_bytes());
        let scale = |bytes: &[u8]| {
            parse(bytes, Path::new("a.nii"), Packing::Raw)
                .unwrap()
                .scale
        };
        assert_eq!(scale(&sized).pixel, Some((0.25, 0.5)));
        assert_eq!(scale(&sized).source, Source::Unnamed);
        // Metres, and seconds in the higher bits.
        sized[123] = 1 | 8;
        assert_eq!(scale(&sized).pixel, Some((250.0, 500.0)));
        assert_eq!(scale(&sized).source, Source::File);
        assert_eq!(
            parse(&sized, Path::new("a.nii"), Packing::Raw)
                .unwrap()
                .axes,
            Axes::default(),
            "no size of a slice"
        );
        let mut scaled = bytes.clone();
        scaled[112..116].copy_from_slice(&2f32.to_le_bytes());
        scaled[116..120].copy_from_slice(&(-1024f32).to_le_bytes());
        scaled[124..128].copy_from_slice(&400f32.to_le_bytes());
        scaled[128..132].copy_from_slice(&(-100f32).to_le_bytes());
        let volume = parse(&scaled, Path::new("a.nii"), Packing::Raw).unwrap();
        assert_eq!((volume.slope, volume.intercept), (2.0, -1024.0));
        assert_eq!(volume.window, Some((-100.0, 400.0)));
        let mut pair = bytes.clone();
        pair[344..348].copy_from_slice(b"ni1\0");
        assert!(parse(&pair, Path::new("a.hdr"), Packing::Raw).is_err());
        let mut complex = bytes;
        complex[70..72].copy_from_slice(&32i16.to_le_bytes());
        assert!(parse(&complex, Path::new("a.nii"), Packing::Raw).is_err());
        assert!(parse(b"not a header", Path::new("a.nii"), Packing::Raw).is_err());
    }

    #[test]
    fn a_nifti_file_says_where_its_axes_go() {
        let put = |bytes: &mut [u8], at: usize, value: f32| {
            bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
        };
        let axes = |bytes: &[u8]| parse(bytes, Path::new("a.nii"), Packing::Raw).unwrap().axes;
        let mut bytes = header([4, 3, 5]);
        for (n, size) in [1.0, 1.0, 2.0, 3.0].into_iter().enumerate() {
            put(&mut bytes, 76 + 4 * n, size);
        }
        let plain = axes(&bytes);
        assert_eq!((plain.steps, plain.towards), ([1.0, 2.0, 3.0], None));
        // No turn at all: to the right, the front and the head.
        let mut turned = bytes.clone();
        turned[252] = 1;
        assert_eq!(axes(&turned).laid(true), [(0, true), (1, true), (2, false)]);
        put(&mut turned, 76, -1.0);
        assert_eq!(axes(&turned).laid(true), [(0, true), (1, true), (2, true)]);
        // Half a turn about the head: to the left and the back.
        put(&mut turned, 76, 1.0);
        put(&mut turned, 264, 1.0);
        assert_eq!(
            axes(&turned).laid(true),
            [(0, false), (1, false), (2, false)]
        );
        // The matrix comes first: rows to the back, columns to the head, slices to the right.
        turned[254] = 1;
        for (n, value) in [
            0.0, 0.0, 3.0, 9.0, //
            -1.0, 0.0, 0.0, 9.0, //
            0.0, 2.0, 0.0, 9.0,
        ]
        .into_iter()
        .enumerate()
        {
            put(&mut turned, 280 + 4 * n, value);
        }
        let mapped = axes(&turned);
        assert_eq!(mapped.steps, [1.0, 2.0, 3.0]);
        assert_eq!(mapped.laid(true), [(2, true), (0, false), (1, false)]);
        // A quaternion longer than one is none.
        assert_eq!(ways([1.0, 1.0, 0.0], false), None);
    }

    #[test]
    fn a_big_endian_nifti_two_header_is_read() {
        let mut bytes = vec![0u8; 544];
        bytes[..4].copy_from_slice(&540i32.to_be_bytes());
        bytes[4..12].copy_from_slice(b"n+2\0\r\n\x1a\n");
        bytes[12..14].copy_from_slice(&512i16.to_be_bytes());
        bytes[16..24].copy_from_slice(&4i64.to_be_bytes());
        for (axis, n) in [7i64, 6, 5, 2].iter().enumerate() {
            bytes[24 + axis * 8..32 + axis * 8].copy_from_slice(&n.to_be_bytes());
        }
        bytes[168..176].copy_from_slice(&544i64.to_be_bytes());
        bytes[112..120].copy_from_slice(&2f64.to_be_bytes());
        bytes[120..128].copy_from_slice(&3f64.to_be_bytes());
        bytes[500..504].copy_from_slice(&2i32.to_be_bytes());
        let volume = parse(&bytes, Path::new("b.nii"), Packing::Raw).unwrap();
        assert_eq!(volume.size, [7, 6, 5, 2]);
        assert_eq!(volume.voxel, Voxel::U16);
        assert!(volume.big_endian);
        assert_eq!(volume.slices(), 10);
        assert_eq!(volume.scale.pixel, Some((2.0, 3.0)));
        assert_eq!(volume.scale.source, Source::File);
    }
}
