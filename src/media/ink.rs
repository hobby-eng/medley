//! A line written with a pen, as a signature is: its corners rounded by a curve through its
//! points, thinner where the hand moved fast and fuller where it went slowly, and tapering where
//! the pen touched down and lifted. The speed is read from the points themselves: a pad takes a
//! point at each movement it hears, so points far apart were drawn fast.

/// A line traced as a pen leaves it: points along a curve, each with how wide the line is there,
/// as a share of the pen's usual width.
pub struct Trace {
    pub points: Vec<(f64, f64)>,
    pub widths: Vec<f64>,
}

/// The narrowest and the widest a line gets, as shares of the pen's usual width.
const THINNEST: f64 = 0.45;
pub const FULLEST: f64 = 1.35;
/// Where a line starts and ends, the share of its width it has.
const TIP: f64 = 0.3;
/// Points of the curve between two points of the line.
const BETWEEN: usize = 4;
/// The widths a line is drawn in, from thin to full, where one width serves a run of it.
pub const STEPS: usize = 8;

/// The line's points' widths from the spacing between them: far apart, fast and thin; close,
/// slow and full; evened over the neighbours, and tapered at both ends.
fn widths(line: &[(f64, f64)]) -> Vec<f64> {
    let count = line.len();
    let steps: Vec<f64> = line
        .windows(2)
        .map(|pair| (pair[1].0 - pair[0].0).hypot(pair[1].1 - pair[0].1))
        .collect();
    let mut sorted: Vec<f64> = steps.iter().copied().filter(|s| *s > 0.0).collect();
    sorted.sort_by(f64::total_cmp);
    let usual = sorted
        .get(sorted.len() / 2)
        .copied()
        .unwrap_or(1.0)
        .max(f64::EPSILON);
    // A point's speed is that of the steps on both sides of it.
    let raw: Vec<f64> = (0..count)
        .map(|at| {
            let near: Vec<f64> = [at.checked_sub(1).and_then(|i| steps.get(i)), steps.get(at)]
                .into_iter()
                .flatten()
                .copied()
                .collect();
            let speed = if near.is_empty() {
                1.0
            } else {
                near.iter().sum::<f64>() / near.len() as f64 / usual
            };
            (1.4 - 0.5 * speed).clamp(THINNEST, FULLEST)
        })
        .collect();
    // Evened over five points, so a width never jumps.
    let mut even: Vec<f64> = (0..count)
        .map(|at| {
            let from = at.saturating_sub(2);
            let to = (at + 3).min(count);
            raw[from..to].iter().sum::<f64>() / (to - from) as f64
        })
        .collect();
    // The pen touches down and lifts off thin.
    let taper = (count / 3).clamp(1, 6);
    for (at, width) in even.iter_mut().enumerate() {
        let from_end = at.min(count - 1 - at);
        if from_end < taper {
            *width *= TIP + (1.0 - TIP) * from_end as f64 / taper as f64;
        }
    }
    even
}

/// The line as a pen leaves it: a curve through its points (Catmull-Rom), with the widths
/// between points shading from one to the next. A dot stays a dot.
pub fn trace(line: &[(f64, f64)]) -> Trace {
    // A point given twice, as a pad gives the first, would bend the curve back on itself.
    let mut kept: Vec<(f64, f64)> = Vec::with_capacity(line.len());
    for &point in line {
        if kept.last() != Some(&point) {
            kept.push(point);
        }
    }
    let line = if kept.len() >= 2 {
        kept.as_slice()
    } else {
        line
    };
    if line.len() < 2 || line.windows(2).all(|pair| pair[0] == pair[1]) {
        return Trace {
            points: line.first().map(|&p| vec![p, p]).unwrap_or_default(),
            widths: if line.is_empty() {
                Vec::new()
            } else {
                vec![1.0, 1.0]
            },
        };
    }
    let given = widths(line);
    let at = |i: isize| line[i.clamp(0, line.len() as isize - 1) as usize];
    let mut points = Vec::with_capacity(line.len() * BETWEEN);
    let mut widths = Vec::with_capacity(line.len() * BETWEEN);
    for i in 0..line.len() - 1 {
        let (p0, p1, p2, p3) = (
            at(i as isize - 1),
            at(i as isize),
            at(i as isize + 1),
            at(i as isize + 2),
        );
        for step in 0..BETWEEN {
            let t = step as f64 / BETWEEN as f64;
            let (t2, t3) = (t * t, t * t * t);
            let curve = |a: f64, b: f64, c: f64, d: f64| {
                0.5 * (2.0 * b
                    + (c - a) * t
                    + (2.0 * a - 5.0 * b + 4.0 * c - d) * t2
                    + (3.0 * b - a - 3.0 * c + d) * t3)
            };
            points.push((curve(p0.0, p1.0, p2.0, p3.0), curve(p0.1, p1.1, p2.1, p3.1)));
            widths.push(given[i] + (given[i + 1] - given[i]) * t);
        }
    }
    points.push(*line.last().unwrap_or(&(0.0, 0.0)));
    widths.push(*given.last().unwrap_or(&1.0));
    Trace { points, widths }
}

