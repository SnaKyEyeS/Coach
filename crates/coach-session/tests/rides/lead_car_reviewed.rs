//! What the independent reviewer of the lead car tried on 2026-12-27: anything at all around the flag, for
//! riders in the bunch and right behind the car. At the wheel's true speed. Everything is simulated.

use coach_devices::transport::sim::Speedometer;
use coach_session::RideCommand::{Pause, Resume, Shift};

use super::play::{Kind, Seen, Trip, play_all, takes};
use super::scene::Do;
use super::{TELLS, press};

const LATE: Option<Speedometer> = Some(Speedometer::Late(1));

/// Chance that can be repeated: SplitMix64.
struct Dice(u64);

impl Dice {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn of<T: Clone>(&mut self, things: &[T]) -> T {
        things[(self.next() % things.len() as u64) as usize].clone()
    }
}

/// A loop that begins and ends with 700 m of these slopes, in percent, 500 of them neutral.
fn trip(kind: Kind, (first, last): (f32, f32), flywheel: f64, watts: f64, riders: u64) -> Trip {
    let up = |metres: f64, percent: f32| metres * (f64::from(percent) / 100.0).atan().sin();
    let rest = (-(up(700.0, last) + up(700.0, first)) / 5000.0)
        .asin()
        .tan()
        * 100.0;
    let mut trip = Trip::new(kind, 0.0, watts, flywheel);
    trip.course = vec![(700.0, first), (5000.0, rest as f32), (700.0, last)];
    trip.loop_after = Some(500);
    (trip.standing, trip.seconds, trip.seed) = (true, 180.0, riders);
    trip
}

/// A ride, and what happens so many seconds from its flag.
type Calm = (Trip, f64, Vec<(f64, Do)>);

/// The same rides again with what happens around the flag, so many seconds from it.
fn around_the_flag(calm: Vec<Calm>) -> Vec<(Trip, f64)> {
    let trips: Vec<Trip> = calm.iter().map(|(trip, ..)| trip.clone()).collect();
    let flags = play_all(&trips);
    let with = calm
        .into_iter()
        .zip(&flags)
        .map(|((trip, at, acts), done)| {
            let flag = done.0.began.expect("no flag");
            let mut trip = trip.acts(flag + at, &acts);
            trip.seconds = flag + 32.0;
            (trip, flag)
        });
    with.collect()
}

/// The largest order from eight seconds before the flag to half a minute after it.
fn largest(trip: &Trip, seen: &Seen, flag: f64) -> f64 {
    let gain = trip.plant.gain;
    let (mut one, mut before) = (0.0_f64, None);
    for &(at, load, wheel) in &seen.loads {
        if (flag - 8.0..flag + 30.0).contains(&at) {
            one = one.max(takes(load, wheel, gain) - takes(before, wheel, gain));
        }
        before = load;
    }
    one
}

/// He clips out and in again, pauses, sprints or shifts, the trainer reconnects or says nothing for a while,
/// or another app has it, at any moment from six seconds before the flag to five after it; with 140 W among
/// the others, or with 250 and 350 W at the bumper; on the level, up and down across the line; with 50 and 34
/// teeth. In virtual gears no order is larger than any other load may bring on such a flywheel: a light one
/// that is told late is the known open point. The code before the car brought 77 W in one of these on 20 kg.
#[test]
fn whatever_happens_as_the_car_leaves_is_no_blow() {
    for (flywheel, most) in [(5.0, 150.0), (10.0, 90.0), (20.0, 75.0), (62.0, 70.0)] {
        let scenes = (0..50_u64).map(|id| {
            let mut dice = Dice(id * 7919 + flywheel as u64);
            let slopes = (
                dice.of(&[0.0, 0.0, -3.0, 3.0, 6.0, -6.0]),
                dice.of(&[0.0, 0.0, -3.0, 3.0, -6.0]),
            );
            let (watts, riders) = (dice.of(&[140.0, 250.0, 350.0]), dice.of(&[1, 3, 8, 14, 20]));
            let mut trip = trip(Kind::RaceVirtual, slopes, flywheel, watts, riders);
            trip.meter = dice.of(&[TELLS, LATE, None]);
            trip.plant.development = dice.of(&[7.63, 5.19]);
            let long = dice.of(&[1.0, 2.0, 4.0, 8.0]);
            let acts = match dice.next() % 8 {
                0 | 1 => vec![(0.0, Do::Rest), (long, Do::Ride)],
                2 => vec![
                    (0.0, press(Pause)),
                    (0.0, Do::Rest),
                    (long, press(Resume)),
                    (long, Do::Ride),
                ],
                3 => vec![(0.0, Do::Drop), (long, Do::Back)],
                4 => vec![(0.0, Do::Silent(true)), (long, Do::Silent(false))],
                5 => vec![(0.0, Do::Push(1200.0)), (8.0, Do::Ride)],
                6 => vec![(0.0, press(Shift(3)))],
                _ => vec![(0.0, Do::Take { says: true }), (long, Do::LetGo)],
            };
            let at = dice.of(&[-6.0, -4.0, -2.0, -1.0, 0.0, 0.5, 1.0, 2.0, 3.0, 5.0]);
            (trip, at, acts)
        });
        let trips = around_the_flag(scenes.collect());
        let only: Vec<Trip> = trips.iter().map(|(trip, _)| trip.clone()).collect();
        for (id, ((seen, _), (trip, flag))) in play_all(&only).iter().zip(&trips).enumerate() {
            let one = largest(trip, seen, *flag);
            assert!(one < most, "{flywheel} kg, scene {id}: {one:.0} W");
        }
    }
}

