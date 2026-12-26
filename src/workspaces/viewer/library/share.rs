//! The window's part of handing photos to the desktop: which system features show, the targets of
//! Send to, and the commands that send, copy or set the background.
use super::{AssociationRow, Command, ComparePhoto, CompareView, Library, Main, Request, System};
use crate::files;
use crate::platform::{self, Target};
use slint::{ComponentHandle, Image, Model, ModelRc, SharedString, VecModel};
use std::{
    cell::RefCell,
    path::PathBuf,
    rc::Rc,
    sync::{Arc, atomic::Ordering},
};

impl Library {
    /// Lists each photo format with its program, ticked as the format asks where Medley does not
    /// open it yet.
    pub(super) fn show_associations(
        &mut self,
        ui: &Main,
        rows: Vec<super::io::TypeRow>,
        earlier: bool,
        said: Option<String>,
    ) {
        ui.set_association_busy(false);
        self.association_types = rows.iter().map(|row| row.types.clone()).collect();
        let rows: Vec<AssociationRow> = rows
            .into_iter()
            .map(|row| AssociationRow {
                name: row.name.into(),
                program: row.program.into(),
                medley: row.medley,
                ticked: row.ticked,
            })
            .collect();
        ui.set_association_rows(ModelRc::new(VecModel::from(rows)));
        ui.set_association_earlier(earlier);
        if let Some(said) = said {
            ui.set_association_status(said.into());
        }
    }

    /// Keeps the scanners found and lists their names.
    pub(super) fn show_scanners(
        &mut self,
        ui: &Main,
        found: Result<Vec<platform::scanner::Scanner>, String>,
    ) {
        ui.set_scan_busy(false);
        match found {
            Ok(scanners) => {
                let names: Vec<SharedString> =
                    scanners.iter().map(|s| s.name.as_str().into()).collect();
                ui.set_scan_status(match names.len() {
                    0 => "No scanner was found. Is it switched on and connected? Look again \
                          once it is."
                        .into(),
                    _ => "".into(),
                });
                ui.set_scan_device(0);
                ui.set_scan_names(ModelRc::new(VecModel::from(names)));
                self.scanners = scanners;
            }
            Err(error) => ui.set_scan_status(error.into()),
        }
    }

    /// Takes what a scan left: the folder for the next pages, the count, a picture of each page
    /// for the strip, newest first, and what to say; the pages go into the album chosen. The
    /// folder shows the pages at Done.
    pub(super) fn scanned(&mut self, ui: &Main, scanned: super::io::scan::Scanned) {
        self.scanning = false;
        ui.set_scan_busy(false);
        ui.set_scan_running(false);
        if scanned.folder.is_some() {
            self.scan_folder = scanned.folder;
        }
        self.scan_pages += scanned.written.len();
        ui.set_scan_pages(i32::try_from(self.scan_pages).unwrap_or(i32::MAX));
        let mut strip: Vec<slint::Image> = scanned
            .thumbs
            .into_iter()
            .rev()
            .map(slint::Image::from_rgba8)
            .collect();
        strip.extend(ui.get_scan_thumbs().iter());
        ui.set_scan_thumbs(ModelRc::new(VecModel::from(strip)));
        let mut message = scanned.message;
        if let Some(album) = self.scan_album_of(ui)
            && !scanned.written.is_empty()
        {
            let added = self.add_files_to_album(ui, album, scanned.written, ("page", "pages"));
            message = format!("{message} {added}");
        }
        ui.set_scan_status(message.into());
    }

    /// The photo albums the scanner dialog offers for the pages, after "No album".
    /// The album chosen before stays chosen, found by its id, as albums may have come or gone.
    pub(super) fn offer_scan_albums(&mut self, ui: &Main) {
        let before = self.scan_chosen.clone();
        let mut albums = self.photo_albums();
        albums.sort_by_key(|(_, name)| name.to_lowercase());
        let (ids, mut names): (Vec<_>, Vec<SharedString>) = albums
            .into_iter()
            .map(|(id, name)| (id, name.into()))
            .unzip();
        names.insert(0, "No album".into());
        let chosen = before
            .and_then(|before| ids.iter().position(|id| *id == before))
            .map_or(0, |at| at + 1);
        self.scan_albums = ids;
        ui.set_scan_album_names(ModelRc::new(VecModel::from(names)));
        ui.set_scan_album(i32::try_from(chosen).unwrap_or(0));
    }

    /// The album the scanner dialog puts the pages into, if one is chosen.
    fn scan_album_of(&self, ui: &Main) -> Option<crate::albums::Id> {
        usize::try_from(ui.get_scan_album())
            .ok()
            .and_then(|chosen| chosen.checked_sub(1))
            .and_then(|at| self.scan_albums.get(at))
            .cloned()
    }

