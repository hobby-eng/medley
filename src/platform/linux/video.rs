//! A video's facts and a frame of it through FFmpeg's `ffprobe` and `ffmpeg`, where installed:
//! the facts for containers Medley does not read itself, the frame for the tile and the details'
//! picture. Both run as the other file tools do, by absolute path with a deadline and a limit,
//! read only the file itself (`-protocol_whitelist file`, whatever the file says it is) and use
//! one thread each, so tiles drawn side by side do not crowd the computer.
use super::tools::{Failure, absolute, run, run_into};
use crate::media::heif::Transform;
use crate::platform::video::{Frame, Playing};
use std::ffi::OsStr;
use std::path::Path;
use std::process::Stdio;

const FFPROBE: &str = "/usr/bin/ffprobe";
const FFMPEG: &str = "/usr/bin/ffmpeg";
const NO_FFMPEG: &str = "This needs FFmpeg: install ffmpeg.";

/// What `ffprobe` says of the file's streams and container, one compact line each, or `None`
/// where FFmpeg is not installed or cannot read it.
pub fn probe(path: &Path) -> Option<String> {
    let arguments: [&OsStr; 11] = [
        "-v".as_ref(),
        "error".as_ref(),
        "-protocol_whitelist".as_ref(),
        "file".as_ref(),
        "-show_entries".as_ref(),
        "format=format_name,duration,bit_rate:stream=codec_type,codec_name,width,height,avg_frame_rate,sample_rate,channels"
            .as_ref(),
        "-of".as_ref(),
        "compact=p=0".as_ref(),
        "-threads".as_ref(),
        "1".as_ref(),
        absolute(path).ok()?,
    ];
    let text = run(FFPROBE, &arguments, NO_FFMPEG).ok()?;
    Some(String::from_utf8_lossy(&text).into_owned())
}

/// A frame a second into the video, else its first for a shorter one, `width` pixels wide, as
/// a PNG file; none where FFmpeg is not installed or the video gives none, which asking again
/// does not change; later where FFmpeg was stopped for StegoCode or ran out of time.
pub fn frame(path: &Path, width: u32) -> Frame {
    let Ok(path) = absolute(path) else {
        return Frame::None;
    };
    for at in ["1", "0"] {
        match frame_at(path, width, at) {
            Ok(png) if !png.is_empty() => return Frame::Png(png),
            Ok(_) | Err(Failure::Final(_)) => {}
            Err(Failure::Later(_)) => return Frame::Later,
        }
    }
    Frame::None
}

/// Whether FFmpeg is there to play videos with.
pub fn can_play() -> bool {
    Path::new(FFMPEG).is_file()
}

