//! Starts from a standstill before anything is known of the real gear: a speed that is told late, and clipping in.
//! From a review of 2026-12-26.

use coach_devices::transport::sim::Speedometer;

use super::play::{Kind, Trip};
use super::scene::Do;
use super::worst;

/// Metres in a turn: 50 teeth on 14, and 50 on 11.
const LARGE: f64 = 7.5;
const HARD: f64 = 9.545;

/// A minute of a person from a standstill, in his own gear, a middle one and the hardest.
pub fn starts(slope: f32, flywheel: f64, real: f64) -> Vec<Trip> {
    let start = |seed: u64, stays| {
        let mut trip = Trip::new(Kind::Virtual, slope, 200.0, flywheel);
        trip.plant.development = real;
        (trip.standing, trip.seconds) = (true, 60.0);
        (trip.holds, trip.wobbles) = (Some((85.0, 320.0)), 3.0);
        (trip.stays, trip.seed) = (stays, 31 * seed + 5);
        trip
    };
    let gears = [None, Some(3), Some(9)];
    (1..).zip(gears).map(|(n, stays)| start(n, stays)).collect()
}

/// 50 teeth on 11, a light trainer that tells its speed a second or two late, and a start down a
/// hill: 406 and 466 W in one order before a single told speed stopped to count and a late one was allowed for.
#[test]
fn a_late_speed_is_no_blow_at_a_start() {
    for late in [1, 2] {
        for flywheel in [20.0, 10.0, 5.0] {
            for slope in [0.0, -4.0] {
                let mut trips = starts(slope, flywheel, HARD);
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

/// A turn or two, his foot out of the pedal for a second or three, and off again: what clipping in looks like. The
/// trainer tells its true speed.
pub fn clipping_in(slope: f32, flywheel: f64, real: f64) -> Vec<Trip> {
    let mut trips = Vec::new();
    for rests in [1.3, 2.0, 3.1, 4.5] {
        for long in [1.0, 2.0, 3.5] {
            for mut trip in starts(slope, flywheel, real) {
                trip.acts = vec![(rests, Do::Rest), (rests + long, Do::Ride)];
                trip.seconds = 20.0;
                trips.push(trip);
            }
        }
    }
    trips
}

/// On 20 kg and more that is no blow, when an order comes.
#[test]
fn clipping_in_is_no_blow_on_a_usual_flywheel() {
    for (flywheel, slope) in [(62.0, 0.0), (62.0, -3.0), (20.0, 0.0), (20.0, -3.0)] {
        for real in [LARGE, HARD] {
            let worst = worst(&clipping_in(slope, flywheel, real), 0.0);
            let of = format!("{flywheel} kg, {slope} %, {real} m: {worst}");
            assert!(worst.one.0 < 80.0, "{of}");
        }
    }
}
