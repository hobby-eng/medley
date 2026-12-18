//! A signature drawn once on the signature pad and kept for this account alone: the lines of a
//! pen, lifted between them, in the pad's pixels, and the ink. It is laid on a photo as one
//! stroke of the Draw tool, which stays an object that can be moved and resized like any other.
use super::draw::{Fill, Look, MOST_POINTS, Shape, Stroke, Tip};
use crate::files;
use std::path::{Path, PathBuf};

/// The most lines, the pen lifted between them, a signature keeps.
const MOST_LINES: usize = 256;
/// The largest place on the pad, in its pixels.
const LARGEST: f64 = 8192.0;
/// The longest signature file read, in bytes.
const MAX_FILE: u64 = 256 * 1024;
/// A signature's line is its height over this thick, on a photo and on a page.
pub const THICKNESS: f64 = 25.0;
/// The narrowest a signature's shape is taken to be, width over height: a single upright
/// stroke gets a box of its own.
const NARROWEST: f64 = 0.01;

/// The ink a signature is laid in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Ink {
    #[default]
    Black,
    Blue,
}

impl Ink {
    /// The ink of the pad's choice, 0 black, 1 blue.
    pub fn from_index(index: i32) -> Self {
        if index == 1 { Self::Blue } else { Self::Black }
    }

    pub fn index(self) -> i32 {
        i32::from(self == Self::Blue)
    }

    pub fn colour(self) -> [u8; 3] {
        match self {
            Self::Black => [16, 16, 20],
            Self::Blue => [22, 46, 128],
        }
    }

    fn word(self) -> &'static str {
        match self {
            Self::Black => "black",
            Self::Blue => "blue",
        }
    }
}

/// Lines of points, the pen lifted between them.
pub type Lines = Vec<Vec<(f64, f64)>>;

/// A signature: its lines in the pad's pixels and its ink.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Signature {
    lines: Lines,
    pub ink: Ink,
}

impl Signature {
    /// A signature from the pad's path, `M x y L x y …` as the window draws it: a line begins at
    /// each M. A dot, a line of one point, is kept as a point twice. `None` without any line,
    /// past `MOST_POINTS` points or `MOST_LINES` lines, or with a place off the pad.
    pub fn from_path(path: &str, ink: Ink) -> Option<Self> {
        let mut lines: Lines = Vec::new();
        let mut words = path.split_ascii_whitespace();
        while let Some(word) = words.next() {
            let begins = match word {
                "M" => true,
                "L" => false,
                _ => return None,
            };
            let x = words.next()?.parse::<f64>().ok()?;
            let y = words.next()?.parse::<f64>().ok()?;
            if !(0.0..=LARGEST).contains(&x) || !(0.0..=LARGEST).contains(&y) {
                return None;
            }
            match lines.last_mut() {
                Some(line) if !begins => line.push((x, y)),
                None if !begins => return None,
                _ => lines.push(vec![(x, y)]),
            }
        }
        for line in &mut lines {
            if line.len() == 1 {
                line.push(line[0]);
            }
        }
        let points: usize = lines.iter().map(Vec::len).sum();
        (!lines.is_empty() && lines.len() <= MOST_LINES && points <= MOST_POINTS)
            .then_some(Self { lines, ink })
    }

    /// The pad's path for the signature, fitted into a pad of `width` × `height` pixels with a
    /// margin, its shape kept.
    pub fn path(&self, (width, height): (f64, f64)) -> String {
        let margin = 12.0;
        let room = (
            (width - 2.0 * margin).max(1.0),
            (height - 2.0 * margin).max(1.0),
        );
        self.path_fitted(|aspect| {
            let box_w = room.0.min(room.1 * aspect);
            let box_h = box_w / aspect;
            ((width - box_w) / 2.0, (height - box_h) / 2.0, box_w, box_h)
        })
    }

    /// The window's path for the signature filling a box `width` wide and as tall as its shape
    /// asks, from the top left.
    #[cfg(feature = "books")]
    pub fn path_in(&self, width: f64) -> String {
        self.path_fitted(|aspect| (0.0, 0.0, width, width / aspect))
    }

    /// The window's path, `M x y L x y …`, for the signature in the box `place` gives for its
    /// shape: left, top, width and height.
    fn path_fitted(&self, place: impl FnOnce(f64) -> (f64, f64, f64, f64)) -> String {
        let Some((aspect, lines)) = self.normalized() else {
            return String::new();
        };
        let (left, top, width, height) = place(aspect);
        let mut text = String::new();
        for line in &lines {
            for (n, &(x, y)) in line.iter().enumerate() {
                let word = if n == 0 { "M" } else { "L" };
                text.push_str(&format!(
                    "{word} {:.1} {:.1} ",
                    left + x * width,
                    top + y * height
                ));
            }
        }
        text.trim_end().to_owned()
    }

