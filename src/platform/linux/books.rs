//! Book pages on Linux that need a system program: PDF through Poppler's `pdfinfo` and
//! `pdftoppm`, DjVu through DjVuLibre's `djvused` and `ddjvu`, and RAR comic archives through
//! `unrar`. Each runs by absolute path with no terminal, in a process group of its own, gets the
//! book's absolute path, numbers and, for unrar, the names its own listing gave as its
//! arguments, and writes its answer to Medley through a
//! pipe, read up to a limit within a deadline; one that takes longer is stopped. The programs
//! read the book file and nothing else of Medley's.
use super::tools::{absolute, run};
use std::path::Path;

const PDFINFO: &str = "/usr/bin/pdfinfo";
const PDFTOPPM: &str = "/usr/bin/pdftoppm";
const DJVUSED: &str = "/usr/bin/djvused";
const DDJVU: &str = "/usr/bin/ddjvu";
const UNRAR: &str = "/usr/bin/unrar";
const NO_POPPLER: &str = "PDF pages need Poppler's tools: install poppler-utils.";
const NO_DJVULIBRE: &str = "DjVu pages need DjVuLibre's tools: install djvulibre-bin.";
const NO_UNRAR: &str = "RAR comic books need unrar: install unrar.";

/// What a PDF says about itself, through `pdfinfo`.
pub fn pdf_info(path: &Path) -> Result<crate::media::books::PdfInfo, String> {
    let text = run(PDFINFO, &[absolute(path)?], NO_POPPLER)?;
    Ok(crate::media::books::PdfInfo::read(
        &String::from_utf8_lossy(&text),
    ))
}

/// Page `page` (from 1) of a PDF as a PNG file `width` pixels wide: the part of it shown, its
/// crop box, as other readers show it.
pub fn pdf_page(path: &Path, page: usize, width: u32) -> Result<Vec<u8>, String> {
    let page = page.to_string();
    let width = width.to_string();
    let arguments: [&std::ffi::OsStr; 10] = [
        "-cropbox".as_ref(),
        "-f".as_ref(),
        page.as_ref(),
        "-l".as_ref(),
        page.as_ref(),
        "-singlefile".as_ref(),
        "-png".as_ref(),
        "-scale-to-x".as_ref(),
        width.as_ref(),
        "-scale-to-y".as_ref(),
    ];
    let mut all: Vec<&std::ffi::OsStr> = arguments.to_vec();
    all.extend(["-1".as_ref(), absolute(path)?]);
    Ok(run(PDFTOPPM, &all, NO_POPPLER)?)
}

/// Page `page` (from 1) of a PDF as a PNG file at `dpi` dots an inch: the part of it shown.
pub fn pdf_page_at(path: &Path, page: usize, dpi: u32) -> Result<Vec<u8>, String> {
    let page = page.to_string();
    let dpi = dpi.to_string();
    let arguments: [&std::ffi::OsStr; 9] = [
        "-cropbox".as_ref(),
        "-f".as_ref(),
        page.as_ref(),
        "-l".as_ref(),
        page.as_ref(),
        "-singlefile".as_ref(),
        "-png".as_ref(),
        "-r".as_ref(),
        dpi.as_ref(),
    ];
    let mut all: Vec<&std::ffi::OsStr> = arguments.to_vec();
    all.push(absolute(path)?);
    Ok(run(PDFTOPPM, &all, NO_POPPLER)?)
}

/// The number of pages of a DjVu book.
pub fn djvu_pages(path: &Path) -> Result<usize, String> {
    let text = run(
        DJVUSED,
        &["-e".as_ref(), "n".as_ref(), absolute(path)?],
        NO_DJVULIBRE,
    )?;
    String::from_utf8_lossy(&text)
        .trim()
        .parse()
        .map_err(|_| "The DjVu book does not say how many pages it has.".into())
}

/// Page `page` (from 1) of a DjVu book as a TIFF file at most `width` pixels wide.
pub fn djvu_page(path: &Path, page: usize, width: u32) -> Result<Vec<u8>, String> {
    let page = format!("-page={page}");
    let size = format!("-size={width}x{}", width.saturating_mul(4));
    Ok(run(
        DDJVU,
        &[
            "-format=tiff".as_ref(),
            page.as_ref(),
            size.as_ref(),
            absolute(path)?,
            "-".as_ref(),
        ],
        NO_DJVULIBRE,
    )?)
}

/// The names of the files in a RAR archive.
pub fn rar_names(path: &Path) -> Result<Vec<String>, String> {
    let text = run(
        UNRAR,
        &[
            "lb".as_ref(),
            "-p-".as_ref(),
            "-cfg-".as_ref(),
            "--".as_ref(),
            absolute(path)?,
        ],
        NO_UNRAR,
    )?;
    Ok(String::from_utf8_lossy(&text)
        .lines()
        .map(str::to_owned)
        .filter(|name| !name.is_empty())
        .collect())
}

/// One file of a RAR archive.
pub fn rar_file(path: &Path, name: &str) -> Result<Vec<u8>, String> {
    Ok(run(
        UNRAR,
        &[
            "p".as_ref(),
            "-inul".as_ref(),
            "-p-".as_ref(),
            // A name starting with `@` is never read as a list of names, and no settings file
            // adds switches.
            "-@".as_ref(),
            "-cfg-".as_ref(),
            "--".as_ref(),
            absolute(path)?,
            name.as_ref(),
        ],
        NO_UNRAR,
    )?)
}
