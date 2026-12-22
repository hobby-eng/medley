//! Browse → Books: the books of the main side's folder, or of another folder, and a reading mode
//! for one of them. A book opens at the page where reading stopped; pages are drawn on a thread,
//! the newest wish first, for the width the pane shows, and in Continuous the chapters beside
//! the one read are read in after it. The last page, the reading mode, bookmarks and notes go
//! into `books::Shelf`, never into the book; notes export as a new text file. Nothing is read
//! while StegoCode is open.
mod reading;

use super::{BookRow, Books, Library, Main, MarkRow, Organizer, io::thumbnails};
use crate::books::{CONTINUOUS, MODES, Mark, Shelf};
use crate::fields::Kept;
use crate::files;
use crate::media::books::{self as book, Book, Page};
use slint::{ComponentHandle, Image, Model, ModelRc, VecModel};
use std::{
    cell::RefCell,
    collections::BTreeMap,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{Arc, mpsc},
};

/// The widest page drawn, in pixels.
const WIDEST: u32 = 2400;
/// The most characters of highlighted text a row of Bookmarks and notes shows.
const MARK_TEXT: usize = 80;
/// The largest PDF signed, in bytes.
pub(super) const LARGEST_PDF: u64 = 256 * 1024 * 1024;
/// A signature's shape, width over height, as the box on the page keeps it.
fn shape(signature: &crate::media::signature::Signature) -> Option<f64> {
    signature.normalized().map(|(aspect, _)| aspect)
}

/// A signature box's height for its width, both shares of a page of `page` pixels shown.
fn sign_height(width: f64, page: (f64, f64), aspect: f64) -> f64 {
    width * page.0 / page.1 / aspect
}

/// A page asked of the drawing thread.
struct Wish {
    path: PathBuf,
    /// Shared with the open book: a FictionBook holds its whole text.
    book: Arc<Book>,
    page: usize,
    width: u32,
    /// Whether the page itself is drawn; it is not when its text was read in already.
    draw: bool,
    /// Pages read in besides as text, for Continuous.
    near: Vec<usize>,
}

/// What the book threads report.
enum News {
    /// The books of a folder, with its name, or why it could not be read.
    Listed(PathBuf, String, Result<Vec<PathBuf>, String>),
    /// An opened book, or why it could not be opened.
    Opened(PathBuf, Result<Book, String>),
    /// A drawn page of a book.
    Drawn(PathBuf, usize, Result<DrawnPage, String>),
    /// The chapters read in beside a page, for Continuous.
    Near(PathBuf, Vec<(usize, String)>),
    Chosen(PathBuf),
    Exported(Result<PathBuf, String>),
    /// Reading aloud ended, or why it could not.
    Spoken(Result<(), String>),
    /// The voices Speech Dispatcher offers for the book's language.
    Voices(Vec<crate::platform::speech::Voice>),
    /// What Find job `u64` found on the other pages for the text looked for, if anything.
    Found(u64, String, Option<reading::Match>),
    /// The signed copy of a PDF written, or why not.
    Signed(u64, Result<PathBuf, String>),
    /// A draft saved where the person chose, or over its PDF, or why not.
    DraftSaved(Result<PathBuf, String>),
}

enum DrawnPage {
    Picture(slint::SharedPixelBuffer<slint::Rgba8Pixel>),
    Text(String),
}

/// The open book.
struct Open {
    path: PathBuf,
    book: Arc<Book>,
    page: usize,
    /// A page was asked for since the book opened.
    shown: bool,
    /// The page drawn last, which shows, or 0.
    drawn: usize,
    /// The text of the page shown and of the chapters beside it, for Continuous.
    texts: BTreeMap<usize, String>,
}

impl Open {
    /// What to draw for the page asked for, with the chapters beside it that Continuous needs
    /// and the book has not read in yet.
    fn wish(&self, width: u32, mode: i32) -> Wish {
        let continuous = mode == i32::from(CONTINUOUS) && self.book.kind.is_text();
        let near = [self.page.checked_sub(1), self.page.checked_add(1)]
            .into_iter()
            .flatten()
            .filter(|near| continuous && (1..=self.book.pages).contains(near))
            .filter(|near| !self.texts.contains_key(near))
            .collect();
        Wish {
            path: self.path.clone(),
            book: Arc::clone(&self.book),
            page: self.page,
            width,
            draw: !self.texts.contains_key(&self.page),
            near,
        }
    }
}

/// The books of one window.
pub(super) struct State {
    books: Vec<PathBuf>,
    listed_from: Option<PathBuf>,
    follows_main: bool,
    /// The album of the Books shelf the list shows, and how many of its books are missing.
    pub(super) album: Option<crate::albums::Id>,
    missing: usize,
    open: Option<Open>,
    /// The book asked to open last, whose opening is still under way.
    opening: Option<PathBuf>,
    /// A book chosen in the main list, which opens once its folder is listed here.
    asked: Option<PathBuf>,
    /// Why the shelf could not be written, which stays in view over the page's messages.
    kept_problem: Option<String>,
    /// The page area's width in pixels.
    width: u32,
    /// The shelf, read from `file` once.
    shelf: Option<Shelf>,
    file: Option<PathBuf>,
    wishes: Option<mpsc::Sender<Wish>>,
    news: mpsc::Sender<News>,
    told: mpsc::Receiver<News>,
    rows: Rc<VecModel<BookRow>>,
    marks: Rc<VecModel<MarkRow>>,
    /// The signature shown over the page while it is placed.
    signature: Option<crate::media::signature::Signature>,
    /// Counts each placing of a signature, so that a copy written ends only its own.
    placing: u64,
    /// A signed copy is being written, for this placing.
    writing: Option<u64>,
    /// Text to choose once the page it is on is drawn: the page, and its start and end.
    choose_on: Option<(usize, (usize, usize))>,
    /// The last match Find found, and how many searches of other pages have started, which
    /// a search under way reads to stop once another has.
    last_match: Option<reading::Match>,
    finding_job: Arc<std::sync::atomic::AtomicU64>,
    /// Reading aloud, while it goes on, and the voices Voice… lists.
    speech: Option<Arc<crate::platform::speech::Speech>>,
    voices: Vec<crate::platform::speech::Voice>,
    /// A PDF Medley made that is not saved yet, open to look at.
    draft: Option<super::jobs::Draft>,
}

