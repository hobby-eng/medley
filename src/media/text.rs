//! Image → Add text… and Add watermark…: text laid on the photo, one line or several, in a
//! corner, an edge or the middle, or where it was placed. Its size is a share of the photo's
//! shorter side, so the full photo and its preview look alike; the window shows it as a font
//! size in the photo's pixels. The font is the system's, handed in as its file's bytes, bold or
//! italic made here when the family has no such face, and the lines are aligned left, centred,
//! right or justified, underlined if asked.
use ab_glyph::{Font, FontRef, PxScale, ScaleFont};
use image::{DynamicImage, GenericImage, GenericImageView};
use std::sync::Arc;

/// A font file's bytes and its face in a collection, 0 for a single font.
pub type FontFace = (Arc<Vec<u8>>, u32);

/// The longest text, in characters.
pub const LONGEST: usize = 2000;
/// The most lines.
pub const MOST_LINES: usize = 100;

/// How the lines of a text lie against each other.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    #[default]
    Left,
    Centre,
    Right,
    /// Each line but the last as wide as the widest, its spaces widened.
    Justify,
}

impl Align {
    /// The alignment of the Text tool's choice, 0 Left to 3 Justify.
    pub fn from_index(index: i32) -> Self {
        match index {
            1 => Self::Centre,
            2 => Self::Right,
            3 => Self::Justify,
            _ => Self::Left,
        }
    }
}

/// The text's style: bold, italic and underline, and how its lines are aligned. Bold and italic
/// are made here (`make_bold`, `make_italic`) when the font has no such face.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Style {
    pub underline: bool,
    pub align: Align,
    pub make_bold: bool,
    pub make_italic: bool,
}

/// A text and how it shows.
#[derive(Clone, PartialEq, Eq)]
pub struct TextMark {
    /// One line or several, separated by line breaks.
    pub text: String,
    /// The letters' height in millionths of the photo's shorter side, 500 to 500 000.
    pub size: u32,
    pub colour: [u8; 3],
    /// 1 to 100 percent.
    pub opacity: u8,
    /// 0 top left, 1 top, 2 top right, 3 left, 4 middle, 5 right, 6 bottom left, 7 bottom,
    /// 8 bottom right; used when the text was not placed (`at`).
    pub place: u8,
    /// Where the text's top left corner was placed, in millionths of the photo's width and
    /// height.
    pub at: Option<(u32, u32)>,
    /// A soft dark copy under the text, so it reads on light and dark parts alike.
    pub shadow: bool,
    pub style: Style,
    /// The font file's bytes, and which face of a collection it is, 0 for a single font.
    pub font: Arc<Vec<u8>>,
    pub face: u32,
}

impl std::fmt::Debug for TextMark {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TextMark")
            .field("text", &self.text)
            .field("size", &self.size)
            .field("colour", &self.colour)
            .field("opacity", &self.opacity)
            .field("place", &self.place)
            .field("at", &self.at)
            .field("shadow", &self.shadow)
            .field("style", &self.style)
            .field("font", &self.font.len())
            .field("face", &self.face)
            .finish()
    }
}

impl TextMark {
    /// The font, as its face of a collection.
    fn font_ref(&self) -> Result<FontRef<'_>, ab_glyph::InvalidFont> {
        FontRef::try_from_slice_and_index(&self.font, self.face)
    }

    /// The mark with its numbers in range, or why it cannot be drawn: no text, a control
    /// character other than a line break, a text too long or of too many lines, or a font that
    /// does not read.
    pub fn checked(mut self) -> Result<Self, String> {
        let text: String = self.text.replace("\r\n", "\n").replace('\r', "\n");
        self.text = text
            .lines()
            .map(str::trim_end)
            .collect::<Vec<_>>()
            .join("\n")
            .trim_matches('\n')
            .to_owned();
        if self.text.trim().is_empty() {
            return Err("Type the text to add.".into());
        }
        if self.text.chars().any(|c| c.is_control() && c != '\n') {
            return Err("The text holds a control character.".into());
        }
        if self.text.chars().count() > LONGEST {
            return Err(format!("The text is longer than {LONGEST} characters."));
        }
        if self.text.lines().count() > MOST_LINES {
            return Err(format!("The text has more than {MOST_LINES} lines."));
        }
        let font = self.font_ref().map_err(|_| "The font could not be read.")?;
        // A font whose letters have no height cannot be sized.
        let height = font.height_unscaled();
        // Lines far lower than the font's own measure would make its letters huge.
        let em = font.units_per_em().unwrap_or(1.0);
        if !height.is_finite() || height <= 0.0 || height < em / 4.0 {
            return Err("This font's letters have no height; choose another.".into());
        }
        self.size = self.size.clamp(500, 500_000);
        self.opacity = self.opacity.clamp(1, 100);
        self.place = self.place.min(8);
        self.at = self.at.map(|(x, y)| (x.min(1_000_000), y.min(1_000_000)));
        Ok(self)
    }
}

