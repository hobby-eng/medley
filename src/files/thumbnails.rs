//! The shared thumbnail cache of the freedesktop.org Thumbnail Managing Standard, so that Medley
//! and other photo programs make each thumbnail once: `$XDG_CACHE_HOME/thumbnails` (by default
//! `~/.cache/thumbnails`), one PNG per photo and size, named by the MD5 of the photo's URI.
//!
//! Grants (CORE-55): reading and writing the cache admits more than speed.
//! - The PNGs name every photo browsed (its URI, size and modification time in plain text) to any
//!   program that runs as this account, and they stay after Medley closes. The switch in
//!   Settings stops both reading and writing.
//! - Such a program can plant a thumbnail that Medley shows for a photo. A thumbnail counts only
//!   when its URI, modification time and size match the photo, so a stale one never shows; a
//!   planted one can still show other pixels, as that program could change the photo itself.
//! - A cached PNG is untrusted input: its file size and pixel size are bounded before decoding.
//! - New folders are created 0700 and new files 0600, written as new files without following
//!   links and then renamed into place, so another account can neither read nor redirect them.
//!   Folders that already exist keep the modes another program gave them.
#[path = "thumbnails/md5.rs"]
mod md5;

use crate::media::container;
use image::{ImageEncoder, RgbaImage, codecs::png::PngEncoder};
use std::{
    io::{Read, Write},
    os::unix::{
        ffi::OsStrExt,
        fs::{DirBuilderExt, MetadataExt, OpenOptionsExt},
    },
    path::{Component, Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

/// Whether the shared cache is switched on. The setting belongs to the process, so a change in
/// one window's Settings holds at once for every window; it starts off.
static SWITCHED_ON: AtomicBool = AtomicBool::new(false);

/// Switches the shared cache on or off for the whole process.
pub fn switch(on: bool) {
    SWITCHED_ON.store(on, Ordering::Relaxed);
}

/// Whether the shared cache may be read and written now.
pub fn switched_on() -> bool {
    SWITCHED_ON.load(Ordering::Relaxed)
}

/// The largest cached PNG read, far above a 512 × 512 thumbnail.
const MAX_FILE_BYTES: u64 = 4 * 1024 * 1024;
/// The largest side of a cached PNG that is decoded; larger ones are skipped.
const MAX_SIDE: u32 = 1024;

/// A thumbnail size of the standard: its largest side and its folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Size {
    /// 256 pixels, folder `large`: grid, list, table and filmstrip.
    Large,
    /// 512 pixels, folder `x-large`: the large tiles.
    XLarge,
}

impl Size {
    /// The largest side in pixels.
    pub fn pixels(self) -> u32 {
        match self {
            Self::Large => 256,
            Self::XLarge => 512,
        }
    }

    fn folder(self) -> &'static str {
        match self {
            Self::Large => "large",
            Self::XLarge => "x-large",
        }
    }
}

/// A photo as the cache tells it apart: its URI, modification time and file size.
pub struct Original {
    path: PathBuf,
    uri: String,
    /// Seconds since 1970, as `stat` gives them.
    mtime: u64,
    bytes: u64,
}

impl Original {
    /// Reads what identifies the photo now; a later change of the file makes its thumbnail stale.
    pub fn of(path: &Path) -> Result<Self, String> {
        let path = absolute(path)?;
        let info = std::fs::metadata(&path).map_err(|e| e.to_string())?;
        let mtime = u64::try_from(info.mtime()).map_err(|_| "The file dates from before 1970.")?;
        Ok(Self {
            uri: uri(&path),
            path,
            mtime,
            bytes: info.len(),
        })
    }
}

/// The cache folder that holds the size folders.
pub struct Cache {
    root: PathBuf,
}

impl Cache {
    /// The account's shared cache, `$XDG_CACHE_HOME/thumbnails` or `~/.cache/thumbnails`; `None`
    /// without a home folder.
    pub fn shared() -> Option<Self> {
        let base = match std::env::var_os("XDG_CACHE_HOME").map(PathBuf::from) {
            Some(dir) if dir.is_absolute() => dir,
            _ => PathBuf::from(std::env::var_os("HOME")?).join(".cache"),
        };
        Some(Self::at(base.join("thumbnails")))
    }

    /// A cache in another folder, for tests.
    pub fn at(root: PathBuf) -> Self {
        Self { root }
    }