impl Drop for State {
    /// Reading aloud ends with the window.
    fn drop(&mut self) {
        if let Some(speech) = &self.speech {
            speech.stop();
        }
    }
}

impl State {
    pub(super) fn new() -> Self {
        let (news, told) = mpsc::channel();
        Self {
            books: Vec::new(),
            listed_from: None,
            follows_main: true,
            album: None,
            missing: 0,
            open: None,
            opening: None,
            asked: None,
            kept_problem: None,
            width: 900,
            shelf: None,
            file: None,
            wishes: None,
            news,
            told,
            rows: Rc::new(VecModel::default()),
            marks: Rc::new(VecModel::default()),
            signature: None,
            placing: 0,
            writing: None,
            choose_on: None,
            last_match: None,
            finding_job: Arc::default(),
            speech: None,
            voices: Vec::new(),
            draft: None,
        }
    }

    /// The shelf as last read or written; read from its file the first time. An unreadable
    /// file reads as empty here and is never written over.
    fn shelf(&mut self) -> &Shelf {
        let file = self.file.clone();
        self.shelf.get_or_insert_with(|| {
            file.and_then(|file| Shelf::load(&file).ok())
                .unwrap_or_default()
        })
    }

    /// Makes one change to the shelf: the file is read again, changed and written, so another
    /// window's changes stay.
    fn change(&mut self, change: impl FnOnce(&mut Shelf)) -> Result<(), String> {
        let file = self
            .file
            .clone()
            .ok_or("There is no home folder to keep the places in.")?;
        self.shelf = Some(Shelf::update(&file, change)?);
        Ok(())
    }

    /// Starts the drawing thread, once.
    fn draw(&mut self, wish: Wish) {
        if self.wishes.is_none() {
            let (wishes, wished) = mpsc::channel::<Wish>();
            let news = self.news.clone();
            let started = std::thread::Builder::new()
                .name("viewer-book-pages".into())
                .spawn(move || {
                    // A wish that came while the chapters beside a page were read in.
                    let mut next: Option<Wish> = None;
                    loop {
                        let Some(mut wish) = next.take().or_else(|| wished.recv().ok()) else {
                            return;
                        };
                        // Only the newest wish is drawn; a draw of the same page it replaces
                        // still happens.
                        while let Ok(mut newer) = wished.try_recv() {
                            newer.draw |=
                                wish.draw && newer.page == wish.page && newer.path == wish.path;
                            wish = newer;
                        }
                        if !wish.draw {
                            if read_near(&wish, &wished, &mut next, &news).is_err() {
                                return;
                            }
                            continue;
                        }
                        thumbnails::wait_while_held();
                        let drawn = read_page(&wish, wish.page).map(|page| match page {
                            Page::Picture(image) => {
                                DrawnPage::Picture(slint::SharedPixelBuffer::clone_from_slice(
                                    image.as_raw(),
                                    image.width(),
                                    image.height(),
                                ))
                            }
                            Page::Text(text) => DrawnPage::Text(text),
                        });
                        if news
                            .send(News::Drawn(wish.path.clone(), wish.page, drawn))
                            .is_err()
                            || read_near(&wish, &wished, &mut next, &news).is_err()
                        {
                            return;
                        }
                    }
                });
            if started.is_ok() {
                self.wishes = Some(wishes);
            }
        }
        if let Some(wishes) = &self.wishes {
            let _ = wishes.send(wish);
        }
    }
}

/// Reads in the chapters beside the wish's page and sends them, those read before a newer wish
/// comes, which is kept in `next`. An error: the reader is gone.
fn read_near(
    wish: &Wish,
    wished: &mpsc::Receiver<Wish>,
    next: &mut Option<Wish>,
    news: &mpsc::Sender<News>,
) -> Result<(), ()> {
    let mut near = Vec::new();
    for page in &wish.near {
        if let Ok(newer) = wished.try_recv() {
            *next = Some(newer);
            break;
        }
        thumbnails::wait_while_held();
        if let Ok(Page::Text(text)) = read_page(wish, *page) {
            near.push((*page, text));
        }
    }
    if near.is_empty() {
        return Ok(());
    }
    news.send(News::Near(wish.path.clone(), near))
        .map_err(|_| ())
}

/// Page `page` of the wish's book, drawn or read as text, or why not.
fn read_page(wish: &Wish, page: usize) -> Result<Page, String> {
    std::panic::catch_unwind(|| book::page(&wish.path, &wish.book, page, wish.width))
        .unwrap_or_else(|_| Err("This page broke the reader.".into()))
}

/// The books of a folder, without its subfolders and hidden files, by name.
fn read_folder(folder: &Path) -> Result<Vec<PathBuf>, String> {
    let entries =
        std::fs::read_dir(folder).map_err(|e| format!("{}: {e}", files::label(folder)))?;
    let mut books: Vec<PathBuf> = entries
        .flatten()
        .filter(|entry| !entry.file_name().as_encoded_bytes().starts_with(b"."))
        .map(|entry| entry.path())
        .filter(|path| book::Kind::of(path).is_some() && path.is_file())
        .collect();
    books.sort_by_key(|path| files::label(path).to_lowercase());
    books.truncate(20_000);
    Ok(books)
}

impl Library {
    fn book_rows(&mut self, ui: &Main) {
        let books = self.books.books.clone();
        let rows: Vec<BookRow> = books
            .iter()
            .map(|path| {
                let place = self
                    .books
                    .shelf()
                    .books
                    .get(path)
                    .and_then(|reading| reading.last_page)
                    .map(|page| format!("Continue at page {page}"))
                    .unwrap_or_default();
                BookRow {
                    name: files::label(path).into(),
                    kind: book::Kind::of(path).map_or("", book::Kind::name).into(),
                    place: place.into(),
                }
            })
            .collect();
        self.books.rows.set_vec(rows);
        let _ = ui;
    }

