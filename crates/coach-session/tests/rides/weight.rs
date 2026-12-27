//! The weight of the flywheel, learned: rides of the independent review of `60b9c8a`, 2026-12-27. A wheel that has
//! stood is believed, and he goes on down a hill; and a usual wheel that seems light because a sensor is off. And
//! that the trainer that was measured is told what it was told before any weight was learned.

use coach_core::sample::Capability::Power;
use coach_devices::transport::sim::{PEDALS, Speedometer};
use coach_session::RideCommand::{Pause, Resume};

use super::play::{Kind, Trip, play_all};
use super::scene::Do;
use super::second::{most_until_the_next, over_hills};
use super::{TELLS, press, worst};

/// A minute down a hill in the middle gear or a hard one, a stop of so many seconds, and on again a moment after he
/// has said so.
fn stops_down_a_hill(flywheel: f64, long: f64) -> Vec<Trip> {
    let mut trips = Vec::new();
    for slope in [-2.0, -3.0, -4.0] {
        for (stays, most) in [(4, 280.0), (7, 350.0), (9, 280.0)] {
            for moment in 0..8_u32 {
                let mut trip = Trip::new(Kind::Virtual, slope, 190.0, flywheel);
                trip.meter = TELLS;
                (trip.standing, trip.seconds, trip.stays) = (true, 80.0 + long, Some(stays));
                (trip.holds, trip.wobbles) = (Some((85.0, most)), 3.0);
                let at = 60.0 + 0.23 * f64::from(moment);
                let on = at + long;
                trip.acts = vec![
                    (at, press(Pause)),
                    (at, Do::Rest),
                    (on, press(Resume)),
                    (on + 0.09 * f64::from(moment), Do::Ride),
                ];
                trips.push(trip);
            }
        }
    }
    trips
}

/// The most that an order comes to until the next one in such rides.
fn most_after_the_stop(flywheel: f64) -> f64 {
    let trips = [8.0, 60.0].map(|long| stops_down_a_hill(flywheel, long));
    let done = play_all(&trips.concat());
    let most = done.iter().map(|(seen, _)| most_until_the_next(seen).0);
    most.fold(0.0, f64::max)
}

/// On 20 kg and more an order after a stop is what it is meant to be, also a second later, and on 10 nearly.
#[test]
fn going_on_down_a_hill_is_no_blow_on_a_usual_flywheel() {
    for (flywheel, within) in [(62.0, 80.0), (20.0, 80.0), (10.0, 110.0)] {
        let most = most_after_the_stop(flywheel);
        assert!(most < within, "{flywheel} kg: {most:.0} W");
    }
}

/// Nor on the lightest. His first turn is told as 1 or 2 m/s, and by the weight that the wheel is taken for, half
/// of what one start has shown, all of the road could come at once. But the wheel may be lighter still: a second later
/// it had five times that speed, and the wind of a hard gear down a hill was there from one turn to the next, 197 W on
/// 5 kg in these rides and up to 362 W on 4 kg in others. Since then who has just begun again is taken for one who
/// may turn as fast as he ever does by the time of the next order.
#[test]
fn going_on_down_a_hill_is_no_blow_on_the_lightest_flywheel() {
    for flywheel in [4.0, 5.0, 6.0, 7.0] {
        let most = most_after_the_stop(flywheel);
        assert!(most < 80.0, "{flywheel} kg: {most:.0} W");
    }
}

/// The measured trainer, and what makes its wheel seem light: a speed told 1.3 or 1.6 times, and pedals that fall
/// silent while he sprints. He may have less for a while, and no larger order for it.
#[test]
fn a_usual_flywheel_that_seems_light_is_no_blow() {
    type Make = fn(&mut Trip);
    let odd: [(&str, Make); 3] = [
        ("1.3 times its speed", |trip| {
            trip.meter = Some(Speedometer::Times(1.3));
        }),
        ("1.6 times its speed", |trip| {
            trip.meter = Some(Speedometer::Times(1.6));
        }),
        ("silent pedals", |trip| {
            let sprints = trip
                .acts
                .iter()
                .filter(|(_, what)| matches!(what, Do::Push(_)));
            let silent = sprints.flat_map(|(at, _)| {
                let hush = |quiet| Do::Hush(PEDALS, Power, quiet);
                [(at - 0.9, hush(true)), (at + 2.1, hush(false))]
            });
            let silent: Vec<_> = silent.collect();
            trip.acts.extend(silent);
        }),
    ];
    for (name, make) in odd {
        let mut trips: Vec<Trip> = (300..308)
            .map(|seed| over_hills(seed, Kind::Virtual, 62.0))
            .collect();
        trips.iter_mut().for_each(make);
        let worst = worst(&trips, 0.0);
        assert!(worst.one.0 < 85.0, "{name}: {worst}");
    }
}

/// **The trainer that was measured is told what it was told before a weight was learned**, order for order in value
/// and in time, whether its speed is told, late, too low or not at all: an hour and a half over hills, and stops
/// down them. These numbers were made by the code of before (`724703e`). Whoever changes on purpose what a road in
/// virtual gears tells a trainer makes them anew. On one kind of computer only, for the functions of another round
/// otherwise.
#[test]
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn the_measured_trainer_is_told_what_it_was_told_before() {
    const EXPECTED: [u64; 5] = [
        0xa1f5_3d35_d1e3_3d27,
        0x2047_83bd_030b_18c2,
        0x0e57_871f_31c6_1d61,
        0xfc07_ab9f_d90a_5aac,
        0x75be_6683_3e17_b54e,
    ];
    let meters = [
        TELLS,
        Some(Speedometer::Late(1)),
        Some(Speedometer::Late(2)),
        Some(Speedometer::Times(0.6)),
        None,
    ];
    let prints = meters.map(|meter| {
        let hills = (700..710).map(|seed| over_hills(seed, Kind::Virtual, 62.0));
        let stops = [8.0, 60.0].map(|long| stops_down_a_hill(62.0, long));
        let mut trips: Vec<Trip> = hills.chain(stops.concat().into_iter().step_by(7)).collect();
        for trip in &mut trips {
            trip.meter = meter;
        }
        let mut print = 0xcbf2_9ce4_8422_2325_u64;
        for (seen, _) in play_all(&trips) {
            for (at, load, _) in seen.loads {
                for byte in format!("{at:.3} {load:?}").bytes() {
                    print = (print ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
                }
            }
        }
        print
    });
    assert_eq!(prints, EXPECTED, "{prints:#x?}");
}
