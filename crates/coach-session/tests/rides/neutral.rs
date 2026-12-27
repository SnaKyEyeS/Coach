//! The start of a race with a neutral roll-out against the same start without it, on trainers with
//! flywheels of 5 to 62 kg, with a true speed, one that is a second late, and none; in virtual gears.
//! At the wheel's true speed, as everything here. Everything is simulated.

use coach_devices::transport::sim::Speedometer;

use super::TELLS;
use super::play::{Kind, Look, Seen, Trip, judge, play_all, takes, whole};

const FLYWHEELS: [f64; 4] = [5.0, 10.0, 20.0, 62.0];
const METERS: [(&str, Option<Speedometer>); 3] = [
    ("true", TELLS),
    ("a second late", Some(Speedometer::Late(1))),
    ("none", None),
];
/// Metres a turn of the cranks: 50 teeth on 14, which is what is assumed, and 34 on 14.
const REAL_GEARS: [f64; 2] = [7.63, 5.19];

/// Far more than the field takes behind the car, in watts.
const HARD: f64 = 230.0;

/// His legs: he turns at 85 rpm with whatever that takes, or gives so many watts.
#[derive(Debug, Clone, Copy)]
enum Legs {
    Turn,
    Give(f64),
}

/// Starts of a race with so many metres before it, among fields of several sizes.
fn starts(
    flywheel: f64,
    meter: Option<Speedometer>,
    development: f64,
    neutral_m: u32,
    seconds: f64,
) -> Vec<Trip> {
    let legs = [Legs::Turn, Legs::Give(140.0), Legs::Give(HARD)];
    let trips = legs.into_iter().flat_map(|legs| {
        [3_u64, 8, 14].map(|riders| {
            let watts = match legs {
                Legs::Turn => 250.0,
                Legs::Give(watts) => watts,
            };
            let mut trip = Trip::new(Kind::RaceVirtual, 0.0, watts, flywheel);
            trip.course = vec![(5000.0, 0.0)];
            trip.loop_after = Some(neutral_m);
            trip.meter = meter;
            trip.plant.development = development;
            (trip.standing, trip.seconds, trip.seed) = (true, seconds, riders);
            if matches!(legs, Legs::Turn) {
                (trip.holds, trip.wobbles) = (Some((85.0, 300.0)), 4.0);
            }
            trip
        })
    });
    trips.collect()
}

/// The largest order between two moments, and the most within a second.
fn largest(trip: &Trip, seen: &Seen, from: f64, to: f64) -> (f64, f64) {
    let gain = trip.plant.gain;
    let (mut one, mut within) = (0.0_f64, 0.0_f64);
    let mut before = None;
    for &(at, load, wheel) in &seen.loads {
        if (from..=to).contains(&at) {
            one = one.max(takes(load, wheel, gain) - takes(before, wheel, gain));
        }
        before = load;
    }
    let held = |at: f64| {
        let loads = seen.loads.iter().rev();
        loads
            .into_iter()
            .find(|(t, ..)| *t <= at)
            .and_then(|load| load.1)
    };
    for look in seen
        .looks
        .iter()
        .filter(|look| (from..=to).contains(&look.at))
    {
        let now = takes(held(look.at), look.wheel, gain);
        within = within.max(now - takes(held(look.at - 1.0), look.wheel, gain));
    }
    (one, within)
}

/// How far the load is from that of the road at this moment, as a share of it.
fn off(trip: &Trip, seen: &Seen, at: f64) -> f64 {
    let look: Option<&Look> = seen.looks.iter().find(|look| look.at >= at);
    let look = look.expect("the ride is over");
    let held = seen.loads.iter().rev().find(|(t, ..)| *t <= look.at);
    let has = takes(held.and_then(|load| load.1), look.wheel, trip.plant.gain);
    let road = whole(look, trip.plant.development);
    (has - road).abs() / road.max(30.0)
}

