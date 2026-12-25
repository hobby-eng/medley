use super::*;

/// A slice `along` the way, of this number and kin, told from the others by its number.
fn lying(along: f64, number: u16, kin: [i64; 4]) -> Lying {
    Lying {
        along,
        slice: Slice {
            path: Arc::new(PathBuf::from(format!("{number:04}.dcm"))),
            placed: Placed {
                frame: 0,
                size: (2, 2),
                spacing: None,
                towards: None,
                at: None,
                location: Some(along),
                apart: Some(5.0),
                kin,
                number: f64::from(number),
            },
        },
    }
}

/// The numbers of the slices shown when that of number `chosen` is, and what is said.
fn shown(all: &[Lying], chosen: u16) -> (Vec<f64>, Vec<String>) {
    let chosen = all
        .iter()
        .find(|one| one.slice.placed.number == f64::from(chosen))
        .unwrap()
        .slice
        .clone();
    let (slices, notes) = of_the_chosen(all.to_vec(), &chosen, 0.01);
    let numbers = slices.iter().map(|one| one.slice.placed.number).collect();
    (numbers, notes)
}

const SAME: [i64; 4] = [0; 4];

/// Volumes of five slices 5 mm apart: `count` of them, taken one after another or, `turns`,
/// place by place.
fn volumes(count: u16, turns: bool) -> Vec<Lying> {
    (0..count)
        .flat_map(|set| {
            (0..5_u16).map(move |place| {
                let number = if turns {
                    place * count + set
                } else {
                    set * 5 + place
                };
                lying(f64::from(place) * 5.0, number + 1, SAME)
            })
        })
        .collect()
}

fn without(all: &[Lying], numbers: &[u16]) -> Vec<Lying> {
    let gone = |one: &Lying| {
        numbers
            .iter()
            .any(|&n| one.slice.placed.number == f64::from(n))
    };
    all.iter().filter(|one| !gone(one)).cloned().collect()
}

#[test]
fn a_missing_file_does_not_bring_in_another_volume() {
    let all = volumes(3, false);
    assert_eq!(shown(&all, 7).0, [6.0, 7.0, 8.0, 9.0, 10.0]);
    assert!(shown(&all, 7).1[0].contains("holds 3 volumes"));
    assert!(shown(&all, 7).1[0].contains("number 2,"));
    for gone in 1..=15 {
        let left = without(&all, &[gone]);
        for chosen in (1..=15_u16).filter(|&n| n != gone) {
            let set = (chosen - 1) / 5;
            let (numbers, notes) = shown(&left, chosen);
            let wanted: Vec<f64> = (1..=5)
                .map(|n| set * 5 + n)
                .filter(|&n| n != gone)
                .map(f64::from)
                .collect();
            assert_eq!(numbers, wanted, "without {gone}, {chosen} chosen");
            assert_eq!(notes.len(), 1, "{notes:?}");
        }
    }
    let turns = volumes(3, true);
    for gone in 1..=15 {
        let left = without(&turns, &[gone]);
        for chosen in (1..=15_u16).filter(|&n| n != gone) {
            let set = (chosen - 1) % 3;
            let wanted: Vec<f64> = (0..5)
                .map(|n| n * 3 + set + 1)
                .filter(|&n| n != gone)
                .map(f64::from)
                .collect();
            assert_eq!(shown(&left, chosen).0, wanted, "without {gone}, {chosen}");
        }
    }
}

#[test]
fn a_volume_taken_a_little_further_on_is_another() {
    for shift in [2.5, 0.4, -2.5, 6.0] {
        let mut all = volumes(1, false);
        all.extend((0..5_u16).map(|n| {
            let along = f64::from(n) * 5.0 + shift;
            lying(along, n + 6, [2000, 0, 0, 0])
        }));
        assert_eq!(shown(&all, 2).0, [1.0, 2.0, 3.0, 4.0, 5.0], "{shift}");
        assert_eq!(shown(&all, 8).0, [6.0, 7.0, 8.0, 9.0, 10.0], "{shift}");
        assert_eq!(shown(&all, 8).1.len(), 1);
    }
}

