//! Browse and organizing: what the main area lists, favorites, albums and collections. The
//! library's organizer carries these commands out (`Organizer.act`).
use super::keys::{Key, alt, plain};
use super::{Command, Entry, Fill, Help, Kind, Main, Needs, in_viewer, viewer_photo};
use slint::ComponentHandle;

/// Hands a command to the library's organizer.
fn organize(ui: &Main, command: Command) {
    ui.global::<super::Organizer>().invoke_act(command);
}

/// A row of Library that opens the shelf's albums or collections: the command `act` then acts on
/// the one chosen.
macro_rules! library {
    ($command:ident, $title:literal, $list:ident, $act:ident) => {
        Entry {
            kind: Kind::Filled(Fill::$list(Command::$command, Command::$act)),
            enabled: in_viewer,
            help: Help::With(Command::RenameAnAlbum),
            ..Entry::new(Command::$command, $title)
        }
    };
}

pub(super) const ENTRIES: &[Entry] = &[
    Entry {
        help: Help::With(Command::BrowsePhotos),
        ..Entry::submenu(Command::GoTo, "Go to")
    },
    Entry {
        kind: Kind::Filled(Fill::Album(
            Command::RenameAnAlbum,
            Command::AlbumProperties,
        )),
        enabled: in_viewer,
        help: Help::Text(
            "Library manages the albums and collections of the shelf shown (Photos, Video, Music \
             or Books; on Music the albums are called playlists): New makes one, and Rename, \
             Move to a collection, Merge into and Delete each open the list of them to choose \
             the one to change. The same commands are in the menu of a right click on an album \
             or a collection, and under Album… and Collection… above one shown.",
        ),
        ..Entry::new(Command::RenameAnAlbum, "Rename album")
    },
    library!(MoveAnAlbum, "Move album to a collection", Album, PlaceAlbum),
    library!(MergeAnAlbum, "Merge album into", Album, MergeAlbum),
    library!(DeleteAnAlbum, "Delete album", Album, DeleteAlbum),
    library!(
        RenameACollection,
        "Rename collection",
        Collection,
        RenameCollection
    ),
    library!(
        MergeACollection,
        "Merge collection into",
        Collection,
        MergeCollection
    ),
    library!(
        DeleteACollection,
        "Delete collection",
        Collection,
        DeleteCollection
    ),
    Entry {
        keys: &[alt(Key::Symbol('1'))],
        enabled: in_viewer,
        checked: |s| s.viewer() && s.state.browse == 0,
        run: |ui, _| organize(ui, Command::BrowsePhotos),
        help: Help::Text(
            "Library, Go to lists the albums, the collections, the tags or the dates of the \
             listed photos in place of the photos (Alt+1 to Alt+5); Esc goes back to them. The dates form a tree of \
             years, months and days that opens as far as you like. A click on a row shows its \
             photos.",
        ),
        ..Entry::new(Command::BrowsePhotos, "Photos")
    },
    Entry {
        keys: &[alt(Key::Symbol('2'))],
        enabled: in_viewer,
        checked: |s| s.viewer() && s.state.browse == 1,
        run: |ui, _| organize(ui, Command::BrowseAlbums),
        help: Help::With(Command::BrowsePhotos),
        ..Entry::new(Command::BrowseAlbums, "Albums")
    },
    Entry {
        keys: &[alt(Key::Symbol('3'))],
        enabled: in_viewer,
        checked: |s| s.viewer() && s.state.browse == 2,
        run: |ui, _| organize(ui, Command::BrowseCollections),
        help: Help::With(Command::BrowsePhotos),
        ..Entry::new(Command::BrowseCollections, "Collections")
    },
    Entry {
        keys: &[alt(Key::Symbol('4'))],
        enabled: in_viewer,
        checked: |s| s.viewer() && s.state.browse == 3,
        run: |ui, _| organize(ui, Command::BrowseTags),
        help: Help::With(Command::BrowsePhotos),
        ..Entry::new(Command::BrowseTags, "Tags")
    },
    Entry {
        keys: &[alt(Key::Symbol('5'))],
        enabled: in_viewer,
        checked: |s| s.viewer() && s.state.browse == 4,
        run: |ui, _| organize(ui, Command::BrowseDates),
        help: Help::With(Command::BrowsePhotos),
        ..Entry::new(Command::BrowseDates, "Dates")
    },
    #[cfg(feature = "faces")]
    Entry {
        keys: &[alt(Key::Symbol('7'))],
        enabled: in_viewer,
        checked: |s| s.viewer() && s.state.browse == 5,
        run: |ui, _| organize(ui, Command::BrowsePeople),
        help: Help::Text(
            "Library, Go to, People (Alt+7) finds the faces in the listed photos on this computer and \
             groups them into people, the person with the most photos first; a click on a \
             person shows their photos. The first time, Tools, Face models… fetches the two \
             model files it needs. What Medley learns of each face stays in \
             ~/.local/share/medley/faces.txt for this account alone, so a photo is read once \
             while it stays the same; Forget faces in Tools, Face models… deletes it. Above a \
             person's photos, or the photos Find photos with this face shows, Name… gives the \
             person a first and last name, a comment and tags, on the photos marked or every \
             one shown; the name stays in people.txt beside the albums, never in the photos, \
             so People lists the person by name, recognizes them in other photos, and the \
             search box finds their photos by it. A name someone has already joins the two; \
             Rename… changes it, Take out takes the photos marked, or the one selected, out of \
             the person, to show apart and be named as someone else, and Forget name, clicked \
             twice, forgets it.",
        ),
        ..Entry::new(Command::BrowsePeople, "People")
    },
    Entry {
        keys: &[alt(Key::Symbol('6'))],
        enabled: in_viewer,
        checked: |s| s.viewer() && s.state.browse == 6,
        run: |ui, _| organize(ui, Command::BrowseMap),
        help: Help::Text(
            "Library, Go to, Map (Alt+6) shows where the listed photos were taken, from their GPS \
             positions, as numbered marks; marks close together join, and a click on one shows \
             its photos; it follows the search and filters. Drag to move, the wheel or the + and \
             − buttons to zoom, and ⤢ fits every photo. The map is a plain grid until you allow \
             its streets and coast lines from OpenStreetMap's servers, in the map or in \
             Settings; those servers then learn which part of the world is shown, and the \
             squares are kept a week in ~/.cache/medley/map-tiles.",
        ),
        ..Entry::new(Command::BrowseMap, "Map")
    },
    #[cfg(feature = "music")]
    Entry {
        keys: &[alt(Key::Symbol('8'))],
        enabled: in_viewer,
        checked: |s| s.viewer() && s.state.browse == 7,
        run: |ui, _| organize(ui, Command::BrowseMusic),
        help: Help::Text(
            "Library, Go to, Music (Alt+8) lists the music of the open folder, or of another folder or \
             an M3U playlist, with its title, artist, album and year, in the order Sort \
             chooses. A double click plays a track and the player goes on to the next; it \
             pauses, seeks and sets the volume, and shows the cover. Medley plays MP3, AAC and \
             ALAC (M4A), FLAC, Ogg Vorbis, WAV and AIFF itself and, on Linux, hands the sound \
             to PipeWire or ALSA; a track that cannot play is passed over. Edit tags… saves a \
             copy of the track with new tags; Save playlist… writes a new M3U file. Nothing \
             sounds while StegoCode is open.",
        ),
        ..Entry::new(Command::BrowseMusic, "Music")
    },
    #[cfg(feature = "books")]
    Entry {
        keys: &[alt(Key::Symbol('9'))],
        enabled: in_viewer,
        checked: |s| s.viewer() && s.state.browse == 8,
        run: |ui, _| organize(ui, Command::BrowseBooks),
        help: Help::Text(
            "Library, Go to, Books (Alt+9) lists the PDF, DjVu, comic (CBZ, CBR) and EPUB books of the \
             open folder, or of another folder, and reads one: a double click opens it where \
             reading stopped. The arrow keys and Page Up and Down turn the pages; Bookmark marks \
             the page, and a note can be added to it. Places, bookmarks and notes stay in \
             books.txt beside the albums (by default ~/.local/share/medley) for this account, \
             never in the book, and Export notes… writes them to a new text file. In an EPUB or \
             FB2 the text can be chosen with the mouse; a right click opens the reader's menu: \
             Reading (Chapter, a chapter that scrolls; Pages, screens that fit the reader with \
             no scrolling, turned by the arrow keys, Page Up and Down, Space, the wheel or a \
             click on a side; or Continuous, the book as one scroll, the chapters before and \
             after read in as the one read changes; kept for each book), Copy, Copy as quote \
             (with the author, \
             title and page), Search in the book, Search \
             the web, Look up in Wiktionary and Translate in the browser (in a build that may \
             go online, in the browser, only on a click; the person's language is the one \
             looked up in and translated into), Translate… (the text chosen or the page, in \
             Translate… on this computer, from the book's language), \
             Highlight in yellow, green, blue or pink, Add note… on the text chosen (both kept \
             with the bookmarks, listed beside the page, where a click chooses the text again, \
             and written by Export notes…), Read \
             aloud from there (through Speech Dispatcher, where installed, in the book's \
             language; Voice… chooses among the voices of its synthesizers, RHVoice's sounding \
             most natural, and the speed, kept in Settings), Bookmark or remove \
             the bookmark, Select the page, Go to page…, Contents… (as the book names its \
             chapters), Find… (Ctrl+F, forward and back through the pages), the text's size and \
             a theme (Medley, light, sepia or dark), and Full screen. Sign page… \
             opens your signatures (Image, Signature…) to choose one, or the pad to draw one, \
             and lays it on the page of a PDF shown as a pen writes it: drag it where it \
             belongs and any corner to make it larger or smaller; Signatures…, or Edit… in \
             its right-click menu, changes it or puts another in its place, Remove (also in \
             that menu) or Delete takes it away; then Save signed copy makes \
             the signed PDF, the signature added at the end so every byte of the book stays, \
             and it opens in the reader to look at, not saved yet: Save puts it in the place \
             of the book (which goes to the trash), Save as… where you choose, Discard drops \
             it. A digital signature made before shows \
             the document as changed since; an encrypted, damaged or certified PDF is refused. On Linux, PDF pages are drawn by Poppler, DjVu by \
             DjVuLibre and CBR archives read by unrar, where installed.",
        ),
        ..Entry::new(Command::BrowseBooks, "Books")
    },
    Entry {
        keys: &[plain(Key::Letter('.'))],
        enabled: viewer_photo,
        run: |ui, _| organize(ui, Command::ToggleStar),
        help: Help::Text(
            "The star (.) puts the selected photos into Favorites without a category; pressing \
             it again takes them out of Favorites. All favorites in the Albums list shows every starred \
             photo. The star lives only in Medley's lists, never in files or sidecars.",
        ),
        ..Entry::new(Command::ToggleStar, "Add to favorites")
    },
    Entry {
        kind: Kind::Filled(Fill::AddToAlbum),
        enabled: viewer_photo,
        // Adds to the album `Organizer.choice-collection` and `choice-album` name.
        run: |ui, _| organize(ui, Command::AddToAlbum),
        help: Help::Text(
            "Right-click one or several photos and choose Add to album, then a collection and \
             an album in it, an album that stands alone, or New album. Or drag the chosen \
             photos from the list onto an album or a collection in the side panel: the row \
             under the pointer lights up, and letting go adds them. The photos stay where they \
             are.",
        ),
        ..Entry::new(Command::AddToAlbum, "Add to album")
    },
    Entry {
        enabled: |s| viewer_photo(s) && s.state.in_album,
        run: |ui, _| organize(ui, Command::RemoveFromAlbum),
        help: Help::Text(
            "In an album, or in a collection's own photos, Remove from album takes the selected \
             photos out of it. The files stay.",
        ),
        ..Entry::new(Command::RemoveFromAlbum, "Remove from album")
    },
    Entry {
        needs: Needs::CHOOSER,
        enabled: viewer_photo,
        run: |ui, _| organize(ui, Command::MoveFiles),
        help: Help::Text(
            "Move files to folder moves the selected photos on the disk into a folder you \
             choose, after a list of every move. A name taken in the folder is never replaced, \
             and albums that list the photos follow them.",
        ),
        ..Entry::new(Command::MoveFiles, "Move files to folder…")
    },
    Entry {
        needs: Needs::CHOOSER,
        enabled: in_viewer,
        run: |ui, _| organize(ui, Command::ArrangeCollections),
        help: Help::Text(
            "Library, Arrange files by collections… moves the photos albums list into folders \
             that follow them under a folder you choose, a folder for each collection with one \
             for each of its albums and its own photos beside them, and Albums without a \
             collection for the rest; Favorites \
             are left where they are. A list of every move comes first. A photo in several \
             albums goes with the first and the others follow it; a name taken there is never \
             replaced.",
        ),
        ..Entry::new(Command::ArrangeCollections, "Arrange files by collections…")
    },
    Entry {
        needs: Needs::CHOOSER,
        enabled: |s| s.viewer() && s.state.in_album && s.state.missing > 0,
        run: |ui, _| organize(ui, Command::FindMissing),
        help: Help::Text(
            "Library, Find missing photos… looks in a folder you choose, and in the folders below it, for \
             the album's photos that were moved outside Medley, by their name and size.",
        ),
        ..Entry::new(Command::FindMissing, "Find missing photos…")
    },
    Entry {
        enabled: in_viewer,
        run: |ui, _| organize(ui, Command::NewAlbum),
        help: Help::Text(
            "New album makes an album, from the selected photos when you start it from them. \
             Albums carry categories, which work like tags for albums. A collection holds \
             albums, and Rename… (with the categories) or Rename collection change them later.",
        ),
        ..Entry::new(Command::NewAlbum, "New album…")
    },
    #[cfg(feature = "medical")]
    Entry {
        enabled: |s| s.viewer() && s.photo() && s.dicom(),
        run: |ui, _| organize(ui, Command::AlbumsByPatient),
        help: Help::Text(
            "Library, Albums by patient, shown while a DICOM file is chosen, puts the listed scans, \
             or the marked ones, into an album for each patient they name, all in the \
             collection Patients. Done again with more files it adds what is new. The files stay \
             where they are.",
        ),
        ..Entry::new(Command::AlbumsByPatient, "Albums by patient")
    },
    Entry {
        enabled: in_viewer,
        run: |ui, _| organize(ui, Command::OpenAlbum),
        help: Help::Text(
            "A click on an album, or Open album in its menu, lists its photos wherever they \
             are. Photos that are no longer where the album says show as missing. A collection \
             of photos or videos holds photos of its own too, listed by its first row, Photos \
             in it. Files dropped on the window from the file manager while an album, such a \
             collection or Favorites is open go into it and show at once, kept with no Save: \
             only links are kept and the files stay where they are; a dropped folder gives its \
             own files, and only files of the shelf's kind go in.",
        ),
        ..Entry::new(Command::OpenAlbum, "Open album")
    },
    Entry {
        enabled: in_viewer,
        run: |ui, _| organize(ui, Command::AlbumProperties),
        help: Help::With(Command::NewAlbum),
        ..Entry::new(Command::AlbumProperties, "Rename…")
    },
    Entry {
        kind: Kind::Filled(Fill::PlaceAlbum),
        enabled: in_viewer,
        // Moves the album into the collection `Organizer.choice-collection` names.
        run: |ui, _| organize(ui, Command::PlaceAlbum),
        help: Help::Text(
            "Collection in an album's menu moves the album into a collection, or out of every \
             collection with No collection. Moving an album into Favorites makes it a category \
             there.",
        ),
        ..Entry::new(Command::PlaceAlbum, "Collection")
    },
    Entry {
        kind: Kind::Filled(Fill::MergeAlbum),
        enabled: in_viewer,
        run: |ui, _| organize(ui, Command::MergeAlbum),
        help: Help::Text(
            "Merge into in an album's menu, or under Album… above an album shown, puts the \
             album's photos into another album of its shelf (photos, video, music or books) \
             and deletes the album merged, after asking; the files stay where they are.",
        ),
        ..Entry::new(Command::MergeAlbum, "Merge into")
    },
    Entry {
        kind: Kind::Filled(Fill::MergeCollection),
        enabled: in_viewer,
        run: |ui, _| organize(ui, Command::MergeCollection),
        help: Help::Text(
            "Merge into in a collection's menu, or under Collection… above a collection shown, \
             moves its albums and photos into another collection of its shelf, or into a new \
             one named Merged collection, and deletes the collection merged, after asking; no \
             file changes. Merging more collections into that one gathers them all.",
        ),
        ..Entry::new(Command::MergeCollection, "Merge into")
    },
    Entry {
        enabled: in_viewer,
        run: |ui, _| organize(ui, Command::DeleteAlbum),
        help: Help::Text(
            "Deleting an album or a collection deletes only its list; the photos stay where \
             they are. Favorites cannot be deleted.",
        ),
        ..Entry::new(Command::DeleteAlbum, "Delete album…")
    },
    Entry {
        enabled: in_viewer,
        run: |ui, _| organize(ui, Command::NewCollection),
        help: Help::With(Command::NewAlbum),
        ..Entry::new(Command::NewCollection, "New collection…")
    },
    Entry {
        enabled: in_viewer,
        run: |ui, _| organize(ui, Command::RenameCollection),
        help: Help::With(Command::NewAlbum),
        ..Entry::new(Command::RenameCollection, "Rename collection…")
    },
    Entry {
        enabled: in_viewer,
        run: |ui, _| organize(ui, Command::DeleteCollection),
        help: Help::With(Command::DeleteAlbum),
        ..Entry::new(Command::DeleteCollection, "Delete collection…")
    },
];
