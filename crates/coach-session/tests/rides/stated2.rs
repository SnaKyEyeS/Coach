//! Rides of the second review of a stated gear, 2026-12-26 (`9f7bfb6`): what the cure of the first review's
//! findings does for whoever states nothing, a wrong statement in a race and with bad luck, a brake that makes less
//! than it is told, and legs that rest once more right after the start. What is not cured is ignored, with its
//! figure beside that of the same ride with nothing stated.

use coach_core::sample::Capability::{Cadence, Power, Speed};
use coach_devices::transport::sim::{PEDALS, Speedometer, TRAINER};

use super::play::{Kind, Trip};
use super::scene::Do;
use super::second::over_hills;
use super::{TELLS, worst};

/// Metres in a turn: 34 on 17, 34, 50 on 14, and 50 on 11.
const TINY: f64 = 4.2;
const SMALL: f64 = 5.1;
const LARGE: f64 = 7.5;
const HARD: f64 = 9.545;

/// Two minutes of a person from a standstill, in his own gear, a middle one and the hardest.
fn starts(slope: f32, flywheel: f64, said: Option<f64>, real: f64) -> Vec<Trip> {
    let start = |seed: u64, stays| {
        let mut trip = Trip::new(Kind::Virtual, slope, 200.0, flywheel);
        (trip.said, trip.plant.development) = (said, real);
        (trip.standing, trip.seconds) = (true, 60.0);
        (trip.holds, trip.wobbles) = (Some((85.0, 320.0)), 3.0);
        (trip.stays, trip.seed) = (stays, 31 * seed + 5);
        trip
    };
    let gears = [None, Some(3), Some(9)];
    (1..).zip(gears).map(|(n, stays)| start(n, stays)).collect()
}

/// Nothing stated, 50 teeth on 11, a light trainer that tells its speed a second or two late, and a start down a
/// hill: 406 and 466 W in one order before a single told speed stopped to count and a late one was allowed for.
#[test]
fn a_late_speed_is_no_blow_for_whoever_states_nothing() {
    for late in [1, 2] {
        for flywheel in [20.0, 10.0, 5.0] {
            for slope in [0.0, -4.0] {
                let mut trips = starts(slope, flywheel, None, HARD);
                for trip in &mut trips {
                    trip.meter = Some(Speedometer::Late(late));
                }
                let worst = worst(&trips, 0.0);
                let of = format!("{late} s late, {flywheel} kg, {slope} %: {worst}");
                assert!(worst.one.0 < 75.0 && worst.sec.0 < 125.0, "{of}");
            }
        }
    }
}

/// Every half a minute or so something goes wrong: the link drops, another app takes the trainer and says so or
/// not, orders are lost, sensors are silent. By turns, so that each comes in every ride.
fn with_bad_luck(mut trip: Trip, seed: u64) -> Trip {
    let hush = |name, what, quiet| Do::Hush(name, what, quiet);
    let mut at = 20.0 + seed as f64;
    for n in seed.. {
        let long = 1.0 + ((5 * n + seed) % 13) as f64;
        if at + long > trip.seconds - 40.0 {
            break;
        }
        let (begins, ends) = match n % 8 {
            0 => (vec![Do::Drop], vec![Do::Back]),
            1 => (vec![Do::Take { says: true }], vec![Do::LetGo]),
            2 => (vec![Do::Take { says: false }], vec![Do::LetGo]),
            3 => (vec![Do::Ignore(2)], vec![]),
            4 => (vec![Do::Silent(true)], vec![Do::Silent(false)]),
            5 => (
                [TRAINER, PEDALS]
                    .map(|name| hush(name, Cadence, true))
                    .to_vec(),
                [TRAINER, PEDALS]
                    .map(|name| hush(name, Cadence, false))
                    .to_vec(),
            ),
            6 => (
                vec![hush(TRAINER, Speed, true)],
                vec![hush(TRAINER, Speed, false)],
            ),
            _ => (
                vec![hush(PEDALS, Power, true)],
                vec![hush(PEDALS, Power, false)],
            ),
        };
        trip.acts.extend(begins.into_iter().map(|what| (at, what)));
        trip.acts
            .extend(ends.into_iter().map(|what| (at + long, what)));
        at += long + 12.0 + ((7 * n + 3 * seed) % 23) as f64;
    }
    trip
}

