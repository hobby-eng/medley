//! Planned commands, each with its item in docs/DECISIONS.md. Their rows show greyed out where
//! `layout` puts them, so the menus already have their final shape; a command moves to its
//! group's file, ready and with its manual text, in the commit that builds it.
use super::keys::{Key, alt, ctrl, plain};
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
    planned_menu!(Recent, "Recent", 124),
    planned!(ClearRecent, "Clear list", 124),
    planned!(ImportScanner, "Import from scanner…", 125),
    planned_menu!(UploadTo, "Upload to", 137),
    planned!(UploadPinterest, "Pinterest…", 137),
    planned!(UploadDeviantart, "DeviantArt…", 137),
    planned!(UploadFlickr, "Flickr…", 137),
    planned!(Print, "Print…", 63, &[ctrl(Key::Letter('p'))]),
    // Edit.
    planned!(EditMetadata, "Edit metadata…", 79),
    // View.
    planned!(ShowGrid, "Show grid", 126),
    planned_menu!(GridSize, "Grid", 126),
    planned!(Grid8, "8 px", 126),
    planned!(Grid16, "16 px", 126),
    planned!(Grid32, "32 px", 126),
    planned!(Grid64, "64 px", 126),
    planned!(Grid128, "128 px", 126),
    planned!(GridCustom, "Custom…", 126),
    planned_menu!(SplitView, "Split view", 75),
    planned!(SplitHorizontal, "Horizontally", 75),
    planned!(SplitVertical, "Vertically", 75),
    planned!(Compare, "Compare", 116),
    planned!(CustomizeToolbar, "Customize toolbar…", 142),
    // Browse.
    planned!(BrowseMap, "Map", 15, &[alt(Key::Symbol('6'))]),
    planned!(BrowsePeople, "People", 31, &[alt(Key::Symbol('7'))]),
    planned!(BrowseMusic, "Music", 95, &[alt(Key::Symbol('8'))]),
    planned!(BrowseBooks, "Books", 143, &[alt(Key::Symbol('9'))]),
    // Image.
    planned!(RotateAuto, "Auto by content", 23),
    planned_menu!(Scans, "Scans", 129),
    planned!(AutoCrop, "Auto-crop borders…", 129),
    planned!(Straighten, "Straighten…", 129),
    planned!(Perspective, "Correct perspective…", 129),
    planned!(SplitScans, "Split scanned photos…", 129),
    planned!(LevelsCurves, "Levels and curves…", 84),
    planned!(Exposure, "Exposure…", 139),
    planned!(HighlightsShadows, "Highlights and shadows…", 139),
    planned!(WhiteBalance, "White balance…", 139),
    planned!(Vibrance, "Vibrance…", 139),
    planned!(Effects, "Effects…", 68),
    planned!(ReplaceColour, "Replace colour…", 131),
    planned!(SetDpi, "Set DPI…", 114),
    planned_menu!(Channels, "Channels", 114),
    planned_menu!(SwapColours, "Swap colours", 114),
    planned!(SwapRbg, "RGB to RBG", 114),
    planned!(SwapBgr, "RGB to BGR", 114),
    planned!(SwapBrg, "RGB to BRG", 114),
    planned!(SwapGrb, "RGB to GRB", 114),
    planned!(SwapGbr, "RGB to GBR", 114),
    planned_menu!(ExtractChannel, "Extract channel", 114),
    planned!(ChannelRed, "Red", 114),
    planned!(ChannelGreen, "Green", 114),
    planned!(ChannelBlue, "Blue", 114),
    planned!(ChannelAlpha, "Alpha", 114),
    planned!(RemoveAlpha, "Remove alpha channel…", 114),
    planned_menu!(Selection, "Select", 128),
    planned!(SelectRectangle, "Rectangle", 128),
    planned!(SelectEllipse, "Ellipse", 128),
    planned!(SelectLasso, "Freehand lasso", 128),
    planned!(SelectPolygon, "Polygon", 128),
    planned!(CutOut, "Cut out…", 111),
    planned_menu!(Drawing, "Draw and text", 114),
    planned!(Draw, "Draw", 114),
    planned!(AddText, "Add text…", 114),
    planned!(AddWatermark, "Add watermark…", 114),
    planned!(
        ImageInfo,
        "Image information…",
        130,
        &[plain(Key::Letter('i'))]
    ),
    // Tools.
    planned!(BatchResize, "Resize…", 138),
    planned!(BatchRotate, "Rotate…", 138),
    planned!(BatchClean, "Clean metadata…", 138),
    planned!(BatchWatermark, "Add watermark…", 138),
    planned!(Batch, "Combine steps…", 80, &[ctrl(Key::Letter('b'))]),
    planned!(OpenHex, "Open in hex editor", 66),
    planned!(PixelInfo, "Pixel info", 76, &[plain(Key::Letter('p'))]),
    planned!(ArrangeCollections, "Arrange files by collections…", 29),
    planned!(JoinImages, "Join images…", 110),
    planned!(Panorama, "Create panorama…", 127),
    planned!(RecognizeText, "Recognize text…", 134),
    planned!(Translate, "Translate…", 144),
    planned!(Plugins, "Plugins…", 108),
    planned!(FileAssociations, "File associations…", 133),
    // Help.
    planned!(Manual, "Manual", 77),
    planned!(Support, "Support…", 77),
    planned!(ReportBug, "Report a bug…", 101),
    planned!(CheckUpdates, "Check for updates…", 101),
    // A photo's menu.
    planned!(FindFace, "Find photos with this face", 23),
];
