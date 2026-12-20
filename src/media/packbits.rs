//! PackBits, the run-length packing Photoshop and DICOM's RLE keep pictures in: a count byte,
//! then that many bytes and one more as they are, or one byte repeated as many times.

/// `length` bytes unpacked from `packed`, added to `out`; a run past the end is cut there.
/// `None` when the packed bytes end first.
pub fn unpack(packed: &[u8], length: usize, out: &mut Vec<u8>) -> Option<()> {
    let end = out.len().checked_add(length)?;
    let mut at = 0;
    while out.len() < end && at < packed.len() {
        let count = i8::from_be_bytes([packed[at]]);
        at += 1;
        let room = end - out.len();
        let run = usize::from(count.unsigned_abs()) + 1;
        if count >= 0 {
            let literal = packed.get(at..at + run)?;
            out.extend_from_slice(&literal[..run.min(room)]);
            at += run;
        } else if count != -128 {
            let byte = *packed.get(at)?;
            out.extend(std::iter::repeat_n(byte, run.min(room)));
            at += 1;
        }
    }
    (out.len() == end).then_some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_and_literals_unpack_to_their_length() {
        let mut row = Vec::new();
        assert!(
            unpack(&[0xFE, 7], 3, &mut row).is_some() && row == [7, 7, 7],
            "a run of three"
        );
        let mut cut = Vec::new();
        assert!(
            unpack(&[0x81, 9], 4, &mut cut).is_some() && cut.len() == 4,
            "a run past the end ends there"
        );
        let mut literal = Vec::new();
        assert!(unpack(&[1, 4, 5, 0x80, 0, 5], 3, &mut literal).is_some() && literal == [4, 5, 5]);
        assert!(
            unpack(&[2, 1], 3, &mut Vec::new()).is_none(),
            "a literal past the end"
        );
        assert!(
            unpack(&[0xFE], 3, &mut Vec::new()).is_none(),
            "a run with no byte"
        );
    }
}
