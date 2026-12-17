//! Moving photos into another folder, on request and after a preview. A move never replaces a
//! file: a photo whose name is taken in the folder stays where it is.
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// What happens to one photo of a move.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// The photo moves to this path.
    Go(PathBuf),
    /// The photo is in the folder already.
    Here,
    /// A file of that name is in the folder, or an earlier photo of the move takes the name.
    Taken,
    /// The photo is not where the list says, as an album's missing photo.
    Missing,
}

/// The plan for moving these photos into `folder`, in their order.
pub fn plan(paths: &[PathBuf], folder: &Path) -> Vec<(PathBuf, Step)> {
    let pairs: Vec<(PathBuf, PathBuf)> = paths
        .iter()
        .map(|path| (path.clone(), folder.to_path_buf()))
        .collect();
    plan_each(&pairs)
}

/// The plan for moving each photo into its own folder, in their order; a folder that is not
/// there yet is made when the move starts.
pub fn plan_each(pairs: &[(PathBuf, PathBuf)]) -> Vec<(PathBuf, Step)> {
    let mut claimed = HashSet::new();
    pairs
        .iter()
        .map(|(path, folder)| {
            let folder = folder.as_path();
            let step = match path.file_name() {
                _ if path.symlink_metadata().is_err() => Step::Missing,
                _ if path.parent() == Some(folder) => Step::Here,
                Some(name) => {
                    let target = folder.join(name);
                    // A sidecar left over at the new place counts as taken too.
                    if target.symlink_metadata().is_ok()
                        || super::sidecar_taken(&target)
                        || !claimed.insert(target.clone())
                    {
                        Step::Taken
                    } else {
                        Step::Go(target)
                    }
                }
                None => Step::Taken,
            };
            (path.clone(), step)
        })
        .collect()
}

/// Makes `folder` and its missing parents below `base`, one step at a time, refusing a step
/// that is a link or not a folder, so nothing lands outside `base` through a link someone
/// put there.
fn make_below(base: &Path, folder: &Path) -> Result<(), String> {
    let Ok(rest) = folder.strip_prefix(base) else {
        return Err("the folder is outside the chosen one".into());
    };
    let mut at = base.to_path_buf();
    for part in rest.components() {
        at.push(part);
        match std::fs::symlink_metadata(&at) {
            Ok(info) if info.file_type().is_symlink() => {
                return Err("a link stands where a folder should be".into());
            }
            Ok(info) if !info.is_dir() => {
                return Err("a file stands where a folder should be".into());
            }
            Ok(_) => {}
            Err(_) => std::fs::create_dir(&at).map_err(|e| e.to_string())?,
        }
    }
    Ok(())
}

/// One line per photo for the preview of an arrangement under `base`: where each photo goes.
pub fn describe_into(plan: &[(PathBuf, Step)], base: &Path) -> Vec<String> {
    plan.iter()
        .zip(describe(plan))
        .map(|((from, step), line)| match step {
            Step::Go(to) => {
                let place = to
                    .parent()
                    .and_then(|folder| folder.strip_prefix(base).ok())
                    .map_or_else(String::new, |folder| folder.to_string_lossy().into_owned());
                format!("{}  →  {place}", super::label(from))
            }
            _ => line,
        })
        .collect()
}

/// One line per photo for the preview.
pub fn describe(plan: &[(PathBuf, Step)]) -> Vec<String> {
    plan.iter()
        .map(|(from, step)| {
            let name = super::label(from);
            match step {
                // Every photo goes into the same folder, which the preview names above the lines.
                Step::Go(_) => match from.parent() {
                    Some(folder) => format!("{name}  ·  from {}", folder.to_string_lossy()),
                    None => name,
                },
                Step::Here => format!("{name} is in that folder already and stays."),
                Step::Taken => format!("{name} stays: that name is taken in the folder."),
                Step::Missing => format!("{name} is not where the list says and stays missing."),
            }
        })
        .collect()
}

/// Moves the photos the plan sends, as `apply_under` without a folder: a missing folder fails.
#[cfg(test)]
fn apply(
    plan: &[(PathBuf, Step)],
    progress: &mut dyn FnMut(usize, usize, &Path) -> bool,
) -> Result<super::batch::Renames, (super::batch::Renames, String)> {
    apply_under(plan, None, progress)
}

