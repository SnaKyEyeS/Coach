use proptest::prelude::*;

use super::*;

fn place(along_m: f64, aside_m: f64) -> Place {
    Place { along_m, aside_m }
}

const ORIGIN: Place = Place {
    along_m: 0.0,
    aside_m: 0.0,
};

/// What a rider saves behind another, by wheel gap and offset.
fn behind(gap: f64, aside: f64) -> f64 {
    shelter(ORIGIN, &[place(gap + BICYCLE_LENGTH, aside)])
}

/// What every one of these riders saves.
fn shelters(riders: &[Place]) -> Vec<f64> {
    riders.iter().map(|&me| shelter(me, riders)).collect()
}

fn assert_near(found: f64, used: f64, tolerance: f64, what: &str) {
    println!("{what}: {found:.3}, used {used}");
    assert!((found - used).abs() <= tolerance, "{what}: {found}");
}

#[test]
fn alone_is_exactly_alone() {
    let me = place(1234.5, 0.3);
    let far = [
        place(1234.5 + 22.0, 0.3),
        place(1200.0, 0.3),
        place(1237.0, 4.0),
    ];
    assert_eq!(shelter(me, &[]), 0.0);
    assert_eq!(shelter(me, &[me]), 0.0);
    assert_eq!(shelter(me, &far), 0.0);
}

#[test]
fn a_pair_by_gap_is_as_in_the_table() {
    for (gap, used) in [
        (0.0, 0.35),
        (0.5, 0.35),
        (1.0, 0.30),
        (2.0, 0.25),
        (3.0, 0.20),
        (5.0, 0.15),
        (10.0, 0.07),
        (20.0, 0.0),
        (50.0, 0.0),
    ] {
        assert_near(behind(gap, 0.0), used, 1e-9, &format!("behind by {gap} m"));
    }
    for (gap, used) in [(0.0, 0.02), (0.5, 0.02), (2.0, 0.0)] {
        let saved = shelter(ORIGIN, &[place(-gap - BICYCLE_LENGTH, 0.0)]);
        assert_near(saved, used, 1e-9, &format!("in front by {gap} m"));
    }
}

/// Three other projects save a rider 17.8 %, 23.3 % and 27 % of the drag 3 m behind one rider
/// (issue 39; from their published formulas, not from running them). The measurements behind such
/// figures disagree widely, and whether each counts the 3 m from wheel to wheel, as here, has not
/// been checked: so this pins the figure here and that it lies among theirs, and no more.
#[test]
fn three_metres_behind_a_wheel_is_within_what_others_save() {
    let ours = behind(3.0, 0.0);
    assert_near(ours, 0.20, 1e-9, "3 m behind one rider");
    assert!(
        (0.178..=0.27).contains(&ours),
        "outside the three others: {ours}"
    );
}

#[test]
fn a_pair_by_offset_is_as_in_the_table() {
    for (offset, kept, level) in [
        (0.0, 1.0, 0.0),
        (0.1, 0.88, -0.014),
        (0.2, 0.63, -0.028),
        (0.3, 0.38, -0.042),
        (0.5, 0.18, -0.07),
        (0.75, 0.09, -0.04),
        (1.0, 0.0, -0.01),
        (1.5, 0.0, 0.0),
    ] {
        for aside in [offset, -offset] {
            let share = behind(1.0, aside) / 0.30;
            assert_near(share, kept, 1e-9, &format!("saving kept at {aside} m"));
            let saved = shelter(ORIGIN, &[place(0.0, aside)]);
            assert_near(saved, level, 1e-9, &format!("level at {aside} m"));
        }
    }
}

/// With several beside him the one who costs most counts, and no sum of them.
#[test]
fn level_with_two_it_costs_what_the_nearer_one_does() {
    let (near, far) = (place(0.0, 0.5), place(0.0, -0.75));
    assert_near(shelter(ORIGIN, &[near, far]), -0.07, 1e-9, "level with two");
    assert_eq!(shelter(ORIGIN, &[near, far]), shelter(ORIGIN, &[near]));
}

