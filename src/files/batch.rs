//! Renames many photos by one name pattern. A plan is checked whole before any file changes:
//! no two photos may get the same name and no file outside the batch is ever replaced.
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// One photo of the batch: its path and the date it was taken, `YYYY-MM-DD HH:MM` or empty.
pub struct Photo<'a> {
    pub path: &'a Path,
    pub date: &'a str,
}

impl Photo<'_> {
    /// Its name without the ending.
    pub fn stem(&self) -> String {
        self.path
            .file_stem()
            .map_or_else(String::new, |s| s.to_string_lossy().into_owned())
    }
}

/// How the new names are made: `{name}`, `{n}`, `{date}`, `{year}`, `{month}`, `{day}`, `{time}`
/// and `{folder}` are replaced; the extension always stays. `{name}` is the old name after
/// `find` is replaced in it, and the name made is put in `letters` last.
#[derive(Default)]
pub struct Pattern<'a> {
    pub template: &'a str,
    /// The number of the first photo.
    pub start: u32,
    /// The least digits of `{n}`, padded with zeros.
    pub digits: usize,
    pub find: Find<'a>,
    pub letters: Letters,
}

/// What is looked for in the old name and what takes its place: plain text, or a regular
/// expression whose replacement may name its groups, `$1` or `${1}`; every match is replaced.
#[derive(Default)]
pub struct Find<'a> {
    pub text: &'a str,
    pub with: &'a str,
    pub regex: bool,
    pub case: bool,
}

/// The letters of the name made.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Letters {
    #[default]
    AsTheyAre,
    Small,
    Capital,
}

/// The rules Rename photos offers ready, by name: what is looked for, what takes its place, and
/// whether case counts.
pub const RULES: [(&str, &str, &str, bool); 8] = [
    (
        "Take away IMG_, DSC_, VID_, PXL_ at the start",
        r"^(IMG|DSC|DSCN|VID|PXL|MVIMG)[_-]",
        "",
        false,
    ),
    ("Take away the digits at the start", r"^\d+[ _-]*", "", true),
    ("Spaces to _", r" +", "_", true),
    (
        "Several spaces, _ or - in a row to one _",
        r"[ _-]{2,}",
        "_",
        true,
    ),
    ("Take away a copy's (1), (2)…", r"\s*\(\d+\)$", "", true),
    (
        "Take away copy at the end",
        r"[ _-]*(copy|копия)$",
        "",
        false,
    ),
    (
        "A date 20260315 to 2026-03-15",
        r"(\d{4})(\d{2})(\d{2})",
        "$1-$2-$3",
        true,
    ),
    (
        "Take away everything after the last _",
        r"_[^_]*$",
        "",
        true,
    ),
];

/// The finder made once for a batch: none when nothing is looked for.
enum Finder {
    None,
    Text(String, bool),
    Regex(regex::Regex),
}

impl Finder {
    fn new(find: &Find<'_>) -> Result<Self, String> {
        if find.text.is_empty() {
            return Ok(Self::None);
        }
        if !find.regex {
            return Ok(Self::Text(find.text.to_owned(), find.case));
        }
        regex::RegexBuilder::new(find.text)
            .case_insensitive(!find.case)
            .size_limit(1 << 20)
            .build()
            .map(Self::Regex)
            .map_err(|error| format!("The expression does not read: {error}"))
    }

    fn apply(&self, name: &str, with: &str) -> String {
        match self {
            Self::None => name.to_owned(),
            Self::Text(text, true) => name.replace(text.as_str(), with),
            Self::Text(text, false) => {
                // Any case: each place found by small letters, the name's own kept elsewhere.
                let (low, wanted) = (name.to_lowercase(), text.to_lowercase());
                if low.len() != name.len() {
                    return name.replace(text.as_str(), with);
                }
                let mut out = String::new();
                let mut at = 0;
                while let Some(found) = low[at..].find(&wanted) {
                    out.push_str(&name[at..at + found]);
                    out.push_str(with);
                    at += found + wanted.len().max(1);
                }
                out.push_str(&name[at..]);
                out
            }
            Self::Regex(expression) => expression.replace_all(name, with).into_owned(),
        }
    }
}

