//! The pictures of a copy without the patient: only what makes the picture itself. Pictures
//! kept as they are are cut to the length their size gives, with nothing in the bits no value
//! uses; RLE ones are unpacked, as their packing has room for more than the picture; JPEG and
//! JPEG 2000 ones stay packed, written again without comments, programs' own parts and what
//! follows their end. Under the boxes given every frame is painted over.
use super::super::{
    BITS_ALLOCATED, BITS_STORED, HIGH_BIT, Header, ITEM, PHOTOMETRIC, PIXEL_SIGN, PLANAR, Pixels,
    SAMPLES, SEQUENCE_END, SHORT, SYNTAX, Syntax, Tag, fragments, rle, said_frames, text, values,
};
use super::{Cover, How, UNPACKED, Writer, even};

/// The most bytes of pictures unpacked.
const MOST_UNPACKED: u64 = 1024 * 1024 * 1024;
const BROKEN: &str = "The DICOM file's packed picture is broken.";
const UNCHECKED: &str = "The DICOM file's packed picture cannot be checked for texts.";
const UNEQUAL: &str = "The DICOM file gives its picture another size than it has.";
const UNPAINTED: &str = "Medley cannot paint over a DICOM picture kept this way. Where nothing is \
                         written in it, it can be copied on its own, without boxes.";

/// How the pictures lie in the file written.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Kept {
    /// Packed, in pieces.
    Packed,
    /// As they are, in words of 16 bits or more, the bytes in the order of the file.
    Words,
    /// As they are, byte after byte.
    Bytes,
}

/// The pictures of a copy, and what the file says of them now.
pub(super) struct Pictures {
    pub data: Vec<u8>,
    pub kept: Kept,
    pub syntax: String,
    pub said: Vec<(Tag, [u8; 2], Vec<u8>)>,
}

/// How a file's pictures are packed.
#[derive(Clone, Copy, PartialEq)]
enum Packed {
    Not,
    Rle,
    Jpeg,
    Wavelet,
}

fn packed(syntax: &Syntax) -> Result<Packed, String> {
    match syntax {
        Syntax::Native { .. } => Ok(Packed::Not),
        Syntax::Rle => Ok(Packed::Rle),
        Syntax::Jpeg => Ok(Packed::Jpeg),
        Syntax::Other(uid) => match uid.strip_prefix("1.2.840.10008.1.2.4.") {
            Some("51" | "57" | "70" | "80" | "81") => Ok(Packed::Jpeg),
            Some("90" | "91" | "201" | "202" | "203") => Ok(Packed::Wavelet),
            _ => Err(format!(
                "The DICOM file is packed in a way Medley cannot check for the patient's data \
                 ({uid})."
            )),
        },
    }
}

/// How a file's pictures are laid out.
struct Shape {
    width: usize,
    height: usize,
    samples: usize,
    bits: usize,
    photometric: String,
    count: usize,
    /// The most bits a packed value may take, where the file says that a drawing is kept in
    /// those above or below the picture's: they are not cleared without unpacking it.
    most: Option<usize>,
}

/// Whether the file keeps drawings over the picture within the picture's own values, as old
/// ones do.
fn drawn_within(header: &Header<'_>) -> bool {
    const PLACE: u16 = 0x0102;
    header.values.list.iter().any(|element| {
        let (group, number) = element.tag;
        (0x6000..0x6100).contains(&group)
            && number == PLACE
            && element
                .value
                .is_some_and(|value| value.iter().any(|&byte| byte != 0))
    })
}

impl Shape {
    fn of(header: &Header<'_>) -> Result<Self, String> {
        let (rows, columns) = header
            .rows
            .zip(header.columns)
            .filter(|(rows, columns)| *rows > 0 && *columns > 0)
            .ok_or("The DICOM file names no picture size.")?;
        let bits = header.number_u16(BITS_ALLOCATED).unwrap_or(8);
        let stored = header.number_u16(BITS_STORED).unwrap_or(bits);
        Ok(Self {
            width: usize::from(columns),
            height: usize::from(rows),
            samples: usize::from(header.number_u16(SAMPLES).unwrap_or(1)),
            bits: usize::from(bits),
            photometric: header.text(PHOTOMETRIC).unwrap_or_default(),
            count: said_frames(header),
            most: drawn_within(header).then_some(usize::from(stored)),
        })
    }

