//! The text of album and collection files: `key = value` lines a person can read and edit. A
//! path is written as UTF-8 with `%XX` for `%`, control characters, whitespace other than a plain
//! space, a final space and bytes that are not UTF-8, so every path the system allows fits on one
//! line, survives the trimming of the line and reads back byte for byte.
use std::path::{Path, PathBuf};

/// The lines of a file that are neither blank nor comments, trimmed, each with its key and value
/// when it is a `key = value` line. Keys and values come back without the spaces around them.
pub(super) fn entries(text: &str) -> impl Iterator<Item = (Option<(&str, &str)>, &str)> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| {
            let pair = line
                .split_once('=')
                .map(|(key, value)| (key.trim(), value.trim()));
            (pair, line)
        })
}

/// A path as one line of text that `decode_path` turns back into the same bytes.
pub(super) fn encode_path(path: &Path) -> String {
    let bytes = path.as_os_str().as_encoded_bytes();
    let mut text = String::with_capacity(bytes.len());
    for chunk in bytes.utf8_chunks() {
        for c in chunk.valid().chars() {
            if c == '%' || c.is_control() || (c.is_whitespace() && c != ' ') {
                let mut buffer = [0_u8; 4];
                for byte in c.encode_utf8(&mut buffer).bytes() {
                    escape(&mut text, byte);
                }
            } else {
                text.push(c);
            }
        }
        for byte in chunk.invalid() {
            escape(&mut text, *byte);
        }
    }
    // A final space would be lost when a line is trimmed.
    if text.ends_with(' ') {
        text.pop();
        text.push_str("%20");
    }
    text
}

fn escape(text: &mut String, byte: u8) {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    text.push('%');
    text.push(char::from(HEX[usize::from(byte >> 4)]));
    text.push(char::from(HEX[usize::from(byte & 0x0F)]));
}

/// The path a line names; `None` for a broken `%` sequence or a path that is not absolute.
pub(super) fn decode_path(text: &str) -> Option<PathBuf> {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.as_bytes();
    while let Some((&first, tail)) = rest.split_first() {
        if first == b'%' {
            let pair = tail
                .get(..2)
                .filter(|p| p.iter().all(u8::is_ascii_hexdigit))?;
            let digits = std::str::from_utf8(pair).ok()?;
            bytes.push(u8::from_str_radix(digits, 16).ok()?);
            rest = tail.get(2..)?;
        } else {
            bytes.push(first);
            rest = tail;
        }
    }
    let path = from_bytes(bytes)?;
    path.is_absolute().then_some(path)
}

/// A path from the bytes `encode_path` wrote: any bytes on Unix; text elsewhere, where every name
/// the system stores as Unicode reads back the same.
#[cfg(unix)]
fn from_bytes(bytes: Vec<u8>) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStringExt;
    Some(PathBuf::from(std::ffi::OsString::from_vec(bytes)))
}
#[cfg(not(unix))]
fn from_bytes(bytes: Vec<u8>) -> Option<PathBuf> {
    String::from_utf8(bytes).ok().map(PathBuf::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn paths_read_back_byte_for_byte() {
        use std::os::unix::ffi::OsStringExt;
        let odd = std::ffi::OsString::from_vec(b"/p/caf\xC3\xA9 50%\n\xFF end ".to_vec());
        let samples = [
            PathBuf::from("/home/a/Pictures/beach.jpg"),
            PathBuf::from("/home/a/Фото/лето 2026.jpg"),
            PathBuf::from(odd),
        ];
        for path in samples {
            let line = encode_path(&path);
            assert!(!line.contains('\n') && !line.ends_with(' '), "{line}");
            assert_eq!(decode_path(&line), Some(path));
        }
        assert_eq!(
            encode_path(Path::new("/p/caf\u{e9} 50%\n end ")),
            "/p/caf\u{e9} 50%25%0A end%20"
        );
    }

    #[test]
    #[cfg_attr(
        not(unix),
        ignore = "Unix paths; the Windows path tests are still to write"
    )]
    fn broken_or_relative_paths_are_refused() {
        assert_eq!(decode_path("/p/a%2"), None);
        assert_eq!(decode_path("/p/a%zz.jpg"), None);
        assert_eq!(decode_path("/p/a%+1.jpg"), None);
        assert_eq!(decode_path("relative/a.jpg"), None);
        assert_eq!(decode_path("%2Fp%2Fa.jpg"), Some(PathBuf::from("/p/a.jpg")));
    }

    #[test]
    fn entries_skip_comments_and_keep_values_whole() {
        let text = "# comment\n\nname = Sea = blue \nnonsense\n  photo=12 /a b.jpg\n";
        let found: Vec<_> = entries(text).collect();
        assert_eq!(
            found,
            vec![
                (Some(("name", "Sea = blue")), "name = Sea = blue"),
                (None, "nonsense"),
                (Some(("photo", "12 /a b.jpg")), "photo=12 /a b.jpg")
            ]
        );
    }

    #[test]
    #[cfg_attr(
        not(unix),
        ignore = "Unix paths; the Windows path tests are still to write"
    )]
    fn whitespace_that_a_trim_would_lose_is_escaped() {
        let path = PathBuf::from("/p/name\u{a0}\u{3000}");
        let line = encode_path(&path);
        assert_eq!(line, "/p/name%C2%A0%E3%80%80");
        assert_eq!(decode_path(line.trim()), Some(path));
    }
}
