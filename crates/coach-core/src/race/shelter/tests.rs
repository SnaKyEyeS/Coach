use proptest::prelude::*;

use super::*;

fn place(along_m: f64, aside_m: f64) -> Place {
    Place { along_m, aside_m }
}

const ORIGIN: Place = Place {
    along_m: 0.0,
    aside_m: 0.0,
};

/// What a rider feels behind another, by wheel gap and offset.
fn behind(gap: f64, aside: f64) -> f64 {
    drag_share(ORIGIN, &[place(gap + BICYCLE_LENGTH, aside)])
}

/// What every one of these riders feels.
fn shares(riders: &[Place]) -> Vec<f64> {
    riders.iter().map(|&me| drag_share(me, riders)).collect()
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
    assert_eq!(drag_share(me, &[]), 1.0);
    assert_eq!(drag_share(me, &[me]), 1.0);
    assert_eq!(drag_share(me, &far), 1.0);
}

#[test]
fn a_pair_by_gap_is_as_in_the_table() {
    for (gap, used) in [
        (0.0, 0.65),
        (0.5, 0.65),
        (1.0, 0.70),
        (2.0, 0.75),
        (3.0, 0.80),
        (5.0, 0.85),
        (10.0, 0.93),
        (20.0, 1.0),
        (50.0, 1.0),
    ] {
        assert_near(behind(gap, 0.0), used, 1e-9, &format!("behind by {gap} m"));
    }
    for (gap, used) in [(0.0, 0.98), (0.5, 0.98), (2.0, 1.0)] {
        let share = drag_share(ORIGIN, &[place(-gap - BICYCLE_LENGTH, 0.0)]);
        assert_near(share, used, 1e-9, &format!("in front by {gap} m"));
    }
}

#[test]
fn a_pair_by_offset_is_as_in_the_table() {
    for (offset, kept, level) in [
        (0.0, 1.0, 1.0),
        (0.1, 0.88, 1.014),
        (0.2, 0.63, 1.028),
        (0.3, 0.38, 1.042),
        (0.5, 0.18, 1.07),
        (0.75, 0.09, 1.04),
        (1.0, 0.0, 1.01),
        (1.5, 0.0, 1.0),
    ] {
        for aside in [offset, -offset] {
            let share = (1.0 - behind(1.0, aside)) / 0.30;
            assert_near(share, kept, 1e-9, &format!("saving kept at {aside} m"));
            let share = drag_share(ORIGIN, &[place(0.0, aside)]);
            assert_near(share, level, 1e-9, &format!("level at {aside} m"));
        }
    }
}

#[test]
fn a_line_is_as_in_the_table_within_two_hundredths() {
    let line: Vec<_> = (0..9)
        .map(|rank| place(f64::from(rank) * -(BICYCLE_LENGTH + 1.0), 0.0))
        .collect();
    let used = [0.98, 0.68, 0.58, 0.54, 0.52, 0.52, 0.52, 0.52, 0.52];
    for (rank, (found, used)) in shares(&line).into_iter().zip(used).enumerate() {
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
    let shares = shares(&bunch);
    for (part, used) in [
        ("front", 0.90),
        // Not in the table: Blocken et al. 2018.
        ("second row", 0.62),
        ("edge", 0.70),
        ("interior", 0.35),
        ("rear interior", 0.30),
    ] {
        let of_it: Vec<f64> = shares
            .iter()
            .zip(&parts)
            .filter(|(_, of)| **of == part)
            .map(|(share, _)| *share)
            .collect();
        println!("{part}: {of_it:.2?}");
        let mean = of_it.iter().sum::<f64>() / of_it.len() as f64;
        assert_near(mean, used, 0.06, part);
    }
}

#[test]
fn a_lower_gradient_against_a_hand_calculation() {
    // At 40 km/h: 0.196 · 11.111² = 24.198 N; 30 % of it is 7.259 N, of 784.532 N.
    let parameters = RidingParameters::default();
    let speed = MetresPerSecond(40.0 / 3.6);
    let saved = |share| gradient_saved(share, speed, &parameters).0;
    assert!((saved(0.7) - 0.9253).abs() < 1e-4, "{}", saved(0.7));
    // Level with another: 7 % of it is 1.694 N.
    assert!((saved(1.07) + 0.2159).abs() < 1e-4, "{}", saved(1.07));
    assert_eq!(saved(1.0), 0.0);
    assert_eq!(saved(f64::NAN), 0.0);
    assert!(saved(f64::INFINITY).is_finite());
    let nowhere = gradient_saved(0.7, MetresPerSecond(f32::NAN), &parameters);
    assert_eq!(nowhere.0, 0.0);
}

/// On a road where the lower gradient stands in for the shelter, the speed is the same.
#[test]
fn the_lower_gradient_is_worth_the_shelter() {
    use core::time::Duration;

    use crate::physics::VirtualBike;
    use crate::units::Watts;

    let parameters = RidingParameters::default();
    let ride = |gradient, share| {
        let mut bike = VirtualBike::new(parameters);
        let long = Duration::from_secs(1200);
        bike.advance_sheltered(Watts(250), GradePercent(gradient), share, 0.0, long);
        bike.speed()
    };
    let sheltered = ride(2.0, 0.6);
    let told = ride(2.0 - gradient_saved(0.6, sheltered, &parameters).0, 1.0);
    assert!(
        (told.0 - sheltered.0).abs() < 0.01,
        "{told:?} {sheltered:?}"
    );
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

fn is_share(share: f64) -> bool {
    // Rounding.
    (LEAST_SHARE - 1e-12..=MOST_SHARE + 1e-12).contains(&share)
}

proptest! {
    #[test]
    fn within_bounds_and_the_same_in_any_order(
        (riders, shuffled) in riders()
            .prop_flat_map(|riders| (Just(riders.clone()), Just(riders).prop_shuffle())),
    ) {
        let share = drag_share(ORIGIN, &riders);
        prop_assert!(is_share(share), "{}", share);
        prop_assert_eq!(share.to_bits(), drag_share(ORIGIN, &shuffled).to_bits());
    }

    #[test]
    fn whatever_the_places_it_is_a_share(
        me in (any::<f64>(), any::<f64>()),
        riders in proptest::collection::vec(
            (proptest::num::f64::ANY, proptest::num::f64::ANY), 0..21
        ),
    ) {
        let riders: Vec<_> = riders.into_iter().map(|(a, b)| place(a, b)).collect();
        let share = drag_share(place(me.0, me.1), &riders);
        prop_assert!(is_share(share), "{}", share);
    }

    /// Moving anybody by a thousandth of a millimetre never changes it visibly.
    #[test]
    fn nothing_jumps(
        riders in riders(),
        moved in any::<proptest::sample::Index>(),
        (along, aside) in (-1e-6_f64..1e-6, -1e-6_f64..1e-6),
    ) {
        let before = drag_share(ORIGIN, &riders);
        prop_assert!((drag_share(place(along, aside), &riders) - before).abs() < 1e-4);
        let mut after = riders;
        let index = moved.index(after.len());
        after[index].along_m += along;
        after[index].aside_m += aside;
        prop_assert!((drag_share(ORIGIN, &after) - before).abs() < 1e-5);
    }
}
