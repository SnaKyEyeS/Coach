//! Rides that were found by a reviewer of 2026-12-26 beside the matrix in `tests/legs`: a load that stays
//! *away* while he pushes, bicycles whose real gear is not the one that is assumed, a person whose cadence
//! wanders, brakes that are out of tune, and whole races over hills. Every one is a fault that was there,
//! before the bound's first cures (`f94613c`) or because of them (`c4df9cf`), with its figure of then.
//!
//! Everything is judged at the wheel's **true** speed, which is what the legs meet, by a judge and on a
//! stage of its own. The events are those of `tests/legs/scene.rs`. Everything is simulated.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, dead_code)]

#[path = "../legs/scene.rs"]
mod scene;

mod clipping;
mod clipping2;
mod lead_car;
mod lead_car_reviewed;
mod neutral;
mod play;
mod second;
mod starts;
mod weight;

use coach_devices::transport::sim::Speedometer;
use coach_session::RideCommand::{self, AdjustSlope, Pause, Resume, Shift};

use play::{Kind, Seen, Trip, Verdict, judge, play_all, takes, whole};
use scene::Do;

const TELLS: Option<Speedometer> = Some(Speedometer::Right);

fn press(command: RideCommand) -> Do {
    Do::Press(command)
}

/// The same at ten moments of a second, the first of them that of the sensors' readings.
fn ten(trip: &Trip) -> Vec<Trip> {
    let moments = (0..10).map(|tenth| {
        let mut trip = trip.clone();
        for (at, _) in &mut trip.acts {
            *at += 0.1 * f64::from(tenth);
        }
        trip
    });
    moments.collect()
}

/// The largest order, the most within a second and the longest time without a load, from then on.
fn worst(trips: &[Trip], from: f64) -> Verdict {
    let done = play_all(trips);
    let mut worst = Verdict::default();
    for ((seen, _), trip) in done.iter().zip(trips) {
        let verdict = judge(trip, seen, from);
        for (most, this) in [
            (&mut worst.one, verdict.one),
            (&mut worst.sec, verdict.sec),
            (&mut worst.gone, verdict.gone),
        ] {
            if this.0 > most.0 {
                *most = this;
            }
        }
    }
    worst
}

/// Seconds from then until this share of what the road takes, or of what he can give, is there.
fn there_after(trip: &Trip, seen: &Seen, from: f64, share: f64) -> f64 {
    let most = trip.holds.map_or(trip.watts, |(_, most)| most);
    let is_there = |look: &&play::Look| {
        let load = seen.loads.iter().rev().find(|(at, ..)| *at <= look.at);
        let has = takes(load.and_then(|load| load.1), look.wheel, trip.plant.gain);
        look.at > from + 0.3
            && look.wheel > 3.0
            && has >= share * whole(look, trip.plant.development).min(most)
    };
    let found = seen.looks.iter().find(is_there);
    found.map_or(f64::INFINITY, |look| look.at - from)
}

/// After a pause on a descent, in the hardest gear. On the usual trainer nothing held him for eight seconds
/// once (two on `f94613c`): the wind came in small steps while his legs sped up, and they sped up because
/// nothing held them. A light wheel gains much speed in the second in which nothing holds it yet: an order
/// that forgets that brings 138 W.
#[test]
fn after_a_pause_on_a_descent_the_load_is_back_soon() {
    for (flywheel, slope) in [62.0, 20.0, 10.0]
        .into_iter()
        .flat_map(|flywheel| [0.0, -2.0, -4.0, -6.0].map(|slope| (flywheel, slope)))
    {
        let mut trip = Trip::new(Kind::Virtual, slope, 200.0, flywheel);
        trip.stays = Some(9);
        trip.acts = vec![
            (60.0, press(Pause)),
            (60.0, Do::Rest),
            (64.0, press(Resume)),
            (64.0, Do::Ride),
        ];
        trip.seconds = 100.0;
        let worst = worst(&ten(&trip), 63.0);
        // 4.9 s on 20 kg down 4 %, where it was 2.3 as long as a wheel was taken for half of what it had shown. A
        // light wheel may be as fast as his legs ever turn by the next order, and before that was reckoned with a
        // stop down a hill could end in 362 W.
        let within = if flywheel < 62.0 { 5.0 } else { 4.0 };
        assert!(worst.gone.0 < within, "{flywheel} kg, {slope} %: {worst}");
        assert!(worst.one.0 < 80.0, "{flywheel} kg, {slope} %: {worst}");
    }
}

/// A wheel that stood tells 0 once more after his first turn. That is no lie: with real gears the climb
/// is there as soon as for any other start. It took 8.0 s for 5.2.
#[test]
fn a_trainer_whose_wheel_stood_is_believed() {
    let mut trip = Trip::new(Kind::Real, 8.0, 250.0, 62.0);
    trip.acts = vec![
        (60.0, press(Pause)),
        (60.0, Do::Rest),
        (360.0, press(Resume)),
        (360.0, Do::Ride),
    ];
    trip.seconds = 400.0;
    let trips = ten(&trip);
    for ((seen, _), trip) in play_all(&trips).iter().zip(&trips) {
        let from = trip.acts[3].0;
        let after = there_after(trip, seen, from, 0.9);
        assert!(after < 6.0, "{after:.1} s");
    }
}

