//! Own the SPC session on one thread. Only public status reaches the UI.

use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
    mpsc::{self, Receiver, Sender},
};

use secret_protection_core::{KeepAwake, Secret};

use crate::{
    files,
    jobs::{Inputs, Job, Session},
};

pub(super) struct Request {
    pub job: Job,
    pub sources: files::Sources,
    pub secrets: [Secret; 4],
    pub cancellation: Arc<Cancellation>,
}

/// Serializes the UI's stop request with the start of output publication.
#[derive(Default)]
pub(super) struct Cancellation {
    requested: Arc<AtomicBool>,
    committing: Mutex<bool>,
}

impl Cancellation {
    pub fn request(&self) -> bool {
        let Ok(committing) = self.committing.lock() else {
            return false;
        };
        if *committing {
            return false;
        }
        self.requested.store(true, Ordering::Relaxed);
        true
    }

    pub fn requested(&self) -> bool {
        self.requested.load(Ordering::Relaxed)
    }

    fn check(&self) -> Result<(), String> {
        if self.requested() {
            return Err(stego_core::StegoError::Stopped.to_string());
        }
        Ok(())
    }

    fn begin_commit(&self) -> Result<(), String> {
        let mut committing = self
            .committing
            .lock()
            .map_err(|_| "Could not confirm the operation state.".to_owned())?;
        self.check()?;
        *committing = true;
        Ok(())
    }
}

pub(super) struct Completion {
    pub report: String,
    /// True only after output publication succeeded; a diagnostic is not saved data.
    pub published: bool,
}

pub(super) enum Event {
    Ready(Result<(), String>),
    Progress(stego_core::Progress),
    Publishing,
    Finished(Result<Completion, String>),
    Picked(i32, i32, Result<Vec<String>, String>),
}

pub(super) fn start(events: Sender<Event>) -> std::io::Result<Sender<Request>> {
    let (send, receive) = mpsc::channel();
    std::thread::Builder::new()
        .name("stegocode-jobs".into())
        .spawn(move || run(events, receive))?;
    Ok(send)
}

fn protected<T: Send>(work: impl FnOnce() -> Result<T, String> + Send) -> Result<T, String> {
    secret_protection_core::strict(crate::security::GUARANTEES, 1024 * 1024, work)
        .map_err(|e| e.to_string())?
}

fn run(events: Sender<Event>, requests: Receiver<Request>) {
    let startup = protected(|| {
        let mut session = Session::start()?;
        session
            .execute(
                Job {
                    operation: 6,
                    ..Job::default()
                },
                Inputs::empty()?,
            )
            .map(|_| ())
    });
    let ready = startup.is_ok();
    if events.send(Event::Ready(startup)).is_err() || !ready {
        return;
    }
    for request in requests {
        // Each operation owns its strict scope, stack and child. A prior refusal cannot poison it.
        let updates = events.clone();
        let result = protected(move || {
            request.cancellation.check()?;
            let mut session = Session::start()?;
            execute(&mut session, request, &updates)
        });
        if events.send(Event::Finished(result)).is_err() {
            break;
        }
    }
}

fn execute(
    session: &mut Session,
    request: Request,
    events: &Sender<Event>,
) -> Result<Completion, String> {
    let Request {
        job,
        sources,
        secrets,
        cancellation,
    } = request;
    cancellation.check()?;
    let [password, payload, decoy_password, decoy_payload] = secrets;
    let operation = job.operation;
    let needs_output = matches!(operation, 2..=5);
    let output = if needs_output {
        let path = sources
            .output
            .as_ref()
            .ok_or_else(|| "Choose a new output location.".to_owned())?;
        if matches!(operation, 3 | 4) {
            if !path.is_dir() {
                return Err("Choose an existing recovery folder.".into());
            }
        } else if path.try_exists().map_err(|error| error.to_string())? {
            return Err("Choose a new output location. The selected name already exists.".into());
        }
        Some(path)
    } else {
        None
    };
    let inputs = Inputs {
        covers: Vec::new(),
        additional: None,
        password,
        payload,
        decoy_password,
        decoy_payload,
        payload_name: empty()?,
        decoy_name: empty()?,
    };
    let _awake = KeepAwake::new("StegoCode protected operation").ok();
    let inputs = files::load(&sources, inputs, operation, job.use_decoy, || {
        cancellation.check()
    })?;
    let answer =
        session.execute_with_progress(job, inputs, Arc::clone(&cancellation.requested), |at| {
            let _ = events.send(Event::Progress(at));
        })?;
    cancellation.begin_commit()?;
    let _ = events.send(Event::Publishing);
    if let Some(target) = output {
        if answer.files.is_empty() {
            return Ok(Completion {
                report: answer.report,
                published: false,
            });
        }
        let receipt = files::save(operation, target, &answer.files)?;
        return Ok(Completion {
            report: format!("{}\n\n{receipt}", answer.report),
            published: true,
        });
    }
    Ok(Completion {
        report: answer.report,
        published: false,
    })
}

fn empty() -> Result<Secret, String> {
    Secret::try_with_capacity(0).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::Cancellation;

    #[test]
    fn accepted_stop_blocks_publication() {
        let cancellation = Cancellation::default();
        assert!(cancellation.request());
        assert!(cancellation.begin_commit().is_err());
    }

    #[test]
    fn a_started_publication_cannot_be_stopped() {
        let cancellation = Cancellation::default();
        cancellation.begin_commit().unwrap();
        assert!(!cancellation.request());
        assert!(!cancellation.requested());
    }
}
