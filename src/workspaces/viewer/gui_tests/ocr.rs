//! Tools → Recognize text… in the real window: a photo with printed lines in English, German and
//! Russian is read back, line by line, where the text models are in their folder; without them
//! the window says how to get them.
use super::super::{Command, TextRecognition};
use super::{Headless, Outcome, wait};
use slint::ComponentHandle;

#[test]
fn recognize_text_reads_the_selected_photo() -> Outcome {
    match slint::platform::set_platform(Box::new(Headless)) {
        Ok(()) | Err(slint::platform::SetPlatformError::AlreadySet) => {}
        Err(error) => return Err(error.into()),
    }
    let font = std::path::Path::new("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf");
    if !font.is_file() {
        return Ok(());
    }
    let mut nonce = [0_u8; 8];
    getrandom::fill(&mut nonce)?;
    let base = std::env::temp_dir().join(format!("medley-ocr-{:x}", u64::from_le_bytes(nonce)));
    std::fs::create_dir(&base)?;
    let result = (|| -> Outcome {
        let photo = base.join("note.png");
        page(font, &photo)?;
        let (ui, _viewer) = super::wired(&base.join("data"), None)?;
        ui.invoke_browser_drop(base.to_string_lossy().as_ref().into());
        wait(&ui, "the photo", |ui| {
            slint::Model::row_count(&ui.get_browser_rows()) == 1
        })?;
        ui.invoke_browser_select(0);
        ui.invoke_run(Command::RecognizeText);
        let recognition = ui.global::<TextRecognition>();
        assert_eq!(recognition.get_name().as_str(), "note.png");
        if !recognition.get_ready() {
            assert!(
                recognition.get_text().is_empty(),
                "nothing read without models"
            );
            return Ok(());
        }
        wait(&ui, "the text", |ui| {
            !ui.global::<TextRecognition>().get_busy()
        })?;
        let text = recognition.get_text().to_string();
        assert_eq!(
            text,
            "Recognize text works\nGrüße aus München\nПривет, мир",
            "{}",
            recognition.get_status()
        );
        // On the photo…: the lines go to Translate one a paragraph; Lay on the photo writes a
        // copy with what Translate gives in their place.
        #[cfg(feature = "translate")]
        {
            use super::super::Translation;
            recognition.invoke_translate_photo();
            let translation = ui.global::<Translation>();
            assert!(translation.get_photo());
            assert_eq!(
                translation.get_source().as_str(),
                "Recognize text works\n\nGrüße aus München\n\nПривет, мир"
            );
            translation.set_result("Text works\n\nGreetings from Munich\n\nHello, world".into());
            translation.invoke_lay_on_photo();
            let copy = base.join("note-translated.png");
            wait(&ui, "the copy with the translation", |_| copy.is_file())?;
            let laid = image::open(&copy)?;
            let page = image::open(&photo)?;
            assert_eq!((laid.width(), laid.height()), (page.width(), page.height()));
            assert_ne!(
                laid.to_rgba8(),
                page.to_rgba8(),
                "the lines are written over"
            );
        }
        Ok(())
    })();
    std::fs::remove_dir_all(&base)?;
    result
}

/// A white page with three printed lines, drawn by the editor's Add text at the top, the
/// middle and the bottom on the left.
fn page(font: &std::path::Path, into: &std::path::Path) -> Outcome {
    let font = std::sync::Arc::new(std::fs::read(font)?);
    let mut image = image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
        900,
        300,
        image::Rgb([255, 255, 255]),
    ));
    for (line, place) in [
        ("Recognize text works", 0),
        ("Grüße aus München", 3),
        ("Привет, мир", 6),
    ] {
        let mark = crate::media::text::TextMark {
            text: line.into(),
            size: 110_000,
            colour: [0, 0, 0],
            opacity: 100,
            place,
            shadow: false,
            at: None,
            style: crate::media::text::Style::default(),
            font: font.clone(),
            face: 0,
        };
        image = crate::media::text::draw(&image, &mark);
    }
    image.save(into)?;
    Ok(())
}
