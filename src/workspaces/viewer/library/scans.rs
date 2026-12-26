//! What a listed scan belongs to, its patient, study and series, as one more way to sort, group,
//! filter and search the list, and an album for each patient. Settings, Scans in the list shows
//! the orders in the menus.
use super::{
    Library, Main,
    catalogue::Item,
    order::{UNKNOWN, groupings, keys},
    organize::count,
};
use crate::albums::{self, Link};
use crate::files;
use crate::media::dicom::{
    self,
    disc::{Belongs, kind_name},
};
use sha2::{Digest, Sha256};
use std::cmp::Ordering;
use std::path::{Path, PathBuf};

/// The collection that holds the patients' albums.
const PATIENTS: &str = "Patients";
/// Its name where a collection of other files has that one.
const PATIENTS_TOO: &str = "Patients (scans)";
/// Parts of a key that orders groups, apart as no text of a file is.
const PART: char = '\u{1f}';
/// The key of the files that are no scans; it sorts after that of what is not known.
const NO_SCAN: &str = "\u{10ffff}\u{10ffff}";

/// A number of a series or a picture; one that is none comes last.
fn number(text: &str) -> f64 {
    text.parse()
        .ok()
        .filter(|number: &f64| number.is_finite())
        .unwrap_or(f64::MAX)
}

/// The number so that text order is its order.
fn padded(text: &str) -> String {
    text.parse::<u32>().map_or_else(
        |_| format!("{UNKNOWN}{text}"),
        |number| format!("{number:010}"),
    )
}

/// The body part as one reads it: `KNEE` as `Knee`.
fn part_name(part: &str) -> String {
    let mut letters = part.chars();
    letters.next().map_or_else(String::new, |first| {
        first
            .to_uppercase()
            .chain(letters.flat_map(char::to_lowercase))
            .collect()
    })
}

fn patient_name(scan: &Belongs) -> String {
    match (&*scan.patient, &*scan.patient_id) {
        ("", "") => "Patient not named".into(),
        ("", id) => format!("Patient {id}"),
        (name, _) => name.into(),
    }
}

/// The order of two files by a sort order of scans; files that are none come last in either
/// direction.
pub(super) fn compare(a: &Item, b: &Item, key: i32, descending: bool) -> Ordering {
    let (first, second) = match (&a.scan, &b.scan) {
        (Some(first), Some(second)) => (first, second),
        (first, second) => return second.is_some().cmp(&first.is_some()),
    };
    let patient = |scan: &Belongs| (scan.patient.to_lowercase(), scan.patient_id.clone());
    let order = match key {
        keys::PATIENT => patient(first).cmp(&patient(second)),
        keys::MODALITY => first.modality.cmp(&second.modality),
        keys::BODY_PART => first
            .body_part
            .to_lowercase()
            .cmp(&second.body_part.to_lowercase()),
        // The studies by date, their series by number and the pictures of each as they follow.
        _ => (&first.date, &first.study_uid)
            .cmp(&(&second.date, &second.study_uid))
            .then_with(|| number(&first.series_number).total_cmp(&number(&second.series_number)))
            .then_with(|| first.series_uid.cmp(&second.series_uid))
            .then_with(|| number(&first.number).total_cmp(&number(&second.number))),
    };
    if descending { order.reverse() } else { order }
}

/// Whether a grouping groups scans by what they belong to.
pub(super) fn grouping(grouping: i32) -> bool {
    (groupings::PATIENT..=groupings::BODY_PART).contains(&grouping)
}

/// The key of a file's group, which orders the groups.
pub(super) fn group(item: &Item, grouping: i32) -> String {
    let Some(scan) = &item.scan else {
        return NO_SCAN.into();
    };
    // A study without a date comes after those with one.
    let date = if scan.date.is_empty() {
        UNKNOWN
    } else {
        &scan.date
    };
    let key = match grouping {
        groupings::PATIENT => {
            let name = patient_name(scan).to_lowercase();
            format!("{name}{PART}{}", scan.patient_id)
        }
        groupings::STUDY => format!("{date}{PART}{}", scan.study_uid),
        groupings::SERIES => format!(
            "{date}{PART}{}{PART}{}{PART}{}",
            scan.study_uid,
            padded(&scan.series_number),
            scan.series_uid
        ),
        groupings::MODALITY => kind_name(&scan.modality).to_owned(),
        _ => scan.body_part.to_lowercase(),
    };
    if key.is_empty() { UNKNOWN.into() } else { key }
}

