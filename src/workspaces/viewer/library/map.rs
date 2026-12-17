//! Browse → Map: the photos the list shows that carry a GPS position, as numbered marks on a Web
//! Mercator map; marks closer than a thumb's width join, and one opens its photos in the list.
//! The background is a grid of squares (tiles) of 256 pixels, which shows only once the person
//! allowed OpenStreetMap (one choice for every window, kept in the settings). Then each tile
//! comes from the cache in `$XDG_CACHE_HOME/medley/map-tiles`, kept a week as the tile server's
//! rules ask, else from the server through `network`, at most two at a time in the whole
//! program. A thread per window reads and fetches its tiles, the newest wish first, and waits
//! while StegoCode is open. The server learns which squares show, so which part of the world;
//! nothing else is sent. Without that choice the map is a plain grid and reads no tiles at all.
use super::{Library, Main, MapMark, MapTile, MapView, Organizer, io::thumbnails, order::Narrow};
use crate::files;
use slint::{ComponentHandle, Image, ModelRc, Rgba8Pixel, SharedPixelBuffer, VecModel};
use std::{
    cell::RefCell,
    collections::{BTreeSet, HashMap, VecDeque},
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant, SystemTime},
};

/// A tile's side in pixels.
const TILE: f64 = 256.0;
const MAX_ZOOM: u8 = 18;
/// Marks closer than this many pixels join into one.
const JOIN: f64 = 48.0;
/// Tiles kept in memory beyond those in view, about 256 KiB each.
const SPARE: usize = 48;
/// The largest tile accepted from the server.
#[cfg(feature = "network")]
const TILE_LIMIT: u64 = 512 * 1024;
/// How long a cached tile is used before it is asked for again, and when it is deleted: the tile
/// server's rules ask for a week at least.
const FRESH: Duration = Duration::from_secs(7 * 24 * 3600);
/// How long a tile that could not be had waits before it is asked for again.
const RETRY: Duration = Duration::from_secs(60);
/// How often the marks are made again while facts arrive.
const REMARK: Duration = Duration::from_millis(500);

/// A tile: zoom, column and row.
type TileId = (u8, u32, u32);
type Pixels = SharedPixelBuffer<Rgba8Pixel>;
/// A place as world fractions.
type Place = (f64, f64);

/// Why a tile did not come.
#[derive(Debug)]
enum Lack {
    /// The map is a plain grid: tiles are not used.
    Offline,
    /// The server or the cache failed, with what to say.
    #[cfg_attr(
        not(feature = "network"),
        expect(dead_code, reason = "only a fetch fails this way")
    )]
    Failed(String),
}

/// A place as Web Mercator fractions of the world, 0 to 1 from the west and from the north.
fn project(latitude: f64, longitude: f64) -> Place {
    let latitude = latitude.clamp(-85.051_128, 85.051_128).to_radians();
    let x = (longitude + 180.0) / 360.0;
    let y = (1.0 - (latitude.tan() + 1.0 / latitude.cos()).ln() / std::f64::consts::PI) / 2.0;
    (x.clamp(0.0, 1.0), y.clamp(0.0, 1.0))
}

/// The world's width in pixels at `zoom`.
fn world(zoom: u8) -> f64 {
    TILE * f64::from(1_u32 << zoom)
}

/// The smallest zoom at which the world is at least as wide as a pane of `width` pixels, so
/// each mark shows once.
fn least_zoom(width: f64) -> u8 {
    (1..MAX_ZOOM)
        .find(|&zoom| world(zoom) >= width)
        .unwrap_or(1)
}

/// Photos within `JOIN` pixels of a group's first photo at `zoom` join that group; each group
/// comes with its centre as world fractions.
fn group(points: &[(Place, &Path)], zoom: u8) -> Vec<(Place, BTreeSet<PathBuf>)> {
    let size = world(zoom);
    // Each cell of `JOIN` pixels lists the groups whose first photo lies in it.
    let mut cells: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    let mut groups: Vec<(Place, Place, BTreeSet<PathBuf>)> = Vec::new();
    for ((x, y), path) in points {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "a cell number of a few millions"
        )]
        let cell = ((x * size / JOIN) as i64, (y * size / JOIN) as i64);
        let near = (-1..=1)
            .flat_map(|dx| (-1..=1).map(move |dy| (cell.0 + dx, cell.1 + dy)))
            .filter_map(|cell| cells.get(&cell))
            .flatten()
            .copied()
            .find(|&g| {
                let (first, _, _) = groups[g];
                ((first.0 - x) * size).hypot((first.1 - y) * size) < JOIN
            });
        match near {
            Some(g) => {
                let (_, sum, photos) = &mut groups[g];
                *sum = (sum.0 + x, sum.1 + y);
                photos.insert(path.to_path_buf());
            }
            None => {
                cells.entry(cell).or_default().push(groups.len());
                groups.push(((*x, *y), (*x, *y), BTreeSet::from([path.to_path_buf()])));
            }
        }
    }
    groups
        .into_iter()
        .map(|(_, sum, photos)| {
            #[expect(clippy::cast_precision_loss, reason = "a count of photos")]
            let n = photos.len() as f64;
            ((sum.0 / n, sum.1 / n), photos)
        })
        .collect()
}