/// Plays the video from `from` seconds: its frames come `width` × `height` pixels, RGBA, the
/// picture fitted in and the rest black, on the first child's standard output; its sound, when
/// `sound` is asked, comes as 16-bit stereo at 48 kHz on the second's. FFmpeg reads the file at
/// the pace it plays (`-re`), takes only files, and gets no terminal.
pub fn play(
    path: &Path,
    from: f64,
    (width, height): (u32, u32),
    sound: bool,
    speed: f64,
) -> Result<Playing, String> {
    if !can_play() {
        return Err(NO_FFMPEG.into());
    }
    if super::tools::held() {
        return Err("Paused while StegoCode is open.".into());
    }
    let path = absolute(path)?;
    let from = format!("{:.3}", from.max(0.0));
    // FFmpeg 6.1 and later first send half a second at once unless told not to, which would
    // put the picture ahead of the sound.
    let burst: &[&OsStr] = if sends_no_burst() {
        &["-readrate_initial_burst".as_ref(), "0".as_ref()]
    } else {
        &[]
    };
    // Read at the pace it plays, or faster or slower by `speed`: the frames come as they are
    // read, and the sound is stretched to match, its pitch kept.
    let speed = speed.clamp(0.5, 2.0);
    let rate = format!("{speed:.2}");
    let pace: &[&OsStr] = if (speed - 1.0).abs() < 1e-6 {
        &["-re".as_ref()]
    } else if version_at_least(5, 0) {
        &["-readrate".as_ref(), rate.as_ref()]
    } else {
        return Err("Speeds other than 1× need FFmpeg 5 or later.".into());
    };
    let tempo = format!("atempo={speed:.2}");
    let start = |tail: &[&OsStr]| {
        let head: [&OsStr; 5] = [
            "-v".as_ref(),
            "error".as_ref(),
            "-nostdin".as_ref(),
            "-protocol_whitelist".as_ref(),
            "file".as_ref(),
        ];
        let input: [&OsStr; 4] = ["-ss".as_ref(), from.as_ref(), "-i".as_ref(), path];
        super::desktop::detached(FFMPEG)
            .args(head)
            .args(pace)
            .args(burst)
            .args(input)
            .args(tail)
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|e| format!("FFmpeg could not start: {e}"))
    };
    let fit = format!(
        "scale={width}:{height}:force_original_aspect_ratio=decrease,\
         pad={width}:{height}:(ow-iw)/2:(oh-ih)/2,format=rgba"
    );
    let frames = start(&[
        "-an".as_ref(),
        "-sn".as_ref(),
        "-dn".as_ref(),
        "-vf".as_ref(),
        fit.as_ref(),
        "-f".as_ref(),
        "rawvideo".as_ref(),
        "-pix_fmt".as_ref(),
        "rgba".as_ref(),
        "-".as_ref(),
    ])?;
    // Held from here, so a sound that cannot start stops the frames too.
    let mut playing = Playing {
        frames,
        sound: None,
    };
    if sound {
        playing.sound = Some(start(&[
            "-vn".as_ref(),
            "-sn".as_ref(),
            "-dn".as_ref(),
            "-af".as_ref(),
            tempo.as_ref(),
            "-ac".as_ref(),
            "2".as_ref(),
            "-ar".as_ref(),
            "48000".as_ref(),
            "-f".as_ref(),
            "s16le".as_ref(),
            "-".as_ref(),
        ])?);
    }
    Ok(playing)
}

/// The video's frame at `at` seconds, whole and upright as it plays, as PNG: for a snapshot or
/// a face looked for in it.
pub fn snapshot(path: &Path, at: f64) -> Result<Vec<u8>, String> {
    let path = absolute(path)?;
    let at = format!("{:.3}", at.max(0.0));
    let arguments: [&OsStr; 18] = [
        "-v".as_ref(),
        "error".as_ref(),
        "-nostdin".as_ref(),
        "-protocol_whitelist".as_ref(),
        "file".as_ref(),
        "-threads".as_ref(),
        "1".as_ref(),
        "-ss".as_ref(),
        at.as_ref(),
        "-i".as_ref(),
        path,
        "-frames:v".as_ref(),
        "1".as_ref(),
        "-f".as_ref(),
        "image2pipe".as_ref(),
        "-vcodec".as_ref(),
        "png".as_ref(),
        "-".as_ref(),
    ];
    match run(FFMPEG, &arguments, NO_FFMPEG) {
        Ok(png) if !png.is_empty() => Ok(png),
        Ok(_) => Err("The video gives no frame there.".into()),
        Err(Failure::Final(why) | Failure::Later(why)) => Err(why),
    }
}

/// Whether the video carries a cover, as FFmpeg finds it.
pub fn has_cover(path: &Path) -> Result<bool, String> {
    let said = run(
        FFPROBE,
        &[
            "-v".as_ref(),
            "error".as_ref(),
            "-protocol_whitelist".as_ref(),
            "file".as_ref(),
            "-select_streams".as_ref(),
            "v".as_ref(),
            "-show_entries".as_ref(),
            "stream_disposition=attached_pic".as_ref(),
            "-of".as_ref(),
            "default=noprint_wrappers=1".as_ref(),
            absolute(path)?,
        ],
        NO_FFMPEG,
    )?;
    Ok(String::from_utf8_lossy(&said)
        .lines()
        .any(|line| line.trim() == "DISPOSITION:attached_pic=1"))
}

