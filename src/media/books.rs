//! Books for the reading mode: PDF and DjVu pages drawn by the system's programs
//! (`platform::books`), comic archives (CBZ read with `zip`, CBR through `unrar`) whose pictures
//! are the pages in natural name order, and EPUB books whose chapters, in their reading order,
//! are shown as text. Every size read from a book is capped; nothing is written to a book.
use std::io::Read;
use std::path::Path;

/// The most bytes one picture or chapter of an archive may hold.
const ENTRY_LIMIT: u64 = 64 * 1024 * 1024;
/// The most files an archive may list.
const ENTRIES: usize = 20_000;
/// The most characters of one chapter shown.
const TEXT_LIMIT: usize = 200_000;
const PICTURES: &[&str] = &["jpg", "jpeg", "png", "webp", "gif", "bmp"];

/// What kind of book a file is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Pdf,
    Djvu,
    /// A ZIP comic archive.
    Cbz,
    /// A RAR comic archive.
    Cbr,
    Epub,
}

impl Kind {
    pub fn of(path: &Path) -> Option<Self> {
        let extension = path.extension()?.to_str()?.to_ascii_lowercase();
        Some(match extension.as_str() {
            "pdf" => Self::Pdf,
            "djvu" | "djv" => Self::Djvu,
            "cbz" => Self::Cbz,
            "cbr" => Self::Cbr,
            "epub" => Self::Epub,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Pdf => "PDF",
            Self::Djvu => "DjVu",
            Self::Cbz | Self::Cbr => "Comic",
            Self::Epub => "EPUB",
        }
    }
}

/// One page as the reader shows it.
#[derive(Debug)]
pub enum Page {
    Picture(image::RgbaImage),
    Text(String),
}

/// A book opened for reading: what its pages are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Book {
    pub kind: Kind,
    pub pages: usize,
    /// The archive's pictures, or the EPUB's chapters, in reading order.
    pub parts: Vec<String>,
}

/// Opens a book: counts its pages and finds its parts.
pub fn open(path: &Path) -> Result<Book, String> {
    let kind = Kind::of(path).ok_or("Medley does not read this kind of book.")?;
    if !std::fs::metadata(path).is_ok_and(|meta| meta.is_file()) {
        return Err("The book is not a file.".into());
    }
    let (pages, parts) = match kind {
        Kind::Pdf => (crate::platform::books::pdf_pages(path)?, Vec::new()),
        Kind::Djvu => (crate::platform::books::djvu_pages(path)?, Vec::new()),
        Kind::Cbz => {
            let parts = pictures(zip_names(path)?);
            (parts.len(), parts)
        }
        Kind::Cbr => {
            let parts = pictures(crate::platform::books::rar_names(path)?);
            (parts.len(), parts)
        }
        Kind::Epub => {
            let parts = spine(path)?;
            (parts.len(), parts)
        }
    };
    if pages == 0 {
        return Err("The book has no pages Medley can show.".into());
    }
    Ok(Book { kind, pages, parts })
}

/// Page `page`, from 1, drawn `width` pixels wide where it is a picture.
pub fn page(path: &Path, book: &Book, page: usize, width: u32) -> Result<Page, String> {
    if page == 0 || page > book.pages {
        return Err("There is no such page.".into());
    }
    let part = || book.parts.get(page - 1).ok_or("There is no such page.");
    let picture = |bytes: Vec<u8>| -> Result<Page, String> {
        let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
            .with_guessed_format()
            .map_err(|e| e.to_string())?;
        let mut limits = image::Limits::default();
        limits.max_alloc = Some(512 * 1024 * 1024);
        limits.max_image_width = Some(20_000);
        limits.max_image_height = Some(20_000);
        reader.limits(limits);
        let image = reader
            .decode()
            .map_err(|e| format!("The page could not be read: {e}"))?;
        let image = if image.width() > width.saturating_mul(2) {
            image.resize(width, u32::MAX, image::imageops::FilterType::Triangle)
        } else {
            image
        };
        Ok(Page::Picture(image.to_rgba8()))
    };
    match book.kind {
        Kind::Pdf => picture(crate::platform::books::pdf_page(path, page, width)?),
        Kind::Djvu => picture(crate::platform::books::djvu_page(path, page, width)?),
        Kind::Cbz => picture(zip_file(path, part()?)?),
        Kind::Cbr => picture(crate::platform::books::rar_file(path, part()?)?),
        Kind::Epub => {
            let bytes = zip_file(path, part()?)?;
            let mut text = text_of(&String::from_utf8_lossy(&bytes));
            // One text of a whole novel would hold the window while it is laid out.
            if let Some((cut, _)) = text.char_indices().nth(TEXT_LIMIT) {
                text.truncate(cut);
                text.push_str("\n\n[Medley shows the first 200,000 characters of this chapter.]");
            }
            Ok(Page::Text(text))
        }
    }
}

