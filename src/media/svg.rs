//! An SVG drawing (or a gzipped SVGZ) as a picture, drawn by resvg, which Slint already brings:
//! at its own size, larger for a small drawing so it shows sharp, and no larger than 3072 pixels
//! so its layers stay within memory. A picture the drawing
//! names by a path or an address is never fetched or read, only one held inside it; its text is
//! set in the usual fonts of the system.
use image::{DynamicImage, RgbaImage};
use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg::{self, ImageHrefResolver, Options, fontdb};
use std::sync::{Arc, OnceLock};

/// A drawing is drawn at least this many pixels on its longer side, and at most the other.
const DRAWN_AT_LEAST: f32 = 1024.0;
const DRAWN_AT_MOST: f32 = 3072.0;
/// The most a gzipped drawing may unpack to, in bytes.
const UNPACKED: u64 = 32 * 1024 * 1024;
/// The most pixels a picture held inside a drawing may have.
const HELD_PIXELS: u64 = 16_000_000;

/// Fonts the text of a drawing is set in, the first found serving where it names none found.
const FONTS: [&str; 6] = [
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSerif.ttf",
    "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
    "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
    "/usr/share/fonts/TTF/DejaVuSans.ttf",
    "/usr/share/fonts/dejavu/DejaVuSans.ttf",
];

/// Whether the bytes are an SVG drawing: gzipped, or XML whose first part opens an `svg`
/// element.
pub fn is_svg(bytes: &[u8]) -> bool {
    if bytes.starts_with(&[0x1f, 0x8b]) {
        return true;
    }
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(4096)]);
    let head = head.trim_start_matches('\u{feff}').trim_start();
    head.starts_with('<') && head.contains("<svg")
}

/// The size the drawing is drawn at, in pixels: what [`decode`] gives when it may.
pub fn size(bytes: &[u8]) -> Option<(u32, u32)> {
    if !is_svg(bytes) {
        return None;
    }
    drawn_size(&tree(bytes).ok()?)
}

/// The drawing as a picture with its transparency, at the size [`size`] gives; an error when
/// that is larger than `side` pixels each way or takes more than a quarter of `memory`, so the
/// drawing's own layers have room.
pub fn decode(bytes: &[u8], side: u32, memory: u64) -> Result<DynamicImage, String> {
    let tree = tree(bytes)?;
    let (pw, ph) = drawn_size(&tree).ok_or("The SVG drawing has no size.")?;
    if pw.max(ph) > side || u64::from(pw) * u64::from(ph) * 4 > memory / 4 {
        return Err(format!(
            "The SVG drawing would be {pw} × {ph} pixels, more than Medley may show here."
        ));
    }
    #[expect(clippy::cast_precision_loss, reason = "pixels")]
    let scale = pw as f32 / tree.size().width();
    let mut pixmap = Pixmap::new(pw, ph).ok_or("The SVG drawing is too large to show.")?;
    resvg::render(
        &tree,
        Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    // The pixels as they are kept, their colours taken back out of the transparency in place.
    let mut pixels = pixmap.take();
    for pixel in pixels.as_chunks_mut::<4>().0 {
        let alpha = u16::from(pixel[3]);
        if alpha > 0 && alpha < 255 {
            for colour in &mut pixel[..3] {
                *colour =
                    u8::try_from((u16::from(*colour) * 255 + alpha / 2) / alpha).unwrap_or(u8::MAX);
            }
        }
    }
    RgbaImage::from_raw(pw, ph, pixels)
        .map(DynamicImage::ImageRgba8)
        .ok_or_else(|| "The SVG drawing could not be drawn.".into())
}

/// The drawing read: a gzipped one unpacked within a limit first.
fn tree(bytes: &[u8]) -> Result<usvg::Tree, String> {
    let unpacked;
    let bytes = if bytes.starts_with(&[0x1f, 0x8b]) {
        use std::io::Read;
        let mut out = Vec::new();
        flate2::read::GzDecoder::new(bytes)
            .take(UNPACKED + 1)
            .read_to_end(&mut out)
            .map_err(|e| format!("The SVGZ drawing could not be unpacked: {e}"))?;
        if out.len() as u64 > UNPACKED {
            return Err("The SVGZ drawing unpacks to too much.".into());
        }
        unpacked = out;
        unpacked.as_slice()
    } else {
        bytes
    };
    usvg::Tree::from_data(bytes, &options())
        .map_err(|e| format!("The SVG drawing could not be read: {e}"))
}

/// The size a drawing is drawn at: its own, made at least [`DRAWN_AT_LEAST`] and at most
/// [`DRAWN_AT_MOST`] pixels on its longer side.
fn drawn_size(tree: &usvg::Tree) -> Option<(u32, u32)> {
    let size = tree.size();
    let (w, h) = (size.width(), size.height());
    let longest = w.max(h);
    if !(longest.is_finite() && longest > 0.0) {
        return None;
    }
    let scale = longest.clamp(DRAWN_AT_LEAST, DRAWN_AT_MOST) / longest;
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "pixels"
    )]
    Some((
        ((w * scale).round() as u32).max(1),
        ((h * scale).round() as u32).max(1),
    ))
}

