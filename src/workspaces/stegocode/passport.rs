//! The passport of the advanced mode: every setting in force and what the core said, as labelled
//! cells with a plain note each. It only shows; the settings are chosen above it.

use stego_core::{Length, Mode, Settings, WorkFactor};

use super::Cell;
use super::photos::{Answer, Facts};

fn cell(label: &str, value: impl Into<String>, note: impl Into<String>) -> Cell {
    Cell {
        label: label.into(),
        value: value.into().into(),
        note: note.into().into(),
        warn: false,
    }
}

/// The method's cells and the profile's name.
pub fn method(settings: &Settings) -> (Vec<Cell>, String) {
    let (coder, layer, layer_note, mode_note) = match settings.mode {
        Mode::Standard => (
            "ternary STC",
            "None",
            "one record, one password",
            "One record written with ±1 changes.",
        ),
        Mode::Decoy => (
            "binary STC",
            "Wet paper on directions",
            "the secret rides in the signs of the decoy's changes",
            "A decoy record with its own password; the secret hides in its changes.",
        ),
        Mode::Nested => (
            "ternary STC",
            "Sealed in the decoy's padding",
            "opening it takes the decoy password first",
            "The decoy is a standard record; its padding holds the secret.",
        ),
        Mode::Separate => (
            "ternary STC, twice",
            "A record of its own",
            "in a part of the photo its password chooses",
            "Secret and decoy are separate records, each with its own password.",
        ),
    };
    let profile = settings.profile();
    let mut cells = vec![
        cell(
            "Mode",
            format!("{} · {coder}", settings.mode.name()),
            mode_note,
        ),
        cell("Secret layer", layer, layer_note),
        cell(
            "Cost model",
            settings.cost_model.name(),
            settings.cost_model.description(),
        ),
        cell(
            "Site rule",
            settings.site_rule.name(),
            settings.site_rule.description(),
        ),
        cell(
            "Trellis",
            format!("h = {}", stego_core::algorithm::stc::HEIGHT),
            "Syndrome-trellis code: the fewest, cheapest changes.",
        ),
        cell(
            "Rate",
            format!(
                "{:.3} bits / nonzero AC",
                f64::from(settings.rate.thousandths()) / 1000.0
            ),
            "The planned density; the room is reckoned from it.",
        ),
        cell(
            "Length",
            settings.length.name(),
            length_note(settings.length),
        ),
    ];
    if let Err(error) = Settings::from_profile(&profile) {
        cells.push(Cell {
            label: "Allowed".into(),
            value: format!("Refused: {error:?}").into(),
            note: format!("The core refuses this choice: {error:?}").into(),
            warn: true,
        });
    }
    (cells, profile)
}

fn length_note(length: Length) -> &'static str {
    match length {
        Length::Plain => "Only a plain JPEG with nothing after the image.",
        Length::Strict => "Nothing after the image moves; nothing is kept as found.",
        Length::Always => "Every photo keeps its exact length.",
        Length::WhenNeeded => "The length is kept where a change would show or stop writing.",
        Length::Free => "The image takes any new length; for measurements.",
    }
}

/// What keys the records: the set, the stretch, keys, cipher, check, self-test and protection.
pub fn keys(
    settings: &Settings,
    work: (u32, u32),
    decoy_work: (i32, i32),
    self_test: &str,
    protection: &str,
    recovery: bool,
    has_outer: bool,
) -> Vec<Cell> {
    let (pim, level) = work;
    let stretch = WorkFactor::new(pim, level).map_or_else(
        |_| "—".to_owned(),
        |work| {
            format!(
                "Argon2id · {} MiB · {} passes",
                work.memory_kib() / 1024,
                work.passes()
            )
        },
    );
    let set = if recovery {
        cell(
            "Set",
            "N/A",
            "Determined only after authenticated recovery.",
        )
    } else {
        match settings.needed {
            Some(needed) => cell(
                "Set",
                format!("Reed–Solomon {needed} of n + Shamir key"),
                format!("Any {needed} photos open it; each carries one piece."),
            ),
            None => cell(
                "Set",
                "Split over every photo",
                "Every photo is needed to open it.",
            ),
        }
    };
    let mut cells = vec![
        set,
        cell(
            "Key stretch",
            stretch,
            format!("Memory level {level}, PIM {pim}: the reader enters the same two."),
        ),
        cell(
            "Keys",
            "HKDF-SHA-256 per layer",
            "A key of its own for each record; the site order comes from it.",
        ),
        cell(
            "Cipher",
            "XChaCha20-Poly1305",
            "Fixed by the record format.",
        ),
        cell(
            "Check",
            "Read back · SHA-256",
            "Each new photo is read with every password before it is saved.",
        ),
        cell(
            "Self-test",
            self_test,
            "Known answers of every part, at each start.",
        ),
        cell(
            "Protection",
            protection,
            "The window and the core's worker.",
        ),
    ];
    if has_outer {
        cells.push(cell(
            "Decoy password",
            format!("PIM {} · memory L{}", decoy_work.0, decoy_work.1),
            "Whoever has only it sees the decoy.",
        ));
    }
    cells
}

/// The selected photo, and the core's answer for it under the settings once it has come.
pub fn photo(facts: &Facts, answer: Option<&Answer>, room: &str) -> Vec<Cell> {
    let pending = "reckoning…";
    vec![
        cell("Container", facts.container.clone(), facts.dims.clone()),
        cell(
            "Coefficients",
            facts.coefficients.clone(),
            "What the rate counts in.",
        ),
        cell(
            "Restart markers",
            facts.restart.clone(),
            "Written back as the camera wrote them.",
        ),
        cell(
            "After the image",
            facts.after.clone(),
            "Kept byte for byte.",
        ),
        cell(
            "Secret capacity",
            room,
            "Estimate for the current payload shapes in this photo alone; the complete set is calculated separately.",
        ),
        cell(
            "Memory",
            answer.map_or(pending, |answer| answer.memory.as_str()),
            "For this photo's job.",
        ),
        cell(
            "Notices",
            answer.map_or(pending, |answer| answer.notices.as_str()),
            "What the program tells the person.",
        ),
        Cell {
            label: "Status".into(),
            value: facts.status.clone().into(),
            note: facts.name.clone().into(),
            warn: !facts.ok,
        },
    ]
}

/// The last job's report, a line a cell, or the cells it will fill.
pub fn job(report: Option<&str>) -> Vec<Cell> {
    match report {
        Some(text) => text
            .lines()
            .filter(|line| !line.trim().is_empty())
            .take(6)
            .map(|line| cell("Report", line.trim(), ""))
            .collect(),
        None => ["Changes", "Density", "Time · memory", "Locking", "Output"]
            .iter()
            .map(|label| cell(label, "—", "After Save and verify."))
            .collect(),
    }
}

/// Encoding choices cannot be inferred from encrypted carrier bytes before recovery.
pub fn recovery_method() -> Vec<Cell> {
    [
        "Mode",
        "Secret layer",
        "Cost model",
        "Site rule",
        "Trellis",
        "Rate",
        "Length",
    ]
    .into_iter()
    .map(|label| cell(label, "N/A", "Not inferred before recovery."))
    .collect()
}