/// Writes the video into the new file `target` as `container` (FFmpeg's name: `matroska` or
/// `webm`), turned by `quarters` clockwise beyond what the file itself says: its streams go over
/// as they are, and the turn is noted for whoever plays them. A cover does not go along. Gives
/// the seconds at which the video's times start, which the copy counts from 0, and whether
/// FFmpeg read all of it: it ends well also where it passed over what it could not read.
pub fn turned(
    path: &Path,
    quarters: u8,
    container: &str,
    target: &std::fs::File,
) -> Result<(f64, bool), String> {
    // `-display_rotation` is new in 6.0 and `fd:` in 6.1.
    if can_play() && !version_at_least(6, 1) {
        return Err("Saving the turn of this kind of video needs FFmpeg 6.1 or later.".into());
    }
    let file = absolute(path)?;
    let said = run(
        FFPROBE,
        &[
            "-v".as_ref(),
            "error".as_ref(),
            "-protocol_whitelist".as_ref(),
            "file".as_ref(),
            "-select_streams".as_ref(),
            "v:0".as_ref(),
            "-show_entries".as_ref(),
            "stream_side_data=rotation:format=start_time".as_ref(),
            "-of".as_ref(),
            "default=noprint_wrappers=1".as_ref(),
            file,
        ],
        NO_FFMPEG,
    )?;
    let said = String::from_utf8_lossy(&said);
    let start = said_of(&said, "start_time")
        .and_then(|start| start.parse::<f64>().ok())
        .filter(|start| start.is_finite())
        .unwrap_or(0.0);
    // FFmpeg counts anticlockwise.
    let before = rotation(&said).unwrap_or(0.0);
    let turn = format!(
        "{}",
        (before - 90.0 * f64::from(quarters)).rem_euclid(360.0)
    );
    let arguments: [&OsStr; 24] = [
        "-v".as_ref(),
        "error".as_ref(),
        "-nostdin".as_ref(),
        "-protocol_whitelist".as_ref(),
        "file".as_ref(),
        // MPEG streams leave out times that Matroska needs.
        "-fflags".as_ref(),
        "+genpts".as_ref(),
        "-display_rotation:v:0".as_ref(),
        turn.as_ref(),
        "-i".as_ref(),
        file,
        "-map".as_ref(),
        "0:V".as_ref(),
        "-map".as_ref(),
        "0:a?".as_ref(),
        "-map".as_ref(),
        "0:s?".as_ref(),
        "-map".as_ref(),
        "0:t?".as_ref(),
        "-c".as_ref(),
        "copy".as_ref(),
        "-f".as_ref(),
        container.as_ref(),
        "fd:".as_ref(),
    ];
    let heard = run_into(FFMPEG, &arguments, target, NO_FFMPEG)?;
    // Its Matroska reader speaks of nothing but damage here; others warn of less.
    let whole = !heard
        .lines()
        .any(|line| line.starts_with("[matroska,webm @"));
    Ok((start, whole))
}

/// Makes an MP4 of the pictures of `size` laid one after another in `raw`, three bytes a pixel,
/// `rate` of them a second, in the new file `target`.
#[cfg(feature = "medical")]
pub fn film(
    raw: &Path,
    (width, height): (u32, u32),
    rate: f64,
    target: &std::fs::File,
) -> Result<(), String> {
    if can_play() && !version_at_least(6, 1) {
        return Err("Making an MP4 needs FFmpeg 6.1 or later; a GIF is made without it.".into());
    }
    let (size, rate) = (format!("{width}x{height}"), format!("{rate:.4}"));
    let arguments: [&OsStr; 24] = [
        "-v".as_ref(),
        "error".as_ref(),
        "-nostdin".as_ref(),
        "-protocol_whitelist".as_ref(),
        "file".as_ref(),
        "-f".as_ref(),
        "rawvideo".as_ref(),
        "-pixel_format".as_ref(),
        "rgb24".as_ref(),
        "-video_size".as_ref(),
        size.as_ref(),
        "-framerate".as_ref(),
        rate.as_ref(),
        "-i".as_ref(),
        absolute(raw)?,
        // Players want both sides even and the usual kind of colour.
        "-vf".as_ref(),
        "pad=ceil(iw/2)*2:ceil(ih/2)*2".as_ref(),
        "-pix_fmt".as_ref(),
        "yuv420p".as_ref(),
        "-b:v".as_ref(),
        "8M".as_ref(),
        "-f".as_ref(),
        "mp4".as_ref(),
        "fd:".as_ref(),
    ];
    run_into(FFMPEG, &arguments, target, NO_FFMPEG)?;
    Ok(())
}

