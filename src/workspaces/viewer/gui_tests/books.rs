//! Browse → Books in the real window: a folder's comic archive and EPUB list, the comic opens
//! at its first page and turns to the second, a bookmark and a note are kept beside the albums of
//! the test folder, never in the book, and the list then offers to continue at the second page.
use super::super::{Books, Command, Main, Organizer};
use super::{Headless, Key, Outcome, click, press, wait};
use slint::{ComponentHandle, Model};
use std::io::Write;
use std::rc::Rc;

/// A ZIP archive holding these files.
fn archive(files: &[(&str, &[u8])]) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let mut bytes = std::io::Cursor::new(Vec::new());
    let mut zip = zip::ZipWriter::new(&mut bytes);
    for (name, data) in files {
        zip.start_file(*name, zip::write::SimpleFileOptions::default())?;
        zip.write_all(data)?;
    }
    zip.finish()?;
    Ok(bytes.into_inner())
}

/// An EPUB of two chapters, in English, with its contents.
fn story() -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    archive(&[
        (
            "META-INF/container.xml",
            b"<container><rootfiles><rootfile full-path=\"content.opf\"/></rootfiles></container>",
        ),
        (
            "content.opf",
            b"<package><metadata><dc:title>A Story</dc:title><dc:creator>Ann Lee</dc:creator><dc:language>en</dc:language></metadata><manifest><item id=\"a\" href=\"a.xhtml\"/><item id=\"b\" href=\"b.xhtml\"/><item id=\"nav\" href=\"nav.xhtml\" properties=\"nav\"/></manifest><spine><itemref idref=\"a\"/><itemref idref=\"b\"/></spine></package>",
        ),
        ("a.xhtml", b"<html><body><p>Once upon a time.</p></body></html>"),
        ("b.xhtml", b"<html><body><p>Far away, a dragon slept.</p></body></html>"),
        (
            "nav.xhtml",
            b"<html><body><nav epub:type=\"toc\"><ol><li><a href=\"a.xhtml\">Chapter One</a></li><li><a href=\"b.xhtml#start\">Chapter Two</a></li></ol></nav></body></html>",
        ),
    ])
}

fn rows(ui: &Main) -> Vec<(String, String)> {
    ui.global::<Books>()
        .get_rows()
        .iter()
        .map(|row| (row.name.to_string(), row.place.to_string()))
        .collect()
}

/// The rows of the details panel.
fn facts(ui: &Main) -> Vec<(String, String)> {
    ui.get_browser_facts()
        .iter()
        .map(|cell| (cell.label.to_string(), cell.value.to_string()))
        .collect()
}

