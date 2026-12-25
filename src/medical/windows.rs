//! The windows of a CT's tissues, and a window turned by hand.
use crate::media::contrast::{Greys, Window};

/// The windows radiologists look at a CT in, in Hounsfield units, by the tissue each shows best.
pub const TISSUES: [(&str, Window); 4] = [
    (
        "Bone",
        Window {
            centre: 400.0,
            width: 1800.0,
        },
    ),
    (
        "Lung",
        Window {
            centre: -600.0,
            width: 1500.0,
        },
    ),
    (
        "Brain",
        Window {
            centre: 40.0,
            width: 80.0,
        },
    ),
    (
        "Soft tissue",
        Window {
            centre: 50.0,
            width: 400.0,
        },
    ),
];

/// The window of `greys` after a drag of `across` and `down`, in shares of the photo's width
/// and height: to the right wider, which softens the contrast, and down lower, which brightens.
pub fn dragged(greys: &Greys, across: f64, down: f64) -> Window {
    let (low, high) = greys.range;
    // As far as the values go, or the window where that is wider, as a tissue's may be.
    let reach = (high - low).max(greys.window.width).max(f64::MIN_POSITIVE);
    // A narrow window is turned finely, a wide one coarsely.
    let step = greys.window.width.max(reach / 50.0) * 2.0;
    let turned = Window {
        centre: (greys.window.centre - down * step).clamp(low - reach, high + reach),
        width: (greys.window.width + across * step).clamp(reach / 1000.0, reach * 2.0),
    };
    // Numbers no scan has may come to none at all; the window then stays.
    if turned.centre.is_finite() && turned.width.is_finite() {
        turned
    } else {
        greys.window
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::contrast::Units;

    #[test]
    fn a_drag_turns_the_window_within_reason() {
        let greys = Greys {
            window: TISSUES[2].1,
            range: (-1000.0, 3000.0),
            units: Units::Hounsfield,
            series: String::new(),
            named: true,
        };
        assert_eq!(dragged(&greys, 0.0, 0.0), greys.window);
        let turned = dragged(&greys, 0.25, 0.25);
        assert!(turned.width > 80.0, "softer to the right");
        assert!(turned.centre < 40.0, "brighter downwards");
        for far in [-1e9, 1e9] {
            let turned = dragged(&greys, far, far);
            assert!(turned.width >= 4.0 && turned.width <= 8000.0);
            assert!((-5000.0..=7000.0).contains(&turned.centre));
        }
        // A frame of one value has nothing to turn, and nothing breaks.
        let flat = Greys {
            window: Window::over((5.0, 5.0)),
            range: (5.0, 5.0),
            ..greys
        };
        assert!(dragged(&flat, 1.0, 1.0).width > 0.0);
        let wild = Greys {
            window: Window::over((0.0, f64::MAX)),
            range: (-f64::MAX, f64::MAX),
            ..flat
        };
        let turned = dragged(&wild, 0.1, 0.1);
        assert!(turned.centre.is_finite() && turned.width.is_finite());
    }
}
