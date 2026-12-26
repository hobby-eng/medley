//! Albums and collections: named lists of references to photos that stay where they are. An album
//! holds photos and carries categories, which work like tags for albums; a collection holds
//! albums and photos of its own, and an album may also stand alone. Nothing here moves, renames or changes a photo.
//! Each album and each collection is one small text file of a [`Store`].
//!
//! Favorites is a collection every store has: its albums are the favorite categories, Travel,
//! Family and Nature at first, and a photo starred without a category waits in a list of its own.
//! A photo in any of them counts as a favorite.
mod search;
mod store;
mod text;
pub use search::{Found, find_again};
pub use store::Store;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

/// Most photos one album holds.
pub const MAX_PHOTOS: usize = 50_000;
/// Most albums a store lists; more files are left unread and counted as skipped.
pub const MAX_ALBUMS: usize = 2_000;
/// Most collections a store lists; more files are left unread and counted as skipped.
pub const MAX_COLLECTIONS: usize = 500;
/// Most categories of one album.
pub const MAX_CATEGORIES: usize = 16;
/// Longest name of an album, a collection or a category, in characters.
pub const MAX_NAME_CHARS: usize = 100;
/// The name of the built-in collection of favorites.
pub const FAVORITES: &str = "Favorites";
/// The favorite categories a new store starts with; more can be added and these deleted.
pub const STARTING_CATEGORIES: [&str; 3] = ["Travel", "Family", "Nature"];

/// Why an album or a collection could not be read, made or changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// Neither `XDG_DATA_HOME` nor `HOME` names a folder for the albums.
    NoFolder,
    /// The system refused to read a file or a folder.
    Unreadable(String),
    /// The system refused to write or remove a file.
    Unwritable(String),
    /// The album or the collection no longer exists.
    Gone,
    /// A name was empty once spaces were trimmed.
    EmptyName,
    /// A name was longer than [`MAX_NAME_CHARS`].
    LongName,
    /// A name held a control character such as a line break.
    ControlInName,
    /// Another album or collection already has this name.
    TakenName(String),
    /// More categories than [`MAX_CATEGORIES`].
    TooManyCategories,
    /// The album would hold more photos than [`MAX_PHOTOS`].
    TooManyPhotos,
    /// The store holds [`MAX_ALBUMS`] albums or [`MAX_COLLECTIONS`] collections already.
    TooMany,
    /// A list's file exists but does not read as an album or a collection; it stays as it is.
    Broken(String),
    /// The list would be larger than a file of the store may be.
    TooLarge,
    /// The folder of the lists belongs to another account or others may write to it.
    NotPrivate(String),
    /// Favorites and its list of starred photos are built in: they are never deleted or renamed.
    BuiltIn,
    /// Only collections of photos and videos hold files of their own beside their albums.
    WrongShelf,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoFolder => write!(f, "No home folder for the albums."),
            Self::Unreadable(why) => write!(f, "Albums could not be read: {why}"),
            Self::Unwritable(why) => write!(f, "Albums could not be saved: {why}"),
            Self::Gone => write!(f, "The album or collection no longer exists."),
            Self::EmptyName => write!(f, "Enter a name."),
            Self::LongName => write!(f, "Names are limited to {MAX_NAME_CHARS} characters."),
            Self::ControlInName => write!(f, "A name cannot hold line breaks or tabs."),
            Self::TakenName(name) => write!(f, "{name} exists already. Choose another name."),
            Self::TooManyCategories => {
                write!(f, "An album has at most {MAX_CATEGORIES} categories.")
            }
            Self::TooManyPhotos => write!(
                f,
                "An album or a collection holds at most {MAX_PHOTOS} photos."
            ),
            Self::TooMany => write!(
                f,
                "Medley keeps at most {MAX_ALBUMS} albums and {MAX_COLLECTIONS} collections."
            ),
            Self::BuiltIn => write!(
                f,
                "{FAVORITES} is built in and cannot be deleted or renamed."
            ),
            Self::WrongShelf => write!(
                f,
                "Only collections of photos and videos hold files of their own."
            ),
            Self::Broken(file) => write!(
                f,
                "{file} does not read as an album or a collection; it stays as it is."
            ),
            Self::TooLarge => write!(f, "The list would be larger than 8 MiB; nothing was saved."),
            Self::NotPrivate(why) => write!(f, "Albums are not used: {why}"),
        }
    }
}