/// The title of a group, from its first file.
pub(super) fn title(first: &Item, key: &str, grouping: i32) -> String {
    let scan = match &first.scan {
        None => return "Not a DICOM scan".into(),
        Some(_) if key == UNKNOWN && grouping == groupings::MODALITY => {
            return "Scan type not named".into();
        }
        Some(_) if key == UNKNOWN => return "Body part not named".into(),
        Some(scan) => scan,
    };
    let patient = patient_name(scan);
    let several = |parts: &[&str]| super::discs::joined(parts, " · ");
    match grouping {
        groupings::PATIENT if scan.patient.is_empty() => patient,
        groupings::PATIENT => several(&[&patient, &scan.patient_id]),
        groupings::STUDY => {
            let study = if scan.study.is_empty() {
                kind_name(&scan.modality)
            } else {
                &scan.study
            };
            several(&[&scan.date, study, &patient])
        }
        groupings::SERIES => several(&[&super::discs::series_name(scan), &scan.date, &patient]),
        groupings::MODALITY => kind_name(&scan.modality).to_owned(),
        _ => part_name(&scan.body_part),
    }
}

/// Whether every one of the lowercase `words` stands in what the file belongs to.
pub(super) fn says(item: &Item, words: &str) -> bool {
    let Some(scan) = &item.scan else {
        return false;
    };
    let text = [
        &scan.patient,
        &scan.patient_id,
        &scan.study,
        &scan.series,
        &scan.modality,
        kind_name(&scan.modality),
        &scan.body_part,
        &scan.date,
    ]
    .join("\n")
    .to_lowercase();
    words.split_whitespace().all(|word| text.contains(word))
}

/// Whether the file's name says it is a scan.
fn has_scan_name(path: &Path) -> bool {
    path.extension().is_some_and(|extension| {
        dicom::EXTENSIONS
            .iter()
            .any(|known| extension.eq_ignore_ascii_case(known))
    })
}

/// The name of a patient's album: two patients of one name have one each.
fn album_name(scan: &Belongs) -> String {
    let name = patient_name(scan);
    let id = &scan.patient_id;
    let whole = if scan.patient.is_empty() || id.is_empty() {
        name
    } else {
        format!("{name}, {id}")
    };
    let whole: String = whole
        .chars()
        .filter(|letter| !letter.is_control())
        .collect();
    if whole.chars().count() <= albums::MAX_NAME_CHARS {
        return whole;
    }
    // Two patients whose names only differ further on are kept apart by what all of it comes to.
    let hash = Sha256::digest(whole.as_bytes());
    let mark: String = hash[..4].iter().map(|byte| format!("{byte:02x}")).collect();
    let kept: String = whole.chars().take(albums::MAX_NAME_CHARS - 10).collect();
    format!("{} {mark}", kept.trim_end())
}

