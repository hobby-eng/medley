//! Read aloud: the text spoken by Speech Dispatcher's `spd-say`, where installed, which runs by
//! absolute path with no terminal and reads the text from a pipe, so it never shows among the
//! system's process arguments.
use super::desktop::detached;
use super::tools::run;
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

/// A voice of Speech Dispatcher: its module (the synthesizer, such as `rhvoice` or
/// `espeak-ng`), its name and its language.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Voice {
    pub module: String,
    pub name: String,
    pub language: String,
}

/// The most voices of one synthesizer listed.
const MOST_VOICES: usize = 200;

/// The voices Speech Dispatcher offers for a language, as `ru` or `en-GB` (its first part
/// counts), every synthesizer's in turn: RHVoice's first, as it sounds most natural.
pub fn voices(language: &str) -> Vec<Voice> {
    let wanted = primary(language);
    // Through the tools' runner: within a deadline, and never while StegoCode is open.
    let listed = |arguments: &[&str]| {
        let arguments: Vec<&std::ffi::OsStr> = arguments.iter().map(std::ffi::OsStr::new).collect();
        run(
            SPD_SAY,
            &arguments,
            "Read aloud needs Speech Dispatcher (spd-say).",
        )
        .map(|out| String::from_utf8_lossy(&out).into_owned())
        .unwrap_or_default()
    };
    let mut modules: Vec<String> = listed(&["--list-output-modules"])
        .lines()
        .skip(1)
        .map(|line| line.trim().to_owned())
        .filter(|module| {
            !module.is_empty()
                && module
                    .chars()
                    .all(|c| c.is_alphanumeric() || "-_".contains(c))
        })
        .collect();
    modules.sort_by_key(|module| (module != "rhvoice", module.clone()));
    let mut voices = Vec::new();
    // One deadline for the whole list, so a stuck Speech Dispatcher keeps no one waiting long.
    let began = std::time::Instant::now();
    for module in modules {
        if began.elapsed() > std::time::Duration::from_secs(20) {
            break;
        }
        let found = listed(&["--output-module", &module, "--list-synthesis-voices"]);
        voices.extend(
            parsed_voices(&module, &found)
                .into_iter()
                .filter(|voice| wanted.is_empty() || primary(&voice.language) == wanted)
                .take(MOST_VOICES),
        );
    }
    voices
}

/// A language's first part, as `ru` of `ru_RU.UTF-8` or `en` of `en-GB`, lower case; none for
/// the C or POSIX locale, which name no language.
pub fn primary(language: &str) -> String {
    let first = language
        .split(['-', '_', '.', '@'])
        .next()
        .unwrap_or("")
        .to_lowercase();
    if first == "c" || first == "posix" {
        String::new()
    } else {
        first
    }
}

/// The voices of `spd-say --list-synthesis-voices` for a module: under a heading, a name, a
/// language and a variant on each line; a name may hold spaces, so the last two words are the
/// language and the variant.
fn parsed_voices(module: &str, listing: &str) -> Vec<Voice> {
    listing
        .lines()
        .skip(1)
        .filter_map(|line| {
            let words: Vec<&str> = line.split_whitespace().collect();
            let [name @ .., language, _variant] = words.as_slice() else {
                return None;
            };
            (!name.is_empty()).then(|| Voice {
                module: module.to_owned(),
                name: name.join(" "),
                language: (*language).to_owned(),
            })
        })
        .collect()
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
    /// Starts reading the text aloud in a voice, Speech Dispatcher's own when none, at a
    /// speed from -100 to 100, in a language, as `ru`, when one is known.
    pub fn start(
        text: &str,
        voice: Option<&Voice>,
        rate: i32,
        language: Option<&str>,
    ) -> Result<Self, String> {
        let mut command = detached(SPD_SAY);
        command.args(["--wait", "--pipe-mode"]);
        // Speech Dispatcher's own speed stays unless another is chosen.
        if rate != 0 {
            command.args(["--rate", &rate.clamp(-100, 100).to_string()]);
        }
        if let Some(voice) = voice {
            command.args([
                "--output-module",
                &voice.module,
                "--synthesis-voice",
                &voice.name,
            ]);
        }
        // The book names its language: only a code of letters, digits and dashes is passed on.
        let code = |l: &&str| {
            (1..=16).contains(&l.len())
                && l.chars()
                    .all(|c| c.is_ascii_alphanumeric() || "-_".contains(c))
        };
        if let Some(language) = language.filter(code) {
            command.args(["--language", language]);
        }
        let mut child = command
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
    fn a_language_is_named_by_its_first_part() {
        assert_eq!(primary("ru_RU.UTF-8"), "ru");
        assert_eq!(primary("en-GB"), "en");
        assert_eq!(primary("C.UTF-8"), "");
        assert_eq!(primary("POSIX"), "");
        assert_eq!(primary("de@euro"), "de");
    }

    #[test]
    fn voices_are_read_from_the_listing() {
        let listing = "                     NAME                 LANGUAGE                  VARIANT\n\
                                    Russian                       ru                     none\n\
                               Russian+Adam                       ru                     Adam\n\
                                Anna Smith                      en-GB                   none\n";
        let voices = parsed_voices("espeak-ng", listing);
        assert_eq!(voices.len(), 3);
        assert_eq!(voices[1].name, "Russian+Adam");
        assert_eq!(
            (voices[2].name.as_str(), voices[2].language.as_str()),
            ("Anna Smith", "en-GB")
        );
    }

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
