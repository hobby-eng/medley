//! The one place Medley goes online: fetching a file the person asked for with a click, such as
//! the face models, the map's tiles once the person allowed them, and text translated by a
//! service the person chose, on a click (`translate`). Each file comes over HTTPS
//! from an address written in Medley; a file must have the size and SHA-256 written beside it and
//! is written only once it checks, and a part never stays. A tile is a small picture read into
//! memory, at most a set size, which its caller decodes before it keeps it; at most two tiles
//! come at a time in the whole program, over one pool of connections. Nothing goes online while
//! StegoCode is open, and a fetch under way stops when it opens.
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

#[cfg(feature = "ai-chat")]
#[path = "network/claude.rs"]
pub mod claude;
#[cfg(any(feature = "translate", feature = "ai-chat"))]
#[path = "network/json.rs"]
mod json;
#[cfg(feature = "translate")]
#[path = "network/translate.rs"]
pub mod translate;
// The services' JSON is read only by Translate online and the assistant.
#[cfg(not(any(feature = "translate", feature = "ai-chat")))]
use serde_json as _;

/// Set while StegoCode is open.
static HELD: AtomicBool = AtomicBool::new(false);

/// Stops every fetch while StegoCode is open, and lets them run again after.
#[cfg_attr(not(feature = "stegocode"), allow(dead_code))]
pub fn hold(held: bool) {
    HELD.store(held, Ordering::SeqCst);
}

fn held() -> bool {
    HELD.load(Ordering::SeqCst)
}

/// What a fetch is to bring.
#[cfg_attr(
    not(any(
        feature = "faces",
        feature = "ocr",
        feature = "subject",
        feature = "translate"
    )),
    allow(dead_code)
)]
pub struct Wanted<'a> {
    pub address: &'a str,
    pub size: u64,
    pub sha256: &'a str,
}

/// Fetches `wanted` into `into`, replacing what is there only once the new bytes check.
/// `progress` hears the bytes received so far; `stop` set ends the fetch.
#[cfg_attr(
    not(any(
        feature = "faces",
        feature = "ocr",
        feature = "subject",
        feature = "translate"
    )),
    allow(dead_code)
)]
pub fn fetch(
    wanted: &Wanted,
    into: &Path,
    stop: &AtomicBool,
    mut progress: impl FnMut(u64),
) -> Result<(), String> {
    if !wanted.address.starts_with("https://") {
        return Err("Medley fetches only over HTTPS.".into());
    }
    if held() {
        return Err("Nothing is fetched while StegoCode is open.".into());
    }
    let folder = into.parent().ok_or("The file has no folder.")?;
    std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .https_only(true)
        .timeout_connect(Some(Duration::from_secs(20)))
        // A slow line may take long for a large file; a stalled one ends within a minute.
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .timeout_per_read(Some(Duration::from_secs(60)))
        .user_agent("Medley")
        .build()
        .into();
    let response = agent
        .get(wanted.address)
        .call()
        .map_err(|e| format!("Could not fetch the file: {e}"))?;
    let mut body = response.into_body();
    let mut reader = body.with_config().limit(wanted.size + 1).reader();
    // A new file of its own name, so that two windows fetching at once never share one, and a
    // link or a file put at the name is never followed or written.
    let mut nonce = [0_u8; 8];
    getrandom::fill(&mut nonce).map_err(|e| e.to_string())?;
    let part = folder.join(format!(".medley-{:016x}.part", u64::from_le_bytes(nonce)));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600).custom_flags(libc::O_NOFOLLOW);
    }
    let mut file = options.open(&part).map_err(|e| e.to_string())?;
    let written = (|| -> Result<(), String> {
        let mut hash = Sha256::new();
        let mut received = 0_u64;
        let mut buffer = vec![0_u8; 64 * 1024];
        loop {
            if stop.load(Ordering::Relaxed) {
                return Err("The download was stopped.".into());
            }
            if held() {
                return Err("The download stopped because StegoCode opened.".into());
            }
            let n = reader
                .read(&mut buffer)
                .map_err(|e| format!("The download broke off: {e}"))?;
            if n == 0 {
                break;
            }
            received += n as u64;
            if received > wanted.size {
                return Err("The file is larger than expected; nothing was kept.".into());
            }
            hash.update(&buffer[..n]);
            file.write_all(&buffer[..n]).map_err(|e| e.to_string())?;
            progress(received);
        }
        if received != wanted.size {
            return Err("The download ended early; nothing was kept.".into());
        }
        let digest: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
        if digest != wanted.sha256 {
            return Err("The file is not the expected one; nothing was kept.".into());
        }
        file.sync_all().map_err(|e| e.to_string())?;
        std::fs::rename(&part, into).map_err(|e| e.to_string())
    })();
    if written.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    written
}

/// How Medley names itself to a server: its name, version and where it lives, so the server's
/// people can reach the project. Nothing about the person or the computer.
const USER_AGENT: &str = concat!(
    "Medley/",
    env!("CARGO_PKG_VERSION"),
    " (+",
    env!("CARGO_PKG_REPOSITORY"),
    ")"
);

