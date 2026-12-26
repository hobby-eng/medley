//! Every row of every menu answers a click of the mouse: the menu bar's menus, their submenus and
//! the last level, and a photo's menu. The chosen rows are only recorded here, so no command
//! runs; that each command does its work is checked by the tests of its own part.
use super::super::{MenuItem, MenuRows, Organizer};
use super::{Headless, Outcome, click, folder, global_rows, wait};
use slint::{ComponentHandle, Model, PhysicalSize, platform::PointerEventButton};
use std::{cell::RefCell, error::Error, rc::Rc};

/// The height of a row, of a rule above a row, and the padding of a menu, as
/// `ui/common/menus.slint` draws them.
const ROW: f32 = 28.0;
const RULE: f32 = 9.0;
const PAD: f32 = 6.0;
/// A submenu opens this far above the row that opens it, and this far left of the row's end.
const SUB_UP: f32 = 7.0;
const SUB_IN: f32 = 2.0;
const LEAF_IN: f32 = 8.0;
/// The width of a submenu and of the last level.
const SUB_WIDTH: f32 = 236.0;

/// The menu bar's menus: their number, the middle of their button, the left of the menu and its
/// width, as `ui/menubar.slint` places them in the window.
const BAR_Y: f32 = 78.0;
const MENU_TOP: f32 = 96.0;

/// A click outside closes the last open level of a menu; three close every level. Each lands
/// somewhere else, so that two are never one double click.
fn close_all(ui: &super::super::Main) {
    for y in [1400.0, 1300.0, 1200.0] {
        click(ui, 1300.0, y, PointerEventButton::Left);
    }
}

/// The top of each row of a menu whose first row starts at `top`.
fn tops(rows: &[MenuItem], top: f32) -> Vec<f32> {
    let mut y = top + PAD;
    rows.iter()
        .map(|row| {
            if row.rule {
                y += RULE;
            }
            let at = y;
            y += ROW;
            at
        })
        .collect()
}

/// A menu as it shows: where its rows start and how wide it is, and how to open it again.
struct Menu<'a> {
    open: &'a dyn Fn(),
    left: f32,
    top: f32,
    width: f32,
}

struct Clicks<'a> {
    ui: &'a super::super::Main,
    chosen: Rc<RefCell<Vec<MenuItem>>>,
    tried: usize,
}

