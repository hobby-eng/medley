//! The list of a hospital's disc: the DICOMDIR file at the top of a CD, a DVD or a USB stick,
//! which names its patients, studies and series and the files of each. The names it gives are
//! followed only downwards from the disc's own folder, never through a link or out of it.
use super::{Elements, Header, INSTANCE, Items, Reader, SEQUENCE_END, SERIES, Tag, item, walk};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The list's name at the top of a disc.
pub const NAME: &str = "DICOMDIR";
/// The most bytes of a list read, and the most records: a disc has thousands.
pub const MOST_BYTES: u64 = 256 * 1024 * 1024;
const MOST_RECORDS: usize = 1_000_000;
/// The most elements of a record that are looked at.
const MOST_OF_RECORD: usize = 256;
/// The most letters of one text of a file or a record: the standard allows 64.
const MOST_WORDS: usize = 128;
/// How much of a file is read for whose it is, before more is.
const HEAD: u64 = 64 * 1024;

const FIRST: Tag = (0x0004, 0x1200);
const RECORDS: Tag = (0x0004, 0x1220);
const NEXT: Tag = (0x0004, 0x1400);
const LOWER: Tag = (0x0004, 0x1420);
const FILE: Tag = (0x0004, 0x1500);
const STUDY: Tag = (0x0020, 0x000D);
const SERIES_NUMBER: Tag = (0x0020, 0x0011);
const NUMBER: Tag = (0x0020, 0x0013);
/// The deepest a file of a disc lies, and the longest one step of its way.
const MOST_STEPS: usize = 16;
const MOST_LETTERS: usize = 128;

/// What a picture belongs to, as its own file or the disc's list says it. The pictures of one
/// series hold its texts together.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Belongs {
    pub patient: Arc<str>,
    pub patient_id: Arc<str>,
    /// `YYYY-MM-DD`, or nothing.
    pub date: Arc<str>,
    pub study: Arc<str>,
    /// The numbers that tie the pictures of a study, and of a series, together.
    pub study_uid: Arc<str>,
    pub series_uid: Arc<str>,
    pub series: Arc<str>,
    pub series_number: Arc<str>,
    pub modality: Arc<str>,
    pub body_part: Arc<str>,
    pub number: Arc<str>,
}

impl Belongs {
    fn add(&mut self, from: &Elements<'_>) {
        let words = |tag| from.text(tag).map(|text| Arc::from(one_line(&text)));
        for (place, tag) in [
            (&mut self.patient_id, super::PATIENT_ID),
            (&mut self.study, super::STUDY_DESCRIPTION),
            (&mut self.study_uid, STUDY),
            (&mut self.series_uid, SERIES),
            (&mut self.series, super::SERIES_DESCRIPTION),
            (&mut self.series_number, SERIES_NUMBER),
            (&mut self.modality, super::MODALITY),
            (&mut self.body_part, super::BODY_PART),
            (&mut self.number, NUMBER),
        ] {
            if let Some(text) = words(tag) {
                *place = text;
            }
        }
        if let Some(name) = words(super::PATIENT) {
            self.patient = one_line(&name.replace('^', " ")).into();
        }
        if let Some(day) = from.text(super::STUDY_DATE).as_deref().and_then(day) {
            self.date = day.into();
        }
    }

    /// What the file at `path` itself says it belongs to.
    pub fn at(path: &Path) -> Option<Self> {
        // It stands at the start of a file, but after long lists of what a scanner did.
        for most in [HEAD, super::FACTS] {
            let head = crate::files::read_head(path, most).ok()?;
            let header = Header::read(&head).ok()?;
            let past = |header: &Header<'_>| {
                let last = header.values.list.last();
                header.pixels.is_some() || last.is_some_and(|last| last.tag >= NUMBER)
            };
            if past(&header) || most == super::FACTS || (head.len() as u64) < most {
                return Some(Self::of(&header));
            }
        }
        None
    }

    fn of(header: &Header<'_>) -> Self {
        let mut belongs = Self::default();
        belongs.add(&header.values);
        if belongs.series_uid.is_empty() {
            belongs.series_uid = one_line(&header.text(INSTANCE).unwrap_or_default()).into();
        }
        belongs
    }
}