/// The text laid out on a photo: the font size in pixels, each line's text, left edge and width
/// with what widens each of its spaces, the box's top left corner, width and height, and the
/// line height.
struct Laid<'a> {
    px: f32,
    lines: Vec<(&'a str, f32, f32, f32)>,
    corner: (f32, f32),
    size: (f32, f32),
    step: f32,
}

/// The text's box on a photo of this size, in its pixels: left, top, width and height; `None`
/// when the font does not read.
pub fn bounds(mark: &TextMark, (width, height): (u32, u32)) -> Option<(f32, f32, f32, f32)> {
    let font = mark.font_ref().ok()?;
    let laid = lay(&font, mark, (width, height));
    Some((laid.corner.0, laid.corner.1, laid.size.0, laid.size.1))
}

/// The lines of the text laid out on a photo of this size.
#[expect(
    clippy::cast_precision_loss,
    reason = "photo sizes and positions within an f32's exact range"
)]
fn lay<'a>(font: &FontRef<'_>, mark: &'a TextMark, (width, height): (u32, u32)) -> Laid<'a> {
    let shorter = width.min(height).min(60_000) as f32;
    let margin = (shorter * 0.03).round();
    let mut px = (shorter * mark.size as f32 / 1_000_000.0).max(4.0);
    let lines: Vec<&str> = mark.text.lines().collect();
    let widest = |px: f32| {
        lines
            .iter()
            .map(|line| line_width(font, line, px))
            .fold(0.0, f32::max)
    };
    // The height of a line at `px`, and of the whole text: a line gap is never below none.
    let tall = |px: f32| {
        let scaled = font.as_scaled(PxScale::from(px));
        let gap = scaled.line_gap().max(0.0);
        let step = scaled.ascent() - scaled.descent() + gap;
        (step, step * lines.len() as f32 - gap)
    };
    // In a corner or an edge the text is narrowed until it fits between the margins, across
    // and down.
    if mark.at.is_none() {
        let room_w = (width as f32 - 2.0 * margin).max(1.0);
        let room_h = (height as f32 - 2.0 * margin).max(1.0);
        let wide = widest(px) + slant_room(mark, px);
        let high = tall(px).1;
        let shrink = (room_w / wide.max(f32::EPSILON)).min(room_h / high.max(f32::EPSILON));
        if shrink < 1.0 {
            px = (px * shrink).max(1.0);
        }
    }
    let (step, block_h) = tall(px);
    let block_w = widest(px) + slant_room(mark, px);
    let corner = match mark.at {
        Some((x, y)) => (
            width as f32 * x as f32 / 1_000_000.0,
            height as f32 * y as f32 / 1_000_000.0,
        ),
        None => {
            let column = f32::from(mark.place % 3);
            let row = f32::from(mark.place / 3);
            (
                margin + (width as f32 - 2.0 * margin - block_w) * column / 2.0,
                margin + (height as f32 - 2.0 * margin - block_h) * row / 2.0,
            )
        }
    };
    let last = lines.len().saturating_sub(1);
    let laid = lines
        .iter()
        .enumerate()
        .map(|(n, line)| {
            let natural = line_width(font, line, px);
            let room = block_w - slant_room(mark, px) - natural;
            // Only the spaces between words widen; those at a line's ends stay.
            let spaces = line.trim_matches(' ').matches(' ').count();
            match mark.style.align {
                Align::Justify if n < last && spaces > 0 => {
                    (*line, corner.0, natural + room, room / spaces as f32)
                }
                Align::Centre => (*line, corner.0 + room / 2.0, natural, 0.0),
                Align::Right => (*line, corner.0 + room, natural, 0.0),
                _ => (*line, corner.0, natural, 0.0),
            }
        })
        .collect();
    Laid {
        px,
        lines: laid,
        corner,
        size: (block_w, block_h.max(step)),
        step,
    }
}

