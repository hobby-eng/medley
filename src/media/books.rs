//! Books for the reading mode: PDF and DjVu pages drawn by the system's programs
//! (`platform::books`), comic archives (CBZ read with `zip`, CBR through `unrar`) whose pictures
//! are the pages in natural name order, EPUB books whose chapters, in their reading order, are
//! shown as text, and FictionBook (FB2, also zipped as .fb2.zip) books whose top-level sections
//! are the chapters, read in the encoding the file names. Every size read from a book is
//! capped; nothing is written to a book.
use std::io::Read;
use std::path::Path;

/// The most bytes one picture or chapter of an archive may hold.
const ENTRY_LIMIT: u64 = 64 * 1024 * 1024;
/// The most files an archive may list.
const ENTRIES: usize = 20_000;
/// The most characters of one chapter shown.
const TEXT_LIMIT: usize = 200_000;
const PICTURES: &[&str] = &["jpg", "jpeg", "png", "webp", "gif", "bmp"];

/// File name extensions of the books Medley reads, in lowercase; FB2 also zipped, as
/// `.fb2.zip`.
pub const EXTENSIONS: &[&str] = &["epub", "fb2", "pdf", "djvu", "djv", "cbz", "cbr"];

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
    /// A FictionBook, plain or zipped.
    Fb2,
}

impl Kind {
    pub fn of(path: &Path) -> Option<Self> {
        Some(match crate::files::extension_of(path)?.as_str() {
            "fb2" | crate::files::ZIPPED_FB2 => Self::Fb2,
            "pdf" => Self::Pdf,
            "djvu" | "djv" => Self::Djvu,
            "cbz" => Self::Cbz,
            "cbr" => Self::Cbr,
            "epub" => Self::Epub,
            _ => return None,
        })
    }

    /// Whether its pages are text, laid out by the window, rather than pictures.
    pub fn is_text(self) -> bool {
        matches!(self, Self::Epub | Self::Fb2)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Pdf => "PDF",
            Self::Djvu => "DjVu",
            Self::Cbz | Self::Cbr => "Comic",
            Self::Epub => "EPUB",
            Self::Fb2 => "FB2",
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
    /// The archive's pictures or the EPUB's chapters, in reading order; a FictionBook's
    /// chapters themselves, as text.
    pub parts: Vec<String>,
    /// The book's contents: each chapter's title and the page it starts on, from 1; none
    /// when the book names none.
    pub contents: Vec<(String, usize)>,
    /// The title and authors the book names, for a quote, and its language, as `ru` or
    /// `en-GB`, for reading it aloud.
    pub title: Option<String>,
    pub authors: Vec<String>,
    pub language: Option<String>,
}

/// Opens a book: counts its pages and finds its parts.
pub fn open(path: &Path) -> Result<Book, String> {
    let kind = Kind::of(path).ok_or("Medley does not read this kind of book.")?;
    if !std::fs::metadata(path).is_ok_and(|meta| meta.is_file()) {
        return Err("The book is not a file.".into());
    }
    let mut named = Details::default();
    let (pages, parts, contents) = match kind {
        Kind::Pdf => {
            let info = crate::platform::books::pdf_info(path)?;
            let pages = info
                .pages
                .ok_or("The PDF does not say how many pages it has.")?;
            named.title = info.title;
            named.authors = info.author.into_iter().collect();
            (pages, Vec::new(), Vec::new())
        }
        Kind::Djvu => (
            crate::platform::books::djvu_pages(path)?,
            Vec::new(),
            Vec::new(),
        ),
        Kind::Cbz => {
            let parts = pictures(zip_names(path)?);
            (parts.len(), parts, Vec::new())
        }
        Kind::Cbr => {
            let parts = pictures(crate::platform::books::rar_names(path)?);
            (parts.len(), parts, Vec::new())
        }
        Kind::Epub => {
            let (package, opf) = package(path)?;
            let parts = chapters_of(&package, &opf);
            if parts.is_empty() {
                return Err("The EPUB lists no chapters.".into());
            }
            let contents = epub_contents(path, &package, &opf, &parts);
            named = package_details(&opf);
            (parts.len(), parts, contents)
        }
        Kind::Fb2 => {
            let xml = fb2_text(&fb2_bytes(path)?);
            named = title_info(&xml);
            let chapters = fb2_chapters(&xml);
            let (parts, starts) = in_parts(chapters.clone());
            let contents = chapters
                .iter()
                .zip(starts)
                .filter_map(|(chapter, start)| Some((title_of(chapter)?, start + 1)))
                .collect();
            (parts.len(), parts, contents)
        }
    };
    if pages == 0 {
        return Err("The book has no pages Medley can show.".into());
    }
    Ok(Book {
        kind,
        pages,
        parts,
        contents,
        title: named.title,
        authors: named.authors,
        language: named.language,
    })
}

/// The longest title the contents show, in characters.
const TITLE: usize = 80;

/// A chapter's title: its first line, cut short when long.
fn title_of(chapter: &str) -> Option<String> {
    let line = chapter
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())?;
    Some(shortened(line, TITLE))
}