#[test]
fn acquisitions_that_go_on_or_fill_the_gaps_are_one_volume() {
    // Each slice an acquisition of its own, all taken twice.
    let alone: Vec<Lying> = (0..10_u16)
        .map(|n| {
            lying(
                f64::from(n % 5) * 5.0,
                n + 1,
                [i64::from(n) * 1000, 0, 0, 0],
            )
        })
        .collect();
    assert_eq!(shown(&alone, 5).0, [1.0, 2.0, 3.0, 4.0, 5.0]);
    assert_eq!(shown(&without(&alone, &[1]), 5).0, [2.0, 3.0, 4.0, 5.0]);
    // Two stretches, one after the other.
    let chunks: Vec<Lying> = (0..6_u16)
        .map(|n| lying(f64::from(n) * 5.0, n + 1, [i64::from(n / 3), 0, 0, 0]))
        .collect();
    assert_eq!(
        shown(&chunks, 1),
        ((1..=6).map(f64::from).collect(), vec![])
    );
    // Every second slice first, then those between them: two volumes half a step apart
    // look the same.
    let packed: Vec<Lying> = (0..6_u16)
        .map(|n| lying(f64::from(n) * 5.0, n + 1, [i64::from(n % 2), 0, 0, 0]))
        .collect();
    let (found, notes) = shown(&packed, 1);
    assert_eq!(found, (1..=6).map(f64::from).collect::<Vec<_>>());
    assert!(notes.len() == 1 && notes[0].contains("of 2 acquisitions"));
}

/// Slices at these places in this order, numbered from 1, all of one kind.
fn at(places: &[f64]) -> Vec<Lying> {
    (1..)
        .zip(places)
        .map(|(number, &along)| lying(along, number, SAME))
        .collect()
}

fn numbers(shown: &[u16]) -> Vec<f64> {
    shown.iter().copied().map(f64::from).collect()
}

/// The same slices, their file saying that they lie, or are, so far from one to the next.
fn thick(mut all: Vec<Lying>, apart: f64) -> Vec<Lying> {
    for one in &mut all {
        one.slice.placed.apart = Some(apart);
    }
    all
}

#[test]
fn directions_of_a_diffusion_are_never_mixed() {
    // One without weighting, three of 500 and three of 1000, place by place.
    let weights = [0, 500, 500, 500, 1000, 1000, 1000];
    for turns in [true, false] {
        let all: Vec<Lying> = (0..7_u16)
            .flat_map(|direction| {
                (0..5_u16).map(move |place| {
                    let number = if turns {
                        place * 7 + direction
                    } else {
                        direction * 5 + place
                    };
                    let weight = weights[usize::from(direction)] * 1000;
                    lying(f64::from(place) * 5.0, number + 1, [0, 0, 0, weight])
                })
            })
            .collect();
        for gone in 0..=35 {
            let left = without(&all, &[gone]);
            for chosen in (1..=35_u16).filter(|&n| n != gone) {
                let of = |number: u16| {
                    if turns {
                        (number - 1) % 7
                    } else {
                        (number - 1) / 5
                    }
                };
                let wanted: Vec<u16> = (1..=35)
                    .filter(|&n| n != gone && of(n) == of(chosen))
                    .collect();
                let (found, notes) = shown(&left, chosen);
                assert_eq!(found, numbers(&wanted), "{turns}, without {gone}, {chosen}");
                assert_eq!(notes.len(), 1, "{notes:?}");
            }
        }
    }
}