/// What a kind of picture is called, by the code DICOM files give it; an unknown code is its own
/// name.
pub fn kind_name(code: &str) -> &str {
    const NAMES: [(&str, &str); 24] = [
        ("CR", "X-ray"),
        ("CT", "CT"),
        ("DX", "X-ray"),
        ("ECG", "ECG"),
        ("ES", "Endoscopy"),
        ("GM", "Microscopy"),
        ("IO", "Dental X-ray"),
        ("IVUS", "Ultrasound inside a vessel"),
        ("KO", "Chosen pictures"),
        ("MG", "Mammography"),
        ("MR", "MRI"),
        ("NM", "Nuclear medicine"),
        ("OCT", "Optical tomography"),
        ("OP", "Eye photo"),
        ("OPT", "Eye tomography"),
        ("OT", "Other"),
        ("PT", "PET"),
        ("PX", "Panoramic dental X-ray"),
        ("RF", "Fluoroscopy"),
        ("SC", "Captured picture"),
        ("SM", "Microscopy slide"),
        ("US", "Ultrasound"),
        ("XA", "Angiography"),
        ("XC", "Photo"),
    ];
    NAMES
        .iter()
        .find(|(known, _)| *known == code)
        .map_or(code, |(_, name)| name)
}

/// `20261224` as `2026-12-24`.
fn day(text: &str) -> Option<String> {
    let digits: String = text.chars().filter(char::is_ascii_digit).collect();
    (digits.len() == 8).then(|| format!("{}-{}-{}", &digits[..4], &digits[4..6], &digits[6..]))
}

fn one_line(text: &str) -> String {
    let mut line = String::new();
    for word in text.split_whitespace() {
        if !line.is_empty() {
            line.push(' ');
        }
        line.extend(word.chars().take(MOST_WORDS));
        // No letter takes more than four bytes.
        if line.len() > MOST_WORDS * 4 {
            break;
        }
    }
    line.chars().take(MOST_WORDS).collect()
}

/// A file the disc's list names: the steps to it from the disc's top, one after another with
/// `\` between them, and what it belongs to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
    pub steps: Box<str>,
    pub belongs: Belongs,
}

/// What the list of a disc says is on it.
#[derive(Debug, Default)]
pub struct List {
    pub files: Vec<Listed>,
    /// The steps to files the list names but ties to no patient, as where one of its links is
    /// broken: whose they are they say themselves.
    pub strays: Vec<Box<str>>,
    /// There are more records than are read, or some are broken.
    pub cut: bool,
}

/// One record of the list: its item, the one after it and the first below it.
struct Record<'a> {
    item: Items<'a>,
    next: usize,
    lower: usize,
}

impl<'a> Record<'a> {
    /// What it says, read again when it is asked for: a long list would not fit otherwise.
    fn values(&self) -> Elements<'a> {
        one(&mut reader(&self.item), self.item.explicit).unwrap_or_else(|| Elements {
            list: Vec::new(),
            little: self.item.little,
        })
    }
}

fn reader<'a>(items: &Items<'a>) -> Reader<'a> {
    Reader {
        data: items.data,
        at: 0,
        little: items.little,
    }
}

/// The elements of the next item, those that say something here.
fn one<'a>(reader: &mut Reader<'a>, explicit: bool) -> Option<Elements<'a>> {
    let length = item(reader)?;
    let mut list = Vec::new();
    walk(reader, length, explicit, 0, &mut |element| {
        let says = matches!(element.tag.0, 0x0004 | 0x0008 | 0x0010 | 0x0018 | 0x0020);
        if says && list.len() < MOST_OF_RECORD {
            list.push(*element);
        }
    })?;
    Some(Elements {
        list,
        little: reader.little,
    })
}

