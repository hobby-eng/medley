//! The selected photo's edit inside the image worker: the untouched source, its recipe and the
//! live preview. Saving renders the full photo; cleaning copies the original file without its
//! metadata. Both write new files only.

use super::export;
use super::io::{Event, pixels, send};
use crate::files;
use crate::media::{
    clean::{self, Choice},
    container,
    edit::{self, Adjust, Area, Axis, Channel, Filter, Levels, Order, Rect, Turn},
    effects::{self, Effect},
    recipe::{Recipe, Step},
};
use image::DynamicImage;
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

/// The largest preview the editor shows.
const PREVIEW: (u32, u32) = (1600, 1200);
/// The size of each effect's preview in the Effects tool.
const LOOK: (u32, u32) = (120, 90);

/// A change to the edit, as the window asks for it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Change {
    /// A step kind with its four numbers, as in the window's `edit-step` callback.
    Step(i32, [i32; 4]),
    /// Live colour settings and levels with their sequence number; older numbers are skipped.
    Tone(u64, Adjust, Levels),
    /// The live colour settings become a step.
    ApplyTone,
    /// The live levels become a step, after the live colour settings, as the preview shows them.
    ApplyLevels,
    /// The Levels tool opened or closed: whether a histogram follows each preview.
    Histogram(bool),
    Undo,
    Redo,
    /// Every step is taken back; redo puts them back.
    Reset,
    /// Every step and the redo history are dropped.
    Discard,
    /// Small previews of every effect on the photo as edited, for the Effects tool.
    Looks,
}

/// What the window shows about the edit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Status {
    pub width: u32,
    pub height: u32,
    pub steps: usize,
    pub undo: bool,
    pub redo: bool,
    /// The edited photo has transparency.
    pub alpha: bool,
}

/// How to write a new file, as the save dialog chose it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SaveRequest {
    /// 0 JPEG, 1 PNG, 2 WebP, 3 TIFF, 4 GIF, 5 BMP.
    pub format: i32,
    /// 0 best (a quality for JPEG), 1 a size limit, 2 percent smaller than the original file.
    pub mode: i32,
    pub value: i32,
    /// The size limit counts megabytes, else kilobytes.
    pub megabytes: bool,
    /// PNG: 0 fast, 1 balanced, 2 smallest.
    pub compression: i32,
    /// 0 original pixel size, 1 longest side, 2 percent.
    pub resize: i32,
    pub side: i32,
    pub percent: i32,
    pub keep_profile: bool,
}

impl SaveRequest {
    /// A size limit, a percentage smaller or a new pixel size: the copy is a small one.
    fn shrinks(&self) -> bool {
        self.mode > 0 || self.resize > 0
    }

    /// The output for a source file of `source` bytes; `bytes` give its colour profile.
    pub fn output(&self, source: u64, bytes: &[u8]) -> Result<export::Output, String> {
        let number =
            |value: i32| u32::try_from(value).map_err(|_| "A size is negative.".to_owned());
        let size = match self.resize {
            1 => export::PixelSize::LongestSide(number(self.side)?.clamp(16, edit::MAX_SIDE)),
            2 => export::PixelSize::Percent(number(self.percent)?.clamp(1, 400)),
            _ => export::PixelSize::Original,
        };
        let format = export::Format::from_index(self.format);
        Ok(export::Output {
            format,
            quality: if format == export::Format::Jpeg {
                export::quality(self.mode, self.value, self.megabytes, source)?
            } else {
                export::Quality::Fixed(100)
            },
            compression: self.compression,
            size,
            profile: if self.keep_profile {
                export::icc_profile(bytes)
            } else {
                None
            },
            limit: if format == export::Format::Jpeg {
                None
            } else {
                match export::quality(self.mode, self.value, self.megabytes, source)? {
                    export::Quality::MaxBytes(limit) => Some(limit),
                    export::Quality::Fixed(_) => None,
                }
            },
        })
    }
}

pub(super) struct Session {
    pub generation: u64,
    path: PathBuf,
    bytes: Arc<Vec<u8>>,
    source: DynamicImage,
    copy: DynamicImage,
    shown: DynamicImage,
    recipe: Recipe,
    tone: Adjust,
    levels: Levels,
    /// The Levels tool is open, so each preview sends its histogram.
    histogram: bool,
}

