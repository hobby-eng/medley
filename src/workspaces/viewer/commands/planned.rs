//! Planned commands, each with its item in docs/DECISIONS.md. Their rows show greyed out where
//! `layout` puts them, so the menus already have their final shape; a command moves to its
//! group's file, ready and with its manual text, in the commit that builds it.
// Only the planned rows of features left out of the build have keys.
#[cfg(any(not(feature = "faces"), not(feature = "music"), not(feature = "books")))]
use super::keys::{Key, alt};
use super::{Command, Entry, Help, Kind, Status};

/// A planned command and the DECISIONS item that describes it.
macro_rules! planned {
    ($command:ident, $title:literal, $item:literal) => {
        planned!($command, $title, $item, &[])
    };
    ($command:ident, $title:literal, $item:literal, $keys:expr) => {
        Entry {
            keys: $keys,
            status: Status::Planned($item),
            help: Help::Missing,
            ..Entry::new(Command::$command, $title)
        }
    };
}

/// A planned row that opens a submenu of planned rows.
macro_rules! planned_menu {
    ($command:ident, $title:literal, $item:literal) => {
        Entry {
            kind: Kind::Submenu,
            ..planned!($command, $title, $item)
        }
    };
}

pub(super) const ENTRIES: &[Entry] = &[
    // File.
    planned_menu!(UploadTo, "Upload to", 137),
    planned!(UploadPinterest, "Pinterest…", 137),
    planned!(UploadDeviantart, "DeviantArt…", 137),
    planned!(UploadFlickr, "Flickr…", 137),
    // Edit.
    // View.
    // Browse.
    #[cfg(not(feature = "faces"))]
    planned!(BrowsePeople, "People", 31, &[alt(Key::Symbol('7'))]),
    #[cfg(not(feature = "music"))]
    planned!(BrowseMusic, "Music", 95, &[alt(Key::Symbol('8'))]),
    #[cfg(not(feature = "books"))]
    planned!(BrowseBooks, "Books", 143, &[alt(Key::Symbol('9'))]),
    #[cfg(not(feature = "books"))]
    planned!(CompressPdf, "Compress PDF…", 143),
    #[cfg(not(feature = "books"))]
    planned!(PdfPages, "Save pages as pictures…", 143),
    // Image.
    #[cfg(not(feature = "faces"))]
    planned!(RotateAuto, "Auto by content", 23),
    // Tools.
    #[cfg(not(feature = "ocr"))]
    planned!(RecognizeText, "Recognize text…", 134),
    #[cfg(not(feature = "subject"))]
    planned!(RemoveBackground, "Remove background", 106),
    #[cfg(not(feature = "translate"))]
    planned!(Translate, "Translate…", 144),
    #[cfg(not(feature = "medical"))]
    planned!(Measure, "Measure and mark", 117),
    #[cfg(not(feature = "medical"))]
    planned_menu!(ScanContrast, "Scan contrast", 117),
    #[cfg(not(feature = "medical"))]
    planned!(ContrastFile, "As the file says", 117),
    #[cfg(not(feature = "medical"))]
    planned!(ContrastWhole, "Whole range", 117),
    #[cfg(not(feature = "medical"))]
    planned!(ContrastBone, "Bone", 117),
    #[cfg(not(feature = "medical"))]
    planned!(ContrastLung, "Lung", 117),
    #[cfg(not(feature = "medical"))]
    planned!(ContrastBrain, "Brain", 117),
    #[cfg(not(feature = "medical"))]
    planned!(ContrastSoft, "Soft tissue", 117),
    #[cfg(not(feature = "medical"))]
    planned!(ContrastDrag, "Turn by dragging", 117),
    #[cfg(not(feature = "medical"))]
    planned!(ThreePlanes, "Three planes", 117),
    #[cfg(not(feature = "medical"))]
    planned!(WithoutPatient, "Copy without patient data…", 117),
    #[cfg(not(feature = "medical"))]
    planned!(BatchWithoutPatient, "Without patient data…", 117),
    #[cfg(not(feature = "medical"))]
    planned!(ImportDisc, "Import from hospital disc…", 117),
    #[cfg(not(feature = "ai-chat"))]
    planned!(Assistant, "Assistant…", 113),
    planned!(Plugins, "Plugins…", 108),
    // Help.
    planned!(CheckUpdates, "Check for updates…", 101),
    // A photo's menu.
    #[cfg(not(feature = "faces"))]
    planned!(FindFace, "Find photos with this face", 23),
    #[cfg(not(feature = "faces"))]
    planned!(FaceModels, "Face models…", 70),
    #[cfg(not(feature = "medical"))]
    planned!(SortPatient, "Patient", 116),
    #[cfg(not(feature = "medical"))]
    planned!(SortSeries, "Study and series", 116),
    #[cfg(not(feature = "medical"))]
    planned!(SortModality, "Scan type", 116),
    #[cfg(not(feature = "medical"))]
    planned!(SortBodyPart, "Body part", 116),
    #[cfg(not(feature = "medical"))]
    planned!(ThenPatient, "Patient", 116),
    #[cfg(not(feature = "medical"))]
    planned!(ThenSeries, "Study and series", 116),
    #[cfg(not(feature = "medical"))]
    planned!(ThenModality, "Scan type", 116),
    #[cfg(not(feature = "medical"))]
    planned!(ThenBodyPart, "Body part", 116),
    #[cfg(not(feature = "medical"))]
    planned!(GroupPatient, "Patient", 116),
    #[cfg(not(feature = "medical"))]
    planned!(GroupStudy, "Study", 116),
    #[cfg(not(feature = "medical"))]
    planned!(GroupSeries, "Series", 116),
    #[cfg(not(feature = "medical"))]
    planned!(GroupModality, "Scan type", 116),
    #[cfg(not(feature = "medical"))]
    planned!(GroupBodyPart, "Body part", 116),
    #[cfg(not(feature = "medical"))]
    planned!(AlbumsByPatient, "Albums by patient", 116),
];
