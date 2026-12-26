//! Pictures Medley made that are no files yet, such as a panorama or a video's frame: shown to
//! look at one after another, each until it is saved where the person chooses or discarded. The
//! window holds them meanwhile, so nothing is written before Save as….
use super::{
    Library, Main,
    io::thumbnails,
    jobs::{Job, Report},
};
use crate::files;
use crate::workspaces::viewer::{MadePicture, MadeRow};
use image::{DynamicImage, RgbaImage, codecs::jpeg::JpegEncoder};
use slint::{ComponentHandle, Image, Model, ModelRc, Rgba8Pixel, SharedPixelBuffer, VecModel};
use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    rc::Rc,
};

/// The longest sides of the picture as the window shows it.
const SHOWN: (u32, u32) = (1000, 600);
const QUALITY: u8 = 92;

/// A picture made, with what the window says of it.
pub(super) struct Made {
    title: &'static str,
    line: String,
    source: PathBuf,
    stem: String,
    png: bool,
    shown: SharedPixelBuffer<Rgba8Pixel>,
    whole: SharedPixelBuffer<Rgba8Pixel>,
}

impl Made {
    /// `picture` made of the file `source`, whose name with `suffix` is the one offered; `note`
    /// goes after its size, and `png` is the format offered.
    pub(super) fn new(
        title: &'static str,
        source: &Path,
        suffix: &str,
        picture: &DynamicImage,
        png: bool,
        note: &str,
    ) -> Self {
        let whole = picture.to_rgba8();
        let shown = if whole.width() > SHOWN.0 || whole.height() > SHOWN.1 {
            picture.thumbnail(SHOWN.0, SHOWN.1).to_rgba8()
        } else {
            whole.clone()
        };
        let stem = source.file_stem().map_or_else(
            || "picture".into(),
            |stem| stem.to_string_lossy().into_owned(),
        );
        let mut line = format!("{} × {} px", whole.width(), whole.height());
        if !note.is_empty() {
            line = format!("{line} · {note}");
        }
        Self {
            title,
            line,
            source: source.to_path_buf(),
            stem: format!("{stem}-{suffix}"),
            png,
            shown: pixels(&shown),
            whole: pixels(&whole),
        }
    }
}

fn pixels(picture: &RgbaImage) -> SharedPixelBuffer<Rgba8Pixel> {
    SharedPixelBuffer::clone_from_slice(picture.as_raw(), picture.width(), picture.height())
}

/// Shows the picture made, after those not saved yet and once no other dialog is open.
pub(super) fn show(ui: &Main, made: Made) {
    let dialog = ui.global::<MadePicture>();
    ui.set_browser_status(format!("{}: not saved yet.", made.title).into());
    let waiting = dialog.get_waiting();
    let Some(waiting) = waiting.as_any().downcast_ref::<VecModel<MadeRow>>() else {
        return;
    };
    waiting.push(MadeRow {
        title: made.title.into(),
        line: made.line.into(),
        shown: Image::from_rgba8(made.shown),
        whole: Image::from_rgba8(made.whole),
        source: made.source.to_string_lossy().as_ref().into(),
        stem: made.stem.into(),
        png: made.png,
    });
    if waiting.row_count() == 1 {
        offer(ui);
    }
}

/// Offers the first picture that waits in the format it was made for.
fn offer(ui: &Main) {
    let dialog = ui.global::<MadePicture>();
    if let Some(first) = dialog.get_waiting().row_data(0) {
        dialog.set_format(i32::from(first.png));
    }
    dialog.set_status("".into());
}

/// Lets go of the first picture, which may take a hundred megabytes, and goes on to the next.
fn forget(ui: &Main) {
    let waiting = ui.global::<MadePicture>().get_waiting();
    if let Some(waiting) = waiting.as_any().downcast_ref::<VecModel<MadeRow>>()
        && waiting.row_count() > 0
    {
        waiting.remove(0);
    }
    offer(ui);
    ui.invoke_made_gone();
}