impl std::error::Error for Error {}

/// The name of an album's or a collection's file: 16 random lowercase hexadecimal digits.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Id(String);

impl Id {
    fn random() -> Result<Self, Error> {
        let mut bytes = [0_u8; 8];
        getrandom::fill(&mut bytes).map_err(|e| Error::Unwritable(e.to_string()))?;
        Ok(Self(format!("{:016x}", u64::from_be_bytes(bytes))))
    }

    /// The id that `text` spells, when it is 16 lowercase hexadecimal digits; nothing else may
    /// name a file of the store.
    pub fn parse(text: &str) -> Option<Self> {
        let valid =
            text.len() == 16 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
        valid.then(|| Self(text.to_owned()))
    }

    /// The id of the Favorites collection, and of the album file that holds the photos starred
    /// without a category. A random id equals it with a chance of one in 2^64.
    pub fn favorites() -> Self {
        Self("0".repeat(16))
    }

    /// The id as text, as it appears in file names and collection files.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// One photo of an album: where it was last seen and its size in bytes, by which a photo moved
/// outside Medley is found again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    path: PathBuf,
    size: u64,
}

impl Link {
    /// A photo at an absolute path with its size in bytes.
    pub fn new(path: PathBuf, size: u64) -> Self {
        Self { path, size }
    }

    /// Where the photo was last seen.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The file's size in bytes when it was added or last found.
    pub fn size(&self) -> u64 {
        self.size
    }
}

/// A named list of photos with categories.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Album {
    id: Id,
    name: String,
    /// When the album was made, `YYYY-MM-DD HH:MM` in UTC.
    created: String,
    categories: Vec<String>,
    photos: Vec<Link>,
    /// The shelf the album was made on; an album from before shelves says photos and stands
    /// with its collection.
    media: Media,
    /// Lines Medley does not read, such as broken ones or ones past the limits, written back as
    /// they were so that a save never loses them.
    kept: Vec<String>,
}

impl Album {
    /// The album's file name in the store.
    pub fn id(&self) -> &Id {
        &self.id
    }

    /// The album's name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// When the album was made, `YYYY-MM-DD HH:MM` in UTC; empty when the file does not say.
    pub fn created(&self) -> &str {
        &self.created
    }

    /// The album's categories, in the order given.
    pub fn categories(&self) -> &[String] {
        &self.categories
    }

    /// The photos, in the order they were added.
    pub fn photos(&self) -> &[Link] {
        &self.photos
    }

    /// The folder that holds most of the album's photos; ties go to the first in path order.
    pub fn folder(&self) -> Option<&Path> {
        let mut counts: BTreeMap<&Path, usize> = BTreeMap::new();
        for link in &self.photos {
            if let Some(parent) = link.path.parent() {
                *counts.entry(parent).or_default() += 1;
            }
        }
        let most = counts.values().copied().max()?;
        counts.into_iter().find(|(_, n)| *n == most).map(|(p, _)| p)
    }

    fn text(&self) -> String {
        let mut out = String::from(
            "# Medley album. The photos stay where they are: each photo line holds the size of\n\
             # the file in bytes and its path.\n",
        );
        out.push_str(&format!(
            "name = {}\ncreated = {}\n",
            self.name, self.created
        ));
        for category in &self.categories {
            out.push_str(&format!("category = {category}\n"));
        }
        if self.media != Media::Photos {
            out.push_str(&format!("media = {}\n", self.media.key()));
        }
        write_links(&mut out, &self.photos);
        keep_lines(&mut out, &self.kept);
        out
    }

    /// The album a file holds; `None` when it names no album. Lines it cannot read are kept.
    fn parse(id: Id, source: &str) -> Option<Self> {
        let mut album = Self {
            id,
            name: String::new(),
            created: String::new(),
            categories: Vec::new(),
            photos: Vec::new(),
            media: Media::Photos,
            kept: Vec::new(),
        };
        for (pair, line) in text::entries(source) {
            let read = match pair {
                Some(("name", value)) => {
                    album.name = clean_name(value).ok()?;
                    true
                }
                Some(("media", value)) => match Media::ALL.iter().find(|m| m.key() == value) {
                    Some(media) => {
                        album.media = *media;
                        true
                    }
                    None => false,
                },
                Some(("created", value))
                    if value
                        .bytes()
                        .all(|b| b.is_ascii_digit() || b" -:".contains(&b)) =>
                {
                    album.created = value.chars().take(16).collect();
                    true
                }
                Some(("category", value)) if album.categories.len() < MAX_CATEGORIES => {
                    clean_name(value).map(|c| album.categories.push(c)).is_ok()
                }
                Some(("photo", value)) => read_link(&mut album.photos, value),
                _ => false,
            };
            if !read {
                album.kept.push(line.to_owned());
            }
        }
        (!album.name.is_empty()).then_some(album)
    }

