//! Every command a person can run in Medley, written once: its title, where its rows show in the
//! menus, its keys, the system features it needs, when it can run, when its row is ticked, what
//! it does, and its text for the manual. The menus, the context menus, the keys and the manual
//! are built from this list; nothing else repeats a command's facts.
//!
//! The window's own state is read once per menu opening or key press (`Situation`); a command's
//! action calls the window's public functions and callbacks, so this module needs nothing of the
//! photo library and the layout check of `examples/check_layout.rs` builds the same menus.
#[cfg(feature = "medical")]
use super::Filters;
#[cfg(feature = "ocr")]
use super::TextRecognition;
#[cfg(feature = "translate")]
use super::Translation;
use super::{
    Choices, Command, Frames, KeyRow, Main, ManualRow, Measure, MenuItem, MenuRows, MenuState,
    Organizer, Panels, PhotoGrid, PixelInfo, Playback, ScanContrast, Split, System, Theme,
};
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};

// Loaded through a path attribute by the layout check, this file finds its parts by path too.
#[path = "commands/browse.rs"]
mod browse;
#[path = "commands/edit.rs"]
mod edit;
#[path = "commands/files.rs"]
mod files;
#[path = "commands/help.rs"]
mod help;
#[path = "commands/image.rs"]
mod image;
// The layout check compiles the registry without the library, which alone reads this.
#[cfg_attr(
    not(test),
    allow(unused_imports, reason = "unused where the library is not built")
)]
pub(crate) use image::{TOOL_DRAW, TOOL_TEXT};
#[path = "commands/keys.rs"]
mod keys;
#[path = "commands/layout.rs"]
mod layout;
#[path = "commands/manual.rs"]
mod manual;
#[path = "commands/planned.rs"]
mod planned;
#[path = "commands/tools.rs"]
mod tools;
#[path = "commands/view.rs"]
mod view;

use keys::Chord;
pub(crate) use keys::latin;
use layout::Row;

/// Every group's entries; `layout` orders the rows of the menus.
const GROUPS: [&[Entry]; 8] = [
    files::ENTRIES,
    edit::ENTRIES,
    view::ENTRIES,
    browse::ENTRIES,
    image::ENTRIES,
    tools::ENTRIES,
    help::ENTRIES,
    planned::ENTRIES,
];

/// The menus of the menu bar, in their order; `Alt` with the letter opens one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Menu {
    File,
    Edit,
    View,
    Library,
    Image,
    Tools,
    Help,
}

/// A list of rows that opens on its own: a menu of the menu bar, a context menu, or the submenu
/// of an entry.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Slot {
    Menu(Menu),
    /// The menu of a right click on a photo.
    Photo,
    /// The menu of a right click on an album.
    Album,
    /// The menu of a right click on a collection.
    Collection,
    /// The submenu of the entry of this command.
    Sub(Command),
    /// The choice outside the menus that lists the same rows as this submenu, such as the Group
    /// choice beside the search field; a row's order there is its number.
    Choice(Command),
    /// The menu of a right click on the window's title.
    Title,
}

/// What a row does when chosen.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    /// Runs the command.
    Run,
    /// Opens the submenu `layout` lists as `Slot::Sub` of this command.
    Submenu,
    /// Opens a submenu that the window's lists fill when it opens.
    Filled(Fill),
}

/// The submenus filled from the window's lists.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Fill {
    /// The programs that can open the photo.
    OpenWith,
    /// The programs, phones and folders Send to found, and Another folder….
    SendTo,
    /// The collections with their albums, the loose albums and New album….
    AddToAlbum,
    /// The collections an album can go into, and No collection.
    PlaceAlbum,
    /// The other albums of an album's shelf, to merge it into.
    MergeAlbum,
    /// The other collections of a collection's shelf, and a new Merged collection.
    MergeCollection,
    /// The albums of the shelf, for the row's command to do the second one to the album chosen;
    /// where that one opens a list too, each album opens it.
    Album(Command, Command),
    /// The same for the collections of the shelf.
    Collection(Command, Command),
    /// The folders and photos opened last, and Clear list.
    Recent,
}

/// The system features a row needs; without one of them the row is hidden.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Needs {
    chooser: bool,
    open_with: bool,
    reveal: bool,
    trash: bool,
    send: bool,
    background: bool,
    hex: bool,
    web: bool,
    print: bool,
    scanner: bool,
    associations: bool,
}

impl Needs {
    const NOTHING: Self = Self {
        chooser: false,
        open_with: false,
        reveal: false,
        trash: false,
        send: false,
        background: false,
        hex: false,
        web: false,
        print: false,
        scanner: false,
        associations: false,
    };
    const CHOOSER: Self = Self {
        chooser: true,
        ..Self::NOTHING
    };
}

/// Whether a command is built.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Status {
    Ready,
    /// Planned: its row shows greyed out; the number is its item in DECISIONS.
    Planned(u16),
}

