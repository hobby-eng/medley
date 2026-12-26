//! A non-destructive edit: steps applied to the untouched source, with undo and redo. The same
//! steps render the full photo for saving and a reduced copy for the live preview.

use super::curves::{self, Curve};
use super::draw::{self, Stroke};
use super::edit::{self, Adjust, Area, Axis, Behind, Channel, Filter, Levels, Order, Turn};
use super::effects::{self, Effect};
use super::perspective::{self, Quad};
use super::replace::{self, Replace};
use super::select::{self, Selection};
use super::text::{self, TextMark};
use image::{DynamicImage, imageops::FilterType};

/// The most steps one recipe keeps; every render replays them all.
pub const MAX_STEPS: usize = 200;

/// One edit.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    /// Turn by quarter or half turns.
    Turn(Turn),
    /// Mirror.
    Flip(Axis),
    /// Keep an area.
    Crop(Area),
    /// Scale to an exact size in pixels of the full photo.
    Resize(u32, u32),
    /// Colour and detail settings.
    Adjust(Adjust),
    /// Neutralise red pixels inside an area.
    RedEye(Area),
    /// Stretch each colour channel.
    AutoLevel,
    /// A colour filter such as black and white.
    Filter(Filter),
    /// The colour channels in a new order.
    Swap(Order),
    /// One channel as a grey image.
    Extract(Channel),
    /// Transparency laid on a colour, red, green and blue.
    Flatten([u8; 3]),
    /// An effect at a strength and a size, each from 1 to 100.
    Effect(Effect, u8, u8),
    /// Levels for all colour channels or one.
    Levels(Levels),
    /// One colour and its near shades replaced by another.
    Replace(Replace),
    /// The resolution a saved copy records, in dots per inch; the pixels stay as they are.
    Resolution(u16),
    /// A tone curve for all colour channels or one.
    Curves(Curve),
    /// A turn by tenths of a degree, clockwise when positive, cut to the largest area inside.
    Straighten(i16),
    /// A turn by tenths of a degree, clockwise when positive, with nothing cut off; the corners
    /// show what is behind.
    TurnWhole(i16, Behind),
    /// Room round the photo: pixels of the full photo at its left, top, right and bottom.
    Pad([u32; 4], Behind),
    /// The shape inside four corners stretched into a straight rectangle.
    Perspective(Quad),
    /// A line of text laid on the photo.
    Text(std::sync::Arc<TextMark>),
    /// Lines read on the photo written over in other words, as translated.
    #[cfg(all(feature = "ocr", feature = "translate"))]
    Lines(std::sync::Arc<text::Overlay>),
    /// A stroke of the Draw tool.
    Draw(std::sync::Arc<Stroke>),
    /// Strokes drawn earlier, by their step's place, changed or taken away: each drawn in its
    /// own place as it is now, or not at all. Undo takes the change back.
    Restroke(std::sync::Arc<Vec<(usize, Option<std::sync::Arc<Stroke>>)>>),
    /// Only the selection kept, the rest transparent; trimmed to it when true.
    CutOut(std::sync::Arc<Selection>, bool),
    /// A colour laid over the selection.
    Fill(std::sync::Arc<Selection>, [u8; 3]),
    /// The selection blurred or turned into squares, at a strength from 1 to 100.
    Hide(std::sync::Arc<Selection>, select::Hide, u8),
}

impl Step {
    /// Whether the step moves the photo's pixels about: a turn, flip, crop, size, straightening,
    /// room round it, perspective or cut-out. Strokes drawn before it are part of the photo.
    pub fn moves_pixels(&self) -> bool {
        matches!(
            self,
            Step::Turn(_)
                | Step::Flip(_)
                | Step::Crop(_)
                | Step::Resize(..)
                | Step::Straighten(_)
                | Step::TurnWhole(..)
                | Step::Pad(..)
                | Step::Perspective(_)
                | Step::CutOut(..)
        )
    }

