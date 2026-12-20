//! Sound out on Linux: Medley decodes the music itself and hands the samples, 16-bit and
//! interleaved, to PipeWire's `pw-cat`, else to ALSA's `aplay`, on their standard input. The
//! helper runs by absolute path with no terminal and with Medley's environment; its arguments
//! are the sample format, the rate and the channel count, and it learns nothing but the sound.
//! Stopping it silences at once what it still holds.
use super::desktop::detached;
use std::process::{Child, Stdio};
use std::time::Duration;

const PW_CAT: &str = "/usr/bin/pw-cat";
const APLAY: &str = "/usr/bin/aplay";

/// Starts a helper that plays 16-bit interleaved samples at `rate` with `channels` from its
/// standard input. A `pw-cat` that ends at once, as with no PipeWire running, gives way to
/// `aplay`.
pub fn open(rate: u32, channels: u16) -> Result<Child, String> {
    open_buffered(rate, channels, false)
}

/// As `open`, with `quick` asking `aplay` for a tenth of a second of buffer, as a video's sound
/// keeps pace with its picture; `pw-cat` keeps PipeWire's own, short already.
pub fn open_buffered(rate: u32, channels: u16, quick: bool) -> Result<Child, String> {
    let (rate, channels) = (rate.to_string(), channels.to_string());
    let pipewire = [
        "--playback",
        "--raw",
        "--format",
        "s16",
        "--rate",
        &rate,
        "--channels",
        &channels,
        "-",
    ];
    let alsa: &[&str] = if quick {
        &[
            "-q", "-B", "100000", "-t", "raw", "-f", "S16_LE", "-r", &rate, "-c", &channels, "-",
        ]
    } else {
        &[
            "-q", "-t", "raw", "-f", "S16_LE", "-r", &rate, "-c", &channels, "-",
        ]
    };
    let start = |program: &str, arguments: &[&str]| {
        let mut command = detached(program);
        command.args(arguments).stdin(Stdio::piped());
        command
            .spawn()
            .map_err(|e| format!("The sound could not start: {e}"))
    };
    let has_aplay = std::path::Path::new(APLAY).is_file();
    if std::path::Path::new(PW_CAT).is_file() {
        let mut child = start(PW_CAT, &pipewire)?;
        std::thread::sleep(Duration::from_millis(80));
        match child.try_wait() {
            Ok(Some(_)) if has_aplay => {}
            Ok(Some(status)) => {
                return Err(format!("PipeWire could not play the sound ({status})."));
            }
            _ => return Ok(child),
        }
    }
    if has_aplay {
        return start(APLAY, alsa);
    }
    Err("No sound player was found: install PipeWire (pw-cat) or ALSA's utilities (aplay).".into())
}
