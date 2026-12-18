//! A picture decoded from bytes by its content, within limits on its size and memory, so a
//! hostile file cannot take the machine's memory. Photos, book pages and covers all go through
//! here.
use image::{DynamicImage, ImageReader, Limits};
use std::io::Cursor;

/// The bytes decoded as whatever picture they hold, at most `side` pixels each way and
/// `memory` bytes while decoding.
pub fn decode(bytes: &[u8], side: u32, memory: u64) -> Result<DynamicImage, String> {
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    let mut limits = Limits::default();
    limits.max_alloc = Some(memory);
    limits.max_image_width = Some(side);
    limits.max_image_height = Some(side);
    reader.limits(limits);
    reader.decode().map_err(|e| e.to_string())
}