    fn add(&mut self, links: &[Link]) -> Result<usize, Error> {
        add_links(&mut self.photos, links)
    }

    fn remove(&mut self, paths: &[PathBuf]) -> usize {
        remove_links(&mut self.photos, paths)
    }

    fn relink(&mut self, moves: &HashMap<&Path, &Path>) -> usize {
        relink_links(&mut self.photos, moves)
    }
}

/// A list's photo line, `photo = <size> <path>`, read onto `photos`; false when it does not
/// read or the list is full.
fn read_link(photos: &mut Vec<Link>, value: &str) -> bool {
    if photos.len() >= MAX_PHOTOS {
        return false;
    }
    let link = value
        .split_once(' ')
        .and_then(|(size, path)| Some(Link::new(text::decode_path(path)?, size.parse().ok()?)));
    link.map(|l| photos.push(l)).is_some()
}

/// The photo lines of a list.
fn write_links(out: &mut String, photos: &[Link]) {
    for link in photos {
        out.push_str(&format!(
            "photo = {} {}\n",
            link.size,
            text::encode_path(&link.path)
        ));
    }
}

/// Adds the photos a list does not hold yet; returns how many were added.
fn add_links(photos: &mut Vec<Link>, links: &[Link]) -> Result<usize, Error> {
    let mut held: HashSet<PathBuf> = photos.iter().map(|l| l.path.clone()).collect();
    let new: Vec<Link> = links
        .iter()
        .filter(|link| held.insert(link.path.clone()))
        .cloned()
        .collect();
    if photos.len() + new.len() > MAX_PHOTOS {
        return Err(Error::TooManyPhotos);
    }
    let added = new.len();
    photos.extend(new);
    Ok(added)
}

/// Drops the photos at these paths from a list; returns how many were dropped.
fn remove_links(photos: &mut Vec<Link>, paths: &[PathBuf]) -> usize {
    let gone: HashSet<&Path> = paths.iter().map(PathBuf::as_path).collect();
    let before = photos.len();
    photos.retain(|link| !gone.contains(link.path.as_path()));
    before - photos.len()
}

/// Points a list's links at the new paths of moved or renamed photos; returns how many changed.
/// A photo moved onto a path the list holds already is listed once.
fn relink_links(photos: &mut Vec<Link>, moves: &HashMap<&Path, &Path>) -> usize {
    let mut changed = 0;
    for link in photos.iter_mut() {
        if let Some(to) = moves.get(link.path.as_path()) {
            link.path = to.to_path_buf();
            changed += 1;
        }
    }
    if changed > 0 {
        let mut seen = HashSet::new();
        photos.retain(|link| seen.insert(link.path.clone()));
    }
    changed
}

/// The shelves the collections stand on, one for each kind of file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Media {
    #[default]
    Photos,
    Video,
    Music,
    Books,
}

impl Media {
    pub const ALL: [Self; 4] = [Self::Photos, Self::Video, Self::Music, Self::Books];

    /// Whether a file belongs on this shelf: tracks on Music, books on Books, photos and videos
    /// on the others.
    pub fn fits(self, path: &std::path::Path) -> bool {
        let kind = crate::files::kind_of(path);
        match self {
            Self::Music => kind == Some(crate::files::FileKind::Music),
            Self::Books => kind == Some(crate::files::FileKind::Book),
            Self::Photos | Self::Video => matches!(
                kind,
                Some(crate::files::FileKind::Photo | crate::files::FileKind::Video)
            ),
        }
    }

    /// The word of the collection file's `media` line.
    fn key(self) -> &'static str {
        match self {
            Self::Photos => "photos",
            Self::Video => "video",
            Self::Music => "music",
            Self::Books => "books",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Photos => "Photos",
            Self::Video => "Video",
            Self::Music => "Music",
            Self::Books => "Books",
        }
    }

    /// The shelf's place in `ALL`, as the window numbers it.
    pub fn index(self) -> usize {
        Self::ALL.iter().position(|m| *m == self).unwrap_or(0)
    }

    pub fn from_index(index: usize) -> Self {
        Self::ALL.get(index).copied().unwrap_or_default()
    }
}