impl Clicks<'_> {
    fn rows(&self, level: u8) -> Vec<MenuItem> {
        let menus = self.ui.global::<MenuRows>();
        global_rows(match level {
            0 => menus.get_top(),
            1 => menus.get_sub(),
            _ => menus.get_leaf(),
        })
    }

    /// Opens a menu and waits for rows that arrive later, as Send to's programs and drives.
    fn open(&self, menu: &Menu, level: u8) -> Result<Vec<MenuItem>, Box<dyn Error>> {
        (menu.open)();
        let looking = |rows: &[MenuItem]| rows.iter().any(|r| r.text.starts_with("Looking"));
        wait(self.ui, "the rows of a menu", |_| {
            !looking(&self.rows(level))
        })?;
        Ok(self.rows(level))
    }

    /// Clicks every row a menu can run now, opening each level again before each click.
    fn every_row(&mut self, menu: &Menu, path: &[&str]) -> Outcome {
        let level = u8::try_from(path.len() - 1)?;
        let rows = self.open(menu, level)?;
        // Only reading the rows left the menu open. Each click below starts with every menu
        // closed, so a level a chosen row left open would swallow the next click and fail.
        close_all(self.ui);
        if rows.is_empty() {
            return Err(format!("{path:?} opened no rows").into());
        }
        for (row, top) in rows.iter().zip(tops(&rows, menu.top)) {
            if !row.enabled {
                continue;
            }
            let (x, y) = (menu.left + 60.0, top + ROW / 2.0);
            if row.sub {
                let inset = if level == 0 { SUB_IN } else { LEAF_IN };
                let ui = self.ui;
                let open = || {
                    (menu.open)();
                    click(ui, x, y, PointerEventButton::Left);
                };
                let sub = Menu {
                    open: &open,
                    left: menu.left + menu.width - inset,
                    top: top - SUB_UP,
                    width: SUB_WIDTH,
                };
                let name = row.text.to_string();
                let deeper: Vec<&str> = path.iter().copied().chain([name.as_str()]).collect();
                self.every_row(&sub, &deeper)?;
            } else {
                assert_eq!(
                    self.open(menu, level)?,
                    rows,
                    "{path:?} shows the same rows again"
                );
                self.chosen.borrow_mut().clear();
                click(self.ui, x, y, PointerEventButton::Left);
                let chosen = self.chosen.borrow().clone();
                assert!(
                    chosen.len() == 1 && chosen[0].command == row.command && chosen[0].a == row.a,
                    "a click on {path:?} → {:?} chose {:?}",
                    row.text,
                    chosen
                        .iter()
                        .map(|r| r.text.to_string())
                        .collect::<Vec<_>>()
                );
                self.tried += 1;
            }
        }
        Ok(())
    }
}

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "the menus differ where the system features have no backend yet"
)]
fn every_menu_row_answers_a_click() -> Outcome {
    match slint::platform::set_platform(Box::new(Headless)) {
        Ok(()) | Err(slint::platform::SetPlatformError::AlreadySet) => {}
        Err(error) => return Err(error.into()),
    }
    let base = folder()?;
    let result = (|| -> Outcome {
        let (ui, _viewer) = super::wired(
            Some(&base.join(".medley-albums")),
            Some(PhysicalSize::new(1400, 1500)),
        )?;
        ui.invoke_browser_drop(base.to_string_lossy().as_ref().into());
        wait(&ui, "the listing", |ui| {
            ui.get_browser_rows().row_count() == 3
        })?;
        ui.invoke_browser_select(0);
        // Record the chosen rows instead of running them.
        let chosen = Rc::new(RefCell::new(Vec::new()));
        let record = chosen.clone();
        ui.global::<MenuRows>()
            .on_chosen(move |row| record.borrow_mut().push(row));
        let mut clicks = Clicks {
            ui: &ui,
            chosen,
            tried: 0,
        };
        // File, Edit, View, Browse, Image, Tools, Help: the middle of the button, the menu's
        // left and width.
        for (name, middle, left, width) in [
            ("File", 38.0, 16.0, 280.0),
            ("Edit", 86.0, 62.0, 260.0),
            ("View", 139.0, 114.0, 240.0),
            ("Library", 202.0, 167.0, 260.0),
            ("Image", 270.0, 237.0, 260.0),
            ("Tools", 332.0, 303.0, 260.0),
            ("Help", 389.0, 362.0, 240.0),
        ] {
            let open = || click(&ui, middle, BAR_Y, PointerEventButton::Left);
            let menu = Menu {
                open: &open,
                left,
                top: MENU_TOP,
                width,
            };
            clicks.every_row(&menu, &[name])?;
        }
        let bar = clicks.tried;
        // A photo's menu opens where the right click was, on the first photo below the view bar.
        let (x, y) = (300.0, 360.0);
        let open = || click(&ui, x, y, PointerEventButton::Right);
        let menu = Menu {
            open: &open,
            left: x,
            top: y,
            width: 280.0,
        };
        clicks.every_row(&menu, &["photo"])?;
        assert!(bar > 60, "the menu bar's rows were clicked: {bar}");
        assert!(
            clicks.tried - bar > 20,
            "a photo's rows were clicked: {}",
            clicks.tried - bar
        );
        Ok(())
    })();
    std::fs::remove_dir_all(&base)?;
    result
}

/// Every row of the menu bar and of a photo's menu, opened through the rows Rust builds, with the
/// rows above it: the menu's number, then the rows to open, then the row itself.
fn every_leaf(ui: &super::super::Main) -> Vec<(i32, Vec<MenuItem>, MenuItem)> {
    let menus = ui.global::<MenuRows>();
    let mut found = Vec::new();
    for number in [1, 2, 3, 4, 5, 6, 7, 8] {
        menus.invoke_open_menu(number);
        for top in global_rows(menus.get_top())
            .into_iter()
            .filter(|r| r.enabled)
        {
            if !top.sub {
                found.push((number, Vec::new(), top));
                continue;
            }
            menus.invoke_open_sub(top.clone());
            for sub in global_rows(menus.get_sub())
                .into_iter()
                .filter(|r| r.enabled)
            {
                if !sub.sub {
                    found.push((number, vec![top.clone()], sub));
                    continue;
                }
                menus.invoke_open_leaf(sub.clone());
                for leaf in global_rows(menus.get_leaf())
                    .into_iter()
                    .filter(|r| r.enabled)
                {
                    found.push((number, vec![top.clone(), sub.clone()], leaf));
                }
            }
        }
    }
    found
}