/// An EPUB's contents from its own table: the navigation document of EPUB 3, else the NCX of
/// EPUB 2, each entry on the page of the chapter it points to; none without a table.
fn epub_contents(
    path: &Path,
    package: &str,
    opf: &str,
    chapters: &[String],
) -> Vec<(String, usize)> {
    let page_of = |href: &str, base: &str| {
        let target = join(base, href)?;
        chapters.iter().position(|c| *c == target).map(|at| at + 1)
    };
    let items = tags(opf, "item");
    // EPUB 3: the item the manifest marks as the navigation document.
    let nav = items
        .iter()
        .find(|tag| {
            attribute(tag, "properties").is_some_and(|p| p.split_whitespace().any(|w| w == "nav"))
        })
        .and_then(|tag| join(package, &entities(attribute(tag, "href")?)));
    if let Some(nav) = nav
        && let Ok(bytes) = zip_file(path, &nav)
    {
        let xhtml = String::from_utf8_lossy(&bytes);
        // The navigation element marked as the table of contents, else the first.
        let toc = xhtml
            .find("epub:type=\"toc\"")
            .or_else(|| xhtml.find("epub:type='toc'"))
            .and_then(|at| xhtml[..at].rfind("<nav").map(|start| &xhtml[start..]))
            .or_else(|| xhtml.find("<nav").map(|start| &xhtml[start..]))
            .unwrap_or(&xhtml);
        let toc = toc.find("</nav>").map_or(toc, |end| &toc[..end]);
        let entries = links(toc)
            .into_iter()
            .filter_map(|(href, text)| Some((title_of(&text)?, page_of(&href, &nav)?)))
            .take(ENTRIES)
            .collect::<Vec<_>>();
        if !entries.is_empty() {
            return entries;
        }
    }
    // EPUB 2: the NCX the manifest lists.
    let ncx = items
        .iter()
        .find(|tag| attribute(tag, "media-type") == Some("application/x-dtbncx+xml"))
        .and_then(|tag| join(package, &entities(attribute(tag, "href")?)));
    let Some(ncx) = ncx else {
        return Vec::new();
    };
    let Ok(bytes) = zip_file(path, &ncx) else {
        return Vec::new();
    };
    let xml = String::from_utf8_lossy(&bytes);
    xml.split("<navPoint")
        .skip(1)
        .filter_map(|point| {
            let label = element_text(point, "text")?;
            let href = tags(point, "content")
                .first()
                .and_then(|tag| attribute(tag, "src"))
                .map(entities)?;
            Some((title_of(&label)?, page_of(&href, &ncx)?))
        })
        .take(ENTRIES)
        .collect()
}

/// The links of an XHTML text: each one's address and its text.
fn links(xhtml: &str) -> Vec<(String, String)> {
    let mut found = Vec::new();
    let mut rest = xhtml;
    while let Some(start) = rest.find("<a") {
        let tail = &rest[start..];
        // `<abbr`, `<aside` and the like are no links.
        if !tail[2..].starts_with(|c: char| c.is_whitespace() || c == '>') {
            rest = &tail[2..];
            continue;
        }
        let Some(head_end) = tail.find('>') else {
            break;
        };
        let head = &tail[..head_end];
        let Some(close) = tail.find("</a>") else {
            break;
        };
        if let Some(href) = attribute(head, "href")
            && head_end < close
        {
            found.push((entities(href), text_of(&tail[head_end + 1..close])));
        }
        rest = &tail[close + 4..];
    }
    found
}

/// Page `page`, from 1, drawn `width` pixels wide where it is a picture.
pub fn page(path: &Path, book: &Book, page: usize, width: u32) -> Result<Page, String> {
    if page == 0 || page > book.pages {
        return Err("There is no such page.".into());
    }
    let part = || book.parts.get(page - 1).ok_or("There is no such page.");
    let picture = |bytes: Vec<u8>| -> Result<Page, String> {
        let image = super::picture::decode(&bytes, 20_000, 512 * 1024 * 1024)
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
        Kind::Fb2 | Kind::Epub => Ok(Page::Text(page_text(path, book, page)?)),
    }
}

/// The text page `page`, from 1, of a book read as text shows, as the reader shows it: a
/// FictionBook's part, which is already no longer than the window lays out at once, or an
/// EPUB's chapter as text, cut there.
pub fn page_text(path: &Path, book: &Book, page: usize) -> Result<String, String> {
    TextPages::open(path, book)?.text(page)
}

/// The text pages of a book read as text, for reading many of them: an EPUB's archive is opened
/// once.
pub struct TextPages<'a> {
    book: &'a Book,
    archive: Option<zip::ZipArchive<std::fs::File>>,
}

impl<'a> TextPages<'a> {
    pub fn open(path: &Path, book: &'a Book) -> Result<Self, String> {
        let archive = match book.kind {
            Kind::Fb2 => None,
            Kind::Epub => Some(open_zip(path)?),
            _ => return Err("This book's pages are pictures.".into()),
        };
        Ok(Self { book, archive })
    }

    /// Page `page`, from 1, as the reader shows it.
    pub fn text(&mut self, page: usize) -> Result<String, String> {
        let part = page
            .checked_sub(1)
            .and_then(|at| self.book.parts.get(at))
            .ok_or("There is no such page.")?;
        match &mut self.archive {
            None => Ok(part.clone()),
            Some(archive) => Ok(capped(text_of(&String::from_utf8_lossy(&entry_bytes(
                archive, part,
            )?)))),
        }
    }
}

