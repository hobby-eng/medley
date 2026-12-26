//! File: opening, saving, renaming and handing photos to the desktop, with their rows in a
//! photo's menu.
#[cfg(feature = "medical")]
use super::super::HospitalDisc;
use super::keys::{Key, alt, ctrl, ctrl_shift, plain};
use super::{
    Command, Entry, Fill, Help, Kind, Needs, System, in_viewer, listed_photo, video, with_photo,
};
use slint::ComponentHandle;

// The purposes of `Main.show-save`: 0 a copy, 2 converting the list, 3 converting one photo.
pub(super) const ENTRIES: &[Entry] = &[
    Entry {
        needs: Needs {
            scanner: true,
            chooser: true,
            ..Needs::NOTHING
        },
        enabled: in_viewer,
        run: |ui, _| ui.invoke_show_scan(),
        help: Help::Text(
            "File, Import from scanner… scans pages through SANE, on Linux, where a scanner is \
             set up. Look for scanners asks SANE, whose network parts may also look on the \
             local network; then choose the scanner, 150, 300 or 600 dots per inch, colour, \
             grey or black and white, and JPEG or PNG, and Scan. The first scan asks for the \
             folder; each page becomes a new file there, named as File names says, where {date} \
             becomes the date in UTC and {n} a number after those already there \
             (scan-{date}-{n} unless you type another), and Scan next adds the next page; a \
             strip shows each page scanned, the newest first, and Add to album puts the pages \
             into a photo album as they come. Every page \
             in the feeder scans the whole stack at once, both sides of each page when Both \
             sides is ticked and the feeder can. Stop ends a scan under way; Done opens the \
             folder with the pages. The row shows only where SANE's scanimage is installed.",
        ),
        ..Entry::new(Command::ImportScanner, "Import from scanner…")
    },
    #[cfg(feature = "medical")]
    Entry {
        needs: Needs::CHOOSER,
        enabled: |s| s.viewer(),
        run: |ui, _| ui.global::<HospitalDisc>().invoke_open(),
        help: Help::Text(
            "File, Import from hospital disc… copies the scans of a CD, a DVD or a stick that a \
             hospital gives, or of any folder. Medley finds a disc by the list at its top, \
             DICOMDIR, and Choose a folder… takes any other place, whose files then say \
             themselves what they are. The window lists the studies, each with its patient, its \
             day and what it is of; tick those to copy. Copy into a folder… asks for the \
             folder, makes one in it for each study, and in that one for each series, and names \
             the files 0001.dcm and on in their order, as the disc's own names say nothing. \
             The first series then opens. The disc is only read, and no folder that was there \
             is written into.",
        ),
        ..Entry::new(Command::ImportDisc, "Import from hospital disc…")
    },
    Entry {
        keys: &[ctrl(Key::Letter('o'))],
        needs: Needs::CHOOSER,
        enabled: in_viewer,
        run: |ui, _| ui.invoke_open_folder(),
        help: Help::Text(
            "File, Open folder… shows every file of a folder that Medley opens: photos (JPEG, \
             PNG, WebP, TIFF, GIF, BMP, ICO, TGA, SVG drawings drawn sharp at 1024 pixels or \
             more (a picture they name outside the file is never read), Photoshop's PSD by its \
             merged picture, HEIF \
             (HEIC) and AVIF where FFmpeg 7.1 or newer is installed, camera raw files by the \
             preview the camera keeps in them, DICOM scans by their first frame, medical volumes \
             (NIfTI, NRRD, MetaImage) by their middle slice where Medley is built with them, and \
             fonts (TTF, OTF, TTC) by a sheet of their letters), books (EPUB, FB2, PDF, DjVu, CBZ and CBR), music and \
             video, each with its tile; the folder tree on the left opens any folder too.",
        ),
        ..Entry::new(Command::OpenFolder, "Open folder…")
    },
    Entry {
        keys: &[ctrl_shift(Key::Letter('o'))],
        needs: Needs::CHOOSER,
        enabled: in_viewer,
        run: |ui, _| ui.invoke_open_photo(),
        help: Help::Text(
            "File, Open file… opens one file: a photo in a window of its own, which closes \
             without changing the folder or collection the main window shows; a book in the \
             reader; a track in the player; a video in the program that plays it.",
        ),
        ..Entry::new(Command::OpenPhoto, "Open file…")
    },
    Entry {
        keys: &[ctrl_shift(Key::Letter('a'))],
        needs: Needs::CHOOSER,
        enabled: in_viewer,
        run: |ui, _| ui.invoke_browser_add(),
        help: Help::Text(
            "File, Add photos… adds chosen files to the list that shows: photos, books, music \
             and video.",
        ),
        ..Entry::new(Command::AddPhotos, "Add photos…")
    },
    Entry {
        kind: Kind::Filled(Fill::Recent),
        enabled: |s| s.viewer() && s.recent,
        help: Help::Text(
            "File, Recent lists the last ten folders and photos opened in the viewer, newest \
             first, and opens the one you choose; one that is no longer there is marked not \
             found, with Remove from list. Clear list empties it. Settings can turn the list off. It is kept in \
             ~/.config/medley/recent.txt for this account alone.",
        ),
        ..Entry::new(Command::Recent, "Recent")
    },
    Entry {
        enabled: |s| s.recent,
        run: |ui, _| ui.invoke_clear_recent(),
        help: Help::With(Command::Recent),
        ..Entry::new(Command::ClearRecent, "Clear list")
    },
    Entry {
        keys: &[ctrl(Key::Letter('s'))],
        needs: Needs::CHOOSER,
        enabled: |s| with_photo(s) && (!video(s) || s.state.turned),
        run: |ui, s| {
            if video(s) {
                ui.invoke_save_turns(false, false);
            } else {
                ui.invoke_show_save(0);
            }
        },
        help: Help::Text(
            "File, Save a copy… writes the photo with its edits as a new file in JPEG, PNG, WebP, \
             TIFF, GIF or BMP, with the format's quality, a pixel size and the colour profile \
             kept or not. To make it smaller, choose a size in KB or MB or a percentage smaller: \
             JPEG finds the best quality under the limit; the lossless formats compress harder, \
             then shrink the pixel size until the file fits. A JPEG or PNG copy of a JPEG or PNG \
             photo keeps the date taken, camera, lens and exposure when ticked, the author and \
             copyright and the GPS place each only when ticked, and with Tags the tags and caption \
             kept beside the photo, as XMP; orientation, previews, comments, maker notes and \
             serial numbers are never copied. The original is never changed, and no file is \
             replaced; the copy may be read by whoever may read the original.",
        ),
        ..Entry::new(Command::SaveCopy, "Save a copy…")
    },
    Entry {
        needs: Needs {
            trash: true,
            ..Needs::NOTHING
        },
        // A JPEG or PNG with an edit: with none there is nothing to save, and a JPEG would only
        // lose quality.
        enabled: |s| {
            if video(s) {
                s.state.turned
            } else {
                with_photo(s) && s.state.save_over
            }
        },
        run: |ui, s| {
            if video(s) {
                ui.invoke_save_video(false);
            } else {
                ui.invoke_save_over();
            }
        },
        help: Help::Text(
            "File or the editor, Save puts a JPEG or PNG photo with its edits in place of the \
             original, in the same format, a JPEG at quality 92. The original goes to the \
             desktop's trash first, where it can be restored, and the new file takes its name \
             in one step. The camera data, author, copyright, place, an RGB colour profile and \
             the file's own XMP stay (not XMP describing a motion photo, an HDR gain map or Camera \
             Raw settings, which the save drops), and the tags kept beside it stay with the name; \
             IPTC data, JPEG comments, PNG text and the camera maker's own notes do not. It is there once the photo has an edit, and it \
             refuses, saying why, an animated or 16-bit PNG, a JPEG made partly see-through, a \
             link, a read-only file, or a file changed on disk since it was opened. It asks \
             first, unless Do not ask again was ticked; Settings, Saving over the original makes \
             it ask again. Save a copy… keeps the original as it is.",
        ),
        ..Entry::new(Command::SaveOver, "Save")
    },
    Entry {
        keys: &[ctrl(Key::Letter('p'))],
        needs: Needs {
            print: true,
            ..Needs::NOTHING
        },
        enabled: with_photo,
        run: |ui, _| ui.global::<System>().invoke_act(Command::Print),
        help: Help::Text(
            "File or a photo's menu, Print… (Ctrl+P) prints the photo, with the edits made in \
             the editor, through the desktop's own print dialog, where the printer, copies, \
             paper and orientation are chosen; the photo fills the page inside its margins, its \
             shape kept. Where that dialog is not there or does not open, Medley asks the same \
             in a dialog of its own and prints through CUPS. Medley writes no file for it.",
        ),
        ..Entry::new(Command::Print, "Print…")
    },
    Entry {
        needs: Needs::CHOOSER,
        enabled: with_photo,
        run: |ui, s| ui.invoke_show_save(if s.state.marked > 0 { 2 } else { 3 }),
        help: Help::Text(
            "A photo's menu, Convert… saves it, or the selected photos, in another format beside \
             the originals.",
        ),
        ..Entry::new(Command::ConvertOne, "Convert…")
    },
    #[cfg(feature = "books")]
    Entry {
        enabled: with_photo,
        run: |ui, _| ui.global::<System>().invoke_act(Command::CompressPdf),
        help: Help::Text(
            "A PDF's menu, Compress PDF… makes a smaller copy, which opens in the reader to \
             look at, not saved yet: Save puts it in the place of the PDF (which goes to the \
             trash), Save as… where you choose, Discard drops it. \
             Without loss packs what the PDF left unpacked, drops what no page uses and the \
             earlier versions an edit left, and packs the objects together; nothing seen \
             changes. Smaller pictures also writes each photo of the PDF, in colour or grey, \
             again as JPEG, no longer than 2000, 1400 or 1000 pixels at quality 75, 60 or 50. No \
             larger than a size in KB or MB, or a percentage smaller, tries those steps from \
             the lightest and keeps the first that fits, else the smallest it made, and says \
             so. Text, links, forms and pages stay as they are; a digital signature made \
             before no longer holds in the copy, which Medley says; an encrypted, damaged or \
             certified PDF is refused.",
        ),
        ..Entry::new(Command::CompressPdf, "Compress PDF…")
    },
    #[cfg(feature = "books")]
    Entry {
        enabled: with_photo,
        run: |ui, _| ui.global::<System>().invoke_act(Command::PdfPages),
        help: Help::Text(
            "A PDF's menu, Save pages as pictures… saves its pages, all or those named such as \
             1-3, 5, 8-, as JPEG or PNG at 72, 150 or 300 dots an inch, drawn by Poppler, into a \
             new folder named after it where you choose, page-001 and on; the PDF never changes.",
        ),
        ..Entry::new(Command::PdfPages, "Save pages as pictures…")
    },
    Entry {
        enabled: with_photo,
        run: |ui, _| ui.global::<System>().invoke_act(Command::PhotosPdf),
        help: Help::Text(
            "A photo's menu, Make PDF from photos… puts the photo, or the photos marked, into \
             one PDF, a page each in the order shown: on A4 or Letter with no, small or normal \
             margins, turned to suit a wide photo when ticked, or on pages of each photo's own \
             size. Each goes in upright as JPEG, up to 4000 pixels on its longer side; the PDF \
             opens in the reader to look at, not saved yet: Save as… puts it where you choose, \
             offering the first photo's folder and name with -photos, and Discard drops it.",
        ),
        ..Entry::new(Command::PhotosPdf, "Make PDF from photos…")
    },
    Entry {
        keys: &[plain(Key::F(2))],
        enabled: listed_photo,
        run: |ui, s| {
            // One photo keeps the plain Rename dialog, also while it is the only one marked.
            if s.state.marked > 1 {
                ui.invoke_show_rename_all();
            } else {
                ui.invoke_show_rename();
            }
        },
        help: Help::Text(
            "Edit, Rename… gives the photo a new name; with several photos selected it renames \
             them by a pattern. A name another file has is refused, never replaced.",
        ),
        ..Entry::new(Command::Rename, "Rename…")
    },
    Entry {
        keys: &[plain(Key::Delete)],
        needs: Needs {
            trash: true,
            ..Needs::NOTHING
        },
        enabled: listed_photo,
        run: |ui, _| ui.invoke_move_to_trash(),
        help: Help::Text(
            "Edit or a photo's menu, Move to trash… (Del) moves the selected files, or the one \
             shown, to the system trash with their sidecars, where they can be restored; albums \
             keep their links. It asks first, unless Do not ask again was ticked; Settings, \
             Deleting makes it ask again.",
        ),
        ..Entry::new(Command::MoveToTrash, "Move to trash…")
    },
    Entry {
        keys: &[ctrl_shift(Key::Letter('c'))],
        enabled: with_photo,
        run: |ui, _| ui.invoke_copy_path(),
        help: Help::Text("Edit, Copy file path puts the photo's full path on the clipboard."),
        ..Entry::new(Command::CopyPath, "Copy file path")
    },
    Entry {
        kind: Kind::Filled(Fill::OpenWith),
        needs: Needs {
            open_with: true,
            ..Needs::NOTHING
        },
        enabled: with_photo,
        help: Help::Text(
            "File or a photo's menu, Open with lists the programs this computer offers for the \
             photo's type, its default program first, and opens the photo in the one you \
             choose.",
        ),
        ..Entry::new(Command::OpenWith, "Open with")
    },
    Entry {
        needs: Needs {
            reveal: true,
            ..Needs::NOTHING
        },
        enabled: with_photo,
        run: |ui, _| ui.invoke_show_in_folder(),
        help: Help::Text(
            "File, Open containing folder shows the photo's folder in the file manager, with the \
             photo selected where the file manager can.",
        ),
        ..Entry::new(Command::ShowInFolder, "Open containing folder")
    },
    Entry {
        kind: Kind::Filled(Fill::SendTo),
        needs: Needs {
            send: true,
            ..Needs::NOTHING
        },
        enabled: with_photo,
        help: Help::Text(
            "File or a photo's menu, Send to hands the selected photos, else the current one, to \
             a program or place found on this computer: e-mail, Telegram, a Bluetooth device, a \
             phone through KDE Connect or GSConnect, a Dropbox or Google Drive folder, or a \
             removable drive. Another folder… copies them anywhere. Medley itself sends nothing \
             over the network and replaces no file.",
        ),
        ..Entry::new(Command::SendTo, "Send to")
    },
    Entry {
        needs: Needs {
            send: true,
            chooser: true,
            ..Needs::NOTHING
        },
        enabled: with_photo,
        run: |ui, _| ui.global::<System>().invoke_act(Command::SendFolder),
        help: Help::With(Command::SendTo),
        ..Entry::new(Command::SendFolder, "Another folder…")
    },
    Entry {
        keys: &[alt(Key::Enter), plain(Key::Letter('i'))],
        enabled: |s| s.viewer() && s.photo() && !s.state.full,
        run: |ui, _| ui.invoke_show_properties(),
        help: Help::Text(
            "File, Image or a file's menu, Properties (Alt+Enter or I) shows every fact of the \
             file, a kind of them under each tab, to look at and not to change. File: name, folder, size, dates, permissions, owner and \
             SHA-256, which follows a moment after the rest; for a video, track or book what it \
             says of itself too. Image: the pixel size, aspect, the resolution it records with the print size it means and \
             the largest good print at 300 DPI, format, coding (baseline or progressive, \
             subsampling) and colour profile, the camera and exposure, the place, the author, \
             copyright, software and comments. EXIF, XMP and Other: every value the file \
             keeps of each (EXIF also of TIFF and most camera raw files). DICOM: every element \
             of a scan by its name and number, those of its sequences set in. Structure: the \
             parts of the file. Find lists the facts of the open tab that hold what is typed, \
             and a click on a value copies it.",
        ),
        ..Entry::new(Command::Properties, "Properties…")
    },
    Entry {
        keys: &[ctrl(Key::Letter('q'))],
        run: |ui, _| ui.invoke_request_exit(),
        help: Help::Text("File, Exit closes Medley; unsaved edits ask first."),
        ..Entry::new(Command::Exit, "Exit")
    },
];
