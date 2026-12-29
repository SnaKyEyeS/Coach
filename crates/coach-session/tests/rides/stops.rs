//! **After no stop is an order worse than before the weight of the flywheel was learned**, through the real session,
//! control and simulated trainer. Three rounds of that change assumed something of legs that begin again (how much they
//! give, how fast they turn), and each was refuted by legs that did otherwise. So these legs go off at anything
//! from 60 to 150 rpm in any gear, and what is asked is only that it is no worse than it was.
//!
//! The same with many more stops, and with the code of before beside that of now, is in `coach-core`,
//! `gears/tests/flywheel/stops.rs`. Here what was before is a table.

use coach_devices::transport::sim::Speedometer;
use coach_session::RideCommand::{Pause, Resume, Shift};

use super::play::{Kind, Trip, play_all};
use super::scene::Do;
use super::second::most_until_the_next_from;
use super::{TELLS, press};

const FLYWHEELS: [f64; 10] = [3.0, 4.0, 5.0, 6.0, 7.0, 10.0, 14.0, 20.0, 35.0, 62.0];
const METERS: [Option<Speedometer>; 4] = [
    TELLS,
    Some(Speedometer::Late(1)),
    Some(Speedometer::Late(2)),
    None,
];
/// Seconds of the stop, and whether the bicycle's own gear is known by then.
const STOPS: [(f64, bool); 6] = [
    (6.0, true),
    (6.0, false),
    (8.0, true),
    (8.0, false),
    (60.0, true),
    (60.0, false),
];
/// So many stops in each of these cells.
const EACH: u32 = 8;

/// One of them: on -7 to 5 %, in any gear from the easiest to the hardest, and off again at 60 to 150 rpm with 250 to
/// 700 W. Neighbours have nothing in common.
pub(super) fn stop(
    number: u32,
    flywheel: f64,
    meter: Option<Speedometer>,
    (long, is_known): (f64, bool),
) -> Trip {
    let of = |step: u32, count: u32| f64::from(number * step % count) / f64::from(count - 1);
    let mut trip = Trip::new(
        Kind::Virtual,
        (-7.0 + 12.0 * of(29, 97)) as f32,
        200.0,
        flywheel,
    );
    (trip.meter, trip.standing) = (meter, true);
    trip.plant.development = [7.5, 5.1, 9.545, 10.7][(number % 4) as usize];
    trip.plant.fastest = 170.0;
    (trip.holds, trip.wobbles) = (Some((82.0, 300.0)), 3.0);
    trip.stays = Some(0);
    let gear = [15, 9, 12, 14, 4, 15, 13, 0, 11, 7][(number * 7 % 10) as usize];
    let rides = if is_known { 50.0 } else { 5.0 } + 5.0 * of(41, 89);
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
    trip.then = vec![(
        rides + 1.0,
        (60.0 + 90.0 * of(37, 101), 250.0 + 450.0 * of(53, 103)),
    )];
    trip.seconds = on + 12.0;
    trip
}

/// The most that an order comes to until the next one after such stops, a line for each flywheel and meter, a figure
/// for each of [`STOPS`].
fn measured() -> Vec<[f64; 6]> {
    let mut trips = Vec::new();
    for flywheel in FLYWHEELS {
        for meter in METERS {
            for kind in STOPS {
                let first = trips.len() as u32;
                trips.extend((first..first + EACH).map(|n| stop(n, flywheel, meter, kind)));
            }
        }
    }
    let done = play_all(&trips);
    let most = done.iter().zip(&trips).map(|((seen, _), trip)| {
        let goes_on = trip.acts.iter().find(|(_, what)| *what == Do::Ride);
        most_until_the_next_from(seen, goes_on.map_or(0.0, |(at, _)| *at)).0
    });
    let most: Vec<f64> = most.collect();
    let cells: Vec<f64> = most
        .chunks(EACH as usize)
        .map(|cell| cell.iter().copied().fold(0.0, f64::max))
        .collect();
    cells.as_chunks::<6>().0.to_vec()
}

