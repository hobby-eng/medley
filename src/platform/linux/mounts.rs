//! The system's table of mounted drives and shares, `/proc/self/mountinfo`, whose fifth field
//! is where each is mounted.
use std::collections::HashSet;
use std::ffi::OsString;
use std::path::PathBuf;

/// A drive or share mounted: where, whether it may be written and the kind of its files' order.
pub(super) struct Mount {
    pub point: PathBuf,
    pub writable: bool,
    #[cfg_attr(
        not(feature = "medical"),
        allow(dead_code, reason = "only the discs of scans are told from shares")
    )]
    pub kind: String,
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
                // After a lone dash, as the fields before it are of any number.
                kind: line
                    .split_once(" - ")
                    .and_then(|(_, rest)| rest.split(' ').next())
                    .unwrap_or_default()
                    .to_owned(),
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

/// Where discs, sticks and other drives put in are mounted, by name. A share is none: one that
/// no longer answers would hold up whoever looks at it.
#[cfg(feature = "medical")]
pub fn discs() -> Vec<PathBuf> {
    let mut discs = put_in(table(&read()));
    discs.sort();
    discs.dedup();
    discs
}

#[cfg(feature = "medical")]
fn put_in(mounts: Vec<Mount>) -> Vec<PathBuf> {
    const DRIVES: [&str; 16] = [
        "iso9660", "udf", "vfat", "msdos", "exfat", "ntfs", "ntfs3", "fuseblk", "ext2", "ext3",
        "ext4", "hfs", "hfsplus", "btrfs", "xfs", "f2fs",
    ];
    mounts
        .into_iter()
        .filter(|mount| DRIVES.contains(&mount.kind.as_str()))
        .map(|mount| mount.point)
        .filter(|point| {
            ["/media", "/run/media", "/mnt"]
                .iter()
                .any(|top| point.starts_with(top))
        })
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
    }

    #[cfg(feature = "medical")]
    #[test]
    fn a_share_is_no_disc() {
        let text = "90 22 8:17 / /media/me/CD ro,nosuid shared:2 - iso9660 /dev/sr0 ro\n\
                    91 22 0:52 / /mnt/share rw shared:3 master:1 - nfs4 host:/x rw\n\
                    92 22 8:2 / /home rw - ext4 /dev/sda2 rw\n";
        assert_eq!(put_in(table(text)), [PathBuf::from("/media/me/CD")]);
    }

    #[test]
    fn the_table_gives_each_mount_and_whether_it_may_be_written() {
        let text = "22 1 8:2 / / rw,relatime shared:1 - ext4 /dev/sda2 rw\n\
                    90 22 8:17 / /media/me/My\\040Disk ro,nosuid shared:2 - vfat /dev/sdb1 ro\n\
                    short line\n";
        let mounts: Vec<(PathBuf, bool)> = table(text)
            .into_iter()
            .map(|mount| (mount.point, mount.writable))
            .collect();
        assert_eq!(
            mounts,
            [
                (PathBuf::from("/"), true),
                (PathBuf::from("/media/me/My Disk"), false)
            ]
        );
    }
}
