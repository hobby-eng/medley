//! Which values of a grey scan show as black and which as white. A scan holds more shades than a
//! screen shows, so a window of them is brought into view: the values around its centre, as many
//! as its width. A file names one of its own; a CT, whose values mean the same everywhere, can be
//! shown in the window of a tissue.

/// The values shown from black to white.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Window {
    pub centre: f64,
    pub width: f64,
}

impl Window {
    /// The window from `low`, black, to `high`, white.
    pub fn between(low: f64, high: f64) -> Self {
        Self {
            centre: f64::midpoint(low, high),
            width: high - low,
        }
    }

    /// The window of everything from the lowest value to the highest; one value alone is grey.
    pub fn over((low, high): (f64, f64)) -> Self {
        if high > low {
            Self::between(low, high)
        } else {
            Self {
                centre: low,
                width: 1.0,
            }
        }
    }

    /// Its lowest and its highest value.
    #[cfg(any(feature = "medical", test))]
    pub fn ends(self) -> (f64, f64) {
        (
            self.centre - self.width / 2.0,
            self.centre + self.width / 2.0,
        )
    }
}

/// The window a person asked for; without the medical tools only the file's.
#[cfg_attr(
    not(any(feature = "medical", test)),
    expect(dead_code, reason = "asked for by them")
)]
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Contrast {
    /// The one each file names.
    #[default]
    File,
    /// From the lowest value of the frame shown to its highest.
    Whole,
    /// A tissue's, in Hounsfield units: any CT is shown in it, and nothing else is.
    Tissue(Window),
    /// Set by hand on the scans of one series.
    Own(Window, String),
}

/// What the values of a scan count, as far as the windows of tissues ask.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Units {
    /// Hounsfield units, as the file says: any tissue's window fits.
    Hounsfield,
    /// The file does not say, and they may be: a tissue's window is offered for this scan
    /// alone, never taken over from another.
    #[cfg_attr(
        not(any(feature = "medical", test)),
        expect(dead_code, reason = "a volume's")
    )]
    Unsaid,
    /// Something else.
    #[default]
    Other,
}

/// How the greys of a frame were made.
#[derive(Clone, Debug, PartialEq)]
pub struct Greys {
    pub window: Window,
    /// The lowest and the highest value of the frame.
    pub range: (f64, f64),
    pub units: Units,
    /// What the scans shown alike have in common.
    pub series: String,
    /// The window is the one the file names, not one asked for or found from the values.
    pub named: bool,
}

impl Contrast {
    /// The window it asks of a frame whose values lie within `range`; `None` where the file's
    /// own stays.
    pub fn window(&self, units: Units, series: &str, range: (f64, f64)) -> Option<Window> {
        match self {
            Self::File => None,
            Self::Whole => Some(Window::over(range)),
            Self::Tissue(window) => (units == Units::Hounsfield).then_some(*window),
            Self::Own(window, of) => (of == series).then_some(*window),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_is_asked_only_of_what_it_was_meant_for() {
        let brain = Window {
            centre: 40.0,
            width: 80.0,
        };
        assert_eq!(brain.ends(), (0.0, 80.0));
        assert_eq!(Window::between(0.0, 80.0), brain);
        let range = (-1000.0, 3000.0);
        assert_eq!(Contrast::File.window(Units::Hounsfield, "a", range), None);
        assert_eq!(
            Contrast::Tissue(brain).window(Units::Hounsfield, "a", range),
            Some(brain)
        );
        for units in [Units::Unsaid, Units::Other] {
            assert_eq!(Contrast::Tissue(brain).window(units, "a", range), None);
        }
        let own = Contrast::Own(brain, "a".into());
        assert_eq!(own.window(Units::Other, "a", range), Some(brain));
        assert_eq!(own.window(Units::Other, "b", range), None);
        assert_eq!(
            Contrast::Whole.window(Units::Other, "a", range),
            Some(Window::between(-1000.0, 3000.0))
        );
        // A frame of one value still has a window.
        assert_eq!(
            Contrast::Whole.window(Units::Other, "a", (5.0, 5.0)),
            Some(Window::between(4.5, 5.5))
        );
    }
}
