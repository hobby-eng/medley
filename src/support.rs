//! Help → Support…: the facts a problem report needs, to copy and paste: the version, the build,
//! the system's name and the desktop, as plain ASCII. Medley reads no path, user or host name
//! for them, and sends nothing anywhere.
use std::path::Path;

/// The project's issue page, where problems are reported.
pub const ISSUES: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/issues");

/// The address of a new issue whose text holds a short outline and the facts, and nothing else:
/// no path, user or host name.
pub fn new_issue() -> String {
    // A public issue does not say which build this is; Support… shows it to copy by choice.
    issue_address(&compose_public(&system_name(), desktop().as_deref()))
}

/// The facts without the build's name.
fn compose_public(system: &str, desktop: Option<&str>) -> String {
    let mut lines = vec![
        format!("Medley {}", env!("CARGO_PKG_VERSION")),
        format!(
            "System: {system} ({} {})",
            std::env::consts::OS,
            std::env::consts::ARCH
        ),
    ];
    if let Some(desktop) = desktop {
        lines.push(format!("Desktop: {desktop}"));
    }
    lines.join("\n")
}

fn issue_address(facts: &str) -> String {
    let body =
        format!("**What happened**\n\n\n**What you expected**\n\n\n**Steps**\n\n\n---\n{facts}\n");
    let mut address = format!("{ISSUES}/new?body=");
    for byte in body.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            address.push(char::from(byte));
        } else {
            address.push_str(&format!("%{byte:02X}"));
        }
    }
    address
}

/// The version, the build and the system, one fact a line.
pub fn facts() -> String {
    compose(&system_name(), desktop().as_deref())
}

fn compose(system: &str, desktop: Option<&str>) -> String {
    // The build is named only when it holds StegoCode; a build without it says nothing of it.
    let build = if cfg!(feature = "stegocode") {
        " (with StegoCode)"
    } else {
        ""
    };
    let public = compose_public(system, desktop);
    match public.split_once('\n') {
        Some((first, rest)) => format!("{first}{build}\n{rest}"),
        None => format!("{public}{build}"),
    }
}

/// The system's own name, such as "Ubuntu 26.04 LTS", from os-release (a link to it is
/// followed, as /etc/os-release usually is one); the family elsewhere.
fn system_name() -> String {
    ["/etc/os-release", "/usr/lib/os-release"]
        .iter()
        .find_map(|path| crate::files::read_small_text(Path::new(path), 64 * 1024))
        .and_then(|text| pretty_name(&text))
        .unwrap_or_else(|| std::env::consts::FAMILY.to_owned())
}

/// `PRETTY_NAME` of an os-release text, the last one as the format says, without its quotes;
/// printable ASCII only, so no character can turn or hide the text it is pasted into.
fn pretty_name(text: &str) -> Option<String> {
    let value = text
        .lines()
        .rev()
        .find_map(|line| line.trim_start().strip_prefix("PRETTY_NAME="))?;
    let value = value.trim().trim_matches(['"', '\'']);
    plain(value, 80)
}

/// The printable ASCII characters of `text`, at most `limit` of them; `None` when none is left.
fn plain(text: &str, limit: usize) -> Option<String> {
    let clean: String = text
        .chars()
        .filter(|c| c.is_ascii_graphic() || *c == ' ')
        .take(limit)
        .collect();
    let clean = clean.trim().to_owned();
    (!clean.is_empty()).then_some(clean)
}

/// The desktop and its display server, such as "GNOME, wayland".
fn desktop() -> Option<String> {
    let word = |name: &str| std::env::var(name).ok().and_then(|value| plain(&value, 40));
    match (word("XDG_CURRENT_DESKTOP"), word("XDG_SESSION_TYPE")) {
        (Some(desktop), Some(session)) => Some(format!("{desktop}, {session}")),
        (one, other) => one.or(other),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_new_issue_holds_the_facts_encoded_and_nothing_to_split_it() {
        let address = issue_address("Medley 1.0\nSystem: A & B #1");
        assert!(address.starts_with(&format!("{ISSUES}/new?body=")));
        let query = &address[ISSUES.len() + "/new?body=".len()..];
        assert!(
            query
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-._~%".contains(&b)),
            "{query}"
        );
        assert!(query.contains("Medley%201.0%0ASystem%3A%20A%20%26%20B%20%231"));
    }

    #[test]
    fn a_public_issue_never_names_the_build() {
        assert!(!compose_public("Ubuntu", Some("GNOME")).contains("StegoCode"));
        assert!(!new_issue().contains("StegoCode"));
    }

    #[test]
    fn the_facts_name_the_version_the_system_and_the_desktop() {
        let facts = compose("Ubuntu 26.04 LTS", Some("GNOME, wayland"));
        let lines: Vec<&str> = facts.lines().collect();
        assert!(lines[0].starts_with(&format!("Medley {}", env!("CARGO_PKG_VERSION"))));
        if cfg!(not(feature = "stegocode")) {
            assert!(
                !facts.contains("StegoCode"),
                "a build without it says nothing of it"
            );
        }
        assert!(lines[1].starts_with("System: Ubuntu 26.04 LTS ("));
        assert_eq!(lines[2], "Desktop: GNOME, wayland");
        assert_eq!(compose("x", None).lines().count(), 2);
        assert!(super::facts().starts_with("Medley "));
        assert!(ISSUES.starts_with("https://") && ISSUES.ends_with("/issues"));
    }

    #[test]
    fn the_system_name_comes_from_os_release_as_plain_text() {
        let text = "NAME=\"Ubuntu\"\nPRETTY_NAME=\"Old\"\n PRETTY_NAME=\"Ubuntu 26.04 LTS\"\n";
        assert_eq!(pretty_name(text).as_deref(), Some("Ubuntu 26.04 LTS"));
        let tricky = "PRETTY_NAME=\"a\u{1b}[31mb\u{202e}c\u{200b}d\u{feff}\"\n";
        assert_eq!(pretty_name(tricky).as_deref(), Some("a[31mbcd"));
        assert_eq!(pretty_name("NAME=x\n"), None);
        assert_eq!(pretty_name("PRETTY_NAME=\"\u{202e}\"\n"), None);
        assert_eq!(plain(&"x".repeat(100), 80).map(|s| s.len()), Some(80));
    }
}