    /// Refuses a packed picture that is not the one the file says it is, or may hold a drawing.
    fn check(&self, stated: Option<Stated>) -> Result<(), String> {
        let stated = stated.ok_or(UNCHECKED)?;
        if (stated.width, stated.height) != (self.width, self.height)
            || stated.samples != self.samples
        {
            return Err(UNEQUAL.into());
        }
        if self.most.is_some_and(|most| stated.bits > most) {
            return Err(
                "The DICOM file keeps a drawing within its packed picture, which Medley cannot \
                 take out. Save it as a picture instead."
                    .into(),
            );
        }
        Ok(())
    }

    fn area(&self) -> usize {
        self.width * self.height
    }

    /// The bytes of a frame whose every sample is whole.
    fn frame(&self) -> usize {
        self.area() * self.samples * self.bits / 8
    }

    /// Refuses more than is unpacked at once.
    fn held(&self) -> Result<(), String> {
        if (self.frame() as u64).saturating_mul(self.count as u64) > MOST_UNPACKED {
            return Err("The DICOM file's pictures are too many to unpack at once.".into());
        }
        Ok(())
    }
}

/// The pictures of the file as a copy keeps them.
pub(super) fn kept(
    header: &Header<'_>,
    pixels: &Pixels<'_>,
    how: &How<'_>,
) -> Result<Pictures, String> {
    let shape = Shape::of(header)?;
    let packing = packed(&header.syntax)?;
    let covered = !how.covers.is_empty();
    let own = || {
        header
            .meta
            .iter()
            .rfind(|element| element.tag == SYNTAX)
            .and_then(|element| element.value)
            .map(text)
            .unwrap_or_default()
    };
    // A picture packed as a JPEG or JPEG 2000 stays packed unless it is painted over.
    if !covered && matches!(packing, Packed::Jpeg | Packed::Wavelet) {
        return Ok(Pictures {
            data: pieces(pixels, &shape, packing, how.still)?,
            kept: Kept::Packed,
            syntax: own(),
            said: Vec::new(),
        });
    }
    let mut said = Vec::new();
    let mut planar = header.number_u16(PLANAR).unwrap_or(0) == 1;
    let (mut data, syntax) = match packing {
        Packed::Not => (native(header, pixels, &shape)?, own()),
        Packed::Rle => {
            planar = true;
            (unpacked(pixels, &shape, how.still)?, UNPACKED.to_owned())
        }
        Packed::Jpeg if header.syntax == Syntax::Jpeg => {
            planar = false;
            if shape.samples == 3 {
                said.push((PHOTOMETRIC, *b"CS", even(b"RGB".to_vec(), *b"CS")));
            }
            (decoded(pixels, &shape, how.still)?, UNPACKED.to_owned())
        }
        Packed::Jpeg | Packed::Wavelet => return Err(UNPAINTED.into()),
    };
    if shape.samples > 1 {
        let planar = u16::from(planar);
        let planar = if header.little {
            planar.to_le_bytes()
        } else {
            planar.to_be_bytes()
        };
        said.push((PLANAR, *b"US", planar.to_vec()));
    }
    if covered {
        paint(&mut data, header, &shape, planar, how)?;
    }
    clear(&mut data, header, &shape)?;
    Ok(Pictures {
        data,
        kept: if shape.bits > 8 {
            Kept::Words
        } else {
            Kept::Bytes
        },
        syntax,
        said,
    })
}

/// Pictures kept as they are, cut where the last ends; those of up to 8 bits byte after byte.
fn native(header: &Header<'_>, pixels: &Pixels<'_>, shape: &Shape) -> Result<Vec<u8>, String> {
    if !matches!(shape.bits, 1 | 8 | 16 | 32) {
        return Err(format!(
            "Medley cannot check a DICOM picture of {} bits for the patient's data.",
            shape.bits
        ));
    }
    // Colour of half as many hues as pixels has two samples for each.
    let samples = if shape.photometric == "YBR_FULL_422" {
        2
    } else {
        shape.samples
    };
    let bits = (shape.area() as u64)
        .checked_mul((samples * shape.bits) as u64)
        .and_then(|frame| frame.checked_mul(shape.count as u64))
        .ok_or(SHORT)?;
    let length = usize::try_from(bits.div_ceil(8)).map_err(|_| SHORT)?;
    if pixels.stated.is_none() || length == 0 {
        return Err(SHORT.into());
    }
    let swapped = !header.little && shape.bits <= 8 && pixels.words;
    let held = if swapped {
        length.next_multiple_of(2)
    } else {
        length
    };
    let mut data = pixels.data.get(..held).ok_or(SHORT)?.to_vec();
    if swapped {
        for pair in data.as_chunks_mut::<2>().0 {
            pair.swap(0, 1);
        }
        data.truncate(length);
    }
    // The bits of the last byte that no pixel uses.
    if let Some(last) = data.last_mut()
        && !bits.is_multiple_of(8)
    {
        *last &= (1 << (bits % 8)) - 1;
    }
    Ok(data)
}

