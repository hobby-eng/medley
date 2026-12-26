//! The subject of the photo as the Select tool has it: found by a model on the photo as edited,
//! mended by outlines drawn on it, and shown by a tint over what is not chosen. A step that moves
//! the photo's pixels lets it go, as it would lie elsewhere then.
use super::super::io::{Event, send};
use super::{Outlined, Session};
use crate::media::{
    recipe::Step,
    select::{Found, Outline, Selection},
    subject::Finder,
};
use image::{GrayImage, Rgb, RgbImage};
use slint::{Rgba8Pixel, SharedPixelBuffer};
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

/// How often the subject can be mended and each mending taken back.
const MOST_MENDINGS: usize = 40;
/// The tint over what is not chosen, and how strong it is where nothing is, of 255.
const TINT: Rgb<u8> = Rgb([230, 30, 60]);
const TINTED: u32 = 150;

/// A search as the window offers it: the model that looks, and whether it may be fetched first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) struct Search {
    pub finder: Finder,
    pub fetching: bool,
}

/// What the window asks about the subject.
#[derive(Clone, Debug, PartialEq)]
pub(in super::super) enum Asked {
    /// The photo as edited now, for this search.
    Look(Search),
    /// What the model found on the photo handed over with this number.
    Found(u64, GrayImage),
    /// The outline drawn is added, or taken away.
    Mend(Outlined, bool),
    /// The last mending is taken back.
    Back,
    /// The soft edge, in thousandths of the shorter side, and whether the outside is chosen.
    Shade(u16, bool),
    Forget,
}

/// What the window hears of the subject.
pub(in super::super) enum Told {
    /// The photo for this search, and the number to give back with what it finds.
    Photo(Search, u64, RgbImage),
    /// The tint over what is not chosen, and whether a mending can be taken back; none without
    /// a subject.
    Shade(Option<(SharedPixelBuffer<Rgba8Pixel>, bool)>),
    /// Why what was found is not the selection.
    Refused(String),
}

/// The number of the last photo handed over; each has its own, whichever photo, frame or edit it
/// is of.
static HANDED: AtomicU64 = AtomicU64::new(0);

/// The subject as it is now.
#[derive(Default)]
pub(super) struct Kept {
    /// The subject found and what each mending made of it, the newest last.
    masks: Vec<Arc<Found>>,
    /// The steps that had moved the photo's pixels when it was found.
    moved: Vec<Step>,
    /// The number of the photo a model looks at now, and the steps that had moved its pixels.
    asked: Option<(u64, Vec<Step>)>,
    feather: u16,
    invert: bool,
}

impl Kept {
    /// The subject as a selection.
    pub fn selection(&self, feather: u16, invert: bool) -> Option<Selection> {
        self.masks.last().map(|found| Selection {
            outline: Outline::Found(found.clone()),
            feather,
            invert,
        })
    }
}

impl Session {
    pub(super) fn subject(
        &mut self,
        asked: Asked,
        events: &std::sync::mpsc::Sender<Event>,
    ) -> Result<(), String> {
        match asked {
            Asked::Look(search) => {
                let number = HANDED.fetch_add(1, Ordering::Relaxed) + 1;
                self.found.asked = Some((number, self.recipe.movers()));
                let told = Told::Photo(search, number, self.shown.to_rgb8());
                return send(events, Event::Subject(self.generation, told));
            }
            Asked::Found(number, mask) => {
                // Another search began since, or this is another page of the file.
                let Some((_, moved)) = self.found.asked.take_if(|(asked, _)| *asked == number)
                else {
                    return Ok(());
                };
                let refused = |why: &str| {
                    let told = Told::Refused(why.into());
                    send(events, Event::Subject(self.generation, told))
                };
                if moved != self.recipe.movers() {
                    return refused(
                        "The photo was cut or turned meanwhile; find the subject again.",
                    );
                }
                let Some(found) = Found::new(mask) else {
                    return refused("No subject was found in this photo.");
                };
                self.found.masks = vec![Arc::new(found)];
                self.found.moved = moved;
            }
            Asked::Mend(outlined, add) => {
                let drawn = self.selection(&outlined)?;
                let last = self.found.masks.last().ok_or("Find the subject first.")?;
                let mended = last
                    .mended(&drawn, add)
                    .ok_or("Nothing would be left of the selection.")?;
                if self.found.masks.len() > MOST_MENDINGS {
                    self.found.masks.remove(0);
                }
                self.found.masks.push(Arc::new(mended));
            }
            Asked::Back => {
                if self.found.masks.len() > 1 {
                    self.found.masks.pop();
                }
            }
            Asked::Shade(feather, invert) => {
                (self.found.feather, self.found.invert) = (feather, invert);
                // Nothing is shown before a subject is found.
                if self.found.masks.is_empty() {
                    return Ok(());
                }
            }
            Asked::Forget => self.found.masks.clear(),
        }
        self.shade(events)
    }