/// A named list of albums, on one shelf.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Collection {
    id: Id,
    name: String,
    media: Media,
    albums: Vec<Id>,
    /// Photos the collection holds itself, beside its albums.
    photos: Vec<Link>,
    /// Lines Medley does not read, written back as they were.
    kept: Vec<String>,
}

impl Collection {
    /// The collection's file name in the store.
    pub fn id(&self) -> &Id {
        &self.id
    }

    /// The collection's name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The photos the collection holds itself, in the order they were added.
    pub fn photos(&self) -> &[Link] {
        &self.photos
    }

    /// The shelf the collection stands on.
    pub fn media(&self) -> Media {
        self.media
    }

    fn text(&self) -> String {
        let mut out = format!(
            "# Medley collection. Each album line names a file in the albums folder; each photo\n\
             # line holds the size of a file of its own in bytes and its path.\nname = {}\n",
            self.name
        );
        // A collection of photos writes no line, as before shelves were.
        if self.media != Media::Photos {
            out.push_str(&format!("media = {}\n", self.media.key()));
        }
        for album in &self.albums {
            out.push_str(&format!("album = {}\n", album.as_str()));
        }
        write_links(&mut out, &self.photos);
        keep_lines(&mut out, &self.kept);
        out
    }

    fn parse(id: Id, source: &str) -> Option<Self> {
        let mut collection = Self {
            id,
            name: String::new(),
            media: Media::Photos,
            albums: Vec::new(),
            photos: Vec::new(),
            kept: Vec::new(),
        };
        for (pair, line) in text::entries(source) {
            let read = match pair {
                Some(("name", value)) => {
                    collection.name = clean_name(value).ok()?;
                    true
                }
                Some(("media", value)) => match Media::ALL.iter().find(|m| m.key() == value) {
                    Some(media) => {
                        collection.media = *media;
                        true
                    }
                    None => false,
                },
                Some(("album", value)) if collection.albums.len() < MAX_ALBUMS => {
                    match Id::parse(value) {
                        Some(album) if collection.albums.contains(&album) => true,
                        Some(album) => {
                            collection.albums.push(album);
                            true
                        }
                        None => false,
                    }
                }
                Some(("photo", value)) => read_link(&mut collection.photos, value),
                _ => false,
            };
            if !read {
                collection.kept.push(line.to_owned());
            }
        }
        // Favorites stands with the photos, whatever its file says.
        if collection.id == Id::favorites() {
            collection.media = Media::Photos;
        }
        (!collection.name.is_empty()).then_some(collection)
    }
}

/// Everything a store holds, read at one moment.
#[derive(Clone, Debug, Default)]
pub struct Shelf {
    albums: Vec<Album>,
    collections: Vec<Collection>,
    /// Photos starred without a favorite category.
    starred: Vec<Link>,
    skipped: usize,
}

impl Shelf {
    /// Every album, in the order of their ids.
    pub fn albums(&self) -> &[Album] {
        &self.albums
    }

    /// Every collection, in the order of their ids.
    #[cfg(test)]
    pub fn collections(&self) -> &[Collection] {
        &self.collections
    }

    /// Files that could not be read as an album or a collection, or that lay beyond the limits;
    /// they stay as they are.
    pub fn skipped(&self) -> usize {
        self.skipped
    }

    /// The album with this id.
    pub fn album(&self, id: &Id) -> Option<&Album> {
        self.albums.iter().find(|album| &album.id == id)
    }

    /// The collection with this id.
    pub fn collection(&self, id: &Id) -> Option<&Collection> {
        self.collections.iter().find(|c| &c.id == id)
    }

    /// The albums of a collection, in its order; ids of deleted albums are left out.
    pub fn albums_of(&self, collection: &Collection) -> Vec<&Album> {
        collection
            .albums
            .iter()
            .filter_map(|id| self.album(id))
            .collect()
    }

    /// The shelf an album stands on: the one it was made on, else, for an album from before
    /// shelves, that of the first collection holding it, else the photos'.
    pub fn media_of(&self, album: &Id) -> Media {
        match self.album(album).map(|a| a.media) {
            Some(media) if media != Media::Photos => media,
            _ => self
                .collections
                .iter()
                .find(|c| c.albums.contains(album))
                .map_or(Media::Photos, |c| c.media),
        }
    }

