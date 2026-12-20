//! The assistant's model online: Claude, through Anthropic's Messages API, with the person's own
//! key, kept in the system keyring; Medley holds no key of its own. A request goes only when the
//! person sends a message, and holds the conversation so far, what the assistant's tools found
//! and the folder and file open; never a photo itself. The model's answer is kept whole, its
//! thinking blocks among it, as the API asks them back unchanged.
use super::json::{Request, Wait, header_value, post};
use serde_json::{Value, json};

/// The model asked when Settings names none.
pub const MODEL: &str = "claude-opus-5-5";

/// Where the requests go.
const ADDRESS: &str = "https://api.anthropic.com/v1/messages";

/// What becomes of what is sent, shown in Settings and the assistant before it is used.
pub const TERMS: &str = "The assistant sends your messages, the open folder's and the chosen \
    file's paths, and what its tools read (file names, dates, sizes, places, tags and albums) to \
    Anthropic, under Anthropic's commercial terms and privacy policy, with your own key from the \
    Anthropic Console (console.anthropic.com), billed to your account. Photos themselves are not \
    sent. Each change it proposes waits for your Allow.";

/// The longest answer asked for, in tokens.
const MOST_TOKENS: u32 = 16_000;

/// A model's name as Settings keeps it: letters, digits and marks.
pub fn model_name(given: &str) -> String {
    let given: String = given
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_' | ':' | '@'))
        .take(100)
        .collect();
    if given.is_empty() {
        MODEL.to_owned()
    } else {
        given
    }
}

/// What a refusal means to the person, with the service's own words where it gave them.
fn refusal(status: u16, answer: Option<&Value>) -> String {
    let said = answer
        .and_then(|answer| answer["error"]["message"].as_str())
        .map(|message| {
            format!(
                " Anthropic said: {}",
                message.chars().take(300).collect::<String>()
            )
        })
        .unwrap_or_default();
    let meaning = match status {
        400 => "Anthropic did not take the request",
        401 => "Anthropic refused the key; check it in Tools → Settings…",
        402 => "The Anthropic account needs credit or billing set up",
        403 => "The key may not use this model or feature",
        404 => "Anthropic has no such model; check its name in Tools → Settings…",
        413 => "The conversation is too long; start a new one",
        429 => "Anthropic has had too many requests from this key; try again in a while",
        529 => "Anthropic is overloaded; try again in a while",
        500..=599 => "Anthropic failed; try again later",
        _ => "Anthropic answered with an error",
    };
    format!("{meaning} ({status}).{said}")
}

/// The models that take a fallback when they decline, chosen by the service.
const FALL_BACK: [&str; 5] = [
    "claude-fable-5-2",
    "claude-fable-5-1",
    "claude-opus-5-5",
    "claude-opus-5",
    "claude-sonnet-5-5",
];

/// Whether the model takes `effort`: those since Claude Opus 4.6 and Sonnet 4.6; an older one
/// named in Settings is asked without it.
fn takes_effort(model: &str) -> bool {
    [
        "claude-fable",
        "claude-mythos",
        "claude-opus-5",
        "claude-sonnet-5",
        "claude-haiku-5",
    ]
    .iter()
    .any(|family| model.starts_with(family))
        || [
            "claude-opus-4-6",
            "claude-opus-4-7",
            "claude-opus-4-8",
            "claude-sonnet-4-6",
        ]
        .contains(&model)
}

/// The request that asks the model for its next turn.
fn request(
    key: &str,
    model: &str,
    system: &str,
    tools: &Value,
    messages: &[Value],
) -> Result<Request, String> {
    let key = header_value(key, "key")?;
    let model = model_name(model);
    let mut headers = vec![
        ("x-api-key", key),
        ("anthropic-version", "2026-10-21".into()),
        ("content-type", "application/json".into()),
    ];
    let mut body = json!({
        "model": model,
        "max_tokens": MOST_TOKENS,
        "system": system,
        "tools": tools,
        "messages": messages,
        // The conversation so far is the same each turn: cached, it costs less.
        "cache_control": {"type": "ephemeral"},
    });
    if takes_effort(&model) {
        body["output_config"] = json!({"effort": "medium"});
    }
    // A refusal by one model is answered by another the service chooses, where it can be.
    if FALL_BACK.contains(&model.as_str()) {
        headers.push(("anthropic-beta", "server-side-fallback-2026-07-01".into()));
        body["fallbacks"] = json!("default");
    }
    Ok(Request {
        address: ADDRESS.into(),
        headers,
        body,
    })
}

