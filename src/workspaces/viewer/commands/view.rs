//! View: how the photos show (view, sort, groups, zoom), full screen and the slideshow, the bars
//! and panels, the filters and the theme.
use super::super::Playback;
#[cfg(feature = "medical")]
use super::ScanContrast;
use super::keys::{Key, ctrl, ctrl_shift, plain};
use super::{
    Command, Entry, Frames, Help, Main, Organizer, PhotoGrid, Situation, Theme, in_viewer,
    viewer_photo,
};
use slint::ComponentHandle;

/// The sort orders as `Main.browser-sort` numbers them, and the Sort button's label reads their
/// titles from here. Deliberate copy of the numbers of `library::order::keys`: the layout check
/// compiles this registry without the library; a test of each side pins the numbers.
pub(super) const SORTS: [Command; 14] = [
    Command::SortName,
    Command::SortDate,
    Command::SortSize,
    Command::SortFormat,
    Command::SortPath,
    Command::SortModified,
    Command::SortPixels,
    Command::SortOrientation,
    Command::SortAspect,
    Command::SortKind,
    Command::SortPatient,
    Command::SortSeries,
    Command::SortModality,
    Command::SortBodyPart,
];
/// The second orders of If equal, by, numbered as `SORTS`; Nothing is -1.
const THENS: [Command; 14] = [
    Command::ThenName,
    Command::ThenDate,
    Command::ThenSize,
    Command::ThenFormat,
    Command::ThenPath,
    Command::ThenModified,
    Command::ThenPixels,
    Command::ThenOrientation,
    Command::ThenAspect,
    Command::ThenKind,
    Command::ThenPatient,
    Command::ThenSeries,
    Command::ThenModality,
    Command::ThenBodyPart,
];
/// The groupings as `Main.browser-group` numbers them. Deliberate copy of the numbers of
/// `library::order::groupings`, pinned by tests as `SORTS` is.
pub(super) const GROUPS: [Command; 20] = [
    Command::GroupNone,
    Command::GroupYear,
    Command::GroupMonth,
    Command::GroupDay,
    Command::GroupFolder,
    Command::GroupModifiedYear,
    Command::GroupModifiedMonth,
    Command::GroupModifiedDay,
    Command::GroupSize,
    Command::GroupFormat,
    Command::GroupPixels,
    Command::GroupOrientation,
    Command::GroupAspect,
    Command::GroupLetter,
    Command::GroupKind,
    Command::GroupPatient,
    Command::GroupStudy,
    Command::GroupSeries,
    Command::GroupModality,
    Command::GroupBodyPart,
];
/// The orders of the Albums list as `Organizer.album-sort` numbers them.
pub(super) const ALBUM_SORTS: [Command; 4] = [
    Command::AlbumSortName,
    Command::AlbumSortDate,
    Command::AlbumSortFolder,
    Command::AlbumSortCategory,
];

/// A command's number in one of these lists, -1 when it is not there.
const fn number(list: &[Command], command: Command) -> i32 {
    let mut i = 0;
    while i < list.len() {
        if list[i] as i32 == command as i32 {
            // The lists hold a few commands each.
            return i as i32;
        }
        i += 1;
    }
    -1
}

fn set_sort(ui: &Main, order: i32) {
    ui.set_browser_sort(order);
    ui.invoke_browser_filter();
}
fn set_then(ui: &Main, order: i32) {
    ui.set_browser_then(order);
    ui.invoke_browser_filter();
}
/// The photos are under headings that fold: a grouping, or the sets of a duplicate search.
fn grouped(s: &Situation) -> bool {
    in_viewer(s) && (s.state.group > 0 || s.state.extra_copies > 0)
}
/// Some group is folded, or could be.
fn unfoldable(s: &Situation) -> bool {
    in_viewer(s) && (grouped(s) || s.state.folded)
}
fn set_group(ui: &Main, group: i32) {
    ui.set_browser_group(group);
    ui.invoke_browser_filter();
}
fn set_album_sort(ui: &Main, order: i32) {
    let organizer = ui.global::<Organizer>();
    organizer.set_album_sort(order);
    organizer.invoke_sort_albums();
}
fn large_photo(s: &Situation) -> bool {
    viewer_photo(s) && s.large()
}
fn zoomable(s: &Situation) -> bool {
    large_photo(s) && s.state.can_zoom
}
fn not_full(s: &Situation) -> bool {
    !s.state.full
}
fn panel(s: &Situation) -> bool {
    s.viewer() && !s.state.full
}
fn albums_listed(s: &Situation) -> bool {
    s.viewer() && s.state.browse == 1
}

/// One view of `Main.browser-view`.
macro_rules! view {
    ($command:ident, $title:literal, $digit:literal, $view:literal) => {
        Entry {
            keys: &[ctrl(Key::Symbol($digit))],
            enabled: in_viewer,
            checked: |s| s.viewer() && s.state.view == $view,
            run: |ui, _| ui.set_browser_view($view),
            help: Help::With(Command::PhotosAs),
            ..Entry::new(Command::$command, $title)
        }
    };
}

/// The orders and groupings of scans are switched on in Settings.
#[cfg(feature = "medical")]
fn scans_ordered(s: &Situation) -> bool {
    s.viewer() && s.scan_fields
}

