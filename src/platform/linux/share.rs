//! Send to on Linux: the programs and places found on this computer. Medley itself uses no
//! network; a mail program, Telegram Desktop, the Bluetooth sender, KDE Connect or GSConnect, or
//! the client of a synced folder carries the photos on.
//!
//! Grants (CORE-55): each helper runs by absolute path with no terminal, in a process group of its
//! own and with Medley's environment, and gets absolute photo paths as its only file arguments,
//! except that Email to a Thunderbird from a snap starts `/snap/bin/thunderbird` itself with
//! `-compose` and the photos as percent-encoded `file:` URIs in that one argument, and Medley
//! collects that Thunderbird when it ends; either way that tells that program, and whoever it
//! sends to, the photos' paths and content. Phones are listed only while their service already
//! runs on the session bus (`NameHasOwner` first), so looking for targets never starts KDE
//! Connect's daemon, which would announce the computer on the network; each listing has a deadline
//! and its answer only names devices. A synced folder (Dropbox, Google Drive) or a removable drive
//! gets copies made by `files::copies`, which never replace a file. None of this runs while
//! StegoCode is open, since the viewer windows are hidden then.
use super::desktop::{detached, file_uri};
use crate::platform::Target;
use std::ffi::OsString;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// How long a program that lists phones may take before Medley stops waiting.
const LIST_DEADLINE: Duration = Duration::from_secs(2);
/// How long a sending program may take to fail before Medley says it took the photos; a program
/// such as Telegram keeps running after it took them.
const START_DEADLINE: Duration = Duration::from_secs(2);
/// The most photos one Send to hands over; more would start a program per photo for minutes.
pub const MAX_PHOTOS: usize = 200;

/// How a target receives photos.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Way {
    /// A program started once with every photo: after `option` each (e-mail's `--attach`), after
    /// `option` once (Telegram's `-sendpath` takes every argument after it), or alone.
    Program {
        program: PathBuf,
        option: Option<&'static str>,
        each: bool,
    },
    /// `kdeconnect-cli --share` to one device, once per photo.
    KdeConnect { device: String },
    /// GSConnect's share action of one device on the session bus, once per photo.
    GsConnect { device: String },
    /// Copies in a folder: a synced folder or a removable drive.
    Folder(PathBuf),
}

/// The helpers Send to looks for, by absolute path.
const EMAIL: &str = "/usr/bin/xdg-email";
/// Says which program opens `mailto:` links, which `xdg-email` hands the photos to.
const XDG_MIME: &str = "/usr/bin/xdg-mime";
/// Words in the names of browsers' desktop entries: a browser opens a `mailto:` link without
/// the photos, or a web mail page that cannot reach them.
const BROWSERS: [&str; 10] = [
    "firefox",
    "chrom",
    "brave",
    "opera",
    "vivaldi",
    "epiphany",
    "falkon",
    "edge",
    "librewolf",
    "konqueror",
];
/// Thunderbird from a snap, which `xdg-email` does not recognise.
const THUNDERBIRD_SNAP: &str = "/snap/bin/thunderbird";
/// The longest single argument Linux passes to a program (`MAX_ARG_STRLEN`).
const LONGEST_ARGUMENT: usize = 128 * 1024;
const TELEGRAM: [&str; 2] = ["/usr/bin/telegram-desktop", "/snap/bin/telegram-desktop"];
const BLUETOOTH: &str = "/usr/bin/bluetooth-sendto";
const KDE_CONNECT: &str = "/usr/bin/kdeconnect-cli";
const GDBUS: &str = "/usr/bin/gdbus";
/// The session bus names of the phone services.
const KDE_CONNECT_NAME: &str = "org.kde.kdeconnect";
const GSCONNECT: &str = "org.gnome.Shell.Extensions.GSConnect";

/// The targets found on this computer, in the menu's order.
pub fn targets() -> Vec<Target> {
    let mut found = Vec::new();
    let program = |name: &str, path: &str, option: Option<&'static str>, each: bool| Target {
        name: name.into(),
        way: Way::Program {
            program: path.into(),
            option,
            each,
        },
    };
    if Path::new(EMAIL).is_file() {
        found.push(program("Email", EMAIL, Some("--attach"), true));
    }
    if let Some(path) = TELEGRAM.iter().find(|path| Path::new(path).is_file()) {
        found.push(program("Telegram", path, Some("-sendpath"), false));
    }
    if Path::new(BLUETOOTH).is_file() {
        found.push(program("Bluetooth device", BLUETOOTH, None, false));
    }
    if running(KDE_CONNECT_NAME) {
        found.extend(kde_connect_devices());
    }
    if running(GSCONNECT) {
        found.extend(gsconnect_devices());
    }
    found.extend(synced_folders());
    found.extend(drives());
    found
}

