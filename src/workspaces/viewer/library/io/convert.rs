//! Converts the photos of the list into new files in a chosen folder, each through the batch's
//! steps (a turn, a flip, auto level, a filter, a watermark) when any are chosen. Each photo keeps its name
//! with the new extension, or gets a number when that name is taken.
use super::{AtomicU64, Event, Ordering, decode_bytes, mpsc, send};
use crate::files;
use crate::media::align::{self, Fit};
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
        convert_one(path, folder, &request)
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
    // The file's own metadata: a camera raw file is not a JPEG or PNG and is not cleaned.
    let bytes = super::thumbnails::read_file_when_free(path)?;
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
    publish(&target, &cleaned, path)?;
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

/// Finds the photos on a scan and writes each into a folder the person chooses, named after
/// the scan with `-part-1` and on: JPEG at quality 95, or PNG when the scan has transparency.
pub(super) fn split_scan(
    events: &mpsc::Sender<Event>,
    path: &Path,
    scan: &image::DynamicImage,
) -> Result<(), String> {
    let areas = crate::media::scans::find_photos(scan, 24);
    if areas.is_empty() {
        return send(
            events,
            Event::Message(
                "No separate photos were found: lay them on an even background with space \
                 between them, leaving the scan's corners free."
                    .into(),
            ),
        );
    }
    let Some(folder) = files::choose(files::role::SEPARATED, 0)?
        .into_iter()
        .next()
        .map(PathBuf::from)
    else {
        return send(events, Event::Message("Splitting cancelled.".into()));
    };
    let stem = path
        .file_stem()
        .map_or_else(|| "scan".into(), |s| s.to_string_lossy().into_owned());
    let (extension, png) = if scan.color().has_alpha() {
        ("png", true)
    } else {
        ("jpg", false)
    };
    let total = areas.len();
    for (n, area) in areas.into_iter().enumerate() {
        let piece = scan.crop_imm(area.x, area.y, area.w, area.h);
        let mut bytes = Vec::new();
        let encoded = if png {
            piece.write_to(
                &mut std::io::Cursor::new(&mut bytes),
                image::ImageFormat::Png,
            )
        } else {
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 95)
                .encode_image(&piece.to_rgb8())
        };
        let target = files::free_name_in(&folder, &format!("{stem}-part-{}", n + 1), extension);
        let written = encoded
            .map_err(|e| e.to_string())
            .and_then(|()| publish(&target, &bytes, path));
        if let Err(error) = written {
            return send(
                events,
                Event::Message(format!(
                    "Wrote {n} of {total} photos into {}; photo {} failed: {error}",
                    folder.to_string_lossy(),
                    n + 1
                )),
            );
        }
    }
    send(
        events,
        Event::Message(format!(
            "Wrote {total} photos from {} into {}. The scan is unchanged.",
            files::label(path),
            folder.to_string_lossy()
        )),
    )
}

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
    let Some(folder) = files::choose(files::role::CONVERTED, 0)?
        .into_iter()
        .next()
        .map(PathBuf::from)
    else {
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

fn convert_one(path: &Path, folder: &Path, request: &SaveRequest) -> Result<(), String> {
    let bytes = read(path)?;
    let output = request.output_for(path, bytes.len() as u64, &bytes)?;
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
    publish(&target, &encoded, path)
}

/// Writes Compare's view of `paths`, each photo in its pane as it shows, laid out as `layout`
/// says, into a new PNG file where the person chooses. The sizes come from the headers first,
/// and each photo is then decoded as its pane is drawn, so only one photo and the view are in
/// memory.
pub(super) fn save_view(
    paths: &[PathBuf],
    fits: &[Option<Fit>],
    panes: &[crate::media::views::Pane],
    layout: crate::media::views::Layout,
) -> Result<String, String> {
    let first = paths.first().ok_or("Compare shows no photos.")?;
    let own = sizes_of(paths)?;
    // A photo laid over the first takes its size.
    let fit = |i: usize| fits.get(i).and_then(Option::as_ref);
    let sizes: Vec<_> = (0..own.len())
        .map(|i| if fit(i).is_some() { own[0] } else { own[i] })
        .collect();
    let suggested = files::free_name(first, "compared", "png");
    let Some(target) = files::choose_new("png", &suggested)? else {
        return Ok("Save view cancelled; nothing was written.".into());
    };
    let view = crate::media::views::render(&sizes, panes, layout, |i| {
        let photo = decoded(&paths[i], own[i], "saving the view")?;
        Ok(match fit(i) {
            Some(fit) => align::laid(&photo, fit, sizes[i]).into(),
            None => photo,
        })
    })?;
    let (width, height) = view.dimensions();
    publish(&target, &encoded_sheet(view, false)?, first)?;
    Ok(format!(
        "Saved the view as {}, {width} × {height} px.",
        files::label(&target)
    ))
}

/// Lays the photo `second` over `first`, of its size, and asks where the picture goes.
pub(super) fn save_aligned(
    events: &std::sync::mpsc::Sender<super::Event>,
    first: PathBuf,
    second: PathBuf,
    fit: Fit,
) -> Result<(), String> {
    let events = events.clone();
    std::thread::Builder::new()
        .name("viewer-save-aligned".into())
        .spawn(move || {
            let saved = || -> Result<(), String> {
                super::thumbnails::wait_while_held();
                let sizes = sizes_of(&[first, second.clone()])?;
                let photo = decoded(&second, sizes[1], "being aligned")?;
                let over = align::laid(&photo, &fit, sizes[0]);
                drop(photo);
                save_picture(&events, second, "aligned", over.into())
            };
            if let Err(error) = saved() {
                let _ = super::send(&events, super::Event::Message(error));
            }
        })
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// A copy of the photo at its full size with `lines`, whose areas are in the pixels of the
/// photo as the text reader read it, written over the text they stand for, as a new PNG beside
/// the photo; the photo stays as it is. Returns what to say and the copy.
#[cfg(all(feature = "ocr", feature = "translate"))]
pub(super) fn laid_text(
    path: &Path,
    lines: &[([u32; 4], String)],
    language: &str,
) -> Result<(String, std::path::PathBuf), String> {
    super::thumbnails::wait_while_held();
    let photo = super::read_upright(path, u32::MAX)?;
    // The reader read the photo at READ_SIDE at most; its areas grow back to the full size.
    let longest = photo.width().max(photo.height());
    let read = longest.clamp(1, crate::media::ocr::READ_SIDE);
    let grow =
        |n: u32| u32::try_from(u64::from(n) * u64::from(longest) / u64::from(read)).unwrap_or(n);
    let lines: Vec<([u32; 4], String)> = lines
        .iter()
        .map(|([x, y, w, h], text)| ([grow(*x), grow(*y), grow(*w), grow(*h)], text.clone()))
        .collect();
    let mut laid = image::DynamicImage::ImageRgb8(photo);
    // The fonts are files too, read once StegoCode is closed.
    super::thumbnails::wait_while_held();
    let (written, left) = crate::media::text::over_lines(&mut laid, &lines, &text_fonts(language)?);
    // No line written: no copy that only repeats the photo.
    if written == 0 {
        return Err(
            "No font on this computer has the letters of the translation; nothing was written."
                .into(),
        );
    }
    let target = files::free_name(path, "translated", "png");
    // Written as it is, three channels, without a four-channel copy of a large photo.
    let mut bytes = std::io::Cursor::new(Vec::new());
    laid.write_to(&mut bytes, image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    drop(laid);
    publish(&target, bytes.get_ref(), path)?;
    let mut said = format!(
        "Wrote the translation over {}'s text as {}.",
        files::label(path),
        files::label(&target)
    );
    if left > 0 {
        said.push_str(&format!(
            " {} no font on this computer could write stayed as {}.",
            if left == 1 { "One line" } else { "Lines" },
            if left == 1 { "it was" } else { "they were" }
        ));
    }
    Ok((said, target))
}

/// The fonts a translation into `language` is written in: the one the system chooses for that
/// language, which for Chinese, Japanese or Korean has their letters, then the usual
/// sans-serif.
#[cfg(all(feature = "ocr", feature = "translate"))]
fn text_fonts(language: &str) -> Result<Vec<crate::media::text::FontFace>, String> {
    let mut fonts: Vec<_> = crate::platform::fonts::for_language(language)
        .into_iter()
        .collect();
    fonts.push((crate::platform::fonts::sans()?, 0));
    Ok(fonts)
}

/// A new copy written once StegoCode is closed, as `files::publish_copy` writes it: never over
/// the photo it comes from nor over any file.
fn publish(target: &Path, bytes: &[u8], source: &Path) -> Result<(), String> {
    super::thumbnails::wait_while_held();
    files::publish_copy(target, bytes, source)
}

/// Asks where a picture made of the file `source` goes, suggesting a name beside it that ends
/// in `suffix`, and writes it there as a PNG, on a thread of its own, so the photos keep
/// showing meanwhile.
pub(super) fn save_picture(
    events: &std::sync::mpsc::Sender<super::Event>,
    source: PathBuf,
    suffix: &'static str,
    picture: image::DynamicImage,
) -> Result<(), String> {
    let events = events.clone();
    std::thread::Builder::new()
        .name("viewer-save-picture".into())
        .spawn(move || {
            let saved = || -> Result<String, String> {
                super::thumbnails::wait_while_held();
                let suggested = files::free_name(&source, suffix, "png");
                let Some(target) = files::choose_new("png", &suggested)? else {
                    return Ok("The picture was not saved.".into());
                };
                let mut bytes = std::io::Cursor::new(Vec::new());
                picture
                    .write_to(&mut bytes, image::ImageFormat::Png)
                    .map_err(|e| e.to_string())?;
                publish(&target, bytes.get_ref(), &source)?;
                Ok(format!("Saved the picture as {}.", target.display()))
            };
            let _ = super::send(
                &events,
                super::Event::Message(saved().unwrap_or_else(|error| error)),
            );
        })
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// A photo's bytes, read once StegoCode is closed.
fn read(path: &Path) -> Result<Vec<u8>, String> {
    super::thumbnails::read_when_free(path)
}

/// The upright size of each photo, from its header.
fn sizes_of(paths: &[PathBuf]) -> Result<Vec<(u32, u32)>, String> {
    paths
        .iter()
        .map(|path| {
            super::upright_size(&read(path)?)
                .ok_or_else(|| format!("{} could not be read.", files::label(path)))
        })
        .collect()
}

/// A photo decoded, which must still have the `size` its header gave before `doing`.
fn decoded(path: &Path, size: (u32, u32), doing: &str) -> Result<image::DynamicImage, String> {
    let name = files::label(path);
    let image = decode_bytes(&read(path)?).map_err(|e| format!("{name} could not be read: {e}"))?;
    if (image.width(), image.height()) == size {
        Ok(image)
    } else {
        Err(format!(
            "{name} changed while {doing}; nothing was written."
        ))
    }
}

/// A joined sheet as the bytes of a JPEG, its transparency dropped, or a PNG.
fn encoded_sheet(sheet: image::RgbaImage, jpeg: bool) -> Result<Vec<u8>, String> {
    let mut bytes = std::io::Cursor::new(Vec::new());
    if jpeg {
        let rgb = image::DynamicImage::ImageRgba8(sheet).to_rgb8();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 92)
            .encode_image(&rgb)
            .map_err(|e| e.to_string())?;
    } else {
        sheet
            .write_to(&mut bytes, image::ImageFormat::Png)
            .map_err(|e| e.to_string())?;
    }
    Ok(bytes.into_inner())
}

/// The longest side of the small copy of each photo the canvas shows.
const CANVAS_PREVIEW: u32 = 512;

/// Join images' canvas as the dialog lays it out: the sheet, each photo laid at its place, and a
/// small copy of each for the window, with whether it is to be written as a JPEG.
pub(in super::super) struct CanvasOpened {
    pub sheet: crate::media::canvas::Sheet,
    pub layers: Vec<crate::media::canvas::Layer>,
    pub previews: Vec<image::RgbaImage>,
    pub jpeg: bool,
}

/// Opens Join images' canvas for the photos, laid out as `sheet` says; one photo is decoded at a
/// time and only its small copy kept.
pub(super) fn open_canvas(
    paths: &[PathBuf],
    sheet: crate::media::join::Sheet,
    jpeg: bool,
) -> Result<CanvasOpened, String> {
    use crate::media::{canvas, join};
    if !(2..=join::MOST).contains(&paths.len()) {
        return Err(format!("Join images takes 2 to {} photos.", join::MOST));
    }
    let sizes = sizes_of(paths)?;
    let plan = join::plan(&sizes, sheet).ok_or("These photos cannot be joined.")?;
    let mut layers = Vec::with_capacity(paths.len());
    let mut previews = Vec::with_capacity(paths.len());
    for ((path, &place), &size) in paths.iter().zip(&plan.places).zip(&sizes) {
        let photo = decoded(path, size, "opening the canvas")?;
        previews.push(photo.thumbnail(CANVAS_PREVIEW, CANVAS_PREVIEW).to_rgba8());
        layers.push(canvas::Layer::new(path.clone(), size, place));
    }
    Ok(CanvasOpened {
        sheet: canvas::Sheet {
            width: plan.size.0,
            height: plan.size.1,
            background: sheet.background,
        },
        layers,
        previews,
        jpeg,
    })
}

/// Puts the canvas together at full size and writes it as a new file where the person chooses,
/// PNG or JPEG; only one photo and the sheet are in memory at a time.
pub(super) fn save_canvas(
    sheet: crate::media::canvas::Sheet,
    layers: &[crate::media::canvas::Layer],
    jpeg: bool,
) -> Result<String, String> {
    let first = &layers.first().ok_or("The canvas has no photos.")?.path;
    let extension = if jpeg { "jpg" } else { "png" };
    let suggested = files::free_name(first, "joined", extension);
    let Some(target) = files::choose_new(extension, &suggested)? else {
        return Ok("Save cancelled; nothing was written.".into());
    };
    let made = crate::media::canvas::render(sheet, layers, |layer| {
        decoded(&layer.path, layer.natural, "the canvas was open")
    })?;
    publish(&target, &encoded_sheet(made, jpeg)?, first)?;
    Ok(format!(
        "Saved the canvas as {}, {} × {} px.",
        files::label(&target),
        sheet.width,
        sheet.height
    ))
}

/// Stitches the photos, in order from left to right, into one panorama and writes it as a new
/// JPEG where the person chooses. Each photo is brought to the common height as it is read, so
/// the full photos are never all in memory; `said` hears how the work goes.
pub(super) fn panorama(paths: &[PathBuf], said: &dyn Fn(String)) -> Result<String, String> {
    use crate::media::panorama;
    if !(2..=panorama::MOST).contains(&paths.len()) {
        return Err(format!("A panorama takes 2 to {} photos.", panorama::MOST));
    }
    let sizes = sizes_of(paths)?;
    let height = panorama::common_height(&sizes);
    let first = &paths[0];
    let suggested = files::free_name(first, "panorama", "jpg");
    let Some(target) = files::choose_new("jpg", &suggested)? else {
        return Ok("Create panorama cancelled; nothing was written.".into());
    };
    let mut photos = Vec::with_capacity(paths.len());
    for (n, (path, &size)) in paths.iter().zip(&sizes).enumerate() {
        said(format!("Reading photo {} of {}…", n + 1, paths.len()));
        let image = decoded(path, size, "making the panorama")?;
        photos.push(panorama::Photo::new(&image, height));
    }
    let (stitched, steps) = panorama::stitch(photos, said)?;
    said("Saving the panorama…".into());
    let rgb = image::DynamicImage::ImageRgba8(stitched).to_rgb8();
    let (width, height) = rgb.dimensions();
    let mut bytes = std::io::Cursor::new(Vec::new());
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 92)
        .encode_image(&rgb)
        .map_err(|e| e.to_string())?;
    publish(&target, bytes.get_ref(), first)?;
    // A seam where the photos matched poorly may show.
    let poor: Vec<String> = steps
        .iter()
        .enumerate()
        .filter(|(_, step)| step.difference > panorama::GOOD)
        .map(|(i, _)| format!("{} and {}", i + 1, i + 2))
        .collect();
    let made = format!(
        "Saved the panorama of {} photos as {}, {width} × {height} px.",
        paths.len(),
        files::label(&target)
    );
    Ok(if poor.is_empty() {
        made
    } else {
        format!(
            "{made} Photos {} matched poorly; turned or tilted shots may not line up there.",
            poor.join(", ")
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cleaned_copy_never_replaces_a_file_and_other_formats_are_refused() {
        let base = crate::files::scratch_folder("clean-batch");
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
