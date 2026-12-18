//! What Medley keeps of the books read, in `books.txt` beside the albums (by default
//! `~/.local/share/medley`) for this account alone, never in the books: the last page of each
//! book, how it reads, its bookmarks and its notes, each tied to a page, and text chosen on a
//! page and kept, highlighted or with a note. Lines are `P`, `M` (the mode, as page 1 and its
//! name), `B`, `N` or `H`, the book's path, the page and,
//! for a bookmark or a note, its text; for text kept, its start and end on the page, its colour,
//! the text and its note; separated by tabs. A tab, a line break and a backslash in a field are
//! escaped.
use crate::files::{self, owner};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The most bytes the file may hold.
const LIMIT: u64 = 16 * 1024 * 1024;

/// A bookmark or a note: its page and text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mark {
    pub page: usize,
    pub text: String,
}

/// Text chosen on a page and kept: its byte offsets on the page as the reader shows it, its
/// colour (0 none, a note alone; 1 yellow, 2 green, 3 blue, 4 pink), the text itself, and a
/// note on it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Highlight {
    pub page: usize,
    pub start: usize,
    pub end: usize,
    pub colour: u8,
    pub text: String,
    pub note: String,
}

/// The reading modes' names as the file keeps them, from 0.
pub const MODES: [&str; 3] = ["chapter", "pages", "continuous"];

/// The mode that shows the book as one scroll, the chapters beside the one read read in.
pub const CONTINUOUS: u8 = 2;

/// The highlight colours' names, from 1.
pub const COLOURS: [&str; 4] = ["yellow", "green", "blue", "pink"];

impl Highlight {
    /// Whether it lies at this place of this page.
    pub fn lies_at(&self, page: usize, start: usize, end: usize) -> bool {
        (self.page, self.start, self.end) == (page, start, end)
    }
}

/// What is kept of one book.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reading {
    pub last_page: Option<usize>,
    /// How the book shows when read as text: 0 a chapter that scrolls, 1 pages, 2 the book as
    /// one scroll.
    pub mode: u8,
    pub bookmarks: Vec<Mark>,
    pub notes: Vec<Mark>,
    pub highlights: Vec<Highlight>,
}

/// Every book's reading, by path.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shelf {
    pub books: BTreeMap<PathBuf, Reading>,
}

fn escape(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('\t', "\\t")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
}

fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('t') => out.push('\t'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some(other) => out.push(other),
            None => out.push('\\'),
        }
    }
    out
}

impl Shelf {
    /// Reads the shelf: a missing file is an empty shelf; a file that cannot be read, a link
    /// or one too large is an error, so it is never written over. Broken lines are skipped.
    pub fn load(path: &Path) -> Result<Self, String> {
        match owner::read(path, LIMIT) {
            Ok(bytes) => Ok(Self::parse(&String::from_utf8_lossy(&bytes))),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(format!(
                "{} could not be read ({error}), so places, bookmarks and notes are not kept.",
                path.display()
            )),
        }
    }

    /// Reads the file again, makes one change to what it holds and writes it back, so another
    /// window's changes made meanwhile stay; returns the shelf as written.
    pub fn update(path: &Path, change: impl FnOnce(&mut Self)) -> Result<Self, String> {
        let mut shelf = Self::load(path)?;
        change(&mut shelf);
        shelf.save(path)?;
        Ok(shelf)
    }

    fn parse(text: &str) -> Self {
        let mut shelf = Self::default();
        for line in text.lines() {
            let fields: Vec<&str> = line.split('\t').collect();
            let (Some(kind), Some(path), Some(page)) =
                (fields.first(), fields.get(1), fields.get(2))
            else {
                continue;
            };
            let Ok(page) = page.parse::<usize>() else {
                continue;
            };
            let path = PathBuf::from(unescape(path));
            if !path.is_absolute() || page == 0 {
                continue;
            }
            let reading = shelf.books.entry(path).or_default();
            let text = fields.get(3).map(|text| unescape(text)).unwrap_or_default();
            match *kind {
                "P" => reading.last_page = Some(page),
                "M" => {
                    reading.mode = MODES
                        .iter()
                        .position(|m| *m == text)
                        .map_or(0, |at| u8::try_from(at).unwrap_or(0))
                }
                "B" => reading.bookmarks.push(Mark { page, text }),
                "N" => reading.notes.push(Mark { page, text }),
                "H" => {
                    let number = |at: usize| fields.get(at).and_then(|f| f.parse::<usize>().ok());
                    let (Some(start), Some(end), Some(colour)) = (number(3), number(4), number(5))
                    else {
                        continue;
                    };
                    let Ok(colour) = u8::try_from(colour) else {
                        continue;
                    };
                    let note = fields.get(7).map(|t| unescape(t)).unwrap_or_default();
                    // Text kept with neither a colour nor a note, or beyond what a window can
                    // point at, is left out.
                    let reachable = i32::try_from(end).is_ok();
                    if start >= end
                        || !reachable
                        || usize::from(colour) > COLOURS.len()
                        || (colour == 0 && note.is_empty())
                    {
                        continue;
                    }
                    reading.highlights.push(Highlight {
                        page,
                        start,
                        end,
                        colour,
                        text: fields.get(6).map(|t| unescape(t)).unwrap_or_default(),
                        note,
                    });
                }
                _ => {}
            }
        }
        shelf
    }

