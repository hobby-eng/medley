//! File → Import from scanner on Linux, through SANE's `scanimage`: the scanners it finds, the
//! modes and sources each offers, one page from the glass or every page in the document feeder.
//! Each page comes back as PNG bytes; Medley writes the files. Cameras SANE also lists (`v4l`)
//! are left out.
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

const SCANIMAGE: &str = "/usr/bin/scanimage";

/// A scanner SANE knows: the name `scanimage -d` takes and what it calls itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scanner {
    pub id: String,
    pub name: String,
}

/// How a page is scanned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Colour,
    Grey,
    /// Black and white, one bit a pixel.
    Lineart,
}

/// What a scanner offers: its modes and its sources, as SANE names them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Options {
    pub modes: Vec<String>,
    pub sources: Vec<String>,
}

impl Options {
    /// The scanner's own name for `mode`, when it has one.
    pub fn mode(&self, mode: Mode) -> Option<&str> {
        // Names vary: "Color", "24bit Color", "True Gray", "Black & White", "Lineart"; a
        // halftone is a last choice for black and white.
        let wanted: &[&str] = match mode {
            Mode::Colour => &["color", "colour"],
            Mode::Grey => &["gray", "grey"],
            Mode::Lineart => &["lineart", "black", "binary", "halftone"],
        };
        wanted.iter().find_map(|word| {
            self.modes
                .iter()
                .find(|m| m.to_lowercase().contains(word))
                .map(String::as_str)
        })
    }

    /// The scanner's glass, when it names one.
    pub fn flatbed(&self) -> Option<&str> {
        self.sources
            .iter()
            .find(|s| s.to_lowercase().contains("flatbed"))
            .map(String::as_str)
    }

    /// The scanner's document feeder, when it has one; a duplex feeder before a simplex one when
    /// `both_sides`.
    pub fn feeder(&self, both_sides: bool) -> Option<&str> {
        // HP names its sides of the feeder "ADF" and "Duplex".
        let is_feeder = |s: &&String| {
            let s = s.to_lowercase();
            s.contains("adf") || s.contains("feeder") || s.contains("duplex")
        };
        let duplex = |s: &&String| s.to_lowercase().contains("duplex");
        let mut feeders = self.sources.iter().filter(is_feeder);
        if both_sides && let Some(duplex) = self.sources.iter().filter(is_feeder).find(duplex) {
            return Some(duplex);
        }
        feeders
            .find(|s| !duplex(s))
            .or_else(|| self.sources.iter().find(is_feeder))
            .map(String::as_str)
    }
}

/// Whether `scanimage` is installed.
pub fn available() -> bool {
    Path::new(SCANIMAGE).exists()
}

/// The scanners SANE finds; this takes a few seconds as it asks every backend.
pub fn scanners() -> Result<Vec<Scanner>, String> {
    let output = Command::new(SCANIMAGE)
        .env("LC_ALL", "C")
        .arg("--formatted-device-list=%d\t%v %m%n")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("Could not ask SANE for scanners: {e}"))?;
    Ok(parse_scanners(&String::from_utf8_lossy(&output.stdout)))
}

fn parse_scanners(text: &str) -> Vec<Scanner> {
    text.lines()
        .filter_map(|line| {
            let (id, name) = line.split_once('\t')?;
            let id = id.trim();
            // Cameras are not scanners; a name must never read as an option.
            if id.is_empty() || id.starts_with('-') || id.starts_with("v4l:") {
                return None;
            }
            let name = name.trim();
            Some(Scanner {
                id: id.to_owned(),
                name: if name.is_empty() { id } else { name }.to_owned(),
            })
        })
        .collect()
}

/// The modes and sources a scanner offers.
pub fn options(id: &str) -> Result<Options, String> {
    checked(id)?;
    let output = Command::new(SCANIMAGE)
        .env("LC_ALL", "C")
        .args(["-d", id, "--all-options"])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("Could not ask the scanner: {e}"))?;
    Ok(parse_options(&String::from_utf8_lossy(&output.stdout)))
}

