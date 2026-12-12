//! Isolated requests and replies for Stego Core operations.

#[path = "jobs/config.rs"]
mod config;
#[path = "jobs/operations.rs"]
mod operations;
#[path = "jobs/progress.rs"]
mod progress;
#[path = "jobs/service.rs"]
mod service;
#[path = "jobs/wire.rs"]
mod wire;

use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use stego_core::protect::{self, Options, Protection, Secret, Worker};

pub(crate) const WORKER_END_ERROR: &str =
    "The worker did not confirm termination; no output will be published.";

const MIB: u64 = 1024 * 1024;
const FRAME_MAX: usize = 512 * 1024 * 1024;
const START_DEADLINE: Duration = Duration::from_secs(20);
const JOB_DEADLINE: Duration = Duration::from_secs(4 * 60 * 60);
const STOP_GRACE: Duration = Duration::from_secs(5);
const CONTROL_DEADLINE: Duration = Duration::from_secs(10);
const POLL_INTERVAL: Duration = Duration::from_millis(100);

/// Selections validated by the worker before a Core call.
#[derive(Default)]
pub struct Job {
    pub operation: u8,
    pub mode: usize,
    pub cost: usize,
    pub site: usize,
    pub length: usize,
    // Reserved for the window's catalog. JPEG policy itself is Settings::length.
    pub container: usize,
    pub rate: String,
    pub threshold: String,
    pub workers: String,
    pub tuning: String,
    pub place: String,
    pub pim: String,
    pub decoy_pim: String,
    pub memory: u8,
    pub decoy_memory: u8,
    pub strict: bool,
    pub use_decoy: bool,
    pub behind: bool,
    pub payload_kind: u8,
    pub decoy_kind: u8,
}

/// Opened input bytes. Only the host chooses paths and opens files.
pub struct Inputs {
    pub covers: Vec<Vec<u8>>,
    pub additional: Option<Vec<u8>>,
    pub password: Secret,
    pub payload: Secret,
    pub decoy_password: Secret,
    pub decoy_payload: Secret,
    pub payload_name: Secret,
    pub decoy_name: Secret,
}

impl Inputs {
    /// An empty input set without an infallible secret allocation.
    pub fn empty() -> Result<Self, String> {
        let secret = || Secret::try_with_capacity(0).map_err(|error| error.to_string());
        Ok(Self {
            covers: Vec::new(),
            additional: None,
            password: secret()?,
            payload: secret()?,
            decoy_password: secret()?,
            decoy_payload: secret()?,
            payload_name: secret()?,
            decoy_name: secret()?,
        })
    }
}

/// A carrier or recovered record to be saved through the host's file broker.
pub struct OutputFile {
    /// A suggested leaf name. The broker still validates it before writing.
    pub name: String,
    pub bytes: Secret,
}

/// The public report and the protected delivery to the file broker.
pub struct Outcome {
    pub report: String,
    pub files: Vec<OutputFile>,
}

impl Outcome {
    fn report(report: String) -> Self {
        Self {
            report,
            files: Vec::new(),
        }
    }
}

/// Run before the host starts any toolkit threads.
pub fn serve_if_worker() -> io::Result<bool> {
    let initial_memory = memory_headroom();
    // SPC may deny access to the memory census after starting isolation. Bound every
    // request by both the pre-isolation census and the host's current admission budget.
    let mut service = service::Service::new(initial_memory);
    Ok(protect::serve(frame_limit(initial_memory), move |bytes| {
        service.answer(bytes)
    }))
}

/// The transport is confined to its owning host thread.
pub struct Session {
    worker: Option<Worker>,
    initial_memory: u64,
}

impl Session {
    /// Start only where SPC confirms the required OS protections.
    pub fn start() -> Result<Self, String> {
        let initial_memory = memory_headroom();
        let minimum = 192 * MIB;
        if initial_memory < minimum {
            return Err("At least 192 MiB of free memory is needed to start the worker.".into());
        }

        // Limit applies to the child only. POSIX's data limit does not cover every mapping,
        // so job admission independently checks the estimated peak against current headroom.
        let worker_cap = u16::try_from(initial_memory / MIB).unwrap_or(u16::MAX);
        let worker = Worker::start_within(
            worker_options(worker_cap),
            required_protections(),
            START_DEADLINE,
        )
        .map_err(|error| error.to_string())?;
        Ok(Self {
            worker: Some(worker),
            initial_memory: initial_memory.min(u64::from(worker_cap) * MIB),
        })
    }

    /// Whether this session still has its worker transport.
    pub fn is_ready(&self) -> bool {
        self.worker.is_some()
    }

    /// Run a job to completion when the host does not expose a Stop action.
    pub fn execute(&mut self, job: Job, inputs: Inputs) -> Result<Outcome, String> {
        self.execute_with_stop(job, inputs, Arc::new(AtomicBool::new(false)))
    }

    /// A stop is observed at the next Core checkpoint. Never publishes a stopped result.
    pub fn execute_with_stop(
        &mut self,
        job: Job,
        inputs: Inputs,
        stop: Arc<AtomicBool>,
    ) -> Result<Outcome, String> {
        self.execute_with_progress(job, inputs, stop, |_| {})
    }

