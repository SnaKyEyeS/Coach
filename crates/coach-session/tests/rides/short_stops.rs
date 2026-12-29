//! What an order comes to after a stop of some seconds on the lightest wheels, through the whole chain (issue 89), and
//! what it hangs on: whether the trainer has told of a wheel that stands before he set it off.

use coach_devices::transport::sim::Speedometer;

use super::TELLS;
use super::play::{Trip, play_all};
use super::scene::Do;
use super::second::{most_until_the_next_from, whole_after};
use super::stops::stop;

/// The figures of `docs/load-safety.md`:
/// `EACH=200 FIRST=0 WHEELS=3,4,5,7,10,20,62 cargo test -p coach-session --test rides after_a_short_stop -- --ignored --nocapture`
#[test]
#[ignore = "figures only: 407 W on 4 kg after 8 s if he sets off within a second of opening the ride, 142 if he waits"]
fn how_much_an_order_comes_to_after_a_short_stop() {
    let read = |name: &str, or: &str| std::env::var(name).unwrap_or(or.to_owned());
    let list = |name: &str, or: &str| -> Vec<f64> {
        let read = read(name, or);
        read.split(',').map(|one| one.parse().unwrap()).collect()
    };
    let each: u32 = read("EACH", "200").parse().unwrap();
    let first: u32 = read("FIRST", "0").parse().unwrap();
    for waits in [1.0, 6.0] {
        for flywheel in list("WHEELS", "3,4,5,7,10,20,62") {
            for long in list("LONG", "6,8,60") {
                for meter in [TELLS, Some(Speedometer::Late(1))] {
                    let trips = (first..first + each).map(|number| Trip {
                        waits,
                        ..stop(number, flywheel, meter, (long, true))
                    });
                    let trips: Vec<Trip> = trips.collect();
                    let done = play_all(&trips);
                    let came = done.iter().zip(&trips).map(|((seen, _), trip)| {
                        let goes_on = trip.acts.iter().find(|(_, what)| *what == Do::Ride);
                        let on = goes_on.map_or(0.0, |(at, _)| *at);
                        let whole = whole_after(trip, seen, on).min(trip.seconds - on);
                        (most_until_the_next_from(seen, on).0, whole)
                    });
                    let came: Vec<(f64, f64)> = came.collect();
                    let most = came.iter().map(|(most, _)| *most).fold(0.0, f64::max);
                    let above = came.iter().filter(|(most, _)| *most > 85.0).count();
                    let whole = came.iter().map(|(_, whole)| whole).sum::<f64>() / f64::from(each);
                    println!(
                        "waits {waits} s, {flywheel:2} kg, {long:2} s, {meter:?}: {most:3.0} W, above 85 {above:2} of {each}, load after {whole:4.1} s"
                    );
                }
            }
        }
    }
}