/// What the code of before made of these very stops (`724703e`), made by this file in a checkout of it:
/// `PRINT_STOPS=1 cargo test -p coach-session --test rides after_no_stop -- --nocapture`.
const BEFORE: [[f64; 6]; 40] = [
    [61.0, 58.0, 63.0, 55.0, 55.0, 46.0],
    [63.0, 63.0, 51.0, 63.0, 56.0, 47.0],
    [80.0, 63.0, 58.0, 55.0, 57.0, 54.0],
    [49.0, 76.0, 62.0, 50.0, 61.0, 53.0],
    [77.0, 60.0, 302.0, 60.0, 59.0, 48.0],
    [69.0, 61.0, 60.0, 66.0, 56.0, 52.0],
    [99.0, 65.0, 61.0, 176.0, 57.0, 53.0],
    [59.0, 56.0, 61.0, 53.0, 57.0, 58.0],
    [215.0, 58.0, 359.0, 56.0, 55.0, 49.0],
    [60.0, 60.0, 68.0, 71.0, 50.0, 51.0],
    [258.0, 99.0, 332.0, 88.0, 57.0, 52.0],
    [63.0, 51.0, 51.0, 52.0, 61.0, 50.0],
    [57.0, 61.0, 60.0, 60.0, 57.0, 53.0],
    [349.0, 98.0, 61.0, 57.0, 53.0, 53.0],
    [225.0, 191.0, 97.0, 120.0, 57.0, 57.0],
    [53.0, 54.0, 62.0, 46.0, 101.0, 52.0],
    [87.0, 60.0, 86.0, 57.0, 58.0, 48.0],
    [171.0, 61.0, 157.0, 56.0, 48.0, 51.0],
    [60.0, 86.0, 61.0, 198.0, 56.0, 55.0],
    [58.0, 56.0, 60.0, 57.0, 154.0, 55.0],
    [77.0, 57.0, 93.0, 58.0, 59.0, 54.0],
    [215.0, 60.0, 183.0, 60.0, 56.0, 55.0],
    [280.0, 76.0, 141.0, 106.0, 55.0, 53.0],
    [65.0, 55.0, 55.0, 54.0, 59.0, 54.0],
    [97.0, 58.0, 62.0, 60.0, 58.0, 56.0],
    [163.0, 63.0, 174.0, 61.0, 58.0, 56.0],
    [619.0, 243.0, 179.0, 140.0, 57.0, 53.0],
    [61.0, 57.0, 61.0, 56.0, 57.0, 54.0],
    [62.0, 62.0, 74.0, 59.0, 57.0, 60.0],
    [171.0, 61.0, 136.0, 63.0, 58.0, 57.0],
    [73.0, 68.0, 132.0, 90.0, 56.0, 58.0],
    [56.0, 58.0, 58.0, 54.0, 54.0, 57.0],
    [59.0, 60.0, 76.0, 61.0, 58.0, 49.0],
    [92.0, 60.0, 67.0, 56.0, 62.0, 60.0],
    [70.0, 63.0, 70.0, 154.0, 58.0, 68.0],
    [52.0, 70.0, 76.0, 48.0, 61.0, 49.0],
    [63.0, 53.0, 60.0, 59.0, 58.0, 51.0],
    [70.0, 58.0, 63.0, 57.0, 72.0, 58.0],
    [66.0, 97.0, 67.0, 91.0, 55.0, 63.0],
    [56.0, 55.0, 53.0, 57.0, 53.0, 46.0],
];

#[test]
fn after_no_stop_is_an_order_worse_than_it_was() {
    let now = measured();
    if std::env::var_os("PRINT_STOPS").is_some() {
        println!("{now:.0?}");
    }
    let lines = FLYWHEELS
        .into_iter()
        .flat_map(|kg| METERS.map(|meter| (kg, meter)));
    let mut worse = Vec::new();
    for (((flywheel, meter), before), now) in lines.zip(BEFORE).zip(now) {
        for ((kind, before), now) in STOPS.into_iter().zip(before).zip(now) {
            if now > before + 10.0 {
                worse.push(format!(
                    "{flywheel} kg, {meter:?}, {kind:?}: {before:.0} W before, {now:.0} now"
                ));
            }
        }
    }
    assert!(worse.is_empty(), "{}", worse.join("\n"));
}