/// Hands the photos to the target; returns what the status line says.
pub fn send(target: &Target, photos: &[PathBuf]) -> Result<String, String> {
    if photos.len() > MAX_PHOTOS {
        return Err(format!(
            "Send to takes at most {MAX_PHOTOS} photos at a time; select fewer."
        ));
    }
    // A relative path would reach a program that runs in another folder, or read as an option.
    let photos = photos
        .iter()
        .map(std::path::absolute)
        .collect::<std::io::Result<Vec<_>>>()
        .map_err(|e| e.to_string())?;
    let photos = &photos[..];
    match &target.way {
        Way::Program {
            program,
            option,
            each,
        } => {
            let mut command = if program.as_os_str() == EMAIL && mail_program()? {
                let mut command = detached(THUNDERBIRD_SNAP);
                command.arg("-compose").arg(snap_compose(photos)?);
                command
            } else {
                let mut command = detached(&program.to_string_lossy());
                command.args(arguments(*option, *each, photos));
                command
            };
            let child = command
                .spawn()
                .map_err(|e| format!("Could not start {}: {e}", target.name))?;
            started(child, &target.name)?;
            Ok(format!(
                "Handed {} to {}.",
                count(photos.len()),
                target.name
            ))
        }
        Way::KdeConnect { device } => each(photos, |photo| {
            detached(KDE_CONNECT)
                .arg("--share")
                .arg(photo)
                .args(["-d", device])
                .status()
                .is_ok_and(|status| status.success())
        })
        .map(|()| format!("Sent {} to {}.", count(photos.len()), target.name)),
        Way::GsConnect { device } => each(photos, |photo| {
            // A file URI holds no quote: every byte outside the unreserved set is encoded.
            let action = format!("[<('{}', false)>]", file_uri(photo));
            detached(GDBUS)
                .args([
                    "call",
                    "--session",
                    "--timeout",
                    "10",
                    "--dest",
                    GSCONNECT,
                    "--object-path",
                    device,
                    "--method",
                    "org.gtk.Actions.Activate",
                    "shareFile",
                    &action,
                    "{}",
                ])
                .status()
                .is_ok_and(|status| status.success())
        })
        .map(|()| format!("Sent {} to {}.", count(photos.len()), target.name)),
        Way::Folder(folder) => crate::files::copies::copy_all(photos, folder)
            .map(|done| format!("Copied {} to {}.", count(done.len()), target.name)),
    }
}

/// Checks that an email program, not a browser, opens `mailto:` links; `xdg-email` hands it
/// the photos as attachments. Says whether that program is Thunderbird from a snap: `xdg-email`
/// takes its program for snapd and gives it a `mailto:` link whose attachments it drops, so
/// Medley starts it with `-compose` itself.
fn mail_program() -> Result<bool, String> {
    if !Path::new(XDG_MIME).is_file() {
        return Ok(false);
    }
    // When the desktop cannot say, xdg-email tries on its own.
    match output_within(XDG_MIME, &["query", "default", "x-scheme-handler/mailto"]) {
        Some(handler) => {
            let handler = handler.trim();
            mail_handler(handler)?;
            Ok(snap_thunderbird(handler) && Path::new(THUNDERBIRD_SNAP).is_file())
        }
        None => Ok(false),
    }
}

/// Whether the desktop entry `handler` is Thunderbird's from a snap.
fn snap_thunderbird(handler: &str) -> bool {
    handler.eq_ignore_ascii_case("thunderbird_thunderbird.desktop")
}

/// The `-compose` argument for Thunderbird from a snap, or why it cannot take the photos.
fn snap_compose(photos: &[PathBuf]) -> Result<String, String> {
    // The snap's confinement checks the file a link leads to.
    let real = |path: &Path| std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let home = std::env::var_os("HOME").map(|home| real(Path::new(&home)));
    let unreachable: Vec<String> = photos
        .iter()
        .filter(|photo| {
            !home
                .as_deref()
                .is_some_and(|home| snap_reads(&real(photo), home))
        })
        .map(|photo| crate::files::label(photo))
        .collect();
    if let Some(first) = unreachable.first() {
        let more = match unreachable.len() {
            1 => String::new(),
            n => format!(" and {} more", n - 1),
        };
        return Err(format!(
            "Thunderbird from a snap reads only the home folder outside hidden folders, so it \
             cannot attach {first}{more}: copy the photos there first."
        ));
    }
    let argument = compose(photos);
    if argument.len() >= LONGEST_ARGUMENT {
        return Err("The photos' names are too long for one email: select fewer.".into());
    }
    Ok(argument)
}