/// The names in a ZIP archive.
fn zip_names(path: &Path) -> Result<Vec<String>, String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let archive =
        zip::ZipArchive::new(file).map_err(|e| format!("The archive could not be read: {e}"))?;
    if archive.len() > ENTRIES {
        return Err("The archive holds more files than Medley reads.".into());
    }
    archive
        .file_names()
        .map(|name| name.map(std::borrow::Cow::into_owned))
        .collect::<Result<_, _>>()
        .map_err(|e| format!("The archive could not be read: {e}"))
}

/// One file of a ZIP archive, at most `ENTRY_LIMIT` bytes.
fn zip_file(path: &Path, name: &str) -> Result<Vec<u8>, String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut archive =
        zip::ZipArchive::new(file).map_err(|e| format!("The archive could not be read: {e}"))?;
    let entry = archive
        .by_name(name)
        .map_err(|e| format!("{name} could not be read: {e}"))?;
    if entry.size() > ENTRY_LIMIT {
        return Err(format!("{name} is larger than Medley reads."));
    }
    let mut bytes = Vec::new();
    entry
        .take(ENTRY_LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("{name} could not be read: {e}"))?;
    if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > ENTRY_LIMIT {
        return Err(format!("{name} is larger than Medley reads."));
    }
    Ok(bytes)
}

/// The pictures among an archive's names, in natural order (page2 before page10); folders,
/// hidden files and macOS's resource folders are left out.
fn pictures(names: Vec<String>) -> Vec<String> {
    let mut pictures: Vec<String> = names
        .into_iter()
        .filter(|name| {
            let lower = name.to_ascii_lowercase();
            let file = lower.rsplit('/').next().unwrap_or(&lower);
            // `*` and `?` would read as wildcards to unrar.
            !lower.starts_with("__macosx/")
                && !file.starts_with('.')
                && !name.contains(['*', '?'])
                && PICTURES
                    .iter()
                    .any(|extension| file.rsplit_once('.').is_some_and(|(_, e)| e == *extension))
        })
        .take(ENTRIES)
        .collect();
    pictures.sort_by(|a, b| natural(a, b));
    pictures
}

/// Compares names with their runs of digits as numbers.
fn natural(a: &str, b: &str) -> std::cmp::Ordering {
    let pieces = |text: &str| -> Vec<(bool, String)> {
        let mut pieces: Vec<(bool, String)> = Vec::new();
        for c in text.chars() {
            let digit = c.is_ascii_digit();
            match pieces.last_mut() {
                Some((was, piece)) if *was == digit => piece.push(c),
                _ => pieces.push((digit, c.to_string())),
            }
        }
        pieces
    };
    let (pa, pb) = (pieces(a), pieces(b));
    for ((da, a), (db, b)) in pa.iter().zip(&pb) {
        let order = if *da && *db {
            let (ta, tb) = (a.trim_start_matches('0'), b.trim_start_matches('0'));
            ta.len().cmp(&tb.len()).then_with(|| ta.cmp(tb))
        } else {
            a.to_lowercase().cmp(&b.to_lowercase())
        };
        if order.is_ne() {
            return order;
        }
    }
    pa.len().cmp(&pb.len()).then_with(|| a.cmp(b))
}

/// The value of attribute `name` in the tag text `tag`.
fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let mut rest = tag;
    while let Some(at) = rest.find(name) {
        let before = rest[..at].chars().last();
        let after = &rest[at + name.len()..];
        let after = after.trim_start();
        if before.is_some_and(char::is_whitespace)
            && let Some(after) = after.strip_prefix('=')
        {
            let after = after.trim_start();
            let quote = after.chars().next().filter(|c| *c == '"' || *c == '\'')?;
            let value = &after[1..];
            return value.find(quote).map(|end| &value[..end]);
        }
        rest = &rest[at + name.len()..];
    }
    None
}