/// The share of the font size by which italic made here leans to the right at the top.
const SLANT: f32 = 0.2;

/// The room italic made here takes beyond the letters' own width.
fn slant_room(mark: &TextMark, px: f32) -> f32 {
    if mark.style.make_italic {
        px * SLANT
    } else {
        0.0
    }
}

/// A line's width at `px` pixels.
fn line_width(font: &FontRef<'_>, text: &str, px: f32) -> f32 {
    let scaled = font.as_scaled(PxScale::from(px));
    let mut width = 0.0;
    let mut last = None;
    for c in text.chars() {
        let id = scaled.glyph_id(c);
        if let Some(before) = last {
            width += scaled.kern(before, id);
        }
        width += scaled.h_advance(id);
        last = Some(id);
    }
    width
}

/// The photo with the text drawn on it. Only the pixels under the text change; on a photo of
/// more than eight bits a channel those are written at eight bits.
pub fn draw(image: &DynamicImage, mark: &TextMark) -> DynamicImage {
    let mut out = image.clone();
    draw_onto(&mut out, mark);
    out
}

/// The text drawn onto the photo itself.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "pixel places within the photo"
)]
pub(crate) fn draw_onto(image: &mut DynamicImage, mark: &TextMark) {
    let Ok(font) = mark.font_ref() else {
        return;
    };
    let (width, height) = (image.width(), image.height());
    let laid = lay(&font, mark, (width, height));
    let px = laid.px;
    // Bold made here: the letters laid again a little to the right.
    let thicken = if mark.style.make_bold {
        (px / 28.0).max(1.0)
    } else {
        0.0
    };
    let shadow = if mark.shadow {
        (px / 18.0).max(1.0)
    } else {
        0.0
    };
    // How much of each pixel the text covers, over the text's own box on the photo only.
    let reach = px * 0.5 + thicken + shadow;
    let left = ((laid.corner.0 - reach).floor().max(0.0) as u32).min(width);
    let top = ((laid.corner.1 - reach).floor().max(0.0) as u32).min(height);
    let right = ((laid.corner.0 + laid.size.0 + reach).ceil().max(0.0) as u32).min(width);
    let bottom = ((laid.corner.1 + laid.size.1 + reach).ceil().max(0.0) as u32).min(height);
    if right <= left || bottom <= top {
        return;
    }
    let area = Area {
        left,
        top,
        width: (right - left) as usize,
        height: (bottom - top) as usize,
    };
    let mut cover = vec![0_u8; area.width * area.height];
    let scaled = font.as_scaled(PxScale::from(px));
    for (n, &(line, x, line_w, extra)) in laid.lines.iter().enumerate() {
        let y = laid.corner.1 + laid.step * n as f32;
        let baseline = y + scaled.ascent();
        // A line wholly above or below the photo is not laid at all.
        if y + laid.step + reach < area.top as f32
            || y - reach > (area.top as usize + area.height) as f32
        {
            continue;
        }
        letters(
            &font,
            line,
            px,
            (x, baseline),
            extra,
            mark,
            &area,
            &mut cover,
        );
        if thicken > 0.0 {
            letters(
                &font,
                line,
                px,
                (x + thicken, baseline),
                extra,
                mark,
                &area,
                &mut cover,
            );
        }
        if mark.style.underline && !line.trim().is_empty() {
            let under = baseline + (px * 0.1).max(1.0);
            let thick = (px / 15.0).max(1.0);
            area.fill(&mut cover, (x, under, line_w + thicken, thick));
        }
    }
    let opacity = f32::from(mark.opacity) / 100.0;
    let offset = shadow.round() as i64;
    if mark.shadow {
        area.blend(image, &cover, (offset, offset), [0, 0, 0], opacity * 0.6);
    }
    area.blend(image, &cover, (0, 0), mark.colour, opacity);
}

/// The part of the photo the text may cover, where its coverage is kept.
struct Area {
    left: u32,
    top: u32,
    width: usize,
    height: usize,
}