/// Whether a snap with the `home` interface reads `photo`: a file in the home folder and in
/// none of its hidden folders.
fn snap_reads(photo: &Path, home: &Path) -> bool {
    photo.strip_prefix(home).is_ok_and(|inside| {
        inside.components().all(|part| {
            matches!(part, std::path::Component::Normal(name)
                if !name.as_encoded_bytes().starts_with(b"."))
        })
    })
}

/// Thunderbird's `-compose` argument that attaches the photos. A file URI holds no quote and no
/// comma, which would end the list: every byte outside the unreserved set is encoded.
fn compose(photos: &[PathBuf]) -> String {
    let uris: Vec<String> = photos.iter().map(|photo| file_uri(photo)).collect();
    format!("attachment='{}'", uris.join(","))
}

/// Whether the desktop entry `handler` is an email program.
fn mail_handler(handler: &str) -> Result<(), String> {
    let name = handler.to_lowercase();
    if name.is_empty() {
        return Err(
            "No email program is set up: install Thunderbird or Evolution, or choose \
                    another target."
                .into(),
        );
    }
    if BROWSERS.iter().any(|browser| name.contains(browser)) {
        return Err(format!(
            "Email links open in a browser ({}), which cannot attach photos: install Thunderbird \
             or Evolution and make it the email program in the system settings.",
            handler.trim_end_matches(".desktop")
        ));
    }
    Ok(())
}

/// Waits a little for a sending program: one that fails at once is reported, one that runs on
/// took the photos and is collected by a thread of its own, so that no zombie stays.
fn started(mut child: std::process::Child, name: &str) -> Result<(), String> {
    let since = Instant::now();
    while since.elapsed() < START_DEADLINE {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(()),
            Ok(Some(status)) => {
                return Err(format!("{name} did not take the photos ({status})."));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(error) => return Err(format!("{name}: {error}")),
        }
    }
    std::thread::Builder::new()
        .name("viewer-reaper".into())
        .spawn(move || child.wait())
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// "1 photo" or "3 photos".
fn count(photos: usize) -> String {
    match photos {
        1 => "1 photo".into(),
        n => format!("{n} photos"),
    }
}

/// Runs `one` for every photo and says which failed.
fn each(photos: &[PathBuf], one: impl Fn(&Path) -> bool) -> Result<(), String> {
    let failed: Vec<String> = photos
        .iter()
        .filter(|photo| !one(photo))
        .map(|photo| crate::files::label(photo))
        .collect();
    match failed.len() {
        0 => Ok(()),
        _ => Err(format!("Could not send {}.", failed.join(", "))),
    }
}

/// The arguments that hand every photo to a program: after `option` each time when `each`,
/// after `option` once, or alone.
fn arguments(option: Option<&'static str>, each: bool, photos: &[PathBuf]) -> Vec<OsString> {
    let paths = photos.iter().map(|photo| photo.as_os_str().to_owned());
    match (option, each) {
        (Some(option), true) => paths
            .flat_map(|path| [OsString::from(option), path])
            .collect(),
        (Some(option), false) => std::iter::once(OsString::from(option))
            .chain(paths)
            .collect(),
        (None, _) => paths.collect(),
    }
}

/// The text a program printed, or `None` when it failed or took longer than the deadline, in
/// which case it is stopped. Its output is read while it runs, so a long answer cannot stall it.
fn output_within(program: &str, arguments: &[&str]) -> Option<String> {
    use std::process::Stdio;
    let mut child = std::process::Command::new(program)
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .ok()?;
    let mut stdout = child.stdout.take()?;
    let reader = std::thread::Builder::new()
        .name("viewer-listing".into())
        .spawn(move || {
            let mut text = String::new();
            std::io::Read::read_to_string(&mut stdout, &mut text).map(|_| text)
        })
        .ok();
    let since = Instant::now();
    let succeeded = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status.success(),
            Ok(None) if since.elapsed() > LIST_DEADLINE => {
                let _ = child.kill();
                let _ = child.wait();
                break false;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
            Err(_) => break false,
        }
    };
    let text = reader?.join().ok()?.ok()?;
    succeeded.then_some(text)
}

