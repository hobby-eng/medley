//! Translate online: the service chosen in Settings, shown in every window's Translate and
//! Settings; its key kept in or taken out of the system keyring on a thread of its own, so that
//! the keyring's own window may ask to unlock it; and the translation, sent on a click from
//! Translate's thread, the key read from the keyring just before.
use super::super::super::preferences;
use super::{Main, News, Translation};
use crate::network::translate::{Choice, SERVICES, Service};
use crate::settings::Online;
use slint::ComponentHandle;

/// The service at a place of Settings' list, where 0 is none.
fn service_at(place: i32) -> Option<Service> {
    usize::try_from(place)
        .ok()
        .and_then(|place| place.checked_sub(1))
        .and_then(|at| SERVICES.get(at))
        .copied()
}

fn place_of(service: Option<Service>) -> i32 {
    service
        .and_then(|service| SERVICES.iter().position(|known| *known == service))
        .and_then(|at| i32::try_from(at + 1).ok())
        .unwrap_or(0)
}

/// The keyring keeps a key for `service`, as far as Medley marked it.
fn kept(online: &Online, service: Service) -> bool {
    online.keys.split(' ').any(|id| id == service.id())
}

/// The services marked as keeping a key, with `service` marked or not.
fn marked(keys: &str, service: Service, kept: bool) -> String {
    let mut ids: Vec<&str> = keys
        .split(' ')
        .filter(|id| !id.is_empty() && *id != service.id())
        .collect();
    if kept {
        ids.push(service.id());
    }
    ids.join(" ")
}

/// What Translate online sends with, as chosen; `None` when no service is.
pub(super) fn chosen() -> Option<(Choice, bool)> {
    let online = preferences::online();
    let service = Service::from_id(&online.service)?;
    let keyed = kept(&online, service);
    Some((
        Choice {
            service,
            address: online.address,
            region: online.region,
        },
        keyed,
    ))
}

/// Shows the choice in a window's Translate and Settings.
pub(super) fn show(ui: &Main) {
    let online = preferences::online();
    let service = Service::from_id(&online.service);
    let translation = ui.global::<Translation>();
    translation.set_service(place_of(service));
    translation.set_address(online.address.as_str().into());
    translation.set_region(online.region.as_str().into());
    translation.set_service_name(service.map_or("", Service::name).into());
    translation.set_terms(service.map_or("", Service::terms).into());
    translation.set_key_needed(service.is_some_and(Service::needs_key));
    translation.set_key_kept(service.is_some_and(|service| kept(&online, service)));
}

/// Takes the choice Settings shows as every window's, and with `save` saves the settings.
pub(super) fn choice_changed(ui: &Main, save: bool) {
    let translation = ui.global::<Translation>();
    let mut online = preferences::online();
    let service = service_at(translation.get_service());
    service
        .map_or("", Service::id)
        .clone_into(&mut online.service);
    // Only what keeps to one line of the settings file.
    online.address = translation
        .get_address()
        .trim()
        .chars()
        .filter(char::is_ascii_graphic)
        .take(300)
        .collect();
    online.region = translation
        .get_region()
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .take(40)
        .collect();
    if online != preferences::online() {
        translation.set_key_status("".into());
        preferences::set_online(online);
    }
    if save {
        ui.invoke_preferences_changed();
    }
    show(ui);
}

/// What a key typed in Settings must be: letters, digits and marks, as services give them.
fn typed_key(key: &str) -> Result<String, &'static str> {
    let key = key.trim();
    if key.is_empty() || key.len() > 512 || !key.chars().all(|c| c.is_ascii_graphic()) {
        return Err("A key holds letters, digits and marks only, with no spaces.");
    }
    Ok(key.to_owned())
}

/// Keeps a key for the service Settings shows in the keyring, or with `key` as `None` takes it
/// out, on a thread of its own; `news` hears how it went.
pub(super) fn change_key(ui: &Main, key: Option<&str>, news: &std::sync::mpsc::Sender<News>) {
    let translation = ui.global::<Translation>();
    let Some(service) = service_at(translation.get_service()) else {
        return;
    };
    let key = match key.map(typed_key).transpose() {
        Ok(key) => key,
        Err(problem) => {
            translation.set_key_status(problem.into());
            return;
        }
    };
    translation.set_key_busy(true);
    translation.set_key_status(
        if key.is_some() {
            "Keeping the key in the system keyring…"
        } else {
            "Taking the key out of the system keyring…"
        }
        .into(),
    );
    let news = news.clone();
    let keeps = key.is_some();
    let started = std::thread::Builder::new()
        .name("viewer-keyring".into())
        .spawn(move || {
            let done = match key {
                Some(key) => crate::platform::secrets::store(
                    service.id(),
                    &format!("Medley: {} key", service.name()),
                    &key,
                ),
                None => crate::platform::secrets::clear(service.id()),
            };
            let _ = news.send(News::Key(service, keeps, done));
        });
    if let Err(error) = started {
        translation.set_key_busy(false);
        translation.set_key_status(format!("The keyring could not be asked: {error}").into());
    }
}

/// How keeping or taking out a key went: marked for every window and saved when it went well.
pub(super) fn key_changed(ui: &Main, service: Service, keeps: bool, done: Result<(), String>) {
    let translation = ui.global::<Translation>();
    translation.set_key_busy(false);
    let said = match done {
        Ok(()) => {
            let mut online = preferences::online();
            online.keys = marked(&online.keys, service, keeps);
            preferences::set_online(online);
            ui.invoke_preferences_changed();
            show(ui);
            if keeps {
                format!(
                    "The key for {} is kept in the system keyring.",
                    service.name()
                )
            } else {
                format!(
                    "The key for {} is gone from the system keyring.",
                    service.name()
                )
            }
        }
        Err(error) => error,
    };
    translation.set_key_status(said.into());
}

/// Translates on Translate's thread: the key read from the keyring, then the text sent.
pub(super) fn translate(
    choice: &Choice,
    keyed: bool,
    text: &str,
    from: &str,
    to: &str,
    stop: &dyn Fn() -> bool,
) -> Result<String, String> {
    let key = if keyed {
        crate::platform::secrets::lookup(choice.service.id())?
    } else {
        None
    };
    if key.is_none() && choice.service.needs_key() {
        return Err(format!(
            "The system keyring gave no key for {}: it may be locked, or hold none; if it is \
             gone, keep it again in Tools → Settings….",
            choice.service.name()
        ));
    }
    crate::network::translate::translate(choice, key.as_deref(), text, from, to, stop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_places_and_kept_keys_agree() {
        assert_eq!(service_at(0), None);
        for (at, service) in SERVICES.into_iter().enumerate() {
            let place = i32::try_from(at + 1).unwrap_or_default();
            assert_eq!(service_at(place), Some(service));
            assert_eq!(place_of(Some(service)), place);
        }
        assert_eq!(service_at(9), None);
        let keys = marked("", Service::DeepL, true);
        assert_eq!(keys, "deepl");
        let keys = marked(&keys, Service::Google, true);
        assert_eq!(keys, "deepl google");
        assert_eq!(marked(&keys, Service::DeepL, true), "google deepl", "once");
        assert_eq!(marked(&keys, Service::DeepL, false), "google");
        let online = Online {
            keys,
            ..Online::default()
        };
        assert!(kept(&online, Service::Google) && !kept(&online, Service::Microsoft));
        assert!(typed_key("abc:fx").is_ok());
        assert!(typed_key("a b").is_err() && typed_key("").is_err());
    }
}
