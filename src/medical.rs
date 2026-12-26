//! Medical volumes, NIfTI, NRRD and MetaImage, shown slice by slice as a picture of many
//! frames: the middle slice first, each slice in the brightness the middle one sets. Built only
//! with the `medical` option; DICOM belongs to the ordinary viewer.
pub mod axes;
pub mod body;
pub mod drawing;
pub mod figures;
pub mod gauge;
pub mod marks;
mod metaimage;
mod nifti;
mod nrrd;
pub mod planes;
pub mod scale;
mod series;
mod sets;
pub mod values;
mod volume;
pub mod windows;

use crate::media::contrast::{Contrast, Greys};
use std::path::Path;
pub use volume::{Slices, forget};

pub const NIFTI: &[&str] = &["nii", "nii.gz"];
pub const NRRD: &[&str] = &["nrrd", "nhdr"];
pub const METAIMAGE: &[&str] = &["mha", "mhd"];

/// The widest slice Medley shows, each way.
const SIDE: u32 = 16_384;

/// Whether the path names a volume Medley reads.
pub fn is_volume(path: &Path) -> bool {
    crate::files::extension_of(path).is_some_and(|extension| {
        [NIFTI, NRRD, METAIMAGE]
            .iter()
            .any(|kind| kind.contains(&extension.as_str()))
    })
}

/// The header of the volume at `path`, checked.
fn header(path: &Path) -> Result<volume::Volume, String> {
    let extension = crate::files::extension_of(path).unwrap_or_default();
    let read = if NIFTI.contains(&extension.as_str()) {
        nifti::read(path)
    } else if NRRD.contains(&extension.as_str()) {
        nrrd::read(path)
    } else {
        metaimage::read(path)
    }?;
    read.checked(SIDE)
}

/// The file that holds the volume's values, where its header lies in one of its own.
pub fn data_beside(path: &Path) -> Option<std::path::PathBuf> {
    let data = is_volume(path).then(|| header(path).ok()).flatten()?.data;
    (data != path).then_some(data)
}

/// The slice shown first, the middle one, and how many Medley steps through.
pub fn layout(path: &Path) -> Result<(usize, usize), String> {
    let volume = header(path)?;
    Ok((
        volume.middle(),
        volume.slices().min(crate::media::frames::MOST),
    ))
}

/// Slice `n` of the volume at `path`, from 0, in the window `contrast` asks for, with what that
/// came to; `still` stops the reading when it says no.
pub fn slice(
    path: &Path,
    n: usize,
    contrast: &Contrast,
    still: &dyn Fn() -> bool,
) -> Result<(image::DynamicImage, Option<Greys>), String> {
    volume::slice(path, &header(path)?, n, contrast, still)
}

/// The slices of the volume at `path`, to play in the window `contrast` asks for.
pub fn slices(path: &Path, contrast: Contrast) -> Result<Slices, String> {
    Ok(Slices::new(path, header(path)?, contrast))
}

/// The middle slice, as the volume's picture.
pub fn preview(path: &Path) -> Result<Vec<u8>, String> {
    let (middle, _) = layout(path)?;
    let (picture, _) = slice(path, middle, &Contrast::File, &|| true)?;
    let mut png = Vec::new();
    picture
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok(png)
}

/// The slice a volume shows first, when the path names one.
pub fn first(path: &Path) -> Option<usize> {
    is_volume(path)
        .then(|| layout(path).ok())
        .flatten()
        .map(|(middle, _)| middle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_gzipped_nifti_volume_shows_its_middle_slice_and_steps() {
        let dir = crate::files::scratch_folder("medical-nifti");
        let path = dir.join("head.nii.gz");
        // Five slices of 4 × 3 values; slice n holds n × 100 + its place.
        let mut bytes = nifti::tests::header([4, 3, 5]);
        for slice in 0..5i16 {
            for place in 0..12i16 {
                bytes.extend((slice * 100 + place).to_le_bytes());
            }
        }
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        std::io::Write::write_all(&mut encoder, &bytes).unwrap();
        std::fs::write(&path, encoder.finish().unwrap()).unwrap();
        assert!(is_volume(&path));
        assert!(!is_volume(Path::new("a.gz")));
        assert_eq!(layout(&path).unwrap(), (2, 5));
        let middle = image::load_from_memory(&preview(&path).unwrap())
            .unwrap()
            .to_luma8();
        assert_eq!(middle.dimensions(), (4, 3));
        // The window spans the middle slice; its last row, shown at the top, is the brightest.
        assert_eq!(middle.get_pixel(3, 0).0, [255]);
        assert_eq!(middle.get_pixel(0, 2).0, [0]);
        let shown = |n| {
            slice(&path, n, &Contrast::File, &|| true)
                .unwrap()
                .0
                .to_luma8()
        };
        let first = shown(0);
        assert!(
            first.pixels().all(|p| p.0 == [0]),
            "darker than the middle's window"
        );
        let last = shown(4);
        assert!(last.pixels().all(|p| p.0 == [255]));
        assert!(slice(&path, 5, &Contrast::File, &|| true).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
