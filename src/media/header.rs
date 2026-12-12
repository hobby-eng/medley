//! What the start of a JPEG or PNG file says without decoding its pixels: the pixel size and the
//! EXIF block. Other segments are skipped by seeking, mostly within the read buffer, so listing
//! thousands of photos reads the first few buffers of each, where decoding would read all of it.
use std::io::{self, BufReader, Read, Seek};

/// The most segments or chunks walked before giving up.
const MAX_PARTS: usize = 4096;
/// The most fill bytes accepted before a JPEG marker.
const MAX_FILL: usize = 64;
/// The largest EXIF block read; a JPEG segment holds at most 64 KiB.
const MAX_EXIF_BYTES: u32 = 1024 * 1024;

/// The facts of a file's header; what was not found stays `None`.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Header {
    /// Width and height as stored, before any EXIF orientation.
    pub size: Option<(u32, u32)>,
    /// The EXIF block from its TIFF header on, as `exif::parse` takes it.
    pub exif: Option<Vec<u8>>,
}

/// Reads the header of a JPEG or PNG file; other files, and anything unreadable, give an empty
/// header. A file that ends early keeps what was found before its end.
pub fn read<R: Read + Seek>(file: &mut BufReader<R>) -> Header {
    let mut header = Header::default();
    let mut start = [0_u8; 8];
    if file.read_exact(&mut start).is_err() {
        return header;
    }
    // Walking stops at its first problem; the header keeps what was found until then.
    let _ = if start.starts_with(&[0xFF, 0xD8]) {
        file.seek_relative(-6)
            .and_then(|()| jpeg(file, &mut header))
    } else if start == super::container::PNG_SIGNATURE {
        png(file, &mut header)
    } else {
        Ok(())
    };
    header
}

/// JPEG segments up to the first scan: SOFn gives the size, APP1 `Exif` the EXIF block.
fn jpeg<R: Read + Seek>(file: &mut BufReader<R>, header: &mut Header) -> io::Result<()> {
    for _ in 0..MAX_PARTS {
        if byte(file)? != 0xFF {
            return Ok(());
        }
        let mut marker = byte(file)?;
        for _ in 0..MAX_FILL {
            if marker != 0xFF {
                break;
            }
            marker = byte(file)?;
        }
        match marker {
            0xD8 | 0xD9 | 0xDA | 0x00 | 0xFF => return Ok(()),
            0x01 | 0xD0..=0xD7 => continue,
            _ => {}
        }
        let length = u32::from(u16::from_be_bytes([byte(file)?, byte(file)?]));
        let payload = length.checked_sub(2).ok_or(io::ErrorKind::InvalidData)?;
        let frame = matches!(marker, 0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF);
        if frame && payload >= 5 && header.size.is_none() {
            let mut frame = [0_u8; 5];
            file.read_exact(&mut frame)?;
            let height = u32::from(u16::from_be_bytes([frame[1], frame[2]]));
            let width = u32::from(u16::from_be_bytes([frame[3], frame[4]]));
            header.size = Some((width, height));
            file.seek_relative(i64::from(payload - 5))?;
        } else if marker == 0xE1 && header.exif.is_none() {
            let data = bytes(file, payload)?;
            header.exif = data.strip_prefix(b"Exif\0\0").map(<[u8]>::to_vec);
        } else {
            file.seek_relative(i64::from(payload))?;
        }
    }
    Ok(())
}

/// PNG chunks up to the image data: IHDR gives the size, eXIf the EXIF block.
fn png<R: Read + Seek>(file: &mut BufReader<R>, header: &mut Header) -> io::Result<()> {
    for _ in 0..MAX_PARTS {
        let mut head = [0_u8; 8];
        file.read_exact(&mut head)?;
        let length = u32::from_be_bytes([head[0], head[1], head[2], head[3]]);
        match &head[4..] {
            b"IHDR" if length >= 8 => {
                let data = bytes(file, 8)?;
                let width = u32::from_be_bytes([data[0], data[1], data[2], data[3]]);
                let height = u32::from_be_bytes([data[4], data[5], data[6], data[7]]);
                header.size = Some((width, height));
                file.seek_relative(i64::from(length - 8) + 4)?;
            }
            b"eXIf" if length <= MAX_EXIF_BYTES => {
                header.exif = Some(bytes(file, length)?);
                file.seek_relative(4)?;
            }
            b"IDAT" | b"IEND" => return Ok(()),
            _ => {
                file.seek_relative(i64::from(length) + 4)?;
            }
        }
    }
    Ok(())
}

fn byte(file: &mut impl Read) -> io::Result<u8> {
    let mut one = [0_u8; 1];
    file.read_exact(&mut one)?;
    Ok(one[0])
}

fn bytes(file: &mut impl Read, count: u32) -> io::Result<Vec<u8>> {
    let mut data = Vec::new();
    file.take(u64::from(count)).read_to_end(&mut data)?;
    if data.len() != usize::try_from(count).map_err(|_| io::ErrorKind::InvalidData)? {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn encoded(format: image::ImageFormat) -> Vec<u8> {
        let mut bytes = Cursor::new(Vec::new());
        image::DynamicImage::new_rgb8(30, 20)
            .write_to(&mut bytes, format)
            .unwrap();
        bytes.into_inner()
    }

    #[test]
    fn sizes_and_exif_come_from_the_header_alone() {
        let plain = encoded(image::ImageFormat::Jpeg);
        let tiff =
            crate::media::exif::tests::tiff(&[vec![(0x0112, crate::media::exif::tests::short(6))]]);
        let mut file = plain[..2].to_vec();
        file.extend([0xFF, 0xE1]);
        file.extend(u16::try_from(tiff.len() + 8).unwrap().to_be_bytes());
        file.extend(b"Exif\0\0");
        file.extend(&tiff);
        file.extend(&plain[2..]);
        let header = read(&mut BufReader::new(Cursor::new(&file)));
        assert_eq!(header.size, Some((30, 20)));
        assert_eq!(header.exif.as_deref(), Some(tiff.as_slice()));
        let png = encoded(image::ImageFormat::Png);
        assert_eq!(
            read(&mut BufReader::new(Cursor::new(&png))).size,
            Some((30, 20))
        );
    }

    #[test]
    fn a_cut_or_foreign_file_gives_what_was_found() {
        let jpeg = encoded(image::ImageFormat::Jpeg);
        // Cut inside the first segment: neither size nor EXIF is known.
        assert_eq!(
            read(&mut BufReader::new(Cursor::new(&jpeg[..10]))),
            Header::default()
        );
        assert_eq!(
            read(&mut BufReader::new(Cursor::new(b"GIF89a...."))),
            Header::default()
        );
        assert_eq!(
            read(&mut BufReader::new(Cursor::new(b""))),
            Header::default()
        );
        let mut broken = jpeg[..2].to_vec();
        broken.extend([0xFF, 0xE0, 0x00, 0x01]);
        assert_eq!(
            read(&mut BufReader::new(Cursor::new(&broken))),
            Header::default()
        );
    }
}