/// The files the list at `bytes` names, in its order.
pub fn read(bytes: &[u8]) -> Result<List, String> {
    let header = Header::read(bytes)?;
    let records = header
        .values
        .list
        .iter()
        .find(|element| element.tag == RECORDS)
        .ok_or("The disc's list names no files.")?;
    let items = records
        .inside
        .or_else(|| {
            Some(Items {
                data: records.value?,
                explicit: header.syntax.explicit(),
                little: header.little,
            })
        })
        .ok_or("The disc's list names no files.")?;
    let top = items
        .data
        .as_ptr()
        .addr()
        .checked_sub(bytes.as_ptr().addr())
        .ok_or("The disc's list is broken.")?;
    let mut reader = reader(&items);
    // Each record by where it starts in the file, as the others name it.
    let mut places = HashMap::new();
    let mut all = Vec::new();
    let mut cut = false;
    loop {
        let from = reader.at;
        if matches!(reader.peek_tag(), None | Some(SEQUENCE_END)) {
            break;
        }
        let Some(values) = one(&mut reader, items.explicit) else {
            cut = true;
            // One that is broken within the length it says ends where the next one starts.
            let endless = items.data.get(from + 4..from + 8) == Some(&[0xFF; 4]);
            if endless || reader.at <= from + 8 {
                break;
            }
            continue;
        };
        if all.len() == MOST_RECORDS {
            cut = true;
            break;
        }
        places.insert(top + from, all.len());
        all.push(Record {
            next: place(&values, NEXT),
            lower: place(&values, LOWER),
            item: Items {
                data: &items.data[from..reader.at],
                ..items
            },
        });
    }
    let (files, seen) = linked(&all, &places, place(&header.values, FIRST));
    let strays = strays(&all, &seen, &files);
    if files.is_empty() && strays.is_empty() {
        return Err("The disc's list names no files.".into());
    }
    Ok(List { files, strays, cut })
}

/// Where in the file a record another names lies, or 0.
fn place(values: &Elements<'_>, tag: Tag) -> usize {
    values
        .four(tag)
        .and_then(|at| usize::try_from(at).ok())
        .unwrap_or(0)
}

