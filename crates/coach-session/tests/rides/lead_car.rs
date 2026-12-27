//! The flag, when the lead car drives away and takes its shelter with it: how much load comes then, on
//! light flywheels, in virtual and in real gears, for one who rides on and for one who goes as hard as he
//! can. At the wheel's true speed, as everything here. Everything is simulated.

use coach_devices::transport::sim::Speedometer;

use super::TELLS;
use super::play::{Kind, Seen, Trip, play_all, takes};
use super::scene::Do;

const FLYWHEELS: [f64; 3] = [5.0, 10.0, 20.0];
const METERS: [Option<Speedometer>; 3] = [TELLS, Some(Speedometer::Late(1)), None];
/// Where he is when the flag drops.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Spot {
    /// Among the others, with about what the field takes.
    Bunch,
    /// Right behind the car, where he has gone with much more than that.
    Bumper,
}

impl Spot {
    /// What he gives before, in watts.
    fn watts(self) -> f64 {
        match self {
            Self::Bunch => 140.0,
            Self::Bumper => 250.0,
        }
    }
}
/// When he goes, in seconds from the flag, and for how long.
const GOES: [f64; 3] = [-1.0, 0.0, 1.5];
const GOES_OFTEN: [f64; 12] = [
    -4.0, -3.0, -2.0, -1.5, -1.0, -0.5, 0.0, 0.5, 1.0, 1.5, 2.0, 3.0,
];
const FIELDS: [u64; 3] = [3, 8, 14];
const FEW_FIELDS: [u64; 2] = [3, 14];
const FOR_S: f64 = 10.0;

/// A roll-out of 500 m on a level loop among so many others.
fn trip(kind: Kind, flywheel: f64, meter: Option<Speedometer>, riders: u64, watts: f64) -> Trip {
    let mut trip = Trip::new(kind, 0.0, watts, flywheel);
    trip.course = vec![(5000.0, 0.0)];
    trip.loop_after = Some(500);
    trip.meter = meter;
    (trip.standing, trip.seconds, trip.seed) = (true, 92.0, riders);
    trip
}

/// The most by which one order raises the load between two moments, and the most by which it is more than
/// two seconds before, at the speed that the wheel has then.
fn largest(trip: &Trip, seen: &Seen, from: f64, to: f64) -> (f64, f64) {
    let gain = trip.plant.gain;
    let (mut one, mut two_seconds) = (0.0_f64, 0.0_f64);
    let mut before = None;
    for &(at, load, wheel) in &seen.loads {
        if (from..=to).contains(&at) {
            one = one.max(takes(load, wheel, gain) - takes(before, wheel, gain));
        }
        before = load;
    }
    let held = |at: f64| {
        let load = seen.loads.iter().rev().find(|(then, ..)| *then <= at);
        load.and_then(|load| load.1)
    };
    for look in &seen.looks {
        if (from..=to).contains(&look.at) {
            let now = takes(held(look.at), look.wheel, gain);
            let then = takes(held(look.at - 2.0), look.wheel, gain);
            two_seconds = two_seconds.max(now - then);
        }
    }
    (one, two_seconds)
}

/// How the trainer tells its speed, among how many others, and when he goes.
type Scenes<'a> = (&'a [Option<Speedometer>], &'a [u64], &'a [f64]);

/// The largest order around the flag and the most in two seconds, on these flywheels, for one who gives so
/// many watts from about the flag on; and how slowly his legs turn at the slowest.
fn at_the_flag(
    kind: Kind,
    flywheel: f64,
    (spot, watts): (Spot, f64),
    (meters, fields, goes_at): Scenes<'_>,
) -> [f64; 3] {
    let mut calm = Vec::new();
    for meter in meters {
        for riders in fields {
            calm.push(trip(kind, flywheel, *meter, *riders, spot.watts()));
        }
    }
    let flags: Vec<f64> = play_all(&calm)
        .iter()
        .map(|(seen, _)| seen.began.expect("no flag"))
        .collect();
    let mut trips = Vec::new();
    for (calm, flag) in calm.iter().zip(&flags) {
        for goes in goes_at {
            let mut trip = calm.clone();
            trip = trip.act(flag + goes, Do::Push(watts));
            trip = trip.act(flag + goes + FOR_S, Do::Push(150.0));
            trips.push(trip);
        }
    }
    let mut most = [0.0_f64, 0.0, 200.0];
    for ((seen, _), trip) in play_all(&trips).iter().zip(&trips) {
        let flag = seen.began.expect("no flag");
        let (one, two) = largest(trip, seen, flag - 1.0, flag + 15.0);
        let after = seen
            .looks
            .iter()
            .filter(|look| (flag..flag + 20.0).contains(&look.at));
        let slowest = after.map(|look| look.cadence).fold(200.0, f64::min);
        most = [most[0].max(one), most[1].max(two), most[2].min(slowest)];
    }
    most
}