/// The zoom and centre that show every point with a margin, in a pane of `size` pixels.
fn fitting(points: &[(Place, PathBuf)], size: (f64, f64)) -> (u8, Place) {
    let least = least_zoom(size.0);
    let Some(((x0, y0), _)) = points.first() else {
        return (least.max(2), (0.5, 0.5));
    };
    let (mut left, mut right, mut top, mut bottom) = (*x0, *x0, *y0, *y0);
    for ((x, y), _) in points {
        left = left.min(*x);
        right = right.max(*x);
        top = top.min(*y);
        bottom = bottom.max(*y);
    }
    let centre = ((left + right) / 2.0, (top + bottom) / 2.0);
    let room = ((size.0 - 120.0).max(64.0), (size.1 - 120.0).max(64.0));
    let zoom = (least..=16)
        .rev()
        .find(|&zoom| {
            (right - left) * world(zoom) <= room.0 && (bottom - top) * world(zoom) <= room.1
        })
        .unwrap_or(least);
    (zoom, centre)
}

/// Where the cached tiles are kept.
fn cache_folder() -> Option<PathBuf> {
    files::base_folder(files::BaseFolder::Cache).map(|cache| cache.join("medley/map-tiles"))
}

fn tile_path(folder: &Path, (zoom, x, y): TileId) -> PathBuf {
    folder.join(format!("{zoom}/{x}/{y}.png"))
}

/// Deletes cached tiles older than a week and parts left an hour ago or more, in the
/// `zoom/column/row.png` layout only: folders named by numbers, never through a link, and only
/// files named as tiles or parts. It stops when StegoCode opens.
fn sweep(folder: &Path) {
    let age = |entry: &std::fs::DirEntry| {
        entry
            .metadata()
            .ok()
            .and_then(|meta| meta.modified().ok())
            .and_then(|time| SystemTime::now().duration_since(time).ok())
            .unwrap_or_default()
    };
    let digits = |name: &[u8]| !name.is_empty() && name.iter().all(u8::is_ascii_digit);
    // Real folders named by a number; `file_type` does not follow links.
    let folders = |folder: &Path| -> Vec<PathBuf> {
        std::fs::read_dir(folder)
            .map(|entries| {
                entries
                    .flatten()
                    .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
                    .filter(|entry| digits(entry.file_name().as_encoded_bytes()))
                    .map(|entry| entry.path())
                    .collect()
            })
            .unwrap_or_default()
    };
    for zoom in folders(folder) {
        for column in folders(&zoom) {
            let Ok(tiles) = std::fs::read_dir(&column) else {
                continue;
            };
            for tile in tiles.flatten() {
                if thumbnails::held() {
                    return;
                }
                if !tile.file_type().is_ok_and(|kind| kind.is_file()) {
                    continue;
                }
                let name = tile.file_name();
                let name = name.as_encoded_bytes();
                let is_tile = name.strip_suffix(b".png").is_some_and(&digits);
                let is_part = name
                    .strip_prefix(b".part-")
                    .is_some_and(|rest| rest.len() == 16 && rest.iter().all(u8::is_ascii_hexdigit));
                let gone = (is_tile && age(&tile) > FRESH)
                    || (is_part && age(&tile) > Duration::from_secs(3600));
                if gone {
                    let _ = std::fs::remove_file(tile.path());
                }
            }
        }
    }
}

/// A tile's pixels from PNG bytes; a picture larger than two tiles is refused.
fn decode(bytes: &[u8]) -> Result<Pixels, String> {
    let image = image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
        .map_err(|e| format!("A map square could not be read: {e}"))?;
    if image.width() > 512 || image.height() > 512 {
        return Err("A map square was larger than expected.".into());
    }
    let image = image.to_rgba8();
    Ok(Pixels::clone_from_slice(
        image.as_raw(),
        image.width(),
        image.height(),
    ))
}