impl Session {
    /// A new edit of `source`, the decoded and upright file at `path`.
    pub fn new(generation: u64, path: PathBuf, bytes: Arc<Vec<u8>>, source: DynamicImage) -> Self {
        let copy = if source.width() > PREVIEW.0 || source.height() > PREVIEW.1 {
            source.thumbnail(PREVIEW.0, PREVIEW.1)
        } else {
            source.clone()
        };
        Self {
            generation,
            path,
            bytes,
            shown: copy.clone(),
            copy,
            source,
            recipe: Recipe::default(),
            tone: Adjust::default(),
            levels: Levels::default(),
            histogram: false,
        }
    }

    /// The file being edited.
    pub fn path(&self) -> &std::path::Path {
        &self.path
    }

    fn full(&self) -> (u32, u32) {
        (self.source.width(), self.source.height())
    }

    /// The edit as the window shows it.
    pub fn status(&self) -> Status {
        let (width, height) = self.recipe.size(self.full());
        Status {
            width,
            height,
            steps: self.recipe.len(),
            undo: !self.recipe.is_empty(),
            redo: self.recipe.can_redo(),
            alpha: self.shown.has_alpha(),
        }
    }

    /// Applies a change, then sends the new preview and status. A stale colour setting is
    /// skipped without a reply.
    pub fn change(
        &mut self,
        change: Change,
        latest_tone: &AtomicU64,
        events: &std::sync::mpsc::Sender<Event>,
    ) -> Result<(), String> {
        match change {
            Change::Looks => return self.looks(events),
            Change::Step(kind, values) => {
                let step = self.step(kind, values)?;
                self.recipe.push(step)?;
                self.replay()?;
            }
            Change::Tone(serial, tone, levels) => {
                if serial != latest_tone.load(Ordering::Relaxed) {
                    return Ok(());
                }
                self.tone = tone.clamped();
                self.levels = levels.clamped();
            }
            Change::ApplyLevels => {
                // The colour settings come first, as in the preview, so nothing jumps.
                let tone = std::mem::take(&mut self.tone);
                if !tone.is_neutral() {
                    self.recipe.push(Step::Adjust(tone))?;
                }
                let levels = std::mem::take(&mut self.levels);
                if !levels.is_neutral() {
                    self.recipe.push(Step::Levels(levels))?;
                }
                self.replay()?;
            }
            // Only opening the tool needs a new preview, for its first histogram.
            Change::Histogram(wanted) => {
                let opened = wanted && !self.histogram;
                self.histogram = wanted;
                if !opened {
                    return Ok(());
                }
            }
            Change::ApplyTone => {
                let tone = std::mem::take(&mut self.tone);
                self.recipe.push(Step::Adjust(tone))?;
                self.replay()?;
            }
            Change::Undo => {
                self.recipe.undo();
                self.replay()?;
            }
            Change::Redo => {
                self.recipe.redo();
                self.replay()?;
            }
            Change::Reset => {
                self.recipe.reset();
                self.tone = Adjust::default();
                self.levels = Levels::default();
                self.replay()?;
            }
            Change::Discard => {
                self.recipe.clear();
                self.tone = Adjust::default();
                self.levels = Levels::default();
                self.replay()?;
            }
        }
        self.show(events)
    }

    /// Each effect at full strength on a small copy of the photo as edited, in the tool's order.
    fn looks(&self, events: &std::sync::mpsc::Sender<Event>) -> Result<(), String> {
        let small = self.shown.thumbnail(LOOK.0, LOOK.1);
        let looks = effects::ALL
            .iter()
            .map(|&effect| {
                let done = effects::apply(&small, effect, 100);
                (effect.name(), pixels(&done, LOOK.0, LOOK.1))
            })
            .collect();
        send(events, Event::Looks(self.generation, looks))
    }

    fn replay(&mut self) -> Result<(), String> {
        self.shown = self.recipe.preview(&self.copy, self.full(), PREVIEW)?;
        Ok(())
    }

    fn show(&self, events: &std::sync::mpsc::Sender<Event>) -> Result<(), String> {
        let image = edit::adjust(&self.shown, self.tone);
        // The histogram Levels works on, while it is open: of the photo before the live levels.
        let counts = self
            .histogram
            .then(|| edit::histogram(&image, self.levels.channel));
        let image = edit::levels(&image, self.levels);
        send(
            events,
            Event::Preview(self.generation, pixels(&image, PREVIEW.0, PREVIEW.1), false),
        )?;
        send(events, Event::Edited(self.generation, self.status()))?;
        match counts {
            Some(counts) => send(
                events,
                Event::Histogram(self.generation, self.levels.channel, Box::new(counts)),
            ),
            None => Ok(()),
        }
    }

