//! Files of a folder that are not photos: books, music and video. They are listed with the
//! photos; their tile and preview are the cover a book, a track or a video carries, a video's
//! frame where FFmpeg is installed, else a plain picture of their kind; their details are what
//! each kind says of itself. They open in their own mode from the list; nothing here edits them.
use super::{
    Inspection,
    properties::{FILE, Line},
};
use crate::files::{self, FileKind};
use image::{Rgba, RgbaImage};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// The most pixel bytes of tiles kept in memory.
const TILE_BYTES: usize = 48 * 1024 * 1024;

/// The tiles drawn last, kept in memory so a scroll back reads no book and starts no program
/// again. They stay out of the shared thumbnail cache, which other programs read: a drawn tile is
/// no picture of the file.
#[derive(Default)]
pub(in crate::workspaces::viewer::library) struct Tiles(
    Mutex<VecDeque<(TileKey, RgbaImage, bool)>>,
);

/// A tile is the same while its file keeps its path and is not written.
#[derive(PartialEq, Eq)]
struct TileKey {
    path: PathBuf,
    stamp: Option<super::Stamp>,
    side: u32,
}

impl Tiles {
    /// The tile of `path`, kept or drawn now, and whether it is upright however a video is
    /// turned. One of a file written meanwhile is drawn again, so that it shows the file as the
    /// list is about to have it.
    pub(in crate::workspaces::viewer::library) fn tile(
        &self,
        path: &Path,
        kind: FileKind,
        side: u32,
    ) -> (RgbaImage, bool) {
        let key = || TileKey {
            path: path.to_path_buf(),
            stamp: super::stamp_of(path),
            side,
        };
        let mut before = key();
        let lock = || {
            self.0
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
        };
        if let Some((_, image, upright)) = lock().iter().find(|(k, ..)| *k == before) {
            return (image.clone(), *upright);
        }
        let (mut image, mut upright, mut lasting) = drawn(path, kind, side);
        let after = key();
        if before != after {
            before = after;
            (image, upright, lasting) = drawn(path, kind, side);
        }
        // A plain video tile is drawn again later: FFmpeg may give a frame then.
        if !lasting {
            return (image, upright);
        }
        let mut kept = lock();
        kept.push_back((before, image.clone(), upright));
        let mut total: usize = kept.iter().map(|(_, image, _)| image.as_raw().len()).sum();
        while total > TILE_BYTES {
            let Some((_, old, _)) = kept.pop_front() else {
                break;
            };
            total -= old.as_raw().len();
        }
        (image, upright)
    }
}

/// The cover of a book, a track or a video, or a video's frame, at most `side` pixels on its
/// longer side, else a plain picture of the file's kind; and whether it is upright however a
/// video is turned, as a cover and a plain picture are.
pub(in crate::workspaces::viewer::library) fn tile(
    path: &Path,
    kind: FileKind,
    side: u32,
) -> (RgbaImage, bool) {
    let (image, upright, _) = drawn(path, kind, side);
    (image, upright)
}

/// The tile, whether it is upright however a video is turned (a cover, or a plain picture), and
/// whether it lasts: a picture found, or a plain one no later try can replace (no program was held
/// or ran out of time while it was looked for).
fn drawn(path: &Path, kind: FileKind, side: u32) -> (RgbaImage, bool, bool) {
    let (bytes, frame, lasting) = picture(path, kind, side);
    let image = bytes.and_then(|bytes| {
        let image = crate::media::picture::decode(&bytes, 20_000, 256 * 1024 * 1024).ok()?;
        Some(image.thumbnail(side, side).to_rgba8())
    });
    match image {
        Some(image) => (image, !frame, true),
        None => (plain(kind), true, lasting && !crate::platform::tools_held()),
    }
}

