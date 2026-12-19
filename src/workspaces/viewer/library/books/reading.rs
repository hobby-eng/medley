//! The reader's menu and Find for books read as text: the text chosen copied as a quote,
//! looked for through the book or on the web, looked up in Wiktionary or translated (on this
//! computer, or in the browser), read aloud, highlighted or kept with a note; Find from page to
//! page; the contents; a bookmark taken away. The text chosen comes as byte offsets of the page
//! shown, which is the
//! text Rust gave the window; other pages are read as the reader shows them, on a thread, once
//! StegoCode is closed.
use super::super::{Books, ContentsRow, Library, Main};
use super::{News, thumbnails};
use crate::files;
use slint::{ComponentHandle, ModelRc, VecModel};
use std::sync::{Arc, atomic::AtomicU64, atomic::Ordering};

/// The menu's actions on the text chosen, as ui/books.slint numbers them; Stop has a callback
/// of its own. 7 fills the note field with the note the text chosen has, before it is typed.
const QUOTE: i32 = 1;
const SEARCH_BOOK: i32 = 2;
#[cfg(feature = "network")]
const SEARCH_WEB: i32 = 3;
const READ_ALOUD: i32 = 4;
const NOTE: i32 = 6;
const NOTE_FIELD: i32 = 7;
/// Translate, in Tools → Translate…, on this computer.
#[cfg(feature = "translate")]
const TRANSLATE: i32 = 8;
/// Translate in the browser, and Look up in Wiktionary.
#[cfg(feature = "network")]
const TRANSLATE_WEB: i32 = 9;
#[cfg(feature = "network")]
const LOOK_UP: i32 = 10;
/// Highlight in colour 1 to 4: 11 to 14.
const HIGHLIGHT: std::ops::RangeInclusive<i32> = 11..=14;

/// The first row of Voice…, for Speech Dispatcher's own voice.
const DEFAULT_VOICE: &str = "Speech Dispatcher's own voice";
/// The most characters Try reads.
const SAMPLE: usize = 200;

/// The most characters of the text chosen kept with a highlight or a note.
const KEPT_TEXT: usize = 2000;

/// The longest text searched for on the web, in characters.
#[cfg(feature = "network")]
const LONGEST_SEARCH: usize = 500;

/// A match Find found: what was looked for, the page, and its start and end on the page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Match {
    needle: String,
    page: usize,
    start: usize,
    end: usize,
}

/// The byte offsets of the text chosen between `from` and `to`, either way round, without the
/// white space at its ends, so the same words chosen twice lie at the same place.
fn trimmed(text: &str, from: i32, to: i32) -> (usize, usize) {
    let chosen = between(text, from, to);
    let start = usize::try_from(from.min(to)).unwrap_or(0);
    let lead = chosen.len() - chosen.trim_start().len();
    let tail = chosen.len() - chosen.trim_end().len();
    (
        start + lead,
        (start + chosen.len() - tail).max(start + lead),
    )
}

/// The page's text between two byte offsets, either way round; empty when they are not on
/// character boundaries of it.
fn between(text: &str, from: i32, to: i32) -> &str {
    let (Ok(a), Ok(b)) = (usize::try_from(from.min(to)), usize::try_from(from.max(to))) else {
        return "";
    };
    text.get(a..b.min(text.len())).unwrap_or("")
}

/// Where `needle` next shows in `text`, case aside, from byte `from` going forward or before
/// it going back: its start and end in `text`. Letters are compared as lower case, one by one,
/// so the offsets stay those of `text`.
pub(super) fn find_folded(
    text: &str,
    needle: &str,
    from: usize,
    forward: bool,
) -> Option<(usize, usize)> {
    let fold = |c: char| c.to_lowercase().next().unwrap_or(c);
    let wanted: Vec<char> = needle.chars().map(fold).collect();
    if wanted.is_empty() {
        return None;
    }
    let mut from = from.min(text.len());
    while !text.is_char_boundary(from) {
        from += 1;
    }
    let matches_at = |at: usize| {
        let mut chars = text[at..].chars();
        wanted
            .iter()
            .all(|&w| chars.next().is_some_and(|c| fold(c) == w))
    };
    let found = if forward {
        text[from..]
            .char_indices()
            .map(|(at, _)| from + at)
            .find(|&at| matches_at(at))
    } else {
        text[..from]
            .char_indices()
            .rev()
            .map(|(at, _)| at)
            .find(|&at| matches_at(at))
    };
    found.map(|at| {
        let end = text[at..]
            .char_indices()
            .nth(wanted.len())
            .map_or(text.len(), |(len, _)| at + len);
        (at, end)
    })
}

