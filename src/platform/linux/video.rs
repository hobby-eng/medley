//! A video's facts and a frame of it through FFmpeg's `ffprobe` and `ffmpeg`, where installed:
//! the facts for containers Medley does not read itself, the frame for the tile and the details'
//! picture. Both run as the other file tools do, by absolute path with a deadline and a limit,
//! read only the file itself (`-protocol_whitelist file`, whatever the file says it is) and use
//! one thread each, so tiles drawn side by side do not crowd the computer.
use super::tools::{Failure, absolute, run};
use crate::media::heif::Transform;
use crate::platform::video::Frame;
use std::ffi::OsStr;
use std::path::Path;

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
