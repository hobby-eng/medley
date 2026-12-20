//! Medley as an MCP server for the person's own assistant: `medley --mcp` speaks the Model Context
//! Protocol over its standard input and output, one JSON-RPC message a line, and offers tools that
//! list the files of a folder Medley opens, read a file's facts, list the albums and add files to
//! one. It never goes online, never changes, replaces or deletes a file, and the assistant's
//! program asks the person before each tool it runs. Built only with the `mcp` option.
use crate::albums::{Id, Link, Store};
use crate::files::{self, FileKind};
use serde_json::{Value, json};
use std::io::{BufRead, Read, Write};
use std::path::{Path, PathBuf};

/// The argument that starts the server instead of the window.
pub const FLAG: &str = "--mcp";

/// The protocol versions Medley speaks, the newest first.
const VERSIONS: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];

/// The longest message read, so a runaway client cannot fill the memory.
const MOST_MESSAGE: u64 = 1 << 20;

/// The files one listing gives at most, and when none is asked for.
const MOST_FILES: usize = 5000;
const USUAL_FILES: usize = 100;

/// How long one listing reads at most.
const BUDGET: std::time::Duration = std::time::Duration::from_secs(20);

/// How deep and how wide a listing with subfolders reads.
const REACH: files::walk::Reach = files::walk::Reach {
    deepest: 16,
    folders: 10_000,
    mounted: false,
};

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
            // A file that makes a reader fail stops that tool, not the server.
            let called = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                call(name, &arguments, store)
            }))
            .unwrap_or_else(|_| Some(Err("Medley failed while reading a file.".into())));
            match called {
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

/// The tools, as `tools/list` gives them.
fn tools() -> Value {
    let path = |what: &str| json!({"type": "string", "description": what});
    let reading = json!({"readOnlyHint": true, "openWorldHint": false});
    json!([
        {
            "name": "list_files",
            "title": "List the files of a folder",
            "description": "The photos, books, music and video of a folder that Medley opens, \
                with each one's kind, size, date taken (else last changed), pixel size, place \
                and tags, the newest first. Filters by a part of the name and a range of dates.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "folder": path("The folder, an absolute path."),
                    "subfolders": {"type": "boolean", "description": "Also the folders below it."},
                    "name_contains": {"type": "string", "description": "Only names holding this, in any case."},
                    "taken_from": {"type": "string", "description": "Only files dated on or after this day, YYYY-MM-DD."},
                    "taken_to": {"type": "string", "description": "Only files dated on or before this day, YYYY-MM-DD."},
                    "limit": {"type": "integer", "minimum": 1, "maximum": MOST_FILES, "description": "At most this many files; 100 when not given."}
                },
                "required": ["folder"]
            },
            "annotations": reading
        },
        {
            "name": "file_details",
            "title": "Read a file's facts",
            "description": "Everything Medley reads about one file without opening it for \
                editing: size, dates, pixel size, place, the camera's facts and the tags, \
                caption, author and rights its sidecar keeps.",
            "inputSchema": {
                "type": "object",
                "properties": {"path": path("The file, an absolute path.")},
                "required": ["path"]
            },
            "annotations": reading
        },
        {
            "name": "list_albums",
            "title": "List the albums",
            "description": "Medley's albums, each with what it holds (photos, video, music or \
                books) and how many files.",
            "inputSchema": {"type": "object", "properties": {}},
            "annotations": reading
        },
        {
            "name": "album_files",
            "title": "List an album's files",
            "description": "The files an album links to, by the album's name, and whether each \
                is still there.",
            "inputSchema": {
                "type": "object",
                "properties": {"album": {"type": "string", "description": "The album's name."}},
                "required": ["album"]
            },
            "annotations": reading
        },
        {
            "name": "add_to_album",
            "title": "Add files to an album",
            "description": "Adds files to an album as links, by the album's name; the files \
                stay where they are and nothing is copied or changed.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "album": {"type": "string", "description": "The album's name."},
                    "paths": {"type": "array", "items": {"type": "string"}, "description": "The files, absolute paths."}
                },
                "required": ["album", "paths"]
            },
            "annotations": {"readOnlyHint": false, "destructiveHint": false, "idempotentHint": true, "openWorldHint": false}
        }
    ])
}

