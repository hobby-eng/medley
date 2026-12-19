//! The people the person named, in `people.txt` beside the albums (by default
//! `~/.local/share/medley`), for this account alone, never in the photos: each person's first
//! and last name, a comment and tags, the descriptions of the face that recognize them in other
//! photos, the photos they were named on and the photos taken out of them. Lines are `P` (the
//! names, comment and tags), `F` (a face's description, its numbers between spaces), `I` (a
//! photo in) or `O` (a photo out), then the person's number and the fields, separated by tabs.
use crate::fields::{escape, unescape};
use crate::files::owner;
use crate::media::faces::{SAME_PERSON, likeness};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// The most bytes the file may hold.
const LIMIT: u64 = 32 * 1024 * 1024;

/// The most numbers a face description holds; the model gives 128.
const MOST_NUMBERS: usize = 1024;

/// The most face descriptions kept for one person: a few, from different photos, recognize
/// them in many more.
pub const MOST_FACES: usize = 12;

/// One person named.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Person {
    pub first: String,
    pub last: String,
    pub comment: String,
    pub tags: Vec<String>,
    /// Descriptions of the face, each of length 1.
    pub faces: Vec<Vec<f32>>,
    /// The photos the person was named on, whether the face is recognized there or not.
    pub photos: BTreeSet<PathBuf>,
    /// Photos taken out of the person, which never show as theirs.
    pub out: BTreeSet<PathBuf>,
}

impl Person {
    /// The name as it shows: the first name, then the last.
    pub fn name(&self) -> String {
        format!("{} {}", self.first.trim(), self.last.trim())
            .trim()
            .to_owned()
    }

    /// Adds a face description, unless the person has it already or has as many as kept.
    pub fn learn(&mut self, face: Vec<f32>) {
        let new = !face.is_empty() && self.faces.iter().all(|known| likeness(known, &face) < 0.95);
        if new && self.faces.len() < MOST_FACES {
            self.faces.push(face);
        }
    }

    /// Takes in another person under this one's name: their faces, photos and photos out.
    pub fn take_in(&mut self, other: Person) {
        for face in other.faces {
            self.learn(face);
        }
        // A photo named again is the person's again, though it was taken out before.
        for photo in &other.photos {
            self.out.remove(photo);
        }
        self.out.extend(other.out);
        self.photos.extend(other.photos);
        self.photos.retain(|photo| !self.out.contains(photo));
        for tag in other.tags {
            if !self.tags.contains(&tag) {
                self.tags.push(tag);
            }
        }
        if self.comment.trim().is_empty() {
            self.comment = other.comment;
        }
    }
}

/// Everyone named.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct People {
    pub people: Vec<Person>,
}

impl People {
    /// Reads the people: a missing file is no one; a file that cannot be read, a link or one
    /// too large is an error, so it is never written over. Broken lines are skipped.
    pub fn load(path: &Path) -> Result<Self, String> {
        match owner::read(path, LIMIT) {
            Ok(bytes) => Ok(Self::parse(&String::from_utf8_lossy(&bytes))),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(format!(
                "{} could not be read ({error}), so names are not kept.",
                path.display()
            )),
        }
    }

    /// Reads the file again, makes one change and writes it back, so another window's changes
    /// made meanwhile stay; returns the people as written.
    pub fn update(path: &Path, change: impl FnOnce(&mut Self)) -> Result<Self, String> {
        let mut people = Self::load(path)?;
        change(&mut people);
        let text = people.text();
        if u64::try_from(text.len()).unwrap_or(u64::MAX) > LIMIT {
            return Err("The names have grown too large to keep; forget some.".into());
        }
        if let Some(folder) = path.parent() {
            owner::folder(folder)?;
        }
        owner::replace(path, text.as_bytes(), owner::Flush::Cached)?;
        Ok(people)
    }

    /// The person of this name, if anyone has it; names compare without regard to case.
    pub fn named(&self, name: &str) -> Option<usize> {
        let name = name.trim().to_lowercase();
        self.people
            .iter()
            .position(|person| !name.is_empty() && person.name().to_lowercase() == name)
    }

    /// Names a person: a new one, or under a name someone has already, that person, who takes
    /// in the faces and photos given. Returns the person's number.
    pub fn name(&mut self, person: Person) -> usize {
        match self.named(&person.name()) {
            Some(at) => {
                self.people[at].take_in(person);
                at
            }
            None => {
                self.people.push(person);
                self.people.len() - 1
            }
        }
    }

