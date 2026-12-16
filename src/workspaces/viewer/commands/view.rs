//! View: how the photos show (view, sort, groups, zoom), full screen and the slideshow, the bars
//! and panels, the filters, the theme and the detail level.
use super::keys::{Key, ctrl, ctrl_shift, plain};
use super::{
    Command, Entry, Help, Main, Menu, Organizer, Place, Situation, Slot, Theme, in_viewer,
    viewer_photo,
};
use slint::ComponentHandle;

const VIEW: Slot = Slot::Menu(Menu::View);
const PHOTO: Slot = Slot::Photo;
const PHOTOS_AS: Slot = Slot::Sub(Command::PhotosAs);
const SORT: Slot = Slot::Sub(Command::SortBy);
const THEN: Slot = Slot::Sub(Command::ThenBy);
const GROUP: Slot = Slot::Sub(Command::GroupBy);
const ALBUM_SORT: Slot = Slot::Sub(Command::SortAlbumsBy);
const ZOOM: Slot = Slot::Sub(Command::Zoom);
const THEME: Slot = Slot::Sub(Command::Theme);
const DEPTH: Slot = Slot::Sub(Command::DetailLevel);
/// The Group choice beside the search field, which lists the groupings at their numbers.
pub(super) const GROUP_CHOICE: Slot = Slot::Choice(Command::GroupBy);

/// The sort orders as `Main.browser-sort` numbers them, and the Sort button's label reads their
/// titles from here. Deliberate copy of the numbers of `library::order::keys`: the layout check
/// compiles this registry without the library; a test of each side pins the numbers.
pub(super) const SORTS: [Command; 9] = [
    Command::SortName,
    Command::SortDate,
    Command::SortSize,
    Command::SortFormat,
    Command::SortPath,
    Command::SortModified,
    Command::SortPixels,
    Command::SortOrientation,
    Command::SortAspect,
];
/// The second orders of Then by, numbered as `SORTS`; Nothing is -1.
const THENS: [Command; 9] = [
    Command::ThenName,
    Command::ThenDate,
    Command::ThenSize,
    Command::ThenFormat,
    Command::ThenPath,
    Command::ThenModified,
    Command::ThenPixels,
    Command::ThenOrientation,
    Command::ThenAspect,
];
/// The groupings as `Main.browser-group` numbers them. Deliberate copy of the numbers of
/// `library::order::groupings`, pinned by tests as `SORTS` is.
pub(super) const GROUPS: [Command; 5] = [
    Command::GroupNone,
    Command::GroupYear,
    Command::GroupMonth,
    Command::GroupDay,
    Command::GroupFolder,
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
            // The lists hold at most nine commands.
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
    ($command:ident, $title:literal, $digit:literal, $view:literal, $order:literal) => {
        Entry {
            places: &[Place::at(PHOTOS_AS, 0, $order)],
            keys: &[ctrl(Key::Symbol($digit))],
            enabled: in_viewer,
            checked: |s| s.viewer() && s.state.view == $view,
            run: |ui, _| ui.set_browser_view($view),
            help: Help::With(Command::PhotosAs),
            ..Entry::new(Command::$command, $title)
        }
    };
}

/// One order of Sort by, numbered by `SORTS`, and its row there.
macro_rules! sort {
    ($command:ident, $title:literal, $group:literal, $row:literal) => {
        Entry {
            places: &[Place::at(SORT, $group, $row)],
            enabled: in_viewer,
            checked: |s| s.state.sort == number(&SORTS, Command::$command),
            run: |ui, _| set_sort(ui, number(&SORTS, Command::$command)),
            help: Help::With(Command::SortBy),
            ..Entry::new(Command::$command, $title)
        }
    };
}

/// One order of Then by, numbered by `THENS`.
macro_rules! then {
    ($command:ident, $title:literal, $group:literal, $row:literal) => {
        Entry {
            places: &[Place::at(THEN, $group, $row)],
            enabled: in_viewer,
            checked: |s| s.state.then == number(&THENS, Command::$command),
            run: |ui, _| set_then(ui, number(&THENS, Command::$command)),
            help: Help::With(Command::SortBy),
            ..Entry::new(Command::$command, $title)
        }
    };
}

