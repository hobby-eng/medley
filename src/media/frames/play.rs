//! A picture of many frames played: its frames one after another, each with the time it shows,
//! round and round. An animation's frames are drawn on from the one before, and a packed
//! volume's slices unpacked on from the one before, so playing costs no more than looking.
use super::super::contrast::{Contrast, Greys, Window};
use image::codecs::{gif::GifDecoder, png::PngDecoder, webp::WebPDecoder};
use image::{AnimationDecoder, DynamicImage, ImageDecoder};
use std::{io::Cursor, path::Path, sync::Arc, time::Duration};

/// How long a frame shows where the file does not say.
const USUAL: Duration = Duration::from_millis(100);
/// The shortest and the longest time a frame shows, whatever the file says.
const SHORTEST: Duration = Duration::from_millis(16);
const LONGEST: Duration = Duration::from_secs(10);

/// The file's bytes, shared with the photo shown.
struct Shared(Arc<Vec<u8>>);

impl AsRef<[u8]> for Shared {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

/// What a picture of many frames is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Motion {
    /// The pages of a document, or one picture.
    #[default]
    Still,
    /// The frames or slices of a scan, which play when asked to.
    Scan,
    /// An animation, which moves by itself.
    Animation,
}

/// What the frames of the file at `path`, read as `bytes`, are.
pub fn motion(path: &Path, bytes: &[u8]) -> Motion {
    if super::is_volume(path) || super::super::dicom::is_dicom(bytes) {
        Motion::Scan
    } else if is_animation(bytes) {
        Motion::Animation
    } else {
        Motion::Still
    }
}