    /// Every album's shelf at once, for lists of many albums.
    pub fn media_map(&self) -> HashMap<&Id, Media> {
        let mut first: HashMap<&Id, Media> = HashMap::new();
        for collection in &self.collections {
            for album in &collection.albums {
                first.entry(album).or_insert(collection.media);
            }
        }
        self.albums
            .iter()
            .map(|album| {
                let media = if album.media == Media::Photos {
                    first.get(&album.id).copied().unwrap_or(Media::Photos)
                } else {
                    album.media
                };
                (&album.id, media)
            })
            .collect()
    }

    /// The collections on a shelf.
    pub fn collections_on(&self, media: Media) -> Vec<&Collection> {
        self.collections
            .iter()
            .filter(|c| c.media == media)
            .collect()
    }

    /// The albums that no collection holds, on one shelf.
    pub fn standalone_on(&self, media: Media) -> Vec<&Album> {
        let shelves = self.media_map();
        self.standalone()
            .into_iter()
            .filter(|album| shelves.get(&album.id) == Some(&media))
            .collect()
    }

    /// How many different files a shelf's albums and collections hold; the photos' shelf
    /// counts the favorites and the albums no collection holds too.
    pub fn count_on(&self, media: Media) -> usize {
        let mut seen: HashSet<&Path> = HashSet::new();
        let shelves = self.media_map();
        for album in &self.albums {
            if shelves.get(&album.id) == Some(&media) {
                seen.extend(album.photos.iter().map(|link| link.path.as_path()));
            }
        }
        // Favorites holds its photos in its categories and its stars, never lines of its own.
        let favorites = Id::favorites();
        for collection in self
            .collections
            .iter()
            .filter(|c| c.media == media && c.id != favorites)
        {
            seen.extend(collection.photos.iter().map(|link| link.path.as_path()));
        }
        if media == Media::Photos {
            seen.extend(self.starred.iter().map(|link| link.path.as_path()));
        }
        seen.len()
    }

    /// The albums that no collection holds.
    pub fn standalone(&self) -> Vec<&Album> {
        let held: HashSet<&Id> = self.collections.iter().flat_map(|c| &c.albums).collect();
        self.albums
            .iter()
            .filter(|a| !held.contains(&a.id))
            .collect()
    }

    /// The collections that hold the album.
    pub fn holding(&self, album: &Id) -> Vec<&Collection> {
        self.collections
            .iter()
            .filter(|c| c.albums.contains(album))
            .collect()
    }

    /// Tools → Arrange files by collections…: each listed photo once, with the folders it goes
    /// into, `Collection/Album`, or `Collection` for a collection's own photos after its albums:
    /// the collections in their order, Favorites left out, then the albums no collection holds
    /// under "Albums without a collection". A photo in several lists goes with the first and
    /// stays listed by the others, which follow it.
    pub fn arrangement(&self) -> Vec<(PathBuf, PathBuf)> {
        let favorites = Id::favorites();
        let mut seen = HashSet::new();
        let mut placed = Vec::new();
        let mut place = |folder: PathBuf, photos: &[Link]| {
            for link in photos {
                if seen.insert(link.path().to_path_buf()) {
                    placed.push((link.path().to_path_buf(), folder.clone()));
                }
            }
        };
        let within = |collection: &str, album: &Album| {
            PathBuf::from(folder_name(collection)).join(folder_name(album.name()))
        };
        // Only photos are arranged: music and books keep their own places.
        let shelves = self.media_map();
        let photos = |album: &Album| shelves.get(&album.id) == Some(&Media::Photos);
        for collection in self
            .collections
            .iter()
            .filter(|c| c.id != favorites && c.media == Media::Photos)
        {
            for album in self.albums_of(collection).into_iter().filter(|a| photos(a)) {
                place(within(collection.name(), album), &album.photos);
            }
            // The collection's own photos lie in its folder, beside its albums' folders.
            place(
                PathBuf::from(folder_name(collection.name())),
                &collection.photos,
            );
        }
        for album in self.standalone().into_iter().filter(|a| photos(a)) {
            place(within("Albums without a collection", album), &album.photos);
        }
        placed
    }

    /// The Favorites collection; every store has one once it was read.
    pub fn favorites(&self) -> Option<&Collection> {
        self.collection(&Id::favorites())
    }

