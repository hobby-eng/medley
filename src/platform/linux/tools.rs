//! System programs Medley runs for one file, such as Poppler's tools for a PDF or FFmpeg's for a
//! video, or to ask the system, such as Speech Dispatcher's voices. Each runs by absolute path
//! with no terminal, in a process group of its own, gets a file's absolute path among its
//! arguments where it reads one, and writes its answer to Medley through a pipe, read up to a
//! limit within a deadline; one that takes longer is stopped.
use super::desktop::detached;
use std::io::{Read, Write};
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
/// How long a program that writes into a file may write nothing, as from a drive that is gone.
const STALLED: Duration = Duration::from_secs(120);
/// The most a program may answer: a page or a frame drawn at a reading size, or a list of names.
const LIMIT: u64 = 96 * 1024 * 1024;
/// The most of what a program says on its error output that is kept.
const SAID_LIMIT: u64 = 64 * 1024;

/// Runs a program and returns what it wrote, or why it failed.
pub(super) fn run(
    program: &str,
    arguments: &[&std::ffi::OsStr],
    missing: &str,
) -> Result<Vec<u8>, Failure> {
    run_fed(program, arguments, None, missing)
}

/// Runs a program with `input`, if any, on its standard input, and returns what it wrote, or why
/// it failed: what it said on its error output where it said anything.
pub(super) fn run_fed(
    program: &str,
    arguments: &[&std::ffi::OsStr],
    input: Option<Vec<u8>>,
    missing: &str,
) -> Result<Vec<u8>, Failure> {
    ended_well(program, ask(program, arguments, input, missing)?)
}

/// Runs a program that writes its answer into `target`, however long that takes: what it makes
/// may be as large as a film; only one that writes nothing for a long while is stopped, and
/// StegoCode opening stops it. What it said on its error output comes back.
pub(super) fn run_into(
    program: &str,
    arguments: &[&std::ffi::OsStr],
    target: &std::fs::File,
    missing: &str,
) -> Result<String, Failure> {
    let mut answer = ask_to(program, arguments, None, Some(target), missing)?;
    let heard = std::mem::take(&mut answer.heard);
    ended_well(program, answer).map(|_| heard)
}

/// What a program that ended well wrote, else what it said went wrong.
fn ended_well(program: &str, answer: Answer) -> Result<Vec<u8>, Failure> {
    if answer.status.success() {
        return Ok(answer.bytes);
    }
    Err(Failure::Final(match answer.said {
        // Programs often begin their message with their own name.
        Some(line) => {
            let name = Path::new(program)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(program);
            if line.starts_with(&format!("{name}:")) {
                line
            } else {
                format!("{name}: {line}")
            }
        }
        None => format!("{program} could not read the file ({}).", answer.status),
    }))
}

/// How a program ended: its status, what it wrote and, when it failed, the first line it said
/// on its error output, if any.
pub(super) struct Answer {
    pub status: std::process::ExitStatus,
    pub bytes: Vec<u8>,
    pub said: Option<String>,
    /// All it said there, of a program that wrote into a file.
    heard: String,
}

/// Runs a program with `input`, if any, on its standard input, written from a thread of its own
/// so a full pipe never blocks the wait, and returns how it ended, however it ended.
pub(super) fn ask(
    program: &str,
    arguments: &[&std::ffi::OsStr],
    input: Option<Vec<u8>>,
    missing: &str,
) -> Result<Answer, Failure> {
    ask_to(program, arguments, input, None, missing)
}

