//! The system's fonts for Add text and Add watermark: a usual bold sans file, else the one
//! fontconfig names, for the watermark; and every family fontconfig lists in a form Medley
//! draws (TrueType or OpenType files), with its regular, bold, italic and bold italic faces,
//! for Add text. Each is read once and kept.
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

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

/// The regular sans-serif font fontconfig chooses for a language, such as `zh-cn` or `ru`, with
/// the face of a collection it chooses, when `fc-match` is there.
#[cfg_attr(not(all(feature = "ocr", feature = "translate")), allow(dead_code))]
pub fn for_language(language: &str) -> Option<(Arc<Vec<u8>>, u32)> {
    if !(2..=10).contains(&language.len())
        || !language
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b == b'-')
    {
        return None;
    }
    let output = std::process::Command::new("/usr/bin/fc-match")
        .arg("--format=%{file}\t%{index}")
        .arg(format!("sans-serif:lang={language}"))
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    let answer = String::from_utf8(output.stdout).ok()?;
    let (file, index) = answer.trim().split_once('\t')?;
    // A variable font's instance stands in the high bits; the face is the low ones.
    let face = index.trim().parse::<u32>().ok()? & 0xFFFF;
    let path = PathBuf::from(file);
    let collection = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("ttc"));
    let info = std::fs::metadata(&path).ok()?;
    let usable = path.is_absolute()
        && info.is_file()
        && info.len() <= LARGEST
        && (collection || drawable(&path));
    usable
        .then(|| std::fs::read(&path).ok())
        .flatten()
        .map(|bytes| (Arc::new(bytes), face))
}

/// Whether a file is of a type Medley draws: TrueType or OpenType.
fn drawable(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "ttf" | "otf"))
}

/// A regular font file of a usual type within the size limit.
fn read(path: &Path) -> Option<Vec<u8>> {
    let info = std::fs::metadata(path).ok()?;
    (info.is_file() && info.len() <= LARGEST && drawable(path))
        .then(|| std::fs::read(path).ok())
        .flatten()
}

/// One face of a family: whether it is bold or italic, its weight as fontconfig counts it
/// (80 regular, 200 bold), and its file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Face {
    pub bold: bool,
    pub italic: bool,
    pub weight: u32,
    pub file: PathBuf,
}

/// The most families listed.
const MOST_FAMILIES: usize = 5000;

/// The families read from fontconfig, once.
static FAMILIES: OnceLock<Vec<(String, Vec<Face>)>> = OnceLock::new();
/// The family fontconfig gives for sans-serif, once.
static USUAL_FAMILY: OnceLock<Option<String>> = OnceLock::new();

/// Whether the font list has been read. Until it has, text is drawn in the watermark's font
/// rather than the window waiting for fontconfig.
pub fn ready() -> bool {
    FAMILIES.get().is_some() && USUAL_FAMILY.get().is_some()
}

/// The families text can be drawn in, by name, each with its faces; read from fontconfig once.
pub fn families() -> &'static [(String, Vec<Face>)] {
    FAMILIES.get_or_init(|| {
        let output = std::process::Command::new("/usr/bin/fc-list")
            .arg("--format=%{family[0]}\t%{weight}\t%{slant}\t%{index}\t%{file}\n")
            .stdin(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .output();
        let text = output
            .ok()
            .and_then(|o| String::from_utf8(o.stdout).ok())
            .unwrap_or_default();
        listed(&text)
    })
}

/// The families of `fc-list` lines (family, weight, slant, index and file, by tabs), by name.
/// A variable font's named instances share its file and draw only as its default, so they are
/// left out; of two faces alike, the one nearer to a regular or a bold weight stays.
fn listed(text: &str) -> Vec<(String, Vec<Face>)> {
    let mut families: Vec<(String, Vec<Face>)> = Vec::new();
    let mut place: HashMap<String, usize> = HashMap::new();
    for line in text.lines() {
        let mut parts = line.splitn(5, '\t');
        let (Some(name), Some(weight), Some(slant), Some(index), Some(file)) = (
            parts.next(),
            parts.next(),
            parts.next(),
            parts.next(),
            parts.next(),
        ) else {
            continue;
        };
        let file = PathBuf::from(file);
        let name = name.trim();
        let instance = index.trim().parse::<u32>().map_or(true, |i| i >> 16 != 0);
        if !drawable(&file) || name.is_empty() || !file.is_absolute() || instance {
            continue;
        }
        let weight = weight.trim().parse::<u32>().unwrap_or(80);
        let face = Face {
            bold: weight >= 180,
            italic: slant.trim().parse::<u32>().is_ok_and(|s| s > 0),
            weight,
            file,
        };
        // How far a face is from the weight of its kind: 80 regular, 200 bold.
        let off = |f: &Face| f.weight.abs_diff(if f.bold { 200 } else { 80 });
        if let Some(&at) = place.get(name) {
            let faces = &mut families[at].1;
            match faces
                .iter_mut()
                .find(|f| f.bold == face.bold && f.italic == face.italic)
            {
                Some(alike) if off(&face) < off(alike) => *alike = face,
                Some(_) => {}
                None => faces.push(face),
            }
        } else if families.len() < MOST_FAMILIES {
            place.insert(name.to_owned(), families.len());
            families.push((name.to_owned(), vec![face]));
        }
    }
    families.sort_by_key(|(name, _)| name.to_lowercase());
    families
}

