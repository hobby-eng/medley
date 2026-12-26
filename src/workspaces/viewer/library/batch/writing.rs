//! What a batch writes of each photo: its format, its name, and the file itself, new in a folder
//! or in the photo's own place. Several photos are worked on at once where the memory allows it;
//! one that fails is told of and the rest go on.
use super::super::{
    export::{self, Format},
    io::{decode_bytes, stamp_of, thumbnails},
    jobs::Report,
    session::{SaveRequest, over},
};
use crate::files::{self, batch as names};
use crate::media::batch::{About, Act, Chain, Done};
use crate::media::{carry::Keep, listing};
use crate::workspaces::viewer::Batch;
use image::{DynamicImage, GrayImage, RgbImage};
use slint::ComponentHandle;
use std::{
    cell::RefCell,
    collections::HashSet,
    path::{Path, PathBuf},
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};

/// The most photos worked on at once.
const LANES: u64 = 4;
/// The copies of a photo that steps hold at once, of four bytes a pixel.
const COPIES: u64 = 5;

/// What a photo of unknown size is taken for, in pixels, and the most a step makes of one.
const UNKNOWN: u64 = 50_000_000;
const MOST_PIXELS: u64 = 400_000_000;

/// The format a file is written in.
pub(super) type Kind = Format;

/// A photo of the batch, and its number for `{n}`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Named {
    pub path: PathBuf,
    /// The date it was taken, `YYYY-MM-DD HH:MM`, or empty.
    pub date: String,
    /// How many photos of the batch come before it.
    pub before: usize,
}

impl Named {
    /// The photo with its date, read from its file where the list had not read it yet.
    pub fn dated(&self) -> Self {
        let mut photo = self.clone();
        if photo.date.is_empty() {
            thumbnails::wait_while_held();
            photo.date = listing::read(self.path.clone()).date;
        }
        photo
    }

    /// `text` with `{name}`, `{n}`, `{date}` and the like replaced for this photo; `clock` stands
    /// between the hours and minutes of `{time}`.
    pub fn words(&self, text: &str, output: &Act, clock: &str) -> String {
        let photo = names::Photo {
            path: &self.path,
            date: &self.date,
        };
        let number = u64::from(output.number("first").unsigned_abs()) + self.before as u64;
        let digits = usize::try_from(output.number("digits")).unwrap_or(1);
        names::filled(text, &photo.stem(), &photo, number, digits, clock)
    }

    /// The name of its new file, without the ending.
    fn stem(&self, output: &Act) -> Result<String, String> {
        let name = self.words(output.text("name"), output, "-");
        if name.trim().is_empty() {
            return Err("The new name is empty: type one, such as {name}.".into());
        }
        let name = name.trim().to_owned();
        names::check_name(&name)?;
        Ok(name)
    }

    /// The ending of its new file: its own where that names the format, else the usual one.
    fn ending(&self, kind: Kind) -> String {
        let usual = kind.extension();
        self.path
            .extension()
            .and_then(|own| own.to_str())
            .filter(|own| files::same_type(usual).contains(&own.to_ascii_lowercase().as_str()))
            .unwrap_or(usual)
            .to_owned()
    }

    pub fn file_name(&self, output: &Act, kind: Kind) -> Result<String, String> {
        let name = format!("{}.{}", self.stem(output)?, self.ending(kind));
        names::check_name(&name)?;
        Ok(name)
    }
}

/// The format of the file at `path` whose bytes these are, where Medley writes that format.
pub(super) fn kind_of(path: &Path, bytes: &[u8]) -> Option<Kind> {
    if !crate::media::picture::is_own(path) {
        return None;
    }
    Some(match image::guess_format(bytes).ok()? {
        image::ImageFormat::Jpeg => Format::Jpeg,
        image::ImageFormat::Png => Format::Png,
        image::ImageFormat::WebP => Format::WebP,
        image::ImageFormat::Tiff => Format::Tiff,
        image::ImageFormat::Gif => Format::Gif,
        image::ImageFormat::Bmp => Format::Bmp,
        _ => return None,
    })
}

/// The format `image` is written in. As the photo means its own format `own`; PNG where that
/// cannot hold what is see-through now, and JPEG or PNG for a photo Medley only reads.
pub(super) fn written_as(output: &Act, own: Option<Kind>, image: &DynamicImage) -> Kind {
    match (output.number("format"), own) {
        (0, Some(Format::Jpeg | Format::Bmp) | None) if over::see_through(image) => Format::Png,
        (0, Some(own)) => own,
        (0, None) => Format::Jpeg,
        (chosen, _) => Format::from_index(chosen - 1),
    }
}