/// `ask`, where a `target` takes what the program writes, with no deadline.
fn ask_to(
    program: &str,
    arguments: &[&std::ffi::OsStr],
    input: Option<Vec<u8>>,
    target: Option<&std::fs::File>,
    missing: &str,
) -> Result<Answer, Failure> {
    let last = |message: String| Failure::Final(message);
    if held() {
        return Err(Failure::Later(HELD_MESSAGE.into()));
    }
    if !Path::new(program).is_file() {
        return Err(last(missing.into()));
    }
    let into = match target {
        Some(target) => Stdio::from(target.try_clone().map_err(|e| last(e.to_string()))?),
        None => Stdio::piped(),
    };
    let mut command = detached(program);
    command.args(arguments).stdout(into).stderr(Stdio::piped());
    if input.is_some() {
        command.stdin(Stdio::piped());
    }
    let mut child = command
        .spawn()
        .map_err(|e| last(format!("{program} could not start: {e}")))?;
    if let (Some(bytes), Some(mut stdin)) = (input, child.stdin.take()) {
        // The pipe closes when the thread ends; a program that stops reading ends the write.
        std::thread::Builder::new()
            .name("viewer-tool-input".into())
            .spawn(move || {
                let _ = stdin.write_all(&bytes);
            })
            .map_err(|e| last(e.to_string()))?;
    }
    let read_all = |pipe: Option<Box<dyn Read + Send>>, limit: u64| {
        std::thread::Builder::new()
            .name("viewer-tool-answer".into())
            .spawn(move || {
                let mut bytes = Vec::new();
                if let Some(mut pipe) = pipe {
                    (&mut pipe).take(limit + 1).read_to_end(&mut bytes)?;
                    // The rest is read and dropped: a closed pipe would stop the program.
                    std::io::copy(&mut pipe, &mut std::io::sink())?;
                }
                Ok::<_, std::io::Error>(bytes)
            })
            .map_err(|e| last(e.to_string()))
    };
    let stdout = child
        .stdout
        .take()
        .map(|p| Box::new(p) as Box<dyn Read + Send>);
    let stderr = child
        .stderr
        .take()
        .map(|p| Box::new(p) as Box<dyn Read + Send>);
    // A program whose answer cannot be read is stopped, never left running.
    let readers =
        read_all(stdout, LIMIT).and_then(|answer| Ok((answer, read_all(stderr, SAID_LIMIT)?)));
    let (answer, said) = match readers {
        Ok(readers) => readers,
        Err(failure) => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(failure);
        }
    };
    // From its start, or from when its file last grew.
    let mut since = Instant::now();
    let mut written = 0;
    let most = if target.is_some() { STALLED } else { DEADLINE };
    let status = loop {
        let length = target
            .and_then(|file| file.metadata().ok())
            .map_or(0, |m| m.len());
        if length != written {
            (written, since) = (length, Instant::now());
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if held() => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(Failure::Later(HELD_MESSAGE.into()));
            }
            Ok(None) if since.elapsed() > most => {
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
    let bytes = answer
        .join()
        .map_err(|_| last(format!("The answer of {program} could not be read.")))?
        .map_err(|e| last(e.to_string()))?;
    if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > LIMIT {
        return Err(last(format!("{program} answered more than Medley reads.")));
    }
    // What a program that ended well said is never waited for: a child it left may hold the pipe.
    let heard = if status.success() && target.is_none() {
        String::new()
    } else {
        let said = said.join().ok().and_then(Result::ok).unwrap_or_default();
        String::from_utf8_lossy(&said).into_owned()
    };
    let said = heard
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty() && !status.success())
        .map(|line| line.chars().take(200).collect::<String>());
    Ok(Answer {
        status,
        bytes,
        said,
        heard,
    })
}

/// The memory, processor time and core file Medley's own helper may have.
const HELPER_LIMITS: [&str; 3] = ["--as=536870912", "--cpu=20", "--core=0"];
const PRLIMIT: &str = "/usr/bin/prlimit";

/// Medley's program run again with `arguments` under `prlimit`, so the process gets at most
/// 512 MiB of memory and 20 seconds of processor time and leaves no core file; the deadline of
/// every program Medley runs holds too. Without `prlimit` nothing runs: a helper with no limit
/// is what it is there to avoid. The program is this very process's, which stays the same build
/// even when the file was replaced by an update since.
pub fn helper(arguments: &[&std::ffi::OsStr]) -> Result<Vec<u8>, String> {
    if !Path::new(PRLIMIT).is_file() {
        return Err("Medley draws this only where prlimit (util-linux) is installed.".into());
    }
    let program = format!("/proc/{}/exe", std::process::id());
    let mut all: Vec<&std::ffi::OsStr> = HELPER_LIMITS.iter().map(std::ffi::OsStr::new).collect();
    all.push("--".as_ref());
    all.push(program.as_ref());
    all.extend_from_slice(arguments);
    run(PRLIMIT, &all, "prlimit is missing.").map_err(|failure| {
        // What the helper said, without the name of the program that started it.
        let said = String::from(failure);
        said.strip_prefix("prlimit: ")
            .map(str::to_owned)
            .unwrap_or(said)
    })
}

pub(super) fn absolute(path: &Path) -> Result<&std::ffi::OsStr, String> {
    // An absolute path can never read as an option.
    if path.is_absolute() {
        Ok(path.as_os_str())
    } else {
        Err("The file's path is not absolute.".into())
    }
}