    /// The step the window's numbers stand for, with areas in pixels of the edited photo.
    fn step(&self, kind: i32, [a, b, c, d]: [i32; 4]) -> Result<Step, String> {
        let number =
            |value: i32| u32::try_from(value).map_err(|_| "A size or position is negative.");
        let (width, height) = self.recipe.size(self.full());
        let area = || -> Result<Area, String> {
            let rect = Rect {
                x: number(a)?,
                y: number(b)?,
                w: number(c)?,
                h: number(d)?,
            };
            Area::from_pixels(rect, width, height)
                .ok_or_else(|| "The area is outside the photo.".into())
        };
        Ok(match (kind, a) {
            (0, 1) => Step::Turn(Turn::Right),
            (0, 2) => Step::Turn(Turn::Half),
            (0, 3) => Step::Turn(Turn::Left),
            (1, 0) => Step::Flip(Axis::Horizontal),
            (1, 1) => Step::Flip(Axis::Vertical),
            (2, _) => Step::Crop(area()?),
            (3, _) => Step::Resize(number(a)?, number(b)?),
            (4, _) => Step::RedEye(area()?),
            (5, _) => Step::AutoLevel,
            (6, n) => Step::Filter(Filter::from_index(n).ok_or("This filter is not known.")?),
            (7, n) => Step::Swap(Order::from_index(n).ok_or("This order is not known.")?),
            (8, n) => Step::Extract(Channel::from_index(n).ok_or("This channel is not known.")?),
            (9, _) => Step::Flatten([a, b, c].map(|v| u8::try_from(v.clamp(0, 255)).unwrap_or(0))),
            (10, n) => Step::Effect(
                Effect::from_index(n).ok_or("This effect is not known.")?,
                u8::try_from(b.clamp(1, 100)).unwrap_or(100),
            ),
            _ => return Err("This edit is not known.".into()),
        })
    }

    /// Refuses to write when another photo was selected meanwhile.
    fn still_selected(&self, selection: &AtomicU64) -> Result<(), String> {
        if selection.load(Ordering::Relaxed) == self.generation {
            Ok(())
        } else {
            Err("Another photo was selected meanwhile. Nothing was saved.".into())
        }
    }

    /// The full photo with every step and the live colour settings.
    pub fn render(&self) -> Result<DynamicImage, String> {
        let toned = edit::adjust(&self.recipe.render(&self.source)?, self.tone);
        Ok(edit::levels(&toned, self.levels))
    }

    /// Asks for a new file name and writes the edited photo there in the chosen format.
    pub fn save(
        &self,
        request: SaveRequest,
        selection: &AtomicU64,
        events: &std::sync::mpsc::Sender<Event>,
    ) -> Result<(), String> {
        let output = request.output(self.bytes.len() as u64, &self.bytes)?;
        let extension = output.format.extension();
        let suffix = if request.shrinks() {
            "small"
        } else if self.recipe.is_empty() && self.tone.is_neutral() && self.levels.is_neutral() {
            "copy"
        } else {
            "edited"
        };
        let suggested = files::free_name(&self.path, suffix, extension);
        let Some(path) = files::choose_new(extension, &suggested)? else {
            return Ok(());
        };
        self.still_selected(selection)?;
        send(events, Event::Message("Saving the copy…".into()))?;
        let (bytes, image) = export::encode_fitting(output.size.apply(self.render()?)?, &output)?;
        self.still_selected(selection)?;
        files::publish_copy(&path, &bytes, &self.path)?;
        send(
            events,
            Event::Message(format!(
                "Saved {} · {} × {} px · {}. The original is unchanged.",
                files::label(&path),
                image.width(),
                image.height(),
                files::size_text(bytes.len() as u64)
            )),
        )
    }

    /// Asks for a new file name and writes the original file there without the chosen groups
    /// of metadata.
    pub fn clean(
        &self,
        choice: Choice,
        selection: &AtomicU64,
        events: &std::sync::mpsc::Sender<Event>,
    ) -> Result<(), String> {
        let cleaned = clean::clean(&self.bytes, choice)?;
        self.publish_rewrite(
            &cleaned,
            "clean",
            selection,
            events,
            "without the chosen metadata",
        )
    }