    /// The full photo's size after this step, given its size before.
    pub fn size(&self, (width, height): (u32, u32)) -> (u32, u32) {
        match self {
            Step::Turn(Turn::Right | Turn::Left) => (height, width),
            Step::Crop(area) => {
                let rect = area.pixels(width, height);
                (rect.w, rect.h)
            }
            Step::Resize(w, h) => (*w, *h),
            Step::Straighten(tenths) => edit::straightened_size(width, height, *tenths),
            Step::TurnWhole(tenths, _) => edit::turned_size(width, height, *tenths),
            Step::Pad([left, top, right, bottom], _) => (
                width.saturating_add(*left).saturating_add(*right),
                height.saturating_add(*top).saturating_add(*bottom),
            ),
            Step::Perspective(quad) => quad.size(width, height),
            Step::CutOut(selection, true) => {
                let (_, _, w, h) = selection.trim_box(width, height);
                (w, h)
            }
            _ => (width, height),
        }
    }

    /// Applies the step. `full` is the size of the full photo before the step; a reduced copy is
    /// resized in proportion and kept within `limit`.
    pub(crate) fn apply(
        &self,
        image: &DynamicImage,
        full: (u32, u32),
        limit: Option<(u32, u32)>,
    ) -> Result<DynamicImage, String> {
        Ok(match self {
            Step::Turn(turn) => edit::turn(image, *turn),
            Step::Flip(axis) => edit::flip(image, *axis),
            Step::Crop(area) => edit::crop(image, *area),
            Step::Resize(w, h) => match limit {
                None => edit::resize(image, *w, *h)?,
                Some(limit) => {
                    let copy = (image.width(), image.height());
                    let (width, height) = copy_size((*w, *h), copy, full, limit);
                    image.resize_exact(width, height, FilterType::Triangle)
                }
            },
            Step::Adjust(settings) => edit::adjust_copy(image, *settings, full.0),
            Step::RedEye(area) => edit::red_eye(image, *area),
            Step::AutoLevel => edit::auto_level(image),
            Step::Filter(filter) => edit::filter(image, *filter),
            Step::Swap(order) => edit::swap(image, *order),
            Step::Extract(channel) => edit::extract(image, *channel),
            Step::Flatten(background) => edit::flatten(image, *background),
            Step::Effect(effect, strength, size) => {
                effects::checked(image, *effect, *strength, *size)?
            }
            Step::Levels(settings) => edit::levels(image, *settings),
            Step::Replace(settings) => replace::replace(image, *settings),
            Step::Resolution(_) => image.clone(),
            Step::Curves(curve) => curves::curves(image, *curve),
            Step::Straighten(tenths) => edit::straighten(image, *tenths),
            Step::TurnWhole(tenths, behind) => {
                edit::check_room(self.size(full))?;
                within(edit::turn_whole(image, *tenths, *behind)?, limit)
            }
            Step::Pad([left, top, right, bottom], behind) => {
                edit::check_room(self.size(full))?;
                let across = |side: u32| edit::scaled_to(side, full.0, image.width());
                let down = |side: u32| edit::scaled_to(side, full.1, image.height());
                let sides = [across(*left), down(*top), across(*right), down(*bottom)];
                within(edit::pad(image, sides, *behind)?, limit)
            }
            Step::Perspective(quad) => perspective::correct(image, *quad),
            Step::Text(mark) => text::draw(image, mark),
            #[cfg(all(feature = "ocr", feature = "translate"))]
            Step::Lines(overlay) => overlay.draw(image),
            Step::Draw(stroke) => draw::draw(image, stroke),
            // The changed strokes are drawn in their own places.
            Step::Restroke(_) => image.clone(),
            Step::CutOut(selection, trim) => select::cut_out(image, selection, *trim),
            Step::Fill(selection, colour) => select::fill(image, selection, *colour),
            Step::Hide(selection, how, strength) => select::hide(image, selection, *how, *strength),
        })
    }
}

