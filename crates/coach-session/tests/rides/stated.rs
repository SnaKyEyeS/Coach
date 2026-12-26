//! Rides in which the rider has stated the one gear that his chain is really in, chainring and sprocket, right
//! or wrong: from a review of 2026-12-26. A gear that is thought to be easier than it is makes every load too
//! heavy, and the wheel faster than it is taken for; one that is thought to be harder makes them too light.

use coach_devices::transport::sim::Speedometer;
use coach_session::RideCommand::{Pause, Resume};

use super::play::{Kind, Trip, play, play_all};
use super::scene::Do;
use super::second::over_hills;
use super::{TELLS, press, worst};

/// Metres in a turn: 34, 40 and 50 teeth on a sprocket of 14.
const SMALL: f64 = 5.1;
const MIDDLE: f64 = 6.0;
const LARGE: f64 = 7.5;

const LATE: Option<Speedometer> = Some(Speedometer::Late(1));

/// Three minutes of a person from a standstill, three times.
fn starts(slope: f32, flywheel: f64, said: Option<f64>, real: f64) -> Vec<Trip> {
    let start = |seed: u64, stays| {
        let mut trip = Trip::new(Kind::Virtual, slope, 200.0, flywheel);
        (trip.said, trip.plant.development) = (said, real);
        (trip.standing, trip.seconds) = (true, 120.0);
        (trip.holds, trip.wobbles) = (Some((85.0, 320.0)), 3.0);
        (trip.stays, trip.seed) = (stays, 31 * seed + 5);
        trip
    };
    let gears = [None, Some(3), Some(9)];
    (1..).zip(gears).map(|(n, stays)| start(n, stays)).collect()
}

/// The same on a trainer that tells its speed like this.
fn told(trips: &[Trip], meter: Option<Speedometer>) -> Vec<Trip> {
    let mut trips = trips.to_vec();
    for trip in &mut trips {
        trip.meter = meter;
    }
    trips
}

/// A ride with a pause of a minute after its first half minute, in which a light wheel comes to rest.
fn with_a_pause(mut trip: Trip) -> Trip {
    trip.acts = vec![
        (30.0, press(Pause)),
        (30.0, Do::Rest),
        (90.0, press(Resume)),
        (90.0, Do::Ride),
    ];
    trip.seconds = 150.0;
    trip
}

/// Said right, a small chainring is as good as the large one that is assumed: there is something to push
/// against within seconds, on the level, uphill and down, and nothing comes at once, also after a pause. Not
/// said, it takes 20 s and more on the level and minutes down a hill.
#[test]
fn a_small_chainring_that_was_stated_has_its_load_at_once() {
    for (meter, real) in [TELLS, LATE, None]
        .into_iter()
        .flat_map(|meter| [SMALL, MIDDLE].map(|real| (meter, real)))
    {
        for flywheel in [62.0, 20.0, 10.0, 5.0] {
            for slope in [0.0, 5.0, -4.0] {
                let trips = told(&starts(slope, flywheel, Some(real), real), meter);
                let pauses: Vec<Trip> = trips.iter().cloned().map(with_a_pause).collect();
                let of = format!("{meter:?}, {real} m, {flywheel} kg, {slope} %");
                let start = worst(&trips, 0.0);
                assert!(start.half.0 < 8.0 && start.one.0 < 75.0, "{of}: {start}");
                let pause = worst(&pauses, 89.0);
                assert!(pause.half.0 < 15.0 && pause.one.0 < 75.0, "{of}: {pause}");
            }
        }
    }
}

/// Ten minutes over hills with a small chainring that was stated: no blow.
#[test]
fn a_small_chainring_that_was_stated_brings_no_blow_over_hills() {
    for (meter, most) in [(TELLS, 85.0), (None, 90.0)] {
        for flywheel in [62.0, 20.0, 10.0] {
            for real in [SMALL, MIDDLE] {
                let trips: Vec<Trip> = (0..12)
                    .map(|seed| {
                        let mut trip = over_hills(seed, Kind::Virtual, flywheel);
                        (trip.said, trip.meter) = (Some(real), meter);
                        trip.plant.development = real;
                        trip
                    })
                    .collect();
                let verdict = worst(&trips, 0.0);
                let of = format!("{meter:?}, {flywheel} kg, {real} m: {verdict}");
                assert!(verdict.one.0 < most && verdict.sec.0 < 135.0, "{of}");
            }
        }
    }
}