/// Keeps a fetched tile in the cache, written beside its place and renamed into it; nothing is
/// written while StegoCode is open.
#[cfg(feature = "network")]
fn keep(path: &Path, bytes: &[u8], online: &AtomicBool) {
    let Some(folder) = path.parent() else { return };
    // A choice of the plain grid made during the fetch keeps nothing either.
    if thumbnails::held()
        || !online.load(Ordering::Relaxed)
        || std::fs::create_dir_all(folder).is_err()
    {
        return;
    }
    let mut nonce = [0_u8; 8];
    if getrandom::fill(&mut nonce).is_err() {
        return;
    }
    let part = folder.join(format!(".part-{:016x}", u64::from_le_bytes(nonce)));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    let written = options.open(&part).and_then(|mut file| {
        use std::io::Write;
        file.write_all(bytes)
    });
    if written.is_err() || std::fs::rename(&part, path).is_err() {
        let _ = std::fs::remove_file(&part);
    }
}

/// One tile, only while the map may use OpenStreetMap: from the cache while it is fresh and
/// readable, else from the server; an old cached one serves when the server cannot be reached.
fn load(folder: Option<&Path>, id: TileId, online: &AtomicBool) -> Result<Pixels, Lack> {
    if !online.load(Ordering::Relaxed) || !cfg!(feature = "network") {
        return Err(Lack::Offline);
    }
    let path = folder.map(|folder| tile_path(folder, id));
    let cached = path.as_deref().and_then(|path| {
        let meta = std::fs::symlink_metadata(path).ok()?;
        if !meta.is_file() || meta.len() > 1024 * 1024 {
            return None;
        }
        let age = meta
            .modified()
            .ok()
            .and_then(|time| SystemTime::now().duration_since(time).ok())
            .unwrap_or_default();
        let pixels = decode(&std::fs::read(path).ok()?).ok()?;
        Some((age < FRESH, pixels))
    });
    let stale = match cached {
        Some((true, pixels)) => return Ok(pixels),
        Some((false, pixels)) => Some(pixels),
        None => None,
    };
    #[cfg(feature = "network")]
    {
        let (zoom, x, y) = id;
        let address = format!("https://tile.openstreetmap.org/{zoom}/{x}/{y}.png");
        let fetched = crate::network::fetch_small(&address, TILE_LIMIT).and_then(|bytes| {
            let pixels = decode(&bytes)?;
            Ok((bytes, pixels))
        });
        match fetched {
            Ok((bytes, pixels)) => {
                if let Some(path) = &path {
                    keep(path, &bytes, online);
                }
                Ok(pixels)
            }
            Err(error) => stale.ok_or(Lack::Failed(error)),
        }
    }
    #[cfg(not(feature = "network"))]
    stale.ok_or(Lack::Offline)
}

/// The thread that reads and fetches tiles: each wish replaces the one before.
fn serve(
    wishes: &mpsc::Receiver<Vec<TileId>>,
    out: &mpsc::Sender<(TileId, Result<Pixels, Lack>)>,
    online: &AtomicBool,
) {
    let folder = cache_folder();
    let mut swept = false;
    let latest = |mut wish: Vec<TileId>| {
        while let Ok(newer) = wishes.try_recv() {
            wish = newer;
        }
        wish
    };
    let Ok(first) = wishes.recv() else { return };
    let mut wish = latest(first);
    loop {
        let mut newer = None;
        for id in wish.drain(..) {
            // Nothing is read, written or fetched while StegoCode is open.
            while thumbnails::held() {
                std::thread::sleep(Duration::from_millis(200));
            }
            if let Ok(next) = wishes.try_recv() {
                newer = Some(latest(next));
                break;
            }
            // The old tiles go once a session, when the map first goes online, on a thread of
            // their own so the first squares do not wait.
            if !swept && online.load(Ordering::Relaxed) {
                swept = true;
                if let Some(folder) = folder.clone() {
                    let _ = std::thread::Builder::new()
                        .name("viewer-map-sweep".into())
                        .spawn(move || sweep(&folder));
                }
            }
            let tile = load(folder.as_deref(), id, online);
            if out.send((id, tile)).is_err() {
                return;
            }
        }
        wish = match newer {
            Some(wish) => wish,
            None => match wishes.recv() {
                Ok(next) => latest(next),
                Err(_) => return,
            },
        };
    }
}

