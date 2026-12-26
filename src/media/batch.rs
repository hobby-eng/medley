//! Batch: a chain of steps for many photos. Each kind of step is a row of `kinds::KINDS`: its
//! name for the presets file, the fields the window shows for it, and what it makes of its
//! settings for one photo. The same chain runs on a reduced copy for the window and on the whole
//! photo for the file. What is written, and how, is the chain's last step, `output`.
use super::edit::Behind;
use super::recipe::Step;
use image::{DynamicImage, GrayImage, RgbImage};
use std::sync::Arc;

mod kinds;
pub mod presets;

pub use kinds::{KINDS, OUTPUT, kind, shown};

/// The most steps of a chain.
pub const MOST_STEPS: usize = 40;
/// The longest text of a field.
pub const LONGEST: usize = 2000;

/// What a field holds.
#[derive(Debug)]
pub enum What {
    /// A number of `per`ths of one (1, 10 or 100), and the unit it is in.
    Number {
        least: i32,
        most: i32,
        start: i32,
        unit: &'static str,
        per: i32,
    },
    /// One of these, by its place.
    Choice(&'static [&'static str]),
    /// A colour, as `#RRGGBB`.
    Colour(&'static str),
    /// A text, what the empty field says, and whether it has several lines.
    Text(&'static str, &'static str, bool),
    /// On or off.
    Tick(bool),
}

/// One setting of a step.
#[derive(Debug)]
pub struct Field {
    /// Its name in the presets file.
    pub key: &'static str,
    pub label: &'static str,
    pub what: What,
    /// Whether it counts with the other settings as they are; else the window leaves it out.
    pub shown: fn(&Act) -> bool,
}

/// A kind of step.
#[derive(Debug)]
pub struct Kind {
    /// Its name in the presets file.
    pub name: &'static str,
    /// Its name in the window.
    pub title: &'static str,
    pub fields: &'static [Field],
    /// Its settings in a few words.
    pub says: fn(&Act) -> String,
    /// The edits it makes on a photo.
    make: fn(&Act, &Now<'_>) -> Result<Vec<Step>, String>,
}

/// A photo in the middle of a chain.
struct Now<'a> {
    image: &'a DynamicImage,
    /// The size of the whole photo here, of which `image` may be a reduced copy.
    full: (u32, u32),
    about: &'a About<'a>,
}

/// Finds the subject of a photo by the model of this number, as a mask.
pub type FindSubject<'a> = &'a dyn Fn(i32, &RgbImage) -> Result<GrayImage, String>;

/// What a chain takes from outside.
pub struct About<'a> {
    /// A text with `{name}`, `{n}`, `{date}` and the like replaced for this photo.
    pub words: &'a dyn Fn(&str) -> String,
    /// The font texts are written in.
    pub font: &'a dyn Fn() -> Result<Arc<Vec<u8>>, String>,
    #[cfg_attr(not(feature = "subject"), allow(dead_code))]
    pub subject: FindSubject<'a>,
}

/// A setting's value: a number, a place among choices, on (1) or off (0); or a text or colour.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    Number(i32),
    Text(String),
}

/// A step of a chain with its settings.
#[derive(Clone, Debug)]
pub struct Act {
    pub kind: &'static Kind,
    values: Vec<Value>,
    /// The chain goes through it.
    pub on: bool,
}

impl PartialEq for Act {
    fn eq(&self, other: &Self) -> bool {
        self.kind.name == other.kind.name && self.values == other.values && self.on == other.on
    }
}

impl Act {
    /// The step as it is when added.
    pub fn new(kind: &'static Kind) -> Self {
        let values = kind
            .fields
            .iter()
            .map(|field| match &field.what {
                What::Number { start, .. } => Value::Number(*start),
                What::Choice(_) => Value::Number(0),
                What::Tick(on) => Value::Number(i32::from(*on)),
                What::Colour(text) | What::Text(text, ..) => Value::Text((*text).to_owned()),
            })
            .collect();
        Self {
            kind,
            values,
            on: true,
        }
    }