#[test]
fn a_second_pass_a_little_further_on_is_seen_without_its_own_acquisition() {
    for shift in [2.5, 0.4, 0.02, -0.4] {
        let up = (0..5).map(|n| f64::from(n) * 5.0);
        let places: Vec<f64> = up.clone().chain(up.map(|place| place + shift)).collect();
        let all = at(&places);
        assert_eq!(shown(&all, 2).0, numbers(&[1, 2, 3, 4, 5]), "{shift}");
        assert_eq!(shown(&all, 8).0, numbers(&[6, 7, 8, 9, 10]), "{shift}");
        // Up, and then down.
        let up = (0..5).map(|n| f64::from(n) * 5.0);
        let down = up.clone().rev().map(|place| place + shift);
        let all = at(&up.chain(down).collect::<Vec<_>>());
        assert_eq!(shown(&all, 2).0, numbers(&[1, 2, 3, 4, 5]), "{shift}");
        assert_eq!(shown(&all, 8).0, numbers(&[10, 9, 8, 7, 6]), "{shift}");
    }
    // The same in three packages each.
    let packed = [0, 3, 6, 9, 1, 4, 7, 2, 5, 8].map(|n| f64::from(n) * 5.0);
    for shift in [0.4, 1.5, -0.4] {
        let further = packed.map(|place| place + shift);
        let all = at(&[packed, further].concat());
        for gone in [0, 4, 17] {
            let left = without(&all, &[gone]);
            let (found, notes) = shown(&left, 2);
            assert!(
                found.iter().all(|&n| n < 11.0),
                "{shift}, {gone}: {found:?}"
            );
            assert_eq!((found.len(), notes.len()), (10 - usize::from(gone == 4), 1));
        }
    }
    // Thin slices far apart, taken twice.
    let all = thick(at(&[0.0, 10.0, 20.0, 1.0, 11.0, 21.0]), 1.0);
    assert_eq!(shown(&all, 2).0, numbers(&[1, 2, 3]));
    assert_eq!(shown(&all, 6).0, numbers(&[4, 5, 6]));
}

#[test]
fn up_and_down_keep_apart_without_any_one_file() {
    let up = (0..5).map(|n| f64::from(n) * 5.0);
    let all = at(&up.clone().chain(up.rev()).collect::<Vec<_>>());
    for gone in 0..=10 {
        let left = without(&all, &[gone]);
        for chosen in (1..=10_u16).filter(|&n| n != gone) {
            let mut wanted: Vec<u16> = (1..=10)
                .filter(|&n| n != gone && (n <= 5) == (chosen <= 5))
                .collect();
            if chosen > 5 {
                wanted.reverse();
            }
            assert_eq!(shown(&left, chosen).0, numbers(&wanted), "{gone}, {chosen}");
        }
    }
}

#[test]
fn a_slice_retaken_on_the_way_does_not_end_the_volume() {
    for each_its_own in [false, true] {
        let mut all = at(&[0.0, 5.0, 10.0, 10.0, 15.0, 20.0]);
        if each_its_own {
            for (n, one) in (0..).zip(&mut all) {
                one.slice.placed.kin[0] = n * 1000;
            }
        }
        let (found, notes) = shown(&all, 1);
        assert_eq!(found, numbers(&[1, 2, 3, 5, 6]));
        assert_eq!(notes.len(), 1, "{notes:?}");
        assert_eq!(shown(&all, 4).0, numbers(&[1, 2, 4, 5, 6]));
    }
    // Two stretches that share a slice.
    let all = at(&[0.0, 5.0, 10.0, 15.0, 20.0, 20.0, 25.0, 30.0, 35.0, 40.0]);
    assert_eq!(shown(&all, 1).0, numbers(&[1, 2, 3, 4, 5, 7, 8, 9, 10]));
}

#[test]
fn phases_of_a_beating_heart_keep_apart_without_any_one_file() {
    // Six places of five phases, each slice an acquisition of its own.
    for turns in [true, false] {
        let all: Vec<Lying> = (0..30_u16)
            .map(|n| {
                let place = if turns { n / 5 } else { n % 6 };
                let kin = [i64::from(place) * 1000, 0, 0, 0];
                lying(f64::from(place) * 5.0, n + 1, kin)
            })
            .collect();
        let phase = |n: u16| if turns { (n - 1) % 5 } else { (n - 1) / 6 };
        for gone in 0..=30 {
            let left = without(&all, &[gone]);
            for chosen in (1..=30_u16).filter(|&n| n != gone) {
                let wanted: Vec<u16> = (1..=30)
                    .filter(|&n| n != gone && phase(n) == phase(chosen))
                    .collect();
                assert_eq!(shown(&left, chosen).0, numbers(&wanted), "{gone}, {chosen}");
            }
        }
    }
}