/// The map of one window.
pub(super) struct Map {
    zoom: u8,
    /// The centre of the view as world fractions, and the pane's size in pixels.
    centre: Place,
    size: (f64, f64),
    /// The shown photos with a position, and the photos the list showed when they were taken.
    points: Vec<(Place, PathBuf)>,
    shown: Vec<usize>,
    /// The photos of each mark shown, in the order of `MapView.marks`.
    marks: Vec<BTreeSet<PathBuf>>,
    /// The person moved or zoomed the map; until then it fits the photos as their facts arrive.
    touched: bool,
    remarked: Instant,
    /// Tiles in memory, the least recently shown first; tiles that could not be had and when;
    /// the tiles asked for last.
    images: HashMap<TileId, Image>,
    used: VecDeque<TileId>,
    lacking: HashMap<TileId, Instant>,
    asked: Vec<TileId>,
    online: Arc<AtomicBool>,
    wishes: Option<mpsc::Sender<Vec<TileId>>>,
    arrived: Option<mpsc::Receiver<(TileId, Result<Pixels, Lack>)>>,
    tiles: Rc<VecModel<MapTile>>,
    shown_marks: Rc<VecModel<MapMark>>,
}

impl Map {
    pub(super) fn new() -> Self {
        Self {
            zoom: 2,
            centre: (0.5, 0.5),
            size: (0.0, 0.0),
            points: Vec::new(),
            shown: Vec::new(),
            marks: Vec::new(),
            touched: false,
            remarked: Instant::now(),
            images: HashMap::new(),
            used: VecDeque::new(),
            lacking: HashMap::new(),
            asked: Vec::new(),
            online: Arc::default(),
            wishes: None,
            arrived: None,
            tiles: Rc::new(VecModel::default()),
            shown_marks: Rc::new(VecModel::default()),
        }
    }

    /// Starts the tile thread, once.
    fn start(&mut self) -> Result<(), String> {
        if self.wishes.is_none() {
            let (wishes, wished) = mpsc::channel();
            let (out, arrived) = mpsc::channel();
            let online = self.online.clone();
            std::thread::Builder::new()
                .name("viewer-map-tiles".into())
                .spawn(move || serve(&wished, &out, &online))
                .map_err(|e| format!("The map could not start: {e}"))?;
            self.wishes = Some(wishes);
            self.arrived = Some(arrived);
        }
        Ok(())
    }

    /// Takes the window's choice of OpenStreetMap; a change drops what the other choice held,
    /// so a plain grid shows no tiles and a newly allowed map asks for every tile again.
    fn follow(&mut self, online: bool) {
        if self.online.swap(online, Ordering::Relaxed) != online {
            self.images.clear();
            self.used.clear();
            self.lacking.clear();
            self.asked.clear();
        }
    }

    /// The pane's left and top edge in world pixels.
    fn corner(&self) -> Place {
        let size = world(self.zoom);
        (
            self.centre.0 * size - self.size.0 / 2.0,
            self.centre.1 * size - self.size.1 / 2.0,
        )
    }

    /// Places the tiles and marks in view and asks for the tiles not yet held.
    fn place(&mut self, view: &MapView) {
        if self.size.0 < 1.0 || self.size.1 < 1.0 {
            return;
        }
        let online = self.online.load(Ordering::Relaxed);
        let (left, top) = self.corner();
        let count = 1_i64 << self.zoom;
        #[expect(clippy::cast_possible_truncation, reason = "tile numbers below 2^18")]
        let span = |from: f64, length: f64| {
            ((from / TILE).floor() as i64)..=(((from + length) / TILE).floor() as i64)
        };
        let mut tiles = Vec::new();
        let mut wanted = Vec::new();
        for row in span(top, self.size.1).filter(|row| (0..count).contains(row)) {
            for column in span(left, self.size.0) {
                let wrapped = column.rem_euclid(count);
                let (Ok(x), Ok(y)) = (u32::try_from(wrapped), u32::try_from(row)) else {
                    continue;
                };
                let id = (self.zoom, x, y);
                let image = match self.images.get(&id) {
                    Some(image) => {
                        self.used.retain(|held| *held != id);
                        self.used.push_back(id);
                        image.clone()
                    }
                    None => {
                        let waiting = self
                            .lacking
                            .get(&id)
                            .is_some_and(|when| when.elapsed() < RETRY);
                        if online && !waiting && !wanted.contains(&id) {
                            wanted.push(id);
                        }
                        Image::default()
                    }
                };
                #[expect(clippy::cast_precision_loss, reason = "tile numbers below 2^18")]
                let (tx, ty) = (column as f64 * TILE - left, row as f64 * TILE - top);
                #[expect(clippy::cast_possible_truncation, reason = "pane pixels")]
                tiles.push(MapTile {
                    x: tx as f32,
                    y: ty as f32,
                    size: TILE as f32,
                    image,
                });
            }
        }
        let in_view = tiles.len();
        view.set_attribution(tiles.iter().any(|tile| tile.image.size().width > 0));
        self.tiles.set_vec(tiles);
        // The same wish again would only restart the thread on tiles it is reading.
        if !wanted.is_empty()
            && wanted != self.asked
            && let Some(wishes) = &self.wishes
        {
            self.asked.clone_from(&wanted);
            let _ = wishes.send(wanted);
        }
        while self.used.len() > in_view + SPARE {
            if let Some(old) = self.used.pop_front() {
                self.images.remove(&old);
            }
        }
        self.place_marks(left, top);
        view.set_zoom(i32::from(self.zoom));
    }

