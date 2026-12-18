//! Printing through the desktop's print dialog: the XDG Print portal over D-Bus. The portal
//! shows the system's own dialog (printer, copies, paper, orientation), then takes the PDF as an
//! open file. Medley writes nothing to disk for it: the PDF lives in a memory file
//! (`memfd_create`, no name in any folder) handed over as its descriptor. Where the portal is not
//! there or will not open its dialog, Medley asks the same in a dialog of its own and hands the
//! PDF to CUPS's `lp` through a pipe; `lpstat` names the printers.
#![allow(
    unsafe_code,
    reason = "memfd_create is a foreign function; each call has its SAFETY comment"
)]
use super::tools::{Failure, run, run_fed};
use crate::media::pdf::Page;
use crate::platform::print::Refused;
use std::collections::HashMap;
use std::ffi::OsStr;
use std::io::Write;
use zbus::blocking::{Connection, Proxy, proxy::Builder};
use zbus::proxy::CacheProperties;
use zbus::zvariant::{Fd, ObjectPath, OwnedObjectPath, OwnedValue, Value};

const PORTAL: &str = "org.freedesktop.portal.Desktop";
const DESKTOP: &str = "/org/freedesktop/portal/desktop";
const LPSTAT: &str = "/usr/bin/lpstat";
const LP: &str = "/usr/bin/lp";
const NO_CUPS: &str = "Printing without the desktop's dialog needs CUPS: install cups-client.";

/// Shows the print dialog; when the person prints, `make` writes the PDF for the page chosen
/// there and the portal prints it. The message tells what happened; `Refused::NoDialog` when the
/// dialog is not there or would not open, so Medley can ask itself.
pub fn print(title: &str, make: impl FnOnce(Page) -> Option<Vec<u8>>) -> Result<String, Refused> {
    let no_dialog = |e: zbus::Error| {
        Refused::NoDialog(format!("The desktop's print dialog did not open: {e}."))
    };
    let failed = |e: zbus::Error| {
        Refused::Failed(format!("Printing through the desktop's dialog failed: {e}"))
    };
    let connection = Connection::session().map_err(no_dialog)?;
    let portal = Proxy::new(&connection, PORTAL, DESKTOP, "org.freedesktop.portal.Print")
        .map_err(no_dialog)?;
    let options = HashMap::from([(
        "handle_token",
        Value::from(token().map_err(Refused::Failed)?),
    )]);
    let empty: HashMap<&str, Value> = HashMap::new();
    let prepared = ask(&connection, &options, |options| {
        portal.call::<_, _, OwnedObjectPath>("PreparePrint", &("", title, &empty, &empty, options))
    })
    .map_err(no_dialog)?;
    let Some(results) = prepared else {
        return Ok("Printing was cancelled.".into());
    };
    let page = page_of(&results).unwrap_or(Page::A4);
    let Some(token) = results.get("token").and_then(|v| u32::try_from(v).ok()) else {
        return Err(Refused::Failed(
            "The print dialog gave no answer Medley can use.".into(),
        ));
    };
    let pdf = make(page)
        .ok_or_else(|| Refused::Failed("The photo does not fit the page chosen.".into()))?;
    let file = memory_file(&pdf)
        .map_err(|e| Refused::Failed(format!("The photo could not be printed: {e}")))?;
    let options = HashMap::from([
        (
            "handle_token",
            Value::from(self::token().map_err(Refused::Failed)?),
        ),
        ("token", Value::from(token)),
    ]);
    let printed = ask(&connection, &options, |options| {
        let fd = Fd::from(std::os::fd::AsFd::as_fd(&file));
        portal.call::<_, _, OwnedObjectPath>("Print", &("", title, fd, options))
    })
    .map_err(failed)?;
    Ok(match printed {
        Some(_) => format!("Sent {title} to the printer."),
        None => "Printing was cancelled.".into(),
    })
}

