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
    Done(String),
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
        work: impl FnOnce(&AtomicBool, &dyn Fn(String)) -> Result<String, String> + Send + 'static,
    ) {
        let halt = Arc::new(AtomicBool::new(false));
        *self.stop.borrow_mut() = halt.clone();
        let (news, heard) = mpsc::channel();
        let started = std::thread::Builder::new()
            .name(name.into())
            .spawn(move || {
                let say = |line: String| {
                    let _ = news.send(News::Line(line));
                };
                let said =
                    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(&halt, &say)))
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