/// A window on the test folder with its first photo chosen and every thumbnail drawn.
fn ready_window(
    base: &std::path::Path,
) -> Result<(super::super::Main, slint::Timer), Box<dyn Error>> {
    let (ui, viewer) = super::wired(
        Some(&base.join(".medley-albums")),
        Some(PhysicalSize::new(1400, 1500)),
    )?;
    ui.invoke_browser_drop(base.to_string_lossy().as_ref().into());
    wait(&ui, "the listing", |ui| {
        ui.get_browser_rows().row_count() == 3
    })?;
    wait(&ui, "the thumbnails", |ui| {
        let rows = ui.get_browser_rows();
        (0..rows.row_count()).all(|i| rows.row_data(i).is_some_and(|r| r.thumb.size().width > 0))
    })?;
    ui.invoke_browser_select(0);
    settle(&ui);
    Ok((ui, viewer))
}

fn settle(ui: &super::super::Main) {
    for _ in 0..60 {
        slint::platform::update_timers_and_animations();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let _ = ui;
}

fn shot(ui: &super::super::Main) -> Result<Vec<u8>, Box<dyn Error>> {
    Ok(ui.window().take_snapshot()?.as_bytes().to_vec())
}

/// Runs each row in a window of its own and lists the rows after which the window looks the
/// same. It really runs them: Print, Send to and the other helpers Medley starts by their full
/// path. Run it alone with no display, session bus or programs on the PATH, and a home and a
/// temporary folder of its own, so that none of them can reach the desktop or your files:
/// `env -i PATH=/nonexistent HOME=… TMPDIR=… XDG_RUNTIME_DIR=… medley-test
/// every_row_changes_the_window --ignored`.
#[test]
#[ignore = "runs every command; start it by hand in an empty home"]
fn every_row_changes_the_window() -> Outcome {
    match slint::platform::set_platform(Box::new(Headless)) {
        Ok(()) | Err(slint::platform::SetPlatformError::AlreadySet) => {}
        Err(error) => return Err(error.into()),
    }
    let mut same = Vec::new();
    let first = folder()?;
    let (ui, viewer) = ready_window(&first)?;
    let leaves = every_leaf(&ui);
    drop((ui, viewer));
    std::fs::remove_dir_all(&first)?;
    let only = std::env::var("ONLY").ok();
    for (number, above, row) in leaves {
        let name = format!(
            "{number} {} {}",
            above
                .iter()
                .map(|r| format!("{} ›", r.text))
                .collect::<String>(),
            row.text
        );
        if only.as_ref().is_some_and(|o| !name.contains(o.as_str())) {
            continue;
        }
        let base = folder()?;
        let (ui, viewer) = ready_window(&base)?;
        let before = shot(&ui)?;
        let status = ui.get_browser_status();
        let menus = ui.global::<MenuRows>();
        menus.invoke_open_menu(number);
        for (level, open) in above.iter().enumerate() {
            if level == 0 {
                menus.invoke_open_sub(open.clone());
            } else {
                menus.invoke_open_leaf(open.clone());
            }
        }
        menus.invoke_chosen(row.clone());
        settle(&ui);
        let after = shot(&ui)?;
        let changed = before.iter().zip(&after).filter(|(a, b)| a != b).count() / 4;
        let now = ui.get_browser_status();
        eprintln!("ROW {name}: {changed} pixels; status {now:?}");
        if changed == 0 && now == status {
            same.push(name);
        }
        drop((ui, viewer));
        let _ = std::fs::remove_dir_all(&base);
    }
    assert!(same.is_empty(), "rows that change nothing: {same:#?}");
    Ok(())
}

/// Compare and Join images, clicked in their menus with one photo chosen as a click chooses it,
/// open: Compare with that photo and the next, Join images its dialog for every listed photo;
/// and a photo's menu shows only the rows of this moment.
#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "the menus differ where the system features have no backend yet"
)]
fn compare_and_join_open_from_their_menus() -> Outcome {
    match slint::platform::set_platform(Box::new(Headless)) {
        Ok(()) | Err(slint::platform::SetPlatformError::AlreadySet) => {}
        Err(error) => return Err(error.into()),
    }
    let base = folder()?;
    let result = (|| -> Outcome {
        let (ui, _viewer) = ready_window(&base)?;
        ui.invoke_browser_pick(0, false, false);
        settle(&ui);
        let row_of = |name: &str| -> Result<f32, Box<dyn Error>> {
            let rows = global_rows(ui.global::<MenuRows>().get_top());
            let at = rows
                .iter()
                .position(|row| row.text.as_str() == name && row.enabled)
                .ok_or_else(|| format!("no {name} row that runs"))?;
            Ok(tops(&rows, MENU_TOP)[at] + ROW / 2.0)
        };
        // View → Compare.
        click(&ui, 139.0, BAR_Y, PointerEventButton::Left);
        settle(&ui);
        let y = row_of("Compare")?;
        click(&ui, 114.0 + 60.0, y, PointerEventButton::Left);
        settle(&ui);
        assert_eq!(ui.get_workspace(), 2, "Compare opens");
        wait(&ui, "the compared photos", |ui| {
            ui.get_compare_photos().row_count() == 1
        })?;
        ui.invoke_leave_compare();
        settle(&ui);
        // Tools → Join images….
        let before = shot(&ui)?;
        click(&ui, 332.0, BAR_Y, PointerEventButton::Left);
        settle(&ui);
        let y = row_of("Join images…")?;
        click(&ui, 303.0 + 60.0, y, PointerEventButton::Left);
        settle(&ui);
        assert_ne!(shot(&ui)?, before, "Join images shows its dialog");
        close_all(&ui);
        settle(&ui);
        // A photo's menu leaves out rows of another moment: split view's, an album's.
        click(&ui, 300.0, 360.0, PointerEventButton::Right);
        settle(&ui);
        let rows: Vec<String> = global_rows(ui.global::<MenuRows>().get_top())
            .iter()
            .map(|row| row.text.to_string())
            .collect();
        for absent in [
            "Copy to other side",
            "Move to other side",
            "Remove from album",
        ] {
            assert!(
                !rows.iter().any(|row| row == absent),
                "{absent} shows: {rows:?}"
            );
        }
        assert!(rows.iter().any(|row| row == "Compare"));
        Ok(())
    })();
    std::fs::remove_dir_all(&base)?;
    result
}

