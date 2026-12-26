//! The photo the batch window shows, before and after its steps, drawn on a thread of its own from
//! a reduced copy: what was asked for last counts, so the window never waits. The thread ends as
//! the window closes or StegoCode opens, and starts again once that is closed.
use super::super::{
    export,
    io::{Stamp, decode_bytes, pixels, stamp_of, thumbnails},
};
use super::writing::{self, Named};
use crate::media::{
    batch::{About, Chain},
    frames,
};
use image::{DynamicImage, GrayImage, RgbImage};
use slint::{Rgba8Pixel, SharedPixelBuffer};
use std::{
    cell::RefCell,
    hash::{DefaultHasher, Hasher},
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc, Condvar, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

/// The largest copy the steps go over, as the editor's.
const SHOWN: (u32, u32) = (1600, 1200);
/// How long the thread waits at once, so that it stops soon after StegoCode opens.
const NAP: Duration = Duration::from_millis(100);
/// How long a preview may take while a newer one of the same photo waits: a slider that moves
/// on still shows something.
const PATIENCE: Duration = Duration::from_millis(300);
/// How many subjects are kept: going back to a photo does not look for it again.
const MASKS: usize = 6;

type Pixels = SharedPixelBuffer<Rgba8Pixel>;

/// What the window shows: a photo and the steps it goes through.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Want {
    pub photo: Named,
    pub chain: Chain,
}

/// The photo as its file has it.
pub(super) struct Before {
    pub picture: Pixels,
    pub size: (u32, u32),
}

/// The photo after its steps.
pub(super) struct After {
    pub picture: Pixels,
    pub size: (u32, u32),
    /// The name its new file would get.
    pub name: String,
    /// It has to keep to a size in bytes, for which it may get fewer pixels.
    pub fitted: bool,
    /// What its file cannot take from the photo's.
    pub lost: Option<&'static str>,
}

impl After {
    /// The new file in a line.
    pub fn says(&self) -> String {
        let (width, height) = self.size;
        let most = if self.fitted { " at most" } else { "" };
        let lost = self.lost.map(|lost| format!(", {lost}"));
        format!(
            "{}, {width} × {height}{most}{}",
            self.name,
            lost.unwrap_or_default()
        )
    }
}

#[derive(Default)]
struct Board {
    /// What is asked for, and its number.
    want: Option<(u64, Want)>,
    before: Option<Result<Before, String>>,
    after: Option<Result<After, String>>,
    said: Option<String>,
    /// The number of the newest preview drawn.
    drawn: u64,
}

#[derive(Default)]
struct Shared {
    board: Mutex<Board>,
    changed: Condvar,
    stop: AtomicBool,
}

impl Shared {
    fn board(&self) -> MutexGuard<'_, Board> {
        self.board.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn goes_on(&self) -> bool {
        !self.stop.load(Ordering::Relaxed) && !thumbnails::held()
    }

    /// Whether the preview `number`, begun at `since`, is still worth its time: it is the newest,
    /// or is of the photo the newest is of and was begun a moment ago.
    fn wanted(&self, number: u64, want: &Want, since: Instant) -> bool {
        self.goes_on()
            && self.board().want.as_ref().is_some_and(|(newest, now)| {
                *newest == number || now.photo.path == want.photo.path && since.elapsed() < PATIENCE
            })
    }
}

/// What the thread has drawn since the window last looked.
#[derive(Default)]
pub(super) struct News {
    pub before: Option<Result<Before, String>>,
    pub after: Option<Result<After, String>>,
    pub said: Option<String>,
    /// Nothing asked for waits any more.
    pub settled: bool,
}

/// The thread; dropping it stops it.
pub(super) struct Preview {
    shared: Arc<Shared>,
    thread: JoinHandle<()>,
    number: u64,
}

impl Drop for Preview {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        self.shared.changed.notify_all();
    }
}