/// What a tool found, or why it could not; `None` for a tool Medley does not have.
fn call(name: &str, arguments: &Value, store: Option<&Store>) -> Option<Result<Value, String>> {
    let text = |key: &str| arguments.get(key).and_then(Value::as_str);
    let store = || store.ok_or_else(|| "Medley's albums cannot be found.".to_owned());
    Some(match name {
        "list_files" => list_files(arguments),
        "file_details" => text("path")
            .ok_or_else(|| "Name the file.".to_owned())
            .and_then(absolute)
            .and_then(|path| details(&path)),
        "list_albums" => store().and_then(list_albums),
        "album_files" => store().and_then(|store| {
            let album = find_album(store, text("album").unwrap_or(""))?;
            let files: Vec<Value> = store
                .album(&album)
                .map_err(|e| e.to_string())?
                .photos()
                .iter()
                .map(|link| {
                    // A link to another computer is not looked at: whether it is there is unknown.
                    let there = absolute(&shown(link.path()))
                        .ok()
                        .map(|path| path.is_file());
                    json!({"path": shown(link.path()), "there": there})
                })
                .collect();
            Ok(json!({"files": files}))
        }),
        "add_to_album" => store().and_then(|store| add_to_album(store, arguments)),
        _ => return None,
    })
}

/// A path given, which must be absolute.
/// Paths on another computer (`\\\\host\\share` and the like) are refused, so that no tool reaches
/// over the network.
fn absolute(given: &str) -> Result<PathBuf, String> {
    let path = PathBuf::from(given);
    if !path.is_absolute() {
        return Err(format!("{given} is not an absolute path."));
    }
    let remote = match path.components().next() {
        Some(std::path::Component::Prefix(prefix)) => matches!(
            prefix.kind(),
            std::path::Prefix::UNC(..)
                | std::path::Prefix::VerbatimUNC(..)
                | std::path::Prefix::DeviceNS(..)
                | std::path::Prefix::Verbatim(..)
        ),
        _ => false,
    };
    if remote || given.starts_with("//") {
        return Err(format!(
            "{given} names another computer, which Medley does not reach."
        ));
    }
    Ok(path)
}

/// A path as text, as JSON keeps it.
fn shown(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// The kind of a listed file, by name.
fn kind_name(kind: FileKind) -> &'static str {
    match kind {
        FileKind::Photo => "photo",
        FileKind::Book => "book",
        FileKind::Music => "music",
        FileKind::Video => "video",
    }
}

/// A file's facts read for a listing, as JSON.
fn listed(path: &Path) -> Value {
    let facts = crate::media::listing::read(path.to_path_buf());
    let mut found = json!({
        "path": shown(path),
        "kind": files::kind_of(path).map_or("other", kind_name),
        "size": facts.bytes,
        "date": facts.date,
        "modified": facts.modified,
    });
    if let Some((width, height)) = facts.dims {
        found["width"] = json!(width);
        found["height"] = json!(height);
    }
    if let Some((latitude, longitude)) = facts.position {
        found["latitude"] = json!(latitude);
        found["longitude"] = json!(longitude);
    }
    if let Some(labels) = facts.labels.map(|found| found.labels) {
        if !labels.tags.is_empty() {
            found["tags"] = json!(labels.tags);
        }
        for (key, value) in [
            ("caption", labels.caption),
            ("author", labels.author),
            ("rights", labels.rights),
        ] {
            if !value.is_empty() {
                found[key] = json!(value);
            }
        }
    }
    found
}

fn list_files(arguments: &Value) -> Result<Value, String> {
    let text = |key: &str| arguments.get(key).and_then(Value::as_str);
    let folder = absolute(text("folder").ok_or("Name the folder.")?)?;
    if !folder.is_dir() {
        return Err(format!("{} is not a folder.", shown(&folder)));
    }
    let limit = arguments
        .get("limit")
        .and_then(Value::as_u64)
        .map_or(USUAL_FILES, |n| usize::try_from(n).unwrap_or(MOST_FILES))
        .clamp(1, MOST_FILES);
    let part = text("name_contains").map(str::to_lowercase);
    let day = |key: &str| -> Result<Option<String>, String> {
        match text(key) {
            None | Some("") => Ok(None),
            Some(day) if is_day(day) => Ok(Some(day.to_owned())),
            Some(day) => Err(format!("{day} is not a day as YYYY-MM-DD.")),
        }
    };
    let (from, to) = (day("taken_from")?, day("taken_to")?);
    let deepest = if arguments.get("subfolders").and_then(Value::as_bool) == Some(true) {
        REACH.deepest
    } else {
        0
    };
    let mut paths = Vec::new();
    let named = |path: &Path| {
        part.as_ref().is_none_or(|part| {
            path.file_name()
                .is_some_and(|name| name.to_string_lossy().to_lowercase().contains(part))
        })
    };
    // Names first, then the facts of those that match, as reading facts costs more.
    // A listing stops after a while, so the client never waits for long; what it holds is given.
    let started = std::time::Instant::now();
    let in_time = || started.elapsed() < BUDGET;
    // The walk leaves a quarter of the time for the facts of what it found.
    let walking = || started.elapsed() < BUDGET * 3 / 4;
    let walked = files::walk::walk(
        &folder,
        &files::walk::Reach { deepest, ..REACH },
        &walking,
        &mut |entry| {
            let path = entry.path();
            if files::is_listed(&path) && named(&path) {
                paths.push(path);
            }
            paths.len() < MOST_FILES * 4
        },
    )
    .map_err(|e| format!("{}: {e}", shown(&folder)))?;
    let mut late = false;
    let mut found: Vec<Value> = paths
        .iter()
        .take_while(|_| {
            late = !in_time();
            !late
        })
        .map(|path| listed(path))
        .filter(|file| {
            let date = file["date"].as_str().unwrap_or("");
            let day = date.get(..10).unwrap_or(date);
            from.as_deref().is_none_or(|from| day >= from)
                && to.as_deref().is_none_or(|to| day <= to)
        })
        .collect();
    found.sort_by(|a, b| b["date"].as_str().cmp(&a["date"].as_str()));
    let more = found.len() > limit
        || (deepest > 0 && walked.cut)
        || walked.ended
        || walked.stopped
        || late;
    found.truncate(limit);
    Ok(json!({"files": found, "more": more, "unreadable_folders": walked.unreadable}))
}