/// Ctrl+C and its row name what they copy: the picture of one photo, the files of several, in the
/// editor always its own photo; and nothing where the list with them does not show.
#[test]
fn copying_names_what_it_copies() -> Outcome {
    match slint::platform::set_platform(Box::new(Headless)) {
        Ok(()) | Err(slint::platform::SetPlatformError::AlreadySet) => {}
        Err(error) => return Err(error.into()),
    }
    let base = crate::files::scratch_folder("copying");
    for name in ["a.png", "b.png"] {
        image::RgbImage::from_pixel(8, 8, image::Rgb([200, 80, 40])).save(base.join(name))?;
    }
    let result = (|| -> Outcome {
        let (ui, _viewer) = super::wired(None, Some(PhysicalSize::new(1400, 900)))?;
        ui.invoke_browser_drop(base.to_string_lossy().as_ref().into());
        wait(&ui, "the listing", |ui| {
            ui.get_browser_rows().row_count() == 2
        })?;
        let copies = |ui: &super::super::Main| -> Vec<(String, bool)> {
            let menus = ui.global::<MenuRows>();
            menus.invoke_open_menu(2);
            global_rows(menus.get_top())
                .iter()
                .filter(|row| {
                    ["Copy image", "Copy file", "Copy files"].contains(&row.text.as_str())
                })
                .map(|row| (row.text.to_string(), row.enabled))
                .collect()
        };
        let row = |text: &str| (text.to_owned(), true);
        ui.invoke_browser_select(0);
        wait(&ui, "the photo", |ui| ui.get_browser_selected() == 0)?;
        assert_eq!(copies(&ui), [row("Copy image"), row("Copy file")]);
        ui.invoke_browser_pick(1, true, false);
        assert_eq!(ui.get_browser_marked(), 2);
        assert_eq!(copies(&ui), [row("Copy files")]);
        // The first is chosen again, and only the second is marked: that one is copied.
        ui.invoke_browser_pick(0, true, false);
        assert_eq!(ui.get_browser_marked(), 1);
        assert_eq!(copies(&ui), [row("Copy file")]);
        ui.set_workspace(1);
        assert_eq!(copies(&ui), [row("Copy image"), row("Copy file")]);
        ui.set_workspace(0);
        ui.global::<Organizer>().set_browse(1);
        assert!(copies(&ui).iter().all(|(_, enabled)| !enabled));
        Ok(())
    })();
    std::fs::remove_dir_all(&base)?;
    result
}