/// The most that an order and two seconds may bring at the flag, in watts, on any of the flywheels: with
/// what gears, where he is, what he gives. The road's load is bounded by 60 W at once and 60 W a second,
/// at the speed that is known of the wheel. What is above that is a wheel that is faster than was told,
/// or by the time it is felt; it was no less before there was a car (in brackets, by the scenes of
/// `show_the_flag`, as the others here).
const AT_THE_FLAG: [(Kind, Spot, f64, f64, f64); 12] = [
    // 21 and 28 W (20 and 21).
    (Kind::RaceVirtual, Spot::Bunch, 150.0, 30.0, 40.0),
    // 69 and 168 W (69 and 179).
    (Kind::RaceVirtual, Spot::Bunch, 300.0, 75.0, 180.0),
    // 76 and 203 W (80 and 200).
    (Kind::RaceVirtual, Spot::Bunch, 1200.0, 90.0, 215.0),
    // 61 and 155 W (61 and 130): the shelter of the car goes over some seconds, under the bound.
    (Kind::RaceVirtual, Spot::Bumper, 150.0, 66.0, 170.0),
    // 61 and 169 W (62 and 147).
    (Kind::RaceVirtual, Spot::Bumper, 300.0, 70.0, 190.0),
    // 80 and 246 W (149 and 307).
    (Kind::RaceVirtual, Spot::Bumper, 1200.0, 95.0, 260.0),
    // 17 and 20 W (17 and 17).
    (Kind::RaceReal, Spot::Bunch, 150.0, 25.0, 30.0),
    // 90 and 185 W (131 and 175).
    (Kind::RaceReal, Spot::Bunch, 300.0, 100.0, 195.0),
    // 163 and 326 W (212 and 410).
    (Kind::RaceReal, Spot::Bunch, 1200.0, 175.0, 340.0),
    // 70 and 160 W (63 and 137).
    (Kind::RaceReal, Spot::Bumper, 150.0, 75.0, 170.0),
    // 74 and 171 W (67 and 174).
    (Kind::RaceReal, Spot::Bumper, 300.0, 83.0, 190.0),
    // 72 and 322 W (212 and 512).
    (Kind::RaceReal, Spot::Bumper, 1200.0, 80.0, 335.0),
];

/// The car takes a large shelter away at the flag, and the load it leaves comes as any other load: under
/// the bound, whoever goes when, from right behind the car as from the bunch.
#[test]
fn the_car_that_leaves_brings_no_blow() {
    for (kind, spot, watts, at_once, in_two_seconds) in AT_THE_FLAG {
        for flywheel in FLYWHEELS {
            // Without a told speed the wheel is taken to be faster, and the orders are smaller.
            let scenes = (&METERS[..2], &FEW_FIELDS[..], &GOES[..]);
            let [one, two, _] = at_the_flag(kind, flywheel, (spot, watts), scenes);
            let of = format!("{kind:?}, {spot:?}, {watts} W, {flywheel} kg: {one:.0}, {two:.0} W");
            assert!(one < at_once && two < in_two_seconds, "{of}");
        }
    }
}

/// For whoever wants to see it.
#[test]
#[ignore = "prints a table, checks nothing"]
fn show_the_flag() {
    println!("| Gears | Where | Flywheel | 150 W | 300 W | 1200 W |\n|---|---|---|---|---|---|");
    for kind in [Kind::RaceVirtual, Kind::RaceReal] {
        for spot in [Spot::Bunch, Spot::Bumper] {
            for flywheel in FLYWHEELS {
                let cells = [150.0, 300.0, 1200.0].map(|watts| {
                    let scenes = (&METERS[..], &FIELDS[..], &GOES_OFTEN[..]);
                    let [one, two, slowest] = at_the_flag(kind, flywheel, (spot, watts), scenes);
                    format!("{one:.0} / {two:.0}, {slowest:.0} rpm")
                });
                println!(
                    "| {kind:?} | {spot:?} | {flywheel} kg | {} |",
                    cells.join(" | ")
                );
            }
        }
    }
}

/// A lap, the first stretch first: it ends level, down 10 %, down 10 % and level, up 12 %, down 3 %.
fn laps() -> Vec<(&'static str, Vec<(f64, f32)>)> {
    let closed = |first: f32, last: &[f32]| {
        let up = |metres: f64, percent: f32| metres * (f64::from(percent) / 100.0).atan().sin();
        let end: f64 = last.iter().map(|percent| up(100.0, *percent)).sum();
        let rest = (-(end + up(500.0, first)) / 4000.0).asin().tan() * 100.0;
        let mut course = vec![(500.0, first), (4000.0, rest as f32)];
        course.extend(last.iter().map(|percent| (100.0, *percent)));
        course
    };
    vec![
        ("level", vec![(5000.0, 0.0)]),
        (
            "down 10 %, then 2",
            closed(-0.5, &[-10.2, -9.7, -8.0, -2.1, 2.1]),
        ),
        ("down 3, 10, 7", closed(1.3, &[-3.3, -10.3, -6.6, 1.4, 2.0])),
        ("up 7 to 12 %", closed(3.1, &[7.4, 11.3, 11.9, 9.6, 6.4])),
        ("down 3 %", closed(0.0, &[-3.0; 5])),
    ]
}