impl Area {
    /// Coverage at a pixel of the photo, the most of what was laid there.
    fn put(&self, cover: &mut [u8], (x, y): (i64, i64), amount: f32) {
        let (Ok(x), Ok(y)) = (
            usize::try_from(x - i64::from(self.left)),
            usize::try_from(y - i64::from(self.top)),
        ) else {
            return;
        };
        if x >= self.width || y >= self.height {
            return;
        }
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "0 to 255"
        )]
        let value = (amount.clamp(0.0, 1.0) * 255.0).round() as u8;
        let at = y * self.width + x;
        cover[at] = cover[at].max(value);
    }

    /// A rectangle of full coverage: left, top, width and height in the photo's pixels.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "pixel places within the photo"
    )]
    fn fill(&self, cover: &mut [u8], (x, y, w, h): (f32, f32, f32, f32)) {
        // Only the part inside the area is walked.
        let (left, top) = (i64::from(self.left), i64::from(self.top));
        let (right, bottom) = (left + self.width as i64, top + self.height as i64);
        let rows = (y.floor() as i64).max(top)..((y + h).ceil() as i64).min(bottom);
        let columns = (x.floor() as i64).max(left)..((x + w).ceil() as i64).min(right);
        for row in rows {
            for column in columns.clone() {
                self.put(cover, (column, row), 1.0);
            }
        }
    }

    /// The coverage laid on the photo in a colour, moved by `offset` pixels.
    fn blend(
        &self,
        image: &mut DynamicImage,
        cover: &[u8],
        offset: (i64, i64),
        colour: [u8; 3],
        opacity: f32,
    ) {
        let (photo_w, photo_h) = (i64::from(image.width()), i64::from(image.height()));
        for y in 0..self.height {
            for x in 0..self.width {
                let amount = cover[y * self.width + x];
                if amount == 0 {
                    continue;
                }
                let px = i64::from(self.left) + x as i64 + offset.0;
                let py = i64::from(self.top) + y as i64 + offset.1;
                if px < 0 || py < 0 || px >= photo_w || py >= photo_h {
                    continue;
                }
                let (Ok(px), Ok(py)) = (u32::try_from(px), u32::try_from(py)) else {
                    continue;
                };
                let alpha = f32::from(amount) / 255.0 * opacity;
                // The text laid over the pixel, so a clear pixel takes the text's colour.
                let pixel = image.get_pixel(px, py);
                image.put_pixel(px, py, super::draw::over(pixel, colour, alpha));
            }
        }
    }
}

/// Lays a line's letters into the coverage, the baseline's left end at `at`, each space widened
/// by `extra`; italic made here leans each row by its height over the baseline.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::too_many_arguments,
    reason = "pixel places; the letters' own settings"
)]
fn letters(
    font: &FontRef<'_>,
    text: &str,
    px: f32,
    at: (f32, f32),
    extra: f32,
    mark: &TextMark,
    area: &Area,
    cover: &mut [u8],
) {
    let scaled = font.as_scaled(PxScale::from(px));
    let lean = if mark.style.make_italic { SLANT } else { 0.0 };
    let mut caret = at.0;
    let mut last = None;
    // Spaces widen only once a word has begun, as `lay` counts them.
    let mut begun = false;
    for c in text.chars() {
        let id = scaled.glyph_id(c);
        if let Some(before) = last {
            caret += scaled.kern(before, id);
        }
        let glyph = id.with_scale_and_position(px, ab_glyph::point(caret, at.1));
        caret += scaled.h_advance(id);
        begun |= c != ' ';
        if c == ' ' && begun {
            caret += extra;
        }
        last = Some(id);
        let Some(outline) = font.outline_glyph(glyph) else {
            continue;
        };
        let bounds = outline.px_bounds();
        // A letter wholly outside the area, its lean counted, is not drawn at all.
        let reach = px * lean;
        let (area_left, area_top) = (area.left as f32, area.top as f32);
        if bounds.max.x + reach < area_left
            || bounds.min.x - reach > area_left + area.width as f32
            || bounds.max.y < area_top
            || bounds.min.y > area_top + area.height as f32
            || !bounds.width().is_finite()
            || !bounds.height().is_finite()
            // A letter a font makes far larger than its size is not drawn: drawing it would take
            // memory and time without end.
            || bounds.width() > px * 4.0 + 2.0
            || bounds.height() > px * 4.0 + 2.0
        {
            continue;
        }
        outline.draw(|gx, gy, coverage| {
            let y = bounds.min.y + gy as f32;
            let shift = (at.1 - y) * lean;
            let x = (bounds.min.x + gx as f32 + shift).floor() as i64;
            area.put(cover, (x, y.floor() as i64), coverage);
        });
    }
}

