//! Every piece of metadata a JPEG or PNG keeps that Medley can write, for Edit metadata's All
//! tags: each tag of the camera data (EXIF), each XMP property with a value, the JPEG comment
//! and the PNG text chunks. A change rewrites only what it touches; the image data is copied
//! byte for byte and the camera maker's own notes are left out of a copy, as Edit metadata's
//! other tabs leave them. A value that would not survive being shown and written back whole
//! is listed but not editable.
use super::{annotate, container, exif, xmp_list};
use std::ops::Range;

/// Where a value lives, which a change writes back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Key {
    /// A tag of the camera data: its directory, number, TIFF type and number of values.
    Exif(exif::Dir, u16, u16, u32),
    /// An XMP property, by where its value lies in the packet.
    Xmp(Range<usize>),
    /// The JPEG comment, made when there is none.
    Comment,
    /// A note on values that stay as they are, such as camera data Medley cannot rewrite.
    Note,
    /// A PNG text chunk, by its place among the chunks.
    PngText(usize),
}

/// One value as the list shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    /// What kind of metadata it is, such as `EXIF · GPS` or `XMP`.
    pub group: String,
    pub name: String,
    pub value: String,
    pub editable: bool,
    pub key: Key,
}

/// The standard a value belongs to, as Edit metadata's tabs part them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standard {
    Exif,
    Xmp,
    /// Neither: the JPEG comment, PNG text.
    Other,
}

impl Item {
    /// The standard the value belongs to.
    pub fn standard(&self) -> Standard {
        match &self.key {
            Key::Exif(..) => Standard::Exif,
            Key::Xmp(_) => Standard::Xmp,
            Key::Note if self.group.starts_with("EXIF") => Standard::Exif,
            Key::Note if self.group.starts_with("XMP") => Standard::Xmp,
            Key::Comment | Key::PngText(_) | Key::Note => Standard::Other,
        }
    }
}

/// Every value of `path`'s metadata to look at, by the standard it belongs to, from the bytes
/// shown of it: a JPEG's or a PNG's of all three standards, and the camera data of a TIFF and
/// of most camera raw files. A standard Medley does not read in the format is left out.
pub fn view(path: &std::path::Path, bytes: &[u8]) -> Vec<(Standard, Vec<Item>)> {
    let camera = |block: &[u8]| vec![(Standard::Exif, exif_items(block))];
    if super::raw::is_raw(path) {
        return super::raw::exif_block(path)
            .map(|block| camera(&block))
            .unwrap_or_default();
    }
    if matches!(bytes.get(..4), Some(b"II*\0" | b"MM\0*")) {
        return camera(bytes);
    }
    if !super::picture::is_own(path) || !(container::is_jpeg(bytes) || container::is_png(bytes)) {
        return Vec::new();
    }
    let mut items = read(bytes);
    // Edit metadata's empty row to type a comment into.
    items.retain(|item| item.key != Key::Comment || !item.value.is_empty());
    [Standard::Exif, Standard::Xmp, Standard::Other]
        .into_iter()
        .map(|standard| {
            let of = items.iter().filter(|item| item.standard() == standard);
            (standard, of.cloned().collect())
        })
        .collect()
}

/// The longest JPEG comment or PNG text shown, in bytes; a longer one stays as it is.
const MOST_TEXT: usize = 4096;