/// Chapters split at paragraphs into parts no longer than one text the window lays out at
/// once, so every page of a long book can be read; at most `ENTRIES` parts. With them, the part
/// each chapter starts on, from 0.
fn in_parts(chapters: Vec<String>) -> (Vec<String>, Vec<usize>) {
    let mut parts = Vec::new();
    let mut starts = Vec::new();
    for chapter in chapters {
        starts.push(parts.len());
        let mut rest = chapter.as_str();
        while let Some((cut, _)) = rest.char_indices().nth(TEXT_LIMIT) {
            // The last paragraph break before the limit, else the limit itself.
            let at = rest[..cut].rfind('\n').filter(|&at| at > 0).unwrap_or(cut);
            parts.push(rest[..at].trim_end().to_owned());
            rest = rest[at..].trim_start();
        }
        if !rest.is_empty() {
            parts.push(rest.to_owned());
        }
        if parts.len() >= ENTRIES {
            parts.truncate(ENTRIES);
            break;
        }
    }
    starts.retain(|&start| start < parts.len());
    (parts, starts)
}

/// What `pdfinfo` says of a PDF.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PdfInfo {
    pub pages: Option<usize>,
    pub title: Option<String>,
    pub author: Option<String>,
}

impl PdfInfo {
    /// Reads `pdfinfo`'s lines.
    pub fn read(text: &str) -> Self {
        let field = |name: &str| {
            text.lines()
                .find_map(|line| line.strip_prefix(name))
                .map(|value| value.trim().to_owned())
                .filter(|value| !value.is_empty())
        };
        Self {
            pages: field("Pages:").and_then(|pages| pages.parse().ok()),
            title: field("Title:"),
            author: field("Author:"),
        }
    }
}

/// What a book says about itself, for its details.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Details {
    /// A PDF's, a DjVu's or a comic's own pages.
    pub pages: Option<usize>,
    /// The pages an EPUB or FB2 shows in the reader, which cuts it into its own pages.
    pub reader_pages: Option<usize>,
    /// The printed pages an EPUB's or FB2's text would fill, about.
    pub printed_pages: Option<usize>,
    pub title: Option<String>,
    pub authors: Vec<String>,
    pub series: Option<String>,
    /// The language as the book names it, such as `ru` or `en-GB`.
    pub language: Option<String>,
    pub publisher: Option<String>,
    pub year: Option<String>,
    pub isbn: Option<String>,
    pub annotation: Option<String>,
}

/// The characters of a printed page of a novel, about.
const PRINTED_PAGE: usize = 1800;
/// The longest annotation the details show.
const ANNOTATION: usize = 600;

/// What a book says about itself: its pages, language, authors and the rest it names.
pub fn details(path: &Path) -> Details {
    let printed = |chars: usize| Some(chars.div_ceil(PRINTED_PAGE)).filter(|p| *p > 0);
    match Kind::of(path) {
        Some(Kind::Pdf) => {
            let info = crate::platform::books::pdf_info(path).unwrap_or_default();
            Details {
                pages: info.pages,
                title: info.title,
                authors: info.author.into_iter().collect(),
                ..Details::default()
            }
        }
        Some(Kind::Djvu) => Details {
            pages: crate::platform::books::djvu_pages(path).ok(),
            ..Details::default()
        },
        Some(Kind::Cbz) => Details {
            pages: zip_names(path).ok().map(|names| pictures(names).len()),
            ..Details::default()
        },
        Some(Kind::Cbr) => Details {
            pages: crate::platform::books::rar_names(path)
                .ok()
                .map(|names| pictures(names).len()),
            ..Details::default()
        },
        Some(Kind::Epub) => {
            let Ok((package, opf)) = package(path) else {
                return Details::default();
            };
            let chapters = chapters_of(&package, &opf);
            Details {
                reader_pages: Some(chapters.len()).filter(|p| *p > 0),
                printed_pages: printed(text_chars(path, &chapters)),
                ..package_details(&opf)
            }
        }
        Some(Kind::Fb2) => {
            let Ok(bytes) = fb2_bytes(path) else {
                return Details::default();
            };
            let xml = fb2_text(&bytes);
            let chapters = fb2_chapters(&xml);
            let chars = chapters.iter().map(|c| c.chars().count()).sum();
            Details {
                reader_pages: Some(in_parts(chapters).0.len()).filter(|p| *p > 0),
                printed_pages: printed(chars),
                ..title_info(&xml)
            }
        }
        None => Details::default(),
    }
}

/// The Dublin Core of an EPUB's package: title, creators, language, publisher, date, an ISBN
/// among the identifiers, the description, and Calibre's or EPUB 3's series.
fn package_details(opf: &str) -> Details {
    let texts = |name: &str| -> Vec<String> {
        elements_named(opf, name, ENTRIES)
            .into_iter()
            .map(|(_, text)| text)
            .filter(|text| !text.is_empty())
            .collect()
    };
    let first = |name: &str| texts(name).into_iter().next();
    let meta = |name: &str| {
        tags(opf, "meta")
            .into_iter()
            .find(|tag| attribute(tag, "name") == Some(name))
            .and_then(|tag| attribute(tag, "content"))
            .map(entities)
    };
    let collection = elements_named(opf, "meta", ENTRIES)
        .into_iter()
        .find(|(tag, _)| attribute(tag, "property") == Some("belongs-to-collection"))
        .map(|(_, text)| text);
    let series = meta("calibre:series").or(collection).map(|name| {
        match meta("calibre:series_index").filter(|index| !index.is_empty()) {
            Some(index) => format!("{name}, {}", index.trim_end_matches(".0")),
            None => name,
        }
    });
    Details {
        title: first("title"),
        authors: texts("creator"),
        language: first("language"),
        publisher: first("publisher"),
        year: first("date").and_then(|date| year_of(&date)),
        isbn: texts("identifier").iter().find_map(|id| isbn_of(id)),
        annotation: first("description").map(|text| shortened(&text_of(&text), ANNOTATION)),
        series,
        ..Details::default()
    }
}