#[test]
fn passes_that_fill_each_others_gaps_are_one_volume() {
    // In packages of every second and every fourth slice, and from the middle outwards.
    for order in [
        vec![0, 2, 4, 6, 8, 1, 3, 5, 7, 9],
        vec![0, 4, 8, 2, 6, 10, 1, 5, 9, 3, 7, 11],
        vec![4, 5, 3, 6, 2, 7, 1, 8, 0, 9],
    ] {
        let places: Vec<f64> = order.iter().map(|&n| f64::from(n) * 5.0).collect();
        for apart in [5.0, 3.0] {
            let all = thick(at(&places), apart);
            let (found, notes) = shown(&all, 1);
            assert_eq!(found.len(), order.len(), "{order:?}");
            let said = notes.iter().any(|note| note.contains("among one another"));
            assert!(notes.len() == usize::from(said), "{notes:?}");
        }
        // And all of it twice.
        let twice: Vec<f64> = places.iter().chain(&places).copied().collect();
        let half = order.len();
        let (found, _) = shown(&at(&twice), 1);
        assert_eq!(found.len(), half, "{order:?}");
        #[expect(clippy::cast_precision_loss, reason = "a few slices")]
        let half = half as f64;
        assert!(found.iter().all(|&n| n <= half), "{order:?}: {found:?}");
    }
}

#[test]
fn a_time_that_counts_up_from_place_to_place_parts_nothing() {
    let all: Vec<Lying> = (0..5_u16)
        .map(|n| lying(f64::from(n) * 5.0, n + 1, [0, i64::from(n) * 1000, 0, 0]))
        .collect();
    assert_eq!(shown(&all, 2), (numbers(&[1, 2, 3, 4, 5]), vec![]));
}

#[test]
fn no_place_shows_twice_whatever_the_files_say() {
    let mut seed = 7_u32;
    let mut next = |below: u32| {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed % below
    };
    for round in 0..400 {
        let count = 2 + next(24);
        let all: Vec<Lying> = (0..u16::try_from(count).unwrap())
            .map(|n| {
                let kin = [0; 4].map(|_: i64| i64::from(next(2)) * i64::from(next(2)));
                lying(f64::from(next(8)) * 2.5, n + 1, kin)
            })
            .collect();
        for one in &all {
            let (slices, _) = of_the_chosen(all.clone(), &one.slice, 0.01);
            assert!(slices.iter().any(|shown| shown.slice.is(&one.slice)));
            let twice = slices.windows(2).any(|p| p[1].along - p[0].along < 0.01);
            assert!(!twice, "{round}");
        }
    }
}

/// The slices `all` with the acquisition of each given by its number.
fn acquired(mut all: Vec<Lying>, of: impl Fn(f64) -> i64) -> Vec<Lying> {
    for one in &mut all {
        one.slice.placed.kin[0] = of(one.slice.placed.number) * 1000;
    }
    all
}

#[test]
fn a_retaken_slice_mixes_no_two_volumes() {
    // Two packages, taken twice; the first slice of the second package twice at first.
    let package = |from: u16| (0..6).map(move |n| f64::from(from + 2 * n) * 5.0);
    let places: Vec<f64> = package(0)
        .chain([5.0])
        .chain(package(1))
        .chain(package(0))
        .chain(package(1))
        .collect();
    for second in [1, 2] {
        let all = acquired(at(&places), |n| if n > 13.0 { second } else { 1 });
        for chosen in (1..=25_u16).filter(|n| !(7..=8).contains(n)) {
            let (found, _) = shown(&all, chosen);
            assert_eq!(found.len(), 12, "{chosen}: {found:?}");
            assert!(
                found.iter().all(|&n| (n > 13.0) == (chosen > 13)),
                "{found:?}"
            );
        }
    }
    // A slice taken again after its volume, before the next one.
    for again in 0..12_u16 {
        let volume = || (0..12_u16).map(|n| f64::from(n) * 5.0);
        let places: Vec<f64> = volume()
            .chain([f64::from(again) * 5.0])
            .chain(volume())
            .collect();
        for second in [1, 2] {
            let all = acquired(at(&places), |n| if n > 13.0 { second } else { 1 });
            let first: Vec<u16> = (1..=12).collect();
            assert_eq!(shown(&all, 1).0, numbers(&first), "{again}");
            let next: Vec<u16> = (14..=25).collect();
            for chosen in 14..=25 {
                assert_eq!(shown(&all, chosen).0, numbers(&next), "{again}, {chosen}");
            }
        }
    }
}