/// Whether this FFmpeg takes `-readrate_initial_burst`: 6.1 and later, and builds from its
/// sources, which name no release.
fn sends_no_burst() -> bool {
    version_at_least(6, 1)
}

/// Whether this FFmpeg is at least `major`.`minor`, or a build from its sources; asked once.
fn version_at_least(major: u32, minor: u32) -> bool {
    static SAID: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    let said = SAID.get_or_init(|| {
        let arguments: [&OsStr; 2] = ["-hide_banner".as_ref(), "-version".as_ref()];
        run(FFMPEG, &arguments, NO_FFMPEG)
            .map(|said| String::from_utf8_lossy(&said).into_owned())
            .unwrap_or_default()
    });
    is_at_least(said, major, minor)
}

/// Whether the version FFmpeg names is 6.1 or later, or a build from its sources.
#[cfg(test)]
fn takes_burst(said: &str) -> bool {
    is_at_least(said, 6, 1)
}

/// Whether the version FFmpeg names is at least `wanted`.`least`, or a build from its sources.
fn is_at_least(said: &str, wanted: u32, least: u32) -> bool {
    let Some(version) = said
        .lines()
        .next()
        .and_then(|line| line.strip_prefix("ffmpeg version "))
        .and_then(|rest| rest.split_whitespace().next())
    else {
        return false;
    };
    let version = version.trim_start_matches('n');
    if version.starts_with("N-") {
        return true;
    }
    let mut parts = version
        .split(|c: char| !c.is_ascii_digit())
        .map(|part| part.parse::<u32>().unwrap_or(0));
    let (major, minor) = (parts.next().unwrap_or(0), parts.next().unwrap_or(0));
    (major, minor) >= (wanted, least)
}

/// The size a video shows at: its first video stream's pixels, widened or narrowed as its
/// pixels' shape says and turned as its rotation says; none where `ffprobe` cannot tell.
pub fn shape(path: &Path) -> Option<(u32, u32)> {
    let arguments: [&OsStr; 11] = [
        "-v".as_ref(),
        "error".as_ref(),
        "-protocol_whitelist".as_ref(),
        "file".as_ref(),
        "-select_streams".as_ref(),
        "v:0".as_ref(),
        "-show_entries".as_ref(),
        "stream=width,height,sample_aspect_ratio:stream_side_data=rotation".as_ref(),
        "-of".as_ref(),
        "default=noprint_wrappers=1".as_ref(),
        absolute(path).ok()?,
    ];
    let said = run(FFPROBE, &arguments, NO_FFMPEG).ok()?;
    shown_size(&String::from_utf8_lossy(&said))
}

/// What `ffprobe` says of `key` on a line of its own.
fn said_of<'a>(said: &'a str, key: &str) -> Option<&'a str> {
    said.lines()
        .find_map(|line| line.trim().strip_prefix(key)?.strip_prefix('='))
}

/// How far a stream is turned when shown, in degrees anticlockwise.
fn rotation(said: &str) -> Option<f64> {
    said_of(said, "rotation")?
        .parse::<f64>()
        .ok()
        .filter(|turn| turn.is_finite())
}

/// The size shown, from what `ffprobe` says of a stream.
fn shown_size(said: &str) -> Option<(u32, u32)> {
    let value = |key: &str| said_of(said, key);
    let width: f64 = value("width")?.parse().ok()?;
    let height: f64 = value("height")?.parse().ok()?;
    let shape = value("sample_aspect_ratio")
        .and_then(|ratio| ratio.split_once(':'))
        .and_then(|(a, b)| Some((a.parse::<f64>().ok()?, b.parse::<f64>().ok()?)))
        .filter(|(a, b)| *a > 0.0 && *b > 0.0)
        .map_or(1.0, |(a, b)| (a / b).clamp(0.1, 10.0));
    let turned = rotation(said).is_some_and(|turn| (turn.abs().round() as i64) % 180 == 90);
    let (width, height) = (width * shape, height);
    let (width, height) = if turned {
        (height, width)
    } else {
        (width, height)
    };
    let side = |length: f64| {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a side clamped to what a u32 holds"
        )]
        let side = length.round().clamp(0.0, f64::from(u32::MAX)) as u32;
        (side > 0).then_some(side)
    };
    Some((side(width)?, side(height)?))
}

