//! What a video file says about itself, read from its container with no program installed: the
//! boxes of MP4, MOV, M4V and 3GP, the elements of Matroska and WebM, the headers of AVI. Each
//! reader takes a bounded part of the file and checks every length, so a broken or hostile file
//! gives fewer facts, never a panic or a large allocation. Other containers are left to
//! `ffprobe` where it is installed (`from_probe`). A cover the file carries is found too; a frame
//! needs a video decoder, which Medley does not have.
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

/// The most of one container part read: a phone's MP4 keeps its index in a few megabytes.
const PART_LIMIT: u64 = 64 * 1024 * 1024;
/// The largest cover kept.
const COVER_LIMIT: usize = 8 * 1024 * 1024;
/// The most elements or boxes looked at, so a file of tiny parts ends the search.
const STEPS: usize = 100_000;

/// What a video's container says.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Facts {
    /// The container, such as "MP4" or "Matroska".
    pub container: String,
    pub seconds: Option<f64>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub frame_rate: Option<f64>,
    pub video_codec: Option<String>,
    pub audio_codec: Option<String>,
    pub sample_rate: Option<u32>,
    pub channels: Option<u32>,
    /// Bits a second of the whole file, from its size and length.
    pub bitrate: Option<u64>,
    /// How far the picture is turned clockwise when shown, 0, 90, 180 or 270: what a phone
    /// records in the track header when it films upright.
    pub turn: u16,
}

impl Facts {
    /// The picture's width and height as it is shown, its turn applied.
    pub fn shown_size(&self) -> Option<(u32, u32)> {
        let (w, h) = self.width.zip(self.height)?;
        Some(if matches!(self.turn, 90 | 270) {
            (h, w)
        } else {
            (w, h)
        })
    }
}

/// How a video keeps a turn, by its container.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keeps {
    /// An MP4, MOV, M4V or 3GP: its track header says how it is turned, so only that changes.
    Header,
    /// A Matroska or WebM file, by FFmpeg's name for it: it is written again, its streams as
    /// they are.
    Rewritten(&'static str),
    /// Its container has no place for a turn: a Matroska copy keeps its streams and the turn.
    Nowhere,
}

/// How the video at `path` keeps a turn, by what the file is, whatever its name says.
pub fn keeps(path: &Path) -> Keeps {
    match open(path) {
        Some((_, _, Container::Mp4)) => Keeps::Header,
        Some((mut file, length, Container::Matroska)) => {
            let webm =
                matroska::facts(&mut file, length).is_some_and(|(f, _)| f.container == "WebM");
            Keeps::Rewritten(if webm { "webm" } else { "matroska" })
        }
        _ => Keeps::Nowhere,
    }
}

/// A change to a file's bytes that leaves its length: where, what stands there, and what goes
/// there.
pub struct Patch {
    pub at: u64,
    pub old: [u8; 36],
    pub new: [u8; 36],
}

/// What turns the MP4 or QuickTime video in `file` by `quarters` clockwise: the matrix of each
/// video track's header; the picture and sound stay byte for byte. An error where the file has
/// no such header, or shows its tracks through a matrix of the whole movie.
pub fn turn_patches(file: &mut File, quarters: u8) -> Result<Vec<Patch>, String> {
    let length = file.metadata().map_err(|e| e.to_string())?.len();
    mp4::turn_patches(file, length, quarters)
        .filter(|patches| !patches.is_empty())
        .ok_or_else(|| "This video's header has no place Medley knows to keep a turn in.".into())
}

/// The facts of the Matroska or WebM video in `file`; `None` where it is no such video.
pub fn matroska_facts(file: &mut File) -> Option<Facts> {
    let length = file.metadata().ok()?.len();
    let (facts, _) = matroska::facts(file, length)?;
    facts.video_codec.is_some().then_some(facts)
}

/// The containers Medley reads itself.
enum Container {
    Mp4,
    Matroska,
    Avi,
}

/// The file opened, its length, and the container its first bytes name.
fn open(path: &Path) -> Option<(File, u64, Container)> {
    let mut file = File::open(path).ok()?;
    let length = file.metadata().ok()?.len();
    let mut head = [0_u8; 12];
    file.read_exact(&mut head).ok()?;
    file.seek(SeekFrom::Start(0)).ok()?;
    let container = if mp4::starts(&head) {
        Container::Mp4
    } else if head[..4] == [0x1A, 0x45, 0xDF, 0xA3] {
        Container::Matroska
    } else if &head[..4] == b"RIFF" && &head[8..12] == b"AVI " {
        Container::Avi
    } else {
        return None;
    };
    Some((file, length, container))
}

/// The facts of a video Medley reads itself; `None` for another container, an unreadable file
/// or one whose container says neither its length nor a codec.
pub fn facts(path: &Path) -> Option<Facts> {
    let (mut file, length, container) = open(path)?;
    let mut facts = match container {
        Container::Mp4 => mp4::facts(&mut file, length)?,
        Container::Matroska => matroska::facts(&mut file, length)?.0,
        Container::Avi => avi::facts(&mut file, length)?,
    };
    if facts.seconds.is_none() && facts.video_codec.is_none() && facts.audio_codec.is_none() {
        return None;
    }
    facts.bitrate = bitrate(length, facts.seconds);
    Some(facts)
}

/// The picture a video carries as its cover: an MP4's `covr`, a Matroska attachment that is an
/// image, the one named cover first.
pub fn cover(path: &Path) -> Option<Vec<u8>> {
    let (mut file, length, container) = open(path)?;
    match container {
        Container::Mp4 => mp4::cover(&mut file, length),
        Container::Matroska => matroska::facts(&mut file, length)?.1,
        Container::Avi => None,
    }
}

