//! How long a pixel of a picture is in the body, in millimetres, as its file says, and lengths
//! and areas as text in the unit chosen.

/// The unit lengths and areas are given in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Unit {
    #[default]
    Millimetres,
    Centimetres,
    Inches,
}

impl Unit {
    /// The unit of the window's choice, 0 mm, 1 cm, 2 in.
    pub fn from_index(index: i32) -> Self {
        match index {
            1 => Self::Centimetres,
            2 => Self::Inches,
            _ => Self::Millimetres,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Millimetres => "mm",
            Self::Centimetres => "cm",
            Self::Inches => "in",
        }
    }

    fn millimetres(self) -> f64 {
        match self {
            Self::Millimetres => 1.0,
            Self::Centimetres => 10.0,
            Self::Inches => 25.4,
        }
    }
}

/// Where a picture's scale comes from, which decides how far it can be trusted.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Source {
    /// The file gives none.
    #[default]
    Nowhere,
    /// The size of a pixel in the body, as scanners write it.
    File,
    /// The size of a pixel in the body, though the file names no unit: millimetres as usual.
    Unnamed,
    /// The size of a pixel at an X-ray's detector, behind the body, which it shows enlarged.
    Detector,
    /// That size made smaller by the magnification the file estimates.
    Magnified(f64),
    /// The size of a pixel on a film or a page that was scanned.
    Film,
    /// Ultrasound: each picture within the screen has a scale of its own.
    Regions,
    /// The person drew over something of a known length.
    Person,
}

/// A part of a picture with a scale of its own, in pixels: from left and top up to right and
/// bottom, those included.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Part {
    pub edges: [f64; 4],
    pub pixel: (f64, f64),
}

/// The scale of a picture.
#[derive(Clone, Debug, PartialEq)]
pub struct Scale {
    /// The millimetres one pixel covers, across and down.
    pub pixel: Option<(f64, f64)>,
    /// The parts that have one of their own, where the whole has none.
    pub parts: Vec<Part>,
    /// A pixel's width and height against each other, where its size is not known.
    pub shape: (f64, f64),
    pub source: Source,
}

impl Default for Scale {
    /// Square pixels of no known size.
    fn default() -> Self {
        Self {
            pixel: None,
            parts: Vec::new(),
            shape: (1.0, 1.0),
            source: Source::Nowhere,
        }
    }
}

/// What a step of one pixel across and one down is worth at a place of a picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Step {
    pub x: f64,
    pub y: f64,
    /// The steps are millimetres, else pixels.
    pub real: bool,
}

/// The millimetres in one of the unit a file or a person names, however its letters are cased;
/// `None` where the name is no unit of length known here.
pub fn millimetres_in(name: &str) -> Option<f64> {
    Some(match name.trim().to_lowercase().as_str() {
        "mm" | "millimetre" | "millimetres" | "millimeter" | "millimeters" | "мм" => 1.0,
        "cm" | "centimetre" | "centimetres" | "centimeter" | "centimeters" | "см" => 10.0,
        "m" | "metre" | "metres" | "meter" | "meters" | "м" => 1000.0,
        "in" | "inch" | "inches" | "\"" | "″" => 25.4,
        // The micro sign and the Greek letter look the same.
        "µm" | "μm" | "um" | "micron" | "microns" | "micrometre" | "micrometres" | "micrometer"
        | "micrometers" => 1e-3,
        "nm" | "nanometre" | "nanometres" | "nanometer" | "nanometers" => 1e-6,
        _ => return None,
    })
}

/// Whether a pixel's size can be meant: a number above nothing, up to ten metres.
pub fn plausible(size: f64) -> bool {
    size.is_finite() && size > 1e-9 && size <= 10_000.0
}

impl Scale {
    /// The whole picture at one size of its pixels; `None` where the size cannot be meant.
    pub fn whole((x, y): (f64, f64), source: Source) -> Option<Self> {
        (plausible(x) && plausible(y)).then_some(Self {
            pixel: Some((x, y)),
            parts: Vec::new(),
            shape: (x, y),
            source,
        })
    }

