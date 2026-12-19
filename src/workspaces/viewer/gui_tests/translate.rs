//! Tools → Translate… in the real window: English text turns into German where that direction's
//! model is in its folder; without it the window offers to fetch it, and French to German goes
//! through English. Translate online follows the service Settings chose.
use super::super::{Command, Translation};
use super::{Headless, Outcome, wait};
use slint::ComponentHandle;

#[test]
fn translate_turns_english_into_german() -> Outcome {
    match slint::platform::set_platform(Box::new(Headless)) {
        Ok(()) | Err(slint::platform::SetPlatformError::AlreadySet) => {}
        Err(error) => return Err(error.into()),
    }
    let (ui, _viewer) = super::wired(None, None)?;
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

/// Translate online follows the service Settings chose: a key is asked for where the service
/// needs one, and an address that would carry the text over plain HTTP to another computer is
/// refused before anything goes out.
#[cfg(feature = "network")]
#[test]
fn translate_online_follows_the_service_chosen() -> Outcome {
    match slint::platform::set_platform(Box::new(Headless)) {
        Ok(()) | Err(slint::platform::SetPlatformError::AlreadySet) => {}
        Err(error) => return Err(error.into()),
    }
    let (ui, _viewer) = super::wired(None, None)?;
    let translation = ui.global::<Translation>();
    assert!(translation.get_online());
    assert_eq!(translation.get_service_name(), "", "off until chosen");
    translation.set_service(1);
    translation.invoke_choice_changed(true);
    assert_eq!(translation.get_service_name(), "DeepL");
    assert!(translation.get_key_needed() && !translation.get_key_kept());
    assert!(translation.get_terms().contains(":fx"), "the terms show");
    translation.set_service(4);
    translation.set_address(" http://lt.example.org ".into());
    translation.invoke_choice_changed(true);
    assert_eq!(translation.get_address(), "http://lt.example.org");
    assert!(
        !translation.get_key_needed(),
        "LibreTranslate may need no key"
    );
    translation.set_source("Good morning.".into());
    translation.invoke_translate_online();
    wait(&ui, "the refusal", |ui| {
        !ui.global::<Translation>().get_busy()
    })?;
    let said = translation.get_status().to_string();
    assert!(said.contains("https://"), "{said}");
    assert_eq!(translation.get_result(), "");
    translation.set_service(0);
    translation.invoke_choice_changed(true);
    assert_eq!(translation.get_service_name(), "", "off again");
    Ok(())
}
