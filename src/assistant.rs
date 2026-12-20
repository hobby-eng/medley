//! What Medley lets an assistant do with the person's files: list the files of a folder Medley
//! opens, read a file's facts, list the albums and their files, and add files to an album as
//! links. The same tools serve the MCP server (`medley --mcp`) and the assistant in the window.
//! None goes online, changes, replaces or deletes a file, or reaches a path on another computer.
use crate::albums::{Id, Link, Store};
use crate::files::{self, FileKind};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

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

/// The tools, each with its name, title, description, the JSON schema of what it takes, and
/// whether it only reads (`reads`): a tool that changes something waits for the person's Allow
/// in the assistant, and says so to an MCP client.
pub fn tools() -> Value {
    let path = |what: &str| json!({"type": "string", "description": what});
    json!([
        {
            "name": "list_files",
            "title": "List the files of a folder",
            "description": "The photos, books, music and video of a folder that Medley opens, \
                with each one's kind, size, date taken (else last changed), pixel size, place \
                and tags, the newest first. Filters by a part of the name and a range of dates.",
            "schema": {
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
            "reads": true
        },
        {
            "name": "file_details",
            "title": "Read a file's facts",
            "description": "Everything Medley reads about one file without opening it for \
                editing: size, dates, pixel size, place, the camera's facts and the tags, \
                caption, author and rights its sidecar keeps.",
            "schema": {
                "type": "object",
                "properties": {"path": path("The file, an absolute path.")},
                "required": ["path"]
            },
            "reads": true
        },
        {
            "name": "list_albums",
            "title": "List the albums",
            "description": "Medley's albums, each with what it holds (photos, video, music or \
                books) and how many files.",
            "schema": {"type": "object", "properties": {}},
            "reads": true
        },
        {
            "name": "album_files",
            "title": "List an album's files",
            "description": "The files an album links to, by the album's name, and whether each \
                is still there.",
            "schema": {
                "type": "object",
                "properties": {"album": {"type": "string", "description": "The album's name."}},
                "required": ["album"]
            },
            "reads": true
        },
        {
            "name": "add_to_album",
            "title": "Add files to an album",
            "description": "Adds files to an album as links, by the album's name; the files \
                stay where they are and nothing is copied or changed.",
            "schema": {
                "type": "object",
                "properties": {
                    "album": {"type": "string", "description": "The album's name."},
                    "paths": {"type": "array", "items": {"type": "string"}, "description": "The files, absolute paths."}
                },
                "required": ["album", "paths"]
            },
            "reads": false
        }
    ])
}

/// What a tool found, or why it could not; `None` for a tool Medley does not have. A file that
/// makes a reader fail stops that tool, not its caller.
pub fn call(name: &str, arguments: &Value, store: Option<&Store>) -> Option<Result<Value, String>> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(name, arguments, store)))
        .unwrap_or_else(|_| Some(Err("Medley failed while reading a file.".into())))
}

/// Whether the tool only reads, as its entry says; an unknown one is taken to change things.
pub fn reads(name: &str) -> bool {
    tools()
        .as_array()
        .into_iter()
        .flatten()
        .any(|tool| tool["name"] == name && tool["reads"] == true)
}

/// Whether Medley has the tool.
pub fn known(name: &str) -> bool {
    tools()
        .as_array()
        .into_iter()
        .flatten()
        .any(|tool| tool["name"] == name)
}

/// The most files a change names one by one before it counts the rest.
const NAMED: usize = 10;

/// What adding files to an album would do, in words, for the person to allow or not: the album
/// as it is named, each file with its folder (the first ten), how many lie outside `shown`, the
/// folder Medley shows, and how many are passed over.
pub fn change(plan: &Plan, shown_folder: Option<&Path>) -> String {
    let count = plan.files.len();
    let mut said = format!(
        "Add {} to the album \"{}\" (as links; the files stay where they are)",
        if count == 1 {
            "1 file".to_owned()
        } else {
            format!("{count} files")
        },
        plan.name
    );
    for link in plan.files.iter().take(NAMED) {
        // As JSON strings, so a name cannot add a line of its own.
        said.push_str(&format!("\n  {}", Value::String(shown(link.path()))));
    }
    if count > NAMED {
        said.push_str(&format!("\n  and {} more", count - NAMED));
    }
    if let Some(folder) = shown_folder {
        let outside = plan
            .files
            .iter()
            .filter(|link| !link.path().starts_with(folder))
            .count();
        if outside > 0 {
            said.push_str(&format!(
                "\n{outside} of them {} outside the folder shown.",
                if outside == 1 { "is" } else { "are" }
            ));
        }
    }
    if !plan.passed.is_empty() {
        said.push_str(&format!("\n{} passed over.", plan.passed.len()));
    }
    said
}

fn run(name: &str, arguments: &Value, store: Option<&Store>) -> Option<Result<Value, String>> {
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
pub fn absolute(given: &str) -> Result<PathBuf, String> {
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
pub fn shown(path: &Path) -> String {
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

/// What adding files to an album would do: the album found, its name as kept, the files it
/// would take, and those passed over (missing, of no kind Medley opens, or not for the album's
/// shelf). The person is shown this before allowing it, and the same is what is added.
pub struct Plan {
    album: Id,
    pub name: String,
    pub files: Vec<Link>,
    pub passed: Vec<String>,
}

/// The plan of `add_to_album` with these arguments, changing nothing.
pub fn plan(store: &Store, arguments: &Value) -> Result<Plan, String> {
    let album = find_album(
        store,
        arguments.get("album").and_then(Value::as_str).unwrap_or(""),
    )?;
    let given = arguments
        .get("paths")
        .and_then(Value::as_array)
        .ok_or("Name the files.")?;
    let shelf = store.shelf().map_err(|e| e.to_string())?;
    let media = shelf.media_of(&album);
    let name = shelf
        .album(&album)
        .map_or_else(String::new, |album| album.name().to_owned());
    let (mut files, mut passed) = (Vec::new(), Vec::new());
    for path in given {
        let path = path.as_str().ok_or("Each file is a path.")?;
        let file = absolute(path)?;
        // A path that climbs (`..`) could pass for one inside the folder shown: never taken.
        if file
            .components()
            .any(|part| part == std::path::Component::ParentDir)
        {
            passed.push(path.to_owned());
            continue;
        }
        match std::fs::metadata(&file) {
            // Only the kinds of file the album's shelf takes, as the window adds them.
            Ok(info) if info.is_file() && files::is_listed(&file) && media.fits(&file) => {
                files.push(Link::new(file, info.len()));
            }
            _ => passed.push(path.to_owned()),
        }
    }
    Ok(Plan {
        album,
        name,
        files,
        passed,
    })
}

/// Adds the files a plan holds.
pub fn carry_out(store: &Store, plan: &Plan) -> Result<Value, String> {
    let added = store
        .add(&plan.album, &plan.files)
        .map_err(|e| e.to_string())?;
    Ok(json!({"added": added, "passed_over": plan.passed}))
}

fn add_to_album(store: &Store, arguments: &Value) -> Result<Value, String> {
    carry_out(store, &plan(store, arguments)?)
}
