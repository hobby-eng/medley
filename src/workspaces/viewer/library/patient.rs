//! Tools → Copy without patient data…: DICOM files written again as DICOM without what tells who
//! the patient is, or as ordinary pictures, or a series and an ultrasound as a film. The window
//! shows the picture, what goes and what is drawn over; only then it asks where the copy goes.
//! The files themselves never change, and nothing is read or written while StegoCode is open.
use super::{
    Library, Main,
    io::{self, thumbnails},
    jobs::{Job, Report},
};
use crate::files;
use crate::media::contrast::Contrast;
use crate::media::dicom::{
    self,
    anonymous::{self, How, Salt},
    gauge,
};
use crate::workspaces::viewer::{CoverBox, GoingRow, WithoutPatient};
use image::DynamicImage;
use slint::{ComponentHandle, Model, ModelRc, VecModel};
use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

/// The most boxes painted over one picture.
const MOST_COVERS: usize = 100;
/// How long a slice shows in a film, where the file does not say.
const SLICE: Duration = Duration::from_millis(100);
/// The longest side of a film, and the most frames it has.
const FILM_SIDE: u32 = 1280;
const FILM_FRAMES: usize = 2000;
/// The most bytes of frames laid out for FFmpeg.
const MOST_RAW: u64 = 4 * 1024 * 1024 * 1024;
/// The most bytes of a GIF, which is made in memory.
const MOST_GIF: usize = 512 * 1024 * 1024;

/// What the copy is, in the order of the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Format {
    Dicom,
    Png,
    Jpeg,
    Gif,
    Mp4,
}

impl Format {
    fn of(index: i32) -> Self {
        match index {
            1 => Self::Png,
            2 => Self::Jpeg,
            3 => Self::Gif,
            4 => Self::Mp4,
            _ => Self::Dicom,
        }
    }

    fn extension(self) -> &'static str {
        match self {
            Self::Dicom => "dcm",
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::Gif => "gif",
            Self::Mp4 => "mp4",
        }
    }
}

/// A box painted over, 0 to 1 across and down the picture: left, top, width and height.
type Share = [f64; 4];

/// The files the window was opened for, and how the first of them shows in it.
#[derive(Clone, Default)]
struct Opened {
    paths: Vec<PathBuf>,
    /// The frame that shows, of the first file.
    frame: usize,
    contrast: Contrast,
    /// The boxes the window began with, those of the first file's own ultrasound.
    began: Arc<Mutex<Vec<Share>>>,
}

/// What is asked for.
struct Asked {
    paths: Vec<PathBuf>,
    /// The frame that shows, of the only file.
    frame: usize,
    contrast: Contrast,
    covers: Vec<Share>,
    /// The boxes of the first file's own ultrasound that were taken away: the other files' own
    /// go without these.
    taken: Vec<Share>,
    name: String,
    format: Format,
}

/// The boxes in the pixels of a picture of this size, each pixel they touch within them.
fn in_pixels(covers: &[Share], (width, height): (u32, u32)) -> Vec<anonymous::Cover> {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "held within the picture first"
    )]
    let along = |from: f64, long: f64, side: u32| {
        let whole = f64::from(side);
        let start = (from * whole).floor().clamp(0.0, whole) as u32;
        let end = ((from + long) * whole).ceil().clamp(0.0, whole) as u32;
        (start, end.saturating_sub(start))
    };
    covers
        .iter()
        .map(|&[x, y, w, h]| {
            let ((left, wide), (top, high)) = (along(x, w, width), along(y, h, height));
            [left, top, wide, high]
        })
        .filter(|[_, _, wide, high]| *wide > 0 && *high > 0)
        .collect()
}

