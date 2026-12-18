//! Files of a folder that are not photos: books, music and video. They are listed with the
//! photos; their tile and preview are a book's or a track's cover where it has one, else a plain
//! picture of their kind, and their details are their kind, size and date. They open in their
//! own mode from the list; nothing here edits them.
use super::Inspection;
use crate::files::{self, FileKind};
use image::{Rgba, RgbaImage};
use std::path::Path;

/// The cover of a book or a track, at most `side` pixels on its longer side, or a plain picture
/// of the file's kind.
pub(in crate::workspaces::viewer::library) fn tile(
    path: &Path,
    kind: FileKind,
    side: u32,
) -> RgbaImage {
    cover(path, kind, side).unwrap_or_else(|| plain(kind))
}

fn cover(path: &Path, kind: FileKind, side: u32) -> Option<RgbaImage> {
    let bytes = cover_bytes(path, kind, side)?;
    let image = crate::media::picture::decode(&bytes, 20_000, 256 * 1024 * 1024).ok()?;
    Some(image.thumbnail(side, side).to_rgba8())
}

/// The stored picture of a book's cover (a PDF's or DjVu's first page drawn) or a track's.
fn cover_bytes(path: &Path, kind: FileKind, side: u32) -> Option<Vec<u8>> {
    match kind {
        #[cfg(feature = "books")]
        FileKind::Book => {
            use crate::media::books;
            match books::Kind::of(path)? {
                books::Kind::Pdf => crate::platform::books::pdf_page(path, 1, side).ok(),
                books::Kind::Djvu => crate::platform::books::djvu_page(path, 1, side).ok(),
                _ => books::cover(path),
            }
        }
        #[cfg(feature = "music")]
        FileKind::Music => crate::media::audio::cover(path),
        _ => {
            let _ = (path, side);
            None
        }
    }
}

/// A plain picture of a kind: a book's cover and spine, a disc, or a film frame with its play
/// mark, in quiet colours that read on light and dark themes.
fn plain(kind: FileKind) -> RgbaImage {
    let (w, h) = (240_u32, 180_u32);
    let (paper, ink) = match kind {
        FileKind::Book => ([196, 170, 128, 255], [120, 84, 46, 255]),
        FileKind::Music => ([88, 112, 150, 255], [226, 232, 242, 255]),
        FileKind::Video | FileKind::Photo => ([58, 62, 72, 255], [214, 218, 226, 255]),
    };
    RgbaImage::from_fn(w, h, |x, y| {
        let (fx, fy) = (x as f32 - w as f32 / 2.0, y as f32 - h as f32 / 2.0);
        let inside = match kind {
            // A spine down the left of a standing book.
            FileKind::Book => {
                let book = (70..170).contains(&x) && (25..155).contains(&y);
                let spine = (70..84).contains(&x) && (25..155).contains(&y);
                return Rgba(if spine {
                    ink
                } else if book {
                    paper
                } else {
                    [0, 0, 0, 0]
                });
            }
            // A disc with its hole.
            FileKind::Music => {
                let r = (fx * fx + fy * fy).sqrt();
                return Rgba(if r < 12.0 {
                    [0, 0, 0, 0]
                } else if r < 18.0 {
                    ink
                } else if r < 70.0 {
                    paper
                } else {
                    [0, 0, 0, 0]
                });
            }
            // A play mark on a dark frame.
            FileKind::Video | FileKind::Photo => {
                let in_frame = (30..210).contains(&x) && (35..145).contains(&y);
                if !in_frame {
                    return Rgba([0, 0, 0, 0]);
                }
                fx > -18.0 && fx < 26.0 && fy.abs() < (26.0 - fx) * 0.6
            }
        };
        Rgba(if inside { ink } else { paper })
    })
}

/// What a kind is called in the list and the details.
pub(in crate::workspaces::viewer::library) fn kind_name(path: &Path, kind: FileKind) -> String {
    // A zipped FictionBook is an FB2 book.
    let format = files::extension_of(path)
        .unwrap_or_default()
        .trim_end_matches(".zip")
        .to_uppercase();
    match kind {
        FileKind::Book => format!("{format} book"),
        FileKind::Music => format!("{format} music"),
        FileKind::Video => format!("{format} video"),
        FileKind::Photo => format,
    }
}

/// The details of a file that is not a photo: its kind, size and when it changed.
pub(in crate::workspaces::viewer::library) fn inspection(
    path: &Path,
    kind: FileKind,
) -> Inspection {
    let mut facts = vec![("Kind".to_owned(), kind_name(path, kind))];
    if let Ok(meta) = std::fs::metadata(path) {
        facts.push(("File size".to_owned(), files::size_text(meta.len())));
        if let Some(changed) = meta.modified().ok().and_then(files::utc_text) {
            facts.push(("Modified".to_owned(), changed));
        }
    }
    facts.push((
        "Opens".to_owned(),
        match kind {
            FileKind::Book => "In Browse, Books: Enter or a double click reads it.".to_owned(),
            FileKind::Music => "In Browse, Music: Enter or a double click plays it.".to_owned(),
            FileKind::Video | FileKind::Photo => {
                "In the program the system plays video with: Enter or a double click.".to_owned()
            }
        },
    ));
    Inspection {
        facts,
        survey: Default::default(),
        cleanable: false,
        jpeg: false,
        properties: Vec::new(),
    }
}
