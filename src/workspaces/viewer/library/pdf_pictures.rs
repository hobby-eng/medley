//! Pictures and PDFs one into the other: Save pages as pictures… draws a PDF's pages through
//! Poppler into the file or the folder the person chooses, and Make PDF from photos… puts the
//! chosen photos into one PDF, a page each, which opens to look at before it is saved. Neither changes a file it reads, and nothing is read or
//! written while StegoCode is open.
use super::{
    Library, Main,
    io::thumbnails,
    jobs::{Job, Report},
};
use crate::files;
use crate::media::pdf::{self, Layout, Page, Photo};
#[cfg(feature = "books")]
use crate::workspaces::viewer::PdfPages;
use crate::workspaces::viewer::PhotosPdf;
use slint::ComponentHandle;
#[cfg(feature = "books")]
use std::path::Path;
use std::{
    cell::RefCell,
    path::PathBuf,
    rc::Rc,
    sync::atomic::{AtomicBool, Ordering},
};

/// The most photos one PDF takes.
const MOST_PHOTOS: usize = 500;
/// The longer side of a photo in the PDF, at most.
const PHOTO_SIDE: u32 = 4000;
/// The most bytes of pictures one PDF holds, so that it is made within memory.
const MOST_BYTES: usize = 600 * 1024 * 1024;

impl Library {
    /// Fills Save pages as pictures… for the PDF chosen and opens it.
    #[cfg(feature = "books")]
    pub(super) fn show_pdf_pages(&self, ui: &Main) {
        let Some(path) = self.selected.clone() else {
            return;
        };
        let dialog = ui.global::<PdfPages>();
        dialog.set_name(files::label(&path).into());
        let pages = crate::platform::books::pdf_info(&path)
            .ok()
            .and_then(|info| info.pages)
            .unwrap_or(0);
        dialog.set_pages(i32::try_from(pages).unwrap_or(i32::MAX));
        dialog.set_status("".into());
        ui.invoke_show_pdf_pages();
    }

    /// Fills Make PDF from photos… for the photos chosen and opens it.
    pub(super) fn show_photos_pdf(&self, ui: &Main) {
        let photos = self
            .targets()
            .into_iter()
            .filter(|p| files::is_photo(p))
            .count();
        let dialog = ui.global::<PhotosPdf>();
        dialog.set_photos(i32::try_from(photos).unwrap_or(i32::MAX));
        dialog.set_status("".into());
        ui.invoke_show_photos_pdf();
    }
}

/// Connects both dialogs.
pub(super) fn wire(ui: &Main, state: &Rc<RefCell<Library>>) {
    #[cfg(feature = "books")]
    {
        let job = Rc::new(Job::default());
        let dialog = ui.global::<PdfPages>();
        let stopping = job.clone();
        dialog.on_stop(move || stopping.stop());
        let (weak, library) = (ui.as_weak(), state.clone());
        dialog.on_start(move || {
            let Some(ui) = weak.upgrade() else { return };
            let dialog = ui.global::<PdfPages>();
            let Some(path) = library.borrow().selected.clone() else {
                return;
            };
            let chosen = dialog.get_chosen().to_string();
            let png = dialog.get_format() == 1;
            let dpi = [72, 150, 300][usize::try_from(dialog.get_sharpness()).unwrap_or(1).min(2)];
            job.start(&ui, "viewer-pdf-pages", show_pages, move |stop, report| {
                let extension = if png { "png" } else { "jpg" };
                let pages = pages_of(&path, &chosen)?;
                // One page is a picture with a name of its own, several go into a folder.
                let target = if let [page] = pages[..] {
                    files::choose_new(
                        extension,
                        &files::free_name(&path, &format!("page-{page:03}"), extension),
                    )?
                } else {
                    files::choose(files::role::PAGES, 0)?
                        .into_iter()
                        .next()
                        .map(PathBuf::from)
                };
                let Some(target) = target else {
                    return Ok("Nothing was saved.".into());
                };
                save_pages(&path, &pages, png, dpi, &target, stop, &|line| {
                    report.line(line);
                })
            });
        });
    }
    let job = Rc::new(Job::default());
    let dialog = ui.global::<PhotosPdf>();
    let stopping = job.clone();
    dialog.on_stop(move || stopping.stop());
    let (weak, library) = (ui.as_weak(), state.clone());
    dialog.on_start(move || {
        let Some(ui) = weak.upgrade() else { return };
        let dialog = ui.global::<PhotosPdf>();
        let photos: Vec<PathBuf> = library
            .borrow()
            .targets()
            .into_iter()
            .filter(|p| files::is_photo(p))
            .collect();
        let point = |mm: f64| mm * 72.0 / 25.4;
        let margin = [0.0, point(10.0), point(20.0)]
            [usize::try_from(dialog.get_margins()).unwrap_or(1).min(2)];
        let page = |width, height| Page {
            width,
            height,
            margins: [margin; 4],
        };
        let paper = match dialog.get_page() {
            1 => Some(page(612.0, 792.0)),
            2 => None,
            _ => Some(page(Page::A4.width, Page::A4.height)),
        };
        let layout = match (paper, dialog.get_turn()) {
            (None, _) => Layout::OwnSize { dpi: 150.0 },
            (Some(paper), true) => Layout::Turned(paper),
            (Some(paper), false) => Layout::On(paper),
        };
        job.start(
            &ui,
            "viewer-photos-pdf",
            show_photos,
            move |stop, report| make_pdf(&photos, layout, stop, report),
        );
    });
}