/// The printers CUPS has set up, its default first, asked of the local CUPS alone; why there are none where CUPS is not installed or says so.
pub fn printers() -> Result<Vec<String>, String> {
    let answer = |option: &str| {
        run(LPSTAT, &[OsStr::new(option)], NO_CUPS)
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
    };
    // "NAME accepting requests since …", one printer a line.
    let mut names: Vec<String> = answer("-a")?
        .lines()
        .filter_map(|line| line.split_whitespace().next())
        .map(str::to_owned)
        .collect();
    // "system default destination: NAME", in any language.
    let default = answer("-d").ok().and_then(|text| {
        text.lines().find_map(|line| {
            line.rsplit_once(": ")
                .map(|(_, name)| name.trim().to_owned())
        })
    });
    if let Some(default) = default
        && let Some(at) = names.iter().position(|name| *name == default)
    {
        let name = names.remove(at);
        names.insert(0, name);
    }
    Ok(names)
}

/// Sends a PDF to `printer`, one CUPS has set up, `copies` times, named `title` in the queue,
/// through `lp` reading it from a pipe, with the deadline and the StegoCode hold of every program
/// run for a file.
pub fn lp(printer: &str, copies: u32, title: &str, pdf: Vec<u8>) -> Result<String, String> {
    if !printers()?.iter().any(|name| name == printer) {
        return Err(format!("CUPS takes no jobs for a printer named {printer}."));
    }
    let copies = copies.clamp(1, 99).to_string();
    let arguments: [&OsStr; 6] = [
        "-d".as_ref(),
        printer.as_ref(),
        "-n".as_ref(),
        copies.as_ref(),
        "-t".as_ref(),
        title.as_ref(),
    ];
    let said = run_fed(LP, &arguments, Some(pdf), NO_CUPS).map_err(|failure| match failure {
        Failure::Later(_) if super::tools::held() => {
            "StegoCode opened, so the photo was not printed; print it again later.".to_owned()
        }
        other => other.into(),
    })?;
    let said = String::from_utf8_lossy(&said).trim().to_owned();
    Ok(if said.is_empty() {
        format!("Sent the photo to {printer}.")
    } else {
        format!("Sent the photo to {printer}: {said}.")
    })
}

/// Calls a portal method that answers later with a Response signal on its request object, and
/// waits for that answer: its results, `None` when the person cancelled, or an error. There is
/// no time limit: the dialog stays as long as the person likes, on a thread of its own. The
/// signal is listened for before the call, at the path the portal will use, so it cannot be
/// missed.
fn ask(
    connection: &Connection,
    options: &HashMap<&str, Value>,
    call: impl FnOnce(&HashMap<&str, Value>) -> zbus::Result<OwnedObjectPath>,
) -> zbus::Result<Option<HashMap<String, OwnedValue>>> {
    let token = match options.get("handle_token") {
        Some(Value::Str(token)) => token.to_string(),
        _ => return Err(zbus::Error::Failure("no handle token".into())),
    };
    let sender = connection
        .unique_name()
        .map(|name| name.trim_start_matches(':').replace('.', "_"))
        .ok_or_else(|| zbus::Error::Failure("no name on the bus".into()))?;
    let expected = format!("{DESKTOP}/request/{sender}/{token}");
    let mut responses = request(connection, ObjectPath::try_from(expected.as_str())?)?
        .receive_signal("Response")?;
    let path = call(options)?;
    // An older portal may answer on another path; follow the one it named.
    let mut other;
    let answers = if path.as_str() == expected {
        &mut responses
    } else {
        other = request(connection, path.into_inner())?.receive_signal("Response")?;
        &mut other
    };
    let message = answers
        .next()
        .ok_or_else(|| zbus::Error::Failure("the portal closed".into()))?;
    let (response, results): (u32, HashMap<String, OwnedValue>) = message.body().deserialize()?;
    // 0 is done, 1 cancelled by the person, anything else a failure of the dialog.
    match response {
        0 => Ok(Some(results)),
        1 => Ok(None),
        _ => Err(zbus::Error::Failure("it reported a failure".into())),
    }
}

