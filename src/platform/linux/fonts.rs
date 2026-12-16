//! The system's sans-serif font for Add text and Add watermark: a usual bold sans file, else the
//! one fontconfig names. Read once and kept.
use std::path::Path;
use std::sync::{Arc, OnceLock};

/// The largest font file read.
const LARGEST: u64 = 40 * 1024 * 1024;

/// Bold sans fonts most distributions install, in order of preference.
const USUAL: [&str; 8] = [
    "/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf",
    "/usr/share/fonts/noto/NotoSans-Bold.ttf",
    "/usr/share/fonts/google-noto/NotoSans-Bold.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
    "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf",
    "/usr/share/fonts/dejavu/DejaVuSans-Bold.ttf",
    "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans-Bold.ttf",
    "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf",
];

/// The font's bytes, or why there is none.
pub fn sans() -> Result<Arc<Vec<u8>>, String> {
    static FONT: OnceLock<Option<Arc<Vec<u8>>>> = OnceLock::new();
    FONT.get_or_init(|| {
        USUAL
            .iter()
            .map(|path| Path::new(path).to_path_buf())
            .chain(fontconfig())
            .find_map(|path| read(&path))
            .map(Arc::new)
    })
    .clone()
    .ok_or_else(|| "No sans-serif font was found on this system.".into())
}

/// The file fontconfig chooses for a bold sans-serif, when `fc-match` is there.
fn fontconfig() -> Option<std::path::PathBuf> {
    let output = std::process::Command::new("/usr/bin/fc-match")
        .args(["--format=%{file}", "sans-serif:bold"])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    let path = std::path::PathBuf::from(String::from_utf8(output.stdout).ok()?.trim());
    path.is_absolute().then_some(path)
}

/// A regular font file of a usual type within the size limit.
fn read(path: &Path) -> Option<Vec<u8>> {
    let info = std::fs::metadata(path).ok()?;
    let usual = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "ttf" | "otf"));
    (info.is_file() && info.len() <= LARGEST && usual)
        .then(|| std::fs::read(path).ok())
        .flatten()
}
