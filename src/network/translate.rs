//! Translation by a service online with the person's own key, as Settings chose it: DeepL,
//! Google Cloud Translation or Microsoft Translator, or LibreTranslate at an address the person
//! gives. Only on a click, and only the text Translate holds goes, as its paragraphs, in as few
//! requests as the service takes; the key goes in a header, never in an address. Nothing is sent
//! while StegoCode is open: a request under way when it opens ends, and the translation stops
//! before the next; Stop, too, ends a translation between requests.
use serde_json::{Value, json};
use std::time::Duration;

/// A translation service online.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Service {
    DeepL,
    Google,
    Microsoft,
    Libre,
}

/// Every service, in the order Settings offers them.
pub const SERVICES: [Service; 4] = [
    Service::DeepL,
    Service::Google,
    Service::Microsoft,
    Service::Libre,
];

/// The most characters one translation sends, about forty pages.
pub const MOST_CHARACTERS: usize = 100_000;
/// The most bytes an answer may hold.
const ANSWER_LIMIT: u64 = 8 * 1024 * 1024;

impl Service {
    /// The name Settings keeps.
    pub fn id(self) -> &'static str {
        match self {
            Self::DeepL => "deepl",
            Self::Google => "google",
            Self::Microsoft => "microsoft",
            Self::Libre => "libretranslate",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        SERVICES.into_iter().find(|service| service.id() == id)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::DeepL => "DeepL",
            Self::Google => "Google Cloud Translation",
            Self::Microsoft => "Microsoft Translator",
            Self::Libre => "LibreTranslate",
        }
    }

    /// What becomes of the text sent, as the service's terms say, shown in Settings before it is
    /// used.
    pub fn terms(self) -> &'static str {
        match self {
            Self::DeepL => {
                "Translate online sends the text to DeepL in Germany. With a free key (one ending \
                 in :fx) DeepL's terms let it keep the text and use it to improve its service; \
                 with a Pro key it keeps the text only while it translates. A key comes from your \
                 DeepL account."
            }
            Self::Google => {
                "Translate online sends the text to Google Cloud Translation. Google's terms say it \
                 does not use the text to train its models; translation is billed to your Google \
                 Cloud project, whose API key goes here."
            }
            Self::Microsoft => {
                "Translate online sends the text to Microsoft Translator (Azure). Microsoft's \
                 terms say it does not keep the text; 2 million characters a month are free, more \
                 are billed to your Azure account. A resource's key goes here, and its region, \
                 such as westeurope, unless the resource is global."
            }
            Self::Libre => {
                "Translate online sends the text to the LibreTranslate server at the address \
                 given; what it keeps depends on who runs it. A server of your own may need no \
                 key; one on this computer may be reached over http://localhost."
            }
        }
    }

    /// The service needs a key; LibreTranslate may not.
    pub fn needs_key(self) -> bool {
        self != Self::Libre
    }

    /// The most paragraphs and characters one request carries.
    fn most(self) -> (usize, usize) {
        match self {
            Self::DeepL => (50, 25_000),
            Self::Google => (128, 5_000),
            Self::Microsoft => (1_000, 25_000),
            Self::Libre => (50, 2_000),
        }
    }

    /// The service's code for a language of Translate's (`en` … `zh-Hans`); DeepL names the
    /// language translated into apart.
    fn code(self, language: &str, into: bool) -> String {
        let chinese = language.starts_with("zh");
        match self {
            Self::DeepL if chinese => if into { "ZH-HANS" } else { "ZH" }.into(),
            Self::DeepL if into && language == "en" => "EN-GB".into(),
            Self::DeepL => language.to_ascii_uppercase(),
            Self::Google if chinese => "zh-CN".into(),
            Self::Microsoft if chinese => "zh-Hans".into(),
            Self::Libre if chinese => "zh".into(),
            Self::Google | Self::Microsoft | Self::Libre => language.into(),
        }
    }
}

/// The service chosen in Settings with what it needs besides a key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub service: Service,
    /// LibreTranslate's address.
    pub address: String,
    /// The region of a Microsoft resource that is not global.
    pub region: String,
}

