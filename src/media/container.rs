//! The structure of JPEG and PNG files: segments and chunks, every length checked against the
//! file. Pixel data is never decoded here.

/// One piece of a JPEG file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part<'a> {
    /// A marker segment with its length field; `raw` includes the marker.
    Segment {
        /// The marker byte after 0xFF.
        marker: u8,
        /// The bytes after the length field.
        payload: &'a [u8],
        /// The whole segment as stored.
        raw: &'a [u8],
    },
    /// Entropy-coded scan data, restart markers included.
    Scan(&'a [u8]),
    /// A marker without a length, such as a restart marker outside a scan.
    Standalone(&'a [u8]),
    /// The end-of-image marker.
    End(&'a [u8]),
    /// Bytes after the end-of-image marker.
    Trailer(&'a [u8]),
}

/// The most parts one file may have; a real photo has a few dozen.
const MAX_PARTS: usize = 65_536;

/// True when the bytes start like a JPEG file.
pub fn is_jpeg(bytes: &[u8]) -> bool {
    bytes.starts_with(&[0xFF, 0xD8, 0xFF])
}

/// True when the bytes start like a PNG file.
pub fn is_png(bytes: &[u8]) -> bool {
    bytes.starts_with(&PNG_SIGNATURE)
}

/// The eight bytes every PNG file starts with.
pub const PNG_SIGNATURE: [u8; 8] = [137, 80, 78, 71, 13, 10, 26, 10];

/// The parts of a JPEG file after its start-of-image marker.
pub fn jpeg_parts(bytes: &[u8]) -> Result<Vec<Part<'_>>, String> {
    if !is_jpeg(bytes) {
        return Err("This is not a JPEG file.".into());
    }
    let mut parts = Vec::new();
    let mut at = 2;
    loop {
        if parts.len() >= MAX_PARTS {
            return Err("The JPEG file has too many segments.".into());
        }
        let start = at;
        if bytes.get(at) != Some(&0xFF) {
            return Err("The JPEG file has data between its segments.".into());
        }
        while bytes.get(at) == Some(&0xFF) {
            at += 1;
        }
        let marker = *bytes.get(at).ok_or("The JPEG file ends early.")?;
        at += 1;
        match marker {
            0xD9 => {
                parts.push(Part::End(&bytes[start..at]));
                if at < bytes.len() {
                    parts.push(Part::Trailer(&bytes[at..]));
                }
                return Ok(parts);
            }
            0xD8 | 0x00 => return Err("The JPEG file has a misplaced marker.".into()),
            0x01 | 0xD0..=0xD7 => parts.push(Part::Standalone(&bytes[start..at])),
            _ => {
                let field = bytes.get(at..at + 2).ok_or("The JPEG file ends early.")?;
                let length = usize::from(u16::from_be_bytes([field[0], field[1]]));
                let end = at + length;
                if length < 2 || end > bytes.len() {
                    return Err("A JPEG segment runs past the end of the file.".into());
                }
                parts.push(Part::Segment {
                    marker,
                    payload: &bytes[at + 2..end],
                    raw: &bytes[start..end],
                });
                at = end;
                if marker == 0xDA {
                    let scan = at;
                    at = scan_end(bytes, at)?;
                    parts.push(Part::Scan(&bytes[scan..at]));
                }
            }
        }
    }
}

/// Where the entropy-coded data starting at `at` ends: the next marker that is not a stuffed
/// zero, a restart marker or a fill byte.
fn scan_end(bytes: &[u8], mut at: usize) -> Result<usize, String> {
    while at + 1 < bytes.len() {
        if bytes[at] == 0xFF {
            let next = bytes[at + 1];
            if next != 0x00 && next != 0xFF && !(0xD0..=0xD7).contains(&next) {
                return Ok(at);
            }
        }
        at += 1;
    }
    Err("The JPEG scan has no end marker.".into())
}

/// One PNG chunk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chunk<'a> {
    /// The four-letter type.
    pub kind: [u8; 4],
    /// The chunk's data.
    pub data: &'a [u8],
    /// Length, type, data and checksum as stored.
    pub raw: &'a [u8],
}

/// The chunks of a PNG file up to and including IEND, and any bytes after it.
pub fn png_chunks(bytes: &[u8]) -> Result<(Vec<Chunk<'_>>, &[u8]), String> {
    if !is_png(bytes) {
        return Err("This is not a PNG file.".into());
    }
    let mut chunks = Vec::new();
    let mut at = PNG_SIGNATURE.len();
    loop {
        if chunks.len() >= MAX_PARTS {
            return Err("The PNG file has too many chunks.".into());
        }
        let head = bytes.get(at..at + 8).ok_or("The PNG file ends early.")?;
        let length = u32::from_be_bytes([head[0], head[1], head[2], head[3]]);
        let length = usize::try_from(length).map_err(|e| e.to_string())?;
        let kind = [head[4], head[5], head[6], head[7]];
        let end = at
            .checked_add(12)
            .and_then(|n| n.checked_add(length))
            .filter(|end| *end <= bytes.len())
            .ok_or("A PNG chunk runs past the end of the file.")?;
        chunks.push(Chunk {
            kind,
            data: &bytes[at + 8..at + 8 + length],
            raw: &bytes[at..end],
        });
        at = end;
        if &kind == b"IEND" {
            return Ok((chunks, &bytes[at..]));
        }
    }
}

/// A PNG text chunk's parts: its keyword, whether its text is compressed, where the text starts
/// in the chunk's data, and the text's bytes as stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PngText<'a> {
    pub keyword: &'a [u8],
    pub compressed: bool,
    pub start: usize,
    pub text: &'a [u8],
}

