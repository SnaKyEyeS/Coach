//! Clipping in again before the real gear is known: rides of the independent review of its cure (`87b2ceb`),
//! 2026-12-27. Nothing is stated. More than once in a row, in a race, on flywheels between those of
//! `clipping.rs`, with pedals that tell late, or not all, and a trainer that leaves readings out. What is not cured
//! is ignored, with its figure beside that of the same ride before the cure.

use coach_core::sample::Capability::{Cadence, Power};
use coach_devices::transport::sim::{PEDALS, Speedometer, TRAINER};

use super::play::{Kind, Trip, play_all};
use super::scene::Do;
use super::second::most_until_the_next;
use super::{TELLS, worst};

const LATE: Option<Speedometer> = Some(Speedometer::Late(1));
const LATER: Option<Speedometer> = Some(Speedometer::Late(2));

/// A person from a standstill in the hardest gear, with 50 teeth on 11, who rests from then to then, and again.
fn rests(slope: f32, flywheel: f64, meter: Option<Speedometer>, rests: &[(f64, f64)]) -> Trip {
    let mut trip = Trip::new(Kind::Virtual, slope, 200.0, flywheel);
    (trip.meter, trip.plant.development) = (meter, 9.545);
    (trip.holds, trip.wobbles) = (Some((85.0, 320.0)), 3.0);
    (trip.standing, trip.stays) = (true, Some(9));
    let acts = rests
        .iter()
        .flat_map(|&(from, to)| [(from, Do::Rest), (to, Do::Ride)]);
    trip.acts = acts.collect();
    trip.seconds = rests.last().map_or(0.0, |&(_, to)| to) + 15.0;
    trip
}

/// The same at every quarter of a second, once and three times in a row, on such a trainer.
fn all(slope: f32, flywheel: f64, meter: Option<Speedometer>) -> Vec<Trip> {
    let mut trips = Vec::new();
    for quarter in 0..4 {
        let at = 1.6 + 0.25 * f64::from(quarter);
        for long in [1.8, 4.0] {
            let three = [0.0, 1.0, 2.0].map(|n| {
                let from = at + n * (long + 2.3);
                (from, from + long)
            });
            trips.push(rests(slope, flywheel, meter, &three[..1]));
            trips.push(rests(slope, flywheel, meter, &three));
        }
    }
    trips
}

fn are_no_blow(trips: &[Trip], of: &str) {
    let worst = worst(trips, 0.0);
    // 5 s on a trainer that tells no speed, 8 at most.
    assert!(worst.one.0 < 80.0 && worst.gone.0 < 8.0, "{of}: {worst}");
}

/// Up to 298 W in one order at 3 kg before the cure with a true speed, 579 with one that is a second late.
#[test]
fn clipping_in_again_and_again_is_no_blow_on_any_flywheel() {
    for meter in [TELLS, LATE] {
        for flywheel in [3.0, 7.0, 15.0] {
            for slope in [0.0, -3.0] {
                let trips = all(slope, flywheel, meter);
                are_no_blow(&trips, &format!("{meter:?}, {flywheel} kg, {slope} %"));
            }
        }
    }
}

/// In the first seconds of a race, with a shelter that comes and goes: up to 271 W before.
#[test]
fn clipping_in_as_a_race_begins_is_no_blow() {
    for meter in [TELLS, LATE] {
        for flywheel in [5.0, 10.0] {
            let mut trips = all(-3.0, flywheel, meter);
            for trip in &mut trips {
                trip.kind = Kind::RaceVirtual;
                trip.course = vec![(6000.0, -3.0), (3000.0, 0.0)];
            }
            are_no_blow(&trips, &format!("{meter:?}, {flywheel} kg"));
        }
    }
}