/// Whether a service owns `name` on the session bus now.
fn running(name: &str) -> bool {
    Path::new(GDBUS).is_file()
        && output_within(
            GDBUS,
            &[
                "call",
                "--session",
                "--timeout",
                "2",
                "--dest",
                "org.freedesktop.DBus",
                "--object-path",
                "/org/freedesktop/DBus",
                "--method",
                "org.freedesktop.DBus.NameHasOwner",
                name,
            ],
        )
        .is_some_and(|answer| answer.trim() == "(true,)")
}

/// The phones KDE Connect reaches now: `id name` lines of `kdeconnect-cli -a --id-name-only`.
fn kde_connect_devices() -> Vec<Target> {
    if !Path::new(KDE_CONNECT).is_file() {
        return Vec::new();
    }
    let text = output_within(KDE_CONNECT, &["-a", "--id-name-only"]).unwrap_or_default();
    kde_connect_lines(&text)
}

fn kde_connect_lines(text: &str) -> Vec<Target> {
    text.lines()
        .filter_map(|line| line.trim().split_once(' '))
        .map(|(id, name)| Target {
            name: format!("{} (KDE Connect)", name.trim()),
            way: Way::KdeConnect { device: id.into() },
        })
        .collect()
}

/// The phones GSConnect, the GNOME Shell extension that speaks KDE Connect's protocol, knows and
/// reaches now, from its object manager on the session bus.
fn gsconnect_devices() -> Vec<Target> {
    let text = output_within(
        GDBUS,
        &[
            "call",
            "--session",
            "--timeout",
            "2",
            "--dest",
            GSCONNECT,
            "--object-path",
            "/org/gnome/Shell/Extensions/GSConnect",
            "--method",
            "org.freedesktop.DBus.ObjectManager.GetManagedObjects",
        ],
    )
    .unwrap_or_default();
    gsconnect_objects(&text)
}

/// The paired and connected devices in `gdbus`'s printed answer: each device object path is
/// followed by its properties, among them `'Name': <'…'>` (or `<"…">` for a name with a quote),
/// `'Paired': <true>` and `'Connected': <true>`.
fn gsconnect_objects(text: &str) -> Vec<Target> {
    const PREFIX: &str = "/org/gnome/Shell/Extensions/GSConnect/Device/";
    let mut found = Vec::new();
    for (start, _) in text.match_indices(&format!("objectpath '{PREFIX}")) {
        let rest = &text[start + "objectpath '".len()..];
        let Some(end) = rest.find('\'') else { continue };
        let path = &rest[..end];
        // The device's part of the answer ends where the next object starts.
        let part = &rest[end..];
        let part = &part[..part.find("objectpath '").unwrap_or(part.len())];
        if !path[PREFIX.len()..].contains('/')
            && part.contains("'Connected': <true>")
            && part.contains("'Paired': <true>")
            && let Some(name) = quoted_after(part, "'Name': <")
        {
            found.push(Target {
                name: format!("{name} (GSConnect)"),
                way: Way::GsConnect {
                    device: path.into(),
                },
            });
        }
    }
    found
}

/// The text quoted right after `key`, in single or double quotes.
fn quoted_after(text: &str, key: &str) -> Option<String> {
    let after = text.split_once(key)?.1;
    let quote = after.chars().next().filter(|c| *c == '\'' || *c == '"')?;
    let inner = &after[1..];
    inner
        .find(&format!("{quote}>"))
        .map(|end| inner[..end].to_owned())
        .filter(|name| !name.is_empty())
}

