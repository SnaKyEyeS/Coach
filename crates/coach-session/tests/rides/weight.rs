//! The weight of the flywheel, learned: rides of its independent reviews, 2026-12-27 and 28. He goes on down a hill
//! after a stop, with legs that do what nobody expected of them; and a usual wheel seems light because a sensor is
//! off. And that the trainer that was measured is told what it was told before any weight was learned.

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

/// Nor on the lightest. As the learned weight was first built, a light wheel that had stood was believed because of it.
/// His first turn was told as 1 or 2 m/s, by half of what one start had shown the whole road could come at once, and
/// a second later the wheel had five times that speed: 197 W on 5 kg in these rides, up to 362 W on 4 kg in others. Since
/// then the weight makes nothing believed that was not before.
#[test]
fn going_on_down_a_hill_is_no_blow_on_the_lightest_flywheel() {
    for flywheel in [4.0, 5.0, 6.0, 7.0] {
        let most = most_after_the_stop(flywheel);
        assert!(most < 80.0, "{flywheel} kg: {most:.0} W");
    }
}

/// Stops of a minute down steeper hills in hard gears, after so many seconds of riding at 75 rpm on a bicycle whose own
/// gear is so many metres a turn. There is next to nothing to push against, and he goes off at so many rpm with up to
/// 500 W. The most that an order comes to until the next one, and in how many of the 120 it is more than 85 W.
fn most_as_he_goes_off(flywheel: f64, rpm: f64, (rides, development): (f64, f64)) -> (f64, usize) {
    let mut trips = Vec::new();
    for slope in [-4.0, -5.0, -6.0, -7.0] {
        for stays in [7, 9, 10] {
            for moment in 0..10_u32 {
                let mut trip = Trip::new(Kind::Virtual, slope, 190.0, flywheel);
                trip.meter = TELLS;
                trip.plant.development = development;
                (trip.standing, trip.seconds, trip.stays) = (true, rides + 80.0, Some(stays));
                (trip.holds, trip.wobbles) = (Some((75.0, 280.0)), 3.0);
                let at = rides + 0.23 * f64::from(moment);
                let on = at + 60.0;
                trip.then = vec![(at + 1.0, (rpm, 500.0))];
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
    let done = play_all(&trips);
    let most = done.iter().map(|(seen, _)| most_until_the_next(seen).0);
    let most: Vec<f64> = most.collect();
    let blows = most.iter().filter(|watts| **watts > 85.0).count();
    (most.into_iter().fold(0.0, f64::max), blows)
}

/// **His first turns may be more than a tenth faster than any of the last five minutes**: he has rolled along at
/// 75 rpm, and after the stop nothing holds his legs. While the learned weight let a wheel that had stood be believed,
/// an order worked out for 94 rpm was 160 W on 5 kg at 100 rpm, 362 at 110 and 591 at 120, for what it brings beyond
/// grows with the cube of the speed. Now it is as before any weight was learned, 55 W at most.
#[test]
fn who_goes_off_faster_than_he_has_turned_gets_no_blow() {
    for flywheel in [4.0, 5.0, 7.0, 10.0] {
        for rpm in [90.0, 100.0, 110.0, 120.0] {
            let (most, blows) = most_as_he_goes_off(flywheel, rpm, (50.0, 7.5));
            assert!(
                most < 85.0,
                "{flywheel} kg, {rpm} rpm: {most:.0} W, {blows} of 120"
            );
        }
    }
}

/// **A cadence says how fast the wheel is only if the bicycle's own gear is known**, and six seconds of a first start do
/// not teach it: on 50 by 11 teeth the wheel is 1.27 times as fast as was reckoned at a usual 85 rpm. That was 706 W on
/// 4 kg while such a cadence was all that held an order back; before the weight was learned, and now, 61 W at most.
#[test]
fn a_first_stop_before_the_real_gear_is_known_is_no_blow() {
    for flywheel in [4.0, 5.0, 7.0, 10.0] {
        for development in [9.545, 10.7] {
            let (most, blows) = most_as_he_goes_off(flywheel, 85.0, (6.0, development));
            assert!(
                most < 85.0,
                "{flywheel} kg, {development} m a turn: {most:.0} W, {blows} of 120"
            );
        }
    }
}

/// The most in rides of somebody who goes off with so many watts after a stop down a hill, and stamps four seconds
/// later: 600 W.
fn most_as_he_stamps(flywheel: f64, soft: f64) -> f64 {
    let mut trips = Vec::new();
    for slope in [-3.0, -4.0, -5.0, -6.0] {
        for stays in [7, 10] {
            for moment in 0..10_u32 {
                let mut trip = Trip::new(Kind::Virtual, slope, 190.0, flywheel);
                trip.meter = TELLS;
                (trip.standing, trip.seconds, trip.stays) = (true, 120.0, Some(stays));
                let at = 100.0 + 0.23 * f64::from(moment);
                trip.acts = vec![
                    (at - 60.0, Do::Rest),
                    (at - 4.0, Do::Soft(70.0, soft)),
                    (at, Do::Ride),
                    (at + 0.01, Do::Push(600.0)),
                ];
                trips.push(trip);
            }
        }
    }
    let done = play_all(&trips);
    let most = done.iter().map(|(seen, _)| most_until_the_next(seen).0);
    most.fold(0.0, f64::max)
}

/// Who only turns along may be as fast as he ever turns by the next order, however long he has turned along. Before
/// that was reckoned with it was 237 W on 4 kg and 133 on 10 in these rides.
#[test]
fn who_turned_along_and_stamps_gets_no_blow() {
    for flywheel in [4.0, 5.0, 7.0, 10.0, 20.0] {
        let most = most_as_he_stamps(flywheel, 40.0);
        assert!(most < 85.0, "{flywheel} kg: {most:.0} W");
    }
}

/// With 55 W for three seconds he counts as one who pushes, and by that power nobody would expect what comes. But he may
/// turn as fast as he ever does at any moment, also then. As long as that counted only until he had pushed it was 1,027
/// W on 4 kg, 939 on 5, 815 on 7, 527 on 10 and 135 on 20; before the weight was learned 657, 565, 482, 440 and 219.
#[test]
fn who_rode_softly_and_stamps_gets_no_blow() {
    for flywheel in [4.0, 5.0, 7.0, 10.0, 20.0] {
        let most = most_as_he_stamps(flywheel, 55.0);
        assert!(most < 85.0, "{flywheel} kg: {most:.0} W");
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
        for (trip, remembers) in trips
            .iter_mut()
            .zip([None, Some(62.0), Some(75.0)].iter().cycle())
        {
            trip.meter = meter;
            // What such a wheel has shown in earlier rides is never less, and changes nothing.
            trip.remembers = *remembers;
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