#[test]
fn books_list_open_turn_and_keep_their_place() -> Outcome {
    match slint::platform::set_platform(Box::new(Headless)) {
        Ok(()) | Err(slint::platform::SetPlatformError::AlreadySet) => {}
        Err(error) => return Err(error.into()),
    }
    let base = crate::files::scratch_folder("books-gui");
    let result = (|| -> Outcome {
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(60, 90, image::Rgba([200, 100, 50, 255]))
            .write_to(&mut png, image::ImageFormat::Png)?;
        let png = png.into_inner();
        let comic = archive(&[("page-1.png", &png), ("page-2.png", &png)])?;
        std::fs::write(base.join("comic.cbz"), &comic)?;
        std::fs::write(base.join("story.epub"), story()?)?;
        // A one-page PDF, last by name; Poppler draws it where it is installed.
        let poppler = std::path::Path::new("/usr/bin/pdftoppm").exists();
        let pdf = crate::media::pdf::blank_page(300.0, 400.0);
        std::fs::write(base.join("zz-paper.pdf"), &pdf)?;
        let (ui, _viewer) = super::wired(Some(&base.join("data")), None)?;
        let books = ui.global::<Books>();
        let folder = base.to_string_lossy().into_owned();
        ui.invoke_browser_drop(folder.as_str().into());
        // The status names the folder, or the first of its files once one is chosen.
        wait(&ui, "the folder", |ui| {
            ui.get_browser_status().starts_with(folder.as_str())
        })?;
        // The first file, the comic, is chosen once the list is there, and shows its pages.
        wait(&ui, "the comic's details", |ui| {
            facts(ui)
                .iter()
                .any(|(label, value)| label == "Pages" && value == "2")
        })?;
        // Chosen in the main list, the EPUB shows its own details, not a photo's.
        ui.invoke_browser_pick(1, false, false);
        wait(&ui, "the book's details", |ui| {
            facts(ui).iter().any(|(label, _)| label == "Reader pages")
        })?;
        let shown = facts(&ui);
        for (label, value) in [
            ("Reader pages", "2"),
            ("Printed pages", "about 1"),
            ("Language", "English (en)"),
            ("Format", "EPUB"),
            ("Author", "Ann Lee"),
            ("Title", "A Story"),
        ] {
            assert!(
                shown.iter().any(|(l, v)| l == label && v == value),
                "{label}: {shown:?}"
            );
        }
        ui.invoke_run(Command::BrowseBooks);
        assert_eq!(ui.global::<Organizer>().get_browse(), 8);
        wait(&ui, "the books", |ui| rows(ui).len() == 3)?;
        assert_eq!(rows(&ui)[0], ("comic.cbz".into(), String::new()));
        books.invoke_open(0);
        wait(&ui, "the first page", |ui| {
            let books = ui.global::<Books>();
            books.get_reading() && !books.get_busy() && books.get_picture().size().width > 0
        })?;
        assert_eq!((books.get_page(), books.get_pages()), (1, 2));
        books.invoke_go(2);
        wait(&ui, "the second page", |ui| {
            let books = ui.global::<Books>();
            books.get_page() == 2 && !books.get_busy()
        })?;
        books.invoke_bookmark();
        books.set_note_entry("A good page".into());
        books.invoke_add_note();
        let marks: Vec<String> = books
            .get_marks()
            .iter()
            .map(|m| m.text.to_string())
            .collect();
        assert_eq!(marks, ["Page 2", "A good page"]);
        assert_eq!(
            std::fs::read(base.join("comic.cbz"))?,
            comic,
            "the book stays"
        );
        let kept = std::fs::read_to_string(base.join("data/books.txt"))?;
        assert!(
            kept.contains("A good page") && kept.contains("\t2\n"),
            "{kept}"
        );
        books.invoke_back();
        assert!(!books.get_reading());
        assert_eq!(rows(&ui)[0].1, "Continue at page 2");
        // The EPUB reads as text.
        books.invoke_open(1);
        wait(&ui, "the chapter", |ui| {
            ui.global::<Books>().get_text().as_str() == "Once upon a time."
        })?;
        assert!(books.get_is_text());
        assert!(!books.get_can_sign(), "only a PDF is signed");
        // Pages, chosen for this book, is kept for it.
        books.set_mode(1);
        books.invoke_mode_changed();
        books.invoke_back();
        books.invoke_open(1);
        wait(&ui, "the book again", |ui| {
            ui.global::<Books>().get_text().as_str() == "Once upon a time."
        })?;
        assert_eq!(books.get_mode(), 1, "Pages again");
        // In Pages the keys turn the screens, then the chapters: Right goes on to the second
        // chapter, Left back to the first.
        press(&ui, &[], Key::RightArrow);
        wait(&ui, "the next chapter by the keys", |ui| {
            let books = ui.global::<Books>();
            books.get_page() == 2 && !books.get_busy()
        })?;
        press(&ui, &[], Key::LeftArrow);
        wait(&ui, "the chapter before by the keys", |ui| {
            let books = ui.global::<Books>();
            books.get_page() == 1 && !books.get_busy()
        })?;
        // Continuous: the chapter after is read in beside the one shown, and turning to it
        // brings the one before.
        books.set_mode(2);
        books.invoke_mode_changed();
        wait(&ui, "the chapter after read in", |ui| {
            ui.global::<Books>().get_after().as_str() == "Far away, a dragon slept."
        })?;
        assert_eq!(books.get_before(), "", "nothing before the first chapter");
        press(&ui, &[], Key::RightArrow);
        wait(&ui, "the chapter before read in", |ui| {
            let books = ui.global::<Books>();
            books.get_text_page() == 2 && books.get_before().as_str() == "Once upon a time."
        })?;
        assert_eq!(books.get_after(), "", "nothing after the last chapter");
        press(&ui, &[], Key::LeftArrow);
        wait(&ui, "the first chapter again", |ui| {
            let books = ui.global::<Books>();
            books.get_text_page() == 1 && books.get_after().as_str() == "Far away, a dragon slept."
        })?;
        // Both chapters fit in the view: Page Down at the scroll's end turns on, Page Up back.
        press(&ui, &[], Key::PageDown);
        wait(&ui, "the next chapter by Page Down", |ui| {
            ui.global::<Books>().get_text_page() == 2
        })?;
        press(&ui, &[], Key::PageUp);
        wait(&ui, "the chapter before by Page Up", |ui| {
            ui.global::<Books>().get_text_page() == 1
        })?;
        // The reader's menu: Find chooses the match, the contents name the chapter, and a
        // bookmark comes and goes.
        books.set_find_text("UPON".into());
        let before = books.get_chosen();
        books.invoke_find(true, 0, 0);
        assert_eq!(books.get_chosen(), before + 1, "a match chosen");
        assert_eq!((books.get_choose_from(), books.get_choose_to()), (5, 9));
        let contents = books.get_contents();
        assert_eq!(contents.row_count(), 2);
        assert_eq!(contents.row_data(0).unwrap().title, "Chapter One");
        assert_eq!(contents.row_data(1).unwrap().page, 2);
        books.invoke_bookmark();
        assert!(books.get_bookmarked());
        books.invoke_unbookmark();
        assert!(!books.get_bookmarked(), "the menu takes it away");
        // Find goes to the next chapter, as the reader shows it, and back round the book.
        books.set_find_text("dragon".into());
        let before = books.get_chosen();
        books.invoke_find(true, 0, 0);
        wait(&ui, "the match in the next chapter", |ui| {
            let books = ui.global::<Books>();
            books.get_page() == 2 && books.get_chosen() == before + 1
        })?;
        assert_eq!((books.get_choose_from(), books.get_choose_to()), (12, 18));
        books.set_find_text("ONCE".into());
        books.invoke_find(false, 0, 0);
        wait(&ui, "the match back round the book", |ui| {
            let books = ui.global::<Books>();
            books.get_page() == 1 && books.get_chosen() == before + 2
        })?;
        assert_eq!((books.get_choose_from(), books.get_choose_to()), (0, 4));
        // Copy as quote, with the book's title and author taken when it opened.
        books.invoke_text_action(1, 0, 4);
        assert_eq!(ui.get_browser_status(), "Copied the quote.");
        // Translate hands the text chosen to Translate, from the book's language.
        #[cfg(feature = "translate")]
        {
            use super::super::Translation;
            books.invoke_text_action(8, 0, 4);
            let translation = ui.global::<Translation>();
            assert_eq!(translation.get_source(), "Once");
            assert_eq!(translation.get_from(), 0, "the book is in English");
            assert!(books.get_can_translate());
        }
        // Voice…: the voices of the book's language, where Speech Dispatcher is installed; one
        // chosen is kept as its module and name.
        if books.get_can_speak() {
            books.invoke_voices_wanted();
            wait(&ui, "the voices", |ui| {
                !ui.global::<Books>().get_voices_loading()
            })?;
            if books.get_voices().row_count() > 1 {
                books.invoke_voice_chosen(1);
                assert!(
                    books.get_voice_key().contains('/'),
                    "{}",
                    books.get_voice_key()
                );
                assert_eq!(books.get_voice_row(), 1);
            }
            books.invoke_voice_chosen(0);
            assert_eq!(books.get_voice_key(), "", "Speech Dispatcher's own voice");
        }
        // Text chosen is highlighted in green and kept with a note; a row opens it, chosen.
        books.invoke_text_action(12, 0, 4);
        books.set_chosen_note("Opening words".into());
        books.invoke_text_action(6, 5, 9);
        let kept: Vec<(i32, i32, i32, String)> = books
            .get_marks()
            .iter()
            .filter(|mark| mark.from >= 0)
            .map(|mark| (mark.colour, mark.from, mark.to, mark.text.to_string()))
            .collect();
        assert_eq!(
            kept,
            [
                (2, 0, 4, "“Once”".to_owned()),
                (0, 5, 9, "“upon” — Opening words".to_owned())
            ]
        );
        // The same words chosen with a space after them are the same text kept: blue now.
        books.invoke_text_action(13, 0, 5);
        assert_eq!(
            books
                .get_marks()
                .iter()
                .filter(|mark| mark.from >= 0)
                .count(),
            2,
            "no new row"
        );
        // The note field opens with the note the text has.
        books.set_chosen_note("".into());
        books.invoke_text_action(7, 5, 10);
        assert_eq!(books.get_chosen_note(), "Opening words");
        let row = books
            .get_marks()
            .iter()
            .position(|mark| mark.colour == 3)
            .ok_or("no highlight row")?;
        let before = books.get_chosen();
        books.invoke_open_mark(i32::try_from(row)?);
        assert_eq!(books.get_chosen(), before + 1);
        assert_eq!((books.get_choose_from(), books.get_choose_to()), (0, 4));
        books.invoke_remove_mark(i32::try_from(row)?);
        assert!(
            books.get_marks().iter().all(|mark| mark.colour != 3),
            "taken away"
        );
        assert_eq!(
            books
                .get_marks()
                .iter()
                .filter(|mark| mark.from >= 0)
                .count(),
            1,
            "the note stays"
        );
        if poppler {
            // A PDF page is signed into a new copy; the book stays as it was.
            books.invoke_open(2);
            wait(&ui, "the PDF's page", |ui| {
                let books = ui.global::<Books>();
                books.get_can_sign() && !books.get_busy() && books.get_picture().size().width > 0
            })?;
            books.invoke_sign_page();
            assert!(!books.get_signing(), "the list opens first");
            assert_eq!(ui.get_signature_mode(), 2, "to sign the page");
            ui.set_signature_path("M 10 10 L 100 60 M 20 60 L 110 10".into());
            assert_eq!(ui.invoke_signature_use(ui.get_signature_path(), 3), "");
            assert!(books.get_signing(), "placed over the page");
            assert!(books.get_sign_runs().row_count() > 0, "as a pen leaves it");
            assert!(books.get_sign_x() + books.get_sign_w() <= 1.0);
            // Another signature takes the place of the one placed, where it stands.
            let (x, w) = (books.get_sign_x(), books.get_sign_w());
            books.invoke_sign_page();
            ui.invoke_signature_choose(-1);
            ui.set_signature_path("M 5 50 L 60 20 L 120 55".into());
            assert_eq!(ui.invoke_signature_use(ui.get_signature_path(), 0), "");
            assert!(books.get_signing() && (books.get_sign_w() - w).abs() < 0.2);
            assert!((books.get_sign_x() - x).abs() < 0.2, "where it stood");
            books.invoke_save_signed();
            assert!(books.get_saving(), "one copy at a time");
            // The signed copy opens as a draft to look at, with Save, Save as… and Discard;
            // nothing is written beside the book.
            wait(&ui, "the signed copy", |ui| {
                let books = ui.global::<Books>();
                !books.get_signing() && books.get_draft() == "zz-paper-signed.pdf"
            })?;
            assert!(
                ui.global::<Books>().get_draft_over(),
                "Save may replace the book"
            );
            assert!(!base.join("zz-paper-signed.pdf").exists());
            let drafts = crate::files::base_folder(crate::files::BaseFolder::Cache)
                .ok_or("no cache folder")?
                .join("medley/drafts");
            let draft = std::fs::read_dir(&drafts)?
                .flatten()
                .map(|entry| entry.path())
                .filter(|path| path.to_string_lossy().contains("zz-paper-signed"))
                .max_by_key(|path| std::fs::metadata(path).and_then(|m| m.modified()).ok())
                .ok_or("no draft")?;
            assert!(std::fs::read(&draft)?.starts_with(&pdf), "an update added");
            assert_eq!(
                std::fs::read(base.join("zz-paper.pdf"))?,
                pdf,
                "the book stays"
            );
            ui.global::<Books>().invoke_discard_draft();
            assert!(!draft.exists(), "Discard takes the draft away");
            assert_eq!(ui.global::<Books>().get_draft(), "");
            // The signatures kept for the test go.
            ui.invoke_show_signature(0);
            while ui.get_signature_list().row_count() > 0 {
                ui.invoke_signature_delete(0);
            }
            ui.invoke_close_signature();
        }
        Ok(())
    })();
    std::fs::remove_dir_all(&base)?;
    result
}