/// RLE pictures, unpacked: their frames one after another, each sample in a plane of its own.
fn unpacked(
    pixels: &Pixels<'_>,
    shape: &Shape,
    still: &dyn Fn() -> bool,
) -> Result<Vec<u8>, String> {
    if !matches!(shape.bits, 8 | 16 | 32) || !matches!(shape.samples, 1 | 3) {
        return Err(BROKEN.into());
    }
    shape.held()?;
    let mut data = Vec::new();
    let mut pieces = fragments(pixels);
    for _ in 0..shape.count {
        going(still)?;
        let piece = pieces.next().ok_or(SHORT)?;
        data.append(&mut rle(piece, shape.area(), shape.samples, shape.bits)?);
    }
    Ok(data)
}

/// JPEG pictures, decoded to their pixels.
fn decoded(
    pixels: &Pixels<'_>,
    shape: &Shape,
    still: &dyn Fn() -> bool,
) -> Result<Vec<u8>, String> {
    if !matches!(shape.samples, 1 | 3) || shape.bits != 8 {
        return Err(UNPAINTED.into());
    }
    shape.held()?;
    let side = u32::try_from(shape.width.max(shape.height)).map_err(|e| e.to_string())?;
    let mut data = Vec::new();
    for frame in frames(pixels, shape.count)? {
        going(still)?;
        let picture = crate::media::picture::decode_as(
            &frame.concat(),
            image::ImageFormat::Jpeg,
            side,
            MOST_UNPACKED,
        )?;
        if (picture.width() as usize, picture.height() as usize) != (shape.width, shape.height) {
            return Err(UNEQUAL.into());
        }
        data.append(&mut if shape.samples == 3 {
            picture.to_rgb8().into_raw()
        } else {
            picture.to_luma8().into_raw()
        });
    }
    Ok(data)
}

pub(super) fn going(still: &dyn Fn() -> bool) -> Result<(), String> {
    if still() {
        Ok(())
    } else {
        Err("Stopped; no copy was saved.".into())
    }
}

/// Paints over the boxes in every frame: with the darkest value it has, or black.
fn paint(
    data: &mut [u8],
    header: &Header<'_>,
    shape: &Shape,
    planar: bool,
    how: &How<'_>,
) -> Result<(), String> {
    let grey = matches!(shape.photometric.as_str(), "MONOCHROME1" | "MONOCHROME2")
        && shape.samples == 1
        && matches!(shape.bits, 8 | 16);
    let decoded = header.syntax == Syntax::Jpeg;
    let colour = shape.samples == 3
        && shape.bits == 8
        && (decoded || matches!(shape.photometric.as_str(), "RGB" | "YBR_FULL"));
    if !grey && !colour {
        return Err(UNPAINTED.into());
    }
    let black = if !decoded && shape.photometric == "YBR_FULL" {
        [0, 128, 128]
    } else {
        [0; 3]
    };
    let (area, bytes) = (shape.area(), shape.bits / 8);
    for frame in data.chunks_exact_mut(shape.frame()) {
        going(how.still)?;
        if grey {
            let darkest = {
                let value = values(frame, header, shape.bits, header.values.rescale());
                let dark = |a: &usize, b: &usize| value(*a).total_cmp(&value(*b));
                if shape.photometric == "MONOCHROME1" {
                    (0..area).max_by(dark)
                } else {
                    (0..area).min_by(dark)
                }
            }
            .unwrap_or(0);
            let ink = frame[darkest * bytes..(darkest + 1) * bytes].to_vec();
            for row in rows(how.covers, shape) {
                for pixel in frame[row.start * bytes..row.end * bytes].chunks_exact_mut(bytes) {
                    pixel.copy_from_slice(&ink);
                }
            }
        } else {
            for row in rows(how.covers, shape) {
                for at in row {
                    for (sample, black) in black.into_iter().enumerate() {
                        let place = if planar {
                            sample * area + at
                        } else {
                            at * 3 + sample
                        };
                        frame[place] = black;
                    }
                }
            }
        }
    }
    Ok(())
}

