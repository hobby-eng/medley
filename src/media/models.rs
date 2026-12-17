//! The model files Medley fetches on a click for faces and for text: what each is, where it
//! comes from and the bytes it must have, the folder they live in, and their check.
use sha2::{Digest, Sha256};
use std::path::PathBuf;

/// A model file: what it is, where it comes from, and the bytes it must have.
#[cfg_attr(
    not(any(feature = "faces", feature = "ocr")),
    allow(dead_code, reason = "translation keeps its own table of files")
)]
pub struct ModelFile {
    pub name: &'static str,
    pub file: &'static str,
    /// Read only by the fetch, which a build without `network` leaves out.
    #[cfg_attr(not(feature = "network"), allow(dead_code))]
    pub address: &'static str,
    pub size: u64,
    pub sha256: &'static str,
}

/// `$XDG_DATA_HOME/medley/models`, by default `~/.local/share/medley/models`.
pub fn model_folder() -> Option<PathBuf> {
    crate::files::base_folder(crate::files::BaseFolder::Data)
        .map(|data| data.join("medley").join("models"))
}

/// The SHA-256 of bytes, as lowercase hex.
pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
