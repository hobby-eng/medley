//! The work of a dialog done on a thread of its own: what it says shows in the dialog as it goes,
//! Stop asks it to end, and a panic in it ends the work, never the window.
use super::Main;
use slint::{ComponentHandle, Timer, TimerMode};
use std::{
    cell::RefCell,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Duration,
};

/// What the thread says.
enum News {
    Line(String),
    #[cfg_attr(
        not(feature = "books"),
        allow(dead_code, reason = "drafts open in the reader of books")
    )]
    Open(Draft),
    #[cfg_attr(
        not(feature = "medical"),
        allow(dead_code, reason = "only the window of scans shows more than lines")
    )]
    Show(Box<dyn FnOnce(&Main) + Send>),
    Done(String),
}

/// A file the work made and the person has not saved yet: where it is kept, the name and
/// folder Save as… offers, and the file Save would replace, if any.
#[cfg_attr(
    not(feature = "books"),
    allow(dead_code, reason = "drafts open in the reader of books")
)]
pub(super) struct Draft {
    pub path: std::path::PathBuf,
    pub suggested: std::path::PathBuf,
    pub original: Option<std::path::PathBuf>,
}

/// What the work tells the window while it goes: a line, and a draft to open.
pub(super) struct Report {
    news: mpsc::Sender<News>,
}

impl Report {
    pub(super) fn line(&self, line: String) {
        let _ = self.news.send(News::Line(line));
    }

    #[cfg_attr(
        not(feature = "books"),
        allow(dead_code, reason = "drafts open in the reader of books")
    )]
    pub(super) fn open(&self, draft: Draft) {
        let _ = self.news.send(News::Open(draft));
    }
}

impl Report {
    /// Shows in the window what the work found, by `show`.
    #[cfg_attr(
        not(feature = "medical"),
        allow(dead_code, reason = "only the window of scans shows more than lines")
    )]
    pub(super) fn show(&self, show: impl FnOnce(&Main) + Send + 'static) {
        let _ = self.news.send(News::Show(Box::new(show)));
    }
}

/// A report for tests, and what it gathered: its lines and the drafts it opened.
#[cfg(all(test, any(feature = "books", feature = "medical")))]
pub(super) fn gathered() -> (Report, impl Fn() -> Vec<std::path::PathBuf>) {
    let (news, heard) = mpsc::channel();
    let drafts = move || {
        heard
            .try_iter()
            .filter_map(|news| match news {
                News::Open(draft) => Some(draft.path),
                _ => None,
            })
            .collect()
    };
    (Report { news }, drafts)
}

/// One dialog's work: the flag that stops the work under way and the timer that hears it.
#[derive(Default)]
pub(super) struct Job {
    stop: RefCell<Arc<AtomicBool>>,
    timer: Rc<Timer>,
}

impl Job {
    /// Asks the work under way to end.
    pub(super) fn stop(&self) {
        self.stop.borrow().store(true, Ordering::Relaxed);
    }

    /// Runs `work` on a thread named `name`, which hears whether to stop and has `say` for its
    /// lines; `show` puts each line, and whether the work is still under way, in the dialog.
    pub(super) fn start(
        &self,
        ui: &Main,
        name: &str,
        show: fn(&Main, bool, &str),
        work: impl FnOnce(&AtomicBool, &Report) -> Result<String, String> + Send + 'static,
    ) {
        // What was under way ends: only the new work is heard from now on.
        self.stop();
        let halt = Arc::new(AtomicBool::new(false));
        *self.stop.borrow_mut() = halt.clone();
        let (news, heard) = mpsc::channel();
        let started = std::thread::Builder::new()
            .name(name.into())
            .spawn(move || {
                let report = Report { news: news.clone() };
                let said =
                    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(&halt, &report)))
                        .unwrap_or_else(|_| Err("This file broke the work.".into()));
                let _ = news.send(News::Done(said.unwrap_or_else(|e| e)));
            });
        if started.is_err() {
            show(ui, false, "The work could not start.");
            return;
        }
        show(ui, true, "Starting…");
        let weak = ui.as_weak();
        let ticking = Rc::downgrade(&self.timer);
        self.timer
            .start(TimerMode::Repeated, Duration::from_millis(200), move || {
                let Some(ui) = weak.upgrade() else { return };
                for news in heard.try_iter() {
                    match news {
                        News::Line(line) => show(&ui, true, &line),
                        News::Show(show) => show(&ui),
                        // The draft opens where it can be seen, with Save as… and Discard.
                        News::Open(draft) => ui.invoke_open_draft(
                            draft.path.to_string_lossy().as_ref().into(),
                            draft.suggested.to_string_lossy().as_ref().into(),
                            draft
                                .original
                                .as_ref()
                                .map(|o| o.to_string_lossy().into_owned())
                                .unwrap_or_default()
                                .into(),
                        ),
                        News::Done(line) => {
                            show(&ui, false, &line);
                            if let Some(timer) = ticking.upgrade() {
                                timer.stop();
                            }
                        }
                    }
                }
            });
    }
}