    /// What a pixel is worth where all of `points` lie.
    pub fn at(&self, points: &[(f64, f64)]) -> Step {
        let held = |part: &&Part| {
            let [left, top, right, bottom] = part.edges;
            points.iter().all(|&(x, y)| {
                (left..=right + 1.0).contains(&x) && (top..=bottom + 1.0).contains(&y)
            })
        };
        if let Some((x, y)) = self
            .pixel
            .or_else(|| self.parts.iter().find(held).map(|part| part.pixel))
        {
            return Step { x, y, real: true };
        }
        // Pixels that are not square count by the geometric mean, so a length lies between
        // what it is across and down.
        let (x, y) = self.shape;
        let mean = (x * y).sqrt();
        Step {
            x: x / mean,
            y: y / mean,
            real: false,
        }
    }

    /// The scale under which the line between `from` and `to` is `length` millimetres long.
    pub fn set_by(&self, from: (f64, f64), to: (f64, f64), length: f64) -> Option<Self> {
        let step = self.at(&[from, to]);
        let now = ((to.0 - from.0) * step.x).hypot((to.1 - from.1) * step.y);
        if !(now > 0.0 && length.is_finite() && length > 0.0) {
            return None;
        }
        let grow = length / now;
        Self::whole((step.x * grow, step.y * grow), Source::Person)
    }

    /// The scale in words where a length read without them would mislead, for what leaves the
    /// window: a detector's or a film's size is not the body's, and a scale may be a guess or
    /// a person's.
    pub fn caution(&self) -> Option<String> {
        match self.source {
            Source::Nowhere | Source::File | Source::Regions => None,
            Source::Unnamed
            | Source::Detector
            | Source::Magnified(_)
            | Source::Film
            | Source::Person => Some(self.text()),
        }
    }

    /// The scale in words, as the window shows it under the tools.
    pub fn text(&self) -> String {
        let pixel = self.pixel.map(|(x, y)| {
            if ((x - y) / x).abs() < 1e-4 {
                format!("1 pixel = {} mm", short(x))
            } else {
                format!("1 pixel = {} × {} mm", short(x), short(y))
            }
        });
        match (self.source, pixel) {
            (Source::Regions, _) => {
                "Scale of each ultrasound picture, from the file; measure within one.".into()
            }
            (Source::Nowhere, _) | (_, None) => {
                "No scale in the file: lengths are in pixels. Draw a line over a known length, then \
                 press Set scale."
                    .into()
            }
            (Source::File, Some(pixel)) => format!("{pixel}, from the file."),
            (Source::Unnamed, Some(pixel)) => {
                format!("{pixel}: the file names no unit, taken as millimetres.")
            }
            (Source::Detector, Some(pixel)) => format!(
                "{pixel} at the X-ray's detector: the body itself is smaller than measured."
            ),
            (Source::Magnified(by), Some(pixel)) => format!(
                "{pixel}, from the file, with the magnification it estimates ({} ×).",
                short(by)
            ),
            (Source::Film, Some(pixel)) => {
                format!("{pixel} of the film that was scanned, from the file.")
            }
            (Source::Person, Some(pixel)) => format!("{pixel}, as you set it."),
        }
    }
}

/// A number with three digits that count, no more than needed: `1235`, `42.3`, `0.00123`.
pub fn short(value: f64) -> String {
    if value == 0.0 || !value.is_finite() {
        return if value == 0.0 {
            "0".into()
        } else {
            "–".into()
        };
    }
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "0 to 9 decimals"
    )]
    let decimals = (2.0 - value.abs().log10().floor()).clamp(0.0, 9.0) as usize;
    let text = format!("{value:.decimals$}");
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    }
}

/// A length in millimetres, or in pixels where no scale is known.
pub fn length_text(length: f64, real: bool, unit: Unit) -> String {
    if !real {
        return format!("{length:.0} px");
    }
    let shown = length / unit.millimetres();
    // A tenth of a millimetre is as fine as most scans show; a microscope's are finer.
    let text = match unit {
        _ if shown < 1.0 => short(shown),
        Unit::Millimetres => format!("{shown:.1}"),
        _ => format!("{shown:.2}"),
    };
    format!("{text} {}", unit.name())
}