/// What tells that he rests, and that he goes on, is itself not there: no cadence is told for a while, or
/// the trainer leaves out every third reading of its speed. Up to 272 W before.
#[test]
fn clipping_in_with_readings_that_are_missing_is_no_blow() {
    let no_cadence = |trip: &mut Trip| {
        let at = trip.acts[1].0;
        for name in [TRAINER, PEDALS] {
            let hush = |quiet| Do::Hush(name, Cadence, quiet);
            trip.acts
                .extend([(at - 0.01, hush(true)), (at + 2.5, hush(false))]);
        }
    };
    let speed_left_out = |trip: &mut Trip| {
        let thirds = (0..8).map(|n| 0.05 + 3.0 * f64::from(n));
        let meter = trip.meter;
        trip.tells = thirds
            .flat_map(|at| [(at, None), (at + 1.0, meter)])
            .collect();
    };
    for meter in [TELLS, LATE] {
        for flywheel in [5.0, 10.0] {
            let mut trips = all(-3.0, flywheel, meter);
            trips.iter_mut().for_each(no_cadence);
            are_no_blow(&trips, &format!("no cadence, {meter:?}, {flywheel} kg"));
            let mut trips = all(-3.0, flywheel, meter);
            trips.iter_mut().for_each(speed_left_out);
            are_no_blow(&trips, &format!("speed left out, {meter:?}, {flywheel} kg"));
        }
    }
}

/// The pedals fall silent while he rests and are heard again after he has gone on: their last word is 0 W, four
/// seconds old, and by that he still rests as the cadence tells that he does not. So the speeds of a wheel that ran
/// out are of what he does now.
#[test]
#[ignore = "open: 126 W in one order at 5 kg, and 429 within a second (429 before the cure)"]
fn clipping_in_is_no_blow_while_the_pedals_say_nothing() {
    for (meter, silent) in [(TELLS, 5.0), (LATE, 8.0)] {
        for flywheel in [10.0, 5.0] {
            let mut trips = all(-3.0, flywheel, meter);
            for trip in &mut trips {
                let at = trip.acts[0].0 + if silent > 6.0 { 2.0 } else { 1.0 };
                let hush = |quiet| Do::Hush(PEDALS, Power, quiet);
                trip.acts
                    .extend([(at, hush(true)), (at + silent, hush(false))]);
            }
            are_no_blow(&trips, &format!("{meter:?}, {flywheel} kg"));
        }
    }
}

/// Pedals that measure whole turns say his last power for three seconds after his legs have stopped, and 0 W until
/// the first turn has ended: a short rest is hardly told, and late.
fn with_whole_turns(flywheel: f64) {
    for meter in [TELLS, LATE] {
        for slope in [0.0, -3.0] {
            let mut trips = all(slope, flywheel, meter);
            for trip in &mut trips {
                trip.by_the_turn = true;
            }
            are_no_blow(&trips, &format!("{meter:?}, {flywheel} kg, {slope} %"));
        }
    }
}

/// Up to 247 W in one order before.
#[test]
fn clipping_in_is_no_blow_with_pedals_that_measure_whole_turns() {
    with_whole_turns(10.0);
}

#[test]
#[ignore = "open: up to 166 W in one order with a speed a second late, 125 with a true one (341 and 140 before)"]
fn clipping_in_is_no_blow_with_such_pedals_on_the_lightest_flywheel() {
    with_whole_turns(5.0);
}

/// His first turns fall between two readings of the pedals, so nobody has told of them, and the trainer tells of
/// them a second later: the wheel moves for the first time as he goes on after a rest. That is taken for a start from
/// a standstill, of which all speeds count, and the last two are those of a wheel that ran out.
#[test]
#[ignore = "open: 103 W in one order at 10 kg (40 before the cure), 269 a second later; 181 at 5 kg (224 before)"]
fn a_wheel_that_ran_out_since_it_set_off_is_no_start() {
    for flywheel in [10.0, 5.0] {
        let trips =
            [(0.6, 2.6), (0.89, 2.35), (0.8, 2.0)].map(|rest| rests(-3.0, flywheel, LATE, &[rest]));
        let verdict = worst(&trips, 0.0);
        let later = play_all(&trips)
            .into_iter()
            .map(|(seen, _)| most_until_the_next(&seen).0)
            .fold(0.0, f64::max);
        let of = format!("{flywheel} kg: {verdict}; {later:.0} W later");
        assert!(verdict.one.0 < 80.0 && later < 100.0, "{of}");
    }
}

/// A speed that is told two seconds late: a second after he has gone on the last two are still those of a wheel
/// that ran out. Without a load for that second it is faster by then than it was before the cure.
#[test]
#[ignore = "open, and worse than before the cure: 297 W in one order at 10 kg for 147, 119 at 15 kg for 83"]
fn clipping_in_is_no_blow_with_a_speed_of_two_seconds_ago() {
    for flywheel in [15.0, 10.0] {
        let trips = all(-3.0, flywheel, LATER);
        are_no_blow(&trips, &format!("{flywheel} kg"));
    }
}
