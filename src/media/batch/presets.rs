//! Chains kept by name, as text: `[name]`, then each step as `step = kind` with its settings
//! under it, `key = value`, those as they were added left out. A preset stays as it was written
//! until it is saved again, so one with a step this Medley does not have is not lost.
use super::{Act, Chain, KINDS, MOST_STEPS, OUTPUT, Value, What};

/// The most presets kept, and the longest name of one.
pub const MOST: usize = 200;
pub const LONGEST_NAME: usize = 60;

/// A chain under its name, as the lines it is written in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preset {
    pub name: String,
    lines: Vec<String>,
}

/// A name as it is kept: on one line, without the brackets it stands in.
pub fn tidy(name: &str) -> String {
    name.chars()
        .filter(|c| !c.is_control() && !matches!(c, '[' | ']'))
        .take(LONGEST_NAME)
        .collect::<String>()
        .trim()
        .to_owned()
}

/// The presets of a file's text; lines before the first name are passed.
pub fn read(text: &str) -> Vec<Preset> {
    let mut presets: Vec<Preset> = Vec::new();
    for line in text.lines().map(str::trim) {
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            if presets.len() == MOST {
                break;
            }
            presets.push(Preset {
                name: tidy(name),
                lines: Vec::new(),
            });
        } else if let Some(preset) = presets.last_mut()
            && !line.is_empty()
            && !line.starts_with('#')
        {
            preset.lines.push(line.to_owned());
        }
    }
    presets.retain(|preset| !preset.name.is_empty());
    presets
}

/// The presets as a file's text.
pub fn write(presets: &[Preset]) -> String {
    let mut text = String::from("# The batch presets of Medley.\n");
    for preset in presets {
        text.push_str(&format!("\n[{}]\n", preset.name));
        for line in &preset.lines {
            text.push_str(line);
            text.push('\n');
        }
    }
    text
}

/// A text on one line.
fn escaped(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('\r', "")
        .replace('\n', "\\n")
}

fn unescaped(text: &str) -> String {
    let mut out = String::new();
    let mut letters = text.chars();
    while let Some(letter) = letters.next() {
        match (letter, letter == '\\') {
            (_, true) => match letters.next() {
                Some('n') => out.push('\n'),
                Some(other) => out.push(other),
                None => out.push('\\'),
            },
            (letter, false) => out.push(letter),
        }
    }
    out
}

impl Preset {
    /// `chain` under `name`.
    pub fn of(name: &str, chain: &Chain) -> Self {
        let mut lines = Vec::new();
        for act in chain.acts.iter().chain([&chain.output]) {
            lines.push(format!("step = {}", act.kind.name));
            if !act.on {
                lines.push("on = no".into());
            }
            let fresh = Act::new(act.kind);
            for (place, field) in act.kind.fields.iter().enumerate() {
                let value = act.value(place);
                if value == fresh.value(place) {
                    continue;
                }
                let said = match value {
                    // By its words, so that a choice added between others moves nothing.
                    Some(Value::Number(n)) => match field.what {
                        What::Choice(options) => usize::try_from(*n)
                            .ok()
                            .and_then(|n| options.get(n))
                            .map_or_else(String::new, |words| (*words).to_owned()),
                        What::Tick(_) => if *n == 0 { "no" } else { "yes" }.into(),
                        _ => n.to_string(),
                    },
                    Some(Value::Text(text)) => format!("\"{}\"", escaped(text)),
                    None => continue,
                };
                lines.push(format!("{} = {said}", field.key));
            }
        }
        Self {
            name: tidy(name),
            lines,
        }
    }

    /// The chain the preset keeps, or what in it this Medley does not know.
    pub fn chain(&self) -> Result<Chain, String> {
        let mut chain = Chain::default();
        let mut now: Option<Act> = None;
        let keep = |act: Option<Act>, chain: &mut Chain| match act {
            Some(act) if act.kind.name == OUTPUT.name => chain.output = act,
            Some(act) if chain.acts.len() < MOST_STEPS => chain.acts.push(act),
            _ => {}
        };
        for line in &self.lines {
            let Some((key, said)) = line.split_once('=') else {
                continue;
            };
            let (key, said) = (key.trim(), said.trim());
            if key == "step" {
                let kind = super::kind(said).ok_or_else(|| {
                    format!(
                        "{} has a step this Medley does not have: {said}.",
                        self.name
                    )
                })?;
                keep(now.take(), &mut chain);
                now = Some(Act::new(kind));
                continue;
            }
            let Some(act) = now.as_mut() else { continue };
            if key == "on" {
                act.on = said != "no";
                continue;
            }
            let Some(field) = act.kind.fields.iter().find(|field| field.key == key) else {
                return Err(format!(
                    "{} has a setting this Medley does not have: {key}.",
                    self.name
                ));
            };
            let quoted = said.strip_prefix('"').and_then(|s| s.strip_suffix('"'));
            let value = match field.what {
                What::Choice(options) => options
                    .iter()
                    .position(|words| *words == said)
                    .and_then(|at| i32::try_from(at).ok())
                    .map(Value::Number),
                What::Tick(_) => Some(Value::Number(i32::from(said == "yes"))),
                What::Number { .. } => said.parse().ok().map(Value::Number),
                What::Colour(_) | What::Text(..) => quoted.map(|text| Value::Text(unescaped(text))),
            };
            let value = value.ok_or_else(|| {
                format!("{} has a setting that does not read: {line}.", self.name)
            })?;
            act.set_named(key, value);
        }
        keep(now, &mut chain);
        Ok(chain)
    }
}