    /// Groups the photos near the view into marks and places them.
    fn place_marks(&mut self, left: f64, top: f64) {
        let size = world(self.zoom);
        // A mark's photos lie up to three joins from its centre; points this far out of view
        // still join the marks that show.
        let margin = JOIN * 4.0;
        // A point shows in the copy of the world nearest the view.
        let at = |(x, y): Place| {
            let mut px = x * size - left;
            if px < -size / 2.0 {
                px += size;
            } else if px > size / 2.0 + self.size.0 {
                px -= size;
            }
            (px, y * size - top)
        };
        let near: Vec<(Place, &Path)> = self
            .points
            .iter()
            .filter(|(place, _)| {
                let (px, py) = at(*place);
                (-margin..=self.size.0 + margin).contains(&px)
                    && (-margin..=self.size.1 + margin).contains(&py)
            })
            .map(|(place, path)| (*place, path.as_path()))
            .collect();
        let mut marks = Vec::new();
        let mut photos_of = Vec::new();
        for (place, photos) in group(&near, self.zoom) {
            let (px, py) = at(place);
            if !(-JOIN..=self.size.0 + JOIN).contains(&px)
                || !(-JOIN..=self.size.1 + JOIN).contains(&py)
            {
                continue;
            }
            #[expect(clippy::cast_possible_truncation, reason = "pane pixels")]
            marks.push(MapMark {
                x: px as f32,
                y: py as f32,
                count: i32::try_from(photos.len()).unwrap_or(i32::MAX),
            });
            photos_of.push(photos);
        }
        self.marks = photos_of;
        self.shown_marks.set_vec(marks);
    }

    /// Takes the tiles that arrived; returns whether any did.
    fn take_tiles(&mut self, view: &MapView) -> bool {
        let arrived: Vec<_> = self
            .arrived
            .as_ref()
            .map(|arrived| arrived.try_iter().take(32).collect())
            .unwrap_or_default();
        let any = !arrived.is_empty();
        let online = self.online.load(Ordering::Relaxed);
        for (id, tile) in arrived {
            self.asked.retain(|asked| *asked != id);
            match tile {
                // A tile read for the other choice is not shown.
                _ if !online => {}
                Ok(pixels) => {
                    self.images.insert(id, Image::from_rgba8(pixels));
                    self.used.retain(|held| *held != id);
                    self.used.push_back(id);
                    self.lacking.remove(&id);
                    view.set_problem("".into());
                }
                Err(Lack::Offline) => {}
                Err(Lack::Failed(problem)) => {
                    self.lacking.insert(id, Instant::now());
                    view.set_problem(problem.into());
                }
            }
        }
        any
    }
}

/// A usable position: a camera's empty field of exactly 0, 0 is not a place.
fn placed(position: Option<(f64, f64)>) -> Option<(f64, f64)> {
    let (latitude, longitude) = position?;
    let empty = latitude == 0.0 && longitude == 0.0;
    (!empty && latitude.is_finite() && longitude.is_finite()).then_some((latitude, longitude))
}

impl Library {
    /// The photos the list shows that have a position, as world fractions.
    fn map_points(&self) -> Vec<(Place, PathBuf)> {
        self.visible
            .iter()
            .filter_map(|&item| {
                let item = self.items.get(item)?;
                let (latitude, longitude) = placed(item.position)?;
                Some((project(latitude, longitude), item.path().to_path_buf()))
            })
            .collect()
    }

