//! Every fact Properties shows about the selected photo, in sections: the file, the image and its
//! coding, the camera, the place, and the author and comments.
use crate::files;
use crate::media::{coding, resolution};
use std::path::Path;

/// One line of Properties: a section heading, or a fact with its label.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::workspaces::viewer::library) struct Line {
    pub heading: bool,
    pub label: String,
    pub value: String,
}

/// The section of each camera fact the details panel shows; facts not named here belong to the
/// image.
const SECTIONS: [(&str, &str); 17] = [
    ("Taken", "Camera"),
    ("Camera make", "Camera"),
    ("Camera model", "Camera"),
    ("Lens", "Camera"),
    ("Exposure time", "Camera"),
    ("Aperture", "Camera"),
    ("ISO", "Camera"),
    ("Exposure bias", "Camera"),
    ("Flash", "Camera"),
    ("Focal length", "Camera"),
    ("GPS latitude", "Location"),
    ("GPS longitude", "Location"),
    ("GPS", "Location"),
    ("Artist", "Author and comments"),
    ("Copyright", "Author and comments"),
    ("Software", "Author and comments"),
    ("Comment", "Author and comments"),
];

/// The order of the sections.
const ORDER: [&str; 5] = ["File", "Image", "Camera", "Location", "Author and comments"];

/// The lines of Properties for the photo at `path`: its bytes, its pixel size, the camera facts
/// of the details panel and whether it holds a colour profile. Empty sections are left out.
pub(super) fn lines(
    path: &Path,
    bytes: &[u8],
    (width, height): (u32, u32),
    camera: &[(String, String)],
    profile: bool,
) -> Vec<Line> {
    let mut facts: Vec<(&str, String, String)> = files::details::about(path)
        .into_iter()
        .map(|(label, value)| ("File", label, value))
        .collect();
    let megapixels = f64::from(width) * f64::from(height) / 1_000_000.0;
    facts.push((
        "Image",
        "Dimensions".into(),
        format!("{width} × {height} px ({megapixels:.1} MP)"),
    ));
    facts.push((
        "Image",
        "Aspect".into(),
        resolution::aspect((width, height)),
    ));
    match resolution::dpi(bytes) {
        Some(dpi) => {
            facts.push(("Image", "Resolution".into(), resolution::dpi_text(dpi)));
            facts.push((
                "Image",
                "Print size".into(),
                resolution::print_size((width, height), dpi),
            ));
        }
        None => facts.push(("Image", "Resolution".into(), "None found".into())),
    }
    facts.push((
        "Image",
        "Good print at 300 DPI".into(),
        format!(
            "Up to {}",
            resolution::print_size((width, height), (300.0, 300.0))
        ),
    ));
    // The format the bytes have, whatever the name says; a name of another format is noted. A
    // camera raw file shows the preview the camera keeps in it, a HEIF picture what FFmpeg made
    // of it.
    let extension = files::extension_of(path)
        .unwrap_or_default()
        .to_ascii_uppercase();
    if crate::media::raw::is_raw(path) {
        facts.push((
            "Image",
            "Format".into(),
            format!("Camera raw ({extension}), shown by the preview the camera keeps in it"),
        ));
    } else if crate::media::font::is_font(path) {
        facts.push((
            "Image",
            "Format".into(),
            format!("{extension} font, shown by a sheet of its letters"),
        ));
    } else if crate::media::heif::is_heif(path) {
        facts.push((
            "Image",
            "Format".into(),
            format!("{extension}, decoded by FFmpeg"),
        ));
    } else if crate::media::dicom::is_dicom(bytes) {
        facts.push((
            "Image",
            "Format".into(),
            "DICOM, its first frame shown".into(),
        ));
        facts.extend(
            crate::media::dicom::details(bytes)
                .into_iter()
                .map(|(label, value)| ("DICOM", label, value)),
        );
    } else if crate::media::psd::is_psd(bytes) {
        facts.push((
            "Image",
            "Format".into(),
            "Photoshop (PSD), shown by its merged picture".into(),
        ));
    } else if let Some(format) = crate::media::picture::reader(std::io::Cursor::new(bytes))
        .ok()
        .and_then(|reader| reader.format())
    {
        let named = image::ImageFormat::from_path(path).ok();
        let value = match named {
            Some(named) if named != format && format_name(named) != format_name(format) => format!(
                "{}, though the name says {}",
                format_name(format),
                format_name(named)
            ),
            _ => format_name(format).into(),
        };
        facts.push(("Image", "Format".into(), value));
    }
    facts.extend(
        coding::describe(bytes)
            .into_iter()
            .map(|(label, value)| ("Image", label, value)),
    );
    facts.push((
        "Image",
        "Colour profile".into(),
        if profile { "Embedded" } else { "None" }.into(),
    ));
    for (label, value) in camera {
        let section = SECTIONS
            .iter()
            .find(|(known, _)| known == label)
            .map_or("Image", |(_, section)| *section);
        facts.push((section, label.clone(), value.clone()));
    }
    let mut lines = Vec::new();
    for section in ORDER {
        let mut rows = facts.iter().filter(|(of, _, _)| *of == section).peekable();
        if rows.peek().is_none() {
            continue;
        }
        lines.push(Line {
            heading: true,
            label: section.into(),
            value: String::new(),
        });
        lines.extend(rows.map(|(_, label, value)| Line {
            heading: false,
            label: label.clone(),
            value: value.clone(),
        }));
    }
    lines
}