/// How drawings are read: pictures only from inside the file, and none larger than
/// [`HELD_PIXELS`] or gzipped; text in the system's fonts.
fn options() -> Options<'static> {
    static FONT_DATABASE: OnceLock<(Arc<fontdb::Database>, String)> = OnceLock::new();
    let (fonts, family) = FONT_DATABASE.get_or_init(|| {
        let mut database = fontdb::Database::new();
        for path in FONTS {
            if let Ok(data) = std::fs::read(path) {
                database.load_font_data(data);
            }
        }
        let family = database
            .faces()
            .next()
            .and_then(|face| face.families.first())
            .map_or_else(|| "DejaVu Sans".to_owned(), |(name, _)| name.clone());
        database.set_sans_serif_family(&family);
        (Arc::new(database), family)
    });
    let held = ImageHrefResolver::default_data_resolver();
    Options {
        font_family: family.clone(),
        fontdb: fonts.clone(),
        image_href_resolver: ImageHrefResolver {
            resolve_data: Box::new(move |kind, data, options| {
                let small = super::picture::size(&data)
                    .is_some_and(|(w, h)| u64::from(w) * u64::from(h) <= HELD_PIXELS);
                // A drawing held inside is read with these same options; a gzipped one is not.
                let drawing = !data.starts_with(&[0x1f, 0x8b]) && is_svg(&data);
                if small || drawing {
                    held(kind, data, options)
                } else {
                    None
                }
            }),
            resolve_string: Box::new(|_, _| None),
        },
        ..Options::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::GenericImageView;

    const DRAWING: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20">
        <rect x="0" y="0" width="20" height="20" fill="#ff0000"/>
        <image href="/usr/share/icons/hicolor/48x48/apps/medley.png" x="20" y="0" width="20" height="20"/>
    </svg>"##;

    #[test]
    fn a_drawing_is_shown_large_and_sharp_with_its_transparency() {
        assert!(is_svg(DRAWING.as_bytes()));
        assert!(!is_svg(b"\x89PNG\r\n"));
        assert_eq!(
            size(DRAWING.as_bytes()),
            Some((1024, 512)),
            "the size it is drawn at"
        );
        let picture = decode(DRAWING.as_bytes(), 16384, 1 << 30).unwrap();
        assert_eq!(
            picture.dimensions(),
            (1024, 512),
            "a small drawing drawn larger"
        );
        assert_eq!(picture.get_pixel(100, 100).0, [255, 0, 0, 255]);
        // The picture named by a path is not read: its place stays see-through.
        assert_eq!(picture.get_pixel(900, 100).0[3], 0);
        assert!(
            decode(DRAWING.as_bytes(), 200, 1 << 30).is_err(),
            "larger than the side asked for"
        );
        // A gzipped drawing that unpacks to too much is refused before it is read.
        let mut bomb = Vec::new();
        {
            use std::io::Write;
            let mut packer = flate2::write::GzEncoder::new(&mut bomb, flate2::Compression::best());
            packer
                .write_all(b"<svg xmlns=\"http://www.w3.org/2000/svg\">")
                .unwrap();
            packer.write_all(&vec![b' '; 40 * 1024 * 1024]).unwrap();
            packer.finish().unwrap();
        }
        assert!(
            decode(&bomb, 4096, 1 << 30)
                .unwrap_err()
                .contains("too much")
        );
        assert!(decode(b"<svg", 100, 1 << 20).is_err());
    }
}
