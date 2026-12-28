//! What earlier rides have shown of a trainer's flywheel, taken into a ride: a memory that is true, one that is too high
//! because the wheel is lighter than it was, and one that is too low. Each of these rides is ridden once with nothing
//! remembered, which is how it was before anything was, and once with each memory.

use coach_devices::transport::sim::Speedometer;
use coach_session::RideCommand::{Pause, Resume, Shift};

use super::play::{Kind, Seen, Trip, Verdict, judge, play_all};
use super::scene::Do;
use super::second::{most_until_the_next_from, over_hills, whole_after};
use super::starts::{clipping_in, starts};
use super::{TELLS, press};

const METERS: [Option<Speedometer>; 3] = [
    TELLS,
    Some(Speedometer::Late(1)),
    Some(Speedometer::Late(2)),
];

/// A family of rides.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Family {
    /// A stop of so many seconds, after so many of riding, and on again.
    Stop(f64, f64),
    Start,
    ClippingIn,
    Hills,
    EasierGear,
}

/// Steps that have nothing in common, so that neighbours do not either.
fn of(number: u32, step: u32, count: u32) -> f64 {
    f64::from(number * step % count) / f64::from(count - 1)
}

fn stop(number: u32, flywheel: f64, (long, rides): (f64, f64)) -> Trip {
    let of = |step, count| of(number, step, count);
    let slope = (-7.0 + 12.0 * of(29, 97)) as f32;
    let mut trip = Trip::new(Kind::Virtual, slope, 200.0, flywheel);
    trip.standing = true;
    trip.plant.development = [7.5, 5.1, 9.545, 10.7][(number % 4) as usize];
    trip.plant.fastest = 170.0;
    (trip.holds, trip.wobbles) = (Some((82.0, 300.0)), 3.0);
    trip.stays = Some(0);
    let gear = [15, 9, 12, 14, 4, 15, 13, 0, 11, 7][(number * 7 % 10) as usize];
    let rides = rides + 5.0 * of(41, 89);
    let on = rides + long + of(17, 83);
    trip.acts = vec![
        (0.6, press(Shift(-30))),
        (0.7, press(Shift(gear))),
        (rides, Do::Rest),
        (on, Do::Ride),
    ];
    if !number.is_multiple_of(3) {
        trip.acts
            .extend([(rides, press(Pause)), (rides + long, press(Resume))]);
    }
    let legs = (60.0 + 90.0 * of(37, 101), 250.0 + 450.0 * of(53, 103));
    trip.then = vec![(rides + 1.0, legs)];
    trip.seconds = on + 16.0;
    trip
}

/// Down a hill in a hard gear, and at its foot into one that is easier.
fn easier_gear(number: u32, flywheel: f64) -> Trip {
    let of = |step, count| of(number, step, count);
    let mut trip = Trip::new(Kind::Virtual, 0.0, 200.0, flywheel);
    let level = 100.0 + 300.0 * of(29, 97);
    let down = (300.0 + 200.0 * of(41, 89), (-1.0 - 5.0 * of(17, 83)) as f32);
    trip.course = vec![(level, 0.0), down, (3000.0, (6.0 * of(23, 79)) as f32)];
    (trip.standing, trip.seconds) = (true, 120.0);
    (trip.holds, trip.wobbles) = (Some((82.0, 200.0 + 200.0 * of(53, 103))), 3.0);
    let at = 30.0 + 40.0 * of(37, 101);
    let by = [1, 2, 3, 5][(number % 4) as usize];
    trip.acts = vec![(5.0, press(Shift(4))), (at, press(Shift(-by)))];
    if number.is_multiple_of(3) {
        trip.acts.extend([(at, Do::Rest), (at + 3.0, Do::Ride)]);
    }
    trip.stays = Some(4 + (number % 6) as i8);
    trip
}

impl Family {
    /// So many rides of it, or about as many.
    fn rides(self, flywheel: f64, count: u32) -> Vec<Trip> {
        match self {
            Self::Stop(long, rides) => (0..count)
                .map(|n| stop(n, flywheel, (long, rides)))
                .collect(),
            Self::EasierGear => (0..count).map(|n| easier_gear(n, flywheel)).collect(),
            Self::Hills => (0..u64::from(count / 8).max(1))
                .map(|seed| over_hills(700 + seed, Kind::Virtual, flywheel))
                .collect(),
            Self::Start | Self::ClippingIn => {
                let roads = [0.0, -4.0, 4.0].map(|slope| [7.5, 9.545, 5.1].map(|own| (slope, own)));
                let all = roads.as_flattened().iter().flat_map(|&(slope, own)| {
                    if self == Self::Start {
                        starts(slope, flywheel, own)
                    } else {
                        clipping_in(slope, flywheel, own)
                    }
                });
                let all: Vec<Trip> = all.collect();
                let every = all.len().div_ceil(count as usize);
                all.into_iter().step_by(every).collect()
            }
        }
    }

    /// From when on it is looked at.
    fn from(self, trip: &Trip) -> f64 {
        let goes_on = trip.acts.iter().find(|(_, what)| *what == Do::Ride);
        match self {
            Self::Stop(..) => goes_on.map_or(0.0, |(at, _)| *at),
            _ => 0.0,
        }
    }
}