impl Preview {
    /// The thread, with nothing asked for yet.
    pub fn start() -> Result<Self, String> {
        let shared = Arc::new(Shared::default());
        let theirs = shared.clone();
        let thread = std::thread::Builder::new()
            .name("viewer-batch-preview".into())
            .spawn(move || work(&theirs))
            .map_err(|e| format!("The photo cannot be shown: {e}"))?;
        Ok(Self {
            shared,
            thread,
            number: 0,
        })
    }

    /// Asks for another preview instead of the one asked for before.
    pub fn ask(&mut self, want: Want) {
        self.number += 1;
        self.shared.board().want = Some((self.number, want));
        self.shared.changed.notify_all();
    }

    pub fn news(&self) -> News {
        let mut board = self.shared.board();
        News {
            before: board.before.take(),
            after: board.after.take(),
            said: board.said.take(),
            settled: board.drawn == self.number,
        }
    }

    /// The thread ended by itself, as it does while StegoCode is open.
    pub fn ended(&self) -> bool {
        self.thread.is_finished()
    }
}

/// The photo the previews are drawn from.
struct Source {
    /// The photo, with its date even where the list had not read it yet.
    photo: Named,
    stamp: Option<Stamp>,
    copy: DynamicImage,
    size: (u32, u32),
    kind: Option<writing::Kind>,
    lost: Option<&'static str>,
}

impl Source {
    fn read(photo: &Named) -> Result<Self, String> {
        let stamp = stamp_of(&photo.path);
        let bytes = thumbnails::read_when_free(&photo.path)?;
        let image = decode_bytes(&bytes)?;
        let size = (image.width(), image.height());
        let deep = image.color().bits_per_pixel() / u16::from(image.color().channel_count()) > 8;
        let copy = if size.0 > SHOWN.0 || size.1 > SHOWN.1 {
            image.thumbnail(SHOWN.0, SHOWN.1)
        } else {
            image
        };
        Ok(Self {
            photo: photo.dated(),
            stamp,
            copy,
            size,
            lost: if frames::count(&bytes) > 1 {
                Some("only its first picture")
            } else {
                deep.then_some("8 bits a colour")
            },
            kind: writing::kind_of(&photo.path, &bytes),
        })
    }

    /// Whether it still is what the file of `photo` holds.
    fn is(&self, photo: &Named) -> bool {
        self.photo.path == photo.path && self.stamp == stamp_of(&photo.path)
    }
}

fn work(shared: &Shared) {
    let mut source: Option<Source> = None;
    let masks = RefCell::new(Vec::new());
    let mut done = 0;
    while shared.goes_on() {
        let next = {
            let board = shared.board();
            match &board.want {
                Some((number, want)) if *number != done => (*number, want.clone()),
                _ => {
                    drop(shared.changed.wait_timeout(board, NAP));
                    continue;
                }
            }
        };
        done = next.0;
        let one = AssertUnwindSafe(|| show_one(shared, next.0, &next.1, &mut source, &masks));
        if catch_unwind(one).is_err() {
            // The steps go over the next photo asked for as ever.
            let mut board = shared.board();
            let why = Err("These steps broke on this photo.".into());
            if source.is_some() {
                board.after = Some(why);
            } else {
                board.before = Some(Err("This photo could not be read.".into()));
                board.after = None;
            }
            board.said = None;
            board.drawn = next.0;
        }
    }
}

/// Draws the preview `number`, reading the photo where `source` is another.
fn show_one(shared: &Shared, number: u64, want: &Want, source: &mut Option<Source>, masks: &Masks) {
    if source.as_ref().is_none_or(|source| !source.is(&want.photo)) {
        // The one before goes first.
        *source = None;
        let read = Source::read(&want.photo);
        let mut board = shared.board();
        match read {
            Ok(read) => {
                board.before = Some(Ok(Before {
                    picture: pixels(&read.copy, SHOWN.0, SHOWN.1),
                    size: read.size,
                }));
                *source = Some(read);
            }
            Err(error) => {
                board.before = Some(Err(error));
                board.after = None;
                board.drawn = number;
                return;
            }
        }
    }
    let Some(source) = &source else { return };
    let since = Instant::now();
    let still = || shared.wanted(number, want, since);
    let after = draw(source, want, &still, masks, &|line| {
        shared.board().said = Some(line);
    });
    if after.is_err() && !still() {
        return;
    }
    let mut board = shared.board();
    board.after = Some(after);
    board.said = None;
    board.drawn = number;
}

