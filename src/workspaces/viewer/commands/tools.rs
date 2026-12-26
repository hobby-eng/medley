//! Tools: StegoCode, metadata and file structure, the commands for many photos, duplicates and
//! Settings.
use super::super::Batch;
#[cfg(feature = "medical")]
use super::super::WithoutPatient;
use super::image::TOOL_CLEAN;
use super::keys::{Key, ctrl, plain};
use super::{
    Command, Entry, Help, Measure, Needs, PixelInfo, Situation, System, viewer_photo, with_photo,
};
use slint::ComponentHandle;

fn some_photos(s: &Situation) -> bool {
    s.viewer() && s.state.photos > 0
}

/// The manual's text of Clean metadata; the plain JPEG is offered only where StegoCode is built.
const CLEAN_HELP: &str = if cfg!(feature = "stegocode") {
    "Tools, Clean metadata… lists what the photo carries besides its pixels, by group: the place, \
     the camera, the dates, the author, captions, previews and more. Save takes the groups you \
     tick out of the file itself, the file as it was going to the trash, and Save as… writes a \
     new one where you choose; the image data stays byte for byte, so the quality does. It also \
     saves a plain JPEG for StegoCode."
} else {
    "Tools, Clean metadata… lists what the photo carries besides its pixels, by group: the place, \
     the camera, the dates, the author, captions, previews and more. Save takes the groups you \
     tick out of the file itself, the file as it was going to the trash, and Save as… writes a \
     new one where you choose; the image data stays byte for byte, so the quality does."
};

/// The manual's text of Settings; the key sequence is there only where StegoCode is built.
const SETTINGS_HELP: &str = if cfg!(feature = "stegocode") {
    "Tools, Settings… sets the theme, the slideshow (seconds, order, end and file name), whether \
     a folder lists its subfolders' files, the shared thumbnail cache, whether File → Recent \
     keeps its list, whether Move to trash and Save ask first, where Medley may go online the \
     map's background and, where it translates, Translate online's service and key, and the key \
     sequence that opens StegoCode."
} else {
    "Tools, Settings… sets the theme, the slideshow (seconds, order, end and file name), whether \
     a folder lists its subfolders' files, the shared thumbnail cache, whether File → Recent \
     keeps its list, whether Move to trash and Save ask first and, where Medley may go online, \
     the map's background and, where it translates, Translate online's service and key."
};