/// The boxes around the pictures within an ultrasound's screen, where the names are written.
fn around(edges: impl Iterator<Item = [f64; 4]>, (width, height): (f64, f64)) -> Vec<Share> {
    let within = edges.fold(None, |all: Option<[f64; 4]>, [left, top, right, bottom]| {
        Some(all.map_or([left, top, right, bottom], |[l, t, r, b]| {
            [l.min(left), t.min(top), r.max(right), b.max(bottom)]
        }))
    });
    let Some([left, top, right, bottom]) = within else {
        return Vec::new();
    };
    let (left, right) = (left / width, ((right + 1.0) / width).min(1.0));
    let (top, bottom) = (top / height, ((bottom + 1.0) / height).min(1.0));
    [
        [0.0, 0.0, 1.0, top],
        [0.0, bottom, 1.0, 1.0 - bottom],
        [0.0, top, left, bottom - top],
        [right, top, 1.0 - right, bottom - top],
    ]
    .into_iter()
    .filter(|[_, _, w, h]| *w > 0.002 && *h > 0.002)
    .collect()
}

/// The boxes around the pictures within the ultrasound at `bytes`; none for another picture.
fn own_covers(bytes: &[u8]) -> Vec<Share> {
    let Some((width, height)) = dicom::size(bytes) else {
        return Vec::new();
    };
    around(
        gauge::scale(bytes, 0).parts.iter().map(|part| part.edges),
        (f64::from(width), f64::from(height)),
    )
}

impl Asked {
    /// The boxes over the file at `bytes`, the `n`th asked for: those of the window, and its own.
    fn covers(&self, n: usize, bytes: &[u8]) -> Vec<Share> {
        let mut covers = self.covers.clone();
        if n > 0 {
            let taken = |own: &Share| self.taken.iter().any(|taken| near(taken, own));
            covers.extend(own_covers(bytes).into_iter().filter(|own| !taken(own)));
        }
        covers
    }
}

/// Whether two boxes are one, as near as the window keeps them.
fn near(a: &Share, b: &Share) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-4)
}

/// A picture with the boxes painted black.
fn covered(picture: &DynamicImage, covers: &[Share]) -> image::RgbImage {
    let mut picture = picture.to_rgb8();
    for [left, top, wide, high] in in_pixels(covers, picture.dimensions()) {
        for y in top..top + high {
            for x in left..left + wide {
                picture.put_pixel(x, y, image::Rgb([0; 3]));
            }
        }
    }
    picture
}

/// The name in the patient's place as the start of a file's name.
fn stem(name: &str) -> String {
    let short: String = name.trim().chars().take(60).collect();
    if short.is_empty() {
        return "Anonymous".into();
    }
    crate::albums::folder_name(&short)
}

/// Calls `each` with every picture asked for, covered, in the contrast that shows: each frame
/// of the only file, or the first of each of several; and how long it shows in a film.
fn pictures(
    asked: &Asked,
    all: bool,
    still: &dyn Fn() -> bool,
    each: &mut dyn FnMut(usize, usize, image::RgbImage, Duration) -> Result<(), String>,
) -> Result<(), String> {
    let limits = (io::SIDE, io::MEMORY);
    let alone = asked.paths.len() == 1;
    let mut n = 0;
    for (file, path) in asked.paths.iter().enumerate() {
        let bytes = Arc::new(crate::media::picture::read_frames(path)?);
        let covers = asked.covers(file, &bytes);
        let pace = dicom::pace(&bytes).unwrap_or(SLICE);
        let frames = match (alone, all) {
            (true, true) => 0..dicom::frames(&bytes),
            (true, false) => asked.frame..asked.frame + 1,
            (false, _) => 0..1,
        };
        let of = if alone {
            frames.len()
        } else {
            asked.paths.len()
        };
        if all && of > FILM_FRAMES {
            return Err(format!(
                "A film has up to {FILM_FRAMES} pictures; these are {of}."
            ));
        }
        for frame in frames {
            if !still() {
                return Err("Stopped; no copy was saved.".into());
            }
            let read = crate::media::frames::read(
                path,
                frame,
                Some(bytes.clone()),
                limits,
                &asked.contrast,
                still,
            )?;
            each(n, of, covered(&read.image, &covers), pace)?;
            n += 1;
        }
    }
    Ok(())
}

/// The bytes of a picture of this format.
fn encoded(picture: &image::RgbImage, format: Format) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    if format == Format::Jpeg {
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 95).encode_image(picture)
    } else {
        picture.write_to(
            &mut std::io::Cursor::new(&mut bytes),
            image::ImageFormat::Png,
        )
    }
    .map_err(|e| e.to_string())?;
    Ok(bytes)
}

