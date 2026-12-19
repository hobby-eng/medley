//! Photoshop's files (PSD, and PSB for large ones) shown by the picture of every layer merged that
//! Photoshop keeps beside the layers: RGB, greyscale, CMYK, indexed and bitmap pictures, 8 or 16
//! bits a channel, stored as they are or packed (PackBits). Layers themselves are not read; a
//! file saved without "Maximize compatibility" may keep a blank merged picture. Every length a
//! file states is checked against the bytes there before anything is made of it, and the memory
//! the picture needs against the limit, so a crafted file is refused, never followed.
use image::{DynamicImage, GrayAlphaImage, GrayImage, RgbImage, RgbaImage};

/// Whether the bytes start as a Photoshop file.
pub fn is_psd(bytes: &[u8]) -> bool {
    bytes.starts_with(b"8BPS")
}

/// The width and height a Photoshop file's header gives, where Medley reads its kind.
pub fn size(head: &[u8]) -> Option<(u32, u32)> {
    let header = Header::read(&mut Bytes { data: head, at: 0 }).ok()?;
    Some((header.width, header.height))
}

/// A reader of big-endian numbers that fails, never panics, at the end of the bytes.
struct Bytes<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Bytes<'a> {
    fn left(&self) -> usize {
        self.data.len().saturating_sub(self.at)
    }
    fn take(&mut self, length: usize) -> Result<&'a [u8], String> {
        let end = self.at.checked_add(length).ok_or(SHORT)?;
        let taken = self.data.get(self.at..end).ok_or(SHORT)?;
        self.at = end;
        Ok(taken)
    }
    fn u16(&mut self) -> Result<u16, String> {
        let bytes = self.take(2)?;
        Ok(u16::from_be_bytes([bytes[0], bytes[1]]))
    }
    fn u32(&mut self) -> Result<u32, String> {
        let bytes = self.take(4)?;
        Ok(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }
    fn u64(&mut self) -> Result<u64, String> {
        Ok(u64::from(self.u32()?) << 32 | u64::from(self.u32()?))
    }
    /// A section's bytes after its length, 4 bytes long, or 8 in a PSB file where `long`.
    fn section(&mut self, long: bool) -> Result<&'a [u8], String> {
        let length = if long {
            self.u64()?
        } else {
            u64::from(self.u32()?)
        };
        self.take(usize::try_from(length).map_err(|_| SHORT.to_owned())?)
    }
}

const SHORT: &str = "The Photoshop file ends early.";
/// The most channels a Photoshop file has.
const MOST_CHANNELS: usize = 56;

/// How a file keeps its colours.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Bitmap,
    Grey,
    Indexed,
    Rgb,
    Cmyk,
}

impl Mode {
    /// The channels its colours need.
    fn colours(self) -> usize {
        match self {
            Self::Bitmap | Self::Grey | Self::Indexed => 1,
            Self::Rgb => 3,
            Self::Cmyk => 4,
        }
    }
}

/// What a Photoshop file's first 26 bytes say, where Medley reads that kind of file.
struct Header {
    /// A PSB file, whose lengths are longer.
    long: bool,
    channels: usize,
    width: u32,
    height: u32,
    /// Bytes a sample, 0 for one bit.
    bytes_per: usize,
    mode: Mode,
}

impl Header {
    fn read(file: &mut Bytes<'_>) -> Result<Self, String> {
        if file.take(4)? != b"8BPS" {
            return Err("This is not a Photoshop file.".into());
        }
        let long = match file.u16()? {
            1 => false,
            2 => true,
            _ => return Err("This Photoshop file is of a version Medley does not read.".into()),
        };
        file.take(6)?;
        let channels = usize::from(file.u16()?);
        let (height, width) = (file.u32()?, file.u32()?);
        let depth = file.u16()?;
        let mode = match file.u16()? {
            0 => Mode::Bitmap,
            // Duotone keeps its picture as grey.
            1 | 8 => Mode::Grey,
            2 => Mode::Indexed,
            3 => Mode::Rgb,
            4 => Mode::Cmyk,
            _ => {
                return Err(
                    "Medley does not read this Photoshop colour mode (Lab or multichannel).".into(),
                );
            }
        };
        let bytes_per = match (mode, depth) {
            (Mode::Bitmap, 1) => 0,
            (Mode::Grey | Mode::Indexed | Mode::Rgb | Mode::Cmyk, 8) => 1,
            (Mode::Grey | Mode::Rgb | Mode::Cmyk, 16) => 2,
            _ => {
                return Err(format!(
                    "Medley does not read Photoshop pictures of {depth} bits a channel."
                ));
            }
        };
        if !(mode.colours()..=MOST_CHANNELS).contains(&channels) || width == 0 || height == 0 {
            return Err("The Photoshop file's header is not one Medley reads.".into());
        }
        Ok(Self {
            long,
            channels,
            width,
            height,
            bytes_per,
            mode,
        })
    }
}