impl Library {
    /// The reader's menu acted on the text chosen on the page shown.
    pub(super) fn text_action(&mut self, ui: &Main, action: i32, from: i32, to: i32) {
        let books = ui.global::<Books>();
        let shown = books.get_text();
        let chosen = between(&shown, from, to).trim().to_owned();
        match action {
            QUOTE if !chosen.is_empty() => {
                let quote = self.quote(&chosen);
                super::super::copy_text(ui, &quote, "Copied the quote.");
            }
            SEARCH_BOOK if !chosen.is_empty() => {
                books.set_find_text(chosen.into());
                self.books.last_match = None;
                if books.get_finding() {
                    self.find_in_book(ui, true, from.max(to), from.max(to));
                } else {
                    // The bar opens first and looks once it has the keys, so the match it
                    // chooses stays chosen.
                    books.set_find_on_open(true);
                    books.set_finding(true);
                }
            }
            #[cfg(feature = "network")]
            SEARCH_WEB | TRANSLATE_WEB | LOOK_UP if !chosen.is_empty() && !thumbnails::held() => {
                let query: String = chosen.chars().take(LONGEST_SEARCH).collect();
                let language = crate::platform::user_language();
                let opened = match action {
                    SEARCH_WEB => crate::platform::desktop::search_web(&query),
                    TRANSLATE_WEB => crate::platform::desktop::translate_web(&query, &language),
                    _ => crate::platform::desktop::look_up_web(&query, &language),
                };
                if let Err(error) = opened {
                    ui.set_browser_status(error.into());
                }
            }
            // The text chosen, or the whole page when nothing is.
            #[cfg(feature = "translate")]
            TRANSLATE => {
                let text = if chosen.is_empty() {
                    shown.trim().to_owned()
                } else {
                    chosen
                };
                let language = self
                    .books
                    .open
                    .as_ref()
                    .and_then(|open| open.book.language.clone());
                self.translate_from(ui, &text, language.as_deref());
            }
            READ_ALOUD => {
                // From the start of the text chosen to the page's end; the whole page when
                // nothing is chosen.
                let start = if from == to {
                    0
                } else {
                    usize::try_from(from.min(to)).unwrap_or(0)
                };
                let rest = shown.get(start..).unwrap_or(&shown).to_owned();
                self.read_aloud(ui, rest);
            }
            NOTE_FIELD => {
                let (start, end) = trimmed(&shown, from, to);
                let earlier = self
                    .kept_at(start, end)
                    .map(|kept| kept.note)
                    .unwrap_or_default();
                books.set_chosen_note(earlier.into());
            }
            NOTE if !chosen.is_empty() => {
                let note = books.get_chosen_note().trim().to_owned();
                let (start, end) = trimmed(&shown, from, to);
                if note.is_empty() {
                    ui.set_browser_status("Type a note to keep with the text.".into());
                } else if self.keep_chosen(ui, start, end, &chosen, 0, note) {
                    books.set_chosen_note("".into());
                }
            }
            colour if HIGHLIGHT.contains(&colour) && !chosen.is_empty() => {
                let colour = u8::try_from(colour - HIGHLIGHT.start() + 1).unwrap_or(1);
                let (start, end) = trimmed(&shown, from, to);
                self.keep_chosen(ui, start, end, &chosen, colour, String::new());
            }
            _ => {}
        }
    }

    /// The text kept at this place of the page shown, if any.
    fn kept_at(&mut self, start: usize, end: usize) -> Option<crate::books::Highlight> {
        let (path, page) = self.books.open.as_ref().map(|o| (o.path.clone(), o.page))?;
        self.books
            .shelf()
            .books
            .get(&path)?
            .highlights
            .iter()
            .find(|kept| kept.lies_at(page, start, end))
            .cloned()
    }

