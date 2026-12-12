//! Screens of the photo list: the filter bar, the Sort menu with its second order, and the
//! groups by year.
use super::{Command, Filters, Main, PhotoGroup, Screen};
use slint::{
    ComponentHandle, LogicalPosition, ModelRc, VecModel,
    platform::{PointerEventButton, WindowEvent},
};

/// A left click at a window position, with the popups it opens settled.
pub(super) fn click(ui: &Main, x: f32, y: f32) {
    let position = LogicalPosition::new(x, y);
    let button = PointerEventButton::Left;
    ui.window()
        .dispatch_event(WindowEvent::PointerPressed { position, button });
    ui.window()
        .dispatch_event(WindowEvent::PointerReleased { position, button });
    slint::platform::update_timers_and_animations();
}

/// The middle of the Sort button, from the window's width and the panels' widths in viewer.slint.
fn sort_button(ui: &Main) -> (f32, f32) {
    let width = ui
        .window()
        .size()
        .to_logical(ui.window().scale_factor())
        .width;
    let (details, group, sort) = if width < 1200.0 {
        (244.0, 128.0, 184.0)
    } else {
        (272.0, 148.0, 264.0)
    };
    // The window's title (64), the menu bar (32), the padding (16) and half the row (16).
    (width - details - 16.0 - group - 12.0 - sort / 2.0, 128.0)
}

pub(super) const SCREENS: &[Screen] = &[
    Screen {
        name: "filter-bar",
        setup: |ui| {
            let bar = ui.global::<Filters>();
            bar.set_visible(true);
            bar.set_format(1);
            bar.set_from("2026-04".into());
            bar.set_largest("4,5".into());
            bar.set_total(48);
            ui.set_query("holiday".into());
            ui.set_browser_descending(true);
            ui.set_browser_sort(1);
            ui.set_browser_then(2);
        },
    },
    Screen {
        name: "filter-bar-problem",
        setup: |ui| {
            let bar = ui.global::<Filters>();
            bar.set_visible(true);
            bar.set_from("May".into());
            bar.set_total(48);
            bar.set_problem("Dates read 2024, 2024-05 or 2024-05-31.".into());
        },
    },
    Screen {
        name: "menu-sort",
        setup: |ui| {
            let (x, y) = sort_button(ui);
            click(ui, x, y);
        },
    },
    Screen {
        name: "menu-sort-then",
        setup: |ui| {
            ui.set_browser_then(1);
            let (x, y) = sort_button(ui);
            click(ui, x, y);
            // The popup's top, then Then by below six orders, three more, two directions and
            // three rules (28 and 9 pixels each, 6 of padding).
            let top = y + 16.0 + 4.0;
            click(ui, x, top + 6.0 + 11.0 * 28.0 + 3.0 * 9.0 + 14.0);
        },
    },
    Screen {
        name: "grid-years",
        setup: |ui| {
            ui.invoke_run(Command::GroupYear);
            let group = |title: &str, first, count| PhotoGroup {
                title: title.into(),
                first,
                count,
            };
            ui.set_browser_groups(ModelRc::new(VecModel::from(vec![
                group("2025", 0, 4),
                group("2026", 4, 8),
            ])));
        },
    },
];