/// Moves the photos the plan sends and returns the pairs moved; `progress` hears of each photo
/// before it moves, with its number and the number of photos that move, and stops the move by
/// returning false. A failure stops the move and says which photos moved before it; a name taken
/// meanwhile is refused, never replaced. A target's missing folders are made only when they lie
/// below `base`, which must be there, as an arrangement's are; without `base` a missing folder
/// fails the move, so a drive taken out after the preview is never made again on the local disk.
pub fn apply_under(
    plan: &[(PathBuf, Step)],
    base: Option<&Path>,
    progress: &mut dyn FnMut(usize, usize, &Path) -> bool,
) -> Result<super::batch::Renames, (super::batch::Renames, String)> {
    let going = plan
        .iter()
        .filter(|(_, s)| matches!(s, Step::Go(_)))
        .count();
    let mut done = Vec::new();
    for (from, step) in plan {
        if let Step::Go(to) = step {
            if !progress(done.len() + 1, going, from) {
                return Err((done, "The move was stopped.".into()));
            }
            // Each step below the chosen folder is checked, made when missing, never a link.
            if let (Some(base), Some(folder)) = (base, to.parent()) {
                let made = if base.is_dir() && folder.starts_with(base) {
                    make_below(base, folder)
                } else {
                    Err("the chosen folder is no longer there".into())
                };
                if let Err(error) = made {
                    return Err((done, format!("{}: {error}", super::label(folder))));
                }
            }
            match super::rename_to(from, to) {
                Ok(()) => done.push((from.clone(), to.clone())),
                Err(error) => return Err((done, error)),
            }
            // Its sidecar goes right after it, so a stop leaves none behind.
            let sidecar = super::sidecar(from);
            if sidecar.symlink_metadata().is_ok_and(|info| info.is_file())
                && let Err(error) = super::rename_to(&sidecar, &super::sidecar(to))
            {
                return Err((
                    done,
                    format!(
                        "{} moved, but its sidecar stayed: {error}",
                        super::label(from)
                    ),
                ));
            }
        }
    }
    Ok(done)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn photos_go_into_folders_of_their_own_made_as_needed() -> Result<(), Box<dyn std::error::Error>>
    {
        let mut nonce = [0_u8; 8];
        getrandom::fill(&mut nonce)?;
        let base =
            std::env::temp_dir().join(format!("medley-arrange-{:x}", u64::from_le_bytes(nonce)));
        let result = (|| -> Result<(), Box<dyn std::error::Error>> {
            let from = base.join("from");
            std::fs::create_dir_all(&from)?;
            std::fs::write(from.join("a.jpg"), b"a")?;
            std::fs::write(from.join("a.jpg.xmp"), b"tags of a")?;
            std::fs::write(from.join("b.jpg"), b"b")?;
            let into = base.join("into");
            let pairs = [
                (from.join("a.jpg"), into.join("Trips").join("Sea")),
                (from.join("b.jpg"), into.join("Trips").join("Alps")),
            ];
            let planned = plan_each(&pairs);
            assert_eq!(
                describe_into(&planned, &into),
                [
                    format!("a.jpg  →  {}", Path::new("Trips").join("Sea").display()),
                    format!("b.jpg  →  {}", Path::new("Trips").join("Alps").display()),
                ]
            );
            assert!(
                apply(&planned, &mut |_, _, _| true).is_err(),
                "a plain move makes no folder"
            );
            let moved =
                apply_under(&planned, Some(&base), &mut |_, _, _| true).map_err(|(_, e)| e)?;
            assert_eq!(moved.len(), 2);
            assert_eq!(
                std::fs::read(into.join("Trips").join("Alps").join("b.jpg"))?,
                b"b"
            );
            assert_eq!(
                std::fs::read(into.join("Trips").join("Sea").join("a.jpg.xmp"))?,
                b"tags of a",
                "a sidecar moves with its photo"
            );
            Ok(())
        })();
        std::fs::remove_dir_all(&base)?;
        result
    }

    #[test]
    fn a_move_previews_each_photo_and_never_replaces() -> Result<(), Box<dyn std::error::Error>> {
        let mut nonce = [0_u8; 8];
        getrandom::fill(&mut nonce)?;
        let base =
            std::env::temp_dir().join(format!("medley-move-{:x}", u64::from_le_bytes(nonce)));
        let result = (|| -> Result<(), Box<dyn std::error::Error>> {
            let (from, other, to) = (base.join("from"), base.join("other"), base.join("to"));
            for folder in [&from, &other, &to] {
                std::fs::create_dir_all(folder)?;
            }
            std::fs::write(from.join("a.jpg"), b"a")?;
            std::fs::write(from.join("b.jpg"), b"b")?;
            std::fs::write(other.join("a.jpg"), b"second a")?;
            std::fs::write(to.join("b.jpg"), b"kept")?;
            std::fs::write(to.join("c.jpg"), b"c")?;
            let paths = [
                from.join("a.jpg"),
                other.join("a.jpg"),
                from.join("b.jpg"),
                to.join("c.jpg"),
                from.join("gone.jpg"),
            ];
            let planned = plan(&paths, &to);
            let steps: Vec<_> = planned.iter().map(|(_, s)| s.clone()).collect();
            assert_eq!(
                steps,
                [
                    Step::Go(to.join("a.jpg")),
                    Step::Taken,
                    Step::Taken,
                    Step::Here,
                    Step::Missing
                ]
            );
            assert_eq!(describe(&planned).len(), 5);
            let mut heard = Vec::new();
            let moved = apply(&planned, &mut |n, total, _| {
                heard.push((n, total));
                true
            })
            .map_err(|(_, e)| e)?;
            assert_eq!(heard, [(1, 1)], "a missing photo does not stop the move");
            assert_eq!(moved, vec![(from.join("a.jpg"), to.join("a.jpg"))]);
            assert_eq!(std::fs::read(to.join("a.jpg"))?, b"a");
            assert_eq!(std::fs::read(to.join("b.jpg"))?, b"kept");
            assert!(from.join("b.jpg").is_file() && !from.join("a.jpg").exists());
            // A name taken after the preview is refused.
            std::fs::write(from.join("d.jpg"), b"d")?;
            let late = plan(&[from.join("d.jpg")], &to);
            std::fs::write(to.join("d.jpg"), b"late")?;
            assert!(apply(&late, &mut |_, _, _| true).is_err());
            let stopped = apply(&plan(&[from.join("b.jpg")], &other), &mut |_, _, _| false);
            assert!(
                stopped.is_err() && from.join("b.jpg").is_file(),
                "a stop moves nothing more"
            );
            assert_eq!(std::fs::read(to.join("d.jpg"))?, b"late");
            Ok(())
        })();
        std::fs::remove_dir_all(&base)?;
        result
    }
}
