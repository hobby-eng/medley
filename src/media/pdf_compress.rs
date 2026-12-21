//! A smaller copy of a PDF. Without loss: every stream left unpacked is packed, what no page
//! reaches any more is dropped with the earlier versions an edit left, and the objects go into
//! packed object streams. With smaller pictures: each photo of the document, in RGB or grey, is
//! made no larger than a side and written again as JPEG at a quality, when that is smaller than
//! it was. Text, links, forms and the pages themselves stay as they are; a digital signature
//! made before no longer holds, as the bytes it signed change.
use super::pdf_page::{UNPACKED, open_for_update};
use image::{DynamicImage, GrayImage, RgbImage, imageops::FilterType};
use lopdf::{Dictionary, Document, Object, SaveOptions, Stream};

/// The most pixels a picture of the document may have to be made smaller here.
const MOST_PIXELS: u64 = 80_000_000;

/// What happens to the pictures.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pictures {
    /// They stay as they are: only the lossless packing.
    Keep,
    /// No side longer than `longest` pixels, written as JPEG at `quality`.
    Smaller { longest: u32, quality: u8 },
}

/// The steps a size asked for tries, from the lightest: the first that fits is kept.
pub const STEPS: [Pictures; 9] = [
    Pictures::Keep,
    Pictures::Smaller {
        longest: 2400,
        quality: 85,
    },
    Pictures::Smaller {
        longest: 2000,
        quality: 75,
    },
    Pictures::Smaller {
        longest: 1600,
        quality: 70,
    },
    Pictures::Smaller {
        longest: 1400,
        quality: 60,
    },
    Pictures::Smaller {
        longest: 1200,
        quality: 55,
    },
    Pictures::Smaller {
        longest: 1000,
        quality: 50,
    },
    Pictures::Smaller {
        longest: 800,
        quality: 45,
    },
    Pictures::Smaller {
        longest: 600,
        quality: 40,
    },
];

/// A smaller copy made.
#[derive(Debug)]
pub struct Compressed {
    pub bytes: Vec<u8>,
    /// How many pictures were written again.
    pub pictures: usize,
    /// How many pictures could be made smaller at some step.
    pub candidates: usize,
    /// The document held a digital signature, which the copy no longer keeps valid.
    pub signed: bool,
}

/// The document packed as `pictures` says, as the bytes of a new file.
pub fn compress(pdf: &[u8], pictures: Pictures) -> Result<Compressed, String> {
    let mut document = open_for_update(pdf, "compresses")?;
    let signed = document.objects.values().any(|object| {
        let dictionary = match object {
            Object::Dictionary(d) => Some(d),
            Object::Stream(s) => Some(&s.dict),
            _ => None,
        };
        dictionary.is_some_and(|d| d.has(b"ByteRange"))
    });
    let mut changed = 0;
    // Each picture's colours first, as an ICC profile's are another object's; a picture whose
    // soft mask is matted with it, and that mask, keep their sizes together and are left alone.
    let matted = |dict: &Dictionary| {
        dict.has(b"Matte")
            || dict
                .get(b"SMask")
                .ok()
                .and_then(|mask| document.dereference(mask).ok())
                .and_then(|(_, mask)| mask.as_stream().ok())
                .is_some_and(|mask| mask.dict.has(b"Matte"))
    };
    let candidates: Vec<(lopdf::ObjectId, u8)> = document
        .objects
        .iter()
        .filter_map(|(id, object)| match object {
            Object::Stream(stream) if !matted(&stream.dict) => {
                colours(&document, &stream.dict).map(|n| (*id, n))
            }
            _ => None,
        })
        .collect();
    let candidate_count = candidates.len();
    if let Pictures::Smaller { longest, quality } = pictures {
        for (id, values) in candidates {
            if let Some(Object::Stream(stream)) = document.objects.get_mut(&id)
                && let Some(smaller) = smaller_picture(stream, values == 1, longest, quality)
            {
                smaller.apply(stream);
                changed += 1;
            }
        }
    }
    document.prune_objects();
    document.compress();
    let mut out = Vec::with_capacity(pdf.len() / 2);
    document
        .save_with_options(
            &mut out,
            SaveOptions::builder()
                .use_object_streams(true)
                .use_xref_streams(true)
                .build(),
        )
        .map_err(|e| format!("The smaller PDF could not be written: {e}"))?;
    // A document read back is one other readers read too.
    Document::load_mem(&out).map_err(|e| format!("The smaller PDF did not read back: {e}"))?;
    Ok(Compressed {
        bytes: out,
        pictures: changed,
        candidates: candidate_count,
        signed,
    })
}