/// The size a reduced copy of a `full`-size photo takes as the photo becomes `to`: that size
/// itself, but within `limit`, and no larger than what the copy holds, which grows only where
/// the photo does.
fn copy_size(to: (u32, u32), copy: (u32, u32), full: (u32, u32), limit: (u32, u32)) -> (u32, u32) {
    let share = |to: u32, copy: u32, full: u32, limit: u32| {
        let grown = (f64::from(to) / f64::from(full.max(1))).max(1.0);
        (f64::from(copy) * grown).min(f64::from(limit)) / f64::from(to.max(1))
    };
    let share = share(to.0, copy.0, full.0, limit.0)
        .min(share(to.1, copy.1, full.1, limit.1))
        .min(1.0);
    let side = |to: u32| {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "at most the side itself"
        )]
        let side = (f64::from(to) * share).round() as u32;
        side.max(1)
    };
    (side(to.0), side(to.1))
}

/// A reduced copy made smaller where it outgrew its `limit`.
fn within(image: DynamicImage, limit: Option<(u32, u32)>) -> DynamicImage {
    match limit {
        Some((width, height)) if image.width() > width || image.height() > height => {
            image.thumbnail(width, height)
        }
        _ => image,
    }
}

/// The steps of one photo's edit and the steps undone since the last new step.
#[derive(Clone, Debug, Default)]
pub struct Recipe {
    steps: Vec<Step>,
    undone: Vec<Step>,
}

impl Recipe {
    /// Adds a step. A new step ends the redo history.
    pub fn push(&mut self, step: Step) -> Result<(), String> {
        if self.steps.len() >= MAX_STEPS {
            return Err(format!(
                "An edit keeps at most {MAX_STEPS} steps. Save a copy and edit that copy."
            ));
        }
        if let Step::Resize(w, h) = step {
            edit::check_size(w, h)?;
        }
        if let Step::Adjust(settings) = step
            && settings.is_neutral()
        {
            return Ok(());
        }
        self.steps.push(step);
        self.undone.clear();
        Ok(())
    }

    /// Takes back the last step; false when there is none.
    pub fn undo(&mut self) -> bool {
        let Some(step) = self.steps.pop() else {
            return false;
        };
        self.undone.push(step);
        true
    }

    /// Puts back the last step taken back; false when there is none.
    pub fn redo(&mut self) -> bool {
        let Some(step) = self.undone.pop() else {
            return false;
        };
        self.steps.push(step);
        true
    }

    /// Takes back every step; redo puts them back one by one.
    pub fn reset(&mut self) -> bool {
        let any = !self.steps.is_empty();
        while self.undo() {}
        any
    }

    /// Forgets every step and the redo history.
    pub fn clear(&mut self) {
        self.steps.clear();
        self.undone.clear();
    }

    /// The steps in force.
    pub fn len(&self) -> usize {
        self.steps.len()
    }

    /// Whether the steps turn the photo by a quarter, an odd number of times, so that a
    /// resolution of different width and height swaps.
    pub fn turned(&self) -> bool {
        let quarters = self
            .steps
            .iter()
            .filter(|step| matches!(step, Step::Turn(Turn::Right | Turn::Left)))
            .count();
        quarters % 2 == 1
    }

    /// The resolution the last Set DPI step in force gives, if any.
    pub fn resolution(&self) -> Option<u16> {
        self.steps.iter().rev().find_map(|step| match step {
            Step::Resolution(dpi) => Some(*dpi),
            _ => None,
        })
    }