/// The text of a command in the manual.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Help {
    /// One to four plain sentences.
    Text(&'static str),
    /// The text of another entry covers this one, such as Adjust for Saturation.
    With(Command),
    /// No text yet: allowed only for a planned command.
    Missing,
}

/// What the rows of the menus depend on, read from the window once.
struct Situation {
    state: MenuState,
    /// The shelf shown is Music, whose albums are called playlists.
    music: bool,
    search_bar: bool,
    toolbar: bool,
    filmstrip: bool,
    status_bar: bool,
    shelves: bool,
    system: Needs,
    /// File → Recent has something to show.
    recent: bool,
    /// The grid over the photo shows, and its size in photo pixels.
    grid: bool,
    grid_size: i32,
    /// The smallest and largest grid size.
    grid_range: (i32, i32),
    /// Pixel info's eyedropper is on.
    pixel_info: bool,
    /// Measure's tools are over the photo.
    measure: bool,
    /// The photo's frames play when asked to, and whether they do now.
    plays: bool,
    playing: bool,
    /// Videos play here, as FFmpeg is installed.
    video_plays: bool,
    /// The photo is a grey scan, whether its values are Hounsfield units, which choice of
    /// contrast shows it, and whether dragging turns that.
    scan: bool,
    /// It is of a body that can be cut in three planes.
    body: bool,
    hounsfield: bool,
    #[cfg(feature = "medical")]
    contrast: i32,
    #[cfg(feature = "medical")]
    contrast_drag: bool,
    /// Settings shows the orders and groupings of scans.
    #[cfg(feature = "medical")]
    scan_fields: bool,
    /// Split view: 0 one gallery, 1 side by side, 2 top and bottom; and whether its second side
    /// shows another folder than the main side, which photos can go to.
    split: i32,
    split_take: bool,
}

impl Situation {
    fn read(ui: &Main) -> Self {
        let panels = ui.global::<Panels>();
        let system = ui.global::<System>();
        let contrast = ui.global::<ScanContrast>();
        Self {
            state: ui.get_menu_state(),
            music: ui.global::<Organizer>().get_music_shelf(),
            search_bar: panels.get_search(),
            toolbar: panels.get_toolbar(),
            filmstrip: panels.get_filmstrip(),
            status_bar: panels.get_status(),
            shelves: panels.get_shelves(),
            system: Needs {
                chooser: system.get_chooser(),
                open_with: system.get_open_with(),
                reveal: system.get_reveal(),
                trash: system.get_trash(),
                send: system.get_send(),
                background: system.get_background(),
                hex: system.get_hex(),
                web: system.get_web(),
                print: system.get_print(),
                scanner: system.get_scanner(),
                associations: system.get_associations(),
            },
            recent: ui.invoke_has_recent(),
            grid: ui.global::<PhotoGrid>().get_shown(),
            grid_size: ui.global::<PhotoGrid>().get_size(),
            pixel_info: ui.global::<PixelInfo>().get_on(),
            measure: ui.global::<Measure>().get_on(),
            plays: ui.global::<Frames>().get_motion() > 0,
            playing: ui.global::<Frames>().get_playing(),
            video_plays: ui.global::<Playback>().get_available(),
            scan: contrast.get_available(),
            body: contrast.get_body(),
            hounsfield: contrast.get_hounsfield(),
            #[cfg(feature = "medical")]
            contrast: contrast.get_chosen(),
            #[cfg(feature = "medical")]
            contrast_drag: contrast.get_dragging(),
            #[cfg(feature = "medical")]
            scan_fields: ui.global::<Filters>().get_scans(),
            split: ui.global::<Split>().get_mode(),
            split_take: ui.global::<Split>().get_can_take(),
            grid_range: (
                ui.global::<PhotoGrid>().get_smallest(),
                ui.global::<PhotoGrid>().get_largest(),
            ),
        }
    }
    /// The viewer, not the editor, is open.
    fn viewer(&self) -> bool {
        self.state.workspace == 0
    }
    fn photo(&self) -> bool {
        self.state.has_photo
    }
    /// How many files a batch acts on: those marked, else all that show.
    fn batch(&self) -> i32 {
        if self.state.marked > 0 {
            self.state.marked
        } else {
            self.state.photos
        }
    }
    /// What the file chosen is, which names some rows and leaves out those that do not fit it.
    fn file(&self) -> File {
        match self.state.kind {
            1 if self.state.format.eq_ignore_ascii_case("pdf") => File::Pdf,
            1 => File::Book,
            2 => File::Track,
            3 => File::Video,
            _ => File::Photo,
        }
    }
    /// The large photo shows: Preview, or full screen.
    fn large(&self) -> bool {
        self.state.view == 3 || self.state.full
    }
    /// The file chosen is a DICOM file.
    fn dicom(&self) -> bool {
        DICOM
            .iter()
            .any(|extension| self.state.format.eq_ignore_ascii_case(extension))
    }

