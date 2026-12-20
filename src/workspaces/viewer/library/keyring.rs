//! Keys of the person's own for services online, kept in the system keyring on a thread of its
//! own, so that the keyring's own window may ask to unlock it: Translate online's and the
//! assistant's. Settings marks which services the keyring keeps a key for, by their ids.

/// What a key typed in Settings must be: letters, digits and marks, as services give them.
pub(super) fn typed(key: &str) -> Result<String, &'static str> {
    let key = key.trim();
    if key.is_empty() || key.len() > 512 || !key.chars().all(|c| c.is_ascii_graphic()) {
        return Err("A key holds letters, digits and marks only, with no spaces.");
    }
    Ok(key.to_owned())
}

/// Whether the marks say the keyring keeps a key for `id`.
pub(super) fn kept(keys: &str, id: &str) -> bool {
    keys.split(' ').any(|kept| kept == id)
}

/// The marks, with `id` marked as keeping a key or not.
pub(super) fn marked(keys: &str, id: &str, keeps: bool) -> String {
    let mut ids: Vec<&str> = keys
        .split(' ')
        .filter(|kept| !kept.is_empty() && *kept != id)
        .collect();
    if keeps {
        ids.push(id);
    }
    ids.join(" ")
}

/// Keeps `key` for `id` in the keyring under `label`, or with `key` as `None` takes it out, on
/// a thread of its own; `done` hears how it went, on that thread.
pub(super) fn change(
    id: &'static str,
    label: String,
    key: Option<String>,
    done: impl FnOnce(Result<(), String>) + Send + 'static,
) -> Result<(), String> {
    std::thread::Builder::new()
        .name("viewer-keyring".into())
        .spawn(move || {
            done(match key {
                Some(key) => crate::platform::secrets::store(id, &label, &key),
                None => crate::platform::secrets::clear(id),
            });
        })
        .map(|_| ())
        .map_err(|error| format!("The keyring could not be asked: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_typed_and_marked() {
        let keys = marked("", "deepl", true);
        assert_eq!(keys, "deepl");
        let keys = marked(&keys, "google", true);
        assert_eq!(keys, "deepl google");
        assert_eq!(marked(&keys, "deepl", true), "google deepl", "once");
        assert_eq!(marked(&keys, "deepl", false), "google");
        assert!(kept(&keys, "google") && !kept(&keys, "anthropic"));
        assert!(typed("abc:fx").is_ok());
        assert!(typed("a b").is_err() && typed("").is_err());
    }
}
