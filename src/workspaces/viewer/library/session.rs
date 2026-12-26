//! The selected photo's edit inside the image worker: the untouched source, its recipe and the
//! live preview. Saving renders the full photo; cleaning copies the original file without its
//! metadata. Both write new files only.

use super::export;
use super::io::{Event, pixels, send};
use crate::files;
use crate::media::{
    clean::{self, Choice},
    container,
    curves::{self, Curve},
    draw::{Shape, Stroke},
    edit::{self, Adjust, Area, Axis, Channel, Filter, Levels, Order, Rect, Turn},
    effects::{self, Effect},
    perspective::Quad,
    recipe::{MAX_STEPS, Recipe, Step},
    replace::{self, Replace},
    select::{self, Hide, Kind, Selection},
    text::{self, TextMark},
};
use image::DynamicImage;
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

#[cfg(feature = "subject")]
mod found;
#[cfg(feature = "subject")]
pub(super) use found::{Asked, Search, Told};

/// The largest preview the editor shows.
const PREVIEW: (u32, u32) = (1600, 1200);
/// The size of each effect's preview in the Effects tool.
const LOOK: (u32, u32) = (120, 90);

/// A change to the edit, as the window asks for it.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Change {
    /// A step kind with its four numbers, as in the window's `edit-step` callback.
    Step(i32, [i32; 4]),
    /// The live settings with their sequence number; older numbers are skipped.
    Tone(u64, Live),
    /// The live colour settings become a step.
    ApplyTone,
    /// The live levels become a step, after the live colour settings, as the preview shows them.
    ApplyLevels,
    /// The live replacement becomes a step, after the live colour settings and levels.
    ApplyReplace,
    /// The live straightening becomes a step.
    ApplyStraighten,
    /// The text the Text tool shows on the preview, or none.
    Text(Option<std::sync::Arc<TextMark>>),
    /// The live text becomes a step, after the live colour settings, as the preview shows them.
    ApplyText,
    /// A stroke of the Draw tool: its shape, points in pixels of the edited photo and its look;
    /// a step of its own.
    Draw(Shape, Vec<(u32, u32)>, crate::media::draw::Look),
    /// The kept signature laid on the photo as one stroke, a step of its own, chosen at once so
    /// that it can be moved and resized.
    Sign(std::sync::Arc<crate::media::signature::Signature>),
    /// The eraser drawn through these points in pixels, as wide as this many thousandths of the
    /// shorter side: every stroke it touches goes, as one step.
    Erase(Vec<(u32, u32)>, u16),
    /// The stroke within this many pixels of this pixel, which Select of the Draw tool chooses.
    FindStroke(u32, u32, u32),
    /// The stroke chosen, by its step's place, moved so its box's corner is at a pixel, fitted
    /// into a box in pixels (left, top, width, height), or taken away; each a step of its own.
    MoveStroke(usize, i32, i32),
    FitStroke(usize, (u32, u32, u32, u32)),
    RemoveStroke(usize),
    /// The subject a model finds in the photo.
    #[cfg(feature = "subject")]
    Subject(Asked),
    /// What the Select tool does with the outline drawn: a step of its own, or a copy.
    Select(Outlined, Use),
    /// The lines the text reader read on the file, each at its area as read, written over with
    /// these words in this language.
    #[cfg(all(feature = "ocr", feature = "translate"))]
    Lines(Vec<([u32; 4], String)>, String),
    /// Four corners, top left, top right, bottom right and bottom left, in pixels of the edited
    /// photo: the shape inside becomes a straight rectangle.
    Perspective([(u32, u32); 4]),
    /// The colour of the edited photo at this pixel, for Replace colour.
    Pick(u32, u32),
    /// The area inside an even border of the edited photo, for Auto-crop borders.
    Borders,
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

/// An outline of the Select tool: its shape, its points in pixels of the edited photo, its
/// feather in thousandths of the shorter side and whether the outside is chosen instead.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Outlined {
    pub kind: Kind,
    pub points: Vec<(u32, u32)>,
    pub feather: u16,
    pub invert: bool,
}

/// What the Select tool does with its selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Use {
    /// Keep only the selection, trimmed to it when true.
    CutOut(bool),
    /// Lay this colour over it.
    Fill([u8; 3]),
    /// Make it unreadable, at a strength from 1 to 100.
    Hide(Hide, u8),
}

/// The settings the preview follows before they become steps, in the order it applies them: an
/// effect, where Apply puts it, after the steps; the straightening, the colour sliders, the
/// levels, the curve, then a colour replacement, which `mark` shows as a highlight of the pixels
/// it would change instead.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Live {
    /// Tenths of a degree, clockwise when positive.
    pub angle: i16,
    pub tone: Adjust,
    pub levels: Levels,
    pub curve: Curve,
    pub replace: Option<Replace>,
    pub mark: bool,
    /// The effect chosen, its strength and its size, before it is applied.
    pub look: Option<Look>,
}

/// An effect with its strength and size, as Effects shows it before it is applied.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Look {
    pub effect: Effect,
    pub strength: u8,
    pub size: u8,
}

impl Look {
    fn on(self, image: &DynamicImage) -> Result<DynamicImage, String> {
        effects::checked(image, self.effect, self.strength, self.size)
    }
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
#[derive(Clone, Debug, PartialEq, Eq)]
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
    /// What a JPEG or PNG copy keeps of the photo's camera data.
    pub keep: crate::media::carry::Keep,
    /// Steps each photo of a batch goes through before it is written; none for a single copy.
    pub steps: BatchSteps,
}

/// The steps of a batch conversion, in the order they apply: a turn, a flip, auto level, a
/// filter and a watermark.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct BatchSteps {
    /// 0 none, 1 right, 2 half, 3 left.
    pub turn: i32,
    /// 0 none, 1 horizontal, 2 vertical.
    pub flip: i32,
    pub auto_level: bool,
    /// −1 none, else the filter's index as `Filter::from_index` reads it.
    pub filter: i32,
    /// A line of text laid on each photo.
    pub watermark: Option<Arc<TextMark>>,
}

impl Default for BatchSteps {
    /// No step at all.
    fn default() -> Self {
        Self {
            turn: 0,
            flip: 0,
            auto_level: false,
            filter: -1,
            watermark: None,
        }
    }
}

impl BatchSteps {
    /// The steps as an edit recipe.
    pub fn recipe(&self) -> Result<Recipe, String> {
        let mut recipe = Recipe::default();
        let turn = match self.turn {
            1 => Some(Turn::Right),
            2 => Some(Turn::Half),
            3 => Some(Turn::Left),
            _ => None,
        };
        if let Some(turn) = turn {
            recipe.push(Step::Turn(turn))?;
        }
        let axis = match self.flip {
            1 => Some(Axis::Horizontal),
            2 => Some(Axis::Vertical),
            _ => None,
        };
        if let Some(axis) = axis {
            recipe.push(Step::Flip(axis))?;
        }
        if self.auto_level {
            recipe.push(Step::AutoLevel)?;
        }
        if let Some(filter) = Filter::from_index(self.filter) {
            recipe.push(Step::Filter(filter))?;
        }
        if let Some(mark) = &self.watermark {
            recipe.push(Step::Text(mark.clone()))?;
        }
        Ok(recipe)
    }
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
            // Only an RGB profile describes the RGB pixels a copy holds.
            profile: if self.keep_profile {
                export::icc_profile(bytes).filter(|profile| profile.get(16..20) == Some(b"RGB "))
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
            // The source's own resolution carries over; Set DPI replaces it.
            dpi: crate::media::resolution::dpi(bytes),
            carry: if matches!(format, export::Format::Jpeg | export::Format::Png) {
                crate::media::carry::block(bytes, self.keep)
            } else {
                None
            },
            xmp: None,
        })
    }

    /// The output for `photo`, with its tags and caption as XMP when they are kept and the
    /// format holds them.
    pub fn output_for(
        &self,
        photo: &std::path::Path,
        source: u64,
        bytes: &[u8],
    ) -> Result<export::Output, String> {
        let mut output = self.output(source, bytes)?;
        if self.keep.tags && matches!(output.format, export::Format::Jpeg | export::Format::Png) {
            // The tags and caption only: author, rights and date follow their own boxes.
            output.xmp = crate::media::xmp::read_sidecar(photo)
                .map(|labels| crate::media::xmp::Labels {
                    tags: labels.tags,
                    caption: labels.caption,
                    ..Default::default()
                })
                .filter(|labels| !labels.is_empty())
                .map(|labels| crate::media::xmp::packet(&labels));
        }
        Ok(output)
    }
}