/// The parts of a `tEXt`, `zTXt` or `iTXt` chunk: the keyword, then for iTXt a compression
/// flag, a method, a language tag and a translated keyword before the text; `None` for another
/// chunk or one that breaks off.
pub fn png_text<'a>(chunk: &Chunk<'a>) -> Option<PngText<'a>> {
    let data = chunk.data;
    let split = data.iter().position(|b| *b == 0)?;
    let keyword = &data[..split];
    let after = split + 1;
    let (compressed, start) = match &chunk.kind {
        b"tEXt" => (false, after),
        b"zTXt" => (true, after + 1),
        b"iTXt" => {
            let compressed = *data.get(after)? != 0;
            let language = after + 2;
            let translated = language + data.get(language..)?.iter().position(|b| *b == 0)? + 1;
            let text = translated + data.get(translated..)?.iter().position(|b| *b == 0)? + 1;
            (compressed, text)
        }
        _ => return None,
    };
    Some(PngText {
        keyword,
        compressed,
        start,
        text: data.get(start..)?,
    })
}

/// A PNG chunk with its checksum.
pub fn png_chunk(kind: &[u8; 4], data: &[u8]) -> Result<Vec<u8>, String> {
    let length = u32::try_from(data.len()).map_err(|e| e.to_string())?;
    let mut chunk = Vec::with_capacity(data.len() + 12);
    chunk.extend_from_slice(&length.to_be_bytes());
    chunk.extend_from_slice(kind);
    chunk.extend_from_slice(data);
    chunk.extend_from_slice(&crc32(&chunk[4..]).to_be_bytes());
    Ok(chunk)
}