/// The folders that a sync client uploads from: Dropbox, a Google Drive folder, and Google Drive
/// mounted by GNOME Online Accounts.
fn synced_folders() -> Vec<Target> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let mut found = Vec::new();
    for (name, folder) in [("Dropbox", "Dropbox"), ("Google Drive", "Google Drive")] {
        if let Some(path) = home.as_ref().map(|home| home.join(folder))
            && path.is_dir()
        {
            found.push(Target {
                name: name.into(),
                way: Way::Folder(path),
            });
        }
    }
    let mounts = std::env::var_os("XDG_RUNTIME_DIR").map(|run| PathBuf::from(run).join("gvfs"));
    for entry in mounts
        .and_then(|folder| std::fs::read_dir(folder).ok())
        .into_iter()
        .flatten()
        .flatten()
    {
        let name = entry.file_name().to_string_lossy().into_owned();
        if let Some(account) = name
            .strip_prefix("google-drive:")
            .and_then(|rest| rest.split(',').find_map(|part| part.strip_prefix("user=")))
        {
            let root = entry.path();
            let mine = root.join("My Drive");
            found.push(Target {
                name: format!("Google Drive ({account})"),
                way: Way::Folder(if mine.is_dir() { mine } else { root }),
            });
        }
    }
    found
}

/// The writable removable drives that the desktop mounted for this account: udisks mounts them
/// in `/run/media/<user>/` or `/media/<user>/`.
fn drives() -> Vec<Target> {
    let user = std::env::var("USER")
        .or_else(|_| std::env::var("LOGNAME"))
        .unwrap_or_default();
    match std::fs::read_to_string("/proc/self/mountinfo") {
        Ok(text) if !user.is_empty() => removable(&text, &user),
        _ => Vec::new(),
    }
}

/// The drives listed in `mountinfo` text under the user's media folders; read-only mounts are
/// left out.
fn removable(mountinfo: &str, user: &str) -> Vec<Target> {
    use std::os::unix::ffi::OsStrExt;
    let roots = [format!("/run/media/{user}/"), format!("/media/{user}/")];
    let mut drives: Vec<(String, PathBuf)> = mountinfo
        .lines()
        .filter_map(|line| {
            let fields: Vec<&str> = line.split(' ').collect();
            let folder = unescape(fields.get(4)?);
            if fields.get(5)?.split(',').any(|option| option == "ro") {
                return None;
            }
            let bytes = folder.as_os_str().as_bytes();
            let name = roots
                .iter()
                .find_map(|root| bytes.strip_prefix(root.as_bytes()))?;
            (!name.is_empty() && !name.contains(&b'/'))
                .then(|| (String::from_utf8_lossy(name).into_owned(), folder.clone()))
        })
        .collect();
    drives.sort_by_key(|(name, _)| name.to_lowercase());
    drives.dedup();
    drives
        .into_iter()
        .map(|(name, folder)| Target {
            name: format!("{name} (drive)"),
            way: Way::Folder(folder),
        })
        .collect()
}