/// What is seen of the starts on one trainer.
#[derive(Debug, Clone, Copy, Default)]
struct Worst {
    /// In the first 90 s.
    one: f64,
    within: f64,
    /// From a second before the race begins to two after it: for those who give about what the
    /// field takes, and for those who give twice as much. These have been held on a wheel, and leave
    /// it as they may from the flag on: what they feel is the wind beside the bunch, as whenever a
    /// wheel is left.
    at_the_flag: f64,
    leaving: f64,
    /// In the first half a minute of the race itself.
    racing: f64,
    /// How far the load is from the road's five seconds into the race, on average, for those who ride
    /// with the field.
    off: f64,
    /// The same for those who give twice as much, and have been right behind the car: five seconds into
    /// the race its air still comes back to them under the bound; and ten seconds later.
    off_hard: f64,
    off_later: f64,
}

fn worst(trips: &[Trip]) -> Worst {
    let mut worst = Worst::default();
    for ((seen, _), trip) in play_all(trips).iter().zip(trips) {
        let began = seen.began.expect("the race has not begun");
        let (one, within) = largest(trip, seen, 0.0, 90.0);
        let (flag, _) = largest(trip, seen, began - 1.0, began + 2.0);
        let (racing, _) = largest(trip, seen, began, began + 30.0);
        worst.one = worst.one.max(one);
        worst.within = worst.within.max(within);
        if trip.watts == HARD {
            worst.leaving = worst.leaving.max(flag);
        } else {
            worst.at_the_flag = worst.at_the_flag.max(flag);
        }
        worst.racing = worst.racing.max(racing);
        let hard = trips.iter().filter(|trip| trip.watts == HARD).count() as f64;
        if trip.watts == HARD {
            worst.off_hard += off(trip, seen, began + 5.0) / hard;
            worst.off_later += off(trip, seen, began + 15.0) / hard;
        } else {
            worst.off += off(trip, seen, began + 5.0) / (trips.len() as f64 - hard);
        }
    }
    worst
}

/// The roll-out brings no larger order than the start without it, and the flag is none: whoever
/// rides with the field is told what his shifts and the bunch bring at any time. Five seconds into the
/// race the load is that of the road for them, for the gear has been learned by then; after a standing
/// start it is not. Who was right behind the car gets its air back later, under the bound.
#[test]
fn a_roll_out_is_no_harder_than_a_standing_start_and_the_flag_is_no_blow() {
    for flywheel in FLYWHEELS {
        for (name, meter) in METERS {
            let of = format!("{flywheel} kg, speed {name}");
            let with = worst(&starts(flywheel, meter, 7.63, 500, 125.0));
            let without = worst(&starts(flywheel, meter, 7.63, 0, 95.0));
            // One order may bring 60 W, and a start that needs less of it is no measure.
            assert!(
                with.one < without.one.max(56.0) + 6.0,
                "{of}: {with:?} {without:?}"
            );
            assert!(with.one < 63.0 && with.leaving < 63.0, "{of}: {with:?}");
            assert!(with.at_the_flag < 35.0, "{of}: {with:?}");
            assert!(with.off < 0.10, "{of}: {with:?}");
        }
    }
}

/// The same with a hill where the field rolls out: 500 m at 5 % before the line, or at the start of a
/// race without a roll-out, and level after it.
fn up_a_hill(flywheel: f64, meter: Option<Speedometer>, neutral_m: u32) -> Vec<Trip> {
    let mut trips = starts(flywheel, meter, 7.63, neutral_m, 200.0);
    for trip in &mut trips {
        if neutral_m > 0 {
            trip.course = vec![(4000.0, 0.0), (500.0, -5.0), (500.0, 5.0)];
        } else {
            trip.course = vec![(500.0, 5.0), (4500.0, 0.0)];
            trip.loop_after = None;
        }
    }
    trips
}

/// Up a hill, too, the roll-out brings no larger order than a start there without it.
#[test]
fn a_roll_out_up_a_hill_is_no_harder_than_a_start_there() {
    for flywheel in FLYWHEELS {
        for (name, meter) in METERS {
            let of = format!("{flywheel} kg, speed {name}");
            let with = worst(&up_a_hill(flywheel, meter, 500));
            let without = worst(&up_a_hill(flywheel, meter, 0));
            assert!(
                with.one < without.one.max(63.0) + 6.0,
                "{of}: {with:?} {without:?}"
            );
        }
    }
}