/// Text read on a photo laid over it in other words: each line's area covered in the colour
/// around it, as the photo had it, and written again in a dark or light ink that reads on it, at
/// the line's place, as tall as the line and no wider, in the first of `fonts` that has every
/// letter of it. A line no font can write, or that cannot be drawn, is left as it was; returns
/// how many lines were written, and how many were left.
#[cfg_attr(not(all(feature = "ocr", feature = "translate")), allow(dead_code))]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "sizes and places within the photo"
)]
pub fn over_lines(
    image: &mut DynamicImage,
    lines: &[([u32; 4], String)],
    fonts: &[FontFace],
) -> (usize, usize) {
    let (width, height) = (image.width(), image.height());
    let shorter = f64::from(width.min(height).max(1));
    let mut laid = Vec::new();
    let mut left = 0;
    // First every line's paper and text, from the photo as it was, so that a line's cover never
    // takes the colour of another's new letters.
    for ([x, y, w, h], text) in lines {
        let (x, y) = ((*x).min(width), (*y).min(height));
        let (w, h) = ((*w).min(width - x), (*h).min(height - y));
        let text = text.replace('\n', " ");
        if w == 0 || h == 0 || text.trim().is_empty() {
            continue;
        }
        let Some((font, face)) = fonts.iter().find(|(font, face)| covers(font, *face, &text))
        else {
            left += 1;
            continue;
        };
        let paper = surrounding(image, [x, y, w, h]);
        let light =
            0.299 * f64::from(paper[0]) + 0.587 * f64::from(paper[1]) + 0.114 * f64::from(paper[2]);
        let mut mark = TextMark {
            text,
            size: (f64::from(h) * 0.8 / shorter * 1_000_000.0) as u32,
            colour: if light > 140.0 {
                [20, 20, 20]
            } else {
                [240, 240, 240]
            },
            opacity: 100,
            place: 0,
            at: Some((
                (u64::from(x) * 1_000_000 / u64::from(width.max(1))) as u32,
                (u64::from(y) * 1_000_000 / u64::from(height.max(1))) as u32,
            )),
            shadow: false,
            style: Style::default(),
            font: Arc::clone(font),
            face: *face,
        };
        // As wide as the line read at most: a longer translation is written smaller.
        if let Some((_, _, laid_w, _)) = bounds(&mark, (width, height))
            && laid_w > w as f32
        {
            let scale = (w as f32 / laid_w).max(0.3);
            mark.size = (mark.size as f32 * scale) as u32;
        }
        match mark.checked() {
            Ok(mark) => laid.push(([x, y, w, h], paper, mark)),
            Err(_) => left += 1,
        }
    }
    for ([x, y, w, h], paper, _) in &laid {
        for py in *y..y + h {
            for px in *x..x + w {
                image.put_pixel(px, py, image::Rgba([paper[0], paper[1], paper[2], 255]));
            }
        }
    }
    for (_, _, mark) in &laid {
        draw_onto(image, mark);
    }
    (laid.len(), left)
}

/// Lines read on a photo and what is written over each, a step of the photo's edit.
#[cfg(all(feature = "ocr", feature = "translate"))]
#[derive(Clone, Debug, PartialEq)]
pub struct Overlay {
    /// The longer side of the photo as it was read, in whose pixels the areas are.
    pub read: u32,
    pub lines: Vec<([u32; 4], String)>,
    pub fonts: Vec<FontFace>,
}

#[cfg(all(feature = "ocr", feature = "translate"))]
impl Overlay {
    /// How many lines no font here has the letters of, and how many have words at all.
    pub fn unwritten(&self) -> (usize, usize) {
        let said: Vec<_> = self
            .lines
            .iter()
            .map(|(_, text)| text.replace('\n', " "))
            .filter(|text| !text.trim().is_empty())
            .collect();
        let left = said
            .iter()
            .filter(|text| {
                !self
                    .fonts
                    .iter()
                    .any(|(font, face)| covers(font, *face, text))
            })
            .count();
        (left, said.len())
    }

