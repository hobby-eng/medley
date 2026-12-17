//! Tools → Translate… in the real window: English text turns into German where that direction's
//! model is in its folder; without it the window offers to fetch it, and French to German goes
//! through English.
use super::super::{Command, Main, Translation, library};
use super::{Headless, Outcome, wait};
use slint::ComponentHandle;
use std::rc::Rc;

#[test]
fn translate_turns_english_into_german() -> Outcome {
    match slint::platform::set_platform(Box::new(Headless)) {
        Ok(()) | Err(slint::platform::SetPlatformError::AlreadySet) => {}
        Err(error) => return Err(error.into()),
    }
    let ui = Main::new()?;
    ui.set_thumbnail_cache(false);
    ui.show()?;
    super::super::commands::wire(&ui);
    let _viewer = library::wire(&ui, Vec::new(), Rc::new(|_| {}), None)?;
    ui.invoke_run(Command::Translate);
    let translation = ui.global::<Translation>();
    assert_eq!(slint::Model::row_count(&translation.get_languages()), 7);
    // French to German needs two directions through English.
    translation.set_from(2);
    translation.set_to(1);
    translation.invoke_languages_changed();
    let both = translation.get_missing().to_string();
    translation.set_from(0);
    translation.invoke_languages_changed();
    if !translation.get_ready() {
        assert!(translation.get_missing().contains("MB"));
        return Ok(());
    }
    assert!(
        both.contains("MB") && !both.contains("about 0 MB"),
        "{both}"
    );
    translation.set_source("The weather is nice today.".into());
    translation.invoke_translate();
    wait(&ui, "the translation", |ui| {
        !ui.global::<Translation>().get_busy()
    })?;
    let result = translation.get_result().to_string();
    assert!(
        result.contains("Wetter"),
        "{result} · {}",
        translation.get_status()
    );
    Ok(())
}