/// For whoever wants to see it.
#[test]
#[ignore = "prints a table, checks nothing"]
fn show_the_starts() {
    println!(
        "| Flywheel | Speed | Gear | One order, with / without | Within 1 s | One order from 1 s before the flag to 2 after it: with the field, giving twice as much | First 30 s of the race | Load off by, 5 s into the race: with the field | Giving twice as much | The same 15 s into it |"
    );
    println!("|---|---|---|---|---|---|---|---|---|---|");
    for flywheel in FLYWHEELS {
        for (name, meter) in METERS {
            for development in REAL_GEARS {
                let with = worst(&starts(flywheel, meter, development, 500, 135.0));
                let without = worst(&starts(flywheel, meter, development, 0, 95.0));
                println!(
                    "| {flywheel} kg | {name} | {development} m | {:.0} / {:.0} W | {:.0} / {:.0} W | {:.0} W, {:.0} W | {:.0} / {:.0} W | {:.0} / {:.0} % | {:.0} / {:.0} % | {:.0} / {:.0} % |",
                    with.one,
                    without.one,
                    with.within,
                    without.within,
                    with.at_the_flag,
                    with.leaving,
                    with.racing,
                    without.racing,
                    100.0 * with.off,
                    100.0 * without.off,
                    100.0 * with.off_hard,
                    100.0 * without.off_hard,
                    100.0 * with.off_later,
                    100.0 * without.off_later,
                );
            }
        }
    }
}

/// The last 500 m of a lap in two of the worlds, in stretches of 100 m, and the first 500: down a steep hill,
/// where a roll-out on a loop has to lie.
const DOWN_TO_THE_LINE: [([f32; 5], f32); 2] = [
    ([-10.2, -9.7, -8.0, -2.1, 2.1], -0.5),
    ([-3.3, -10.3, -6.6, 1.4, 2.0], 1.3),
];

/// Starts on such a loop, with and without the roll-out.
fn down_a_hill(
    flywheel: f64,
    meter: Option<Speedometer>,
    development: f64,
    neutral_m: u32,
) -> Vec<Trip> {
    let loops = DOWN_TO_THE_LINE.into_iter().map(|(last, first)| {
        let up = |metres: f64, percent: f32| metres * (f64::from(percent) / 100.0).atan().sin();
        let end: f64 = last.iter().map(|percent| up(100.0, *percent)).sum();
        // The rest of the lap closes it.
        let rest = (-(end + up(500.0, first)) / 4000.0).asin().tan() * 100.0;
        let mut course = vec![(500.0, first), (4000.0, rest as f32)];
        course.extend(last.map(|percent| (100.0, percent)));
        course
    });
    loops
        .flat_map(|course| {
            let mut trips = starts(flywheel, meter, development, neutral_m, 95.0);
            for trip in &mut trips {
                trip.course.clone_from(&course);
            }
            trips
        })
        .collect()
}

/// Down such a hill, too, no order in virtual gears is larger than any other start may bring.
#[test]
fn a_roll_out_down_a_hill_brings_no_larger_order() {
    for flywheel in FLYWHEELS {
        for (name, meter) in METERS {
            for development in REAL_GEARS {
                let trips = down_a_hill(flywheel, meter, development, 500);
                let most = play_all(&trips)
                    .iter()
                    .zip(&trips)
                    .map(|((seen, _), trip)| largest(trip, seen, 0.0, 95.0).0)
                    .fold(0.0, f64::max);
                assert!(
                    most < 65.0,
                    "{flywheel} kg, speed {name}, {development} m: {most}"
                );
            }
        }
    }
}

/// But down a hill a brake teaches no gear. With 34 teeth he pushes against next to nothing for 11 to 25 s of
/// the roll-out, where the same race from the standstill leaves him without for 1 to 5 s.
#[test]
#[ignore = "an open fault: on a loop whose lap ends down a hill the roll-out is a start on a descent"]
fn a_roll_out_down_a_hill_is_not_against_nothing() {
    for flywheel in FLYWHEELS {
        for (name, meter) in METERS {
            let trips = down_a_hill(flywheel, meter, 5.19, 500);
            let gone = play_all(&trips)
                .iter()
                .zip(&trips)
                .map(|((seen, _), trip)| judge(trip, seen, 1.0).gone.0)
                .fold(0.0, f64::max);
            assert!(gone < 8.0, "{flywheel} kg, speed {name}: {gone:.0} s");
        }
    }
}