    /// True when no step is in force.
    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }

    /// True when a step can be put back.
    pub fn can_redo(&self) -> bool {
        !self.undone.is_empty()
    }

    /// The steps that move the photo's pixels about, in order: while they are the same, a place
    /// found on the photo as edited is where it was.
    #[cfg(feature = "subject")]
    pub fn movers(&self) -> Vec<Step> {
        self.steps
            .iter()
            .filter(|step| step.moves_pixels())
            .cloned()
            .collect()
    }

    /// Whether a step moved the photo's pixels about, so that places found in the file are
    /// elsewhere now.
    #[cfg(all(feature = "ocr", feature = "translate"))]
    pub fn moved(&self) -> bool {
        self.steps.iter().any(Step::moves_pixels)
    }

    /// The full photo's size after every step.
    pub fn size(&self, source: (u32, u32)) -> (u32, u32) {
        self.steps.iter().fold(source, |size, step| step.size(size))
    }

    /// The full photo with every step.
    pub fn render(&self, source: &DynamicImage) -> Result<DynamicImage, String> {
        self.replay(source, (source.width(), source.height()), None)
    }

    /// A reduced copy of a `full`-size source with every step, kept within `limit`.
    pub fn preview(
        &self,
        copy: &DynamicImage,
        full: (u32, u32),
        limit: (u32, u32),
    ) -> Result<DynamicImage, String> {
        self.replay(copy, full, Some(limit))
    }

    fn replay(
        &self,
        image: &DynamicImage,
        full: (u32, u32),
        limit: Option<(u32, u32)>,
    ) -> Result<DynamicImage, String> {
        let mut image = image.clone();
        let mut size = full;
        let restroked = self.restroked();
        for (place, step) in self.steps.iter().enumerate() {
            // Set DPI and a change of strokes paint nothing in their own place.
            if matches!(step, Step::Resolution(_) | Step::Restroke(_)) {
                continue;
            }
            match (step, restroked.get(&place)) {
                (Step::Draw(_), Some(None)) => {}
                (Step::Draw(_), Some(Some(stroke))) => image = draw::draw(&image, stroke),
                _ => image = step.apply(&image, size, limit)?,
            }
            size = step.size(size);
        }
        Ok(image)
    }

    /// Each stroke changed by a later step, by its step's place: as it is now, or gone.
    fn restroked(&self) -> std::collections::HashMap<usize, Option<std::sync::Arc<Stroke>>> {
        let mut changed = std::collections::HashMap::new();
        for step in &self.steps {
            if let Step::Restroke(changes) = step {
                for (place, stroke) in changes.iter() {
                    changed.insert(*place, stroke.clone());
                }
            }
        }
        changed
    }

    /// The strokes that are still objects, by their step's place, as they are now: those drawn
    /// after the last step that moved the photo's pixels about (a turn, flip, crop, size,
    /// straightening, perspective or cut-out), whose points are still in the photo's place.
    pub fn strokes(&self) -> Vec<(usize, std::sync::Arc<Stroke>)> {
        let after = self
            .steps
            .iter()
            .rposition(Step::moves_pixels)
            .map_or(0, |place| place + 1);
        let restroked = self.restroked();
        self.steps
            .iter()
            .enumerate()
            .skip(after)
            .filter_map(|(place, step)| match (step, restroked.get(&place)) {
                (Step::Draw(_), Some(Some(stroke))) => Some((place, stroke.clone())),
                (Step::Draw(_), Some(None)) => None,
                (Step::Draw(stroke), None) => Some((place, stroke.clone())),
                _ => None,
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::edit::Rect;
    use image::{GenericImageView, Rgb, RgbImage};

    fn photo() -> DynamicImage {
        DynamicImage::ImageRgb8(RgbImage::from_fn(120, 80, |x, y| {
            Rgb([(x * 2) as u8, (y * 3) as u8, 100])
        }))
    }

    #[test]
    fn undo_redo_and_reset_follow_the_steps() {
        let source = (120, 80);
        let mut recipe = Recipe::default();
        assert!(!recipe.undo() && !recipe.redo() && !recipe.reset());
        recipe.push(Step::Turn(Turn::Right)).unwrap();
        recipe.push(Step::Resize(40, 60)).unwrap();
        assert_eq!(recipe.size(source), (40, 60));
        assert!(recipe.undo());
        assert_eq!(recipe.size(source), (80, 120));
        assert!(recipe.can_redo());
        assert!(recipe.redo());
        assert_eq!(recipe.size(source), (40, 60));
        assert!(recipe.reset());
        assert!(recipe.is_empty());
        assert!(recipe.redo() && recipe.redo() && !recipe.redo());
        assert_eq!(recipe.len(), 2);
        recipe.undo();
        recipe.push(Step::Flip(Axis::Vertical)).unwrap();
        assert!(!recipe.can_redo(), "a new step ends the redo history");
        recipe.clear();
        assert!(recipe.is_empty() && !recipe.can_redo());
    }

    #[test]
    fn rendered_size_matches_the_planned_size() {
        let source = photo();
        let full = (120, 80);
        let area = Area::from_pixels(
            Rect {
                x: 10,
                y: 5,
                w: 50,
                h: 40,
            },
            80,
            120,
        )
        .unwrap();
        let mut recipe = Recipe::default();
        for step in [
            Step::Turn(Turn::Left),
            Step::Crop(area),
            Step::Adjust(Adjust {
                brightness: 20,
                ..Adjust::default()
            }),
            Step::RedEye(area),
            Step::AutoLevel,
            Step::Flip(Axis::Horizontal),
            Step::Resize(25, 20),
            Step::Turn(Turn::Half),
        ] {
            recipe.push(step).unwrap();
        }
        let rendered = recipe.render(&source).unwrap();
        assert_eq!(rendered.dimensions(), recipe.size(full));
        assert_eq!(rendered.dimensions(), (25, 20));
        let copy = source.thumbnail(60, 40);
        let preview = recipe.preview(&copy, full, (60, 40)).unwrap();
        assert!(preview.width() <= 60 && preview.height() <= 40);
        assert_eq!(source.dimensions(), full, "the source stays untouched");
    }

    #[test]
    fn invalid_steps_are_refused_and_neutral_settings_are_skipped() {
        let mut recipe = Recipe::default();
        assert!(recipe.push(Step::Resize(0, 10)).is_err());
        assert!(recipe.push(Step::Resize(20_000, 10)).is_err());
        recipe.push(Step::Adjust(Adjust::default())).unwrap();
        assert!(recipe.is_empty());
        for _ in 0..MAX_STEPS {
            recipe.push(Step::AutoLevel).unwrap();
        }
        assert!(recipe.push(Step::AutoLevel).is_err());
    }

    #[test]
    fn preview_resize_scales_with_the_copy() {
        let mut recipe = Recipe::default();
        recipe.push(Step::Resize(60, 40)).unwrap();
        let copy = photo().thumbnail(30, 20);
        let preview = recipe.preview(&copy, (120, 80), (100, 100)).unwrap();
        assert_eq!(preview.dimensions(), (30, 20), "as much as the copy holds");
        // Smaller than the copy, it is shown as the file has it.
        let small = Step::Resize(12, 8);
        let tiny = small.apply(&copy, (120, 80), Some((100, 100))).unwrap();
        assert_eq!(tiny.dimensions(), (12, 8));
        recipe.push(Step::Resize(1200, 800)).unwrap();
        let grown = recipe.preview(&copy, (120, 80), (100, 100)).unwrap();
        assert_eq!(grown.dimensions(), (100, 67));
        // One axis alone.
        assert_eq!(
            copy_size((300, 4000), (1600, 1067), (6000, 4000), (1600, 1200)),
            (80, 1067)
        );
        assert_eq!(
            copy_size((400, 320), (100, 80), (100, 80), (1600, 1200)),
            (400, 320)
        );
    }

    #[test]
    fn what_would_be_too_large_as_a_file_is_refused_on_the_copy_too() {
        let room = Step::Pad([4500; 4], Behind::Clear);
        let copy = photo();
        assert!(room.apply(&copy, (9000, 6000), Some((1600, 1200))).is_err());
        assert!(room.apply(&copy, (900, 600), Some((1600, 1200))).is_ok());
    }
}