    /// Every feature `needs` names is offered here.
    fn offers(&self, needs: Needs) -> bool {
        let s = self.system;
        (!needs.chooser || s.chooser)
            && (!needs.open_with || s.open_with)
            && (!needs.reveal || s.reveal)
            && (!needs.trash || s.trash)
            && (!needs.send || s.send)
            && (!needs.background || s.background)
            && (!needs.hex || s.hex)
            && (!needs.web || s.web)
            && (!needs.print || s.print)
            && (!needs.scanner || s.scanner)
            && (!needs.associations || s.associations)
    }
}

/// The endings of DICOM files; `media::dicom::EXTENSIONS`, which a test compares, reads them.
const DICOM: [&str; 2] = ["dcm", "dicom"];

/// The kinds of file a menu tells apart.
#[derive(Clone, Copy, PartialEq, Eq)]
enum File {
    Photo,
    Video,
    Track,
    Book,
    Pdf,
}

/// Whether `e` makes sense for the file chosen: the rows that work on a picture are for photos,
/// and turning and saving the turn also for a video; any other row fits every file.
fn fits(e: &Entry, s: &Situation) -> bool {
    let file = s.file();
    match e.command {
        // A video turns, and the turn is saved; it has no other step of Image.
        Command::Rotate
        | Command::RotateLeft
        | Command::RotateRight
        | Command::RotateHalf
        | Command::SaveOver
        | Command::SaveCopy => matches!(file, File::Photo | File::Video),
        Command::EditPhoto
        | Command::Print
        | Command::SetBackground
        | Command::ConvertOne
        | Command::JoinImages
        | Command::Compare
        | Command::Clean => file == File::Photo,
        // Copy image copies the file of anything but one photo, which has both rows.
        Command::CopyFile => {
            file == File::Photo && (s.state.marked < 2 && !s.state.aside || s.state.workspace == 1)
        }
        Command::VideoFrame => file == File::Video && s.video_plays,
        // Of the files the batch acts on, whichever is chosen.
        Command::BatchTurnVideos => s.state.videos > 0,
        Command::BatchRotate => s.batch() > s.state.videos,
        // A PDF is read into a searchable copy; other books, tracks and videos have no text to
        // read here.
        Command::RecognizeText => matches!(file, File::Photo | File::Pdf),
        Command::CompressPdf | Command::PdfPages => file == File::Pdf,
        Command::PhotosPdf | Command::Measure => file == File::Photo,
        // Only a grey scan has values to bring into view, and only a CT's mean tissues.
        Command::ScanContrast
        | Command::ContrastFile
        | Command::ContrastWhole
        | Command::ContrastDrag => file == File::Photo && s.scan,
        Command::ContrastBone
        | Command::ContrastLung
        | Command::ContrastBrain
        | Command::ContrastSoft => file == File::Photo && s.scan && s.hounsfield,
        Command::ThreePlanes => file == File::Photo && s.body,
        // Only a DICOM file names a patient.
        Command::WithoutPatient | Command::BatchWithoutPatient => file == File::Photo && s.dicom(),
        // A video's face is looked for in the frame shown.
        #[cfg(feature = "faces")]
        Command::FindFace => matches!(file, File::Photo | File::Video),
        // The person's own signatures, which a PDF takes too.
        Command::Signature => true,
        // StegoCode hides in JPEG photos only.
        Command::HideInStegocode => {
            file == File::Photo
                && matches!(s.state.format.to_ascii_uppercase().as_str(), "JPEG" | "JPG")
        }
        // The rest of Image works on a photo's picture and metadata.
        _ if image::ENTRIES.iter().any(|i| i.command == e.command) => file == File::Photo,
        _ => true,
    }
}

/// When a row can run, or is ticked.
type Rule = fn(&Situation) -> bool;
/// What a command does; it runs only when its `enabled` rule holds.
type Action = fn(&Main, &Situation);

fn always(_: &Situation) -> bool {
    true
}
fn never(_: &Situation) -> bool {
    false
}
fn in_viewer(s: &Situation) -> bool {
    s.viewer()
}
/// A photo is selected in the viewer or the editor: not in Compare or on Join images' canvas.
fn with_photo(s: &Situation) -> bool {
    s.photo() && matches!(s.state.workspace, 0 | 1)
}
/// A video is selected, whose turn the row makes or saves.
fn video(s: &Situation) -> bool {
    s.viewer() && s.photo() && s.file() == File::Video
}
fn viewer_photo(s: &Situation) -> bool {
    s.viewer() && s.photo()
}
/// A file that can be copied is chosen: one of the list that shows, or the photo being edited.
fn copied(s: &Situation) -> bool {
    listed_photo(s) || with_photo(s) && s.state.workspace == 1
}
/// A photo is selected in the list that shows, or full screen: not behind albums, tags, a book
/// or a track.
fn listed_photo(s: &Situation) -> bool {
    viewer_photo(s) && (s.state.browse == 0 || s.state.full)
}
fn idle(_: &Main, _: &Situation) {}