    /// Lets the subject go when the photo's pixels have moved since it was found.
    pub(super) fn keep_subject(
        &mut self,
        events: &std::sync::mpsc::Sender<Event>,
    ) -> Result<(), String> {
        if self.found.masks.is_empty() || self.found.moved == self.recipe.movers() {
            return Ok(());
        }
        self.found.masks.clear();
        self.shade(events)
    }

    fn shade(&self, events: &std::sync::mpsc::Sender<Event>) -> Result<(), String> {
        let shade = self
            .found
            .selection(self.found.feather, self.found.invert)
            .map(|selection| {
                let mask = selection.mask(self.shown.width(), self.shown.height());
                (tint(&mask), self.found.masks.len() > 1)
            });
        send(events, Event::Subject(self.generation, Told::Shade(shade)))
    }
}

/// The tint, clear where `mask` chooses the photo.
fn tint(mask: &GrayImage) -> SharedPixelBuffer<Rgba8Pixel> {
    let mut out = SharedPixelBuffer::<Rgba8Pixel>::new(mask.width(), mask.height());
    let Rgb([r, g, b]) = TINT;
    for (pixel, part) in out.make_mut_slice().iter_mut().zip(mask.iter()) {
        let a = u8::try_from((255 - u32::from(*part)) * TINTED / 255).unwrap_or(u8::MAX);
        *pixel = Rgba8Pixel { r, g, b, a };
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::{Change, Use};
    use super::*;
    use crate::media::select::Kind;
    use image::{DynamicImage, Luma};
    use std::sync::mpsc::{Receiver, channel};

    fn session() -> Session {
        let photo = RgbImage::from_fn(200, 100, |x, _| Rgb([if x < 100 { 200 } else { 20 }; 3]));
        Session::new(
            4,
            "a photo.png".into(),
            Arc::default(),
            DynamicImage::ImageRgb8(photo),
        )
    }

    /// The left half, as a model saw it on a small copy.
    fn half() -> GrayImage {
        GrayImage::from_fn(20, 10, |x, _| Luma([if x < 10 { 255 } else { 0 }]))
    }

    fn outlined(kind: Kind, points: &[(u32, u32)]) -> Outlined {
        Outlined {
            kind,
            points: points.to_vec(),
            feather: 0,
            invert: false,
        }
    }

    const SEARCH: Search = Search {
        finder: Finder::Quick,
        fetching: false,
    };

    /// The photo handed over to look at, and its number.
    fn handed(heard: &Receiver<Event>) -> (u64, RgbImage) {
        heard
            .try_iter()
            .find_map(|event| match event {
                Event::Subject(4, Told::Photo(SEARCH, number, photo)) => Some((number, photo)),
                _ => None,
            })
            .expect("no photo to look at")
    }

    /// Whether what was found was refused.
    fn refused(heard: &Receiver<Event>) -> bool {
        heard
            .try_iter()
            .any(|event| matches!(event, Event::Subject(4, Told::Refused(_))))
    }

    /// Whether a subject shows after what was heard, and whether a mending can be taken back.
    fn shown(heard: &Receiver<Event>) -> Option<Option<bool>> {
        heard
            .try_iter()
            .filter_map(|event| match event {
                Event::Subject(4, Told::Shade(shade)) => Some(shade.map(|(_, back)| back)),
                _ => None,
            })
            .last()
    }

    #[test]
    fn a_subject_found_is_mended_taken_back_and_cut_out() {
        let (events, heard) = channel();
        let tone = AtomicU64::new(0);
        let mut session = session();
        let ask = |session: &mut Session, asked: Asked| {
            session.change(Change::Subject(asked), &tone, &events)
        };
        let corner = outlined(Kind::Rectangle, &[(0, 0), (50, 100)]);
        assert!(ask(&mut session, Asked::Mend(corner.clone(), false)).is_err());
        ask(&mut session, Asked::Look(SEARCH)).unwrap();
        let (first, photo) = handed(&heard);
        assert_eq!(photo.dimensions(), (200, 100));
        // A second search takes the place of the first, whose find comes too late.
        ask(&mut session, Asked::Look(SEARCH)).unwrap();
        let (number, _) = handed(&heard);
        ask(&mut session, Asked::Found(first, half())).unwrap();
        assert_eq!(shown(&heard), None);
        ask(&mut session, Asked::Found(number, half())).unwrap();
        assert_eq!(shown(&heard), Some(Some(false)));
        ask(&mut session, Asked::Mend(corner, false)).unwrap();
        assert_eq!(shown(&heard), Some(Some(true)));
        let found = outlined(Kind::Found, &[]);
        let part = session.selected_part(&found).unwrap();
        assert!((49..=56).contains(&part.width()), "{}", part.width());
        ask(&mut session, Asked::Back).unwrap();
        assert_eq!(shown(&heard), Some(Some(false)));
        // Colours change under it and leave it; Cut out moves the pixels, and it goes.
        let change = |session: &mut Session, change: Change| {
            session.change(change, &tone, &events).unwrap();
        };
        change(&mut session, Change::Step(5, [0; 4]));
        assert_eq!(shown(&heard), None);
        change(
            &mut session,
            Change::Select(found.clone(), Use::CutOut(true)),
        );
        assert_eq!(shown(&heard), Some(None));
        let status = session.status();
        assert!((99..=106).contains(&status.width), "{}", status.width);
        assert!(session.selected_part(&found).is_err());
    }

    #[test]
    fn a_subject_found_on_a_photo_turned_since_is_refused() {
        let (events, heard) = channel();
        let tone = AtomicU64::new(0);
        let mut session = session();
        let ask = |session: &mut Session, change: Change| {
            session.change(change, &tone, &events).unwrap();
        };
        let look = || Change::Subject(Asked::Look(SEARCH));
        let found = |number, mask| Change::Subject(Asked::Found(number, mask));
        ask(&mut session, look());
        let (number, _) = handed(&heard);
        ask(&mut session, Change::Step(0, [1, 0, 0, 0]));
        ask(&mut session, found(number, half()));
        assert!(refused(&heard));
        // Nothing in the photo, and what was found on another page of the file.
        ask(&mut session, look());
        let (number, _) = handed(&heard);
        ask(&mut session, found(number, GrayImage::new(9, 9)));
        assert!(refused(&heard));
        ask(&mut session, look());
        let (number, _) = handed(&heard);
        let mut page = super::tests::session();
        ask(&mut page, found(number, half()));
        assert!(heard.try_iter().next().is_none());
        assert!(page.selected_part(&outlined(Kind::Found, &[])).is_err());
    }

    #[test]
    fn the_tint_is_clear_over_what_is_chosen() {
        let shade = tint(&half());
        let pixels = shade.as_slice();
        assert_eq!(pixels[0].a, 0);
        assert_eq!(u32::from(pixels[19].a), TINTED);
    }
}