    /// How many shown photos have a position, counted as `map_points` counts them.
    fn placed_count(&self) -> usize {
        self.visible
            .iter()
            .filter(|&&item| {
                self.items
                    .get(item)
                    .is_some_and(|item| placed(item.position).is_some())
            })
            .count()
    }

    /// Makes the marks again from the shown photos and says how many have a place.
    fn remark(&mut self, ui: &Main) {
        self.map.points = self.map_points();
        self.map.shown.clone_from(&self.visible);
        self.map.remarked = Instant::now();
        let view = ui.global::<MapView>();
        let with = self.map.points.len();
        view.set_note(
            match (with, self.visible.len()) {
                (_, 0) => "Open a folder or an album to see where its photos were taken.".into(),
                (0, 1) => "The photo has no GPS position.".into(),
                (0, all) => format!("None of the {all} photos has a GPS position."),
                (with, all) => format!("{with} of {all} photos have a GPS position."),
            }
            .into(),
        );
        if !self.map.touched && self.map.size.0 > 0.0 {
            (self.map.zoom, self.map.centre) = fitting(&self.map.points, self.map.size);
        }
        self.map.place(&view);
    }

    /// Browse → Map opened.
    pub(super) fn show_map(&mut self, ui: &Main) {
        self.map.follow(ui.global::<MapView>().get_online());
        if let Err(error) = self.map.start() {
            ui.set_browser_status(error.into());
        }
        self.map.touched = false;
        // The map shows every listed place again, not the one a mark opened before.
        if matches!(self.narrow, Some(Narrow::Place(_))) {
            self.narrow = None;
            self.refresh(ui);
        }
        self.remark(ui);
    }

    /// Follows the choice of OpenStreetMap made in any window, takes arrived tiles and makes the
    /// marks again while facts arrive; on the window's timer.
    pub(super) fn map_tick(&mut self, ui: &Main) {
        let view = ui.global::<MapView>();
        let allowed = super::super::preferences::map_allowed() && cfg!(feature = "network");
        if view.get_online() != allowed {
            view.set_online(allowed);
        }
        if ui.global::<Organizer>().get_browse() != super::organize::Pane::Map as i32 {
            return;
        }
        let changed = self.map.online.load(Ordering::Relaxed) != allowed;
        self.map.follow(allowed);
        if changed {
            view.set_problem("".into());
        }
        // Squares that failed are asked for again once their wait is over.
        let retry = allowed
            && self
                .map
                .lacking
                .values()
                .any(|when| when.elapsed() >= RETRY);
        if self.map.take_tiles(&view) || changed || retry {
            self.map.place(&view);
        }
        if self.map.remarked.elapsed() >= REMARK
            && (self.placed_count() != self.map.points.len() || self.visible != self.map.shown)
        {
            self.remark(ui);
        }
    }

    fn map_open(&mut self, ui: &Main, mark: i32) {
        let Some(photos) = usize::try_from(mark)
            .ok()
            .and_then(|i| self.map.marks.get(i))
            .cloned()
        else {
            return;
        };
        self.narrow = Some(Narrow::Place(photos));
        ui.global::<Organizer>()
            .set_browse(super::organize::Pane::Photos as i32);
        self.refresh(ui);
    }
}