#[cfg(feature = "books")]
fn show_pages(ui: &Main, busy: bool, line: &str) {
    let dialog = ui.global::<PdfPages>();
    dialog.set_busy(busy);
    dialog.set_status(line.into());
}

fn show_photos(ui: &Main, busy: bool, line: &str) {
    let dialog = ui.global::<PhotosPdf>();
    dialog.set_busy(busy);
    dialog.set_status(line.into());
}

/// The pages of the PDF that `chosen` names, such as 1-3, 5; all when it is empty.
#[cfg(feature = "books")]
fn pages_of(path: &Path, chosen: &str) -> Result<Vec<usize>, String> {
    thumbnails::wait_while_held();
    let count = crate::platform::books::pdf_info(path)?
        .pages
        .ok_or("The PDF does not say how many pages it has.")?;
    pdf::pages_named(chosen, count)
}

/// Draws these pages of the PDF: one into the new file `target`, several into a new folder in
/// the folder `target`.
#[cfg(feature = "books")]
fn save_pages(
    path: &Path,
    pages: &[usize],
    png: bool,
    dpi: u32,
    target: &Path,
    stop: &AtomicBool,
    say: &dyn Fn(String),
) -> Result<String, String> {
    thumbnails::wait_while_held();
    let stopped = || stop.load(Ordering::Relaxed) || thumbnails::held();
    // The folder is made with the first page, so a stop before it leaves none.
    let mut folder: Option<PathBuf> = None;
    let extension = if png { "png" } else { "jpg" };
    for (done, &page) in pages.iter().enumerate() {
        let stopped_here = || {
            format!(
                "Stopped: {done} of {} pages were saved{}.",
                pages.len(),
                folder
                    .as_ref()
                    .map_or_else(String::new, |f| format!(" in {}", files::label(f)))
            )
        };
        if stopped() {
            return Err(stopped_here());
        }
        say(format!(
            "Saving page {page} ({} of {})…",
            done + 1,
            pages.len()
        ));
        let drawn = crate::platform::books::pdf_page_at(path, page, dpi)?;
        let bytes = if png {
            drawn
        } else {
            let picture = image::load_from_memory(&drawn)
                .map_err(|e| format!("Page {page} could not be drawn: {e}"))?
                .to_rgb8();
            let mut jpeg = Vec::new();
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 90)
                .encode_image(&picture)
                .map_err(|e| format!("Page {page} could not be written: {e}"))?;
            jpeg
        };
        // StegoCode may have opened while the page was drawn: nothing is written then.
        if stopped() {
            return Err(stopped_here());
        }
        if pages.len() == 1 {
            files::publish_copy(target, &bytes, path)?;
            return Ok(format!("Saved page {page} as {}.", target.display()));
        }
        let into = match &folder {
            Some(folder) => folder.clone(),
            None => folder.insert(new_folder(target, path)?).clone(),
        };
        files::publish_copy(
            &into.join(format!("page-{page:03}.{extension}")),
            &bytes,
            path,
        )?;
    }
    let folder = folder.ok_or("No page was saved.")?;
    Ok(format!(
        "Saved {} pages in the new folder {}.",
        pages.len(),
        folder.display()
    ))
}

/// A new, empty folder in `parent` named after the PDF: book-pages, else book-pages-2 and on.
#[cfg(feature = "books")]
fn new_folder(parent: &Path, path: &Path) -> Result<PathBuf, String> {
    let stem = path
        .file_stem()
        .map_or_else(|| "pages".into(), |s| s.to_string_lossy().into_owned());
    for n in 1..1000 {
        let folder = if n == 1 {
            parent.join(format!("{stem}-pages"))
        } else {
            parent.join(format!("{stem}-pages-{n}"))
        };
        match std::fs::create_dir(&folder) {
            Ok(()) => return Ok(folder),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(format!("{}: {e}", files::label(&folder))),
        }
    }
    Err("No free folder name was found there.".into())
}

