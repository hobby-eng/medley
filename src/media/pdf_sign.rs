//! A signature laid on a page of a PDF, as signing a document. The page's own drawing is closed in
//! a saved graphics state, so that nothing it leaves set changes the signature, and the
//! signature's lines are drawn after it in its ink as a pen leaves them (`media::ink`): rounded,
//! thinner where the hand was fast, tapering at both ends, one width at a time. The change is an update
//! added to the end of the document: every byte of the original stays as it was, an earlier
//! digital signature included, and the result goes into a new file.
use super::signature::{Signature, THICKNESS};
use lopdf::content::Content;
use lopdf::xref::XrefRecovery;
use lopdf::{Dictionary, Document, IncrementalDocument, LoadOptions, Object, ObjectId, Stream};

/// The most a stream of the document may unpack to, in bytes, while it is read; a page's own
/// drawing is looked through up to this much.
const UNPACKED: usize = 64 * 1024 * 1024;
/// The most saved graphics states the page's own drawing is closed in.
const DEEPEST: usize = 256;

/// Where the signature goes: page `page`, from 1, and the box its lines fill, as shares of the
/// page as it is shown, turned as the page says: left, top, width and height.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub page: usize,
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

/// The document with the signature laid on the page, as the bytes of a new file: the original
/// bytes, which it takes, then the update.
pub fn sign(pdf: Vec<u8>, signature: &Signature, at: &Placement) -> Result<Vec<u8>, String> {
    let fits = |v: f64| v.is_finite() && (-0.001..=1.001).contains(&v);
    if !(fits(at.left) && fits(at.top) && fits(at.left + at.width) && fits(at.top + at.height))
        || at.width <= 0.0
        || at.height <= 0.0
    {
        return Err("Place the signature on the page.".into());
    }
    let options = LoadOptions {
        max_decompressed_size: Some(UNPACKED),
        ..LoadOptions::default()
    };
    let earlier = Document::load_mem_with_options(&pdf, options)
        .map_err(|e| format!("The PDF could not be read: {e}"))?;
    if earlier.is_encrypted() || earlier.encryption_state.is_some() {
        return Err("This PDF is encrypted: Medley signs only an open document.".into());
    }
    // An update needs the document's own cross-reference table to follow.
    if earlier.xref_recovery == Some(XrefRecovery::Reconstructed) {
        return Err("This PDF is damaged: Medley signs only a sound document.".into());
    }
    if certified(&earlier) {
        return Err("This PDF is certified against changes: Medley does not sign it.".into());
    }
    let page = u32::try_from(at.page)
        .ok()
        .and_then(|page| earlier.get_pages().get(&page).copied())
        .ok_or("There is no such page.")?;
    let shown = shown_area(&earlier, page).ok_or("The page does not say its size.")?;
    let turn = inherited(&earlier, page, b"Rotate")
        .and_then(|turn| turn.as_i64().ok())
        .map_or(0, |turn| turn.rem_euclid(360));
    let before = contents(&earlier, page);
    let (open_states, close) = closing(&earlier, page);
    let drawing =
        drawing(signature, at, shown, turn, &close).ok_or("The signature has no lines.")?;
    let mut document = IncrementalDocument::create_from(pdf, earlier);
    let open = document.new_document.add_object(Stream::new(
        Dictionary::new(),
        "q\n".repeat(open_states).into_bytes(),
    ));
    let close = document
        .new_document
        .add_object(Stream::new(Dictionary::new(), drawing));
    let failed = |e: lopdf::Error| format!("The page could not be changed: {e}");
    document
        .opt_clone_object_to_new_document(page)
        .map_err(failed)?;
    let mut list = vec![Object::Reference(open)];
    list.extend(before);
    list.push(Object::Reference(close));
    document
        .new_document
        .get_dictionary_mut(page)
        .map_err(failed)?
        .set("Contents", Object::Array(list));
    let mut out = Vec::with_capacity(document.get_prev_documents_bytes().len() + 4096);
    document
        .save_to(&mut out)
        .map_err(|e| format!("The signed PDF could not be written: {e}"))?;
    Ok(out)
}

/// Whether a certifying signature forbids changing the pages.
fn certified(document: &Document) -> bool {
    document
        .catalog()
        .ok()
        .and_then(|catalog| catalog.get(b"Perms").ok())
        .and_then(|perms| document.dereference(perms).ok())
        .and_then(|(_, perms)| perms.as_dict().ok())
        .is_some_and(|perms| perms.has(b"DocMDP"))
}