/// A FictionBook's description: its title-info and publish-info.
fn title_info(xml: &str) -> Details {
    let info = section(xml, "title-info");
    let publish = section(xml, "publish-info");
    let authors = info
        .match_indices("<author")
        .filter_map(|(at, _)| {
            let end = at + info[at..].find("</author>")?;
            let person = &info[at..end];
            let part = |name: &str| element_text(person, name).filter(|t| !t.is_empty());
            let full: Vec<String> = ["first-name", "middle-name", "last-name"]
                .iter()
                .filter_map(|name| part(name))
                .collect();
            if full.is_empty() {
                part("nickname")
            } else {
                Some(full.join(" "))
            }
        })
        .collect();
    let series = tags(info, "sequence").into_iter().next().and_then(|tag| {
        let name = entities(attribute(tag, "name")?);
        Some(match attribute(tag, "number") {
            Some(number) => format!("{name}, {number}"),
            None => name,
        })
    });
    let text = |part: &str, name: &str| element_text(part, name).filter(|t| !t.is_empty());
    Details {
        title: text(info, "book-title"),
        authors,
        language: text(info, "lang"),
        series,
        // FictionBook's `style` marks words, not a style sheet: its words stay.
        annotation: Some(section(info, "annotation"))
            .map(|raw| shortened(&text_of(&unwrapped(raw, "style")), ANNOTATION))
            .filter(|a| !a.is_empty()),
        publisher: text(publish, "publisher"),
        year: text(publish, "year")
            .or_else(|| text(info, "date"))
            .and_then(|date| year_of(&date)),
        isbn: text(publish, "isbn").and_then(|isbn| isbn_of(&isbn)),
        ..Details::default()
    }
}

/// The first element of this name with what it holds, or nothing.
fn section<'a>(xml: &'a str, name: &str) -> &'a str {
    let Some(start) = xml.find(&format!("<{name}")) else {
        return "";
    };
    xml[start..]
        .find(&format!("</{name}>"))
        .map_or("", |end| &xml[start..start + end])
}

/// The XML with the tags named `name` taken out and what they hold kept.
fn unwrapped(xml: &str, name: &str) -> String {
    let mut out = String::with_capacity(xml.len());
    let mut rest = xml;
    while let Some(at) = rest.find('<') {
        out.push_str(&rest[..at]);
        let Some(end) = rest[at..].find('>').map(|e| at + e + 1) else {
            rest = &rest[at..];
            break;
        };
        let tag = &rest[at + 1..end - 1];
        let tag_name = tag
            .trim_start_matches('/')
            .split(|c: char| c.is_whitespace() || c == '/')
            .next()
            .unwrap_or("");
        if tag_name != name {
            out.push_str(&rest[at..end]);
        }
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

/// The year a date begins with.
fn year_of(date: &str) -> Option<String> {
    let year: String = date.trim().chars().take(4).collect();
    (year.len() == 4 && year.chars().all(|c| c.is_ascii_digit())).then_some(year)
}

/// An ISBN of 10 or 13 digits with a right check digit, hyphens kept as written, from an
/// identifier such as `urn:isbn:978-…`.
fn isbn_of(identifier: &str) -> Option<String> {
    let lower = identifier.trim().to_ascii_lowercase();
    let value = lower
        .strip_prefix("urn:isbn:")
        .or_else(|| lower.strip_prefix("isbn:"))
        .or_else(|| lower.strip_prefix("isbn"))
        .unwrap_or(&lower)
        .trim();
    if !value
        .chars()
        .all(|c| c.is_ascii_digit() || matches!(c, '-' | ' ' | 'x'))
    {
        return None;
    }
    let symbols: Vec<u32> = value
        .chars()
        .filter(|c| !matches!(c, '-' | ' '))
        .map(|c| c.to_digit(10).unwrap_or(10))
        .collect();
    // Only an ISBN-10's last place may be X, worth ten.
    let x_last = symbols.iter().rev().skip(1).all(|d| *d < 10);
    let valid = match symbols.len() {
        10 if x_last => {
            let sum: u32 = symbols.iter().zip((1..=10).rev()).map(|(d, w)| d * w).sum();
            sum.is_multiple_of(11)
        }
        13 if symbols.iter().all(|d| *d < 10) => {
            let sum: u32 = symbols
                .iter()
                .zip([1, 3].into_iter().cycle())
                .map(|(d, w)| d * w)
                .sum();
            sum.is_multiple_of(10)
        }
        _ => false,
    };
    valid.then(|| value.to_uppercase())
}

/// A text cut at a word near `most` characters, with `…` where it was cut: at the last space
/// or line break in the second half, else right there, as in text without spaces.
pub fn shortened(text: &str, most: usize) -> String {
    let text = text.trim();
    match text.char_indices().nth(most) {
        Some((cut, _)) => {
            let cut = text[..cut]
                .rfind(char::is_whitespace)
                .filter(|&at| at >= cut / 2)
                .unwrap_or(cut);
            format!("{}…", text[..cut].trim_end())
        }
        None => text.to_owned(),
    }
}

/// A chapter's text, cut where one text would hold the window while it is laid out.
fn capped(mut text: String) -> String {
    if let Some((cut, _)) = text.char_indices().nth(TEXT_LIMIT) {
        text.truncate(cut);
        text.push_str("\n\n[Medley shows the first 200,000 characters of this chapter.]");
    }
    text
}

/// The bytes of a FictionBook: the file itself, or the `.fb2` inside a ZIP archive.
fn fb2_bytes(path: &Path) -> Result<Vec<u8>, String> {
    let limit = ENTRY_LIMIT;
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut head = Vec::new();
    file.take(4)
        .read_to_end(&mut head)
        .map_err(|e| e.to_string())?;
    if head.starts_with(b"PK") {
        let name = zip_names(path)?
            .into_iter()
            .find(|name| name.to_ascii_lowercase().ends_with(".fb2"))
            .ok_or("The archive holds no FB2 book.")?;
        return zip_file(path, &name);
    }
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    file.take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > limit {
        return Err("The book is larger than Medley reads.".into());
    }
    Ok(bytes)
}

/// A FictionBook's text in the encoding its XML declaration names (often windows-1251), else
/// UTF-8; a byte order mark wins. A UTF-16 label is ignored without a mark: a declaration that
/// reads as ASCII is not UTF-16.
fn fb2_text(bytes: &[u8]) -> String {
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(200)]);
    let encoding = declared_encoding(&head)
        .and_then(|label| encoding_rs::Encoding::for_label(label.as_bytes()))
        .filter(|encoding| *encoding != encoding_rs::UTF_16LE && *encoding != encoding_rs::UTF_16BE)
        .unwrap_or(encoding_rs::UTF_8);
    encoding.decode(bytes).0.into_owned()
}

