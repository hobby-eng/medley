//! What Medley knows of a listed file without decoding it: its size, the date taken (else its
//! last change), its last change, its upright pixel size, the place and its sidecar's labels; and
//! the camera's facts of a photo. The window's list and its details read them, and so does the
//! MCP server.
use crate::files;
use crate::media::{container, exif, header};
use std::{
    io::{BufReader, Seek, SeekFrom},
    path::{Path, PathBuf},
};

/// What the list shows and sorts by for one file, read without decoding it.
pub struct Facts {
    pub path: PathBuf,
    /// The file size; `None` when the file could not be read.
    pub bytes: Option<u64>,
    /// When the photo was taken, else when the file changed: `YYYY-MM-DD HH:MM`.
    pub date: String,
    /// When the file last changed, `YYYY-MM-DD HH:MM` in UTC; empty when unknown.
    pub modified: String,
    /// The upright pixel size, when the header gives it.
    pub dims: Option<(u32, u32)>,
    /// Where the photo was taken, as its GPS data says: latitude and longitude in degrees.
    pub position: Option<(f64, f64)>,
    /// What its sidecar, `photo.jpg.xmp`, holds, when it has one.
    pub labels: Option<crate::media::xmp::Found>,
    /// How Medley shows a video turned beyond what the file says, in quarters clockwise.
    pub turn: u8,
    /// The patient, study and series a DICOM file names.
    #[cfg(feature = "medical")]
    pub scan: Option<Box<crate::media::dicom::disc::Belongs>>,
}

#[cfg(feature = "medical")]
fn scan(path: &Path) -> Option<Box<crate::media::dicom::disc::Belongs>> {
    if !crate::media::picture::is_dicom_name(path) {
        return None;
    }
    crate::media::dicom::disc::Belongs::at(path).map(Box::new)
}

impl Facts {
    /// The facts of a file that could not be read: only its last change, when known, as its date.
    pub fn unknown(path: PathBuf, changed: String) -> Self {
        Self {
            date: changed.clone(),
            modified: changed,
            path,
            bytes: None,
            dims: None,
            position: None,
            labels: None,
            turn: 0,
            #[cfg(feature = "medical")]
            scan: None,
        }
    }
}

/// What the list shows and sorts by, read without decoding: the file size, the date taken (else
/// the last change), the last change and the upright pixel size. A file that cannot be read gives
/// what is known.
pub fn read(path: PathBuf) -> Facts {
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    // A FIFO named like a photo must not block the facts thread.
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_CLOEXEC | libc::O_NONBLOCK);
    }
    let file = options
        .open(&path)
        .ok()
        .filter(|file| file.metadata().is_ok_and(|info| info.is_file()));
    let changed = modified(&path).unwrap_or_default();
    let Some(file) = file else {
        return Facts::unknown(path, changed);
    };
    let bytes = file.metadata().ok().map(|info| info.len());
    let mut reader = BufReader::new(file);
    // A camera raw file's or a HEIF picture's facts come from the file itself.
    let video = crate::files::kind_of(&path) == Some(crate::files::FileKind::Video);
    let (camera, size) = if video {
        // A video's picture as it is shown, from its container, so it sorts and groups by
        // pixel size, orientation and shape as photos do.
        (
            None,
            crate::media::video::facts(&path).and_then(|facts| facts.shown_size()),
        )
    } else if let Some(facts) = crate::media::picture::facts(&path) {
        (facts.exif, facts.size)
    } else {
        let found = header::read(&mut reader);
        (
            found.exif.as_deref().and_then(exif::parse),
            found.size.or_else(|| other_size(reader)),
        )
    };
    let turned = camera
        .as_ref()
        .and_then(|e| e.orientation)
        .is_some_and(|o| (5..=8).contains(&o));
    Facts {
        position: camera.as_ref().and_then(|e| e.position),
        date: camera
            .and_then(|e| e.taken)
            .map(|taken| exif::date(&taken))
            .unwrap_or_else(|| changed.clone()),
        modified: changed,
        dims: size.map(|(w, h)| if turned { (h, w) } else { (w, h) }),
        bytes,
        labels: crate::media::xmp::read_found(&path),
        turn: if video { crate::turns::of(&path) } else { 0 },
        #[cfg(feature = "medical")]
        scan: scan(&path),
        path,
    }
}

/// The pixel size of a photo other than a JPEG from its header. JPEG is left out: the image
/// crate reads a whole JPEG file before it reports the size.
fn other_size(mut reader: BufReader<std::fs::File>) -> Option<(u32, u32)> {
    reader.seek(SeekFrom::Start(0)).ok()?;
    // Photoshop's size stands in its first bytes.
    if let Some(size) = std::io::BufRead::fill_buf(&mut reader)
        .ok()
        .and_then(crate::media::psd::size)
    {
        return Some(size);
    }
    let reader = crate::media::picture::reader(reader).ok()?;
    if reader.format() == Some(image::ImageFormat::Jpeg) {
        return None;
    }
    reader.into_dimensions().ok()
}

/// The file's last change in UTC: `YYYY-MM-DD HH:MM`.
pub fn modified(path: &Path) -> Option<String> {
    let time = std::fs::metadata(path).ok()?.modified().ok()?;
    files::utc_text(time)
}

/// The camera's facts of a photo, read from the file itself where the bytes decoded are not its
/// own (a camera raw file, a HEIF picture), else from `bytes`; a JPEG's comment among them.
pub fn camera_facts(path: &Path, bytes: &[u8]) -> Vec<(String, String)> {
    let exif = match crate::media::picture::facts(path) {
        Some(facts) => facts.exif,
        None => container::exif_block(bytes).and_then(exif::parse),
    };
    let comment = container::jpeg_comment(bytes);
    let mut facts = exif
        .as_ref()
        .map(|e| e.facts(comment.as_deref()))
        .unwrap_or_default();
    if exif.is_none()
        && let Some(comment) = &comment
    {
        facts.push(("Comment".into(), comment.clone()));
    }
    facts
}