/// Every picture comes out at eight bits a channel, as Medley decodes it.
const EIGHT_BITS: &str = "format=pix_fmts=rgba|rgb24";

/// The picture of a HEIF or AVIF file, whole and upright, as PNG at eight bits a channel.
/// FFmpeg decodes it and turns a single picture itself; a picture the camera split into tiles
/// is joined here from what `ffprobe` says of its grid, then turned as `transforms` say.
pub fn still(path: &Path, transforms: &[Transform]) -> Result<Vec<u8>, String> {
    let file = absolute(path)?;
    // A grid is turned here, so FFmpeg turns no tile of it; a single picture FFmpeg turns.
    let (turning, option, filter) = match grid(file)? {
        Some(grid) => ("-noautorotate", "-filter_complex", grid.filter(transforms)),
        None => ("-autorotate", "-vf", EIGHT_BITS.to_owned()),
    };
    let arguments: [&OsStr; 18] = [
        "-v".as_ref(),
        "error".as_ref(),
        "-protocol_whitelist".as_ref(),
        "file".as_ref(),
        "-threads".as_ref(),
        "1".as_ref(),
        turning.as_ref(),
        "-i".as_ref(),
        file,
        option.as_ref(),
        filter.as_ref(),
        "-frames:v".as_ref(),
        "1".as_ref(),
        "-f".as_ref(),
        "image2pipe".as_ref(),
        "-vcodec".as_ref(),
        "png".as_ref(),
        "-".as_ref(),
    ];
    let png = run(FFMPEG, &arguments, NO_FFMPEG)?;
    if png.is_empty() {
        return Err(format!(
            "FFmpeg gave no picture for {}.",
            crate::files::label(path)
        ));
    }
    Ok(png)
}

/// A picture made of tiles: its size and where it lies on the joined tiles, and each tile's
/// stream and place.
#[derive(Debug, PartialEq, Eq)]
struct Grid {
    width: u32,
    height: u32,
    x: u32,
    y: u32,
    tiles: Vec<(usize, u32, u32)>,
}

impl Grid {
    /// FFmpeg's filters that join the tiles, keep the picture, turn it and make it eight bits.
    fn filter(&self, transforms: &[Transform]) -> String {
        let inputs: String = self
            .tiles
            .iter()
            .map(|(stream, ..)| format!("[0:{stream}]"))
            .collect();
        let mut steps = Vec::new();
        if self.tiles.len() > 1 {
            let layout: Vec<String> = self
                .tiles
                .iter()
                .map(|(_, x, y)| format!("{x}_{y}"))
                .collect();
            steps.push(format!(
                "xstack=inputs={}:layout={}",
                self.tiles.len(),
                layout.join("|")
            ));
        }
        steps.push(format!(
            "crop={}:{}:{}:{}",
            self.width, self.height, self.x, self.y
        ));
        steps.extend(turns(transforms).map(str::to_owned));
        steps.push(EIGHT_BITS.to_owned());
        format!("{inputs}{}", steps.join(","))
    }
}

/// FFmpeg's filters for the file's turns and mirroring, in their order.
fn turns(transforms: &[Transform]) -> impl Iterator<Item = &'static str> + '_ {
    transforms.iter().map(|transform| match transform {
        Transform::Turn(1) => "transpose=cclock",
        Transform::Turn(2) => "hflip,vflip",
        Transform::Turn(_) => "transpose=clock",
        Transform::Mirror(false) => "vflip",
        Transform::Mirror(true) => "hflip",
    })
}

/// The grid of the file's main group of tiles, as `ffprobe` gives it; `None` for a picture of
/// one piece.
fn grid(file: &OsStr) -> Result<Option<Grid>, String> {
    let arguments: [&OsStr; 11] = [
        "-v".as_ref(),
        "error".as_ref(),
        "-protocol_whitelist".as_ref(),
        "file".as_ref(),
        "-show_stream_groups".as_ref(),
        "-of".as_ref(),
        "flat".as_ref(),
        "-threads".as_ref(),
        "1".as_ref(),
        "-i".as_ref(),
        file,
    ];
    let said = run(FFPROBE, &arguments, NO_FFMPEG)?;
    Ok(parse_grid(&String::from_utf8_lossy(&said)))
}