#[test]
fn a_line_is_as_in_the_table_within_two_hundredths() {
    let line: Vec<_> = (0..9)
        .map(|rank| place(f64::from(rank) * -(BICYCLE_LENGTH + 1.0), 0.0))
        .collect();
    let used = [0.02, 0.32, 0.42, 0.46, 0.48, 0.48, 0.48, 0.48, 0.48];
    for (rank, (found, used)) in shelters(&line).into_iter().zip(used).enumerate() {
        assert_near(found, used, 0.02, &format!("place {}", rank + 1));
    }
}

/// Five rows of four, 0.5 m from wheel to wheel and 0.8 m from side to side, every other
/// row half of that aside.
#[test]
fn a_bunch_is_roughly_as_in_the_table() {
    let mut bunch = Vec::new();
    let mut parts = Vec::new();
    for row in 0..5 {
        for file in 0..4 {
            bunch.push(place(
                f64::from(row) * -(BICYCLE_LENGTH + 0.5),
                f64::from(file) * 0.8 + f64::from(row % 2) * 0.4,
            ));
            let outermost = if row % 2 == 0 { 0 } else { 3 };
            parts.push(match row {
                0 => "front",
                1 => "second row",
                _ if file == outermost => "edge",
                4 => "rear interior",
                _ => "interior",
            });
        }
    }
    let shelters = shelters(&bunch);
    for (part, used) in [
        ("front", 0.10),
        // Not in the table: Blocken et al. 2018.
        ("second row", 0.38),
        ("edge", 0.30),
        ("interior", 0.65),
        ("rear interior", 0.70),
    ] {
        let of_it: Vec<f64> = shelters
            .iter()
            .zip(&parts)
            .filter(|(_, of)| **of == part)
            .map(|(saved, _)| *saved)
            .collect();
        println!("{part}: {of_it:.2?}");
        let mean = of_it.iter().sum::<f64>() / of_it.len() as f64;
        assert_near(mean, used, 0.06, part);
    }
}

/// Riders at tenths of a metre: where the corners of the curves are, and level with one
/// another.
fn on_the_corners() -> impl Strategy<Value = Vec<Place>> {
    let one = (-60_i32..60, -30_i32..30)
        .prop_map(|(along, aside)| place(f64::from(along) / 10.0, f64::from(aside) / 10.0));
    proptest::collection::vec(one, 1..21)
}

fn anywhere() -> impl Strategy<Value = Vec<Place>> {
    let one = (-30.0_f64..30.0, -4.0_f64..4.0).prop_map(|(along, aside)| place(along, aside));
    proptest::collection::vec(one, 1..21)
}

fn riders() -> impl Strategy<Value = Vec<Place>> {
    prop_oneof![on_the_corners(), anywhere()]
}

fn is_shelter(saved: f64) -> bool {
    // Rounding.
    (LEAST_SHELTER - 1e-12..=MOST_FOUND + 1e-12).contains(&saved)
}

/// Behind a car, by the gap to its rear and the offset.
#[test]
fn a_car_shelters_as_in_the_table() {
    let behind_it =
        |gap: f64, aside: f64| shelter_among(ORIGIN, core::iter::empty(), Some(place(gap, aside)));
    for (gap, used) in [
        (0.0, 0.70),
        (0.5, 0.70),
        (3.0, 0.52),
        (6.0, 0.40),
        (10.0, 0.28),
        (20.0, 0.17),
        (50.0, 0.07),
        (75.0, 0.035),
        (100.0, 0.0),
        (400.0, 0.0),
    ] {
        assert_near(
            behind_it(gap, 0.0),
            used,
            1e-9,
            &format!("behind it by {gap} m"),
        );
        assert_near(behind_it(gap, 0.5), used, 1e-9, "in a line of the bunch");
        assert_near(behind_it(gap, 1.25), 0.5 * used, 1e-9, "at its corner");
        assert_eq!(behind_it(gap, 2.0), 0.0);
    }
    // Nobody is ahead of it.
    assert_eq!(behind_it(-1.0, 0.0), 0.0);
}