    /// Keeps the text chosen, between `start` and `end` of the page shown, with the book:
    /// highlighted in `colour` or with a note. The same text kept again takes the new colour, or
    /// the new note. Returns whether it was kept.
    fn keep_chosen(
        &mut self,
        ui: &Main,
        start: usize,
        end: usize,
        chosen: &str,
        colour: u8,
        note: String,
    ) -> bool {
        let Some((path, page)) = self.books.open.as_ref().map(|o| (o.path.clone(), o.page)) else {
            return false;
        };
        let kept = crate::books::Highlight {
            page,
            start,
            end,
            colour,
            text: crate::media::books::shortened(chosen, KEPT_TEXT),
            note,
        };
        let changed = self.books.change(|shelf| {
            let reading = shelf.books.entry(path).or_default();
            match reading
                .highlights
                .iter_mut()
                .find(|earlier| earlier.lies_at(page, start, end))
            {
                Some(earlier) if kept.note.is_empty() => earlier.colour = kept.colour,
                Some(earlier) => earlier.note = kept.note,
                None => reading.highlights.push(kept),
            }
        });
        let kept = changed.is_ok();
        if let Err(error) = changed {
            ui.global::<Books>().set_problem(error.into());
        }
        self.show_marks(ui);
        kept
    }
    /// The text chosen as a quote: in quotation marks, then the book's author and title, when
    /// it can be read now, and the page.
    fn quote(&self, chosen: &str) -> String {
        let Some(open) = &self.books.open else {
            return chosen.to_owned();
        };
        let title = open
            .book
            .title
            .clone()
            .unwrap_or_else(|| files::label(&open.path));
        let mut source = open.book.authors.join(", ");
        if !source.is_empty() {
            source.push_str(", ");
        }
        format!("“{chosen}” — {source}{title}, page {}", open.page)
    }

    /// Reads the text aloud; a thread hears when it ends, and Stop ends it.
    fn read_aloud(&mut self, ui: &Main, text: String) {
        if thumbnails::held() || text.trim().is_empty() || self.books.speech.is_some() {
            return;
        }
        let books = ui.global::<Books>();
        let key = books.get_voice_key();
        let voice = key
            .split_once('/')
            .map(|(module, name)| crate::platform::speech::Voice {
                module: module.to_owned(),
                name: name.to_owned(),
                language: String::new(),
            });
        let language = self
            .books
            .open
            .as_ref()
            .and_then(|open| open.book.language.clone());
        let started = crate::platform::speech::Speech::start(
            &text,
            voice.as_ref(),
            books.get_rate(),
            language.as_deref(),
        );
        let speech = match started {
            Ok(speech) => Arc::new(speech),
            Err(error) => {
                ui.set_browser_status(error.into());
                return;
            }
        };
        let (news, heard) = (self.books.news.clone(), Arc::clone(&speech));
        let started = std::thread::Builder::new()
            .name("viewer-book-speech".into())
            .spawn(move || {
                let said = loop {
                    if let Some(said) = heard.ended() {
                        break said;
                    }
                    // StegoCode opening hides every window: reading aloud ends with them.
                    if thumbnails::held() {
                        heard.stop();
                    }
                    std::thread::sleep(std::time::Duration::from_millis(150));
                };
                let _ = news.send(News::Spoken(said));
            });
        if started.is_err() {
            speech.stop();
            return;
        }
        self.books.speech = Some(speech);
        ui.global::<Books>().set_speaking(true);
    }

    /// Voice…: the voices of the book's language, else of the system's, are listed on a
    /// thread of their own.
    pub(super) fn voices_wanted(&mut self, ui: &Main) {
        let language = self
            .books
            .open
            .as_ref()
            .and_then(|open| open.book.language.clone())
            .or_else(|| std::env::var("LANG").ok())
            .unwrap_or_default();
        let news = self.books.news.clone();
        let books = ui.global::<Books>();
        books.set_voices(ModelRc::new(VecModel::from(vec![DEFAULT_VOICE.into()])));
        if thumbnails::held() {
            books.set_voices_loading(false);
            ui.set_browser_status("Paused while StegoCode is open.".into());
            return;
        }
        books.set_voices_loading(true);
        let started = std::thread::Builder::new()
            .name("viewer-book-voices".into())
            .spawn(move || {
                let _ = news.send(News::Voices(crate::platform::speech::voices(&language)));
            });
        if started.is_err() {
            books.set_voices_loading(false);
        }
    }