/// The most small fetches under way at once in the whole program: the tile server's rules ask
/// for two at most.
const SMALL_AT_ONCE: usize = 2;
static SMALL_BUSY: std::sync::Mutex<usize> = std::sync::Mutex::new(0);
static SMALL_FREE: std::sync::Condvar = std::sync::Condvar::new();

/// A place among the small fetches under way, given back when it drops.
struct Slot;

impl Slot {
    fn take() -> Self {
        let mut busy = SMALL_BUSY
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        while *busy >= SMALL_AT_ONCE {
            busy = SMALL_FREE
                .wait(busy)
                .unwrap_or_else(std::sync::PoisonError::into_inner);
        }
        *busy += 1;
        Self
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        let mut busy = SMALL_BUSY
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *busy = busy.saturating_sub(1);
        SMALL_FREE.notify_one();
    }
}

/// One pool of connections for every small fetch, so a server is not greeted anew each time.
fn small_agent() -> &'static ureq::Agent {
    static AGENT: std::sync::OnceLock<ureq::Agent> = std::sync::OnceLock::new();
    AGENT.get_or_init(|| {
        ureq::Agent::config_builder()
            .https_only(true)
            .timeout_connect(Some(Duration::from_secs(10)))
            .timeout_recv_response(Some(Duration::from_secs(15)))
            .timeout_per_read(Some(Duration::from_secs(10)))
            .timeout_global(Some(Duration::from_secs(30)))
            .user_agent(USER_AGENT)
            .build()
            .into()
    })
}

/// Fetches a small public picture, such as a map tile, into memory: over HTTPS, at most `limit`
/// bytes, within short deadlines; it stops between reads when StegoCode opens.
pub fn fetch_small(address: &str, limit: u64) -> Result<Vec<u8>, String> {
    if !address.starts_with("https://") {
        return Err("Medley fetches only over HTTPS.".into());
    }
    if held() {
        return Err("Nothing is fetched while StegoCode is open.".into());
    }
    let _slot = Slot::take();
    if held() {
        return Err("Nothing is fetched while StegoCode is open.".into());
    }
    let response = small_agent()
        .get(address)
        .call()
        .map_err(|e| format!("Could not fetch: {e}"))?;
    let mut body = response.into_body();
    let mut reader = body.with_config().limit(limit).reader();
    let mut bytes = Vec::new();
    let mut buffer = [0_u8; 16 * 1024];
    loop {
        if held() {
            return Err("The fetch stopped because StegoCode opened.".into());
        }
        let n = reader
            .read(&mut buffer)
            .map_err(|e| format!("Could not fetch: {e}"))?;
        if n == 0 {
            break;
        }
        bytes.extend_from_slice(&buffer[..n]);
    }
    if held() {
        return Err("Nothing is kept while StegoCode is open.".into());
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_https_addresses_are_fetched_and_none_while_held() {
        let stop = AtomicBool::new(false);
        let into = std::env::temp_dir().join("medley-never-written");
        let plain = Wanted {
            address: "http://example.org/file",
            size: 1,
            sha256: "",
        };
        assert!(fetch(&plain, &into, &stop, |_| {}).is_err_and(|e| e.contains("HTTPS")));
        hold(true);
        let secure = Wanted {
            address: "https://example.org/file",
            ..plain
        };
        let refused = fetch(&secure, &into, &stop, |_| {});
        let small = fetch_small("https://example.org/tile.png", 1024);
        hold(false);
        assert!(small.is_err_and(|e| e.contains("StegoCode")));
        assert!(
            fetch_small("http://example.org/tile.png", 1024).is_err_and(|e| e.contains("HTTPS"))
        );
        assert!(USER_AGENT.starts_with("Medley/") && USER_AGENT.contains("https://"));
        assert!(refused.is_err_and(|e| e.contains("StegoCode")));
        assert!(!into.exists());
    }

    /// Fetches the small face finder into a temporary folder: the only test that goes online.
    #[cfg(feature = "faces")]
    #[test]
    #[ignore = "goes online; start it by hand"]
    fn the_face_finder_arrives_and_checks() -> Result<(), String> {
        let model = &crate::media::faces::MODELS[0];
        let folder = crate::files::scratch_folder("fetch");
        let into = folder.join(model.file);
        let wanted = Wanted {
            address: model.address,
            size: model.size,
            sha256: model.sha256,
        };
        let mut last = 0;
        fetch(&wanted, &into, &AtomicBool::new(false), |n| last = n)?;
        let size = std::fs::metadata(&into).map_err(|e| e.to_string())?.len();
        let wrong = Wanted {
            sha256: "0000000000000000000000000000000000000000000000000000000000000000",
            ..wanted
        };
        let refused = fetch(
            &wrong,
            &folder.join("other.onnx"),
            &AtomicBool::new(false),
            |_| {},
        );
        let left: Vec<_> = std::fs::read_dir(&folder)
            .map_err(|e| e.to_string())?
            .filter_map(Result::ok)
            .map(|e| e.file_name())
            .collect();
        std::fs::remove_dir_all(&folder).map_err(|e| e.to_string())?;
        assert_eq!((size, last), (model.size, model.size));
        assert!(refused.is_err_and(|e| e.contains("not the expected")));
        assert_eq!(left.len(), 1, "no part stays: {left:?}");
        Ok(())
    }
}