    fn place(&self, key: &str) -> Option<usize> {
        self.kind.fields.iter().position(|field| field.key == key)
    }

    /// The number, choice or tick of this name; 0 for one the kind does not have.
    pub fn number(&self, key: &str) -> i32 {
        match self.place(key).map(|place| &self.values[place]) {
            Some(Value::Number(number)) => *number,
            _ => 0,
        }
    }

    pub fn ticked(&self, key: &str) -> bool {
        self.number(key) != 0
    }

    /// The text or colour code of this name.
    pub fn text(&self, key: &str) -> &str {
        match self.place(key).map(|place| &self.values[place]) {
            Some(Value::Text(text)) => text,
            _ => "",
        }
    }

    fn colour(&self, key: &str) -> Result<[u8; 3], String> {
        let text = self.text(key);
        super::replace::parse(text).ok_or_else(|| format!("{text} is no colour."))
    }

    /// The words of the choice made.
    fn chosen(&self, key: &str) -> &'static str {
        let options = match self.place(key).map(|place| &self.kind.fields[place].what) {
            Some(What::Choice(options)) => *options,
            _ => &[],
        };
        usize::try_from(self.number(key))
            .ok()
            .and_then(|at| options.get(at).copied())
            .unwrap_or_default()
    }

    /// The value of the field at `place`.
    pub fn value(&self, place: usize) -> Option<&Value> {
        self.values.get(place)
    }

    /// Sets the field at `place`, within its range; what does not fit it changes nothing.
    pub fn set(&mut self, place: usize, value: Value) {
        let Some(field) = self.kind.fields.get(place) else {
            return;
        };
        let value = match (&field.what, value) {
            (What::Number { least, most, .. }, Value::Number(n)) => {
                Value::Number(n.clamp(*least, *most))
            }
            (What::Choice(options), Value::Number(n))
                if usize::try_from(n).is_ok_and(|n| n < options.len()) =>
            {
                Value::Number(n)
            }
            (What::Tick(_), Value::Number(n)) => Value::Number(i32::from(n != 0)),
            (What::Colour(_), Value::Text(text)) => {
                let Some(colour) = super::replace::parse(&text) else {
                    return;
                };
                Value::Text(super::replace::hex(colour))
            }
            (What::Text(..), Value::Text(text)) => {
                Value::Text(text.chars().take(LONGEST).collect())
            }
            _ => return,
        };
        self.values[place] = value;
    }

    /// Sets the field of this name.
    pub fn set_named(&mut self, key: &str, value: Value) {
        if let Some(place) = self.place(key) {
            self.set(place, value);
        }
    }

    /// The step's settings in a few words.
    pub fn says(&self) -> String {
        (self.kind.says)(self)
    }
}

/// A photo as a chain leaves it.
#[derive(Debug)]
pub struct Done {
    pub image: DynamicImage,
    /// The size of the whole photo, of which `image` may be a reduced copy.
    pub size: (u32, u32),
    /// The resolution set on the way.
    pub dpi: Option<u16>,
    /// The photo was turned by a quarter an odd number of times.
    pub turned: bool,
    /// Its pixels are not those of the file.
    pub changed: bool,
}

/// The steps many photos go through, in this order, and what is written of each.
#[derive(Clone, Debug, PartialEq)]
pub struct Chain {
    pub acts: Vec<Act>,
    pub output: Act,
}

impl Default for Chain {
    fn default() -> Self {
        Self {
            acts: Vec::new(),
            output: Act::new(&OUTPUT),
        }
    }
}

