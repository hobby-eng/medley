//! Medley as an MCP server for the person's own assistant: `medley --mcp` speaks the Model Context
//! Protocol over its standard input and output, one JSON-RPC message a line, and offers tools that
//! list the files of a folder Medley opens, read a file's facts, list the albums and add files to
//! one. It never goes online, never changes, replaces or deletes a file, and the assistant's
//! program asks the person before each tool it runs. Built only with the `mcp` option.
use crate::albums::Store;
use crate::assistant;
use serde_json::{Value, json};
use std::io::{BufRead, Read, Write};

/// The argument that starts the server instead of the window.
pub const FLAG: &str = "--mcp";

/// The protocol versions Medley speaks, the newest first.
const VERSIONS: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];

/// The longest message read, so a runaway client cannot fill the memory.
const MOST_MESSAGE: u64 = 1 << 20;

/// Serves the client on standard input and output until it closes them.
pub fn serve() -> Result<(), String> {
    let store = Store::default_location().ok();
    let stdin = std::io::stdin();
    let mut input = stdin.lock();
    let mut output = std::io::stdout().lock();
    loop {
        let mut line = Vec::new();
        let read = (&mut input)
            .take(MOST_MESSAGE)
            .read_until(b'\n', &mut line)
            .map_err(|e| e.to_string())?;
        if read == 0 {
            return Ok(());
        }
        let answer = if line.last() != Some(&b'\n') && read as u64 == MOST_MESSAGE {
            pass_line(&mut input).map_err(|e| e.to_string())?;
            Some(failure(&Value::Null, -32600, "The message is too long."))
        } else if line.iter().all(u8::is_ascii_whitespace) {
            None
        } else {
            match serde_json::from_slice::<Value>(&line) {
                Ok(message) => answer(&message, store.as_ref()),
                Err(_) => Some(failure(&Value::Null, -32700, "The message is not JSON.")),
            }
        };
        if let Some(answer) = answer {
            writeln!(output, "{answer}").map_err(|e| e.to_string())?;
            output.flush().map_err(|e| e.to_string())?;
        }
    }
}

/// Passes over the rest of a line, a buffer at a time, keeping none of it.
fn pass_line(input: &mut impl BufRead) -> std::io::Result<()> {
    loop {
        let buffer = input.fill_buf()?;
        if buffer.is_empty() {
            return Ok(());
        }
        if let Some(end) = buffer.iter().position(|&b| b == b'\n') {
            input.consume(end + 1);
            return Ok(());
        }
        let length = buffer.len();
        input.consume(length);
    }
}

/// The tools as `tools/list` gives them: the assistant's, with MCP's names for their schema and
/// with what each may do said as MCP's hints.
fn tools() -> Value {
    let listed = assistant::tools().as_array().cloned().unwrap_or_default();
    Value::Array(
        listed
            .into_iter()
            .map(|tool| {
                let reads = tool["reads"] == true;
                json!({
                    "name": tool["name"],
                    "title": tool["title"],
                    "description": tool["description"],
                    "inputSchema": tool["schema"],
                    "annotations": if reads {
                        json!({"readOnlyHint": true, "openWorldHint": false})
                    } else {
                        json!({"readOnlyHint": false, "destructiveHint": false, "idempotentHint": true, "openWorldHint": false})
                    },
                })
            })
            .collect(),
    )
}

