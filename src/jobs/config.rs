//! Interpret public UI selections at the worker boundary.

use super::Job;
use stego_core::{
    self as core, CostModel, Length, Mode, Password, Place, Rate, Settings, SiteRule, Tuning,
    WorkFactor,
};

impl Job {
    pub(super) fn settings(&self) -> Result<Settings, String> {
        let needed = if self.threshold.trim().is_empty() {
            None
        } else {
            let count = self.threshold.trim().parse::<u8>().map_err(|_| {
                format!(
                    "Use a threshold from 2 to {}, or leave it empty.",
                    core::THRESHOLD_MAX
                )
            })?;
            if !(2..=core::THRESHOLD_MAX).contains(&usize::from(count)) {
                return Err(format!(
                    "Use a threshold from 2 to {}.",
                    core::THRESHOLD_MAX
                ));
            }
            Some(count)
        };
        let workers = number_or(&self.workers, 1, "workers")?;
        if !(1..=64).contains(&workers) {
            return Err("Choose from 1 to 64 worker threads.".into());
        }
        Ok(Settings {
            mode: choice(&Mode::ALL, self.mode, "mode")?,
            cost_model: choice(&CostModel::ALL, self.cost, "cost model")?,
            site_rule: choice(&SiteRule::ALL, self.site, "site rule")?,
            length: choice(&Length::ALL, self.length, "JPEG policy")?,
            rate: if self.rate.trim().is_empty() {
                Rate::default()
            } else {
                Rate::parse(self.rate.trim()).map_err(|error| error.to_string())?
            },
            needed,
            workers,
            tuning: Tuning::parse(self.tuning.trim()).map_err(|error| error.to_string())?,
        })
    }

    pub(super) fn work(&self, second: bool) -> Result<WorkFactor, String> {
        let (pim, memory) = if second {
            (&self.decoy_pim, self.decoy_memory)
        } else {
            (&self.pim, self.memory)
        };
        let pim = number_or(pim, 0, "PIM")?;
        WorkFactor::new(pim, u32::from(memory)).map_err(|error| error.to_string())
    }

    pub(super) fn place(&self) -> Result<Place, String> {
        let place = self.place.trim();
        if place.is_empty() || place.eq_ignore_ascii_case("next") {
            return Ok(Place::Next);
        }
        let number = place.parse::<u16>().map_err(|_| {
            format!(
                "Use next or a photo number from 1 to {}.",
                core::THRESHOLD_MAX
            )
        })?;
        if !(1..=core::THRESHOLD_MAX).contains(&usize::from(number)) {
            return Err(format!(
                "Use a photo number from 1 to {}.",
                core::THRESHOLD_MAX
            ));
        }
        Ok(Place::Number(number))
    }
}

fn choice<T: Copy>(all: &[T], index: usize, name: &str) -> Result<T, String> {
    all.get(index)
        .copied()
        .ok_or_else(|| format!("Unknown {name}."))
}

fn number_or<T: std::str::FromStr>(text: &str, default: T, name: &str) -> Result<T, String> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(default);
    }
    text.parse().map_err(|_| format!("Invalid {name}."))
}

pub(super) fn password(bytes: &[u8], work: WorkFactor) -> Result<Password, String> {
    let text = std::str::from_utf8(bytes).map_err(|_| "A password must be valid UTF-8.")?;
    Password::new(text)
        .map(|password| password.with_work(work))
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worker_passwords_use_core_nfkd_without_trimming_or_case_folding() -> Result<(), String> {
        let work = WorkFactor::default();
        let composed = password("caf\u{e9} password 1".as_bytes(), work)?;
        let decomposed = password("cafe\u{301} password 1".as_bytes(), work)?;
        assert!(composed.same_as(&decomposed));
        let compatible = password("\u{ff21} password 123".as_bytes(), work)?;
        let ascii = password(b"A password 123", work)?;
        assert!(compatible.same_as(&ascii));
        assert!(!ascii.same_as(&password(b"a password 123", work)?));
        assert!(!ascii.same_as(&password(b" A password 123", work)?));
        assert!(password(b"twelve bytes\n!", work).is_err());
        Ok(())
    }
}