    /// The voices listed, the one chosen marked: the first row is Speech Dispatcher's own.
    pub(super) fn show_voices(
        &mut self,
        ui: &Main,
        mut voices: Vec<crate::platform::speech::Voice>,
    ) {
        let books = ui.global::<Books>();
        books.set_voices_loading(false);
        let key = books.get_voice_key();
        // The voice kept, of another language, is listed too, so that it shows as chosen.
        if let Some((module, name)) = key.split_once('/')
            && !voices.iter().any(|v| v.module == module && v.name == name)
        {
            voices.insert(
                0,
                crate::platform::speech::Voice {
                    module: module.to_owned(),
                    name: name.to_owned(),
                    language: "kept".to_owned(),
                },
            );
        }
        let named = |module: &str| match module {
            "rhvoice" => "RHVoice".to_owned(),
            "espeak-ng" => "eSpeak NG".to_owned(),
            other => other.to_owned(),
        };
        let mut rows: Vec<slint::SharedString> = vec![DEFAULT_VOICE.into()];
        rows.extend(voices.iter().map(|voice| {
            format!(
                "{} · {} ({})",
                named(&voice.module),
                voice.name,
                voice.language
            )
            .into()
        }));
        let row = voices
            .iter()
            .position(|voice| format!("{}/{}", voice.module, voice.name) == key.as_str())
            .map_or(0, |at| at + 1);
        books.set_voices(ModelRc::new(VecModel::from(rows)));
        books.set_voice_row(i32::try_from(row).unwrap_or(0));
        self.books.voices = voices;
    }

    /// A voice chosen in Voice…, row 0 for Speech Dispatcher's own; kept in Settings.
    pub(super) fn voice_chosen(&mut self, ui: &Main, row: i32) {
        let books = ui.global::<Books>();
        let key = usize::try_from(row)
            .ok()
            .and_then(|row| row.checked_sub(1))
            .and_then(|at| self.books.voices.get(at))
            .map(|voice| format!("{}/{}", voice.module, voice.name))
            .unwrap_or_default();
        books.set_voice_key(key.into());
        books.set_voice_row(row.max(0));
        ui.invoke_preferences_changed();
    }

    /// Try: the start of the page shown, or a line of Medley's own, in the voice chosen.
    pub(super) fn try_voice(&mut self, ui: &Main) {
        let shown = ui.global::<Books>().get_text();
        let sample = if shown.trim().is_empty() {
            "This is how this book will be read aloud.".to_owned()
        } else {
            crate::media::books::shortened(&shown, SAMPLE)
        };
        self.read_aloud(ui, sample);
    }

    /// Stops reading aloud, if it goes on.
    pub(super) fn stop_reading(&mut self) {
        if let Some(speech) = &self.books.speech {
            speech.stop();
        }
    }

    /// Lets go of Find's search and its matches, as another book opens or the reader closes.
    pub(super) fn forget_find(&mut self, ui: &Main) {
        self.books.finding_job.fetch_add(1, Ordering::Relaxed);
        self.books.last_match = None;
        self.books.choose_on = None;
        if ui.get_browser_status().starts_with("Looking for") {
            ui.set_browser_status("".into());
        }
    }

    /// Find: the text looked for, from the match last found on this page or else from the text
    /// chosen on it (byte offsets), forward or back; the page shown first, then the others on a
    /// thread, round the book once. The match is chosen on its page.
    pub(super) fn find_in_book(&mut self, ui: &Main, forward: bool, from: i32, to: i32) {
        let books = ui.global::<Books>();
        let needle = books.get_find_text().to_string();
        let Some(open) = &self.books.open else {
            return;
        };
        if needle.trim().is_empty() || !open.book.kind.is_text() {
            return;
        }
        let page = open.page;
        let here = match &self.books.last_match {
            Some(last) if last.needle == needle && last.page == page => {
                if forward {
                    last.end
                } else {
                    last.start
                }
            }
            _ => usize::try_from(if forward { from.max(to) } else { from.min(to) }).unwrap_or(0),
        };
        if let Some((start, end)) = find_folded(&books.get_text(), &needle, here, forward) {
            self.show_match(
                ui,
                Match {
                    needle,
                    page,
                    start,
                    end,
                },
            );
            return;
        }
        // The other pages are read as the reader shows them, on a thread of their own, which
        // stops once a search since asked for has started.
        let job = self.books.finding_job.fetch_add(1, Ordering::Relaxed) + 1;
        let current: Arc<AtomicU64> = Arc::clone(&self.books.finding_job);
        let (path, book, news) = (
            open.path.clone(),
            Arc::clone(&open.book),
            self.books.news.clone(),
        );
        ui.set_browser_status(format!("Looking for “{needle}”…").into());
        let _ = std::thread::Builder::new()
            .name("viewer-book-find".into())
            .spawn(move || {
                thumbnails::wait_while_held();
                let Ok(mut pages) = crate::media::books::TextPages::open(&path, &book) else {
                    return;
                };
                let parts = book.pages;
                let found = (1..=parts).find_map(|step| {
                    if current.load(Ordering::Relaxed) != job {
                        return None;
                    }
                    let other = if forward {
                        (page - 1 + step) % parts
                    } else {
                        (page - 1 + parts * 2 - step) % parts
                    };
                    let text = pages.text(other + 1).ok()?;
                    let at = if forward { 0 } else { text.len() };
                    let (start, end) = find_folded(&text, &needle, at, forward)?;
                    Some(Match {
                        needle: needle.clone(),
                        page: other + 1,
                        start,
                        end,
                    })
                });
                let _ = news.send(News::Found(job, needle, found));
            });
    }