/// One order of Sort by, numbered by `SORTS`, and its row there.
macro_rules! sort {
    ($command:ident, $title:literal) => {
        sort!($command, $title, in_viewer)
    };
    ($command:ident, $title:literal, $enabled:ident) => {
        Entry {
            enabled: $enabled,
            checked: |s| s.state.sort == number(&SORTS, Command::$command),
            run: |ui, _| set_sort(ui, number(&SORTS, Command::$command)),
            help: Help::With(Command::SortBy),
            ..Entry::new(Command::$command, $title)
        }
    };
}

/// One order of If equal, by, numbered by `THENS`.
macro_rules! then {
    ($command:ident, $title:literal) => {
        then!($command, $title, in_viewer)
    };
    ($command:ident, $title:literal, $enabled:ident) => {
        Entry {
            enabled: $enabled,
            checked: |s| s.state.then == number(&THENS, Command::$command),
            run: |ui, _| set_then(ui, number(&THENS, Command::$command)),
            help: Help::With(Command::SortBy),
            ..Entry::new(Command::$command, $title)
        }
    };
}

/// One grouping of Group by, numbered by `GROUPS`.
macro_rules! group {
    ($command:ident, $title:literal) => {
        group!($command, $title, in_viewer)
    };
    ($command:ident, $title:literal, $enabled:ident) => {
        Entry {
            enabled: $enabled,
            checked: |s| s.state.group == number(&GROUPS, Command::$command),
            run: |ui, _| set_group(ui, number(&GROUPS, Command::$command)),
            help: Help::With(Command::GroupBy),
            ..Entry::new(Command::$command, $title)
        }
    };
}

/// One order of the Albums list, numbered by `ALBUM_SORTS`.
macro_rules! album_sort {
    ($command:ident, $title:literal) => {
        Entry {
            enabled: albums_listed,
            checked: |s| s.state.album_sort == number(&ALBUM_SORTS, Command::$command),
            run: |ui, _| set_album_sort(ui, number(&ALBUM_SORTS, Command::$command)),
            help: Help::With(Command::SortAlbumsBy),
            ..Entry::new(Command::$command, $title)
        }
    };
}

/// One theme, as `Theme.v` numbers it.
macro_rules! theme {
    ($command:ident, $title:literal, $v:literal) => {
        Entry {
            checked: |s| s.state.theme == $v,
            run: |ui, _| ui.global::<Theme>().set_v($v),
            help: Help::With(Command::Theme),
            ..Entry::new(Command::$command, $title)
        }
    };
}

/// A grey scan shows large, or in three planes.
#[cfg(feature = "medical")]
fn scan_shows(s: &super::Situation) -> bool {
    s.scan && (viewer_photo(s) && s.large() || s.state.workspace == 4)
}

/// One contrast of a grey scan, as `ScanContrast.chosen` numbers it.
#[cfg(feature = "medical")]
macro_rules! contrast {
    ($command:ident, $title:literal, $number:literal) => {
        Entry {
            enabled: scan_shows,
            checked: |s| s.contrast == $number,
            run: |ui, _| ui.global::<ScanContrast>().invoke_choose($number),
            help: Help::With(Command::ScanContrast),
            ..Entry::new(Command::$command, $title)
        }
    };
}

/// The grid sizes of the Grid menu, in photo pixels; Smaller and Larger halve and double.
pub(super) const GRID_SIZES: [i32; 5] = [8, 16, 32, 64, 128];

/// Shows the grid at `size` photo pixels, kept within its smallest and largest, and saves the
/// choice.
fn show_grid(ui: &Main, s: &Situation, size: i32) {
    let grid = ui.global::<PhotoGrid>();
    grid.set_size(size.clamp(grid.get_smallest(), grid.get_largest()));
    grid.set_shown(true);
    ui.invoke_preferences_changed();
    to_the_photo(ui, s);
}

/// The grid draws over the large photo: shown from a list of photos, it opens the chosen photo
/// in Preview, or says where it shows when no photo is chosen.
fn to_the_photo(ui: &Main, s: &Situation) {
    if !s.viewer() || s.large() {
        return;
    }
    if s.photo() {
        ui.set_browser_view(3);
    } else {
        ui.set_browser_status("The grid shows over a photo in Preview; choose a photo.".into());
    }
}

// The grid's keys are letters, not symbols: on a Russian layout the same keys type э, х and ъ,
// which `latin` turns back into ', [ and ].

/// One size of the Grid menu, ticked while the grid has it.
macro_rules! grid {
    ($command:ident, $title:literal, $size:literal) => {
        Entry {
            checked: |s| s.grid_size == $size,
            run: |ui, s| show_grid(ui, s, $size),
            help: Help::With(Command::GridSize),
            ..Entry::new(Command::$command, $title)
        }
    };
}