    /// The photo, or a smaller copy of it, with the lines written over it.
    pub fn draw(&self, image: &DynamicImage) -> DynamicImage {
        let longest = u64::from(image.width().max(image.height()));
        let read = u64::from(self.read.max(1));
        let place = |n: u32| u32::try_from(u64::from(n) * longest / read).unwrap_or(n);
        let lines: Vec<_> = self
            .lines
            .iter()
            .map(|(area, text)| (area.map(place), text.clone()))
            .collect();
        let mut laid = if image.color().has_alpha() {
            DynamicImage::ImageRgba8(image.to_rgba8())
        } else {
            DynamicImage::ImageRgb8(image.to_rgb8())
        };
        over_lines(&mut laid, &lines, &self.fonts);
        laid
    }
}

/// Whether the font, as this face of a collection, has a letter for every character of the
/// text but spaces.
fn covers(font: &[u8], face: u32, text: &str) -> bool {
    FontRef::try_from_slice_and_index(font, face).is_ok_and(|font| {
        text.chars()
            .filter(|c| !c.is_whitespace())
            .all(|c| font.glyph_id(c).0 != 0)
    })
}

/// The colour around an area of the photo: the middle value of each channel over the pixels
/// just outside it, or inside its edge where the photo ends.
fn surrounding(image: &DynamicImage, [x, y, w, h]: [u32; 4]) -> [u8; 3] {
    let (width, height) = (image.width(), image.height());
    let (left, top) = (x.saturating_sub(1), y.saturating_sub(1));
    let (right, bottom) = ((x + w).min(width - 1), (y + h).min(height - 1));
    let mut channels: [Vec<u8>; 3] = [Vec::new(), Vec::new(), Vec::new()];
    let mut take = |px: u32, py: u32| {
        let pixel = image.get_pixel(px, py);
        for (channel, value) in channels.iter_mut().zip(pixel.0) {
            channel.push(value);
        }
    };
    for px in left..=right {
        take(px, top);
        take(px, bottom);
    }
    for py in top..=bottom {
        take(left, py);
        take(right, py);
    }
    channels.map(|mut values| {
        values.sort_unstable();
        values.get(values.len() / 2).copied().unwrap_or(255)
    })
}