    /// What the thread of Find found on the other pages; a search since asked for wins.
    pub(super) fn found_elsewhere(
        &mut self,
        ui: &Main,
        job: u64,
        needle: &str,
        found: Option<Match>,
    ) {
        if job != self.books.finding_job.load(Ordering::Relaxed) {
            return;
        }
        match found {
            Some(found) => self.show_match(ui, found),
            None => ui.set_browser_status(format!("“{needle}” is not in the book.").into()),
        }
    }

    /// A match found: chosen on its page.
    fn show_match(&mut self, ui: &Main, found: Match) {
        ui.set_browser_status("".into());
        let (page, start, end) = (found.page, found.start, found.end);
        self.books.last_match = Some(found);
        self.choose_on_page(ui, page, start, end);
    }

    /// Chooses text on page `page`: now when it shows, else once it is drawn.
    pub(super) fn choose_on_page(&mut self, ui: &Main, page: usize, start: usize, end: usize) {
        if self
            .books
            .open
            .as_ref()
            .is_some_and(|open| open.page == page)
        {
            self.choose(ui, start, end);
        } else {
            self.books.choose_on = Some((page, (start, end)));
            self.go_to(ui, page);
        }
    }

    /// Chooses text on the page shown.
    pub(super) fn choose(&mut self, ui: &Main, start: usize, end: usize) {
        let books = ui.global::<Books>();
        let offset = |at: usize| i32::try_from(at).unwrap_or(i32::MAX);
        books.set_choose_from(offset(start));
        books.set_choose_to(offset(end));
        books.set_chosen(books.get_chosen().wrapping_add(1));
    }

    /// The book's contents, a line for each chapter with the page it starts on, as the book
    /// names them.
    pub(super) fn show_contents(&self, ui: &Main) {
        let rows: Vec<ContentsRow> = self
            .books
            .open
            .iter()
            .flat_map(|open| open.book.contents.iter())
            .map(|(title, page)| ContentsRow {
                title: title.into(),
                page: i32::try_from(*page).unwrap_or(i32::MAX),
            })
            .collect();
        ui.global::<Books>()
            .set_contents(ModelRc::new(VecModel::from(rows)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_found_case_aside_forward_and_back() {
        let text = "Ёлка и ЁЛКА, then ёлка.";
        let first = find_folded(text, "ёлка", 0, true).unwrap();
        assert_eq!(&text[first.0..first.1], "Ёлка");
        let second = find_folded(text, "ёлка", first.1, true).unwrap();
        assert_eq!(&text[second.0..second.1], "ЁЛКА");
        let back = find_folded(text, "ЁЛКА", second.0, false).unwrap();
        assert_eq!(back, first, "back from the second finds the first");
        assert!(find_folded(text, "нет", 0, true).is_none());
        assert!(find_folded(text, "", 0, true).is_none());
        assert_eq!(
            find_folded(text, "ёлка", 1, true),
            Some(second),
            "off a boundary"
        );
        assert_eq!(between(text, 2, 0), "Ё", "either way round");
        assert_eq!(between(text, 1, 2), "", "not on a character boundary");
    }
}