    /// The cached thumbnail of `original` when one exists and still matches the photo, at most
    /// `size` on its longer side. Anything else, a broken file included, is a miss.
    pub fn find(&self, original: &Original, size: Size) -> Option<RgbaImage> {
        let bytes = read_small(&self.file(original, size)).ok()?;
        let (chunks, _) = container::png_chunks(&bytes).ok()?;
        let texts: Vec<(&[u8], &[u8])> = chunks.iter().filter_map(text).collect();
        let value = |key: &[u8]| texts.iter().find(|(k, _)| *k == key).map(|(_, v)| *v);
        let number =
            |key: &[u8]| value(key).map(|v| std::str::from_utf8(v).ok()?.parse::<u64>().ok());
        if value(b"Thumb::URI") != Some(original.uri.as_bytes())
            || number(b"Thumb::MTime") != Some(Some(original.mtime))
            || number(b"Thumb::Size").is_some_and(|bytes| bytes != Some(original.bytes))
        {
            return None;
        }
        let mut reader =
            image::ImageReader::with_format(std::io::Cursor::new(&bytes), image::ImageFormat::Png);
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(MAX_SIDE);
        limits.max_image_height = Some(MAX_SIDE);
        limits.max_alloc = Some(16 * 1024 * 1024);
        reader.limits(limits);
        let image = reader.decode().ok()?;
        let side = size.pixels();
        Some(if image.width() > side || image.height() > side {
            image.thumbnail(side, side).to_rgba8()
        } else {
            image.to_rgba8()
        })
    }

    /// Keeps `thumb`, made from a photo of `dims` pixels, for `original`. Photos inside the cache
    /// itself are never kept, as the standard asks.
    pub fn store(
        &self,
        original: &Original,
        size: Size,
        thumb: &RgbaImage,
        dims: (u32, u32),
    ) -> Result<(), String> {
        if original.path.starts_with(&self.root) {
            return Ok(());
        }
        let folder = self.root.join(size.folder());
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&folder)
            .map_err(|e| e.to_string())?;
        let png = encode(
            thumb,
            &[
                ("Thumb::URI", original.uri.clone()),
                ("Thumb::MTime", original.mtime.to_string()),
                ("Thumb::Size", original.bytes.to_string()),
                ("Thumb::Image::Width", dims.0.to_string()),
                ("Thumb::Image::Height", dims.1.to_string()),
                ("Software", "Medley".into()),
            ],
        )?;
        let target = self.file(original, size);
        let mut nonce = [0_u8; 8];
        getrandom::fill(&mut nonce).map_err(|e| e.to_string())?;
        let staged = target.with_extension(format!("png.{:016x}", u64::from_le_bytes(nonce)));
        let written = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
            .open(&staged)
            .and_then(|mut file| file.write_all(&png))
            .and_then(|()| std::fs::rename(&staged, &target));
        if let Err(error) = written {
            let _ = std::fs::remove_file(&staged);
            return Err(error.to_string());
        }
        Ok(())
    }

    fn file(&self, original: &Original, size: Size) -> PathBuf {
        self.root
            .join(size.folder())
            .join(format!("{}.png", md5::hex(original.uri.as_bytes())))
    }
}

/// The `file://` URI of an absolute path as GLib writes it, so that the MD5 names match those
/// of other programs: bytes outside `A–Z a–z 0–9 - _ . ~ ! $ & ' ( ) * + , / : = @` become
/// `%XX` with capital hexadecimal digits.
fn uri(path: &Path) -> String {
    let mut text = String::from("file://");
    for &byte in path.as_os_str().as_bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.~!$&'()*+,/:=@".contains(&byte) {
            text.push(char::from(byte));
        } else {
            text.push_str(&format!("%{byte:02X}"));
        }
    }
    text
}

/// The path from the root, with `.` and `..` resolved by name as GLib does; links stay.
fn absolute(path: &Path) -> Result<PathBuf, String> {
    let full = std::path::absolute(path).map_err(|e| e.to_string())?;
    let mut clean = PathBuf::new();
    for part in full.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                clean.pop();
            }
            other => clean.push(other),
        }
    }
    Ok(clean)
}

/// A small regular file, read without following a link at its last step.
fn read_small(path: &Path) -> std::io::Result<Vec<u8>> {
    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC | libc::O_NONBLOCK)
        .open(path)?;
    let info = file.metadata()?;
    if !info.is_file() || info.len() > MAX_FILE_BYTES {
        return Err(std::io::ErrorKind::InvalidData.into());
    }
    let mut bytes = Vec::new();
    file.take(MAX_FILE_BYTES).read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// The keyword and text of a `tEXt` chunk or of an uncompressed `iTXt` chunk.
fn text<'a>(chunk: &container::Chunk<'a>) -> Option<(&'a [u8], &'a [u8])> {
    let split = chunk.data.iter().position(|b| *b == 0)?;
    let (keyword, rest) = (&chunk.data[..split], &chunk.data[split + 1..]);
    match &chunk.kind {
        b"tEXt" => Some((keyword, rest)),
        // Compression flag 0, then the method, a language tag and a translated keyword.
        b"iTXt" if rest.first() == Some(&0) => {
            let rest = rest.get(2..)?;
            let language = rest.iter().position(|b| *b == 0)?;
            let rest = &rest[language + 1..];
            let translated = rest.iter().position(|b| *b == 0)?;
            Some((keyword, &rest[translated + 1..]))
        }
        _ => None,
    }
}

