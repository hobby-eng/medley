//! Text kept as lines of fields between tabs, as Medley's own files keep it: a field's
//! backslash, tab and line breaks are escaped. Such a file is read whole, changed and written
//! back whole (`Kept`).
use crate::files::owner;
use std::path::Path;

/// A file of Medley's own kept as lines of fields beside the albums, for this account alone:
/// written 0600 in a 0700 folder, never through a link.
pub trait Kept: Default + Sized {
    /// The most bytes the file may hold.
    const LIMIT: u64;
    /// What goes unkept when the file cannot be read, such as "names".
    const HOLDS: &'static str;
    /// What to say when the text grows past the limit.
    const TOO_LARGE: &'static str;

    /// What the file's text holds; broken lines are skipped.
    fn parse(text: &str) -> Self;
    /// The file's text.
    fn text(&self) -> String;

    /// Reads the file: a missing file holds nothing; a file that cannot be read, a link or one
    /// too large is an error, so that it is never written over.
    fn load(path: &Path) -> Result<Self, String> {
        match owner::read(path, Self::LIMIT) {
            Ok(bytes) => Ok(Self::parse(&String::from_utf8_lossy(&bytes))),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(format!(
                "{} could not be read ({error}), so {} are not kept.",
                path.display(),
                Self::HOLDS
            )),
        }
    }

    /// Reads the file again, makes one change to what it holds and writes it back, so another
    /// window's changes made meanwhile stay; returns what was written.
    fn update(path: &Path, change: impl FnOnce(&mut Self)) -> Result<Self, String> {
        let mut kept = Self::load(path)?;
        change(&mut kept);
        let text = kept.text();
        if u64::try_from(text.len()).unwrap_or(u64::MAX) > Self::LIMIT {
            return Err(Self::TOO_LARGE.into());
        }
        if let Some(folder) = path.parent() {
            owner::folder(folder)?;
        }
        owner::replace(path, text.as_bytes(), owner::Flush::Cached)?;
        Ok(kept)
    }
}

/// A field with its backslashes, tabs and line breaks escaped, to stand on one line between
/// tabs.
pub fn escape(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('\t', "\\t")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
}

/// A field read back from what `escape` wrote.
pub fn unescape(text: &str) -> String {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_field_reads_back_what_was_escaped() {
        for text in ["plain", "a\ttab", "two\nlines", "back\\slash", "\r", ""] {
            assert_eq!(unescape(&escape(text)), text);
            assert!(!escape(text).contains(['\t', '\n', '\r']));
        }
    }
}
