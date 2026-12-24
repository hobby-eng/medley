//! The chosen video plays in its own thumbnail, without sound, once it has been chosen for a
//! moment: one video at a time, and none while several files are marked. Another choice, another
//! view or workspace, or StegoCode opening stops it, and the thumbnail shows its picture again.
use super::super::Organizer;
use super::{Main, Playback, Player, RUNNING};
use slint::{ComponentHandle, Timer, TimerMode};
use std::{cell::RefCell, path::PathBuf, rc::Rc, sync::atomic::Ordering, time::Duration};

/// How long a video stays chosen before it plays, so that moving through the list starts none.
const WAIT: Duration = Duration::from_millis(1000);

/// The largest frame played in a thumbnail, each way.
const LARGEST: u32 = 480;

/// Shows no video in a thumbnail.
fn hide(ui: &Main) {
    let playback = ui.global::<Playback>();
    playback.set_peek(-1);
    playback.set_peek_frame(slint::Image::default());
}

/// Whether the list shows thumbnails now, in a window that may read files.
fn may_play(ui: &Main) -> bool {
    ui.get_browser_view() != 3
        && ui.get_workspace() == 0
        // Full screen and a slideshow show the large photo, and an album list covers the photos.
        && !ui.get_full_photo()
        && !ui.get_slideshow()
        && ui.global::<Organizer>().get_browse() == 0
        && ui.window().is_visible()
        && !crate::platform::tools_held()
}

/// Connects the choice of a file to the thumbnail that plays; `chosen` gives the file chosen
/// alone, when that is a video.
pub(in super::super) fn wire(ui: &Main, chosen: impl Fn(&Main) -> Option<PathBuf> + 'static) {
    let player = Rc::new(RefCell::new(Player::silent(LARGEST)));
    // Waits for the choice to stay, then looks for frames.
    let timer = Rc::new(Timer::default());
    let chosen = Rc::new(chosen);
    {
        let (weak, player) = (ui.as_weak(), player.clone());
        ui.global::<Playback>().on_peek_turned(move |saved| {
            let Some(ui) = weak.upgrade() else { return };
            let mut player = player.borrow_mut();
            if player.path.is_none() {
                return;
            }
            if saved {
                // It starts again from the file as it is now.
                player.stop();
                hide(&ui);
            } else {
                let playback = ui.global::<Playback>();
                let more = player.follow_turn();
                playback.set_peek_frame(super::turning::turned_image(
                    &playback.get_peek_frame(),
                    more,
                ));
            }
        });
    }
    let weak = ui.as_weak();
    ui.global::<Playback>().on_chosen(move || {
        let Some(ui) = weak.upgrade() else { return };
        // Called while the library changes, so what is chosen is asked only once it waited.
        if let Ok(mut player) = player.try_borrow_mut()
            && player.path.is_some()
        {
            player.stop();
            hide(&ui);
        }
        let (weak, player, chosen) = (weak.clone(), player.clone(), chosen.clone());
        let looking = Rc::downgrade(&timer);
        timer.start(TimerMode::Repeated, WAIT, move || {
            let (Some(ui), Some(timer)) = (weak.upgrade(), looking.upgrade()) else {
                return;
            };
            let mut player = player.borrow_mut();
            let video = chosen(&ui).filter(|_| may_play(&ui));
            let goes_on = match (video, player.path.is_some()) {
                (Some(path), false) => {
                    let next = Player::new(path, &player);
                    *player = next;
                    player.start(0.0);
                    timer.set_interval(RUNNING);
                    true
                }
                (Some(path), true) => player.holds(&path) && show_frame(&ui, &mut player),
                (None, _) => false,
            };
            if !goes_on {
                player.stop();
                hide(&ui);
                timer.stop();
            }
        });
    });
}

/// Puts the newest frame into the chosen thumbnail; false once the video ended or could not
/// play, which its picture in the thumbnail needs no words for.
fn show_frame(ui: &Main, player: &mut Player) -> bool {
    if player.take_started().is_err() {
        return false;
    }
    let Some(running) = &player.running else {
        return player.coming.is_some();
    };
    let playback = ui.global::<Playback>();
    // A list sorted again moves the thumbnail.
    if playback.get_peek() >= 0 {
        playback.set_peek(ui.get_browser_selected());
    }
    let frame = running.shared.frame.lock().ok().and_then(|mut f| f.take());
    match frame {
        Some(frame) => {
            playback.set_peek_frame(slint::Image::from_rgba8(frame));
            playback.set_peek(ui.get_browser_selected());
            true
        }
        None => !running.shared.ended.load(Ordering::Relaxed),
    }
}