/// The main tile grid in `ffprobe`'s flat answer: the one FFmpeg marks as the file's own, else
/// the first.
fn parse_grid(said: &str) -> Option<Grid> {
    let values: std::collections::HashMap<&str, &str> = said
        .lines()
        .filter_map(|line| line.split_once('='))
        .map(|(key, value)| (key, value.trim_matches('"')))
        .collect();
    let grids: Vec<usize> = (0..16)
        .filter(|group| {
            values.get(format!("stream_groups.stream_group.{group}.type").as_str())
                == Some(&"Tile Grid")
        })
        .collect();
    let group = grids
        .iter()
        .copied()
        .find(|group| {
            values.get(format!("stream_groups.stream_group.{group}.disposition.default").as_str())
                == Some(&"1")
        })
        .or_else(|| grids.first().copied())?;
    let component = format!("stream_groups.stream_group.{group}.components.component.0");
    let number = |key: &str| values.get(key)?.parse::<u32>().ok();
    let field = |name: &str| number(&format!("{component}.{name}"));
    let count = field("nb_tiles")?;
    // FFmpeg reads at most 1,000 streams of a file.
    if count == 0 || count > 1000 {
        return None;
    }
    let tiles = (0..count)
        .map(|tile| {
            let sub = format!("{component}.subcomponents.subcomponent.{tile}");
            Some((
                usize::try_from(number(&format!("{sub}.stream_index"))?).ok()?,
                number(&format!("{sub}.tile_horizontal_offset"))?,
                number(&format!("{sub}.tile_vertical_offset"))?,
            ))
        })
        .collect::<Option<Vec<_>>>()?;
    Some(Grid {
        width: field("width")?,
        height: field("height")?,
        x: field("horizontal_offset")?,
        y: field("vertical_offset")?,
        tiles,
    })
}

