//! File, Print… where the desktop's print dialog is not there or does not open: Medley's own
//! small dialog (printer, copies, paper, orientation) and CUPS, which prints the PDF.
use super::io::{PrintJob, Request};
use super::{Library, Main};
use crate::media::pdf::Page;
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};
use std::{cell::RefCell, rc::Rc};

/// The papers offered, in millimetres: A4, Letter, A5, A3 and the 10 × 15 cm photo paper.
const PAPERS: [(f64, f64); 5] = [
    (210.0, 297.0),
    (215.9, 279.4),
    (148.0, 210.0),
    (297.0, 420.0),
    (101.6, 152.4),
];

impl Library {
    /// Keeps the photo and shows Medley's print dialog with the printers CUPS knows.
    pub(super) fn offer_print(
        &mut self,
        ui: &Main,
        job: PrintJob,
        printers: Result<Vec<String>, String>,
        why: &str,
    ) {
        self.printing = Some(job);
        let note = match &printers {
            Ok(_) => format!("{why} Medley prints through CUPS instead."),
            Err(problem) => format!("{why} {problem}"),
        };
        let printers: Vec<SharedString> = printers
            .unwrap_or_default()
            .into_iter()
            .map(SharedString::from)
            .collect();
        ui.set_print_printers(ModelRc::new(VecModel::from(printers)));
        ui.set_print_printer(0);
        ui.set_print_note(note.into());
        ui.invoke_show_print();
    }
}

/// The page of paper `paper` (an index of `PAPERS`) turned as `orientation` says: 0 by the
/// photo's shape, 1 portrait, 2 landscape. The photo paper takes small margins.
fn page_for(paper: usize, orientation: i32, width: u32, height: u32) -> Option<Page> {
    let (w, h) = *PAPERS.get(paper)?;
    let margin = if paper == 4 { 3.0 } else { 10.0 };
    let page = Page::from_mm(w, h, [margin; 4])?;
    let landscape = match orientation {
        1 => false,
        2 => true,
        _ => width > height,
    };
    Some(if landscape { page.landscape() } else { page })
}

pub(super) fn wire(ui: &Main, state: &Rc<RefCell<Library>>) {
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_print_here(move || {
        let Some(ui) = weak.upgrade() else { return };
        let mut library = library.borrow_mut();
        let Some(job) = library.printing.take() else {
            return;
        };
        let printer = usize::try_from(ui.get_print_printer())
            .ok()
            .and_then(|at| ui.get_print_printers().row_data(at));
        let page = usize::try_from(ui.get_print_paper())
            .ok()
            .and_then(|paper| page_for(paper, ui.get_print_orientation(), job.width, job.height));
        let (Some(printer), Some(page)) = (printer, page) else {
            ui.set_browser_status("Choose a printer and a paper first.".into());
            return;
        };
        let copies = u32::try_from(ui.get_print_copies())
            .unwrap_or(1)
            .clamp(1, 99);
        ui.set_browser_status(format!("Sending the photo to {printer}…").into());
        library.send(
            &ui,
            Request::PrintThrough(job, printer.to_string(), copies, page),
        );
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_print_cancel(move || {
        library.borrow_mut().printing = None;
        if let Some(ui) = weak.upgrade() {
            ui.set_browser_status("Printing was cancelled.".into());
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_paper_turns_by_the_photo_or_as_chosen() {
        let a4 = page_for(0, 0, 3000, 4000).unwrap_or(Page::A4);
        assert!(a4.width < a4.height, "a portrait photo on a portrait page");
        let wide = page_for(0, 0, 4000, 3000).unwrap_or(Page::A4);
        assert!(wide.width > wide.height, "a landscape photo turns the page");
        let chosen = page_for(0, 1, 4000, 3000).unwrap_or(Page::A4);
        assert!(chosen.width < chosen.height, "portrait as chosen");
        let photo = page_for(4, 0, 3000, 4000).unwrap_or(Page::A4);
        assert!((photo.width - 101.6 * 72.0 / 25.4).abs() < 0.01);
        assert!(page_for(9, 0, 1, 1).is_none());
    }
}
