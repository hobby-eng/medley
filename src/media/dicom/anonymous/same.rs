//! Whether a copy reads as the file it was made of does: its scale, the place of each of its
//! frames, what its values mean, how fast it plays. What was kept of a file is chosen element by
//! element, and one written in a way nobody thought of would go without a word and take a
//! measure with it.
use super::super::gauge::{self, FRAME_GROUPS, FRAME_WINDOW, SHARED_GROUPS, TRANSFORMATION};
use super::super::{
    BITS_ALLOCATED, BITS_STORED, Elements, HIGH_BIT, Header, PIXEL_SIGN, SAMPLES, pace, place,
};
use super::PHOTOMETRIC;
use crate::medical::scale::Source;

/// Numbers read from a file, or that there are none.
type Numbers = Vec<Option<f64>>;

/// What the copy does not say as the file does, if anything.
pub(super) fn differs(
    (file, header): (&[u8], &Header<'_>),
    (copy, copied): (&[u8], &Header<'_>),
) -> Option<&'static str> {
    let bits = |header: &Header<'_>| {
        [BITS_ALLOCATED, BITS_STORED, HIGH_BIT, PIXEL_SIGN, SAMPLES].map(|t| header.number_u16(t))
    };
    if bits(header) != bits(copied) || colours(header) != colours(copied) {
        return Some("how its values are kept");
    }
    if !alike(&scale(file), &scale(copy)) {
        return Some("its scale");
    }
    let (frames, places) = placed(file);
    let (copied_frames, copied_places) = placed(copy);
    if !alike(&frames, &copied_frames)
        || places.len() != copied_places.len()
        // Thousandths, which a number written shorter may round the other way.
        || places.iter().zip(&copied_places).any(|(a, b)| a.abs_diff(*b) > 1)
    {
        return Some("where its frames lie");
    }
    let (numbers, units) = meaning(header);
    let (copied_numbers, copied_units) = meaning(copied);
    if units != copied_units || !alike(&numbers, &copied_numbers) {
        return Some("what its values mean");
    }
    let shows = |bytes| [pace(bytes).map(|pace| pace.as_secs_f64())];
    (!alike(&shows(file), &shows(copy))).then_some("how fast it plays")
}

/// Whether these are the same numbers, as near as 16 letters tell them.
fn alike(some: &[Option<f64>], others: &[Option<f64>]) -> bool {
    some.len() == others.len()
        && some.iter().zip(others).all(|pair| match pair {
            (Some(a), Some(b)) => (a - b).abs() <= 1e-7 * a.abs().max(b.abs()) + 1e-12,
            (a, b) => a == b,
        })
}

/// The colours of a palette, as they stand.
fn colours<'a>(header: &Header<'a>) -> Vec<Option<&'a [u8]>> {
    if header.text(PHOTOMETRIC).as_deref() != Some("PALETTE COLOR") {
        return Vec::new();
    }
    // The last three are written another way, which no copy keeps.
    [
        0x1101, 0x1102, 0x1103, 0x1201, 0x1202, 0x1203, 0x1221, 0x1222, 0x1223,
    ]
    .map(|number| header.values.value((0x0028, number)))
    .to_vec()
}

fn scale(bytes: &[u8]) -> Numbers {
    let scale = gauge::scale(bytes, 0);
    let (kind, more) = match scale.source {
        Source::Magnified(by) => (1.0, by),
        Source::File => (2.0, 0.0),
        Source::Regions => (3.0, 0.0),
        Source::Detector => (4.0, 0.0),
        Source::Film => (5.0, 0.0),
        _ => (0.0, 0.0),
    };
    let mut numbers = vec![
        Some(kind),
        Some(more),
        Some(scale.shape.0),
        Some(scale.shape.1),
    ];
    numbers.extend(scale.pixel.map(|(x, _)| x).into_iter().map(Some));
    numbers.extend(scale.pixel.map(|(_, y)| y).into_iter().map(Some));
    for part in &scale.parts {
        numbers.extend(part.edges.map(Some));
        numbers.extend([Some(part.pixel.0), Some(part.pixel.1)]);
    }
    numbers
}

/// The size and the place of each frame, and what tells it from others at its place.
fn placed(bytes: &[u8]) -> (Numbers, Vec<i64>) {
    let Ok(frames) = place::placed(bytes) else {
        return (Vec::new(), Vec::new());
    };
    let (mut numbers, mut kin) = (Vec::new(), Vec::new());
    for frame in &frames.placed {
        numbers.extend(both(frame.spacing));
        for way in 0..2 {
            numbers.extend(three(frame.towards.map(|towards| towards[way])));
        }
        numbers.extend(three(frame.at));
        numbers.extend([frame.location, frame.apart, Some(frame.number)]);
        kin.extend(frame.kin);
    }
    // Twice each, so that none passes for the next.
    let counts = [frames.said, frames.placed.len()].map(|n| i64::try_from(n).unwrap_or(i64::MAX));
    let yes = [frames.light, frames.whole].map(i64::from);
    kin.extend(counts.into_iter().chain(yes).map(|n| n.saturating_mul(2)));
    (numbers, kin)
}

fn both(pair: Option<(f64, f64)>) -> [Option<f64>; 2] {
    [pair.map(|(x, _)| x), pair.map(|(_, y)| y)]
}

fn three(direction: Option<[f64; 3]>) -> [Option<f64>; 3] {
    direction.map_or([None; 3], |numbers| numbers.map(Some))
}

/// What the file says its values mean and how it has them shown: for all of it, for the frames
/// that share it, and for each of them.
fn meaning(header: &Header<'_>) -> (Numbers, Vec<&'static str>) {
    let (mut numbers, mut units) = (Vec::new(), Vec::new());
    // Looked for once: a file may name any number of elements, and any number of frames.
    let unnamed = header.unnamed();
    let mut say = |values: Option<&Elements<'_>>, window: Option<&Elements<'_>>| {
        let rescale = values.map(Elements::rescale);
        numbers.extend(both(rescale));
        units.push(values.map_or("", |values| unnamed.unit(values)));
        let shown = window.and_then(Elements::window);
        numbers.extend(both(shown.map(|shown| (shown.centre, shown.width))));
        // How it goes from black to white counts only with a window.
        let curve = window.filter(|_| shown.is_some()).map(Elements::curve);
        numbers.push(curve.map(|curve| f64::from(curve as u8)));
    };
    say(Some(&header.values), Some(&header.values));
    for groups in [SHARED_GROUPS, FRAME_GROUPS] {
        header
            .values
            .each_item(groups, 0, crate::media::frames::MOST, &mut |own| {
                say(
                    own.item(TRANSFORMATION, 0).as_ref(),
                    own.item(FRAME_WINDOW, 0).as_ref(),
                );
            });
    }
    (numbers, units)
}
