//! The worker's part of View → Compare: the photos read and scaled for the screen, and where the
//! second differs from the first, on a thread of its own so previews go on meanwhile.
use super::{Event, decode_bytes, send};
use crate::files;
use crate::media::align::{self, Align, Fit};
use slint::{Rgba8Pixel, SharedPixelBuffer};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
};

/// The longest side a compared photo keeps: enough for a large screen. Four previews take up to
/// 100 MiB, the first two again while they are compared.
const SIDE: u32 = 2560;

/// What Compare shows of one photo.
pub(in crate::workspaces::viewer::library) struct Shown {
    pub name: String,
    /// Its size in pixels and in bytes.
    pub info: String,
    pub pixels: SharedPixelBuffer<Rgba8Pixel>,
}

/// What Compare shows: each photo and, with two or more, where the second differs from the first,
/// the share of pixels that changed and whether the second photo had to change shape to match.
pub(in crate::workspaces::viewer::library) struct Compared {
    pub photos: Vec<Shown>,
    pub difference: SharedPixelBuffer<Rgba8Pixel>,
    pub changed: f64,
    pub stretched: bool,
    /// For each photo, where the points of the first lie in it, both in their own full size,
    /// where it is laid over the first.
    pub fits: Vec<Option<Fit>>,
    /// Why a photo could not be laid over the first.
    pub note: Option<&'static str>,
}

const UNLIKE: &str = "Medley found no way to lay the photos over each other: mark three points in \
                      both instead.";
const LINED: &str = "The three points lie nearly in a line, or not in the same order: move one.";

/// Reads the photos and compares the first two, when there are two, on a thread; the window gets
/// `Event::Compared` for comparison `g`, unless `current` has moved past it meanwhile.
pub(super) fn start(
    events: &mpsc::Sender<Event>,
    g: u64,
    paths: Vec<PathBuf>,
    how: Align,
    current: Arc<AtomicU64>,
) {
    let sender = events.clone();
    let started = std::thread::Builder::new()
        .name("viewer-compare".into())
        .spawn(move || {
            let still = || current.load(Ordering::Relaxed) == g;
            if let Some(result) = compare(&paths, &how, &still) {
                let _ = send(&sender, Event::Compared(g, result));
            }
        });
    if let Err(error) = started {
        let _ = send(
            events,
            Event::Compared(
                g,
                Err(format!("Medley could not start the comparison: {error}")),
            ),
        );
    }
}

/// The comparison, `None` once `still` no longer holds.
fn compare(
    paths: &[PathBuf],
    how: &Align,
    still: &dyn Fn() -> bool,
) -> Option<Result<Box<Compared>, String>> {
    if paths.is_empty() {
        return Some(Err("Select a photo to compare.".into()));
    }
    let mut first_two: Vec<image::RgbaImage> = Vec::with_capacity(2);
    let (mut fits, mut note) = (Vec::with_capacity(paths.len()), None);
    let mut first_share = (1.0, 1.0);
    let mut photos = Vec::with_capacity(paths.len());
    for path in paths {
        if !still() {
            return None;
        }
        let name = files::label(path);
        let read = super::thumbnails::read_when_free(path)
            .map_err(|e| format!("{name}: {e}"))
            .and_then(|bytes| {
                let image =
                    decode_bytes(&bytes).map_err(|e| format!("{name} could not be read: {e}"))?;
                Ok((image, bytes.len()))
            });
        let (image, bytes) = match read {
            Ok(read) => read,
            Err(error) => return Some(Err(error)),
        };
        let info = format!(
            "{} × {} · {}",
            image.width(),
            image.height(),
            files::size_text(u64::try_from(bytes).unwrap_or(u64::MAX))
        );
        let whole = (f64::from(image.width()), f64::from(image.height()));
        let mut small = if image.width() > SIDE || image.height() > SIDE {
            image.thumbnail(SIDE, SIDE).to_rgba8()
        } else {
            image.to_rgba8()
        };
        drop(image);
        // How many times larger the photo is than what shows.
        let share = (
            whole.0 / f64::from(small.width()),
            whole.1 / f64::from(small.height()),
        );
        let mut name = name;
        let mut fit = None;
        match first_two.first() {
            None => first_share = share,
            Some(first) if *how != Align::No => {
                fit = laid_over(first, &small, how, still);
                if !still() {
                    return None;
                }
                if let Some(fit) = &fit {
                    small = align::laid(&small.into(), fit, first.dimensions());
                    name.push_str(", aligned");
                } else {
                    note = Some(if *how == Align::Itself { UNLIKE } else { LINED });
                }
            }
            Some(_) => {}
        }
        fits.push(fit.map(|fit| fit.scaled(first_share, share)));
        photos.push(Shown {
            name,
            info,
            pixels: SharedPixelBuffer::clone_from_slice(
                small.as_raw(),
                small.width(),
                small.height(),
            ),
        });
        if first_two.len() < 2 {
            first_two.push(small);
        }
    }
    if !still() {
        return None;
    }
    // One photo waits for another to be compared with.
    let [a, b] = first_two.as_slice() else {
        return Some(Ok(Box::new(Compared {
            photos,
            difference: SharedPixelBuffer::new(1, 1),
            changed: 0.0,
            stretched: false,
            fits,
            note,
        })));
    };
    // Shapes more than one percent apart are stretched to compare.
    let ratio = |image: &image::RgbaImage| f64::from(image.width()) / f64::from(image.height());
    let stretched = (ratio(a) / ratio(b) - 1.0).abs() > 0.01;
    let found = if fits.get(1).is_some_and(Option::is_some) {
        crate::media::compare::difference(a, &filled(b, a))
    } else {
        crate::media::compare::difference(a, b)
    };
    let difference = SharedPixelBuffer::clone_from_slice(
        found.image.as_raw(),
        found.image.width(),
        found.image.height(),
    );
    Some(Ok(Box::new(Compared {
        photos,
        difference,
        changed: found.changed,
        stretched,
        fits,
        note,
    })))
}

/// Where the points of the first photo lie in the second, as `how` says.
fn laid_over(
    first: &image::RgbaImage,
    second: &image::RgbaImage,
    how: &Align,
    still: &dyn Fn() -> bool,
) -> Option<Fit> {
    let points = |points: &[align::Point; 3], of: &image::RgbaImage| {
        // A share is counted from the photo's corner, a pixel's place from its middle.
        points.map(|(x, y)| {
            (
                x * f64::from(of.width()) - 0.5,
                y * f64::from(of.height()) - 0.5,
            )
        })
    };
    match how {
        Align::No => None,
        Align::Itself => align::found(&first.clone().into(), &second.clone().into(), still),
        Align::Points(from, to) => Fit::by_points(points(from, first), points(to, second)),
    }
}

/// The photo with the first one's own pixels where it does not reach: nothing differs there.
fn filled(over: &image::RgbaImage, first: &image::RgbaImage) -> image::RgbaImage {
    let mut over = over.clone();
    for (pixel, under) in over.pixels_mut().zip(first.pixels()) {
        if pixel.0[3] == 0 {
            *pixel = *under;
        }
    }
    over
}