/// The new name of each photo, in order; the same path when the name does not change.
pub fn plan(
    photos: &[Photo<'_>],
    pattern: &Pattern<'_>,
) -> Result<Vec<(PathBuf, PathBuf)>, String> {
    if pattern.template.trim().is_empty() {
        return Err("Enter a name pattern.".into());
    }
    let finder = Finder::new(&pattern.find)?;
    let mut plan = Vec::with_capacity(photos.len());
    let mut taken = HashSet::new();
    let sources: HashSet<&Path> = photos.iter().map(|p| p.path).collect();
    for (offset, photo) in photos.iter().enumerate() {
        let number = u64::from(pattern.start) + offset as u64;
        let stem = expand(photo, pattern, number, &finder);
        if stem.is_empty() {
            return Err(
                "A new name would be empty: change the pattern or what is replaced.".into(),
            );
        }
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

fn expand(photo: &Photo<'_>, pattern: &Pattern<'_>, number: u64, finder: &Finder) -> String {
    let stem = finder.apply(&photo.stem(), pattern.find.with);
    filled(pattern.template, &stem, photo, number, pattern.digits, "-")
        .trim()
        .to_owned()
        .to_letters(pattern.letters)
}

/// `template` with `{name}` replaced by `name`, `{n}` by `number` in at least `digits` digits,
/// and `{date}`, `{year}`, `{month}`, `{day}`, `{time}` and `{folder}` by the photo's own;
/// `clock` stands between the hours and minutes. What takes a place is not looked through
/// again, and any other word in braces stays as it is.
pub fn filled(
    template: &str,
    name: &str,
    photo: &Photo<'_>,
    number: u64,
    digits: usize,
    clock: &str,
) -> String {
    let folder = photo
        .path
        .parent()
        .and_then(Path::file_name)
        .map_or_else(String::new, |s| s.to_string_lossy().into_owned());
    let part = |range: std::ops::Range<usize>| photo.date.get(range).unwrap_or("").to_owned();
    let word = |key: &str| {
        Some(match key {
            "name" => name.to_owned(),
            "n" => format!("{number:0width$}", width = digits.min(9)),
            "date" => part(0..10),
            "year" => part(0..4),
            "month" => part(5..7),
            "day" => part(8..10),
            "time" => part(11..16).replace(':', clock),
            "folder" => folder.clone(),
            _ => return None,
        })
    };
    let mut out = String::new();
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        rest = &rest[open..];
        let found = rest
            .find('}')
            .and_then(|close| Some((close, word(&rest[1..close])?)));
        match found {
            Some((close, said)) => {
                out.push_str(&said);
                rest = &rest[close + 1..];
            }
            None => {
                out.push('{');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

trait ToLetters {
    fn to_letters(self, letters: Letters) -> String;
}

impl ToLetters for String {
    fn to_letters(self, letters: Letters) -> String {
        match letters {
            Letters::AsTheyAre => self,
            Letters::Small => self.to_lowercase(),
            Letters::Capital => self.to_uppercase(),
        }
    }
}

/// Refuses what cannot be a file's name.
pub fn check_name(name: &str) -> Result<(), String> {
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
        let base = crate::files::scratch_folder("batch");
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
                ..Pattern::default()
            };
            let planned = plan(&photos, &pattern)?;
            assert_eq!(planned[0].1, base.join("trip-2026-04-10-007.jpg"));
            assert_eq!(planned[1].1, base.join("trip--008.png"));
            let same = Pattern {
                template: "same",
                start: 1,
                digits: 1,
                ..Pattern::default()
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
                        digits: 1,
                        ..Pattern::default()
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
                        digits: 1,
                        ..Pattern::default()
                    }
                )
                .is_err()
            );
            // Found and replaced in the old name, by text in any case or by an expression.
            let found = |find: Find<'_>, letters: Letters| {
                plan(
                    &[Photo { path: &a, date: "" }],
                    &Pattern {
                        template: "{name}",
                        start: 1,
                        digits: 1,
                        find,
                        letters,
                    },
                )
                .map(|planned| {
                    planned[0]
                        .1
                        .file_name()
                        .unwrap()
                        .to_string_lossy()
                        .into_owned()
                })
            };
            assert_eq!(
                found(
                    Find {
                        text: "A",
                        with: "x",
                        regex: false,
                        case: false
                    },
                    Letters::AsTheyAre
                )?,
                "x.jpg"
            );
            assert_eq!(
                found(
                    Find {
                        text: r"^(a)$",
                        with: "b-$1",
                        regex: true,
                        case: true
                    },
                    Letters::Capital
                )?,
                "B-A.jpg"
            );
            assert!(
                found(
                    Find {
                        text: "(",
                        with: "",
                        regex: true,
                        case: true
                    },
                    Letters::AsTheyAre
                )
                .is_err(),
                "an expression that does not read"
            );
            assert!(
                found(
                    Find {
                        text: "a",
                        with: "",
                        regex: false,
                        case: true
                    },
                    Letters::AsTheyAre
                )
                .is_err(),
                "an empty name"
            );
            for (_, find, with, case) in RULES {
                assert!(
                    Finder::new(&Find {
                        text: find,
                        with,
                        regex: true,
                        case
                    })
                    .is_ok(),
                    "{find}"
                );
            }
            let date = Finder::new(&Find {
                text: RULES[6].1,
                with: RULES[6].2,
                regex: true,
                case: true,
            })?;
            assert_eq!(date.apply("IMG_20260315_1", RULES[6].2), "IMG_2026-03-15_1");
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