/// One grouping of Group by, numbered by `GROUPS`; the Group choice beside the search field
/// lists it at its number.
macro_rules! group {
    ($command:ident, $title:literal, $group:literal, $row:literal) => {
        group!($command, $title, $group, $row, $title)
    };
    ($command:ident, $title:literal, $group:literal, $row:literal, $choice:literal) => {
        Entry {
            places: &[
                Place::at(GROUP, $group, $row),
                Place::at(GROUP_CHOICE, 0, number(&GROUPS, Command::$command) as u8)
                    .titled($choice),
            ],
            enabled: in_viewer,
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
            places: &[Place::at(
                ALBUM_SORT,
                0,
                number(&ALBUM_SORTS, Command::$command) as u8,
            )],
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
    ($command:ident, $title:literal, $v:literal, $order:literal) => {
        Entry {
            places: &[Place::at(THEME, 0, $order)],
            checked: |s| s.state.theme == $v,
            run: |ui, _| ui.global::<Theme>().set_v($v),
            help: Help::With(Command::Theme),
            ..Entry::new(Command::$command, $title)
        }
    };
}

pub(super) const ENTRIES: &[Entry] = &[
    Entry {
        places: &[Place::at(VIEW, 0, 0)],
        help: Help::Text(
            "View, Photos as shows the photos as a grid of thumbnails, a list, a table, a large \
             preview with a filmstrip, or large tiles (Ctrl+1 to Ctrl+5).",
        ),
        ..Entry::submenu(Command::PhotosAs, "Photos as")
    },
    view!(ViewGrid, "Grid", '1', 2, 0),
    view!(ViewList, "List", '2', 0, 1),
    view!(ViewTable, "Table", '3', 1, 2),
    Entry {
        places: &[
            Place::at(PHOTOS_AS, 0, 3),
            Place::at(PHOTO, 0, 0)
                .titled("Open in preview")
                .keyed("Enter"),
        ],
        keys: &[ctrl(Key::Symbol('4'))],
        enabled: in_viewer,
        checked: |s| s.viewer() && s.state.view == 3,
        run: |ui, _| ui.set_browser_view(3),
        help: Help::With(Command::PhotosAs),
        ..Entry::new(Command::ViewPreview, "Preview")
    },
    view!(ViewLarge, "Large", '5', 4, 4),
    Entry {
        places: &[Place::at(VIEW, 0, 1)],
        help: Help::Text(
            "View, Sort by orders the photos by one property, from the lowest value or from the \
             highest (Ascending, Descending); a click on the sorted column of the table turns the \
             direction round. Then by orders photos that are equal in the first property by a \
             second one, again in either direction; photos still equal follow their names.",
        ),
        ..Entry::submenu(Command::SortBy, "Sort by")
    },
    sort!(SortName, "Name", 0, 0),
    sort!(SortDate, "Date taken", 0, 1),
    sort!(SortModified, "Date modified", 0, 2),
    sort!(SortSize, "File size", 0, 3),
    sort!(SortFormat, "Format", 0, 4),
    sort!(SortPath, "Path", 0, 5),
    sort!(SortPixels, "Pixel size", 1, 0),
    sort!(SortOrientation, "Orientation", 1, 1),
    sort!(SortAspect, "Aspect ratio", 1, 2),
    Entry {
        places: &[Place::at(SORT, 2, 0)],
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
        places: &[Place::at(SORT, 2, 1)],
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
        places: &[Place::at(SORT, 3, 0)],
        help: Help::With(Command::SortBy),
        ..Entry::submenu(Command::ThenBy, "Then by")
    },
    Entry {
        places: &[Place::at(THEN, 0, 0)],
        enabled: in_viewer,
        checked: |s| s.state.then == -1,
        run: |ui, _| set_then(ui, -1),
        help: Help::With(Command::SortBy),
        ..Entry::new(Command::ThenNone, "Nothing")
    },
    then!(ThenName, "Name", 1, 0),
    then!(ThenDate, "Date taken", 1, 1),
    then!(ThenModified, "Date modified", 1, 2),
    then!(ThenSize, "File size", 1, 3),
    then!(ThenFormat, "Format", 1, 4),
    then!(ThenPath, "Path", 1, 5),
    then!(ThenPixels, "Pixel size", 2, 0),
    then!(ThenOrientation, "Orientation", 2, 1),
    then!(ThenAspect, "Aspect ratio", 2, 2),
    Entry {
        places: &[Place::at(THEN, 3, 0)],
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
        places: &[Place::at(THEN, 3, 1)],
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
        places: &[Place::at(VIEW, 0, 2)],
        help: Help::Text(
            "View, Group by puts the photos under headings: by the year, month or day they were \
             taken (else the day the file last changed), or by folder; photos without a date come \
             last. Sorting by a date from the newest puts the newest years, months and days first.",
        ),
        ..Entry::submenu(Command::GroupBy, "Group by")
    },
    group!(GroupNone, "No groups", 0, 0, "None"),
    group!(GroupYear, "Year", 1, 0),
    group!(GroupMonth, "Month", 1, 1),
    group!(GroupDay, "Day", 1, 2),
    group!(GroupFolder, "Folder", 2, 0),
    Entry {
        places: &[Place::at(VIEW, 0, 3)],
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
        places: &[Place::at(VIEW, 0, 4)],
        help: Help::Text(
            "View, Zoom fits the large photo to the window (F), shows it at its actual size (1), \
             or zooms in and out in steps (Ctrl+= and Ctrl+−).",
        ),
        ..Entry::submenu(Command::Zoom, "Zoom")
    },
    Entry {
        places: &[Place::at(ZOOM, 0, 0)],
        keys: &[plain(Key::Letter('f')), ctrl(Key::Symbol('0'))],
        enabled: large_photo,
        checked: |s| s.state.zoom == 0.0,
        run: |ui, _| ui.set_photo_zoom(0.0),
        help: Help::With(Command::Zoom),
        ..Entry::new(Command::ZoomFit, "Fit to window")
    },
    Entry {
        places: &[Place::at(ZOOM, 0, 1)],
        keys: &[plain(Key::Symbol('1'))],
        enabled: zoomable,
        checked: |s| s.state.zoom == 1.0,
        run: |ui, _| ui.set_photo_zoom(1.0),
        help: Help::With(Command::Zoom),
        ..Entry::new(Command::ZoomActual, "Actual size")
    },
    Entry {
        places: &[Place::at(ZOOM, 1, 0)],
        keys: &[ctrl(Key::Symbol('=')), ctrl(Key::Symbol('+'))],
        enabled: zoomable,
        run: |ui, _| ui.invoke_zoom_step(true),
        help: Help::With(Command::Zoom),
        ..Entry::new(Command::ZoomIn, "Zoom in")
    },
    Entry {
        places: &[Place::at(ZOOM, 1, 1)],
        keys: &[ctrl(Key::Symbol('-'))],
        enabled: zoomable,
        run: |ui, _| ui.invoke_zoom_step(false),
        help: Help::With(Command::Zoom),
        ..Entry::new(Command::ZoomOut, "Zoom out")
    },
    Entry {
        places: &[Place::at(VIEW, 1, 0), Place::at(PHOTO, 0, 1)],
        keys: &[plain(Key::F(11))],
        enabled: viewer_photo,
        run: |ui, _| ui.invoke_toggle_photo_full(),
        help: Help::Text(
            "View, Full screen (F11) shows the photo alone on the whole screen; Esc leaves it.",
        ),
        ..Entry::new(Command::FullScreen, "Full screen")
    },
    Entry {
        places: &[Place::at(VIEW, 1, 1)],
        keys: &[plain(Key::F(5))],
        enabled: |s| s.viewer() && s.state.photos > 0,
        run: |ui, _| ui.invoke_toggle_slideshow(),
        help: Help::Text(
            "View, Slideshow (F5) shows the photos one after another on the whole screen, with \
             Previous, Pause and Next; Space pauses, Esc ends it. Settings sets the seconds \
             between photos.",
        ),
        ..Entry::new(Command::Slideshow, "Slideshow")
    },
    Entry {
        places: &[Place::at(VIEW, 2, 0)],
        keys: &[plain(Key::F(9))],
        enabled: panel,
        checked: |s| s.state.folders,
        run: |ui, _| ui.set_folders_visible(!ui.get_folders_visible()),
        help: Help::Text(
            "View, Folders panel (F9), Details panel (Ctrl+I) and Menu bar (Ctrl+M) show or hide \
             the folder tree on the left, the photo's details on the right and the menu bar.",
        ),
        ..Entry::new(Command::ToggleFolders, "Folders panel")
    },
    Entry {
        places: &[Place::at(VIEW, 2, 1)],
        keys: &[plain(Key::F(8))],
        enabled: panel,
        checked: |s| s.state.collections,
        run: |ui, _| ui.set_collections_visible(!ui.get_collections_visible()),
        help: Help::Text(
            "View, Collections panel (F8) shows or hides Favorites, the collections and the \
             albums on the left.",
        ),
        ..Entry::new(Command::ToggleCollections, "Collections panel")
    },
    Entry {
        places: &[Place::at(VIEW, 2, 2)],
        keys: &[ctrl(Key::Letter('i'))],
        enabled: panel,
        checked: |s| s.state.details,
        run: |ui, _| ui.set_details_visible(!ui.get_details_visible()),
        help: Help::With(Command::ToggleFolders),
        ..Entry::new(Command::ToggleDetails, "Details panel")
    },
    Entry {
        places: &[Place::at(VIEW, 2, 3)],
        enabled: not_full,
        checked: |s| s.search_bar,
        run: |ui, _| ui.invoke_toggle_bar(Command::ToggleSearchBar),
        help: Help::Text(
            "View, Search bar, Toolbar, Filmstrip and Status bar show or hide the search field \
             with its Sort and Group choices, the view buttons below the photos, the thumbnails \
             below the large photo and the status line at the bottom. Medley remembers them.",
        ),
        ..Entry::new(Command::ToggleSearchBar, "Search bar")
    },
    Entry {
        places: &[Place::at(VIEW, 2, 4)],
        enabled: not_full,
        checked: |s| s.toolbar,
        run: |ui, _| ui.invoke_toggle_bar(Command::ToggleToolbar),
        help: Help::With(Command::ToggleSearchBar),
        ..Entry::new(Command::ToggleToolbar, "Toolbar")
    },
    Entry {
        places: &[Place::at(VIEW, 2, 5)],
        enabled: not_full,
        checked: |s| s.filmstrip,
        run: |ui, _| ui.invoke_toggle_bar(Command::ToggleFilmstrip),
        help: Help::With(Command::ToggleSearchBar),
        ..Entry::new(Command::ToggleFilmstrip, "Filmstrip")
    },
    Entry {
        places: &[Place::at(VIEW, 2, 6)],
        enabled: not_full,
        checked: |s| s.status_bar,
        run: |ui, _| ui.invoke_toggle_bar(Command::ToggleStatusBar),
        help: Help::With(Command::ToggleSearchBar),
        ..Entry::new(Command::ToggleStatusBar, "Status bar")
    },
    Entry {
        places: &[Place::at(VIEW, 2, 7), Place::at(Slot::Title, 0, 0)],
        keys: &[ctrl(Key::Letter('m'))],
        checked: |s| s.state.menu,
        run: |ui, _| ui.set_menu_visible(!ui.get_menu_visible()),
        help: Help::With(Command::ToggleFolders),
        ..Entry::new(Command::ToggleMenu, "Menu bar")
    },
    Entry {
        places: &[Place::at(VIEW, 3, 0)],
        keys: &[ctrl_shift(Key::Letter('f'))],
        enabled: panel,
        checked: |s| s.state.filter_bar,
        run: |ui, _| ui.invoke_toggle_filter_bar(),
        help: Help::Text(
            "View, Filter bar (Ctrl+Shift+F) shows a bar below the search field. It narrows the \
             photos to a tag, a format, a shape (landscape, portrait or square), a range of dates \
             and a range of file sizes in MiB, all at once and together with the search text. \
             Dates read 2024, 2024-05 or 2024-05-31 and count the date taken, else the date the \
             file last changed.",
        ),
        ..Entry::new(Command::FilterBar, "Filter bar")
    },
    Entry {
        places: &[Place::at(VIEW, 3, 1)],
        enabled: |s| s.viewer() && s.state.filtered,
        run: |ui, _| ui.invoke_clear_filters(),
        help: Help::Text(
            "View, Clear filters empties the search field and every filter of the filter bar. An \
             album, a tag or date chosen in Browse and a duplicate search stay as they are.",
        ),
        ..Entry::new(Command::ClearFilters, "Clear filters")
    },
    Entry {
        places: &[Place::at(VIEW, 4, 0)],
        help: Help::Text(
            "View, Theme chooses the colours: Graphite, Light or Night. Detail level chooses \
             Simple, with the common controls, or Advanced, with every control. Medley remembers \
             both.",
        ),
        ..Entry::submenu(Command::Theme, "Theme")
    },
    theme!(ThemeGraphite, "Graphite", 3, 0),
    theme!(ThemeLight, "Light", 4, 1),
    theme!(ThemeNight, "Night", 1, 2),
    Entry {
        places: &[Place::at(VIEW, 4, 1)],
        help: Help::With(Command::Theme),
        ..Entry::submenu(Command::DetailLevel, "Detail level")
    },
    Entry {
        places: &[Place::at(DEPTH, 0, 0)],
        checked: |s| s.state.depth == 0,
        run: |ui, _| ui.set_depth(0),
        help: Help::With(Command::Theme),
        ..Entry::new(Command::DepthSimple, "Simple")
    },
    Entry {
        places: &[Place::at(DEPTH, 0, 1)],
        checked: |s| s.state.depth == 1,
        run: |ui, _| ui.set_depth(1),
        help: Help::With(Command::Theme),
        ..Entry::new(Command::DepthAdvanced, "Advanced")
    },
];