/// One command.
#[derive(Clone, Copy, Debug)]
struct Entry {
    command: Command,
    title: &'static str,
    kind: Kind,
    keys: &'static [Chord],
    needs: Needs,
    enabled: Rule,
    checked: Rule,
    run: Action,
    status: Status,
    /// The command's text in Help → Manual and docs/FEATURES.md.
    help: Help,
}

impl Entry {
    /// A built command with no keys or needs, that runs nothing: the start of each entry.
    const fn new(command: Command, title: &'static str) -> Self {
        Self {
            command,
            title,
            kind: Kind::Run,
            keys: &[],
            needs: Needs::NOTHING,
            enabled: always,
            checked: never,
            run: idle,
            status: Status::Ready,
            help: Help::Text(""),
        }
    }
    /// A submenu row: it can open when one of its rows can run.
    const fn submenu(command: Command, title: &'static str) -> Self {
        Self {
            kind: Kind::Submenu,
            ..Self::new(command, title)
        }
    }
    fn ready(&self) -> bool {
        self.status == Status::Ready
    }
}

/// Every entry, group by group.
fn entries() -> impl Iterator<Item = &'static Entry> {
    GROUPS.into_iter().flatten()
}

/// The entry of a command.
fn entry(command: Command) -> Option<&'static Entry> {
    entries().find(|e| e.command == command)
}

/// Whether the row of `e` shows at all: its system features are offered here.
fn shown(e: &Entry, s: &Situation) -> bool {
    s.offers(e.needs)
}

/// Whether `e` can run now; a submenu when one of its rows can. A missing system feature only
/// hides the rows (`shown`): a button or a key of such a command still runs it, and the platform
/// module says that the feature is missing here.
fn can(e: &Entry, s: &Situation) -> bool {
    if !e.ready() || !fits(e, s) {
        return false;
    }
    match e.kind {
        Kind::Submenu => rows_of(Slot::Sub(e.command)).any(|(child, _, _)| can(child, s)),
        Kind::Run | Kind::Filled(_) => (e.enabled)(s),
    }
}

/// The rows of a list as `layout` orders them, each with its entry and its group's number.
fn rows_of(slot: Slot) -> impl Iterator<Item = (&'static Entry, &'static Row, usize)> {
    layout::LAYOUT
        .iter()
        .filter(move |list| list.slot == slot)
        .flat_map(|list| list.groups.iter().enumerate())
        .flat_map(|(group, rows)| rows.iter().map(move |row| (row, group)))
        .filter_map(|(row, group)| entry(row.command).map(|e| (e, row, group)))
}

/// The keys a row shows: its own in the layout, the entry's first chord, or for StegoCode the
/// sequence Settings recorded.
fn keys_text(e: &Entry, row: &Row, s: &Situation) -> SharedString {
    if e.command == Command::Stegocode {
        return s.state.stegocode_keys.clone();
    }
    match (row.keys, e.keys.first()) {
        (Some(text), _) => text.into(),
        (None, Some(chord)) => chord.text().into(),
        (None, None) => SharedString::new(),
    }
}

/// The title a row shows now.
fn title(e: &Entry, row: &Row, s: &Situation) -> SharedString {
    if e.command == Command::ToggleStar && s.state.starred {
        return "Remove from favorites".into();
    }
    if e.command == Command::RecognizeText && s.file() == File::Pdf {
        return "Make searchable PDF…".into();
    }
    if e.command == Command::CopyImage {
        return match s.file() {
            // The editor's own photo, whichever others are marked in the list.
            _ if s.state.workspace == 1 => e.title,
            _ if s.state.marked > 1 => "Copy files",
            _ if s.state.aside => "Copy file",
            File::Photo => e.title,
            File::Video => "Copy video",
            File::Track => "Copy track",
            File::Book | File::Pdf => "Copy book",
        }
        .into();
    }
    if s.file() == File::Video {
        match e.command {
            Command::Rotate => return "Rotate".into(),
            Command::SaveCopy => return "Save as…".into(),
            _ => {}
        }
    }
    if s.music
        && let Some(title) = playlist_title(e.command, s)
    {
        return title.into();
    }
    row.title.unwrap_or(e.title).into()
}

/// What a row about an album says on the Music shelf.
fn playlist_title(command: Command, s: &Situation) -> Option<&'static str> {
    Some(match command {
        // From the photos a new album is one of photos, whatever the shelf.
        Command::NewAlbum if s.state.browse != 0 => "New playlist…",
        Command::OpenAlbum => "Open playlist",
        Command::DeleteAlbum => "Delete playlist…",
        Command::RenameAnAlbum => "Rename playlist",
        Command::MoveAnAlbum => "Move playlist to a collection",
        Command::MergeAnAlbum => "Merge playlist into",
        Command::DeleteAnAlbum => "Delete playlist",
        _ => return None,
    })
}

fn item(e: &Entry, row: &Row, s: &Situation, rule: bool) -> MenuItem {
    MenuItem {
        command: e.command,
        text: title(e, row, s),
        keys: keys_text(e, row, s),
        enabled: can(e, s),
        checked: e.kind == Kind::Run && (e.checked)(s),
        rule,
        sub: e.kind != Kind::Run,
        a: -1,
        b: -1,
    }
}