/// A JSON-RPC error answering the request `id`.
fn failure(id: &Value, code: i64, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

/// The answer to one message; none to a notification.
fn answer(message: &Value, store: Option<&Store>) -> Option<Value> {
    if !message.is_object() {
        return Some(failure(
            &Value::Null,
            -32600,
            "Medley takes one request at a time.",
        ));
    }
    let id = message.get("id")?.clone();
    let Some(method) = message.get("method").and_then(Value::as_str) else {
        return Some(failure(&id, -32600, "The request names no method."));
    };
    let params = message.get("params").cloned().unwrap_or(Value::Null);
    let result = match method {
        "initialize" => {
            let asked = params.get("protocolVersion").and_then(Value::as_str);
            let version = VERSIONS
                .iter()
                .find(|version| Some(**version) == asked)
                .unwrap_or(&VERSIONS[0]);
            json!({
                "protocolVersion": version,
                "capabilities": {"tools": {"listChanged": false}},
                "serverInfo": {"name": "medley", "version": env!("CARGO_PKG_VERSION")},
                "instructions": "Medley lists the photos, books, music and video of a folder, \
                    reads a file's facts (size, date taken, pixel size, place, camera, tags) and \
                    the albums, and adds files to an album as links, which changes only Medley's \
                    album list. Paths are absolute and on this computer. It never goes online \
                    and never changes, replaces or deletes the files themselves."
            })
        }
        "ping" => json!({}),
        "tools/list" => json!({"tools": tools()}),
        "tools/call" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let arguments = params.get("arguments").cloned().unwrap_or(json!({}));
            match assistant::call(name, &arguments, store) {
                Some(Ok(found)) => json!({
                    "content": [{"type": "text", "text": found.to_string()}],
                    "structuredContent": found,
                    "isError": false
                }),
                Some(Err(problem)) => json!({
                    "content": [{"type": "text", "text": problem}],
                    "isError": true
                }),
                None => return Some(failure(&id, -32602, "Medley has no such tool.")),
            }
        }
        _ => return Some(failure(&id, -32601, "Medley does not answer that method.")),
    };
    Some(json!({"jsonrpc": "2.0", "id": id, "result": result}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assistant::{absolute, shown};

    fn request(method: &str, params: Value) -> Value {
        json!({"jsonrpc": "2.0", "id": 7, "method": method, "params": params})
    }

    fn tool(store: Option<&Store>, name: &str, arguments: Value) -> Value {
        let answer = answer(
            &request("tools/call", json!({"name": name, "arguments": arguments})),
            store,
        )
        .unwrap();
        answer["result"].clone()
    }

    #[test]
    fn the_server_greets_lists_its_tools_and_refuses_the_unknown() {
        let hello = answer(
            &request("initialize", json!({"protocolVersion": "2025-03-26"})),
            None,
        )
        .unwrap();
        assert_eq!(hello["result"]["protocolVersion"], "2025-03-26");
        assert_eq!(hello["result"]["serverInfo"]["name"], "medley");
        let newest = answer(
            &request("initialize", json!({"protocolVersion": "1999-01-01"})),
            None,
        )
        .unwrap();
        assert_eq!(newest["result"]["protocolVersion"], VERSIONS[0]);
        assert!(
            answer(
                &json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
                None
            )
            .is_none()
        );
        let listed = answer(&request("tools/list", json!({})), None).unwrap();
        let names: Vec<&str> = listed["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|tool| tool["name"].as_str().unwrap())
            .collect();
        assert_eq!(
            names,
            [
                "list_files",
                "file_details",
                "list_albums",
                "album_files",
                "add_to_album"
            ]
        );
        let unknown = answer(&request("resources/list", json!({})), None).unwrap();
        assert_eq!(unknown["error"]["code"], -32601);
        let no_tool = answer(
            &request("tools/call", json!({"name": "delete_everything"})),
            None,
        )
        .unwrap();
        assert_eq!(no_tool["error"]["code"], -32602);
        let relative = tool(None, "file_details", json!({"path": "photo.jpg"}));
        assert_eq!(relative["isError"], true);
        assert_eq!(
            tool(None, "list_albums", json!({}))["isError"],
            true,
            "no store"
        );
        let batch = answer(&json!([request("ping", json!({}))]), None).unwrap();
        assert_eq!(batch["error"]["code"], -32600);
        assert!(
            absolute("//server/share/photo.jpg").is_err(),
            "another computer"
        );
    }

    #[test]
    fn the_rest_of_a_long_line_is_passed_over() {
        let mut input = std::io::BufReader::with_capacity(4, &b"0123456789\nnext\n"[..]);
        pass_line(&mut input).unwrap();
        let mut next = String::new();
        input.read_line(&mut next).unwrap();
        assert_eq!(next, "next\n");
    }

    #[test]
    fn files_are_listed_described_and_added_to_an_album() {
        let folder = crate::files::scratch_folder("mcp");
        let photo = folder.join("Beach.png");
        image::RgbImage::new(3, 2).save(&photo).unwrap();
        std::fs::write(folder.join("notes.txt"), b"not listed").unwrap();
        std::fs::create_dir(folder.join("2025")).unwrap();
        image::RgbImage::new(1, 1)
            .save(folder.join("2025").join("old.png"))
            .unwrap();
        let top = tool(None, "list_files", json!({"folder": shown(&folder)}));
        let files = top["structuredContent"]["files"]
            .as_array()
            .unwrap()
            .clone();
        assert_eq!(files.len(), 1, "{top}");
        assert_eq!(files[0]["kind"], "photo");
        assert_eq!(
            (files[0]["width"].clone(), files[0]["height"].clone()),
            (json!(3), json!(2))
        );
        let all = tool(
            None,
            "list_files",
            json!({"folder": shown(&folder), "subfolders": true}),
        );
        assert_eq!(
            all["structuredContent"]["files"].as_array().unwrap().len(),
            2
        );
        let named = tool(
            None,
            "list_files",
            json!({"folder": shown(&folder), "subfolders": true, "name_contains": "BEACH"}),
        );
        assert_eq!(
            named["structuredContent"]["files"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        let later = tool(
            None,
            "list_files",
            json!({"folder": shown(&folder), "taken_from": "2999-01-01"}),
        );
        assert!(
            later["structuredContent"]["files"]
                .as_array()
                .unwrap()
                .is_empty()
        );
        let bad_day = tool(
            None,
            "list_files",
            json!({"folder": shown(&folder), "taken_to": "yesterday"}),
        );
        assert_eq!(bad_day["isError"], true);
        let details = tool(None, "file_details", json!({"path": shown(&photo)}));
        assert_eq!(
            details["structuredContent"]["size"],
            json!(std::fs::metadata(&photo).unwrap().len())
        );
        let store = Store::at(folder.join("albums"));
        store
            .create_album("Holiday", "", None, "2026-12-20 00:00")
            .unwrap();
        let added = tool(
            Some(&store),
            "add_to_album",
            json!({"album": "holiday", "paths": [shown(&photo), shown(&folder.join("notes.txt"))]}),
        );
        assert_eq!(added["structuredContent"]["added"], 1, "{added}");
        assert_eq!(
            added["structuredContent"]["passed_over"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        assert_eq!(
            top["structuredContent"]["more"], false,
            "a subfolder not entered is no more"
        );
        let held = tool(Some(&store), "album_files", json!({"album": "Holiday"}));
        assert_eq!(held["structuredContent"]["files"][0]["path"], shown(&photo));
        let albums = tool(Some(&store), "list_albums", json!({}));
        assert_eq!(albums["structuredContent"]["albums"][0]["files"], 1);
        assert_eq!(
            tool(Some(&store), "album_files", json!({"album": "None"}))["isError"],
            true
        );
        std::fs::remove_dir_all(folder).unwrap();
    }
}