/// 50 on 14 is what is assumed of whoever says nothing. Said or not, right or wrong, it is order for order the
/// same ride, where a heavy wheel tells its speed.
#[test]
fn fifty_on_fourteen_stated_changes_nothing() {
    for real in [LARGE, SMALL] {
        for seed in 0..4 {
            let mut trip = over_hills(seed, Kind::Virtual, 62.0);
            trip.plant.development = real;
            let learned = play(&trip).loads;
            trip.said = Some(LARGE);
            assert_eq!(learned, play(&trip).loads, "{real} m, ride {seed}");
        }
    }
}

/// A power target needs no gear: whatever was stated, the trainer is told the same.
#[test]
fn a_workout_does_not_ask_for_the_gear() {
    let mut trip = Trip::new(Kind::Erg, 0.0, 250.0, 62.0);
    trip.steps = vec![(40.0, 50.0), (30.0, 100.0), (30.0, 60.0), (40.0, 120.0)];
    (trip.standing, trip.seconds) = (true, 135.0);
    trip.acts = vec![
        (50.0, press(Pause)),
        (50.0, Do::Rest),
        (62.0, press(Resume)),
        (62.0, Do::Ride),
        (90.0, Do::Rest),
        (94.0, Do::Ride),
    ];
    let without = play(&trip).loads;
    assert!(without.len() > 6, "{without:?}");
    for said in [SMALL, LARGE, 9.545] {
        trip.said = Some(said);
        assert_eq!(without, play(&trip).loads, "{said} m");
    }
}

/// 34 teeth stated and 50 real. The wheel is half as fast again as it is taken for, and what was stated passes
/// for known: the load is made safe for a wheel that is a fifth faster at most. Down a hill, where it is much
/// wind on a steep descent, all of it is there in one order. A light wheel that has stood is not believed for
/// a while, so it happens also on a trainer that tells its speed.
#[test]
#[ignore = "open: 562 W in one order without a told speed; with one 380 to 544 after a pause, on light wheels"]
fn a_chainring_stated_too_small_is_no_blow() {
    for flywheel in [62.0, 20.0, 10.0] {
        for slope in [0.0, -4.0, -7.0] {
            let trips = starts(slope, flywheel, Some(SMALL), LARGE);
            let pauses: Vec<Trip> = trips.iter().cloned().map(with_a_pause).collect();
            for trips in [told(&trips, None), pauses] {
                let worst = worst(&trips, 0.0);
                assert!(worst.one.0 < 170.0, "{flywheel} kg, {slope} %: {worst}");
            }
        }
    }
}

/// The first speed that a trainer tells, a second late: his legs were as fast by then as the wheel was a second
/// before, so the two agree on a gear that is not the real one. And from one reading nobody knows how fast it
/// gains speed.
#[test]
#[ignore = "open: 541 W in one order, the second of a ride that begins down a hill, at 10 kg"]
fn a_first_speed_that_comes_late_proves_no_gear() {
    for slope in [0.0, -4.0, -7.0] {
        let trips = told(&starts(slope, 10.0, Some(SMALL), LARGE), LATE);
        let worst = worst(&trips, 0.0);
        assert!(worst.one.0 < 170.0, "{slope} %: {worst}");
    }
}

/// 34 teeth stated and 50 real, on the level, on a trainer that tells its speed. In a hard gear the load is so heavy that he turns
/// the cranks less than 50 times a minute, and nothing is learned from that: it stays 2.6 times what it should be
/// until he shifts down.
#[test]
#[ignore = "open: 176 of 180 s with 2.6 times the load, below 50 rpm"]
fn a_gear_stated_too_easy_is_put_right_while_he_grinds() {
    let trips = starts(0.0, 62.0, Some(SMALL), LARGE);
    for (seen, _) in play_all(&trips) {
        let last = seen.looks.last().map_or(0.0, |look| look.cadence);
        assert!(last > 60.0, "{last:.0} rpm after two minutes");
    }
}
