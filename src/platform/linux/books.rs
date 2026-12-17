//! Book pages on Linux that need a system program: PDF through Poppler's `pdfinfo` and
//! `pdftoppm`, DjVu through DjVuLibre's `djvused` and `ddjvu`, and RAR comic archives through
//! `unrar`. Each runs by absolute path with no terminal, in a process group of its own, gets the
//! book's absolute path, numbers and, for unrar, the names its own listing gave as its
//! arguments, and writes its answer to Medley through a
//! pipe, read up to a limit within a deadline; one that takes longer is stopped. The programs
//! read the book file and nothing else of Medley's.
use super::desktop::detached;
use std::io::Read;
use std::path::Path;
use std::process::Stdio;
use std::time::{Duration, Instant};

const PDFINFO: &str = "/usr/bin/pdfinfo";
const PDFTOPPM: &str = "/usr/bin/pdftoppm";
const DJVUSED: &str = "/usr/bin/djvused";
const DDJVU: &str = "/usr/bin/ddjvu";
const UNRAR: &str = "/usr/bin/unrar";
/// How long one page or listing may take.
const DEADLINE: Duration = Duration::from_secs(30);
/// The most a program may answer: a page drawn at a reading size, or a list of names.
const LIMIT: u64 = 96 * 1024 * 1024;

/// Runs a program and returns what it wrote, or why it failed.
fn run(program: &str, arguments: &[&std::ffi::OsStr], missing: &str) -> Result<Vec<u8>, String> {
    if !Path::new(program).is_file() {
        return Err(missing.into());
    }
    let mut child = detached(program)
        .args(arguments)
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| format!("{program} could not start: {e}"))?;
    let mut stdout = child.stdout.take().ok_or("No output.")?;
    let reader = std::thread::Builder::new()
        .name("viewer-book-page".into())
        .spawn(move || {
            let mut bytes = Vec::new();
            let read = (&mut stdout).take(LIMIT + 1).read_to_end(&mut bytes);
            read.map(|_| bytes)
        })
        .map_err(|e| e.to_string())?;
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() > DEADLINE => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("The page took too long to draw.".into());
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(error.to_string());
            }
        }
    };
    let bytes = reader
        .join()
        .map_err(|_| "The page could not be read.".to_owned())?
        .map_err(|e| e.to_string())?;
    if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > LIMIT {
        return Err("The page is larger than Medley draws.".into());
    }
    if !status.success() {
        return Err(format!("The book could not be read ({status})."));
    }
    Ok(bytes)
}

fn absolute(path: &Path) -> Result<&std::ffi::OsStr, String> {
    // An absolute path can never read as an option.
    if path.is_absolute() {
        Ok(path.as_os_str())
    } else {
        Err("The book's path is not absolute.".into())
    }
}

const NO_POPPLER: &str = "PDF pages need Poppler's tools: install poppler-utils.";
const NO_DJVULIBRE: &str = "DjVu pages need DjVuLibre's tools: install djvulibre-bin.";
const NO_UNRAR: &str = "RAR comic books need unrar: install unrar.";

/// The number of pages of a PDF.
pub fn pdf_pages(path: &Path) -> Result<usize, String> {
    let text = run(PDFINFO, &[absolute(path)?], NO_POPPLER)?;
    String::from_utf8_lossy(&text)
        .lines()
        .find_map(|line| line.strip_prefix("Pages:"))
        .and_then(|count| count.trim().parse().ok())
        .ok_or_else(|| "The PDF does not say how many pages it has.".into())
}

/// Page `page` (from 1) of a PDF as a PNG file `width` pixels wide.
pub fn pdf_page(path: &Path, page: usize, width: u32) -> Result<Vec<u8>, String> {
    let page = page.to_string();
    let width = width.to_string();
    let arguments: [&std::ffi::OsStr; 9] = [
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
    run(PDFTOPPM, &all, NO_POPPLER)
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
    run(
        DDJVU,
        &[
            "-format=tiff".as_ref(),
            page.as_ref(),
            size.as_ref(),
            absolute(path)?,
            "-".as_ref(),
        ],
        NO_DJVULIBRE,
    )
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
    run(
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
    )
}