    fn list_books(&mut self, ui: &Main, folder: PathBuf) {
        self.books.listed_from = Some(folder.clone());
        self.books.album = None;
        self.books.missing = 0;
        ui.global::<Books>().set_in_album(false);
        let news = self.books.news.clone();
        ui.global::<Books>()
            .set_note(format!("Reading {}…", files::label(&folder)).into());
        let _ = std::thread::Builder::new()
            .name("viewer-book-list".into())
            .spawn(move || {
                thumbnails::wait_while_held();
                let listed = read_folder(&folder);
                let _ = news.send(News::Listed(folder.clone(), files::label(&folder), listed));
            });
    }

    /// Lists the books of an album of the Books shelf; the list then stays with the album.
    pub(in super::super) fn list_books_paths(
        &mut self,
        ui: &Main,
        album: &crate::albums::Id,
        name: &str,
        paths: Vec<PathBuf>,
    ) {
        let from = PathBuf::from(format!("album:{}", album.as_str()));
        self.books.listed_from = Some(from.clone());
        self.books.follows_main = false;
        self.books.album = Some(album.clone());
        // Only files no longer where the album says count as missing.
        let (books, missing): (Vec<PathBuf>, Vec<PathBuf>) =
            paths.into_iter().partition(|path| path.is_file());
        self.books.missing = missing.len();
        let books: Vec<PathBuf> = books
            .into_iter()
            .filter(|path| book::Kind::of(path).is_some())
            .collect();
        let _ = self
            .books
            .news
            .send(News::Listed(from, name.to_owned(), Ok(books)));
        let ui_books = ui.global::<Books>();
        ui_books.set_in_album(true);
        ui_books.set_reading(false);
    }

    /// Remove from album: the selected book leaves the album the list shows.
    fn book_out_of_album(&mut self, ui: &Main, index: usize) {
        let (Some(album), Some(path)) = (
            self.books.album.clone(),
            self.books.books.get(index).cloned(),
        ) else {
            return;
        };
        let said = self.remove_from_shelf(ui, &album, &path);
        ui.set_browser_status(said.into());
    }