/// The merged picture of a Photoshop file, at most `side` pixels each way and `memory` bytes of
/// channels and picture while decoding.
pub fn decode(bytes: &[u8], side: u32, memory: u64) -> Result<DynamicImage, String> {
    let mut file = Bytes { data: bytes, at: 0 };
    let header = Header::read(&mut file)?;
    let (width, height) = (header.width, header.height);
    if width > side || height > side {
        return Err(format!(
            "The picture is {width} × {height} pixels; Medley shows up to {side}."
        ));
    }
    let palette = file.section(false)?;
    file.section(false)?;
    // A negative layer count says the first channel after the colours is the merged picture's
    // transparency.
    let layers = file.section(header.long)?;
    let merged_alpha = {
        let mut info = Bytes {
            data: layers,
            at: 0,
        };
        info.section(header.long)
            .ok()
            .and_then(|layer_info| layer_info.get(..2))
            .is_some_and(|count| i16::from_be_bytes([count[0], count[1]]) < 0)
    };
    let colours = header.mode.colours();
    // Indexed and bitmap pictures take none.
    let alpha = merged_alpha
        && header.channels > colours
        && !matches!(header.mode, Mode::Indexed | Mode::Bitmap);
    let used = colours + usize::from(alpha);
    // Bytes of one row of one channel as stored, and of the picture made: the channels kept
    // and every pixel of the picture, in four bytes at most.
    let pixels = u64::from(width) * u64::from(height);
    let row = if header.bytes_per == 0 {
        usize::try_from(width.div_ceil(8)).map_err(|e| e.to_string())?
    } else {
        usize::try_from(width).map_err(|e| e.to_string())? * header.bytes_per
    };
    let rows = usize::try_from(height).map_err(|e| e.to_string())?;
    let plane = row.checked_mul(rows).ok_or("The picture is too large.")?;
    let made = match (header.mode, alpha) {
        (Mode::Bitmap | Mode::Grey, false) => 1,
        (Mode::Grey, true) => 2,
        (_, false) => 3,
        (_, true) => 4,
    };
    let needed = (plane as u64)
        .saturating_mul(used as u64)
        .saturating_add(pixels.saturating_mul(made));
    if needed > memory {
        return Err("The picture needs more memory than Medley gives one photo.".into());
    }
    let planes = match file.u16()? {
        0 => {
            let data = file.take(plane.checked_mul(header.channels).ok_or(SHORT)?)?;
            data.chunks_exact(plane)
                .take(used)
                .map(<[u8]>::to_vec)
                .collect()
        }
        1 => packed(&mut file, &header, used, row)?,
        _ => return Err("Medley does not read Photoshop pictures packed with ZIP.".into()),
    };
    Ok(picture(&header, &planes, palette, alpha))
}

/// The first `used` channels of PackBits data: a table of each row's packed length, then the
/// rows, channel after channel.
fn packed(
    file: &mut Bytes<'_>,
    header: &Header,
    used: usize,
    row: usize,
) -> Result<Vec<Vec<u8>>, String> {
    let height = usize::try_from(header.height).map_err(|e| e.to_string())?;
    let rows = header.channels.checked_mul(height).ok_or(SHORT)?;
    // The table must be there before room is made for it.
    let entry = if header.long { 4 } else { 2 };
    if rows
        .checked_mul(entry)
        .is_none_or(|table| table > file.left())
    {
        return Err(SHORT.into());
    }
    let mut lengths: Vec<u32> = Vec::with_capacity(rows);
    for _ in 0..rows {
        lengths.push(if header.long {
            file.u32()?
        } else {
            u32::from(file.u16()?)
        });
    }
    let mut planes = Vec::with_capacity(used);
    for channel in 0..used {
        let mut plane = Vec::with_capacity(row * height);
        for line in 0..height {
            let length =
                usize::try_from(lengths[channel * height + line]).map_err(|e| e.to_string())?;
            unpack(file.take(length)?, row, &mut plane)?;
        }
        planes.push(plane);
    }
    Ok(planes)
}