/// An area in square millimetres, or in pixels where no scale is known.
pub fn area_text(area: f64, real: bool, unit: Unit) -> String {
    if !real {
        return format!("{area:.0} px²");
    }
    let shown = area / (unit.millimetres() * unit.millimetres());
    let text = match unit {
        _ if shown < 1.0 => short(shown),
        Unit::Millimetres => format!("{shown:.1}"),
        _ => format!("{shown:.2}"),
    };
    format!("{text} {}²", unit.name())
}

/// A length as a person types it, such as `50`, `5 cm` or `1.5 in`, in millimetres; a number
/// alone is in `unit`.
pub fn parse_length(text: &str, unit: Unit) -> Option<f64> {
    let text = text.trim().to_lowercase().replace(',', ".");
    let end = text
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(text.len());
    let number: f64 = text[..end].parse().ok()?;
    let by = match text[end..].trim() {
        "" => unit.millimetres(),
        named => millimetres_in(named)?,
    };
    let length = number * by;
    (length.is_finite() && length > 0.0).then_some(length)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_length_is_told_in_the_unit_chosen() {
        assert_eq!(length_text(42.34, true, Unit::Millimetres), "42.3 mm");
        assert_eq!(length_text(42.34, true, Unit::Centimetres), "4.23 cm");
        assert_eq!(length_text(42.34, true, Unit::Inches), "1.67 in");
        assert_eq!(length_text(0.012_34, true, Unit::Millimetres), "0.0123 mm");
        assert_eq!(length_text(42.34, false, Unit::Inches), "42 px");
        assert_eq!(area_text(321.0, true, Unit::Centimetres), "3.21 cm²");
        assert_eq!(area_text(321.04, true, Unit::Millimetres), "321.0 mm²");
        assert_eq!(area_text(321.0, false, Unit::Centimetres), "321 px²");
        assert_eq!(short(1234.6), "1235");
        assert_eq!(short(-42.0), "-42");
        assert_eq!(short(0.001_23), "0.00123");
        assert_eq!(short(0.0), "0");
    }

    #[test]
    fn a_length_is_read_as_typed() {
        let read = |text| parse_length(text, Unit::Millimetres);
        assert_eq!(read("50"), Some(50.0));
        assert_eq!(read(" 5 cm "), Some(50.0));
        assert_eq!(read("2,5cm"), Some(25.0));
        assert_eq!(read("2 in"), Some(50.8));
        assert_eq!(parse_length("5", Unit::Centimetres), Some(50.0));
        for refused in ["", "cm", "0", "-4", "5 apples", "1.2.3", "nan"] {
            assert_eq!(read(refused), None, "{refused}");
        }
    }

    #[test]
    fn a_known_length_sets_the_scale_and_keeps_the_pixels_shape() {
        let scale = Scale {
            shape: (1.0, 2.0),
            ..Scale::default()
        };
        // Ten pixels down are as long as twenty across.
        let set = scale.set_by((0.0, 0.0), (0.0, 10.0), 40.0).unwrap();
        let step = set.at(&[(1.0, 1.0)]);
        assert!((step.x - 2.0).abs() < 1e-9 && (step.y - 4.0).abs() < 1e-9);
        assert!(step.real);
        assert_eq!(scale.set_by((3.0, 3.0), (3.0, 3.0), 40.0), None);
        assert!(set.text().contains("as you set it"));
        assert_eq!(Scale::whole((0.0, 1.0), Source::File), None);
        assert_eq!(Scale::whole((f64::NAN, 1.0), Source::File), None);
    }

    #[test]
    fn a_part_of_the_picture_measures_only_within_itself() {
        let scale = Scale {
            parts: vec![Part {
                edges: [10.0, 10.0, 99.0, 99.0],
                pixel: (0.5, 0.5),
            }],
            source: Source::Regions,
            ..Scale::default()
        };
        assert!(scale.at(&[(10.0, 10.0), (100.0, 100.0)]).real);
        assert!(!scale.at(&[(10.0, 10.0), (101.0, 50.0)]).real);
        assert!(!scale.at(&[(5.0, 10.0), (50.0, 50.0)]).real);
    }
}