/// The stored picture of a book's cover (a PDF's or DjVu's first page drawn), a track's, or a
/// video's: the cover it carries, else a frame where FFmpeg is installed; whether it is such a
/// frame; and whether a later try would give the same.
fn picture(path: &Path, kind: FileKind, side: u32) -> (Option<Vec<u8>>, bool, bool) {
    match kind {
        #[cfg(feature = "books")]
        FileKind::Book => {
            use crate::media::books;
            let bytes = match books::Kind::of(path) {
                Some(books::Kind::Pdf) => crate::platform::books::pdf_page(path, 1, side).ok(),
                Some(books::Kind::Djvu) => crate::platform::books::djvu_page(path, 1, side).ok(),
                Some(_) => books::cover(path),
                None => None,
            };
            (bytes, false, true)
        }
        #[cfg(feature = "music")]
        FileKind::Music => (crate::media::audio::cover(path), false, true),
        FileKind::Video => match crate::media::video::cover(path) {
            Some(bytes) => (Some(bytes), false, true),
            None => match crate::platform::video::frame(path, side.min(1920)) {
                crate::platform::video::Frame::Png(png) => (Some(png), true, true),
                crate::platform::video::Frame::None => (None, false, true),
                crate::platform::video::Frame::Later => (None, false, false),
            },
        },
        _ => {
            let _ = (path, side);
            (None, false, true)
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

/// What a kind is called in the list.
pub(in crate::workspaces::viewer::library) fn kind_name(path: &Path, kind: FileKind) -> String {
    let format = format_name(path);
    match kind {
        FileKind::Book => format!("{format} book"),
        FileKind::Music => format!("{format} music"),
        FileKind::Video => format!("{format} video"),
        FileKind::Photo => format,
    }
}

/// A file's format as its name gives it: a zipped FictionBook is an FB2 book.
fn format_name(path: &Path) -> String {
    files::extension_of(path)
        .unwrap_or_default()
        .trim_end_matches(".zip")
        .to_uppercase()
}

/// The details of a file that is not a photo: what its kind says of itself, then its size and
/// when it changed.
pub(in crate::workspaces::viewer::library) fn inspection(
    path: &Path,
    kind: FileKind,
) -> Inspection {
    let mut facts = Facts::default();
    match kind {
        #[cfg(feature = "books")]
        FileKind::Book => book_facts(&mut facts, path),
        #[cfg(feature = "music")]
        FileKind::Music => track_facts(&mut facts, path),
        FileKind::Video => video_facts(&mut facts, path),
        _ => facts.add("Format", Some(format_name(path))),
    }
    if let Ok(meta) = std::fs::metadata(path) {
        facts.add("File size", Some(files::size_text(meta.len())));
        facts.add("Modified", meta.modified().ok().and_then(files::utc_text));
    }
    let facts = facts.0;
    // Where the file is and whose, as for a photo, after what its kind says of itself.
    let about = files::details::about(path);
    let mut properties: Vec<Line> = Vec::new();
    for (label, value) in facts.iter().chain(&about) {
        if !properties.iter().any(|line| line.label == *label) {
            properties.push(Line::fact(FILE, label, value));
        }
    }
    Inspection {
        facts,
        more: Vec::new(),
        survey: Default::default(),
        cleanable: false,
        jpeg: false,
        properties,
    }
}

/// Rows of the details, a row only where its value is known.
#[derive(Default)]
struct Facts(Vec<(String, String)>);

impl Facts {
    fn add(&mut self, label: &str, value: Option<String>) {
        if let Some(value) = value.filter(|v| !v.trim().is_empty()) {
            self.0.push((label.to_owned(), value));
        }
    }
}

/// A book's pages first, then its language, format and authors, then what else it names.
#[cfg(feature = "books")]
fn book_facts(facts: &mut Facts, path: &Path) {
    let book = crate::media::books::details(path);
    facts.add("Pages", book.pages.map(|p| p.to_string()));
    facts.add("Reader pages", book.reader_pages.map(|p| p.to_string()));
    facts.add(
        "Printed pages",
        book.printed_pages.map(|p| format!("about {p}")),
    );
    facts.add("Language", book.language.as_deref().map(language));
    facts.add("Format", Some(format_name(path)));
    let label = if book.authors.len() > 1 {
        "Authors"
    } else {
        "Author"
    };
    facts.add(label, Some(book.authors.join(", ")));
    facts.add("Title", book.title);
    facts.add("Series", book.series);
    facts.add("Publisher", book.publisher);
    facts.add("Year", book.year);
    facts.add("ISBN", book.isbn);
    facts.add("Annotation", book.annotation);
}

/// A language code with its name, such as "Russian (ru)"; a code Medley does not name stays a
/// code.
#[cfg(feature = "books")]
fn language(code: &str) -> String {
    const NAMES: [(&str, &str); 27] = [
        ("ar", "Arabic"),
        ("be", "Belarusian"),
        ("bg", "Bulgarian"),
        ("cs", "Czech"),
        ("de", "German"),
        ("el", "Greek"),
        ("en", "English"),
        ("es", "Spanish"),
        ("fi", "Finnish"),
        ("fr", "French"),
        ("he", "Hebrew"),
        ("hr", "Croatian"),
        ("hu", "Hungarian"),
        ("it", "Italian"),
        ("ja", "Japanese"),
        ("kk", "Kazakh"),
        ("ko", "Korean"),
        ("nl", "Dutch"),
        ("pl", "Polish"),
        ("pt", "Portuguese"),
        ("ro", "Romanian"),
        ("ru", "Russian"),
        ("sr", "Serbian"),
        ("sv", "Swedish"),
        ("tr", "Turkish"),
        ("uk", "Ukrainian"),
        ("zh", "Chinese"),
    ];
    let primary = crate::platform::primary_language(code);
    NAMES
        .iter()
        .find(|(short, _)| *short == primary)
        .map_or_else(|| code.to_owned(), |(_, name)| format!("{name} ({code})"))
}

/// A track's tags, then its sound.
#[cfg(feature = "music")]
fn track_facts(facts: &mut Facts, path: &Path) {
    let track = crate::media::audio::facts(path);
    facts.add("Title", track.title);
    facts.add("Artist", track.artist);
    facts.add("Album", track.album);
    facts.add("Track", track.track.map(|t| t.to_string()));
    facts.add("Year", track.year.map(|y| y.to_string()));
    facts.add("Genre", track.genre);
    #[expect(clippy::cast_precision_loss, reason = "seconds of a track")]
    facts.add("Length", track.seconds.map(|s| files::clock_text(s as f64)));
    facts.add(
        "Bitrate",
        track.bitrate.map(|kbps| format!("{kbps} kbit/s")),
    );
    facts.add("Sample rate", track.sample_rate.map(hertz_text));
    facts.add(
        "Channels",
        track.channels.map(|c| channels_text(u32::from(c))),
    );
    facts.add("Format", Some(format_name(path)));
}

/// A video's length, picture and sound, read from its container, else through `ffprobe`.
fn video_facts(facts: &mut Facts, path: &Path) {
    use crate::media::video;
    let length = std::fs::metadata(path).map_or(0, |m| m.len());
    let video = video::facts(path).or_else(|| {
        crate::platform::video::probe(path).map(|text| video::from_probe(&text, length))
    });
    let Some(video) = video else {
        facts.add("Format", Some(format_name(path)));
        return;
    };
    facts.add("Length", video.seconds.map(files::clock_text));
    let size = video.shown_size();
    facts.add("Picture", size.map(|(w, h)| format!("{w} × {h}")));
    facts.add(
        "Frame rate",
        video
            .frame_rate
            .map(|rate| format!("{} frames/s", trimmed(rate, 3))),
    );
    facts.add("Video", video.video_codec);
    let sound = [
        video.sample_rate.map(hertz_text),
        video.channels.map(channels_text),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(", ");
    facts.add(
        "Sound",
        video.audio_codec.map(|codec| {
            if sound.is_empty() {
                codec
            } else {
                format!("{codec}, {sound}")
            }
        }),
    );
    #[expect(clippy::cast_precision_loss, reason = "bits a second of a video")]
    facts.add(
        "Bitrate",
        video
            .bitrate
            .map(|bits| format!("{} Mbit/s", trimmed(bits as f64 / 1e6, 1))),
    );
    let format = format_name(path);
    facts.add(
        "Format",
        Some(if video.container.is_empty() || video.container == format {
            format
        } else {
            format!("{format} ({})", video.container)
        }),
    );
}

/// A number with at most `places` decimals, trailing zeros left off.
fn trimmed(value: f64, places: usize) -> String {
    let text = format!("{value:.places$}");
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    }
}

fn hertz_text(rate: u32) -> String {
    format!("{} kHz", trimmed(f64::from(rate) / 1000.0, 1))
}

fn channels_text(channels: u32) -> String {
    match channels {
        1 => "mono".into(),
        2 => "stereo".into(),
        n => format!("{n} channels"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_read_short() {
        assert_eq!(trimmed(29.970_029, 3), "29.97");
        assert_eq!(trimmed(25.0, 3), "25");
        assert_eq!(hertz_text(44_100), "44.1 kHz");
        assert_eq!(hertz_text(48_000), "48 kHz");
        assert_eq!(channels_text(2), "stereo");
        assert_eq!(channels_text(6), "6 channels");
    }

    #[cfg(feature = "books")]
    #[test]
    fn languages_read_by_name() {
        assert_eq!(language("ru"), "Russian (ru)");
        assert_eq!(language("en-GB"), "English (en-GB)");
        assert_eq!(language("xx"), "xx");
    }
}
