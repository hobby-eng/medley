//! A signature laid on a page of a PDF, as signing a document. The page's own drawing is closed in
//! a saved graphics state, so that nothing it leaves set changes the signature, and the
//! signature's lines are drawn after it in its ink as a pen leaves them (`media::ink`): rounded,
//! thinner where the hand was fast, tapering at both ends, one width at a time. The change is an update
//! added to the end of the document: every byte of the original stays as it was, an earlier
//! digital signature included, and the result goes into a new file.
use super::pdf_page::{closing, contents, inherited, on_page, open_for_update, shown_area};
use super::signature::{Signature, THICKNESS};
#[cfg(test)]
use lopdf::Document;
use lopdf::{Dictionary, IncrementalDocument, Object, Stream};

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
    let earlier = open_for_update(&pdf, "signs")?;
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
