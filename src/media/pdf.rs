//! A PDF that holds photos, a page each, for printing one photo or making a PDF of several: each
//! JPEG goes in as it is (DCTDecode), so the writer needs no compression of its own. Only what a
//! reader reads is written: the catalogue, the pages, the pictures and the lines that draw them.

/// A page in PDF points (1/72 inch), with its margins.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Page {
    pub width: f64,
    pub height: f64,
    /// Top, right, bottom and left.
    pub margins: [f64; 4],
}

#[cfg_attr(
    not(target_os = "linux"),
    allow(dead_code, reason = "only the Linux print dialog gives a page yet")
)]
impl Page {
    /// ISO A4 with 10 mm margins, for when the print dialog gives no page.
    pub const A4: Page = Page {
        width: 595.276,
        height: 841.89,
        margins: [28.346; 4],
    };

    /// A page from millimetres, as print dialogs give it.
    pub fn from_mm(width: f64, height: f64, margins: [f64; 4]) -> Option<Page> {
        let point = |mm: f64| mm * 72.0 / 25.4;
        let page = Page {
            width: point(width),
            height: point(height),
            margins: margins.map(|m| point(m.max(0.0))),
        };
        (page.inner().is_some()).then_some(page)
    }

    /// The page turned a quarter, for landscape: the width and height and the margins swap.
    pub fn landscape(self) -> Page {
        let [top, right, bottom, left] = self.margins;
        Page {
            width: self.height,
            height: self.width,
            margins: [right, bottom, left, top],
        }
    }

    /// The printable area: left, bottom, width and height, when there is any.
    fn inner(&self) -> Option<(f64, f64, f64, f64)> {
        let [top, right, bottom, left] = self.margins;
        let (width, height) = (self.width - left - right, self.height - top - bottom);
        let sane = |v: f64| v.is_finite() && v > 1.0 && v < 14_400.0;
        (sane(self.width) && sane(self.height) && width > 1.0 && height > 1.0)
            .then_some((left, bottom, width, height))
    }
}

/// A PDF of one page with the JPEG of `width` × `height` pixels as large as fits inside the
/// margins, its shape kept, in the middle. `None` when the page has no printable area.
pub fn photo_page(jpeg: &[u8], width: u32, height: u32, page: Page) -> Option<Vec<u8>> {
    photos_pdf(
        &[Photo {
            jpeg,
            width,
            height,
            grey: false,
        }],
        Layout::On(page),
    )
}

/// A JPEG for a page of a PDF: its bytes, its size in pixels and whether it is in grey.
#[derive(Clone, Copy, Debug)]
pub struct Photo<'a> {
    pub jpeg: &'a [u8],
    pub width: u32,
    pub height: u32,
    pub grey: bool,
}

/// How the photos go on the pages.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Layout {
    /// Each on this page, as large as fits inside its margins, in the middle.
    On(Page),
    /// Each on this page turned to match the photo's shape: a wide photo on a wide page.
    Turned(Page),
    /// Each on a page of its own size, at `dpi` dots an inch, with no margins.
    OwnSize { dpi: f64 },
}

/// A PDF of a page for each photo, in order, the JPEG going in as it is. `None` when there is
/// no photo, or a page has no printable area.
pub fn photos_pdf(photos: &[Photo<'_>], layout: Layout) -> Option<Vec<u8>> {
    if photos.is_empty() || photos.iter().any(|p| p.width == 0 || p.height == 0) {
        return None;
    }
    // The whole file is made once, its pictures and some room for the rest.
    let room = photos.iter().map(|p| p.jpeg.len() + 1024).sum::<usize>() + 4096;
    let mut pdf: Vec<u8> = Vec::with_capacity(room);
    pdf.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");
    let mut offsets = Vec::new();
    let mut object = |pdf: &mut Vec<u8>, head: String, stream: Option<&[u8]>| {
        offsets.push(pdf.len());
        pdf.extend_from_slice(format!("{} 0 obj\n{head}\n", offsets.len()).as_bytes());
        if let Some(bytes) = stream {
            pdf.extend_from_slice(b"stream\n");
            pdf.extend_from_slice(bytes);
            pdf.extend_from_slice(b"\nendstream\n");
        }
        pdf.extend_from_slice(b"endobj\n");
    };
    // Objects 1 and 2 are the catalogue and the page tree; each photo then has its page, its
    // picture and its drawing.
    let kids: Vec<String> = (0..photos.len())
        .map(|n| format!("{} 0 R", 3 + n * 3))
        .collect();
    object(&mut pdf, "<< /Type /Catalog /Pages 2 0 R >>".into(), None);
    object(
        &mut pdf,
        format!(
            "<< /Type /Pages /Kids [{}] /Count {} >>",
            kids.join(" "),
            photos.len()
        ),
        None,
    );
    for (n, photo) in photos.iter().enumerate() {
        let (width, height) = (f64::from(photo.width), f64::from(photo.height));
        let page = match layout {
            Layout::On(page) => page,
            Layout::Turned(page) if (width > height) != (page.width > page.height) => {
                page.landscape()
            }
            Layout::Turned(page) => page,
            Layout::OwnSize { dpi } => Page {
                width: width * 72.0 / dpi,
                height: height * 72.0 / dpi,
                margins: [0.0; 4],
            },
        };
        let (left, bottom, room_w, room_h) = match layout {
            Layout::OwnSize { .. } => (0.0, 0.0, page.width, page.height),
            _ => page.inner()?,
        };
        let scale = (room_w / width).min(room_h / height);
        let (shown_w, shown_h) = (width * scale, height * scale);
        let (x, y) = (
            left + (room_w - shown_w) / 2.0,
            bottom + (room_h - shown_h) / 2.0,
        );
        let drawing = format!("q {shown_w:.3} 0 0 {shown_h:.3} {x:.3} {y:.3} cm /Photo Do Q\n");
        let first = 3 + n * 3;
        object(
            &mut pdf,
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {:.3} {:.3}] /Resources << \
                 /XObject << /Photo {} 0 R >> >> /Contents {} 0 R >>",
                page.width,
                page.height,
                first + 1,
                first + 2
            ),
            None,
        );
        object(
            &mut pdf,
            format!(
                "<< /Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /{} \
                 /BitsPerComponent 8 /Filter /DCTDecode /Length {} >>",
                photo.width,
                photo.height,
                if photo.grey {
                    "DeviceGray"
                } else {
                    "DeviceRGB"
                },
                photo.jpeg.len()
            ),
            Some(photo.jpeg),
        );
        object(
            &mut pdf,
            format!("<< /Length {} >>", drawing.len()),
            Some(drawing.as_bytes()),
        );
    }
    let table = pdf.len();
    pdf.extend_from_slice(
        format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len() + 1).as_bytes(),
    );
    for offset in &offsets {
        pdf.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    pdf.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{table}\n%%EOF\n",
            offsets.len() + 1
        )
        .as_bytes(),
    );
    Some(pdf)
}