type Masks = RefCell<Vec<((u64, i32), GrayImage)>>;

fn draw(
    source: &Source,
    want: &Want,
    still: &dyn Fn() -> bool,
    masks: &Masks,
    say: &dyn Fn(String),
) -> Result<After, String> {
    let output = &want.chain.output;
    let photo = Named {
        date: source.photo.date.clone(),
        ..want.photo.clone()
    };
    let about = About {
        words: &|text| photo.words(text, output, ":"),
        font: &crate::platform::fonts::sans,
        subject: &|model, photo| {
            let key = (fingerprint(photo), model);
            if let Some((_, mask)) = masks.borrow().iter().find(|(kept, _)| *kept == key) {
                return Ok(mask.clone());
            }
            let mask = writing::find_subject(None, model, photo, still, say)?;
            let mut masks = masks.borrow_mut();
            if masks.len() == MASKS {
                masks.remove(0);
            }
            masks.push((key, mask.clone()));
            Ok(mask)
        },
    };
    let done = want
        .chain
        .run(source.copy.clone(), source.size, Some(SHOWN), &about, still)?;
    let kind = writing::written_as(output, source.kind, &done.image);
    // As the file is written: what it cannot hold clear is white.
    let image = if kind.holds_clear() {
        done.image
    } else {
        export::opaque(&done.image)
    };
    Ok(After {
        picture: pixels(&image, SHOWN.0, SHOWN.1),
        size: done.size,
        name: photo.file_name(output, kind)?,
        fitted: output.number("limit") != 0,
        lost: source.lost,
    })
}

/// A number for a photo's pixels: the same photo after the same steps has the same.
fn fingerprint(photo: &RgbImage) -> u64 {
    let mut hasher = DefaultHasher::new();
    hasher.write_u32(photo.width());
    hasher.write(photo.as_raw());
    hasher.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::batch::{Act, BROKEN, kind};

    /// The next preview the thread draws.
    fn after(preview: &Preview) -> Result<After, String> {
        for _ in 0..1000 {
            if let Some(after) = preview.news().after {
                return after;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        Err("nothing was drawn".into())
    }

    #[test]
    fn a_step_that_breaks_is_told_of_and_the_thread_goes_on() {
        let base = crate::files::scratch_folder("batch-preview");
        let path = base.join("a.png");
        let clear = image::RgbaImage::from_pixel(30, 20, image::Rgba([10, 20, 30, 0]));
        clear.save(&path).unwrap();
        let want = |act: Option<Act>, format| {
            let mut chain = Chain::default();
            chain.acts.extend(act);
            chain
                .output
                .set_named("format", crate::media::batch::Value::Number(format));
            Want {
                photo: Named {
                    path: path.clone(),
                    date: String::new(),
                    before: 0,
                },
                chain,
            }
        };
        let mut preview = Preview::start().unwrap();
        preview.ask(want(Some(Act::new(&BROKEN)), 0));
        assert_eq!(
            after(&preview).err().as_deref(),
            Some("These steps broke on this photo.")
        );
        assert!(preview.news().settled && !preview.ended());
        preview.ask(want(kind("turn").map(Act::new), 0));
        let turned = after(&preview).unwrap();
        assert_eq!(turned.says(), "a.png, 20 × 30");
        assert_eq!(turned.picture.as_slice()[0].a, 0);
        // A JPEG holds nothing clear: it shows as it is written, on white.
        preview.ask(want(None, 1));
        let jpeg = after(&preview).unwrap();
        assert_eq!(jpeg.says(), "a.jpg, 30 × 20");
        let corner = jpeg.picture.as_slice()[0];
        assert_eq!([corner.r, corner.g, corner.b, corner.a], [255; 4]);
        std::fs::remove_dir_all(&base).unwrap();
    }
}