    pub fn text(&self) -> String {
        let mut text = String::from("# Medley's places, bookmarks and notes in books.\n");
        for (path, reading) in &self.books {
            let Some(path) = path.to_str().map(escape) else {
                continue;
            };
            if let Some(page) = reading.last_page {
                text.push_str(&format!("P\t{path}\t{page}\n"));
            }
            if let Some(mode) = MODES
                .get(usize::from(reading.mode))
                .filter(|_| reading.mode > 0)
            {
                text.push_str(&format!("M\t{path}\t1\t{mode}\n"));
            }
            for mark in &reading.bookmarks {
                text.push_str(&format!(
                    "B\t{path}\t{}\t{}\n",
                    mark.page,
                    escape(&mark.text)
                ));
            }
            for mark in &reading.notes {
                text.push_str(&format!(
                    "N\t{path}\t{}\t{}\n",
                    mark.page,
                    escape(&mark.text)
                ));
            }
            for kept in &reading.highlights {
                text.push_str(&format!(
                    "H\t{path}\t{}\t{}\t{}\t{}\t{}\t{}\n",
                    kept.page,
                    kept.start,
                    kept.end,
                    kept.colour,
                    escape(&kept.text),
                    escape(&kept.note)
                ));
            }
        }
        text
    }

    /// Writes the shelf in place of the file, only readable by this account; a shelf too large
    /// to read back is refused.
    fn save(&self, path: &Path) -> Result<(), String> {
        let text = self.text();
        if u64::try_from(text.len()).unwrap_or(u64::MAX) > LIMIT {
            return Err("The notes on books have grown too large to keep; remove some.".into());
        }
        if let Some(folder) = path.parent() {
            owner::folder(folder)?;
        }
        owner::replace(path, text.as_bytes(), owner::Flush::Cached)
    }

    /// The notes of a book as text to export: each with its page.
    pub fn notes_text(&self, book: &Path) -> String {
        let mut text = format!("Notes on {}\n\n", files::label(book));
        if let Some(reading) = self.books.get(book) {
            // Notes on pages and on text chosen, by page and in the page's order.
            let mut entries: Vec<(usize, usize, String)> = reading
                .notes
                .iter()
                .map(|note| (note.page, 0, format!("Page {}: {}", note.page, note.text)))
                .collect();
            entries.extend(reading.highlights.iter().map(|kept| {
                let mut entry = format!("Page {}", kept.page);
                if let Some(name) = usize::from(kept.colour)
                    .checked_sub(1)
                    .and_then(|at| COLOURS.get(at))
                {
                    entry.push_str(&format!(", {name}"));
                }
                entry.push_str(&format!(": “{}”", kept.text));
                if !kept.note.is_empty() {
                    entry.push_str(&format!(" — {}", kept.note));
                }
                (kept.page, kept.start + 1, entry)
            }));
            entries.sort_by_key(|(page, at, _)| (*page, *at));
            for (_, _, entry) in entries {
                text.push_str(&entry);
                text.push_str("\n\n");
            }
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shelf_reads_back_what_it_wrote() {
        let mut shelf = Shelf::default();
        let book = PathBuf::from("/books/war\tand peace.pdf");
        let reading = shelf.books.entry(book.clone()).or_default();
        reading.last_page = Some(120);
        reading.mode = 1;
        reading.bookmarks.push(Mark {
            page: 3,
            text: "Ball".into(),
        });
        reading.notes.push(Mark {
            page: 77,
            text: "Line one\nline two \\ done".into(),
        });
        reading.notes.push(Mark {
            page: 5,
            text: "Early".into(),
        });
        reading.highlights.push(Highlight {
            page: 5,
            start: 3,
            end: 9,
            colour: 2,
            text: "a\tline".into(),
            note: "Mind this".into(),
        });
        let read = Shelf::parse(&shelf.text());
        assert_eq!(read, shelf);
        assert!(
            Shelf::parse("H\t/a.pdf\t2\t9\t3\t1\tbackwards\t\nH\t/a.pdf\t2\t1\t3\t9\tcolour\t\n")
                .books
                .values()
                .all(|reading| reading.highlights.is_empty()),
            "a highlight ending before it starts, or of no colour there is, is left out"
        );
        assert!(
            Shelf::parse("P\trelative.pdf\t3\nB\t/a.pdf\tx\tno\nN\t/a.pdf\t0\tzero\n")
                .books
                .is_empty()
        );
        let notes = shelf.notes_text(&book);
        assert!(notes.find("Page 5").unwrap_or(usize::MAX) < notes.find("Page 77").unwrap_or(0));
        assert!(
            notes.contains("Page 5, green: “a\tline” — Mind this"),
            "{notes}"
        );
    }
}
