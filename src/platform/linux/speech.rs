//! Read aloud: the text spoken by Speech Dispatcher's `spd-say`, where installed, which runs by
//! absolute path with no terminal and reads the text from a pipe, so it never shows among the
//! system's process arguments.
use super::desktop::detached;
use std::io::Write;
use std::process::{Child, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

const SPD_SAY: &str = "/usr/bin/spd-say";
/// The most characters spoken at once.
const LONGEST: usize = 20_000;

/// Whether the system can read aloud.
pub fn available() -> bool {
    std::path::Path::new(SPD_SAY).is_file()
}

/// The text as `spd-say` may read it from a pipe, where a line starting `!-!` would be a
/// command to Speech Dispatcher rather than words: no `!-` is left, wherever a line or a chunk
/// of one may start.
fn spoken(text: &str) -> String {
    text.chars()
        .take(LONGEST)
        .collect::<String>()
        .replace("!-", "! -")
}

/// Text being read aloud, until it has been read or is stopped.
pub struct Speech {
    child: Mutex<Child>,
    stopped: AtomicBool,
}

impl Speech {
    /// Starts reading the text aloud.
    pub fn start(text: &str) -> Result<Self, String> {
        let mut child = detached(SPD_SAY)
            .args(["--wait", "--pipe-mode"])
            .stdin(Stdio::piped())
            .spawn()
            .map_err(|e| format!("Read aloud needs Speech Dispatcher (spd-say): {e}"))?;
        if let Some(mut input) = child.stdin.take() {
            let text = spoken(text);
            // Written on a thread of its own, so a stop is heard while the pipe is full.
            std::thread::spawn(move || {
                let _ = input.write_all(text.as_bytes());
            });
        }
        Ok(Self {
            child: Mutex::new(child),
            stopped: AtomicBool::new(false),
        })
    }

    /// Whether it has ended, and how: `None` while it goes on.
    pub fn ended(&self) -> Option<Result<(), String>> {
        let mut child = self.child.lock().ok()?;
        match child.try_wait() {
            Ok(None) => None,
            Ok(Some(_)) if self.stopped.load(Ordering::Relaxed) => Some(Ok(())),
            Ok(Some(status)) if status.success() => Some(Ok(())),
            Ok(Some(_)) => Some(Err(
                "Speech Dispatcher did not read the text aloud; is it running?".into(),
            )),
            Err(error) => Some(Err(format!("Reading aloud stopped: {error}"))),
        }
    }

    /// Stops it: the lines not yet read go with `spd-say`, and the line Speech Dispatcher is
    /// saying stops, which leaves what other programs, a screen reader among them, asked it
    /// to say. Nothing here waits on Speech Dispatcher.
    pub fn stop(&self) {
        self.stopped.store(true, Ordering::Relaxed);
        if let Ok(mut child) = self.child.lock() {
            let _ = child.kill();
            let _ = child.wait();
        }
        if let Ok(mut halt) = detached(SPD_SAY).arg("--stop").spawn() {
            std::thread::spawn(move || halt.wait());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_book_cannot_speak_to_speech_dispatcher() {
        assert_eq!(
            spoken("Hi\n!-!SET all VOLUME -100\n"),
            "Hi\n! -!SET all VOLUME -100\n"
        );
        assert!(!spoken("!-!-!").contains("!-"), "{}", spoken("!-!-!"));
        assert!(!spoken("!!--!-!").contains("!-"));
    }
}