#[cfg_attr(
    not(feature = "books"),
    allow(dead_code, reason = "PDF pages are saved with books")
)]
/// The pages a text such as "1-3, 5, 8-" names, in order and each once, of a document of
/// `count` pages; an empty text names them all.
pub fn pages_named(text: &str, count: usize) -> Result<Vec<usize>, String> {
    let all: Vec<usize> = (1..=count).collect();
    if text.trim().is_empty() {
        return Ok(all);
    }
    let wrong = |part: &str| format!("“{part}” names no pages: write them as 1-3, 5, 8-.");
    // "1 - 3" is one range: the spaces around a dash go.
    let mut joined = String::new();
    for c in text.chars() {
        let dash = matches!(c, '-' | '–');
        if dash {
            joined.truncate(joined.trim_end().len());
        }
        if c.is_whitespace() && joined.ends_with(['-', '–']) {
            continue;
        }
        joined.push(c);
    }
    let mut pages = Vec::new();
    let mut taken = vec![false; count + 1];
    for part in joined.split([',', ';', ' ']).filter(|p| !p.is_empty()) {
        let number = |t: &str| t.trim().parse::<usize>().map_err(|_| wrong(part));
        let (from, to) = match part.split_once(['-', '–']) {
            Some((a, b)) => (
                if a.trim().is_empty() { 1 } else { number(a)? },
                if b.trim().is_empty() {
                    count
                } else {
                    number(b)?
                },
            ),
            None => {
                let n = number(part)?;
                (n, n)
            }
        };
        if from == 0 || from > to || to > count {
            return Err(format!("“{part}”: the document has pages 1 to {count}."));
        }
        for (page, seen) in taken.iter_mut().enumerate().take(to + 1).skip(from) {
            if !*seen {
                *seen = true;
                pages.push(page);
            }
        }
    }
    Ok(pages)
}

/// The picture as RGB laid on white where it is see-through, as paper shows it.
pub fn on_white(image: &image::DynamicImage) -> image::RgbImage {
    if !image.color().has_alpha() {
        return image.to_rgb8();
    }
    let rgba = image.to_rgba8();
    image::RgbImage::from_fn(rgba.width(), rgba.height(), |x, y| {
        let [r, g, b, a] = rgba.get_pixel(x, y).0;
        let on_white = |c: u8| {
            let c = u16::from(c) * u16::from(a) + 255 * (255 - u16::from(a));
            u8::try_from((c + 127) / 255).unwrap_or(u8::MAX)
        };
        image::Rgb([on_white(r), on_white(g), on_white(b)])
    })
}

/// The photo as a JPEG for `photo_page`: three colour channels, transparency laid on white.
pub fn jpeg_of(image: &image::DynamicImage) -> Result<Vec<u8>, String> {
    let rgb = on_white(image);
    let mut bytes = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 95)
        .encode_image(&rgb)
        .map_err(|e| format!("The photo could not be prepared for printing: {e}"))?;
    Ok(bytes)
}

