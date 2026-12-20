//! One running and one replaceable public structure job; never blocks thumbnail decoding.
use super::{Arc, AtomicU64, Event, Ordering, mpsc};
use std::sync::{Condvar, Mutex};

pub(super) struct Job {
    pub generation: u64,
    pub bytes: Arc<Vec<u8>>,
    /// A file whose own bytes the hash is of, where `bytes` are not: a camera raw file's
    /// preview, a HEIF picture as PNG.
    pub file: Option<std::path::PathBuf>,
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
                    let text = crate::workspaces::viewer::photos::details(&job.bytes)
                        .into_iter()
                        .map(|(label, value)| format!("{label}: {value}"))
                        .collect::<Vec<_>>()
                        .join("\n");
                    if selection.load(Ordering::Relaxed) == job.generation
                        && events.send(Event::Details(job.generation, text)).is_err()
                    {
                        return;
                    }
                    // The file's SHA-256 for Properties, on this thread, after everything the
                    // selection waits for.
                    // The file's own bytes, read while the photo stays selected and StegoCode
                    // closed; an unfinished read says nothing.
                    let still = || {
                        selection.load(Ordering::Relaxed) == job.generation
                            && !super::thumbnails::held()
                    };
                    let hash = match &job.file {
                        Some(path) => crate::files::digest(path, &still)
                            .ok()
                            .flatten()
                            .map(|digest| hex(&digest)),
                        None => Some(sha256(&job.bytes)),
                    };
                    if let Some(hash) = hash
                        && still()
                        && events.send(Event::Hash(job.generation, hash)).is_err()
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
/// The SHA-256 of the bytes in lower-case hexadecimal.
pub(super) fn sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    hex(&Sha256::digest(bytes).into())
}

/// A digest in lower-case hexadecimal.
fn hex(digest: &[u8; 32]) -> String {
    digest.iter().map(|b| format!("{b:02x}")).collect()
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

#[cfg(test)]
mod tests {
    #[test]
    fn the_hash_is_sha_256_in_hexadecimal() {
        assert_eq!(
            super::sha256(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