    /// The person a face is, the most alike when several know it.
    pub fn recognize(&self, face: &[f32]) -> Option<usize> {
        self.people
            .iter()
            .enumerate()
            .flat_map(|(at, person)| {
                person
                    .faces
                    .iter()
                    .map(move |known| (at, likeness(known, face)))
            })
            .filter(|(_, alike)| *alike >= SAME_PERSON)
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(at, _)| at)
    }

    fn parse(text: &str) -> Self {
        let mut people: Vec<Person> = Vec::new();
        // Each person's place by the number the file gives them, so that a broken line loses
        // that person alone.
        let mut places: std::collections::HashMap<usize, usize> = std::collections::HashMap::new();
        for line in text.lines() {
            let fields: Vec<&str> = line.split('\t').collect();
            let (Some(kind), Some(Ok(number))) =
                (fields.first(), fields.get(1).map(|n| n.parse::<usize>()))
            else {
                continue;
            };
            if *kind == "P" && !places.contains_key(&number) {
                places.insert(number, people.len());
                let field = |n: usize| fields.get(n).map(|text| unescape(text)).unwrap_or_default();
                people.push(Person {
                    first: field(2),
                    last: field(3),
                    comment: field(4),
                    tags: split_tags(&field(5)),
                    ..Person::default()
                });
                continue;
            }
            let Some(person) = places.get(&number).and_then(|at| people.get_mut(*at)) else {
                continue;
            };
            let field = fields.get(2).copied().unwrap_or_default();
            match *kind {
                // Finite numbers, as many as the person's other faces have, and not too many.
                "F" => {
                    let face: Option<Vec<f32>> = field
                        .split(' ')
                        .map(|n| n.parse::<f32>().ok().filter(|n| n.is_finite()))
                        .collect();
                    let fits = |face: &Vec<f32>| {
                        (1..=MOST_NUMBERS).contains(&face.len())
                            && person
                                .faces
                                .first()
                                .is_none_or(|first| first.len() == face.len())
                    };
                    if let Some(face) = face.filter(fits) {
                        person.faces.push(face);
                    }
                }
                "I" | "O" => {
                    let photo = PathBuf::from(unescape(field));
                    if photo.is_absolute() {
                        if *kind == "I" {
                            person.photos.insert(photo);
                        } else {
                            person.out.insert(photo);
                        }
                    }
                }
                _ => {}
            }
        }
        // A person with no name left is no one.
        people.retain(|person| !person.name().is_empty());
        Self { people }
    }

    /// The file's text.
    pub fn text(&self) -> String {
        let mut text = String::from("# The people named in Medley.\n");
        for (at, person) in self.people.iter().enumerate() {
            text.push_str(&format!(
                "P\t{at}\t{}\t{}\t{}\t{}\n",
                escape(&person.first),
                escape(&person.last),
                escape(&person.comment),
                escape(&person.tags.join(", "))
            ));
            for face in person.faces.iter().take(MOST_FACES) {
                let numbers: Vec<String> = face.iter().map(f32::to_string).collect();
                text.push_str(&format!("F\t{at}\t{}\n", numbers.join(" ")));
            }
            for (kind, photos) in [("I", &person.photos), ("O", &person.out)] {
                for photo in photos {
                    if let Some(photo) = photo.to_str() {
                        text.push_str(&format!("{kind}\t{at}\t{}\n", escape(photo)));
                    }
                }
            }
        }
        text
    }
}

/// Tags typed with commas between them, trimmed, the empty left out.
pub fn split_tags(text: &str) -> Vec<String> {
    text.split(',')
        .map(str::trim)
        .filter(|tag| !tag.is_empty())
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn face(x: f32) -> Vec<f32> {
        let length = (x * x + 1.0).sqrt();
        vec![x / length, 1.0 / length]
    }

    #[test]
    fn people_read_back_what_they_wrote_and_skip_broken_lines() {
        let mut people = People::default();
        people.name(Person {
            first: "Ann".into(),
            last: "Lee\tJr".into(),
            comment: "Two\nlines".into(),
            tags: vec!["family".into(), "school".into()],
            faces: vec![face(0.5)],
            photos: [PathBuf::from("/p/a.jpg")].into(),
            out: [PathBuf::from("/p/b.jpg")].into(),
        });
        let text = people.text();
        assert_eq!(People::parse(&text), people);
        let broken = format!(
            "{text}P\t9\tLost\nF\t0\tnot numbers\nF\t0\tNaN 1\nF\t0\t1 2 3\nI\t0\trelative.jpg\nX\n"
        );
        let mut lost = people.clone();
        lost.people.push(Person {
            first: "Lost".into(),
            ..Person::default()
        });
        assert_eq!(
            People::parse(&broken),
            lost,
            "a broken line loses nothing else"
        );
        // A person whose line is missing leaves the next ones as they are.
        let gap = "P\t0\tAnn\nP\t2\tBob\nI\t2\t/p/b.jpg\n";
        let read = People::parse(gap);
        assert_eq!(read.people.len(), 2);
        assert!(read.people[1].photos.contains(Path::new("/p/b.jpg")));
    }

    #[test]
    fn a_name_someone_has_takes_the_new_photos_in() {
        let mut people = People::default();
        let ann = |photo: &str, x: f32| Person {
            first: "Ann".into(),
            last: "Lee".into(),
            faces: vec![face(x)],
            photos: [PathBuf::from(photo)].into(),
            ..Person::default()
        };
        assert_eq!(people.name(ann("/p/a.jpg", 0.0)), 0);
        let mut again = ann("/p/c.jpg", 3.0);
        again.first = "ANN".into();
        assert_eq!(people.name(again), 0, "the same name, case aside");
        assert_eq!(people.people.len(), 1);
        assert_eq!(people.people[0].photos.len(), 2);
        assert_eq!(
            people.people[0].faces.len(),
            2,
            "a different face is learnt"
        );
        assert_eq!(people.recognize(&face(0.05)), Some(0));
        // Taken out, then named again: the photo is the person's once more.
        people.people[0].photos.remove(Path::new("/p/c.jpg"));
        people.people[0].out.insert(PathBuf::from("/p/c.jpg"));
        people.name(ann("/p/c.jpg", 0.0));
        assert!(people.people[0].photos.contains(Path::new("/p/c.jpg")));
        assert!(people.people[0].out.is_empty());
        assert_eq!(people.recognize(&[-1.0, 0.0]), None);
    }
}
