//! All that measuring one shown frame needs: its size, its scale and its pixels' values.
use super::scale::Scale;
use super::values::Values;
use std::path::Path;

/// A frame as it is measured.
#[derive(Clone, Debug, PartialEq)]
pub struct Gauge {
    pub size: (u32, u32),
    pub scale: Scale,
    pub values: Values,
}

/// Frame `frame` of the file at `path`, read as `bytes` and shown as `picture`; a volume's slice
/// is read again for its values, which `still` stops when it says no.
pub fn read(
    path: &Path,
    bytes: &[u8],
    frame: usize,
    picture: &image::DynamicImage,
    still: &dyn Fn() -> bool,
) -> Result<Gauge, String> {
    let size = (picture.width(), picture.height());
    let (scale, values) = if super::is_volume(path) {
        let volume = super::header(path)?;
        let [width, height, ..] = volume.size.map(|n| u32::try_from(n).ok());
        if width.zip(height) != Some(size) {
            return Err("The file changed since its slice was shown.".into());
        }
        let values = super::volume::values(path, &volume, frame, still)?;
        (volume.scale, values)
    } else if crate::media::dicom::size(bytes) == Some(size) {
        (
            crate::media::dicom::gauge::scale(bytes, frame),
            crate::media::dicom::gauge::grey_values(bytes, frame),
        )
    } else {
        (Scale::default(), None)
    };
    Ok(Gauge {
        size,
        scale,
        values: values.unwrap_or_else(|| Values::brightness(picture)),
    })
}

#[cfg(test)]
mod tests {
    use super::super::scale::Source;
    use super::*;

    #[test]
    fn a_volume_s_slice_is_measured_as_it_is_shown() {
        let dir = crate::files::scratch_folder("medical-gauge");
        let path = dir.join("head.nii");
        let mut bytes = super::super::nifti::tests::header([4, 3, 2]);
        // Voxels of 0.5 × 2 mm.
        bytes[80..84].copy_from_slice(&0.5_f32.to_le_bytes());
        bytes[84..88].copy_from_slice(&2_f32.to_le_bytes());
        bytes[123] = 2;
        for value in 0..24_i16 {
            bytes.extend(value.to_le_bytes());
        }
        std::fs::write(&path, &bytes).unwrap();
        let picture = image::DynamicImage::new_luma8(4, 3);
        let gauge = read(&path, &[], 1, &picture, &|| true).unwrap();
        assert_eq!(gauge.size, (4, 3));
        assert_eq!(gauge.scale.pixel, Some((0.5, 2.0)));
        assert_eq!(gauge.scale.source, Source::File);
        // The second slice holds 12 to 23, its last row shown first.
        let top = gauge.values.stats(std::iter::once((0, 0, 4))).unwrap();
        assert_eq!((top.least, top.most), (20.0, 23.0));
        assert!(read(&path, &[], 2, &picture, &|| true).is_err());
        let other = image::DynamicImage::new_luma8(3, 3);
        assert!(read(&path, &[], 1, &other, &|| true).is_err(), "changed");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn an_ordinary_photo_has_no_scale_but_its_brightness() {
        let picture = image::DynamicImage::new_rgb8(3, 2);
        let gauge = read(Path::new("a.png"), b"\x89PNG", 0, &picture, &|| true).unwrap();
        assert_eq!(gauge.scale, Scale::default());
        assert_eq!(
            gauge.values.stats(std::iter::once((1, 0, 3))).unwrap().mean,
            0.0
        );
    }
}
