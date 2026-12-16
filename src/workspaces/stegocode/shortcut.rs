//! The key sequence that opens StegoCode: one to three steps such as `Ctrl+F5` or `Ctrl+F5, P`.
//! Ctrl+F5 is the default; a build can set another one in `MEDLEY_STEGOCODE_KEYS`, and Settings
//! can record a new one. The sequence is a convenience, not a lock: anyone who knows it can use it.
use slint::platform::Key;
use std::time::{Duration, Instant};

/// The sequence when neither the build nor the settings name one.
pub const DEFAULT: &str = "Ctrl+F5";
/// Each next step must follow within this time.
const STEP_TIME: Duration = Duration::from_secs(2);

/// The sequence a build starts with: `MEDLEY_STEGOCODE_KEYS` at build time, else Ctrl+F5.
pub fn built_in() -> &'static str {
    match option_env!("MEDLEY_STEGOCODE_KEYS") {
        Some(keys) if check(keys).is_ok() => keys,
        _ => DEFAULT,
    }
}

/// One step: modifiers held and the key pressed.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Step {
    ctrl: bool,
    alt: bool,
    shift: bool,
    key: String,
}

impl Step {
    fn label(&self) -> String {
        let mut text = String::new();
        for (held, name) in [
            (self.ctrl, "Ctrl+"),
            (self.alt, "Alt+"),
            (self.shift, "Shift+"),
        ] {
            if held {
                text.push_str(name);
            }
        }
        text.push_str(&self.key);
        text
    }

    fn parse(text: &str) -> Option<Self> {
        let mut step = Step {
            ctrl: false,
            alt: false,
            shift: false,
            key: String::new(),
        };
        let mut parts = text.trim().split('+').peekable();
        while let Some(part) = parts.next() {
            if parts.peek().is_none() {
                step.key = key_name(part)?;
                break;
            }
            match part.to_ascii_lowercase().as_str() {
                "ctrl" => step.ctrl = true,
                "alt" => step.alt = true,
                "shift" => step.shift = true,
                _ => return None,
            }
        }
        Some(step)
    }
}

/// The canonical name of a key a step may use: A–Z, 0–9 or F1–F12.
fn key_name(text: &str) -> Option<String> {
    let upper = text.trim().to_ascii_uppercase();
    let mut chars = upper.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) if c.is_ascii_alphanumeric() => Some(upper),
        (Some('F'), Some(_)) => upper[1..]
            .parse::<u8>()
            .ok()
            .filter(|n| (1..=12).contains(n))
            .map(|n| format!("F{n}")),
        _ => None,
    }
}

/// The name of a pressed key as the window reports it: a letter (a Cyrillic letter counts as the
/// Latin letter on the same key), a digit or a function key.
pub fn pressed_key(text: &str) -> Option<String> {
    for n in 1..=12_u8 {
        let function = match n {
            1 => Key::F1,
            2 => Key::F2,
            3 => Key::F3,
            4 => Key::F4,
            5 => Key::F5,
            6 => Key::F6,
            7 => Key::F7,
            8 => Key::F8,
            9 => Key::F9,
            10 => Key::F10,
            11 => Key::F11,
            _ => Key::F12,
        };
        if text == slint::SharedString::from(function).as_str() {
            return Some(format!("F{n}"));
        }
    }
    key_name(&crate::workspaces::viewer::latin(text))
}

/// The label of one pressed step, such as `Ctrl+Shift+K`, or empty for a key that cannot be used.
pub fn describe(text: &str, ctrl: bool, alt: bool, shift: bool) -> String {
    pressed_key(text).map_or_else(String::new, |key| {
        Step {
            ctrl,
            alt,
            shift,
            key,
        }
        .label()
    })
}

/// Shortcuts Medley or the desktop already use; a sequence may not start with one of them.
const TAKEN: &[&str] = &[
    "Ctrl+O",
    "Ctrl+Shift+O",
    "Ctrl+Shift+A",
    "Ctrl+S",
    "Ctrl+Shift+S",
    "Ctrl+Q",
    "Ctrl+Z",
    "Ctrl+Shift+Z",
    "Ctrl+Y",
    "Ctrl+Shift+C",
    "Ctrl+T",
    "Ctrl+E",
    "Ctrl+F",
    "Ctrl+I",
    "Ctrl+Shift+I",
    "Ctrl+M",
    "Ctrl+L",
    "Ctrl+R",
    "Ctrl+Shift+R",
    "Ctrl+Shift+X",
    "Ctrl+0",
    "Ctrl+1",
    "Ctrl+2",
    "Ctrl+3",
    "Ctrl+4",
    "Ctrl+5",
    "Alt+F",
    "Alt+E",
    "Alt+V",
    "Alt+I",
    "Alt+T",
    "Alt+H",
    "Alt+B",
    "Alt+1",
    "Alt+2",
    "Alt+3",
    "Alt+4",
    "Alt+5",
    "Alt+F4",
    "Ctrl+Alt+T",
    "Ctrl+Alt+L",
    "Ctrl+Alt+D",
    "Ctrl+C",
    "Ctrl+V",
    "Ctrl+X",
    "Ctrl+A",
    "Ctrl+W",
];