/// The pixels of each row of each box, as far as the picture goes.
fn rows(covers: &[Cover], shape: &Shape) -> impl Iterator<Item = std::ops::Range<usize>> {
    let (width, height) = (shape.width, shape.height);
    covers.iter().flat_map(move |&[left, top, wide, high]| {
        let ends = |from: u32, long: u32, side: usize| {
            let end = u64::from(from) + u64::from(long);
            let whole = |n: u64| usize::try_from(n).map_or(side, |n| n.min(side));
            whole(u64::from(from))..whole(end)
        };
        let across = ends(left, wide, width);
        ends(top, high, height).map(move |y| y * width + across.start..y * width + across.end)
    })
}

/// Empties the bits of each value that the picture does not use, where old files keep drawings
/// and texts over it; the ones above a signed value go on with its sign.
fn clear(data: &mut [u8], header: &Header<'_>, shape: &Shape) -> Result<(), String> {
    if shape.bits == 1 {
        return Ok(());
    }
    let bits = u32::try_from(shape.bits).map_err(|e| e.to_string())?;
    let stored = header.number_u16(BITS_STORED).map_or(bits, u32::from);
    let high = header
        .number_u16(HIGH_BIT)
        .map_or(stored.saturating_sub(1), u32::from);
    if !(1..=bits).contains(&stored) || high >= bits || high + 1 < stored {
        return Err("The DICOM file does not say which bits its picture uses.".into());
    }
    if stored == bits {
        return Ok(());
    }
    let signed = header.number_u16(PIXEL_SIGN) == Some(1);
    let low = high + 1 - stored;
    let used = ((1_u32 << stored) - 1) << low;
    let above = !(used | ((1_u32 << low) - 1));
    let clear = |value: u32| {
        let kept = value & used;
        if signed && value >> high & 1 == 1 {
            kept | above
        } else {
            kept
        }
    };
    let little = header.little;
    #[expect(clippy::cast_possible_truncation, reason = "back to as many bits")]
    match shape.bits {
        8 => {
            for byte in data {
                *byte = clear(u32::from(*byte)) as u8;
            }
        }
        16 => {
            for pair in data.as_chunks_mut::<2>().0 {
                *pair = if little {
                    (clear(u32::from(u16::from_le_bytes(*pair))) as u16).to_le_bytes()
                } else {
                    (clear(u32::from(u16::from_be_bytes(*pair))) as u16).to_be_bytes()
                };
            }
        }
        _ => {
            for four in data.as_chunks_mut::<4>().0 {
                *four = if little {
                    clear(u32::from_le_bytes(*four)).to_le_bytes()
                } else {
                    clear(u32::from_be_bytes(*four)).to_be_bytes()
                };
            }
        }
    }
    Ok(())
}

/// The pieces of each of `count` packed frames.
fn frames<'a>(pixels: &Pixels<'a>, count: usize) -> Result<Vec<Vec<&'a [u8]>>, String> {
    if pixels.stated.is_some() {
        return Err(BROKEN.into());
    }
    let pieces: Vec<&[u8]> = fragments(pixels).collect();
    if pieces.is_empty() {
        return Err(SHORT.into());
    }
    if count == 1 {
        return Ok(vec![pieces]);
    }
    let mut frames: Vec<Vec<&[u8]>> = if pieces.len() == count {
        pieces.into_iter().map(|piece| vec![piece]).collect()
    } else {
        // A frame of several pieces ends with its end mark, and maybe a zero after it.
        let mut frames = vec![Vec::new()];
        for piece in pieces {
            if let Some(last) = frames.last_mut() {
                last.push(piece);
            }
            let whole = piece.strip_suffix(&[0]).unwrap_or(piece);
            if whole.ends_with(&[0xFF, 0xD9]) {
                frames.push(Vec::new());
            }
        }
        frames.retain(|frame| !frame.is_empty());
        frames
    };
    if frames.len() < count {
        return Err(SHORT.into());
    }
    frames.truncate(count);
    Ok(frames)
}