pub(super) fn wire(ui: &Main, state: &Rc<RefCell<Library>>) {
    let dialog = ui.global::<MadePicture>();
    dialog.set_waiting(ModelRc::new(VecModel::default()));
    let weak = ui.as_weak();
    dialog.on_discard(move || {
        if let Some(ui) = weak.upgrade() {
            ui.set_browser_status("The picture was not saved.".into());
            forget(&ui);
        }
    });
    let job = Job::default();
    let weak = ui.as_weak();
    dialog.on_save(move || {
        let Some(ui) = weak.upgrade() else { return };
        let dialog = ui.global::<MadePicture>();
        let first = dialog.get_waiting().row_data(0);
        let Some((first, picture)) = first.and_then(|it| Some((it.clone(), it.whole.to_rgba8()?)))
        else {
            return;
        };
        let source = PathBuf::from(first.source.as_str());
        let stem = first.stem.to_string();
        let png = dialog.get_format() == 1;
        job.start(&ui, "viewer-save-made", say, move |_, report| {
            thumbnails::wait_while_held();
            let extension = if png { "png" } else { "jpg" };
            let folder = source.parent().unwrap_or(Path::new(""));
            let suggested = files::free_name_in(folder, &stem, extension);
            let Some(target) = files::choose_new(extension, &suggested)? else {
                return Ok("Not saved yet.".into());
            };
            write(&picture, png, &target, &source, report)
        });
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    dialog.on_saved(move |path| {
        if let Some(ui) = weak.upgrade() {
            library.borrow_mut().list_new(&ui, path.as_str().into());
        }
    });
}

fn say(ui: &Main, busy: bool, line: &str) {
    let dialog = ui.global::<MadePicture>();
    dialog.set_busy(busy);
    dialog.set_status(line.into());
}

/// Writes the picture as the new file `target`, never over the file `source` it was made of, and
/// has the window close.
fn write(
    picture: &SharedPixelBuffer<Rgba8Pixel>,
    png: bool,
    target: &Path,
    source: &Path,
    report: &Report,
) -> Result<String, String> {
    report.line("Saving…".into());
    let whole = RgbaImage::from_raw(
        picture.width(),
        picture.height(),
        picture.as_bytes().to_vec(),
    )
    .ok_or("The picture does not read whole.")?;
    let whole = DynamicImage::ImageRgba8(whole);
    let clear = whole
        .as_rgba8()
        .is_some_and(|whole| whole.pixels().any(|pixel| pixel.0[3] < 255));
    let mut bytes = std::io::Cursor::new(Vec::new());
    if png && clear {
        whole.write_to(&mut bytes, image::ImageFormat::Png)
    } else if png {
        DynamicImage::ImageRgb8(whole.into_rgb8()).write_to(&mut bytes, image::ImageFormat::Png)
    } else {
        // What is see-through is white in a JPEG.
        let laid = crate::media::edit::flatten(&whole, [255, 255, 255]).into_rgb8();
        JpegEncoder::new_with_quality(&mut bytes, QUALITY).encode_image(&laid)
    }
    .map_err(|error| error.to_string())?;
    thumbnails::wait_while_held();
    files::publish_copy(target, bytes.get_ref(), source)?;
    let path = target.to_path_buf();
    report.show(move |ui| {
        let dialog = ui.global::<MadePicture>();
        ui.set_browser_status(format!("Saved {}.", path.display()).into());
        dialog.invoke_saved(path.to_string_lossy().as_ref().into());
        dialog.set_busy(false);
        forget(ui);
    });
    // The window shows the next picture by now, which nothing was said of.
    Ok(String::new())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspaces::viewer::library::jobs::gathered;
    use image::Rgba;

    #[test]
    fn a_picture_made_is_written_where_asked_and_never_over_another_file() {
        let folder = files::scratch_folder("made");
        let source = folder.join("beach.png");
        std::fs::write(&source, b"the photo it was made of").unwrap();
        // The left half is clear.
        let picture = RgbaImage::from_fn(1200, 30, |x, _| {
            Rgba(if x < 600 { [0; 4] } else { [10, 200, 30, 255] })
        });
        let made = Made::new("Panorama", &source, "panorama", &picture.into(), true, "2");
        assert_eq!(made.line, "1200 × 30 px · 2");
        assert_eq!(made.stem, "beach-panorama");
        assert_eq!((made.shown.width(), made.whole.width()), (1000, 1200));
        let (report, _) = gathered();
        let write = |png, target: &Path| write(&made.whole, png, target, &source, &report);
        let (png, jpeg) = (folder.join("new.png"), folder.join("new.jpg"));
        write(true, &png).unwrap();
        write(false, &jpeg).unwrap();
        let png = image::open(png).unwrap();
        assert!(png.color().has_alpha());
        assert_eq!(png.to_rgba8().get_pixel(0, 0).0[3], 0);
        let whole = image::open(&jpeg).unwrap().to_rgb8();
        assert!(whole.get_pixel(5, 5).0.iter().all(|value| *value > 250));
        // A name that is taken, and the file it was made of, stay as they were.
        assert!(write(false, &jpeg).is_err());
        assert!(write(true, &source).is_err());
        assert_eq!(std::fs::read(&source).unwrap(), b"the photo it was made of");
        std::fs::remove_dir_all(folder).unwrap();
    }
}