/// Every value the file holds that the list shows, camera data first.
pub fn read(bytes: &[u8]) -> Vec<Item> {
    let mut items = Vec::new();
    let note = |group: &str, value: &str| Item {
        group: group.into(),
        name: "Note".into(),
        value: value.into(),
        editable: false,
        key: Key::Note,
    };
    if let Some(block) = container::exif_block(bytes) {
        if !exif::readable(block) {
            items.push(note(
                "EXIF",
                "Medley cannot rewrite this camera data safely, so its tags stay as they are.",
            ));
        }
        items.extend(exif_items(block));
    }
    if let Some(packet) = annotate::own_xmp(bytes) {
        // A PNG that also keeps XMP compressed is not written, nor a packet that is not all
        // UTF-8, which a rewrite would change elsewhere; its properties show as they are.
        let writable = !(container::is_png(bytes) && annotate::unreadable_xmp(bytes))
            && !packet.contains('\u{FFFD}');
        match xmp_list::properties(&packet) {
            Some(properties) => {
                for property in properties {
                    items.push(Item {
                        group: "XMP".into(),
                        name: property.path,
                        editable: writable && !property.value.contains(['\n', '\r']),
                        value: property.value,
                        key: Key::Xmp(property.at),
                    });
                }
            }
            None => items.push(note(
                "XMP",
                "Medley does not follow this XMP's form, so it stays as it is.",
            )),
        }
    } else if container::is_png(bytes) && annotate::unreadable_xmp(bytes) {
        items.push(note(
            "XMP",
            "This PNG keeps its XMP compressed or in an older form, which stays as it is.",
        ));
    }
    if container::is_jpeg(bytes) {
        items.extend(comments(bytes));
    }
    if let Ok((chunks, _)) = container::png_chunks(bytes) {
        for (place, chunk) in chunks.iter().enumerate() {
            if let Some((name, value, editable)) = png_text(chunk) {
                items.push(Item {
                    group: "PNG text".into(),
                    name,
                    value,
                    editable,
                    key: Key::PngText(place),
                });
            }
        }
    }
    items
}

/// The file with the changed values written: each change names an item of `read(bytes)` by its
/// place, with the item as it was shown, which must still be what the file holds. A value that
/// does not read for its tag, or metadata that cannot be rewritten safely, writes nothing.
pub fn write(bytes: &[u8], changes: &[(usize, Item, String)]) -> Result<Vec<u8>, String> {
    let items = read(bytes);
    let mut set = Vec::new();
    let mut xmp = Vec::new();
    let mut comment = None;
    let mut texts = Vec::new();
    for (place, shown, value) in changes {
        if items.get(*place) != Some(shown) {
            return Err("The file changed since its tags were read; nothing was written.".into());
        }
        if !shown.editable {
            return Err(format!(
                "{} cannot be changed; nothing was written.",
                shown.name
            ));
        }
        if *value == shown.value {
            continue;
        }
        match &shown.key {
            Key::Exif(dir, tag, kind, count) => {
                let value = exif::value_of(*tag, *kind, *count, &shown.value, value)
                    .map_err(|error| format!("{}: {error} Nothing was written.", shown.name))?;
                set.push((*dir, *tag, value));
            }
            Key::Xmp(at) => xmp.push((at.clone(), value.clone())),
            Key::Comment => comment = Some(exif::tidy(value).unwrap_or_default()),
            Key::PngText(place) => texts.push((*place, value.clone())),
            Key::Note => {}
        }
    }
    // The PNG texts first, while the chunks keep the places they were read at; the camera
    // data last, which may move chunks and segments.
    let packet = annotate::own_xmp(bytes);
    let mut out = bytes.to_vec();
    if !texts.is_empty() {
        out = with_png_texts(&out, &texts)?;
    }
    if let Some(text) = comment {
        out = with_comment(&out, &text)?;
    }
    if !xmp.is_empty() {
        // The ranges point into the packet the list was read from, which must still be the one.
        let packet = packet
            .filter(|packet| annotate::own_xmp(&out).as_ref() == Some(packet))
            .ok_or("The XMP changed meanwhile; nothing was written.")?;
        let packet = xmp_list::with_values(&packet, &xmp);
        out = super::carry::xmp_into(&out, &packet)
            .ok_or("The XMP would not fit in one JPEG segment.")?;
    }
    annotate::with_exif(&out, &set, false)
}

/// Every tag of a block of camera data.
fn exif_items(block: &[u8]) -> Vec<Item> {
    exif::listing(block)
        .into_iter()
        .map(|tag| Item {
            group: format!("EXIF · {}", dir_name(tag.dir)),
            name: tag.name,
            value: tag.value,
            editable: tag.editable,
            key: Key::Exif(tag.dir, tag.tag, tag.kind, tag.count),
        })
        .collect()
}

/// A directory's name as the list shows it.
fn dir_name(dir: exif::Dir) -> &'static str {
    match dir {
        exif::Dir::Main => "Image",
        exif::Dir::Exif => "Exif",
        exif::Dir::Gps => "GPS",
        exif::Dir::Interop => "Interoperability",
        exif::Dir::Thumbnail => "Thumbnail",
    }
}