/// A film's picture: no larger than `FILM_SIDE`, and as large as the first one.
fn filmed(picture: image::RgbImage, size: &mut Option<(u32, u32)>) -> image::RgbImage {
    let (width, height) = picture.dimensions();
    let wanted = *size.get_or_insert_with(|| {
        let longest = width.max(height);
        if longest <= FILM_SIDE {
            return (width, height);
        }
        let small = |side: u32| (side * FILM_SIDE / longest).max(1);
        (small(width), small(height))
    });
    if (width, height) == wanted {
        return picture;
    }
    DynamicImage::from(picture)
        .resize_exact(wanted.0, wanted.1, image::imageops::FilterType::Triangle)
        .to_rgb8()
}

/// A film made in memory, no longer than `MOST_GIF`.
#[derive(Default)]
struct Held(Vec<u8>);

impl std::io::Write for Held {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        if self.0.len() + bytes.len() > MOST_GIF {
            return Err(std::io::Error::other(
                "These pictures are too many for one GIF; save them as an MP4 or as pictures.",
            ));
        }
        self.0.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn gif(asked: &Asked, still: &dyn Fn() -> bool, report: &Report) -> Result<Vec<u8>, String> {
    let mut held = Held::default();
    let mut encoder = image::codecs::gif::GifEncoder::new_with_speed(&mut held, 10);
    encoder
        .set_repeat(image::codecs::gif::Repeat::Infinite)
        .map_err(|e| e.to_string())?;
    let mut size = None;
    pictures(asked, true, still, &mut |n, of, picture, pace| {
        report.line(format!("Picture {} of {of}…", n + 1));
        let picture = DynamicImage::from(filmed(picture, &mut size)).to_rgba8();
        // Programs show no picture of a GIF for less than two hundredths of a second.
        let pace = image::Delay::from_saturating_duration(pace.max(Duration::from_millis(20)));
        encoder
            .encode_frame(image::Frame::from_parts(picture, 0, 0, pace))
            .map_err(|e| e.to_string())
    })?;
    drop(encoder);
    Ok(held.0)
}

fn mp4(asked: &Asked, still: &dyn Fn() -> bool, report: &Report) -> Result<Vec<u8>, String> {
    use std::io::Write;
    let raw = Scratch::new("raw")?;
    let film = Scratch::new("mp4")?;
    let mut out =
        std::io::BufWriter::new(std::fs::File::create(&raw.0).map_err(|e| e.to_string())?);
    let (mut size, mut shows, mut written) = (None, SLICE, 0_u64);
    pictures(asked, true, still, &mut |n, of, picture, pace| {
        report.line(format!("Picture {} of {of}…", n + 1));
        let picture = filmed(picture, &mut size);
        shows = pace;
        written += picture.as_raw().len() as u64;
        if written > MOST_RAW {
            return Err("These pictures are too large for one film.".into());
        }
        out.write_all(picture.as_raw()).map_err(|e| e.to_string())
    })?;
    out.flush().map_err(|e| e.to_string())?;
    report.line("Making the film…".into());
    let rate = 1.0 / shows.as_secs_f64().clamp(0.01, 10.0);
    let target = std::fs::File::create(&film.0).map_err(|e| e.to_string())?;
    crate::platform::video::film(&raw.0, size.unwrap_or_default(), rate, &target)?;
    std::fs::read(&film.0).map_err(|e| e.to_string())
}

/// The files a film is made in, while it is; `None` once Medley closes and no more are made.
static SCRATCH: Mutex<Option<Vec<PathBuf>>> = Mutex::new(Some(Vec::new()));

/// A file a film is made in: it lies where only this account reads, and goes however the making
/// ends, also as Medley closes.
struct Scratch(PathBuf);

impl Scratch {
    fn new(extension: &str) -> Result<Self, String> {
        let mut all = SCRATCH.lock().unwrap_or_else(PoisonError::into_inner);
        let all = all.as_mut().ok_or("Medley closes.")?;
        let path = files::write_draft(&format!("{}film", files::MAKING), extension, &[])?;
        all.push(path.clone());
        Ok(Self(path))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
        let mut all = SCRATCH.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(all) = all.as_mut() {
            all.retain(|path| *path != self.0);
        }
    }
}

/// Takes away the files of a film still being made, as Medley closes: the pictures of a patient
/// would stay in them.
pub(super) fn finish() {
    let all = SCRATCH
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take();
    for path in all.into_iter().flatten() {
        let _ = std::fs::remove_file(path);
    }
}

/// The `n`th file as DICOM without the patient's data.
fn plain(
    (n, path): (usize, &Path),
    asked: &Asked,
    salt: &Salt,
    still: &dyn Fn() -> bool,
) -> Result<Vec<u8>, String> {
    let bytes = files::read_document(path, crate::media::picture::MOST_OF_FRAMES)?;
    let size = dicom::size(&bytes).ok_or("The DICOM file names no picture size.")?;
    anonymous::anonymous(
        &bytes,
        &How {
            name: &asked.name,
            salt,
            covers: &in_pixels(&asked.covers(n, &bytes), size),
            still,
        },
    )
}

/// Makes the copy, asks where it goes and writes it there; says what came of it.
fn make(asked: &Asked, stop: &AtomicBool, report: &Report) -> Result<String, String> {
    thumbnails::wait_while_held();
    let still = || !stop.load(Ordering::Relaxed) && !thumbnails::held();
    let first = asked.paths.first().ok_or("Choose a DICOM file first.")?;
    let mut salt: Salt = [0; 32];
    getrandom::fill(&mut salt).map_err(|e| e.to_string())?;
    let extension = asked.format.extension();
    let film = matches!(asked.format, Format::Gif | Format::Mp4);
    let stem = stem(&asked.name);
    if asked.paths.len() == 1 || film {
        let bytes = match asked.format {
            Format::Dicom => plain((0, first), asked, &salt, &still)?,
            Format::Gif => gif(asked, &still, report)?,
            Format::Mp4 => mp4(asked, &still, report)?,
            Format::Png | Format::Jpeg => {
                let mut made = Vec::new();
                pictures(asked, false, &still, &mut |_, _, picture, _| {
                    made = encoded(&picture, asked.format)?;
                    Ok(())
                })?;
                made
            }
        };
        if !still() {
            return Err("Stopped; no copy was saved.".into());
        }
        report.line("Choose where the copy goes…".into());
        let folder = first.parent().unwrap_or(Path::new("."));
        let suggested = files::free_name_in(folder, &stem, extension);
        let Some(target) = files::choose_new(extension, &suggested)? else {
            return Ok("The copy was not saved.".into());
        };
        thumbnails::wait_while_held();
        files::publish_copy(&target, &bytes, first)?;
        return Ok(format!("Saved the copy as {}.", target.display()));
    }
    report.line("Choose the folder the copies go into…".into());
    let Some(folder) = files::choose(files::role::CONVERTED, 0)?
        .into_iter()
        .next()
        .map(PathBuf::from)
    else {
        return Ok("The copies were not saved.".into());
    };
    let of = asked.paths.len();
    let (mut done, mut problem) = (0, None);
    for (n, path) in asked.paths.iter().enumerate() {
        if !still() {
            return Ok(format!(
                "Stopped: {done} of {of} copies are in {}.",
                folder.display()
            ));
        }
        report.line(format!("Copy {} of {of}…", n + 1));
        // The files' own names may be the patient's, so the copies are numbered.
        let one = || -> Result<(), String> {
            let bytes = if asked.format == Format::Dicom {
                plain((n, path), asked, &salt, &still)?
            } else {
                let head = files::read_head(path, dicom::FACTS)?;
                let alone = Asked {
                    paths: vec![path.clone()],
                    frame: if n == 0 { asked.frame } else { 0 },
                    contrast: asked.contrast.clone(),
                    covers: asked.covers(n, &head),
                    taken: Vec::new(),
                    name: String::new(),
                    format: asked.format,
                };
                let mut made = Vec::new();
                pictures(&alone, false, &still, &mut |_, _, picture, _| {
                    made = encoded(&picture, asked.format)?;
                    Ok(())
                })?;
                made
            };
            let target = files::free_name_in(&folder, &format!("{stem}-{:04}", n + 1), extension);
            thumbnails::wait_while_held();
            files::publish_copy(&target, &bytes, path)
        };
        match one() {
            Ok(()) => done += 1,
            Err(error) => {
                problem.get_or_insert(format!("{}: {error}", files::label(path)));
            }
        }
    }
    let said = format!("Saved {done} of {of} copies in {}.", folder.display());
    Ok(match problem {
        Some(problem) => format!("{said} First problem: {problem}"),
        None => said,
    })
}

/// Reads the files the window was opened for: shows the first one's picture, what of it goes
/// and the boxes to begin with, and says what to look for.
fn look(opened: &Opened, stop: &AtomicBool, report: &Report) -> Result<String, String> {
    thumbnails::wait_while_held();
    let still = || !stop.load(Ordering::Relaxed) && !thumbnails::held();
    let first = opened.paths.first().ok_or("Choose a DICOM file first.")?;
    let bytes = Arc::new(crate::media::picture::read_frames(first)?);
    let frames = dicom::frames(&bytes);
    let covers = own_covers(&bytes);
    let going: Vec<(String, String)> = anonymous::going(&bytes, &still);
    let mut burned = Vec::new();
    if anonymous::burned(&bytes) == Some(true) {
        burned.push(files::label(first));
    }
    let picture = crate::media::frames::read(
        first,
        opened.frame,
        Some(bytes),
        (io::SIDE, io::MEMORY),
        &opened.contrast,
        &still,
    );
    let (picture, unseen) = match picture {
        Ok(read) => (Some(io::shown(&read.image).0), None),
        Err(error) => (None, Some(error)),
    };
    opened
        .began
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone_from(&covers);
    let around = !covers.is_empty();
    let several = opened.paths.len() > 1;
    report.show(move |ui| {
        let window = ui.global::<WithoutPatient>();
        let rows: Vec<GoingRow> = going
            .into_iter()
            .map(|(label, value)| GoingRow {
                label: label.into(),
                value: value.into(),
            })
            .collect();
        window.set_going(ModelRc::new(VecModel::from(rows)));
        window.set_film(several || frames > 1);
        if let Some(picture) = picture {
            window.set_picture(slint::Image::from_rgba8(picture));
        }
        put_covers(ui, covers.into_iter().map(cover_box).collect());
    });
    // The others show nothing here, so what they say of themselves is said for them.
    for (n, path) in opened.paths.iter().enumerate().skip(1) {
        if !still() {
            return Err("Stopped.".into());
        }
        if n.is_multiple_of(50) {
            report.line(format!("Reading {n} of {}…", opened.paths.len()));
        }
        let head = files::read_head(path, dicom::FACTS).unwrap_or_default();
        if anonymous::burned(&head) == Some(true) {
            burned.push(files::label(path));
        }
    }
    let said = !burned.is_empty();
    report.show(move |ui| ui.global::<WithoutPatient>().set_burned(said));
    Ok(advice(
        &burned,
        opened.paths.len(),
        around,
        unseen.as_deref(),
    ))
}

/// What the person is told to look for: `burned` names the files that say names are written in
/// their pictures.
fn advice(burned: &[String], of: usize, around: bool, unseen: Option<&str>) -> String {
    let mut said = Vec::new();
    if let Some(error) = unseen {
        said.push(format!(
            "Medley cannot show this picture, so look at it elsewhere for names: {error}"
        ));
    }
    said.push(match burned {
        [] if around => "What lies around the ultrasound's own picture is painted over, as names \
                         are written there; click a box to take it away."
            .into(),
        [] => {
            "Look whether a name is written in the picture: drag over it to paint it over.".into()
        }
        [_] if of == 1 => {
            "The file says that the patient's data is written in the picture itself: \
                           drag over it to paint it over."
                .into()
        }
        [one] => format!(
            "{one} says that the patient's data is written in its picture: drag over it to paint \
             it over."
        ),
        [one, ..] => format!(
            "{one} and {} more say that the patient's data is written in their pictures: drag \
             over it to paint it over.",
            burned.len() - 1
        ),
    });
    if of > 1 {
        said.push(format!(
            "Only the first picture shows here; the same boxes go over all {of}, and what lies \
             around an ultrasound's own picture is painted over in each."
        ));
    }
    said.join(" ")
}

fn covers_of(ui: &Main) -> Vec<CoverBox> {
    ui.global::<WithoutPatient>().get_covers().iter().collect()
}

fn put_covers(ui: &Main, covers: Vec<CoverBox>) {
    ui.global::<WithoutPatient>()
        .set_covers(ModelRc::new(VecModel::from(covers)));
}

#[expect(clippy::cast_possible_truncation, reason = "a share of the picture")]
fn cover_box([x, y, w, h]: Share) -> CoverBox {
    CoverBox {
        x: x as f32,
        y: y as f32,
        w: w as f32,
        h: h as f32,
    }
}

fn show(ui: &Main, busy: bool, line: &str) {
    let window = ui.global::<WithoutPatient>();
    window.set_busy(busy);
    window.set_status(line.into());
}

impl Library {
    /// The DICOM files the copy is made of: the marked ones where there are, else the shown one
    /// or `all` the listed ones.
    fn dicom_paths(&self, all: bool) -> Vec<PathBuf> {
        let mut paths = if all {
            self.batch_paths()
        } else {
            self.targets()
        };
        paths.retain(|path| crate::media::picture::is_dicom_name(path));
        paths
    }