/// Packed pictures written again: a table of where each starts, each in a piece of its own
/// with only the picture in it, and the mark that ends them.
fn pieces(
    pixels: &Pixels<'_>,
    shape: &Shape,
    packing: Packed,
    still: &dyn Fn() -> bool,
) -> Result<Vec<u8>, String> {
    let writer = || Writer {
        out: Vec::new(),
        little: true,
        explicit: true,
    };
    let (mut table, mut out) = (writer(), writer());
    let mut far = false;
    for frame in frames(pixels, shape.count)? {
        going(still)?;
        match u32::try_from(out.out.len()) {
            Ok(at) => table.four(at),
            Err(_) => far = true,
        }
        let frame = frame.concat();
        let (mut frame, stated) = if packing == Packed::Wavelet {
            wavelet(frame)?
        } else {
            jpeg(&frame)?
        };
        shape.check(stated)?;
        if !frame.len().is_multiple_of(2) {
            frame.push(0);
        }
        out.tag(ITEM);
        out.four(u32::try_from(frame.len()).map_err(|e| e.to_string())?);
        out.out.append(&mut frame);
    }
    out.tag(SEQUENCE_END);
    out.four(0);
    // One frame needs no table, and places past 4 GB do not fit one: it may be empty.
    if far || shape.count == 1 {
        table.out.clear();
    }
    let mut whole = writer();
    whole.tag(ITEM);
    whole.four(u32::try_from(table.out.len()).map_err(|e| e.to_string())?);
    whole.out.append(&mut table.out);
    whole.out.append(&mut out.out);
    Ok(whole.out)
}

/// The two bytes of a marker at `at`, passing over fill before it: its place and its number.
fn marker(data: &[u8], mut at: usize) -> Result<(usize, u8), String> {
    if data.get(at) != Some(&0xFF) {
        return Err(UNCHECKED.into());
    }
    while data.get(at + 1) == Some(&0xFF) {
        at += 1;
    }
    data.get(at + 1)
        .map(|&number| (at, number))
        .ok_or_else(|| UNCHECKED.into())
}

/// The end of the part whose marker is at `at`, by the length it states.
fn part_end(data: &[u8], at: usize) -> Result<usize, String> {
    let length = data
        .get(at + 2..at + 4)
        .and_then(|two| two.try_into().ok())
        .map(u16::from_be_bytes)
        .filter(|length| *length >= 2)
        .ok_or(UNCHECKED)?;
    let end = at + 2 + usize::from(length);
    if end > data.len() {
        return Err(UNCHECKED.into());
    }
    Ok(end)
}

/// What a packed picture says of itself.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Stated {
    width: usize,
    height: usize,
    samples: usize,
    /// The bits of its values, the most of any sample.
    bits: usize,
}

impl Stated {
    /// As the part of a JPEG or JPEG-LS picture that starts it says.
    fn jpeg(said: &[u8]) -> Option<Self> {
        let &[bits, up, down, left, right, samples, ..] = said else {
            return None;
        };
        Some(Self {
            width: usize::from(u16::from_be_bytes([left, right])),
            height: usize::from(u16::from_be_bytes([up, down])),
            samples: usize::from(samples),
            bits: usize::from(bits),
        })
    }

    /// As the part of a JPEG 2000 picture that gives its size says: where it ends and starts,
    /// and three bytes for each sample, the first its bits less one and its sign.
    fn wavelet(said: &[u8]) -> Option<Self> {
        let four = |at: usize| {
            let four: [u8; 4] = said.get(at..at + 4)?.try_into().ok()?;
            usize::try_from(u32::from_be_bytes(four)).ok()
        };
        let samples = said.get(36..)?.as_chunks::<3>().0;
        Some(Self {
            width: four(2)?.checked_sub(four(10)?)?,
            height: four(6)?.checked_sub(four(14)?)?,
            samples: samples.len(),
            bits: samples
                .iter()
                .map(|sample| usize::from(sample[0] & 0x7F) + 1)
                .max()?,
        })
    }
}

