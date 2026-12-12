//! Control messages for a single job in SPC's isolated child.

use super::{MIB, Outcome, frame_limit, operations, wire};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use stego_core::protect::Secret;
use stego_core::{Monitor, Progress, StegoError};

pub(super) const ACCEPTED: &[u8] = b"SCA1";
pub(super) const WAITING: &[u8] = b"SCW1";
pub(super) const POLL: &[u8] = b"SCP1";
pub(super) const CANCEL: &[u8] = b"SCC1";
pub(super) const CONTROL_LIMIT: usize = 4096;

pub(super) struct Service {
    initial_budget: u64,
    // SPC keeps its receive allocation for reuse until a larger frame arrives.
    reserved: usize,
    active: Option<Active>,
}

struct Active {
    stop: Arc<Stop>,
    reply: Receiver<Secret>,
}

pub(super) struct Stop(AtomicBool, std::sync::Mutex<Option<Progress>>);

impl Stop {
    fn request(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    pub(super) fn check(&self) -> Result<(), String> {
        if self.stopped() {
            return Err(StegoError::Stopped.to_string());
        }
        Ok(())
    }
}

impl Monitor for Stop {
    fn progress(&self, at: Progress) {
        if let Ok(mut latest) = self.1.lock() {
            *latest = Some(at);
        }
    }

    fn stopped(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

impl Service {
    pub(super) fn new(initial_budget: u64) -> Self {
        Self {
            initial_budget,
            reserved: CONTROL_LIMIT,
            active: None,
        }
    }

    pub(super) fn answer(&mut self, bytes: &[u8]) -> Secret {
        self.reserved = self.reserved.max(bytes.len());
        match bytes {
            POLL => self.poll(),
            CANCEL => {
                if let Some(active) = &self.active {
                    active.stop.request();
                }
                token(ACCEPTED)
            }
            _ => match self.submit(bytes) {
                Ok(()) => token(ACCEPTED),
                Err(error) => response(Err(error), CONTROL_LIMIT),
            },
        }
    }

    fn submit(&mut self, bytes: &[u8]) -> Result<(), String> {
        if self.active.is_some() {
            return Err("The worker already owns an operation.".into());
        }
        let request = wire::unpack_request(bytes)?;
        let budget = self.initial_budget.min(u64::from(request.budget_mib) * MIB);
        let limit = frame_limit(budget);

        // Both the reusable SPC frame and this job's snapshot stay allocated during work.
        let owned_budget = budget.saturating_sub(self.reserved as u64);
        if bytes.len() > limit || bytes.len() as u64 > owned_budget / 3 {
            return Err("The protected request exceeds the worker's available memory.".into());
        }
        let owned = protected_copy(bytes)?;

        let stop = Arc::new(Stop(AtomicBool::new(false), std::sync::Mutex::new(None)));
        let monitor = Arc::clone(&stop);
        let (send, reply) = mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("stego-core-job".into())
            .spawn(move || {
                let result = wire::unpack_request(owned.as_bytes()).and_then(|request| {
                    operations::run(request, owned_budget, owned.as_bytes().len(), &monitor)
                });
                drop(owned);
                let result = monitor.check().and(result);
                let _ = send.send(response(result, limit));
            })
            .map_err(|error| format!("Could not start protected work: {error}"))?;
        self.active = Some(Active { stop, reply });
        Ok(())
    }

    fn poll(&mut self) -> Secret {
        let Some(active) = &self.active else {
            return response(
                Err("The worker has no active operation.".into()),
                CONTROL_LIMIT,
            );
        };
        let result = match active.reply.try_recv() {
            Err(TryRecvError::Empty) => {
                return match active.stop.1.lock().ok().and_then(|latest| *latest) {
                    Some(at) => token(&super::progress::encode(at)),
                    None => token(WAITING),
                };
            }
            Err(TryRecvError::Disconnected) => response(
                Err("The protected operation ended before returning its result.".into()),
                CONTROL_LIMIT,
            ),
            Ok(reply) => reply,
        };
        self.active = None;
        result
    }
}

fn protected_copy(bytes: &[u8]) -> Result<Secret, String> {
    let mut secret = crate::security::buffer(bytes.len())?;
    secret.push(bytes).map_err(|error| error.to_string())?;
    Ok(secret)
}

fn token(bytes: &[u8]) -> Secret {
    protected_copy(bytes).unwrap_or_else(|_| Secret::with_capacity(0))
}

fn response(result: Result<Outcome, String>, limit: usize) -> Secret {
    match wire::pack_response(result, limit) {
        Ok(reply) => reply,
        Err(error) => wire::pack_response(Err(error), CONTROL_LIMIT)
            .unwrap_or_else(|_| Secret::with_capacity(0)),
    }
}