/// A rider: what he is called, what he gives, and what he does when, in seconds from his first stroke on.
type Rider = (&'static str, f64, Vec<(f64, Do)>);

fn riders() -> Vec<Rider> {
    vec![
        ("evenly", 140.0, vec![]),
        ("weakly", 60.0, vec![]),
        ("hard", 300.0, vec![]),
        (
            "sprints from the grid",
            1200.0,
            vec![(10.0, Do::Push(150.0))],
        ),
        ("stops", 170.0, vec![(30.0, Do::Rest), (60.0, Do::Ride)]),
        (
            "rests shortly",
            170.0,
            vec![(40.0, Do::Rest), (44.0, Do::Ride)],
        ),
    ]
}

/// On what trainers: flywheels, how they tell their speed, among how many others, and the real gear.
type Trainers<'a> = (&'a [f64], &'a [Option<Speedometer>], &'a [u64], &'a [f64]);

/// The largest order, the most in two seconds, and the longest time against nothing, in a whole ride.
fn whole_ride(
    kind: Kind,
    lap: &[(f64, f32)],
    (_, watts, acts): &Rider,
    (flywheels, meters, fields, developments): Trainers<'_>,
) -> [f64; 3] {
    let mut trips = Vec::new();
    for flywheel in flywheels {
        for meter in meters {
            for riders in fields {
                for development in developments {
                    let mut trip = trip(kind, *flywheel, *meter, *riders, *watts);
                    trip.course = lap.to_vec();
                    trip.plant.development = *development;
                    trip.seconds = 200.0;
                    trips.push(trip.acts(0.0, acts));
                }
            }
        }
    }
    let mut most = [0.0_f64; 3];
    for ((seen, verdict), trip) in play_all(&trips).iter().zip(&trips) {
        let (one, two) = largest(trip, seen, 0.0, trip.seconds);
        for (most, this) in most.iter_mut().zip([one, two, verdict.gone.0]) {
            *most = most.max(this);
        }
    }
    most
}

/// Whatever he does from the grid on, behind the car, at the flag and after it, on the level, down 10 % and
/// up 12 % to the line: in virtual gears no order is larger than the bound lets any load be. In real ones a
/// slope has its own pace, 2 % a second, which is harsh on a wheel that is fast by then: that is known and
/// open, and was so before there was a car (in brackets).
#[test]
fn whatever_he_does_behind_the_car_no_order_is_larger() {
    let (roads, riders) = (laps(), riders());
    let light = (&[5.0, 20.0][..], &METERS[..2], &[8][..], &[7.63][..]);
    for road in [0, 1, 3] {
        for (number, rider) in riders.iter().enumerate() {
            let (name, lap) = &roads[road];
            let of = |[one, two, _]: [f64; 3]| format!("{name}, {}: {one:.0}, {two:.0} W", rider.0);
            let found = whole_ride(Kind::RaceVirtual, lap, rider, light);
            assert!(
                found[0] < 75.0 && found[1] < 230.0,
                "virtual, {}",
                of(found)
            );
            let most = match (road, number) {
                // Down the hill and out of it: 308 (308).
                (1, _) => 320.0,
                // Who gives 1200 W from the standstill: 403 to 424 (424 to 466).
                (_, 3) => 440.0,
                // Who gives 300 W from the standstill: 187 to 195 (122 to 195).
                (_, 2) => 205.0,
                // 105 (96).
                _ => 115.0,
            };
            let found = whole_ride(Kind::RaceReal, lap, rider, light);
            assert!(found[0] < most, "real, {}", of(found));
        }
    }
}

/// Where the trainer tells no speed and has 34 teeth on 14, the gear is learned from the air that comes back
/// as the car leaves, and the new road is told at a wheel that is faster than was thought: 84 to 93 W, for
/// 61 W before there was a car.
#[test]
#[ignore = "open: with no speed told, on a lap that ends down 3 %"]
fn a_gear_that_is_learned_as_the_car_leaves_is_no_blow() {
    let lap = &laps()[4].1;
    let untold = (&[10.0, 20.0][..], &METERS[2..], &[8][..], &[5.19][..]);
    for rider in [0, 3] {
        let [one, ..] = whole_ride(Kind::RaceVirtual, lap, &riders()[rider], untold);
        assert!(one < 70.0, "{}: {one:.0} W", riders()[rider].0);
    }
}

/// For whoever wants to see it.
#[test]
#[ignore = "prints a table, checks nothing"]
fn show_whole_rides() {
    let all = (&FLYWHEELS[..], &METERS[..], &FIELDS[..], &[7.63, 5.19][..]);
    println!(
        "| Gears | Lap ends | Rider | One order | In 2 s | Against nothing |\n|---|---|---|---|---|---|"
    );
    for kind in [Kind::RaceVirtual, Kind::RaceReal] {
        for (road, lap) in laps() {
            for rider in riders() {
                let [one, two, gone] = whole_ride(kind, &lap, &rider, all);
                let name = rider.0;
                println!("| {kind:?} | {road} | {name} | {one:.0} W | {two:.0} W | {gone:.0} s |");
            }
        }
    }
}
