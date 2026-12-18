//! A video's facts and a frame of it through FFmpeg's `ffprobe` and `ffmpeg`, where installed:
//! the facts for containers Medley does not read itself, the frame for the tile and the details'
//! picture. Both run as the other file tools do, by absolute path with a deadline and a limit,
//! read only the file itself (`-protocol_whitelist file`, whatever the file says it is) and use
//! one thread each, so tiles drawn side by side do not crowd the computer.
use super::tools::{Failure, absolute, run};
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