/// 34 teeth in front on a light trainer, and a person whose cadence wanders by two or three rpm: the real
/// gear has to be learned all the same, and soon. It was never, with half of the load.
#[test]
fn a_person_teaches_the_real_gear_too() {
    for development in [6.0, 5.1] {
        let trips: Vec<Trip> = (0..4)
            .map(|seed| {
                let mut trip = Trip::new(Kind::Virtual, 0.0, 250.0, 15.0);
                trip.plant.development = development;
                (trip.standing, trip.seconds, trip.seed) = (true, 60.0, 3 + seed);
                (trip.holds, trip.wobbles) = (Some((85.0, 350.0)), 5.0);
                trip.stays = Some(2);
                trip
            })
            .collect();
        for (seen, _) in play_all(&trips) {
            let last = seen.looks.last().unwrap();
            let held = seen.loads.last().and_then(|load| load.1);
            let share = takes(held, last.wheel, 1.0) / whole(last, development);
            assert!((0.85..1.15).contains(&share), "{development} m: {share:.2}");
        }
    }
}

/// The first turns on the flat, on a light trainer that tells no speed. It took 19 s, and 125 rpm by then.
#[test]
fn a_start_without_a_told_speed_is_not_against_nothing() {
    let mut trip = Trip::new(Kind::Virtual, 0.0, 250.0, 20.0);
    (trip.meter, trip.standing) = (None, true);
    let trips = [trip];
    let after = there_after(&trips[0], &play_all(&trips)[0].0, 0.0, 0.9);
    assert!(after < 9.0, "{after:.1} s");
}

/// A trainer that tells no speed, and 52 teeth in front: its wheel is five percent faster than his
/// cadence says. In a hard gear down a hill the road is much wind on a steep descent, and as much more
/// speed is the whole of the load: 160 to 330 W in one order.
#[test]
fn a_wheel_a_little_faster_than_it_is_taken_for_is_no_blow() {
    let mut trip = Trip::new(Kind::Virtual, -6.0, 210.0, 62.0);
    trip.meter = None;
    trip.plant.development = 7.9;
    trip.stays = Some(9);
    trip.acts = vec![
        (60.0, press(Pause)),
        (60.0, Do::Rest),
        (66.0, press(Resume)),
        (66.0, Do::Ride),
    ];
    trip.seconds = 110.0;
    let worst = worst(&ten(&trip), 65.0);
    assert!(worst.one.0 < 100.0, "{worst}");
}

/// He turns the cranks without pushing while a descent ends, on light trainers that tell their speed. It
/// was 146 W in one order.
#[test]
fn who_pedals_against_nothing_as_a_descent_ends_gets_no_blow() {
    for flywheel in [20.0, 10.0] {
        let mut trip = Trip::new(Kind::Virtual, -6.0, 250.0, flywheel);
        trip.acts = vec![
            (40.0, Do::Soft(60.0, 0.0)),
            (43.0, press(AdjustSlope(9.0))),
            (48.0, Do::Ride),
        ];
        let worst = worst(&ten(&trip), 30.0);
        assert!(worst.one.0 < 100.0, "{flywheel} kg: {worst}");
    }
}

/// Another app takes the trainer and nobody says so; then the road changes, and orders are lost.
#[test]
fn a_trainer_that_was_taken_silently_comes_back_lightly() {
    for (kind, flywheel) in [
        (Kind::Virtual, 62.0),
        (Kind::Virtual, 15.0),
        (Kind::Real, 62.0),
    ] {
        for lost in 0..4 {
            let mut trip = Trip::new(kind, 6.0, 400.0, flywheel);
            trip.acts = vec![
                (40.0, Do::Take { says: false }),
                (52.0, Do::LetGo),
                (52.0, Do::Ignore(lost)),
                (53.0, press(AdjustSlope(2.0))),
            ];
            let worst = worst(&ten(&trip), 41.0);
            assert!(worst.one.0 < 90.0, "{kind:?}, {lost} lost: {worst}");
        }
    }
}

/// Whole races among eight riders over hills of up to 12 %, in virtual gears, on trainers that tell their
/// speed and on such that do not. There a stretch from the level into a descent once made the real gear
/// half as long again, and with it the load was worked out for a wheel that was much too fast: none of it
/// was there for up to 50 s.
#[test]
fn a_race_over_hills_brings_no_blow() {
    for (meter, flywheel, most, gone) in [
        (TELLS, 62.0, 100.0, 8.0),
        (TELLS, 20.0, 145.0, 8.0),
        (None, 62.0, 100.0, 15.0),
        (None, 20.0, 100.0, 15.0),
    ] {
        let trips: Vec<Trip> = (0..12_u64)
            .map(|seed| {
                let mut trip = Trip::new(Kind::RaceVirtual, 0.0, 250.0, flywheel);
                trip.meter = meter;
                (trip.standing, trip.seconds, trip.seed) = (true, 900.0, seed);
                let slopes = [0.0, 6.0, -5.0, 2.0, 9.0, -8.0, 4.0, -6.0, 12.0, -10.0, 3.0];
                trip.course = (0..60_u64)
                    .map(|n| {
                        let long = 120.0 + 50.0 * ((n * 7 + seed * 3) % 11) as f64;
                        (long, slopes[((n * 5 + seed) % 11) as usize])
                    })
                    .collect();
                for n in 0..20 {
                    let at = 45.0 + 42.0 * f64::from(n) + seed as f64;
                    trip.acts.push((at, Do::Rest));
                    trip.acts.push((at + 1.0 + f64::from(n % 6), Do::Ride));
                    if n % 5 == 2 {
                        trip.acts.push((at + 15.0, press(Shift(2))));
                    }
                }
                trip
            })
            .collect();
        let worst = worst(&trips, 0.0);
        assert!(worst.one.0 < most, "{meter:?}, {flywheel} kg: {worst}");
        assert!(worst.gone.0 < gone, "{meter:?}, {flywheel} kg: {worst}");
    }
}