/// The files of the records, each followed to the ones below it and after it, and the records
/// that came by.
fn linked(
    all: &[Record<'_>],
    places: &HashMap<usize, usize>,
    first: usize,
) -> (Vec<Listed>, HashSet<usize>) {
    let mut found = Vec::new();
    let mut seen = HashSet::new();
    let mut waiting = vec![(first, Belongs::default())];
    while let Some((at, above)) = waiting.pop() {
        let Some(&place) = places.get(&at) else {
            continue;
        };
        if !seen.insert(place) {
            continue;
        }
        let record = &all[place];
        waiting.push((record.next, above.clone()));
        let mut belongs = above;
        let values = record.values();
        belongs.add(&values);
        if let Some(steps) = steps(&values) {
            found.push(Listed {
                steps,
                belongs: belongs.clone(),
            });
        }
        waiting.push((record.lower, belongs));
    }
    (found, seen)
}

/// The files of the records no link leads to, but those `seen` already and those the list says
/// are used no more. Whose they are is not told by where they stand in the list.
fn strays(all: &[Record<'_>], seen: &HashSet<usize>, listed: &[Listed]) -> Vec<Box<str>> {
    const IN_USE: Tag = (0x0004, 0x1410);
    let mut named: HashSet<Box<str>> = listed.iter().map(|one| one.steps.clone()).collect();
    let mut found = Vec::new();
    for (place, record) in all.iter().enumerate() {
        if seen.contains(&place) {
            continue;
        }
        let values = record.values();
        if values.number_u16(IN_USE) == Some(0) {
            continue;
        }
        found.extend(steps(&values).filter(|steps| named.insert(steps.clone())));
    }
    found
}

/// The steps from the disc's top to the file a record names; none where one would lead away.
fn steps(values: &Elements<'_>) -> Option<Box<str>> {
    let text = super::text(values.value(FILE)?);
    let steps: Vec<&str> = text.split('\\').map(str::trim).collect();
    let sound = |step: &&str| {
        !step.is_empty()
            && *step != "."
            && *step != ".."
            && step.len() <= MOST_LETTERS
            && !step.contains(['/', ':', '\0'])
    };
    (steps.len() <= MOST_STEPS && steps.iter().all(sound)).then(|| steps.join("\\").into())
}

/// Finds the files of a disc by the steps to them, each folder listed once: a disc's names are
/// in capitals in its list and often not where it shows, or end in a version.
#[derive(Default)]
pub struct Finder {
    folders: HashMap<PathBuf, HashMap<String, PathBuf>>,
}

impl Finder {
    /// The file these steps lead to from `top`, with `\` between them, never through a link.
    pub fn find(&mut self, top: &Path, steps: &str) -> Option<PathBuf> {
        let mut at = top.to_path_buf();
        for step in steps.split('\\') {
            let names = self
                .folders
                .entry(at.clone())
                .or_insert_with(|| listed(&at));
            at = names.get(step).or_else(|| names.get(&plain(step)))?.clone();
        }
        std::fs::symlink_metadata(&at).ok()?.is_file().then_some(at)
    }
}

/// A name as a disc's list means it.
fn plain(name: &str) -> String {
    let name = name.split(';').next().unwrap_or(name);
    name.trim_end_matches('.').to_ascii_uppercase()
}

/// What the folder holds, each by its name as a list means it and by its own, which wins where
/// two differ in nothing but their case.
fn listed(folder: &Path) -> HashMap<String, PathBuf> {
    let mut held: Vec<(String, PathBuf)> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| !kind.is_symlink()))
        .map(|entry| {
            (
                entry.file_name().to_string_lossy().into_owned(),
                entry.path(),
            )
        })
        .collect();
    held.sort();
    let mut names: HashMap<String, PathBuf> = held
        .iter()
        .map(|(name, path)| (plain(name), path.clone()))
        .collect();
    names.extend(held);
    names
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::dicom::tests::{element, file as whole, us};

    fn file(elements: &[Vec<u8>]) -> Vec<u8> {
        whole("1.2.840.10008.1.2.1", elements, Vec::new())
    }

    /// A list of a patient, a study, a series and its pictures, one of them not linked to and
    /// one used no more; `linked` or without links.
    fn list(linked: bool) -> Vec<u8> {
        let mut records = Vec::new();
        let mut starts = Vec::new();
        for (kind, more) in [
            (
                "PATIENT",
                vec![element(PATIENT_NAME.0, PATIENT_NAME.1, b"PN", b"DOE^JANE")],
            ),
            (
                "STUDY",
                vec![
                    element(0x0008, 0x0020, b"DA", b"20240503"),
                    element(0x0008, 0x1030, b"LO", b"CT chest"),
                    element(0x0020, 0x000D, b"UI", b"1.2.3"),
                ],
            ),
            (
                "SERIES",
                vec![
                    element(0x0008, 0x0060, b"CS", b"CT"),
                    element(0x0020, 0x000E, b"UI", b"1.2.3.4"),
                    element(0x0020, 0x0011, b"IS", b"2"),
                ],
            ),
            (
                "IMAGE",
                vec![element(0x0004, 0x1500, b"CS", b"IMAGES\\IM1 ")],
            ),
            ("IMAGE", vec![element(0x0004, 0x1500, b"CS", b"..\\OUT")]),
            (
                "IMAGE",
                vec![element(0x0004, 0x1500, b"CS", b"IMAGES\\IM2 ")],
            ),
            (
                "IMAGE",
                vec![
                    us(0x0004, 0x1410, 0),
                    element(0x0004, 0x1500, b"CS", b"IMAGES\\IM3 "),
                ],
            ),
        ] {
            starts.push(records.len());
            let mut record = element(0x0004, 0x1400, b"UL", &[0; 4]);
            record.extend(element(0x0004, 0x1420, b"UL", &[0; 4]));
            record.extend(element(0x0004, 0x1430, b"CS", kind.as_bytes()));
            for part in more {
                record.extend(part);
            }
            records.extend([0xFE, 0xFF, 0x00, 0xE0]);
            records.extend(u32::try_from(record.len()).unwrap_or(0).to_le_bytes());
            records.extend(record);
        }
        let whole = |records: &[u8], first: usize| {
            file(&[
                element(0x0004, 0x1200, b"UL", &four(first)),
                element(0x0004, 0x1220, b"SQ", records),
            ])
        };
        if linked {
            // The records end the file, so where they start is known from its length.
            let top = whole(&records, 0).len() - records.len();
            // After an item's mark and length, 8 bytes each stand before the two links' values.
            let mut link = |from: usize, next: bool, to: usize| {
                let at = starts[from] + 8 + if next { 8 } else { 20 };
                records[at..at + 4].copy_from_slice(&four(top + starts[to]));
            };
            for (from, next, to) in [(0, false, 1), (1, false, 2), (2, false, 3), (3, true, 4)] {
                link(from, next, to);
            }
            return whole(&records, top);
        }
        whole(&records, 0)
    }

    fn four(number: usize) -> [u8; 4] {
        u32::try_from(number).unwrap_or(0).to_le_bytes()
    }

    const PATIENT_NAME: (u16, u16) = (0x0010, 0x0010);

    #[test]
    fn a_list_names_its_pictures_and_whose_they_are() -> Result<(), String> {
        let list = read(&list(true))?;
        assert!(!list.cut);
        let found = &list.files;
        assert_eq!(
            found.len(),
            1,
            "a way out of the disc is not taken: {found:?}"
        );
        assert_eq!(&*found[0].steps, "IMAGES\\IM1");
        assert_eq!(
            list.strays,
            [Box::from("IMAGES\\IM2")],
            "no link leads to it"
        );
        let belongs = &found[0].belongs;
        assert_eq!(&*belongs.patient, "DOE JANE");
        assert_eq!(&*belongs.date, "2024-05-03");
        assert_eq!(&*belongs.study, "CT chest");
        assert_eq!(&*belongs.series_uid, "1.2.3.4");
        assert_eq!(&*belongs.modality, "CT");
        assert!(read(&file(&[])).is_err());
        // Where no link leads anywhere, whose each file is is not guessed.
        let list = read(&self::list(false))?;
        assert!(list.files.is_empty());
        assert_eq!(list.strays.len(), 2);
        Ok(())
    }

    #[test]
    fn a_broken_record_takes_none_of_the_others_with_it() -> Result<(), String> {
        let mut bytes = self::list(false);
        let at = |bytes: &[u8], name: &[u8]| {
            bytes
                .windows(name.len())
                .position(|part| part == name)
                .unwrap()
        };
        // The first picture's record says that its kind is longer than the record is.
        let name = at(&bytes, b"IMAGES\\IM1");
        bytes[name - 2..name].copy_from_slice(&[0xFF, 0x0F]);
        let list = read(&bytes)?;
        assert!(list.cut);
        assert_eq!(list.strays, [Box::from("IMAGES\\IM2")]);
        assert!(!read(&self::list(false))?.cut);
        Ok(())
    }

    #[test]
    fn long_texts_of_a_list_are_cut_and_shared() {
        assert_eq!(one_line(" a \t b "), "a b");
        assert_eq!(one_line(&"x".repeat(9000)).len(), MOST_WORDS);
        assert_eq!(one_line(&"é ".repeat(9000)).chars().count(), MOST_WORDS);
        let above = Belongs {
            patient: "x".into(),
            ..Belongs::default()
        };
        assert!(Arc::ptr_eq(&above.patient, &above.clone().patient));
    }

    #[test]
    fn a_file_is_found_whatever_the_case_of_its_name() -> std::io::Result<()> {
        let top = crate::files::scratch_folder("disc");
        std::fs::create_dir_all(top.join("images"))?;
        std::fs::write(top.join("images/im1;1"), b"x")?;
        let mut finder = Finder::default();
        let found = finder.find(&top, "IMAGES\\IM1");
        let none = finder.find(&top, "IMAGES");
        // Two whose names differ only in case are two files, where the disk tells them apart.
        std::fs::write(top.join("im2"), b"small")?;
        std::fs::write(top.join("IM2"), b"large")?;
        let of = |name: &str| {
            let found = Finder::default().find(&top, name);
            found.and_then(|path| std::fs::read(path).ok())
        };
        let (small, large) = (
            std::fs::read(top.join("im2"))?,
            std::fs::read(top.join("IM2"))?,
        );
        assert_eq!((of("im2"), of("IM2")), (Some(small), Some(large)));
        std::fs::remove_dir_all(&top)?;
        assert_eq!(found, Some(top.join("images/im1;1")));
        assert_eq!(none, None, "a folder is not a picture");
        Ok(())
    }
}
