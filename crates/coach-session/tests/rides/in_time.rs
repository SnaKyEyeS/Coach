//! From the independent review of what a start teaches (`3004077`), 2026-12-29: rides of every kind through the whole
//! chain, a line for each with a number made of every order in value and in time, to be held against another code's.

use coach_devices::transport::sim::Speedometer;

use super::TELLS;
use super::play::{Kind, Trip, judge, play_all};
use super::scene::Do;
use super::second::{Chance, most_until_the_next_from, over_hills, whole_after};
use super::stops::stop;

const LATE: Option<Speedometer> = Some(Speedometer::Late(1));

fn workout(seed: u64, flywheel: f64) -> Trip {
    let mut chance = Chance(seed * 31 + 5);
    let mut trip = Trip::new(Kind::Erg, 0.0, 250.0, flywheel);
    (trip.standing, trip.seed) = (seed.is_multiple_of(2), seed + 1);
    trip.steps = (0..6)
        .map(|_| (chance.between(15.0, 40.0), chance.between(50.0, 130.0)))
        .collect();
    trip.seconds = 150.0;
    let mut at = 20.0;
    while at < 130.0 {
        trip.acts.push((at, Do::Rest));
        trip.acts.push((at + chance.between(1.0, 8.0), Do::Ride));
        at += chance.between(12.0, 40.0);
    }
    trip
}

/// As the test of twenty minutes is, only shorter: steps in watts, and between them such as are ridden freely.
fn ftp_test(seed: u64, flywheel: f64) -> Trip {
    let mut trip = workout(seed, flywheel);
    trip.steps = vec![(30.0, 60.0), (40.0, 0.0), (20.0, 50.0), (60.0, 0.0)];
    trip.holds = Some((90.0, 330.0));
    trip
}

/// `EACH=40 FIRST=0 cargo test -p coach-session --test rides what_every_kind -- --ignored --nocapture`, with each of two
/// codes; the lines that differ are the rides that do.
#[test]
#[ignore = "a line for each ride: to be held against another code's"]
fn what_every_kind_of_ride_is_told() {
    let read = |name: &str, or: u32| {
        let read = std::env::var(name).ok();
        read.and_then(|read| read.parse().ok()).unwrap_or(or)
    };
    let (each, first) = (read("EACH", 40), read("FIRST", 0));
    for flywheel in [62.0, 56.0, 20.0, 10.0, 5.0, 4.0] {
        let turns = |mut trip: Trip| {
            trip.by_the_turn = true;
            trip
        };
        let hills = |kind, n: u32| over_hills(4000 + u64::from(n), kind, flywheel);
        let kinds: [(&str, &dyn Fn(u32) -> Trip); 12] = [
            ("stop", &|n| {
                stop(n, flywheel, TELLS, (f64::from(1 + n % 5), n % 2 > 0))
            }),
            ("stop, whole turns", &|n| {
                turns(stop(n, flywheel, TELLS, (f64::from(1 + n % 7), n % 2 > 0)))
            }),
            ("stop, late, whole turns", &|n| {
                turns(stop(n, flywheel, LATE, (f64::from(1 + n % 7), n % 2 > 0)))
            }),
            ("stop, waited", &|n| Trip {
                waits: 4.0,
                ..stop(n, flywheel, TELLS, (f64::from(1 + n % 7), true))
            }),
            ("hills", &|n| hills(Kind::Virtual, n)),
            ("hills, whole turns", &|n| turns(hills(Kind::Virtual, n))),
            ("race", &|n| hills(Kind::RaceVirtual, n)),
            ("race, whole turns", &|n| turns(hills(Kind::RaceVirtual, n))),
            ("real gears", &|n| hills(Kind::Real, n)),
            ("workout", &|n| workout(n.into(), flywheel)),
            ("ftp test", &|n| ftp_test(n.into(), flywheel)),
            ("ftp test, whole turns", &|n| {
                turns(ftp_test(n.into(), flywheel))
            }),
        ];
        for (name, make) in kinds {
            if std::env::var("ONLY").is_ok_and(|only| !name.contains(&only)) {
                continue;
            }
            let count = if name.contains("stop") {
                4 * each
            } else {
                each
            };
            let trips: Vec<Trip> = (first..first + count).map(make).collect();
            for (n, ((seen, _), trip)) in play_all(&trips).iter().zip(&trips).enumerate() {
                let mut print = 0xcbf2_9ce4_8422_2325_u64;
                for (at, load, _) in &seen.loads {
                    for byte in format!("{at:.3} {load:?}").bytes() {
                        print = (print ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
                    }
                }
                let on = trip.acts.iter().find(|(_, what)| *what == Do::Ride);
                let on = on.filter(|_| name.contains("stop")).map_or(0.0, |on| on.0);
                let verdict = judge(trip, seen, on);
                println!(
                    "{flywheel} kg|{name}|{n}|{print:016x}|{:.1}|{:.1}|{:.2}|{:.2}",
                    most_until_the_next_from(seen, on).0,
                    verdict.sec.0,
                    whole_after(trip, seen, on).min(99.0),
                    verdict.gone.0,
                );
            }
        }
    }
}