/// One request to a service: where it goes, its headers and its JSON.
/// No `Debug`: its headers hold the key.
struct Request {
    address: String,
    headers: Vec<(&'static str, String)>,
    body: Value,
}

/// LibreTranslate's address for a translation: HTTPS, or HTTP to this computer only.
fn libre_address(given: &str) -> Result<String, String> {
    let given = given.trim().trim_end_matches('/');
    // An address given with its endpoint, or its scheme in capitals, is the same server.
    let given = given.strip_suffix("/translate").unwrap_or(given);
    let scheme = given.find("://").map_or(0, |at| at + 3);
    let given = &format!(
        "{}{}",
        given[..scheme].to_ascii_lowercase(),
        &given[scheme..]
    );
    let refused = || {
        format!(
            "LibreTranslate's address must start with https://, or with http://localhost for a \
             server on this computer: {given}"
        )
    };
    let (secure, rest) = if let Some(rest) = given.strip_prefix("https://") {
        (true, rest)
    } else if let Some(rest) = given.strip_prefix("http://") {
        (false, rest)
    } else {
        return Err(refused());
    };
    let host = rest.split('/').next().unwrap_or_default();
    let name = if host.starts_with('[') {
        host.split_once(']')
            .map_or(host, |(name, _)| name)
            .trim_start_matches('[')
    } else {
        host.split(':').next().unwrap_or_default()
    };
    let written = |c: char| c.is_ascii_graphic() && !matches!(c, '@' | '?' | '#' | '\\');
    if name.is_empty() || !rest.chars().all(written) {
        return Err(refused());
    }
    if !secure && !matches!(name, "localhost" | "127.0.0.1" | "::1") {
        return Err(refused());
    }
    Ok(format!("{given}/translate"))
}

/// A key or region as a header carries it: letters, digits and the marks keys hold.
fn header_value(value: &str, what: &str) -> Result<String, String> {
    let value = value.trim();
    if value.is_empty() || value.len() > 512 || !value.chars().all(|c| c.is_ascii_graphic()) {
        return Err(format!(
            "The {what} kept is not one a service takes; enter it again in Settings."
        ));
    }
    Ok(value.to_owned())
}

/// The request that translates `texts` from one of Translate's languages to another.
fn request(
    choice: &Choice,
    key: Option<&str>,
    texts: &[String],
    from: &str,
    to: &str,
) -> Result<Request, String> {
    let service = choice.service;
    let key = match key {
        Some(key) => Some(header_value(key, "key")?),
        None if service.needs_key() => {
            return Err(format!(
                "{} needs a key: enter it in Settings.",
                service.name()
            ));
        }
        None => None,
    };
    let (source, target) = (service.code(from, false), service.code(to, true));
    let json = || "application/json".to_owned();
    Ok(match service {
        Service::DeepL => {
            let key = key.unwrap_or_default();
            let host = if key.ends_with(":fx") {
                "api-free.deepl.com"
            } else {
                "api.deepl.com"
            };
            Request {
                address: format!("https://{host}/v2/translate"),
                headers: vec![
                    ("Authorization", format!("DeepL-Auth-Key {key}")),
                    ("Content-Type", json()),
                ],
                body: json!({ "text": texts, "source_lang": source, "target_lang": target }),
            }
        }
        Service::Google => Request {
            address: "https://translation.googleapis.com/language/translate/v2".into(),
            headers: vec![
                ("X-Goog-Api-Key", key.unwrap_or_default()),
                ("Content-Type", json()),
            ],
            body: json!({ "q": texts, "source": source, "target": target, "format": "text" }),
        },
        Service::Microsoft => {
            let mut headers = vec![
                ("Ocp-Apim-Subscription-Key", key.unwrap_or_default()),
                ("Content-Type", json()),
            ];
            if !choice.region.trim().is_empty() {
                headers.push((
                    "Ocp-Apim-Subscription-Region",
                    header_value(&choice.region, "region")?,
                ));
            }
            let body: Vec<Value> = texts.iter().map(|text| json!({ "Text": text })).collect();
            Request {
                address: format!(
                    "https://api.cognitive.microsofttranslator.com/translate?api-version=3.0\
                     &from={source}&to={target}"
                ),
                headers,
                body: Value::Array(body),
            }
        }
        Service::Libre => {
            let mut body =
                json!({ "q": texts, "source": source, "target": target, "format": "text" });
            if let Some(key) = key {
                body["api_key"] = Value::String(key);
            }
            Request {
                address: libre_address(&choice.address)?,
                headers: vec![("Content-Type", json())],
                body,
            }
        }
    })
}

/// The translations a service's answer holds, one for each text sent.
fn answer(service: Service, body: &Value, count: usize) -> Result<Vec<String>, String> {
    let text = |value: &Value| value.as_str().map(str::to_owned);
    let texts: Option<Vec<String>> = match service {
        Service::DeepL => body["translations"]
            .as_array()
            .map(|all| all.iter().filter_map(|one| text(&one["text"])).collect()),
        Service::Google => body["data"]["translations"].as_array().map(|all| {
            all.iter()
                .filter_map(|one| text(&one["translatedText"]))
                .collect()
        }),
        Service::Microsoft => body.as_array().map(|all| {
            all.iter()
                .filter_map(|one| text(&one["translations"][0]["text"]))
                .collect()
        }),
        Service::Libre => match &body["translatedText"] {
            Value::Array(all) => Some(all.iter().filter_map(text).collect()),
            Value::String(one) => Some(vec![one.clone()]),
            _ => None,
        },
    };
    match texts {
        Some(texts) if texts.len() == count => Ok(texts),
        _ => Err(format!(
            "{}'s answer did not hold the translation.",
            service.name()
        )),
    }
}

/// A paragraph cut into pieces of at most `most` characters, after a sentence's end where one
/// is near, else after a space, else anywhere.
fn pieces(paragraph: &str, most: usize) -> Vec<String> {
    let mut pieces = Vec::new();
    let mut rest = paragraph.trim();
    while rest.chars().count() > most {
        let cut = rest
            .char_indices()
            .nth(most)
            .map_or(rest.len(), |(at, _)| at);
        let head = &rest[..cut];
        let after = |marks: &[char]| {
            head.rfind(marks)
                .map(|at| at + head[at..].chars().next().map_or(1, char::len_utf8))
        };
        let end = after(&['.', '!', '?', '。', '！', '？'])
            .filter(|&at| at > cut / 2)
            .or_else(|| after(&[' ']).filter(|&at| at > cut / 2))
            .unwrap_or(cut);
        pieces.push(rest[..end].trim().to_owned());
        rest = rest[end..].trim_start();
    }
    if !rest.is_empty() {
        pieces.push(rest.to_owned());
    }
    pieces
}

/// The texts sent, grouped into requests of at most `most` texts and characters each.
fn batches(
    texts: &[String],
    (most_texts, most_characters): (usize, usize),
) -> Vec<std::ops::Range<usize>> {
    let mut batches = Vec::new();
    let (mut start, mut characters) = (0, 0);
    for (at, text) in texts.iter().enumerate() {
        let length = text.chars().count();
        if at > start && (at - start == most_texts || characters + length > most_characters) {
            batches.push(start..at);
            (start, characters) = (at, 0);
        }
        characters += length;
    }
    if start < texts.len() {
        batches.push(start..texts.len());
    }
    batches
}

/// One pool of connections for the services. A request follows no redirection, so that the
/// text and key never go anywhere but the address written here or given in Settings.
/// A server on this computer is reached without the system's proxy, so that plain HTTP never
/// leaves it.
fn agent(local: bool) -> &'static ureq::Agent {
    static AGENTS: [std::sync::OnceLock<ureq::Agent>; 2] =
        [std::sync::OnceLock::new(), std::sync::OnceLock::new()];
    AGENTS[usize::from(local)].get_or_init(|| {
        let config = ureq::Agent::config_builder()
            // The address is checked above: HTTPS, or HTTP to this computer.
            .https_only(false)
            .max_redirects(0)
            .timeout_connect(Some(Duration::from_secs(10)))
            .timeout_global(Some(Duration::from_secs(60)))
            .user_agent(super::USER_AGENT);
        let config = if local { config.proxy(None) } else { config };
        config.build().into()
    })
}