/// A one-page PDF of a white photo filling a page of `width` × `height` points, for the tests
/// of signing and reading books.
#[cfg(all(test, feature = "books"))]
pub fn blank_page(width: f64, height: f64) -> Vec<u8> {
    let white = image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
        40,
        40,
        image::Rgb([255, 255, 255]),
    ));
    let jpeg = jpeg_of(&white).unwrap();
    let page = Page {
        width,
        height,
        margins: [0.0; 4],
    };
    photo_page(&jpeg, 40, 40, page).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(feature = "books")]
    fn photos_become_pages_of_one_pdf_turned_to_suit_them() {
        let mut jpeg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 80)
            .encode_image(&image::RgbImage::new(40, 20))
            .unwrap();
        let wide = Photo {
            jpeg: &jpeg,
            width: 40,
            height: 20,
            grey: false,
        };
        let pdf = photos_pdf(&[wide, wide, wide], Layout::Turned(Page::A4)).unwrap();
        let document = lopdf::Document::load_mem(&pdf).unwrap();
        assert_eq!(document.get_pages().len(), 3);
        let page = document.get_dictionary(document.get_pages()[&1]).unwrap();
        let media = page.get(b"MediaBox").unwrap().as_array().unwrap();
        let wide_page = media[2].as_float().unwrap() > media[3].as_float().unwrap();
        assert!(wide_page, "a wide photo turns the page");
        let own = photos_pdf(&[wide], Layout::OwnSize { dpi: 72.0 }).unwrap();
        assert!(String::from_utf8_lossy(&own).contains("/MediaBox [0 0 40.000 20.000]"));
        assert!(photos_pdf(&[], Layout::On(Page::A4)).is_none());
    }

    #[test]
    fn pages_are_named_as_ranges() {
        assert_eq!(pages_named("", 3).unwrap(), [1, 2, 3]);
        assert_eq!(pages_named("2-3, 1, 3", 5).unwrap(), [2, 3, 1]);
        assert_eq!(pages_named("4-", 5).unwrap(), [4, 5]);
        assert_eq!(pages_named("-2", 5).unwrap(), [1, 2]);
        assert!(pages_named("6", 5).is_err());
        assert!(pages_named("0", 5).is_err());
        assert!(pages_named("a", 5).is_err());
        assert!(pages_named("3-1", 5).is_err());
        assert_eq!(pages_named("1 - 3", 9).unwrap(), [1, 2, 3]);
        assert_eq!(pages_named("1- 3, 8 -", 9).unwrap(), [1, 2, 3, 8, 9]);
    }

    #[test]
    fn the_page_holds_the_photo_inside_its_margins_and_a_correct_table() {
        let photo = image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
            40,
            20,
            image::Rgba([10, 20, 30, 0]),
        ));
        let jpeg = jpeg_of(&photo).unwrap();
        assert_eq!(&jpeg[..2], &[0xFF, 0xD8]);
        let decoded = image::load_from_memory(&jpeg).unwrap().to_rgb8();
        assert!(
            decoded.get_pixel(5, 5).0.iter().all(|&c| c > 245),
            "clear becomes white"
        );
        let pdf = photo_page(&jpeg, 40, 20, Page::A4).unwrap();
        let find = |needle: &[u8]| pdf.windows(needle.len()).position(|w| w == needle);
        assert!(pdf.starts_with(b"%PDF-1.4"));
        assert!(pdf.ends_with(b"%%EOF\n"));
        // Each offset in the table points at its object, and startxref at the table.
        let table = find(b"xref\n").unwrap();
        let tail = std::str::from_utf8(&pdf[table..]).unwrap();
        let rows: Vec<usize> = tail
            .lines()
            .skip(3)
            .take(5)
            .map(|row| row[..10].parse().unwrap())
            .collect();
        for (n, offset) in rows.iter().enumerate() {
            assert!(pdf[*offset..].starts_with(format!("{} 0 obj", n + 1).as_bytes()));
        }
        let start: usize = tail.lines().rev().nth(1).unwrap().parse().unwrap();
        assert_eq!(start, table);
        let text = String::from_utf8_lossy(&pdf);
        // A wide photo fills the width between the margins and sits in the middle.
        let width = 595.276 - 2.0 * 28.346;
        assert!(text.contains(&format!("q {width:.3} 0 0 {:.3}", width / 2.0)));
        assert!(text.contains("/Width 40 /Height 20"));
    }

    #[test]
    fn pages_come_from_millimetres_and_turn_for_landscape() {
        let letter = Page::from_mm(215.9, 279.4, [5.0, 6.0, 7.0, 8.0]).unwrap();
        assert!((letter.width - 612.0).abs() < 0.01 && (letter.height - 792.0).abs() < 0.01);
        let wide = letter.landscape();
        assert!((wide.width - 792.0).abs() < 0.01);
        assert_eq!(wide.margins[0], letter.margins[1]);
        assert_eq!(Page::from_mm(10.0, 10.0, [6.0; 4]), None, "no room left");
        assert_eq!(Page::from_mm(f64::NAN, 10.0, [0.0; 4]), None);
        assert_eq!(photo_page(&[0xFF, 0xD8], 0, 10, Page::A4), None);
    }
}
