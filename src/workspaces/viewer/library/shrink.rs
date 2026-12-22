//! A PDF's menu, Compress PDF…: a smaller copy of the PDF chosen, made by `media::pdf_compress`
//! on a thread of its own and saved beside it under a free name; the PDF itself never changes.
//! Nothing is read or written while StegoCode is open.
use super::{
    Library, Main,
    io::thumbnails,
    jobs::{Draft, Job, Report},
};
use crate::files;
use crate::media::pdf_compress::{self, Pictures};
use crate::workspaces::viewer::PdfShrink;
use slint::ComponentHandle;
use std::{
    cell::RefCell,
    path::PathBuf,
    rc::Rc,
    sync::atomic::{AtomicBool, Ordering},
};

/// The three picture levels of Smaller pictures.
const LEVELS: [Pictures; 3] = [
    Pictures::Smaller {
        longest: 2000,
        quality: 75,
    },
    Pictures::Smaller {
        longest: 1400,
        quality: 60,
    },
    Pictures::Smaller {
        longest: 1000,
        quality: 50,
    },
];

/// What is asked for.
#[derive(Clone, Copy)]
enum Asked {
    Pictures(Pictures),
    /// No larger than this many bytes.
    Size(u64),
}

impl Library {
    /// Fills Compress PDF… for the PDF chosen and opens it.
    pub(super) fn show_shrink(&self, ui: &Main) {
        let shrink = ui.global::<PdfShrink>();
        let Some(path) = self.selected.clone() else {
            return;
        };
        let size = std::fs::metadata(&path).map_or(0, |m| m.len());
        shrink.set_name(files::label(&path).into());
        shrink.set_size(files::size_text(size).into());
        shrink.set_status("".into());
        ui.invoke_show_compress_pdf();
    }
}

/// Connects Compress PDF…'s window.
pub(super) fn wire(ui: &Main, state: &Rc<RefCell<Library>>) {
    let job = Rc::new(Job::default());
    let shrink = ui.global::<PdfShrink>();
    let stopping = job.clone();
    shrink.on_stop(move || stopping.stop());
    let (weak, library) = (ui.as_weak(), state.clone());
    shrink.on_start(move || {
        let Some(ui) = weak.upgrade() else { return };
        let shrink = ui.global::<PdfShrink>();
        let Some(path) = library.borrow().selected.clone() else {
            shrink.set_status("Choose a PDF first.".into());
            return;
        };
        let size = std::fs::metadata(&path).map_or(0, |m| m.len());
        let value = u64::try_from(shrink.get_value()).unwrap_or(1).max(1);
        let asked = match shrink.get_mode() {
            0 => Asked::Pictures(Pictures::Keep),
            2 => Asked::Size(
                value
                    * if shrink.get_megabytes() {
                        1_048_576
                    } else {
                        1024
                    },
            ),
            3 => Asked::Size(size * (100 - value.min(99)) / 100),
            _ => Asked::Pictures(LEVELS[usize::try_from(shrink.get_level()).unwrap_or(1).min(2)]),
        };
        job.start(&ui, "viewer-pdf-shrink", show, move |stop, report| {
            make(&path, size, asked, stop, report)
        });
    });
}

fn show(ui: &Main, busy: bool, line: &str) {
    let shrink = ui.global::<PdfShrink>();
    shrink.set_busy(busy);
    shrink.set_status(line.into());
}

/// Makes the smaller copy and opens it as a draft to look at, which Save puts in the PDF's
/// place and Save as… where the person chooses; says what came of it.
fn make(
    path: &std::path::Path,
    size: u64,
    asked: Asked,
    stop: &AtomicBool,
    report: &Report,
) -> Result<String, String> {
    thumbnails::wait_while_held();
    let stopped = || stop.load(Ordering::Relaxed) || thumbnails::held();
    let bytes = files::read_document(path, super::books::LARGEST_PDF)?;
    let (made, fits) = match asked {
        Asked::Pictures(pictures) => (pdf_compress::compress(&bytes, pictures)?, true),
        Asked::Size(target) => pdf_compress::compress_to(
            &bytes,
            target,
            &|n| {
                report.line(format!(
                    "Trying step {} of {}…",
                    n + 1,
                    pdf_compress::STEPS.len()
                ))
            },
            &stopped,
        )?,
    };
    if stopped() {
        return Err("The compressing was stopped; no copy was written.".into());
    }
    let new = made.bytes.len() as u64;
    if new >= size {
        return Ok(
            "This PDF is already as small as Medley can make it: no copy was written.".into(),
        );
    }
    let suggested: PathBuf = files::free_name(path, "compressed", "pdf");
    let stem = suggested
        .file_stem()
        .map_or_else(|| "compressed".into(), |s| s.to_string_lossy().into_owned());
    let draft = files::write_draft(&stem, "pdf", &made.bytes)?;
    report.open(Draft {
        path: draft,
        suggested,
        original: Some(path.to_path_buf()),
    });
    let smaller = 100 - new * 100 / size.max(1);
    let mut said = format!(
        "Made it {} → {}, {smaller}% smaller: it is open to look at; Save replaces the PDF, \
         Save as… chooses where the copy goes.",
        files::size_text(size),
        files::size_text(new)
    );
    match made.pictures {
        0 => {}
        1 => said.push_str(" 1 picture was made smaller."),
        n => said.push_str(&format!(" {n} pictures were made smaller.")),
    }
    if !fits {
        said.push_str(
            " The size asked for could not be reached: this is the smallest Medley made.",
        );
    }
    if made.signed {
        said.push_str(" Its digital signature does not hold in the copy.");
    }
    Ok(said)
}