/// It is one more of those ahead: the best of them counts whole, the next a half, and so on, up to what
/// the wheels save at most, or to what the best saves by itself.
#[test]
fn a_car_is_put_among_the_wheels() {
    let with_a_wheel = |rear_m: f64| {
        let wheel = [place(0.8 + BICYCLE_LENGTH, 0.0)];
        shelter_among(ORIGIN, wheel.into_iter(), Some(place(rear_m, 0.0)))
    };
    // 0.32 for the wheel.
    assert_near(
        with_a_wheel(50.0),
        0.32 + 0.07 / 2.0,
        1e-9,
        "the car far ahead",
    );
    assert_near(
        with_a_wheel(10.0),
        0.32 + 0.28 / 2.0,
        1e-9,
        "the car ahead of him",
    );
    assert_near(with_a_wheel(8.0), 0.50, 1e-9, "no more than all the wheels");
    assert_near(with_a_wheel(3.0), 0.52, 1e-9, "no less than the car alone");
}

proptest! {
    #[test]
    fn within_bounds_and_the_same_in_any_order(
        (riders, shuffled) in riders()
            .prop_flat_map(|riders| (Just(riders.clone()), Just(riders).prop_shuffle())),
    ) {
        let saved = shelter(ORIGIN, &riders);
        prop_assert!(is_shelter(saved), "{}", saved);
        prop_assert_eq!(saved.to_bits(), shelter(ORIGIN, &shuffled).to_bits());
    }

    #[test]
    fn for_many_riders_it_is_the_same_to_the_last_bit(riders in riders()) {
        let mut in_order = riders.clone();
        put_in_order(&mut in_order);
        for me in &riders {
            let one_by_one = shelter(*me, &riders);
            let among = shelter_among(*me, in_order.iter().copied(), None);
            prop_assert_eq!(one_by_one.to_bits(), among.to_bits());
        }
    }

    /// With a car, too, it is a shelter, and moving it by a thousandth of a millimetre changes nothing.
    #[test]
    fn with_a_car_nothing_jumps(
        riders in riders(),
        rear_m in 0.0_f64..120.0,
        aside_m in -2.5_f64..2.5,
        moved in 0.0_f64..1e-6,
    ) {
        let mut riders = riders;
        put_in_order(&mut riders);
        let with = |rear_m: f64| {
            shelter_among(ORIGIN, riders.iter().copied(), Some(place(rear_m, aside_m)))
        };
        let saved = with(rear_m);
        let most = 1.0 - (1.0 - 0.70 - 0.14) * 0.5;
        prop_assert!((LEAST_SHELTER - 1e-12..=most + 1e-12).contains(&saved), "{}", saved);
        prop_assert!((with(rear_m + moved) - saved).abs() < 1e-6);
        // It is never worse to have it there, but for what it is not: a rider who shuts one in.
        prop_assert!(saved >= shelter(ORIGIN, &riders) - 1e-12);
    }

    #[test]
    fn whatever_the_places_it_is_a_shelter(
        me in (any::<f64>(), any::<f64>()),
        riders in proptest::collection::vec(
            (proptest::num::f64::ANY, proptest::num::f64::ANY), 0..21
        ),
    ) {
        let riders: Vec<_> = riders.into_iter().map(|(a, b)| place(a, b)).collect();
        let saved = shelter(place(me.0, me.1), &riders);
        prop_assert!(is_shelter(saved), "{}", saved);
    }

    /// Moving anybody by a thousandth of a millimetre never changes it visibly.
    #[test]
    fn nothing_jumps(
        riders in riders(),
        moved in any::<proptest::sample::Index>(),
        (along, aside) in (-1e-6_f64..1e-6, -1e-6_f64..1e-6),
    ) {
        let before = shelter(ORIGIN, &riders);
        prop_assert!((shelter(place(along, aside), &riders) - before).abs() < 1e-4);
        let mut after = riders;
        let index = moved.index(after.len());
        after[index].along_m += along;
        after[index].aside_m += aside;
        prop_assert!((shelter(ORIGIN, &after) - before).abs() < 1e-5);
    }
}