/// The family fontconfig gives for sans-serif, which the Text tool offers first.
pub fn usual_family() -> Option<&'static str> {
    USUAL_FAMILY
        .get_or_init(|| {
            let output = std::process::Command::new("/usr/bin/fc-match")
                .args(["--format=%{family[0]}", "sans-serif"])
                .stdin(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .output()
                .ok()?;
            let name = String::from_utf8(output.stdout).ok()?.trim().to_owned();
            families()
                .iter()
                .any(|(family, _)| *family == name)
                .then_some(name)
        })
        .as_deref()
}

/// The face of a family nearest to bold and italic, with whether bold and italic are still to
/// be made, as the family has no such face; the watermark's bold sans when the family is
/// unknown, which is bold already.
/// Only a list already read is looked in.
pub fn face(family: &str, bold: bool, italic: bool) -> Result<(Arc<Vec<u8>>, bool, bool), String> {
    let known = FAMILIES
        .get()
        .and_then(|families| families.iter().find(|(name, _)| name == family));
    let Some((_, faces)) = known else {
        return Ok((sans()?, false, italic));
    };
    let score = |f: &&Face| u8::from(f.bold == bold) * 2 + u8::from(f.italic == italic);
    let chosen = faces
        .iter()
        .max_by_key(score)
        .ok_or_else(|| format!("{family} has no font Medley can draw."))?;
    let bytes =
        cached(&chosen.file).ok_or_else(|| format!("The font {family} could not be read."))?;
    Ok((bytes, bold && !chosen.bold, italic && !chosen.italic))
}

/// The most font files kept read at once; the one used longest ago goes first.
const MOST_KEPT: usize = 6;

/// Font files read, the one used last at the end.
type Kept = Vec<(PathBuf, Arc<Vec<u8>>)>;

/// A font file's bytes, read once while it stays among the last few used.
fn cached(path: &Path) -> Option<Arc<Vec<u8>>> {
    static READ: OnceLock<Mutex<Kept>> = OnceLock::new();
    let read = READ.get_or_init(Mutex::default);
    {
        let mut kept = read.lock().ok()?;
        if let Some(at) = kept.iter().position(|(file, _)| file == path) {
            let entry = kept.remove(at);
            let bytes = entry.1.clone();
            kept.push(entry);
            return Some(bytes);
        }
    }
    let bytes = Arc::new(self::read(path)?);
    let mut kept = read.lock().ok()?;
    if kept.len() >= MOST_KEPT {
        kept.remove(0);
    }
    kept.push((path.to_path_buf(), bytes.clone()));
    Some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fontconfig_lines_become_families_with_their_faces() {
        let lines = "Sea Sans\t80\t0\t0\t/f/SeaSans.ttf\n\
                     Sea Sans\t210\t0\t0\t/f/SeaSans-Black.ttf\n\
                     Sea Sans\t200\t0\t0\t/f/SeaSans-Bold.ttf\n\
                     Sea Sans\t80\t100\t0\t/f/SeaSans-Italic.otf\n\
                     Wave\t200\t0\t196608\t/f/Wave[wght].ttf\n\
                     Wave\t80\t0\t0\t/f/Wave[wght].ttf\n\
                     Old\t80\t0\t0\t/f/Old.t1\n\
                     anchor\t80\t0\t0\t/f/anchor.ttf\n";
        let families = listed(lines);
        assert_eq!(
            families.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>(),
            ["anchor", "Sea Sans", "Wave"],
            "by name, any case; a Type 1 font is left out"
        );
        let sea = &families[1].1;
        assert_eq!(sea.len(), 3, "each face once");
        assert!(
            sea.iter()
                .any(|f| f.bold && f.file.ends_with("SeaSans-Bold.ttf")),
            "the bold nearest to bold, not the black"
        );
        assert!(sea.iter().any(|f| f.italic && !f.bold));
        assert_eq!(
            families[2].1.len(),
            1,
            "a variable font's named bold is left out"
        );
    }
}
