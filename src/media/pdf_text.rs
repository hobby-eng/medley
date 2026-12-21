//! A searchable PDF: the text read from each page's picture laid on the page as text that is not
//! drawn, in the place and size of each line read, so that a reader finds, chooses and copies it
//! while the page looks as before. The text uses a font named but not embedded, whose codes are
//! the letters' own Unicode values, which its `ToUnicode` map gives back. The layer is an update
//! added to the end of the document: every byte of the original stays.
use super::pdf_page::{
    UNPACKED, closing, contents, inherited, on_page, open_for_update, shown_area,
};
use lopdf::content::Content;
use lopdf::{Dictionary, Document, IncrementalDocument, Object, ObjectId, Stream};

/// The name of the text layer's font in each page's resources.
const FONT: &str = "MedleyOCR";
/// The width of every letter of the font, in thousandths of its size; a line is stretched to its
/// width read.
const LETTER: f64 = 500.0;

/// A page of the document as the reading sees it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PageFacts {
    /// The width and height of the page as shown, in points, turned as the page says.
    pub width: f64,
    pub height: f64,
    /// The page shows text already, drawn or not, so it is not read again.
    pub has_text: bool,
}

/// A line read on a page: what it says and where, as shares of the page as shown: left, top,
/// width and height.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub text: String,
    pub area: [f64; 4],
}

/// Each page of the document, from page 1.
pub fn survey(pdf: &[u8]) -> Result<Vec<PageFacts>, String> {
    let document = open_for_update(pdf, "adds text to")?;
    Ok(document
        .get_pages()
        .values()
        .map(|&page| {
            // A page that does not say its size is not read: its text could not be placed.
            let Some((left, bottom, right, top)) = shown_area(&document, page) else {
                return PageFacts {
                    width: 0.0,
                    height: 0.0,
                    has_text: true,
                };
            };
            let turned = matches!(turn(&document, page), 90 | 270);
            let (w, h) = (right - left, top - bottom);
            PageFacts {
                width: if turned { h } else { w },
                height: if turned { w } else { h },
                has_text: has_text(&document, page),
            }
        })
        .collect())
}

/// The document with each page's lines laid on it as text not drawn, as the bytes of a new
/// file: the original bytes, then the update. Pages with no lines stay as they are.
pub fn add_text(pdf: Vec<u8>, pages: &[(usize, Vec<Line>)]) -> Result<Vec<u8>, String> {
    let earlier = open_for_update(&pdf, "adds text to")?;
    let numbers = earlier.get_pages();
    let mut planned = Vec::new();
    for (number, lines) in pages {
        if lines.is_empty() {
            continue;
        }
        let page = u32::try_from(*number)
            .ok()
            .and_then(|n| numbers.get(&n).copied())
            .ok_or("There is no such page.")?;
        let shown = shown_area(&earlier, page).ok_or("A page does not say its size.")?;
        let resources = resources_with_font(&earlier, page);
        let (open, close) = closing(&earlier, page);
        let layer = layer(lines, shown, turn(&earlier, page), &close);
        planned.push((page, contents(&earlier, page), resources, open, layer));
    }
    if planned.is_empty() {
        return Err("No text was found on the pages read.".into());
    }
    let mut document = IncrementalDocument::create_from(pdf, earlier);
    let font = add_font(&mut document.new_document);
    let failed = |e: lopdf::Error| format!("A page could not be changed: {e}");
    for (page, before, mut resources, open, layer) in planned {
        let fonts = match resources.get_mut(b"Font") {
            Ok(Object::Dictionary(fonts)) => fonts,
            _ => {
                resources.set("Font", Dictionary::new());
                resources
                    .get_mut(b"Font")
                    .and_then(Object::as_dict_mut)
                    .map_err(failed)?
            }
        };
        fonts.set(FONT, Object::Reference(font));
        let open = document.new_document.add_object(Stream::new(
            Dictionary::new(),
            "q\n".repeat(open).into_bytes(),
        ));
        let layer = document
            .new_document
            .add_object(Stream::new(Dictionary::new(), layer));
        document
            .opt_clone_object_to_new_document(page)
            .map_err(failed)?;
        let mut list = vec![Object::Reference(open)];
        list.extend(before);
        list.push(Object::Reference(layer));
        let dictionary = document
            .new_document
            .get_dictionary_mut(page)
            .map_err(failed)?;
        dictionary.set("Contents", Object::Array(list));
        dictionary.set("Resources", resources);
    }
    let mut out = Vec::with_capacity(document.get_prev_documents_bytes().len() + 65536);
    document
        .save_to(&mut out)
        .map_err(|e| format!("The searchable PDF could not be written: {e}"))?;
    Ok(out)
}