/// The lightest of [`STEPS`] that makes the document `target` bytes or less, else the smallest
/// made, with whether it fits. `step` hears which step is tried; `stop` answering true ends the
/// trying between steps.
pub fn compress_to(
    pdf: &[u8],
    target: u64,
    step: &dyn Fn(usize),
    stop: &dyn Fn() -> bool,
) -> Result<(Compressed, bool), String> {
    let mut smallest: Option<Compressed> = None;
    for (n, pictures) in STEPS.into_iter().enumerate() {
        if stop() {
            return Err("The compressing was stopped; no copy was written.".into());
        }
        step(n);
        let made = compress(pdf, pictures)?;
        if made.bytes.len() as u64 <= target {
            return Ok((made, true));
        }
        // A document with no picture that could be made smaller gains nothing from more steps.
        let no_pictures = made.candidates == 0;
        if smallest
            .as_ref()
            .is_none_or(|best| made.bytes.len() < best.bytes.len())
        {
            smallest = Some(made);
        }
        if no_pictures {
            break;
        }
    }
    smallest
        .map(|made| (made, false))
        .ok_or_else(|| "Nothing could be made.".into())
}

/// A picture written again: its JPEG bytes and size.
struct Smaller {
    jpeg: Vec<u8>,
    width: u32,
    height: u32,
}

impl Smaller {
    fn apply(self, stream: &mut Stream) {
        let dict = &mut stream.dict;
        dict.set("Filter", Object::Name(b"DCTDecode".to_vec()));
        dict.remove(b"DecodeParms");
        dict.set("Width", i64::from(self.width));
        dict.set("Height", i64::from(self.height));
        dict.set("BitsPerComponent", 8);
        stream.set_content(self.jpeg);
        stream.allows_compression = false;
    }
}

/// The stream's picture no larger than `longest` and written as JPEG at `quality`, when it is a
/// photo in RGB or grey, 8 bits a value, and the result is smaller than the stream is now.
fn smaller_picture(stream: &Stream, grey: bool, longest: u32, quality: u8) -> Option<Smaller> {
    let dict = &stream.dict;
    if dict.get(b"Subtype").ok()?.as_name().ok()? != b"Image"
        || dict
            .get(b"ImageMask")
            .is_ok_and(|mask| mask.as_bool().unwrap_or(false))
        || dict.has(b"Decode")
        // A colour key makes exact colours see-through, which JPEG would not keep exact.
        || matches!(dict.get(b"Mask"), Ok(Object::Array(_)))
    {
        return None;
    }
    let number = |key: &[u8]| {
        dict.get(key)
            .ok()
            .and_then(|v| v.as_i64().ok())
            .and_then(|v| u32::try_from(v).ok())
    };
    let (width, height) = (number(b"Width")?, number(b"Height")?);
    if width == 0
        || height == 0
        || u64::from(width) * u64::from(height) > MOST_PIXELS
        || number(b"BitsPerComponent").is_some_and(|bits| bits != 8)
    {
        return None;
    }
    let filters = filters(dict);
    let picture = match filters.as_slice() {
        // A JPEG whose colour transform the document sets is left as it is.
        [b"DCTDecode"] if !dict.has(b"DecodeParms") => {
            let decoded =
                image::load_from_memory_with_format(&stream.content, image::ImageFormat::Jpeg)
                    .ok()?;
            // A JPEG whose own colours differ from what the document says is left alone.
            let decoded_grey = matches!(decoded, DynamicImage::ImageLuma8(_));
            if decoded_grey != grey || decoded.width() != width || decoded.height() != height {
                return None;
            }
            decoded
        }
        [] | [b"FlateDecode"] => {
            let raw = stream.decompressed_content_with_limit(UNPACKED).ok()?;
            let size = usize::try_from(u64::from(width) * u64::from(height)).ok()?;
            if grey {
                (raw.len() == size).then_some(())?;
                DynamicImage::ImageLuma8(GrayImage::from_raw(width, height, raw)?)
            } else {
                (raw.len() == size * 3).then_some(())?;
                DynamicImage::ImageRgb8(RgbImage::from_raw(width, height, raw)?)
            }
        }
        _ => return None,
    };
    let picture = if width.max(height) > longest {
        picture.resize(longest, longest, FilterType::Lanczos3)
    } else {
        picture
    };
    let mut jpeg = Vec::new();
    let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, quality);
    let encoded = if grey {
        encoder.encode_image(&picture.to_luma8())
    } else {
        encoder.encode_image(&picture.to_rgb8())
    };
    encoded.ok()?;
    (jpeg.len() < stream.content.len()).then(|| Smaller {
        width: picture.width(),
        height: picture.height(),
        jpeg,
    })
}

/// The stream's filters, in order.
fn filters(dict: &Dictionary) -> Vec<&[u8]> {
    match dict.get(b"Filter") {
        Ok(Object::Name(name)) => vec![name.as_slice()],
        Ok(Object::Array(items)) => items
            .iter()
            .filter_map(|item| item.as_name().ok())
            .collect(),
        _ => Vec::new(),
    }
}