/// The part of the page that is shown: its crop box within its media box, or the media box.
fn shown_area(document: &Document, page: ObjectId) -> Option<(f64, f64, f64, f64)> {
    let media = inherited(document, page, b"MediaBox").and_then(area)?;
    let crop = inherited(document, page, b"CropBox").and_then(area);
    Some(crop.map_or(media, |crop| {
        let within = (
            crop.0.max(media.0),
            crop.1.max(media.1),
            crop.2.min(media.2),
            crop.3.min(media.3),
        );
        if within.0 < within.2 && within.1 < within.3 {
            within
        } else {
            media
        }
    }))
}

/// How many saved graphics states to open before the page's own drawing, and what closes them
/// after it: a text object it leaves open, a path it leaves unpainted, marked content it leaves
/// open, then every state it leaves saved and the one opened for it. A drawing that restores
/// more states than it saves gets one more opened for each.
fn closing(document: &Document, page: ObjectId) -> (usize, String) {
    let (mut depth, mut lowest, mut in_text) = (0_i64, 0_i64, false);
    let (mut in_path, mut marked) = (false, 0_usize);
    if let Ok(bytes) = document.get_page_content_with_limit(page, UNPACKED) {
        for operation in Content::decode_iter(&bytes) {
            let Ok(operation) = operation else {
                break;
            };
            match operation.operator.as_str() {
                "q" => depth += 1,
                "Q" => {
                    depth -= 1;
                    lowest = lowest.min(depth);
                }
                "BT" => in_text = true,
                "ET" => in_text = false,
                "m" | "l" | "c" | "v" | "y" | "h" | "re" => in_path = true,
                "S" | "s" | "f" | "F" | "f*" | "B" | "B*" | "b" | "b*" | "n" => in_path = false,
                "BMC" | "BDC" => marked = marked.saturating_add(1),
                "EMC" => marked = marked.saturating_sub(1),
                _ => {}
            }
        }
    }
    let count = |n: i64| usize::try_from(n).unwrap_or(0).min(DEEPEST);
    let opened = count(1 - lowest).max(1);
    let left = count(i64::try_from(opened).unwrap_or(1) + depth).max(1);
    let mut close = String::from("\n");
    if in_text {
        close.push_str("ET\n");
    }
    if in_path {
        close.push_str("n\n");
    }
    close.push_str(&"EMC\n".repeat(marked.min(DEEPEST)));
    close.push_str(&"Q\n".repeat(left));
    (opened, close)
}

/// A value of the page, or of the page tree above it, which the page inherits.
fn inherited<'a>(document: &'a Document, page: ObjectId, key: &[u8]) -> Option<&'a Object> {
    let mut at = page;
    // A page tree is shallow; a loop in a broken one ends here.
    for _ in 0..64 {
        let node = document.get_dictionary(at).ok()?;
        if let Ok(value) = node.get(key) {
            return document.dereference(value).ok().map(|(_, value)| value);
        }
        at = node.get(b"Parent").ok()?.as_reference().ok()?;
    }
    None
}

/// A rectangle's left, bottom, right and top, whichever corners it names.
fn area(rectangle: &Object) -> Option<(f64, f64, f64, f64)> {
    let number = |value: &Object| match *value {
        Object::Integer(v) => Some(v as f64),
        Object::Real(v) => Some(v),
        _ => None,
    };
    let corners = rectangle.as_array().ok()?;
    let [a, b, c, d] = corners.as_slice() else {
        return None;
    };
    let (a, b, c, d) = (number(a)?, number(b)?, number(c)?, number(d)?);
    let sane = [a, b, c, d].iter().all(|v| v.is_finite()) && a != c && b != d;
    sane.then(|| (a.min(c), b.min(d), a.max(c), b.max(d)))
}

/// The page's own content streams, in order.
fn contents(document: &Document, page: ObjectId) -> Vec<Object> {
    let Some(value) = document
        .get_dictionary(page)
        .ok()
        .and_then(|page| page.get(b"Contents").ok())
    else {
        return Vec::new();
    };
    match value {
        Object::Array(items) => items.clone(),
        Object::Reference(id) => match document.get_object(*id) {
            // An array kept as an object of its own.
            Ok(Object::Array(items)) => items.clone(),
            _ => vec![value.clone()],
        },
        _ => Vec::new(),
    }
}