/// The page's turn, a quarter at a time.
fn turn(document: &Document, page: ObjectId) -> i64 {
    inherited(document, page, b"Rotate")
        .and_then(|turn| turn.as_i64().ok())
        .map_or(0, |turn| turn.rem_euclid(360))
}

/// Whether the page shows text of its own: at least [`TEXT_SHOWN`] text-showing operators in its
/// content and the forms it draws, followed a few forms deep. A short stamp on a scan, such as a
/// line a library prints at the foot, does not count, so the scan is still read.
fn has_text(document: &Document, page: ObjectId) -> bool {
    let Ok(bytes) = document.get_page_content_with_limit(page, UNPACKED) else {
        return false;
    };
    let resources = inherited(document, page, b"Resources").and_then(|r| r.as_dict().ok());
    let mut shown = 0;
    count_text(document, &bytes, resources, 0, &mut shown);
    shown >= TEXT_SHOWN
}

/// The text-showing operators a page with text of its own has at least.
const TEXT_SHOWN: usize = 8;

/// Counts the text-showing operators of `content` into `shown`, and those of each form it draws
/// through `resources`, three forms deep.
fn count_text(
    document: &Document,
    content: &[u8],
    resources: Option<&Dictionary>,
    depth: usize,
    shown: &mut usize,
) {
    for operation in Content::decode_iter(content) {
        let Ok(operation) = operation else { break };
        match operation.operator.as_str() {
            "Tj" | "TJ" | "'" | "\"" => *shown += 1,
            "Do" if depth < 3 => {
                let form = operation
                    .operands
                    .first()
                    .and_then(|name| name.as_name().ok())
                    .and_then(|name| {
                        let objects = resources?.get(b"XObject").ok()?;
                        let objects = document.dereference(objects).ok()?.1.as_dict().ok()?;
                        let form = document.dereference(objects.get(name).ok()?).ok()?.1;
                        form.as_stream().ok()
                    })
                    .filter(|form| {
                        form.dict.get(b"Subtype").and_then(Object::as_name).ok() == Some(b"Form")
                    });
                if let Some(form) = form
                    && let Ok(inner) = form.decompressed_content_with_limit(UNPACKED)
                {
                    let own = form
                        .dict
                        .get(b"Resources")
                        .ok()
                        .and_then(|r| document.dereference(r).ok())
                        .and_then(|(_, r)| r.as_dict().ok())
                        .or(resources);
                    count_text(document, &inner, own, depth + 1, shown);
                }
            }
            _ => {}
        }
        if *shown >= TEXT_SHOWN {
            return;
        }
    }
}

/// The page's resources, as a dictionary of its own, with its fonts as one too, to which the
/// layer's font is added.
fn resources_with_font(document: &Document, page: ObjectId) -> Dictionary {
    let mut resources = inherited(document, page, b"Resources")
        .and_then(|value| value.as_dict().ok())
        .cloned()
        .unwrap_or_default();
    let fonts = resources
        .get(b"Font")
        .ok()
        .and_then(|value| document.dereference(value).ok())
        .and_then(|(_, value)| value.as_dict().ok())
        .cloned()
        .unwrap_or_default();
    resources.set("Font", fonts);
    resources
}