    /// Fills Copy without patient data… for these files and opens it.
    fn show_without_patient(&self, ui: &Main, paths: Vec<PathBuf>, job: &Job) -> Opened {
        let Some(first) = paths.first().cloned() else {
            ui.set_browser_status("There are no DICOM files here.".into());
            return Opened::default();
        };
        let window = ui.global::<WithoutPatient>();
        window.set_name(
            match paths.len() {
                1 => files::label(&first),
                n => format!("{n} files, {} first", files::label(&first)),
            }
            .into(),
        );
        window.set_several(paths.len() > 1);
        window.set_film(paths.len() > 1);
        window.set_can_mp4(crate::platform::video::can_play());
        // The picture comes from the first file itself: another one may be shown behind.
        window.set_picture(slint::Image::default());
        window.set_going(ModelRc::default());
        window.set_burned(false);
        window.set_format(0);
        put_covers(ui, Vec::new());
        ui.invoke_show_without_patient();
        let opened = Opened {
            frame: if self.selected.as_ref() == Some(&first) {
                self.frames.0
            } else {
                0
            },
            contrast: self.contrast.asked.clone(),
            paths,
            began: Arc::default(),
        };
        let looking = opened.clone();
        job.start(ui, "viewer-patient", show, move |stop, report| {
            look(&looking, stop, report)
        });
        opened
    }
}

/// Connects Copy without patient data…'s window.
pub(super) fn wire(ui: &Main, state: &Rc<RefCell<Library>>) {
    let job = Rc::new(Job::default());
    // The files the window was opened for.
    let chosen: Rc<RefCell<Opened>> = Rc::default();
    let window = ui.global::<WithoutPatient>();
    let (weak, library, reading) = (ui.as_weak(), state.clone(), job.clone());
    let opened = chosen.clone();
    window.on_open(move |all| {
        if let Some(ui) = weak.upgrade() {
            let library = library.borrow();
            let paths = library.dicom_paths(all);
            *opened.borrow_mut() = library.show_without_patient(&ui, paths, &reading);
        }
    });
    let stopping = job.clone();
    window.on_stop(move || stopping.stop());
    let weak = ui.as_weak();
    window.on_cover(move |x, y, w, h| {
        let Some(ui) = weak.upgrade() else { return };
        // Drawn from any corner, held within the picture.
        let (left, right) = (x.min(x + w).clamp(0.0, 1.0), x.max(x + w).clamp(0.0, 1.0));
        let (top, bottom) = (y.min(y + h).clamp(0.0, 1.0), y.max(y + h).clamp(0.0, 1.0));
        let mut covers = covers_of(&ui);
        if right - left > 0.004 && bottom - top > 0.004 && covers.len() < MOST_COVERS {
            covers.push(CoverBox {
                x: left,
                y: top,
                w: right - left,
                h: bottom - top,
            });
            put_covers(&ui, covers);
        }
    });
    let weak = ui.as_weak();
    window.on_uncover(move |n| {
        let Some(ui) = weak.upgrade() else { return };
        let mut covers = covers_of(&ui);
        if let Some(n) = usize::try_from(n).ok().filter(|n| *n < covers.len()) {
            covers.remove(n);
            put_covers(&ui, covers);
        }
    });
    let weak = ui.as_weak();
    window.on_save(move || {
        let Some(ui) = weak.upgrade() else { return };
        let window = ui.global::<WithoutPatient>();
        let opened = chosen.borrow().clone();
        let boxes = covers_of(&ui);
        let taken = opened
            .began
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .filter(|began| !boxes.contains(&cover_box(**began)))
            .copied()
            .collect();
        let asked = Asked {
            paths: opened.paths,
            frame: opened.frame,
            contrast: opened.contrast,
            covers: boxes
                .iter()
                .map(|cover| [cover.x, cover.y, cover.w, cover.h].map(f64::from))
                .collect(),
            taken,
            name: window.get_stands().into(),
            format: Format::of(window.get_format()),
        };
        job.start(&ui, "viewer-patient", show, move |stop, report| {
            make(&asked, stop, report)
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boxes_cover_every_pixel_they_touch() {
        assert_eq!(in_pixels(&[[0.1, 0.0, 0.25, 1.0]], (10, 4)), [[1, 0, 3, 4]]);
        assert_eq!(in_pixels(&[[0.9, 0.9, 5.0, 5.0]], (10, 10)), [[9, 9, 1, 1]]);
        assert!(in_pixels(&[[1.0, 0.0, 0.5, 1.0]], (10, 10)).is_empty());
        let picture = DynamicImage::from(image::RgbImage::from_pixel(4, 1, image::Rgb([9; 3])));
        let covered = covered(&picture, &[[0.5, 0.0, 0.5, 1.0]]);
        let shades: Vec<u8> = covered.pixels().map(|pixel| pixel.0[0]).collect();
        assert_eq!(shades, [9, 9, 0, 0]);
    }

    #[test]
    fn what_lies_around_an_ultrasound_is_covered() {
        assert!(around(std::iter::empty(), (100.0, 100.0)).is_empty());
        let regions = [[10.0, 20.0, 49.0, 99.0], [50.0, 20.0, 89.0, 99.0]];
        let boxes = around(regions.into_iter(), (100.0, 100.0));
        assert_eq!(
            boxes.len(),
            3,
            "above, at the left and at the right: {boxes:?}"
        );
        assert_eq!(boxes[0], [0.0, 0.0, 1.0, 0.2]);
        assert_eq!(boxes[1][..3], [0.0, 0.2, 0.1]);
        assert_eq!(boxes[2][0], 0.9);
    }

    #[test]
    fn a_copy_is_named_after_what_stands_for_the_patient() {
        assert_eq!(stem("Case 12/a"), "Case 12-a");
        assert_eq!(stem(" "), "Anonymous");
    }

    #[test]
    fn what_to_look_for_names_the_files_that_say_it() {
        let names = |count: usize| vec!["a.dcm".to_owned(); count];
        assert!(advice(&[], 1, false, None).starts_with("Look whether a name"));
        assert!(advice(&[], 1, true, None).contains("around the ultrasound"));
        assert!(advice(&names(1), 1, false, None).starts_with("The file says"));
        let several = advice(&names(3), 9, true, None);
        assert!(several.starts_with("a.dcm and 2 more say"), "{several}");
        assert!(several.contains("the same boxes go over all 9, and"));
        assert!(advice(&[], 1, false, Some("JPEG-LS")).contains("cannot show"));
    }

    #[test]
    fn a_film_too_long_for_memory_is_refused() {
        use std::io::Write;
        let mut held = Held(vec![0; MOST_GIF - 2]);
        assert!(held.write_all(&[1, 2]).is_ok());
        assert!(held.write_all(&[3]).is_err());
    }

    #[test]
    fn a_film_keeps_one_size() {
        let mut size = None;
        let large = filmed(image::RgbImage::new(2560, 1000), &mut size);
        assert_eq!(large.dimensions(), (1280, 500));
        let other = filmed(image::RgbImage::new(100, 100), &mut size);
        assert_eq!(other.dimensions(), (1280, 500));
    }
}