    /// Asks for a new file name and writes the original JPEG there in the plainest form
    /// StegoCode takes.
    pub fn plain(
        &self,
        selection: &AtomicU64,
        events: &std::sync::mpsc::Sender<Event>,
    ) -> Result<(), String> {
        let plain = clean::plain(&self.bytes)?;
        self.publish_rewrite(&plain, "plain", selection, events, "as a plain JPEG")
    }

    /// Writes a rewrite of the original file, whose image data is unchanged, as a new file the
    /// person names; `suffix` names the suggestion and `how` the status line.
    fn publish_rewrite(
        &self,
        bytes: &[u8],
        suffix: &str,
        selection: &AtomicU64,
        events: &std::sync::mpsc::Sender<Event>,
        how: &str,
    ) -> Result<(), String> {
        let extension = if container::is_png(&self.bytes) {
            "png"
        } else {
            "jpg"
        };
        let suggested = files::free_name(&self.path, suffix, extension);
        let Some(path) = files::choose_new(extension, &suggested)? else {
            return Ok(());
        };
        self.still_selected(selection)?;
        files::publish_copy(&path, bytes, &self.path)?;
        send(
            events,
            Event::Message(format!(
                "Saved {} {how}. The image data is unchanged and the original stays as it was.",
                files::label(&path)
            )),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{GenericImageView, Rgb, RgbImage};
    use std::sync::mpsc;

    fn session() -> Session {
        let image = DynamicImage::ImageRgb8(RgbImage::from_fn(200, 100, |x, y| {
            Rgb([(x % 256) as u8, (y * 2) as u8, 128])
        }));
        Session::new(4, "public.jpg".into(), Arc::new(Vec::new()), image)
    }

    #[test]
    fn live_levels_show_with_a_histogram_and_apply_as_a_step() {
        let mut edit = session();
        let (events, received) = mpsc::channel();
        let tone = AtomicU64::new(1);
        edit.change(Change::Histogram(true), &tone, &events)
            .unwrap();
        let dark = Levels {
            out_white: 100,
            ..Levels::default()
        };
        edit.change(Change::Tone(1, Adjust::default(), dark), &tone, &events)
            .unwrap();
        let histogram = received
            .try_iter()
            .find_map(|event| match event {
                Event::Histogram(4, 0, counts) => Some(counts),
                _ => None,
            })
            .expect("the histogram comes with the preview");
        assert!(histogram.iter().sum::<u32>() > 0);
        assert!(
            edit.render()
                .unwrap()
                .to_rgb8()
                .pixels()
                .all(|p| p.0.iter().all(|&c| c <= 100))
        );
        assert_eq!(edit.status().steps, 0, "live levels are no step yet");
        edit.change(Change::ApplyLevels, &tone, &events).unwrap();
        assert_eq!(edit.status().steps, 1);
        assert_eq!(edit.levels, Levels::default());
        edit.change(Change::ApplyLevels, &tone, &events).unwrap();
        assert_eq!(edit.status().steps, 1, "neutral levels add no step");
        // Live colours and levels together become two steps in the preview's order.
        let bright = Adjust {
            exposure: 100,
            ..Adjust::default()
        };
        let cut = Levels {
            black: 120,
            ..Levels::default()
        };
        tone.store(2, Ordering::Relaxed);
        edit.change(Change::Tone(2, bright, cut), &tone, &events)
            .unwrap();
        let shown = edit.render().unwrap();
        edit.change(Change::ApplyLevels, &tone, &events).unwrap();
        assert_eq!(edit.status().steps, 3);
        assert_eq!(
            edit.render().unwrap(),
            shown,
            "applying changes nothing on screen"
        );
        edit.change(Change::Histogram(false), &tone, &events)
            .unwrap();
        let _ = received.try_iter().count();
        edit.change(Change::Undo, &tone, &events).unwrap();
        assert!(
            !received
                .try_iter()
                .any(|event| matches!(event, Event::Histogram(..))),
            "no histogram while Levels is closed"
        );
    }

    #[test]
    fn effects_are_steps_and_their_previews_come_in_order() {
        let mut edit = session();
        let (events, received) = mpsc::channel();
        let tone = AtomicU64::new(0);
        edit.change(Change::Looks, &tone, &events).unwrap();
        match received.try_recv() {
            Ok(Event::Looks(4, looks)) => {
                assert_eq!(looks.len(), effects::ALL.len());
                assert_eq!(looks[0].0, "Warmer");
                assert!(
                    looks
                        .iter()
                        .all(|(_, p)| p.width() <= LOOK.0 && p.height() <= LOOK.1)
                );
            }
            _ => panic!("expected the previews first"),
        }
        edit.change(Change::Step(10, [2, 60, 0, 0]), &tone, &events)
            .unwrap();
        assert_eq!(edit.status().steps, 1, "an effect is one step");
        assert!(
            edit.change(Change::Step(10, [13, 50, 0, 0]), &tone, &events)
                .is_err()
        );
    }

    #[test]
    fn channel_steps_from_the_window_report_transparency() {
        let image = DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
            4,
            2,
            image::Rgba([200, 100, 50, 0]),
        ));
        let mut edit = Session::new(5, "public.png".into(), Arc::new(Vec::new()), image);
        let (events, _received) = mpsc::channel();
        let tone = AtomicU64::new(0);
        assert!(edit.status().alpha);
        edit.change(Change::Step(7, [1, 0, 0, 0]), &tone, &events)
            .unwrap();
        assert!(edit.status().alpha, "a swap keeps the transparency");
        edit.change(Change::Step(9, [255, 255, 255, 0]), &tone, &events)
            .unwrap();
        let status = edit.status();
        assert!(!status.alpha && status.steps == 2, "{status:?}");
        assert_eq!(edit.shown.to_rgb8().get_pixel(0, 0).0, [255, 255, 255]);
        edit.change(Change::Undo, &tone, &events).unwrap();
        edit.change(Change::Step(8, [3, 0, 0, 0]), &tone, &events)
            .unwrap();
        assert_eq!(
            edit.shown.to_luma8().get_pixel(0, 0).0,
            [0],
            "the alpha as grey"
        );
        assert!(
            edit.change(Change::Step(8, [4, 0, 0, 0]), &tone, &events)
                .is_err()
        );
        assert!(
            edit.change(Change::Step(7, [9, 0, 0, 0]), &tone, &events)
                .is_err()
        );
    }