/// What came of one ride: the most until the next order, the longest time without a load, and until nine tenths of
/// it were there.
#[derive(Debug, Clone, Copy)]
struct Came {
    most: f64,
    gone: f64,
    whole: f64,
}

fn came(family: Family, trip: &Trip, seen: &Seen) -> Came {
    let from = family.from(trip);
    let Verdict { gone, .. } = judge(trip, seen, from);
    Came {
        most: most_until_the_next_from(seen, from).0,
        gone: gone.0,
        whole: whole_after(trip, seen, from).min(trip.seconds - from),
    }
}

fn ridden(family: Family, trips: &[Trip], remembers: Option<f64>) -> Vec<Came> {
    let trips: Vec<Trip> = trips
        .iter()
        .map(|trip| Trip {
            remembers,
            ..trip.clone()
        })
        .collect();
    let done = play_all(&trips);
    let each = done.iter().zip(&trips);
    each.map(|((seen, _), trip)| came(family, trip, seen))
        .collect()
}

/// **After a short stop the lightest wheels get no blow any more if it is remembered how light they are.** By what the ride
/// itself shows it is often not known by then: in these stops of 3 and 8 s on 4 and 5 kg there was one order of 439 W, and
/// more than 85 in nine of 320.
#[test]
fn a_light_wheel_that_is_remembered_gets_no_blow_after_a_short_stop() {
    for flywheel in [4.0, 5.0] {
        for meter in [TELLS, Some(Speedometer::Late(1))] {
            for long in [3.0, 8.0] {
                let family = Family::Stop(long, 50.0);
                let mut trips = family.rides(flywheel, 40);
                for trip in &mut trips {
                    trip.meter = meter;
                }
                let came = ridden(family, &trips, Some(1.25 * flywheel));
                let most = came.iter().map(|came| came.most).fold(0.0, f64::max);
                assert!(
                    most < 85.0,
                    "{flywheel} kg, {meter:?}, {long} s: {most:.0} W"
                );
            }
        }
    }
}

/// `COUNT=40 WHEELS=4,5 cargo test -p coach-session --test rides what_a_memory -- --ignored --nocapture`
#[test]
#[ignore = "figures only: of 5,058 rides an order is above 85 W in 41 without a memory, 15 with a true one, 33 too high, 4 too low"]
fn what_a_memory_changes() {
    let read = |name: &str, or: &str| std::env::var(name).unwrap_or(or.to_owned());
    let count: u32 = read("COUNT", "40").parse().unwrap();
    let wheels: Vec<f64> = read("WHEELS", "3,4,5,7,20,62")
        .split(',')
        .map(|kg| kg.parse().unwrap())
        .collect();
    let families = [
        ("stop 3", Family::Stop(3.0, 50.0)),
        ("stop 6", Family::Stop(6.0, 50.0)),
        ("stop 8", Family::Stop(8.0, 50.0)),
        ("stop 60", Family::Stop(60.0, 50.0)),
        ("first stop 8", Family::Stop(8.0, 6.0)),
        ("clip", Family::ClippingIn),
        ("hills", Family::Hills),
        ("easier", Family::EasierGear),
    ];
    for (name, family) in families {
        for meter in METERS {
            for &kg in &wheels {
                let mut trips = family.rides(kg, count);
                for trip in &mut trips {
                    trip.meter = meter;
                }
                let without = ridden(family, &trips, None);
                for (what, memory) in [
                    ("true", 1.25 * kg),
                    ("high", (3.0 * kg).max(40.0)),
                    ("low", (0.5 * kg).max(2.5)),
                ] {
                    let with = ridden(family, &trips, Some(memory));
                    let worst =
                        |all: &[Came], of: fn(&Came) -> f64| all.iter().map(of).fold(0.0, f64::max);
                    let mean = |all: &[Came], of: fn(&Came) -> f64| {
                        all.iter().map(of).sum::<f64>() / all.len() as f64
                    };
                    let above = |all: &[Came]| all.iter().filter(|came| came.most > 85.0).count();
                    let pairs = || without.iter().zip(&with);
                    let larger = pairs().filter(|(a, b)| b.most > a.most + 5.0).count();
                    let new = pairs()
                        .filter(|(a, b)| b.most > 85.0 && b.most > a.most + 5.0)
                        .count();
                    let up = pairs().map(|(a, b)| b.most - a.most).fold(0.0, f64::max);
                    let later = pairs().map(|(a, b)| b.whole - a.whole).fold(0.0, f64::max);
                    println!(
                        "{name:12} {:10} {kg:3} kg {what:6} n {:3} | most {:4.0} ({:2}) -> {:4.0} ({:2}) larger {larger:2} above85&larger {new:2} up {up:4.0} | whole {:4.1} {:4.1} -> {:4.1} {:4.1} latest +{later:4.1} | gone {:4.1} {:4.1} -> {:4.1} {:4.1}",
                        format!("{:?}", meter.unwrap()),
                        trips.len(),
                        worst(&without, |c| c.most),
                        above(&without),
                        worst(&with, |c| c.most),
                        above(&with),
                        mean(&without, |c| c.whole),
                        worst(&without, |c| c.whole),
                        mean(&with, |c| c.whole),
                        worst(&with, |c| c.whole),
                        mean(&without, |c| c.gone),
                        worst(&without, |c| c.gone),
                        mean(&with, |c| c.gone),
                        worst(&with, |c| c.gone),
                    );
                }
            }
        }
    }
}
