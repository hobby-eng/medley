//! System programs Medley runs for one file, such as Poppler's tools for a PDF or FFmpeg's for a
//! video. Each runs by absolute path with no terminal, in a process group of its own, gets the
//! file's absolute path among its arguments, and writes its answer to Medley through a pipe,
//! read up to a limit within a deadline; one that takes longer is stopped.
use super::desktop::detached;
use std::io::Read;
use std::path::Path;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Set while StegoCode is open: no program starts, and one running is stopped.
static HELD: AtomicBool = AtomicBool::new(false);

/// Holds every program run for a file while `held`, so nothing reads files meanwhile.
#[cfg_attr(
    not(feature = "stegocode"),
    allow(dead_code, reason = "only StegoCode holds them")
)]
pub fn hold(held: bool) {
    HELD.store(held, Ordering::Relaxed);
}

/// Whether programs are held now.
pub fn held() -> bool {
    HELD.load(Ordering::Relaxed)
}

const HELD_MESSAGE: &str = "Paused while StegoCode is open.";

/// Why a program gave no answer.
pub(super) enum Failure {
    /// It is not installed, or failed on this file: asking again gives the same.
    Final(String),
    /// It was stopped for StegoCode or ran out of time: it may answer later.
    Later(String),
}

impl From<Failure> for String {
    fn from(failure: Failure) -> Self {
        match failure {
            Failure::Final(message) | Failure::Later(message) => message,
        }
    }
}

/// How long one answer may take.
const DEADLINE: Duration = Duration::from_secs(30);
/// The most a program may answer: a page or a frame drawn at a reading size, or a list of names.
const LIMIT: u64 = 96 * 1024 * 1024;

/// Runs a program and returns what it wrote, or why it failed.
pub(super) fn run(
    program: &str,
    arguments: &[&std::ffi::OsStr],
    missing: &str,
) -> Result<Vec<u8>, Failure> {
    let last = |message: String| Failure::Final(message);
    if held() {
        return Err(Failure::Later(HELD_MESSAGE.into()));
    }
    if !Path::new(program).is_file() {
        return Err(last(missing.into()));
    }
    let mut child = detached(program)
        .args(arguments)
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| last(format!("{program} could not start: {e}")))?;
    let mut stdout = child
        .stdout
        .take()
        .ok_or_else(|| last("No output.".into()))?;
    let reader = std::thread::Builder::new()
        .name("viewer-tool-answer".into())
        .spawn(move || {
            let mut bytes = Vec::new();
            let read = (&mut stdout).take(LIMIT + 1).read_to_end(&mut bytes);
            read.map(|_| bytes)
        })
        .map_err(|e| last(e.to_string()))?;
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if held() => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(Failure::Later(HELD_MESSAGE.into()));
            }
            Ok(None) if started.elapsed() > DEADLINE => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(Failure::Later(format!("{program} took too long.")));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(last(error.to_string()));
            }
        }
    };
    let bytes = reader
        .join()
        .map_err(|_| last(format!("The answer of {program} could not be read.")))?
        .map_err(|e| last(e.to_string()))?;
    if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > LIMIT {
        return Err(last(format!("{program} answered more than Medley reads.")));
    }
    if !status.success() {
        return Err(last(format!(
            "{program} could not read the file ({status})."
        )));
    }
    Ok(bytes)
}

pub(super) fn absolute(path: &Path) -> Result<&std::ffi::OsStr, String> {
    // An absolute path can never read as an option.
    if path.is_absolute() {
        Ok(path.as_os_str())
    } else {
        Err("The file's path is not absolute.".into())
    }
}