/// Connects the map's callbacks.
pub(super) fn wire(ui: &Main, state: &Rc<RefCell<Library>>) {
    let view = ui.global::<MapView>();
    view.set_tiles(ModelRc::from(state.borrow().map.tiles.clone()));
    view.set_marks(ModelRc::from(state.borrow().map.shown_marks.clone()));
    macro_rules! on {
        ($name:ident, |$library:ident, $ui:ident $(, $arg:ident)*| $body:expr) => {{
            let (weak, state) = (ui.as_weak(), state.clone());
            view.$name(move |$($arg),*| {
                if let Some($ui) = weak.upgrade() {
                    let $library = &mut *state.borrow_mut();
                    $body;
                }
            });
        }};
    }
    on!(on_resized, |library, ui, width, height| {
        let map = &mut library.map;
        map.size = (f64::from(width), f64::from(height));
        if !map.touched {
            (map.zoom, map.centre) = fitting(&map.points, map.size);
        }
        map.zoom = map.zoom.max(least_zoom(map.size.0));
        map.place(&ui.global::<MapView>());
    });
    on!(on_dragged, |library, ui, dx, dy| {
        let map = &mut library.map;
        map.touched = true;
        let size = world(map.zoom);
        let (x, y) = map.centre;
        map.centre = (
            (x - f64::from(dx) / size).rem_euclid(1.0),
            (y - f64::from(dy) / size).clamp(0.0, 1.0),
        );
        map.place(&ui.global::<MapView>());
    });
    on!(on_zoomed, |library, ui, steps, at_x, at_y| {
        let map = &mut library.map;
        map.touched = true;
        let least = least_zoom(map.size.0);
        let zoom = i32::from(map.zoom)
            .saturating_add(steps)
            .clamp(i32::from(least), i32::from(MAX_ZOOM));
        let zoom = u8::try_from(zoom).unwrap_or(map.zoom);
        // The place under the pointer stays under it.
        let offset = (
            f64::from(at_x) - map.size.0 / 2.0,
            f64::from(at_y) - map.size.1 / 2.0,
        );
        let before = world(map.zoom);
        let at = (
            map.centre.0 + offset.0 / before,
            map.centre.1 + offset.1 / before,
        );
        let after = world(zoom);
        map.zoom = zoom;
        map.centre = (
            (at.0 - offset.0 / after).rem_euclid(1.0),
            (at.1 - offset.1 / after).clamp(0.0, 1.0),
        );
        map.place(&ui.global::<MapView>());
    });
    on!(on_fit, |library, ui| {
        let map = &mut library.map;
        map.touched = false;
        (map.zoom, map.centre) = fitting(&map.points, map.size);
        map.place(&ui.global::<MapView>());
    });
    on!(on_open, |library, ui, mark| library.map_open(&ui, mark));
    on!(on_allow, |library, ui| {
        super::super::preferences::allow_map(true);
        let view = ui.global::<MapView>();
        view.set_online(true);
        library.map.follow(true);
        library.map.place(&view);
        ui.invoke_preferences_changed();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_project_onto_the_world() {
        let (x, y) = project(0.0, 0.0);
        assert!((x - 0.5).abs() < 1e-9 && (y - 0.5).abs() < 1e-9);
        let (x, y) = project(51.5, -0.13);
        assert!(x < 0.5 && y < 0.5, "London is west of Greenwich and north");
        let (_, pole) = project(90.0, 0.0);
        assert!((0.0..0.01).contains(&pole), "the poles stay on the map");
        assert_eq!(least_zoom(400.0), 1);
        assert_eq!(
            least_zoom(1500.0),
            3,
            "the world is never narrower than the pane"
        );
        assert_eq!(placed(Some((0.0, 0.0))), None, "a camera's empty field");
        assert_eq!(placed(Some((f64::NAN, 1.0))), None);
        assert_eq!(placed(Some((1.0, 2.0))), Some((1.0, 2.0)));
    }

    #[test]
    fn photos_close_together_make_one_mark() {
        let points = vec![
            (project(48.8584, 2.2945), PathBuf::from("/p/eiffel.jpg")),
            (project(48.8606, 2.3376), PathBuf::from("/p/louvre.jpg")),
            (project(40.6892, -74.0445), PathBuf::from("/p/liberty.jpg")),
        ];
        let near: Vec<(Place, &Path)> = points
            .iter()
            .map(|(p, path)| (*p, path.as_path()))
            .collect();
        assert_eq!(
            group(&near, 3).len(),
            2,
            "Paris is one mark at a world's view"
        );
        assert_eq!(group(&near, 16).len(), 3, "and two marks up close");
        let (zoom, centre) = fitting(&points, (800.0, 600.0));
        assert!(zoom <= 3, "both sides of the Atlantic fit: {zoom}");
        assert!(centre.0 > 0.2 && centre.0 < 0.6);
        assert_eq!(fitting(&[], (800.0, 600.0)), (2, (0.5, 0.5)));
        let (zoom, _) = fitting(&points[..1], (800.0, 600.0));
        assert_eq!(zoom, 16, "one place shows up close");
    }

    #[test]
    fn two_groups_starting_in_one_cell_both_stay_findable() {
        // At zoom 0 the world is 256 pixels and a cell 48: a and b start two groups in one cell,
        // and a photo near each joins its own.
        let px = |x: f64, y: f64| (x / 256.0, y / 256.0);
        let paths = [
            Path::new("/a"),
            Path::new("/b"),
            Path::new("/c"),
            Path::new("/d"),
        ];
        let groups = group(
            &[
                (px(1.0, 1.0), paths[0]),
                (px(47.0, 47.0), paths[1]),
                (px(47.0, 30.0), paths[2]),
                (px(5.0, 5.0), paths[3]),
            ],
            0,
        );
        let sizes: Vec<usize> = groups.iter().map(|(_, photos)| photos.len()).collect();
        assert_eq!(sizes, [2, 2], "{groups:?}");
    }

    #[test]
    fn a_plain_grid_reads_no_tiles() {
        assert!(matches!(
            load(
                Some(Path::new("/nonexistent")),
                (1, 0, 0),
                &AtomicBool::new(false)
            ),
            Err(Lack::Offline)
        ));
    }

    #[test]
    #[cfg(unix)]
    fn the_sweep_deletes_only_old_tiles_and_never_through_a_link()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut nonce = [0_u8; 8];
        getrandom::fill(&mut nonce)?;
        let base =
            std::env::temp_dir().join(format!("medley-sweep-{:x}", u64::from_le_bytes(nonce)));
        let result = (|| -> Result<(), Box<dyn std::error::Error>> {
            let cache = base.join("cache");
            let column = cache.join("3/4");
            std::fs::create_dir_all(&column)?;
            let outside = base.join("photos/2023");
            std::fs::create_dir_all(&outside)?;
            let old = SystemTime::now().checked_sub(FRESH * 2).ok_or("clock")?;
            let aged = |path: &Path| -> std::io::Result<()> {
                std::fs::write(path, b"x")?;
                std::fs::File::options()
                    .write(true)
                    .open(path)?
                    .set_modified(old)
            };
            aged(&column.join("5.png"))?;
            aged(&column.join("holiday.jpg"))?;
            aged(&column.join(".part-0123456789abcdef"))?;
            std::fs::write(column.join("6.png"), b"x")?;
            aged(&outside.join("7.png"))?;
            std::os::unix::fs::symlink(base.join("photos"), cache.join("9"))?;
            sweep(&cache);
            assert!(!column.join("5.png").exists(), "an old tile goes");
            assert!(
                !column.join(".part-0123456789abcdef").exists(),
                "an old part goes"
            );
            assert!(column.join("6.png").exists(), "a fresh tile stays");
            assert!(
                column.join("holiday.jpg").exists(),
                "only tiles are deleted"
            );
            assert!(outside.join("7.png").exists(), "never through a link");
            Ok(())
        })();
        let _ = std::fs::remove_dir_all(&base);
        result
    }

    #[test]
    #[cfg(feature = "network")]
    #[ignore = "fetches one tile from OpenStreetMap; start it by hand"]
    fn a_tile_arrives_from_openstreetmap_and_stays_in_the_cache()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut nonce = [0_u8; 8];
        getrandom::fill(&mut nonce)?;
        let folder =
            std::env::temp_dir().join(format!("medley-tiles-{:x}", u64::from_le_bytes(nonce)));
        let result = (|| -> Result<(), Box<dyn std::error::Error>> {
            let online = AtomicBool::new(true);
            let tile = load(Some(&folder), (1, 0, 0), &online).map_err(|e| format!("{e:?}"))?;
            assert_eq!((tile.width(), tile.height()), (256, 256));
            let path = tile_path(&folder, (1, 0, 0));
            assert!(path.is_file());
            // A cached square serves while fresh; the sweep keeps it and drops a stray part.
            sweep(&folder);
            assert!(path.is_file(), "a fresh square stays");
            let cached = load(Some(&folder), (1, 0, 0), &online).map_err(|e| format!("{e:?}"))?;
            assert_eq!(cached.width(), 256);
            Ok(())
        })();
        let _ = std::fs::remove_dir_all(&folder);
        result
    }

    #[test]
    fn a_tile_is_a_small_png() -> Result<(), Box<dyn std::error::Error>> {
        let mut bytes = std::io::Cursor::new(Vec::new());
        image::RgbaImage::new(256, 256).write_to(&mut bytes, image::ImageFormat::Png)?;
        let pixels = decode(bytes.get_ref())?;
        assert_eq!((pixels.width(), pixels.height()), (256, 256));
        let mut large = std::io::Cursor::new(Vec::new());
        image::RgbaImage::new(1024, 8).write_to(&mut large, image::ImageFormat::Png)?;
        assert!(decode(large.get_ref()).is_err());
        assert!(decode(b"not a picture").is_err());
        assert_eq!(
            tile_path(Path::new("/c"), (3, 4, 5)),
            PathBuf::from("/c/3/4/5.png")
        );
        Ok(())
    }
}