/// The tags named `name` in an XML text, each as its text between `<` and `>`.
fn tags<'a>(xml: &'a str, name: &str) -> Vec<&'a str> {
    let mut found = Vec::new();
    let mut rest = xml;
    while let Some(start) = rest.find('<') {
        let Some(end) = rest[start..].find('>') else {
            break;
        };
        let tag = &rest[start + 1..start + end];
        let tag_name = tag
            .split(|c: char| c.is_whitespace() || c == '/')
            .next()
            .unwrap_or("");
        // `opf:item` and `item` are the same element.
        if tag_name.rsplit(':').next() == Some(name) {
            found.push(tag);
        }
        rest = &rest[start + end + 1..];
    }
    found
}

/// Joins an href to the folder of the file that names it, with `%XX` escapes decoded and `..`
/// steps resolved; an href that leaves the archive is none.
fn join(base: &str, href: &str) -> Option<String> {
    let href = href.split('#').next().unwrap_or(href);
    let mut decoded = Vec::new();
    let bytes = href.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let hex = |b: u8| char::from(b).to_digit(16);
        match (
            bytes[i],
            bytes.get(i + 1).copied().and_then(hex),
            bytes.get(i + 2).copied().and_then(hex),
        ) {
            (b'%', Some(high), Some(low)) => {
                decoded.push(u8::try_from(high * 16 + low).ok()?);
                i += 3;
            }
            (byte, _, _) => {
                decoded.push(byte);
                i += 1;
            }
        }
    }
    let href = String::from_utf8(decoded).ok()?;
    // An href from the root of the archive starts with a slash.
    let mut parts: Vec<&str> = if href.starts_with('/') {
        Vec::new()
    } else {
        base.rsplit_once('/')
            .map(|(folder, _)| folder.split('/').collect())
            .unwrap_or_default()
    };
    for piece in href.split('/') {
        match piece {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            piece => parts.push(piece),
        }
    }
    Some(parts.join("/"))
}

/// An EPUB's chapters in reading order: the container names the package, whose spine lists the
/// manifest's items.
fn spine(path: &Path) -> Result<Vec<String>, String> {
    let container = zip_file(path, "META-INF/container.xml")?;
    let container = String::from_utf8_lossy(&container);
    let package = tags(&container, "rootfile")
        .into_iter()
        .find_map(|tag| attribute(tag, "full-path"))
        .and_then(|path| join("", &entities(path).replace('\\', "/")))
        .ok_or("The EPUB names no package.")?;
    let opf = zip_file(path, &package)?;
    let opf = String::from_utf8_lossy(&opf);
    let items: std::collections::HashMap<&str, String> = tags(&opf, "item")
        .into_iter()
        .filter_map(|tag| Some((attribute(tag, "id")?, entities(attribute(tag, "href")?))))
        .collect();
    let chapters: Vec<String> = tags(&opf, "itemref")
        .into_iter()
        .filter_map(|tag| attribute(tag, "idref"))
        .filter_map(|id| items.get(id))
        .filter_map(|href| join(&package, href))
        .take(ENTRIES)
        .collect();
    if chapters.is_empty() {
        return Err("The EPUB lists no chapters.".into());
    }
    Ok(chapters)
}

/// The text of an XHTML chapter: blocks become paragraphs, scripts and styles go, and the
/// common character references are read.
pub fn text_of(xhtml: &str) -> String {
    let body = xhtml.find("<body").map_or(xhtml, |at| &xhtml[at..]);
    let mut text = String::new();
    let mut rest = body;
    let mut skipping: Option<&str> = None;
    while let Some(start) = rest.find('<') {
        if skipping.is_none() {
            text.push_str(&entities(&rest[..start]));
        }
        // A comment may hold `>`; character data is text as it stands.
        if rest[start..].starts_with("<!--") {
            rest = rest[start..]
                .find("-->")
                .map_or("", |end| &rest[start + end + 3..]);
            continue;
        }
        if let Some(data) = rest[start..].strip_prefix("<![CDATA[") {
            let end = data.find("]]>").unwrap_or(data.len());
            if skipping.is_none() {
                text.push_str(&data[..end]);
            }
            rest = data.get(end + 3..).unwrap_or("");
            continue;
        }
        let Some(end) = rest[start..].find('>') else {
            break;
        };
        let tag = &rest[start + 1..start + end];
        let closing = tag.starts_with('/');
        let name = tag
            .trim_start_matches('/')
            .split(|c: char| c.is_whitespace() || c == '/')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        let name = name.rsplit(':').next().unwrap_or("").to_owned();
        match (skipping, closing) {
            (Some(skipped), true) if skipped == name => skipping = None,
            (Some(_), _) => {}
            (None, false)
                if matches!(name.as_str(), "script" | "style" | "head") && !tag.ends_with('/') =>
            {
                skipping = Some(match name.as_str() {
                    "script" => "script",
                    "style" => "style",
                    _ => "head",
                });
            }
            (None, _) => {
                if matches!(name.as_str(), "td" | "th") && !closing {
                    text.push(' ');
                }
                if matches!(
                    name.as_str(),
                    "p" | "div"
                        | "br"
                        | "h1"
                        | "h2"
                        | "h3"
                        | "h4"
                        | "h5"
                        | "h6"
                        | "li"
                        | "tr"
                        | "blockquote"
                        | "section"
                        | "hr"
                ) && !text.ends_with("\n\n")
                {
                    // A line break is kept apart from the source's own line ends, which are
                    // spaces as in HTML.
                    text.push_str(if name == "br" { "\u{2028}" } else { "\n\n" });
                }
            }
        }
        rest = &rest[start + end + 1..];
    }
    if skipping.is_none() {
        text.push_str(&entities(rest));
    }
    // Runs of spaces from the source's layout become one; paragraphs stay apart.
    let mut tidy = String::with_capacity(text.len());
    for paragraph in text.split("\n\n") {
        let line = paragraph
            .split('\u{2028}')
            .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
            .filter(|line| !line.is_empty())
            .collect::<Vec<_>>()
            .join("\n");
        if !line.is_empty() {
            if !tidy.is_empty() {
                tidy.push_str("\n\n");
            }
            tidy.push_str(&line);
        }
    }
    tidy
}