pub(super) const ENTRIES: &[Entry] = &[
    Entry {
        enabled: |_| cfg!(feature = "stegocode"),
        run: |ui, _| ui.invoke_open_stegocode(),
        help: Help::Text(
            "Tools, StegoCode… opens the StegoCode workspace, which hides text or files in JPEG \
             photos and recovers them. Its key sequence is Ctrl+F5 unless Settings records \
             another one. Closing it returns to the photos as they were.",
        ),
        ..Entry::new(Command::Stegocode, "StegoCode…")
    },
    Entry {
        enabled: |s| cfg!(feature = "stegocode") && with_photo(s),
        run: |ui, _| ui.global::<System>().invoke_act(Command::HideInStegocode),
        help: Help::Text(
            "A JPEG photo's menu, Hide in StegoCode… opens StegoCode with the photo, or the \
             photos marked, already in its list of carriers, to hide text or files in them.",
        ),
        ..Entry::new(Command::HideInStegocode, "Hide in StegoCode…")
    },
    Entry {
        needs: Needs::CHOOSER,
        enabled: with_photo,
        run: |ui, _| ui.invoke_open_editor(TOOL_CLEAN),
        help: Help::Text(CLEAN_HELP),
        ..Entry::new(Command::Clean, "Clean metadata…")
    },
    #[cfg(feature = "medical")]
    Entry {
        needs: Needs::CHOOSER,
        enabled: with_photo,
        run: |ui, _| ui.global::<WithoutPatient>().invoke_open(false),
        help: Help::Text(
            "Tools, Copy without patient data… makes a copy of a DICOM file, or of the files \
             marked, that does not say whose it is. The window lists what goes: the patient's \
             name, number, birthday and address, the dates and times, the hospital, the doctors, \
             the devices, remarks and everything a maker added in a way of its own; what the \
             picture needs stays, as its size, depth, distances and contrast. What you type \
             stands in the place of the name, and the numbers that tie a study's files together \
             are changed alike in all the copies made at once, so that they still belong \
             together. Names written in the picture itself are not found by themselves: drag \
             over them to paint them black, and click a box to take it away; around an \
             ultrasound's own picture, where names mostly are, boxes stand already. DICOM keeps \
             the values of the pixels, which needs a file whose pictures are not compressed \
             where a box is painted; PNG and JPEG keep the picture as it shows, and a file of \
             more than one frame, or a series, also becomes a moving GIF or, where FFmpeg is \
             installed, an MP4 film. Save as… then asks where the copy goes; several go into a \
             folder, numbered, as their own names may tell the patient's. Look at a copy before \
             you give it away: no program finds every name. The files themselves do not change.",
        ),
        ..Entry::new(Command::WithoutPatient, "Copy without patient data…")
    },
    Entry {
        enabled: with_photo,
        run: |ui, _| ui.invoke_show_structure(),
        help: Help::Text(
            "Tools, File structure… lists the parts of the photo's file in order, such as the \
             JPEG segments, with their offsets and sizes; the text copies with one click.",
        ),
        ..Entry::new(Command::FileStructure, "File structure…")
    },
    Entry {
        keys: &[plain(Key::Letter('p'))],
        enabled: viewer_photo,
        checked: |s| s.pixel_info,
        run: |ui, s| {
            let info = ui.global::<PixelInfo>();
            info.set_on(!s.pixel_info);
            info.set_text("".into());
            // One tool at a time takes the pointer over the photo.
            if !s.pixel_info && s.measure {
                ui.global::<Measure>().invoke_close();
            }
            // The eyedropper works on the large photo.
            if !s.pixel_info && s.state.view != 3 {
                ui.set_browser_view(3);
            }
        },
        help: Help::Text(
            "Tools, Pixel info (P) turns the pointer into an eyedropper over the large photo and \
             in full screen: it shows the colour under it as HEX, RGB and HSL with its position \
             in the photo's pixels. A click copies the HEX code and keeps the colour in a row \
             below, where a click copies it again; the last seven stay, and Save… writes them \
             to a text file. On a photo larger than 40 megapixels the colour is read from the \
             reduced preview.",
        ),
        ..Entry::new(Command::PixelInfo, "Pixel info")
    },
    #[cfg(feature = "medical")]
    Entry {
        keys: &[plain(Key::Letter('m'))],
        enabled: viewer_photo,
        checked: |s| s.measure,
        run: |ui, s| {
            let measure = ui.global::<Measure>();
            measure.set_on(!s.measure);
            measure.invoke_switched();
            // It measures on the large photo.
            if !s.measure && s.state.view != 3 {
                ui.set_browser_view(3);
            }
        },
        help: Help::Text(
            "Tools, Measure and mark (M) measures on the large photo and in full screen: a \
             length, an angle, the angle between two lines (Cobb), an ellipse and an outline; \
             an arrow shows something and a note says it. Drag a line \
             or click its ends; Shift keeps it straight; drag a line or a round point to move \
             it, and Delete removes the one chosen. Lengths and areas are in mm, cm or inches \
             where the file says how large a pixel is, as DICOM scans, ultrasound and medical \
             volumes do, and the line over the photo says where that scale comes from: a plain \
             X-ray is measured at the detector, so what lay away from it is smaller than it \
             reads. Any other photo is measured in pixels until Set scale… is told how long \
             the chosen line is, such as a coin's 23 mm. An area gives its size and the \
             average, spread, smallest and largest of its pixels, in Hounsfield units for a \
             CT. The pencil writes beside any of them. They are kept on this computer, apart \
             from the file, and come back with the picture even after it was renamed, moved or \
             copied: it is known by what it holds. A button over the photo says that it has \
             marks, and on which frames. Copy gives them as text, and Save as… draws them on a \
             new picture. Medley is a viewer, \
             not a medical device: do not use its measurements for diagnosis.",
        ),
        ..Entry::new(Command::Measure, "Measure and mark")
    },
    #[cfg(feature = "faces")]
    Entry {
        enabled: viewer_photo,
        run: |ui, _| ui.invoke_face_act(Command::FindFace),
        help: Help::Text(
            "A photo's or a video's menu, Find photos with this face shows the listed photos in \
             which the largest face of the photo, or of the video's frame shown, appears, found \
             on this computer by the face models; Show all photos returns to the whole list.",
        ),
        ..Entry::new(Command::FindFace, "Find photos with this face")
    },
    #[cfg(feature = "faces")]
    Entry {
        run: |ui, _| ui.invoke_show_face_models(),
        help: Help::Text(
            "Tools, Face models… shows the two files the face features use, YuNet (MIT) and \
             SFace (Apache-2.0) from the OpenCV Zoo, and fetches them on a click, checking each \
             file before it is kept in ~/.local/share/medley/models. Nothing about the faces \
             leaves the computer.",
        ),
        ..Entry::new(Command::FaceModels, "Face models…")
    },
    #[cfg(feature = "ocr")]
    Entry {
        enabled: viewer_photo,
        run: |ui, _| {
            ui.invoke_show_text_recognition();
            ui.global::<super::TextRecognition>().invoke_read();
        },
        help: Help::Text(
            "Tools, Recognize text… reads the text of the selected photo on this computer, in \
             English, German, French, Italian, Spanish, Chinese and Russian, with PaddleOCR's \
             models (Apache-2.0), which it fetches on a click the first time and checks before \
             keeping them in ~/.local/share/medley/models. Nothing of the photo leaves the \
             computer. Copy all puts the text on the clipboard, and Save as text… writes it to a \
             new file. Where this Medley translates, Translate… hands the text to Translate, and \
             On the photo… hands it line by line: once translated there, Lay on the photo opens \
             the photo in the editor with each line's translation written over the line, in its \
             place and height: Undo takes it back, Save puts it in the photo and Save a copy… \
             in a new file where you choose. For a PDF the row \
             reads Make searchable PDF…: each page that shows no text yet is drawn at about 300 \
             dots an inch and read, and a copy is made with the lines laid on the pages as text \
             that is not drawn, so the pages look as before while a reader finds, chooses and \
             copies the text; every byte of the book stays. The copy opens in the reader to \
             look at, not saved yet: Save puts it in the place of the PDF (which goes to the \
             trash), Save as… where you choose, Discard drops it. An encrypted, damaged or \
             certified PDF is refused.",
        ),
        ..Entry::new(Command::RecognizeText, "Recognize text…")
    },
    #[cfg(feature = "translate")]
    Entry {
        run: |ui, _| {
            // Files put in place by hand since are found too.
            ui.global::<super::Translation>().invoke_languages_changed();
            ui.invoke_show_translation();
        },
        help: Help::Text(
            "Tools, Translate… translates text on this computer between English, German, French, \
             Italian, Spanish, Russian and Chinese with Firefox's translation models (MPL-2.0); \
             two languages other than English go through English. The first time, Download \
             fetches a direction's model, 37 to 70 MB, from Mozilla's servers (two for a pair \
             through English) and checks it before keeping it in \
             ~/.local/share/medley/models/translate; those servers serve Firefox and may move. \
             Translate keeps the text on the computer. Where Medley may go online, Translate \
             online sends it instead, on a click, to the service chosen in Tools → Settings…, \
             whose terms show there first: DeepL, Google Cloud Translation or Microsoft \
             Translator with your own key, kept in the system keyring through secret-tool, or a \
             LibreTranslate server at the address you give. Recognize text's Translate… hands \
             its text over.",
        ),
        ..Entry::new(Command::Translate, "Translate…")
    },
    #[cfg(feature = "ai-chat")]
    Entry {
        run: |ui, _| ui.invoke_show_assistant(),
        help: Help::Text(
            "Tools, Assistant… is a conversation with Claude, by Anthropic, with your own key \
             from the Anthropic Console, which Tools → Settings… keeps in the system keyring \
             (Medley holds no key of its own) beside the model asked, claude-opus-5-5 unless \
             you name another. A message goes online only on Send, with the conversation so far \
             and the paths of the folder shown and the file chosen; Claude may read through \
             Medley's tools the files of a folder (names, dates, sizes, places, tags), a file's \
             facts and the albums, and what they read goes to Anthropic too; photos themselves \
             are never sent. It may propose adding files to an album, which waits for your \
             Allow. Stop ends a message under way, as StegoCode opening does; New conversation \
             starts afresh.",
        ),
        ..Entry::new(Command::Assistant, "Assistant…")
    },
    Entry {
        needs: Needs {
            hex: true,
            ..Needs::NOTHING
        },
        enabled: with_photo,
        run: |ui, _| ui.global::<System>().invoke_act(Command::OpenHex),
        help: Help::Text(
            "Tools, Open in hex editor shows the photo's file byte by byte in GHex, Okteta, \
             Bless or wxHexEditor, whichever is installed; the row shows only when one is. The \
             editor opens the photo itself; Medley writes nothing. \
             There, Save replaces the photo with the changed bytes and Save As writes them to \
             another file, which keeps the photo as it was. Open the folder again to see a \
             saved change in Medley.",
        ),
        ..Entry::new(Command::OpenHex, "Open in hex editor")
    },
    Entry {
        needs: Needs::CHOOSER,
        enabled: some_photos,
        run: |ui, _| ui.global::<Batch>().invoke_open(4),
        help: Help::Text(
            "Tools, Batch actions, Convert…, Resize…, Rotate…, Add watermark… and Combine steps… \
             (Ctrl+B) open one page: the selected photos, else every listed one, go through the \
             steps on its left in their order, and the photo shows before and after them. \
             Convert… starts with another format, Resize…, Rotate… and Add watermark… with their \
             step, and Combine steps… with the steps of the last time. Add step offers sizes, \
             turns, an angle, flips, a shape with the photo cut or room added round it, a frame, \
             even borders cut off, the background removed, light, levels, curves, filters, \
             effects, sharpening, a colour replaced, a text or watermark, clear parts filled and \
             the DPI. Untick a step to pass it by, and move it with the arrows. Skip it leaves a \
             photo out, and Steps of its own gives it others than the rest. The last row, Files, \
             sets the format, how small a file must be, the name, such as {date}_{n}, and what \
             is kept of the metadata. Save to a folder… writes new files and never writes over \
             one; Save puts JPEG and PNG photos in the place of their files, which go to the \
             trash. The steps can be kept as a preset, in \
             ~/.config/medley/batch-presets.txt.",
        ),
        ..Entry::new(Command::ConvertAll, "Convert…")
    },
    Entry {
        needs: Needs::CHOOSER,
        enabled: some_photos,
        run: |ui, _| ui.global::<Batch>().invoke_open(1),
        help: Help::With(Command::ConvertAll),
        ..Entry::new(Command::BatchResize, "Resize…")
    },
    Entry {
        needs: Needs::CHOOSER,
        enabled: some_photos,
        run: |ui, _| ui.global::<Batch>().invoke_open(2),
        help: Help::With(Command::ConvertAll),
        ..Entry::new(Command::BatchRotate, "Rotate…")
    },
    Entry {
        enabled: |s| s.viewer() && s.photo(),
        run: |ui, _| ui.global::<System>().invoke_act(Command::BatchTurnVideos),
        help: Help::Text(
            "Tools, Batch actions, Rotate videos… turns the selected videos, else every listed \
             one, left, right or by 180°: at once where Medley shows them, and into the files \
             too when that is ticked. An MP4 or MOV changes in place, which turning it back \
             undoes; an MKV or WebM is written again, and the file as it was goes to the trash. \
             Select the videos of one orientation by View, Group by, Orientation.",
        ),
        ..Entry::new(Command::BatchTurnVideos, "Rotate videos…")
    },
    Entry {
        needs: Needs::CHOOSER,
        enabled: |s| {
            // One photo chosen alone is only the one looked at: every listed photo is joined.
            let photos = if s.state.marked >= 2 {
                s.state.marked
            } else {
                s.state.photos
            };
            s.viewer() && (2..=64).contains(&photos)
        },
        run: |ui, _| ui.invoke_show_join(),
        help: Help::Text(
            "Tools or a photo's menu, Join images… lays two to 64 photos, the selected ones \
             when two or more are, else every listed one, in the order they show, on one new image: in a row, each \
             brought to the lowest photo's height; in a column, to the narrowest photo's width; \
             or in a grid of cells the size of the smallest photo. A gap of up to 400 pixels \
             goes round and between them, on a colour you type or, for PNG, clear. No photo is \
             enlarged, and a sheet over 32 megapixels is made smaller as a whole. Open canvas \
             shows them laid out so on a sheet: drag a photo to move it and its corner to resize \
             it; put it to the back, down, up or to the front; turn it, flip it, make it \
             see-through, crop each of its edges as it shows, or take it off the sheet \
             (Delete). Change the sheet's size and colour, make it clear for a PNG, or fit the \
             sheet to the photos; what lies off the sheet shows dimmed. Save puts the sheet \
             together at full size and writes a new file where you choose; the photos stay as \
             they are. Back or Esc leaves the canvas, and what was not saved goes.",
        ),
        ..Entry::new(Command::JoinImages, "Join images…")
    },
    Entry {
        needs: Needs::CHOOSER,
        enabled: |s| {
            let photos = if s.state.marked > 0 {
                s.state.marked
            } else {
                s.state.photos
            };
            s.viewer() && (2..=24).contains(&photos)
        },
        run: |ui, _| ui.global::<System>().invoke_act(Command::Panorama),
        help: Help::Text(
            "Tools, Create panorama… joins 2 to 24 photos taken one after another along a row, \
             the selected ones, else every listed one, in the order they show from left to \
             right, into one wide picture, which shows before it is saved: Save as… writes it \
             where you choose, as JPEG or PNG, and Discard drops it. Each photo should overlap the \
             next by a sixth or more, better a third. Medley finds how far each photo lies right \
             of and above or below the one before, even when one shot is a little brighter, \
             places each seam in the middle of the overlap and fades it over a narrow band, and \
             keeps the strip all photos share, made smaller where needed to stay within 32 \
             megapixels. It only shifts the photos: shots turned or tilted between them, or \
             taken close up with a wide lens, may not line up, and the message names the pairs \
             that matched poorly.",
        ),
        ..Entry::new(Command::Panorama, "Create panorama…")
    },
    Entry {
        needs: Needs {
            associations: true,
            ..Needs::NOTHING
        },
        run: |ui, _| ui.invoke_show_associations(),
        help: Help::Text(
            "Tools, File associations… shows which program opens each kind of file Medley \
             opens, JPEG, PNG, WebP, TIFF, GIF, BMP, ICO, TGA, SVG, PSD, HEIF, AVIF, DICOM, \
             fonts, camera raw files, books and music, for this account; SVG, PSD, DICOM, fonts, \
             camera raw \
             files, books and music start unticked, so the program that edits, reads, shows, \
             develops or plays them keeps them unless you tick them. It shows once by itself at \
             a first start. On Windows, which lets no program make itself the default, Make \
             Medley the default adds Medley among the programs for the kinds ticked and opens \
             Settings → Default apps on Medley's page, where you choose. On Linux, tick the \
             types Medley should open and Make \
             Medley the default: Medley writes its own entry among the account's programs, \
             hidden from the menus and starting this copy of Medley, sets itself through the \
             desktop, and keeps the programs it replaces. With nothing ticked it only writes \
             its entry again, for a copy of Medley that moved. Put back earlier programs \
             restores them for the types Medley still opens; a type that had no program before \
             stays Medley's, and the entry stays for Open with. At start Medley puts its icon \
             among the account's icons and, when it has no entry yet, writes one for this copy, \
             so the dock shows Medley's icon; which program opens a type changes only when you \
             click, and only for this account.",
        ),
        ..Entry::new(Command::FileAssociations, "File associations…")
    },
    Entry {
        needs: Needs::CHOOSER,
        enabled: some_photos,
        run: |ui, _| ui.global::<Batch>().invoke_open(3),
        help: Help::With(Command::ConvertAll),
        ..Entry::new(Command::BatchWatermark, "Add watermark…")
    },
    Entry {
        needs: Needs::CHOOSER,
        enabled: some_photos,
        run: |ui, _| ui.invoke_show_batch_clean(),
        help: Help::Text(
            "Tools, Batch actions, Clean metadata… writes the selected photos, else every listed \
             one, into a folder you choose without the groups of metadata you tick, as Clean \
             metadata does for one photo: the image data byte for byte, JPEG and PNG only. The \
             originals never change.",
        ),
        ..Entry::new(Command::BatchClean, "Clean metadata…")
    },
    #[cfg(feature = "medical")]
    Entry {
        needs: Needs::CHOOSER,
        enabled: some_photos,
        run: |ui, _| ui.global::<WithoutPatient>().invoke_open(true),
        help: Help::Text(
            "Tools, Batch actions, Without patient data… does the same for the DICOM files \
             marked, else for every one listed: the same boxes over each, and one folder for \
             the copies.",
        ),
        ..Entry::new(Command::BatchWithoutPatient, "Without patient data…")
    },
    Entry {
        keys: &[ctrl(Key::Letter('b'))],
        needs: Needs::CHOOSER,
        enabled: some_photos,
        run: |ui, _| ui.global::<Batch>().invoke_open(0),
        help: Help::With(Command::ConvertAll),
        ..Entry::new(Command::Batch, "Combine steps…")
    },
    Entry {
        enabled: some_photos,
        run: |ui, _| ui.invoke_show_rename_all(),
        help: Help::Text(
            "Tools, Batch actions, Rename… renames the selected photos, else every listed one, by a \
             pattern with {name}, {n}, {date} and {folder}, after a preview of every new name; no \
             file is ever replaced.",
        ),
        ..Entry::new(Command::RenameAll, "Rename…")
    },
    Entry {
        help: Help::Text(
            "Tools, Batch actions applies one action to the selected photos, else to every listed \
             one: converting them or renaming them by a pattern, each after a preview. For one \
             photo, Rename… in Edit or the photo's menu renames it alone.",
        ),
        ..Entry::submenu(Command::BatchActions, "Batch actions")
    },
    Entry {
        enabled: |s| s.viewer() && s.state.photos > 1,
        run: |ui, _| ui.invoke_find_duplicates(),
        help: Help::Text(
            "Tools, Duplicates, Find exact duplicates shows the listed photos whose files are \
             identical, in sets. Move extra copies to trash… then keeps the copy with the shortest \
             name of each set and moves the others to the system trash, after a confirmation.",
        ),
        ..Entry::new(Command::Duplicates, "Find exact duplicates")
    },
    Entry {
        needs: Needs {
            trash: true,
            ..Needs::NOTHING
        },
        enabled: |s| s.viewer() && s.state.extra_copies > 0,
        run: |ui, _| ui.invoke_show_trash(),
        help: Help::With(Command::Duplicates),
        ..Entry::new(Command::TrashCopies, "Move extra copies to trash…")
    },
    Entry {
        help: Help::With(Command::Duplicates),
        ..Entry::submenu(Command::DuplicateTools, "Duplicates")
    },
    Entry {
        keys: &[ctrl(Key::Symbol(','))],
        run: |ui, _| {
            // Another window may have changed the switches that all windows share.
            ui.invoke_shared_settings();
            ui.invoke_show_settings();
        },
        help: Help::Text(SETTINGS_HELP),
        ..Entry::new(Command::Settings, "Settings…")
    },
];