/// What a service's refusal means to the person.
fn refusal(service: Service, status: u16) -> String {
    let name = service.name();
    match status {
        // Google answers an unknown key with 400 too.
        400 if service == Service::Google => format!(
            "{name} did not take the request ({status}): check the key in Settings; it may also \
             not translate these languages."
        ),
        400 => format!(
            "{name} did not take the request ({status}): it may not translate these languages."
        ),
        401 | 403 => format!("{name} refused the key ({status}); check it in Settings."),
        404 => format!("{name} was not found at the address given ({status})."),
        413 | 414 => format!("The text is too long for {name} ({status})."),
        429 => format!("{name} has had too many requests ({status}); try again in a while."),
        456 => format!("The key's quota at {name} is used up ({status})."),
        500..=599 => format!("{name} failed ({status}); try again later."),
        _ => format!("{name} answered {status}."),
    }
}

/// Sends one request and reads its answer; StegoCode opening or `stop` ends the wait.
fn send(service: Service, request: &Request, stop: &dyn Fn() -> bool) -> Result<Value, String> {
    let local = request.address.starts_with("http://");
    let mut call = agent(local).post(&request.address);
    for (name, value) in &request.headers {
        call = call.header(*name, value);
    }
    let body = serde_json::to_vec(&request.body).map_err(|e| e.to_string())?;
    // Sent on a thread of its own, so that StegoCode opening ends the wait for its answer.
    let (said, heard) = std::sync::mpsc::channel();
    let name = service.name();
    std::thread::Builder::new()
        .name("viewer-translate-online".into())
        .spawn(move || {
            let _ = said.send(call.send(&body[..]));
        })
        .map_err(|e| format!("Could not reach {name}: {e}"))?;
    let sent = loop {
        match heard.recv_timeout(Duration::from_millis(100)) {
            Ok(sent) => break sent,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) if super::held() => {
                return Err("The translation stopped because StegoCode opened.".into());
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) if stop() => {
                return Err("The translation was stopped.".into());
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                return Err(format!("Could not reach {name}."));
            }
        }
    };
    let response = sent.map_err(|error| match error {
        ureq::Error::StatusCode(status) => refusal(service, status),
        error => format!("Could not reach {}: {error}", service.name()),
    })?;
    let bytes = response
        .into_body()
        .with_config()
        .limit(ANSWER_LIMIT)
        .read_to_vec()
        .map_err(|e| format!("{}'s answer could not be read: {e}", service.name()))?;
    serde_json::from_slice(&bytes)
        .map_err(|_| format!("{}'s answer could not be read.", service.name()))
}