    /// Add to album: the selected book goes into the chosen album of the Books shelf, or into a
    /// new album named after the list.
    fn book_to_album(&mut self, ui: &Main, index: usize) {
        let Some(path) = self.books.books.get(index).cloned() else {
            return;
        };
        let books = ui.global::<Books>();
        let albums = self.albums_on(crate::albums::Media::Books);
        let choice = usize::try_from(books.get_album_choice()).unwrap_or(0);
        let album = choice
            .checked_sub(1)
            .and_then(|i| albums.get(i))
            .map(|(id, _)| id.clone());
        let name = Some(books.get_source().to_string())
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| "Books".into());
        let said = self.add_to_shelf(ui, crate::albums::Media::Books, album, &name, &[path]);
        ui.set_browser_status(said.into());
    }

    /// Browse → Books opened: it lists the main side's folder, unless another was chosen.
    pub(super) fn show_books(&mut self, ui: &Main) {
        if self.books.follows_main
            && let Some(folder) = self.open_folder.clone()
            && self.books.listed_from.as_ref() != Some(&folder)
        {
            self.list_books(ui, folder);
        }
    }

    /// Opens a book chosen elsewhere, in the main list or File, Open file: Browse, Books shows
    /// its folder and the book opens there.
    pub(in super::super) fn read_book(&mut self, ui: &Main, path: PathBuf) {
        let listed = self.books.books.contains(&path);
        let folder = path.parent().map(Path::to_path_buf).unwrap_or_default();
        self.books.asked = Some(path);
        if !listed && self.open_folder.as_ref() != Some(&folder) {
            // Browse, Books lists the book's folder, not the main side's.
            self.books.follows_main = false;
        }
        // Straight to the pane: the menu's callback would borrow the library again.
        self.show_pane(ui, super::organize::Pane::Books);
        if listed {
            self.open_asked(ui);
        } else {
            self.list_books(ui, folder);
        }
    }

    /// The book chosen elsewhere, once the list holds it.
    fn open_asked(&mut self, ui: &Main) {
        let Some(path) = self.books.asked.take() else {
            return;
        };
        match self.books.books.iter().position(|book| *book == path) {
            Some(index) => self.open_book(ui, index),
            None => ui
                .global::<Books>()
                .set_note(format!("{} could not be found.", files::label(&path)).into()),
        }
    }

    fn open_book(&mut self, ui: &Main, index: usize) {
        let Some(path) = self.books.books.get(index).cloned() else {
            return;
        };
        // The bar of a draft shows over the draft only.
        let draft = self
            .books
            .draft
            .as_ref()
            .filter(|draft| draft.path == path)
            .map(|draft| files::label(&draft.suggested));
        ui.global::<Books>()
            .set_draft(draft.unwrap_or_default().into());
        let books = ui.global::<Books>();
        books.set_problem("".into());
        books.set_busy(true);
        books.set_title(files::label(&path).into());
        self.books.opening = Some(path.clone());
        let news = self.books.news.clone();
        let _ = std::thread::Builder::new()
            .name("viewer-book-open".into())
            .spawn(move || {
                thumbnails::wait_while_held();
                let opened = std::panic::catch_unwind(|| book::open(&path))
                    .unwrap_or_else(|_| Err("This book broke the reader.".into()));
                let _ = news.send(News::Opened(path, opened));
            });
    }

    /// Shows page `page` of the open book, kept inside it, and keeps it as the last page.
    fn go_to(&mut self, ui: &Main, page: usize) {
        let width = self.books.width;
        let Some(open) = &mut self.books.open else {
            return;
        };
        let page = page.clamp(1, open.book.pages);
        let turned = open.page != page || !open.shown;
        open.page = page;
        open.shown = true;
        let books = ui.global::<Books>();
        let wish = open.wish(width, books.get_mode());
        // A chapter read in already shows at once.
        if let Some(text) = open.texts.get(&page).filter(|_| !wish.draw) {
            let drawn = Ok(DrawnPage::Text(text.clone()));
            let _ = self
                .books
                .news
                .send(News::Drawn(open.path.clone(), page, drawn));
        }
        let path = open.path.clone();
        books.set_page(i32::try_from(page).unwrap_or(i32::MAX));
        books.set_page_entry(page.to_string().into());
        books.set_busy(true);
        if wish.draw || !wish.near.is_empty() {
            self.books.draw(wish);
        }
        // A redraw for a new width is no turn: the keys and the scroll stay.
        if !turned {
            return;
        }
        // A signature is placed on the page it was begun on, and a match waiting for another
        // page is let go.
        self.end_signing(ui);
        if self
            .books
            .choose_on
            .is_some_and(|(wanted, _)| wanted != page)
        {
            self.books.choose_on = None;
        }
        self.show_bookmarked(ui);
        books.set_turned(books.get_turned().wrapping_add(1));
        let kept = self
            .books
            .change(|shelf| shelf.books.entry(path).or_default().last_page = Some(page));
        self.keep_problem(&books, kept);
    }

    /// Why the shelf could not keep a change stays in view over the page's messages until a
    /// change is kept again.
    fn keep_problem(&mut self, books: &Books, kept: Result<(), String>) {
        let before = self.books.kept_problem.take();
        self.books.kept_problem = kept.err();
        match &self.books.kept_problem {
            Some(problem) => books.set_problem(problem.as_str().into()),
            None if before.is_some_and(|before| books.get_problem().as_str() == before) => {
                books.set_problem("".into());
            }
            None => {}
        }
    }

    fn show_marks(&mut self, ui: &Main) {
        let Some(path) = self.books.open.as_ref().map(|open| open.path.clone()) else {
            return;
        };
        let reading = self
            .books
            .shelf()
            .books
            .get(&path)
            .cloned()
            .unwrap_or_default();
        let number = |n: usize| i32::try_from(n).unwrap_or(i32::MAX);
        let mut marks: Vec<MarkRow> = reading
            .bookmarks
            .iter()
            .map(|mark| (mark, false))
            .chain(reading.notes.iter().map(|mark| (mark, true)))
            .map(|(mark, note)| MarkRow {
                page: number(mark.page),
                text: mark.text.clone().into(),
                note,
                colour: 0,
                from: -1,
                to: -1,
            })
            .collect();
        // Text chosen and kept: a little of it, then its note.
        marks.extend(reading.highlights.iter().map(|kept| {
            let mut shown = format!("“{}”", book::shortened(&kept.text, MARK_TEXT));
            if !kept.note.is_empty() {
                shown.push_str(&format!(" — {}", kept.note));
            }
            MarkRow {
                page: number(kept.page),
                text: shown.into(),
                note: !kept.note.is_empty(),
                colour: i32::from(kept.colour),
                from: number(kept.start),
                to: number(kept.end),
            }
        }));
        marks.sort_by_key(|mark| (mark.page, mark.from, mark.note));
        self.books.marks.set_vec(marks);
        self.show_bookmarked(ui);
    }

    /// Whether the page shown has a bookmark, for the reader's menu.
    fn show_bookmarked(&mut self, ui: &Main) {
        let Some((path, page)) = self.books.open.as_ref().map(|o| (o.path.clone(), o.page)) else {
            return;
        };
        let marked = self
            .books
            .shelf()
            .books
            .get(&path)
            .is_some_and(|reading| reading.bookmarks.iter().any(|mark| mark.page == page));
        ui.global::<Books>().set_bookmarked(marked);
    }

    /// The reading mode chosen, kept for the book.
    fn mode_changed(&mut self, ui: &Main) {
        let Some(path) = self.books.open.as_ref().map(|open| open.path.clone()) else {
            return;
        };
        let last = MODES.len() - 1;
        let mode =
            usize::try_from(ui.global::<Books>().get_mode()).map_or(0, |mode| mode.min(last));
        let mode = u8::try_from(mode).unwrap_or(0);
        let kept = self
            .books
            .change(|shelf| shelf.books.entry(path).or_default().mode = mode);
        self.keep_problem(&ui.global::<Books>(), kept);
        self.read_near(ui);
    }

    /// Reads in the chapters beside the page shown that Continuous needs, without turning.
    fn read_near(&mut self, ui: &Main) {
        let width = self.books.width;
        let Some(open) = &self.books.open else {
            return;
        };
        let mut wish = open.wish(width, ui.global::<Books>().get_mode());
        wish.draw = false;
        if !wish.near.is_empty() {
            self.books.draw(wish);
        }
    }

    /// The chapters beside the page shown, as far as they are read in, for Continuous; the
    /// others are let go.
    fn show_near(&mut self, ui: &Main) {
        let Some(open) = &mut self.books.open else {
            return;
        };
        let (page, drawn) = (open.page, open.drawn);
        open.texts
            .retain(|near, _| near.abs_diff(page) <= 1 || near.abs_diff(drawn) <= 1);
        let text = |near: Option<usize>| {
            near.and_then(|near| open.texts.get(&near))
                .map_or("", String::as_str)
        };
        let books = ui.global::<Books>();
        books.set_before(text(drawn.checked_sub(1).filter(|_| drawn > 1)).into());
        books.set_after(text(drawn.checked_add(1).filter(|_| drawn > 0)).into());
    }

    /// Takes away the bookmark of the page shown.
    fn unbookmark(&mut self, ui: &Main) {
        let Some((path, page)) = self.books.open.as_ref().map(|o| (o.path.clone(), o.page)) else {
            return;
        };
        let kept = self.books.change(|shelf| {
            let reading = shelf.books.entry(path).or_default();
            reading.bookmarks.retain(|mark| mark.page != page);
        });
        self.keep_problem(&ui.global::<Books>(), kept);
        self.show_marks(ui);
    }

    fn add_mark(&mut self, ui: &Main, note: bool) {
        let Some(open) = &self.books.open else {
            return;
        };
        let (path, page) = (open.path.clone(), open.page);
        let books = ui.global::<Books>();
        let text = if note {
            let text = books.get_note_entry().trim().to_owned();
            if text.is_empty() {
                return;
            }
            text
        } else {
            format!("Page {page}")
        };
        let kept = self.books.change(|shelf| {
            let reading = shelf.books.entry(path).or_default();
            let marks = if note {
                &mut reading.notes
            } else {
                &mut reading.bookmarks
            };
            // A page has one bookmark.
            if note || !marks.iter().any(|mark| mark.page == page) {
                marks.push(Mark { page, text });
            }
        });
        // The note stays in its field when it could not be kept.
        if kept.is_ok() && note {
            books.set_note_entry("".into());
        }
        self.keep_problem(&books, kept);
        self.show_marks(ui);
    }

    /// Removes the bookmark, note or text kept at row `row` of the list beside the page.
    fn remove_mark(&mut self, ui: &Main, row: usize) {
        let Some(path) = self.books.open.as_ref().map(|open| open.path.clone()) else {
            return;
        };
        let Some(chosen) = self.books.marks.row_data(row) else {
            return;
        };
        let page = usize::try_from(chosen.page).unwrap_or_default();
        let text = chosen.text.to_string();
        let kept = self.books.change(|shelf| {
            let reading = shelf.books.entry(path).or_default();
            // Text chosen and kept is known by where it lies on its page.
            if let (Ok(start), Ok(end)) = (usize::try_from(chosen.from), usize::try_from(chosen.to))
            {
                reading
                    .highlights
                    .retain(|kept| !kept.lies_at(page, start, end));
                return;
            }
            let marks = if chosen.note {
                &mut reading.notes
            } else {
                &mut reading.bookmarks
            };
            if let Some(at) = marks
                .iter()
                .position(|mark| mark.page == page && mark.text == text)
            {
                marks.remove(at);
            }
        });
        self.keep_problem(&ui.global::<Books>(), kept);
        self.show_marks(ui);
    }

    /// A row of Bookmarks and notes opened: its page, with the text it keeps chosen there.
    fn open_mark(&mut self, ui: &Main, row: usize) {
        let Some(mark) = self.books.marks.row_data(row) else {
            return;
        };
        let page = usize::try_from(mark.page).unwrap_or(1);
        match (usize::try_from(mark.from), usize::try_from(mark.to)) {
            (Ok(start), Ok(end)) => self.choose_on_page(ui, page, start, end),
            _ => self.go_to(ui, page),
        }
    }

    /// Takes what the book threads report; on the window's timer.
    pub(super) fn books_tick(&mut self, ui: &Main) {
        let told: Vec<News> = self.books.told.try_iter().collect();
        let books = ui.global::<Books>();
        for news in told {
            match news {
                News::Listed(folder, name, listed)
                    if self.books.listed_from.as_ref() == Some(&folder) =>
                {
                    match listed {
                        Ok(found) => {
                            books.set_note(
                                if found.is_empty() {
                                    format!("No books in {name}.")
                                } else {
                                    String::new()
                                }
                                .into(),
                            );
                            self.books.books = found;
                            self.open_asked(ui);
                        }
                        Err(error) => {
                            self.books.books.clear();
                            // A book asked for from elsewhere is not opened by a later list.
                            self.books.asked = None;
                            books.set_note(error.into());
                        }
                    }
                    if self.books.missing > 0 && self.books.album.is_some() {
                        books.set_note(
                            format!(
                                "{} of the album could not be found where it says.",
                                super::organize::count(self.books.missing, "book", "books")
                            )
                            .into(),
                        );
                    }
                    books.set_source(name.into());
                    books.set_selected(-1);
                    self.book_rows(ui);
                }
                News::Listed(..) => {}
                // Only the book asked for last opens, and only while it is still wanted.
                News::Opened(path, _) if self.books.opening.as_ref() != Some(&path) => {}
                News::Opened(path, Ok(opened)) => {
                    self.books.opening = None;
                    let start = self
                        .books
                        .shelf()
                        .books
                        .get(&path)
                        .and_then(|reading| reading.last_page)
                        .unwrap_or(1);
                    books.set_pages(i32::try_from(opened.pages).unwrap_or(i32::MAX));
                    books.set_is_text(opened.kind.is_text());
                    books.set_can_sign(opened.kind == book::Kind::Pdf);
                    let mode = self
                        .books
                        .shelf()
                        .books
                        .get(&path)
                        .map_or(0, |reading| reading.mode);
                    books.set_mode(i32::from(mode));
                    books.set_can_search_web(cfg!(feature = "network"));
                    books.set_can_translate(cfg!(feature = "translate"));
                    books.set_can_speak(crate::platform::speech::available());
                    books.set_finding(false);
                    self.forget_find(ui);
                    self.end_signing(ui);
                    clear_page(&books);
                    books.set_reading(true);
                    self.books.open = Some(Open {
                        path,
                        book: Arc::new(opened),
                        page: start,
                        shown: false,
                        drawn: 0,
                        texts: BTreeMap::new(),
                    });
                    self.go_to(ui, start);
                    self.show_marks(ui);
                    self.show_contents(ui);
                }
                News::Opened(path, Err(error)) => {
                    self.books.opening = None;
                    books.set_busy(false);
                    ui.set_browser_status(format!("{}: {error}", files::label(&path)).into());
                }
                News::Drawn(path, page, drawn) => {
                    let current = self
                        .books
                        .open
                        .as_ref()
                        .is_some_and(|open| open.path == path && open.page == page);
                    if !current {
                        continue;
                    }
                    books.set_busy(false);
                    books.set_drawn(books.get_drawn().wrapping_add(1));
                    // A page that could not be drawn leaves the one shown, and its neighbours.
                    if let Some(open) = self.books.open.as_mut().filter(|_| drawn.is_ok()) {
                        open.drawn = page;
                        if let Ok(DrawnPage::Text(text)) = &drawn {
                            open.texts.insert(page, text.clone());
                        }
                        books.set_text_page(i32::try_from(page).unwrap_or(i32::MAX));
                        self.show_near(ui);
                    }
                    match drawn {
                        Ok(DrawnPage::Picture(pixels)) => {
                            books.set_problem(
                                self.books.kept_problem.clone().unwrap_or_default().into(),
                            );
                            books.set_picture(Image::from_rgba8(pixels));
                        }
                        Ok(DrawnPage::Text(text)) => {
                            books.set_problem(
                                self.books.kept_problem.clone().unwrap_or_default().into(),
                            );
                            books.set_text(text.into());
                            // A match Find found on this page is chosen now it shows.
                            if let Some((wanted, (start, end))) = self.books.choose_on
                                && wanted == page
                            {
                                self.books.choose_on = None;
                                self.choose(ui, start, end);
                            }
                        }
                        Err(error) => books.set_problem(error.into()),
                    }
                }
                News::Near(path, texts) => {
                    if let Some(open) = self.books.open.as_mut().filter(|open| open.path == path) {
                        open.texts.extend(texts);
                        self.show_near(ui);
                    }
                }
                News::Chosen(folder) => {
                    self.books.follows_main = false;
                    self.list_books(ui, folder);
                }
                News::Exported(Ok(path)) => {
                    ui.set_browser_status(
                        format!("Saved the notes in {}.", files::label(&path)).into(),
                    );
                }
                News::Exported(Err(error)) => ui.set_browser_status(error.into()),
                News::Found(job, needle, found) => self.found_elsewhere(ui, job, &needle, found),
                News::Voices(voices) => self.show_voices(ui, voices),
                News::Spoken(said) => {
                    self.books.speech = None;
                    books.set_speaking(false);
                    if let Err(error) = said {
                        ui.set_browser_status(error.into());
                    }
                }
                News::DraftSaved(saved) => match saved {
                    Ok(path) => {
                        if let Some(draft) = self.books.draft.take() {
                            let _ = std::fs::remove_file(&draft.path);
                        }
                        books.set_draft("".into());
                        ui.set_browser_status(format!("Saved {}.", path.display()).into());
                        self.read_book(ui, path);
                    }
                    Err(error) => ui.set_browser_status(error.into()),
                },
                News::Signed(placing, written) => {
                    self.books.writing = None;
                    books.set_saving(false);
                    match written {
                        Ok(path) => {
                            // The placing it was written for ends; one begun since stays.
                            if placing == self.books.placing {
                                self.end_signing(ui);
                            }
                            // The signed copy opens to look at, as every file Medley makes.
                            if let Some(original) =
                                self.books.open.as_ref().map(|open| open.path.clone())
                            {
                                let suggested = files::free_name(&original, "signed", "pdf");
                                self.open_draft(
                                    ui,
                                    super::jobs::Draft {
                                        path,
                                        suggested,
                                        original: Some(original),
                                    },
                                );
                            }
                        }
                        Err(error) => ui.set_browser_status(error.into()),
                    }
                }
            }
        }
        if ui.global::<Organizer>().get_browse() == super::organize::Pane::Books as i32
            && !books.get_reading()
        {
            self.show_books(ui);
        }
    }

    /// Sign page… and Other signature…: once the page is drawn, the signatures kept open to
    /// choose one, or the pad to draw one.
    fn ask_signature(&self, ui: &Main) {
        if !ui.global::<Books>().get_can_sign() {
            return;
        }
        if self.shown_page(ui).is_none() {
            ui.set_browser_status("Wait for the page to be drawn.".into());
            return;
        }
        super::signing::choose_for_page(ui);
    }

    /// Shows the signature chosen over the page to be placed, as a pen leaves it: a third of the
    /// page wide and no taller than a fifth, in its lower right; one placed already is replaced
    /// where it stands, as wide as it was.
    pub(super) fn begin_signing(&mut self, ui: &Main, kept: crate::media::signature::Signature) {
        let books = ui.global::<Books>();
        let Some(page) = self.shown_page(ui) else {
            ui.set_browser_status("Wait for the page to be drawn.".into());
            return;
        };
        let Some(aspect) = shape(&kept) else {
            return;
        };
        let share = |v: f64| v.clamp(0.0, 1.0) as f32;
        let placed = books.get_signing();
        let mut wide = if placed {
            f64::from(books.get_sign_w())
        } else {
            0.3
        };
        if sign_height(wide, page, aspect) > 0.2 {
            wide = 0.2 * page.1 / page.0 * aspect;
        }
        let runs: Vec<crate::workspaces::viewer::InkRun> = kept
            .runs_in(1000.0)
            .into_iter()
            .map(|run| crate::workspaces::viewer::InkRun {
                path: run.path.into(),
                width: run.width as f32,
            })
            .collect();
        books.set_sign_runs(slint::ModelRc::new(slint::VecModel::from(runs)));
        books.set_sign_aspect(aspect as f32);
        let [r, g, b] = kept.ink.colour();
        books.set_sign_ink(slint::Color::from_rgb_u8(r, g, b));
        books.set_sign_w(share(wide));
        let (x, y) = if placed {
            (f64::from(books.get_sign_x()), f64::from(books.get_sign_y()))
        } else {
            (
                1.0 - wide - 0.06,
                1.0 - sign_height(wide, page, aspect) - 0.06,
            )
        };
        // Kept on the page whole.
        books.set_sign_x(share(x.min(1.0 - wide)));
        books.set_sign_y(share(y.min(1.0 - sign_height(wide, page, aspect))));
        books.set_signing(true);
        self.books.placing += 1;
        self.books.signature = Some(kept);
    }

    /// The page shown, in pixels, once it is drawn: not while the next one is still coming.
    fn shown_page(&self, ui: &Main) -> Option<(f64, f64)> {
        let books = ui.global::<Books>();
        let size = books.get_picture().size();
        (self.books.open.is_some() && !books.get_busy() && size.width > 0 && size.height > 0)
            .then(|| (f64::from(size.width), f64::from(size.height)))
    }

    /// Leaves placing a signature.
    fn end_signing(&mut self, ui: &Main) {
        self.books.signature = None;
        ui.global::<Books>().set_signing(false);
    }

    /// Save signed copy: the PDF with the signature shown laid where it was placed on the page,
    /// written beside it as a new file; the book itself never changes.
    fn save_signed(&mut self, ui: &Main) {
        let books = ui.global::<Books>();
        if self.books.writing.is_some() {
            ui.set_browser_status("A signed copy is still being written.".into());
            return;
        }
        let Some(page) = self.shown_page(ui) else {
            ui.set_browser_status("Wait for the page to be drawn.".into());
            return;
        };
        let (Some(open), Some(kept)) = (&self.books.open, self.books.signature.clone()) else {
            return;
        };
        let Some(aspect) = shape(&kept) else {
            return;
        };
        let width = f64::from(books.get_sign_w());
        let at = crate::media::pdf_sign::Placement {
            page: open.page,
            left: f64::from(books.get_sign_x()),
            top: f64::from(books.get_sign_y()),
            width,
            height: sign_height(width, page, aspect),
        };
        let (path, news, placing) = (
            open.path.clone(),
            self.books.news.clone(),
            self.books.placing,
        );
        self.books.writing = Some(placing);
        books.set_saving(true);
        ui.set_browser_status("Signing the page…".into());
        let started = std::thread::Builder::new()
            .name("viewer-book-sign".into())
            .spawn(move || {
                thumbnails::wait_while_held();
                let signed = std::panic::catch_unwind(|| {
                    let bytes = files::read_document(&path, LARGEST_PDF)?;
                    let out = crate::media::pdf_sign::sign(bytes, &kept, &at)?;
                    let stem = files::free_name(&path, "signed", "pdf")
                        .file_stem()
                        .map_or_else(|| "signed".into(), |s| s.to_string_lossy().into_owned());
                    files::write_draft(&stem, "pdf", &out)
                })
                .unwrap_or_else(|_| Err("This PDF broke the signing.".into()));
                let _ = news.send(News::Signed(placing, signed));
            });
        if started.is_err() {
            self.books.writing = None;
            books.set_saving(false);
            ui.set_browser_status("The signed copy could not be started.".into());
        }
    }

    /// Opens a PDF Medley made, kept as a draft, in the reader, with Save, Save as… and Discard
    /// over it; a draft opened before and not saved goes.
    pub(in super::super) fn open_draft(&mut self, ui: &Main, draft: super::jobs::Draft) {
        if let Some(old) = self.books.draft.take()
            && old.path != draft.path
        {
            let _ = std::fs::remove_file(&old.path);
        }
        let books = ui.global::<Books>();
        books.set_draft(files::label(&draft.suggested).into());
        books.set_draft_over(draft.original.is_some());
        let path = draft.path.clone();
        self.books.draft = Some(draft);
        ui.invoke_close_tools();
        self.read_book(ui, path);
    }

    /// Save (`over`: in the place of the PDF it was made from, which goes to the trash) or
    /// Save as… (where the person chooses) the draft open in the reader.
    fn save_draft(&mut self, ui: &Main, over: bool) {
        let Some(draft) = self.books.draft.as_ref() else {
            return;
        };
        let (path, suggested, original) = (
            draft.path.clone(),
            draft.suggested.clone(),
            draft.original.clone(),
        );
        let news = self.books.news.clone();
        ui.set_browser_status("Saving…".into());
        let started = std::thread::Builder::new()
            .name("viewer-draft-save".into())
            .spawn(move || {
                thumbnails::wait_while_held();
                let saved = (|| -> Result<Option<PathBuf>, String> {
                    let bytes = files::read_document(&path, LARGEST_PDF)?;
                    if over {
                        let original = original.ok_or("This PDF was made new: Save as….")?;
                        files::replace_via_trash(&original, &bytes, crate::platform::trash::trash)?;
                        return Ok(Some(original));
                    }
                    let Some(chosen) = files::choose_new_kind("pdf", "PDF document", &suggested)?
                    else {
                        return Ok(None);
                    };
                    files::publish_copy(&chosen, &bytes, &path)?;
                    Ok(Some(chosen))
                })();
                match saved {
                    Ok(Some(saved)) => {
                        let _ = news.send(News::DraftSaved(Ok(saved)));
                    }
                    Ok(None) => {}
                    Err(error) => {
                        let _ = news.send(News::DraftSaved(Err(error)));
                    }
                }
            });
        if started.is_err() {
            ui.set_browser_status("Saving could not start.".into());
        }
    }

    /// Discard: the draft goes, and the reader with it.
    fn discard_draft(&mut self, ui: &Main) {
        if let Some(draft) = self.books.draft.take() {
            let _ = std::fs::remove_file(&draft.path);
        }
        ui.global::<Books>().set_draft("".into());
        ui.set_browser_status("The PDF that was made is discarded.".into());
        self.show_pane(ui, super::organize::Pane::Photos);
    }

    fn export_notes(&mut self, ui: &Main) {
        let Some(path) = self.books.open.as_ref().map(|open| open.path.clone()) else {
            return;
        };
        let text = self.books.shelf().notes_text(&path);
        let initial = path.with_extension("notes.txt");
        let news = self.books.news.clone();
        ui.set_browser_status("Choose where the notes go…".into());
        let _ = std::thread::Builder::new()
            .name("viewer-book-notes".into())
            .spawn(move || {
                let Ok(Some(chosen)) = files::choose_new_kind("txt", "text", &initial) else {
                    return;
                };
                let written = std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&chosen)
                    .and_then(|mut file| {
                        use std::io::Write;
                        let written = file
                            .write_all(text.as_bytes())
                            .and_then(|()| file.sync_all());
                        if written.is_err() {
                            let _ = std::fs::remove_file(&chosen);
                        }
                        written
                    })
                    .map(|()| chosen.clone())
                    .map_err(|e| format!("{}: {e}", files::label(&chosen)));
                let _ = news.send(News::Exported(written));
            });
    }
}

