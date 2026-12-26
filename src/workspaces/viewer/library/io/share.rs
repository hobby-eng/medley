//! The worker's part of handing photos to the desktop: looking for Send to's targets and sending
//! to one, copies in another folder, the desktop background and the image on the clipboard. The
//! slow parts run on threads of their own so that previews and listings go on meanwhile.
use super::{Event, send};
use crate::files;
use crate::platform::{self, Target};
use image::DynamicImage;
use std::{path::PathBuf, sync::mpsc};

/// Runs `work` on a thread of its own and sends what it says to the window.
fn on_thread(
    events: &mpsc::Sender<Event>,
    name: &str,
    work: impl FnOnce() -> Event + Send + 'static,
) -> Result<(), String> {
    let events = events.clone();
    std::thread::Builder::new()
        .name(name.into())
        .spawn(move || {
            let _ = events.send(work());
        })
        .map(|_| ())
        .map_err(|e| format!("Medley could not start the work: {e}"))
}

/// Looks for the targets on a thread; the window gets them as `Event::Targets`.
pub(super) fn find_targets(events: &mpsc::Sender<Event>) -> Result<(), String> {
    on_thread(events, "viewer-targets", || {
        Event::Targets(platform::send::targets())
    })
}

/// Hands the photos to the target on a thread and says how it went.
pub(super) fn to_target(
    events: &mpsc::Sender<Event>,
    target: Target,
    photos: Vec<PathBuf>,
) -> Result<(), String> {
    on_thread(events, "viewer-send", move || {
        Event::Message(platform::send::send(&target, &photos).unwrap_or_else(|error| error))
    })
}

/// Asks for a folder, then copies the photos there on a thread, never replacing a file.
pub(super) fn to_folder(events: &mpsc::Sender<Event>, photos: Vec<PathBuf>) -> Result<(), String> {
    if photos.len() > platform::send::MAX_PHOTOS {
        return send(
            events,
            Event::Message(format!(
                "Send to takes at most {} photos at a time; select fewer.",
                platform::send::MAX_PHOTOS
            )),
        );
    }
    let Some(folder) = files::choose(files::role::COPIES, 0)?
        .into_iter()
        .next()
        .map(PathBuf::from)
    else {
        return send(events, Event::Message("Nothing was copied.".into()));
    };
    on_thread(events, "viewer-copies", move || {
        Event::Message(match files::copies::copy_all(&photos, &folder) {
            Ok(made) => match made.len() {
                1 => format!("Copied 1 photo to {}.", files::label(&folder)),
                n => format!("Copied {n} photos to {}.", files::label(&folder)),
            },
            Err(error) => error,
        })
    })
}

/// Copies the photo to the backgrounds folder and shows it on the desktop, on a thread.
pub(super) fn background(events: &mpsc::Sender<Event>, photo: PathBuf) -> Result<(), String> {
    on_thread(events, "viewer-background", move || {
        Event::Message(match platform::background::set(&photo) {
            Ok(copy) => format!(
                "The desktop shows {}; its copy is {}.",
                files::label(&photo),
                copy.display()
            ),
            Err(error) => error,
        })
    })
}

/// Opens the photo itself in the hex editor installed. Medley writes nothing: the editor's own
/// Save replaces the file and its Save As writes a copy, as the person chooses there.
pub(super) fn open_hex(events: &mpsc::Sender<Event>, photo: PathBuf) -> Result<(), String> {
    on_thread(events, "viewer-hex", move || {
        Event::Message(match platform::desktop::hex_editor() {
            Some(app) => match platform::desktop::launch(&app, &photo) {
                Ok(()) => format!(
                    "Started {} with {}. Save there replaces the file; Save As keeps it.",
                    app.name,
                    files::label(&photo)
                ),
                Err(error) => error,
            },
            None => "No hex editor was found. GHex, Okteta, Bless or wxHexEditor can show the \
                     file's bytes."
                .into(),
        })
    })
}

/// A photo kept for Medley's own print dialog: its JPEG and its size.
pub(in crate::workspaces::viewer::library) struct PrintJob {
    pub jpeg: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

/// Prints the photo, with the editor's edits, through the desktop's print dialog, on a thread of
/// its own: the dialog may stay open as long as the person likes. Where the dialog is not there
/// or does not open, the photo comes back for Medley's own dialog, with the printers CUPS knows.
pub(super) fn print(
    events: &mpsc::Sender<Event>,
    name: String,
    image: DynamicImage,
) -> Result<(), String> {
    on_thread(events, "viewer-print", move || {
        let (width, height) = (image.width(), image.height());
        // Only the JPEG stays while the dialog is open.
        let jpeg = match crate::media::pdf::jpeg_of(&image) {
            Ok(jpeg) => jpeg,
            Err(error) => return Event::Message(error),
        };
        drop(image);
        let printed = platform::print::print(&name, |page| {
            crate::media::pdf::photo_page(&jpeg, width, height, page)
        });
        match printed {
            Ok(message) | Err(platform::print::Refused::Failed(message)) => Event::Message(message),
            Err(platform::print::Refused::NoDialog(why)) => Event::PrintHere(
                Box::new(PrintJob {
                    jpeg,
                    width,
                    height,
                }),
                platform::print::printers(),
                why,
            ),
        }
    })
}

/// Prints a photo kept for Medley's own dialog through CUPS, on `page`, on a thread of its own.
pub(super) fn print_through(
    events: &mpsc::Sender<Event>,
    job: PrintJob,
    printer: String,
    copies: u32,
    page: crate::media::pdf::Page,
) -> Result<(), String> {
    on_thread(events, "viewer-print", move || {
        Event::Message(
            match crate::media::pdf::photo_page(&job.jpeg, job.width, job.height, page) {
                Some(pdf) => platform::print::lp(&printer, copies, "Photo from Medley", pdf)
                    .unwrap_or_else(|error| error),
                None => "The photo does not fit the page chosen.".into(),
            },
        )
    })
}

/// Puts the photo, with the editor's edits, on the clipboard.
pub(super) fn to_clipboard(
    events: &mpsc::Sender<Event>,
    name: &str,
    image: &DynamicImage,
) -> Result<(), String> {
    platform::clipboard::copy_image(image)?;
    send(
        events,
        Event::Message(format!(
            "Copied the image of {name}, {} × {} px.",
            image.width(),
            image.height()
        )),
    )
}

/// Puts the files themselves on the clipboard; those gone meanwhile are left out.
pub(super) fn files_to_clipboard(
    events: &mpsc::Sender<Event>,
    paths: &[PathBuf],
) -> Result<(), String> {
    let there: Vec<PathBuf> = paths.iter().filter(|path| path.exists()).cloned().collect();
    let said = match there.as_slice() {
        [] => return Err("There is no file there any more to copy.".into()),
        [one] => format!("Copied {}: paste it in a folder.", files::label(one)),
        many => format!("Copied {} files: paste them in a folder.", many.len()),
    };
    platform::clipboard::copy_files(&there)?;
    send(events, Event::Message(said))
}