/// A PNG of `image` with `texts` as `tEXt` chunks right after its header.
fn encode(image: &RgbaImage, texts: &[(&str, String)]) -> Result<Vec<u8>, String> {
    let mut plain = Vec::new();
    PngEncoder::new(&mut plain)
        .write_image(
            image.as_raw(),
            image.width(),
            image.height(),
            image::ExtendedColorType::Rgba8,
        )
        .map_err(|e| e.to_string())?;
    let (chunks, _) = container::png_chunks(&plain)?;
    let mut png = container::PNG_SIGNATURE.to_vec();
    for (n, chunk) in chunks.iter().enumerate() {
        png.extend_from_slice(chunk.raw);
        if n == 0 {
            for (key, value) in texts {
                let data = [key.as_bytes(), &[0], value.as_bytes()].concat();
                png.extend(container::png_chunk(b"tEXt", &data)?);
            }
        }
    }
    Ok(png)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let mut nonce = [0_u8; 8];
        getrandom::fill(&mut nonce).unwrap();
        let path =
            std::env::temp_dir().join(format!("medley-{name}-{:016x}", u64::from_le_bytes(nonce)));
        std::fs::create_dir(&path).unwrap();
        path
    }

    #[test]
    fn uris_are_escaped_as_glib_escapes_them() {
        // Expected values from `gio info` on the same names.
        assert_eq!(
            uri(Path::new("/p/a b!$&'()*+,;=:@[]{}^`|\"<>?#%~_-.txt")),
            "file:///p/a%20b!$&'()*+,%3B=:@%5B%5D%7B%7D%5E%60%7C%22%3C%3E%3F%23%25~_-.txt"
        );
        assert_eq!(
            uri(Path::new("/p/ё ü.jpg")),
            "file:///p/%D1%91%20%C3%BC.jpg"
        );
        assert_eq!(
            absolute(Path::new("/p/./q/../r.jpg")).unwrap(),
            PathBuf::from("/p/r.jpg")
        );
        assert_eq!(
            md5::hex(uri(Path::new("/home/jens/photos/me.png")).as_bytes()),
            "c6ee772d9e49320e97ec29a7eb5b1697"
        );
    }

    #[test]
    fn a_stored_thumbnail_is_found_until_the_photo_changes() {
        let base = folder("thumbnail-cache");
        let photo = base.join("photo.jpg");
        std::fs::write(&photo, b"public photo bytes").unwrap();
        let cache = Cache::at(base.join("cache"));
        let original = Original::of(&photo).unwrap();
        assert!(cache.find(&original, Size::Large).is_none());
        let thumb = RgbaImage::from_pixel(32, 20, image::Rgba([9, 8, 7, 255]));
        cache
            .store(&original, Size::Large, &thumb, (3200, 2000))
            .unwrap();
        let found = cache.find(&original, Size::Large).unwrap();
        assert_eq!((found.width(), found.height()), (32, 20));
        assert!(
            cache.find(&original, Size::XLarge).is_none(),
            "sizes are kept apart"
        );
        let file = cache.file(&original, Size::Large);
        let mode = std::fs::metadata(&file).unwrap().mode() & 0o777;
        assert_eq!(mode, 0o600);
        let folder_mode = std::fs::metadata(file.parent().unwrap()).unwrap().mode() & 0o777;
        assert_eq!(folder_mode, 0o700);
        let png = std::fs::read(&file).unwrap();
        let (chunks, _) = container::png_chunks(&png).unwrap();
        let keys: Vec<_> = chunks
            .iter()
            .filter_map(text)
            .map(|(k, _)| k.to_vec())
            .collect();
        assert!(keys.contains(&b"Thumb::URI".to_vec()) && keys.contains(&b"Thumb::MTime".to_vec()));
        std::fs::write(&photo, b"public photo bytes, changed").unwrap();
        let changed = Original::of(&photo).unwrap();
        assert!(
            cache.find(&changed, Size::Large).is_none(),
            "a new size makes it stale"
        );
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn a_thumbnail_of_another_photo_or_a_broken_file_is_a_miss() {
        let base = folder("thumbnail-other");
        let (one, two) = (base.join("one.jpg"), base.join("two.jpg"));
        std::fs::write(&one, b"same").unwrap();
        std::fs::write(&two, b"same").unwrap();
        let cache = Cache::at(base.join("cache"));
        let (first, second) = (Original::of(&one).unwrap(), Original::of(&two).unwrap());
        let thumb = RgbaImage::new(4, 4);
        cache
            .store(&first, Size::Large, &thumb, (400, 400))
            .unwrap();
        // A thumbnail planted under the second photo's name still names the first photo.
        std::fs::copy(
            cache.file(&first, Size::Large),
            cache.file(&second, Size::Large),
        )
        .unwrap();
        assert!(cache.find(&second, Size::Large).is_none());
        std::fs::write(cache.file(&first, Size::Large), b"\x89PNG broken").unwrap();
        assert!(cache.find(&first, Size::Large).is_none());
        let inside = cache.root.join("large").join("own.png");
        std::fs::write(&inside, b"x").unwrap();
        cache
            .store(&Original::of(&inside).unwrap(), Size::Large, &thumb, (9, 9))
            .unwrap();
        assert_eq!(
            std::fs::read_dir(cache.root.join("large")).unwrap().count(),
            3
        );
        std::fs::remove_dir_all(base).unwrap();
    }
}