/// The reader shows no page, nor chapters beside one.
fn clear_page(books: &Books) {
    books.set_picture(Image::default());
    books.set_text("".into());
    books.set_text_page(0);
    books.set_before("".into());
    books.set_after("".into());
}

/// Lines of the same text, as many as a long chapter holds, which the reader lays out to know a
/// line's height to a small part of a pixel.
fn line_probe() -> String {
    vec!["Ag"; 4000].join("\n")
}

/// Connects the books pane's callbacks.
pub(super) fn wire(ui: &Main, state: &Rc<RefCell<Library>>) {
    let books = ui.global::<Books>();
    {
        let library = &mut *state.borrow_mut();
        library.books.file = library
            .organizing
            .store()
            .ok()
            .map(|store| store.root().join("books.txt"));
    }
    books.set_line_probe(line_probe().into());
    books.set_rows(ModelRc::from(state.borrow().books.rows.clone()));
    books.set_marks(ModelRc::from(state.borrow().books.marks.clone()));
    macro_rules! on {
        ($name:ident, |$library:ident, $ui:ident $(, $arg:ident)*| $body:expr) => {{
            let (weak, state) = (ui.as_weak(), state.clone());
            books.$name(move |$($arg),*| {
                if let Some($ui) = weak.upgrade() {
                    let $library = &mut *state.borrow_mut();
                    $body;
                }
            });
        }};
    }
    on!(on_open, |library, ui, index| {
        if let Ok(index) = usize::try_from(index) {
            library.open_book(&ui, index);
        }
    });
    on!(on_back, |library, ui| {
        library.stop_reading();
        library.forget_find(&ui);
        library.books.open = None;
        library.books.opening = None;
        let books = ui.global::<Books>();
        books.set_reading(false);
        library.end_signing(&ui);
        clear_page(&books);
        library.book_rows(&ui);
    });
    on!(on_go, |library, ui, page| {
        library.go_to(&ui, usize::try_from(page.max(1)).unwrap_or(1));
    });
    on!(on_bookmark, |library, ui| library.add_mark(&ui, false));
    on!(on_add_note, |library, ui| library.add_mark(&ui, true));
    on!(on_remove_mark, |library, ui, row| {
        if let Ok(row) = usize::try_from(row) {
            library.remove_mark(&ui, row);
        }
    });
    on!(on_export_notes, |library, ui| library.export_notes(&ui));
    on!(on_save_draft, |library, ui, over| library
        .save_draft(&ui, over));
    on!(on_discard_draft, |library, ui| library.discard_draft(&ui));
    {
        let (weak, state) = (ui.as_weak(), state.clone());
        ui.on_open_draft(move |path, suggested, original| {
            if let Some(ui) = weak.upgrade() {
                let original = (!original.is_empty()).then(|| PathBuf::from(original.as_str()));
                state.borrow_mut().open_draft(
                    &ui,
                    super::jobs::Draft {
                        path: PathBuf::from(path.as_str()),
                        suggested: PathBuf::from(suggested.as_str()),
                        original,
                    },
                );
            }
        });
    }
    on!(on_sign_page, |library, ui| library.ask_signature(&ui));
    on!(on_text_action, |library, ui, action, from, to| library
        .text_action(&ui, action, from, to));
    on!(on_find, |library, ui, forward, from, to| library
        .find_in_book(&ui, forward, from, to));
    on!(on_unbookmark, |library, ui| library.unbookmark(&ui));
    on!(on_mode_changed, |library, ui| library.mode_changed(&ui));
    on!(on_open_mark, |library, ui, row| {
        if let Ok(row) = usize::try_from(row) {
            library.open_mark(&ui, row);
        }
    });
    on!(on_voices_wanted, |library, ui| library.voices_wanted(&ui));
    on!(on_voice_chosen, |library, ui, row| library
        .voice_chosen(&ui, row));
    on!(on_try_voice, |library, ui| library.try_voice(&ui));
    on!(on_stop_reading, |library, ui| {
        let _ = ui;
        library.stop_reading();
    });
    {
        let weak = ui.as_weak();
        books.on_full_screen(move || {
            if let Some(ui) = weak.upgrade() {
                let window = ui.window();
                window.set_fullscreen(!window.is_fullscreen());
            }
        });
        let weak = ui.as_weak();
        books.on_look_changed(move || {
            if let Some(ui) = weak.upgrade() {
                ui.invoke_preferences_changed();
            }
        });
    }
    on!(on_save_signed, |library, ui| library.save_signed(&ui));
    on!(on_remove_from_album, |library, ui, index| {
        if let Ok(index) = usize::try_from(index) {
            library.book_out_of_album(&ui, index);
        }
    });
    on!(on_add_to_album, |library, ui, index| {
        if let Ok(index) = usize::try_from(index) {
            library.book_to_album(&ui, index);
        }
    });
    on!(on_open_folder, |library, ui| {
        let _ = ui;
        let news = library.books.news.clone();
        let _ = std::thread::Builder::new()
            .name("viewer-book-choose".into())
            .spawn(move || {
                if let Some(folder) = files::choose(files::role::FOLDER, 0)
                    .ok()
                    .and_then(|chosen| chosen.into_iter().next())
                    .map(PathBuf::from)
                    .filter(|path| path.is_dir())
                {
                    let _ = news.send(News::Chosen(folder));
                }
            });
    });
    on!(on_resized, |library, ui, width| {
        // Pages are drawn a little sharper than the pane, for high-density screens.
        #[expect(clippy::cast_possible_truncation, reason = "pane pixels")]
        let wanted = ((f64::from(width) * 1.5) as u32).clamp(320, WIDEST);
        // Only a clear change draws the page again.
        if wanted.abs_diff(library.books.width) > 120 {
            library.books.width = wanted;
            if let Some(page) = library.books.open.as_ref().map(|open| open.page) {
                library.go_to(&ui, page);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_lists_its_books_by_name() -> Result<(), Box<dyn std::error::Error>> {
        let folder = crate::files::scratch_folder("shelf");
        let result = (|| -> Result<(), Box<dyn std::error::Error>> {
            for name in ["b.pdf", "A.epub", "c.cbz", "notes.txt", ".hidden.pdf"] {
                std::fs::write(folder.join(name), b"x")?;
            }
            let names: Vec<String> = read_folder(&folder)?
                .iter()
                .map(|p| files::label(p))
                .collect();
            assert_eq!(names, ["A.epub", "b.pdf", "c.cbz"]);
            Ok(())
        })();
        std::fs::remove_dir_all(&folder)?;
        result
    }
}