/// The usual name of a format.
fn format_name(format: image::ImageFormat) -> &'static str {
    format
        .extensions_str()
        .iter()
        .find_map(|extension| files::photo_format(extension))
        .map_or("Other", |format| format.name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn facts_fall_into_sections_in_order_and_empty_sections_go() -> Result<(), String> {
        let folder = crate::files::scratch_folder("properties");
        // A PNG file with a JPEG name: the bytes decide the format.
        let path = folder.join("photo.jpg");
        let mut bytes = std::io::Cursor::new(Vec::new());
        image::DynamicImage::new_rgb8(40, 30)
            .write_to(&mut bytes, image::ImageFormat::Png)
            .map_err(|e| e.to_string())?;
        std::fs::write(&path, bytes.get_ref()).map_err(|e| e.to_string())?;
        let camera = [
            ("Camera make".to_owned(), "Public".to_owned()),
            ("GPS longitude".to_owned(), "20.00000° W".to_owned()),
            ("Orientation".to_owned(), "Mirrored".to_owned()),
            ("Comment".to_owned(), "Hello".to_owned()),
        ];
        let lines = lines(&path, bytes.get_ref(), (40, 30), &camera, false);
        let headings: Vec<&str> = lines
            .iter()
            .filter(|l| l.heading)
            .map(|l| l.label.as_str())
            .collect();
        assert_eq!(headings, ORDER);
        let value = |label: &str| {
            lines
                .iter()
                .find(|l| !l.heading && l.label == label)
                .map(|l| l.value.as_str())
        };
        assert_eq!(value("Dimensions"), Some("40 × 30 px (0.0 MP)"));
        assert_eq!(value("Format"), Some("PNG, though the name says JPEG"));
        assert_eq!(value("Aspect"), Some("4:3 (1.33)"));
        assert_eq!(value("Resolution"), Some("None found"));
        assert_eq!(
            value("Good print at 300 DPI"),
            Some("Up to 0.3 × 0.3 cm (0.1 × 0.1 in)")
        );
        assert_eq!(value("Colour"), Some("RGB"));
        assert_eq!(value("GPS longitude"), Some("20.00000° W"));
        let image_rows: Vec<&str> = lines
            .iter()
            .skip_while(|l| l.label != "Image")
            .take_while(|l| l.label != "Camera")
            .map(|l| l.label.as_str())
            .collect();
        assert!(
            image_rows.contains(&"Orientation"),
            "other facts belong to the image"
        );
        let plain = super::lines(&path, bytes.get_ref(), (40, 30), &[], true);
        assert!(!plain.iter().any(|l| l.heading && l.label == "Camera"));
        assert_eq!(
            plain
                .iter()
                .find(|l| l.label == "Colour profile")
                .map(|l| l.value.as_str()),
            Some("Embedded")
        );
        std::fs::remove_dir_all(&folder).map_err(|e| e.to_string())
    }
}
