//! A request to a service online that speaks JSON, with the person's own key in a header: sent
//! on a thread of its own, so that StegoCode opening or Stop ends the wait for its answer; no
//! redirect is followed, and an answer is read up to a limit. Translate online and the assistant
//! send through it.
use serde_json::Value;
use std::time::Duration;

/// Where a request goes, its headers and its body.
pub struct Request {
    pub address: String,
    pub headers: Vec<(&'static str, String)>,
    pub body: Value,
}

/// How long an answer may take: a translation comes quickly, a model's answer may think first.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Wait {
    Short,
    Long,
}

/// The most bytes an answer may hold.
const ANSWER_LIMIT: u64 = 8 * 1024 * 1024;

/// A value for a header as the settings keep it: letters, digits and marks, as keys and regions
/// are given, never anything that could end the header.
pub fn header_value(value: &str, what: &str) -> Result<String, String> {
    let value = value.trim();
    if value.is_empty() || value.len() > 512 || !value.chars().all(|c| c.is_ascii_graphic()) {
        return Err(format!(
            "The {what} kept is not one a service takes; enter it again in Settings."
        ));
    }
    Ok(value.to_owned())
}

/// The connections for HTTPS, or for HTTP to this computer (`local`, never through a proxy),
/// for answers that come quickly or that may take minutes.
fn agent(local: bool, wait: Wait) -> &'static ureq::Agent {
    static AGENTS: [std::sync::OnceLock<ureq::Agent>; 4] =
        [const { std::sync::OnceLock::new() }; 4];
    let at = usize::from(local) * 2 + usize::from(wait == Wait::Long);
    AGENTS[at].get_or_init(|| {
        let config = ureq::Agent::config_builder()
            // The address is checked by its caller: HTTPS, or HTTP to this computer.
            .https_only(false)
            .max_redirects(0)
            // A refusal's own words are read, to say why.
            .http_status_as_error(false)
            .timeout_connect(Some(Duration::from_secs(10)))
            .timeout_global(Some(match wait {
                Wait::Short => Duration::from_secs(60),
                Wait::Long => Duration::from_secs(600),
            }))
            .user_agent(super::USER_AGENT);
        let config = if local { config.proxy(None) } else { config };
        config.build().into()
    })
}

/// Sends `request` to the service `name` and reads its answer as JSON. A status other than
/// success goes to `refusal` with the answer, when it is JSON, to say what it means. StegoCode
/// opening or `stop` ends the wait; `what` names the work stopped.
pub fn post(
    request: &Request,
    name: &str,
    what: &str,
    refusal: &dyn Fn(u16, Option<&Value>) -> String,
    stop: &dyn Fn() -> bool,
    wait: Wait,
) -> Result<Value, String> {
    // Nothing leaves once StegoCode opened or the work was stopped.
    if super::held() {
        return Err(format!("The {what} stopped because StegoCode opened."));
    }
    if stop() {
        return Err(format!("The {what} was stopped."));
    }
    let local = request.address.starts_with("http://");
    let mut call = agent(local, wait).post(&request.address);
    for (header, value) in &request.headers {
        call = call.header(*header, value);
    }
    let body = serde_json::to_vec(&request.body).map_err(|e| e.to_string())?;
    let (said, heard) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("viewer-online".into())
        .spawn(move || {
            let read = call.send(&body[..]).and_then(|response| {
                let status = response.status().as_u16();
                let bytes = response
                    .into_body()
                    .with_config()
                    .limit(ANSWER_LIMIT)
                    .read_to_vec()?;
                Ok((status, bytes))
            });
            let _ = said.send(read);
        })
        .map_err(|e| format!("Could not reach {name}: {e}"))?;
    let read = loop {
        match heard.recv_timeout(Duration::from_millis(100)) {
            Ok(read) => break read,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) if super::held() => {
                return Err(format!("The {what} stopped because StegoCode opened."));
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) if stop() => {
                return Err(format!("The {what} was stopped."));
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                return Err(format!("Could not reach {name}."));
            }
        }
    };
    let (status, bytes) = read.map_err(|error| format!("Could not reach {name}: {error}"))?;
    let answer = serde_json::from_slice::<Value>(&bytes);
    if !(200..300).contains(&status) {
        return Err(refusal(status, answer.as_ref().ok()));
    }
    answer.map_err(|_| format!("{name}'s answer could not be read."))
}
