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
    let mut claimed = HashSet::new();
    paths
        .iter()
        .map(|path| {
            let step = match path.file_name() {
                _ if path.symlink_metadata().is_err() => Step::Missing,
                _ if path.parent() == Some(folder) => Step::Here,
                Some(name) => {
                    let target = folder.join(name);
                    if target.symlink_metadata().is_ok() || !claimed.insert(target.clone()) {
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

/// Moves the photos the plan sends and returns the pairs moved; `progress` hears of each photo
/// before it moves, with its number and the number of photos that move, and stops the move by
/// returning false. A failure stops the move and says which photos moved before it; a name taken
/// meanwhile is refused, never replaced.
pub fn apply(
    plan: &[(PathBuf, Step)],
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
            match super::rename_to(from, to) {
                Ok(()) => done.push((from.clone(), to.clone())),
                Err(error) => return Err((done, error)),
            }
        }
    }
    Ok(done)
}

#[cfg(test)]
mod tests {
    use super::*;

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