/// The layer's font: a composite font whose two-byte codes are Unicode values, named but not
/// embedded, as its text is never drawn, with the map that gives the letters back.
fn add_font(document: &mut Document) -> ObjectId {
    let mut map = String::from(
        "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n\
         /CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n\
         /CMapName /Adobe-Identity-UCS def\n/CMapType 2 def\n\
         1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n",
    );
    // Each range keeps its first byte, and the surrogates are no letters of their own.
    let highs: Vec<u32> = (0..=0xFF_u32)
        .filter(|h| !(0xD8..=0xDF).contains(h))
        .collect();
    for chunk in highs.chunks(100) {
        map.push_str(&format!("{} beginbfrange\n", chunk.len()));
        for high in chunk {
            map.push_str(&format!("<{high:02X}00> <{high:02X}FF> <{high:02X}00>\n"));
        }
        map.push_str("endbfrange\n");
    }
    map.push_str("endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n");
    let to_unicode = document.add_object(Stream::new(Dictionary::new(), map.into_bytes()));
    let descriptor = document.add_object(Dictionary::from_iter([
        ("Type", Object::Name(b"FontDescriptor".to_vec())),
        ("FontName", Object::Name(b"GlyphLessFont".to_vec())),
        ("Flags", Object::Integer(5)),
        (
            "FontBBox",
            Object::Array(vec![0.into(), (-200).into(), 500.into(), 800.into()]),
        ),
        ("ItalicAngle", Object::Integer(0)),
        ("Ascent", Object::Integer(800)),
        ("Descent", Object::Integer(-200)),
        ("CapHeight", Object::Integer(700)),
        ("StemV", Object::Integer(80)),
    ]));
    let descendant = document.add_object(Dictionary::from_iter([
        ("Type", Object::Name(b"Font".to_vec())),
        ("Subtype", Object::Name(b"CIDFontType2".to_vec())),
        ("BaseFont", Object::Name(b"GlyphLessFont".to_vec())),
        (
            "CIDSystemInfo",
            Object::Dictionary(Dictionary::from_iter([
                ("Registry", Object::string_literal("Adobe")),
                ("Ordering", Object::string_literal("Identity")),
                ("Supplement", Object::Integer(0)),
            ])),
        ),
        ("FontDescriptor", Object::Reference(descriptor)),
        ("DW", Object::Integer(LETTER as i64)),
    ]));
    document.add_object(Dictionary::from_iter([
        ("Type", Object::Name(b"Font".to_vec())),
        ("Subtype", Object::Name(b"Type0".to_vec())),
        ("BaseFont", Object::Name(b"GlyphLessFont".to_vec())),
        ("Encoding", Object::Name(b"Identity-H".to_vec())),
        (
            "DescendantFonts",
            Object::Array(vec![Object::Reference(descendant)]),
        ),
        ("ToUnicode", Object::Reference(to_unicode)),
    ]))
}

