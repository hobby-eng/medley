//! Bounded public-image work, serialized off the UI thread. Thumbnails and the facts of listed
//! photos come from the threads in `thumbnails`.
pub(super) mod compare;
mod convert;
pub(super) use convert::CanvasOpened;
mod details;
mod duplicates;
#[cfg(feature = "faces")]
pub(super) mod faces;
mod inspect;
#[cfg(feature = "medical")]
pub(super) mod keeping;
pub(super) mod other;
pub(super) mod properties;
pub(super) mod scan;
mod share;
pub(super) mod thumbnails;
pub(super) mod turning;
use super::session::{Change, SaveRequest, Session, Status};
use crate::albums;
use crate::files;
use crate::media::clean::{Choice, Survey};
use crate::media::contrast::{Contrast, Greys};
use crate::media::frames::{Frame, play::Motion};
#[cfg(feature = "medical")]
use crate::medical::marks::Known;
use image::{DynamicImage, metadata::Orientation};
pub(super) use share::PrintJob;
use slint::{Rgba8Pixel, SharedPixelBuffer};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

/// What a file chooser opens: a folder, photos in place of the list, or photos added to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Pick {
    Folder,
    Open,
    Add,
}
/// How a move to the trash went: the files asked for, those moved, and why one stayed.
#[derive(Debug)]
pub(super) struct Trashed {
    pub asked: Vec<PathBuf>,
    pub moved: Vec<PathBuf>,
    pub error: Option<String>,
    pub what: Trashing,
}

/// What Move to trash moves, which its message names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Trashing {
    /// Extra copies of identical files.
    Copies,
    /// Photos chosen in the list.
    Photos,
}