/// The namespaces of XMP that describe data a save does not keep, or edits it would make
/// again: a phone's motion photo and its container, an HDR gain map, Camera Raw's settings and
/// an extended packet in further segments.
const STALE_XMP: [&str; 5] = [
    "http://ns.google.com/photos/1.0/camera/",
    "http://ns.google.com/photos/1.0/container/",
    "http://ns.adobe.com/hdr-gain-map/",
    "http://ns.adobe.com/camera-raw-settings/",
    "HasExtendedXMP",
];

/// The file's own XMP as Save keeps it: its orientation, if it names one, set upright; none
/// when it describes data the save drops, or when its form is not one Medley follows, so the
/// orientation could not be set.
fn kept_xmp(packet: &str) -> Option<String> {
    if STALE_XMP.iter().any(|name| packet.contains(name)) {
        return None;
    }
    let turned: Vec<_> = crate::media::xmp_list::properties(packet)?
        .into_iter()
        .filter(|p| p.path.ends_with("tiff:Orientation") && p.value != "1")
        .map(|p| (p.at, "1".to_owned()))
        .collect();
    Some(crate::media::xmp_list::with_values(packet, &turned))
}

/// The points of a path `step` pixels apart along each piece, so an eraser dragged fast still
/// meets every stroke it crosses; at most a thousand a piece.
fn along(points: &[(u32, u32)], step: f64) -> Vec<(f64, f64)> {
    let mut path = Vec::new();
    for pair in points.windows(2) {
        let (a, b) = (
            (f64::from(pair[0].0), f64::from(pair[0].1)),
            (f64::from(pair[1].0), f64::from(pair[1].1)),
        );
        let steps = ((b.0 - a.0).hypot(b.1 - a.1) / step.max(1.0))
            .ceil()
            .clamp(1.0, 1000.0);
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "1 to 1000"
        )]
        for n in 0..steps as u32 {
            let t = f64::from(n) / steps;
            path.push((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t));
        }
    }
    if let Some(&(x, y)) = points.last() {
        path.push((f64::from(x), f64::from(y)));
    }
    path
}

/// A box in pixels of the photo, kept on it: left, top, width and height.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped to the photo"
)]
fn pixel_box(
    (x, y, w, h): crate::media::draw::Bounds,
    (width, height): (u32, u32),
) -> (u32, u32, u32, u32) {
    let (fw, fh) = (f64::from(width), f64::from(height));
    let left = x.clamp(0.0, fw);
    let top = y.clamp(0.0, fh);
    let right = (x + w).clamp(0.0, fw);
    let bottom = (y + h).clamp(0.0, fh);
    (
        left.round() as u32,
        top.round() as u32,
        (right - left).round() as u32,
        (bottom - top).round() as u32,
    )
}

