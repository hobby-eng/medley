//! Files that change place: photos moved into another folder after a preview, the missing photos
//! of an album found again by name and size, and the album links and the list kept in step with
//! every rename and move Medley makes. The image worker chooses the folders, plans and moves, so
//! a long copy to another drive never holds the window.
use super::{
    Library, Main, Request,
    organize::{Plan, count},
};
use crate::albums;
use crate::files::{self, moves};
use std::{collections::HashSet, path::PathBuf};

impl Library {
    /// Asks the worker for the folder the chosen photos move into and for the plan.
    pub(super) fn choose_move_folder(&mut self, ui: &Main) {
        let paths = self.targets();
        if !paths.is_empty() {
            ui.set_browser_status("Choose the folder to move the photos into…".into());
            self.send(ui, Request::ChooseMoveFolder(paths));
        }
    }

    /// Asks the worker for the folder the albums are laid out in, and for the plan.
    pub(super) fn choose_arrange_folder(&mut self, ui: &Main) {
        let placed = self.organizing.arrangement();
        if placed.is_empty() {
            ui.set_browser_status("No album lists a photo, so there is nothing to arrange.".into());
            return;
        }
        ui.set_browser_status("Choose the folder to arrange the photos in…".into());
        self.send(ui, Request::ChooseArrangeFolder(placed));
    }

    /// Shows where each photo of an arrangement goes and waits for a confirmation.
    pub(super) fn plan_arrange(
        &mut self,
        ui: &Main,
        base: &std::path::Path,
        plan: Vec<(PathBuf, moves::Step)>,
    ) {
        let going = plan
            .iter()
            .filter(|(_, step)| matches!(step, moves::Step::Go(_)))
            .count();
        let title = format!(
            "Arrange {} in {}?",
            count(going, "photo", "photos"),
            files::label(base)
        );
        let text = "Each photo moves into a folder of its collection and album, or of its \
                    collection alone for a collection's own photos, made as needed. A photo in \
                    several albums goes with the first and the others follow it; a name taken \
                    there is never replaced.";
        let confirm = if going == 0 { "" } else { "Arrange photos" };
        let lines = moves::describe_into(&plan, base);
        let base = Some(base.to_path_buf());
        self.ask_plan(ui, Plan::Move(plan, base), &title, text, lines, confirm);
    }

    /// Shows where each photo goes and waits for a confirmation.
    pub(super) fn plan_move(
        &mut self,
        ui: &Main,
        folder: &std::path::Path,
        plan: Vec<(PathBuf, moves::Step)>,
    ) {
        let going = plan
            .iter()
            .filter(|(_, step)| matches!(step, moves::Step::Go(_)))
            .count();
        let title = format!(
            "Move {} to {}?",
            count(going, "photo", "photos"),
            files::label(folder)
        );
        let text = "The files move on the disk. Albums that list them follow them; a name taken in \
                    the folder is never replaced.";
        let confirm = if going == 0 { "" } else { "Move photos" };
        let lines = moves::describe(&plan);
        self.ask_plan(ui, Plan::Move(plan, None), &title, text, lines, confirm);
    }

    /// Hands a confirmed plan to the worker, which reports each photo as it moves and lets the
    /// albums follow them.
    pub(super) fn start_move(
        &mut self,
        ui: &Main,
        plan: Vec<(PathBuf, moves::Step)>,
        base: Option<PathBuf>,
    ) {
        ui.set_browser_status("Moving the photos…".into());
        let store = self.organizing.store().ok();
        self.send(ui, Request::Move(plan, store, base));
    }

    /// Takes the photos the worker moved, and says why the rest stayed when one could not move.
    pub(super) fn finish_move(
        &mut self,
        ui: &Main,
        done: &[(PathBuf, PathBuf)],
        problem: Option<String>,
        relink: Option<String>,
    ) {
        self.moved(ui, done);
        self.after_move(ui, done);
        let mut message = format!("Moved {}.", count(done.len(), "photo", "photos"));
        for part in [problem.map(|p| format!("Stopped: {p}")), relink]
            .into_iter()
            .flatten()
        {
            message.push(' ');
            message.push_str(&part);
        }
        ui.set_browser_status(message.into());
    }

    /// Updates the list after photos moved; the move thread has relinked the albums. Photos
    /// moved out of an open folder leave the list; in an album, every favorite or a list of
    /// chosen photos they stay, with their new paths.
    fn moved(&mut self, ui: &Main, done: &[(PathBuf, PathBuf)]) {
        let before = self.selected.clone();
        self.reload_albums(ui);
        if self.open_folder.is_some() {
            let gone: HashSet<&std::path::Path> =
                done.iter().map(|(from, _)| from.as_path()).collect();
            self.items.retain(|item| !gone.contains(item.path()));
            self.holding = (0..self.items.len())
                .filter(|i| self.items[*i].thumb.is_some())
                .collect();
            self.visible.clear();
            self.position.clear();
            if self
                .selected
                .as_deref()
                .is_some_and(|path| gone.contains(path))
            {
                self.selected = None;
            }
        } else {
            self.items.rename_all(done);
            self.follow_renames(done);
            if let Some((_, to)) = done
                .iter()
                .find(|(from, _)| self.selected.as_ref() == Some(from))
            {
                self.selected = Some(to.clone());
            }
        }
        self.refresh(ui);
        self.reinspect(ui, before.as_deref(), done);
    }

    /// Album links and favorites follow photos that Medley renamed or moved. Returns why they
    /// could not, for the caller's message, which the status line shows last.
    pub(super) fn relink_albums(
        &mut self,
        ui: &Main,
        done: &[(PathBuf, PathBuf)],
    ) -> Option<String> {
        if done.is_empty() {
            return None;
        }
        let problem = match self.organizing.store().and_then(|store| store.relink(done)) {
            Ok(_) | Err(albums::Error::NoFolder) => None,
            Err(error) => Some(format!("Albums could not follow: {error}")),
        };
        self.reload_albums(ui);
        problem
    }

    /// Asks the worker to look for the missing photos of the album, or the collection, shown in
    /// a folder.
    pub(super) fn choose_search_folder(&mut self, ui: &Main) {
        use super::organize::Holder;
        let holder = match self.organizing.holder() {
            Some(holder @ (Holder::Album(_) | Holder::Collection(_))) => holder,
            _ => return,
        };
        match self.holder_links(&holder) {
            Ok(links) => {
                ui.set_browser_status(
                    "Choose the folder to look for the missing photos in…".into(),
                );
                self.send(ui, Request::FindMissing(self.scan_id(), links));
            }
            Err(error) => ui.set_browser_status(error.to_string().into()),
        }
    }

    /// Points the album at the photos found again and lists the album anew.
    pub(super) fn found(&mut self, ui: &Main, found: &albums::Found) {
        let mut message = format!(
            "Found {} again.",
            count(found.moves.len(), "missing photo", "missing photos")
        );
        if found.ambiguous > 0 {
            message.push_str(&format!(
                " {} several files of the same name and size and stay missing.",
                count(found.ambiguous, "photo has", "photos have")
            ));
        }
        if found.unreadable > 0 {
            message.push_str(&format!(
                " {} could not be read.",
                count(found.unreadable, "folder", "folders")
            ));
        }
        if found.stopped {
            message.push_str(" The search stopped before it read every folder.");
        }
        if let Some(problem) = self.relink_albums(ui, &found.moves) {
            message.push(' ');
            message.push_str(&problem);
        }
        ui.set_browser_status(message.as_str().into());
        self.reopen(ui, Some(message));
    }
}