/// The `encoding` an XML declaration names, white space allowed around its `=`.
fn declared_encoding(head: &str) -> Option<&str> {
    let rest = head[head.find("encoding")? + "encoding".len()..].trim_start();
    let rest = rest.strip_prefix('=')?.trim_start();
    let quote = rest.chars().next().filter(|c| *c == '"' || *c == '\'')?;
    let rest = &rest[1..];
    rest.find(quote).map(|end| &rest[..end])
}

/// The chapters of a FictionBook: its main body's top-level sections, each with its titles,
/// paragraphs, poems and quotes as lines; the book's title opens the first. A body
/// without sections is one chapter; notes are left out.
fn fb2_chapters(xml: &str) -> Vec<String> {
    // The main body: the first one that is not the notes or comments.
    let mut at = 0;
    let body = loop {
        let Some(found) = xml[at..].find("<body") else {
            return Vec::new();
        };
        let start = at + found;
        let Some(head_end) = xml[start..].find('>').map(|e| start + e + 1) else {
            return Vec::new();
        };
        let head = &xml[start..head_end];
        let end = xml[head_end..]
            .find("</body>")
            .map_or(xml.len(), |e| head_end + e);
        if !head.contains("name=\"notes\"") && !head.contains("name=\"comments\"") {
            break &xml[head_end..end];
        }
        at = end;
    };
    let mut chapters = Vec::new();
    let mut text = String::new();
    // The book's title and author, from its description.
    let title = tags(xml, "book-title")
        .first()
        .and_then(|_| element_text(xml, "book-title"));
    if let Some(title) = title.filter(|t| !t.is_empty()) {
        text.push_str(&title);
        text.push_str("\n\n");
    }
    // The title alone is no chapter: it opens the first.
    let mut lead = text.len();
    let mut depth = 0_usize;
    let mut rest = body;
    while let Some(start) = rest.find('<') {
        text.push_str(&collapse(&entities(&rest[..start])));
        let tail = &rest[start..];
        if tail.starts_with("<!--") {
            rest = tail.find("-->").map_or("", |end| &tail[end + 3..]);
            continue;
        }
        let Some(end) = tail.find('>') else { break };
        let tag = &tail[1..end];
        rest = &tail[end + 1..];
        let closing = tag.starts_with('/');
        let name: String = tag
            .trim_start_matches('/')
            .chars()
            .take_while(|c| !c.is_whitespace() && *c != '/')
            .collect();
        match (name.as_str(), closing) {
            ("section", false) if !tag.ends_with('/') => {
                if depth == 0 && !text[lead..].trim().is_empty() {
                    chapters.push(std::mem::take(&mut text).trim().to_owned());
                    lead = 0;
                }
                depth += 1;
            }
            ("section", true) => {
                depth = depth.saturating_sub(1);
                text.push('\n');
            }
            ("p" | "v" | "subtitle" | "text-author", true) => text.push('\n'),
            ("title" | "stanza" | "epigraph" | "cite" | "poem", true) | ("empty-line", false) => {
                text.push('\n');
            }
            _ => {}
        }
        if chapters.len() >= ENTRIES {
            break;
        }
    }
    if !text.trim().is_empty() {
        chapters.push(text.trim().to_owned());
    }
    chapters
}