/// Which of the `STEPS` widths a width falls in.
pub fn step_of(width: f64) -> usize {
    let share = ((width - TIP * THINNEST) / (FULLEST - TIP * THINNEST)).clamp(0.0, 1.0);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "0 to STEPS - 1"
    )]
    let step = (share * STEPS as f64).floor() as usize;
    step.min(STEPS - 1)
}

/// The width a step is drawn in: its middle.
pub fn step_width(step: usize) -> f64 {
    TIP * THINNEST + (FULLEST - TIP * THINNEST) * (step as f64 + 0.5) / STEPS as f64
}

/// The lines grouped by width for a drawing that strokes one width at a time: for each step,
/// the runs of segments in it, each a polyline. Runs overlap their neighbours by a point, so the
/// line shows no gap where its width changes.
pub fn runs(lines: &[Vec<(f64, f64)>]) -> Vec<Vec<Vec<(f64, f64)>>> {
    let mut by_step: Vec<Vec<Vec<(f64, f64)>>> = vec![Vec::new(); STEPS];
    for line in lines {
        let traced = trace(line);
        let mut current: Option<(usize, Vec<(f64, f64)>)> = None;
        for (pair, widths) in traced.points.windows(2).zip(traced.widths.windows(2)) {
            let step = step_of((widths[0] + widths[1]) / 2.0);
            match &mut current {
                Some((now, run)) if *now == step => run.push(pair[1]),
                _ => {
                    if let Some((now, run)) = current.take() {
                        by_step[now].push(run);
                    }
                    current = Some((step, vec![pair[0], pair[1]]));
                }
            }
        }
        if let Some((now, run)) = current {
            by_step[now].push(run);
        }
    }
    by_step
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_rounded_tapered_and_thinner_where_fast() {
        // Slow at first (points close together), fast after (far apart).
        let mut line: Vec<(f64, f64)> = (0..10).map(|i| (f64::from(i), 0.0)).collect();
        line.extend((1..10).map(|i| (9.0 + f64::from(i) * 8.0, 0.0)));
        let traced = trace(&line);
        assert_eq!(traced.points.len(), traced.widths.len());
        assert!(
            traced.points.len() > line.len() * 3,
            "a curve through the points"
        );
        let middle_slow = traced.widths[4 * BETWEEN];
        let middle_fast = traced.widths[14 * BETWEEN];
        assert!(middle_slow > middle_fast, "{middle_slow} > {middle_fast}");
        assert!(traced.widths[0] < middle_slow && *traced.widths.last().unwrap() < middle_fast);
        assert!(
            traced
                .widths
                .iter()
                .all(|w| (TIP * THINNEST - 1e-9..=FULLEST).contains(w))
        );
        // The curve passes through the line's own points.
        assert_eq!(traced.points[BETWEEN], line[1]);
        let dot = trace(&[(3.0, 4.0), (3.0, 4.0)]);
        assert_eq!(dot.points, [(3.0, 4.0), (3.0, 4.0)]);
    }

    #[test]
    fn runs_cover_every_segment_once_by_width() {
        let line: Vec<(f64, f64)> = (0..30)
            .map(|i| (f64::from(i) * f64::from(i % 5 + 1), 1.0))
            .collect();
        let runs = runs(std::slice::from_ref(&line));
        assert_eq!(runs.len(), STEPS);
        let segments: usize = runs.iter().flatten().map(|run| run.len() - 1).sum();
        assert_eq!(segments, trace(&line).points.len() - 1);
        for step in 0..STEPS {
            assert_eq!(step_of(step_width(step)), step);
        }
    }
}