impl Library {
    /// Puts the listed scans, or those marked, into an album for each patient, in the collection
    /// Patients; files already there stay once.
    pub(super) fn albums_by_patient(&mut self, ui: &Main) {
        let marked = self.items.iter().any(|item| item.row.marked);
        let mut patients: Vec<(String, Vec<PathBuf>)> = Vec::new();
        let mut unread = 0;
        for item in self.visible.iter().map(|item| &self.items[*item]) {
            if marked && !item.row.marked {
                continue;
            }
            let Some(scan) = item.scan.as_ref() else {
                unread += usize::from(!item.known && has_scan_name(item.path()));
                continue;
            };
            let name = album_name(scan);
            let same = |known: &(String, _)| known.0.to_lowercase() == name.to_lowercase();
            match patients.iter_mut().find(|known| same(known)) {
                Some((_, files)) => files.push(item.path().to_path_buf()),
                None => patients.push((name, vec![item.path().to_path_buf()])),
            }
        }
        // What they belong to is read in the background, after the list shows.
        let still = match unread {
            0 => String::new(),
            n => format!(
                " {} still being read: make the albums again in a moment for the rest.",
                count(n, "scan is", "scans are")
            ),
        };
        if patients.is_empty() {
            ui.set_browser_status(format!("No file listed names a patient.{still}").into());
            return;
        }
        let of = count(patients.len(), "patient", "patients");
        let patients: Vec<(String, Vec<Link>, usize)> = patients
            .into_iter()
            .map(|(name, files)| {
                let (links, unreadable) = self.links_of(files);
                (name, links, unreadable)
            })
            .collect();
        let unreadable: usize = patients.iter().map(|(_, _, unreadable)| unreadable).sum();
        let message = match self.put_patients(&patients) {
            Ok((added, collection)) => format!(
                "{} went into the albums of {of}, in the collection {collection}.{}{still}",
                count(added, "file", "files"),
                Self::left_out(unreadable, ("file", "files"))
            ),
            Err(error) => error.to_string(),
        };
        self.reload_albums(ui);
        ui.set_browser_status(message.into());
    }

