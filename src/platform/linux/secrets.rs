//! Keys of the person's own, such as a translation service's, kept in the system keyring through
//! the Secret Service with libsecret's `secret-tool`, never in Medley's files: each under the
//! attributes `application medley` and `service <id>`. A key goes to the program and comes back
//! through a pipe, never among its arguments, and nothing is asked while StegoCode is open.
use super::tools::{ask, run_fed};
use std::ffi::OsStr;

const PROGRAM: &str = "/usr/bin/secret-tool";
const MISSING: &str = "The system keyring is reached through secret-tool, which is not \
                       installed (the libsecret-tools package).";

/// The attributes that name a service's key.
fn attributes(service: &str) -> [&OsStr; 4] {
    ["application", "medley", "service", service].map(OsStr::new)
}

/// Keeps `key` for `service` in the keyring, in place of one kept before; `label` is how the
/// keyring's own window lists it.
pub fn store(service: &str, label: &str, key: &str) -> Result<(), String> {
    let label = format!("--label={label}");
    let mut arguments = vec![OsStr::new("store"), OsStr::new(&label)];
    arguments.extend(attributes(service));
    run_fed(PROGRAM, &arguments, Some(key.as_bytes().to_vec()), MISSING)?;
    Ok(())
}

/// The key kept for `service`, if the keyring holds one.
pub fn lookup(service: &str) -> Result<Option<String>, String> {
    let mut arguments = vec![OsStr::new("lookup")];
    arguments.extend(attributes(service));
    let answer = ask(PROGRAM, &arguments, None, MISSING)?;
    if !answer.status.success() {
        // A key not found ends it without a word; a keyring that cannot be reached says why.
        return match answer.said {
            None => Ok(None),
            Some(line) => Err(format!("The system keyring did not answer: {line}")),
        };
    }
    let key = String::from_utf8(answer.bytes)
        .map_err(|_| "The key kept in the system keyring is not text.".to_owned())?;
    let key = key.trim_end_matches(['\n', '\r']);
    Ok((!key.is_empty()).then(|| key.to_owned()))
}

/// Takes the key kept for `service` out of the keyring; none kept is no error.
pub fn clear(service: &str) -> Result<(), String> {
    let mut arguments = vec![OsStr::new("clear")];
    arguments.extend(attributes(service));
    let answer = ask(PROGRAM, &arguments, None, MISSING)?;
    match answer.said {
        Some(line) if !answer.status.success() => {
            Err(format!("The system keyring did not answer: {line}"))
        }
        _ => Ok(()),
    }
}