/// The rows of a list as the window shows them now: hidden rows left out, and rows of a moment
/// while they cannot run; a rule above the first row of each group after the first.
fn rows(slot: Slot, s: &Situation) -> Vec<MenuItem> {
    let mut items = Vec::new();
    let mut group = None;
    let showing = |(e, row, _): &(&Entry, &Row, usize)| {
        shown(e, s)
            && fits(e, s)
            && (!row.of_the_moment || can(e, s))
            && (!row.for_video || s.file() == File::Video)
    };
    for (e, row, number) in rows_of(slot).filter(showing) {
        let rule = group.is_some_and(|g| g != number);
        group = Some(number);
        items.push(item(e, row, s, rule));
    }
    items
}

/// A row that only says something, such as "No programs found".
fn note(text: &str) -> MenuItem {
    MenuItem {
        command: Command::OpenWith,
        text: text.into(),
        enabled: false,
        a: -1,
        b: -1,
        ..MenuItem::default()
    }
}

fn pick(command: Command, text: SharedString, a: i32, b: i32, sub: bool) -> MenuItem {
    MenuItem {
        command,
        text,
        enabled: true,
        sub,
        a,
        b,
        ..MenuItem::default()
    }
}

fn index(i: usize) -> i32 {
    i32::try_from(i).unwrap_or(i32::MAX)
}

/// The rows of a filled submenu, from the window's lists. `a` is the chosen collection where the
/// Add to album menu shows the albums of one.
fn filled(ui: &Main, fill: Fill, a: i32) -> Vec<MenuItem> {
    match fill {
        Fill::OpenWith => {
            let apps = ui.get_open_with_apps();
            if apps.row_count() == 0 {
                return vec![note("No programs found")];
            }
            apps.iter()
                .enumerate()
                .map(|(i, name)| pick(Command::OpenWith, name, index(i), -1, false))
                .collect()
        }
        Fill::SendTo => send_rows(ui),
        Fill::Recent => recent_rows(ui, a),
        Fill::AddToAlbum => album_rows(ui, a),
        Fill::PlaceAlbum => {
            let organizer = ui.global::<Organizer>();
            let mut items: Vec<_> = organizer
                .get_places()
                .iter()
                .enumerate()
                .map(|(k, name)| pick(Command::PlaceAlbum, name, index(k), -1, false))
                .collect();
            let mut none = pick(Command::PlaceAlbum, "No collection".into(), -1, -1, false);
            none.rule = true;
            items.push(none);
            items
        }
        Fill::MergeAlbum => {
            let names = ui.global::<Organizer>().get_partners();
            if names.row_count() == 0 {
                return vec![note("No other album on this shelf")];
            }
            names
                .iter()
                .enumerate()
                .map(|(k, name)| pick(Command::MergeAlbum, name, index(k), -1, false))
                .collect()
        }
        Fill::MergeCollection => {
            let mut items: Vec<_> = ui
                .global::<Organizer>()
                .get_joins()
                .iter()
                .enumerate()
                .map(|(k, name)| pick(Command::MergeCollection, name, index(k), -1, false))
                .collect();
            let mut new = pick(
                Command::MergeCollection,
                "A new “Merged collection”".into(),
                -1,
                -1,
                false,
            );
            new.rule = !items.is_empty();
            items.push(new);
            items
        }
        Fill::Album(row, act) => listed(ui, row, act, false, a),
        Fill::Collection(row, act) => listed(ui, row, act, true, a),
    }
}

/// The albums (or collections) of the shelf as rows of `row`; with `chosen` at 0 or above, the
/// list `act` opens for that one.
fn listed(ui: &Main, row: Command, act: Command, collections: bool, chosen: i32) -> Vec<MenuItem> {
    let organizer = ui.global::<Organizer>();
    let list = match entry(act).map(|e| e.kind) {
        Some(Kind::Filled(fill)) => Some(fill),
        _ => None,
    };
    if let (Some(fill), true) = (list, chosen >= 0) {
        if !organizer.invoke_library_choose(collections, chosen) {
            return vec![note("It is no longer there")];
        }
        return filled(ui, fill, -1);
    }
    let names = organizer.invoke_library_list(collections);
    if names.row_count() == 0 {
        return vec![note(match (collections, organizer.get_music_shelf()) {
            (true, _) => "No collections on this shelf yet",
            (false, true) => "No playlists yet",
            (false, false) => "No albums on this shelf yet",
        })];
    }
    names
        .iter()
        .enumerate()
        .map(|(i, name)| pick(row, name, index(i), -1, list.is_some()))
        .collect()
}