/// The settings of the last row as Save a copy's; into the photo itself everything is kept.
fn request(output: &Act, kind: Kind, over: bool) -> SaveRequest {
    let keep = |key| over || output.ticked(key);
    let mode = output.number("limit");
    SaveRequest {
        format: kind.index(),
        mode,
        value: output.number(match mode {
            0 => "quality",
            1 => "most",
            _ => "less",
        }),
        megabytes: false,
        compression: match output.number("compression") {
            1 => 0,
            2 => 2,
            _ => 1,
        },
        resize: 0,
        side: 0,
        percent: 100,
        keep_profile: keep("profile"),
        keep: Keep {
            camera: keep("camera"),
            author: keep("author"),
            // The photo's own sidecar stays beside it.
            tags: !over && output.ticked("tags"),
            place: keep("place"),
        },
    }
}

/// Finds a photo's subject, by the model `kept` loaded where there is one.
#[cfg(feature = "subject")]
pub(super) fn find_subject(
    kept: Option<&RefCell<Looker>>,
    model: i32,
    photo: &RgbImage,
    still: &dyn Fn() -> bool,
    say: &dyn Fn(String),
) -> Result<GrayImage, String> {
    let finder = crate::media::subject::Finder::from_index(model);
    match kept {
        Some(looker) => looker.borrow_mut().look(finder, photo, still, say),
        None => Looker::default().look(finder, photo, still, say),
    }
}

#[cfg(feature = "subject")]
pub(super) use super::super::subject::Looker;

#[cfg(not(feature = "subject"))]
#[derive(Default)]
pub(super) struct Looker;

#[cfg(not(feature = "subject"))]
pub(super) fn find_subject(
    _: Option<&RefCell<Looker>>,
    _: i32,
    _: &RgbImage,
    _: &dyn Fn() -> bool,
    _: &dyn Fn(String),
) -> Result<GrayImage, String> {
    Err("This Medley was built without the models that find a subject.".into())
}

/// A photo to write, with its own steps.
#[derive(Clone, Debug)]
pub(super) struct Item {
    pub photo: Named,
    /// Its pixels, or 0 where the list had not read them yet.
    pub pixels: u64,
    pub acts: Vec<Act>,
}

impl Item {
    /// The most pixels its steps may hold at once, as far as they tell before they are done.
    fn largest(&self) -> u64 {
        let own = if self.pixels > 0 {
            self.pixels
        } else {
            thumbnails::wait_while_held();
            listing::read(self.photo.path.clone())
                .dims
                .map_or(UNKNOWN, |(w, h)| u64::from(w) * u64::from(h))
        };
        let grown = self
            .acts
            .iter()
            .filter(|act| act.on)
            .map(growth)
            .product::<u64>();
        own.max(1_000_000).saturating_mul(grown)
    }
}

/// How many times larger a photo may be after a step that puts room round it.
fn growth(act: &Act) -> u64 {
    match act.kind.name {
        "frame" => 1 + u64::from(act.number("width").unsigned_abs()).div_ceil(170),
        "angle" if act.number("behind") != 0 => 2,
        "canvas" if act.number("how") == 1 => 4,
        _ => 1,
    }
}

/// Everything there is to write.
pub(super) struct Work {
    pub items: Vec<Item>,
    pub output: Act,
    /// Into the photos themselves, else into a folder that is asked for.
    pub over: bool,
}

/// Where a photo is written.
#[derive(Clone, Copy)]
enum Place<'a> {
    /// A folder, and the names given out there already.
    Folder(&'a Path, &'a Mutex<HashSet<String>>),
    /// The photo's own file, which goes to the trash by this.
    Own(fn(&Path) -> Result<(), String>),
}

/// What became of a photo.
#[derive(Debug, PartialEq, Eq)]
enum Wrote {
    New(PathBuf),
    Over,
    /// Its steps change nothing, so its file stays as it was.
    Same,
    /// It could not be put in its photo's place, for this reason, and is not tried again.
    Not(String),
}

/// How the work stands.
#[derive(Default)]
struct Tally {
    saved: usize,
    same: usize,
    failed: Vec<String>,
}

impl Tally {
    fn done(&self) -> usize {
        self.saved + self.same + self.failed.len()
    }
}