/// How many values a pixel of a picture has, 1 for grey or 3 for RGB, from a colour space named
/// directly or an ICC profile's; none for anything else, such as an indexed or CMYK picture, or
/// a stream that is no picture.
fn colours(document: &Document, dict: &Dictionary) -> Option<u8> {
    if dict.get(b"Subtype").ok()?.as_name().ok()? != b"Image" {
        return None;
    }
    let space = document.dereference(dict.get(b"ColorSpace").ok()?).ok()?.1;
    let values = match space {
        Object::Name(name) => match name.as_slice() {
            b"DeviceRGB" => 3,
            b"DeviceGray" => 1,
            _ => return None,
        },
        Object::Array(items) => match items.as_slice() {
            [Object::Name(kind), profile] if kind == b"ICCBased" => document
                .dereference(profile)
                .ok()?
                .1
                .as_stream()
                .ok()?
                .dict
                .get(b"N")
                .ok()?
                .as_i64()
                .ok()?,
            _ => return None,
        },
        _ => return None,
    };
    match values {
        1 => Some(1),
        3 => Some(3),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A one-page PDF of a large, detailed photo stored at a high quality.
    fn heavy() -> Vec<u8> {
        let photo = RgbImage::from_fn(3000, 2000, |x, y| {
            let n = (x.wrapping_mul(7919) ^ y.wrapping_mul(104_729)) % 256;
            image::Rgb([
                u8::try_from(n).unwrap(),
                u8::try_from((x / 12) % 256).unwrap(),
                u8::try_from((y / 8) % 256).unwrap(),
            ])
        });
        let mut jpeg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 95)
            .encode_image(&photo)
            .unwrap();
        crate::media::pdf::photo_page(&jpeg, 3000, 2000, crate::media::pdf::Page::A4).unwrap()
    }

    fn picture_width(pdf: &[u8]) -> i64 {
        let document = Document::load_mem(pdf).unwrap();
        document
            .objects
            .values()
            .find_map(|object| match object {
                Object::Stream(s)
                    if s.dict.get(b"Subtype").and_then(Object::as_name).ok() == Some(b"Image") =>
                {
                    s.dict.get(b"Width").and_then(Object::as_i64).ok()
                }
                _ => None,
            })
            .unwrap()
    }

    #[test]
    fn smaller_pictures_make_a_smaller_document_that_reads() {
        let original = heavy();
        let made = compress(
            &original,
            Pictures::Smaller {
                longest: 1000,
                quality: 60,
            },
        )
        .unwrap();
        assert!(
            made.bytes.len() * 3 < original.len(),
            "{} of {}",
            made.bytes.len(),
            original.len()
        );
        assert_eq!(made.pictures, 1);
        assert!(!made.signed);
        assert_eq!(picture_width(&made.bytes), 1000);
        assert_eq!(
            Document::load_mem(&made.bytes).unwrap().get_pages().len(),
            1
        );
    }

    #[test]
    fn without_loss_the_pictures_stay() {
        let original = heavy();
        let made = compress(&original, Pictures::Keep).unwrap();
        assert_eq!(made.pictures, 0);
        assert_eq!(picture_width(&made.bytes), 3000);
    }

    #[test]
    fn a_size_asked_for_takes_the_lightest_step_that_fits() {
        let original = heavy();
        let target = original.len() as u64 / 4;
        let (made, fits) = compress_to(&original, target, &|_| {}, &|| false).unwrap();
        assert!(fits);
        assert!(made.bytes.len() as u64 <= target);
        // Far too small to reach: the smallest made, said not to fit.
        let (made, fits) = compress_to(&original, 100, &|_| {}, &|| false).unwrap();
        assert!(!fits);
        assert!(made.bytes.len() < original.len());
        assert!(
            compress_to(&original, 100, &|_| {}, &|| true).is_err(),
            "stopped"
        );
    }

    #[test]
    fn a_scan_already_in_jpeg_still_reaches_half_its_size() {
        // A page scanned at 200 dots an inch, stored at quality 75: the first step gains
        // nothing, the later ones do.
        let scan = RgbImage::from_fn(1650, 2340, |x, y| {
            let n = (x.wrapping_mul(31) ^ y.wrapping_mul(17)) % 256;
            image::Rgb([u8::try_from(n).unwrap(), u8::try_from(n / 2).unwrap(), 200])
        });
        let mut jpeg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 75)
            .encode_image(&scan)
            .unwrap();
        let pdf =
            crate::media::pdf::photo_page(&jpeg, 1650, 2340, crate::media::pdf::Page::A4).unwrap();
        let target = pdf.len() as u64 / 2;
        let (made, fits) = compress_to(&pdf, target, &|_| {}, &|| false).unwrap();
        assert!(fits, "{} for {target}", made.bytes.len());
    }

    #[test]
    fn a_document_with_no_pictures_is_packed_without_loss() {
        let blank = crate::media::pdf::blank_page(200.0, 100.0);
        let (made, _) = compress_to(&blank, 1, &|_| {}, &|| false).unwrap();
        assert_eq!(
            Document::load_mem(&made.bytes).unwrap().get_pages().len(),
            1
        );
        assert!(compress(b"not a pdf", Pictures::Keep).is_err());
    }
}