/// A `mountinfo` path with its octal escapes (`\040` for a space) decoded, byte for byte.
fn unescape(field: &str) -> PathBuf {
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
    fn thunderbird_gets_the_photos_with_compose() {
        assert!(snap_thunderbird("thunderbird_thunderbird.desktop"));
        // xdg-email itself gives these Thunderbirds the photos.
        assert!(!snap_thunderbird("thunderbird.desktop"));
        assert!(!snap_thunderbird("userapp-Thunderbird-ABC123.desktop"));
        assert!(!snap_thunderbird("org.gnome.Evolution.desktop"));
        let home = Path::new("/home/u");
        assert!(snap_reads(Path::new("/home/u/Pictures/a.jpg"), home));
        assert!(!snap_reads(Path::new("/home/u/.cache/a.jpg"), home));
        assert!(!snap_reads(Path::new("/home/u/Pictures/../.x/a.jpg"), home));
        assert!(!snap_reads(Path::new("/media/u/card/a.jpg"), home));
        assert!(!snap_reads(Path::new("/home/user2/a.jpg"), home));
        assert_eq!(
            compose(&[PathBuf::from("/p/a b.jpg"), PathBuf::from("/p/it's,1.jpg")]),
            "attachment='file:///p/a%20b.jpg,file:///p/it%27s%2C1.jpg'"
        );
    }

    #[test]
    fn email_needs_an_email_program_not_a_browser() {
        assert!(mail_handler("thunderbird.desktop").is_ok());
        assert!(mail_handler("org.gnome.Evolution.desktop").is_ok());
        assert!(
            mail_handler("firefox_firefox.desktop").is_err_and(|e| e.contains("firefox_firefox"))
        );
        assert!(mail_handler("google-chrome.desktop").is_err());
        assert!(mail_handler("").is_err_and(|e| e.contains("No email program")));
        for handler in ["", "firefox.desktop"] {
            assert!(
                mail_handler(handler).is_err_and(|e| !e.contains("  ")),
                "one space apart"
            );
        }
    }

    #[test]
    fn removable_drives_come_from_the_user_media_folders() {
        let text = "\
36 25 8:1 / / rw,relatime shared:1 - ext4 /dev/sda1 rw
90 36 8:17 / /run/media/ann/My\\040Card rw,nosuid shared:50 - vfat /dev/sdb1 rw
91 36 8:33 / /media/ann/BACKUP rw,nosuid shared:51 - exfat /dev/sdc1 rw
92 36 8:49 / /run/media/bob/OTHER rw shared:52 - vfat /dev/sdd1 rw
93 36 8:65 / /run/media/ann/DVD ro,nosuid shared:53 - iso9660 /dev/sr0 ro
94 36 8:81 / /run/media/ann/a/b rw shared:54 - vfat /dev/sde1 rw
95 36 8:97 / /run/media/ann/caf\\351 rw shared:55 - vfat /dev/sdf1 rw";
        let found = removable(text, "ann");
        let names: Vec<&str> = found.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(
            names,
            ["BACKUP (drive)", "caf\u{fffd} (drive)", "My Card (drive)"]
        );
        assert_eq!(
            found[2].way,
            Way::Folder(PathBuf::from("/run/media/ann/My Card"))
        );
        // A name that is not UTF-8 keeps its bytes in the path.
        assert!(matches!(&found[1].way, Way::Folder(path) if path.as_os_str().len() == 19));
        assert!(removable("", "ann").is_empty() && removable("broken line", "ann").is_empty());
    }

    #[test]
    fn phones_are_read_from_the_helpers_answers() {
        let kde = kde_connect_lines("abc123 Pixel 8\n\nlonely\n def Tablet \n");
        let names: Vec<&str> = kde.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, ["Pixel 8 (KDE Connect)", "Tablet (KDE Connect)"]);
        assert_eq!(
            kde[0].way,
            Way::KdeConnect {
                device: "abc123".into()
            }
        );
        let device = |id: &str, connected: bool, paired: bool, name: &str| {
            format!(
                "objectpath '/org/gnome/Shell/Extensions/GSConnect/Device/{id}': \
                 {{'org.gnome.Shell.Extensions.GSConnect.Device': {{'Connected': <{connected}>, \
                 'Paired': <{paired}>, 'Name': <{name}>}}}}, "
            )
        };
        let answer = format!(
            "({{{}{}{}{}}},)",
            device("aa11", true, true, "'Phone'"),
            device("bb22", false, true, "'Old'"),
            device("cc33", true, false, "'Stranger'"),
            device("dd44", true, true, "\"Ann's phone\""),
        );
        let gs: Vec<String> = gsconnect_objects(&answer)
            .into_iter()
            .map(|t| t.name)
            .collect();
        assert_eq!(gs, ["Phone (GSConnect)", "Ann's phone (GSConnect)"]);
        assert!(gsconnect_objects("").is_empty());
    }

    #[test]
    fn programs_get_the_photos_as_each_one_expects() {
        let photos = [PathBuf::from("/p/a.jpg"), PathBuf::from("/p/b.jpg")];
        assert_eq!(
            arguments(Some("--attach"), true, &photos),
            ["--attach", "/p/a.jpg", "--attach", "/p/b.jpg"]
        );
        assert_eq!(
            arguments(Some("-sendpath"), false, &photos),
            ["-sendpath", "/p/a.jpg", "/p/b.jpg"]
        );
        assert_eq!(arguments(None, false, &photos), ["/p/a.jpg", "/p/b.jpg"]);
    }

    #[test]
    fn a_folder_target_takes_copies_and_too_many_photos_are_refused() -> Result<(), String> {
        let base = std::env::temp_dir().join(format!("medley-send-{}", std::process::id()));
        std::fs::create_dir_all(base.join("drive")).map_err(|e| e.to_string())?;
        let photo = base.join("beach.jpg");
        std::fs::write(&photo, b"bytes").map_err(|e| e.to_string())?;
        let target = Target {
            name: "Card".into(),
            way: Way::Folder(base.join("drive")),
        };
        assert_eq!(
            send(&target, std::slice::from_ref(&photo))?,
            "Copied 1 photo to Card."
        );
        assert!(base.join("drive").join("beach.jpg").is_file());
        assert!(send(&target, &vec![photo; MAX_PHOTOS + 1]).is_err());
        std::fs::remove_dir_all(&base).map_err(|e| e.to_string())
    }
}