/// A point at shares `u` across and `v` down of the page as shown, in the page's own space:
/// the media box turned back by the page's turn.
fn on_page(
    (u, v): (f64, f64),
    (left, bottom, right, top): (f64, f64, f64, f64),
    turn: i64,
) -> (f64, f64) {
    let (a, b) = match turn {
        90 => (v, 1.0 - u),
        180 => (1.0 - u, 1.0 - v),
        270 => (1.0 - v, u),
        _ => (u, v),
    };
    (left + a * (right - left), top - b * (top - bottom))
}

/// The content that ends the page's saved states, `close`, and draws the signature's lines in
/// its ink on the part of the page shown, as a pen leaves them: each width's runs stroked with a
/// round pen of that width.
fn drawing(
    signature: &Signature,
    at: &Placement,
    shown: (f64, f64, f64, f64),
    turn: i64,
    close: &str,
) -> Option<Vec<u8>> {
    let (_, lines) = signature.normalized()?;
    let shown_height = if matches!(turn, 90 | 270) {
        shown.2 - shown.0
    } else {
        shown.3 - shown.1
    };
    let thick = (at.height * shown_height / THICKNESS).max(0.5);
    let [r, g, b] = signature.ink.colour().map(|c| f64::from(c) / 255.0);
    let mut text = format!("{close}q\n{r:.3} {g:.3} {b:.3} RG\n1 J\n1 j\n");
    let on_the_page: Vec<Vec<(f64, f64)>> = lines
        .iter()
        .map(|line| {
            line.iter()
                .map(|&(x, y)| {
                    on_page(
                        (at.left + x * at.width, at.top + y * at.height),
                        shown,
                        turn,
                    )
                })
                .collect()
        })
        .collect();
    for (step, runs) in crate::media::ink::runs(&on_the_page)
        .into_iter()
        .enumerate()
    {
        if runs.is_empty() {
            continue;
        }
        let width = (thick * crate::media::ink::step_width(step)).max(0.3);
        text.push_str(&format!("{width:.3} w\n"));
        for run in runs {
            for (n, &(px, py)) in run.iter().enumerate() {
                let word = if n == 0 { "m" } else { "l" };
                text.push_str(&format!("{px:.3} {py:.3} {word}\n"));
            }
        }
        text.push_str("S\n");
    }
    text.push_str("Q\n");
    Some(text.into_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::signature::Ink;

    fn cross() -> Signature {
        Signature::from_path("M 0 0 L 100 20 M 0 20 L 100 0", Ink::Blue).unwrap()
    }

    #[test]
    fn a_turned_page_takes_the_point_where_it_is_shown() {
        let media = (0.0, 0.0, 200.0, 100.0);
        // The top left of the page as shown.
        assert_eq!(on_page((0.0, 0.0), media, 0), (0.0, 100.0));
        // Turned a quarter clockwise, the top left shown is the page's own bottom left.
        assert_eq!(on_page((0.0, 0.0), media, 90), (0.0, 0.0));
        assert_eq!(on_page((0.0, 0.0), media, 180), (200.0, 0.0));
        assert_eq!(on_page((0.0, 0.0), media, 270), (200.0, 100.0));
        assert_eq!(on_page((1.0, 0.0), media, 90), (0.0, 100.0));
    }

    #[test]
    fn the_signature_is_added_after_the_page_keeping_every_byte() {
        let original = crate::media::pdf::blank_page(200.0, 100.0);
        let at = Placement {
            page: 1,
            left: 0.5,
            top: 0.6,
            width: 0.4,
            height: 0.3,
        };
        let signed = sign(original.clone(), &cross(), &at).unwrap();
        assert!(signed.starts_with(&original), "an update added to the end");
        let document = Document::load_mem(&signed).unwrap();
        let page = document.get_pages()[&1];
        let list = contents(&document, page);
        assert_eq!(list.len(), 3, "opened, the page's own, then the signature");
        let last = document
            .get_object(list[2].as_reference().unwrap())
            .unwrap()
            .as_stream()
            .unwrap();
        let text = String::from_utf8_lossy(&last.content);
        assert!(
            text.starts_with("\nQ\nq\n") && text.ends_with("S\nQ\n"),
            "{text}"
        );
        assert!(
            text.matches(" m\n").count() >= 2,
            "two lines at least, the pen lifted"
        );
        assert!(
            text.matches(" w\n").count() >= 1,
            "drawn with a pen's width: {text}"
        );
        assert!(text.contains("0.094 0.282 0.745 RG"), "in blue ink: {text}");
        // The first point, the box's top left as shown, at x 100 and y 100 - 60.
        assert!(text.contains("100.000 40.000 m"), "{text}");
        // Signed twice, the second goes after the first.
        let again = sign(signed.clone(), &cross(), &at).unwrap();
        assert!(again.starts_with(&signed));
    }

    #[test]
    fn the_pages_open_states_and_text_are_closed_first() {
        let mut document =
            Document::load_mem(&crate::media::pdf::blank_page(200.0, 100.0)).unwrap();
        let page = document.get_pages()[&1];
        let left_open = document.add_object(Stream::new(
            Dictionary::new(),
            b"q q 2 0 0 2 0 0 cm BT /F1 9 Tf (a) Tj".to_vec(),
        ));
        document
            .get_dictionary_mut(page)
            .unwrap()
            .set("Contents", Object::Reference(left_open));
        let (opened, close) = closing(&document, page);
        assert_eq!(opened, 1);
        assert_eq!(close, "\nET\nQ\nQ\nQ\n", "text ended, then three states");
        let restores_more = document.add_object(Stream::new(Dictionary::new(), b"Q Q q".to_vec()));
        document
            .get_dictionary_mut(page)
            .unwrap()
            .set("Contents", Object::Reference(restores_more));
        let (opened, close) = closing(&document, page);
        assert_eq!((opened, close.as_str()), (3, "\nQ\nQ\n"));
        let unpainted = document.add_object(Stream::new(
            Dictionary::new(),
            b"/OC /Layer BDC 0 0 m 10 10 l".to_vec(),
        ));
        document
            .get_dictionary_mut(page)
            .unwrap()
            .set("Contents", Object::Reference(unpainted));
        let (_, close) = closing(&document, page);
        assert_eq!(close, "\nn\nEMC\nQ\n", "the path dropped, the layer ended");
    }

    #[test]
    fn what_cannot_be_signed_is_refused() {
        let at = |page, left| Placement {
            page,
            left,
            top: 0.0,
            width: 0.5,
            height: 0.5,
        };
        let blank = || crate::media::pdf::blank_page(200.0, 100.0);
        assert!(sign(blank(), &cross(), &at(2, 0.0)).is_err(), "no page 2");
        assert!(
            sign(blank(), &cross(), &at(1, 0.9)).is_err(),
            "off the page"
        );
        assert!(sign(b"not a pdf".to_vec(), &cross(), &at(1, 0.0)).is_err());
        // A document certified against changes.
        let mut document = Document::load_mem(&blank()).unwrap();
        let mut perms = Dictionary::new();
        perms.set("DocMDP", Object::Null);
        document.catalog_mut().unwrap().set("Perms", perms);
        let mut certified = Vec::new();
        document.save_to(&mut certified).unwrap();
        let refused = sign(certified, &cross(), &at(1, 0.0)).unwrap_err();
        assert!(refused.contains("certified"), "{refused}");
    }

    #[test]
    fn the_signature_shows_where_it_was_placed() {
        let at = Placement {
            page: 1,
            left: 0.1,
            top: 0.1,
            width: 0.3,
            height: 0.3,
        };
        let signed = sign(crate::media::pdf::blank_page(200.0, 100.0), &cross(), &at).unwrap();
        let folder = crate::files::scratch_folder("signed-pdf");
        let path = folder.join("signed.pdf");
        std::fs::write(&path, &signed).unwrap();
        // Drawn by Poppler, where it is installed.
        if let Ok(png) = crate::platform::books::pdf_page(&path, 1, 400) {
            let page = image::load_from_memory(&png).unwrap().to_rgb8();
            let (w, h) = (page.width(), page.height());
            let ink = |x: f64, y: f64| {
                let p = page.get_pixel((x * f64::from(w)) as u32, (y * f64::from(h)) as u32);
                i32::from(p.0[2]) > i32::from(p.0[0]) + 40
            };
            // The lines cross in the middle of their box; the opposite corner stays white.
            assert!(ink(0.25, 0.25), "the signature in its box");
            assert!(!ink(0.75, 0.75), "nothing elsewhere");
        }
        std::fs::remove_dir_all(folder).unwrap();
    }
}