fn frame_at(path: &OsStr, width: u32, at: &str) -> Result<Vec<u8>, Failure> {
    let scale = format!("scale={width}:-2");
    let arguments: [&OsStr; 21] = [
        "-v".as_ref(),
        "error".as_ref(),
        "-protocol_whitelist".as_ref(),
        "file".as_ref(),
        "-threads".as_ref(),
        "1".as_ref(),
        // The keyframe at or before the time is near enough, and much faster.
        "-noaccurate_seek".as_ref(),
        "-ss".as_ref(),
        at.as_ref(),
        "-i".as_ref(),
        path,
        "-frames:v".as_ref(),
        "1".as_ref(),
        "-vf".as_ref(),
        scale.as_ref(),
        "-f".as_ref(),
        "image2pipe".as_ref(),
        "-vcodec".as_ref(),
        "png".as_ref(),
        "-an".as_ref(),
        "-".as_ref(),
    ];
    run(FFMPEG, &arguments, NO_FFMPEG)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_grid_of_tiles_is_joined_cut_and_turned() {
        let said = "stream_groups.stream_group.0.index=0\n\
                    stream_groups.stream_group.0.type=\"Tile Grid\"\n\
                    stream_groups.stream_group.0.components.component.0.nb_tiles=2\n\
                    stream_groups.stream_group.0.components.component.0.horizontal_offset=0\n\
                    stream_groups.stream_group.0.components.component.0.vertical_offset=0\n\
                    stream_groups.stream_group.0.components.component.0.width=120\n\
                    stream_groups.stream_group.0.components.component.0.height=64\n\
                    stream_groups.stream_group.0.components.component.0.subcomponents.subcomponent.0.stream_index=0\n\
                    stream_groups.stream_group.0.components.component.0.subcomponents.subcomponent.0.tile_horizontal_offset=0\n\
                    stream_groups.stream_group.0.components.component.0.subcomponents.subcomponent.0.tile_vertical_offset=0\n\
                    stream_groups.stream_group.0.components.component.0.subcomponents.subcomponent.1.stream_index=1\n\
                    stream_groups.stream_group.0.components.component.0.subcomponents.subcomponent.1.tile_horizontal_offset=64\n\
                    stream_groups.stream_group.0.components.component.0.subcomponents.subcomponent.1.tile_vertical_offset=0\n";
        let grid = parse_grid(said).expect("a grid");
        assert_eq!(grid.tiles, [(0, 0, 0), (1, 64, 0)]);
        assert_eq!(
            grid.filter(&[Transform::Turn(1), Transform::Mirror(true)]),
            "[0:0][0:1]xstack=inputs=2:layout=0_0|64_0,crop=120:64:0:0,transpose=cclock,hflip,format=pix_fmts=rgba|rgb24"
        );
        assert_eq!(
            parse_grid("stream_groups.stream_group.0.type=\"Other\"\n"),
            None
        );
    }

    /// A second of FFmpeg's test picture, made here, plays: its first frame comes whole at the
    /// size asked, and stopping it ends FFmpeg; where FFmpeg is missing there is nothing to play.
    #[test]
    fn a_video_plays_frame_by_frame() -> Result<(), String> {
        use std::io::Read;
        if !can_play() {
            return Ok(());
        }
        let base = crate::files::scratch_folder("play");
        let path = base.join("test.mkv");
        let made = std::process::Command::new(FFMPEG)
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "testsrc=size=64x48:rate=10:duration=1",
            ])
            .arg(&path)
            .status()
            .map_err(|e| e.to_string())?;
        let result = (|| {
            if !made.success() {
                return Ok(());
            }
            let mut playing = play(&path, 0.0, (32, 32), true, 1.0)?;
            let mut frame = vec![0u8; 32 * 32 * 4];
            playing
                .frames
                .stdout
                .take()
                .ok_or("no frames")?
                .read_exact(&mut frame)
                .map_err(|e| e.to_string())?;
            // The picture is fitted in, the bars above and below it black.
            assert!(
                frame[..32 * 4].iter().step_by(4).all(|&red| red == 0),
                "a black bar"
            );
            assert!(
                frame.chunks(4).any(|pixel| pixel[..3] != [0, 0, 0]),
                "the picture"
            );
            assert!(play(Path::new("relative.mkv"), 0.0, (32, 32), false, 1.0).is_err());
            let shot = snapshot(&path, 0.5)?;
            let read = image::load_from_memory(&shot).map_err(|e| e.to_string())?;
            assert_eq!((read.width(), read.height()), (64, 48), "the frame whole");
            // Twice as fast, the frames still come.
            let mut fast = play(&path, 0.0, (32, 32), false, 2.0)?;
            fast.frames
                .stdout
                .take()
                .ok_or("no frames")?
                .read_exact(&mut frame)
                .map_err(|e| e.to_string())?;
            Ok(())
        })();
        std::fs::remove_dir_all(&base).map_err(|e| e.to_string())?;
        result
    }

    #[test]
    fn a_video_shows_turned_and_shaped() {
        let said = "width=1920\nheight=1080\nsample_aspect_ratio=1:1\nrotation=-90\n";
        assert_eq!(shown_size(said), Some((1080, 1920)));
        assert_eq!(
            shown_size("width=720\nheight=576\nsample_aspect_ratio=16:15\n"),
            Some((768, 576))
        );
        assert_eq!(
            shown_size("width=640\nheight=480\nsample_aspect_ratio=N/A\n"),
            Some((640, 480))
        );
        assert_eq!(shown_size("height=480\n"), None);
        assert!(takes_burst(
            "ffmpeg version 8.0.1-3ubuntu2 Copyright (c) 2000-2025"
        ));
        assert!(takes_burst("ffmpeg version 6.1 Copyright"));
        assert!(takes_burst("ffmpeg version N-112345-gabcdef Copyright"));
        assert!(!takes_burst("ffmpeg version 5.1.6-0+deb12u1 Copyright"));
        assert!(!takes_burst("ffmpeg version 6.0 Copyright"));
        assert!(!takes_burst("something else"));
    }

    /// A HEIF picture of two tiles of 64 pixels, turned a quarter anticlockwise: joined and
    /// upright, 64 wide and 128 high; where FFmpeg is missing there is nothing to read.
    #[test]
    fn a_picture_of_tiles_is_read_whole_and_upright() -> Result<(), String> {
        if !Path::new(FFMPEG).is_file() || !Path::new(FFPROBE).is_file() {
            return Ok(());
        }
        let base = crate::files::scratch_folder("tiles");
        let path = base.join("tiles.heic");
        std::fs::write(&path, include_bytes!("../../media/testdata/tiles.heic"))
            .map_err(|e| e.to_string())?;
        let result = (|| {
            let transforms = crate::media::heif::transforms(&path);
            assert_eq!(transforms, [Transform::Turn(1)]);
            let png = still(&path, &transforms)?;
            let read = image::load_from_memory(&png).map_err(|e| e.to_string())?;
            assert_eq!((read.width(), read.height()), (64, 128));
            assert_eq!(crate::media::heif::facts(&path).size, Some((64, 128)));
            Ok(())
        })();
        std::fs::remove_dir_all(&base).map_err(|e| e.to_string())?;
        result
    }

    /// Pictures FFmpeg turns and mirrors itself come out the same through Medley's own filters,
    /// so a picture of tiles, which Medley turns, shows as FFmpeg shows a single one.
    #[test]
    fn turns_and_mirroring_agree_with_ffmpeg() -> Result<(), String> {
        if !Path::new(FFMPEG).is_file() {
            return Ok(());
        }
        let base = crate::files::scratch_folder("turns");
        let result = (|| {
            for (name, bytes, expected) in [
                (
                    "turned-mirrored.heic",
                    &include_bytes!("../../media/testdata/turned-mirrored.heic")[..],
                    // Listed mirroring first: turned first all the same.
                    [Transform::Turn(1), Transform::Mirror(false)],
                ),
                (
                    "turned-back-mirrored.heic",
                    &include_bytes!("../../media/testdata/turned-back-mirrored.heic")[..],
                    [Transform::Turn(3), Transform::Mirror(true)],
                ),
            ] {
                let path = base.join(name);
                std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
                let transforms = crate::media::heif::transforms(&path);
                assert_eq!(transforms, expected, "{name}");
                let filter: Vec<&str> = turns(&transforms)
                    .chain(std::iter::once(EIGHT_BITS))
                    .collect();
                let filter = filter.join(",");
                let mut arguments: Vec<&OsStr> = ["-v", "error", "-noautorotate", "-i"]
                    .map(OsStr::new)
                    .to_vec();
                arguments.push(path.as_os_str());
                arguments.extend(
                    [
                        "-vf",
                        &filter,
                        "-frames:v",
                        "1",
                        "-f",
                        "image2pipe",
                        "-vcodec",
                        "png",
                        "-",
                    ]
                    .map(OsStr::new),
                );
                let own = run(FFMPEG, &arguments, NO_FFMPEG).map_err(String::from)?;
                let shown = still(&path, &transforms)?;
                let read = |png: &[u8]| {
                    image::load_from_memory(png)
                        .map(|image| image.to_rgb8())
                        .map_err(|e| e.to_string())
                };
                assert_eq!(read(&own)?, read(&shown)?, "{name}");
            }
            Ok(())
        })();
        std::fs::remove_dir_all(&base).map_err(|e| e.to_string())?;
        result
    }

    /// An AVIF picture FFmpeg makes, read back as PNG; where FFmpeg or its AV1 encoder is
    /// missing there is nothing to read.
    #[test]
    fn a_heif_picture_is_read_through_ffmpeg() -> Result<(), String> {
        let base = crate::files::scratch_folder("still");
        let picture = base.join("small.avif");
        let made = std::process::Command::new(FFMPEG)
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "testsrc=size=64x48:rate=1",
            ])
            .args([
                "-frames:v",
                "1",
                "-c:v",
                "libaom-av1",
                "-still-picture",
                "1",
            ])
            .arg(&picture)
            .status()
            .is_ok_and(|status| status.success());
        let result = if made {
            still(&picture, &[]).and_then(|png| {
                let read = image::load_from_memory(&png).map_err(|e| e.to_string())?;
                assert_eq!((read.width(), read.height()), (64, 48));
                Ok(())
            })
        } else {
            Ok(())
        };
        assert!(still(&base.join("missing.heic"), &[]).is_err());
        std::fs::remove_dir_all(&base).map_err(|e| e.to_string())?;
        result
    }
}