    /// Every favorite once: the photos starred without a category, then those of each category.
    pub fn all_favorites(&self) -> Vec<Link> {
        let mut seen = HashSet::new();
        let categories = self
            .favorites()
            .map(|f| self.albums_of(f))
            .unwrap_or_default();
        self.starred
            .iter()
            .chain(categories.iter().flat_map(|a| a.photos.iter()))
            .filter(|link| seen.insert(link.path.clone()))
            .cloned()
            .collect()
    }

    /// The paths of every favorite, for the stars on the photos.
    pub fn favorite_paths(&self) -> HashSet<PathBuf> {
        self.all_favorites()
            .into_iter()
            .map(|link| link.path)
            .collect()
    }

    /// Whether an album of the collection, or a loose album when `collection` is `None`, other
    /// than `other_than`, has this name. Names repeat only in different collections.
    fn sibling_named(&self, name: &str, collection: Option<&Id>, other_than: Option<&Id>) -> bool {
        let siblings = match collection.and_then(|c| self.collection(c)) {
            Some(c) => self.albums_of(c),
            None => self.standalone(),
        };
        siblings
            .iter()
            .any(|a| same_name(&a.name, name) && Some(&a.id) != other_than)
    }

    fn collection_named(&self, name: &str, other_than: Option<&Id>) -> bool {
        self.collections
            .iter()
            .any(|c| same_name(&c.name, name) && Some(&c.id) != other_than)
    }
}

/// How albums are listed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    Name,
    /// When the album was made.
    Date,
    /// The folder that holds most of its photos.
    Folder,
    /// The first of its categories in alphabetical order; albums without one come last.
    Category,
}

impl Order {
    /// The order at a menu's index: 0 name, 1 date, 2 folder, 3 category.
    pub fn from_index(index: i32) -> Self {
        match index {
            1 => Self::Date,
            2 => Self::Folder,
            3 => Self::Category,
            _ => Self::Name,
        }
    }

    /// Sorts the albums; equal keys fall back to the name.
    pub fn sort(self, albums: &mut [&Album]) {
        albums.sort_by_cached_key(|album| (self.key(album), album.name.to_lowercase()));
    }

    /// The heading an album falls under: its first category when listed by category, else none.
    pub fn heading(self, album: &Album) -> String {
        match self {
            Self::Category => first_category(album).unwrap_or_else(|| "No category".into()),
            _ => String::new(),
        }
    }

    /// A key that sorts as text; `~` puts albums without a value last.
    fn key(self, album: &Album) -> String {
        match self {
            Self::Name => String::new(),
            Self::Date if album.created.is_empty() => "~".into(),
            Self::Date => album.created.clone(),
            Self::Folder => album
                .folder()
                .map_or_else(|| "~".into(), |f| f.to_string_lossy().to_lowercase()),
            Self::Category => {
                first_category(album).map_or_else(|| "~".into(), |c| c.to_lowercase())
            }
        }
    }
}

fn first_category(album: &Album) -> Option<String> {
    album
        .categories
        .iter()
        .min_by_key(|c| c.to_lowercase())
        .cloned()
}

/// Writes back the lines a file held that Medley does not read.
fn keep_lines(out: &mut String, kept: &[String]) {
    if !kept.is_empty() {
        out.push_str("# Lines Medley does not read, kept as they were:\n");
        for line in kept {
            out.push_str(line);
            out.push('\n');
        }
    }
}