/// Puts the photos into one PDF, a page each, and opens it as a draft to look at: Save as…
/// offers the first photo's folder and name.
fn make_pdf(
    photos: &[PathBuf],
    layout: Layout,
    stop: &AtomicBool,
    report: &Report,
) -> Result<String, String> {
    thumbnails::wait_while_held();
    let stopped = || stop.load(Ordering::Relaxed) || thumbnails::held();
    let first = photos.first().ok_or("Choose photos first.")?;
    if photos.len() > MOST_PHOTOS {
        return Err(format!(
            "A PDF takes up to {MOST_PHOTOS} photos; choose fewer."
        ));
    }
    let mut pages = Vec::with_capacity(photos.len());
    let mut held = 0;
    for (done, path) in photos.iter().enumerate() {
        if stopped() {
            return Err("Stopped: no PDF was written.".into());
        }
        report.line(format!("Adding photo {} of {}…", done + 1, photos.len()));
        let picture = super::io::read_upright(path, PHOTO_SIDE)?;
        let mut jpeg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 90)
            .encode_image(&picture)
            .map_err(|e| format!("{}: {e}", files::label(path)))?;
        held += jpeg.len();
        if held > MOST_BYTES {
            return Err("These photos make a PDF too large to write at once: choose fewer.".into());
        }
        pages.push((jpeg, picture.width(), picture.height()));
    }
    let photos: Vec<Photo<'_>> = pages
        .iter()
        .map(|(jpeg, width, height)| Photo {
            jpeg,
            width: *width,
            height: *height,
            grey: false,
        })
        .collect();
    let bytes =
        pdf::photos_pdf(&photos, layout).ok_or("The page has no room inside its margins.")?;
    if stopped() {
        return Err("Stopped: no PDF was written.".into());
    }
    let suggested = files::free_name(first, "photos", "pdf");
    let pages = if photos.len() == 1 {
        "1 page".to_owned()
    } else {
        format!("{} pages", photos.len())
    };
    deliver(&bytes, first, suggested, &pages, report)
}

/// The PDF made: opened as a draft to look at, where the reader shows it.
#[cfg(feature = "books")]
use super::jobs::Draft;

#[cfg(feature = "books")]
fn deliver(
    bytes: &[u8],
    _first: &std::path::Path,
    suggested: PathBuf,
    pages: &str,
    report: &Report,
) -> Result<String, String> {
    let stem = suggested
        .file_stem()
        .map_or_else(|| "photos".into(), |s| s.to_string_lossy().into_owned());
    let draft = files::write_draft(&stem, "pdf", bytes)?;
    report.open(Draft {
        path: draft,
        suggested,
        original: None,
    });
    Ok(format!(
        "Made a PDF of {pages}: it is open to look at; Save as… chooses where it goes."
    ))
}

/// The PDF made, where no reader shows it: Save as… asks at once where it goes.
#[cfg(not(feature = "books"))]
fn deliver(
    bytes: &[u8],
    first: &std::path::Path,
    suggested: PathBuf,
    pages: &str,
    _report: &Report,
) -> Result<String, String> {
    let Some(chosen) = files::choose_new_kind("pdf", "PDF document", &suggested)? else {
        return Ok("No PDF was saved.".into());
    };
    files::publish_copy(&chosen, bytes, first)?;
    Ok(format!("Saved the PDF of {pages} as {}.", chosen.display()))
}

#[cfg(all(test, feature = "books"))]
mod tests {
    use super::*;

    #[test]
    fn pages_go_into_a_new_folder_and_photos_into_one_pdf() {
        let folder = files::scratch_folder("pdf-pictures");
        let book = folder.join("book.pdf");
        std::fs::write(&book, pdf::blank_page(200.0, 100.0)).unwrap();
        let stop = AtomicBool::new(false);
        // Poppler draws the page where it is installed.
        if std::path::Path::new("/usr/bin/pdftoppm").is_file() {
            assert_eq!(pages_of(&book, "").unwrap(), [1]);
            assert!(pages_of(&book, "2").is_err());
            // One page goes into the file chosen, and never over one that is there.
            let chosen = folder.join("chosen.jpg");
            let save = |pages: &[usize], png, target: &Path| {
                save_pages(&book, pages, png, 72, target, &stop, &|_| {})
            };
            let said = save(&[1], false, &chosen).unwrap();
            assert!(said.contains("page 1"), "{said}");
            assert!(chosen.is_file());
            assert!(save(&[1], false, &chosen).is_err());
        }
        let photo = folder.join("photo.png");
        image::RgbImage::new(60, 30).save(&photo).unwrap();
        let (report, drafts) = super::super::jobs::gathered();
        let said = make_pdf(
            &[photo.clone(), photo.clone()],
            Layout::Turned(Page::A4),
            &stop,
            &report,
        )
        .unwrap();
        assert!(said.contains("2 pages"), "{said}");
        // The PDF is a draft to look at, not a file beside the photos.
        assert!(!folder.join("photo-photos.pdf").exists());
        let drafts = drafts();
        let [draft] = drafts.as_slice() else {
            panic!("one draft: {drafts:?}");
        };
        assert!(files::is_draft(draft));
        let made = std::fs::read(draft).unwrap();
        std::fs::remove_file(draft).unwrap();
        assert_eq!(
            lopdf::Document::load_mem(&made).unwrap().get_pages().len(),
            2
        );
        if std::path::Path::new("/usr/bin/pdftoppm").is_file() {
            // Several pages go into a new folder in the one chosen; a second time leaves the
            // first.
            let two = folder.join("two.pdf");
            std::fs::write(&two, &made).unwrap();
            for name in ["two-pages", "two-pages-2"] {
                save_pages(&two, &[1, 2], true, 72, &folder, &stop, &|_| {}).unwrap();
                for page in ["page-001.png", "page-002.png"] {
                    assert!(folder.join(name).join(page).is_file(), "{name}/{page}");
                }
            }
        }
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