/// The facts `ffprobe` gave as compact lines, one a stream or the format, each of `key=value`
/// fields joined by `|`, for a container Medley does not read.
pub fn from_probe(text: &str, length: u64) -> Facts {
    let mut facts = Facts::default();
    for line in text.lines() {
        let fields: Vec<(&str, &str)> = line
            .split('|')
            .filter_map(|field| field.split_once('='))
            .map(|(key, value)| (key.trim(), value.trim()))
            .filter(|(_, value)| *value != "N/A" && !value.is_empty())
            .collect();
        let field = |name: &str| fields.iter().find(|(key, _)| *key == name).map(|(_, v)| *v);
        let number = |name: &str| field(name).and_then(|v| v.parse::<u32>().ok());
        match field("codec_type") {
            Some("video") if facts.video_codec.is_none() => {
                facts.video_codec = field("codec_name").map(str::to_uppercase);
                facts.width = number("width");
                facts.height = number("height");
                facts.frame_rate = field("avg_frame_rate").and_then(|rate| {
                    let (n, d) = rate.split_once('/')?;
                    let (n, d) = (n.parse::<f64>().ok()?, d.parse::<f64>().ok()?);
                    (d > 0.0 && n > 0.0).then(|| n / d)
                });
            }
            Some("audio") if facts.audio_codec.is_none() => {
                facts.audio_codec = field("codec_name").map(str::to_uppercase);
                facts.sample_rate = number("sample_rate");
                facts.channels = number("channels");
            }
            Some(_) => {}
            None => {
                if let Some(name) = field("format_name") {
                    facts.container = name.split(',').next().unwrap_or(name).to_uppercase();
                }
                facts.seconds = field("duration")
                    .and_then(|d| d.parse::<f64>().ok())
                    .filter(|s| s.is_finite() && *s > 0.0);
                facts.bitrate = field("bit_rate").and_then(|b| b.parse().ok());
            }
        }
    }
    if facts.bitrate.is_none() {
        facts.bitrate = bitrate(length, facts.seconds);
    }
    facts
}

fn bitrate(length: u64, seconds: Option<f64>) -> Option<u64> {
    let seconds = seconds.filter(|s| *s > 0.0)?;
    #[expect(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a file's bits a second, far inside both types"
    )]
    Some((length as f64 * 8.0 / seconds) as u64)
}

/// Reads `size` bytes at `at`, refusing a part larger than `PART_LIMIT` or past the end.
fn part(file: &mut File, at: u64, size: u64, length: u64) -> Option<Vec<u8>> {
    if size > PART_LIMIT || at.checked_add(size)? > length {
        return None;
    }
    file.seek(SeekFrom::Start(at)).ok()?;
    let mut bytes = vec![0; usize::try_from(size).ok()?];
    file.read_exact(&mut bytes).ok()?;
    Some(bytes)
}