    /// The box the points span: left, top, width and height.
    fn extent(&self) -> Option<(f64, f64, f64, f64)> {
        self.lines.first()?;
        let (x0, y0, x1, y1) = super::draw::extent(self.lines.iter().flatten().copied());
        Some((x0, y0, x1 - x0, y1 - y0))
    }

    /// Its shape, width over height but no narrower than `NARROWEST`, and its lines with each
    /// point a share of the box the points span, 0 to 1 across and down; a side of under a pixel
    /// counts as one.
    pub fn normalized(&self) -> Option<(f64, Lines)> {
        let (x0, y0, w, h) = self.extent()?;
        let (w, h) = (w.max(1.0), h.max(1.0));
        let lines = self
            .lines
            .iter()
            .map(|line| {
                line.iter()
                    .map(|&(x, y)| ((x - x0) / w, (y - y0) / h))
                    .collect()
            })
            .collect();
        Some(((w / h).max(NARROWEST), lines))
    }

    /// Its points and lines, as the pad counts them.
    pub fn counts(&self) -> (usize, usize) {
        (self.lines.iter().map(Vec::len).sum(), self.lines.len())
    }

    /// The stroke that lays the signature on a photo of this size: at most a quarter of the
    /// photo wide and a sixth of it tall, in the bottom right corner, in its ink with a pen's even
    /// line a twenty-fifth of its height thick, at least a pixel.
    pub fn stroke(&self, (width, height): (u32, u32)) -> Option<Stroke> {
        let (aspect, lines) = self.normalized()?;
        if width == 0 || height == 0 {
            return None;
        }
        let (pw, ph) = (f64::from(width), f64::from(height));
        let box_w = (pw * 0.25).min(ph / 6.0 * aspect);
        let box_h = box_w / aspect;
        let margin = pw.min(ph) * 0.04;
        let (left, top) = (pw - margin - box_w, ph - margin - box_h);
        let shorter = pw.min(ph);
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "between 1 and 100"
        )]
        let thick = (box_h / THICKNESS / shorter * 1000.0)
            .round()
            .clamp(1.0, 100.0) as u16;
        let mut points = Vec::new();
        let mut lifts = Vec::new();
        for line in &lines {
            if !points.is_empty() {
                lifts.push(points.len());
            }
            points.extend(line.iter().map(|&(x, y)| {
                (
                    ((left + x * box_w) / pw).clamp(0.0, 1.0),
                    ((top + y * box_h) / ph).clamp(0.0, 1.0),
                )
            }));
        }
        Some(Stroke {
            shape: Shape::Pen,
            points,
            lifts,
            look: Look {
                width: thick,
                colour: self.ink.colour(),
                opacity: 100,
                tip: Tip::Pen,
                fill: Fill::Outline,
            },
        })
    }

    /// The signature as its file keeps it: the ink, then one line of x and y pairs for each
    /// line of the pen.
    fn text(&self) -> String {
        let mut text = format!(
            "# A signature drawn in Medley: the ink, then each line of the pen as x y pairs.\nink {}\n",
            self.ink.word()
        );
        for line in &self.lines {
            text.push_str("line");
            for &(x, y) in line {
                text.push_str(&format!(" {x:.1} {y:.1}"));
            }
            text.push('\n');
        }
        text
    }

    /// A signature from its file's text; `None` when it holds none that the pad could draw.
    fn parse(text: &str) -> Option<Self> {
        let mut ink = Ink::Black;
        let mut path = String::new();
        for row in text.lines() {
            let mut words = row.split_ascii_whitespace();
            match words.next() {
                Some("ink") => {
                    ink = if words.next() == Some("blue") {
                        Ink::Blue
                    } else {
                        Ink::Black
                    };
                }
                Some("line") => {
                    let numbers: Vec<&str> = words.collect();
                    if numbers.len() < 2 || !numbers.len().is_multiple_of(2) {
                        return None;
                    }
                    for (n, pair) in numbers.chunks(2).enumerate() {
                        let word = if n == 0 { "M" } else { "L" };
                        path.push_str(&format!("{word} {} {} ", pair[0], pair[1]));
                    }
                }
                _ => {}
            }
        }
        Self::from_path(&path, ink)
    }
}

/// Where the signature is kept: beside Settings, in this account's own folder.
#[cfg(not(test))]
fn file() -> Option<PathBuf> {
    Some(
        files::base_folder(files::BaseFolder::Config)?
            .join("medley")
            .join("signature.txt"),
    )
}