/// How many photos are worked on at once: as many as fit in half of the free memory, and one
/// where a model looks at each or a photo may grow.
fn lanes(work: &Work, free: Option<u64>) -> usize {
    let heavy = |act: &Act| {
        act.on
            && (act.kind.name == "background"
                || act.kind.name == "size"
                    && (act.ticked("grow")
                        || act.number("how") == 5
                        || act.number("percent") > 100))
    };
    if work.items.iter().any(|item| item.acts.iter().any(heavy)) {
        return 1;
    }
    let largest = work.items.iter().map(Item::largest).max().unwrap_or(0);
    let each = largest.clamp(1_000_000, MOST_PIXELS) * 4 * COPIES;
    let fit = free.map_or(2, |free| free / 2 / each).clamp(1, LANES);
    let cores = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    usize::try_from(fit)
        .unwrap_or(1)
        .min(cores)
        .min(work.items.len().max(1))
}

fn many(count: usize) -> String {
    if count == 1 {
        "1 photo".into()
    } else {
        format!("{count} photos")
    }
}

/// Writes every photo, into a folder it asks for first or into the photos themselves.
pub(super) fn save(work: &Work, stop: &AtomicBool, report: &Report) -> Result<String, String> {
    let folder = if work.over {
        None
    } else {
        let chosen = files::choose(files::role::CONVERTED, 0)?;
        match chosen.into_iter().next() {
            Some(folder) => Some(PathBuf::from(folder)),
            None => return Ok("Nothing was saved.".into()),
        }
    };
    save_into(work, folder.as_deref(), stop, report)
}

fn save_into(
    work: &Work,
    folder: Option<&Path>,
    stop: &AtomicBool,
    report: &Report,
) -> Result<String, String> {
    let total = work.items.len();
    let (next, tally) = (AtomicUsize::new(0), Mutex::new(Tally::default()));
    let taken = Mutex::new(HashSet::new());
    let place = folder.map_or(Place::Own(crate::platform::trash::trash), |folder| {
        Place::Folder(folder, &taken)
    });
    let lane = || {
        let looker = RefCell::<Looker>::default();
        while !stop.load(Ordering::Relaxed) {
            let Some(item) = work.items.get(next.fetch_add(1, Ordering::Relaxed)) else {
                break;
            };
            let name = files::label(&item.photo.path);
            let wrote = loop {
                let one = std::panic::AssertUnwindSafe(|| {
                    write_one(item, &work.output, place, &looker, stop)
                });
                let wrote = std::panic::catch_unwind(one)
                    .unwrap_or_else(|_| Err("The photo broke the work.".into()));
                // StegoCode opened meanwhile: the photo is taken up again once it is closed.
                if wrote.is_err() && thumbnails::held() {
                    looker.take();
                    thumbnails::wait_while_held();
                    continue;
                }
                break wrote;
            };
            let mut tally = tally.lock().unwrap_or_else(PoisonError::into_inner);
            match wrote {
                Ok(Wrote::New(_)) => tally.saved += 1,
                Ok(Wrote::Over) => {
                    tally.saved += 1;
                    let path = item.photo.path.to_string_lossy().into_owned();
                    report.show(move |ui| ui.global::<Batch>().invoke_replaced(path.into()));
                }
                Ok(Wrote::Same) => tally.same += 1,
                Err(_) if stop.load(Ordering::Relaxed) => break,
                Ok(Wrote::Not(error)) | Err(error) => {
                    // A reason that names the photo itself does not name it twice.
                    let line = if error.contains(&name) {
                        error
                    } else {
                        format!("{name}: {error}")
                    };
                    tally.failed.push(line);
                }
            }
            let done = tally.done();
            report.line(format!("{done} of {total}: {name}"));
            #[expect(clippy::cast_precision_loss, reason = "a share of the photos")]
            let share = done as f32 / total.max(1) as f32;
            report.show(move |ui| ui.global::<Batch>().set_progress(share));
        }
    };
    report.line(format!("Saving {}…", many(total)));
    std::thread::scope(|scope| {
        for _ in 1..lanes(work, crate::platform::free_memory()) {
            scope.spawn(lane);
        }
        lane();
    });
    let tally = tally.into_inner().unwrap_or_else(PoisonError::into_inner);
    let failed = tally.failed.clone();
    let saved_in = folder
        .filter(|_| tally.saved > 0)
        .map(|folder| folder.to_string_lossy().into_owned())
        .unwrap_or_default();
    report.show(move |ui| {
        let batch = ui.global::<Batch>();
        batch.set_problems(super::super::super::names(failed.into_iter()));
        batch.set_saved_in(saved_in.into());
    });
    Ok(summary(&tally, total, folder, stop.load(Ordering::Relaxed)))
}