impl Chain {
    /// Takes a photo through the steps that are on. `full` is the whole photo's size; a reduced
    /// copy is kept within `limit`. `goes_on` is asked before each step, and ends it when it
    /// says no.
    pub fn run(
        &self,
        image: DynamicImage,
        full: (u32, u32),
        limit: Option<(u32, u32)>,
        about: &About<'_>,
        goes_on: &dyn Fn() -> bool,
    ) -> Result<Done, String> {
        let mut done = Done {
            image,
            size: full,
            dpi: None,
            turned: false,
            changed: false,
        };
        for act in self.acts.iter().filter(|act| act.on) {
            if !goes_on() {
                return Err("Stopped.".into());
            }
            let now = Now {
                image: &done.image,
                full: done.size,
                about,
            };
            let named = |error: String| format!("{}: {error}", act.kind.title);
            for step in (act.kind.make)(act, &now).map_err(named)? {
                use super::edit::Turn;
                match &step {
                    Step::Resolution(dpi) => {
                        done.dpi = Some(*dpi);
                        continue;
                    }
                    Step::Turn(Turn::Left | Turn::Right) => {
                        done.turned = !done.turned;
                    }
                    _ => {}
                }
                done.image = step
                    .apply(&done.image, done.size, limit)
                    .map_err(|error| format!("{}: {error}", act.kind.title))?;
                done.size = step.size(done.size);
                done.changed = true;
            }
        }
        Ok(done)
    }
}

/// A step that breaks, for the tests of what then goes on.
#[cfg(test)]
pub static BROKEN: Kind = Kind {
    name: "broken",
    title: "Broken",
    fields: &[],
    says: |_| String::new(),
    make: |_, _| panic!("a step that breaks"),
};