pub(super) struct Session {
    pub generation: u64,
    path: PathBuf,
    bytes: Arc<Vec<u8>>,
    /// What the file was as it was read, which Save checks before it replaces the file.
    stamp: Option<super::io::Stamp>,
    /// The file beside it that holds a volume's values, and what that was.
    data: Option<(PathBuf, Option<super::io::Stamp>)>,
    source: DynamicImage,
    /// The frame or page of the file this is, from 0.
    frame: usize,
    copy: DynamicImage,
    shown: DynamicImage,
    recipe: Recipe,
    /// The live straightening, in tenths of a degree.
    angle: i16,
    /// The live text, drawn last.
    text: Option<std::sync::Arc<TextMark>>,
    tone: Adjust,
    levels: Levels,
    curve: Curve,
    replace: Option<Replace>,
    mark: bool,
    look: Option<Look>,
    /// The Levels tool is open, so each preview sends its histogram.
    histogram: bool,
    #[cfg(feature = "subject")]
    found: found::Kept,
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
            stamp: super::io::stamp_of(&path),
            data: None,
            path,
            bytes,
            shown: copy.clone(),
            copy,
            source,
            frame: 0,
            recipe: Recipe::default(),
            angle: 0,
            text: None,
            tone: Adjust::default(),
            levels: Levels::default(),
            curve: Curve::default(),
            replace: None,
            mark: false,
            look: None,
            histogram: false,
            #[cfg(feature = "subject")]
            found: found::Kept::default(),
        }
    }

    /// The session with what the file was before it was read, for Save to check against.
    pub fn with_stamp(mut self, stamp: Option<super::io::Stamp>) -> Self {
        self.stamp = stamp;
        self
    }

    /// The session with the file beside it that holds a volume's values, as it was before it
    /// was read.
    pub fn with_data(mut self, data: Option<(PathBuf, Option<super::io::Stamp>)>) -> Self {
        self.data = data;
        self
    }

    /// The session of this frame or page of its file, from 0.
    pub fn with_frame(mut self, frame: usize) -> Self {
        self.frame = frame;
        self
    }

    pub fn frame(&self) -> usize {
        self.frame
    }

    /// The scale and the values of the file as it is, whatever edits wait. A volume is read
    /// again, so it must still be the file whose slice shows.
    #[cfg(feature = "medical")]
    pub fn gauge(&self, still: &dyn Fn() -> bool) -> Result<crate::medical::gauge::Gauge, String> {
        let changed = |path: &std::path::Path, stamp: &Option<super::io::Stamp>| {
            super::io::stamp_of(path) != *stamp
        };
        if crate::media::frames::is_volume(&self.path)
            && (changed(&self.path, &self.stamp)
                || self
                    .data
                    .as_ref()
                    .is_some_and(|(data, stamp)| changed(data, stamp)))
        {
            return Err("The file changed on disk since it was opened; open it again.".into());
        }
        crate::medical::gauge::read(&self.path, &self.bytes, self.frame, &self.source, still)
    }

    /// The file's picture, as Preview shows it, with these measurements drawn on it and what
    /// their scale rests on.
    #[cfg(feature = "medical")]
    pub fn measured(
        &self,
        figures: &[crate::medical::drawing::Drawn],
        note: Option<&str>,
    ) -> Result<DynamicImage, String> {
        super::io::thumbnails::wait_while_held();
        let font = (crate::platform::fonts::sans()?, 0);
        Ok(crate::medical::drawing::draw(
            &self.source,
            figures,
            note,
            &font,
        ))
    }

    /// A stroke as a step of its own, after the live colour settings, which become steps as the
    /// preview shows them; a live turn or effect, which only other tools show, is let go.
    fn add_stroke(&mut self, stroke: Stroke) -> Result<(), String> {
        self.apply_live(true)?;
        self.angle = 0;
        self.look = None;
        self.recipe.push(Step::Draw(std::sync::Arc::new(stroke)))?;
        self.replay()
    }

    /// Tells the window where the live text lies, for the box it shows round it; none without
    /// one.
    fn tell_text_box(&self, events: &std::sync::mpsc::Sender<Event>) -> Result<(), String> {
        let size = self.recipe.size(self.full());
        let shown = self
            .text
            .as_deref()
            .and_then(|mark| crate::media::text::bounds(mark, size))
            .map(|(x, y, w, h)| {
                pixel_box(
                    (f64::from(x), f64::from(y), f64::from(w), f64::from(h)),
                    size,
                )
            });
        send(events, Event::TextBox(self.generation, shown))
    }

    /// The stroke at a step's place, while it is still an object.
    fn stroke_at(&self, place: usize) -> Result<std::sync::Arc<Stroke>, String> {
        self.recipe
            .strokes()
            .into_iter()
            .find(|(at, _)| *at == place)
            .map(|(_, stroke)| stroke)
            .ok_or_else(|| "That stroke is part of the photo now; draw it again.".into())
    }

    /// The stroke at a step's place changed or taken away, as a step, and the window told where
    /// it now is.
    fn restroke(
        &mut self,
        place: usize,
        stroke: Option<Stroke>,
        events: &std::sync::mpsc::Sender<Event>,
    ) -> Result<(), String> {
        let size = self.recipe.size(self.full());
        let shown = stroke
            .as_ref()
            .map(|stroke| (place, pixel_box(stroke.bounds(size), size)));
        let change = vec![(place, stroke.map(std::sync::Arc::new))];
        self.recipe
            .push(Step::Restroke(std::sync::Arc::new(change)))?;
        self.replay()?;
        send(events, Event::Stroke(self.generation, shown))
    }

    /// The file being edited.
    pub fn path(&self) -> &std::path::Path {
        &self.path
    }

    /// The file's bytes as they were read.
    pub fn bytes(&self) -> Arc<Vec<u8>> {
        self.bytes.clone()
    }

    /// Whether it is of the file at `path` as that is now, by its stamp.
    pub fn is_of(&self, path: &std::path::Path, stamp: Option<&super::io::Stamp>) -> bool {
        self.path == path && stamp.is_some() && self.stamp.as_ref() == stamp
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
                // A step that moves the pixels makes the strokes before it part of the photo, and
                // moves the live text's box.
                let moves = step.moves_pixels();
                if moves {
                    send(events, Event::Stroke(self.generation, None))?;
                }
                let effect = matches!(step, Step::Effect(..));
                let pushed = self.recipe.push(step);
                // An effect applied, or refused at the step limit, is no longer shown live: the
                // window has dropped its choice either way.
                if effect {
                    self.look = None;
                }
                pushed?;
                self.replay()?;
                if moves {
                    self.tell_text_box(events)?;
                }
            }
            Change::Tone(serial, live) => {
                if serial != latest_tone.load(Ordering::Relaxed) {
                    return Ok(());
                }
                self.angle = live
                    .angle
                    .clamp(-edit::MAX_STRAIGHTEN, edit::MAX_STRAIGHTEN);
                self.tone = live.tone.clamped();
                self.levels = live.levels.clamped();
                self.curve = live.curve;
                self.replace = live.replace;
                self.mark = live.mark;
                self.look = live.look;
            }
            Change::ApplyReplace => {
                self.apply_live(true)?;
                self.replay()?;
            }
            Change::Perspective(corners) => {
                let (width, height) = self.recipe.size(self.full());
                let quad = Quad::from_pixels(corners, width, height).ok_or(
                    "Put the four corners round the page, each in its own corner, so no side \
                     crosses another.",
                )?;
                let (new_w, new_h) = quad.size(width, height);
                edit::check_size(new_w, new_h)?;
                self.recipe.push(Step::Perspective(quad))?;
                self.replay()?;
            }
            Change::Text(mark) => {
                self.text = mark;
                self.tell_text_box(events)?;
            }
            #[cfg(feature = "subject")]
            Change::Subject(asked) => return self.subject(asked, events),
            Change::Select(outlined, using) => {
                let selection = self.selection(&outlined)?;
                self.apply_live(true)?;
                let step = match using {
                    Use::CutOut(trim) => Step::CutOut(Arc::new(selection), trim),
                    Use::Fill(colour) => Step::Fill(Arc::new(selection), colour),
                    Use::Hide(how, strength) => Step::Hide(Arc::new(selection), how, strength),
                };
                self.recipe.push(step)?;
                self.replay()?;
            }
            #[cfg(all(feature = "ocr", feature = "translate"))]
            Change::Lines(lines, language) => {
                self.apply_live(true)?;
                if self.recipe.moved() {
                    return Err(
                        "The photo was cut or turned since its text was read; undo that first."
                            .into(),
                    );
                }
                let (width, height) = self.full();
                let overlay = text::Overlay {
                    read: width.max(height).clamp(1, crate::media::ocr::READ_SIDE),
                    lines,
                    fonts: super::io::text_fonts(&language)?,
                };
                let (left, all) = overlay.unwritten();
                if left == all {
                    return Err(
                        "No font on this computer has the letters of the translation.".into(),
                    );
                }
                self.recipe.push(Step::Lines(Arc::new(overlay)))?;
                self.replay()?;
                let mut said = "The translation is written over the text, not saved yet: Save \
                                puts it in the photo, Save a copy… in a new file."
                    .to_owned();
                if left > 0 {
                    said.push_str(&format!(
                        " {left} of {all} lines no font on this computer could write stayed."
                    ));
                }
                send(events, Event::Message(said))?;
            }
            Change::Erase(points, width) => {
                let size = self.recipe.size(self.full());
                let slack = (f64::from(size.0.min(size.1)) * f64::from(width) / 2000.0).max(1.0);
                let path = along(&points, slack);
                let gone: Vec<_> = self
                    .recipe
                    .strokes()
                    .into_iter()
                    .filter(|(_, stroke)| stroke.touched(size, &path, slack))
                    .map(|(place, _)| (place, None))
                    .collect();
                // An eraser that touched no stroke changes nothing.
                if !gone.is_empty() {
                    self.recipe
                        .push(Step::Restroke(std::sync::Arc::new(gone)))?;
                    self.replay()?;
                }
            }
            Change::FindStroke(x, y, slack) => {
                let size = self.recipe.size(self.full());
                let found = self.recipe.strokes().into_iter().rev().find(|(_, stroke)| {
                    stroke.near(size, (f64::from(x), f64::from(y)), f64::from(slack.max(1)))
                });
                let shown =
                    found.map(|(place, stroke)| (place, pixel_box(stroke.bounds(size), size)));
                return send(events, Event::Stroke(self.generation, shown));
            }
            Change::MoveStroke(place, x, y) => {
                let size = self.recipe.size(self.full());
                let stroke = self.stroke_at(place)?;
                let (left, top, ..) = pixel_box(stroke.bounds(size), size);
                let moved = stroke.moved(
                    f64::from(x - i32::try_from(left).unwrap_or(i32::MAX))
                        / f64::from(size.0.max(1)),
                    f64::from(y - i32::try_from(top).unwrap_or(i32::MAX))
                        / f64::from(size.1.max(1)),
                );
                // A move the photo's edge stops changes nothing and is no step.
                if moved.points == stroke.points {
                    let shown = Some((place, pixel_box(stroke.bounds(size), size)));
                    return send(events, Event::Stroke(self.generation, shown));
                }
                self.restroke(place, Some(moved), events)?;
            }
            Change::FitStroke(place, (x, y, w, h)) => {
                let size = self.recipe.size(self.full());
                let stroke = self.stroke_at(place)?;
                let (sw, sh) = (f64::from(size.0.max(1)), f64::from(size.1.max(1)));
                // Each side keeps the margin it had between the points and the box: the box as
                // shown for a side that stays, the stroke's own for a side that was dragged, which
                // may have been cut at the photo's edge.
                let whole = stroke.bounds(size);
                let (bx, by, bw, bh) = pixel_box(whole, size);
                let span = stroke.span();
                let (x0, y0, x1, y1) = (
                    span.0 * sw,
                    span.1 * sh,
                    (span.0 + span.2) * sw,
                    (span.1 + span.3) * sh,
                );
                let left = if x == bx {
                    x0 - f64::from(bx)
                } else {
                    x0 - whole.0
                };
                let top = if y == by {
                    y0 - f64::from(by)
                } else {
                    y0 - whole.1
                };
                let right = if x + w == bx + bw {
                    f64::from(bx + bw) - x1
                } else {
                    whole.0 + whole.2 - x1
                };
                let bottom = if y + h == by + bh {
                    f64::from(by + bh) - y1
                } else {
                    whole.1 + whole.3 - y1
                };
                // A stroke with a width or a height keeps at least a pixel of it.
                let keep = |length: f64, scale: f64| if length > 0.0 { 1.0 / scale } else { 0.0 };
                let to = (
                    (f64::from(x) + left) / sw,
                    (f64::from(y) + top) / sh,
                    ((f64::from(w) - left - right) / sw).max(keep(span.2, sw)),
                    ((f64::from(h) - top - bottom) / sh).max(keep(span.3, sh)),
                );
                self.restroke(place, Some(stroke.fitted(span, to)), events)?;
            }
            Change::RemoveStroke(place) => {
                self.stroke_at(place)?;
                self.restroke(place, None, events)?;
            }
            Change::Draw(shape, points, look) => {
                let size = self.recipe.size(self.full());
                let stroke = Stroke::from_pixels(shape, &points, size, look)
                    .ok_or("Draw a stroke on the photo.")?;
                self.add_stroke(stroke)?;
            }
            Change::Sign(signature) => {
                let size = self.recipe.size(self.full());
                let stroke = signature
                    .stroke(size)
                    .ok_or("The signature could not be laid on this photo.")?;
                self.add_stroke(stroke)?;
                let chosen = self
                    .recipe
                    .strokes()
                    .pop()
                    .map(|(place, stroke)| (place, pixel_box(stroke.bounds(size), size)));
                send(events, Event::Stroke(self.generation, chosen))?;
            }
            Change::ApplyText => {
                // The text becomes part of the photo, or is dropped at the step limit: either way
                // it has no box any more.
                send(events, Event::TextBox(self.generation, None))?;
                if let Some(mark) = self.text.take() {
                    self.apply_live(true)?;
                    self.recipe.push(Step::Text(mark))?;
                    self.replay()?;
                }
            }
            Change::ApplyStraighten => {
                if self.angle != 0 {
                    self.recipe.push(Step::Straighten(self.angle))?;
                    self.angle = 0;
                    self.replay()?;
                }
            }
            Change::Pick(x, y) => return self.pick(x, y, events),
            Change::Borders => return self.borders(events),
            Change::ApplyLevels => {
                self.apply_live(false)?;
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
                send(events, Event::Stroke(self.generation, None))?;
                self.tell_text_box(events)?;
            }
            Change::Redo => {
                self.recipe.redo();
                self.replay()?;
                send(events, Event::Stroke(self.generation, None))?;
                self.tell_text_box(events)?;
            }
            Change::Reset => {
                send(events, Event::Stroke(self.generation, None))?;
                send(events, Event::TextBox(self.generation, None))?;
                self.recipe.reset();
                self.clear_live();
                self.replay()?;
            }
            Change::Discard => {
                send(events, Event::Stroke(self.generation, None))?;
                send(events, Event::TextBox(self.generation, None))?;
                self.recipe.clear();
                self.clear_live();
                self.replay()?;
            }
        }
        #[cfg(feature = "subject")]
        self.keep_subject(events)?;
        self.show(events)
    }

    /// Each effect at full strength on a small copy of the photo as edited, in the tool's order.
    fn looks(&self, events: &std::sync::mpsc::Sender<Event>) -> Result<(), String> {
        let small = self.shown.thumbnail(LOOK.0, LOOK.1);
        let looks = effects::ALL
            .iter()
            .map(|&effect| {
                let done = effects::apply(&small, effect, 100, effects::SIZE);
                (effect.name(), pixels(&done, LOOK.0, LOOK.1))
            })
            .collect();
        send(events, Event::Looks(self.generation, looks))
    }

    /// Makes the live colour settings and levels steps, in the preview's order, and the live
    /// replacement too when `replace`; all or nothing, so that the step limit never takes only a
    /// part of them.
    fn apply_live(&mut self, replace: bool) -> Result<(), String> {
        let mut steps = Vec::new();
        if !self.tone.is_neutral() {
            steps.push(Step::Adjust(self.tone));
        }
        if !self.levels.is_neutral() {
            steps.push(Step::Levels(self.levels));
        }
        if !self.curve.is_neutral() {
            steps.push(Step::Curves(self.curve));
        }
        if replace && let Some(settings) = self.replace {
            steps.push(Step::Replace(settings));
        }
        if self.recipe.len() + steps.len() > MAX_STEPS {
            return Err(format!(
                "An edit keeps at most {MAX_STEPS} steps. Save a copy and edit that copy."
            ));
        }
        for step in steps {
            self.recipe.push(step)?;
        }
        self.tone = Adjust::default();
        self.levels = Levels::default();
        self.curve = Curve::default();
        if replace {
            self.replace = None;
            self.mark = false;
        }
        Ok(())
    }

    /// The live settings at rest.
    fn clear_live(&mut self) {
        self.angle = 0;
        self.text = None;
        self.tone = Adjust::default();
        self.levels = Levels::default();
        self.curve = Curve::default();
        self.replace = None;
        self.mark = false;
        self.look = None;
    }

    /// Sends the colour of the edited photo at pixel `x`, `y` of the full photo, with the live
    /// colour settings and levels on it, as the preview shows it and the replacement sees it.
    fn pick(&self, x: u32, y: u32, events: &std::sync::mpsc::Sender<Event>) -> Result<(), String> {
        let (width, height) = self.recipe.size(self.full());
        let (shown_w, shown_h) = (self.shown.width(), self.shown.height());
        if width == 0 || height == 0 || shown_w == 0 || shown_h == 0 {
            return Ok(());
        }
        let scale = |at: u32, full: u32, shown: u32| {
            u32::try_from(u64::from(at.min(full - 1)) * u64::from(shown) / u64::from(full))
                .unwrap_or(0)
                .min(shown - 1)
        };
        let (px, py) = (scale(x, width, shown_w), scale(y, height, shown_h));
        let one = self.shown.crop_imm(px, py, 1, 1);
        let levelled = edit::levels(&edit::adjust(&one, self.tone), self.levels);
        let seen = curves::curves(&levelled, self.curve).to_rgb8();
        let [r, g, b] = seen.get_pixel(0, 0).0;
        send(events, Event::Picked(self.generation, [r, g, b]))
    }

    /// Sends the area inside an even border of the edited photo, in its full-size pixels, or
    /// says that there is none.
    fn borders(&self, events: &std::sync::mpsc::Sender<Event>) -> Result<(), String> {
        let (width, height) = self.recipe.size(self.full());
        let found = edit::inside_border(&self.shown, 24).map(|area| {
            let (sw, sh) = (self.shown.width().max(1), self.shown.height().max(1));
            // From the reduced copy to the full photo, rounded inwards so no border is kept.
            let scale = |at: u32, full: u32, shown: u32, up: bool| {
                let exact = u64::from(at) * u64::from(full);
                let shown = u64::from(shown);
                let value = if up {
                    exact.div_ceil(shown)
                } else {
                    exact / shown
                };
                u32::try_from(value).unwrap_or(full).min(full)
            };
            let left = scale(area.x, width, sw, true);
            let top = scale(area.y, height, sh, true);
            let right = scale(area.x + area.w, width, sw, false).max(left + 1);
            let bottom = scale(area.y + area.h, height, sh, false).max(top + 1);
            Rect {
                x: left,
                y: top,
                w: right - left,
                h: bottom - top,
            }
        });
        send(events, Event::Borders(self.generation, found))
    }

    fn replay(&mut self) -> Result<(), String> {
        self.shown = self.recipe.preview(&self.copy, self.full(), PREVIEW)?;
        Ok(())
    }

    fn show(&self, events: &std::sync::mpsc::Sender<Event>) -> Result<(), String> {
        let looked = self.look.map(|look| look.on(&self.shown)).transpose()?;
        let base = looked.as_ref().unwrap_or(&self.shown);
        let straight = (self.angle != 0).then(|| edit::straighten(base, self.angle));
        let image = edit::adjust(straight.as_ref().unwrap_or(base), self.tone);
        // The histogram Levels works on, while it is open: of the photo before the live levels.
        let counts = self
            .histogram
            .then(|| edit::histogram(&image, self.levels.channel));
        let image = curves::curves(&edit::levels(&image, self.levels), self.curve);
        let image = match self.replace {
            Some(settings) if self.mark => replace::highlight(&image, settings),
            Some(settings) => replace::replace(&image, settings),
            None => image,
        };
        let image = match &self.text {
            Some(mark) => text::draw(&image, mark),
            None => image,
        };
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
            (11, n) => Step::Resolution(u16::try_from(n.clamp(1, 10_000)).unwrap_or(300)),
            (10, n) => Step::Effect(
                Effect::from_index(n).ok_or("This effect is not known.")?,
                u8::try_from(b.clamp(1, 100)).unwrap_or(100),
                if c <= 0 {
                    effects::SIZE
                } else {
                    u8::try_from(c.min(100)).unwrap_or(effects::SIZE)
                },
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

    /// The selection of an outline drawn on the photo as edited now.
    fn selection(&self, outlined: &Outlined) -> Result<Selection, String> {
        #[cfg(feature = "subject")]
        if outlined.kind == Kind::Found {
            return self
                .found
                .selection(outlined.feather, outlined.invert)
                .ok_or_else(|| "Find the subject first.".into());
        }
        let size = self.recipe.size(self.full());
        Selection::from_pixels(
            outlined.kind,
            &outlined.points,
            size,
            outlined.feather,
            outlined.invert,
        )
        .ok_or_else(|| "Draw a selection on the photo first.".into())
    }

    /// The selection of the photo as edited, the rest transparent and trimmed to it, for the
    /// clipboard.
    pub fn selected_part(&self, outlined: &Outlined) -> Result<DynamicImage, String> {
        let selection = self.selection(outlined)?;
        Ok(select::cut_out(&self.render()?, &selection, true))
    }

    /// The full photo with every step and the live colour settings.
    pub fn render(&self) -> Result<DynamicImage, String> {
        let mut full = self.recipe.render(&self.source)?;
        if let Some(look) = self.look {
            full = look.on(&full)?;
        }
        if self.angle != 0 {
            full = edit::straighten(&full, self.angle);
        }
        let toned = edit::adjust(&full, self.tone);
        let levelled = curves::curves(&edit::levels(&toned, self.levels), self.curve);
        let replaced = match self.replace {
            Some(settings) => replace::replace(&levelled, settings),
            None => levelled,
        };
        Ok(match &self.text {
            Some(mark) => text::draw(&replaced, mark),
            None => replaced,
        })
    }

    /// The edited photo as `output` asks, at the resolution its edits give it.
    fn encoded(&self, output: export::Output) -> Result<(Vec<u8>, DynamicImage), String> {
        self.encoded_from(self.render()?, output)
    }

    /// `encoded`, from the photo already rendered.
    fn encoded_from(
        &self,
        image: DynamicImage,
        mut output: export::Output,
    ) -> Result<(Vec<u8>, DynamicImage), String> {
        if let Some(dpi) = self.recipe.resolution() {
            output.dpi = Some((f64::from(dpi), f64::from(dpi)));
        } else if self.recipe.turned() {
            // The original's resolution turns with the photo.
            output.dpi = output.dpi.map(|(x, y)| (y, x));
        }
        export::encode_fitting(output.size.apply(image)?, &output)
    }

    /// Why the edited photo cannot be saved over its original, or `None`: only a JPEG or a PNG,
    /// whose camera data a save keeps, a still one of 8 bits a channel, and a JPEG only while
    /// nothing in it was made see-through, which JPEG cannot hold.
    fn refuses_save_over(&self, image: &DynamicImage) -> Option<String> {
        let name = files::label(&self.path);
        let extension = self
            .path
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        let jpeg = files::same_type("jpg").contains(&extension.as_str())
            && crate::media::container::is_jpeg(&self.bytes);
        let png = extension == "png" && crate::media::container::is_png(&self.bytes);
        if !jpeg && !png {
            return Some(format!(
                "Save writes over JPEG and PNG photos, whose camera data it keeps; {name} is \
                 neither, so Save a copy… writes it as a new file."
            ));
        }
        if png {
            let Ok((chunks, _)) = crate::media::container::png_chunks(&self.bytes) else {
                return Some(format!(
                    "{name} does not read whole as a PNG, so it was not replaced."
                ));
            };
            if chunks.iter().any(|c| &c.kind == b"acTL") {
                return Some(format!(
                    "{name} is animated; Save would keep only its first frame, so Save a copy… \
                     writes it as a new file."
                ));
            }
            if chunks
                .first()
                .is_some_and(|c| &c.kind == b"IHDR" && c.data.get(8) == Some(&16))
            {
                return Some(format!(
                    "{name} keeps 16 bits a channel, more than Save writes, so Save a copy… \
                     writes it as a new file."
                ));
            }
        }
        let clear = image.color().has_alpha() && image.to_rgba8().pixels().any(|p| p.0[3] < 255);
        if jpeg && clear {
            return Some(format!(
                "Part of {name} is now see-through, which a JPEG cannot hold; Save a copy… \
                 writes it as a PNG."
            ));
        }
        None
    }

    /// Writes the edited photo in place of the original, in the original's own format: the
    /// original goes to the desktop's trash first, where it can be restored, and its sidecar
    /// stays with the name. Nothing is written while StegoCode is open.
    pub fn save_over(
        &self,
        request: SaveRequest,
        selection: &AtomicU64,
        events: &std::sync::mpsc::Sender<Event>,
    ) -> Result<(), String> {
        // The edits saved, as the worker has them: with none there is nothing to save.
        let steps = self.status().steps;
        if steps == 0 {
            return Err("The photo has no edits to save.".into());
        }
        let rendered = self.render()?;
        if let Some(why) = self.refuses_save_over(&rendered) {
            return Err(why);
        }
        let mut output = request.output_for(&self.path, self.bytes.len() as u64, &self.bytes)?;
        let format = output.format.extension();
        let extension = self
            .path
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        if !files::same_type(format).contains(&extension.as_str()) {
            return Err(format!(
                "{} would change its format, so it was not replaced.",
                files::label(&self.path)
            ));
        }
        // The file's own XMP stays, its orientation upright as the pixels now are.
        output.xmp =
            crate::media::annotate::own_xmp(&self.bytes).and_then(|packet| kept_xmp(&packet));
        send(events, Event::Message("Saving over the original…".into()))?;
        let (bytes, image) = self.encoded_from(rendered, output)?;
        self.replace_original(&bytes, selection)?;
        send(
            events,
            Event::Message(format!(
                "Saved {} · {} × {} px · {}. The original is in the trash, where it can be \
                 restored.",
                files::label(&self.path),
                image.width(),
                image.height(),
                files::size_text(bytes.len() as u64)
            )),
        )?;
        send(events, Event::Replaced(self.path.clone(), steps, false))
    }

    /// Asks for a new file name and writes the edited photo there in the chosen format.
    pub fn save(
        &self,
        request: SaveRequest,
        selection: &AtomicU64,
        events: &std::sync::mpsc::Sender<Event>,
    ) -> Result<(), String> {
        let output = request.output_for(&self.path, self.bytes.len() as u64, &self.bytes)?;
        let extension = output.format.extension();
        let suffix = if request.shrinks() {
            "small"
        } else if self.recipe.is_empty()
            && self.angle == 0
            && self.text.is_none()
            && self.tone.is_neutral()
            && self.levels.is_neutral()
            && self.curve.is_neutral()
            && self.replace.is_none()
            && self.look.is_none()
        {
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
        let (bytes, image) = self.encoded(output)?;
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
        )?;
        send(events, Event::EditsSaved)
    }

    /// Puts `bytes` in the photo's place, the photo itself going to the trash, unless it changed
    /// on disk since it was opened.
    fn replace_original(&self, bytes: &[u8], selection: &AtomicU64) -> Result<(), String> {
        // Of a camera raw file, a HEIF or a font the bytes here are a picture made of it.
        if !crate::media::picture::is_own(&self.path) {
            return Err(format!(
                "{} is not a file Medley can write in place; save a copy instead.",
                files::label(&self.path)
            ));
        }
        super::io::thumbnails::wait_while_held();
        self.still_selected(selection)?;
        if super::io::stamp_of(&self.path) != self.stamp || self.stamp.is_none() {
            return Err(format!(
                "{} changed on disk since it was opened, so it was not replaced; open it again, \
                 or save a copy.",
                files::label(&self.path)
            ));
        }
        files::replace_via_trash(&self.path, bytes, crate::platform::trash::trash)
    }

    /// Writes the original file without the chosen groups of metadata: `over` itself, which goes
    /// to the trash, or into a new file whose name it asks for.
    pub fn clean(
        &self,
        choice: Choice,
        over: bool,
        selection: &AtomicU64,
        events: &std::sync::mpsc::Sender<Event>,
    ) -> Result<(), String> {
        let cleaned = clean::clean(&self.bytes, choice)?;
        if over {
            let both = (self.bytes.as_slice(), cleaned.as_slice());
            let stands = super::io::with_metadata(events, &self.path, both, || {
                self.replace_original(&cleaned, selection)
            })?;
            send(
                events,
                Event::Message(format!(
                    "Saved {} without the chosen metadata. The file as it was is in the trash.",
                    files::label(&self.path)
                )),
            )?;
            return send(events, Event::Replaced(self.path.clone(), 0, stands));
        }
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
        super::io::thumbnails::wait_while_held();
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

    /// A pen's look of this width, colour and opacity.
    fn red_look(width: u16, colour: [u8; 3], opacity: u8) -> crate::media::draw::Look {
        crate::media::draw::Look {
            width,
            colour,
            opacity,
            tip: crate::media::draw::Tip::Pen,
            fill: crate::media::draw::Fill::Outline,
        }
    }

    #[test]
    fn save_keeps_the_files_own_xmp_upright_unless_it_describes_what_is_dropped() {
        let packet = |inner: &str| {
            format!(
                "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"><rdf:Description rdf:about=\"\" {inner}/></rdf:RDF></x:xmpmeta>"
            )
        };
        let turned = packet(
            "xmlns:tiff=\"http://ns.adobe.com/tiff/1.0/\" tiff:Orientation=\"6\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\"",
        );
        let kept = kept_xmp(&turned).unwrap();
        assert!(kept.contains("tiff:Orientation=\"1\""));
        let motion = packet(
            "xmlns:GCamera=\"http://ns.google.com/photos/1.0/camera/\" GCamera:MotionPhoto=\"1\"",
        );
        assert!(
            kept_xmp(&motion).is_none(),
            "the video it names is not saved"
        );
        assert!(kept_xmp("<a><![CDATA[x]]></a>").is_none());
    }
    use image::{GenericImageView, Rgb, RgbImage};
    use std::sync::mpsc;

    fn session() -> Session {
        let image = DynamicImage::ImageRgb8(RgbImage::from_fn(200, 100, |x, y| {
            Rgb([(x % 256) as u8, (y * 2) as u8, 128])
        }));
        Session::new(4, "public.jpg".into(), Arc::new(Vec::new()), image)
    }

    #[test]
    fn a_signature_is_laid_as_one_chosen_stroke_that_moves() {
        use crate::media::signature::{Ink, Signature};
        let mut edit = session();
        let (events, received) = mpsc::channel();
        let tone = AtomicU64::new(0);
        let signature = Signature::from_path("M 0 0 L 100 20 M 0 20 L 100 0", Ink::Black).unwrap();
        edit.change(Change::Sign(Arc::new(signature)), &tone, &events)
            .unwrap();
        let chosen = received.try_iter().find_map(|event| match event {
            Event::Stroke(_, chosen) => Some(chosen),
            _ => None,
        });
        let Some(Some((place, (x, y, w, h)))) = chosen else {
            panic!("the signature is chosen at once");
        };
        assert_eq!(edit.status().steps, 1, "one step");
        assert!(
            x > 100 && y > 50 && x + w <= 200 && y + h <= 100,
            "in the bottom right corner: {x} {y} {w} {h}"
        );
        let dark = |edit: &Session, x: u32, y: u32| {
            edit.render().unwrap().to_rgb8().get_pixel(x, y).0[2] < 120
        };
        // The lines cross in the middle of its box.
        assert!(dark(&edit, x + w / 2, y + h / 2), "drawn in its ink");
        edit.change(Change::MoveStroke(place, 0, 0), &tone, &events)
            .unwrap();
        assert!(!dark(&edit, x + w / 2, y + h / 2), "moved like any stroke");
    }

    #[test]
    fn a_drawn_stroke_stays_an_object_until_the_photo_moves_under_it() {
        let mut edit = Session::new(
            11,
            "public.png".into(),
            Arc::new(Vec::new()),
            DynamicImage::ImageRgb8(RgbImage::from_pixel(300, 200, Rgb([0, 0, 0]))),
        );
        let (events, received) = mpsc::channel();
        let tone = AtomicU64::new(0);
        let red_at =
            |edit: &Session, x: u32, y: u32| edit.render().unwrap().to_rgb8().get_pixel(x, y).0[0];
        let chosen = |received: &mpsc::Receiver<Event>| {
            received.try_iter().find_map(|event| match event {
                Event::Stroke(_, chosen) => Some(chosen),
                _ => None,
            })
        };
        let line = Change::Draw(
            Shape::Line,
            vec![(20, 100), (120, 100)],
            red_look(20, [255, 0, 0], 100),
        );
        edit.change(line, &tone, &events).unwrap();
        edit.change(Change::FindStroke(70, 101, 3), &tone, &events)
            .unwrap();
        let Some(Some((place, _))) = chosen(&received) else {
            panic!("the line is found under the pointer");
        };
        edit.change(Change::MoveStroke(place, 116, 96), &tone, &events)
            .unwrap();
        assert!(
            red_at(&edit, 70, 100) < 100 && red_at(&edit, 170, 100) > 200,
            "moved"
        );
        edit.change(Change::FitStroke(place, (100, 95, 200, 10)), &tone, &events)
            .unwrap();
        assert!(red_at(&edit, 280, 100) > 200, "fitted into the wider box");
        edit.change(Change::RemoveStroke(place), &tone, &events)
            .unwrap();
        assert_eq!(red_at(&edit, 200, 100), 0, "taken away");
        edit.change(Change::Undo, &tone, &events).unwrap();
        assert!(red_at(&edit, 200, 100) > 200, "Undo brings it back");
        // The eraser takes away what it touches, as one step.
        edit.change(
            Change::Erase(vec![(200, 90), (200, 110)], 10),
            &tone,
            &events,
        )
        .unwrap();
        assert_eq!(red_at(&edit, 200, 100), 0, "erased");
        // An eraser that touches nothing changes nothing.
        let steps = edit.status().steps;
        edit.change(Change::Erase(vec![(5, 5), (6, 6)], 10), &tone, &events)
            .unwrap();
        assert_eq!(edit.status().steps, steps);
        // A turn after it makes the stroke part of the photo.
        edit.change(Change::Undo, &tone, &events).unwrap();
        edit.change(Change::Step(0, [1, 0, 0, 0]), &tone, &events)
            .unwrap();
        assert!(
            edit.change(Change::RemoveStroke(place), &tone, &events)
                .is_err()
        );
    }

    #[test]
    fn each_stroke_is_a_step_and_one_outside_the_photo_is_refused() {
        let mut edit = Session::new(
            10,
            "public.png".into(),
            Arc::new(Vec::new()),
            DynamicImage::ImageRgb8(RgbImage::from_pixel(300, 200, Rgb([0, 0, 0]))),
        );
        let (events, _received) = mpsc::channel();
        let tone = AtomicU64::new(0);
        let red = |image: &DynamicImage| image.to_rgb8().pixels().filter(|p| p.0[0] > 128).count();
        let line = Change::Draw(
            Shape::Line,
            vec![(10, 100), (290, 100)],
            red_look(20, [255, 0, 0], 100),
        );
        edit.change(line, &tone, &events).unwrap();
        let pen = Change::Draw(
            Shape::Pen,
            vec![(10, 10), (50, 60), (90, 10)],
            red_look(20, [255, 0, 0], 100),
        );
        edit.change(pen, &tone, &events).unwrap();
        assert_eq!(edit.status().steps, 2);
        let both = red(&edit.render().unwrap());
        edit.change(Change::Undo, &tone, &events).unwrap();
        assert!(
            red(&edit.render().unwrap()) < both,
            "Undo takes the last stroke back"
        );
        let outside = Change::Draw(
            Shape::Line,
            vec![(10, 10), (400, 10)],
            red_look(20, [255, 0, 0], 100),
        );
        assert!(edit.change(outside, &tone, &events).is_err());
        assert_eq!(edit.status().steps, 1);
    }

    #[test]
    fn a_selection_cuts_out_and_fills_as_steps() {
        let mut edit = Session::new(
            11,
            "public.png".into(),
            Arc::new(Vec::new()),
            DynamicImage::ImageRgb8(RgbImage::from_pixel(300, 200, Rgb([10, 20, 30]))),
        );
        let (events, _received) = mpsc::channel();
        let tone = AtomicU64::new(0);
        let outlined = |points: Vec<(u32, u32)>| Outlined {
            kind: Kind::Rectangle,
            points,
            feather: 0,
            invert: false,
        };
        let fill = Change::Select(outlined(vec![(0, 0), (100, 50)]), Use::Fill([255, 0, 0]));
        edit.change(fill, &tone, &events).unwrap();
        let filled = edit.render().unwrap().to_rgb8();
        assert_eq!(filled.get_pixel(50, 25).0, [255, 0, 0]);
        assert_eq!(filled.get_pixel(200, 150).0, [10, 20, 30]);
        let cut = Change::Select(outlined(vec![(100, 50), (250, 150)]), Use::CutOut(true));
        edit.change(cut, &tone, &events).unwrap();
        let kept = edit.render().unwrap();
        assert_eq!((kept.width(), kept.height()), (150, 100));
        assert!(kept.to_rgba8().pixels().all(|p| p.0[3] == 255));
        assert_eq!(edit.status().steps, 2);
        edit.change(Change::Undo, &tone, &events).unwrap();
        assert_eq!(
            edit.render().unwrap().width(),
            300,
            "Undo takes the cut back"
        );
        let nothing = Change::Select(outlined(vec![(10, 10), (400, 10)]), Use::CutOut(true));
        assert!(edit.change(nothing, &tone, &events).is_err());
        assert_eq!(edit.status().steps, 1);
    }

    #[test]
    fn live_text_shows_on_the_preview_and_becomes_one_step() {
        let Ok(font) = crate::platform::fonts::sans() else {
            return;
        };
        let mut edit = Session::new(
            9,
            "public.png".into(),
            Arc::new(Vec::new()),
            DynamicImage::ImageRgb8(RgbImage::from_pixel(300, 200, Rgb([0, 0, 0]))),
        );
        let (events, _received) = mpsc::channel();
        let tone = AtomicU64::new(0);
        let mark = TextMark {
            text: "Sea".into(),
            size: 200_000,
            colour: [255, 255, 255],
            opacity: 100,
            place: 4,
            shadow: false,
            at: None,
            style: crate::media::text::Style::default(),
            font,
            face: 0,
        };
        edit.change(Change::Text(Some(Arc::new(mark))), &tone, &events)
            .unwrap();
        assert_eq!(edit.status().steps, 0, "live until applied");
        let lit = |image: &DynamicImage| image.to_rgb8().pixels().filter(|p| p.0[0] > 128).count();
        assert!(
            lit(&edit.render().unwrap()) > 0,
            "a save keeps what the preview shows"
        );
        edit.change(Change::ApplyText, &tone, &events).unwrap();
        assert_eq!(edit.status().steps, 1);
        assert!(lit(&edit.render().unwrap()) > 0);
        edit.change(Change::Undo, &tone, &events).unwrap();
        assert_eq!(lit(&edit.render().unwrap()), 0, "Undo takes the text back");
    }

    #[test]
    fn four_corners_straighten_a_page_and_crossed_ones_are_refused() {
        let mut edit = Session::new(
            8,
            "public.png".into(),
            Arc::new(Vec::new()),
            DynamicImage::ImageRgb8(RgbImage::from_pixel(400, 300, Rgb([200, 200, 200]))),
        );
        let (events, _received) = mpsc::channel();
        let tone = AtomicU64::new(0);
        let crossed = [(10, 10), (390, 290), (390, 10), (10, 290)];
        assert!(
            edit.change(Change::Perspective(crossed), &tone, &events)
                .is_err()
        );
        assert_eq!(edit.status().steps, 0);
        let page = [(40, 20), (360, 40), (380, 280), (20, 260)];
        edit.change(Change::Perspective(page), &tone, &events)
            .unwrap();
        let status = edit.status();
        assert_eq!(status.steps, 1);
        assert_eq!((status.width, status.height), (361, 241));
        edit.change(Change::Undo, &tone, &events).unwrap();
        assert_eq!((edit.status().width, edit.status().height), (400, 300));
    }

    #[test]
    fn a_live_straightening_becomes_a_step_that_undo_takes_back() {
        let mut edit = Session::new(
            7,
            "public.png".into(),
            Arc::new(Vec::new()),
            DynamicImage::ImageRgb8(RgbImage::from_pixel(400, 300, Rgb([10, 200, 10]))),
        );
        let (events, _received) = mpsc::channel();
        let tone = AtomicU64::new(1);
        let tilted = Live {
            angle: 50,
            ..Live::default()
        };
        edit.change(Change::Tone(1, tilted), &tone, &events)
            .unwrap();
        assert_eq!(edit.status().steps, 0, "live until applied");
        let rendered = edit.render().unwrap();
        assert_eq!(
            (rendered.width(), rendered.height()),
            edit::straightened_size(400, 300, 50),
            "a save keeps what the preview shows"
        );
        edit.change(Change::ApplyStraighten, &tone, &events)
            .unwrap();
        let status = edit.status();
        assert_eq!(status.steps, 1);
        assert_eq!(
            (status.width, status.height),
            edit::straightened_size(400, 300, 50)
        );
        edit.change(Change::ApplyStraighten, &tone, &events)
            .unwrap();
        assert_eq!(edit.status().steps, 1, "nothing left to apply");
        edit.change(Change::Undo, &tone, &events).unwrap();
        assert_eq!((edit.status().width, edit.status().height), (400, 300));
    }

    #[test]
    fn the_border_is_found_in_the_full_photo_s_pixels() {
        // Larger than the preview, so the border is found on a reduced copy.
        let mut page = RgbImage::from_pixel(3200, 2400, Rgb([250, 250, 250]));
        for y in 480..1920 {
            for x in 320..2880 {
                page.put_pixel(x, y, Rgb([90, 60, 30]));
            }
        }
        let mut edit = Session::new(
            6,
            "public.png".into(),
            Arc::new(Vec::new()),
            DynamicImage::ImageRgb8(page),
        );
        let (events, received) = mpsc::channel();
        let tone = AtomicU64::new(0);
        edit.change(Change::Borders, &tone, &events).unwrap();
        match received.try_recv() {
            Ok(Event::Borders(6, Some(area))) => {
                // Inside the full photo's border, within a pixel or two of rounding inwards.
                assert!(
                    (320..=324).contains(&area.x) && (480..=484).contains(&area.y),
                    "{area:?}"
                );
                assert!(
                    area.x + area.w <= 2880 && area.x + area.w >= 2876,
                    "{area:?}"
                );
                assert!(
                    area.y + area.h <= 1920 && area.y + area.h >= 1916,
                    "{area:?}"
                );
            }
            _ => panic!("the border's inside comes back"),
        }
    }

    #[test]
    fn batch_steps_make_a_recipe_in_their_order() {
        assert!(
            BatchSteps::default().recipe().unwrap().is_empty(),
            "no step chosen"
        );
        let steps = BatchSteps {
            turn: 1,
            flip: 2,
            auto_level: true,
            filter: 0,
            watermark: None,
        };
        let recipe = steps.recipe().unwrap();
        assert_eq!(recipe.len(), 4);
        assert_eq!(
            recipe.size((40, 30)),
            (30, 40),
            "a quarter turn swaps the sides"
        );
        let grey = recipe
            .render(&DynamicImage::ImageRgb8(RgbImage::from_pixel(
                4,
                3,
                Rgb([200, 40, 40]),
            )))
            .unwrap()
            .to_rgb8();
        let [r, g, b] = grey.get_pixel(0, 0).0;
        assert!(r == g && g == b, "black and white comes last");
        let odd = BatchSteps {
            turn: 7,
            flip: -1,
            auto_level: false,
            filter: 99,
            watermark: None,
        };
        assert!(
            odd.recipe().unwrap().is_empty(),
            "unknown choices add nothing"
        );
        let Ok(font) = crate::platform::fonts::sans() else {
            return;
        };
        let mark = Arc::new(TextMark {
            text: "©".into(),
            size: 40_000,
            colour: [255, 255, 255],
            opacity: 50,
            place: 8,
            shadow: true,
            at: None,
            style: crate::media::text::Style::default(),
            font,
            face: 0,
        });
        // Sepia, which would tint the white text if it came after it.
        let marked = BatchSteps {
            filter: 1,
            watermark: Some(mark.clone()),
            ..BatchSteps::default()
        };
        let recipe = marked.recipe().unwrap();
        assert_eq!(recipe.len(), 2);
        let bright = recipe
            .render(&DynamicImage::ImageRgb8(RgbImage::from_pixel(
                400,
                300,
                Rgb([0, 0, 0]),
            )))
            .unwrap()
            .to_rgb8()
            .pixels()
            // Half-opaque white over black.
            .filter(|p| p.0[0] > 60)
            .map(|p| p.0)
            .collect::<Vec<_>>();
        assert!(!bright.is_empty(), "the watermark shows");
        assert!(
            bright
                .iter()
                .all(|[r, g, b]| r.abs_diff(*g) < 8 && g.abs_diff(*b) < 8),
            "the watermark comes after the filter, untinted"
        );
    }

    #[test]
    fn a_live_curve_shows_and_applies_after_the_levels() {
        let mut edit = session();
        let (events, _received) = mpsc::channel();
        let tone = AtomicU64::new(1);
        let lift = Live {
            curve: Curve::new(0, &[(0, 60), (255, 255)]),
            ..Live::default()
        };
        edit.change(Change::Tone(1, lift), &tone, &events).unwrap();
        let shown = edit.render().unwrap();
        assert!(
            shown
                .to_rgb8()
                .pixels()
                .all(|p| p.0.iter().all(|&c| c >= 60))
        );
        edit.change(Change::ApplyLevels, &tone, &events).unwrap();
        assert_eq!(edit.status().steps, 1, "the curve became a step");
        assert_eq!(edit.render().unwrap(), shown, "and nothing moved");
    }

    #[test]
    fn a_live_effect_shows_until_applied_and_then_counts_once() {
        let mut edit = session();
        let (events, _received) = mpsc::channel();
        let tone = AtomicU64::new(1);
        let plain = edit.render().unwrap();
        let effect = Effect::from_index(2).unwrap();
        let chosen = Live {
            look: Some(Look {
                effect,
                strength: 60,
                size: effects::SIZE,
            }),
            ..Live::default()
        };
        edit.change(Change::Tone(1, chosen), &tone, &events)
            .unwrap();
        let shown = edit.render().unwrap();
        assert_ne!(shown, plain, "the chosen effect shows on the photo");
        assert_eq!(edit.status().steps, 0, "and is no step yet");
        edit.change(Change::Step(10, [2, 60, 0, 0]), &tone, &events)
            .unwrap();
        assert_eq!(edit.status().steps, 1, "Apply made it a step");
        assert_eq!(
            edit.render().unwrap(),
            shown,
            "the step alone gives what showed: the effect is not applied twice"
        );
        // With brighter colours set and not applied, the effect still shows where Apply puts
        // it: under the live colours.
        let brighter = Adjust {
            brightness: 40,
            ..Adjust::default()
        };
        let both = Live {
            tone: brighter,
            look: Some(Look {
                effect: Effect::from_index(9).unwrap(),
                strength: 100,
                size: effects::SIZE,
            }),
            ..Live::default()
        };
        tone.store(2, Ordering::Relaxed);
        edit.change(Change::Tone(2, both), &tone, &events).unwrap();
        let shown = edit.render().unwrap();
        edit.change(Change::Step(10, [9, 100, 0, 0]), &tone, &events)
            .unwrap();
        assert_eq!(edit.render().unwrap(), shown, "Apply changes nothing seen");
    }

    #[test]
    fn live_settings_apply_whole_or_not_at_all_at_the_step_limit() {
        let mut edit = session();
        let (events, _received) = mpsc::channel();
        let tone = AtomicU64::new(1);
        for _ in 0..MAX_STEPS - 1 {
            edit.change(Change::Step(1, [0, 0, 0, 0]), &tone, &events)
                .unwrap();
        }
        let live = Live {
            tone: Adjust {
                brightness: 30,
                ..Adjust::default()
            },
            levels: Levels {
                black: 20,
                ..Levels::default()
            },
            ..Live::default()
        };
        edit.change(Change::Tone(1, live), &tone, &events).unwrap();
        assert!(edit.change(Change::ApplyLevels, &tone, &events).is_err());
        assert_eq!(edit.status().steps, MAX_STEPS - 1, "nothing was taken");
        assert_eq!(edit.tone.brightness, 30, "the live colours stay live");
    }

    #[test]
    fn a_picked_colour_and_a_live_replacement_become_one_step() {
        let mut edit = session();
        let (events, received) = mpsc::channel();
        let tone = AtomicU64::new(1);
        edit.change(Change::Pick(0, 0), &tone, &events).unwrap();
        let picked = received
            .try_iter()
            .find_map(|event| match event {
                Event::Picked(4, rgb) => Some(rgb),
                _ => None,
            })
            .expect("the pick answers with a colour");
        assert_eq!(picked, [0, 0, 128], "the top left pixel of the test photo");
        let brighter = Live {
            tone: Adjust {
                brightness: 50,
                ..Adjust::default()
            },
            ..Live::default()
        };
        edit.change(Change::Tone(1, brighter), &tone, &events)
            .unwrap();
        let _ = received.try_iter().count();
        edit.change(Change::Pick(0, 0), &tone, &events).unwrap();
        let seen = received
            .try_iter()
            .find_map(|event| match event {
                Event::Picked(4, rgb) => Some(rgb),
                _ => None,
            })
            .expect("the pick answers with a colour");
        assert!(
            seen[0] > picked[0],
            "the pick sees the live brightness: {seen:?}"
        );
        edit.change(Change::Tone(1, Live::default()), &tone, &events)
            .unwrap();
        let replace = Replace {
            from: picked,
            to: [255, 255, 0],
            tolerance: 0,
            keep_shading: false,
        };
        let marked = Live {
            replace: Some(replace),
            mark: true,
            ..Live::default()
        };
        edit.change(Change::Tone(1, marked), &tone, &events)
            .unwrap();
        assert_eq!(
            edit.render().unwrap().get_pixel(0, 0)[0],
            255,
            "the save replaces, never marks"
        );
        edit.change(Change::ApplyReplace, &tone, &events).unwrap();
        assert_eq!(edit.status().steps, 1);
        assert_eq!(
            edit.render().unwrap().to_rgb8().get_pixel(0, 0).0,
            [255, 255, 0]
        );
        assert!(
            edit.change(Change::Pick(10_000, 10_000), &tone, &events)
                .is_ok(),
            "far off is clamped"
        );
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
        edit.change(
            Change::Tone(
                1,
                Live {
                    levels: dark,
                    ..Live::default()
                },
            ),
            &tone,
            &events,
        )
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
        edit.change(
            Change::Tone(
                2,
                Live {
                    tone: bright,
                    levels: cut,
                    ..Live::default()
                },
            ),
            &tone,
            &events,
        )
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
        // Raindrops at an amount and a size: one more step.
        edit.change(Change::Step(10, [18, 40, 30, 0]), &tone, &events)
            .unwrap();
        assert_eq!(edit.status().steps, 2);
        edit.change(Change::Undo, &tone, &events).unwrap();
        assert_eq!(edit.status().steps, 1, "an effect is one step");
        assert!(
            edit.change(Change::Step(10, [19, 50, 0, 0]), &tone, &events)
                .is_err()
        );
        edit.change(Change::Step(11, [600, 0, 0, 0]), &tone, &events)
            .unwrap();
        assert_eq!(
            edit.recipe.resolution(),
            Some(600),
            "Set DPI is a step of its own"
        );
        assert_eq!(edit.status().steps, 2);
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
        assert!(
            matches!(received.try_recv(), Ok(Event::Stroke(4, None))),
            "a turn lets go of a chosen stroke"
        );
        assert!(
            matches!(received.try_recv(), Ok(Event::TextBox(4, None))),
            "and says where the live text, here none, now lies"
        );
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
            edit.change(Change::Step(12, [0; 4]), &tone, &events)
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
        edit.change(
            Change::Tone(
                1,
                Live {
                    tone: bright,
                    ..Live::default()
                },
            ),
            &tone,
            &events,
        )
        .unwrap();
        assert!(received.try_recv().is_err(), "an older setting is skipped");
        edit.change(
            Change::Tone(
                2,
                Live {
                    tone: bright,
                    ..Live::default()
                },
            ),
            &tone,
            &events,
        )
        .unwrap();
        assert_eq!(edit.render().unwrap().get_pixel(0, 0)[2], 255);
        edit.change(Change::ApplyTone, &tone, &events).unwrap();
        assert_eq!(edit.status().steps, 1);
        assert_eq!(edit.tone, Adjust::default());
        assert_eq!(edit.render().unwrap().get_pixel(0, 0)[2], 255);
    }
}
