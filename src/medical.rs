//! Medical volumes, NIfTI, NRRD and MetaImage, shown slice by slice as a picture of many
//! frames: the middle slice first, each slice in the brightness the middle one sets. Built only
//! with the `medical` option; DICOM belongs to the ordinary viewer.
pub mod drawing;
pub mod figures;
pub mod gauge;
mod metaimage;
mod nifti;
mod nrrd;
pub mod scale;
pub mod values;
mod volume;

use std::path::Path;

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

/// Slice `n` of the volume at `path`, from 0, as PNG; `still` stops the reading when it says no.
pub fn slice(path: &Path, n: usize, still: &dyn Fn() -> bool) -> Result<Vec<u8>, String> {
    let volume = header(path)?;
    let picture = volume::slice(path, &volume, n, still)?;
    let mut png = Vec::new();
    picture
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok(png)
}

/// The middle slice, as the volume's picture.
pub fn preview(path: &Path) -> Result<Vec<u8>, String> {
    let (middle, _) = layout(path)?;
    slice(path, middle, &|| true)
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
        let first = image::load_from_memory(&slice(&path, 0, &|| true).unwrap())
            .unwrap()
            .to_luma8();
        assert!(
            first.pixels().all(|p| p.0 == [0]),
            "darker than the middle's window"
        );
        let last = image::load_from_memory(&slice(&path, 4, &|| true).unwrap())
            .unwrap()
            .to_luma8();
        assert!(last.pixels().all(|p| p.0 == [255]));
        assert!(slice(&path, 5, &|| true).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