/// Two names that differ only in letter case are the same name.
fn same_name(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// A name without the spaces around it, checked against the limits.
pub fn clean_name(text: &str) -> Result<String, Error> {
    let name = text.trim();
    if name.is_empty() {
        return Err(Error::EmptyName);
    }
    if name.chars().any(char::is_control) {
        return Err(Error::ControlInName);
    }
    if name.chars().count() > MAX_NAME_CHARS {
        return Err(Error::LongName);
    }
    Ok(name.to_owned())
}

/// Categories typed with commas between them; empty entries and repeats are dropped.
pub fn parse_categories(text: &str) -> Result<Vec<String>, Error> {
    let mut categories: Vec<String> = Vec::new();
    for part in text.split(',').filter(|p| !p.trim().is_empty()) {
        let category = clean_name(part)?;
        if !categories.iter().any(|c| same_name(c, &category)) {
            categories.push(category);
        }
    }
    if categories.len() > MAX_CATEGORIES {
        return Err(Error::TooManyCategories);
    }
    Ok(categories)
}

/// A name as one folder on any system: separators and the characters Windows and FAT refuse
/// become `-`, no leading dot, no trailing dot or space, at most 200 bytes, a name Windows
/// keeps for a device (`con`, `nul`, `com1` …) gets a `-` after it, and an empty one a name of
/// its own.
pub fn folder_name(name: &str) -> String {
    let mut clean = String::new();
    for c in name.chars() {
        let c = if c.is_control() || "/\\:*?\"<>|".contains(c) {
            '-'
        } else {
            c
        };
        if clean.len() + c.len_utf8() > 200 {
            break;
        }
        clean.push(c);
    }
    let clean = clean
        .trim()
        .trim_start_matches('.')
        .trim_end_matches(['.', ' '])
        .trim()
        .to_owned();
    if clean.is_empty() {
        return "Untitled".into();
    }
    let stem = clean.split('.').next().unwrap_or("").to_ascii_lowercase();
    let device = matches!(stem.as_str(), "con" | "prn" | "aux" | "nul")
        || (stem.len() == 4
            && (stem.starts_with("com") || stem.starts_with("lpt"))
            && stem.as_bytes()[3].is_ascii_digit());
    if device { format!("{clean}-") } else { clean }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn album(name: &str, created: &str, categories: &[&str], paths: &[&str]) -> Album {
        Album {
            id: Id(format!("{:016x}", name.len())),
            name: name.into(),
            created: created.into(),
            categories: categories.iter().map(|c| (*c).to_owned()).collect(),
            photos: paths
                .iter()
                .map(|p| Link::new(PathBuf::from(p), 1))
                .collect(),
            media: Media::Photos,
            kept: Vec::new(),
        }
    }

    #[test]
    #[cfg_attr(
        not(unix),
        ignore = "Unix paths; the Windows path tests are still to write"
    )]
    fn a_collection_reads_its_photos_wherever_an_older_medley_left_them() {
        // An older Medley keeps the photo lines it does not read after its own lines.
        let id = Id::parse("00000000000000ab").unwrap();
        let text = "# Medley collection.\nname = Trips\nalbum = 00000000000000cd\n\
                    # Lines this version of Medley does not read, kept as they were:\n\
                    photo = 7 /p/sea.jpg\nmood = calm\n";
        let read = Collection::parse(id.clone(), text).unwrap();
        assert_eq!(read.photos(), &[Link::new("/p/sea.jpg".into(), 7)]);
        let again = Collection::parse(id, &read.text()).unwrap();
        assert_eq!(again.photos().len(), 1, "written once, read once");
        assert_eq!(again.text().matches("photo = ").count(), 1);
        assert!(again.text().contains("mood = calm"));
    }

    #[test]
    fn a_collection_keeps_its_shelf_and_an_old_one_holds_photos() {
        let id = Id::random().unwrap_or_else(|_| Id::favorites());
        let old = Collection::parse(id.clone(), "name = Trips\n");
        assert_eq!(old.map(|c| c.media), Some(Media::Photos));
        let music = Collection::parse(id.clone(), "name = Jazz\nmedia = music\n");
        let music = music.as_ref();
        assert_eq!(music.map(|c| c.media), Some(Media::Music));
        assert!(music.is_some_and(|c| c.text().contains("media = music\n")));
        let unknown = Collection::parse(id, "name = X\nmedia = sculptures\n");
        assert_eq!(unknown.as_ref().map(|c| c.media), Some(Media::Photos));
        assert!(
            unknown.is_some_and(|c| c.text().contains("media = sculptures")),
            "kept as it was"
        );
        for media in Media::ALL {
            assert_eq!(Media::from_index(media.index()), media);
        }
    }

    #[test]
    #[cfg_attr(
        not(unix),
        ignore = "Unix paths; the Windows path tests are still to write"
    )]
    fn an_album_reads_back_from_its_text() {
        let original = album(
            "Holiday",
            "2026-12-12 10:30",
            &["Travel", "Family"],
            &["/p/a.jpg", "/p/b c.jpg"],
        );
        let id = original.id.clone();
        assert_eq!(Album::parse(id, &original.text()), Some(original));
    }

    #[test]
    #[cfg_attr(
        not(unix),
        ignore = "Unix paths; the Windows path tests are still to write"
    )]
    fn broken_album_files_keep_what_they_can() {
        let id = Id::parse("00000000000000ab").unwrap();
        let text = "name =  Sea \ncreated = ; rm -rf\ncategory = \u{7}\nphoto = x /a.jpg\n\
                    photo = 5 relative.jpg\nphoto = 7 /p/ok.jpg\n";
        let read = Album::parse(id.clone(), text).unwrap();
        assert_eq!(read.name(), "Sea");
        assert_eq!(read.created(), "");
        assert!(read.categories().is_empty());
        assert_eq!(read.photos(), &[Link::new("/p/ok.jpg".into(), 7)]);
        assert_eq!(
            read.kept.len(),
            4,
            "the broken lines stay for the next save"
        );
        assert!(read.text().contains("photo = 5 relative.jpg\n"));
        assert_eq!(
            Album::parse(id.clone(), "photo = 1 /a.jpg\n"),
            None,
            "no name"
        );
        let collection = Collection::parse(
            id,
            "name = Trips\nalbum = ../../x\nalbum = 00000000000000ab\n",
        );
        assert_eq!(collection.map(|c| c.albums.len()), Some(1));
    }

    #[test]
    fn ids_are_only_hexadecimal_file_names() {
        assert!(Id::parse("0123456789abcdef").is_some());
        for bad in [
            "0123456789ABCDEF",
            "0123456789abcde",
            "../0123456789abc",
            "0123456789abcdeg",
        ] {
            assert!(Id::parse(bad).is_none(), "{bad}");
        }
        let id = Id::random().unwrap();
        assert_eq!(Id::parse(id.as_str()), Some(id));
    }

    #[test]
    fn adding_skips_photos_held_and_relinking_follows_moves() {
        let mut held = album("A", "", &[], &["/p/a.jpg", "/p/b.jpg"]);
        let added = held.add(&[
            Link::new("/p/b.jpg".into(), 1),
            Link::new("/q/c.jpg".into(), 9),
        ]);
        assert_eq!(added, Ok(1));
        assert_eq!(held.remove(&["/p/a.jpg".into()]), 1);
        let moves = HashMap::from([
            (Path::new("/p/b.jpg"), Path::new("/r/b.jpg")),
            (Path::new("/q/c.jpg"), Path::new("/r/b.jpg")),
        ]);
        assert_eq!(held.relink(&moves), 2);
        assert_eq!(
            held.photos(),
            &[Link::new("/r/b.jpg".into(), 1)],
            "listed once"
        );
    }

    #[test]
    fn albums_sort_by_name_date_folder_and_category() {
        let a = album("beach", "2026-05-01 10:00", &["Sea"], &["/z/1.jpg"]);
        let b = album(
            "Alps",
            "",
            &["mountains", "Hiking"],
            &["/a/1.jpg", "/m/2.jpg", "/m/3.jpg"],
        );
        let c = album("city", "2025-01-01 00:00", &[], &[]);
        let names = |order: Order| {
            let mut all = vec![&a, &b, &c];
            order.sort(&mut all);
            all.iter().map(|x| x.name()).collect::<Vec<_>>()
        };
        assert_eq!(names(Order::Name), ["Alps", "beach", "city"]);
        assert_eq!(names(Order::Date), ["city", "beach", "Alps"]);
        assert_eq!(names(Order::Folder), ["Alps", "beach", "city"]);
        assert_eq!(b.folder(), Some(Path::new("/m")));
        assert_eq!(names(Order::Category), ["Alps", "beach", "city"]);
        assert_eq!(Order::Category.heading(&b), "Hiking");
        assert_eq!(Order::Category.heading(&c), "No category");
        assert_eq!(Order::Name.heading(&b), "");
    }

    #[test]
    fn names_and_categories_are_checked() {
        assert_eq!(clean_name("  Sea "), Ok("Sea".into()));
        assert_eq!(clean_name("   "), Err(Error::EmptyName));
        assert_eq!(clean_name("a\nb"), Err(Error::ControlInName));
        assert_eq!(clean_name(&"x".repeat(101)), Err(Error::LongName));
        assert_eq!(
            parse_categories(" Sea, sea ,, Sun"),
            Ok(vec!["Sea".into(), "Sun".into()])
        );
        let many = (0..17).map(|n| n.to_string()).collect::<Vec<_>>().join(",");
        assert_eq!(parse_categories(&many), Err(Error::TooManyCategories));
    }
}