/// A row of a menu: its height, and where across it a click asks for what, if anything.
type MenuRow = (f32, Vec<(f32, Option<&'static str>)>);

/// The reader's menu, opened by a right click on the page with text chosen, answers a click on
/// each of its rows. What a row asks for is recorded instead of done, so nothing opens in the
/// browser; rows that only move the keys or open another popup are clicked without a check.
#[test]
fn the_reader_menu_answers_clicks() -> Outcome {
    use slint::platform::PointerEventButton::{Left, Right};
    /// The menu's padding, width within it, and the heights of a row, a row of buttons and a rule.
    const PAD: f32 = 6.0;
    const INNER: f32 = 308.0;
    const ROW: f32 = 28.0;
    const BAR: f32 = 30.0;
    const RULE: f32 = 1.0;
    match slint::platform::set_platform(Box::new(Headless)) {
        Ok(()) | Err(slint::platform::SetPlatformError::AlreadySet) => {}
        Err(error) => return Err(error.into()),
    }
    let base = crate::files::scratch_folder("books-menu");
    let result = (|| -> Outcome {
        std::fs::write(base.join("story.epub"), story()?)?;
        let (ui, _viewer) = super::wired(
            Some(&base.join("data")),
            Some(slint::PhysicalSize::new(1400, 1500)),
        )?;
        let books = ui.global::<Books>();
        let folder = base.to_string_lossy().into_owned();
        ui.invoke_browser_drop(folder.as_str().into());
        wait(&ui, "the folder", |ui| {
            ui.get_browser_status().starts_with(folder.as_str())
        })?;
        ui.invoke_run(Command::BrowseBooks);
        wait(&ui, "the book", |ui| rows(ui).len() == 1)?;
        books.invoke_open(0);
        wait(&ui, "the chapter", |ui| {
            ui.global::<Books>().get_text().as_str() == "Once upon a time."
        })?;
        // No voice rows, wherever Speech Dispatcher is installed.
        books.set_can_speak(false);
        let asked = Rc::new(std::cell::RefCell::new(Vec::<String>::new()));
        let record = |name: &'static str| {
            let asked = asked.clone();
            move || asked.borrow_mut().push(name.to_owned())
        };
        {
            let asked = asked.clone();
            books.on_text_action(move |action, from, to| {
                asked
                    .borrow_mut()
                    .push(format!("text {action} {from}-{to}"));
            });
        }
        books.on_bookmark(record("bookmark"));
        books.on_full_screen(record("full screen"));
        books.on_look_changed(record("look"));
        books.on_mode_changed(record("mode"));
        // The right click lands on the page, where the menu opens.
        let (x, y) = (500.0_f32, 320.0_f32);
        let open = || {
            // A click below the text closes what a row left open and gives the keys back.
            click(&ui, x + 300.0, y + 800.0, Left);
            books.set_choose_from(0);
            books.set_choose_to(4);
            books.set_chosen(books.get_chosen() + 1);
            slint::platform::update_timers_and_animations();
            click(&ui, x, y, Right);
        };
        let left = x + PAD;
        let line = |wanted: Option<&'static str>| (ROW, vec![(left + 60.0, wanted)]);
        let rule = (RULE, Vec::new());
        // Highlight: four swatches of 26px, 6px apart, at the row's end.
        let swatch = |i: f32| left + INNER - (4.0 - i) * 26.0 - (3.0 - i) * 6.0 + 13.0;
        // Reading and Theme: buttons sharing the row after a 10px margin and a 48px caption; the
        // first and the last are clicked near their outer edges.
        let ends = |wanted| {
            (
                BAR,
                vec![
                    (left + 10.0 + 48.0 + 4.0 + 12.0, Some(wanted)),
                    (left + INNER - 12.0, Some(wanted)),
                ],
            )
        };
        // Each row, from the top: its height, and where across it a click asks for what. The
        // rows that go online, and Translate…, are there only in builds that hold them.
        let mut layout: Vec<MenuRow> = vec![
            line(None), // Copy
            line(Some("text 1 0-4")),
            line(Some("text 2 0-4")),
        ];
        if cfg!(feature = "network") {
            layout.extend([
                line(Some("text 3 0-4")),
                line(Some("text 10 0-4")),
                line(Some("text 9 0-4")),
            ]);
        }
        layout.extend([
            (
                BAR,
                (0..4)
                    .map(|i| {
                        (
                            swatch(i as f32),
                            Some(["text 11 0-4", "text 12 0-4", "text 13 0-4", "text 14 0-4"][i]),
                        )
                    })
                    .collect(),
            ),
            line(Some("note")), // Add note…, then a note typed in its field
            rule.clone(),
        ]);
        if cfg!(feature = "translate") {
            layout.push(line(Some("text 8 0-4"))); // Translate…
        }
        layout.extend([
            line(Some("bookmark")),
            line(Some("all")), // Select the page, then the menu again on the whole page
            line(Some("go")),  // Go to page…, then a page typed in its field
            line(None),        // Contents…
            line(Some("find")),
            rule.clone(),
            // Text size: A− and A+, 44px wide and 4px apart, at the row's end.
            (
                BAR,
                vec![
                    (left + INNER - 70.0, Some("look")),
                    (left + INNER - 22.0, Some("look")),
                ],
            ),
            ends("mode"),
            ends("look"),
            rule,
            line(Some("full screen")),
        ]);
        let mut top = y + PAD;
        let mut rows = Vec::new();
        for (height, places) in layout {
            rows.push((top + height / 2.0, places));
            top += height;
        }
        let quote = rows[1].0;
        {
            let asked = asked.clone();
            books.on_go(move |page| asked.borrow_mut().push(format!("go {page}")));
        }
        let mut clicked = 0;
        for (middle, places) in rows {
            for (across, wanted) in places {
                open();
                asked.borrow_mut().clear();
                books.set_finding(false);
                click(&ui, across, middle, Left);
                clicked += 1;
                let got = asked.borrow().clone();
                match wanted {
                    Some("find") => assert!(books.get_finding(), "Find… opens the bar"),
                    Some("all") => {
                        click(&ui, x, y, Right);
                        click(&ui, left + 60.0, quote, Left);
                        let got = asked.borrow().clone();
                        assert_eq!(got, ["text 1 0-17"], "the whole page is chosen");
                    }
                    Some("go") => {
                        press(&ui, &[Key::Control], "a");
                        press(&ui, &[], "2");
                        press(&ui, &[], Key::Return);
                        let got = asked.borrow().clone();
                        assert_eq!(got, ["go 2"], "the page field has the keys");
                    }
                    Some("note") => {
                        for key in ["H", "i"] {
                            press(&ui, &[], key);
                        }
                        press(&ui, &[], Key::Return);
                        let got = asked.borrow().clone();
                        assert_eq!(
                            got,
                            ["text 7 0-4", "text 6 0-4"],
                            "the note popup takes a note"
                        );
                    }
                    Some(wanted) => assert_eq!(got, [wanted], "the row at {middle} by {across}"),
                    None => {}
                }
            }
        }
        // Below the last row the menu has ended: the layout holds every row.
        open();
        asked.borrow_mut().clear();
        click(&ui, left + 60.0, top + ROW / 2.0, Left);
        assert!(asked.borrow().is_empty(), "no row below Full screen");
        books.set_finding(false);
        assert_eq!(books.get_mode(), 2, "the last Reading button is Continuous");
        assert_eq!(books.get_theme(), 3, "the last Theme button is Dark");
        assert!(clicked > 20, "{clicked} places clicked");
        Ok(())
    })();
    std::fs::remove_dir_all(&base)?;
    result
}