/// Runs of white space as one space, as XML text reads; a line break the source holds is not a
/// paragraph.
fn collapse(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut space = false;
    for c in text.chars() {
        if c.is_whitespace() {
            space = true;
        } else {
            if space && !out.is_empty() {
                out.push(' ');
            }
            space = false;
            out.push(c);
        }
    }
    if space && !out.is_empty() {
        out.push(' ');
    }
    out
}

/// The text inside the first element of this name, its tags left out.
fn element_text(xml: &str, name: &str) -> Option<String> {
    elements_named(xml, name, 1)
        .into_iter()
        .next()
        .map(|(_, text)| text)
}

/// The elements named `name`, with any prefix, each as its opening tag and the text inside it,
/// its tags left out; at most `most`. The search goes on after each element's end, so nested or
/// unclosed elements are read once and the text in one pass.
fn elements_named<'a>(xml: &'a str, name: &str, most: usize) -> Vec<(&'a str, String)> {
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(start) = xml[at..].find('<').map(|s| at + s) {
        let Some(end) = xml[start..].find('>').map(|e| start + e) else {
            break;
        };
        let tag = &xml[start + 1..end];
        at = end + 1;
        let tag_name = tag
            .split(|c: char| c.is_whitespace() || c == '/')
            .next()
            .unwrap_or("");
        if tag_name.rsplit(':').next() != Some(name) || tag.ends_with('/') {
            continue;
        }
        let close = format!("</{tag_name}>");
        // An element that does not close leaves none after it to close either.
        let Some(stop) = xml[at..].find(&close).map(|s| at + s) else {
            break;
        };
        let mut out = String::new();
        let mut rest = &xml[at..stop];
        while let Some(open) = rest.find('<') {
            out.push_str(&rest[..open]);
            rest = rest[open..].find('>').map_or("", |e| &rest[open + e + 1..]);
        }
        out.push_str(rest);
        found.push((tag, collapse(&entities(&out)).trim().to_owned()));
        at = stop + close.len();
        if found.len() >= most {
            break;
        }
    }
    found
}

/// The picture a book shows on its cover, as stored: an EPUB's cover image, a FictionBook's
/// cover page, or a comic archive's first picture. `None` where the book names none or for
/// PDF and DjVu, whose first page is drawn instead.
pub fn cover(path: &Path) -> Option<Vec<u8>> {
    match Kind::of(path)? {
        Kind::Epub => epub_cover(path),
        Kind::Fb2 => fb2_cover(&fb2_text(&fb2_bytes(path).ok()?)),
        Kind::Cbz => zip_file(path, pictures(zip_names(path).ok()?).first()?).ok(),
        Kind::Cbr | Kind::Pdf | Kind::Djvu => None,
    }
}

/// An EPUB's cover: the manifest item marked `cover-image`, else the one the `cover` meta names.
fn epub_cover(path: &Path) -> Option<Vec<u8>> {
    let (package, opf) = package(path).ok()?;
    let items = tags(&opf, "item");
    let named = tags(&opf, "meta")
        .into_iter()
        .find(|tag| attribute(tag, "name") == Some("cover"))
        .and_then(|tag| attribute(tag, "content"));
    let href = items
        .iter()
        .find(|tag| {
            attribute(tag, "properties")
                .is_some_and(|p| p.split_whitespace().any(|p| p == "cover-image"))
        })
        .or_else(|| {
            items
                .iter()
                .find(|tag| named.is_some() && attribute(tag, "id") == named)
        })
        .and_then(|tag| attribute(tag, "href"))?;
    zip_file(path, &join(&package, &entities(href))?).ok()
}

/// A FictionBook's cover page: the picture its `coverpage` links to, from the book's base64
/// binaries.
fn fb2_cover(xml: &str) -> Option<Vec<u8>> {
    let start = xml.find("<coverpage")?;
    let end = start + xml[start..].find("</coverpage>")?;
    let image = tags(&xml[start..end], "image").into_iter().next()?;
    let href = ["l:href", "xlink:href", "href"]
        .iter()
        .find_map(|name| attribute(image, name))?;
    let id = href.trim_start_matches('#');
    let binary = tags(xml, "binary")
        .into_iter()
        .find(|tag| attribute(tag, "id") == Some(id))?;
    let at = xml.find(binary)? + binary.len();
    let body_start = at + xml[at..].find('>')? + 1;
    let body_end = body_start + xml[body_start..].find("</binary>")?;
    base64(&xml[body_start..body_end])
}

/// Bytes from base64 text; white space is skipped, anything else stops it.
fn base64(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let mut bits = 0_u32;
    let mut count = 0;
    for byte in text.bytes() {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' => break,
            b' ' | b'\n' | b'\r' | b'\t' => continue,
            _ => return None,
        };
        bits = (bits << 6) | u32::from(value);
        count += 6;
        if count >= 8 {
            count -= 8;
            out.push((bits >> count) as u8);
        }
        if u64::try_from(out.len()).unwrap_or(u64::MAX) > ENTRY_LIMIT {
            return None;
        }
    }
    Some(out)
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
    entry_bytes(&mut open_zip(path)?, name)
}

/// An archive opened for reading its entries.
fn open_zip(path: &Path) -> Result<zip::ZipArchive<std::fs::File>, String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    zip::ZipArchive::new(file).map_err(|e| format!("The archive could not be read: {e}"))
}