pub(super) const ENTRIES: &[Entry] = &[
    Entry {
        help: Help::Text(
            "View, Grid shows lines over the photo every so many of its own pixels, in the \
             preview, full screen and the editor, as a guide for straight lines and even spacing. \
             Show grid (Ctrl+') turns it on and off; 8 to 128 px or Custom… set the spacing, and \
             Smaller grid (Ctrl+[) and Larger grid (Ctrl+]), or Alt and the mouse wheel over the \
             photo in the preview and full screen, halve and double it; there Ctrl and the wheel, \
             or two fingers pinched on a touchpad on Wayland, zoom the photo. Each line is \
             dark and light side by side, so it shows on any photo. The grid is remembered.",
        ),
        ..Entry::submenu(Command::GridSize, "Grid")
    },
    Entry {
        keys: &[ctrl(Key::Letter('\''))],
        checked: |s| s.grid,
        run: |ui, s| {
            ui.global::<PhotoGrid>().set_shown(!s.grid);
            ui.invoke_preferences_changed();
            if !s.grid {
                to_the_photo(ui, s);
            }
        },
        help: Help::With(Command::GridSize),
        ..Entry::new(Command::ShowGrid, "Show grid")
    },
    grid!(Grid8, "8 px", 8),
    grid!(Grid16, "16 px", 16),
    grid!(Grid32, "32 px", 32),
    grid!(Grid64, "64 px", 64),
    grid!(Grid128, "128 px", 128),
    Entry {
        checked: |s| !GRID_SIZES.contains(&s.grid_size),
        run: |ui, _| ui.invoke_show_grid_size(),
        help: Help::With(Command::GridSize),
        ..Entry::new(Command::GridCustom, "Custom…")
    },
    Entry {
        keys: &[ctrl(Key::Letter('['))],
        enabled: |s| s.grid && s.grid_size > s.grid_range.0,
        run: |ui, s| show_grid(ui, s, s.grid_size / 2),
        help: Help::With(Command::GridSize),
        ..Entry::new(Command::GridSmaller, "Smaller grid")
    },
    Entry {
        keys: &[ctrl(Key::Letter(']'))],
        enabled: |s| s.grid && s.grid_size < s.grid_range.1,
        run: |ui, s| show_grid(ui, s, s.grid_size * 2),
        help: Help::With(Command::GridSize),
        ..Entry::new(Command::GridLarger, "Larger grid")
    },
    Entry {
        help: Help::Text(
            "View, Photos as shows the photos as a grid of thumbnails, a list, a table, a large \
             preview with a filmstrip, or large tiles (Ctrl+1 to Ctrl+5). In the list a \
             video chosen alone plays in its thumbnail after a second, without sound; choosing \
             another file, or several, stops it. In Preview a video plays in Medley, with its \
             sound, through FFmpeg where it is installed: Play (or Space) starts it, Pause holds \
             it, the arrows beside them (or on the keyboard) go back or on ten seconds, a click \
             on the bar goes to that place, the speed button steps through 1×, 1.5×, 2× and \
             0.5×, the speaker mutes and the bar beside it sets how loud, the camera holds the \
             video and shows its frame, whole, as a picture to save where you choose, as PNG or \
             JPEG, and Stop ends the video; it stops when another photo is chosen, the view \
             changes or StegoCode opens. Find photos with this face on a video looks for the \
             face in the frame where it stands.",
        ),
        ..Entry::submenu(Command::PhotosAs, "Photos as")
    },
    Entry {
        enabled: super::video,
        run: |ui, _| ui.global::<Playback>().invoke_snapshot(),
        help: Help::Text(
            "A video's menu, Save frame as picture… shows the video's frame, where it plays or \
             stands, whole, as a picture to look at: Save as… writes it where you choose, as PNG \
             or JPEG, Discard drops it. The camera under a video in Preview does the same.",
        ),
        ..Entry::new(Command::VideoFrame, "Save frame as picture…")
    },
    view!(ViewGrid, "Grid", '1', 2),
    view!(ViewList, "List", '2', 0),
    view!(ViewTable, "Table", '3', 1),
    Entry {
        keys: &[ctrl(Key::Symbol('4'))],
        enabled: in_viewer,
        checked: |s| s.viewer() && s.state.view == 3,
        run: |ui, _| ui.set_browser_view(3),
        help: Help::With(Command::PhotosAs),
        ..Entry::new(Command::ViewPreview, "Preview")
    },
    view!(ViewLarge, "Large", '5', 4),
    Entry {
        help: Help::Text(
            "View, Sort by orders the photos by one property, from the lowest value or from the \
             highest (Ascending, Descending); a click on the sorted column of the table turns the \
             direction round. If equal, by orders photos that are equal in the first property by a \
             second one, again in either direction; photos still equal follow their names.",
        ),
        ..Entry::submenu(Command::SortBy, "Sort by")
    },
    sort!(SortName, "Name"),
    sort!(SortDate, "Date taken"),
    sort!(SortModified, "Date modified"),
    sort!(SortSize, "File size"),
    sort!(SortFormat, "File type"),
    sort!(SortPath, "Path"),
    sort!(SortKind, "Kind"),
    sort!(SortPixels, "Resolution"),
    sort!(SortOrientation, "Orientation"),
    sort!(SortAspect, "Aspect ratio"),
    #[cfg(feature = "medical")]
    sort!(SortPatient, "Patient", scans_ordered),
    #[cfg(feature = "medical")]
    sort!(SortSeries, "Study and series", scans_ordered),
    #[cfg(feature = "medical")]
    sort!(SortModality, "Scan type", scans_ordered),
    #[cfg(feature = "medical")]
    sort!(SortBodyPart, "Body part", scans_ordered),
    Entry {
        enabled: in_viewer,
        checked: |s| !s.state.descending,
        run: |ui, _| {
            ui.set_browser_descending(false);
            ui.invoke_browser_filter();
        },
        help: Help::With(Command::SortBy),
        ..Entry::new(Command::SortAscending, "Ascending")
    },
    Entry {
        enabled: in_viewer,
        checked: |s| s.state.descending,
        run: |ui, _| {
            ui.set_browser_descending(true);
            ui.invoke_browser_filter();
        },
        help: Help::With(Command::SortBy),
        ..Entry::new(Command::SortDescending, "Descending")
    },
    Entry {
        help: Help::With(Command::SortBy),
        ..Entry::submenu(Command::ThenBy, "If equal, by")
    },
    Entry {
        enabled: in_viewer,
        checked: |s| s.state.then == -1,
        run: |ui, _| set_then(ui, -1),
        help: Help::With(Command::SortBy),
        ..Entry::new(Command::ThenNone, "Nothing")
    },
    then!(ThenName, "Name"),
    then!(ThenDate, "Date taken"),
    then!(ThenModified, "Date modified"),
    then!(ThenSize, "File size"),
    then!(ThenFormat, "File type"),
    then!(ThenPath, "Path"),
    then!(ThenKind, "Kind"),
    then!(ThenPixels, "Resolution"),
    then!(ThenOrientation, "Orientation"),
    then!(ThenAspect, "Aspect ratio"),
    #[cfg(feature = "medical")]
    then!(ThenPatient, "Patient", scans_ordered),
    #[cfg(feature = "medical")]
    then!(ThenSeries, "Study and series", scans_ordered),
    #[cfg(feature = "medical")]
    then!(ThenModality, "Scan type", scans_ordered),
    #[cfg(feature = "medical")]
    then!(ThenBodyPart, "Body part", scans_ordered),
    Entry {
        enabled: |s| s.viewer() && s.state.then >= 0,
        checked: |s| s.state.then >= 0 && !s.state.then_descending,
        run: |ui, _| {
            ui.set_browser_then_descending(false);
            ui.invoke_browser_filter();
        },
        help: Help::With(Command::SortBy),
        ..Entry::new(Command::ThenAscending, "Ascending")
    },
    Entry {
        enabled: |s| s.viewer() && s.state.then >= 0,
        checked: |s| s.state.then >= 0 && s.state.then_descending,
        run: |ui, _| {
            ui.set_browser_then_descending(true);
            ui.invoke_browser_filter();
        },
        help: Help::With(Command::SortBy),
        ..Entry::new(Command::ThenDescending, "Descending")
    },
    Entry {
        help: Help::Text(
            "View, Group by puts the photos under headings: by the year, month or day they were \
             taken (else the day the file last changed), or the file last changed; by folder, \
             format, kind (photos, books, music, video) or the name's first letter; by file \
             size, pixel size, orientation or aspect ratio, in bands. Photos without a date, or \
             whose size is not known yet, come last. Sorting by a date from the newest puts the \
             newest years, months and days first. A click on a heading folds its photos away \
             under it, and another unfolds them; Collapse all and Expand all do it for every \
             group. Folded groups stay folded while the folder is open; as a filter does, a \
             folded group leaves its photos out of the list, the count and the marks.",
        ),
        ..Entry::submenu(Command::GroupBy, "Group by")
    },
    group!(GroupNone, "None"),
    Entry {
        help: Help::With(Command::GroupBy),
        ..Entry::submenu(Command::GroupTaken, "Date taken")
    },
    Entry {
        help: Help::With(Command::GroupBy),
        ..Entry::submenu(Command::GroupModified, "Date modified")
    },
    group!(GroupYear, "Year"),
    group!(GroupMonth, "Month"),
    group!(GroupDay, "Day"),
    group!(GroupFolder, "Path"),
    group!(GroupModifiedYear, "Year modified"),
    group!(GroupModifiedMonth, "Month modified"),
    group!(GroupModifiedDay, "Day modified"),
    group!(GroupSize, "File size"),
    group!(GroupFormat, "File type"),
    group!(GroupPixels, "Resolution"),
    group!(GroupOrientation, "Orientation"),
    group!(GroupAspect, "Aspect ratio"),
    group!(GroupLetter, "Name"),
    group!(GroupKind, "Kind"),
    #[cfg(feature = "medical")]
    group!(GroupPatient, "Patient", scans_ordered),
    #[cfg(feature = "medical")]
    group!(GroupStudy, "Study", scans_ordered),
    #[cfg(feature = "medical")]
    group!(GroupSeries, "Series", scans_ordered),
    #[cfg(feature = "medical")]
    group!(GroupModality, "Scan type", scans_ordered),
    #[cfg(feature = "medical")]
    group!(GroupBodyPart, "Body part", scans_ordered),
    Entry {
        enabled: grouped,
        run: |ui, _| ui.invoke_browser_fold(-1),
        help: Help::With(Command::GroupBy),
        ..Entry::new(Command::GroupsCollapse, "Collapse all")
    },
    Entry {
        enabled: unfoldable,
        run: |ui, _| ui.invoke_browser_fold(-2),
        help: Help::With(Command::GroupBy),
        ..Entry::new(Command::GroupsExpand, "Expand all")
    },
    Entry {
        help: Help::Text(
            "Albums sort by name, by the date they were made, by the folder that holds most of \
             their photos or by category, from the Albums list or View, Sort albums by.",
        ),
        ..Entry::submenu(Command::SortAlbumsBy, "Sort albums by")
    },
    album_sort!(AlbumSortName, "Name"),
    album_sort!(AlbumSortDate, "Date made"),
    album_sort!(AlbumSortFolder, "Folder"),
    album_sort!(AlbumSortCategory, "Category"),
    Entry {
        help: Help::Text(
            "View, Zoom fits the large photo to the window (F), shows it at its actual size (1), \
             or zooms in and out in steps (Ctrl+= and Ctrl+−).",
        ),
        ..Entry::submenu(Command::Zoom, "Zoom")
    },
    Entry {
        keys: &[plain(Key::Letter('f')), ctrl(Key::Symbol('0'))],
        enabled: large_photo,
        checked: |s| s.state.zoom == 0.0,
        run: |ui, _| ui.set_photo_zoom(0.0),
        help: Help::With(Command::Zoom),
        ..Entry::new(Command::ZoomFit, "Fit to window")
    },
    Entry {
        keys: &[plain(Key::Symbol('1'))],
        enabled: zoomable,
        checked: |s| s.state.zoom == 1.0,
        run: |ui, _| ui.set_photo_zoom(1.0),
        help: Help::With(Command::Zoom),
        ..Entry::new(Command::ZoomActual, "Actual size")
    },
    Entry {
        keys: &[ctrl(Key::Symbol('=')), ctrl(Key::Symbol('+'))],
        enabled: zoomable,
        run: |ui, _| ui.invoke_zoom_step(true),
        help: Help::With(Command::Zoom),
        ..Entry::new(Command::ZoomIn, "Zoom in")
    },
    Entry {
        keys: &[ctrl(Key::Symbol('-'))],
        enabled: zoomable,
        run: |ui, _| ui.invoke_zoom_step(false),
        help: Help::With(Command::Zoom),
        ..Entry::new(Command::ZoomOut, "Zoom out")
    },
    Entry {
        keys: &[plain(Key::F(11))],
        enabled: viewer_photo,
        run: |ui, _| ui.invoke_toggle_photo_full(),
        help: Help::Text(
            "View, Full screen (F11) shows the photo alone on the whole screen; Esc leaves it. \
             There and in Preview a photo shows at the quality it needs: the one before stays, \
             dimmed, until the next is ready, never a blurred thumbnail first, and the photo \
             after it in the direction of travel is read ahead, so it shows at once.",
        ),
        ..Entry::new(Command::FullScreen, "Full screen")
    },
    Entry {
        keys: &[plain(Key::F(5))],
        enabled: |s| s.viewer() && s.state.photos > 0,
        run: |ui, _| ui.invoke_toggle_slideshow(),
        help: Help::Text(
            "View, Slideshow (F5) shows the photos one after another on the whole screen, with \
             Previous, Pause and Next; Space pauses, the arrows move, Esc ends it. Settings sets \
             the seconds between photos, the order (the list's from the photo shown, or random), \
             each photo once a round, whether a round starts again or stops at its end, and \
             whether the bar names the file; Play after the end starts a new round.",
        ),
        ..Entry::new(Command::Slideshow, "Slideshow")
    },
    Entry {
        // Up to four marked photos open it, or the one chosen, which waits for another; in
        // Compare the row is ticked and goes back.
        enabled: |s| {
            s.state.workspace == 2
                || (s.viewer()
                    && ((1..=4).contains(&s.state.marked) || (s.state.marked == 0 && s.photo())))
        },
        checked: |s| s.state.workspace == 2,
        run: |ui, s| {
            if s.state.workspace == 2 {
                ui.invoke_leave_compare();
            } else {
                ui.global::<super::System>().invoke_act(Command::Compare);
            }
        },
        help: Help::Text(
            "View or a photo's menu, Compare shows the selected photos, up to four. With one \
             the other side is empty: a click in the strip of the folder below, or Choose from \
             another folder…, picks what it is compared with; Add photo… brings the strip back \
             for a third and a fourth, and × takes a photo out. They stand side by side, \
             one above the other or, for the first two, under a slider or as their difference. \
             The wheel zooms and dragging moves every photo together, so the same part of each \
             shows, or each photo on its own with Zoom together off; a double click fits them \
             again, or with Zoom together off the photo clicked. Two photos side by side or one above the other share the room at a line \
             that drags, and Gap sets the space between photos, down to none. Save view… makes \
             a picture of what shows, on white, at the detail of the photo shown smallest, \
             never below the screen's, within 40 megapixels. Difference shows where the second photo \
             differs from the first, brightened, and how much of it changed; a smaller or \
             recompressed copy is scaled to the first photo's size, and a photo of another \
             shape is stretched to it, which the line below says. Align lays the other photos \
             over the first, turned, sized and moved so that what they show meets, whatever the \
             light: two photos of one place, or two scans of one body. Where Medley finds no \
             way, By 3 points asks for the same three spots in both, clicked in the same order; \
             a click on a spot takes it away. Save aligned… then makes a picture of the second photo as it \
             lies, of the first one's size, and Undo align goes back; a picture made shows \
             first, and Save as… writes it where you choose, as PNG or JPEG; the files stay as they are. Compare works on previews up \
             to 2560 pixels a side. Keys 1 to 4 choose the layout, + and − zoom, 0 fits, ← and \
             → move the slider, Esc goes back.",
        ),
        ..Entry::new(Command::Compare, "Compare")
    },
    Entry {
        help: Help::Text(
            "View, Split view ▸ Side by side or Top and bottom puts a second gallery beside or \
             below the photos; the ticked row closes it. The second gallery shows one folder of \
             its own, chosen with Folder…, with its own order, tile size and selection, and its \
             keys act on it alone; the first time it opens in the folder the main side shows. \
             When the two sides show different folders, its Copy and Move buttons, with an arrow \
             to the main side, hand its selected photos to the main side's folder, and Copy to \
             other side and Move to other side hand the main side's photos to it. A copy never \
             replaces a file and a move shows its plan first. Swap trades the two folders, and a \
             double click or Enter opens a photo in a window of its own.",
        ),
        ..Entry::submenu(Command::SplitView, "Split view")
    },
    Entry {
        enabled: |s| s.viewer(),
        checked: |s| s.split == 1,
        run: |ui, _| {
            ui.global::<super::System>()
                .invoke_act(Command::SplitHorizontal)
        },
        help: Help::With(Command::SplitView),
        ..Entry::new(Command::SplitHorizontal, "Side by side")
    },
    Entry {
        enabled: |s| s.viewer(),
        checked: |s| s.split == 2,
        run: |ui, _| {
            ui.global::<super::System>()
                .invoke_act(Command::SplitVertical)
        },
        help: Help::With(Command::SplitView),
        ..Entry::new(Command::SplitVertical, "Top and bottom")
    },
    Entry {
        enabled: |s| {
            s.viewer() && s.split != 0 && s.split_take && (s.photo() || s.state.marked > 0)
        },
        run: |ui, _| ui.global::<super::System>().invoke_act(Command::CopyAcross),
        help: Help::With(Command::SplitView),
        ..Entry::new(Command::CopyAcross, "Copy to other side")
    },
    Entry {
        enabled: |s| {
            s.viewer() && s.split != 0 && s.split_take && (s.photo() || s.state.marked > 0)
        },
        run: |ui, _| ui.global::<super::System>().invoke_act(Command::MoveAcross),
        help: Help::With(Command::SplitView),
        ..Entry::new(Command::MoveAcross, "Move to other side")
    },
    Entry {
        help: Help::Text(
            "View, Toolbars and panels shows or hides each bar and panel with its key. Show all \
             shows every one; Reset to default shows every one but the filter bar, as Medley \
             starts.",
        ),
        ..Entry::submenu(Command::ToolbarsPanels, "Toolbars and panels")
    },
    Entry {
        enabled: not_full,
        run: |ui, _| ui.invoke_show_bars(true),
        help: Help::With(Command::ToolbarsPanels),
        ..Entry::new(Command::ShowAllBars, "Show all")
    },
    Entry {
        enabled: not_full,
        run: |ui, _| ui.invoke_show_bars(false),
        help: Help::With(Command::ToolbarsPanels),
        ..Entry::new(Command::ResetBars, "Reset to default")
    },
    Entry {
        run: |ui, _| ui.invoke_show_customize_toolbar(),
        help: Help::Text(
            "View, Toolbars and panels, Customize toolbar… chooses the toolbar's buttons and \
             their order: the views, a space that pushes what follows to the right, the zoom \
             buttons, Slideshow, and on request Rotate left and right, Edit, Copy image, Print… \
             and Properties. The toolbar follows at once and keeps the choice; Reset to default \
             brings back the first one.",
        ),
        ..Entry::new(Command::CustomizeToolbar, "Customize toolbar…")
    },
    Entry {
        keys: &[plain(Key::F(9))],
        enabled: panel,
        checked: |s| s.state.folders,
        run: |ui, _| ui.set_folders_visible(!ui.get_folders_visible()),
        help: Help::Text(
            "View, Toolbars and panels: Folders panel (F9), Details panel (Ctrl+I) and Menu bar (Ctrl+M) show or hide \
             the folder tree on the left, the photo's details on the right and the menu bar. The \
             border between the left panels and the photos drags, and the width is kept.",
        ),
        ..Entry::new(Command::ToggleFolders, "Folders panel")
    },
    Entry {
        keys: &[plain(Key::F(8))],
        enabled: panel,
        checked: |s| s.state.collections,
        run: |ui, _| ui.set_collections_visible(!ui.get_collections_visible()),
        help: Help::Text(
            "View, Toolbars and panels: Collections panel (F8) shows or hides Favorites, the collections and the \
             albums on the left.",
        ),
        ..Entry::new(Command::ToggleCollections, "Collections panel")
    },
    Entry {
        keys: &[ctrl(Key::Letter('i'))],
        enabled: panel,
        checked: |s| s.state.details,
        run: |ui, _| ui.set_details_visible(!ui.get_details_visible()),
        help: Help::With(Command::ToggleFolders),
        ..Entry::new(Command::ToggleDetails, "Details panel")
    },
    Entry {
        enabled: not_full,
        checked: |s| s.search_bar,
        run: |ui, _| ui.invoke_toggle_bar(Command::ToggleSearchBar),
        help: Help::Text(
            "View, Toolbars and panels: Search bar, Toolbar, Filmstrip and Status bar show or hide the search field \
             with its Sort and Group choices, the view buttons below the photos, the thumbnails \
             below the large photo and the status line at the bottom. Medley remembers them.",
        ),
        ..Entry::new(Command::ToggleSearchBar, "Search bar")
    },
    Entry {
        enabled: not_full,
        checked: |s| s.toolbar,
        run: |ui, _| ui.invoke_toggle_bar(Command::ToggleToolbar),
        help: Help::With(Command::ToggleSearchBar),
        ..Entry::new(Command::ToggleToolbar, "Toolbar")
    },
    Entry {
        enabled: not_full,
        checked: |s| s.filmstrip,
        run: |ui, s| {
            ui.invoke_toggle_bar(Command::ToggleFilmstrip);
            // The strip runs under the large photo; from a list it would seem to do nothing.
            if !s.filmstrip && s.viewer() && !s.large() {
                ui.set_browser_status(
                    "The filmstrip shows under the photo in Preview and full screen.".into(),
                );
            }
        },
        help: Help::With(Command::ToggleSearchBar),
        ..Entry::new(Command::ToggleFilmstrip, "Filmstrip")
    },
    Entry {
        enabled: not_full,
        checked: |s| s.status_bar,
        run: |ui, _| ui.invoke_toggle_bar(Command::ToggleStatusBar),
        help: Help::With(Command::ToggleSearchBar),
        ..Entry::new(Command::ToggleStatusBar, "Status bar")
    },
    Entry {
        enabled: panel,
        checked: |s| s.shelves,
        run: |ui, s| {
            ui.invoke_toggle_bar(Command::ToggleShelves);
            // With the panel hidden, the lists show the photos' collections again.
            if s.shelves {
                ui.global::<Organizer>().invoke_open_media(0);
            }
        },
        help: Help::Text(
            "View, Toolbars and panels: Shelves panel shows or hides the shelves at the bottom of \
             the sidebar: Photos, Video, Music and Books, each with how many files its albums \
             hold (Photos counts the favorites too). A click on a shelf shows its collections, and a new \
             collection goes onto the shelf shown; an album of music opens in Music and one of \
             books in Books.",
        ),
        ..Entry::new(Command::ToggleShelves, "Shelves panel")
    },
    Entry {
        keys: &[ctrl(Key::Letter('m'))],
        checked: |s| s.state.menu,
        run: |ui, _| ui.set_menu_visible(!ui.get_menu_visible()),
        help: Help::With(Command::ToggleFolders),
        ..Entry::new(Command::ToggleMenu, "Menu bar")
    },
    Entry {
        keys: &[ctrl_shift(Key::Letter('f'))],
        enabled: panel,
        checked: |s| s.state.filter_bar,
        run: |ui, _| ui.invoke_toggle_filter_bar(),
        help: Help::Text(
            "View, Toolbars and panels: Filter bar (Ctrl+Shift+F) shows a bar below the search field. It narrows the \
             photos to a tag, a format, a shape (landscape, portrait or square), a range of dates \
             and a range of file sizes in MiB, all at once and together with the search text. \
             Dates read 2024, 2024-05 or 2024-05-31 and count the date taken, else the date the \
             file last changed.",
        ),
        ..Entry::new(Command::FilterBar, "Filter bar")
    },
    Entry {
        enabled: in_viewer,
        checked: |s| s.state.subfolders,
        run: |ui, _| {
            ui.set_browser_subfolders(!ui.get_browser_subfolders());
            ui.invoke_browser_subfolders_switched();
            ui.invoke_preferences_changed();
        },
        help: Help::Text(
            "View, Include subfolders lists the files of every subfolder with the folder's own, \
             apart from hidden folders, links, other drives mounted below and the system's own \
             folders, at most 16 folders deep, 10,000 folders and \
             100,000 files; Group by, Folder puts them under their subfolder. Settings keeps the \
             choice, under Folders.",
        ),
        ..Entry::new(Command::IncludeSubfolders, "Include subfolders")
    },
    Entry {
        keys: &[plain(Key::PageUp)],
        enabled: |s| {
            viewer_photo(s) && s.large() && s.state.frames > 1 && (s.state.frame > 0 || s.playing)
        },
        run: |ui, _| ui.invoke_frame_step(-1),
        help: Help::Text(
            "View, Previous frame (Page Up) and Next frame (Page Down) step through a picture \
             of many: a TIFF's pages, the frames of an animated GIF, PNG or WebP, a DICOM \
             file's frames, each shown whole as the animation draws it by then, and the slices \
             of a medical volume, NIfTI, NRRD or MetaImage, from its middle one; the photo shows \
             which one, of how many, with a step back and on. Save a copy… keeps the frame \
             shown; Save over refuses such a file, which would keep only one.",
        ),
        ..Entry::new(Command::PreviousFrame, "Previous frame")
    },
    Entry {
        keys: &[plain(Key::PageDown)],
        enabled: |s| {
            viewer_photo(s) && s.large() && (s.state.frame + 1 < s.state.frames || s.playing)
        },
        run: |ui, _| ui.invoke_frame_step(1),
        help: Help::With(Command::PreviousFrame),
        ..Entry::new(Command::NextFrame, "Next frame")
    },
    Entry {
        enabled: |s| viewer_photo(s) && s.large() && s.plays && !s.measure,
        checked: |s| s.playing,
        run: |ui, _| ui.global::<Frames>().invoke_toggle(),
        help: Help::Text(
            "View, Play frames (Space, or the button over the photo) plays an animated GIF, PNG \
             or WebP at its own pace, and the frames of a DICOM file or the slices of a medical \
             volume round and round; again it stops at the frame that shows. The wheel over a \
             fitted photo of many frames steps through them. An animation moves as soon as it \
             shows large, unless Settings, Animated GIF, PNG and WebP says to wait for Play. A \
             frame with edits that are not saved stays until they are saved or undone.",
        ),
        ..Entry::new(Command::PlayFrames, "Play frames")
    },
    #[cfg(feature = "medical")]
    Entry {
        enabled: scan_shows,
        help: Help::Text(
            "View, Scan contrast (and Contrast over the photo) sets which values of a grey scan \
             show as black and which as white: a DICOM file's, NIfTI, NRRD or MetaImage. As the \
             file says uses the file's own window, or, where it names none, the values it holds; \
             Whole range goes from the lowest value of the frame to the highest. A CT, whose \
             values are Hounsfield units, also has the usual windows by centre and width: Bone \
             400 / 1800, Lung -600 / 1500, Brain 40 / 80 and Soft tissue 50 / 400; the one \
             chosen stays for every CT looked at next. Turn by dragging sets the contrast by \
             hand for the scans of one series: down is brighter, to the right softer, and a \
             double click goes back to the file's. The file and its values stay as they are; \
             Save a copy… keeps the picture as it shows. Medley is a viewer, not a medical \
             device: do not use it for diagnosis.",
        ),
        ..Entry::submenu(Command::ScanContrast, "Scan contrast")
    },
    #[cfg(feature = "medical")]
    contrast!(ContrastFile, "As the file says", 0),
    #[cfg(feature = "medical")]
    contrast!(ContrastWhole, "Whole range", 1),
    #[cfg(feature = "medical")]
    contrast!(ContrastBone, "Bone", 2),
    #[cfg(feature = "medical")]
    contrast!(ContrastLung, "Lung", 3),
    #[cfg(feature = "medical")]
    contrast!(ContrastBrain, "Brain", 4),
    #[cfg(feature = "medical")]
    contrast!(ContrastSoft, "Soft tissue", 5),
    #[cfg(feature = "medical")]
    Entry {
        enabled: scan_shows,
        checked: |s| s.contrast_drag,
        run: |ui, s| ui.global::<ScanContrast>().set_dragging(!s.contrast_drag),
        help: Help::With(Command::ScanContrast),
        ..Entry::new(Command::ContrastDrag, "Turn by dragging")
    },
    #[cfg(feature = "medical")]
    Entry {
        enabled: |s| viewer_photo(s) && s.body,
        run: |ui, _| ui.global::<super::super::Planes>().invoke_open(),
        help: Help::Text(
            "View, Three planes (and the cube over the photo) cuts a scan of many slices from \
             below, from the front and from the side: a NIfTI, NRRD or MetaImage volume, a \
             DICOM file whose frames lie in the body, or the files of a DICOM series in the \
             folder of the one chosen, put in order by the places they name. The planes meet at \
             one place: click or drag in a view to move it, and turn the wheel, or press the \
             arrow up or down or Page Up or Page Down, to go through the slices of a view. One \
             slice shows a single one; Brightest (MIP), Darkest and Average bring together what \
             lies within the thickness set beside them. Seen through looks at the whole scan \
             the same way from any side: drag it, or press Space to turn it round and round. \
             The letters are the patient's sides: R and L right and left, A and P front and \
             back, S and I head and feet; they show only where the file says them. The value \
             where the planes meet stands above, and Scan contrast works as over the photo. A \
             double click, or 1 to 4, shows one view alone, X hides the lines, and Esc goes \
             back. Save this picture… and Save all… show the picture made, to be saved where \
             you choose. A volume that needs \
             more than 512 MB is shown smaller across its slices. Of several slices at one place, \
             as in a series in time, those that belong with the one chosen show. What is odd \
             about a scan, such as slices missing or at uneven steps, is said below. \
             Medley is a viewer, not a medical device: do not use it for diagnosis.",
        ),
        ..Entry::new(Command::ThreePlanes, "Three planes")
    },
    Entry {
        enabled: |s| s.viewer() && s.state.filtered,
        run: |ui, _| ui.invoke_clear_filters(),
        help: Help::Text(
            "View, Clear filters empties the search field and every filter of the filter bar. An \
             album, a tag or date chosen and a duplicate search stay as they are.",
        ),
        ..Entry::new(Command::ClearFilters, "Clear filters")
    },
    Entry {
        help: Help::Text(
            "View, Theme chooses the colours: Graphite, Light, Night or Ocean, a deep blue. Medley \
             remembers it.",
        ),
        ..Entry::submenu(Command::Theme, "Theme")
    },
    theme!(ThemeGraphite, "Graphite", 3),
    theme!(ThemeLight, "Light", 4),
    theme!(ThemeNight, "Night", 1),
    theme!(ThemeOcean, "Ocean", 5),
];