/// Reads the character references of a text run.
fn entities(text: &str) -> String {
    if !text.contains('&') {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        let after = &rest[at + 1..];
        let Some(end) = after.find(';').filter(|end| *end <= 10) else {
            out.push('&');
            rest = after;
            continue;
        };
        let name = &after[..end];
        let read = match name {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            "mdash" => Some('—'),
            "ndash" => Some('–'),
            "hellip" => Some('…'),
            _ => name
                .strip_prefix("#x")
                .or_else(|| name.strip_prefix("#X"))
                .and_then(|hex| u32::from_str_radix(hex, 16).ok())
                .or_else(|| name.strip_prefix('#').and_then(|n| n.parse().ok()))
                .and_then(char::from_u32),
        };
        match read {
            Some(c) => {
                out.push(c);
                rest = &after[end + 1..];
            }
            None => {
                out.push('&');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    /// A ZIP archive holding these files, stored.
    pub(crate) fn archive(files: &[(&str, &[u8])]) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
        let mut bytes = std::io::Cursor::new(Vec::new());
        let mut zip = zip::ZipWriter::new(&mut bytes);
        for (name, data) in files {
            zip.start_file(*name, zip::write::SimpleFileOptions::default())?;
            zip.write_all(data)?;
        }
        zip.finish()?;
        Ok(bytes.into_inner())
    }

    fn png() -> Result<Vec<u8>, Box<dyn std::error::Error>> {
        let mut bytes = std::io::Cursor::new(Vec::new());
        image::RgbaImage::new(40, 60).write_to(&mut bytes, image::ImageFormat::Png)?;
        Ok(bytes.into_inner())
    }

    #[test]
    fn names_sort_by_their_numbers() {
        let mut names = vec!["p10.png", "p2.png", "P1.png", "p02b.png"];
        names.sort_by(|a, b| natural(a, b));
        assert_eq!(names, ["P1.png", "p2.png", "p02b.png", "p10.png"]);
        let kept = pictures(
            [
                "b/2.jpg",
                "b/10.jpg",
                "notes.txt",
                "__MACOSX/b/._1.jpg",
                "b/.hidden.png",
                "b/1.JPG",
            ]
            .map(String::from)
            .to_vec(),
        );
        assert_eq!(kept, ["b/1.JPG", "b/2.jpg", "b/10.jpg"]);
    }

    #[test]
    fn chapters_read_as_text() {
        let xhtml = "<?xml version='1.0'?><html><head><title>T</title><style>p{}</style></head>\
                     <body><h1>Chapter&#160;One</h1><p>Fish &amp; chips,\n   twice.</p>\
                     <script>x()</script><!-- a > b --><p>A&#x2014;B &bogus; &lt;tag&gt;</p>\
                     <table><tr><td>1</td><td>2</td></tr></table><p><![CDATA[<raw>]]></p></body></html>";
        assert_eq!(
            text_of(xhtml),
            "Chapter One\n\nFish & chips, twice.\n\nA—B &bogus; <tag>\n\n1 2\n\n<raw>"
        );
    }

    #[test]
    fn hrefs_stay_inside_the_archive() {
        assert_eq!(
            join("OEBPS/content.opf", "text/ch%201.xhtml#x").as_deref(),
            Some("OEBPS/text/ch 1.xhtml")
        );
        assert_eq!(join("content.opf", "a.xhtml").as_deref(), Some("a.xhtml"));
        assert_eq!(
            join("OEBPS/content.opf", "../b.xhtml").as_deref(),
            Some("b.xhtml")
        );
        assert_eq!(join("content.opf", "../../etc/passwd"), None);
        assert_eq!(
            join("OEBPS/content.opf", "/OEBPS/x.xhtml").as_deref(),
            Some("OEBPS/x.xhtml")
        );
        assert_eq!(
            join("", "./OEBPS/content.opf").as_deref(),
            Some("OEBPS/content.opf")
        );
    }

    #[test]
    fn comic_archives_and_epubs_open_page_by_page() -> Result<(), Box<dyn std::error::Error>> {
        let mut nonce = [0_u8; 8];
        getrandom::fill(&mut nonce)?;
        let folder =
            std::env::temp_dir().join(format!("medley-books-{:x}", u64::from_le_bytes(nonce)));
        std::fs::create_dir(&folder)?;
        let result = (|| -> Result<(), Box<dyn std::error::Error>> {
            let picture = png()?;
            let comic = folder.join("comic.cbz");
            std::fs::write(
                &comic,
                archive(&[
                    ("p2.png", &picture),
                    ("p10.png", &picture),
                    ("p1.png", &picture),
                ])?,
            )?;
            let book = open(&comic)?;
            assert_eq!(book.pages, 3);
            assert_eq!(book.parts, ["p1.png", "p2.png", "p10.png"]);
            let Page::Picture(first) = page(&comic, &book, 1, 800)? else {
                return Err("not a picture".into());
            };
            assert_eq!((first.width(), first.height()), (40, 60));
            assert!(page(&comic, &book, 4, 800).is_err());
            let epub = folder.join("book.epub");
            std::fs::write(
                &epub,
                archive(&[
                    ("mimetype", b"application/epub+zip"),
                    (
                        "META-INF/container.xml",
                        b"<container><rootfiles><rootfile full-path=\"OEBPS/content.opf\" media-type=\"application/oebps-package+xml\"/></rootfiles></container>",
                    ),
                    (
                        "OEBPS/content.opf",
                        b"<package><manifest><item id=\"c2\" href=\"two.xhtml\" media-type=\"application/xhtml+xml\"/><item id=\"c1\" href=\"one.xhtml\"/></manifest><spine><itemref idref=\"c1\"/><itemref idref=\"c2\"/></spine></package>",
                    ),
                    ("OEBPS/one.xhtml", b"<html><body><p>First</p></body></html>"),
                    ("OEBPS/two.xhtml", b"<html><body><p>Second</p></body></html>"),
                ])?,
            )?;
            let book = open(&epub)?;
            assert_eq!(book.pages, 2);
            let Page::Text(second) = page(&epub, &book, 2, 800)? else {
                return Err("not text".into());
            };
            assert_eq!(second, "Second");
            std::fs::write(folder.join("broken.cbz"), b"not a zip")?;
            assert!(open(&folder.join("broken.cbz")).is_err());
            Ok(())
        })();
        std::fs::remove_dir_all(&folder)?;
        result
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn a_pdf_page_is_drawn_when_poppler_is_there() -> Result<(), Box<dyn std::error::Error>> {
        if !Path::new("/usr/bin/pdftoppm").is_file() {
            return Ok(());
        }
        let mut nonce = [0_u8; 8];
        getrandom::fill(&mut nonce)?;
        let path =
            std::env::temp_dir().join(format!("medley-book-{:x}.pdf", u64::from_le_bytes(nonce)));
        let photo = image::DynamicImage::ImageRgb8(image::RgbImage::new(200, 300));
        let jpeg = crate::media::pdf::jpeg_of(&photo)?;
        let pdf = crate::media::pdf::photo_page(&jpeg, 200, 300, crate::media::pdf::Page::A4)
            .ok_or("no PDF")?;
        std::fs::write(&path, pdf)?;
        let result = (|| -> Result<(), Box<dyn std::error::Error>> {
            let book = open(&path)?;
            assert_eq!(book.pages, 1);
            let Page::Picture(drawn) = page(&path, &book, 1, 300)? else {
                return Err("not a picture".into());
            };
            assert_eq!(drawn.width(), 300);
            Ok(())
        })();
        std::fs::remove_file(&path)?;
        result
    }
}