/// Whether the text is a day as `YYYY-MM-DD`.
fn is_day(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 10
        && bytes.iter().enumerate().all(|(at, b)| {
            if at == 4 || at == 7 {
                *b == b'-'
            } else {
                b.is_ascii_digit()
            }
        })
}

/// Everything Medley reads about one file.
fn details(path: &Path) -> Result<Value, String> {
    if !path.is_file() {
        return Err(format!("{} is not a file.", shown(path)));
    }
    let mut found = listed(path);
    if files::kind_of(path) == Some(FileKind::Photo) {
        // The camera's facts stand near a file's start, as its metadata does.
        let head = files::read_head(path, 1 << 20)?;
        let camera = crate::media::listing::camera_facts(path, &head);
        if !camera.is_empty() {
            let facts: serde_json::Map<String, Value> = camera
                .into_iter()
                .map(|(label, value)| (label, json!(value)))
                .collect();
            found["facts"] = Value::Object(facts);
        }
    }
    Ok(found)
}

/// The kinds of file an album holds, by name.
fn media_name(media: crate::albums::Media) -> &'static str {
    match media {
        crate::albums::Media::Photos => "photos",
        crate::albums::Media::Video => "video",
        crate::albums::Media::Music => "music",
        crate::albums::Media::Books => "books",
    }
}

fn list_albums(store: &Store) -> Result<Value, String> {
    let shelf = store.shelf().map_err(|e| e.to_string())?;
    let albums: Vec<Value> = shelf
        .albums()
        .iter()
        .map(|album| {
            json!({
                "name": album.name(),
                "holds": media_name(shelf.media_of(album.id())),
                "files": album.photos().len(),
            })
        })
        .collect();
    Ok(json!({"albums": albums}))
}

/// The album of this name, in any case; one name for one album only.
fn find_album(store: &Store, name: &str) -> Result<Id, String> {
    let shelf = store.shelf().map_err(|e| e.to_string())?;
    let mut named = shelf
        .albums()
        .iter()
        .filter(|album| album.name().trim().eq_ignore_ascii_case(name.trim()));
    match (named.next(), named.next()) {
        (Some(album), None) => Ok(album.id().clone()),
        (Some(_), Some(_)) => Err(format!("More than one album is named {name}.")),
        (None, _) => Err(format!("No album is named {name}.")),
    }
}

fn add_to_album(store: &Store, arguments: &Value) -> Result<Value, String> {
    let album = find_album(
        store,
        arguments.get("album").and_then(Value::as_str).unwrap_or(""),
    )?;
    let given = arguments
        .get("paths")
        .and_then(Value::as_array)
        .ok_or("Name the files.")?;
    let mut links = Vec::new();
    let mut passed = Vec::new();
    for path in given {
        let path = path.as_str().ok_or("Each file is a path.")?;
        let file = absolute(path)?;
        match std::fs::metadata(&file) {
            Ok(info) if info.is_file() && files::is_listed(&file) => {
                links.push(Link::new(file, info.len()));
            }
            _ => passed.push(path.to_owned()),
        }
    }
    // Only the kinds of file the album's shelf takes, as the window adds them.
    let media = store.shelf().map_err(|e| e.to_string())?.media_of(&album);
    let (links, other): (Vec<Link>, Vec<Link>) =
        links.into_iter().partition(|link| media.fits(link.path()));
    passed.extend(other.iter().map(|link| shown(link.path())));
    let added = store.add(&album, &links).map_err(|e| e.to_string())?;
    Ok(json!({"added": added, "passed_over": passed}))
}

#[cfg(test)]
mod tests {
    use super::*;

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