/// A JPEG or JPEG-LS picture with only the parts that make it, up to its end mark, and what it
/// says of itself.
fn jpeg(data: &[u8]) -> Result<(Vec<u8>, Option<Stated>), String> {
    if !data.starts_with(&[0xFF, 0xD8]) {
        return Err(UNCHECKED.into());
    }
    let mut out = Vec::with_capacity(data.len());
    out.extend_from_slice(&data[..2]);
    let mut at = 2;
    let mut stated = None;
    loop {
        let (start, number) = marker(data, at)?;
        if number == 0xD9 {
            out.extend_from_slice(&[0xFF, 0xD9]);
            return Ok((out, stated));
        }
        let end = part_end(data, start)?;
        let said = &data[start + 4..end];
        match number {
            // The picture's size, which it gives once.
            0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF | 0xF7 => {
                if stated.is_some() {
                    return Err(UNCHECKED.into());
                }
                stated = Stated::jpeg(said);
                out.extend_from_slice(&data[start..end]);
            }
            // Its tables and settings, each as it stands.
            0xC4 | 0xCC | 0xDB..=0xDD => {
                out.extend_from_slice(&data[start..end]);
            }
            0xF8 if said.len() == 11 && said[0] == 1 => out.extend_from_slice(&data[start..end]),
            // The settings of a JPEG-LS picture's own palette have room for anything.
            0xF8 => return Err(UNCHECKED.into()),
            // The parts that say how the colours are kept, without what else is in them.
            0xE0 if said.starts_with(b"JFIF\0") => {
                out.extend_from_slice(b"\xFF\xE0\0\x10JFIF\0\x01\x01\0\0\x01\0\x01\0\0");
            }
            0xEE if said.starts_with(b"Adobe") && said.len() >= 12 && said[11] <= 2 => {
                out.extend_from_slice(b"\xFF\xEE\0\x0EAdobe\0\x64\0\0\0\0");
                out.push(said[11]);
            }
            0xE8 if said.starts_with(b"mrfx") && said.len() == 5 && said[4] <= 3 => {
                out.extend_from_slice(&data[start..end]);
            }
            0xFE | 0xE0..=0xEF => {}
            0xDA => {
                // The picture's own bytes run to the next marker that is not one of theirs.
                let own = |next: u8| next < 0x80 || (0xD0..=0xD7).contains(&next);
                let length = data[end..]
                    .windows(2)
                    .position(|two| two[0] == 0xFF && !own(two[1]))
                    .ok_or(UNCHECKED)?;
                out.extend_from_slice(&data[start..end + length]);
                at = end + length;
                continue;
            }
            _ => return Err(UNCHECKED.into()),
        }
        at = end;
    }
}