/// One entry of an opened archive, within the size Medley reads.
fn entry_bytes(
    archive: &mut zip::ZipArchive<std::fs::File>,
    name: &str,
) -> Result<Vec<u8>, String> {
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

/// An EPUB's package: its path in the archive and its text, as the container names it.
fn package(path: &Path) -> Result<(String, String), String> {
    let container = zip_file(path, "META-INF/container.xml")?;
    let container = String::from_utf8_lossy(&container);
    let package = tags(&container, "rootfile")
        .into_iter()
        .find_map(|tag| attribute(tag, "full-path"))
        .and_then(|path| join("", &entities(path).replace('\\', "/")))
        .ok_or("The EPUB names no package.")?;
    let opf = zip_file(path, &package)?;
    Ok((package, String::from_utf8_lossy(&opf).into_owned()))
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

/// The chapters a package's spine lists, in reading order, as paths in the archive.
fn chapters_of(package: &str, opf: &str) -> Vec<String> {
    let items: std::collections::HashMap<&str, String> = tags(opf, "item")
        .into_iter()
        .filter_map(|tag| Some((attribute(tag, "id")?, entities(attribute(tag, "href")?))))
        .collect();
    tags(opf, "itemref")
        .into_iter()
        .filter_map(|tag| attribute(tag, "idref"))
        .filter_map(|id| items.get(id))
        .filter_map(|href| join(package, href))
        .take(ENTRIES)
        .collect()
}

/// The most bytes of chapters read to count a book's text.
const TEXT_BUDGET: u64 = 32 * 1024 * 1024;

/// The characters of an EPUB's chapters, each read once from one opening of the archive, until
/// `TEXT_BUDGET` bytes are read: a longer book counts its first part.
fn text_chars(path: &Path, chapters: &[String]) -> usize {
    let Ok(Ok(mut archive)) = std::fs::File::open(path).map(zip::ZipArchive::new) else {
        return 0;
    };
    let mut seen = std::collections::HashSet::new();
    let mut left = TEXT_BUDGET;
    let mut chars = 0;
    for chapter in chapters {
        if left == 0 {
            break;
        }
        if !seen.insert(chapter.as_str()) {
            continue;
        }
        let Ok(entry) = archive.by_name(chapter) else {
            continue;
        };
        let mut bytes = Vec::new();
        let read = entry.take(left).read_to_end(&mut bytes);
        // What was read counts against the budget, a chapter that fails at its end too.
        left = left.saturating_sub(u64::try_from(bytes.len()).unwrap_or(u64::MAX));
        if read.is_err() {
            continue;
        }
        chars += text_of(&String::from_utf8_lossy(&bytes)).chars().count();
    }
    chars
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

    #[test]
    fn a_fictionbook_reads_its_sections_as_chapters_and_leaves_notes_out() {
        let xml = "<FictionBook><description><title-info><book-title>Tale</book-title>\
                   </title-info></description><body><section><title><p>One</p></title>\
                   <p>First  line</p><p>Second &amp; last</p></section><section><p>Two</p>\
                   </section></body><body name=\"notes\"><section><p>A note</p></section></body>\
                   </FictionBook>";
        let chapters = fb2_chapters(xml);
        assert_eq!(chapters.len(), 2, "{chapters:?}");
        assert!(chapters[0].starts_with("Tale\n\nOne"), "{chapters:?}");
        assert!(
            chapters[0].contains("First line\nSecond & last"),
            "{chapters:?}"
        );
        assert_eq!(chapters[1], "Two");
        assert!(!chapters.concat().contains("A note"), "notes are left out");
    }

    #[test]
    fn a_fictionbook_is_read_in_the_encoding_it_declares() {
        let mut bytes = b"<?xml version=\"1.0\" encoding = 'windows-1251'?><p>".to_vec();
        bytes.extend_from_slice(&[0xCF, 0xF0, 0xE8, 0xE2, 0xE5, 0xF2]);
        assert!(fb2_text(&bytes).ends_with("\u{41f}\u{440}\u{438}\u{432}\u{435}\u{442}"));
        let utf8 = "<?xml version=\"1.0\" encoding=\"UTF-16\"?><p>\u{416}".as_bytes();
        assert!(
            fb2_text(utf8).ends_with('\u{416}'),
            "a UTF-16 label without a byte order mark is not believed"
        );
        assert_eq!(declared_encoding("<?xml version=\"1.0\"?>"), None);
    }

    #[test]
    fn a_long_chapter_is_split_at_paragraphs_so_all_of_it_reads() {
        let paragraph = "word ".repeat(999) + "end";
        let chapter = vec![paragraph; 60].join("\n");
        let total = chapter.chars().count();
        let (parts, starts) = in_parts(vec![chapter, "Short".into()]);
        assert!(parts.len() >= 3, "{}", parts.len());
        assert_eq!(starts, [0, parts.len() - 1], "where each chapter starts");
        assert!(parts.iter().all(|part| part.chars().count() <= TEXT_LIMIT));
        assert!(
            parts[..parts.len() - 1]
                .iter()
                .all(|part| part.ends_with("end"))
        );
        let kept: usize = parts[..parts.len() - 1]
            .iter()
            .map(|part| part.chars().count() + 1)
            .sum();
        assert_eq!(
            kept - 1,
            total,
            "nothing is lost but the breaks between parts"
        );
        assert_eq!(parts.last().map(String::as_str), Some("Short"));
    }

    #[test]
    fn an_epub_package_names_its_title_authors_language_and_series() {
        let opf = "<package><metadata xmlns:dc=\"http://purl.org/dc/elements/1.1/\">\
                   <dc:title>Tale &amp; More</dc:title><dc:creator opf:role=\"aut\">Ann Lee</dc:creator>\
                   <dc:creator>Bo Ray</dc:creator><dc:language>ru</dc:language>\
                   <dc:publisher>House</dc:publisher><dc:date>2019-04-01</dc:date>\
                   <dc:identifier>urn:uuid:1234</dc:identifier>\
                   <dc:identifier>urn:isbn:978-0-306-40615-7</dc:identifier>\
                   <dc:description>&lt;p&gt;A long &lt;b&gt;story&lt;/b&gt;.&lt;/p&gt;</dc:description>\
                   <meta name=\"calibre:series\" content=\"Saga\"/>\
                   <meta name=\"calibre:series_index\" content=\"2.0\"/></metadata></package>";
        let details = package_details(opf);
        assert_eq!(details.title.as_deref(), Some("Tale & More"));
        assert_eq!(details.authors, ["Ann Lee", "Bo Ray"]);
        assert_eq!(details.language.as_deref(), Some("ru"));
        assert_eq!(details.publisher.as_deref(), Some("House"));
        assert_eq!(details.year.as_deref(), Some("2019"));
        assert_eq!(details.isbn.as_deref(), Some("978-0-306-40615-7"));
        assert_eq!(details.series.as_deref(), Some("Saga, 2"));
        assert_eq!(details.annotation.as_deref(), Some("A long story."));
    }

    #[test]
    fn a_fictionbook_names_its_authors_from_title_info_not_the_file_s_maker() {
        let xml = "<FictionBook><description><title-info><genre>sf</genre>\
                   <author><first-name>Ivan</first-name><last-name>Petrov</last-name></author>\
                   <author><nickname>Nemo</nickname></author><book-title>Stars</book-title>\
                   <annotation><p>About <style name=\"b\">bright</style> stars.</p><p>And more.</p></annotation><lang>ru</lang>\
                   <sequence name=\"Sky\" number=\"3\"/></title-info>\
                   <document-info><author><nickname>scanner</nickname></author></document-info>\
                   <publish-info><publisher>Mir</publisher><year>2001</year><isbn>0-8044-2957-X</isbn>\
                   </publish-info></description><body><section><p>Text</p></section></body></FictionBook>";
        let details = title_info(xml);
        assert_eq!(details.title.as_deref(), Some("Stars"));
        assert_eq!(details.authors, ["Ivan Petrov", "Nemo"]);
        assert_eq!(details.language.as_deref(), Some("ru"));
        assert_eq!(details.series.as_deref(), Some("Sky, 3"));
        assert_eq!(details.publisher.as_deref(), Some("Mir"));
        assert_eq!(details.year.as_deref(), Some("2001"));
        assert_eq!(details.isbn.as_deref(), Some("0-8044-2957-X"));
        let annotation = details.annotation.unwrap_or_default();
        assert!(
            annotation.starts_with("About bright stars.") && annotation.ends_with("And more."),
            "{annotation:?}"
        );
        assert!(!annotation.contains("stars.And"), "paragraphs stay apart");
    }

    #[test]
    fn pdfinfo_lines_give_pages_title_and_author() {
        let info =
            PdfInfo::read("Title:          A Report\nAuthor:         \nPages:          12\n");
        assert_eq!(info.pages, Some(12));
        assert_eq!(info.title.as_deref(), Some("A Report"));
        assert_eq!(info.author, None, "an empty author is none");
        assert_eq!(
            isbn_of("ISBN 0-306-40615-2").as_deref(),
            Some("0-306-40615-2")
        );
        assert_eq!(isbn_of("urn:uuid:1234"), None);
        assert_eq!(isbn_of("0-306-40615-3"), None, "a wrong check digit");
        assert_eq!(isbn_of("xxxxxxxxxx"), None);
        assert_eq!(isbn_of("1234567890123"), None);
    }

    #[test]
    fn nested_and_unclosed_elements_are_read_once() {
        let nested = format!("{}x{}", "<a>".repeat(2000), "</a>".repeat(2000));
        assert_eq!(elements_named(&nested, "a", ENTRIES).len(), 1);
        let unclosed = "<t>".repeat(5000);
        assert!(elements_named(&unclosed, "t", ENTRIES).is_empty());
        let first_two: Vec<String> = elements_named("<t>1</t><t>2</t><t>3</t>", "t", 2)
            .into_iter()
            .map(|(_, text)| text)
            .collect();
        assert_eq!(first_two, ["1", "2"]);
    }

    #[test]
    fn a_text_is_cut_at_a_word_in_its_second_half() {
        assert_eq!(shortened("short", 10), "short");
        assert_eq!(shortened("one two three four", 12), "one two…");
        // One early space is no place to cut: the text is cut where it reaches the limit.
        let long = format!("第一章 {}", "字".repeat(40));
        assert_eq!(shortened(&long, 20).chars().count(), 21);
    }
}
