//! The values of a picture's pixels as its file means them, such as a CT's Hounsfield units, and
//! what they come to within an area.

/// The values of one frame, row after row as it is shown.
#[derive(Clone, Debug, PartialEq)]
pub struct Values {
    width: usize,
    numbers: Numbers,
    /// What they count, such as `HU`; empty where the file does not say.
    pub unit: String,
}

#[derive(Clone, Debug, PartialEq)]
enum Numbers {
    Bytes(Vec<u8>),
    Wide(Vec<f32>),
}

/// What the values within an area come to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stats {
    pub count: u64,
    pub mean: f64,
    /// The standard deviation, over all of them.
    pub spread: f64,
    pub least: f64,
    pub most: f64,
}

impl Values {
    /// Numbers of a frame `width` wide.
    pub fn wide(width: usize, numbers: Vec<f32>, unit: String) -> Self {
        Self {
            width,
            numbers: Numbers::Wide(numbers),
            unit,
        }
    }

    /// The numbers alone.
    pub fn into_numbers(self) -> Vec<f32> {
        match self.numbers {
            Numbers::Bytes(bytes) => bytes.into_iter().map(f32::from).collect(),
            Numbers::Wide(wide) => wide,
        }
    }

    /// How bright an ordinary picture is, 0 black to 255 white.
    pub fn brightness(picture: &image::DynamicImage) -> Self {
        let grey = picture.to_luma8();
        Self {
            width: grey.width() as usize,
            numbers: Numbers::Bytes(grey.into_raw()),
            unit: "of 255".into(),
        }
    }

    fn get(&self, at: usize) -> Option<f64> {
        match &self.numbers {
            Numbers::Bytes(bytes) => bytes.get(at).copied().map(f64::from),
            Numbers::Wide(wide) => wide.get(at).copied().map(f64::from),
        }
        .filter(|value| value.is_finite())
    }

    /// The values of the pixels in these runs, each a row and the columns from one up to
    /// another; `None` where there is none.
    pub fn stats(&self, runs: impl Iterator<Item = (usize, usize, usize)>) -> Option<Stats> {
        let (mut count, mut mean, mut squares) = (0_u64, 0.0, 0.0);
        let (mut least, mut most) = (f64::INFINITY, f64::NEG_INFINITY);
        for (row, from, to) in runs {
            for column in from..to.min(self.width) {
                let Some(value) = self.get(row * self.width + column) else {
                    continue;
                };
                // Welford's way, which stays exact however many values there are.
                count += 1;
                let off = value - mean;
                #[expect(clippy::cast_precision_loss, reason = "a count of pixels")]
                let share = off / count as f64;
                mean += share;
                squares += off * (value - mean);
                least = least.min(value);
                most = most.max(value);
            }
        }
        #[expect(clippy::cast_precision_loss, reason = "a count of pixels")]
        let spread = (squares / count.max(1) as f64).sqrt();
        (count > 0).then_some(Stats {
            count,
            mean,
            spread,
            least,
            most,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_values_of_an_area_are_summed_up() {
        let values = Values::wide(
            4,
            vec![
                1.0,
                2.0,
                3.0,
                4.0, //
                5.0,
                f32::NAN,
                7.0,
                8.0,
            ],
            "HU".into(),
        );
        let stats = values.stats([(0, 1, 3), (1, 0, 2)].into_iter()).unwrap();
        assert_eq!(stats.count, 3, "a value that is no number is left out");
        assert!((stats.mean - 10.0 / 3.0).abs() < 1e-9);
        assert!((stats.spread - (14.0_f64 / 9.0).sqrt()).abs() < 1e-9);
        assert_eq!((stats.least, stats.most), (2.0, 5.0));
        // Past the frame there is nothing.
        assert_eq!(values.stats([(0, 4, 9), (7, 0, 4)].into_iter()), None);
    }

    #[test]
    fn an_ordinary_picture_gives_its_brightness() {
        let picture = image::DynamicImage::ImageLuma8(image::GrayImage::from_fn(2, 1, |x, _| {
            image::Luma([if x == 0 { 10 } else { 30 }])
        }));
        let stats = Values::brightness(&picture)
            .stats(std::iter::once((0, 0, 2)))
            .unwrap();
        assert_eq!(
            (stats.mean, stats.least, stats.most, stats.spread),
            (20.0, 10.0, 30.0, 10.0)
        );
    }
}
