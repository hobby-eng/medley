//! How the axes of a volume lie in the body: the size of a step along each, and which way it
//! goes, where the file says. Directions are DICOM's: towards the patient's left, back and head.

/// A direction or a place: towards the left, the back and the head.
pub type Direction = [f64; 3];

/// How much of `a` lies along `b`.
pub fn across(a: Direction, b: Direction) -> f64 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

/// The direction upright on both.
pub fn cross([a, b, c]: Direction, [d, e, f]: Direction) -> Direction {
    [b * f - c * e, c * d - a * f, a * e - b * d]
}

/// The direction made one long; `None` for one that goes nowhere.
pub fn unit(direction: Direction) -> Option<Direction> {
    let length = across(direction, direction).sqrt();
    (length.is_finite() && length > 1e-9).then(|| direction.map(|part| part / length))
}

/// The axes of a volume: along its rows, down its columns and through its slices.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Axes {
    /// The size of a step along each, in millimetres where they are known.
    pub steps: [f64; 3],
    /// The steps are millimetres, as the file gives them.
    pub real: bool,
    /// Which way each goes, one long; `None` where the file does not say.
    pub towards: Option<[Direction; 3]>,
}

impl Default for Axes {
    /// Steps of one size, going nobody knows where.
    fn default() -> Self {
        Self {
            steps: [1.0; 3],
            real: false,
            towards: None,
        }
    }
}

/// For the body's left, back and head, in this order, the axis of a volume that runs that way
/// best, and whether it runs the other way.
pub type Laid = [(usize, bool); 3];

impl Axes {
    /// The axes given as the way one step along each goes, in millimetres.
    pub fn of_steps(steps: [Direction; 3]) -> Option<Self> {
        let mut towards = [[0.0; 3]; 3];
        let mut sizes = [0.0; 3];
        for ((step, unit_step), size) in steps.iter().zip(&mut towards).zip(&mut sizes) {
            *unit_step = unit(*step)?;
            *size = across(*step, *step).sqrt();
        }
        // Three directions that lie in one plane span no body.
        let spans = across(cross(towards[0], towards[1]), towards[2]).abs() > 0.1;
        (spans
            && sizes
                .iter()
                .all(|&size| crate::medical::scale::plausible(size)))
        .then_some(Self {
            steps: sizes,
            real: true,
            towards: Some(towards),
        })
    }

    /// Axes with steps of these sizes, where each can be meant, going the ways `towards` says.
    pub fn sized(steps: [f64; 3], towards: Option<[Direction; 3]>) -> Self {
        if !steps
            .iter()
            .all(|&step| crate::medical::scale::plausible(step))
        {
            return Self::default();
        }
        let long = |n: usize| towards.map(|towards| towards[n].map(|part| part * steps[n]));
        long(0)
            .zip(long(1))
            .zip(long(2))
            .and_then(|((x, y), z)| Self::of_steps([x, y, z]))
            .unwrap_or(Self {
                steps,
                real: true,
                towards: None,
            })
    }

    /// Which axis runs towards the left, the back and the head, and whether against it. A
    /// volume that does not say is taken as most are: its rows to the left, its columns to the
    /// back, or to the front where they run `upward`, and its slices to the head.
    pub fn laid(&self, upward: bool) -> Laid {
        let Some(towards) = self.towards else {
            return [(0, false), (1, upward), (2, false)];
        };
        const ORDERS: [[usize; 3]; 6] = [
            [0, 1, 2],
            [0, 2, 1],
            [1, 0, 2],
            [1, 2, 0],
            [2, 0, 1],
            [2, 1, 0],
        ];
        let along = |order: &[usize; 3]| -> f64 {
            order
                .iter()
                .enumerate()
                .map(|(way, &axis)| towards[axis][way].abs())
                .sum()
        };
        let best = ORDERS
            .into_iter()
            .max_by(|a, b| along(a).total_cmp(&along(b)))
            .unwrap_or([0, 1, 2]);
        std::array::from_fn(|way| (best[way], towards[best[way]][way] < 0.0))
    }

    /// How far the axes lie aslant in the body, in degrees: 0 where they run with it.
    pub fn aslant(&self) -> f64 {
        let Some(towards) = self.towards else {
            return 0.0;
        };
        self.laid(false)
            .iter()
            .enumerate()
            .map(|(way, &(axis, _))| towards[axis][way].abs().clamp(0.0, 1.0).acos().to_degrees())
            .fold(0.0, f64::max)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_axes_are_laid_along_the_body() {
        // An ordinary CT: rows to the left, columns to the back, slices to the head.
        let axial = Axes::of_steps([[0.7, 0.0, 0.0], [0.0, 0.7, 0.0], [0.0, 0.0, 5.0]]).unwrap();
        assert_eq!(axial.steps, [0.7, 0.7, 5.0]);
        assert_eq!(axial.laid(true), [(0, false), (1, false), (2, false)]);
        assert!(axial.aslant() < 1e-6);
        // Slices from the left to the right, their rows to the back and their columns downwards.
        let sagittal =
            Axes::of_steps([[0.0, 1.0, 0.0], [0.0, 0.0, -1.0], [-3.0, 0.0, 0.0]]).unwrap();
        assert_eq!(sagittal.laid(false), [(2, true), (0, false), (1, true)]);
        // Turned by 45 degrees, each axis still goes one way of its own.
        let half = std::f64::consts::FRAC_1_SQRT_2;
        let turned = Axes::of_steps([[half, half, 0.0], [-half, half, 0.0], [0.0, 0.0, 1.0]]);
        let turned = turned.unwrap();
        let mut used = turned.laid(false).map(|(axis, _)| axis);
        used.sort_unstable();
        assert_eq!(used, [0, 1, 2]);
        assert!((turned.aslant() - 45.0).abs() < 1e-6);
        // What a file does not say, and what cannot be.
        assert_eq!(
            Axes::default().laid(true),
            [(0, false), (1, true), (2, false)]
        );
        let flat = [[1.0, 0.0, 0.0], [2.0, 0.0, 0.0], [0.0, 0.0, 1.0]];
        assert_eq!(Axes::of_steps(flat), None);
        assert_eq!(Axes::of_steps([[0.0; 3]; 3]), None);
        assert_eq!(Axes::of_steps([[f64::NAN; 3]; 3]), None);
    }
}
