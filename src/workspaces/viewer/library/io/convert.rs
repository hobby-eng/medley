//! Converts the photos of the list into new files in a chosen folder, each through the batch's
//! steps (a turn, a flip, auto level, a filter) when any are chosen. Each photo keeps its name
//! with the new extension, or gets a number when that name is taken.
use super::{AtomicU64, Event, Ordering, decode_bytes, mpsc, send};
use crate::files;
use crate::media::clean::{self, Choice};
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
    into_folder(g, paths, &CONVERT, scan, events, |path, folder| {
        convert_one(path, folder, request)
    })
}

/// Asks for a folder, then writes each photo there without the chosen groups of metadata, its
/// image data byte for byte. Stops when another folder opens.
pub(super) fn clean(
    g: u64,
    paths: &[PathBuf],
    choice: Choice,
    scan: &AtomicU64,
    events: &mpsc::Sender<Event>,
) -> Result<(), String> {
    into_folder(g, paths, &CLEAN, scan, events, |path, folder| {
        clean_one(path, folder, choice).map(|_| ())
    })
}

/// Writes one cleaned copy into `folder`, under the photo's own name when it is free.
fn clean_one(path: &Path, folder: &Path, choice: Choice) -> Result<PathBuf, String> {
    let bytes = files::read_preview(path)?;
    let cleaned = clean::clean(&bytes, choice)?;
    let stem = path
        .file_stem()
        .map_or_else(|| "photo".into(), |s| s.to_string_lossy().into_owned());
    // The name's own extension when it fits what the bytes are, else the usual one.
    let (kind, usual): (&[&str], &str) = if crate::media::container::is_png(&cleaned) {
        (&["png"], "png")
    } else {
        (&["jpg", "jpeg"], "jpg")
    };
    let own = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .filter(|e| kind.contains(&e.as_str()));
    let extension = own.unwrap_or_else(|| usual.to_owned());
    let target = files::free_name_in(folder, &stem, &extension);
    files::publish_copy(&target, &cleaned, path)?;
    Ok(target)
}

/// The words a batch reports with: doing, done and the whole of it.
struct Words {
    doing: &'static str,
    done: &'static str,
    whole: &'static str,
}

const CONVERT: Words = Words {
    doing: "Converting",
    done: "Converted",
    whole: "Conversion",
};

const CLEAN: Words = Words {
    doing: "Cleaning",
    done: "Cleaned",
    whole: "Cleaning",
};

/// Asks for a folder, then runs `one` for each photo with it, reporting as it goes; one photo
/// that fails is counted and the rest go on. Stops when another folder opens.
fn into_folder(
    g: u64,
    paths: &[PathBuf],
    words: &Words,
    scan: &AtomicU64,
    events: &mpsc::Sender<Event>,
    one: impl Fn(&Path, &Path) -> Result<(), String>,
) -> Result<(), String> {
    let Some(folder) = files::choose(7, 0)?.into_iter().next().map(PathBuf::from) else {
        return send(
            events,
            Event::Message(format!("{} cancelled.", words.whole)),
        );
    };
    let total = paths.len();
    let (mut done, mut failed, mut first_error) = (0_usize, 0_usize, None);
    for (n, path) in paths.iter().enumerate() {
        if scan.load(Ordering::Relaxed) != g {
            return send(
                events,
                Event::Message(format!("{} stopped after {done} photos.", words.whole)),
            );
        }
        let name = files::label(path);
        send(
            events,
            Event::Message(format!("{} {} of {total}: {name}…", words.doing, n + 1)),
        )?;
        match one(path, &folder) {
            Ok(()) => done += 1,
            Err(error) => {
                failed += 1;
                first_error.get_or_insert(format!("{name}: {error}"));
            }
        }
    }
    let place = folder.to_string_lossy();
    let summary = match first_error {
        None => format!(
            "{} {done} photos into {place}. The originals are unchanged.",
            words.done
        ),
        Some(error) => format!(
            "{} {done} photos into {place}; {failed} failed, first: {error}",
            words.done
        ),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cleaned_copy_never_replaces_a_file_and_other_formats_are_refused() {
        let mut random = [0_u8; 8];
        getrandom::fill(&mut random).unwrap();
        let hex: String = random.iter().map(|b| format!("{b:02x}")).collect();
        let base = std::env::temp_dir().join(format!("medley-clean-batch-{hex}"));
        let (source, target) = (base.join("in"), base.join("out"));
        std::fs::create_dir_all(&source).unwrap();
        std::fs::create_dir_all(&target).unwrap();
        let png = source.join("photo.png");
        image::DynamicImage::new_rgb8(4, 3).save(&png).unwrap();
        let choice = Choice::default();
        assert_eq!(
            clean_one(&png, &target, choice).unwrap(),
            target.join("photo.png")
        );
        assert_eq!(
            clean_one(&png, &target, choice).unwrap(),
            target.join("photo-2.png"),
            "a taken name is never replaced"
        );
        let bare = source.join("named-without-type");
        std::fs::copy(&png, &bare).unwrap();
        assert_eq!(
            clean_one(&bare, &target, choice).unwrap(),
            target.join("named-without-type.png"),
            "the type comes from the bytes"
        );
        let bmp = source.join("photo.bmp");
        image::DynamicImage::new_rgb8(4, 3).save(&bmp).unwrap();
        assert!(clean_one(&bmp, &target, choice).is_err());
        std::fs::remove_dir_all(&base).unwrap();
    }
}
