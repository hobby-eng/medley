//! One running and one replaceable public structure job; never blocks thumbnail decoding.
use super::{Arc, AtomicU64, Event, Ordering, mpsc};
use std::sync::{Condvar, Mutex};

pub(super) struct Job {
    pub generation: u64,
    pub bytes: Arc<Vec<u8>>,
}
#[derive(Default)]
struct Pending {
    job: Option<Job>,
    closed: bool,
}
pub(super) struct Worker(Arc<(Mutex<Pending>, Condvar)>);
impl Worker {
    pub(super) fn start(
        events: mpsc::Sender<Event>,
        selection: Arc<AtomicU64>,
    ) -> std::io::Result<Self> {
        let state = Arc::new((Mutex::new(Pending::default()), Condvar::new()));
        let read = state.clone();
        std::thread::Builder::new()
            .name("viewer-structure".into())
            .spawn(move || {
                loop {
                    let (lock, wake) = &*read;
                    let Ok(mut pending) = lock.lock() else { return };
                    while pending.job.is_none() && !pending.closed {
                        let Ok(next) = wake.wait(pending) else { return };
                        pending = next;
                    }
                    if pending.closed {
                        return;
                    }
                    let Some(job) = pending.job.take() else {
                        continue;
                    };
                    drop(pending);
                    if selection.load(Ordering::Relaxed) != job.generation {
                        continue;
                    }
                    let text = crate::workspaces::stegocode::photos::details(&job.bytes)
                        .into_iter()
                        .map(|(label, value)| format!("{label}: {value}"))
                        .collect::<Vec<_>>()
                        .join("\n");
                    if selection.load(Ordering::Relaxed) == job.generation
                        && events.send(Event::Details(job.generation, text)).is_err()
                    {
                        return;
                    }
                }
            })?;
        Ok(Self(state))
    }
    pub(super) fn submit(&self, job: Job) {
        if let Ok(mut pending) = self.0.0.lock() {
            pending.job = Some(job);
            self.0.1.notify_one();
        }
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        if let Ok(mut pending) = self.0.0.lock() {
            pending.closed = true;
            pending.job = None;
            self.0.1.notify_one();
        }
    }
}
