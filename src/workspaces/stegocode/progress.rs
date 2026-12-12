//! Stage-local progress. Time estimates never pretend to cover unmeasured later stages.
use super::Main;
use std::time::Instant;
use stego_core::{Progress, Step};
#[derive(Default)]
pub(super) struct Display {
    start: Option<Instant>,
    stage: Option<Instant>,
    at: Option<Progress>,
    publishing: bool,
}
impl Display {
    pub fn start(&mut self) {
        *self = Self {
            start: Some(Instant::now()),
            ..Self::default()
        };
    }
    pub fn update(&mut self, at: Progress) {
        if self.at.is_none_or(|last| {
            last.step != at.step || last.photo != at.photo || at.done < last.done
        }) {
            self.stage = Some(Instant::now());
        }
        self.at = Some(at);
    }
    pub fn publishing(&mut self) {
        self.at = None;
        self.publishing = true;
    }
    pub fn refresh(&self, ui: &Main) {
        let elapsed = self.start.map_or(0, |t| t.elapsed().as_secs());
        let Some(at) = self.at else {
            ui.set_operation_percent(-1.);
            ui.set_operation_status(
                format!(
                    "{} · {elapsed}s elapsed",
                    if self.publishing {
                        "Publishing output"
                    } else {
                        "Preparing protected input"
                    }
                )
                .into(),
            );
            return;
        };
        let stage = match at.step {
            Step::Stretch => "Deriving keys",
            Step::Price => "Analyzing carrier",
            Step::Code => "Embedding data",
            Step::Save => "Encoding JPEG",
            Step::Check => "Verifying result",
            Step::Read => "Reading data",
        };
        let percent = if at.whole == 0 {
            -1.
        } else {
            100. * at.done as f64 / at.whole as f64
        };
        ui.set_operation_percent(percent as f32);
        let mut status = format!(
            "{stage} · photo {} / {} · {elapsed}s elapsed",
            at.photo + 1,
            at.photos.max(1)
        );
        if percent >= 0. {
            status.push_str(&format!(" · {percent:.0}% of stage"));
        }
        let seconds = self.stage.map_or(0., |t| t.elapsed().as_secs_f64());
        if seconds >= 2. && at.done > 0 && at.done < at.whole {
            let remaining = seconds * (at.whole - at.done) as f64 / at.done as f64;
            status.push_str(&format!(" · ~{remaining:.0}s left in stage"));
        }
        ui.set_operation_status(status.into());
    }
}