/// The model's turn: its content blocks, kept whole for the next request, and why it stopped.
pub struct Turn {
    pub content: Value,
    pub stop: String,
}

impl Turn {
    /// The text it said, its text blocks joined.
    pub fn text(&self) -> String {
        self.content
            .as_array()
            .into_iter()
            .flatten()
            .filter(|block| block["type"] == "text")
            .filter_map(|block| block["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n\n")
    }

    /// The tools it asks for: each call's id, the tool's name and what it gives the tool.
    pub fn calls(&self) -> Vec<(String, String, Value)> {
        self.content
            .as_array()
            .into_iter()
            .flatten()
            .filter(|block| block["type"] == "tool_use")
            .map(|block| {
                (
                    block["id"].as_str().unwrap_or_default().to_owned(),
                    block["name"].as_str().unwrap_or_default().to_owned(),
                    block["input"].clone(),
                )
            })
            .collect()
    }
}

/// Asks the model for its next turn; StegoCode opening or `stop` ends the wait.
pub fn ask(
    key: &str,
    model: &str,
    system: &str,
    tools: &Value,
    messages: &[Value],
    stop: &dyn Fn() -> bool,
) -> Result<Turn, String> {
    let request = request(key, model, system, tools, messages)?;
    let answer = post(
        &request,
        "Anthropic",
        "conversation",
        &refusal,
        stop,
        Wait::Long,
    )?;
    let content = answer["content"].clone();
    if !content.is_array() {
        return Err("Anthropic's answer could not be read.".into());
    }
    Ok(Turn {
        content,
        stop: answer["stop_reason"]
            .as_str()
            .unwrap_or_default()
            .to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_carries_the_key_in_a_header_and_the_model_asked() {
        let tools = json!([]);
        let messages = [json!({"role": "user", "content": "Hello"})];
        let sent = request(" sk-ant-1 ", "", "Be brief.", &tools, &messages).unwrap();
        assert_eq!(sent.address, ADDRESS);
        assert!(sent.headers.contains(&("x-api-key", "sk-ant-1".into())));
        assert!(!sent.address.contains("sk-ant"), "never in the address");
        assert_eq!(sent.body["model"], MODEL);
        assert_eq!(sent.body["messages"][0]["content"], "Hello");
        assert_eq!(sent.body["fallbacks"], "default");
        assert!(
            request("a b", "", "", &tools, &messages).is_err(),
            "a key with a space"
        );
        let older = request("k", "claude-haiku-4-5", "", &tools, &messages).unwrap();
        assert!(older.body.get("fallbacks").is_none() && older.body.get("output_config").is_none());
        assert!(
            !older
                .headers
                .iter()
                .any(|(name, _)| *name == "anthropic-beta")
        );
        assert_eq!(model_name(" claude-sonnet-5-5\n"), "claude-sonnet-5-5");
        assert_eq!(model_name("a b/c"), "abc");
    }

    #[test]
    fn a_turn_gives_its_text_and_its_calls() {
        let turn = Turn {
            content: json!([
                {"type": "thinking", "thinking": ""},
                {"type": "text", "text": "Let me look."},
                {"type": "tool_use", "id": "toolu_1", "name": "list_albums", "input": {}},
            ]),
            stop: "tool_use".into(),
        };
        assert_eq!(turn.text(), "Let me look.");
        assert_eq!(
            turn.calls(),
            [("toolu_1".to_owned(), "list_albums".to_owned(), json!({}))]
        );
        let said = refusal(404, Some(&json!({"error": {"message": "model: nope"}})));
        assert!(
            said.contains("no such model") && said.contains("model: nope"),
            "{said}"
        );
    }
}