/// The CRC-32 that PNG chunks carry.
fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = u32::MAX;
    for byte in bytes {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

/// The longest comment read from a JPEG COM segment, in bytes.
const MAX_COMMENT: usize = 4096;

/// The text of the first comment segment (COM) of a JPEG file, read as UTF-8 since programs that
/// write one rarely say which code they use; `None` when there is none or it holds no text.
pub fn jpeg_comment(bytes: &[u8]) -> Option<String> {
    let text = jpeg_parts(bytes)
        .ok()?
        .into_iter()
        .find_map(|part| match part {
            Part::Segment {
                marker: 0xFE,
                payload,
                ..
            } => Some(payload),
            _ => None,
        })?;
    let text = text.get(..MAX_COMMENT).unwrap_or(text);
    super::exif::tidy(&String::from_utf8_lossy(text))
}

/// The EXIF block (TIFF header onwards) of a JPEG or PNG file.
pub fn exif_block(bytes: &[u8]) -> Option<&[u8]> {
    if is_jpeg(bytes) {
        jpeg_parts(bytes)
            .ok()?
            .into_iter()
            .find_map(|part| match part {
                Part::Segment {
                    marker: 0xE1,
                    payload,
                    ..
                } => payload.strip_prefix(b"Exif\0\0"),
                _ => None,
            })
    } else {
        let (chunks, _) = png_chunks(bytes).ok()?;
        chunks
            .into_iter()
            .find(|chunk| &chunk.kind == b"eXIf")
            .map(|chunk| chunk.data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jpeg_parts_follow_segments_scans_and_trailers() {
        let bytes = [
            0xFF, 0xD8, 0xFF, 0xE1, 0x00, 0x04, 1, 2, 0xFF, 0xDA, 0x00, 0x02, 7, 0xFF, 0x00, 8,
            0xFF, 0xD3, 9, 0xFF, 0xFF, 0xD9, 5, 6,
        ];
        let parts = jpeg_parts(&bytes).unwrap();
        assert_eq!(parts.len(), 5);
        assert!(matches!(
            parts[0],
            Part::Segment {
                marker: 0xE1,
                payload: [1, 2],
                ..
            }
        ));
        // A fill byte before the end marker stays with the scan; copies keep it as it was.
        assert_eq!(
            parts[2],
            Part::Scan(&[7, 0xFF, 0x00, 8, 0xFF, 0xD3, 9, 0xFF])
        );
        assert_eq!(parts[3], Part::End(&[0xFF, 0xD9]));
        assert_eq!(parts[4], Part::Trailer(&[5, 6]));
        assert!(jpeg_parts(&bytes[..7]).is_err());
        assert!(jpeg_parts(&[0xFF, 0xD8, 0xFF, 0xE1, 0x00, 0x40, 1]).is_err());
        assert!(jpeg_parts(b"not a jpeg").is_err());
    }

    #[test]
    fn png_chunks_carry_valid_checksums() {
        // The IEND chunk's checksum is fixed by the PNG specification.
        assert_eq!(
            png_chunk(b"IEND", &[]).unwrap(),
            [0, 0, 0, 0, 73, 69, 78, 68, 0xAE, 0x42, 0x60, 0x82]
        );
        let mut file = PNG_SIGNATURE.to_vec();
        file.extend(png_chunk(b"tEXt", b"a\0b").unwrap());
        file.extend(png_chunk(b"IEND", &[]).unwrap());
        file.extend([1, 2, 3]);
        let (chunks, trailer) = png_chunks(&file).unwrap();
        assert_eq!(chunks.len(), 2);
        assert_eq!(chunks[0].data, b"a\0b");
        assert_eq!(trailer, [1, 2, 3]);
        assert!(png_chunks(&file[..20]).is_err());
    }

    #[test]
    fn a_jpeg_comment_reads_as_text() {
        let mut bytes = vec![0xFF, 0xD8, 0xFF, 0xFE, 0, 13];
        bytes.extend(b"Harbour\0 \x01 ");
        bytes.extend([0xFF, 0xD9]);
        assert_eq!(jpeg_comment(&bytes).as_deref(), Some("Harbour"));
        let empty = [0xFF, 0xD8, 0xFF, 0xFE, 0, 4, b' ', 0, 0xFF, 0xD9];
        assert_eq!(jpeg_comment(&empty), None);
        assert_eq!(jpeg_comment(b"\x89PNG"), None);
    }
}