fn is_animation(bytes: &[u8]) -> bool {
    // An animation of one frame after a picture of its own does not move.
    let moving_png = || {
        let (count, apart) = super::apng_layout(bytes);
        count - apart > 1
    };
    bytes.starts_with(b"GIF8")
        || (bytes.starts_with(&super::super::container::PNG_SIGNATURE) && moving_png())
        || (bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP"))
}

/// One frame as it plays.
pub struct Shown {
    /// Its number, from 0.
    pub frame: usize,
    pub picture: DynamicImage,
    /// What a grey scan's window came to.
    pub greys: Option<Greys>,
    pub time: Duration,
}

enum Source {
    Animation(image::Frames<'static>),
    /// A DICOM file's frames, each as long as the file says.
    Scan(Duration),
    #[cfg(feature = "medical")]
    Volume(Box<crate::medical::Slices>),
}

/// A picture's frames, played from one of them on.
pub struct Player {
    bytes: Arc<Vec<u8>>,
    source: Source,
    /// The window a scan's frames show in, and the one found for the first of a series that
    /// names none, which stays for all of them.
    contrast: Contrast,
    found: Option<(Window, String)>,
    /// The frame that comes next, the first that plays and how many there are.
    next: usize,
    first: usize,
    count: usize,
    side: u32,
    memory: u64,
}

impl Player {
    /// The frames of the file at `path`, read as `bytes`, from frame `from` on, each at most
    /// `side` pixels each way and within `memory` bytes; `still` is asked before each frame
    /// drawn on the way there.
    pub fn new(
        path: &Path,
        bytes: Arc<Vec<u8>>,
        from: usize,
        (side, memory): (u32, u64),
        contrast: Contrast,
        still: &dyn Fn() -> bool,
    ) -> Result<Self, String> {
        let (_, count) = super::layout(path, &bytes);
        let motion = motion(path, &bytes);
        if count < 2 || motion == Motion::Still {
            return Err("The picture does not move.".into());
        }
        let from = from % count;
        // An animated PNG's own default picture is no frame of the animation.
        let first = if bytes.starts_with(&super::super::container::PNG_SIGNATURE) {
            super::apng_layout(&bytes).1
        } else {
            0
        };
        #[cfg(feature = "medical")]
        if super::is_volume(path) {
            return Ok(Self {
                bytes,
                source: Source::Volume(Box::new(crate::medical::slices(path, contrast.clone())?)),
                next: from,
                first,
                count,
                contrast,
                found: None,
                side,
                memory,
            });
        }
        if motion == Motion::Scan {
            let pace = super::super::dicom::pace(&bytes).unwrap_or(USUAL);
            return Ok(Self {
                source: Source::Scan(pace.clamp(SHORTEST, LONGEST)),
                bytes,
                next: from,
                first,
                count,
                contrast,
                found: None,
                side,
                memory,
            });
        }
        let mut player = Self {
            source: Source::Animation(animation(&bytes, side, memory)?),
            bytes,
            next: first,
            first,
            count,
            contrast,
            found: None,
            side,
            memory,
        };
        while player.next < from {
            player.step(still)?;
            // Fewer frames than the file says: there may be no such one to go on from.
            if from >= player.count {
                break;
            }
        }
        Ok(player)
    }

    /// The next frame, the first again after the last.
    pub fn step(&mut self, still: &dyn Fn() -> bool) -> Result<Shown, String> {
        if !still() {
            return Err("Another photo was chosen.".into());
        }
        let frame = self.next;
        let (picture, greys, time) = match &mut self.source {
            Source::Scan(time) => {
                let time = *time;
                let (picture, greys) = self.scanned(frame)?;
                (picture, greys, time)
            }
            #[cfg(feature = "medical")]
            Source::Volume(slices) => {
                let (picture, greys) = slices.picture(frame, still)?;
                (picture, greys, USUAL)
            }
            Source::Animation(frames) => match frames.next() {
                Some(Ok(drawn)) => {
                    let time = pause(drawn.delay());
                    (DynamicImage::ImageRgba8(drawn.into_buffer()), None, time)
                }
                // Fewer frames than the file's own structure says, or broken from here on:
                // round again from the first.
                Some(Err(_)) | None if frame > self.first => {
                    self.source =
                        Source::Animation(animation(&self.bytes, self.side, self.memory)?);
                    self.next = self.first;
                    self.count = frame;
                    return self.step(still);
                }
                Some(Err(error)) => return Err(error.to_string()),
                None => return Err("The picture holds no frames.".into()),
            },
        };
        self.next += 1;
        if self.next >= self.count {
            self.next = self.first;
            if matches!(self.source, Source::Animation(_)) {
                self.source = Source::Animation(animation(&self.bytes, self.side, self.memory)?);
            }
        }
        Ok(Shown {
            frame,
            picture,
            greys,
            time,
        })
    }

    /// Frame `frame` of a DICOM file. Where neither the person nor the file names a window for
    /// it, the one found for the first such frame stays for all of them, or each would show
    /// brighter or darker than the one before.
    fn scanned(&mut self, frame: usize) -> Result<(DynamicImage, Option<Greys>), String> {
        let limits = (self.side, self.memory);
        let read = |contrast: &Contrast| {
            super::super::dicom::decode_frame(&self.bytes, frame, limits, contrast)
        };
        let (picture, greys) = read(&self.contrast)?;
        let Some(own) = greys.as_ref().filter(|greys| {
            !greys.named
                && self
                    .contrast
                    .window(greys.units, &greys.series, greys.range)
                    .is_none()
        }) else {
            return Ok((picture, greys));
        };
        if let Some((window, series)) = &self.found
            && *series == own.series
        {
            if *window == own.window {
                return Ok((picture, greys));
            }
            return read(&Contrast::Own(*window, series.clone()));
        }
        self.found = Some((own.window, own.series.clone()));
        Ok((picture, greys))
    }
}

/// How long a frame of an animation shows: as every browser has it, one that asks for no time
/// or next to none shows for a tenth of a second.
fn pause(delay: image::Delay) -> Duration {
    let asked = Duration::from(delay);
    if asked <= Duration::from_millis(10) {
        USUAL
    } else {
        asked.clamp(SHORTEST, LONGEST)
    }
}

/// The frames of an animation, from its first.
fn animation(
    bytes: &Arc<Vec<u8>>,
    side: u32,
    memory: u64,
) -> Result<image::Frames<'static>, String> {
    let error = |e: image::ImageError| e.to_string();
    let shared = Cursor::new(Shared(bytes.clone()));
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(memory);
    limits.max_image_width = Some(side);
    limits.max_image_height = Some(side);
    // The canvas, the frame drawn, its copy and the picture made.
    let fits = |(width, height): (u32, u32)| {
        if width > side || height > side || u64::from(width) * u64::from(height) * 16 > memory {
            Err("The animation needs more memory than Medley gives one photo.".to_owned())
        } else {
            Ok(())
        }
    };
    if bytes.starts_with(b"GIF8") {
        let mut decoder = GifDecoder::new(shared).map_err(error)?;
        fits(decoder.dimensions())?;
        decoder.set_limits(limits).map_err(error)?;
        Ok(decoder.into_frames())
    } else if bytes.starts_with(b"RIFF") {
        let decoder = WebPDecoder::new(shared).map_err(error)?;
        fits(decoder.dimensions())?;
        Ok(decoder.into_frames())
    } else {
        let mut decoder = PngDecoder::new(shared).map_err(error)?;
        fits(decoder.dimensions())?;
        decoder.set_limits(limits).map_err(error)?;
        Ok(decoder.apng().map_err(error)?.into_frames())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Delay, Frame, Rgba, RgbaImage, codecs::gif::GifEncoder};

    fn gif(delays: &[u32]) -> Vec<u8> {
        let mut bytes = Vec::new();
        let mut encoder = GifEncoder::new(&mut bytes);
        for (n, &delay) in delays.iter().enumerate() {
            let shade = u8::try_from(n * 100).unwrap();
            encoder
                .encode_frame(Frame::from_parts(
                    RgbaImage::from_pixel(4, 3, Rgba([shade, shade, shade, 255])),
                    0,
                    0,
                    Delay::from_numer_denom_ms(delay, 1),
                ))
                .unwrap();
        }
        drop(encoder);
        bytes
    }

    #[test]
    fn an_animation_plays_round_and_round_at_its_own_pace() {
        let bytes = Arc::new(gif(&[0, 40, 250]));
        let play = |from| {
            Player::new(
                Path::new("a.gif"),
                bytes.clone(),
                from,
                (64, 1 << 20),
                Contrast::File,
                &|| true,
            )
            .unwrap()
        };
        let mut player = play(0);
        let shown: Vec<_> = (0..7)
            .map(|_| {
                let shown = player.step(&|| true).unwrap();
                let grey = shown.picture.to_luma8().get_pixel(0, 0).0[0];
                (shown.frame, grey / 90, shown.time.as_millis())
            })
            .collect();
        let round = [(0, 0, 100), (1, 1, 40), (2, 2, 250)];
        assert_eq!(shown, [&round[..], &round, &round[..1]].concat());
        // From a frame on, and from past the last, which is the first again.
        assert_eq!(play(2).step(&|| true).unwrap().frame, 2);
        assert_eq!(play(3).step(&|| true).unwrap().frame, 0);
        assert!(player.step(&|| false).is_err(), "stopped");
    }

    /// An animated PNG of `stated` frames, holding one for each of `shades`, after a picture of
    /// its own, white, that is no frame of the animation, where `apart`.
    fn apng(shades: &[u8], stated: u32, apart: bool) -> Vec<u8> {
        let of = |shade: u8| -> Vec<(Vec<u8>, Vec<u8>)> {
            let mut png = Vec::new();
            DynamicImage::from(RgbaImage::from_pixel(
                4,
                3,
                Rgba([shade, shade, shade, 255]),
            ))
            .write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
            let mut chunks = Vec::new();
            let mut at = 8;
            while at < png.len() {
                let length =
                    usize::try_from(u32::from_be_bytes(png[at..at + 4].try_into().unwrap()))
                        .unwrap();
                let data = png[at + 8..at + 8 + length].to_vec();
                chunks.push((png[at + 4..at + 8].to_vec(), data));
                at += 12 + length;
            }
            chunks
        };
        let data = |shade: u8| -> Vec<u8> {
            of(shade)
                .into_iter()
                .filter(|(kind, _)| kind == b"IDAT")
                .flat_map(|(_, data)| data)
                .collect()
        };
        let mut bytes = super::super::super::container::PNG_SIGNATURE.to_vec();
        let mut chunk = |kind: &[u8; 4], data: &[u8]| {
            bytes.extend(super::super::super::container::png_chunk(kind, data).unwrap());
        };
        chunk(b"IHDR", &of(0)[0].1);
        chunk(
            b"acTL",
            &[stated.to_be_bytes(), 0_u32.to_be_bytes()].concat(),
        );
        if apart {
            chunk(b"IDAT", &data(255));
        }
        let mut number = 0_u32;
        for (n, &shade) in shades.iter().enumerate() {
            let mut control = Vec::new();
            for field in [number, 4, 3, 0, 0] {
                control.extend(field.to_be_bytes());
            }
            // A twentieth of a second.
            control.extend([0, 1, 0, 20, 0, 0]);
            chunk(b"fcTL", &control);
            number += 1;
            if n == 0 && !apart {
                chunk(b"IDAT", &data(shade));
            } else {
                chunk(b"fdAT", &[&number.to_be_bytes()[..], &data(shade)].concat());
                number += 1;
            }
        }
        chunk(b"IEND", &[]);
        bytes
    }

    #[test]
    fn a_frame_that_plays_has_the_number_it_is_read_by() {
        let limits = (64, 1 << 20);
        for (bytes, first, last) in [
            (gif(&[40, 40, 40]), 0, 2),
            (apng(&[10, 100, 200], 3, false), 0, 2),
            (apng(&[10, 100, 200], 3, true), 1, 3),
            // Fewer frames than the file says.
            (apng(&[10, 100, 200], 9, true), 1, 3),
        ] {
            let bytes = Arc::new(bytes);
            let path = Path::new("a");
            assert_eq!(motion(path, &bytes), Motion::Animation);
            for from in [0, 1, 2, 8] {
                let mut player =
                    Player::new(path, bytes.clone(), from, limits, Contrast::File, &|| true)
                        .unwrap();
                let mut seen = Vec::new();
                for _ in 0..7 {
                    let shown = player.step(&|| true).unwrap();
                    let (read, _) =
                        super::super::decode(&bytes, shown.frame, limits, &Contrast::File, &|| {
                            true
                        })
                        .unwrap();
                    assert_eq!(
                        shown.picture.to_rgba8(),
                        read.to_rgba8(),
                        "frame {}",
                        shown.frame
                    );
                    seen.push(shown.frame);
                }
                assert_eq!(seen.iter().min(), Some(&first), "{seen:?}");
                assert_eq!(seen.iter().max(), Some(&last), "{seen:?}");
            }
        }
        // One frame after a picture of its own does not move.
        assert_eq!(motion(Path::new("a"), &apng(&[10], 1, true)), Motion::Still);
    }

    #[test]
    fn a_scan_that_names_no_window_plays_at_one_brightness() {
        use super::super::super::dicom::tests::{element, file, us};
        let values: Vec<u8> = [0_u16, 100, 200, 300, 0, 10, 20, 60]
            .iter()
            .flat_map(|value| value.to_le_bytes())
            .collect();
        let bytes = Arc::new(file(
            "1.2.840.10008.1.2.1",
            &[
                us(0x0028, 0x0002, 1),
                element(0x0028, 0x0004, b"CS", b"MONOCHROME2 "),
                element(0x0028, 0x0008, b"IS", b"2 "),
                us(0x0028, 0x0010, 2),
                us(0x0028, 0x0011, 2),
                us(0x0028, 0x0100, 16),
            ],
            element(0x7FE0, 0x0010, b"OW", &values),
        ));
        let brightest = |contrast: Contrast| {
            let mut player = Player::new(
                Path::new("a.dcm"),
                bytes.clone(),
                0,
                (64, 1 << 20),
                contrast,
                &|| true,
            )
            .unwrap();
            [(); 3].map(|()| {
                let shown = player.step(&|| true).unwrap();
                let window = shown.greys.unwrap().window.ends();
                (shown.picture.to_luma8().into_raw()[3], window.1)
            })
        };
        let one = (255, 300.0);
        assert_eq!(brightest(Contrast::File), [one, (51, 300.0), one]);
        // Each frame's own whole range, as asked for.
        assert_eq!(brightest(Contrast::Whole), [one, (255, 60.0), one]);
    }

    #[test]
    fn a_picture_that_does_not_move_is_not_played() {
        let still = |bytes: Vec<u8>, side| {
            Player::new(
                Path::new("a.gif"),
                Arc::new(bytes),
                0,
                (side, 1 << 20),
                Contrast::File,
                &|| true,
            )
            .is_err()
        };
        assert!(still(gif(&[40]), 64), "one frame");
        assert!(still(gif(&[40, 40]), 3), "larger than shown");
        assert!(still(b"II*\0".to_vec(), 64), "a document's pages");
        assert!(still(Vec::new(), 64));
    }
}