    /// Fills the album of each patient, made where there is none yet; returns how many files
    /// went in and the name of the collection.
    fn put_patients(
        &self,
        patients: &[(String, Vec<Link>, usize)],
    ) -> Result<(usize, String), albums::Error> {
        let store = self.organizing.store()?;
        let shelf = store.shelf()?;
        let collection = shelf
            .collections_on(albums::Media::Photos)
            .into_iter()
            .find(|held| {
                let name = held.name().to_lowercase();
                name == PATIENTS.to_lowercase() || name == PATIENTS_TOO.to_lowercase()
            })
            .map(|held| (held.id().clone(), held.name().to_owned()));
        let (collection, name) = match collection {
            Some(known) => known,
            // Collections of videos or books have that name too: no two are called the same.
            None => match store.create_collection_on(PATIENTS, albums::Media::Photos) {
                Err(albums::Error::TakenName(_)) => (
                    store.create_collection_on(PATIENTS_TOO, albums::Media::Photos)?,
                    PATIENTS_TOO.to_owned(),
                ),
                made => (made?, PATIENTS.to_owned()),
            },
        };
        let held: Vec<(String, albums::Id)> = shelf
            .collection(&collection)
            .map(|collection| shelf.albums_of(collection))
            .unwrap_or_default()
            .iter()
            .map(|album| (album.name().to_lowercase(), album.id().clone()))
            .collect();
        let created = files::utc_text(std::time::SystemTime::now()).unwrap_or_default();
        let mut added = 0;
        for (name, links, _) in patients {
            let known = held.iter().find(|(known, _)| *known == name.to_lowercase());
            let album = match known {
                Some((_, id)) => id.clone(),
                None => store.create_album_on(
                    name,
                    "",
                    Some(&collection),
                    &created,
                    albums::Media::Photos,
                )?,
            };
            added += store.add(&album, links)?;
        }
        Ok((added, name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(name: &str, scan: Option<Belongs>) -> Item {
        let mut item = Item::new(PathBuf::from(name));
        item.scan = scan.map(Box::new);
        item
    }

    fn scan(patient: &str, modality: &str, series: &str, number: &str) -> Belongs {
        Belongs {
            patient: patient.into(),
            patient_id: "7".into(),
            date: "2026-12-24".into(),
            study: "Head".into(),
            study_uid: "1.2".into(),
            series_uid: format!("1.2.{series}").into(),
            series_number: series.into(),
            modality: modality.into(),
            body_part: "BRAIN STEM".into(),
            number: number.into(),
            ..Belongs::default()
        }
    }

    #[test]
    fn scans_are_ordered_by_what_they_belong_to() {
        let second = item("a.dcm", Some(scan("Bell Ann", "CT", "10", "2")));
        let first = item("b.dcm", Some(scan("Abel Tom", "MR", "9", "11")));
        let photo = item("c.jpg", None);
        for descending in [false, true] {
            let by = |key| compare(&first, &second, key, descending);
            let before = if descending {
                Ordering::Greater
            } else {
                Ordering::Less
            };
            assert_eq!(by(keys::PATIENT), before);
            assert_eq!(by(keys::SERIES), before, "9 before 10");
            assert_eq!(by(keys::MODALITY), before.reverse());
            assert_eq!(by(keys::BODY_PART), Ordering::Equal);
            let last = compare(&photo, &first, keys::PATIENT, descending);
            assert_eq!(last, Ordering::Greater, "a photo comes last");
        }
        let later = item("d.dcm", Some(scan("Bell Ann", "CT", "10", "11")));
        let order = compare(&second, &later, keys::SERIES, false);
        assert_eq!(order, Ordering::Less, "picture 2 before picture 11");
    }

    #[test]
    fn groups_of_scans_say_what_they_are() {
        let one = item("a.dcm", Some(scan("Bell Ann", "MR", "9", "2")));
        let titled = |grouping| title(&one, &group(&one, grouping), grouping);
        assert_eq!(titled(groupings::PATIENT), "Bell Ann · 7");
        assert_eq!(titled(groupings::STUDY), "2026-12-24 · Head · Bell Ann");
        assert_eq!(
            titled(groupings::SERIES),
            "09 MR BRAIN STEM · 2026-12-24 · Bell Ann"
        );
        assert_eq!(titled(groupings::MODALITY), "MRI");
        assert_eq!(titled(groupings::BODY_PART), "Brain stem");
        let bare = item("b.dcm", Some(Belongs::default()));
        let titled = |grouping| title(&bare, &group(&bare, grouping), grouping);
        assert_eq!(titled(groupings::PATIENT), "Patient not named");
        assert_eq!(titled(groupings::BODY_PART), "Body part not named");
        assert_eq!(titled(groupings::MODALITY), "Scan type not named");
        let photo = item("c.jpg", None);
        let key = group(&photo, groupings::PATIENT);
        assert_eq!(title(&photo, &key, groupings::PATIENT), "Not a DICOM scan");
        // What is not named stands apart from what is no scan, and both after every name.
        for grouping in [groupings::BODY_PART, groupings::MODALITY] {
            assert!(group(&bare, grouping) < group(&photo, grouping));
        }
        let mut cyrillic = scan("\u{42f}\u{43d}\u{430}", "MR", "9", "2");
        cyrillic.body_part = "\u{42f}".into();
        let named = item("d.dcm", Some(cyrillic));
        assert!(group(&named, groupings::BODY_PART) < group(&bare, groupings::BODY_PART));
        assert!(group(&one, groupings::STUDY) < group(&bare, groupings::STUDY));
    }

    #[test]
    fn the_words_of_a_search_are_looked_for_together() {
        let one = item("a.dcm", Some(scan("Bell Ann", "MR", "9", "2")));
        assert!(says(&one, "ann mri"));
        assert!(says(&one, "2026-12 brain"));
        assert!(!says(&one, "ann ct"));
        assert!(!says(&item("c.jpg", None), "ann"));
    }

    #[test]
    fn two_patients_of_one_name_have_an_album_each() {
        let one = scan("Bell Ann", "MR", "9", "2");
        let mut other = one.clone();
        other.patient_id = "8".into();
        assert_eq!(album_name(&one), "Bell Ann, 7");
        assert_ne!(album_name(&one), album_name(&other));
        other.patient = "x".repeat(300).into();
        assert!(albums::clean_name(&album_name(&other)).is_ok());
        let mut third = other.clone();
        third.patient_id = "9".into();
        assert_ne!(album_name(&other), album_name(&third), "apart where cut");
    }
}