#[test]
fn a_retaken_slice_does_not_stand_unsaid_for_a_missing_one() {
    // Two packages of six, twice: the last slice of the first volume is there twice and
    // that of the second is missing.
    let package = |from: u16| (0..6).map(move |n| f64::from(from + 2 * n) * 5.0);
    let volume = || package(0).chain(package(1));
    let places: Vec<f64> = volume().chain([55.0]).chain(volume()).collect();
    let all = without(&at(&places), &[25]);
    for chosen in 1..=24 {
        let (found, notes) = shown(&all, chosen);
        let mixed = found.iter().any(|&n| (n > 13.0) != (chosen > 13));
        assert!(!mixed || notes.len() == 2, "{chosen}: {found:?} {notes:?}");
    }
}

#[test]
fn slices_of_several_acquisitions_never_go_together_without_a_word() {
    let said = |all: &[Lying]| {
        let (found, notes) = shown(all, 1);
        let told = notes.iter().any(|note| note.contains("of 2 acquisitions"));
        assert!(
            told || found.iter().all(|&n| n < 9.0),
            "{found:?}, {notes:?}"
        );
    };
    let half = |n: f64| if n > 8.0 { 2 } else { 1 };
    // A second volume half a step further on, whose slices look like a second package.
    for (shift, apart) in [(2.5, 2.5), (2.5, 3.0), (2.45, 2.5), (2.4, 2.5)] {
        let up = (0..8).map(|n| f64::from(n) * 5.0);
        let places: Vec<f64> = up.clone().chain(up.map(|place| place + shift)).collect();
        said(&acquired(thick(at(&places), apart), half));
    }
    // The end of the first and the beginning of the second are missing.
    let twice: Vec<f64> = (0..20).map(|n| f64::from(n % 10) * 5.0).collect();
    let all = acquired(at(&twice), |n| if n > 10.0 { 2 } else { 1 });
    let gone: Vec<u16> = (6..=15).collect();
    let (found, notes) = shown(&without(&all, &gone), 1);
    assert!(found.len() == 5 || notes.len() == 1, "{found:?}, {notes:?}");
}

#[test]
fn short_volumes_of_many_packages_keep_apart() {
    for order in [
        vec![0, 3, 1, 4, 2],
        vec![0, 4, 1, 5, 2, 6, 3],
        vec![0, 5, 1, 6, 2, 7, 3, 8, 4, 9],
        vec![3, 4, 2, 5, 1, 6, 0],
    ] {
        let places: Vec<f64> = order.iter().map(|&n| f64::from(n) * 5.0).collect();
        let long = u16::try_from(order.len()).unwrap();
        let twice: Vec<f64> = places.iter().chain(&places).copied().collect();
        let all = at(&twice);
        for gone in 0..=2 * long {
            let left = without(&all, &[gone]);
            for chosen in (1..=2 * long).filter(|&n| n != gone) {
                let (found, notes) = shown(&left, chosen);
                let own = |n: f64| (n > f64::from(long)) == (chosen > long);
                let sure = !notes.iter().any(|note| note.contains("may be mixed"));
                assert!(
                    !sure || found.iter().all(|&n| own(n)),
                    "{order:?}, {gone}, {chosen}: {found:?} {notes:?}"
                );
                let whole = usize::from(long - u16::from(gone > 0 && own(f64::from(gone))));
                assert!(!sure || found.len() == whole, "{order:?}, {gone}, {chosen}");
                assert!(gone > 0 || sure, "{order:?}");
            }
        }
    }
}

#[test]
fn the_shortest_volumes_keep_apart_in_any_order_of_their_places() {
    fn orders(places: &[u16]) -> Vec<Vec<u16>> {
        if places.len() < 2 {
            return vec![places.to_vec()];
        }
        (0..places.len())
            .flat_map(|n| {
                let mut others = places.to_vec();
                let first = others.remove(n);
                orders(&others).into_iter().map(move |mut order| {
                    order.insert(0, first);
                    order
                })
            })
            .collect()
    }
    for long in 2..=5_u16 {
        for order in orders(&(0..long).collect::<Vec<_>>()) {
            for times in 2..=3 {
                let places: Vec<f64> = (0..times * long)
                    .map(|n| f64::from(order[usize::from(n % long)]) * 5.0)
                    .collect();
                let all = at(&places);
                for chosen in 1..=times * long {
                    let (mut found, notes) = shown(&all, chosen);
                    found.sort_by(f64::total_cmp);
                    let first = (chosen - 1) / long * long;
                    let wanted: Vec<u16> = (first + 1..=first + long).collect();
                    assert_eq!(found, numbers(&wanted), "{order:?} {times}, {chosen}");
                    assert_eq!(notes.len(), 1, "{order:?}: {notes:?}");
                }
            }
        }
    }
}

