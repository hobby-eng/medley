//! Font files (TrueType, OpenType and their collections) shown as a picture of their letters:
//! samples in the scripts the font draws, at four sizes, black on white, drawn as Add text draws
//! (`text`). A collection shows its first face. A font from a folder is a file from anywhere,
//! and a font can be made to make its reader work without end, so the sheet is drawn by Medley
//! run again for it alone (`platform::helper`), with little time and memory, never in Medley's
//! own process.
use super::text::{Style, TextMark, draw_onto};
use ab_glyph::{Font, FontRef};
use image::{DynamicImage, RgbImage};
use std::path::Path;
use std::sync::Arc;

/// File name extensions of fonts, in lowercase.
pub const EXTENSIONS: &[&str] = &["ttf", "otf", "ttc"];

/// The picture's width and height.
pub const SIZE: (u32, u32) = (1600, 1000);

/// The most bytes a font file may have.
const LIMIT: u64 = 64 * 1024 * 1024;

/// What the helper process is asked with: this, then the font's path.
pub const HELPER: &str = "--font-sheet";

/// Samples of each script; the first two the font draws whole are shown.
const SAMPLES: &[&str] = &[
    "The quick brown fox jumps over the lazy dog",
    "Съешь же ещё этих мягких французских булок",
    "Ξεσκεπάζω την ψυχοφθόρα βδελυγμία",
    "永字八法 天地玄黄 宇宙洪荒",
    "いろはにほへと ちりぬるを わかよたれそ",
    "다람쥐 헌 쳇바퀴에 타고파",
];

/// Whether the path names a font file.
pub fn is_font(path: &Path) -> bool {
    crate::files::extension_of(path)
        .is_some_and(|extension| EXTENSIONS.contains(&extension.as_str()))
}

/// The picture of the font at `path`, as PNG, drawn by the helper process.
pub fn preview(path: &Path) -> Result<Vec<u8>, String> {
    let path = std::path::absolute(path).map_err(|e| e.to_string())?;
    crate::platform::helper(&[HELPER.as_ref(), path.as_os_str()])
}

/// The helper process's work: the sheet of the font at `path` written as PNG to its output.
pub fn serve(path: &Path) -> Result<(), String> {
    use std::io::Write;
    let bytes = crate::files::read_head(path, LIMIT + 1)?;
    if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > LIMIT {
        return Err(format!(
            "{} is larger than a font Medley shows.",
            crate::files::label(path)
        ));
    }
    let mut png = Vec::new();
    sheet(Arc::new(bytes))?
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    std::io::stdout()
        .lock()
        .write_all(&png)
        .map_err(|e| e.to_string())
}

/// The lines the sheet shows: the first two samples the font draws whole, else the first
/// letters it has; and its digits where it has them.
fn lines(font: &FontRef<'_>) -> Vec<String> {
    let drawn = |text: &str| {
        text.chars()
            .filter(|c| !c.is_whitespace())
            .all(|c| font.glyph_id(c).0 != 0)
    };
    let mut lines: Vec<String> = SAMPLES
        .iter()
        .filter(|sample| drawn(sample))
        .take(2)
        .map(|sample| (*sample).to_owned())
        .collect();
    if lines.is_empty() {
        // A font of symbols, or of a script without a sample: its first letters.
        let mut own: Vec<char> = font
            .codepoint_ids()
            .map(|(_, c)| c)
            .filter(|c| !c.is_control() && !c.is_whitespace())
            .collect();
        own.sort_unstable();
        own.dedup();
        lines.push(own.into_iter().take(32).collect());
    }
    if drawn("0123456789") {
        lines.push("0123456789".to_owned());
    }
    lines.retain(|line| !line.is_empty());
    lines
}

/// The sheet of samples a font draws.
fn sheet(font: Arc<Vec<u8>>) -> Result<DynamicImage, String> {
    let face = FontRef::try_from_slice_and_index(&font, 0)
        .map_err(|_| "The font could not be read.".to_owned())?;
    let lines = lines(&face);
    if lines.is_empty() {
        return Err("The font draws no letter.".into());
    }
    let mut picture =
        DynamicImage::ImageRgb8(RgbImage::from_pixel(SIZE.0, SIZE.1, image::Rgb([255; 3])));
    // Four sizes, each line a share of the shorter side, from the top down.
    let mut top = 40_000_u32;
    for size in [24_000_u32, 36_000, 52_000, 72_000] {
        for line in &lines {
            let mark = TextMark {
                text: line.clone(),
                size,
                colour: [0, 0, 0],
                opacity: 100,
                place: 0,
                at: Some((30_000, top)),
                shadow: false,
                style: Style::default(),
                font: font.clone(),
                face: 0,
            }
            .checked()?;
            draw_onto(&mut picture, &mark);
            // The height is the shorter side, so a line's size is its share of the height, and
            // lines stand 1.3 of it apart.
            top += size * 13 / 10;
            if top > 960_000 {
                return Ok(picture);
            }
        }
        top += 20_000;
    }
    Ok(picture)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_font_shows_its_letters_and_a_broken_one_says_so() -> Result<(), String> {
        if let Some(usual) = crate::media::text::usual_font() {
            let bytes = std::fs::read(&usual).map_err(|e| e.to_string())?;
            let face = FontRef::try_from_slice(&bytes).map_err(|e| e.to_string())?;
            let shown = lines(&face);
            assert!(shown[0].starts_with("The quick"), "{shown:?}");
            let picture = sheet(Arc::new(bytes))?;
            assert_eq!((picture.width(), picture.height()), SIZE);
            // Letters stand on the white.
            assert!(picture.to_luma8().pixels().any(|pixel| pixel.0[0] < 100));
        }
        assert!(sheet(Arc::new(b"not a font".to_vec())).is_err());
        assert!(is_font(Path::new("/a/Sans.TTF")) && !is_font(Path::new("b.png")));
        Ok(())
    }
}
