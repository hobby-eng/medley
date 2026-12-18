//! A one-page PDF that holds one photo, for printing: the JPEG goes in as it is (DCTDecode), so
//! the writer needs no compression of its own. Only what a print system reads is written:
//! the catalogue, one page, the image and the line that draws it.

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
    let (left, bottom, room_w, room_h) = page.inner()?;
    if width == 0 || height == 0 {
        return None;
    }
    let scale = (room_w / f64::from(width)).min(room_h / f64::from(height));
    let (shown_w, shown_h) = (f64::from(width) * scale, f64::from(height) * scale);
    let (x, y) = (
        left + (room_w - shown_w) / 2.0,
        bottom + (room_h - shown_h) / 2.0,
    );
    let drawing = format!("q {shown_w:.3} 0 0 {shown_h:.3} {x:.3} {y:.3} cm /Photo Do Q\n");
    let mut pdf: Vec<u8> = b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n".to_vec();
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
    object(&mut pdf, "<< /Type /Catalog /Pages 2 0 R >>".into(), None);
    object(
        &mut pdf,
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
        None,
    );
    object(
        &mut pdf,
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {:.3} {:.3}] /Resources << /XObject << \
             /Photo 4 0 R >> >> /Contents 5 0 R >>",
            page.width, page.height
        ),
        None,
    );
    object(
        &mut pdf,
        format!(
            "<< /Type /XObject /Subtype /Image /Width {width} /Height {height} /ColorSpace \
             /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length {} >>",
            jpeg.len()
        ),
        Some(jpeg),
    );
    object(
        &mut pdf,
        format!("<< /Length {} >>", drawing.len()),
        Some(drawing.as_bytes()),
    );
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

/// The photo as a JPEG for `photo_page`: three colour channels, transparency laid on white.
pub fn jpeg_of(image: &image::DynamicImage) -> Result<Vec<u8>, String> {
    let rgba = image.to_rgba8();
    let rgb = image::RgbImage::from_fn(rgba.width(), rgba.height(), |x, y| {
        let [r, g, b, a] = rgba.get_pixel(x, y).0;
        let on_white = |c: u8| {
            let c = u16::from(c) * u16::from(a) + 255 * (255 - u16::from(a));
            u8::try_from((c + 127) / 255).unwrap_or(u8::MAX)
        };
        image::Rgb([on_white(r), on_white(g), on_white(b)])
    });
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