fn parse_options(text: &str) -> Options {
    let choices = |option: &str| -> Vec<String> {
        text.lines()
            .map(str::trim)
            .find_map(|line| line.strip_prefix(option))
            .and_then(|rest| rest.strip_prefix(' '))
            .map(|rest| {
                // `Gray|Color [Gray]`: the choices before the current value.
                let choices = rest.split(" [").next().unwrap_or(rest);
                choices
                    .split('|')
                    .map(|c| c.trim().to_owned())
                    .filter(|c| !c.is_empty())
                    .collect()
            })
            .unwrap_or_default()
    };
    Options {
        modes: choices("--mode"),
        sources: choices("--source"),
    }
}

fn checked(id: &str) -> Result<(), String> {
    if id.is_empty() || id.starts_with('-') || id.chars().any(char::is_control) {
        return Err("That scanner name cannot be used.".into());
    }
    Ok(())
}

/// The arguments for a page at `resolution` dots per inch in `mode`, from `source`.
fn page_arguments(
    id: &str,
    resolution: u32,
    mode: Option<&str>,
    source: Option<&str>,
) -> Vec<String> {
    let mut args = vec![
        "-d".to_owned(),
        id.to_owned(),
        "--format=png".to_owned(),
        format!("--resolution={resolution}"),
    ];
    if let Some(mode) = mode {
        args.push(format!("--mode={mode}"));
    }
    if let Some(source) = source {
        args.push(format!("--source={source}"));
    }
    args
}

/// Runs `scanimage` with these arguments in `folder`, its output collected on threads, until it
/// ends or `stop` is set, which ends it. Returns whether it succeeded, what it wrote and what it
/// said.
fn run(
    args: &[String],
    folder: Option<&Path>,
    stop: &AtomicBool,
) -> Result<(bool, Vec<u8>, Vec<u8>), String> {
    let mut command = Command::new(SCANIMAGE);
    command
        .env("LC_ALL", "C")
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(folder) = folder {
        command.current_dir(folder);
    }
    let mut child: Child = command
        .spawn()
        .map_err(|e| format!("Could not start the scan: {e}"))?;
    let collect = |pipe: Option<Box<dyn Read + Send>>| {
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            if let Some(mut pipe) = pipe {
                let _ = pipe.read_to_end(&mut bytes);
            }
            bytes
        })
    };
    let out = collect(
        child
            .stdout
            .take()
            .map(|p| Box::new(p) as Box<dyn Read + Send>),
    );
    let err = collect(
        child
            .stderr
            .take()
            .map(|p| Box::new(p) as Box<dyn Read + Send>),
    );
    let status = loop {
        if stop.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            let _ = (out.join(), err.join());
            return Err("The scan was stopped.".into());
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => std::thread::sleep(Duration::from_millis(100)),
            Err(e) => return Err(e.to_string()),
        }
    };
    let out = out.join().unwrap_or_default();
    let err = err.join().unwrap_or_default();
    Ok((status.success(), out, err))
}

/// One page from the scanner's glass, as PNG bytes; `stop` ends the scan.
pub fn scan(
    id: &str,
    resolution: u32,
    mode: Option<&str>,
    flatbed: Option<&str>,
    stop: &AtomicBool,
) -> Result<Vec<u8>, String> {
    checked(id)?;
    let (ok, out, err) = run(&page_arguments(id, resolution, mode, flatbed), None, stop)?;
    if !ok || !out.starts_with(b"\x89PNG") {
        return Err(failure(&err));
    }
    Ok(out)
}

/// Every page in the document feeder from `source`, written into `folder` as `page0001.png`
/// and on, which must be a new folder of Medley's own; returns their paths in order and, when the
/// run ended with a problem other than an empty feeder, what went wrong. `stop` ends it.
pub fn scan_feeder(
    id: &str,
    resolution: u32,
    mode: Option<&str>,
    source: &str,
    folder: &Path,
    stop: &AtomicBool,
) -> Result<(Vec<PathBuf>, Option<String>), String> {
    checked(id)?;
    let mut args = page_arguments(id, resolution, mode, Some(source));
    // A pattern without the folder, so nothing in its path reads as a printf format; and a
    // bound, so a feeder that never reports empty still ends.
    args.push("--batch=page%04d.png".into());
    args.push("--batch-count=500".into());
    let ran = run(&args, Some(folder), stop);
    let mut pages: Vec<PathBuf> = std::fs::read_dir(folder)
        .map(|entries| entries.flatten().map(|e| e.path()).collect())
        .unwrap_or_default();
    pages.retain(|p| {
        p.file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.starts_with("page") && n.ends_with(".png"))
    });
    pages.sort();
    let (ok, _, err) = ran?;
    let said = String::from_utf8_lossy(&err).to_lowercase();
    let empty_feeder = said.contains("out of documents") || said.contains("no more documents");
    let problem = (!ok && !empty_feeder).then(|| failure(&err));
    if pages.is_empty() {
        return Err(problem
            .unwrap_or_else(|| "The feeder held no pages; lay them in and scan again.".into()));
    }
    Ok((pages, problem))
}