/// A proxy of the portal's request object at `path`, which may not exist yet.
fn request<'a>(connection: &Connection, path: ObjectPath<'a>) -> zbus::Result<Proxy<'a>> {
    Builder::new(connection)
        .destination(PORTAL)?
        .path(path)?
        .interface("org.freedesktop.portal.Request")?
        .cache_properties(CacheProperties::No)
        .build()
}

/// A fresh handle token: letters, digits and underscores, as the portal wants.
fn token() -> Result<String, String> {
    let mut random = [0_u8; 8];
    getrandom::fill(&mut random).map_err(|e| format!("No randomness: {e}"))?;
    Ok(format!("medley_{:016x}", u64::from_le_bytes(random)))
}

/// The page the dialog chose: its size and margins in millimetres and its orientation.
fn page_of(results: &HashMap<String, OwnedValue>) -> Option<Page> {
    let setup: HashMap<String, OwnedValue> = results
        .get("page-setup")?
        .try_clone()
        .ok()?
        .try_into()
        .ok()?;
    let number = |key: &str| setup.get(key).and_then(|v| f64::try_from(v).ok());
    let page = Page::from_mm(
        number("Width")?,
        number("Height")?,
        [
            number("MarginTop").unwrap_or(0.0),
            number("MarginRight").unwrap_or(0.0),
            number("MarginBottom").unwrap_or(0.0),
            number("MarginLeft").unwrap_or(0.0),
        ],
    )?;
    let orientation = setup
        .get("Orientation")
        .and_then(|v| <&str>::try_from(v).ok())
        .unwrap_or("portrait");
    Some(if orientation.contains("landscape") {
        page.landscape()
    } else {
        page
    })
}

/// The bytes in a file that lives only in memory and in the descriptor handed over.
fn memory_file(bytes: &[u8]) -> std::io::Result<std::fs::File> {
    let name = c"medley-print";
    // SAFETY: memfd_create takes a NUL-terminated name and flags, and returns a new descriptor
    // or -1; the name is a C string literal and the descriptor is owned below.
    let fd = unsafe { libc::memfd_create(name.as_ptr(), libc::MFD_CLOEXEC) };
    if fd < 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: fd is a new descriptor that nothing else owns.
    let mut file = unsafe { <std::fs::File as std::os::fd::FromRawFd>::from_raw_fd(fd) };
    file.write_all(bytes)?;
    std::io::Seek::rewind(&mut file)?;
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup(entries: &[(&str, Value<'_>)]) -> HashMap<String, OwnedValue> {
        let setup: HashMap<&str, Value> = entries.iter().cloned().collect();
        HashMap::from([(
            "page-setup".to_owned(),
            OwnedValue::try_from(Value::from(setup)).unwrap(),
        )])
    }

    #[test]
    fn the_page_comes_from_the_dialog_s_page_setup() {
        let letter = setup(&[
            ("Width", Value::from(215.9)),
            ("Height", Value::from(279.4)),
            ("MarginTop", Value::from(6.35)),
            ("Orientation", Value::from("portrait")),
        ]);
        let page = page_of(&letter).unwrap();
        assert!((page.width - 612.0).abs() < 0.01 && (page.height - 792.0).abs() < 0.01);
        assert!((page.margins[0] - 18.0).abs() < 0.01 && page.margins[1] == 0.0);
        let wide = setup(&[
            ("Width", Value::from(210.0)),
            ("Height", Value::from(297.0)),
            ("Orientation", Value::from("landscape")),
        ]);
        assert!(page_of(&wide).unwrap().width > page_of(&wide).unwrap().height);
        assert_eq!(page_of(&setup(&[("Width", Value::from(210.0))])), None);
        assert_eq!(page_of(&HashMap::new()), None);
        assert!(
            token()
                .unwrap()
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_')
        );
    }

    #[test]
    fn a_memory_file_holds_the_bytes_from_its_start() {
        use std::io::Read;
        let mut file = memory_file(b"%PDF").unwrap();
        let mut back = Vec::new();
        file.read_to_end(&mut back).unwrap();
        assert_eq!(back, b"%PDF");
    }
}