fn u16_be(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

fn u32_be(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn u64_be(bytes: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_be_bytes(bytes.get(at..at + 8)?.try_into().ok()?))
}

fn u16_le(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

fn u32_le(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

/// Seconds as a ratio of two counts, where both make sense.
fn ratio(count: u64, per_second: u64) -> Option<f64> {
    #[expect(clippy::cast_precision_loss, reason = "counts of a media file")]
    (count > 0 && per_second > 0).then(|| count as f64 / per_second as f64)
}

/// The boxes of MP4, MOV, M4V and 3GP files (ISO base media and QuickTime).
mod mp4 {
    use super::{Facts, File, Patch, STEPS, part, ratio, u16_be, u32_be, u64_be};
    use std::ops::Range;

    /// Whether a file's first bytes are an MP4 or QuickTime box.
    pub(super) fn starts(head: &[u8]) -> bool {
        matches!(
            head.get(4..8),
            Some(b"ftyp" | b"moov" | b"mdat" | b"free" | b"wide" | b"skip")
        )
    }

    /// The boxes in `data`: each type and body; a box whose size does not fit ends the list.
    fn boxes(data: &[u8]) -> Vec<([u8; 4], &[u8])> {
        places(data)
            .into_iter()
            .map(|(kind, body)| (kind, &data[body]))
            .collect()
    }

    /// The boxes in `data`, each type and where its body lies.
    fn places(data: &[u8]) -> Vec<([u8; 4], Range<usize>)> {
        let mut found = Vec::new();
        let mut at = 0_usize;
        while at + 8 <= data.len() && found.len() < STEPS {
            let Some(size) = u32_be(data, at) else { break };
            let Ok(kind) = <[u8; 4]>::try_from(&data[at + 4..at + 8]) else {
                break;
            };
            let (header, size) = match size {
                0 => (8, data.len() - at),
                1 => match u64_be(data, at + 8).and_then(|s| usize::try_from(s).ok()) {
                    Some(size) => (16, size),
                    None => break,
                },
                size => (8, usize::try_from(size).unwrap_or(usize::MAX)),
            };
            let Some(end) = at.checked_add(size).filter(|end| *end <= data.len()) else {
                break;
            };
            if size < header {
                break;
            }
            found.push((kind, at + header..end));
            at = end;
        }
        found
    }

    fn child<'a>(data: &'a [u8], kind: &[u8; 4]) -> Option<&'a [u8]> {
        boxes(data)
            .into_iter()
            .find(|(k, _)| k == kind)
            .map(|(_, body)| body)
    }

    /// The `moov` box of the file, found among the top-level boxes by their sizes, with where
    /// its body starts and the file's brand.
    fn moov(file: &mut File, length: u64) -> Option<(Vec<u8>, u64, [u8; 4])> {
        let mut at = 0_u64;
        let mut brand = *b"isom";
        for _ in 0..STEPS {
            let header = part(file, at, 16.min(length.saturating_sub(at)), length)?;
            if header.len() < 8 {
                return None;
            }
            let size = u64::from(u32_be(&header, 0)?);
            let (start, size) = match size {
                0 => (8, length - at),
                1 => (16, u64_be(&header, 8)?),
                size => (8, size),
            };
            if size < start {
                return None;
            }
            match &header[4..8] {
                b"ftyp" => {
                    if let Some(bytes) = part(file, at + 8, 4, length) {
                        brand.copy_from_slice(&bytes);
                    }
                }
                b"moov" => {
                    let body = part(file, at + start, size - start, length)?;
                    return Some((body, at + start, brand));
                }
                _ => {}
            }
            at = at.checked_add(size)?;
            if at >= length {
                return None;
            }
        }
        None
    }

    pub(super) fn facts(file: &mut File, length: u64) -> Option<Facts> {
        let (moov, _, brand) = moov(file, length)?;
        let mut facts = Facts {
            container: match &brand {
                b"qt  " => "QuickTime",
                b"3gp4" | b"3gp5" | b"3gp6" | b"3g2a" => "3GP",
                b"M4V " | b"M4VH" | b"M4VP" => "M4V",
                _ => "MP4",
            }
            .into(),
            ..Facts::default()
        };
        if let Some((scale, duration)) = child(&moov, b"mvhd").and_then(times) {
            facts.seconds = ratio(duration, u64::from(scale));
        }
        for (kind, track) in boxes(&moov) {
            if &kind == b"trak" {
                read_track(track, &mut facts);
            }
        }
        Some(facts)
    }

    /// The nine numbers of the matrix at `at` of a header.
    fn matrix(header: &[u8], at: usize) -> Option<[i32; 9]> {
        let mut values = [0; 9];
        for (i, value) in values.iter_mut().enumerate() {
            *value = u32_be(header, at + i * 4)?.cast_signed();
        }
        Some(values)
    }

    /// Where a track header's matrix lies: after the times, which are twice as long in
    /// version 1.
    fn matrix_at(header: &[u8]) -> usize {
        if header.first() == Some(&1) { 52 } else { 40 }
    }

    /// The new matrices of the video tracks, each turned by `quarters` clockwise.
    pub(super) fn turn_patches(file: &mut File, length: u64, quarters: u8) -> Option<Vec<Patch>> {
        let (moov, start, _) = moov(file, length)?;
        // The movie's own matrix is applied after a track's; only one that changes nothing
        // leaves the turn as it is meant.
        let movie = child(&moov, b"mvhd")?;
        let at = if movie.first() == Some(&1) { 48 } else { 36 };
        if let Some([a, b, _, c, d, ..]) = matrix(movie, at)
            && (b != 0 || c != 0 || a <= 0 || d <= 0)
        {
            return None;
        }
        let mut patches = Vec::new();
        for (_, track) in places(&moov).into_iter().filter(|(k, _)| k == b"trak") {
            let body = &moov[track.clone()];
            let handler = child(body, b"mdia").and_then(|media| child(media, b"hdlr"));
            if handler.and_then(|h| h.get(8..12)) != Some(b"vide") {
                continue;
            }
            let (_, header) = places(body).into_iter().find(|(k, _)| k == b"tkhd")?;
            let place = track.start + header.start;
            let header = &body[header];
            let at = matrix_at(header);
            let side = |at: usize| u32_be(header, at).map(i64::from);
            let size = (side(at + 36)?, side(at + 40)?);
            // One that flattens the picture, such as all zeros, takes no turn.
            let [a, b, _, c, d, ..] = matrix(header, at)?.map(i64::from);
            if a * d == b * c {
                return None;
            }
            let turned =
                (0..quarters % 4).try_fold(matrix(header, at)?, |m, _| quarter(m, size))?;
            let mut new = [0; 36];
            for (bytes, value) in new.as_chunks_mut::<4>().0.iter_mut().zip(turned) {
                *bytes = value.to_be_bytes();
            }
            patches.push(Patch {
                at: start + u64::try_from(place + at).ok()?,
                old: header.get(at..at + 36)?.try_into().ok()?,
                new,
            });
        }
        Some(patches)
    }

    /// A track's matrix with a quarter turn clockwise after it, moved so that the picture, of
    /// this size in the matrix's own 65536ths, starts at the top left corner again.
    pub(super) fn quarter(
        [a, b, u, c, d, v, _, _, w]: [i32; 9],
        size: (i64, i64),
    ) -> Option<[i32; 9]> {
        // Across becomes down, and down becomes across, backwards.
        let (a, b, c, d) = (b.checked_neg()?, a, d.checked_neg()?, c);
        let least = |across: i32, down: i32| {
            let (x, y) = (
                i128::from(across) * i128::from(size.0),
                i128::from(down) * i128::from(size.1),
            );
            i32::try_from(-((x.min(0) + y.min(0)) >> 16)).ok()
        };
        Some([a, b, u, c, d, v, least(a, c)?, least(b, d)?, w])
    }

    /// The turn a track header's matrix gives: 90 when it maps across to down, and so on, of a
    /// mirrored picture too, whose sides change places the same.
    fn turn(header: &[u8]) -> u16 {
        let at = matrix_at(header);
        let value = |i: usize| u32_be(header, at + i * 4).map(|v| v.cast_signed());
        match (value(0), value(1), value(3), value(4)) {
            (Some(0), Some(b), Some(c), Some(0)) if b > 0 && c != 0 => 90,
            (Some(a), Some(0), Some(0), Some(d)) if a < 0 && d < 0 => 180,
            (Some(0), Some(b), Some(c), Some(0)) if b < 0 && c != 0 => 270,
            _ => 0,
        }
    }

    /// The time scale and duration of a movie or media header (`mvhd`, `mdhd`), version 0 or 1.
    fn times(header: &[u8]) -> Option<(u32, u64)> {
        if header.first() == Some(&1) {
            Some((u32_be(header, 20)?, u64_be(header, 24)?))
        } else {
            Some((u32_be(header, 12)?, u64::from(u32_be(header, 16)?)))
        }
    }

    /// A track's codec and, for video, its picture size and frame rate; for sound its rate
    /// and channels. The first track of each kind counts.
    fn read_track(track: &[u8], facts: &mut Facts) -> Option<()> {
        let media = child(track, b"mdia")?;
        let handler = child(media, b"hdlr")?.get(8..12)?;
        let (scale, duration) = times(child(media, b"mdhd")?)?;
        let table = child(child(media, b"minf")?, b"stbl")?;
        let description = child(table, b"stsd")?;
        let (format, entry) = boxes(description.get(8..)?).into_iter().next()?;
        match handler {
            b"vide" if facts.video_codec.is_none() => {
                facts.video_codec = Some(codec(&format));
                facts.turn = child(track, b"tkhd").map_or(0, turn);
                facts.width = u16_be(entry, 24).map(u32::from).filter(|w| *w > 0);
                facts.height = u16_be(entry, 26).map(u32::from).filter(|h| *h > 0);
                let times = child(table, b"stts")?;
                let entries = u32_be(times, 4)?;
                let mut samples = 0_u64;
                for i in 0..usize::try_from(entries).ok()?.min(STEPS) {
                    samples += u64::from(u32_be(times, 8 + i * 8)?);
                }
                // Frames over the track's own length.
                facts.frame_rate = ratio(duration, u64::from(scale))
                    .filter(|seconds| *seconds > 0.0)
                    .and_then(|seconds| ratio(samples, 1).map(|n| n / seconds));
            }
            b"soun" if facts.audio_codec.is_none() => {
                facts.audio_codec = Some(codec(&format));
                facts.channels = u16_be(entry, 16).map(u32::from).filter(|c| *c > 0);
                facts.sample_rate = u32_be(entry, 24).map(|rate| rate >> 16).filter(|r| *r > 0);
            }
            _ => {}
        }
        Some(())
    }

    /// The name of a sample entry's format.
    fn codec(format: &[u8; 4]) -> String {
        match format {
            b"avc1" | b"avc3" => "H.264".into(),
            b"hvc1" | b"hev1" => "HEVC (H.265)".into(),
            b"av01" => "AV1".into(),
            b"vp09" => "VP9".into(),
            b"vp08" => "VP8".into(),
            b"mp4v" => "MPEG-4 Part 2".into(),
            b"mp4a" => "AAC".into(),
            b"ac-3" => "AC-3".into(),
            b"ec-3" => "E-AC-3".into(),
            b"Opus" => "Opus".into(),
            b"alac" => "ALAC".into(),
            b"fLaC" => "FLAC".into(),
            b".mp3" => "MP3".into(),
            b"samr" => "AMR".into(),
            b"jpeg" => "Motion JPEG".into(),
            other => String::from_utf8_lossy(other).trim().to_owned(),
        }
    }

    /// The cover in the iTunes list of the movie's user data: `moov/udta/meta/ilst/covr/data`.
    pub(super) fn cover(file: &mut File, length: u64) -> Option<Vec<u8>> {
        let (moov, ..) = moov(file, length)?;
        let meta = child(child(&moov, b"udta")?, b"meta")?;
        // An ISO `meta` box has a version and flags before its children; QuickTime's has not.
        let items = child(meta.get(4..)?, b"ilst").or_else(|| child(meta, b"ilst"))?;
        let data = child(child(items, b"covr")?, b"data")?;
        let picture = data.get(8..)?;
        (!picture.is_empty() && picture.len() <= super::COVER_LIMIT).then(|| picture.to_vec())
    }

    #[cfg(test)]
    pub(super) fn sized(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut out = u32::try_from(body.len() + 8)
            .unwrap_or(0)
            .to_be_bytes()
            .to_vec();
        out.extend_from_slice(kind);
        out.extend_from_slice(body);
        out
    }
}

/// The elements of Matroska and WebM files (EBML).
mod matroska {
    use super::{COVER_LIMIT, Facts, File, STEPS, part};

    const SEGMENT: u64 = 0x1853_8067;
    const INFO: u64 = 0x1549_A966;
    const TRACKS: u64 = 0x1654_AE6B;
    const ATTACHMENTS: u64 = 0x1941_A469;
    const CLUSTER: u64 = 0x1F43_B675;
    const PROJECTION: u64 = 0x7670;
    const POSE_ROLL: u64 = 0x7675;
    /// A size of all ones: the element runs to the end of its parent.
    const UNKNOWN: u64 = u64::MAX;

    /// A variable-length number at `at`: its value and length. An ID keeps its marker bit, a
    /// size loses it; a size of all ones is `UNKNOWN`.
    fn number(data: &[u8], at: usize, id: bool) -> Option<(u64, usize)> {
        let first = *data.get(at)?;
        let width = usize::try_from(first.leading_zeros()).ok()? + 1;
        if width > 8 {
            return None;
        }
        let bytes = data.get(at..at + width)?;
        let mut value = 0_u64;
        for byte in bytes {
            value = (value << 8) | u64::from(*byte);
        }
        if id {
            return Some((value, width));
        }
        let marker = 1_u64 << (7 * width);
        let value = value & (marker - 1);
        Some((if value == marker - 1 { UNKNOWN } else { value }, width))
    }

    /// The elements in `data`: each ID and body.
    fn elements(data: &[u8]) -> Vec<(u64, &[u8])> {
        let mut found = Vec::new();
        let mut at = 0;
        while at < data.len() && found.len() < STEPS {
            let Some((id, id_width)) = number(data, at, true) else {
                break;
            };
            let Some((size, size_width)) = number(data, at + id_width, false) else {
                break;
            };
            let start = at + id_width + size_width;
            let end = if size == UNKNOWN {
                data.len()
            } else {
                match usize::try_from(size)
                    .ok()
                    .and_then(|s| start.checked_add(s))
                {
                    Some(end) if end <= data.len() => end,
                    _ => break,
                }
            };
            found.push((id, &data[start..end]));
            at = end;
        }
        found
    }

    fn unsigned(body: &[u8]) -> Option<u64> {
        (body.len() <= 8 && !body.is_empty()).then(|| {
            body.iter()
                .fold(0_u64, |value, byte| (value << 8) | u64::from(*byte))
        })
    }

    fn float(body: &[u8]) -> Option<f64> {
        match body.len() {
            4 => Some(f64::from(f32::from_be_bytes(body.try_into().ok()?))),
            8 => Some(f64::from_be_bytes(body.try_into().ok()?)),
            _ => None,
        }
        .filter(|value| value.is_finite())
    }

    fn text(body: &[u8]) -> String {
        String::from_utf8_lossy(body)
            .trim_end_matches('\0')
            .trim()
            .to_owned()
    }

    /// The facts of the file and the cover it carries, from its Info, Tracks and Attachments;
    /// the search stops at an element of unknown size or that does not read, and at the first
    /// cluster once a track is known, keeping what it read.
    pub(super) fn facts(file: &mut File, length: u64) -> Option<(Facts, Option<Vec<u8>>)> {
        let head = part(file, 0, 64.min(length), length)?;
        let (_, id_width) = number(&head, 0, true)?;
        let (size, size_width) = number(&head, id_width, false)?;
        let header_end = u64::try_from(id_width + size_width)
            .ok()?
            .checked_add(size)?;
        let ebml = part(
            file,
            u64::try_from(id_width + size_width).ok()?,
            size,
            length,
        )?;
        let webm = elements(&ebml)
            .into_iter()
            .any(|(id, body)| id == 0x4282 && text(body) == "webm");
        let mut facts = Facts {
            container: if webm { "WebM" } else { "Matroska" }.into(),
            ..Facts::default()
        };
        let mut cover = None;
        // The segment's header, then its children one by one, each read or skipped by its size.
        let top = part(
            file,
            header_end,
            16.min(length.saturating_sub(header_end)),
            length,
        )?;
        let (id, id_width) = number(&top, 0, true)?;
        let (size, size_width) = number(&top, id_width, false)?;
        if id != SEGMENT {
            return Some((facts, None));
        }
        let mut at = header_end + u64::try_from(id_width + size_width).ok()?;
        let end = if size == UNKNOWN {
            length
        } else {
            at.saturating_add(size).min(length)
        };
        let mut scale = 1_000_000_u64;
        let mut duration = None;
        for _ in 0..STEPS {
            if at >= end {
                break;
            }
            let Some(header) = part(file, at, 12.min(end - at), length) else {
                break;
            };
            let Some(((id, id_width), (size, size_width))) =
                number(&header, 0, true).and_then(|id| Some((id, number(&header, id.1, false)?)))
            else {
                break;
            };
            let start = at + u64::try_from(id_width + size_width).unwrap_or(u64::MAX / 2);
            if size == UNKNOWN {
                break;
            }
            match id {
                INFO => {
                    let body = part(file, start, size, length).unwrap_or_default();
                    for (id, value) in elements(&body) {
                        match id {
                            0x2A_D7B1 => scale = unsigned(value).unwrap_or(scale),
                            0x4489 => duration = float(value),
                            _ => {}
                        }
                    }
                }
                TRACKS => {
                    read_tracks(
                        &part(file, start, size, length).unwrap_or_default(),
                        &mut facts,
                    );
                }
                ATTACHMENTS if size <= u64::try_from(2 * COVER_LIMIT).unwrap_or(u64::MAX) => {
                    cover = part(file, start, size, length).and_then(|b| attached_cover(&b));
                }
                // The tracks are read; a cover kept after the clusters is not looked for.
                CLUSTER if facts.video_codec.is_some() || facts.audio_codec.is_some() => break,
                _ => {}
            }
            let Some(next) = start.checked_add(size) else {
                break;
            };
            at = next;
        }
        #[expect(
            clippy::cast_precision_loss,
            reason = "a timestamp scale in nanoseconds"
        )]
        let scale = scale as f64;
        facts.seconds = duration.map(|d| d * scale / 1e9).filter(|s| *s > 0.0);
        Some((facts, cover))
    }

    /// The turn a video's projection gives: its roll counts anticlockwise.
    fn projected_turn(projection: &[u8]) -> u16 {
        let roll = elements(projection)
            .into_iter()
            .find(|(id, _)| *id == POSE_ROLL)
            .and_then(|(_, value)| float(value))
            .unwrap_or(0.0);
        let near = |degrees: f64| ((-roll).rem_euclid(360.0) - degrees).abs() < 0.5;
        [90_u16, 180, 270]
            .into_iter()
            .find(|degrees| near(f64::from(*degrees)))
            .unwrap_or(0)
    }

    fn read_tracks(body: &[u8], facts: &mut Facts) {
        for (id, entry) in elements(body) {
            if id != 0xAE {
                continue;
            }
            let fields = elements(entry);
            let kind = fields
                .iter()
                .find(|(id, _)| *id == 0x83)
                .and_then(|(_, v)| unsigned(v));
            let codec = fields
                .iter()
                .find(|(id, _)| *id == 0x86)
                .map(|(_, v)| text(v));
            match kind {
                Some(1) if facts.video_codec.is_none() => {
                    facts.video_codec = codec.map(|c| name(&c));
                    let frame = fields
                        .iter()
                        .find(|(id, _)| *id == 0x23_E383)
                        .and_then(|(_, v)| unsigned(v));
                    #[expect(clippy::cast_precision_loss, reason = "nanoseconds a frame")]
                    let rate = frame.filter(|ns| *ns > 0).map(|ns| 1e9 / ns as f64);
                    facts.frame_rate = rate;
                    if let Some((_, video)) = fields.iter().find(|(id, _)| *id == 0xE0) {
                        for (id, value) in elements(video) {
                            if id == PROJECTION {
                                facts.turn = projected_turn(value);
                                continue;
                            }
                            let value = unsigned(value).and_then(|v| u32::try_from(v).ok());
                            match id {
                                0xB0 => facts.width = value,
                                0xBA => facts.height = value,
                                _ => {}
                            }
                        }
                    }
                }
                Some(2) if facts.audio_codec.is_none() => {
                    facts.audio_codec = codec.map(|c| name(&c));
                    if let Some((_, audio)) = fields.iter().find(|(id, _)| *id == 0xE1) {
                        for (id, value) in elements(audio) {
                            match id {
                                0xB5 => facts.sample_rate = float(value).and_then(hertz),
                                0x9F => {
                                    facts.channels =
                                        unsigned(value).and_then(|c| u32::try_from(c).ok());
                                }
                                _ => {}
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }

    /// A sampling rate in whole hertz, where it is one.
    fn hertz(rate: f64) -> Option<u32> {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "checked to lie between 0 and ten million"
        )]
        (rate > 0.0 && rate < 1e7).then_some(rate as u32)
    }

    /// The picture among the attached files: an image, the one named cover first.
    fn attached_cover(body: &[u8]) -> Option<Vec<u8>> {
        let mut pictures: Vec<(bool, &[u8])> = Vec::new();
        for (id, file) in elements(body) {
            if id != 0x61A7 {
                continue;
            }
            let fields = elements(file);
            let field = |wanted: u64| fields.iter().find(|(id, _)| *id == wanted).map(|(_, v)| *v);
            let image = field(0x4660).is_some_and(|mime| text(mime).starts_with("image/"));
            let named =
                field(0x466E).is_some_and(|name| text(name).to_lowercase().starts_with("cover"));
            if let Some(data) =
                field(0x465C).filter(|d| image && !d.is_empty() && d.len() <= COVER_LIMIT)
            {
                pictures.push((named, data));
            }
        }
        pictures.sort_by_key(|(named, _)| !named);
        pictures.first().map(|(_, data)| data.to_vec())
    }

    /// The name of a Matroska codec ID.
    fn name(codec: &str) -> String {
        match codec {
            "V_MPEG4/ISO/AVC" => "H.264".into(),
            "V_MPEGH/ISO/HEVC" => "HEVC (H.265)".into(),
            "V_AV1" => "AV1".into(),
            "V_VP8" => "VP8".into(),
            "V_VP9" => "VP9".into(),
            "V_MPEG4/ISO/ASP" => "MPEG-4 Part 2".into(),
            "V_MPEG2" => "MPEG-2".into(),
            "V_MJPEG" => "Motion JPEG".into(),
            "A_AAC" => "AAC".into(),
            "A_OPUS" => "Opus".into(),
            "A_VORBIS" => "Vorbis".into(),
            "A_AC3" => "AC-3".into(),
            "A_EAC3" => "E-AC-3".into(),
            "A_DTS" => "DTS".into(),
            "A_FLAC" => "FLAC".into(),
            "A_MPEG/L3" => "MP3".into(),
            other if other.starts_with("A_AAC") => "AAC".into(),
            other if other.starts_with("A_PCM") => "PCM".into(),
            other => other
                .trim_start_matches("V_")
                .trim_start_matches("A_")
                .to_owned(),
        }
    }
}

/// The headers of AVI files (RIFF).
mod avi {
    use super::{Facts, File, STEPS, part, ratio, u16_le, u32_le};

    /// The chunks in `data`: each four-character code and body, padded to an even length.
    fn chunks(data: &[u8]) -> Vec<([u8; 4], &[u8])> {
        let mut found = Vec::new();
        let mut at = 0_usize;
        while at + 8 <= data.len() && found.len() < STEPS {
            let Ok(code) = <[u8; 4]>::try_from(&data[at..at + 4]) else {
                break;
            };
            let Some(size) = u32_le(data, at + 4).and_then(|s| usize::try_from(s).ok()) else {
                break;
            };
            let Some(end) = (at + 8).checked_add(size).filter(|end| *end <= data.len()) else {
                break;
            };
            found.push((code, &data[at + 8..end]));
            at = end + (size & 1);
        }
        found
    }

    pub(super) fn facts(file: &mut File, length: u64) -> Option<Facts> {
        // The header list comes first; a megabyte holds it.
        let head = part(
            file,
            12,
            (1024 * 1024).min(length.saturating_sub(12)),
            length,
        )?;
        let (_, list) = chunks(&head)
            .into_iter()
            .find(|(code, body)| code == b"LIST" && body.get(..4) == Some(b"hdrl"))?;
        let mut facts = Facts {
            container: "AVI".into(),
            ..Facts::default()
        };
        for (code, body) in chunks(list.get(4..)?) {
            if &code == b"avih" {
                let micros = u32_le(body, 0).map_or(0, u64::from);
                let frames = u32_le(body, 16).map_or(0, u64::from);
                facts.seconds = ratio(frames.saturating_mul(micros), 1_000_000);
                facts.width = u32_le(body, 32).filter(|w| *w > 0);
                facts.height = u32_le(body, 36).filter(|h| *h > 0);
            } else if &code == b"LIST" && body.get(..4) == Some(b"strl") {
                read_stream(body.get(4..).unwrap_or_default(), &mut facts);
            }
        }
        Some(facts)
    }

    /// A stream's codec and, for video, its frame rate; for sound its rate and channels. The
    /// first stream of each kind counts; one that does not read is left out.
    fn read_stream(list: &[u8], facts: &mut Facts) -> Option<()> {
        let parts = chunks(list);
        let header = parts.iter().find(|(c, _)| c == b"strh").map(|(_, b)| *b)?;
        let format = parts.iter().find(|(c, _)| c == b"strf").map(|(_, b)| *b);
        match header.get(..4)? {
            b"vids" if facts.video_codec.is_none() => {
                facts.video_codec = Some(video_codec(header.get(4..8)?));
                let (scale, rate) = (u32_le(header, 20)?, u32_le(header, 24)?);
                facts.frame_rate = ratio(u64::from(rate), u64::from(scale));
            }
            b"auds" if facts.audio_codec.is_none() => {
                let format = format?;
                facts.audio_codec = Some(audio_codec(u16_le(format, 0)?));
                facts.channels = u16_le(format, 2).map(u32::from).filter(|c| *c > 0);
                facts.sample_rate = u32_le(format, 4).filter(|r| *r > 0);
            }
            _ => {}
        }
        Some(())
    }

    fn video_codec(handler: &[u8]) -> String {
        let code = String::from_utf8_lossy(handler).to_uppercase();
        match code.trim() {
            "H264" | "X264" | "AVC1" => "H.264".into(),
            "XVID" | "DIVX" | "DX50" | "FMP4" => "MPEG-4 Part 2".into(),
            "MJPG" => "Motion JPEG".into(),
            "HEVC" | "H265" => "HEVC (H.265)".into(),
            other => other.to_owned(),
        }
    }

    fn audio_codec(tag: u16) -> String {
        match tag {
            0x0001 => "PCM".into(),
            0x0055 => "MP3".into(),
            0x0050 => "MPEG audio".into(),
            0x00FF | 0x1610 => "AAC".into(),
            0x2000 => "AC-3".into(),
            0x2001 => "DTS".into(),
            other => format!("format {other:#06x}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn file_of(bytes: &[u8]) -> Result<(std::path::PathBuf, File), Box<dyn std::error::Error>> {
        let path = crate::files::scratch_folder("video").join("clip");
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)?;
        file.write_all(bytes)?;
        Ok((path.clone(), File::open(&path)?))
    }

    /// A small MP4: a 10-second movie with a 1920 × 1080 H.264 track of 300 frames and an AAC
    /// track at 48 kHz in stereo.
    fn mp4_bytes() -> Vec<u8> {
        use mp4::sized;
        let mut mvhd = vec![0; 4];
        mvhd.extend_from_slice(&[0; 8]);
        mvhd.extend_from_slice(&1000_u32.to_be_bytes());
        mvhd.extend_from_slice(&10_000_u32.to_be_bytes());
        let track = |handler: &[u8; 4], entry: Vec<u8>, frames: u32| {
            let mut mdhd = vec![0; 12];
            mdhd.extend_from_slice(&600_u32.to_be_bytes());
            mdhd.extend_from_slice(&6000_u32.to_be_bytes());
            let mut hdlr = vec![0; 8];
            hdlr.extend_from_slice(handler);
            let mut stsd = vec![0, 0, 0, 0, 0, 0, 0, 1];
            stsd.extend(entry);
            let mut stts = vec![0, 0, 0, 0, 0, 0, 0, 1];
            stts.extend_from_slice(&frames.to_be_bytes());
            stts.extend_from_slice(&20_u32.to_be_bytes());
            let stbl = [sized(b"stsd", &stsd), sized(b"stts", &stts)].concat();
            let minf = sized(b"stbl", &stbl);
            let mdia = [
                sized(b"mdhd", &mdhd),
                sized(b"hdlr", &hdlr),
                sized(b"minf", &minf),
            ]
            .concat();
            // A phone filming upright: the video track turned a quarter clockwise.
            let mut tkhd = vec![0; 40];
            let quarter: [i32; 9] = if handler == b"vide" {
                [0, 0x1_0000, 0, -0x1_0000, 0, 0, 0, 0, 0x4000_0000]
            } else {
                [0x1_0000, 0, 0, 0, 0x1_0000, 0, 0, 0, 0x4000_0000]
            };
            for value in quarter {
                tkhd.extend_from_slice(&value.to_be_bytes());
            }
            tkhd.extend_from_slice(&[0; 8]);
            sized(
                b"trak",
                &[sized(b"tkhd", &tkhd), sized(b"mdia", &mdia)].concat(),
            )
        };
        let mut visual = vec![0; 24];
        visual.extend_from_slice(&1920_u16.to_be_bytes());
        visual.extend_from_slice(&1080_u16.to_be_bytes());
        visual.extend_from_slice(&[0; 50]);
        let mut audio = vec![0; 16];
        audio.extend_from_slice(&2_u16.to_be_bytes());
        audio.extend_from_slice(&[0; 6]);
        audio.extend_from_slice(&(48_000_u32 << 16).to_be_bytes());
        let cover = [sized(
            b"data",
            &[[0, 0, 0, 13, 0, 0, 0, 0].as_slice(), b"\x89PNG"].concat(),
        )]
        .concat();
        let ilst = sized(b"ilst", &sized(b"covr", &cover));
        let meta = sized(
            b"meta",
            &[vec![0, 0, 0, 0], sized(b"hdlr", &[0; 24]), ilst].concat(),
        );
        let moov = [
            sized(b"mvhd", &mvhd),
            track(b"vide", sized(b"avc1", &visual), 300),
            track(b"soun", sized(b"mp4a", &audio), 470),
            sized(b"udta", &meta),
        ]
        .concat();
        [
            sized(b"ftyp", b"isom\0\0\0\0"),
            sized(b"mdat", &[0; 32]),
            sized(b"moov", &moov),
        ]
        .concat()
    }

    #[test]
    fn an_mp4_says_its_length_size_rate_and_codecs() -> Result<(), Box<dyn std::error::Error>> {
        let (path, _) = file_of(&mp4_bytes())?;
        let result = (|| -> Result<(), Box<dyn std::error::Error>> {
            let found = facts(&path).ok_or("no facts")?;
            assert_eq!(found.container, "MP4");
            assert_eq!(found.seconds, Some(10.0));
            assert_eq!((found.width, found.height), (Some(1920), Some(1080)));
            assert_eq!(found.turn, 90, "filmed upright");
            assert_eq!(found.shown_size(), Some((1080, 1920)));
            assert_eq!(found.frame_rate, Some(30.0));
            assert_eq!(found.video_codec.as_deref(), Some("H.264"));
            assert_eq!(found.audio_codec.as_deref(), Some("AAC"));
            assert_eq!((found.sample_rate, found.channels), (Some(48_000), Some(2)));
            assert!(found.bitrate.is_some_and(|b| b > 0));
            assert_eq!(cover(&path).as_deref(), Some(b"\x89PNG".as_slice()));
            Ok(())
        })();
        std::fs::remove_dir_all(path.parent().ok_or("no folder")?)?;
        result
    }

    #[test]
    fn a_turn_changes_the_video_tracks_matrix_alone() -> Result<(), Box<dyn std::error::Error>> {
        let bytes = mp4_bytes();
        let (path, mut file) = file_of(&bytes)?;
        let result = (|| -> Result<(), Box<dyn std::error::Error>> {
            assert_eq!(keeps(&path), Keeps::Header);
            // The clip says a quarter already.
            for (quarters, shown) in [(1, 180), (2, 270), (3, 0)] {
                let patches = turn_patches(&mut file, quarters)?;
                assert_eq!(patches.len(), 1, "the sound has no turn");
                let mut turned = bytes.clone();
                let at = usize::try_from(patches[0].at)?;
                assert_eq!(turned[at..at + 36], patches[0].old);
                turned[at..at + 36].copy_from_slice(&patches[0].new);
                let (copy, _) = file_of(&turned)?;
                let found = facts(&copy).ok_or("no facts")?.turn;
                std::fs::remove_dir_all(copy.parent().ok_or("no folder")?)?;
                assert_eq!(found, shown);
            }
            Ok(())
        })();
        std::fs::remove_dir_all(path.parent().ok_or("no folder")?)?;
        result
    }

    /// The matrices phones and FFmpeg write for a picture of 1920 × 1080: each quarter starts at
    /// the top left corner again, and four give the first.
    #[test]
    fn quarter_turns_keep_the_picture_in_its_corner() {
        const ONE: i32 = 0x1_0000;
        const W: i32 = 0x4000_0000;
        let size = (1920 << 16, 1080 << 16);
        let upright = [ONE, 0, 0, 0, ONE, 0, 0, 0, W];
        let mut matrix = upright;
        for expected in [
            [0, ONE, 0, -ONE, 0, 0, 1080 << 16, 0, W],
            [-ONE, 0, 0, 0, -ONE, 0, 1920 << 16, 1080 << 16, W],
            [0, -ONE, 0, ONE, 0, 0, 0, 1920 << 16, W],
            upright,
        ] {
            matrix = mp4::quarter(matrix, size).unwrap();
            assert_eq!(matrix, expected);
        }
        let most = (i64::from(u32::MAX), i64::from(u32::MAX));
        assert_eq!(mp4::quarter([i32::MIN; 9], most), None);
        assert_eq!(mp4::quarter([i32::MAX; 9], most), None, "never a panic");
    }

    /// An EBML element of this ID, its size written in one byte.
    fn element(id: &[u8], body: &[u8]) -> Vec<u8> {
        let mut out = id.to_vec();
        out.push(0x80 | u8::try_from(body.len()).unwrap_or(0x7F));
        out.extend_from_slice(body);
        out
    }

    #[test]
    fn a_webm_says_its_tracks_and_length() -> Result<(), Box<dyn std::error::Error>> {
        let header = element(&[0x1A, 0x45, 0xDF, 0xA3], &element(&[0x42, 0x82], b"webm"));
        let info = element(
            &[0x15, 0x49, 0xA9, 0x66],
            &[
                element(&[0x2A, 0xD7, 0xB1], &[0x0F, 0x42, 0x40]),
                element(&[0x44, 0x89], &2500.0_f32.to_be_bytes()),
            ]
            .concat(),
        );
        let video = element(
            &[0xAE],
            &[
                element(&[0x83], &[1]),
                element(&[0x86], b"V_VP9"),
                element(&[0x23, 0xE3, 0x83], &40_000_000_u32.to_be_bytes()),
                element(
                    &[0xE0],
                    &[
                        element(&[0xB0], &[0x05, 0x00]),
                        element(&[0xBA], &[0x02, 0xD0]),
                    ]
                    .concat(),
                ),
            ]
            .concat(),
        );
        let audio = element(
            &[0xAE],
            &[
                element(&[0x83], &[2]),
                element(&[0x86], b"A_OPUS"),
                element(
                    &[0xE1],
                    &[
                        element(&[0xB5], &48_000.0_f32.to_be_bytes()),
                        element(&[0x9F], &[2]),
                    ]
                    .concat(),
                ),
            ]
            .concat(),
        );
        let tracks = element(&[0x16, 0x54, 0xAE, 0x6B], &[video, audio].concat());
        let segment = element(&[0x18, 0x53, 0x80, 0x67], &[info, tracks].concat());
        let (path, _) = file_of(&[header, segment].concat())?;
        let result = (|| -> Result<(), Box<dyn std::error::Error>> {
            let found = facts(&path).ok_or("no facts")?;
            assert_eq!(found.container, "WebM");
            assert_eq!(found.seconds, Some(2.5));
            assert_eq!((found.width, found.height), (Some(1280), Some(720)));
            assert_eq!(found.frame_rate, Some(25.0));
            assert_eq!(found.video_codec.as_deref(), Some("VP9"));
            assert_eq!(found.audio_codec.as_deref(), Some("Opus"));
            assert_eq!((found.sample_rate, found.channels), (Some(48_000), Some(2)));
            Ok(())
        })();
        std::fs::remove_dir_all(path.parent().ok_or("no folder")?)?;
        result
    }

    #[test]
    fn an_avi_says_its_headers() -> Result<(), Box<dyn std::error::Error>> {
        let chunk = |code: &[u8; 4], body: &[u8]| {
            let mut out = code.to_vec();
            out.extend_from_slice(&u32::try_from(body.len()).unwrap_or(0).to_le_bytes());
            out.extend_from_slice(body);
            out
        };
        let mut avih = vec![0; 56];
        avih[0..4].copy_from_slice(&40_000_u32.to_le_bytes());
        avih[16..20].copy_from_slice(&250_u32.to_le_bytes());
        avih[32..36].copy_from_slice(&640_u32.to_le_bytes());
        avih[36..40].copy_from_slice(&480_u32.to_le_bytes());
        let mut strh = vec![0; 56];
        strh[0..4].copy_from_slice(b"vids");
        strh[4..8].copy_from_slice(b"XVID");
        strh[20..24].copy_from_slice(&1_u32.to_le_bytes());
        strh[24..28].copy_from_slice(&25_u32.to_le_bytes());
        let strl = chunk(
            b"LIST",
            &[b"strl".as_slice(), &chunk(b"strh", &strh)].concat(),
        );
        let hdrl = chunk(
            b"LIST",
            &[b"hdrl".as_slice(), &chunk(b"avih", &avih), &strl].concat(),
        );
        let riff = [b"RIFF".as_slice(), &[0; 4], b"AVI ", &hdrl].concat();
        let (path, _) = file_of(&riff)?;
        let result = (|| -> Result<(), Box<dyn std::error::Error>> {
            let found = facts(&path).ok_or("no facts")?;
            assert_eq!(found.container, "AVI");
            assert_eq!(found.seconds, Some(10.0));
            assert_eq!((found.width, found.height), (Some(640), Some(480)));
            assert_eq!(found.frame_rate, Some(25.0));
            assert_eq!(found.video_codec.as_deref(), Some("MPEG-4 Part 2"));
            Ok(())
        })();
        std::fs::remove_dir_all(path.parent().ok_or("no folder")?)?;
        result
    }

    #[test]
    fn broken_and_hostile_containers_give_no_facts_and_no_panic()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut cases: Vec<Vec<u8>> = vec![
            // A box claiming more than the file.
            [
                mp4::sized(b"ftyp", b"isom"),
                vec![0xFF, 0xFF, 0xFF, 0xFF],
                b"moov".to_vec(),
            ]
            .concat(),
            // A box of size 1 with a huge 64-bit size.
            [
                mp4::sized(b"ftyp", b"isom"),
                vec![0, 0, 0, 1],
                b"moov".to_vec(),
                vec![0xFF; 8],
            ]
            .concat(),
            // An EBML header whose size runs past the end.
            vec![0x1A, 0x45, 0xDF, 0xA3, 0x08, 0x42],
            // A RIFF AVI with a chunk larger than the file.
            [
                b"RIFF".as_slice(),
                &[0; 4],
                b"AVI LIST",
                &[0xFF, 0xFF, 0xFF, 0x7F],
            ]
            .concat(),
        ];
        let mut truncated = mp4_bytes();
        truncated.truncate(truncated.len() - 40);
        cases.push(truncated);
        for bytes in cases {
            let (path, _) = file_of(&bytes)?;
            let found = facts(&path);
            let _ = cover(&path);
            std::fs::remove_dir_all(path.parent().ok_or("no folder")?)?;
            assert!(
                found
                    .as_ref()
                    .is_none_or(|f| f.width.is_none_or(|w| w < 100_000)),
                "{found:?}"
            );
        }
        Ok(())
    }

    #[test]
    fn ffprobe_text_gives_the_facts_of_other_containers() {
        // As `ffprobe -of compact=p=0` prints it: a stream's name before its type.
        let text = "codec_name=mpeg2video|codec_type=video|width=720|height=576|avg_frame_rate=25/1\n\
                    codec_name=mp2|codec_type=audio|sample_rate=48000|channels=2\n\
                    format_name=mpeg|duration=12.500000|bit_rate=N/A\n";
        let found = from_probe(text, 1_000_000);
        assert_eq!(found.container, "MPEG");
        assert_eq!(found.video_codec.as_deref(), Some("MPEG2VIDEO"));
        assert_eq!(found.audio_codec.as_deref(), Some("MP2"));
        assert_eq!((found.width, found.height), (Some(720), Some(576)));
        assert_eq!(found.frame_rate, Some(25.0));
        assert_eq!((found.sample_rate, found.channels), (Some(48_000), Some(2)));
        assert_eq!(found.seconds, Some(12.5));
        assert_eq!(found.bitrate, Some(640_000));
    }
}