/// The presets that are there before the person keeps any.
pub fn first() -> Vec<Preset> {
    let act = |name: &str, values: &[(&str, Value)]| {
        KINDS.iter().find(|kind| kind.name == name).map(|kind| {
            let mut act = Act::new(kind);
            for (key, value) in values {
                act.set_named(key, value.clone());
            }
            act
        })
    };
    let output = |values: &[(&str, Value)]| {
        let mut act = Act::new(&OUTPUT);
        for (key, value) in values {
            act.set_named(key, value.clone());
        }
        act
    };
    let n = Value::Number;
    let named = |name: &str, acts: Vec<Option<Act>>, output: Act| {
        Preset::of(
            name,
            &Chain {
                acts: acts.into_iter().flatten().collect(),
                output,
            },
        )
    };
    vec![
        named(
            "For the web",
            vec![
                act("size", &[("side", n(1920))]),
                act("sharpen", &[("strength", n(20))]),
            ],
            output(&[("format", n(1)), ("quality", n(85)), ("camera", n(0))]),
        ),
        named(
            "By e-mail, up to 1 MB",
            vec![act("size", &[("side", n(2560))])],
            output(&[("format", n(1)), ("limit", n(1)), ("most", n(1000))]),
        ),
        named(
            "Square with a blurred background",
            vec![act("canvas", &[("how", n(1)), ("behind", n(1))])],
            output(&[]),
        ),
        named(
            "Scanned pages",
            vec![act("borders", &[]), act("auto", &[]), act("dpi", &[])],
            output(&[]),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chain_comes_back_from_its_preset() {
        let mut chain = Chain::default();
        for kind in KINDS {
            let mut act = Act::new(kind);
            for (place, field) in kind.fields.iter().enumerate() {
                let value = match &field.what {
                    What::Number { most, .. } => Value::Number(*most),
                    What::Choice(options) => Value::Number(options.len() as i32 - 1),
                    What::Colour(_) => Value::Text("#010203".into()),
                    What::Text(..) => Value::Text(" two\nlines \\ \"quoted\" = [x] # ".into()),
                    What::Tick(on) => Value::Number(i32::from(!on)),
                };
                act.set(place, value);
            }
            act.on = kind.name != "flip";
            chain.acts.push(act);
        }
        chain
            .output
            .set_named("name", Value::Text("{date} {n}".into()));
        let written = write(&[
            Preset::of("My [own]\n one", &chain),
            Preset::of("b", &chain),
        ]);
        let presets = read(&written);
        assert_eq!(presets.len(), 2);
        assert_eq!(presets[0].name, "My own one");
        assert_eq!(presets[0].chain().unwrap(), chain);
        assert_eq!(write(&presets), written);
    }

    #[test]
    fn a_step_that_is_not_known_is_said_and_kept() {
        let text = "stray\n[Later]\nstep = hologram\ndepth = 3\n[Now]\nstep = turn\nway = Left\n";
        let presets = read(text);
        let why = presets[0].chain().unwrap_err();
        assert!(why.contains("hologram"), "{why}");
        assert_eq!(presets[1].chain().unwrap().acts[0].number("way"), 2);
        assert!(write(&presets).contains("step = hologram\ndepth = 3\n"));
        for bad in [
            "step = turn\nway = Up",
            "step = size\nside = big",
            "step = turn\nx = 1",
        ] {
            let preset = &read(&format!("[Bad]\n{bad}"))[0];
            assert!(preset.chain().is_err(), "{bad}");
        }
    }

    #[test]
    fn the_first_presets_read() {
        for preset in first() {
            let chain = preset.chain().unwrap();
            assert!(!chain.acts.is_empty(), "{}", preset.name);
        }
    }
}
