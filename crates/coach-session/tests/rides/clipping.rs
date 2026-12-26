//! Clipping in: a turn or two, his foot out of the pedal for a second or three, and off again, before anything is
//! known of the real gear. Nothing is stated. From a review of 2026-12-26.
//!
//! The last two speeds that were told are those of a wheel that ran out then. They say nothing of how it goes off
//! when he pushes again. As long as they were asked, a light wheel was taken for one that stays slow, and the wind
//! came for that speed.

use coach_devices::transport::sim::Speedometer;

use super::play::{Kind, Trip};
use super::scene::Do;
use super::{TELLS, worst};

const LATE: Option<Speedometer> = Some(Speedometer::Late(1));

/// Twenty seconds of a person from a standstill, in his own gear, a middle one and the hardest, with 50 teeth on 14
/// and on 11.
fn clipping_in(slope: f32, flywheel: f64, meter: Option<Speedometer>) -> Vec<Trip> {
    let mut trips = Vec::new();
    for rests in [0.8, 2.0, 3.1] {
        for long in [1.0, 3.5, 6.0] {
            for (n, stays) in (1..).zip([None, Some(3), Some(9)]) {
                for development in [7.5, 9.545] {
                    let mut trip = Trip::new(Kind::Virtual, slope, 200.0, flywheel);
                    (trip.meter, trip.plant.development) = (meter, development);
                    (trip.standing, trip.seconds) = (true, 20.0);
                    (trip.holds, trip.wobbles) = (Some((85.0, 320.0)), 3.0);
                    (trip.stays, trip.seed) = (stays, 31 * n + 5);
                    trip.acts = vec![(rests, Do::Rest), (rests + long, Do::Ride)];
                    trips.push(trip);
                }
            }
        }
    }
    trips
}

/// In 288 such starts of the review it was up to 176 W in one order on 5 kg, and with a speed that is told a second
/// late 417 W on 5 kg and 194 on 10.
#[test]
fn clipping_in_is_no_blow() {
    for meter in [TELLS, LATE] {
        for flywheel in [62.0, 20.0, 10.0, 5.0] {
            for slope in [0.0, -3.0] {
                let worst = worst(&clipping_in(slope, flywheel, meter), 0.0);
                let of = format!("{meter:?}, {flywheel} kg, {slope} %: {worst}");
                assert!(worst.one.0 < 80.0, "{of}");
                // Nor is it against nothing for much longer than any start.
                assert!(worst.gone.0 < 8.0, "{of}");
            }
        }
    }
}