/// The recent folders and photos, then Clear list; one that is gone opens a submenu with Remove
/// from list, which `entry` at 0 or above shows.
fn recent_rows(ui: &Main, entry: i32) -> Vec<MenuItem> {
    if entry >= 0 {
        return vec![pick(
            Command::ClearRecent,
            "Remove from list".into(),
            entry,
            -1,
            false,
        )];
    }
    let names = ui.invoke_recent_files();
    if names.row_count() == 0 {
        return vec![note("Nothing opened yet")];
    }
    let mut rows: Vec<_> = names
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let i = index(i);
            if ui.invoke_recent_gone(i) {
                pick(
                    Command::Recent,
                    format!("{name} (not found)").into(),
                    i,
                    -1,
                    true,
                )
            } else {
                pick(Command::Recent, name, i, -1, false)
            }
        })
        .collect();
    let mut clear = pick(Command::ClearRecent, "Clear list".into(), -1, -1, false);
    clear.rule = true;
    rows.push(clear);
    rows
}

/// Send to's targets once the look for them has ended, then Another folder….
fn send_rows(ui: &Main) -> Vec<MenuItem> {
    let system = ui.global::<System>();
    let mut items = Vec::new();
    if system.get_looking() {
        items.push(note("Looking for programs and drives…"));
    } else {
        let targets = system.get_targets();
        if targets.row_count() == 0 {
            items.push(note("No programs or drives found"));
        }
        items.extend(
            targets
                .iter()
                .enumerate()
                .map(|(i, name)| pick(Command::SendTo, name, index(i), -1, false)),
        );
    }
    let s = Situation::read(ui);
    if let Some(folder) = entry(Command::SendFolder).filter(|e| shown(e, &s)) {
        let mut row = pick(Command::SendFolder, folder.title.into(), -1, -1, false);
        row.rule = true;
        items.push(row);
    }
    items
}

/// The Add to album menu: each collection (its albums one level down), the loose albums and New
/// album…; with `collection` at 0 or above, the albums of that collection and New album… or New
/// category….
fn album_rows(ui: &Main, collection: i32) -> Vec<MenuItem> {
    let organizer = ui.global::<Organizer>();
    let picks = organizer.get_picks();
    if let Some(chosen) = usize::try_from(collection)
        .ok()
        .and_then(|k| picks.row_data(k))
    {
        let albums = chosen.albums;
        let mut items: Vec<_> = albums
            .iter()
            .enumerate()
            .map(|(j, name)| pick(Command::AddToAlbum, name, collection, index(j), false))
            .collect();
        let text = if chosen.favorites {
            "New category…"
        } else {
            "New album…"
        };
        let mut new = pick(Command::NewAlbum, text.into(), collection, -1, false);
        new.rule = albums.row_count() > 0;
        items.push(new);
        return items;
    }
    let mut items: Vec<_> = picks
        .iter()
        .enumerate()
        .map(|(k, p)| pick(Command::AddToAlbum, p.name, index(k), -1, true))
        .collect();
    let loose = organizer.get_loose();
    let first_loose = items.len();
    items.extend(
        loose
            .iter()
            .enumerate()
            .map(|(j, name)| pick(Command::AddToAlbum, name, -1, index(j), false)),
    );
    if first_loose > 0
        && let Some(row) = items.get_mut(first_loose)
    {
        row.rule = true;
    }
    let mut new = pick(Command::NewAlbum, "New album…".into(), -1, -1, false);
    new.rule = true;
    items.push(new);
    items
}

/// The rows of the submenu a row opens: a filled list, a collection's albums, or the rows
/// `layout` lists for that submenu.
fn submenu(ui: &Main, row: &MenuItem) -> Vec<MenuItem> {
    let s = Situation::read(ui);
    match entry(row.command).map(|e| e.kind) {
        Some(Kind::Filled(fill)) => filled(ui, fill, row.a),
        _ => rows(Slot::Sub(row.command), &s),
    }
}

/// The height of a menu of `rows` as `ui/common/menus.slint` draws it: padding of 6 above and
/// below, rows of 28 and rules of 9.
fn height(rows: &[MenuItem]) -> f32 {
    rows.iter()
        .map(|row| if row.rule { 37.0 } else { 28.0 })
        .sum::<f32>()
        + 12.0
}

/// Runs a command when it can run now; false when it cannot.
fn run(ui: &Main, command: Command) -> bool {
    let s = Situation::read(ui);
    match entry(command) {
        Some(e) if can(e, &s) => {
            (e.run)(ui, &s);
            true
        }
        _ => false,
    }
}