/// Translates `text` paragraph by paragraph, as Translate on this computer does: blank lines
/// part the paragraphs, which come back parted by blank lines. `stop` answering true ends it
/// between requests.
pub fn translate(
    choice: &Choice,
    key: Option<&str>,
    text: &str,
    from: &str,
    to: &str,
    stop: &dyn Fn() -> bool,
) -> Result<String, String> {
    let service = choice.service;
    let paragraphs = crate::media::translate::paragraphs(text);
    if paragraphs.iter().map(|p| p.chars().count()).sum::<usize>() > MOST_CHARACTERS {
        return Err(format!(
            "Translate online sends at most {} characters at once; translate the text in parts.",
            crate::files::grouped(MOST_CHARACTERS as u64, ',')
        ));
    }
    // Each paragraph in pieces a request takes, and which paragraph each piece is of.
    let (_, most_characters) = service.most();
    let mut texts = Vec::new();
    let mut of = Vec::new();
    for (at, paragraph) in paragraphs.iter().enumerate() {
        for piece in pieces(paragraph, most_characters) {
            texts.push(piece);
            of.push(at);
        }
    }
    let mut translated = Vec::with_capacity(texts.len());
    for batch in batches(&texts, service.most()) {
        if stop() {
            return Err("The translation was stopped.".into());
        }
        if super::held() {
            return Err("Nothing goes online while StegoCode is open.".into());
        }
        let request = request(choice, key, &texts[batch.clone()], from, to)?;
        let body = send(service, &request, stop)?;
        translated.extend(answer(service, &body, batch.len())?);
    }
    // Pieces of one paragraph join as they were cut: Chinese without a space.
    let joint = if to.starts_with("zh") { "" } else { " " };
    let mut out = vec![String::new(); paragraphs.len()];
    for (piece, at) in translated.into_iter().zip(of) {
        if !out[at].is_empty() {
            out[at].push_str(joint);
        }
        out[at].push_str(piece.trim());
    }
    Ok(out.join("\n\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn choice(service: Service) -> Choice {
        Choice {
            service,
            address: "https://translate.example.org/".into(),
            region: "westeurope".into(),
        }
    }

    #[test]
    fn each_service_is_asked_in_its_own_way() -> Result<(), String> {
        let texts = ["One.".to_owned(), "Two.".to_owned()];
        let deepl = request(&choice(Service::DeepL), Some("k:fx"), &texts, "ru", "en")?;
        assert_eq!(deepl.address, "https://api-free.deepl.com/v2/translate");
        assert_eq!(
            deepl.headers[0],
            ("Authorization", "DeepL-Auth-Key k:fx".into())
        );
        assert_eq!(
            deepl.body,
            json!({ "text": ["One.", "Two."], "source_lang": "RU", "target_lang": "EN-GB" })
        );
        let pro = request(&choice(Service::DeepL), Some("k"), &texts, "en", "zh-Hans")?;
        assert_eq!(pro.address, "https://api.deepl.com/v2/translate");
        assert_eq!(pro.body["target_lang"], "ZH-HANS");
        let google = request(&choice(Service::Google), Some("g"), &texts, "en", "zh-Hans")?;
        assert!(!google.address.contains("key"), "the key goes in a header");
        assert_eq!(google.headers[0], ("X-Goog-Api-Key", "g".into()));
        assert_eq!(google.body["target"], "zh-CN");
        let microsoft = request(&choice(Service::Microsoft), Some("m"), &texts, "de", "fr")?;
        assert!(microsoft.address.ends_with("api-version=3.0&from=de&to=fr"));
        assert!(
            microsoft
                .headers
                .contains(&("Ocp-Apim-Subscription-Region", "westeurope".into()))
        );
        assert_eq!(
            microsoft.body,
            json!([{ "Text": "One." }, { "Text": "Two." }])
        );
        let libre = request(&choice(Service::Libre), None, &texts, "it", "es")?;
        assert_eq!(libre.address, "https://translate.example.org/translate");
        assert_eq!(libre.body["api_key"], Value::Null, "no key, none sent");
        let keyed = request(&choice(Service::Libre), Some("l"), &texts, "it", "es")?;
        assert_eq!(keyed.body["api_key"], "l");
        assert!(request(&choice(Service::DeepL), None, &texts, "en", "de").is_err());
        assert!(request(&choice(Service::DeepL), Some("a\nb"), &texts, "en", "de").is_err());
        Ok(())
    }

    #[test]
    fn answers_give_one_translation_a_text() {
        let two = 2;
        assert_eq!(
            answer(
                Service::DeepL,
                &json!({ "translations": [{ "text": "Eins." }, { "text": "Zwei." }] }),
                two
            ),
            Ok(vec!["Eins.".into(), "Zwei.".into()])
        );
        assert_eq!(
            answer(
                Service::Google,
                &json!({ "data": { "translations": [{ "translatedText": "a" }, { "translatedText": "b" }] } }),
                two
            ),
            Ok(vec!["a".into(), "b".into()])
        );
        assert_eq!(
            answer(
                Service::Microsoft,
                &json!([{ "translations": [{ "text": "a", "to": "fr" }] }, { "translations": [{ "text": "b", "to": "fr" }] }]),
                two
            ),
            Ok(vec!["a".into(), "b".into()])
        );
        assert_eq!(
            answer(
                Service::Libre,
                &json!({ "translatedText": ["a", "b"] }),
                two
            ),
            Ok(vec!["a".into(), "b".into()])
        );
        assert!(
            answer(Service::Libre, &json!({ "translatedText": ["a"] }), two).is_err(),
            "one short"
        );
        assert!(answer(Service::DeepL, &json!({ "message": "no" }), two).is_err());
    }

    #[test]
    fn only_a_secure_address_or_this_computer_is_taken() {
        assert_eq!(
            libre_address("https://lt.example.org/"),
            Ok("https://lt.example.org/translate".into())
        );
        assert_eq!(
            libre_address("http://localhost:5000"),
            Ok("http://localhost:5000/translate".into())
        );
        assert!(libre_address("http://[::1]:5000").is_ok());
        assert_eq!(
            libre_address("HTTPS://lt.example.org/translate"),
            Ok("https://lt.example.org/translate".into()),
            "the endpoint and a scheme in capitals are the same server"
        );
        assert!(
            libre_address("http://lt.example.org").is_err(),
            "plain HTTP elsewhere"
        );
        assert!(libre_address("http://localhost.example.org").is_err());
        assert!(libre_address("https://user@lt.example.org").is_err());
        assert!(libre_address("ftp://lt.example.org").is_err());
        assert!(libre_address("https://").is_err());
    }

    #[test]
    fn long_text_goes_in_pieces_and_batches() {
        let long = "One two three. Four five six. Seven eight nine.";
        let cut = pieces(long, 20);
        assert!(
            cut.iter().all(|piece| piece.chars().count() <= 20),
            "{cut:?}"
        );
        assert_eq!(cut.join(" "), long);
        assert_eq!(pieces("Короткий.", 20), ["Короткий."]);
        let unbroken = "x".repeat(25);
        assert_eq!(pieces(&unbroken, 10).concat(), unbroken);
        let texts: Vec<String> = ["aaaa", "bbbb", "cccc", "dd"].map(String::from).into();
        assert_eq!(batches(&texts, (2, 100)), [0..2, 2..4]);
        assert_eq!(batches(&texts, (10, 8)), [0..2, 2..4]);
        assert_eq!(batches(&texts, (10, 3)), [0..1, 1..2, 2..3, 3..4]);
        assert!(batches(&[], (10, 10)).is_empty());
    }

    #[test]
    fn services_keep_their_names() {
        for service in SERVICES {
            assert_eq!(Service::from_id(service.id()), Some(service));
        }
        assert_eq!(Service::from_id(""), None);
    }
}