/// A wrong statement in a free ride and in a race over hills, in which links, orders and readings are lost and
/// other apps take the trainer: no blow. In 3,870 such rides of ten minutes (5 to 62 kg, a speed that is told, told
/// two seconds late, or not) 18 had an order above 100 W, and 5 of 1,620 with nothing stated; all but three on 5 kg or
/// with the speed two seconds late.
#[test]
fn a_wrong_statement_is_no_blow_in_a_race_or_with_bad_luck() {
    for (meter, flywheel) in [(TELLS, 62.0), (TELLS, 20.0), (None, 62.0), (None, 20.0)] {
        for kind in [Kind::Virtual, Kind::RaceVirtual] {
            for said in [TINY, SMALL, HARD] {
                let trips: Vec<Trip> = (0..4)
                    .map(|seed| {
                        let mut trip = with_bad_luck(over_hills(seed, kind, flywheel), seed);
                        (trip.said, trip.meter) = (Some(said), meter);
                        trip
                    })
                    .collect();
                let worst = worst(&trips, 0.0);
                let of = format!("{meter:?}, {kind:?}, {flywheel} kg, {said} m said: {worst}");
                assert!(worst.one.0 < 100.0 && worst.sec.0 < 135.0, "{of}");
            }
        }
    }
}

/// Ten minutes over hills on a trainer of 10 kg that tells no speed, its brake in tune: nothing is wrong but the
/// statement, 34 teeth on 14 for 50. From the level into a descent in the hardest gear the cadence is told a second
/// late, the light wheel is off, and with the easier gear the load is as much more wind on a steeper descent.
#[test]
#[ignore = "open: 246 W in one order, for 61 with nothing stated"]
fn a_descent_with_a_gear_stated_too_small_is_no_blow_without_a_told_speed() {
    for said in [None, Some(SMALL), Some(TINY)] {
        let mut trip = over_hills(4, Kind::Virtual, 10.0);
        (trip.said, trip.meter) = (said, None);
        let worst = worst(&[trip], 0.0);
        assert!(worst.one.0 < 75.0, "{said:?} said: {worst}");
    }
}

/// The same with a brake that makes three quarters of what it is told: his power bears out an easier gear.
#[test]
#[ignore = "open: 186 W in one order with 34 on 17 stated for 50 on 14, for 40 with nothing stated"]
fn a_weak_brake_and_a_gear_stated_too_small_are_no_blow() {
    for (seed, flywheel) in [(4, 10.0), (12, 62.0)] {
        for said in [None, Some(TINY)] {
            let mut trip = over_hills(seed, Kind::Virtual, flywheel);
            (trip.said, trip.meter) = (said, None);
            trip.plant.gain = 0.75;
            let worst = worst(&[trip], 0.0);
            assert!(worst.one.0 < 75.0, "{flywheel} kg, {said:?} said: {worst}");
        }
    }
}

/// A turn or two, his foot out of the pedal for a second or three, and off again: what clipping in looks like. The
/// trainer tells its true speed.
fn clipping_in(slope: f32, flywheel: f64, said: Option<f64>, real: f64) -> Vec<Trip> {
    let mut trips = Vec::new();
    for rests in [1.3, 2.0, 3.1, 4.5] {
        for long in [1.0, 2.0, 3.5] {
            for mut trip in starts(slope, flywheel, said, real) {
                trip.acts = vec![(rests, Do::Rest), (rests + long, Do::Ride)];
                trip.seconds = 20.0;
                trips.push(trip);
            }
        }
    }
    trips
}

/// On 20 kg and more that is no blow, whatever was stated, when an order comes.
#[test]
fn clipping_in_is_no_blow_on_a_usual_flywheel() {
    for (flywheel, slope) in [(62.0, 0.0), (62.0, -3.0), (20.0, 0.0), (20.0, -3.0)] {
        for real in [LARGE, HARD] {
            for said in [None, Some(SMALL), Some(HARD)] {
                let worst = worst(&clipping_in(slope, flywheel, said, real), 0.0);
                let of = format!("{flywheel} kg, {slope} %, {said:?} said, {real} m: {worst}");
                assert!(worst.one.0 < 80.0, "{of}");
            }
        }
    }
}

/// On a light one the last two speeds that were told are those of a wheel that ran out. They say nothing of how it
/// goes off when he pushes again, and the legs say it by the stated gear.
#[test]
#[ignore = "open: 336 W in one order on 5 kg with 34 teeth stated for 50, for 176 at most with nothing stated"]
fn clipping_in_with_a_gear_stated_too_small_is_no_worse_on_a_light_flywheel() {
    for flywheel in [10.0, 5.0] {
        for real in [LARGE, HARD] {
            let [without, with] = [None, Some(SMALL)]
                .map(|said| worst(&clipping_in(-3.0, flywheel, said, real), 0.0).one.0);
            let of = format!("{flywheel} kg, {real} m: {with:.0} W for {without:.0}");
            assert!(with < without.max(75.0) + 20.0, "{of}");
        }
    }
}