/// Carries out a row chosen in a menu: a filled row with its indexes, else its command.
fn choose(ui: &Main, row: &MenuItem) {
    // An album or a collection of Library's lists: its command then acts on it.
    if row.a >= 0
        && let Some(Kind::Filled(fill)) = entry(row.command).map(|e| e.kind)
        && let Some((collection, act)) = match fill {
            Fill::Album(_, act) => Some((false, act)),
            Fill::Collection(_, act) => Some((true, act)),
            _ => None,
        }
    {
        if ui
            .global::<Organizer>()
            .invoke_library_choose(collection, row.a)
        {
            run(ui, act);
        }
        return;
    }
    match row.command {
        Command::OpenWith => ui.invoke_open_app(row.a),
        Command::SendTo => ui.global::<System>().invoke_hand_to(row.a),
        Command::Recent => ui.invoke_open_recent(row.a),
        Command::ClearRecent if row.a >= 0 => ui.invoke_forget_recent(row.a),
        Command::AddToAlbum
        | Command::NewAlbum
        | Command::PlaceAlbum
        | Command::MergeAlbum
        | Command::MergeCollection => {
            let organizer = ui.global::<Organizer>();
            organizer.set_choice_collection(row.a);
            organizer.set_choice_album(row.b);
            run(ui, row.command);
        }
        command => {
            run(ui, command);
        }
    }
}

/// A key press runs the command whose keys it is, when that command can run now. A press with
/// Shift that is no command's chord counts as the same press without Shift, so Ctrl+Shift+Q
/// still quits and Shift+F11 still goes full screen.
fn key(ui: &Main, text: &str, mods: keys::Mods) -> bool {
    let letter = latin(text);
    let s = Situation::read(ui);
    let chosen = |mods| {
        entries().find(|e| e.keys.iter().any(|k| k.matches(text, &letter, mods)) && can(e, &s))
    };
    let found = chosen(mods).or_else(|| {
        let bound = entries().any(|e| e.keys.iter().any(|k| k.matches(text, &letter, mods)));
        (mods.shift && !bound)
            .then(|| {
                chosen(keys::Mods {
                    shift: false,
                    ..mods
                })
            })
            .flatten()
    });
    found.is_some_and(|e| {
        (e.run)(ui, &s);
        true
    })
}

/// The slots the window opens by number: 1 to 7 the menus of the menu bar, 8 a photo's menu,
/// 9 an album's, 10 a collection's, 11 the sort choices beside the search field, 12 the title's
/// menu, 13 the group choices, 14 a scan's contrast. The numbers are written once more in `MenuRows` (ui/common/menus.slint).
fn slot(number: i32) -> Option<Slot> {
    Some(match number {
        1 => Slot::Menu(Menu::File),
        2 => Slot::Menu(Menu::Edit),
        3 => Slot::Menu(Menu::View),
        4 => Slot::Menu(Menu::Image),
        5 => Slot::Menu(Menu::Tools),
        6 => Slot::Menu(Menu::Help),
        7 => Slot::Menu(Menu::Library),
        8 => Slot::Photo,
        9 => Slot::Album,
        10 => Slot::Collection,
        11 => Slot::Sub(Command::SortBy),
        12 => Slot::Title,
        13 => Slot::Sub(Command::GroupBy),
        14 => Slot::Sub(Command::ScanContrast),
        _ => return None,
    })
}

fn model(items: Vec<MenuItem>) -> ModelRc<MenuItem> {
    ModelRc::new(VecModel::from(items))
}

/// Connects the window's menus to the registry: a menu, a submenu or a last level asks for its
/// rows as it opens, and a chosen row comes back here.
pub(crate) fn wire(ui: &Main) {
    ui.set_stegocode_built(cfg!(feature = "stegocode"));
    fill_choices(ui);
    let menus = ui.global::<MenuRows>();
    let weak = ui.as_weak();
    menus.on_open_menu(move |number| {
        if let (Some(ui), Some(slot)) = (weak.upgrade(), slot(number)) {
            let rows = rows(slot, &Situation::read(&ui));
            let menus = ui.global::<MenuRows>();
            menus.set_top_height(height(&rows));
            menus.set_top(model(rows));
            // No submenu of the new menu is open yet; Open folder opens none.
            menus.set_open(Command::OpenFolder);
        }
    });
    let weak = ui.as_weak();
    menus.on_open_sub(move |row| {
        if let Some(ui) = weak.upgrade() {
            // Send to looks for its targets again each time it opens.
            if row.command == Command::SendTo {
                ui.global::<System>().invoke_targets_wanted();
            }
            ui.global::<MenuRows>().set_sub(model(submenu(&ui, &row)));
            ui.global::<MenuRows>().set_open(row.command);
        }
    });
    let weak = ui.as_weak();
    menus.on_open_leaf(move |row| {
        if let Some(ui) = weak.upgrade() {
            ui.global::<MenuRows>().set_leaf(model(submenu(&ui, &row)));
        }
    });
    let weak = ui.as_weak();
    menus.on_chosen(move |row| {
        if let Some(ui) = weak.upgrade() {
            choose(&ui, &row);
        }
    });
    let weak = ui.as_weak();
    ui.on_run(move |command| {
        if let Some(ui) = weak.upgrade() {
            run(&ui, command);
        }
    });
    let weak = ui.as_weak();
    // No command uses the Meta key, so a press with it is left to the system.
    ui.on_command_key(move |text, ctrl, alt, shift, meta| {
        !meta
            && weak
                .upgrade()
                .is_some_and(|ui| key(&ui, &text, keys::Mods { ctrl, alt, shift }))
    });
}