/// The JPEG's comments: one row to type into when there is none or one that shows whole, else
/// each comment as it is, since writing one would take the others out.
fn comments(bytes: &[u8]) -> Vec<Item> {
    let found: Vec<&[u8]> = container::jpeg_parts(bytes)
        .map(|parts| {
            parts
                .into_iter()
                .filter_map(|part| match part {
                    container::Part::Segment {
                        marker: 0xFE,
                        payload,
                        ..
                    } => Some(payload),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default();
    let row = |name: String, value: String, editable: bool| Item {
        group: "JPEG comment".into(),
        name,
        value,
        editable,
        key: Key::Comment,
    };
    match found.as_slice() {
        [] => vec![row("Comment".into(), String::new(), true)],
        [one] => {
            let text = std::str::from_utf8(one).ok().filter(|text| {
                one.len() <= MOST_TEXT && exif::tidy(text).as_deref() == Some(*text)
            });
            match text {
                Some(text) => vec![row("Comment".into(), text.to_owned(), true)],
                None => vec![row("Comment".into(), shown_text(one), false)],
            }
        }
        many => many
            .iter()
            .enumerate()
            .map(|(n, text)| row(format!("Comment {}", n + 1), shown_text(text), false))
            .collect(),
    }
}

/// Text that stays as it is, for showing: at most `MOST_TEXT` bytes, any code read as UTF-8.
fn shown_text(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(&bytes[..bytes.len().min(MOST_TEXT)]).into_owned();
    if bytes.len() > MOST_TEXT {
        format!("{text}… ({} bytes)", bytes.len())
    } else {
        text
    }
}

/// A PNG text chunk's keyword, text and whether it can be changed: tEXt and an uncompressed
/// iTXt can, when their text shows whole; compressed text shows as such. XMP, which an iTXt
/// chunk also holds, is listed as XMP, and a chunk named so stays as it is.
fn png_text(chunk: &container::Chunk<'_>) -> Option<(String, String, bool)> {
    let text = container::png_text(chunk)?;
    let keyword = latin1(text.keyword);
    if &chunk.kind == b"iTXt" && text.keyword == b"XML:com.adobe.xmp" {
        return None;
    }
    if text.compressed {
        return Some((keyword, "(compressed text)".into(), false));
    }
    // A text of several lines shows on one, so it stays as it is.
    let fits = text.text.len() <= MOST_TEXT
        && text.keyword != b"XML:com.adobe.xmp"
        && !text.text.iter().any(|b| matches!(b, b'\n' | b'\r'));
    match &chunk.kind {
        b"tEXt" => Some((keyword, latin1(text.text), fits)),
        _ => match std::str::from_utf8(text.text) {
            Ok(value) => Some((keyword, value.to_owned(), fits)),
            Err(_) => Some((keyword, shown_text(text.text), false)),
        },
    }
}

fn latin1(bytes: &[u8]) -> String {
    bytes.iter().map(|b| char::from(*b)).collect()
}

/// The JPEG with one comment segment holding `text`, after its application segments, in place
/// of the one it had; an empty text takes the comment out.
fn with_comment(bytes: &[u8], text: &str) -> Result<Vec<u8>, String> {
    let parts = container::jpeg_parts(bytes)?;
    let payload = text.as_bytes();
    if payload.len() > 65_533 {
        return Err("The comment is longer than a JPEG segment holds.".into());
    }
    let mut segment = vec![0xFF, 0xFE];
    segment.extend_from_slice(
        &u16::try_from(payload.len() + 2)
            .unwrap_or(u16::MAX)
            .to_be_bytes(),
    );
    segment.extend_from_slice(payload);
    let mut out = vec![0xFF, 0xD8];
    let mut placed = text.is_empty();
    for part in parts {
        let raw = match part {
            container::Part::Segment { marker: 0xFE, .. } => continue,
            container::Part::Segment { marker, raw, .. } => {
                // The comment goes before the first segment that is no application segment.
                if !placed && !(0xE0..=0xEF).contains(&marker) {
                    out.extend_from_slice(&segment);
                    placed = true;
                }
                raw
            }
            container::Part::Scan(raw)
            | container::Part::Standalone(raw)
            | container::Part::End(raw)
            | container::Part::Trailer(raw) => raw,
        };
        out.extend_from_slice(raw);
    }
    if !placed {
        return Err("The JPEG has no image segments for the comment to go before.".into());
    }
    Ok(out)
}

/// The PNG with the chunks at the given places holding new texts, everything before each text
/// kept: an iTXt keeps its language and translated keyword, a tEXt stays one while Latin-1
/// holds the text and becomes an uncompressed iTXt otherwise. An empty text takes the chunk
/// out.
fn with_png_texts(bytes: &[u8], texts: &[(usize, String)]) -> Result<Vec<u8>, String> {
    let (chunks, rest) = container::png_chunks(bytes)?;
    let mut out = bytes[..8].to_vec();
    for (place, chunk) in chunks.iter().enumerate() {
        let Some((_, text)) = texts.iter().find(|(at, _)| *at == place) else {
            out.extend_from_slice(chunk.raw);
            continue;
        };
        if text.is_empty() {
            continue;
        }
        let parts = container::png_text(chunk).ok_or("A PNG text chunk changed meanwhile.")?;
        let mut data = chunk.data[..parts.start].to_vec();
        let latin: Option<Vec<u8>> = text.chars().map(|c| u8::try_from(c).ok()).collect();
        let kind = match (&chunk.kind, latin) {
            (b"tEXt", Some(latin)) => {
                data.extend(latin);
                *b"tEXt"
            }
            (b"tEXt", None) => {
                // The keyword, then uncompressed, no language and no translated keyword.
                data.extend_from_slice(&[0, 0, 0, 0]);
                data.extend_from_slice(text.as_bytes());
                *b"iTXt"
            }
            _ => {
                data.extend_from_slice(text.as_bytes());
                *b"iTXt"
            }
        };
        out.extend(container::png_chunk(&kind, &data)?);
    }
    out.extend_from_slice(rest);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A small JPEG with camera data holding a description and an orientation.
    fn jpeg() -> Vec<u8> {
        let image = image::RgbImage::from_pixel(8, 8, image::Rgb([120, 40, 200]));
        let mut plain = std::io::Cursor::new(Vec::new());
        image
            .write_to(&mut plain, image::ImageFormat::Jpeg)
            .unwrap();
        let block = exif::rebuild_setting(
            exif::EMPTY,
            |_, _| true,
            &[
                (exif::Dir::Main, 0x010E, exif::Value::Text("Sea".into())),
                (exif::Dir::Main, 0x0112, exif::Value::Typed(3, vec![0, 1])),
            ],
        )
        .unwrap();
        super::super::carry::into(plain.get_ref(), &block).unwrap()
    }

    /// The changes naming each item by its name, with the item as shown.
    fn changes(items: &[Item], new: &[(&str, &str)]) -> Vec<(usize, Item, String)> {
        new.iter()
            .map(|(name, value)| {
                let place = items.iter().position(|i| i.name == *name).unwrap();
                (place, items[place].clone(), (*value).to_owned())
            })
            .collect()
    }

    fn value(items: &[Item], name: &str) -> String {
        items.iter().find(|i| i.name == name).unwrap().value.clone()
    }

    #[test]
    fn a_tiff_shows_its_camera_data_and_a_jpeg_all_three_standards() {
        let written = |format| {
            let mut bytes = std::io::Cursor::new(Vec::new());
            image::DynamicImage::new_rgb8(4, 3)
                .write_to(&mut bytes, format)
                .unwrap();
            bytes.into_inner()
        };
        let tiff = view(
            std::path::Path::new("scan.tif"),
            &written(image::ImageFormat::Tiff),
        );
        assert_eq!(tiff.len(), 1);
        assert_eq!(tiff[0].0, Standard::Exif);
        assert!(!tiff[0].1.is_empty());
        let jpeg = view(
            std::path::Path::new("photo.jpg"),
            &written(image::ImageFormat::Jpeg),
        );
        assert_eq!(jpeg.len(), 3);
        assert!(jpeg.iter().all(|(_, items)| items.is_empty()), "{jpeg:?}");
    }

    #[test]
    fn every_tag_lists_and_a_change_writes_it_alone() {
        let bytes = jpeg();
        let items = read(&bytes);
        assert_eq!(value(&items, "ImageDescription"), "Sea");
        assert_eq!(value(&items, "Orientation"), "1");
        let changed = write(
            &bytes,
            &changes(
                &items,
                &[
                    ("ImageDescription", "Sky"),
                    ("Orientation", "6"),
                    ("Comment", "Kept"),
                ],
            ),
        )
        .unwrap();
        let again = read(&changed);
        assert_eq!(value(&again, "ImageDescription"), "Sky");
        assert_eq!(value(&again, "Orientation"), "6");
        assert_eq!(value(&again, "Comment"), "Kept");
        assert!(
            image::load_from_memory(&changed).is_ok(),
            "the image still reads"
        );
    }

    /// As Edit metadata saves: a value of the list, then only the fields the person changed in
    /// the form, so a field left alone never undoes the value changed in the list.
    #[test]
    fn values_then_only_changed_fields_go_into_one_copy() {
        let bytes = jpeg();
        let items = read(&bytes);
        assert!(
            items
                .iter()
                .all(|item| item.standard() == Standard::Exif || item.key == Key::Comment)
        );
        let opened = annotate::read(&bytes).unwrap().exif;
        let changed = write(&bytes, &changes(&items, &[("ImageDescription", "Sky")])).unwrap();
        // The form: only the author typed; its description still "Sea", as it was opened.
        let now = annotate::Fields {
            author: "Ann".into(),
            ..opened.clone()
        };
        let base = annotate::fields_in(&changed, annotate::Target::Exif).unwrap();
        let merged = annotate::Fields::with_changes(&base, &now, &opened);
        let both = annotate::write_to(&changed, &merged, annotate::Target::Exif).unwrap();
        let read_back = read(&both);
        assert_eq!(
            value(&read_back, "ImageDescription"),
            "Sky",
            "the list's value kept"
        );
        assert_eq!(value(&read_back, "Artist"), "Ann", "and the field changed");
    }

    #[test]
    fn a_value_that_does_not_read_or_a_changed_file_writes_nothing() {
        let bytes = jpeg();
        let items = read(&bytes);
        assert!(write(&bytes, &changes(&items, &[("Orientation", "sideways")])).is_err());
        // Shown from another state of the file: the item at that place differs now.
        let mut stale = changes(&items, &[("ImageDescription", "Sky")]);
        stale[0].1.value = "Lake".into();
        assert!(write(&bytes, &stale).is_err());
    }

    #[test]
    fn png_texts_keep_their_kind_and_language() {
        let image = image::RgbImage::from_pixel(4, 4, image::Rgb([1, 2, 3]));
        let mut plain = std::io::Cursor::new(Vec::new());
        image.write_to(&mut plain, image::ImageFormat::Png).unwrap();
        let (chunks, rest) = container::png_chunks(plain.get_ref()).unwrap();
        let mut png = plain.get_ref()[..8].to_vec();
        png.extend_from_slice(chunks[0].raw);
        png.extend(container::png_chunk(b"tEXt", b"Title\0Sea").unwrap());
        let author = [
            b"Author\0\0\0ru\0".as_slice(),
            "Автор".as_bytes(),
            b"\0Anna",
        ]
        .concat();
        png.extend(container::png_chunk(b"iTXt", &author).unwrap());
        for chunk in &chunks[1..] {
            png.extend_from_slice(chunk.raw);
        }
        png.extend_from_slice(rest);
        let items = read(&png);
        let changed = write(
            &png,
            &changes(&items, &[("Title", "Sky"), ("Author", "Анна")]),
        )
        .unwrap();
        let (chunks, _) = container::png_chunks(&changed).unwrap();
        let title = chunks
            .iter()
            .find(|c| c.data.starts_with(b"Title\0"))
            .unwrap();
        assert_eq!(&title.kind, b"tEXt");
        let author = chunks
            .iter()
            .find(|c| c.data.starts_with(b"Author\0"))
            .unwrap();
        assert_eq!(&author.kind, b"iTXt");
        assert!(
            author.data.windows(3).any(|w| w == b"ru\0"),
            "the language stays"
        );
        assert_eq!(value(&read(&changed), "Author"), "Анна");
    }
}