/// The choices of `Behind` a step offers, with its colour.
fn behind(act: &Act) -> Result<Behind, String> {
    Ok(match act.chosen("behind") {
        "Clear" => Behind::Clear,
        "The photo, blurred" => Behind::Blurred,
        _ => Behind::Colour(act.colour("colour")?),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn about<'a>() -> About<'a> {
        About {
            words: &|text| text.replace("{n}", "7"),
            font: &|| Err("no font here".into()),
            subject: &|_, photo| {
                Ok(GrayImage::from_pixel(
                    photo.width(),
                    photo.height(),
                    image::Luma([255]),
                ))
            },
        }
    }

    fn act(name: &str, values: &[(&str, Value)]) -> Act {
        let mut act = Act::new(kind(name).unwrap());
        for (key, value) in values {
            act.set_named(key, value.clone());
        }
        act
    }

    fn photo(width: u32, height: u32) -> DynamicImage {
        DynamicImage::ImageRgb8(RgbImage::from_fn(width, height, |x, y| {
            image::Rgb([(x % 256) as u8, (y % 256) as u8, 90])
        }))
    }

    fn run(acts: Vec<Act>, image: DynamicImage) -> Done {
        let full = (image.width(), image.height());
        let chain = Chain {
            acts,
            ..Chain::default()
        };
        chain.run(image, full, None, &about(), &|| true).unwrap()
    }

    #[test]
    fn every_kind_has_its_own_name_and_works_as_added() {
        let mut names: Vec<_> = KINDS.iter().map(|kind| kind.name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), KINDS.len());
        for kind in KINDS {
            let mut keys: Vec<_> = kind.fields.iter().map(|field| field.key).collect();
            keys.sort_unstable();
            keys.dedup();
            assert_eq!(keys.len(), kind.fields.len(), "{}", kind.name);
            let act = Act::new(kind);
            assert!(act.says().len() < 60, "{}: {}", kind.name, act.says());
            if kind.name == "text" {
                continue;
            }
            let done = run(vec![act], photo(120, 80));
            assert_eq!(
                (done.image.width(), done.image.height()),
                done.size,
                "{}",
                kind.name
            );
        }
    }

    #[test]
    fn the_steps_go_in_their_order_and_one_turned_off_is_passed() {
        let turn = act("turn", &[]);
        let small = act(
            "size",
            &[("how", Value::Number(1)), ("side", Value::Number(40))],
        );
        let done = run(vec![turn.clone(), small.clone()], photo(200, 100));
        assert_eq!(done.size, (40, 80));
        assert!(done.turned && done.changed);
        let mut off = turn.clone();
        off.on = false;
        let done = run(vec![off, small], photo(200, 100));
        assert_eq!(done.size, (80, 40));
        assert!(!done.turned);
        let done = run(vec![turn.clone(), turn], photo(200, 100));
        assert_eq!((done.size, done.turned), ((200, 100), false));
    }

    #[test]
    fn a_reduced_copy_has_the_whole_photos_size_and_its_own_shape() {
        let acts = || {
            vec![
                act(
                    "canvas",
                    &[("shape", Value::Number(0)), ("how", Value::Number(1))],
                ),
                act("frame", &[("width", Value::Number(100))]),
                act("size", &[("side", Value::Number(3000))]),
            ]
        };
        let chain = Chain {
            acts: acts(),
            ..Chain::default()
        };
        let whole = chain
            .run(photo(4000, 3000), (4000, 3000), None, &about(), &|| true)
            .unwrap();
        let small = chain
            .run(
                photo(400, 300),
                (4000, 3000),
                Some((400, 300)),
                &about(),
                &|| true,
            )
            .unwrap();
        assert_eq!(whole.size, small.size);
        assert_eq!((whole.image.width(), whole.image.height()), whole.size);
        assert!(small.image.width() <= 400 && small.image.height() <= 300);
        let shape = |image: &DynamicImage| f64::from(image.width()) / f64::from(image.height());
        assert!((shape(&whole.image) - shape(&small.image)).abs() < 0.02);
    }

    #[test]
    fn a_photo_only_gets_smaller_unless_it_may_grow() {
        let small = act("size", &[("side", Value::Number(3000))]);
        let done = run(vec![small.clone()], photo(200, 100));
        assert_eq!((done.size, done.changed), ((200, 100), false));
        let mut grown = small;
        grown.set_named("grow", Value::Number(1));
        grown.set_named("side", Value::Number(400));
        assert_eq!(run(vec![grown], photo(200, 100)).size, (400, 200));
    }

    #[test]
    fn a_shape_is_cut_or_filled() {
        let shape = |how| {
            act(
                "canvas",
                &[("shape", Value::Number(0)), ("how", Value::Number(how))],
            )
        };
        assert_eq!(run(vec![shape(0)], photo(300, 200)).size, (200, 200));
        assert_eq!(run(vec![shape(1)], photo(300, 200)).size, (300, 300));
        // A photo of that shape stays as it is.
        assert!(!run(vec![shape(1)], photo(300, 300)).changed);
    }

    #[test]
    fn settings_stay_in_their_range() {
        let mut size = act("size", &[("side", Value::Number(1))]);
        assert_eq!(size.number("side"), 16);
        size.set_named("how", Value::Number(99));
        assert_eq!(size.number("how"), 0);
        let mut frame = act("frame", &[("colour", Value::Text("12, 34, 56".into()))]);
        assert_eq!(frame.text("colour"), "#0C2238");
        frame.set_named("colour", Value::Text("no colour".into()));
        assert_eq!(frame.text("colour"), "#0C2238");
    }

    #[test]
    fn a_chain_told_to_stop_stops_and_a_failure_names_its_step() {
        let chain = Chain {
            acts: vec![Act::new(kind("turn").unwrap())],
            ..Chain::default()
        };
        assert!(
            chain
                .run(photo(9, 9), (9, 9), None, &about(), &|| false)
                .is_err()
        );
        let text = Chain {
            acts: vec![act("text", &[("text", Value::Text("hello".into()))])],
            ..Chain::default()
        };
        let why = text
            .run(photo(9, 9), (9, 9), None, &about(), &|| true)
            .unwrap_err();
        assert_eq!(why, "Text or watermark: no font here");
    }
}