/// A font of the system for tests, when one of the usual ones is there.
#[cfg(test)]
pub(crate) fn usual_font() -> Option<std::path::PathBuf> {
    [
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
        "/usr/share/fonts/TTF/DejaVuSans.ttf",
        "/usr/share/fonts/dejavu/DejaVuSans.ttf",
    ]
    .iter()
    .map(std::path::PathBuf::from)
    .find(|path| path.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn font() -> Option<Arc<Vec<u8>>> {
        std::fs::read(usual_font()?).ok().map(Arc::new)
    }

    fn mark(font: Arc<Vec<u8>>, place: u8) -> TextMark {
        TextMark {
            text: "Medley".into(),
            size: 100_000,
            colour: [255, 255, 255],
            opacity: 100,
            place,
            at: None,
            shadow: false,
            style: Style::default(),
            font,
            face: 0,
        }
    }

    fn lit(image: &DynamicImage) -> Vec<(u32, u32)> {
        image
            .to_rgb8()
            .enumerate_pixels()
            .filter(|(_, _, p)| p.0[0] > 100)
            .map(|(x, y, _)| (x, y))
            .collect()
    }

    fn black() -> DynamicImage {
        DynamicImage::ImageRgb8(image::RgbImage::from_pixel(400, 300, image::Rgb([0, 0, 0])))
    }

    #[test]
    fn a_line_read_is_covered_and_written_again_where_it_stands() {
        let Some(font) = font() else {
            return;
        };
        // A light page with a dark bar where a line of text was read.
        let mut photo = image::RgbaImage::from_pixel(200, 80, image::Rgba([250, 248, 240, 255]));
        for y in 30..46 {
            for x in 20..150 {
                photo.put_pixel(x, y, image::Rgba([10, 10, 10, 255]));
            }
        }
        let photo = DynamicImage::ImageRgba8(photo);
        assert_eq!(surrounding(&photo, [20, 30, 130, 16]), [250, 248, 240]);
        let mut laid = photo.clone();
        let (_, left) = over_lines(
            &mut laid,
            &[
                ([20, 30, 130, 16], "Hallo Welt".into()),
                ([20, 60, 100, 10], "\u{4F60}\u{597D}".into()),
            ],
            &[(Arc::clone(&font), 0)],
        );
        assert_eq!(
            left,
            usize::from(!covers(&font, 0, "\u{4F60}\u{597D}")),
            "letters the font lacks"
        );
        let pixel = |x, y| laid.get_pixel(x, y).0;
        // The bar is gone: the page's colour, with dark letters on it.
        let dark = (30..46)
            .flat_map(|y| (20..150).map(move |x| (x, y)))
            .filter(|&(x, y)| pixel(x, y)[0] < 100)
            .count();
        assert!(
            dark > 20 && dark < 130 * 16 / 2,
            "letters, not the bar: {dark}"
        );
        assert_eq!(pixel(5, 5), [250, 248, 240, 255], "the rest stays");
        assert_eq!(
            pixel(160, 38),
            [250, 248, 240, 255],
            "nothing written past the line"
        );
        // A collection holding Chinese letters, where the computer has one, writes the line
        // that the first font could not, digits and all.
        if let Ok(wide) = std::fs::read("/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc") {
            let mut again = photo.clone();
            let (written, left) = over_lines(
                &mut again,
                &[([20, 60, 100, 10], "\u{4F60}\u{597D} 2024".into())],
                &[(Arc::clone(&font), 0), (Arc::new(wide), 2)],
            );
            assert_eq!(
                (written, left),
                (1, 0),
                "the collection's face has the letters"
            );
            assert_ne!(again.to_rgba8(), photo.to_rgba8());
        }
    }

    #[test]
    fn the_text_lands_where_it_is_placed_and_nowhere_else() {
        let Some(font) = font() else {
            return;
        };
        let photo = black();
        let corner = draw(&photo, &mark(font.clone(), 8));
        assert!(
            matches!(corner, DynamicImage::ImageRgb8(_)),
            "no channel added"
        );
        let points = lit(&corner);
        assert!(!points.is_empty());
        assert!(
            points.iter().all(|&(x, y)| x > 200 && y > 200),
            "bottom right"
        );
        let top_left = lit(&draw(&photo, &mark(font.clone(), 0)));
        assert!(
            top_left.iter().all(|&(x, y)| x < 200 && y < 100),
            "top left"
        );
        // Placed with a click: its box starts there.
        let placed = TextMark {
            at: Some((500_000, 500_000)),
            ..mark(font.clone(), 0)
        };
        let points = lit(&draw(&photo, &placed));
        assert!(
            points.iter().all(|&(x, y)| x >= 199 && y >= 149),
            "below and right of the middle"
        );
        let (x, y, ..) = bounds(&placed, (400, 300)).unwrap();
        assert!((x - 200.0).abs() < 0.5 && (y - 150.0).abs() < 0.5);
        // A long line is narrowed to fit between the margins.
        let long = TextMark {
            text: "A rather long line of text that would not fit".into(),
            size: 300_000,
            ..mark(font, 4)
        };
        let points = lit(&draw(&photo, &long));
        let left = points.iter().map(|p| p.0).min().unwrap();
        let right = points.iter().map(|p| p.0).max().unwrap();
        assert!(
            left >= 6 && right < 394,
            "within the margins: {left}..{right}"
        );
    }

    #[test]
    fn lines_align_and_justify() {
        let Some(font) = font() else {
            return;
        };
        let text = "a wide first line\nshort";
        let at = |align| {
            let placed = TextMark {
                text: text.into(),
                at: Some((100_000, 100_000)),
                style: Style {
                    align,
                    ..Style::default()
                },
                ..mark(font.clone(), 0)
            };
            let points = lit(&draw(&black(), &placed));
            // The second line's left and right ends, in the lower half of the text.
            let (_, top, _, h) = bounds(&placed, (400, 300)).unwrap();
            let second: Vec<_> = points
                .iter()
                .filter(|p| p.1 as f32 > top + h * 0.6)
                .collect();
            (
                second.iter().map(|p| p.0).min().unwrap(),
                second.iter().map(|p| p.0).max().unwrap(),
            )
        };
        let (left, _) = at(Align::Left);
        let (_, right) = at(Align::Right);
        let (centre_left, centre_right) = at(Align::Centre);
        assert!(
            left < centre_left && centre_right < right,
            "{left} {centre_left} {centre_right} {right}"
        );
        // Justified, the first line fills the box; the last stays as it is.
        let (justified_left, _) = at(Align::Justify);
        assert_eq!(justified_left, left);
        // An indented line widens only the spaces between its words, so it stays in the box.
        let indented = TextMark {
            text: "a wide first line here\n   two words\nend".into(),
            at: Some((100_000, 100_000)),
            style: Style {
                align: Align::Justify,
                ..Style::default()
            },
            ..mark(font.clone(), 0)
        };
        let (x, top, w, h) = bounds(&indented, (400, 300)).unwrap();
        // The second line, in the middle third of the box: its first word near the left, its
        // last reaching the right.
        let second: Vec<u32> = lit(&draw(&black(), &indented))
            .iter()
            .filter(|p| (p.1 as f32) > top + h * 0.4 && (p.1 as f32) < top + h * 0.6)
            .map(|p| p.0)
            .collect();
        let (first, last) = (
            *second.iter().min().expect("the second line shows"),
            *second.iter().max().unwrap(),
        );
        assert!(
            (first as f32) < x + w / 3.0 && (last as f32) > x + w - 4.0,
            "{first}..{last} in {x} + {w}"
        );
    }

    #[test]
    fn underline_bold_and_italic_show() {
        let Some(font) = font() else {
            return;
        };
        let plain = mark(font.clone(), 4);
        let count = |style| {
            lit(&draw(
                &black(),
                &TextMark {
                    style,
                    ..plain.clone()
                },
            ))
            .len()
        };
        let base = count(Style::default());
        assert!(
            count(Style {
                underline: true,
                ..Style::default()
            }) > base
        );
        assert!(
            count(Style {
                make_bold: true,
                ..Style::default()
            }) > base
        );
        let leaned = lit(&draw(
            &black(),
            &TextMark {
                style: Style {
                    make_italic: true,
                    ..Style::default()
                },
                ..plain.clone()
            },
        ));
        assert_ne!(leaned, lit(&draw(&black(), &plain)));
    }

    #[test]
    fn text_on_a_clear_photo_keeps_its_colour() {
        let Some(font) = font() else {
            return;
        };
        let clear = DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
            300,
            200,
            image::Rgba([0, 0, 0, 0]),
        ));
        let faint = TextMark {
            opacity: 40,
            ..mark(font, 4)
        };
        let drawn = draw(&clear, &faint).to_rgba8();
        let solid: Vec<_> = drawn.pixels().filter(|p| p.0[3] >= 100).collect();
        assert!(!solid.is_empty());
        assert!(
            solid.iter().all(|p| p.0[..3] == [255, 255, 255]),
            "white, not grey"
        );
    }

    #[test]
    fn a_mark_is_checked_before_it_is_drawn() {
        let Some(font) = font() else {
            return;
        };
        assert!(mark(font.clone(), 0).checked().is_ok());
        let empty = TextMark {
            text: " \n ".into(),
            ..mark(font.clone(), 0)
        };
        assert!(empty.checked().is_err());
        let lines = TextMark {
            text: "a\r\nb".into(),
            ..mark(font.clone(), 0)
        }
        .checked()
        .unwrap();
        assert_eq!(lines.text, "a\nb", "several lines are text too");
        let broken = TextMark {
            text: "a\tb".into(),
            ..mark(font.clone(), 0)
        };
        assert!(broken.checked().is_err());
        let wild = TextMark {
            size: 9_000_000,
            opacity: 0,
            place: 40,
            at: Some((5_000_000, 3)),
            ..mark(font, 0)
        }
        .checked()
        .unwrap();
        assert_eq!(
            (wild.size, wild.opacity, wild.place, wild.at),
            (500_000, 1, 8, Some((1_000_000, 3)))
        );
        let no_font = TextMark {
            font: Arc::new(vec![1, 2, 3]),
            ..mark(Arc::new(Vec::new()), 0)
        };
        assert!(no_font.checked().is_err());
    }
}