    #[test]
    fn steps_from_the_window_change_the_edit_and_report_it() {
        let mut edit = session();
        let (events, received) = mpsc::channel();
        let tone = AtomicU64::new(0);
        edit.change(Change::Step(0, [1, 0, 0, 0]), &tone, &events)
            .unwrap();
        assert!(matches!(
            received.try_recv(),
            Ok(Event::Preview(4, _, false))
        ));
        match received.try_recv() {
            Ok(Event::Edited(4, status)) => {
                assert_eq!((status.width, status.height, status.steps), (100, 200, 1));
                assert!(status.undo && !status.redo);
            }
            _ => panic!("the status must follow the preview"),
        }
        edit.change(Change::Step(2, [10, 20, 50, 100]), &tone, &events)
            .unwrap();
        assert_eq!(edit.status().width, 50);
        assert!(
            edit.change(Change::Step(2, [90, 0, 50, 50]), &tone, &events)
                .is_err()
        );
        assert!(
            edit.change(Change::Step(11, [0; 4]), &tone, &events)
                .is_err()
        );
        edit.change(Change::Undo, &tone, &events).unwrap();
        assert_eq!((edit.status().width, edit.status().redo), (100, true));
        edit.change(Change::Reset, &tone, &events).unwrap();
        assert_eq!(edit.status().steps, 0);
        edit.change(Change::Redo, &tone, &events).unwrap();
        assert_eq!(edit.status().steps, 1);
        edit.change(Change::Discard, &tone, &events).unwrap();
        assert_eq!(
            edit.status(),
            Status {
                width: 200,
                height: 100,
                steps: 0,
                undo: false,
                redo: false,
                alpha: false
            }
        );
    }

    #[test]
    fn live_colours_apply_only_when_current_and_become_a_step() {
        let mut edit = session();
        let (events, received) = mpsc::channel();
        let tone = AtomicU64::new(2);
        let bright = Adjust {
            brightness: 100,
            ..Adjust::default()
        };
        edit.change(Change::Tone(1, bright, Levels::default()), &tone, &events)
            .unwrap();
        assert!(received.try_recv().is_err(), "an older setting is skipped");
        edit.change(Change::Tone(2, bright, Levels::default()), &tone, &events)
            .unwrap();
        assert_eq!(edit.render().unwrap().get_pixel(0, 0)[2], 255);
        edit.change(Change::ApplyTone, &tone, &events).unwrap();
        assert_eq!(edit.status().steps, 1);
        assert_eq!(edit.tone, Adjust::default());
        assert_eq!(edit.render().unwrap().get_pixel(0, 0)[2], 255);
    }
}