fn parse(keys: &str) -> Result<Vec<Step>, String> {
    let steps = keys
        .split(',')
        .map(|part| {
            Step::parse(part)
                .ok_or_else(|| format!("“{}” is not a key Medley can use.", part.trim()))
        })
        .collect::<Result<Vec<_>, _>>()?;
    if steps.is_empty() || steps.len() > 3 {
        return Err("Use one to three steps.".into());
    }
    let first = &steps[0];
    if !first.ctrl && !first.alt {
        return Err("The first step needs Ctrl or Alt.".into());
    }
    if TAKEN.contains(&first.label().as_str()) {
        return Err(format!(
            "{} is already used; start with another step.",
            first.label()
        ));
    }
    Ok(steps)
}

/// Why a sequence cannot be used, or its canonical text such as `Ctrl+F5, P`.
pub fn check(keys: &str) -> Result<String, String> {
    Ok(parse(keys)?
        .iter()
        .map(Step::label)
        .collect::<Vec<_>>()
        .join(", "))
}

/// Recognises the sequence in the keys the window receives.
pub struct Matcher {
    steps: Vec<Step>,
    pending: Vec<(Step, Instant)>,
}

/// What a key press means for the sequence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Not part of it: the key does what it always does.
    Other,
    /// A step of it, so far; the key does nothing else.
    Partial,
    /// The last step: open StegoCode.
    Complete,
}

impl Matcher {
    /// A matcher for a checked sequence; an unusable one falls back to Ctrl+F5.
    pub fn new(keys: &str) -> Self {
        let steps = parse(keys).or_else(|_| parse(DEFAULT)).unwrap_or_default();
        Self {
            steps,
            pending: Vec::new(),
        }
    }

    /// Takes one key press. A step that does not continue the sequence clears what was pending
    /// and may start it again; a key outside the sequence, such as Escape, clears it too.
    pub fn press(&mut self, text: &str, ctrl: bool, alt: bool, shift: bool) -> Outcome {
        // Holding a modifier for the next step is no step and keeps what is pending.
        let modifiers = [Key::Control, Key::Shift, Key::Alt, Key::AltGr, Key::Meta];
        if modifiers
            .iter()
            .any(|m| text == slint::SharedString::from(*m).as_str())
        {
            return if self.pending.is_empty() {
                Outcome::Other
            } else {
                Outcome::Partial
            };
        }
        let Some(key) = pressed_key(text) else {
            self.pending.clear();
            return Outcome::Other;
        };
        let step = Step {
            ctrl,
            alt,
            shift,
            key,
        };
        let now = Instant::now();
        if self
            .pending
            .last()
            .is_some_and(|(_, at)| now.duration_since(*at) > STEP_TIME)
        {
            self.pending.clear();
        }
        self.pending.push((step.clone(), now));
        if !self.steps.starts_with(
            &self
                .pending
                .iter()
                .map(|(s, _)| s.clone())
                .collect::<Vec<_>>(),
        ) {
            self.pending.clear();
            if self.steps.first() != Some(&step) {
                return Outcome::Other;
            }
            self.pending.push((step, now));
        }
        if self.pending.len() == self.steps.len() {
            self.pending.clear();
            return Outcome::Complete;
        }
        Outcome::Partial
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sequences_are_checked_and_written_one_way() {
        assert_eq!(check("ctrl+f5"), Ok("Ctrl+F5".into()));
        assert_eq!(check("Ctrl+Shift+k, p"), Ok("Ctrl+Shift+K, P".into()));
        assert!(check("P").is_err(), "the first step needs a modifier");
        assert!(check("Ctrl+S").is_err(), "Save a copy keeps Ctrl+S");
        assert!(check("Ctrl+F5, A, B, C").is_err(), "at most three steps");
        assert!(check("Ctrl+Home").is_err());
        assert_eq!(built_in(), DEFAULT);
        assert_eq!(describe("ы", true, false, false), "Ctrl+S");
    }

    #[test]
    fn the_matcher_opens_only_after_the_whole_sequence() {
        let f5: &str = &slint::SharedString::from(Key::F5);
        let mut matcher = Matcher::new("Ctrl+F5, P");
        assert_eq!(
            matcher.press("p", false, false, false),
            Outcome::Other,
            "P alone does nothing"
        );
        assert_eq!(matcher.press(f5, true, false, false), Outcome::Partial);
        assert_eq!(
            matcher.press("з", false, false, false),
            Outcome::Complete,
            "Russian layout"
        );
        assert_eq!(matcher.press(f5, true, false, false), Outcome::Partial);
        assert_eq!(matcher.press("q", false, false, false), Outcome::Other);
        assert_eq!(
            matcher.press("p", false, false, false),
            Outcome::Other,
            "the sequence restarted"
        );
        let mut single = Matcher::new("Ctrl+F5");
        assert_eq!(single.press(f5, true, false, false), Outcome::Complete);
        assert_eq!(
            single.press(f5, false, false, false),
            Outcome::Other,
            "F5 alone is the slideshow"
        );
        let shift: &str = &slint::SharedString::from(Key::Shift);
        let mut two = Matcher::new("Ctrl+F5, Shift+P");
        assert_eq!(two.press(f5, true, false, false), Outcome::Partial);
        assert_eq!(
            two.press(shift, false, false, true),
            Outcome::Partial,
            "holding Shift keeps the step"
        );
        assert_eq!(two.press("P", false, false, true), Outcome::Complete);
        assert_eq!(check("Ctrl+F05"), Ok("Ctrl+F5".into()));
    }
}
