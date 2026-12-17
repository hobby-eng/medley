//! Renames many photos by one name pattern. A plan is checked whole before any file changes:
//! no two photos may get the same name and no file outside the batch is ever replaced.
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// One photo of the batch: its path and the date it was taken, `YYYY-MM-DD HH:MM` or empty.
pub struct Photo<'a> {
    pub path: &'a Path,
    pub date: &'a str,
}

/// How the new names are made: `{name}`, `{n}`, `{date}`, `{year}`, `{month}`, `{day}`, `{time}`
/// and `{folder}` are replaced; the extension always stays.
pub struct Pattern<'a> {
    pub template: &'a str,
    /// The number of the first photo.
    pub start: u32,
    /// The least digits of `{n}`, padded with zeros.
    pub digits: usize,
}

/// The new name of each photo, in order; the same path when the name does not change.
pub fn plan(
    photos: &[Photo<'_>],
    pattern: &Pattern<'_>,
) -> Result<Vec<(PathBuf, PathBuf)>, String> {
    if pattern.template.trim().is_empty() {
        return Err("Enter a name pattern.".into());
    }
    let mut plan = Vec::with_capacity(photos.len());
    let mut taken = HashSet::new();
    let sources: HashSet<&Path> = photos.iter().map(|p| p.path).collect();
    for (offset, photo) in photos.iter().enumerate() {
        let number = u64::from(pattern.start) + offset as u64;
        let stem = expand(photo, pattern, number);
        let name = match photo.path.extension().and_then(|e| e.to_str()) {
            Some(extension) => format!("{stem}.{extension}"),
            None => stem,
        };
        check_name(&name)?;
        let target = photo.path.with_file_name(&name);
        if !taken.insert(target.clone()) {
            return Err(format!(
                "Two photos would be called {name}. Add {{n}} to the pattern."
            ));
        }
        if target.as_path() != photo.path
            && !sources.contains(target.as_path())
            && target.symlink_metadata().is_ok()
        {
            return Err(format!("{name} already exists in the folder."));
        }
        // A sidecar left over at the new name would give the photo another photo's tags.
        if target.as_path() != photo.path
            && !sources.contains(target.as_path())
            && super::sidecar_taken(&target)
        {
            return Err(format!("{name}.xmp already exists in the folder."));
        }
        plan.push((photo.path.to_path_buf(), target));
    }
    Ok(plan)
}

fn expand(photo: &Photo<'_>, pattern: &Pattern<'_>, number: u64) -> String {
    let stem = photo
        .path
        .file_stem()
        .map_or_else(String::new, |s| s.to_string_lossy().into_owned());
    let folder = photo
        .path
        .parent()
        .and_then(Path::file_name)
        .map_or_else(String::new, |s| s.to_string_lossy().into_owned());
    let part = |range: std::ops::Range<usize>| photo.date.get(range).unwrap_or("").to_owned();
    pattern
        .template
        .replace("{name}", &stem)
        .replace(
            "{n}",
            &format!("{number:0width$}", width = pattern.digits.min(9)),
        )
        .replace("{date}", &part(0..10))
        .replace("{year}", &part(0..4))
        .replace("{month}", &part(5..7))
        .replace("{day}", &part(8..10))
        .replace("{time}", &part(11..16).replace(':', "-"))
        .replace("{folder}", &folder)
        .trim()
        .to_owned()
}

fn check_name(name: &str) -> Result<(), String> {
    if name.starts_with('.') || name.contains(['/', '\\']) || name.chars().any(char::is_control) {
        return Err(format!(
            "{name} is not a file name; slashes and a leading dot are refused."
        ));
    }
    if name.len() > 255 {
        return Err("A new name is longer than 255 bytes.".into());
    }
    Ok(())
}

/// Pairs of old and new paths.
pub type Renames = Vec<(PathBuf, PathBuf)>;

/// Renames by the plan and returns the pairs done. Photos that take a name another photo of the
/// batch leaves first move to a temporary name, so swaps and shifts work. A failure stops the
/// batch and says which photos already changed. Temporary names are random, and every
/// step links before it unlinks, so a name another process takes meanwhile is refused, never
/// replaced (CORE-55).
pub fn apply(plan: &[(PathBuf, PathBuf)]) -> Result<Renames, (Renames, String)> {
    let moving: Vec<&(PathBuf, PathBuf)> = plan.iter().filter(|(from, to)| from != to).collect();
    let sources: HashSet<&Path> = moving.iter().map(|(from, _)| from.as_path()).collect();
    let mut nonce = [0_u8; 8];
    if getrandom::fill(&mut nonce).is_err() {
        return Err((Vec::new(), "No random name for the temporary files.".into()));
    }
    let tag = u64::from_le_bytes(nonce);
    let mut parked = Vec::new();
    let mut done = Vec::new();
    for (index, (from, to)) in moving.iter().enumerate() {
        let staged = if sources.contains(to.as_path()) {
            let temporary = from.with_file_name(format!(".medley-rename-{tag:016x}-{index}"));
            if let Err(error) = super::rename_to(from, &temporary) {
                return Err(unpark(parked, done, error));
            }
            parked.push((temporary, to.clone(), from.clone()));
            continue;
        } else {
            from.clone()
        };
        match super::rename_to(&staged, to) {
            Ok(()) => done.push((from.clone(), to.clone())),
            Err(error) => return Err(unpark(parked, done, error)),
        }
    }
    let mut waiting = parked.into_iter();
    while let Some((temporary, to, from)) = waiting.next() {
        if let Err(error) = super::rename_to(&temporary, &to) {
            let rest = std::iter::once((temporary, to, from))
                .chain(waiting)
                .collect();
            return Err(unpark(rest, done, error));
        }
        done.push((from, to));
    }
    Ok(done)
}

/// After a failure, moves each parked photo back to its old name. A photo whose old name is
/// taken meanwhile stays under its temporary name, which the message names and `done` records,
/// so the list follows it.
fn unpark(
    parked: Vec<(PathBuf, PathBuf, PathBuf)>,
    mut done: Renames,
    error: String,
) -> (Renames, String) {
    let mut stuck = Vec::new();
    for (temporary, _, from) in parked {
        if super::rename_to(&temporary, &from).is_err() {
            stuck.push(super::label(&temporary));
            done.push((from, temporary));
        }
    }
    if stuck.is_empty() {
        (done, error)
    } else {
        (
            done,
            format!(
                "{error} These photos keep temporary names: {}.",
                stuck.join(", ")
            ),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns_number_date_and_never_replace() -> Result<(), Box<dyn std::error::Error>> {
        let mut nonce = [0_u8; 8];
        getrandom::fill(&mut nonce)?;
        let base =
            std::env::temp_dir().join(format!("medley-batch-{:x}", u64::from_le_bytes(nonce)));
        std::fs::create_dir(&base)?;
        let result = (|| -> Result<(), Box<dyn std::error::Error>> {
            let a = base.join("a.jpg");
            let b = base.join("b.png");
            std::fs::write(&a, b"one")?;
            std::fs::write(&b, b"two")?;
            std::fs::write(base.join("keep.jpg"), b"other")?;
            let photos = [
                Photo {
                    path: &a,
                    date: "2026-04-10 10:30",
                },
                Photo { path: &b, date: "" },
            ];
            let pattern = Pattern {
                template: "trip-{date}-{n}",
                start: 7,
                digits: 3,
            };
            let planned = plan(&photos, &pattern)?;
            assert_eq!(planned[0].1, base.join("trip-2026-04-10-007.jpg"));
            assert_eq!(planned[1].1, base.join("trip--008.png"));
            let same = Pattern {
                template: "same",
                start: 1,
                digits: 1,
            };
            assert!(
                plan(&photos, &same).is_ok(),
                "different extensions keep the names apart"
            );
            let clash = [Photo { path: &a, date: "" }];
            assert!(
                plan(
                    &clash,
                    &Pattern {
                        template: "keep",
                        start: 1,
                        digits: 1
                    }
                )
                .is_err()
            );
            assert!(
                plan(
                    &clash,
                    &Pattern {
                        template: "../x",
                        start: 1,
                        digits: 1
                    }
                )
                .is_err()
            );
            // Swapping two names goes through a temporary name.
            let c = base.join("c.jpg");
            std::fs::write(&c, b"three")?;
            let swap = vec![(a.clone(), c.clone()), (c.clone(), a.clone())];
            assert_eq!(apply(&swap).map_err(|(_, e)| e)?.len(), 2);
            assert_eq!(std::fs::read(&a)?, b"three");
            assert_eq!(std::fs::read(&c)?, b"one");
            assert_eq!(std::fs::read(base.join("keep.jpg"))?, b"other");
            // Fault: a later rename fails, so the parked photos return to their names.
            let x = base.join("x.jpg");
            std::fs::write(&x, b"four")?;
            let failing = vec![
                (a.clone(), c.clone()),
                (c.clone(), a.clone()),
                (x.clone(), base.join("keep.jpg")),
            ];
            let (done, problem) = apply(&failing).err().ok_or("the clash must fail")?;
            assert!(
                done.is_empty() && !problem.contains("temporary"),
                "{problem}"
            );
            assert_eq!(std::fs::read(&a)?, b"three");
            assert_eq!(std::fs::read(&c)?, b"one");
            let left = std::fs::read_dir(&base)?.filter_map(Result::ok).any(|e| {
                e.file_name()
                    .to_string_lossy()
                    .starts_with(".medley-rename")
            });
            assert!(!left, "no temporary name stays");
            Ok(())
        })();
        std::fs::remove_dir_all(&base)?;
        result
    }
}