    pub fn execute_with_progress(
        &mut self,
        job: Job,
        inputs: Inputs,
        stop: Arc<AtomicBool>,
        mut report: impl FnMut(stego_core::Progress),
    ) -> Result<Outcome, String> {
        if stop.load(Ordering::Relaxed) {
            return Err(stopped());
        }
        if !self.is_ready() {
            *self = Self::start()?;
        }
        let budget = memory_headroom().min(self.initial_memory);
        let budget_mib = u32::try_from(budget / MIB).map_err(|error| error.to_string())?;
        let limit = frame_limit(u64::from(budget_mib) * MIB);
        if limit < service::CONTROL_LIMIT {
            return Err("The system has insufficient memory for the worker channel.".into());
        }
        let request = wire::pack_request(&job, &inputs, limit, budget_mib)?;
        drop(inputs);

        let worker = self
            .worker
            .as_mut()
            .ok_or("The isolated worker has closed.")?;
        let outcome = exchange(worker, request, limit, &stop, &mut report);
        // One worker per operation, including refusals: no parser state reaches another secret.
        let ended = self.worker.take().is_none_or(Worker::end);
        if !ended {
            return Err(WORKER_END_ERROR.into());
        }
        outcome?
    }
}

fn exchange(
    worker: &mut Worker,
    request: Secret,
    limit: usize,
    stop: &AtomicBool,
    report: &mut impl FnMut(stego_core::Progress),
) -> Result<Result<Outcome, String>, String> {
    let mut deadline = Instant::now() + JOB_DEADLINE;
    let accepted = control(worker, request.as_bytes(), service::CONTROL_LIMIT, deadline)?;
    drop(request);
    if accepted.as_bytes() != service::ACCEPTED {
        let Err(error) = wire::unpack_response(accepted.as_bytes())? else {
            return Err("The worker did not acknowledge the request.".into());
        };
        return Ok(Err(error));
    }

    let mut notified = false;
    loop {
        if !notified && stop.load(Ordering::Relaxed) {
            deadline = deadline.min(Instant::now() + STOP_GRACE);
            notified = true;
            let reply = control(worker, service::CANCEL, service::CONTROL_LIMIT, deadline)
                .map_err(|error| poll_error(error, notified, deadline))?;
            if reply.as_bytes() != service::ACCEPTED {
                return Err("The worker did not acknowledge the stop request.".into());
            }
        }
        let reply = control(worker, service::POLL, limit, deadline)
            .map_err(|error| poll_error(error, notified, deadline))?;
        if let Some(at) = progress::decode(reply.as_bytes())? {
            report(at);
        } else if reply.as_bytes() != service::WAITING {
            let result = wire::unpack_response(reply.as_bytes())?;
            return if stop.load(Ordering::Relaxed) {
                Ok(Err(stopped()))
            } else {
                Ok(result)
            };
        }
        std::thread::sleep(POLL_INTERVAL.min(deadline.saturating_duration_since(Instant::now())));
    }
}

fn poll_error(error: String, stopping: bool, deadline: Instant) -> String {
    if stopping && Instant::now() >= deadline {
        return "The operation could not stop at a Core checkpoint in time. The worker closed."
            .into();
    }
    error
}

fn control(
    worker: &mut Worker,
    request: &[u8],
    limit: usize,
    deadline: Instant,
) -> Result<Secret, String> {
    let remaining = deadline.saturating_duration_since(Instant::now());
    if remaining.is_zero() {
        return Err("The protected operation passed its deadline.".into());
    }
    worker
        .call_within(request, limit, remaining.min(CONTROL_DEADLINE))
        .map_err(|error| error.to_string())
}

fn stopped() -> String {
    stego_core::StegoError::Stopped.to_string()
}

fn memory_headroom() -> u64 {
    let available = protect::available_memory().unwrap_or(0);
    available.saturating_sub((available / 20).max(128 * MIB))
}

fn frame_limit(budget: u64) -> usize {
    // A frame can coexist with the sender's source and the receiver's ownership copy.
    usize::try_from(budget / 4)
        .unwrap_or(usize::MAX)
        .min(FRAME_MAX)
}

fn worker_options(cap: u16) -> Options {
    let options = Options::new().limit_memory(cap);

    #[cfg(target_os = "linux")]
    let options = options
        .refuse_file_locks()
        .refuse_sendmsg()
        .signals_to_self_only()
        .leave_terminal();

    #[cfg(windows)]
    let options = options.refuse_dynamic_code().microsoft_signed_only();

    options
}

fn required_protections() -> &'static [Protection] {
    use Protection as P;

    #[cfg(target_os = "linux")]
    return &[
        P::NoCoreDumps,
        P::NoMemoryReading,
        P::NoNewSockets,
        P::NoFileChanges,
        P::NoNewPrograms,
        P::FileLocksRefused,
        P::SendmsgRefused,
        P::MemoryLimited,
        P::SignalsToSelfOnly,
        P::NoControllingTerminal,
    ];

    #[cfg(target_os = "macos")]
    return &[
        P::NoCoreDumps,
        P::NoMemoryReading,
        P::NoNewSockets,
        P::NoFileChanges,
        P::NoNewPrograms,
    ];

    #[cfg(windows)]
    return &[
        P::NoMemoryReading,
        P::NoNewSockets,
        P::NoNewPrograms,
        P::LowIntegrity,
        P::DynamicCodeRefused,
        P::MicrosoftSignedOnly,
        P::MemoryLimited,
    ];

    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    &[P::NoMemoryReading, P::NoNewSockets, P::NoFileChanges]
}