/// What became of the whole.
fn summary(tally: &Tally, total: usize, folder: Option<&Path>, stopped: bool) -> String {
    let mut said = match folder {
        _ if tally.saved == 0 => "Nothing was saved.".to_owned(),
        Some(folder) => format!(
            "Saved {} into {}.",
            many(tally.saved),
            folder.to_string_lossy()
        ),
        None => format!(
            "Saved {}; the files as they were are in the trash.",
            many(tally.saved)
        ),
    };
    if tally.same > 0 {
        said.push_str(&format!(" {} needed no change.", many(tally.same)));
    }
    if !tally.failed.is_empty() {
        said.push_str(&format!(" {} failed.", many(tally.failed.len())));
    }
    if stopped {
        said.push_str(&format!(
            " Stopped with {} left.",
            many(total.saturating_sub(tally.done()))
        ));
    }
    said
}

/// Takes one photo through its steps and writes it.
fn write_one(
    item: &Item,
    output: &Act,
    place: Place<'_>,
    looker: &RefCell<Looker>,
    stop: &AtomicBool,
) -> Result<Wrote, String> {
    let path = &item.photo.path;
    thumbnails::wait_while_held();
    let stamp = stamp_of(path);
    let bytes = thumbnails::read_when_free(path)?;
    let image = decode_bytes(&bytes)?;
    let size = (image.width(), image.height());
    let photo = item.photo.dated();
    let still = || !stop.load(Ordering::Relaxed) && !thumbnails::held();
    let about = About {
        words: &|text| photo.words(text, output, ":"),
        font: &crate::platform::fonts::sans,
        subject: &|model, photo| find_subject(Some(looker), model, photo, &still, &|_| ()),
    };
    let chain = Chain {
        acts: item.acts.clone(),
        output: output.clone(),
    };
    let done = chain.run(image, size, None, &about, &still)?;
    let own = kind_of(path, &bytes);
    let over = matches!(place, Place::Own(_));
    if over {
        if !done.changed && done.dpi.is_none() && fits_already(output, bytes.len() as u64) {
            return Ok(Wrote::Same);
        }
        if let Some(why) = over::refuses(path, &bytes, &done.image, "Save to a folder…") {
            return Err(why);
        }
    }
    let kind = written_as(output, own, &done.image);
    let encoded = encoded(done, &request(output, kind, over), path, &bytes, over)?;
    if stop.load(Ordering::Relaxed) {
        return Err("Stopped.".into());
    }
    let (folder, taken) = match place {
        Place::Folder(folder, taken) => (folder, taken),
        Place::Own(trash) => {
            return Ok(
                match over::replace(path, stamp.as_ref(), &encoded, trash, || Ok(())) {
                    Ok(()) => Wrote::Over,
                    // It may say where the photo is now, which another try would not.
                    Err(error) => Wrote::Not(error),
                },
            );
        }
    };
    photo.file_name(output, kind)?;
    let (stem, ending) = (photo.stem(output)?, photo.ending(kind));
    // Some disks take two names for one that differ only in their capitals.
    let same = |path: &Path| path.to_string_lossy().to_lowercase();
    let target = {
        let mut taken = taken.lock().unwrap_or_else(PoisonError::into_inner);
        let free = |path: &Path| !taken.contains(&same(path));
        let target = files::free_name_among(folder, &stem, &ending, free);
        taken.insert(same(&target));
        target
    };
    thumbnails::wait_while_held();
    files::publish_copy(&target, &encoded, path)?;
    Ok(Wrote::New(target))
}

/// Whether a file of this many bytes is as small as asked for without anything done to it.
fn fits_already(output: &Act, length: u64) -> bool {
    match output.number("limit") {
        0 => true,
        1 => length <= u64::from(output.number("most").unsigned_abs()) * 1000,
        _ => false,
    }
}

/// The photo after its steps as a file.
fn encoded(
    done: Done,
    request: &SaveRequest,
    path: &Path,
    bytes: &[u8],
    over: bool,
) -> Result<Vec<u8>, String> {
    // The photo's sidecar may be read.
    thumbnails::wait_while_held();
    let mut output = request.output_for(path, bytes.len() as u64, bytes)?;
    if over {
        output.xmp = over::own_xmp(bytes);
    }
    if let Some(dpi) = done.dpi {
        output.dpi = Some((f64::from(dpi), f64::from(dpi)));
    } else if done.turned {
        // The photo's own resolution turns with it. The EXIF orientation, which the decoding
        // applies, is in `dpi` already.
        output.dpi = output.dpi.map(|(x, y)| (y, x));
    }
    export::encode_fitting(done.image, &output).map(|(bytes, _)| bytes)
}

#[cfg(test)]
mod tests;