/// Tests keep their signature in a folder of their own, never in the person's settings; it goes
/// when the test's thread ends.
#[cfg(test)]
fn file() -> Option<PathBuf> {
    struct Scratch(PathBuf);
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    thread_local! {
        static FOLDER: Scratch = Scratch(files::scratch_folder("signature-kept"));
    }
    Some(FOLDER.with(|folder| folder.0.join("medley").join("signature.txt")))
}

/// The kept signature, read only from a regular file of this account's private folder, not
/// through a link; `None` when there is none.
pub fn load() -> Option<Signature> {
    load_from(&file()?)
}

fn load_from(path: &Path) -> Option<Signature> {
    let folder = path.parent()?;
    files::owner::check_private(folder).ok()?;
    let bytes = files::owner::read(path, MAX_FILE).ok()?;
    Signature::parse(&String::from_utf8(bytes).ok()?)
}

/// Keeps the signature for this account alone (folder 0700, file 0600), replacing the old one
/// in one step.
pub fn save(signature: &Signature) -> Result<(), String> {
    save_at(
        &file().ok_or("No home folder to keep the signature in.")?,
        signature,
    )
}

fn save_at(path: &Path, signature: &Signature) -> Result<(), String> {
    if let Some(folder) = path.parent() {
        files::owner::folder(folder)?;
        files::owner::check_private(folder)?;
    }
    files::owner::replace(
        path,
        signature.text().as_bytes(),
        files::owner::Flush::Synced,
    )
}

/// Takes the kept signature away; nothing kept is no error.
pub fn forget() -> Result<(), String> {
    let path = file().ok_or("No home folder to keep the signature in.")?;
    match std::fs::remove_file(path) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
            Err(format!("The signature stays: {error}"))
        }
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pads_path_becomes_lines_and_back() {
        let signature = Signature::from_path("M 10 20 L 30 40 L 50 20 M 60 60", Ink::Blue).unwrap();
        assert_eq!(signature.lines.len(), 2);
        assert_eq!(
            signature.lines[1],
            [(60.0, 60.0), (60.0, 60.0)],
            "a dot kept twice"
        );
        let kept = Signature::parse(&signature.text()).unwrap();
        assert_eq!(kept, signature, "the file keeps it whole");
        // Fitted into a pad of the same shape the path starts at the margin.
        assert!(signature.path((200.0, 200.0)).starts_with("M "));
        for wrong in ["", "L 1 2", "M 1", "M -1 2", "M 1 2 Z", "M 1 2 L 99999 2"] {
            assert!(
                Signature::from_path(wrong, Ink::Black).is_none(),
                "{wrong:?}"
            );
        }
        let many = "M 1 1 ".repeat(MOST_LINES + 1);
        assert!(
            Signature::from_path(&many, Ink::Black).is_none(),
            "too many lines"
        );
    }

    #[test]
    fn a_signature_lies_in_the_bottom_right_corner_with_its_pen_lifted() {
        let signature = Signature::from_path("M 0 0 L 100 20 M 0 20 L 100 0", Ink::Black).unwrap();
        let stroke = signature.stroke((1000, 600)).unwrap();
        assert_eq!(stroke.lifts, [2]);
        let (left, top, width, height) = stroke.span();
        assert!(
            (width - 0.25).abs() < 1e-9,
            "a quarter of the width: {width}"
        );
        // A tall one is held to a sixth of the height.
        let tall = Signature::from_path("M 0 0 L 10 100", Ink::Black)
            .unwrap()
            .stroke((1000, 600))
            .unwrap();
        assert!((tall.span().3 - 1.0 / 6.0).abs() < 1e-9);
        assert!(left + width < 1.0 && top + height < 1.0 && left > 0.5 && top > 0.5);
        // The lines cross in the middle; the pen never went along the bottom from the end of
        // the first to the start of the second.
        let at = |x: f64, y: f64| ((left + width * x) * 1000.0, (top + height * y) * 600.0);
        let size = (1000, 600);
        let (middle, bottom) = (at(0.5, 0.5), at(0.5, 1.0));
        assert!(stroke.near(size, middle, 0.5), "the lines are drawn");
        assert!(!stroke.near(size, bottom, 0.5), "but not joined");
    }

    #[cfg(unix)]
    #[test]
    fn the_file_is_this_accounts_alone() {
        use std::os::unix::fs::PermissionsExt;
        let folder = crate::files::scratch_folder("signature");
        let path = folder.join("medley").join("signature.txt");
        let signature = Signature::from_path("M 1 2 L 3 4", Ink::Black).unwrap();
        save_at(&path, &signature).unwrap();
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&path), 0o600);
        assert_eq!(mode(path.parent().unwrap()), 0o700);
        assert_eq!(load_from(&path), Some(signature));
        std::fs::remove_dir_all(folder).unwrap();
    }
}