/// With REAL gears a hill right after the start comes to a wheel that the car's shelter has made faster: its
/// own 2 % a second is more watts then. For 350 W at the bumper on the level and 6 % from the line on: 284 W
/// in one order on average, where it was 219 behind riders before there was a car.
#[test]
#[ignore = "open: 2 % a second on a fast wheel, and behind a car it is faster"]
fn a_hill_after_the_flag_is_no_harder_for_who_was_behind_the_car() {
    let mut trips = Vec::new();
    for flywheel in [5.0, 20.0, 62.0] {
        for riders in [3, 8, 14] {
            for meter in [TELLS, None] {
                let mut trip = trip(Kind::RaceReal, (6.0, 0.0), flywheel, 350.0, riders);
                trip.meter = meter;
                trips.push((trip, 0.0, vec![]));
            }
        }
    }
    let trips = around_the_flag(trips);
    let only: Vec<Trip> = trips.iter().map(|(trip, _)| trip.clone()).collect();
    let orders = play_all(&only);
    let orders = orders
        .iter()
        .zip(&trips)
        .map(|((seen, _), (trip, flag))| largest(trip, seen, *flag));
    let orders: Vec<f64> = orders.collect();
    let mean = orders.iter().sum::<f64>() / orders.len() as f64;
    assert!(mean < 220.0, "{mean:.0} W, {orders:.0?}");
}

/// Who rides at the bumper with 300 W takes a foot out as the car leaves and clips in again one to four
/// seconds later: its air has come back meanwhile. The most in one order.
fn clipping_in_again(flywheel: f64, meter: Option<Speedometer>) -> f64 {
    let mut calm = Vec::new();
    for riders in [2, 8, 14] {
        for first in [0.0, -6.0] {
            for at in [-1.0, 1.0, 3.0] {
                for long in [1.0, 2.0, 4.0] {
                    let slopes = (first, 0.0);
                    let mut trip = trip(Kind::RaceVirtual, slopes, flywheel, 300.0, riders);
                    trip.meter = meter;
                    trip.seconds = 100.0;
                    calm.push((trip, at, vec![(0.0, Do::Rest), (long, Do::Ride)]));
                }
            }
        }
    }
    let trips = around_the_flag(calm);
    let only: Vec<Trip> = trips.iter().map(|(trip, _)| trip.clone()).collect();
    let done = play_all(&only);
    let orders = done
        .iter()
        .zip(&trips)
        .map(|((seen, _), (trip, flag))| largest(trip, seen, *flag));
    orders.fold(0.0, f64::max)
}

/// On any trainer that tells its speed as it is, and on one of 20 kg or more that tells it a second late.
#[test]
fn clipping_in_again_as_the_car_leaves_is_no_blow() {
    for (flywheel, meter) in [
        (5.0, TELLS),
        (10.0, TELLS),
        (20.0, TELLS),
        (62.0, TELLS),
        (20.0, LATE),
        (62.0, LATE),
    ] {
        let one = clipping_in_again(flywheel, meter);
        assert!(one < 90.0, "{flywheel} kg, {meter:?}: {one:.0} W");
    }
}

/// On a light one that tells it late it is one: up to 445 W on 5 kg and 194 on 10. As large as before there
/// was a car, but more often: 44 and 22 of 350 such scenes over 100 W, for 25 and 5.
#[test]
#[ignore = "open: a light flywheel whose speed is told a second late"]
fn clipping_in_again_as_the_car_leaves_is_no_blow_on_a_light_wheel_told_late() {
    for flywheel in [5.0, 10.0] {
        let one = clipping_in_again(flywheel, LATE);
        assert!(one < 90.0, "{flywheel} kg: {one:.0} W");
    }
}