/// The titles of a list of commands.
fn titles(commands: &[Command]) -> ModelRc<SharedString> {
    let names: Vec<SharedString> = commands
        .iter()
        .map(|c| entry(*c).map_or("", |e| e.title).into())
        .collect();
    ModelRc::new(VecModel::from(names))
}

/// A title as the keyboard shortcuts list it, without the dots that promise a dialog.
fn action(title: &str) -> SharedString {
    title.trim_end_matches('…').into()
}

/// The keys the window itself handles, outside the registry (`navigate` in ui/app.slint), for
/// the list of shortcuts.
const NAVIGATION: [(&str, &str); 7] = [
    ("Arrow keys", "Previous or next photo"),
    ("Home, End", "First or last photo"),
    ("Enter", "Open the photo in Preview"),
    ("Space", "Pause or play the slideshow"),
    ("Esc", "Leave full screen or the slideshow"),
    (
        "Ctrl+click, Shift+click",
        "Add or take out a photo, select a run",
    ),
    ("Alt+F, E, V, L, I, T, H", "Open a menu"),
];

/// The parts of the list of shortcuts: the menus of the menu bar, then a photo's menu.
const KEY_SECTIONS: [(Slot, &str); 8] = [
    (Slot::Menu(Menu::File), "File"),
    (Slot::Menu(Menu::Edit), "Edit"),
    (Slot::Menu(Menu::View), "View"),
    (Slot::Menu(Menu::Library), "Library"),
    (Slot::Menu(Menu::Image), "Image"),
    (Slot::Menu(Menu::Tools), "Tools"),
    (Slot::Menu(Menu::Help), "Help"),
    (Slot::Photo, "A photo's menu"),
];

/// Every key of the registry, part by part, then the window's own keys.
fn key_rows() -> Vec<KeyRow> {
    let heading = |text: &str| KeyRow {
        key: SharedString::new(),
        action: text.into(),
        heading: true,
    };
    let row = |key: SharedString, action: SharedString| KeyRow {
        key,
        action,
        heading: false,
    };
    let mut rows = Vec::new();
    for (section, name) in KEY_SECTIONS {
        rows.push(heading(name));
        for e in entries().filter(|e| e.ready() && !e.keys.is_empty() && home(e) == Some(section)) {
            let keys: Vec<String> = e.keys.iter().map(Chord::text).collect();
            rows.push(row(keys.join(", ").into(), action(e.title)));
        }
    }
    rows.push(heading("Moving around"));
    rows.extend(
        NAVIGATION
            .iter()
            .map(|(key, what)| row((*key).into(), (*what).into())),
    );
    rows
}

/// The part of the list of shortcuts an entry belongs to: the menu of the menu bar that holds its
/// row or its submenu's row, else a photo's menu.
fn home(e: &Entry) -> Option<Slot> {
    let lists = || layout::LAYOUT.iter().filter(|list| holds(list, e.command));
    let menu = lists().find_map(|list| match list.slot {
        Slot::Menu(menu) => Some(Slot::Menu(menu)),
        Slot::Sub(parent) => entry(parent).and_then(home),
        _ => None,
    });
    menu.or_else(|| {
        lists()
            .any(|list| list.slot == Slot::Photo)
            .then_some(Slot::Photo)
    })
}

/// Whether a list has a row of this command.
fn holds(list: &layout::Layout, command: Command) -> bool {
    list.groups
        .iter()
        .flat_map(|rows| rows.iter())
        .any(|row| row.command == command)
}

/// The lists the window shows outside the menus: the names and commands of the sort orders, the
/// Group choice, the Albums list's Sort choice and the keyboard shortcuts.
fn fill_choices(ui: &Main) {
    let choices = ui.global::<Choices>();
    choices.set_sorts(titles(&view::SORTS));
    choices.set_sort_commands(ModelRc::new(VecModel::from(view::SORTS.to_vec())));
    let groups: Vec<SharedString> = rows_of(Slot::Choice(Command::GroupBy))
        .map(|(e, row, _)| row.title.unwrap_or(e.title).into())
        .collect();
    choices.set_groups(ModelRc::new(VecModel::from(groups)));
    choices.set_album_sorts(titles(&view::ALBUM_SORTS));
    choices.set_keys(ModelRc::new(VecModel::from(key_rows())));
    let manual: Vec<ManualRow> = manual::rows()
        .into_iter()
        .map(|(level, text)| ManualRow {
            level,
            text: text.into(),
        })
        .collect();
    choices.set_manual(ModelRc::new(VecModel::from(manual)));
}

/// Send to's targets changed: the open Send to submenu shows them.
pub(crate) fn targets_changed(ui: &Main) {
    let menus = ui.global::<MenuRows>();
    if menus.get_open() == Command::SendTo {
        menus.set_sub(model(send_rows(ui)));
        menus.set_refreshed(menus.get_refreshed().wrapping_add(1));
    }
}

#[cfg(test)]
#[path = "commands/tests.rs"]
mod tests;