/// One row of PackBits data, `length` bytes once unpacked, added to `out`; a run past the row's
/// end is cut there.
fn unpack(packed: &[u8], length: usize, out: &mut Vec<u8>) -> Result<(), String> {
    let end = out.len() + length;
    let mut at = 0;
    while out.len() < end && at < packed.len() {
        let count = i8::from_be_bytes([packed[at]]);
        at += 1;
        let room = end - out.len();
        if count >= 0 {
            let run = usize::from(count.unsigned_abs()) + 1;
            let literal = packed.get(at..at + run).ok_or(SHORT)?;
            out.extend_from_slice(&literal[..run.min(room)]);
            at += run;
        } else if count != -128 {
            let byte = *packed.get(at).ok_or(SHORT)?;
            let run = usize::from(count.unsigned_abs()) + 1;
            out.extend(std::iter::repeat_n(byte, run.min(room)));
            at += 1;
        }
    }
    if out.len() < end {
        return Err("A row of the Photoshop picture is short.".into());
    }
    Ok(())
}

/// The picture the channels make.
fn picture(header: &Header, planes: &[Vec<u8>], palette: &[u8], alpha: bool) -> DynamicImage {
    let (width, height) = (header.width, header.height);
    let pixels = width as usize * height as usize;
    let bytes_per = header.bytes_per.max(1);
    // A channel's value at pixel `i` as 8 bits: the high byte of a 16-bit one.
    let value = |channel: usize, i: usize| {
        planes
            .get(channel)
            .and_then(|plane| plane.get(i * bytes_per))
            .copied()
            .unwrap_or(0)
    };
    let colour = |i: usize| -> [u8; 3] {
        match header.mode {
            Mode::Rgb => [value(0, i), value(1, i), value(2, i)],
            // Photoshop keeps ink inverted, 255 for none: each colour is what its ink and the
            // black leave. A plain conversion, without the file's colour profile.
            Mode::Cmyk => {
                let black = u16::from(value(3, i));
                let part =
                    |c: usize| u8::try_from(u16::from(value(c, i)) * black / 255).unwrap_or(0);
                [part(0), part(1), part(2)]
            }
            // The palette keeps its reds, then its greens, then its blues.
            Mode::Indexed => {
                let index = usize::from(value(0, i));
                let part = |p: usize| palette.get(p * 256 + index).copied().unwrap_or(0);
                [part(0), part(1), part(2)]
            }
            Mode::Bitmap | Mode::Grey => [value(0, i); 3],
        }
    };
    let made = |image: Option<DynamicImage>| image.unwrap_or_default();
    match (header.mode, alpha) {
        (Mode::Bitmap, _) => {
            let row = (width as usize).div_ceil(8);
            let bit = |x: u32, y: u32| {
                let byte = planes[0]
                    .get(y as usize * row + x as usize / 8)
                    .copied()
                    .unwrap_or(0);
                byte >> (7 - x % 8) & 1
            };
            // A set bit is black.
            GrayImage::from_fn(width, height, |x, y| {
                image::Luma([if bit(x, y) == 1 { 0 } else { 255 }])
            })
            .into()
        }
        (Mode::Grey, false) => made(
            GrayImage::from_raw(width, height, (0..pixels).map(|i| value(0, i)).collect())
                .map(Into::into),
        ),
        (Mode::Grey, true) => made(
            GrayAlphaImage::from_raw(
                width,
                height,
                (0..pixels)
                    .flat_map(|i| [value(0, i), value(1, i)])
                    .collect(),
            )
            .map(Into::into),
        ),
        (_, false) => made(
            RgbImage::from_raw(width, height, (0..pixels).flat_map(colour).collect())
                .map(Into::into),
        ),
        (_, true) => {
            let transparency = header.mode.colours();
            made(
                RgbaImage::from_raw(
                    width,
                    height,
                    (0..pixels)
                        .flat_map(|i| {
                            let [r, g, b] = colour(i);
                            [r, g, b, value(transparency, i)]
                        })
                        .collect(),
                )
                .map(Into::into),
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A Photoshop file: `version` 1 (PSD) or 2 (PSB), `mode`, `depth`, `width` by `height`,
    /// the planes given, stored as given or with each row packed as one literal run, its layer
    /// count `layers` and its colour mode data `palette`.
    struct File<'a> {
        version: u16,
        mode: u16,
        depth: u16,
        width: u32,
        height: u32,
        planes: &'a [&'a [u8]],
        packed: bool,
        layers: i16,
        palette: &'a [u8],
    }

    impl File<'_> {
        fn bytes(&self) -> Vec<u8> {
            let long = self.version == 2;
            let mut bytes = b"8BPS".to_vec();
            bytes.extend(self.version.to_be_bytes());
            bytes.extend([0; 6]);
            bytes.extend(u16::try_from(self.planes.len()).unwrap().to_be_bytes());
            bytes.extend(self.height.to_be_bytes());
            bytes.extend(self.width.to_be_bytes());
            bytes.extend(self.depth.to_be_bytes());
            bytes.extend(self.mode.to_be_bytes());
            bytes.extend(u32::try_from(self.palette.len()).unwrap().to_be_bytes());
            bytes.extend(self.palette);
            bytes.extend(0_u32.to_be_bytes());
            let length = |n: usize| -> Vec<u8> {
                if long {
                    u64::try_from(n).unwrap().to_be_bytes().to_vec()
                } else {
                    u32::try_from(n).unwrap().to_be_bytes().to_vec()
                }
            };
            let mut info = length(2);
            info.extend(self.layers.to_be_bytes());
            bytes.extend(length(info.len()));
            bytes.extend(info);
            bytes.extend(u16::from(self.packed).to_be_bytes());
            let row = self.planes[0].len() / self.height as usize;
            if self.packed {
                for _ in self.planes {
                    for _ in 0..self.height {
                        if long {
                            bytes.extend(u32::try_from(row + 1).unwrap().to_be_bytes());
                        } else {
                            bytes.extend(u16::try_from(row + 1).unwrap().to_be_bytes());
                        }
                    }
                }
                for plane in self.planes {
                    for line in plane.chunks(row) {
                        bytes.push(u8::try_from(row - 1).unwrap());
                        bytes.extend(line);
                    }
                }
            } else {
                for plane in self.planes {
                    bytes.extend(*plane);
                }
            }
            bytes
        }
    }

    fn rgb<'a>(planes: &'a [&'a [u8]], packed: bool, layers: i16) -> File<'a> {
        File {
            version: 1,
            mode: 3,
            depth: 8,
            width: 2,
            height: 2,
            planes,
            packed,
            layers,
            palette: &[],
        }
    }

    const R: &[u8] = &[10, 20, 30, 40];
    const G: &[u8] = &[50, 60, 70, 80];
    const B: &[u8] = &[90, 100, 110, 120];

    #[test]
    fn the_merged_picture_is_read_stored_or_packed() -> Result<(), String> {
        for packed in [false, true] {
            for version in [1, 2] {
                let file = File {
                    version,
                    ..rgb(&[R, G, B], packed, 0)
                }
                .bytes();
                assert!(is_psd(&file));
                let read = decode(&file, 100, 1 << 20)?.to_rgb8();
                assert_eq!(
                    read.get_pixel(1, 1).0,
                    [40, 80, 120],
                    "packed {packed}, version {version}"
                );
                assert_eq!(read.get_pixel(0, 0).0, [10, 50, 90]);
            }
        }
        let a: &[u8] = &[255, 0, 128, 255];
        let read = decode(&rgb(&[R, G, B, a], true, -1).bytes(), 100, 1 << 20)?;
        assert_eq!(
            read.to_rgba8().get_pixel(1, 0).0,
            [20, 60, 100, 0],
            "merged transparency"
        );
        let opaque = decode(&rgb(&[R, G, B, a], true, 3).bytes(), 100, 1 << 20)?;
        assert!(
            !opaque.color().has_alpha(),
            "an extra channel that is not the merged transparency"
        );
        let wide = File {
            width: 2,
            height: 1,
            ..rgb(&[&R[..2], &G[..2], &B[..2]], true, 0)
        }
        .bytes();
        assert_eq!(size(&wide), Some((2, 1)));
        assert_eq!(crate::media::picture::size(&wide), Some((2, 1)));
        assert_eq!(
            crate::media::picture::decode(&wide, 100, 1 << 20)?
                .to_rgb8()
                .get_pixel(1, 0)
                .0,
            [20, 60, 100],
            "every photo's decoding reads Photoshop's"
        );
        Ok(())
    }

    #[test]
    fn every_colour_mode_and_depth_is_read() -> Result<(), String> {
        let grey = File {
            mode: 1,
            ..rgb(&[R], false, 0)
        };
        assert_eq!(
            decode(&grey.bytes(), 100, 1 << 20)?
                .to_luma8()
                .get_pixel(1, 1)
                .0,
            [40]
        );
        let a: &[u8] = &[0, 255, 255, 255];
        let grey_alpha = File {
            mode: 1,
            ..rgb(&[R, a], true, -1)
        }
        .bytes();
        assert_eq!(
            decode(&grey_alpha, 100, 1 << 20)?
                .to_luma_alpha8()
                .get_pixel(0, 0)
                .0,
            [10, 0]
        );
        // Sixteen bits: the high byte counts.
        let wide: &[u8] = &[1, 0, 2, 0, 3, 0, 255, 255];
        let deep = File {
            mode: 1,
            depth: 16,
            ..rgb(&[wide], false, 0)
        }
        .bytes();
        assert_eq!(
            decode(&deep, 100, 1 << 20)?.to_luma8().get_pixel(1, 1).0,
            [255]
        );
        // No ink but black at half, and full cyan with no black.
        let (c, m, y, k): (&[u8], &[u8], &[u8], &[u8]) = (
            &[255, 0, 255, 255],
            &[255, 255, 255, 255],
            &[255, 255, 255, 255],
            &[128, 255, 255, 255],
        );
        let cmyk = decode(
            &File {
                mode: 4,
                ..rgb(&[c, m, y, k], false, 0)
            }
            .bytes(),
            100,
            1 << 20,
        )?
        .to_rgb8();
        assert_eq!(cmyk.get_pixel(0, 0).0, [128, 128, 128]);
        assert_eq!(cmyk.get_pixel(1, 0).0, [0, 255, 255]);
        let mut palette = vec![0_u8; 768];
        (palette[5], palette[256 + 5], palette[512 + 5]) = (200, 100, 50);
        let indices: &[u8] = &[5, 0, 0, 0];
        let indexed = File {
            mode: 2,
            palette: &palette,
            ..rgb(&[indices], false, 0)
        }
        .bytes();
        assert_eq!(
            decode(&indexed, 100, 1 << 20)?.to_rgb8().get_pixel(0, 0).0,
            [200, 100, 50]
        );
        // One bit a pixel, a set bit black: the first row black then white.
        let bits: &[u8] = &[0b1000_0000, 0];
        let bitmap = File {
            mode: 0,
            depth: 1,
            ..rgb(&[bits], false, 0)
        }
        .bytes();
        let read = decode(&bitmap, 100, 1 << 20)?.to_luma8();
        assert_eq!(
            (read.get_pixel(0, 0).0, read.get_pixel(1, 0).0),
            ([0], [255])
        );
        let eight_bit_bitmap = File {
            mode: 0,
            ..rgb(&[R], false, 0)
        };
        assert!(decode(&eight_bit_bitmap.bytes(), 100, 1 << 20).is_err());
        Ok(())
    }

    #[test]
    fn broken_crafted_or_too_large_files_are_refused() {
        let file = rgb(&[R, R, R], true, 0).bytes();
        for cut in [10, 30, file.len() - 1] {
            assert!(decode(&file[..cut], 100, 1 << 20).is_err(), "cut at {cut}");
        }
        assert!(
            decode(&file, 1, 1 << 20).is_err(),
            "larger than the side allowed"
        );
        assert!(decode(&file, 100, 4).is_err(), "more memory than allowed");
        let lab = File {
            mode: 9,
            ..rgb(&[R, R, R], false, 0)
        }
        .bytes();
        assert!(decode(&lab, 100, 1 << 20).is_err());
        // A header claiming 65,535 channels and 32,768 rows over a few bytes.
        let mut crafted = file.clone();
        crafted[12..14].copy_from_slice(&65_535_u16.to_be_bytes());
        crafted[14..18].copy_from_slice(&32_768_u32.to_be_bytes());
        crafted[18..22].copy_from_slice(&1_u32.to_be_bytes());
        assert!(decode(&crafted, 40_000, 1 << 30).is_err());
        crafted[12..14].copy_from_slice(&56_u16.to_be_bytes());
        assert!(
            decode(&crafted, 40_000, 1 << 30).is_err(),
            "a table longer than the file"
        );
        // A picture whose stored bits fit the limit and whose picture made does not: 2 MiB of
        // bits for 16 MiB of grey.
        let bits = vec![0; 512 * 4096];
        let planes: [&[u8]; 1] = [&bits];
        let bitmap = File {
            mode: 0,
            depth: 1,
            width: 4096,
            height: 4096,
            ..rgb(&planes, false, 0)
        };
        assert!(
            decode(&bitmap.bytes(), 5000, 4 * 1024 * 1024).is_err(),
            "the picture made counts"
        );
        let mut row = Vec::new();
        assert!(
            unpack(&[0xFE, 7], 3, &mut row).is_ok() && row == [7, 7, 7],
            "a run of three"
        );
        let mut cut = Vec::new();
        assert!(
            unpack(&[0x81, 9], 4, &mut cut).is_ok() && cut.len() == 4,
            "a run past the row ends there"
        );
        assert!(
            unpack(&[2, 1], 3, &mut Vec::new()).is_err(),
            "a literal past the end"
        );
    }
}
