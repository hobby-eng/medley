//! A non-destructive edit: steps applied to the untouched source, with undo and redo. The same
//! steps render the full photo for saving and a reduced copy for the live preview.

use super::curves::{self, Curve};
use super::draw::{self, Stroke};
use super::edit::{self, Adjust, Area, Axis, Channel, Filter, Levels, Order, Turn};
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
    /// The shape inside four corners stretched into a straight rectangle.
    Perspective(Quad),
    /// A line of text laid on the photo.
    Text(std::sync::Arc<TextMark>),
    /// A stroke of the Draw tool.
    Draw(std::sync::Arc<Stroke>),
    /// Only the selection kept, the rest transparent; trimmed to it when true.
    CutOut(std::sync::Arc<Selection>, bool),
    /// A colour laid over the selection.
    Fill(std::sync::Arc<Selection>, [u8; 3]),
}

impl Step {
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
    fn apply(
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
                Some((max_w, max_h)) => {
                    let side = |new: u32, copy: u32, whole: u32| {
                        edit::keep_ratio(whole.max(1), copy, new).clamp(1, edit::MAX_SIDE)
                    };
                    let width = side(*w, image.width(), full.0);
                    let height = side(*h, image.height(), full.1);
                    let resized = image.resize_exact(width, height, FilterType::Triangle);
                    if width > max_w || height > max_h {
                        resized.thumbnail(max_w, max_h)
                    } else {
                        resized
                    }
                }
            },
            Step::Adjust(settings) => edit::adjust(image, *settings),
            Step::RedEye(area) => edit::red_eye(image, *area),
            Step::AutoLevel => edit::auto_level(image),
            Step::Filter(filter) => edit::filter(image, *filter),
            Step::Swap(order) => edit::swap(image, *order),
            Step::Extract(channel) => edit::extract(image, *channel),
            Step::Flatten(background) => edit::flatten(image, *background),
            Step::Effect(effect, strength, size) => {
                if !effects::fits(image.width(), image.height()) {
                    return Err(format!(
                        "Effects work on photos of up to {} megapixels; resize the photo first.",
                        effects::MAX_PIXELS / 1_000_000
                    ));
                }
                effects::apply(image, *effect, *strength, *size)
            }
            Step::Levels(settings) => edit::levels(image, *settings),
            Step::Replace(settings) => replace::replace(image, *settings),
            Step::Resolution(_) => image.clone(),
            Step::Curves(curve) => curves::curves(image, *curve),
            Step::Straighten(tenths) => edit::straighten(image, *tenths),
            Step::Perspective(quad) => perspective::correct(image, *quad),
            Step::Text(mark) => text::draw(image, mark),
            Step::Draw(stroke) => draw::draw(image, stroke),
            Step::CutOut(selection, trim) => select::cut_out(image, selection, *trim),
            Step::Fill(selection, colour) => select::fill(image, selection, *colour),
        })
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
        for step in &self.steps {
            // Set DPI changes no pixel: nothing to copy.
            if matches!(step, Step::Resolution(_)) {
                continue;
            }
            image = step.apply(&image, size, limit)?;
            size = step.size(size);
        }
        Ok(image)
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
        assert_eq!(preview.dimensions(), (15, 10));
        recipe.push(Step::Resize(1200, 800)).unwrap();
        let grown = recipe.preview(&copy, (120, 80), (100, 100)).unwrap();
        assert!(grown.width() <= 100 && grown.height() <= 100);
    }
}