/// What SANE said when a scan failed, in a line: its last own message, not the progress lines
/// of a feeder run.
fn failure(stderr: &[u8]) -> String {
    let text = String::from_utf8_lossy(stderr);
    let said = text
        .lines()
        .map(str::trim)
        .filter(|line| line.starts_with("scanimage:"))
        .map(|line| line.trim_start_matches("scanimage:").trim())
        .rfind(|line| !line.is_empty())
        .or_else(|| {
            text.lines().map(str::trim).rfind(|line| {
                !line.is_empty()
                    && !line.starts_with("Scanning")
                    && !line.starts_with("Scanned page")
                    && !line.starts_with("Batch terminated")
            })
        })
        .unwrap_or("no page came back");
    let said: String = said.chars().take(200).collect();
    format!("The scan failed: {said}.")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scanners_are_listed_without_cameras() {
        let text = "v4l:/dev/video0\tNoname LG Camera\ngenesys:libusb:001:004\tCanon LiDE 220\n\
                    -bad\tX\nhpaio:/usb/Deskjet\t\n";
        let found = parse_scanners(text);
        assert_eq!(
            found,
            vec![
                Scanner {
                    id: "genesys:libusb:001:004".into(),
                    name: "Canon LiDE 220".into()
                },
                Scanner {
                    id: "hpaio:/usb/Deskjet".into(),
                    name: "hpaio:/usb/Deskjet".into()
                },
            ]
        );
    }

    #[test]
    fn modes_and_feeders_are_read_from_the_options() {
        let text = "Options specific to device `test':\n    --mode Gray|Color [Gray]\n        \
                    Selects the scan mode.\n    --source Flatbed|Automatic Document Feeder \
                    [Flatbed]\n    --resolution 1..1200dpi (in steps of 1) [50]\n";
        let options = parse_options(text);
        assert_eq!(options.modes, ["Gray", "Color"]);
        assert_eq!(options.mode(Mode::Colour), Some("Color"));
        assert_eq!(options.mode(Mode::Lineart), None);
        assert_eq!(options.feeder(false), Some("Automatic Document Feeder"));
        let duplex = Options {
            modes: Vec::new(),
            sources: vec!["Flatbed".into(), "ADF Front".into(), "ADF Duplex".into()],
        };
        assert_eq!(duplex.feeder(true), Some("ADF Duplex"));
        assert_eq!(duplex.feeder(false), Some("ADF Front"));
        assert_eq!(Options::default().feeder(false), None);
        let hp = Options {
            modes: vec!["Lineart".into(), "True Gray".into(), "24bit Color".into()],
            sources: vec!["Flatbed".into(), "ADF".into(), "Duplex".into()],
        };
        assert_eq!(hp.feeder(true), Some("Duplex"));
        assert_eq!(hp.flatbed(), Some("Flatbed"));
        assert_eq!(hp.mode(Mode::Grey), Some("True Gray"));
        assert_eq!(hp.mode(Mode::Colour), Some("24bit Color"));
    }

    #[test]
    fn a_name_that_reads_as_an_option_is_refused() {
        assert!(checked("-x").is_err());
        assert!(checked("").is_err());
        assert!(checked("test:0").is_ok());
        assert_eq!(
            failure(b"scanimage: sane_start: Document feeder out of documents\n"),
            "The scan failed: sane_start: Document feeder out of documents."
        );
        assert_eq!(
            failure(b"Scanning page 2\nscanimage: sane_read: Document feeder jammed\nBatch terminated, 1 page scanned\n"),
            "The scan failed: sane_read: Document feeder jammed."
        );
    }
}
