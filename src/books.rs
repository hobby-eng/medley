//! What Medley keeps of the books read, in `books.txt` beside the albums (by default
//! `~/.local/share/medley`) for this account alone, never in the books: the last page of each book, its bookmarks and its notes, each tied
//! to a page. Lines are `P`, `B` or `N`, the book's path, the page and, for a bookmark or a note,
//! its text, separated by tabs; a tab, a line break and a backslash in a field are escaped.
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

/// What is kept of one book.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reading {
    pub last_page: Option<usize>,
    pub bookmarks: Vec<Mark>,
    pub notes: Vec<Mark>,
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
                "B" => reading.bookmarks.push(Mark { page, text }),
                "N" => reading.notes.push(Mark { page, text }),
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
            let mut notes = reading.notes.clone();
            notes.sort_by_key(|note| note.page);
            for note in notes {
                text.push_str(&format!("Page {}: {}\n\n", note.page, note.text));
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
        let read = Shelf::parse(&shelf.text());
        assert_eq!(read, shelf);
        assert!(
            Shelf::parse("P\trelative.pdf\t3\nB\t/a.pdf\tx\tno\nN\t/a.pdf\t0\tzero\n")
                .books
                .is_empty()
        );
        let notes = shelf.notes_text(&book);
        assert!(notes.find("Page 5").unwrap_or(usize::MAX) < notes.find("Page 77").unwrap_or(0));
    }
}