#[test]
fn numbers_that_do_not_fit_one_volume_are_said() {
    let doubt = |all: &[Lying]| {
        let (found, notes) = shown(all, 1);
        assert!(
            notes.iter().any(|note| note.contains("may be mixed")),
            "{found:?}, {notes:?}"
        );
    };
    // The end of the first of two volumes and the beginning of the second are missing.
    let twice: Vec<f64> = (0..20).map(|n| f64::from(n % 10) * 5.0).collect();
    doubt(&without(&at(&twice), &(6..=15).collect::<Vec<_>>()));
    // The numbers of the second, half a step further on, begin anew.
    let mut all = at(&(0..11).map(|n| f64::from(n) * 5.0).collect::<Vec<_>>());
    let mut second = all.clone();
    for (n, one) in second.iter_mut().enumerate() {
        one.along += 2.5;
        one.slice.path = Arc::new(PathBuf::from(format!("second {n:02}.dcm")));
    }
    all.append(&mut second);
    doubt(&thick(all, 2.5));
}

#[test]
fn several_volumes_each_a_little_further_on_taken_in_turns_keep_apart() {
    let places: Vec<f64> = (0..24)
        .map(|n| f64::from(n / 3) * 5.0 + f64::from(n % 3))
        .collect();
    let all = at(&places);
    for chosen in 1..=24_u16 {
        let wanted: Vec<u16> = (1..=24).filter(|n| n % 3 == chosen % 3).collect();
        assert_eq!(shown(&all, chosen).0, numbers(&wanted), "{chosen}");
    }
}

#[test]
fn an_echo_time_written_a_hair_off_is_the_same() {
    let all: Vec<Lying> = (0..20_u16)
        .map(|n| {
            lying(
                f64::from(n) * 5.0,
                n + 1,
                [0, 0, 80_000 + i64::from(n % 2), 0],
            )
        })
        .collect();
    let every: Vec<u16> = (1..=20).collect();
    assert_eq!(shown(&all, 2), (numbers(&every), vec![]));
}

#[test]
fn echoes_are_never_mixed() {
    let mut all = volumes(1, false);
    all.extend((0..4_u16).map(|n| lying(f64::from(n) * 5.0, n + 6, [0, 0, 2000, 0])));
    assert_eq!(
        shown(&all, 7).0,
        [6.0, 7.0, 8.0, 9.0],
        "its last is missing"
    );
    assert_eq!(shown(&all, 5).0, [1.0, 2.0, 3.0, 4.0, 5.0]);
}

#[test]
fn a_slice_taken_again_is_seen_among_the_others() {
    let mut all = volumes(1, false);
    all.push(lying(10.0, 9, SAME));
    assert_eq!(shown(&all, 2).0, [1.0, 2.0, 3.0, 4.0, 5.0]);
    let (numbers, notes) = shown(&all, 9);
    assert_eq!(numbers, [1.0, 2.0, 9.0, 4.0, 5.0]);
    assert!(notes[0].contains("taken by itself"), "{notes:?}");
}

#[test]
fn what_cannot_be_told_apart_is_said() {
    // The numbers say nothing, nor do the names.
    let places = [0, 1, 2, 2, 0, 1, 1, 0, 2, 0, 2, 1];
    let all: Vec<Lying> = (0..12_u16)
        .zip(places)
        .map(|(n, place)| lying(f64::from(place) * 5.0, n + 1, SAME))
        .collect();
    let (numbers, notes) = shown(&all, 1);
    assert_eq!(numbers.len(), 3);
    assert!(!notes.is_empty(), "{notes:?}");
}
