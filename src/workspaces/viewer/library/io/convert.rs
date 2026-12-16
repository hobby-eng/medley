//! Converts the photos of the list into new files in a chosen folder, each through the batch's
//! steps (a turn, a flip, auto level, a filter) when any are chosen. Each photo keeps its name
//! with the new extension, or gets a number when that name is taken.
use super::{AtomicU64, Event, Ordering, decode_bytes, mpsc, send};
use crate::files;
use crate::workspaces::viewer::library::{export, session::SaveRequest};
use std::path::{Path, PathBuf};

/// Asks for a folder, then writes one new file per photo. Stops when another folder opens.
pub(super) fn convert(
    g: u64,
    paths: &[PathBuf],
    request: SaveRequest,
    scan: &AtomicU64,
    events: &mpsc::Sender<Event>,
) -> Result<(), String> {
    let Some(folder) = files::choose(7, 0)?.into_iter().next().map(PathBuf::from) else {
        return send(events, Event::Message("Conversion cancelled.".into()));
    };
    let total = paths.len();
    let (mut done, mut failed, mut first_error) = (0_usize, 0_usize, None);
    for (n, path) in paths.iter().enumerate() {
        if scan.load(Ordering::Relaxed) != g {
            return send(
                events,
                Event::Message(format!("Conversion stopped after {done} photos.")),
            );
        }
        let name = files::label(path);
        send(
            events,
            Event::Message(format!("Converting {} of {total}: {name}…", n + 1)),
        )?;
        match convert_one(path, &folder, request) {
            Ok(()) => done += 1,
            Err(error) => {
                failed += 1;
                first_error.get_or_insert(format!("{name}: {error}"));
            }
        }
    }
    let place = folder.to_string_lossy();
    let summary = match (done, first_error) {
        (_, None) => format!("Converted {done} photos into {place}. The originals are unchanged."),
        (_, Some(error)) => {
            format!("Converted {done} photos into {place}; {failed} failed, first: {error}")
        }
    };
    send(events, Event::Message(summary))
}

fn convert_one(path: &Path, folder: &Path, request: SaveRequest) -> Result<(), String> {
    let bytes = files::read_preview(path)?;
    let output = request.output(bytes.len() as u64, &bytes)?;
    let stepped = request.steps.recipe()?.render(&decode_bytes(&bytes)?)?;
    let output = if request.steps.turn % 2 == 1 {
        // A quarter turn turns the original's resolution with it. The EXIF orientation, which
        // the decoding applies, is in `dpi` already.
        export::Output {
            dpi: output.dpi.map(|(x, y)| (y, x)),
            ..output
        }
    } else {
        output
    };
    let (encoded, _) = export::encode_fitting(output.size.apply(stepped)?, &output)?;
    let stem = path
        .file_stem()
        .map_or_else(|| "photo".into(), |s| s.to_string_lossy().into_owned());
    let target = files::free_name_in(folder, &stem, output.format.extension());
    files::publish_copy(&target, &encoded, path)
}