    /// Keeps the targets Send to found and lists their names.
    pub(super) fn show_targets(&mut self, ui: &Main, targets: Vec<Target>) {
        let names: Vec<SharedString> = targets
            .iter()
            .map(|target| target.name.as_str().into())
            .collect();
        let system = ui.global::<System>();
        system.set_targets(ModelRc::new(VecModel::from(names)));
        system.set_looking(false);
        self.targets = targets;
        crate::workspaces::viewer::commands::targets_changed(ui);
    }
}

/// Tells the menus which features this system offers and connects their commands.
pub(super) fn wire(ui: &Main, state: &Rc<RefCell<Library>>) {
    wire_views(ui, state);
    let features = platform::features();
    let system = ui.global::<System>();
    system.set_chooser(features.chooser);
    system.set_open_with(features.open_with);
    system.set_reveal(features.reveal);
    system.set_trash(features.trash);
    system.set_send(features.send);
    system.set_background(features.background);
    system.set_hex(features.hex);
    system.set_web(features.web);
    system.set_print(features.print);
    system.set_scanner(features.scanner);
    system.set_associations(features.associations);
    let (weak, library) = (ui.as_weak(), state.clone());
    system.on_targets_wanted(move || {
        if let Some(ui) = weak.upgrade() {
            ui.global::<System>().set_looking(true);
            library.borrow().send(&ui, Request::FindTargets);
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    system.on_hand_to(move |index| {
        let Some(ui) = weak.upgrade() else { return };
        let library = library.borrow();
        let target = usize::try_from(index)
            .ok()
            .and_then(|index| library.targets.get(index))
            .cloned();
        if let Some(target) = target {
            ui.set_browser_status(format!("Handing the photos to {}…", target.name).into());
            library.send(&ui, Request::Send(target, library.targets()));
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_associations_read(move || {
        let Some(ui) = weak.upgrade() else { return };
        // A change under way reads the types again when it ends.
        if ui.get_association_busy() {
            return;
        }
        ui.set_association_busy(true);
        library.borrow().send(&ui, Request::ReadAssociations);
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_associations_apply(move || {
        let Some(ui) = weak.upgrade() else { return };
        let library = library.borrow();
        let rows = ui.get_association_rows();
        let types: Vec<String> = library
            .association_types
            .iter()
            .enumerate()
            .filter(|(i, _)| {
                rows.row_data(*i)
                    .is_some_and(|row| row.ticked && !row.medley)
            })
            .flat_map(|(_, types)| types.iter().cloned())
            .collect();
        // With nothing ticked, Medley's entry is written again for this copy.
        if ui.get_association_busy() {
            return;
        }
        ui.set_association_busy(true);
        library.send(&ui, Request::SetAssociations(Some(types)));
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_associations_restore(move || {
        let Some(ui) = weak.upgrade() else { return };
        if ui.get_association_busy() {
            return;
        }
        ui.set_association_busy(true);
        library.borrow().send(&ui, Request::SetAssociations(None));
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_scan_opened(move || {
        if let Some(ui) = weak.upgrade() {
            library.borrow_mut().offer_scan_albums(&ui);
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_scan_find(move || {
        let Some(ui) = weak.upgrade() else { return };
        ui.set_scan_busy(true);
        ui.set_scan_status("Looking for scanners; this takes a few seconds…".into());
        library.borrow().send(&ui, Request::FindScanners);
    });
    let library = state.clone();
    ui.on_scan_stop(move || {
        library
            .borrow()
            .scan_stop
            .store(true, std::sync::atomic::Ordering::Relaxed);
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_scan_page(move || {
        let Some(ui) = weak.upgrade() else { return };
        let mut library = library.borrow_mut();
        // A key may press Scan again while a scan runs.
        if library.scanning {
            return;
        }
        let Some(scanner) = usize::try_from(ui.get_scan_device())
            .ok()
            .and_then(|i| library.scanners.get(i))
            .cloned()
        else {
            return;
        };
        let chosen = ui.get_scan_settings();
        let settings = super::io::scan::Settings {
            resolution: match chosen.resolution {
                0 => 150,
                2 => 600,
                _ => 300,
            },
            mode: match chosen.mode {
                1 => platform::scanner::Mode::Grey,
                2 => platform::scanner::Mode::Lineart,
                _ => platform::scanner::Mode::Colour,
            },
            jpeg: chosen.format == 0,
            feeder: chosen.feeder,
            both_sides: chosen.feeder && chosen.both,
            pattern: ui.get_scan_name().to_string(),
        };
        let request = Request::Scan(
            scanner.id.clone(),
            settings,
            library.scan_folder.clone(),
            Arc::default(),
        );
        let Request::Scan(_, _, _, stop) = &request else {
            return;
        };
        library.scan_stop = stop.clone();
        library.scanning = true;
        ui.set_scan_busy(true);
        ui.set_scan_running(true);
        library.send(&ui, request);
    });
    // Done shows the folder of the pages scanned, and the next import starts afresh.
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_scan_done(move || {
        let Some(ui) = weak.upgrade() else { return };
        let mut library = library.borrow_mut();
        let folder = library.scan_folder.take();
        let pages = std::mem::take(&mut library.scan_pages);
        library.scan_chosen = library.scan_album_of(&ui);
        ui.set_scan_pages(0);
        ui.set_scan_thumbs(ModelRc::default());
        ui.set_scan_status("".into());
        if pages > 0
            && let Some(folder) = folder
        {
            let g = library.next_scan();
            library.send(&ui, Request::Folder(g, folder));
        }
    });
    // Leaving Compare stops a comparison still reading its photos.
    let library = state.clone();
    ui.on_compare_left(move || {
        if let Ok(library) = library.try_borrow() {
            library.comparison.fetch_add(1, Ordering::Relaxed);
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    system.on_act(move |command| {
        let Some(ui) = weak.upgrade() else { return };
        // Split view changes the window's state, so it takes the library for writing.
        let across = match command {
            Command::SplitHorizontal => Some((1, false)),
            Command::SplitVertical => Some((2, false)),
            Command::CopyAcross => Some((0, false)),
            Command::MoveAcross => Some((0, true)),
            _ => None,
        };
        if let Some((mode, moving)) = across {
            let mut library = library.borrow_mut();
            match mode {
                0 => library.across_from_main(&ui, moving),
                _ => library.split(&ui, mode),
            }
            return;
        }
        let library = library.borrow();
        #[cfg(feature = "books")]
        if command == Command::CompressPdf {
            library.show_shrink(&ui);
            return;
        }
        #[cfg(feature = "books")]
        if command == Command::PdfPages {
            library.show_pdf_pages(&ui);
            return;
        }
        if command == Command::BatchTurnVideos {
            library.show_turn_videos(&ui);
            return;
        }
        if command == Command::PhotosPdf {
            library.show_photos_pdf(&ui);
            return;
        }
        if command == Command::HideInStegocode {
            #[cfg(feature = "stegocode")]
            {
                crate::workspaces::stegocode::carry(library.targets());
                ui.invoke_open_stegocode();
                // Unsaved edits ask first: a later plain open carries nothing.
                crate::workspaces::stegocode::carry(Vec::new());
            }
            return;
        }
        // In the editor its photo is meant, whichever others are marked in the list.
        let targets = match &library.selected {
            Some(photo) if ui.get_workspace() == 1 => vec![photo.clone()],
            _ => library.targets(),
        };
        let request = match command {
            // Ctrl+C on the photo shown, with its edits, copies its picture; on anything else, the
            // files.
            Command::CopyImage => {
                let shown = library.selected.as_deref().filter(|it| files::is_photo(it));
                if shown.is_some_and(|shown| targets == [shown]) {
                    Request::CopyImage(library.selection_id())
                } else {
                    Request::CopyFiles(targets)
                }
            }
            Command::CopyFile => Request::CopyFiles(targets),
            Command::Print => Request::Print(library.selection_id()),
            Command::SplitScans => Request::SplitScans(library.selection_id()),
            Command::EditMetadata => match library.selected.clone() {
                Some(photo) => Request::ReadMeta(library.selection_id(), photo),
                None => return,
            },
            Command::SendFolder => Request::SendToFolder(library.targets()),
            Command::SetBackground => match library.selected.clone() {
                Some(photo) => Request::Background(photo),
                None => return,
            },
            Command::ReportBug => {
                let message = match platform::desktop::open_web(&crate::support::new_issue()) {
                    Ok(()) => {
                        "The browser opens the project's new-issue page with the version and \
                               the system filled in; nothing is sent until you submit it there."
                            .to_owned()
                    }
                    Err(error) => error,
                };
                ui.set_browser_status(message.into());
                return;
            }
            Command::Panorama => {
                let photos: Vec<_> = library.batch_paths();
                if !(2..=crate::media::panorama::MOST).contains(&photos.len()) {
                    ui.set_browser_status(
                        format!(
                            "Select 2 to {} photos for a panorama.",
                            crate::media::panorama::MOST
                        )
                        .into(),
                    );
                    return;
                }
                ui.set_browser_status(format!("Stitching {} photos…", photos.len()).into());
                Request::Panorama(photos)
            }
            Command::Compare => {
                let photos = library.photo_targets();
                if !(1..=COMPARED_AT_MOST).contains(&photos.len()) {
                    ui.set_browser_status("Select one to four photos to compare.".into());
                    return;
                }
                library.compared.borrow_mut().clear();
                library.align_anew(&ui, true);
                // A new comparison starts fitted, the room shared half and half.
                ui.set_compare_zoom(1.0);
                ui.set_compare_cx(0.5);
                ui.set_compare_cy(0.5);
                ui.set_compare_share(0.5);
                ui.set_compare_photos(ModelRc::default());
                ui.set_workspace(2);
                library.compare(&ui, photos);
                return;
            }
            Command::OpenHex => match library.selected.clone() {
                Some(photo) => Request::OpenHex(photo),
                None => {
                    ui.set_browser_status("Select a photo first.".into());
                    return;
                }
            },
            _ => return,
        };
        library.send(&ui, request);
    });
}

/// The most photos Compare shows at once.
const COMPARED_AT_MOST: usize = 4;

impl Library {
    /// Reads these photos for Compare, which goes on showing the ones it has meanwhile.
    fn compare(&self, ui: &Main, photos: Vec<PathBuf>) {
        let g = self.comparison.fetch_add(1, Ordering::Relaxed) + 1;
        self.comparing.borrow_mut().clone_from(&photos);
        let what = match photos.len() {
            1 => "the photo".to_owned(),
            n => format!("{n} photos"),
        };
        ui.set_compare_note(format!("Reading {what}…").into());
        let how = self.aligning.borrow().how.clone();
        self.send(
            ui,
            Request::Compare(g, photos, how, self.comparison.clone()),
        );
    }

    /// Reads the photos Compare has once more, to lay them another way.
    pub(super) fn compare_again(&self, ui: &Main) {
        let photos = self.comparing.borrow().clone();
        if ui.get_workspace() == 2 && !photos.is_empty() {
            self.compare(ui, photos);
        }
    }

    /// Adds photos to the ones Compare shows, up to four in all.
    pub(super) fn compare_more(&self, ui: &Main, more: Vec<PathBuf>) {
        if ui.get_workspace() != 2 || more.is_empty() {
            return;
        }
        let mut photos = self.comparing.borrow().clone();
        let before = photos.len();
        let mut why = "This photo is already here.";
        for path in more {
            if !files::is_photo(&path) {
                why = "Only photos can be compared.";
            } else if photos.len() == COMPARED_AT_MOST {
                why = "Compare shows up to four photos.";
            } else if !photos.contains(&path) {
                photos.push(path);
            }
        }
        if photos.len() == before {
            ui.set_compare_note(why.into());
        } else {
            self.align_anew(ui, false);
            self.compare(ui, photos);
        }
    }

    /// Takes one of the photos shown out of Compare.
    fn compare_without(&self, ui: &Main, shown: i32) {
        let gone = usize::try_from(shown)
            .ok()
            .and_then(|i| self.compared.borrow().get(i).cloned());
        let mut photos = self.comparing.borrow().clone();
        photos.retain(|path| Some(path) != gone.as_ref());
        if !photos.is_empty() {
            self.align_anew(ui, false);
            self.compare(ui, photos);
        }
    }

    /// Shows the photos of a comparison, or why they could not be read, while Compare is open.
    pub(super) fn show_comparison(
        &self,
        ui: &Main,
        result: Result<Box<super::io::compare::Compared>, String>,
    ) {
        if ui.get_workspace() != 2 {
            return;
        }
        match result {
            Ok(mut compared) => {
                self.compared
                    .borrow_mut()
                    .clone_from(&self.comparing.borrow());
                self.show_aligned(ui, std::mem::take(&mut compared.fits));
                ui.set_compare_note(compared.note.unwrap_or_default().into());
                show_compared(ui, *compared);
            }
            // The photos shown before stay, without the one that could not be read.
            Err(error) => {
                self.comparing
                    .borrow_mut()
                    .clone_from(&self.compared.borrow());
                ui.set_compare_note(error.into());
            }
        }
    }
}

/// Puts the compared photos in the window.
fn show_compared(ui: &Main, compared: super::io::compare::Compared) {
    let photos: Vec<ComparePhoto> = compared
        .photos
        .into_iter()
        .map(|photo| ComparePhoto {
            image: Image::from_rgba8(photo.pixels),
            name: photo.name.into(),
            info: photo.info.into(),
        })
        .collect();
    ui.set_compare_difference(Image::from_rgba8(compared.difference));
    let mut changed = changed_text(compared.changed);
    if compared.stretched {
        changed.push_str("; the second photo was stretched to the first one's shape");
    }
    ui.set_compare_changed(changed.into());
    let views = vec![
        CompareView {
            zoom: 1.0,
            cx: 0.5,
            cy: 0.5,
        };
        photos.len()
    ];
    ui.set_compare_views(ModelRc::new(VecModel::from(views)));
    ui.set_compare_photos(ModelRc::new(VecModel::from(photos)));
}

/// Compare's own views of each photo, and Save view.
fn wire_views(ui: &Main, state: &Rc<RefCell<Library>>) {
    // Compare's strip adds the photo clicked, its other button photos from anywhere, and a
    // photo's × takes it out.
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_compare_add(move |photo| {
        let Some(ui) = weak.upgrade() else { return };
        let library = library.borrow();
        let path = usize::try_from(photo)
            .ok()
            .and_then(|i| library.visible.get(i))
            .map(|item| library.items[*item].path().to_path_buf());
        library.compare_more(&ui, path.into_iter().collect());
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_compare_choose(move || {
        if let Some(ui) = weak.upgrade() {
            let library = library.borrow();
            let g = library.comparison.load(Ordering::Relaxed);
            library.send(&ui, Request::ChooseCompare(g));
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_compare_remove(move |shown| {
        if let Some(ui) = weak.upgrade() {
            library.borrow().compare_without(&ui, shown);
        }
    });
    // Every photo's own view becomes the shared one.
    let weak = ui.as_weak();
    ui.on_compare_views_reset(move || {
        if let Some(ui) = weak.upgrade() {
            let shared = CompareView {
                zoom: ui.get_compare_zoom(),
                cx: ui.get_compare_cx(),
                cy: ui.get_compare_cy(),
            };
            let views = vec![shared; ui.get_compare_photos().row_count()];
            ui.set_compare_views(ModelRc::new(VecModel::from(views)));
        }
    });
    let weak = ui.as_weak();
    ui.on_compare_views_zoom(move |factor| {
        if let Some(ui) = weak.upgrade() {
            let views = ui.get_compare_views();
            for i in 0..views.row_count() {
                if let Some(view) = views.row_data(i) {
                    let zoom = (view.zoom * factor).clamp(1.0, 64.0);
                    let fitted = zoom <= 1.0;
                    views.set_row_data(
                        i,
                        CompareView {
                            zoom,
                            cx: if fitted { 0.5 } else { view.cx },
                            cy: if fitted { 0.5 } else { view.cy },
                        },
                    );
                }
            }
        }
    });
    let (weak, library) = (ui.as_weak(), state.clone());
    ui.on_compare_save(move |width, height| {
        let Some(ui) = weak.upgrade() else { return };
        let library = library.borrow();
        let paths = library.compared.borrow().clone();
        // The slider and the difference show both photos at the shared view.
        let linked = ui.get_compare_linked() || ui.get_compare_mode() >= 2;
        let shared = (
            f64::from(ui.get_compare_zoom()),
            f64::from(ui.get_compare_cx()),
            f64::from(ui.get_compare_cy()),
        );
        let own = ui.get_compare_views();
        let views: Vec<_> = (0..paths.len())
            .map(|i| match own.row_data(i) {
                Some(view) if !linked => {
                    (f64::from(view.zoom), f64::from(view.cx), f64::from(view.cy))
                }
                _ => shared,
            })
            .collect();
        let (panes, layout) = crate::media::views::panes(
            ui.get_compare_mode(),
            (f64::from(width), f64::from(height)),
            f64::from(ui.get_compare_share()),
            f64::from(ui.get_compare_gap()),
            f64::from(ui.get_compare_split()),
            &views,
        );
        let paths = match layout {
            crate::media::views::Layout::Slider { .. } => paths.into_iter().take(2).collect(),
            _ => paths,
        };
        ui.set_browser_status("Drawing the view at its full size…".into());
        let fits = library.aligning.borrow().fits.clone();
        library.send(&ui, Request::SaveView(paths, fits, panes, layout));
    });
}

/// How much of the photo changed, as Compare's Difference says it.
fn changed_text(share: f64) -> String {
    let percent = share * 100.0;
    if share <= 0.0 {
        "No pixel differs noticeably".into()
    } else if percent < 0.1 {
        "Under 0.1 % of the pixels differ noticeably".into()
    } else {
        format!("{percent:.1} % of the pixels differ noticeably")
    }
}
