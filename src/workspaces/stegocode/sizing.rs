//! Capacity uses Core's framing and placement rules with public, equal-length placeholders.
//! Neither passwords nor message bytes cross the capacity thread's channel.

use super::*;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;
use stego_core::{Content, Cover, Fit};

#[derive(Clone, Copy)]
pub(super) struct Shape {
    bytes: usize,
    name_bytes: Option<usize>,
}

pub(super) struct Request {
    pub generation: u64,
    pub clock: Arc<AtomicU64>,
    pub settings: Settings,
    pub covers: Vec<Arc<Vec<u8>>>,
    secret: Shape,
    decoy: Option<Shape>,
}

impl Request {
    pub fn stale(&self) -> bool {
        self.clock.load(Ordering::Relaxed) != self.generation
    }
}

fn shape(state: &State, file: bool, decoy: bool) -> Result<Shape, String> {
    if file {
        let path = if decoy {
            &state.decoy_file
        } else {
            &state.payload
        };
        let path = path
            .as_ref()
            .ok_or("Choose a payload file to calculate its fit.")?;
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("payload.bin");
        Content::file_from(name, b"x").map_err(|e| e.to_string())?;
        Ok(Shape {
            bytes: files::payload_size(path)?,
            name_bytes: Some(name.len()),
        })
    } else {
        let field = if decoy { DECOY_TEXT } else { TEXT };
        Ok(Shape {
            bytes: state.fields.as_ref().map_or(0, |f| f.len(field)),
            name_bytes: None,
        })
    }
}

pub(super) fn schedule(ui: &Main, state: &mut State) {
    state.fit_generation = state.fit_generation.wrapping_add(1);
    state
        .fit_clock
        .store(state.fit_generation, Ordering::Relaxed);
    state.fit_due = Some(Instant::now() + Duration::from_millis(350));
    state.capacity = None;
    state.outer_capacity = None;
    for photo in &mut state.photos {
        photo.room = None;
    }
    show_rows(ui, state);
    show_photo_passport(ui, state);
    ui.set_capacity_note("Calculating…".into());
    presentation::show_capacity(ui, state);
    ui.set_fits(false);
    ui.set_fit_text("Calculating the complete set…".into());
}

pub(super) fn poll(ui: &Main, state: &mut State) {
    if state.fit_due.is_none_or(|due| due > Instant::now()) {
        return;
    }
    state.fit_due = None;
    if ui.get_tab() != 0 {
        return;
    }
    let make = || -> Result<Request, String> {
        if state.photos.is_empty() {
            return Err("Add photos to calculate capacity.".into());
        }
        let settings = settings_of(ui, state.photos.len());
        check_threshold(&settings, state.photos.len())?;
        let secret = shape(state, ui.get_kind() == 1, false)?;
        let decoy = (settings.mode != Mode::Standard)
            .then(|| shape(state, ui.get_decoy_kind() == 1, true))
            .transpose()?;
        Ok(Request {
            generation: state.fit_generation,
            clock: Arc::clone(&state.fit_clock),
            settings,
            secret,
            decoy,
            covers: state.photos.iter().map(|p| Arc::clone(&p.bytes)).collect(),
        })
    };
    match make() {
        Ok(request) => {
            if state
                .asks
                .as_ref()
                .is_none_or(|asks| asks.send(Ask::Fit(request)).is_err())
            {
                ui.set_fit_text("The capacity thread is unavailable.".into());
                ui.set_capacity_note("Capacity unavailable".into());
            }
        }
        Err(error) => {
            ui.set_capacity_note(error.clone().into());
            ui.set_fit_text(error.into());
        }
    }
}

pub(super) fn check_threshold(settings: &Settings, count: usize) -> Result<(), String> {
    if let Some(k) = settings.needed {
        if count > stego_core::THRESHOLD_MAX {
            return Err(format!(
                "Threshold sets support at most {} photos.",
                stego_core::THRESHOLD_MAX
            ));
        }
        if usize::from(k) > count {
            return Err(format!(
                "Threshold {k} needs at least {k} photos. Add photos or lower the threshold."
            ));
        }
    }
    Ok(())
}

