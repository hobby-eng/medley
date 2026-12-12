//! Fixed-size, bounded progress frames; no record contents or paths.
use stego_core::{Progress, Step};
const MAGIC: &[u8; 4] = b"SCG1";
pub(super) fn encode(at: Progress) -> [u8; 37] {
    let mut bytes = [0; 37];
    bytes[..4].copy_from_slice(MAGIC);
    bytes[4] = match at.step {
        Step::Stretch => 0,
        Step::Price => 1,
        Step::Code => 2,
        Step::Save => 3,
        Step::Check => 4,
        Step::Read => 5,
    };
    for (chunk, value) in bytes[5..].as_chunks_mut::<8>().0.iter_mut().zip([
        at.photo as u64,
        at.photos as u64,
        at.done,
        at.whole,
    ]) {
        chunk.copy_from_slice(&value.to_le_bytes());
    }
    bytes
}
pub(super) fn decode(bytes: &[u8]) -> Result<Option<Progress>, String> {
    if !bytes.starts_with(MAGIC) {
        return Ok(None);
    }
    if bytes.len() != 37 {
        return Err("Invalid progress frame.".into());
    }
    let step = match bytes[4] {
        0 => Step::Stretch,
        1 => Step::Price,
        2 => Step::Code,
        3 => Step::Save,
        4 => Step::Check,
        5 => Step::Read,
        _ => return Err("Invalid progress stage.".into()),
    };
    let mut values = [0u64; 4];
    for (out, chunk) in values.iter_mut().zip(bytes[5..].as_chunks::<8>().0.iter()) {
        *out = u64::from_le_bytes(*chunk);
    }
    let [photo, photos, done, whole] = values;
    if photos > 256 || photo >= photos.max(1) || (whole != 0 && done > whole) {
        return Err("Invalid progress bounds.".into());
    }
    Ok(Some(Progress {
        step,
        photo: photo as usize,
        photos: photos as usize,
        done,
        whole,
    }))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn progress_round_trip_and_invalid_bounds() {
        let p = Progress {
            step: Step::Code,
            photo: 1,
            photos: 3,
            done: 24,
            whole: 50,
        };
        assert_eq!(decode(&encode(p)), Ok(Some(p)));
        assert!(decode(&encode(Progress { done: 51, ..p })).is_err());
        assert!(decode(b"SCG1").is_err());
        assert_eq!(decode(b"SCW1"), Ok(None));
    }
}