/// The content that ends the page's saved states, `close`, and lays each line as text not drawn
/// (render mode 3), its baseline near the foot of the line, stretched to the width read.
fn layer(lines: &[Line], shown: (f64, f64, f64, f64), turn: i64, close: &str) -> Vec<u8> {
    let (width, height) = {
        let (w, h) = (shown.2 - shown.0, shown.3 - shown.1);
        if matches!(turn, 90 | 270) {
            (h, w)
        } else {
            (w, h)
        }
    };
    // The page's own directions of the text as shown, across and up.
    let (across, up) = match turn {
        90 => ((0.0, 1.0), (-1.0, 0.0)),
        180 => ((-1.0, 0.0), (0.0, -1.0)),
        270 => ((0.0, -1.0), (1.0, 0.0)),
        _ => ((1.0, 0.0), (0.0, 1.0)),
    };
    let mut text = format!("{close}q\nBT\n3 Tr\n");
    for line in lines {
        let letters: Vec<u16> = line
            .text
            .chars()
            .map(|c| u16::try_from(u32::from(c)).unwrap_or(0x20))
            .collect();
        let [left, top, w, h] = line.area;
        if letters.is_empty() || !(w > 0.0 && h > 0.0) {
            continue;
        }
        let size = (h * height * 0.85).max(1.0);
        let wide = w * width;
        #[expect(clippy::cast_precision_loss, reason = "a count of letters")]
        let stretch = 100.0 * wide / (letters.len() as f64 * size * LETTER / 1000.0);
        let (x, y) = on_page((left, top + h * 0.8), shown, turn);
        let code: String = letters.iter().map(|c| format!("{c:04X}")).collect();
        text.push_str(&format!(
            "/{FONT} {size:.2} Tf\n{stretch:.2} Tz\n{:.4} {:.4} {:.4} {:.4} {x:.2} {y:.2} Tm\n<{code}> Tj\n",
            across.0, across.1, up.0, up.1
        ));
    }
    text.push_str("ET\nQ\n");
    text.into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read_back(pdf: &[u8]) -> Option<String> {
        let folder = crate::files::scratch_folder("pdf-text");
        let path = folder.join("searchable.pdf");
        std::fs::write(&path, pdf).ok()?;
        let out = std::process::Command::new("/usr/bin/pdftotext")
            .arg(&path)
            .arg("-")
            .output()
            .ok();
        let _ = std::fs::remove_dir_all(&folder);
        out.filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
    }

    #[test]
    fn the_lines_read_become_text_a_reader_finds_keeping_every_byte() {
        let original = crate::media::pdf::blank_page(400.0, 300.0);
        let facts = survey(&original).unwrap();
        assert_eq!(facts.len(), 1);
        assert!(!facts[0].has_text, "a blank page has no text");
        assert_eq!((facts[0].width, facts[0].height), (400.0, 300.0));
        let lines = vec![
            Line {
                text: "Hello world".into(),
                area: [0.1, 0.1, 0.5, 0.08],
            },
            Line {
                text: "Привет, мир".into(),
                area: [0.1, 0.3, 0.5, 0.08],
            },
        ];
        let searchable = add_text(original.clone(), &[(1, lines)]).unwrap();
        assert!(
            searchable.starts_with(&original),
            "an update added to the end"
        );
        // Two lines are a stamp, not text of its own: the page would still be read.
        assert!(!survey(&searchable).unwrap()[0].has_text);
        let many: Vec<Line> = (0..10)
            .map(|n| Line {
                text: format!("line {n}"),
                area: [0.1, 0.05 + f64::from(n) * 0.08, 0.5, 0.05],
            })
            .collect();
        let full = add_text(crate::media::pdf::blank_page(400.0, 300.0), &[(1, many)]).unwrap();
        assert!(survey(&full).unwrap()[0].has_text, "a page read holds text");
        // Poppler's own reading finds the words, Cyrillic as well, where it is installed.
        if let Some(found) = read_back(&searchable) {
            assert!(found.contains("Hello world"), "{found}");
            assert!(found.contains("Привет, мир"), "{found}");
        }
    }

    #[test]
    fn a_turned_page_lays_its_text_along_the_page_as_shown() {
        let shown = (0.0, 0.0, 200.0, 100.0);
        let line = Line {
            text: "ab".into(),
            area: [0.0, 0.0, 0.5, 0.1],
        };
        let text = String::from_utf8(layer(&[line], shown, 90, "")).unwrap();
        assert!(text.contains("0.0000 1.0000 -1.0000 0.0000"), "{text}");
        assert!(text.contains("<00610062> Tj"), "{text}");
    }

    #[test]
    fn nothing_read_writes_nothing() {
        let original = crate::media::pdf::blank_page(200.0, 100.0);
        assert!(add_text(original.clone(), &[(1, Vec::new())]).is_err());
        assert!(
            add_text(
                original,
                &[(
                    2,
                    vec![Line {
                        text: "x".into(),
                        area: [0.0, 0.0, 0.1, 0.1]
                    }]
                )]
            )
            .is_err()
        );
    }
}