pub(super) enum Request {
    /// Writes the colours Pixel info picked to a text file the person names, starting in this
    /// folder.
    SaveColours(Vec<[u8; 3]>, PathBuf),
    /// Changes the tags and caption kept in these photos' sidecars.
    WriteLabels(Vec<(PathBuf, crate::media::xmp::Change)>),
    Files(u64, Vec<PathBuf>),
    Folder(u64, PathBuf),
    Pick(u64, Pick),
    /// Find files with the same content among these listed photos.
    Duplicates(u64, Vec<PathBuf>),
    /// Move files to the desktop trash with their sidecars. An extra copy goes only while it
    /// still equals the copy that stays, given first in its pair.
    Trash(Vec<(Option<PathBuf>, PathBuf)>, Trashing),
    /// Convert these photos into new files in a folder the user chooses.
    Convert(u64, Vec<PathBuf>, SaveRequest),
    /// Writes cleaned copies of these photos into a folder the person chooses.
    CleanAll(u64, Vec<PathBuf>, Choice),
    Select(u64, PathBuf),
    /// Frame or page `n`, from 0, of the photo selected as selection `g`, asked as frame
    /// request `f`.
    Frame(u64, PathBuf, usize, u64, Option<Box<Drawn>>),
    /// Scans read from now on show in this window.
    #[cfg(feature = "medical")]
    Contrast(Contrast),
    BackgroundSelect(u64, PathBuf),
    /// Decode this photo ahead, once nothing else waits: the next one Preview will show.
    Ahead(u64, PathBuf),
    /// The worker's own turn to decode ahead, when it has nothing else to do.
    DecodeAhead(u64, PathBuf),
    /// The files of a drop that go into an album or a collection, with their sizes: each file,
    /// and a dropped folder's own files.
    Gather(Vec<PathBuf>),
    Edit(u64, Change),
    Save(u64, SaveRequest),
    /// Save the edited photo over the original, which goes to the trash first.
    SaveOver(u64, SaveRequest),
    /// The photo without these groups of metadata: into a new file, or over itself when `true`.
    Clean(u64, Choice, bool),
    /// Write the plainest JPEG StegoCode takes.
    Plain(u64),
    /// Ask for the folder these photos move into and plan the move; the window shows the plan
    /// before anything moves.
    ChooseMoveFolder(Vec<PathBuf>),
    /// Ask for the folder the albums are laid out in, and plan each photo's move into its
    /// `Collection/Album` folder there.
    ChooseArrangeFolder(Vec<(PathBuf, PathBuf)>),
    /// Move the photos of a confirmed plan; the albums of the store follow them. With a folder,
    /// as an arrangement has, missing folders below it are made.
    Move(
        Vec<(PathBuf, files::moves::Step)>,
        Option<albums::Store>,
        Option<PathBuf>,
    ),
    /// Find out which links of an album or of Favorites point at a file.
    CheckLinks(u64, Vec<albums::Link>),
    /// Ask for a folder and look there for the photos of these links that are missing.
    FindMissing(u64, Vec<albums::Link>),
    /// Read the scale and the values of frame `n`, from 0, of photo `g`, for Measure.
    #[cfg(feature = "medical")]
    Gauge(u64, usize),
    /// Save frame `n` of photo `g` with these measurements drawn on it and what their scale
    /// rests on, where the person chooses.
    #[cfg(feature = "medical")]
    SaveMeasured(
        u64,
        usize,
        Vec<crate::medical::drawing::Drawn>,
        Option<String>,
    ),
    /// Save a picture made of the file at this path, its name ending in this word, where the
    /// person chooses.
    #[cfg(feature = "medical")]
    SavePicture(PathBuf, &'static str, Box<image::DynamicImage>),
    /// Look for the programs, phones and folders Send to offers.
    FindTargets,
    /// Hand these photos to a target of Send to.
    Send(crate::platform::Target, Vec<PathBuf>),
    /// Ask for a folder and copy these photos there.
    SendToFolder(Vec<PathBuf>),
    /// Show this photo as the desktop background.
    Background(PathBuf),
    /// Put the selected photo, with its edits, on the clipboard.
    CopyImage(u64),
    /// Put the part of the photo inside the Select tool's outline on the clipboard.
    CopySelection(u64, super::session::Outlined),
    /// Print the selected photo, with its edits, through the desktop's print dialog.
    Print(u64),
    /// Prints a photo kept for Medley's own dialog through CUPS: the printer, copies and page.
    PrintThrough(share::PrintJob, String, u32, crate::media::pdf::Page),
    /// Open this photo in the hex editor installed.
    OpenHex(PathBuf),
    /// Join images' canvas for these photos, laid out as the sheet says, to be written as a
    /// JPEG or else a PNG.
    OpenCanvas(Vec<PathBuf>, crate::media::join::Sheet, bool),
    /// Canvas number `u64` put together and written, JPEG or PNG.
    SaveCanvas(
        u64,
        crate::media::canvas::Sheet,
        Vec<crate::media::canvas::Layer>,
        bool,
    ),
    /// Read which program opens each photo type.
    ReadAssociations,
    /// Make Medley the program for these types, or put back the earlier programs with none.
    SetAssociations(Option<Vec<String>>),
    /// Look for scanners.
    FindScanners,
    /// Scan with this scanner into this folder, asking for one when there is none, until done
    /// or stopped.
    Scan(
        String,
        scan::Settings,
        Option<PathBuf>,
        Arc<std::sync::atomic::AtomicBool>,
    ),
    /// Stitch these photos, left to right, into a panorama written where the person chooses.
    Panorama(Vec<PathBuf>),
    /// A copy of the photo with these lines, each at its area as the text reader read it,
    /// written over the text there.
    #[cfg(all(feature = "ocr", feature = "translate"))]
    LayText(u64, PathBuf, Vec<([u32; 4], String)>, String),
    /// Read these photos for comparison `g` and find where the second differs from the first;
    /// the counter moving past `g` stops it.
    Compare(
        u64,
        Vec<PathBuf>,
        crate::media::align::Align,
        Arc<AtomicU64>,
    ),
    /// Saves the second photo laid over the first, of the first's size.
    SaveAligned(PathBuf, PathBuf, crate::media::align::Fit),
    /// Asks in the file chooser for photos to add to comparison `g`.
    ChooseCompare(u64),
    /// Saves Compare's view of these photos, each in its pane, laid out as shown.
    SaveView(
        Vec<PathBuf>,
        Vec<Option<crate::media::align::Fit>>,
        Vec<crate::media::views::Pane>,
        crate::media::views::Layout,
    ),
    /// Find the photos on the selected scan, with its edits, and write each to a folder chosen.
    SplitScans(u64),
    /// Read the description, author, copyright, date and keywords of photo `g` at this path.
    ReadMeta(u64, PathBuf),
    /// Find photos with this face on a video: its frame at these seconds, kept for the search.
    #[cfg(feature = "faces")]
    FaceFrame(PathBuf, f64),
    /// Edit metadata's values: these, by their place in the list, into the photo itself when
    /// `true`, else into a new copy; then each form's fields the person changed, as it was opened
    /// and as it is now, into its standard.
    WriteTags(
        PathBuf,
        bool,
        Vec<(usize, crate::media::tags::Item, String)>,
        Vec<(
            crate::media::annotate::Fields,
            crate::media::annotate::Fields,
            crate::media::annotate::Target,
        )>,
    ),
}
/// A video's frame at `at` seconds, kept as a PNG in Medley's own cache folder (only this account
/// can read it) for Find photos with this face; the frames kept before go.
#[cfg(feature = "faces")]
fn face_frame(video: &std::path::Path, at: f64) -> Result<PathBuf, String> {
    if thumbnails::held() {
        return Err("Close StegoCode first: Medley reads and writes nothing meanwhile.".into());
    }
    let png = super::playback::as_shown(video, crate::platform::video::snapshot(video, at)?)?;
    let folder = files::base_folder(files::BaseFolder::Cache)
        .ok_or("No cache folder to keep the frame in.")?
        .join("medley")
        .join("face-frames");
    files::owner::folder(&folder)?;
    if let Ok(entries) = std::fs::read_dir(&folder) {
        for entry in entries.flatten() {
            if entry.file_name().to_string_lossy().starts_with("frame-") {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |time| time.as_nanos());
    let path = folder.join(format!("frame-{stamp}.png"));
    files::owner::replace(&path, &png, files::owner::Flush::Synced)?;
    Ok(path)
}

/// How long a disk that takes nothing is waited for as Medley closes.
const PATIENCE: Duration = Duration::from_secs(60);

/// Waits for the files being written, but not while StegoCode is open, which nothing would
/// close any more.
pub(super) fn finish_writing() {
    let since = Instant::now();
    while files::Writing::any() && !thumbnails::held() && since.elapsed() < PATIENCE {
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Has `replace` put the second of these bytes, the photo with other metadata, in place of the
/// first, which its file holds; says whether its picture still stands as it did. The marks kept
/// of it go along then.
pub(super) fn with_metadata(
    events: &mpsc::Sender<Event>,
    path: &std::path::Path,
    (before, after): (&[u8], &[u8]),
    replace: impl FnOnce() -> Result<(), String>,
) -> Result<bool, String> {
    let stands = orientation(before) == orientation(after);
    #[cfg(feature = "medical")]
    let (was, known) = (
        keeping::Source::of(path, Known::holding(before)),
        Known::holding(after),
    );
    // Medley does not close between the new file and the marks that go along.
    let _writing = files::Writing::begin();
    replace()?;
    #[cfg(feature = "medical")]
    if stands
        && let Some(both) = was.zip(keeping::Source::of(path, known))
        && let Err(error) = keeping::give(events, keeping::Task::Rewrote(both.0, both.1))
    {
        send(events, Event::Message(error))?;
    }
    #[cfg(not(feature = "medical"))]
    let _ = (events, path);
    Ok(stands)
}

/// Writes `copy_of` the photo `over` it, the photo as it was going to the trash, or into a new
/// file, and says where, and where the photo was replaced, whether its picture still stands as it
/// did; `Ok` with the reason when nothing was written, `Err` only when the chooser itself failed.
fn write_meta(
    events: &mpsc::Sender<Event>,
    path: &std::path::Path,
    over: bool,
    copy_of: impl FnOnce(&[u8]) -> Result<Vec<u8>, String>,
) -> Result<(String, Option<bool>), String> {
    thumbnails::wait_while_held();
    let stamp = stamp_of(path);
    let bytes = match files::read_preview(path) {
        Ok(bytes) => bytes,
        Err(error) => return Ok((error, None)),
    };
    let extension = if crate::media::container::is_png(&bytes) {
        "png"
    } else {
        "jpg"
    };
    let copy = match copy_of(&bytes) {
        Ok(copy) => copy,
        Err(error) => return Ok((error, None)),
    };
    if over {
        thumbnails::wait_while_held();
        let name = files::label(path);
        if stamp.is_none() || stamp_of(path) != stamp {
            return Ok((
                format!("{name} changed on disk meanwhile, so it was not replaced."),
                None,
            ));
        }
        let replace = || files::replace_via_trash(path, &copy, crate::platform::trash::trash);
        return Ok(
            match with_metadata(events, path, (&bytes, &copy), replace) {
                Ok(stands) => (
                    format!(
                        "Saved the metadata into {name}. The file as it was is in the trash, \
                         where it can be restored."
                    ),
                    Some(stands),
                ),
                Err(error) => (error, None),
            },
        );
    }
    let suggested = files::free_name(path, "tagged", extension);
    let Some(target) = files::choose_new(extension, &suggested)? else {
        return Ok(("Edit metadata cancelled; nothing was written.".into(), None));
    };
    thumbnails::wait_while_held();
    Ok(match files::publish_copy(&target, &copy, path) {
        Ok(()) => (
            format!("Saved {} with the new metadata.", target.display()),
            None,
        ),
        Err(error) => (error, None),
    })
}

/// Makes each change in its photo's sidecar, against what the sidecar holds then, and gives the
/// labels each sidecar holds afterwards with a line on how it went. Nothing is written while
/// StegoCode is open; the photos left then keep what their sidecars hold.
fn write_labels(changes: &[(PathBuf, crate::media::xmp::Change)]) -> (Vec<Labelled>, String) {
    let mut labels = Vec::with_capacity(changes.len());
    let mut problems = Vec::new();
    let mut held = false;
    for (photo, change) in changes {
        // Nothing is read either while StegoCode is open: those photos keep what the list shows.
        if held || thumbnails::held() {
            held = true;
            labels.push(Labelled {
                photo: photo.clone(),
                now: None,
                foreign: false,
            });
            continue;
        }
        match crate::media::xmp::apply(photo, change) {
            Ok(now) => labels.push(Labelled {
                photo: photo.clone(),
                now: Some(now),
                foreign: false,
            }),
            Err(refused) => {
                let crate::media::xmp::Refused { now, why: error } = *refused;
                let foreign = crate::media::xmp::read_found(photo).is_some_and(|found| !found.ours);
                labels.push(Labelled {
                    photo: photo.clone(),
                    now: Some(now),
                    foreign,
                });
                problems.push(error);
            }
        }
    }
    let message = if held {
        "Some tags were not written while StegoCode is open.".to_owned()
    } else {
        match (changes.len() - problems.len(), problems.first()) {
            (_, Some(first)) if problems.len() == 1 => first.clone(),
            (_, Some(first)) => {
                format!(
                    "{first} The tags of {} photos were not written.",
                    problems.len()
                )
            }
            (1, None) => format!(
                "Tags kept beside the photo in {}.",
                changes
                    .first()
                    .map(|(photo, _)| files::label(&crate::media::xmp::sidecar(photo)))
                    .unwrap_or_default()
            ),
            (n, None) => format!("Tags kept beside {n} photos, each in its own .xmp file."),
        }
    };
    (labels, message)
}
/// What a photo's sidecar holds after a change: its labels (none when it was not looked at) and
/// whether another program wrote it.
pub(super) struct Labelled {
    pub photo: PathBuf,
    pub now: Option<crate::media::xmp::Labels>,
    pub foreign: bool,
}

pub(super) use crate::media::listing::Facts;
/// What the details panel and the clean dialog show about the selected photo.
pub(super) struct Inspection {
    pub facts: Vec<(String, String)>,
    /// A photo's further facts, which Photo details folds away: the camera's settings, the lens,
    /// the orientation and the software.
    pub more: Vec<(String, String)>,
    pub survey: Survey,
    /// Metadata can be removed byte for byte: JPEG and PNG.
    pub cleanable: bool,
    /// A JPEG, which the plain form for StegoCode takes.
    pub jpeg: bool,
    /// Every fact of the file for Properties.
    pub properties: Vec<properties::Line>,
}
impl Request {
    /// Whether it works on the frame shown, as the worker read it.
    pub fn of_the_frame(&self) -> bool {
        match self {
            Self::Edit(..)
            | Self::Save(..)
            | Self::SaveOver(..)
            | Self::Clean(..)
            | Self::Plain(_)
            | Self::CopyImage(_)
            | Self::CopySelection(..)
            | Self::Print(_)
            | Self::SplitScans(_) => true,
            #[cfg(feature = "medical")]
            Self::SaveMeasured(..) => true,
            _ => false,
        }
    }
}

/// A frame as it was drawn while the frames played, upright, with what a grey scan's window came
/// to: the worker goes on with it as it is, so nothing is ever done to another than the one shown.
pub(super) struct Drawn {
    pub image: image::DynamicImage,
    pub greys: Option<Greys>,
}

/// The frame or page of a photo that shows.
pub(super) struct Frames {
    /// Its number, from 0, and how many there are.
    pub frame: usize,
    pub count: usize,
    pub motion: Motion,
    /// The number of the step that asked for it; `None` where its photo was chosen.
    pub asked: Option<u64>,
    /// What the file held as it was read.
    pub content: Option<Content>,
    /// What a grey scan's window came to.
    pub greys: Option<Greys>,
    /// The scan is of a body that can be cut in three planes.
    pub body: bool,
}
pub(super) enum Event {
    /// A video's frame kept for Find photos with this face, or why not.
    #[cfg(feature = "faces")]
    FaceFrame(Result<PathBuf, String>),
    /// Join images' canvas, opened, or why not.
    Canvas(Result<Box<convert::CanvasOpened>, String>),
    /// Canvas number `u64` written, or why not, as the status says it.
    CanvasSaved(u64, String),
    /// The desktop's print dialog did not open: the photo for Medley's own, the printers CUPS
    /// knows and why.
    PrintHere(Box<share::PrintJob>, Result<Vec<String>, String>, String),
    /// A photo to show in a window of its own.
    Open(PathBuf),
    /// Each photo format File associations lists; whether Medley kept earlier programs; and what
    /// to say.
    Associations(Vec<TypeRow>, bool, Option<String>),
    /// The scanners found, or why none could be looked for.
    Scanners(Result<Vec<crate::platform::scanner::Scanner>, String>),
    /// What a scan left.
    Scanned(Box<scan::Scanned>),
    /// The photos of comparison `g`, or why they could not be read.
    Compared(u64, Result<Box<compare::Compared>, String>),
    /// Photos chosen in the file chooser for comparison `g`, to add to it.
    CompareChosen(u64, Result<Vec<PathBuf>, String>),
    /// The fields of photo `g` for Edit metadata, or why they cannot be edited.
    Meta(
        u64,
        PathBuf,
        Result<Box<crate::media::annotate::Found>, String>,
    ),
    /// How a move to the trash went.
    Trashed(Trashed),
    /// The picture of a file that is no photo, for selection `u64`, and whether it is upright
    /// however a video is turned.
    Tile(u64, SharedPixelBuffer<Rgba8Pixel>, bool),
    /// The photo at this path was saved over with this many edits, which are now in the file;
    /// and whether its picture still stands as it did, as after a change of metadata only.
    Replaced(PathBuf, usize, bool),
    /// The edits were saved as a copy.
    EditsSaved,
    /// The labels the sidecars of these photos hold after a change, and how it went.
    Labelled(Vec<Labelled>, String),
    Listed(u64, Vec<PathBuf>),
    /// The copy Lay on the photo wrote during scan `g`, with what to say, or why there is none.
    #[cfg(all(feature = "ocr", feature = "translate"))]
    Laid(u64, Result<(String, PathBuf), String>),
    /// The files a drop gathered, with their sizes, and how many stayed out: files Medley does
    /// not open, could not read, or past the most one drop takes.
    Gathered(Vec<crate::albums::Link>, usize),
    /// Sets of listed photos with identical bytes, two or more in each, how many files were too
    /// large to compare and how many photos were compared.
    Duplicates(u64, Vec<Vec<PathBuf>>, usize, usize),
    ScanAborted(u64, String),
    /// Facts of photos of listing `g`.
    Facts(u64, Vec<Facts>),
    /// A thumbnail from the thumbnail threads.
    Thumbnail(Box<thumbnails::Thumb>),
    /// Result number, photo and reason when its thumbnail could not be made.
    Unreadable(u64, PathBuf, String),
    Native(u64, bool, (u32, u32)),
    /// The frame or page of selection `g` that shows now.
    Frames(u64, Box<Frames>),
    /// The frame asked for in selection `g` could not be shown; the one before stays.
    FrameFailed(u64),
    /// The frame of selection `g` that has edits, which stays though another was asked for.
    FrameKept(u64, usize),
    /// The scale and the values of frame `n` of selection `g`, or why they could not be read.
    #[cfg(feature = "medical")]
    Gauge(
        u64,
        usize,
        Result<Box<crate::medical::gauge::Gauge>, String>,
    ),
    /// The marks kept of a picture.
    #[cfg(feature = "medical")]
    Marks(keeping::Picture, keeping::Read),
    /// The file of a picture holds another one than its marks were read for.
    #[cfg(feature = "medical")]
    MarksElsewhere(keeping::Picture),
    /// The marks of a picture could not be kept.
    #[cfg(feature = "medical")]
    MarksNotKept(keeping::Picture, bool),
    Folder(u64, PathBuf),
    Preview(u64, SharedPixelBuffer<Rgba8Pixel>, bool),
    /// The selected photo could not be read: its thumbnail shows instead of the photo before.
    NoPreview(u64),
    Details(u64, String),
    /// The SHA-256 of the selected file `g`, which Properties shows.
    Hash(u64, String),
    Inspected(u64, Box<Inspection>),
    Edited(u64, Status),
    /// The counts of each value of channel (0 brightness, 1 to 3 red, green, blue) of the edit's
    /// photo for Levels.
    Histogram(u64, u8, Box<[u32; 256]>),
    /// The area inside an even border of edit `g`, or none, for Auto-crop borders.
    Borders(u64, Option<crate::media::edit::Rect>),
    /// The colour picked on edit `g` for Replace colour.
    Picked(u64, [u8; 3]),
    /// Where the live text lies, in pixels of the edited photo; none without one.
    TextBox(u64, Option<(u32, u32, u32, u32)>),
    /// The stroke Select of the Draw tool chose, by its step's place, with its box in pixels of
    /// the edited photo; none when nothing is chosen.
    Stroke(u64, Option<(usize, (u32, u32, u32, u32))>),
    /// The name and small preview of each effect for edit `g`.
    Looks(u64, Vec<(&'static str, SharedPixelBuffer<Rgba8Pixel>)>),
    Message(String),
    /// The targets Send to found.
    Targets(Vec<crate::platform::Target>),
    /// The folder chosen for a move and where each photo goes.
    MovePlan(PathBuf, Vec<(PathBuf, files::moves::Step)>),
    /// The plan of an arrangement under this folder, for a preview.
    ArrangePlan(PathBuf, Vec<(PathBuf, files::moves::Step)>),
    /// Photos moved, why the rest stayed when one could not move, and why the albums could not
    /// follow them.
    Moved(Vec<(PathBuf, PathBuf)>, Option<String>, Option<String>),
    /// Each link of listing `g` with whether its file is there.
    Links(u64, Vec<(PathBuf, bool)>),
    /// Missing photos found again.
    Found(u64, albums::Found),
    /// News from the faces thread.
    #[cfg(feature = "faces")]
    Faces(faces::Said),
}
/// The counters the window and the worker share.
pub(super) struct Counters {
    /// The folder scan in force; older listings are dropped.
    pub scan: Arc<AtomicU64>,
    /// The selection in force; older previews and edits are dropped.
    pub selection: Arc<AtomicU64>,
    /// The newest live colour setting; older ones are skipped.
    pub tone: Arc<AtomicU64>,
    /// This window's folders list their subfolders' files too.
    pub subfolders: Arc<AtomicBool>,
    /// The newest frame asked for; an older one is dropped, even while it is drawn.
    pub frame: Arc<AtomicU64>,
}
pub(super) fn start(
    events: mpsc::Sender<Event>,
    counters: &Counters,
) -> std::io::Result<mpsc::Sender<Request>> {
    let (send, receive) = mpsc::channel();
    let details = details::Worker::start(events.clone(), counters.selection.clone())?;
    let mut worker = Worker::new(events, counters);
    std::thread::Builder::new()
        .name("viewer-images".into())
        .spawn(move || {
            while let Some(request) = next_work(&receive, &mut worker.deferred) {
                let result = worker.handle(request);
                if worker.deferred.preview.is_none()
                    && let Some(job) = worker.deferred.details.take()
                {
                    details.submit(job);
                }
                if let Err(error) = result
                    && worker.events.send(Event::Message(error)).is_err()
                {
                    break;
                }
            }
        })?;
    Ok(send)
}
#[derive(Default)]
struct Deferred {
    preview: Option<(u64, PathBuf)>,
    details: Option<details::Job>,
    ahead: Option<(u64, PathBuf)>,
}

/// A photo decoded ahead of its selection, with what its file was then.
struct Ahead {
    path: PathBuf,
    stamp: Stamp,
    bytes: Arc<Vec<u8>>,
    image: image::DynamicImage,
}

/// What a file was: its size and time of change, and on Unix also its inode and the time its
/// entry changed, which an edit in place that keeps the time of change still moves.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Stamp(u64, std::time::SystemTime, u64, i64, i64);

/// What a file held: its size and when its content changed, which a new name, new rights or a
/// move leave as they are.
pub(super) type Content = (u64, std::time::SystemTime);

impl Stamp {
    pub fn content(&self) -> Content {
        (self.0, self.1)
    }
}

pub(super) fn stamp_of(path: &std::path::Path) -> Option<Stamp> {
    let info = std::fs::metadata(path).ok()?;
    #[cfg(unix)]
    let more = {
        use std::os::unix::fs::MetadataExt;
        (info.ino(), info.ctime(), info.ctime_nsec())
    };
    #[cfg(not(unix))]
    let more = (0, 0, 0);
    Some(Stamp(
        info.len(),
        info.modified().ok()?,
        more.0,
        more.1,
        more.2,
    ))
}

/// A photo's bytes and pixels, read and decoded now.
fn read_decoded(path: &std::path::Path) -> Result<Frame, String> {
    let bytes = Arc::new(crate::media::picture::read_frames(path)?);
    let image = decode_bytes(&bytes)?;
    Ok(Frame {
        bytes,
        image,
        greys: None,
    })
}

/// A picture as the window shows it, and whether that is every pixel: photos up to 40
/// megapixels show all of theirs, larger ones as many as a 4K screen.
pub(super) fn shown(image: &DynamicImage) -> (SharedPixelBuffer<Rgba8Pixel>, bool) {
    let native = u64::from(image.width()) * u64::from(image.height()) <= 40_000_000;
    let picture = if native {
        pixels(image, image.width(), image.height())
    } else {
        pixels(image, 3840, 2160)
    };
    (picture, native)
}
/// The next request; an automatic preview waits until no request does.
fn next_work(receive: &mpsc::Receiver<Request>, deferred: &mut Deferred) -> Option<Request> {
    match receive.try_recv() {
        Ok(request) => return Some(request),
        Err(mpsc::TryRecvError::Disconnected) => return None,
        Err(mpsc::TryRecvError::Empty) => {}
    }
    if let Some((g, path)) = deferred.preview.take() {
        return Some(Request::Select(g, path));
    }
    if let Some((g, path)) = deferred.ahead.take() {
        return Some(Request::DecodeAhead(g, path));
    }
    receive.recv().ok()
}

/// The image worker's state: the deferred work, the selected photo's edit and the shared
/// counters.
struct Worker {
    events: mpsc::Sender<Event>,
    scan: Arc<AtomicU64>,
    selection: Arc<AtomicU64>,
    tone: Arc<AtomicU64>,
    subfolders: Arc<AtomicBool>,
    frame: Arc<AtomicU64>,
    editing: Option<Session>,
    deferred: Deferred,
    /// The photo decoded ahead, kept until it is chosen or another takes its place.
    ahead: Option<Ahead>,
    /// The window the person asked scans to show in.
    contrast: Contrast,
}

impl Worker {
    fn new(events: mpsc::Sender<Event>, counters: &Counters) -> Self {
        Self {
            events,
            scan: counters.scan.clone(),
            selection: counters.selection.clone(),
            tone: counters.tone.clone(),
            subfolders: counters.subfolders.clone(),
            frame: counters.frame.clone(),
            editing: None,
            deferred: Deferred::default(),
            ahead: None,
            contrast: Contrast::File,
        }
    }

    /// Lists photos for the window, which asks the thumbnail threads for their facts.
    fn announce(&self, g: u64, paths: Vec<PathBuf>) -> Result<(), String> {
        if g != self.scan.load(Ordering::Relaxed) {
            return Ok(());
        }
        send(&self.events, Event::Listed(g, paths))
    }

    /// Whether this window's folders list their subfolders too.
    fn deep(&self) -> bool {
        self.subfolders.load(Ordering::Relaxed)
    }

    /// Lists a folder's photos, then says what `note` says, which the listing would hide.
    fn announce_noted(
        &self,
        g: u64,
        paths: Vec<PathBuf>,
        note: Option<String>,
    ) -> Result<(), String> {
        self.announce(g, paths)?;
        match note {
            Some(note) if g == self.scan.load(Ordering::Relaxed) => {
                send(&self.events, Event::Message(note))
            }
            _ => Ok(()),
        }
    }

    /// Lists chosen or dropped files, leaving out what the viewer cannot show.
    fn add_files(&mut self, g: u64, paths: Vec<PathBuf>) -> Result<(), String> {
        let total = paths.len();
        let photos: Vec<_> = paths.into_iter().filter(|p| files::is_listed(p)).collect();
        if photos.len() < total {
            let skipped = total - photos.len();
            send(
                &self.events,
                Event::Message(format!(
                    "Skipped {skipped} {} that Medley {} not open.",
                    if skipped == 1 { "file" } else { "files" },
                    if skipped == 1 { "does" } else { "do" }
                )),
            )?;
        }
        self.announce(g, photos)
    }

    fn handle(&mut self, request: Request) -> Result<(), String> {
        match request {
            Request::Pick(g, pick) => self.pick(g, pick)?,
            Request::Duplicates(g, paths) => {
                send(
                    &self.events,
                    Event::Message(format!("Comparing the bytes of {} photos…", paths.len())),
                )?;
                let (sets, skipped) = duplicates::find(g, &paths, &self.scan)?;
                let compared = paths.len().saturating_sub(skipped);
                send(&self.events, Event::Duplicates(g, sets, skipped, compared))?;
            }
            Request::Trash(pairs, what) => {
                let asked = pairs.iter().map(|(_, path)| path.clone()).collect();
                let mut moved = Vec::new();
                let mut error = None;
                for (keep, path) in pairs {
                    // A copy edited or replaced since the search is no longer a copy.
                    let same = keep.as_ref().is_none_or(|keep| {
                        matches!((duplicates::digest(keep), duplicates::digest(&path)), (Ok(a), Ok(b)) if a == b)
                    });
                    if !same {
                        error.get_or_insert_with(|| {
                            format!(
                                "{} changed since the search and stays.",
                                files::label(&path)
                            )
                        });
                        continue;
                    }
                    thumbnails::wait_while_held();
                    match crate::platform::trash::trash(&path) {
                        Ok(()) => {
                            // Its sidecar goes too, so the two come back together.
                            let sidecar = files::sidecar(&path);
                            if sidecar.symlink_metadata().is_ok_and(|info| info.is_file())
                                && let Err(problem) = crate::platform::trash::trash(&sidecar)
                            {
                                error.get_or_insert(problem);
                            }
                            moved.push(path);
                        }
                        // The others are still tried: a missing file stops none of them.
                        Err(problem) => {
                            error.get_or_insert(problem);
                        }
                    }
                }
                send(
                    &self.events,
                    Event::Trashed(Trashed {
                        asked,
                        moved,
                        error,
                        what,
                    }),
                )?;
            }
            Request::Convert(g, paths, request) => {
                convert::convert(g, &paths, request, &self.scan, &self.events)?;
            }
            Request::CleanAll(g, paths, choice) => {
                convert::clean(g, &paths, choice, &self.scan, &self.events)?;
            }
            Request::Folder(g, path) => {
                match folder_files(g, path, &self.events, &self.scan, self.deep()) {
                    Ok((paths, note)) => self.announce_noted(g, paths, note)?,
                    Err(error) => send(&self.events, Event::ScanAborted(g, error))?,
                }
            }
            Request::Files(g, paths) => self.add_files(g, paths)?,
            Request::Gather(paths) => {
                thumbnails::wait_while_held();
                let (links, unreadable) = gather(paths);
                send(&self.events, Event::Gathered(links, unreadable))?;
            }
            Request::BackgroundSelect(g, path) => {
                self.deferred.preview = Some((g, path));
            }
            Request::Ahead(g, path) => self.deferred.ahead = Some((g, path)),
            Request::DecodeAhead(g, path) => self.decode_ahead(g, path),
            Request::Select(g, path) => self.select(g, path, 0, None)?,
            #[cfg(feature = "medical")]
            Request::Contrast(contrast) => self.contrast = contrast,
            // Only the newest frame asked for is drawn.
            Request::Frame(g, path, frame, f, drawn) => {
                thumbnails::wait_while_held();
                // One that played is what the requests after it are meant for.
                if drawn.is_some() || self.frame.load(Ordering::Relaxed) == f {
                    self.select(g, path, frame, Some((f, drawn)))?;
                }
            }
            Request::Edit(g, change) => {
                let tone = self.tone.clone();
                let events = self.events.clone();
                self.session(g)?.change(change, &tone, &events)?;
            }
            Request::Save(g, request) => {
                let selection = self.selection.clone();
                let events = self.events.clone();
                self.session(g)?.save(request, &selection, &events)?;
            }
            Request::SaveOver(g, request) => {
                let selection = self.selection.clone();
                let events = self.events.clone();
                self.session(g)?.save_over(request, &selection, &events)?;
            }
            Request::Clean(g, choice, over) => {
                let selection = self.selection.clone();
                let events = self.events.clone();
                self.session(g)?.clean(choice, over, &selection, &events)?;
            }
            Request::Plain(g) => {
                let selection = self.selection.clone();
                let events = self.events.clone();
                self.session(g)?.plain(&selection, &events)?;
            }
            #[cfg(feature = "medical")]
            Request::Gauge(g, frame) => self.gauge(g, frame)?,
            #[cfg(feature = "medical")]
            Request::SaveMeasured(g, frame, figures, note) => {
                let events = self.events.clone();
                let session = self.session(g)?;
                if session.frame() != frame {
                    return Err("Another frame shows by now; save the measurements again.".into());
                }
                let picture = session.measured(&figures, note.as_deref())?;
                convert::save_picture(&events, session.path().to_path_buf(), "measured", picture)?;
            }
            #[cfg(feature = "medical")]
            Request::SavePicture(source, suffix, picture) => {
                convert::save_picture(&self.events, source, suffix, *picture)?;
            }
            Request::FindTargets => share::find_targets(&self.events)?,
            Request::Send(target, photos) => share::to_target(&self.events, target, photos)?,
            Request::SendToFolder(photos) => share::to_folder(&self.events, photos)?,
            Request::Background(photo) => share::background(&self.events, photo)?,
            Request::WriteLabels(changes) => {
                let (labels, message) = write_labels(&changes);
                send(&self.events, Event::Labelled(labels, message))?;
            }
            Request::SaveColours(colours, folder) => {
                super::pixels::save_colours(&self.events, &colours, &folder)?;
            }
            Request::CopyImage(g) => {
                let events = self.events.clone();
                let session = self.session(g)?;
                share::to_clipboard(&events, &files::label(session.path()), &session.render()?)?;
            }
            Request::CopySelection(g, outlined) => {
                let events = self.events.clone();
                let session = self.session(g)?;
                let name = format!("a part of {}", files::label(session.path()));
                share::to_clipboard(&events, &name, &session.selected_part(&outlined)?)?;
            }
            Request::ReadMeta(g, path) => {
                thumbnails::wait_while_held();
                let found = files::read_preview(&path)
                    .and_then(|bytes| crate::media::annotate::read(&bytes))
                    .map(Box::new);
                send(&self.events, Event::Meta(g, path, found))?;
            }
            Request::WriteTags(path, over, changes, forms) => {
                // The values first, by their places in the file as it was read; then each
                // form's changed fields over what the file holds by then, so a field left alone
                // never undoes a value changed in the list.
                let (message, replaced) = write_meta(&self.events, &path, over, |bytes| {
                    let mut written = if changes.is_empty() {
                        bytes.to_vec()
                    } else {
                        crate::media::tags::write(bytes, &changes)?
                    };
                    for (now, opened, target) in &forms {
                        let base = crate::media::annotate::fields_in(&written, *target)?;
                        let merged =
                            crate::media::annotate::Fields::with_changes(&base, now, opened);
                        if merged != base {
                            written = crate::media::annotate::write_to(&written, &merged, *target)?;
                        }
                    }
                    Ok(written)
                })?;
                send(&self.events, Event::Message(message))?;
                if let Some(stands) = replaced {
                    send(&self.events, Event::Replaced(path, 0, stands))?;
                }
            }
            Request::SplitScans(g) => {
                let events = self.events.clone();
                let session = self.session(g)?;
                convert::split_scan(&events, session.path(), &session.render()?)?;
            }
            Request::OpenHex(photo) => share::open_hex(&self.events, photo)?,
            #[cfg(feature = "faces")]
            Request::FaceFrame(video, at) => {
                send(&self.events, Event::FaceFrame(face_frame(&video, at)))?;
            }
            Request::OpenCanvas(paths, sheet, jpeg) => {
                let events = self.events.clone();
                std::thread::Builder::new()
                    .name("viewer-canvas".into())
                    .spawn(move || {
                        let opened = convert::open_canvas(&paths, sheet, jpeg).map(Box::new);
                        let _ = send(&events, Event::Canvas(opened));
                    })
                    .map_err(|e| e.to_string())?;
            }
            Request::SaveCanvas(canvas, sheet, layers, jpeg) => {
                let events = self.events.clone();
                std::thread::Builder::new()
                    .name("viewer-canvas-save".into())
                    .spawn(move || {
                        let message =
                            convert::save_canvas(sheet, &layers, jpeg).unwrap_or_else(|e| e);
                        let _ = send(&events, Event::CanvasSaved(canvas, message));
                    })
                    .map_err(|e| e.to_string())?;
            }
            Request::ReadAssociations => associations(&self.events, None)?,
            Request::SetAssociations(types) => associations(&self.events, Some(types))?,
            Request::FindScanners => scan::find(&self.events)?,
            Request::Scan(id, settings, folder, stop) => {
                scan::scan(&self.events, id, settings, folder, stop)?;
            }
            Request::Panorama(paths) => {
                let events = self.events.clone();
                std::thread::Builder::new()
                    .name("viewer-panorama".into())
                    .spawn(move || {
                        let said = |text: String| {
                            let _ = send(&events, Event::Message(text));
                        };
                        let message = convert::panorama(&paths, &said).unwrap_or_else(|e| e);
                        let _ = send(&events, Event::Message(message));
                    })
                    .map_err(|e| e.to_string())?;
            }
            #[cfg(all(feature = "ocr", feature = "translate"))]
            Request::LayText(g, path, lines, language) => {
                let events = self.events.clone();
                let started = std::thread::Builder::new()
                    .name("viewer-lay-text".into())
                    .spawn(move || {
                        // A panic still answers, so that Lay on the photo is offered again.
                        let laid = std::panic::catch_unwind(|| {
                            convert::laid_text(&path, &lines, &language)
                        })
                        .unwrap_or_else(|_| Err("Writing the translation broke off.".into()));
                        let _ = send(&events, Event::Laid(g, laid));
                    });
                // A thread that would not start still answers, so Lay is offered again.
                if let Err(error) = started {
                    send(&self.events, Event::Laid(g, Err(error.to_string())))?;
                }
            }
            Request::Compare(g, paths, how, current) => {
                compare::start(&self.events, g, paths, how, current);
            }
            Request::SaveAligned(first, second, fit) => {
                convert::save_aligned(&self.events, first, second, fit)?;
            }
            Request::ChooseCompare(g) => {
                let events = self.events.clone();
                std::thread::Builder::new()
                    .name("viewer-compare-choose".into())
                    .spawn(move || {
                        let chosen = files::choose(files::role::PHOTOS, 0)
                            .map(|paths| paths.into_iter().map(PathBuf::from).collect());
                        let _ = send(&events, Event::CompareChosen(g, chosen));
                    })
                    .map_err(|e| format!("The file chooser could not start: {e}"))?;
            }
            Request::SaveView(paths, fits, panes, layout) => {
                let events = self.events.clone();
                std::thread::Builder::new()
                    .name("viewer-save-view".into())
                    .spawn(move || {
                        let message =
                            convert::save_view(&paths, &fits, &panes, layout).unwrap_or_else(|e| e);
                        let _ = send(&events, Event::Message(message));
                    })
                    .map_err(|e| e.to_string())?;
            }
            Request::Print(g) => {
                let events = self.events.clone();
                let session = self.session(g)?;
                // A plain title: the print queue shows it to others who can see the printer.
                share::print(&events, "Photo from Medley".into(), session.render()?)?;
            }
            Request::PrintThrough(job, printer, copies, page) => {
                share::print_through(&self.events, job, printer, copies, page)?;
            }
            Request::ChooseArrangeFolder(placed) => {
                match files::choose(files::role::ARRANGE, 0)?.into_iter().next() {
                    Some(base) => {
                        let base = PathBuf::from(base);
                        let pairs: Vec<(PathBuf, PathBuf)> = placed
                            .into_iter()
                            .map(|(photo, folder)| (photo, base.join(folder)))
                            .collect();
                        let plan = files::moves::plan_each(&pairs);
                        send(&self.events, Event::ArrangePlan(base, plan))?;
                    }
                    None => send(&self.events, Event::Message("Nothing was moved.".into()))?,
                }
            }
            Request::ChooseMoveFolder(paths) => {
                match files::choose(files::role::MOVE_INTO, 0)?.into_iter().next() {
                    Some(folder) => {
                        let folder = PathBuf::from(folder);
                        let plan = files::moves::plan(&paths, &folder);
                        send(&self.events, Event::MovePlan(folder, plan))?;
                    }
                    None => send(&self.events, Event::Message("Nothing was moved.".into()))?,
                }
            }
            // A long copy to another drive keeps this worker free for previews and listings.
            Request::Move(plan, store, base) => {
                let events = self.events.clone();
                std::thread::Builder::new()
                    .name("viewer-move".into())
                    .spawn(move || move_photos(&plan, store.as_ref(), base.as_deref(), &events))
                    .map_err(|e| e.to_string())?;
            }
            // A newer listing stops the check; the window starts it again when a folder choice
            // was cancelled instead.
            Request::CheckLinks(g, links) => {
                let mut checked = Vec::with_capacity(links.len());
                for link in links {
                    if self.scan.load(Ordering::Relaxed) != g {
                        return Ok(());
                    }
                    let there = link.path().symlink_metadata().is_ok();
                    checked.push((link.path().to_path_buf(), there));
                }
                send(&self.events, Event::Links(g, checked))?;
            }
            Request::FindMissing(g, links) => self.find_missing(g, &links)?,
        }
        Ok(())
    }

    /// Asks for a folder and looks there, and in the folders below it, for the missing photos by
    /// name and size. Opening another folder or album stops the search.
    fn find_missing(&self, g: u64, links: &[albums::Link]) -> Result<(), String> {
        let missing: Vec<albums::Link> = links
            .iter()
            .filter(|link| link.path().symlink_metadata().is_err())
            .cloned()
            .collect();
        if missing.is_empty() {
            return send(
                &self.events,
                Event::Message("No photo of this album is missing.".into()),
            );
        }
        let Some(folder) = files::choose(files::role::SEARCH, 0)?
            .into_iter()
            .next()
            .map(PathBuf::from)
        else {
            return send(
                &self.events,
                Event::Message("The search was cancelled.".into()),
            );
        };
        send(
            &self.events,
            Event::Message(format!(
                "Looking for the missing photos in {}…",
                files::label(&folder)
            )),
        )?;
        let scan = self.scan.clone();
        match albums::find_again(&missing, &folder, &|| scan.load(Ordering::Relaxed) == g) {
            Ok(found) => send(&self.events, Event::Found(g, found)),
            Err(error) => send(&self.events, Event::Message(error.to_string())),
        }
    }

    /// Runs a file chooser. A cancelled folder choice resumes the thumbnails still waiting; one
    /// opened photo goes to a window of its own; added photos join the list.
    fn pick(&mut self, g: u64, pick: Pick) -> Result<(), String> {
        if pick == Pick::Folder {
            let result =
                files::choose(files::role::FOLDER, 0).and_then(|paths| match paths.first() {
                    Some(path) => folder_files(
                        g,
                        PathBuf::from(path),
                        &self.events,
                        &self.scan,
                        self.deep(),
                    ),
                    None => Err("Folder selection cancelled.".into()),
                });
            return match result {
                Ok((paths, note)) => self.announce_noted(g, paths, note),
                Err(error) => send(&self.events, Event::ScanAborted(g, error)),
            };
        }
        if pick == Pick::Open {
            return match files::choose(files::role::PHOTO, 0)?.into_iter().next() {
                Some(path) => send(&self.events, Event::Open(PathBuf::from(path))),
                None => Ok(()),
            };
        }
        let paths = files::choose(files::role::PHOTOS, 0)?;
        self.add_files(g, paths.into_iter().map(PathBuf::from).collect())
    }

    /// The edit of selection `g`, loading the photo first when its preview still waits.
    fn session(&mut self, g: u64) -> Result<&mut Session, String> {
        if self.selection.load(Ordering::Relaxed) != g {
            return Err("Another photo was selected meanwhile.".into());
        }
        if self.editing.as_ref().map(|s| s.generation) != Some(g)
            && let Some((waiting, path)) = self.deferred.preview.take()
        {
            if waiting == g {
                self.select(g, path, 0, None)?;
            } else {
                self.deferred.preview = Some((waiting, path));
            }
        }
        self.editing
            .as_mut()
            .filter(|session| session.generation == g)
            .ok_or_else(|| "Select a photo first.".into())
    }

    /// A photo's bytes and pixels: those decoded ahead, `ahead`, when they are of this file as
    /// it still is, else read now.
    fn decoded(path: &std::path::Path, ahead: Option<Ahead>) -> Result<Frame, String> {
        if let Some(ahead) = ahead
            && ahead.path == path
            && stamp_of(path).as_ref() == Some(&ahead.stamp)
        {
            return Ok(Frame {
                bytes: ahead.bytes,
                image: ahead.image,
                greys: None,
            });
        }
        read_decoded(path)
    }

    /// Reads the scale and the values of frame `frame` of selection `g`, where it still shows;
    /// another photo or frame asked for meanwhile stops the reading and says nothing.
    #[cfg(feature = "medical")]
    fn gauge(&mut self, g: u64, frame: usize) -> Result<(), String> {
        thumbnails::wait_while_held();
        let (selection, newest) = (self.selection.clone(), self.frame.clone());
        let asked = newest.load(Ordering::Relaxed);
        let still =
            || selection.load(Ordering::Relaxed) == g && newest.load(Ordering::Relaxed) == asked;
        let Some(session) = self
            .session(g)
            .ok()
            .filter(|session| session.frame() == frame)
        else {
            return Ok(());
        };
        let gauge = session.gauge(&still).map(Box::new);
        if gauge.is_err() && !still() {
            return Ok(());
        }
        send(&self.events, Event::Gauge(g, frame, gauge))
    }

    /// Decodes the photo Preview will likely show next, while selection `g` still shows, unless
    /// it is the photo shown or decoded already, is no photo, or StegoCode is open; a failure
    /// only means it is read again when chosen.
    fn decode_ahead(&mut self, g: u64, path: PathBuf) {
        let wanted =
            |worker: &Self| worker.selection.load(Ordering::Relaxed) == g && !thumbnails::held();
        if !wanted(self)
            || files::kind_of(&path).is_some_and(|k| k != files::FileKind::Photo)
            // A volume is unpacked up to its middle slice, too long to do for a maybe; and a
            // scan shows in the window asked for by then.
            || crate::media::frames::is_scan(&path)
            || self.ahead.as_ref().is_some_and(|a| a.path == path)
            || self.editing.as_ref().is_some_and(|s| s.path() == path)
        {
            return;
        }
        let Some(stamp) = stamp_of(&path) else {
            return;
        };
        // Once read it is kept even when another photo was chosen meanwhile, which is most
        // often this one; the next selection uses it or frees it.
        if let Ok(Frame { bytes, image, .. }) = read_decoded(&path)
            && !thumbnails::held()
        {
            self.ahead = Some(Ahead {
                path,
                stamp,
                bytes,
                image,
            });
        }
    }

    fn select(
        &mut self,
        g: u64,
        path: PathBuf,
        frame: usize,
        asked: Option<(u64, Option<Box<Drawn>>)>,
    ) -> Result<(), String> {
        let (asked, drawn) = asked.map_or((None, None), |(asked, drawn)| (Some(asked), drawn));
        self.deferred.preview = None;
        self.deferred.details = None;
        // A photo decoded ahead serves this selection or none: it is freed either way.
        let ahead = self.ahead.take();
        if self.selection.load(Ordering::Relaxed) != g {
            return Ok(());
        }
        // Edits belong to the frame they were made on, which stays until they are saved or gone.
        if let Some(session) = &self.editing
            && asked.is_some()
            && session.path() == path
            && session.status().steps > 0
        {
            return send(&self.events, Event::FrameKept(g, session.frame()));
        }
        #[cfg(feature = "medical")]
        if self
            .editing
            .as_ref()
            .is_none_or(|session| session.path() != path)
        {
            crate::medical::forget();
        }
        // A book, a track or a video shows its cover large, with its kind, size and date.
        if let Some(kind) = files::kind_of(&path).filter(|k| *k != files::FileKind::Photo) {
            let (tile, upright) = other::tile(&path, kind, 1600);
            let (w, h) = tile.dimensions();
            let shown = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(tile.as_raw(), w, h);
            if self.selection.load(Ordering::Relaxed) != g {
                return Ok(());
            }
            send(&self.events, Event::Tile(g, shown, upright))?;
            self.editing = None;
            // The details' Structure shows the same facts, as text.
            let inspection = other::inspection(&path, kind);
            let text = inspection
                .facts
                .iter()
                .map(|(label, value)| format!("{label}: {value}"))
                .collect::<Vec<_>>()
                .join("\n");
            send(&self.events, Event::Inspected(g, Box::new(inspection)))?;
            return send(&self.events, Event::Details(g, text));
        }
        // What the file is before it is read, which Save checks before it replaces the file.
        let stamp = stamp_of(&path);
        let data = crate::media::frames::data_beside(&path).map(|data| {
            let stamp = stamp_of(&data);
            (data, stamp)
        });
        // A photo chosen shows its first frame, or a volume's middle slice; a frame asked for
        // is read on its own. A scan is always read as a frame, in the window asked for, so
        // choosing another photo stops it.
        let start = if asked.is_none() {
            crate::media::frames::first(&path)
                .or_else(|| crate::media::frames::is_scan(&path).then_some(0))
        } else {
            None
        };
        let decoded = if asked.is_none() && start.is_none() {
            Self::decoded(&path, ahead)
        } else {
            let (selection, newest) = (self.selection.clone(), self.frame.clone());
            // Another frame of the file shown needs no reading of the file, as long as it is
            // the same.
            let known = self
                .editing
                .as_ref()
                .filter(|session| asked.is_some() && session.is_of(&path, stamp.as_ref()))
                .map(Session::bytes);
            if let Some(drawn) = drawn {
                crate::media::frames::drawn_before(&path, known, drawn.image, drawn.greys)
            } else {
                crate::media::frames::read(
                    &path,
                    start.unwrap_or(frame),
                    known,
                    (SIDE, MEMORY),
                    &self.contrast,
                    &|| {
                        selection.load(Ordering::Relaxed) == g
                            && asked.is_none_or(|f| newest.load(Ordering::Relaxed) == f)
                    },
                )
                .map(|read| Frame {
                    image: upright(read.image, &read.bytes),
                    ..read
                })
            }
        };
        let Frame {
            bytes,
            image,
            greys,
        } = match decoded {
            Ok(decoded) => decoded,
            // A frame that cannot be shown leaves the one shown and says why, unless another
            // photo or frame was asked for meanwhile.
            Err(error) if asked.is_some() => {
                let newest = asked.is_none_or(|f| self.frame.load(Ordering::Relaxed) == f);
                if self.selection.load(Ordering::Relaxed) == g && newest {
                    send(&self.events, Event::FrameFailed(g))?;
                    send(&self.events, Event::Message(error))?;
                }
                return Ok(());
            }
            // A volume's middle slice stopped as another photo was chosen says nothing.
            Err(_) if self.selection.load(Ordering::Relaxed) != g => return Ok(()),
            Err(error) => {
                send(&self.events, Event::NoPreview(g))?;
                return Err(error);
            }
        };
        let (shown, native) = shown(&image);
        if self.selection.load(Ordering::Relaxed) != g {
            return Ok(());
        }
        // Rendering does not wait for the much more expensive JPEG structure parser.
        send(&self.events, Event::Preview(g, shown, true))?;
        send(
            &self.events,
            Event::Native(g, native, (image.width(), image.height())),
        )?;
        let pixels = (image.width(), image.height());
        let (first, count) = crate::media::frames::layout(&path, &bytes);
        let motion = if count > 1 {
            crate::media::frames::play::motion(&path, &bytes)
        } else {
            Motion::Still
        };
        #[cfg(feature = "medical")]
        let body = greys.is_some() && crate::medical::body::may_be(&path, &bytes, count);
        #[cfg(not(feature = "medical"))]
        let body = false;
        send(
            &self.events,
            Event::Frames(
                g,
                Box::new(Frames {
                    frame: if asked.is_some() { frame } else { first },
                    count,
                    motion,
                    asked,
                    content: stamp.as_ref().map(Stamp::content),
                    greys,
                    body,
                }),
            ),
        )?;
        let session = Session::new(g, path.clone(), bytes.clone(), image)
            .with_stamp(stamp)
            .with_data(data)
            .with_frame(if asked.is_some() { frame } else { first });
        send(&self.events, Event::Edited(g, session.status()))?;
        send(
            &self.events,
            Event::Inspected(g, Box::new(inspect::inspect(&path, &bytes, pixels))),
        )?;
        self.editing = Some(session);
        self.deferred.details = Some(details::Job {
            generation: g,
            bytes,
            file: (!crate::media::picture::is_own(&path)).then(|| path.clone()),
        });
        Ok(())
    }
}

/// The files of a folder that Medley lists (photos, books, music and video), sorted by path,
/// with those of its subfolders when Settings asks for them, and a word to say once they are
/// listed when a limit stopped the reading. There is no limit on a folder's own files: the
/// window holds little per file, and a newer scan (another folder) stops the listing.
fn folder_files(
    g: u64,
    path: PathBuf,
    events: &mpsc::Sender<Event>,
    scan: &AtomicU64,
    deep: bool,
) -> Result<(Vec<PathBuf>, Option<String>), String> {
    let still = || scan.load(Ordering::Relaxed) == g;
    let (listed, cut) = if deep {
        if still() {
            send(
                events,
                Event::Message(format!(
                    "Reading the subfolders of {}…",
                    files::label(&path)
                )),
            )?;
        }
        match listed_under(&path, &DEEP, still)? {
            Some((listed, cut)) => (Some(listed), cut),
            None => (None, false),
        }
    } else {
        (listed_in(&path, usize::MAX, still)?, false)
    };
    let Some(listed) = listed else {
        return Ok((Vec::new(), None));
    };
    send(events, Event::Folder(g, path))?;
    let note = cut.then(|| {
        format!(
            "Listed {} of the folder and its subfolders, as far as Medley reads: {}.",
            super::organize::count(listed.len(), "file", "files"),
            DEEP.said()
        )
    });
    Ok((listed, note))
}

/// How far a listing with subfolders reads: how deep, how many folders and how many files.
struct Reach {
    deepest: usize,
    folders: usize,
    files: usize,
}

impl Reach {
    /// The reach as the person is told it.
    fn said(&self) -> String {
        format!(
            "{} folders deep, {} folders and {} files at most",
            self.deepest,
            thousands(self.folders),
            thousands(self.files)
        )
    }
}

/// A count with commas between its thousands.
fn thousands(n: usize) -> String {
    files::grouped(u64::try_from(n).unwrap_or(u64::MAX), ',')
}

const DEEP: Reach = Reach {
    deepest: 16,
    folders: 10_000,
    files: 100_000,
};

/// The files Medley lists in a folder and its subfolders, sorted by path, and whether `reach`
/// stopped the reading, read by `files::walk` once StegoCode is closed. A subfolder that cannot
/// be read is passed over. `None` once `still` says they are no longer wanted.
fn listed_under(
    path: &std::path::Path,
    reach: &Reach,
    still: impl Fn() -> bool,
) -> Result<Option<(Vec<PathBuf>, bool)>, String> {
    let mut listed = Vec::new();
    let walked = files::walk::walk(
        path,
        &files::walk::Reach {
            deepest: reach.deepest,
            folders: reach.folders,
            mounted: false,
        },
        // Not a folder is read while StegoCode is open.
        &|| {
            thumbnails::wait_while_held();
            still()
        },
        &mut |entry| {
            if !files::is_listed(&entry.path()) {
                return true;
            }
            if listed.len() == reach.files {
                return false;
            }
            listed.push(entry.path());
            true
        },
    )
    .map_err(|error| error.to_string())?;
    if walked.stopped {
        return Ok(None);
    }
    listed.sort();
    Ok(Some((listed, walked.cut || walked.ended)))
}

/// A folder's own files that Medley lists, without hidden subfolders' or any subfolder's, sorted
/// by path, the first `most` of them; `None` once `still` says they are no longer wanted.
fn listed_in(
    path: &std::path::Path,
    most: usize,
    still: impl Fn() -> bool,
) -> Result<Option<Vec<PathBuf>>, String> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(path).map_err(|e| e.to_string())? {
        if !still() {
            return Ok(None);
        }
        let entry = entry.map_err(|e| e.to_string())?;
        let kind = entry.file_type().map_err(|e| e.to_string())?;
        if kind.is_file() && files::is_listed(&entry.path()) {
            files.push(entry.path());
        }
    }
    files.sort();
    files.truncate(most);
    Ok(Some(files))
}

/// The most files one drop puts into an album or a collection.
const MOST_DROPPED: usize = 10_000;

/// The files of a drop with their sizes: each file Medley lists, and a dropped folder's own
/// files, at most `MOST_DROPPED`; also how many stayed out.
fn gather(paths: Vec<PathBuf>) -> (Vec<crate::albums::Link>, usize) {
    let mut found = Vec::new();
    let mut left = 0;
    for path in paths {
        if path.is_dir() {
            match listed_in(&path, usize::MAX, || true) {
                Ok(Some(files)) => found.extend(files),
                _ => left += 1,
            }
        } else if files::is_listed(&path) {
            found.push(path);
        } else {
            left += 1;
        }
    }
    left += found.len().saturating_sub(MOST_DROPPED);
    found.truncate(MOST_DROPPED);
    let links = found
        .into_iter()
        .filter_map(|path| match std::fs::metadata(&path) {
            Ok(info) if info.is_file() => Some(crate::albums::Link::new(path, info.len())),
            _ => {
                left += 1;
                None
            }
        })
        .collect();
    (links, left)
}
/// A photo for the models that look at it, faces and text, and for a PDF of photos: read as a
/// regular file, decoded within memory limits by its content, turned upright as its EXIF
/// orientation says, shrunk to `side` at most, and laid on white where it is see-through.
pub(super) fn read_upright(path: &std::path::Path, side: u32) -> Result<image::RgbImage, String> {
    // A font's sheet holds no face and no text to read.
    if crate::media::font::is_font(path) {
        return Err(format!("{} is a font.", files::label(path)));
    }
    let bytes = crate::media::picture::read(path)?;
    let photo = decode_bytes(&bytes)?;
    let photo = if photo.width().max(photo.height()) > side {
        photo.resize(side, side, image::imageops::FilterType::Triangle)
    } else {
        photo
    };
    Ok(crate::media::pdf::on_white(&photo))
}

/// The largest side and the memory a photo the viewer shows may have.
pub(super) const SIDE: u32 = 32768;
pub(super) const MEMORY: u64 = 256 * 1024 * 1024;

/// Decodes within memory limits and turns the photo upright as its EXIF orientation says.
fn decode_bytes(bytes: &[u8]) -> Result<DynamicImage, String> {
    Ok(upright(
        crate::media::picture::decode(bytes, SIDE, MEMORY)?,
        bytes,
    ))
}

/// How the file says its picture is turned, as EXIF numbers it: 1 as it is, also where it says
/// nothing.
pub(super) fn orientation(bytes: &[u8]) -> u16 {
    crate::media::container::exif_block(bytes)
        .and_then(crate::media::exif::parse)
        .and_then(|exif| exif.orientation)
        .filter(|value| (1..=8).contains(value))
        .unwrap_or(1)
}
/// A picture of `bytes` turned upright as their EXIF orientation says.
fn upright(image: DynamicImage, bytes: &[u8]) -> DynamicImage {
    oriented(image, orientation(bytes))
}
/// A picture turned upright from this EXIF orientation.
pub(super) fn oriented(mut image: DynamicImage, orientation: u16) -> DynamicImage {
    if let Some(orientation) = u8::try_from(orientation)
        .ok()
        .and_then(Orientation::from_exif)
    {
        image.apply_orientation(orientation);
    }
    image
}
/// One format of File associations: its types, its name, the program that opens it, whether
/// that is Medley, and whether it is ticked at first.
pub(super) struct TypeRow {
    pub types: Vec<String>,
    pub name: String,
    pub program: String,
    pub medley: bool,
    pub ticked: bool,
}

/// Sets the programs when asked, then reads which program opens each photo type, on a thread,
/// as `gio` takes a moment per type.
fn associations(
    events: &mpsc::Sender<Event>,
    set: Option<Option<Vec<String>>>,
) -> Result<(), String> {
    use crate::platform::associations as files_of;
    let events_for_error = events.clone();
    let events = events.clone();
    std::thread::Builder::new()
        .name("viewer-associations".into())
        .spawn(move || {
            let said = set.map(|types| {
                let result = match &types {
                    Some(types) => {
                        let types: Vec<&str> = types.iter().map(String::as_str).collect();
                        files_of::make_default(&types).map(|n| match n {
                            0 if types.is_empty() => {
                                "Medley's entry now starts this copy of Medley.".to_owned()
                            }
                            0 => "No type changed: the desktop's own settings may name another \
                                  program."
                                .to_owned(),
                            1 => "Medley now opens 1 type.".to_owned(),
                            n => format!("Medley now opens {n} types."),
                        })
                    }
                    None => files_of::put_back().map(|(n, gone)| {
                        let put = match n {
                            0 => "Nothing was put back.".to_owned(),
                            1 => "Put back the earlier program for 1 type.".to_owned(),
                            n => format!("Put back the earlier programs for {n} types."),
                        };
                        match gone {
                            0 => put,
                            1 => format!("{put} 1 earlier program is no longer installed."),
                            n => format!("{put} {n} earlier programs are no longer installed."),
                        }
                    }),
                };
                result.unwrap_or_else(|error| error)
            });
            let rows = files_of::rows()
                .into_iter()
                .map(|(name, types, ticked)| {
                    // The program of its first type; Medley's when Medley opens every one.
                    let ids: Vec<Option<String>> = types
                        .iter()
                        .map(|mime| files_of::default_for(mime))
                        .collect();
                    let medley = ids.iter().all(|id| id.as_deref() == Some(files_of::ENTRY));
                    let program = ids
                        .first()
                        .and_then(|id| id.as_deref().map(files_of::name_of))
                        .unwrap_or_default();
                    TypeRow {
                        types: types.into_iter().map(str::to_owned).collect(),
                        name: name.to_owned(),
                        program,
                        medley,
                        ticked: ticked && !medley,
                    }
                })
                .collect();
            let earlier = !files_of::earlier().is_empty();
            // An entry left by another copy of Medley starts that copy.
            let said = said.or_else(|| {
                files_of::entry_program()
                    .filter(|_| !files_of::entry_current())
                    .map(|other| {
                        format!(
                            "Medley's entry starts {other}; Make Medley the default makes it \
                             start this copy."
                        )
                    })
            });
            let _ = send(&events, Event::Associations(rows, earlier, said));
        })
        .map(|_| ())
        .or_else(|e| {
            // The dialog waits for an answer; it gets one.
            let said = format!("Medley could not read the file associations: {e}");
            send(
                &events_for_error,
                Event::Associations(Vec::new(), false, Some(said)),
            )
        })
}

/// The size a photo shows at, upright, from its header and its EXIF orientation, without
/// decoding its pixels; it agrees with `decode_bytes`.
fn upright_size(bytes: &[u8]) -> Option<(u32, u32)> {
    let (width, height) = crate::media::picture::size(bytes)?;
    let turned = (5..=8).contains(&orientation(bytes));
    Some(if turned {
        (height, width)
    } else {
        (width, height)
    })
}
pub(super) fn pixels(
    image: &DynamicImage,
    width: u32,
    height: u32,
) -> SharedPixelBuffer<Rgba8Pixel> {
    let small = if width >= image.width() && height >= image.height() {
        image.to_rgba8()
    } else {
        image.thumbnail(width, height).to_rgba8()
    };
    SharedPixelBuffer::clone_from_slice(small.as_raw(), small.width(), small.height())
}
/// Moves the photos of a plan and reports each one; a closed window stops the move before the
/// next photo, and what moved by then stays moved. The albums follow the photos that moved
/// before the thread ends, whether or not a window is still there to hear of it. Quitting Medley
/// ends the thread at once: photos moved by then keep their old paths in the albums and show as
/// missing until Find missing photos finds them again.
fn move_photos(
    plan: &[(PathBuf, files::moves::Step)],
    store: Option<&albums::Store>,
    base: Option<&std::path::Path>,
    events: &mpsc::Sender<Event>,
) {
    let mut progress = |n: usize, total: usize, path: &std::path::Path| {
        let name = files::label(path);
        events
            .send(Event::Message(format!("Moving {n} of {total}: {name}…")))
            .is_ok()
    };
    let (done, problem) = match files::moves::apply_under(plan, base, &mut progress) {
        Ok(done) => (done, None),
        Err((done, problem)) => (done, Some(problem)),
    };
    let relink = match store.filter(|_| !done.is_empty()).map(|s| s.relink(&done)) {
        Some(Err(error)) => Some(format!("Albums could not follow: {error}")),
        Some(Ok(_)) | None => None,
    };
    let _ = events.send(Event::Moved(done, problem, relink));
}

pub(super) fn send(events: &mpsc::Sender<Event>, event: Event) -> Result<(), String> {
    events.send(event).map_err(|_| "The viewer closed.".into())
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn worker() -> (Worker, mpsc::Receiver<Event>) {
        let (events, receive) = mpsc::channel();
        let counters = Counters {
            scan: Arc::new(AtomicU64::new(1)),
            selection: Arc::new(AtomicU64::new(1)),
            tone: Arc::new(AtomicU64::new(0)),
            subfolders: Arc::default(),
            frame: Arc::default(),
        };
        (Worker::new(events, &counters), receive)
    }

    fn folder(name: &str) -> Result<PathBuf, String> {
        Ok(crate::files::scratch_folder(name))
    }

    #[test]
    fn folder_names_are_visible_before_any_image_is_decoded() -> Result<(), String> {
        let directory = folder("list-first")?;
        let result = (|| {
            // Deliberately invalid image bytes: listing must not depend on successful decoding.
            for name in ["first.jpg", "second.png", "notes.txt"] {
                std::fs::write(directory.join(name), b"public undecoded fixture")
                    .map_err(|e| e.to_string())?;
            }
            std::fs::create_dir(directory.join(".hidden")).map_err(|e| e.to_string())?;
            std::fs::create_dir(directory.join("Album")).map_err(|e| e.to_string())?;
            let (mut worker, receive) = worker();
            worker.handle(Request::Folder(1, directory.clone()))?;
            let mut names = 0;
            let mut opened = false;
            for event in receive.try_iter() {
                match event {
                    Event::Listed(1, paths) => names += paths.len(),
                    Event::Folder(1, _) => opened = true,
                    _ => {}
                }
            }
            if names != 2 {
                return Err(format!("Expected both photos before decode; got {names}."));
            }
            assert!(opened, "the folder is announced before its photos");
            Ok(())
        })();
        std::fs::remove_dir_all(directory).map_err(|e| e.to_string())?;
        result
    }

    #[test]
    fn dropped_files_that_are_no_photos_are_skipped() -> Result<(), String> {
        let (mut worker, receive) = worker();
        worker.handle(Request::Files(
            1,
            vec!["a.JPG".into(), "b.txt".into(), "c.png".into()],
        ))?;
        let events: Vec<_> = receive.try_iter().collect();
        assert!(matches!(&events[0], Event::Message(m) if m.contains("Skipped 1 file")));
        assert!(matches!(&events[1], Event::Listed(1, paths) if paths.len() == 2));
        Ok(())
    }

    #[test]
    fn thumbnail_decode_timing() {
        let image = DynamicImage::new_rgb8(2400, 1600);
        let mut bytes = Cursor::new(Vec::new());
        image
            .write_to(&mut bytes, image::ImageFormat::Jpeg)
            .unwrap();
        let started = Instant::now();
        for _ in 0..3 {
            let decoded = decode_bytes(bytes.get_ref()).unwrap();
            let thumb = pixels(&decoded, 480, 300);
            assert!(thumb.width() <= 480 && thumb.height() <= 300);
        }
        eprintln!(
            "Three synthetic 3.84 MP JPEG thumbnails: {:?}",
            started.elapsed()
        );
    }

    #[test]
    fn orientation_turns_the_decoded_photo_upright() -> Result<(), String> {
        let image = DynamicImage::new_rgb8(30, 20);
        let mut plain = Cursor::new(Vec::new());
        image
            .write_to(&mut plain, image::ImageFormat::Jpeg)
            .map_err(|e| e.to_string())?;
        let plain = plain.into_inner();
        let tiff =
            crate::media::exif::tests::tiff(&[vec![(0x0112, crate::media::exif::tests::short(6))]]);
        let mut file = plain[..2].to_vec();
        file.extend([0xFF, 0xE1]);
        file.extend(((tiff.len() + 8) as u16).to_be_bytes());
        file.extend(b"Exif\0\0");
        file.extend(tiff);
        file.extend(&plain[2..]);
        let upright = decode_bytes(&file)?;
        assert_eq!((upright.width(), upright.height()), (20, 30));
        Ok(())
    }

    #[test]
    fn preview_is_delivered_before_file_structure() -> Result<(), String> {
        let directory = folder("preview-order")?;
        let path = directory.join("public.png");
        let image = DynamicImage::new_rgb8(24, 16);
        image
            .save_with_format(&path, image::ImageFormat::Png)
            .map_err(|e| e.to_string())?;
        let (mut worker, receive) = worker();
        let result = worker.handle(Request::Select(1, path.clone()));
        std::fs::remove_dir_all(directory).map_err(|e| e.to_string())?;
        result?;
        assert!(matches!(receive.try_recv(), Ok(Event::Preview(1, _, true))));
        assert!(matches!(receive.try_recv(), Ok(Event::Native(1, true, _))));
        assert!(matches!(
            receive.try_recv(),
            Ok(Event::Frames(1, frames))
                if frames.frame == 0 && frames.count == 1 && frames.content.is_some()
        ));
        assert!(matches!(receive.try_recv(), Ok(Event::Edited(1, s)) if s.width == 24));
        assert!(matches!(receive.try_recv(), Ok(Event::Inspected(1, _))));
        assert!(
            receive.try_recv().is_err(),
            "Structure work waits until no request does"
        );
        assert_eq!(
            worker.deferred.details.as_ref().map(|job| job.generation),
            Some(1)
        );
        Ok(())
    }

    #[test]
    fn edits_wait_for_a_deferred_preview_and_refuse_stale_selections() -> Result<(), String> {
        let directory = folder("deferred-edit")?;
        let path = directory.join("public.png");
        DynamicImage::new_rgb8(24, 16)
            .save_with_format(&path, image::ImageFormat::Png)
            .map_err(|e| e.to_string())?;
        let (mut worker, receive) = worker();
        worker.handle(Request::BackgroundSelect(1, path.clone()))?;
        let result = worker.handle(Request::Edit(1, Change::Step(0, [1, 0, 0, 0])));
        std::fs::remove_dir_all(directory).map_err(|e| e.to_string())?;
        result?;
        let status = receive.try_iter().find_map(|event| match event {
            Event::Edited(1, status) if status.steps == 1 => Some(status),
            _ => None,
        });
        assert_eq!(status.map(|s| (s.width, s.height)), Some((16, 24)));
        worker.selection.store(2, Ordering::Relaxed);
        assert!(worker.handle(Request::Edit(1, Change::Undo)).is_err());
        Ok(())
    }

    #[test]
    fn requests_precede_the_automatic_preview_and_a_closed_channel_ends_the_worker() {
        let (send, receive) = mpsc::channel();
        let mut deferred = Deferred {
            preview: Some((2, "auto.jpg".into())),
            details: None,
            ahead: Some((2, "next.jpg".into())),
        };
        send.send(Request::Select(3, "clicked.jpg".into())).unwrap();
        assert!(matches!(
            next_work(&receive, &mut deferred),
            Some(Request::Select(3, _))
        ));
        assert!(matches!(
            next_work(&receive, &mut deferred),
            Some(Request::Select(2, _))
        ));
        // The photo read ahead comes last, when nothing else waits.
        assert!(matches!(
            next_work(&receive, &mut deferred),
            Some(Request::DecodeAhead(2, _))
        ));
        drop(send);
        assert!(next_work(&receive, &mut deferred).is_none());
    }

    #[test]
    fn the_reach_is_told_with_its_thousands() {
        assert_eq!(
            DEEP.said(),
            "16 folders deep, 10,000 folders and 100,000 files at most"
        );
        assert_eq!(thousands(1_234_567), "1,234,567");
        assert_eq!(thousands(999), "999");
    }

    #[test]
    #[cfg_attr(
        not(unix),
        ignore = "Unix paths; the Windows path tests are still to write"
    )]
    fn subfolders_are_listed_without_hidden_ones_or_links() -> Result<(), String> {
        let directory = folder("deep")?;
        let result = (|| {
            let make = |path: &str| -> Result<(), String> {
                let path = directory.join(path);
                if let Some(parent) = path.parent() {
                    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
                std::fs::write(path, b"x").map_err(|e| e.to_string())
            };
            make("a.jpg")?;
            make("trip/b.jpg")?;
            make("trip/day 2/c.png")?;
            make("trip/notes.txt")?;
            make(".hidden/d.jpg")?;
            #[cfg(unix)]
            std::os::unix::fs::symlink(&directory, directory.join("trip/back"))
                .map_err(|e| e.to_string())?;
            let (listed, cut) = listed_under(&directory, &DEEP, || true)?.ok_or("stopped")?;
            let below: Vec<String> = listed
                .iter()
                .filter_map(|path| path.strip_prefix(&directory).ok())
                .map(|path| path.to_string_lossy().into_owned())
                .collect();
            assert_eq!(below, ["a.jpg", "trip/b.jpg", "trip/day 2/c.png"]);
            assert!(!cut);
            // A shorter reach keeps the nearest level and says it stopped.
            let near = Reach {
                deepest: 1,
                folders: 10,
                files: 10,
            };
            let (listed, cut) = listed_under(&directory, &near, || true)?.ok_or("stopped")?;
            assert_eq!(listed.len(), 2, "the folder and trip, not trip/day 2");
            assert!(cut);
            assert!(
                listed_under(&directory, &DEEP, || false)?.is_none(),
                "a newer scan stops it"
            );
            Ok(())
        })();
        std::fs::remove_dir_all(directory).map_err(|e| e.to_string())?;
        result
    }

    #[test]
    fn a_folder_of_any_size_is_listed_whole() -> Result<(), String> {
        let directory = folder("many")?;
        let result = (|| {
            for n in 0..300 {
                std::fs::write(directory.join(format!("p{n:03}.jpg")), b"x")
                    .map_err(|e| e.to_string())?;
            }
            let (events, _receive) = mpsc::channel();
            let (listed, _) =
                folder_files(1, directory.clone(), &events, &AtomicU64::new(1), false)?;
            assert_eq!(listed.len(), 300, "no limit of 256 photos");
            let (stopped, _) =
                folder_files(1, directory.clone(), &events, &AtomicU64::new(2), false)?;
            assert!(stopped.is_empty(), "a newer scan stops the listing");
            Ok(())
        })();
        std::fs::remove_dir_all(directory).map_err(|e| e.to_string())?;
        result
    }
}