/// A JPEG 2000 picture up to its end mark, its comments blanked where they stand, as its parts
/// are found by their lengths; and what it says of itself.
fn wavelet(mut data: Vec<u8>) -> Result<(Vec<u8>, Option<Stated>), String> {
    if !data.starts_with(&[0xFF, 0x4F]) {
        return Err(UNCHECKED.into());
    }
    let mut at = 2;
    let mut stated = None;
    // Where the tile under way ends.
    let mut tile = None;
    loop {
        let two: [u8; 2] = data
            .get(at..at + 2)
            .and_then(|two| two.try_into().ok())
            .ok_or(UNCHECKED)?;
        match (two, tile) {
            ([0xFF, 0xD9], None) => {
                data.truncate(at + 2);
                return Ok((data, stated));
            }
            // A tile: its number, how long it is with this, and which part of it this is.
            ([0xFF, 0x90], None) => {
                let end = part_end(&data, at)?;
                let long: [u8; 4] = data
                    .get(at + 6..at + 10)
                    .and_then(|four| four.try_into().ok())
                    .ok_or(UNCHECKED)?;
                let long = usize::try_from(u32::from_be_bytes(long)).map_err(|_| UNCHECKED)?;
                tile = Some(if long == 0 {
                    // The last tile may run to the end mark, the last there is.
                    data.windows(2)
                        .rposition(|two| two == [0xFF, 0xD9])
                        .ok_or(UNCHECKED)?
                } else {
                    at.checked_add(long).ok_or(UNCHECKED)?
                });
                at = end;
            }
            // The tile's own bytes, which run to its end.
            ([0xFF, 0x93], Some(end)) if end >= at + 2 => {
                at = end;
                tile = None;
            }
            ([0xFF, 0x64], _) => {
                let end = part_end(&data, at)?;
                // The first two bytes say what kind of comment it is.
                if let Some(said) = data.get_mut(at + 6..end) {
                    said.fill(b' ');
                }
                at = end;
            }
            ([0xFF, 0x51], None) if stated.is_none() => {
                let end = part_end(&data, at)?;
                stated = Stated::wavelet(&data[at + 4..end]);
                at = end;
            }
            ([0xFF, 0x50 | 0x52 | 0x53 | 0x55..=0x5F | 0x60 | 0x61 | 0x63], _) => {
                at = part_end(&data, at)?;
            }
            _ => return Err(UNCHECKED.into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn holds(bytes: &[u8], words: &str) -> bool {
        bytes
            .windows(words.len())
            .any(|part| part == words.as_bytes())
    }

    fn part(number: u8, said: &[u8]) -> Vec<u8> {
        let length = u16::try_from(said.len() + 2).unwrap();
        [&[0xFF, number], &length.to_be_bytes()[..], said].concat()
    }

    #[test]
    fn a_jpeg_keeps_only_what_makes_its_picture() {
        let picture = image::RgbImage::from_fn(16, 16, |x, y| {
            image::Rgb([
                u8::try_from(x * 16).unwrap(),
                u8::try_from(y * 16).unwrap(),
                9,
            ])
        });
        let mut plain = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut plain, 95)
            .encode_image(&picture)
            .unwrap();
        let mut full = plain.clone();
        let end = full.len() - 2;
        full.splice(end..end, part(0xFE, b"Jane Doe"));
        full.extend(b"Jane Doe");
        full.splice(2..2, part(0xE1, b"Exif\0\0Jane Doe"));
        let (clean, stated) = jpeg(&full).unwrap();
        let said = Stated {
            width: 16,
            height: 16,
            samples: 3,
            bits: 8,
        };
        assert_eq!(stated, Some(said));
        assert!(holds(&full, "Jane Doe") && !holds(&clean, "Jane Doe"));
        assert!(clean.ends_with(&[0xFF, 0xD9]));
        let show = |bytes: &[u8]| image::load_from_memory(bytes).unwrap().to_rgb8();
        assert_eq!(show(&clean), show(&plain));
        // A thumbnail in the part that says how the colours are kept.
        let said = b"JFIF\0\x01\x01\0\0\x01\0\x01\x01\x01Jane Doe";
        let with = [&[0xFF, 0xD8][..], &part(0xE0, said), &[0xFF, 0xD9]].concat();
        let (clean, stated) = jpeg(&with).unwrap();
        assert_eq!(stated, None, "no picture is in it");
        assert!(!holds(&clean, "Jane"));
        assert!(holds(&clean, "JFIF"));
        for broken in [&full[..full.len() - 40], b"Jane Doe", &[0xFF, 0xD8, 0xFF]] {
            assert!(jpeg(broken).is_err());
        }
    }

    #[test]
    fn a_wavelet_picture_is_walked_to_its_end() {
        let tile = |comment: &[u8], bytes: &[u8]| {
            let inner = [&part(0x64, comment)[..], &[0xFF, 0x93], bytes].concat();
            let long = u32::try_from(inner.len() + 12).unwrap().to_be_bytes();
            let head = part(0x90, &[&[0, 0][..], &long, &[0, 1]].concat());
            [head, inner].concat()
        };
        // 20 by 10 from the corner 4, 2; tiles as large; one sample of 12 bits, signed.
        let sides = [20, 10, 4, 2, 20, 10, 0, 0].map(u32::to_be_bytes).concat();
        let size = [&[0, 0][..], &sides, &[0, 1, 0x8B, 1, 1]].concat();
        let whole = [
            vec![0xFF, 0x4F],
            part(0x51, &size),
            part(0x64, b"\0\x01Jane Doe"),
            tile(b"\0\x01Jane Doe", &[0xFF, 0x64, 1, 2]),
            vec![0xFF, 0xD9],
            b"Jane Doe".to_vec(),
        ]
        .concat();
        let (clean, stated) = wavelet(whole.clone()).unwrap();
        let said = Stated {
            width: 16,
            height: 8,
            samples: 1,
            bits: 12,
        };
        assert_eq!(stated, Some(said));
        assert!(!holds(&clean, "Jane"));
        assert_eq!(clean.len(), whole.len() - 8, "nothing else moves");
        assert!(holds(&clean, "\u{1}        "));
        // A file of boxes around the picture is not one of these.
        assert!(wavelet(b"\0\0\0\x0CjP  xml Jane".to_vec()).is_err());
        assert!(wavelet(whole[..40].to_vec()).is_err());
    }
}
