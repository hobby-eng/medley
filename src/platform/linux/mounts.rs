//! The system's table of mounted drives and shares, `/proc/self/mountinfo`, whose fifth field
//! is where each is mounted.
use std::collections::HashSet;
use std::ffi::OsString;
use std::path::PathBuf;

/// A drive or share mounted: where, and whether it may be written.
pub(super) struct Mount {
    pub point: PathBuf,
    pub writable: bool,
}

/// The system's table as it stands; empty when it cannot be read.
pub(super) fn read() -> String {
    std::fs::read_to_string("/proc/self/mountinfo").unwrap_or_default()
}

/// The mounts a table's text lists; a line too short is passed over.
pub(super) fn table(text: &str) -> Vec<Mount> {
    text.lines()
        .filter_map(|line| {
            let mut fields = line.split(' ').skip(4);
            let point = unescape(fields.next()?);
            let options = fields.next()?;
            Some(Mount {
                point,
                writable: !options.split(',').any(|option| option == "ro"),
            })
        })
        .collect()
}

/// Where drives and shares are mounted.
pub fn points() -> HashSet<PathBuf> {
    table(&read())
        .into_iter()
        .map(|mount| mount.point)
        .collect()
}

/// A `mountinfo` path with its octal escapes (`\040` for a space) decoded, byte for byte.
pub(super) fn unescape(field: &str) -> PathBuf {
    use std::os::unix::ffi::OsStringExt;
    let bytes = field.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\'
            && let Some(code) = field
                .get(i + 1..i + 4)
                .and_then(|digits| u8::from_str_radix(digits, 8).ok())
        {
            out.push(code);
            i += 4;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    PathBuf::from(OsString::from_vec(out))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_reads_its_escapes_back() {
        assert_eq!(
            unescape("/media/My\\040Disk"),
            PathBuf::from("/media/My Disk")
        );
        assert_eq!(unescape("/a\\134b"), PathBuf::from("/a\\b"));
        assert_eq!(
            unescape("/plain\\9"),
            PathBuf::from("/plain\\9"),
            "not an escape"
        );
        assert!(
            points().contains(&PathBuf::from("/")),
            "the root is mounted"
        );
    }
}
