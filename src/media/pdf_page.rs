//! A page of a PDF as Medley adds to it: the part of it shown and its turn, its own content
//! streams and the saved states they leave open, and the document read for an update added to
//! its end, so that every byte of the original stays. Signing and the searchable text layer
//! both lay their drawing on a page through it.
use lopdf::content::Content;
use lopdf::xref::XrefRecovery;
use lopdf::{Document, LoadOptions, Object, ObjectId};

/// The most a stream of the document may unpack to, in bytes, while it is read; a page's own
/// drawing is looked through up to this much.
pub(super) const UNPACKED: usize = 64 * 1024 * 1024;
/// The most saved graphics states the page's own drawing is closed in.
pub(super) const DEEPEST: usize = 256;

/// The document, read to add an update to its end: refused when it is encrypted, damaged, so
/// that its own cross-reference table cannot be followed, or certified against changes. `doing`
/// says what Medley does to it, such as "signs".
pub(super) fn open_for_update(pdf: &[u8], doing: &str) -> Result<Document, String> {
    let options = LoadOptions {
        max_decompressed_size: Some(UNPACKED),
        ..LoadOptions::default()
    };
    let document = Document::load_mem_with_options(pdf, options)
        .map_err(|e| format!("The PDF could not be read: {e}"))?;
    if document.is_encrypted() || document.encryption_state.is_some() {
        return Err(format!(
            "This PDF is encrypted: Medley {doing} only an open document."
        ));
    }
    if document.xref_recovery == Some(XrefRecovery::Reconstructed) {
        return Err(format!(
            "This PDF is damaged: Medley {doing} only a sound document."
        ));
    }
    if certified(&document) {
        return Err("This PDF is certified against changes: Medley does not change it.".into());
    }
    Ok(document)
}

/// Whether a certifying signature forbids changing the pages.
pub(super) fn certified(document: &Document) -> bool {
    document
        .catalog()
        .ok()
        .and_then(|catalog| catalog.get(b"Perms").ok())
        .and_then(|perms| document.dereference(perms).ok())
        .and_then(|(_, perms)| perms.as_dict().ok())
        .is_some_and(|perms| perms.has(b"DocMDP"))
}

/// The part of the page that is shown: its crop box within its media box, or the media box.
pub(super) fn shown_area(document: &Document, page: ObjectId) -> Option<(f64, f64, f64, f64)> {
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
pub(super) fn closing(document: &Document, page: ObjectId) -> (usize, String) {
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
pub(super) fn inherited<'a>(
    document: &'a Document,
    page: ObjectId,
    key: &[u8],
) -> Option<&'a Object> {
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
pub(super) fn area(rectangle: &Object) -> Option<(f64, f64, f64, f64)> {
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
pub(super) fn contents(document: &Document, page: ObjectId) -> Vec<Object> {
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
pub(super) fn on_page(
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