fn placeholder(shape: Shape) -> Result<Content, String> {
    if shape.bytes > 32 * 1024 * 1024 {
        return Err("Payload exceeds 32 MiB.".into());
    }
    let mut zeros = Vec::new();
    zeros
        .try_reserve_exact(shape.bytes)
        .map_err(|e| e.to_string())?;
    zeros.resize(shape.bytes, 0);
    let result = if let Some(size) = shape.name_bytes {
        if !(1..=stego_core::FILE_NAME_MAX).contains(&size) {
            return Err("Unsupported filename length.".into());
        }
        Content::file_from(&"x".repeat(size), &zeros)
    } else {
        Content::text(std::str::from_utf8(&zeros).map_err(|e| e.to_string())?)
    };
    result.map_err(|e| e.to_string())
}

pub(super) struct Estimate {
    pub fit: Fit,
    pub rooms: Vec<Option<usize>>,
    pub(super) used: usize,
    pub(super) complete: bool,
    pub(super) known: bool,
    pub(super) outer_used: usize,
}

pub(super) fn calculate(request: &Request) -> Result<Estimate, String> {
    let budget = secret_protection_core::available_memory()
        .ok_or("Memory availability is unknown.")?
        .saturating_div(3)
        .min(512 * 1024 * 1024);
    let mut retained = 32 * 1024 * 1024_u64;
    let mut covers = Vec::new();
    for bytes in &request.covers {
        if request.stale() {
            return Err("Capacity request replaced.".into());
        }
        let peak = stego_core::memory_estimate(bytes).map_err(|e| e.to_string())?;
        if retained.saturating_add(peak) > budget {
            return Err("Not enough memory to estimate this photo set.".into());
        }
        let cover = Cover::new(bytes.as_ref().clone()).map_err(|e| e.to_string())?;
        retained = retained.saturating_add(cover.capacity(&request.settings).photo_bytes);
        covers.push(cover);
    }
    // Empty secret text can be sized as a one-byte probe. A missing decoy is never
    // presented as a measurement of a real record; its size affects hidden room.
    let known = request.decoy.is_none_or(|shape| shape.bytes > 0);
    let provisional = |shape: Shape| {
        placeholder(Shape {
            bytes: shape.bytes.max(1),
            ..shape
        })
    };
    let secret = provisional(request.secret)?;
    let decoy = request.decoy.map(provisional).transpose()?;
    let refs: Vec<&Cover> = covers.iter().collect();
    let fit = stego_core::fit(&refs, &request.settings, &secret, decoy.as_ref())
        .map_err(|e| e.to_string())?;
    let single = Settings {
        needed: None,
        ..request.settings
    };
    let rooms = covers
        .iter()
        .map(|c| {
            stego_core::fit(&[c], &single, &secret, decoy.as_ref())
                .ok()
                .filter(|_| known)
                .map(|f| f.secret.recommended)
        })
        .collect();
    Ok(Estimate {
        fit,
        rooms,
        known,
        outer_used: request.decoy.map_or(0, |shape| shape.bytes),
        used: request.secret.bytes,
        complete: request.secret.bytes > 0 && request.decoy.is_none_or(|s| s.bytes > 0),
    })
}

pub(super) fn show(ui: &Main, state: &mut State, result: Result<Estimate, String>) {
    match result {
        Ok(estimate) => {
            for (photo, room) in state.photos.iter_mut().zip(estimate.rooms) {
                photo.room = room;
            }
            show_rows(ui, state);
            let fit = estimate.fit;
            state.outer_capacity = fit
                .decoy
                .map(|room| (room.recommended, estimate.outer_used));
            let good = estimate.complete && fit.secret.fits() && fit.decoy.is_none_or(|r| r.fits());
            state.capacity = estimate
                .known
                .then_some((fit.secret.recommended, estimate.used));
            show_photo_passport(ui, state);
            let note = if !estimate.known {
                "Enter the decoy or outer message to calculate secret capacity"
            } else if fit.secret.recommended == 0
                && settings_of(ui, state.photos.len()).mode == Mode::Nested
            {
                "This outer message leaves no room for a secret"
            } else if !estimate.complete {
                "Estimate for the current payload type; enter a secret to check its fit"
            } else if !good {
                "The selected messages exceed the available capacity"
            } else {
                ""
            };
            ui.set_capacity_note(note.into());
            presentation::show_capacity(ui, state);
            let text = |room: stego_core::Room| {
                format!(
                    "{} / {}",
                    photos::bytes_text(room.needed),
                    photos::bytes_text(room.recommended)
                )
            };
            let second = fit
                .decoy
                .map_or_else(String::new, |room| format!("\nDecoy: {}", text(room)));
            let status = if !estimate.complete {
                "Provisional capacity; enter the payloads to check their fit"
            } else if good {
                "Fits at selected rate"
            } else {
                "Exceeds selected rate"
            };
            ui.set_fits(good);
            ui.set_fit_text(
                format!(
                    "{status}\nSecret: {}{second}\nEstimate; writing verifies the result.",
                    text(fit.secret)
                )
                .into(),
            );
        }
        Err(error) => {
            state.capacity = None;
            state.outer_capacity = None;
            for photo in &mut state.photos {
                photo.room = None;
            }
            show_rows(ui, state);
            show_photo_passport(ui, state);
            presentation::show_capacity(ui, state);
            ui.set_capacity_note(format!("Cannot calculate: {error}").into());
            ui.set_fits(false);
            ui.set_fit_text(format!("Cannot calculate: {error}").into());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn placeholder_preserves_utf8_sizes_without_the_secret() -> Result<(), String> {
        let actual =
            Content::file_from("фото.bin", b"public fixture").map_err(|e| e.to_string())?;
        let dummy = placeholder(Shape {
            bytes: actual.bytes().len(),
            name_bytes: Some(actual.name().len()),
        })?;
        assert_eq!(dummy.bytes().len(), actual.bytes().len());
        assert_eq!(dummy.name().len(), actual.name().len());
        assert!(dummy.bytes().iter().all(|b| *b == 0));
        Ok(())
    }
    #[test]
    fn public_shapes_match_real_content_fit_in_every_mode_and_threshold() -> Result<(), String> {
        let mut covers = Vec::new();
        for seed in 1..=3_u32 {
            let mut random = seed;
            let image = image::RgbImage::from_fn(256, 256, |_, _| {
                random = random.wrapping_mul(1664525).wrapping_add(1013904223);
                let b = random.to_le_bytes();
                image::Rgb([b[0], b[1], b[2]])
            });
            let mut bytes = Vec::new();
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 95)
                .encode_image(&image)
                .map_err(|e| e.to_string())?;
            covers.push(Cover::new(bytes).map_err(|e| e.to_string())?);
        }
        let real = Content::file_from("фото.bin", &[1, 255, 0, 3, 9]).map_err(|e| e.to_string())?;
        let outer = Content::text(&"a".repeat(160)).map_err(|e| e.to_string())?;
        let dummy = placeholder(Shape {
            bytes: real.bytes().len(),
            name_bytes: Some(real.name().len()),
        })?;
        let dummy_outer = placeholder(Shape {
            bytes: outer.bytes().len(),
            name_bytes: None,
        })?;
        let refs: Vec<&Cover> = covers.iter().collect();
        let base = Settings {
            site_rule: SiteRule::Grow1,
            ..Settings::default()
        };
        let expected = stego_core::fit(&refs, &base, &real, None).map_err(|e| e.to_string())?;
        for model in CostModel::ALL {
            let settings = Settings {
                cost_model: model,
                ..base
            };
            let actual =
                stego_core::fit(&refs, &settings, &real, None).map_err(|e| e.to_string())?;
            assert_eq!(
                actual, expected,
                "Cost models change placement, not the fixed-rate budget: {model:?}"
            );
        }
        let higher_rate = Settings {
            rate: Rate::from_thousandths(100).map_err(|e| e.to_string())?,
            ..base
        };
        assert!(
            stego_core::fit(&refs, &higher_rate, &real, None)
                .map_err(|e| e.to_string())?
                .secret
                .recommended
                > expected.secret.recommended
        );
        for mode in Mode::ALL {
            for needed in [None, Some(2)] {
                let settings = Settings {
                    mode,
                    needed,
                    site_rule: SiteRule::Grow1,
                    ..Settings::default()
                };
                let expected = stego_core::fit(
                    &refs,
                    &settings,
                    &real,
                    (mode != Mode::Standard).then_some(&outer),
                );
                let measured = stego_core::fit(
                    &refs,
                    &settings,
                    &dummy,
                    (mode != Mode::Standard).then_some(&dummy_outer),
                );
                assert_eq!(
                    expected.map_err(|e| e.to_string()),
                    measured.map_err(|e| e.to_string())
                );
            }
        }
        Ok(())
    }

    #[test]
    fn capacity_reports_missing_decoy_without_inventing_a_one_byte_record() -> Result<(), String> {
        let mut random = 19_u32;
        let image = image::RgbImage::from_fn(512, 512, |_, _| {
            random = random.wrapping_mul(1664525).wrapping_add(1013904223);
            let b = random.to_le_bytes();
            image::Rgb([b[0], b[1], b[2]])
        });
        let mut bytes = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 95)
            .encode_image(&image)
            .map_err(|e| e.to_string())?;
        let bytes = Arc::new(bytes);
        let mut results = Vec::new();
        for mode in Mode::ALL {
            let mut request = Request {
                generation: 1,
                clock: Arc::new(AtomicU64::new(1)),
                settings: Settings {
                    mode,
                    site_rule: SiteRule::Grow1,
                    ..Settings::default()
                },
                covers: vec![Arc::clone(&bytes)],
                secret: Shape {
                    bytes: 0,
                    name_bytes: None,
                },
                decoy: (mode != Mode::Standard).then_some(Shape {
                    bytes: 0,
                    name_bytes: None,
                }),
            };
            let estimate = calculate(&request)?;
            eprintln!("Public fixture: {mode:?}: {:?}", estimate.rooms);
            results.push((mode, estimate));
            for outer_bytes in [1, 512] {
                let mut filled = Request {
                    secret: Shape {
                        bytes: 1,
                        name_bytes: None,
                    },
                    ..request
                };
                filled.decoy = (mode != Mode::Standard).then_some(Shape {
                    bytes: outer_bytes,
                    name_bytes: None,
                });
                let estimate = calculate(&filled)?;
                let cover = Cover::new(bytes.as_ref().clone()).map_err(|e| e.to_string())?;
                let secret = Content::text("x").map_err(|e| e.to_string())?;
                let outer = Content::text(&"x".repeat(outer_bytes)).map_err(|e| e.to_string())?;
                let expected = stego_core::fit(
                    &[&cover],
                    &filled.settings,
                    &secret,
                    (mode != Mode::Standard).then_some(&outer),
                )
                .map_err(|e| e.to_string())?;
                assert_eq!(estimate.fit, expected);
                assert_eq!(estimate.rooms, vec![Some(expected.secret.recommended)]);
                assert!(estimate.known && estimate.complete);
                if mode == Mode::Nested {
                    assert_eq!(expected.secret.recommended == 0, outer_bytes == 1);
                }
                eprintln!(
                    "Public fixture: {mode:?}, outer {outer_bytes} B: {} B",
                    expected.secret.recommended
                );
                request = filled;
            }
        }
        for (mode, estimate) in results {
            assert_eq!(
                estimate.rooms[0].is_some(),
                mode == Mode::Standard,
                "Missing decoy must not be reported as measured secret capacity: {mode:?}"
            );
            assert!(!estimate.complete);
        }
        Ok(())
    }

    #[test]
    fn oversized_placeholder_is_refused_before_allocation() {
        assert!(
            placeholder(Shape {
                bytes: 32 * 1024 * 1024 + 1,
                name_bytes: None
            })
            .is_err()
        );
    }
}
