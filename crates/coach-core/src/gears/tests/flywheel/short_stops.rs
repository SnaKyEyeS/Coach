//! Stops of one second to a minute, by the length: what an order comes to until the next one when he goes on, and how
//! soon the load is there (issue 89).
//!
//! What is found here was there before the flywheel's weight was learned and is still: an order that is worked out in his
//! first turns is made for the speed that the wheel has when it arrives. A wheel of 3 to 7 kg is twice as fast by the next
//! order. Where it is known how light it is that is reckoned with, but **on a light wheel it is often not known**, though
//! it was set off from a standstill and the speed is true: see `a_start_teaches_what_a_light_wheel_weighs`.

use super::easier::Chance;
use super::stops::{Came, Known, Stop, ridden};

const WHEELS: [f64; 7] = [3.0, 4.0, 5.0, 7.0, 10.0, 20.0, 62.0];
const LATE: [usize; 3] = [0, 1, 2];
/// Seconds of the stop.
const LONG: [u32; 9] = [1, 2, 3, 4, 6, 8, 12, 20, 60];
/// Gears above the easiest, of sixteen: an easy one, a middle one, the hardest.
const GEARS: [i8; 3] = [3, 9, 15];
const SLOPES: [f32; 4] = [-4.0, 0.0, 4.0, 8.0];

/// One of them. He has ridden for 50 to 55 s, in every other ride from the moment on in which it was opened and else after
/// three seconds on a wheel that stands; he goes off again at 60 to 150 rpm with up to 250 to 700 W.
fn stop(seed: u64, flywheel: f64, late: usize, long: u32, (gear, slope): (i8, f32)) -> Stop {
    let mut chance = Chance(seed.wrapping_mul(0x5851_f42d_4c95_7f2d) ^ 0x1234);
    Stop {
        flywheel,
        slope,
        gear,
        development: [7.5, 5.1, 9.545, 10.7][chance.between(0.0, 4.0) as usize],
        late: Some(late),
        stands: if seed.is_multiple_of(2) { 0 } else { 3 },
        rides: 50 + chance.between(0.0, 6.0) as u32,
        long,
        pauses: chance.one_in(1.5),
        rpm: chance.between(60.0, 150.0),
        strongest: chance.between(250.0, 700.0),
        moment: chance.between(0.0, 20.0) as u32,
    }
}

fn came(stop: Stop) -> Came {
    ridden(stop, Known::ByThisRide, |_, _, _| {}, |_| {})
}

fn roads() -> impl Iterator<Item = (i8, f32)> {
    GEARS
        .into_iter()
        .flat_map(|gear| SLOPES.map(|slope| (gear, slope)))
}

fn worst(all: &[Came]) -> f64 {
    all.iter().map(|came| came.most).fold(0.0, f64::max)
}

fn mean(all: &[Came], of: fn(&Came) -> f64) -> f64 {
    all.iter().map(of).sum::<f64>() / all.len() as f64
}

/// Every wheel on a thread of its own; one that has panicked is missing.
fn on_every_wheel<T: Send>(of: impl Fn(f64) -> T + Sync) -> Vec<T> {
    std::thread::scope(|scope| {
        let of = &of;
        let each = WHEELS.map(|flywheel| scope.spawn(move || of(flywheel)));
        let done = each.into_iter().map(|one| one.join());
        done.filter_map(Result::ok).collect()
    })
}

/// What an order comes to at most until the next one, in watts, in 48 stops of each kind: four on each of twelve roads
/// and gears. For each of [`WHEELS`] a line for each of [`LATE`], a figure for each of [`LONG`]. Made by this file:
/// `PRINT_STOPS=1 cargo test -p coach-core --lib no_short_stop -- --nocapture`. **None of these is a target.** Whoever
/// makes one smaller makes the table anew.
const WORST: [[[f64; 9]; 3]; 7] = [
    [
        [156.0, 83.0, 87.0, 94.0, 206.0, 194.0, 77.0, 67.0, 60.0],
        [69.0, 80.0, 61.0, 95.0, 61.0, 60.0, 59.0, 58.0, 58.0],
        [87.0, 69.0, 76.0, 102.0, 60.0, 60.0, 58.0, 58.0, 58.0],
    ],
    [
        [189.0, 123.0, 83.0, 92.0, 205.0, 114.0, 84.0, 72.0, 60.0],
        [66.0, 68.0, 63.0, 89.0, 60.0, 60.0, 60.0, 59.0, 57.0],
        [76.0, 68.0, 78.0, 68.0, 70.0, 60.0, 60.0, 58.0, 57.0],
    ],
    [
        [135.0, 75.0, 75.0, 75.0, 75.0, 75.0, 75.0, 60.0, 66.0],
        [61.0, 68.0, 74.0, 60.0, 70.0, 60.0, 60.0, 60.0, 59.0],
        [135.0, 64.0, 63.0, 75.0, 60.0, 60.0, 60.0, 59.0, 60.0],
    ],
    [
        [235.0, 74.0, 75.0, 75.0, 75.0, 75.0, 75.0, 63.0, 68.0],
        [60.0, 61.0, 64.0, 63.0, 60.0, 60.0, 63.0, 59.0, 59.0],
        [82.0, 60.0, 64.0, 62.0, 67.0, 60.0, 59.0, 59.0, 59.0],
    ],
    [
        [360.0, 87.0, 86.0, 82.0, 82.0, 68.0, 82.0, 82.0, 133.0],
        [64.0, 62.0, 61.0, 62.0, 61.0, 62.0, 62.0, 61.0, 56.0],
        [466.0, 63.0, 62.0, 61.0, 61.0, 61.0, 62.0, 56.0, 145.0],
    ],
    [
        [73.0, 67.0, 66.0, 70.0, 65.0, 65.0, 81.0, 73.0, 56.0],
        [63.0, 63.0, 63.0, 63.0, 62.0, 62.0, 63.0, 60.0, 56.0],
        [203.0, 85.0, 71.0, 72.0, 66.0, 70.0, 63.0, 61.0, 156.0],
    ],
    [
        [81.0, 66.0, 69.0, 69.0, 71.0, 70.0, 66.0, 67.0, 63.0],
        [80.0, 71.0, 74.0, 73.0, 71.0, 70.0, 69.0, 70.0, 66.0],
        [79.0, 70.0, 74.0, 73.0, 71.0, 70.0, 70.0, 70.0, 71.0],
    ],
];
/// Seconds until nine tenths of the load are there, on average over all lengths, counted to 12 at most.
const WHOLE: [[f64; 3]; 7] = [
    [8.19, 8.91, 9.37],
    [8.09, 8.71, 8.75],
    [8.11, 8.59, 8.67],
    [7.99, 8.34, 8.50],
    [7.65, 8.12, 8.21],
    [7.32, 7.53, 7.63],
    [6.80, 6.84, 6.90],
];

/// **No stop of a second to a minute is worse than it was on 2026-12-29, and the load comes no later.** The second half
/// is there because every cure of the first asks for less, and so costs time.
#[test]
fn no_short_stop_is_worse_and_no_load_comes_later() {
    let found = on_every_wheel(|flywheel| {
        LATE.map(|late| {
            let cells = LONG.map(|long| {
                let each = (0..).zip(roads()).flat_map(|(n, road)| {
                    (0..4).map(move |more| came(stop(4 * n + more, flywheel, late, long, road)))
                });
                each.collect::<Vec<Came>>()
            });
            let whole = mean(&cells.concat(), |came| came.whole);
            (cells.map(|cell| worst(&cell)), whole)
        })
    });
    if std::env::var_os("PRINT_STOPS").is_some() {
        println!(
            "{:.0?}",
            found.iter().map(|it| it.map(|it| it.0)).collect::<Vec<_>>()
        );
        println!(
            "{:.2?}",
            found.iter().map(|it| it.map(|it| it.1)).collect::<Vec<_>>()
        );
    }
    assert_eq!(found.len(), WHEELS.len());
    let mut worse = Vec::new();
    for (wheel, found) in found.iter().enumerate() {
        for (meter, (most, whole)) in found.iter().enumerate() {
            let of = format!("{} kg, {} s late", WHEELS[wheel], LATE[meter]);
            let before = WHOLE[wheel][meter];
            if *whole > before + 0.1 {
                worse.push(format!(
                    "{of}: the load after {before:.2} s before, {whole:.2} now"
                ));
            }
            for (long, (most, before)) in LONG.into_iter().zip(most.iter().zip(WORST[wheel][meter]))
            {
                if *most > before + 10.0 {
                    worse.push(format!(
                        "{of}, {long} s: {before:.0} W before, {most:.0} now"
                    ));
                }
            }
        }
    }
    assert!(worse.is_empty(), "{}", worse.join("\n"));
}

/// The long form: 400 stops in each of 2,268 cells of wheel, lateness, length, gear and slope, a line for each. To hold
/// two forms of the code against each other run it with both and compare the lines; it takes some ten minutes on twenty
/// threads:
/// `EACH=400 cargo test -p coach-core --lib every_short_stop -- --ignored --nocapture`.
#[test]
#[ignore = "figures only: how large an order can be after a short stop, and how soon the load is there"]
fn every_short_stop() {
    let each = std::env::var("EACH")
        .ok()
        .and_then(|each| each.parse().ok());
    let each: u64 = each.unwrap_or(400);
    let lines = on_every_wheel(|flywheel| {
        let mut lines = Vec::new();
        for (late, long) in LATE
            .into_iter()
            .flat_map(|late| LONG.map(|long| (late, long)))
        {
            for road in roads() {
                let all: Vec<Came> = (0..each)
                    .map(|n| came(stop(n, flywheel, late, long, road)))
                    .collect();
                let above = all.iter().filter(|came| came.most > 85.0).count();
                lines.push(format!(
                    "{flywheel:2} kg, {late} s late, {long:2} s, gear {:2}, {:2} %: {:6.1} W, above 85 {above:3}, load after {:5.2} s, against little {:4.2} s",
                    road.0,
                    road.1,
                    worst(&all),
                    mean(&all, |came| came.whole),
                    mean(&all, |came| came.gone),
                ));
            }
        }
        lines
    });
    assert_eq!(lines.len(), WHEELS.len());
    println!("{}", lines.concat().join("\n"));
}

/// He sets the wheel off from a standstill, which the trainer has told for three seconds, and its speed is true: no
/// ride could show more plainly how light it is. After half a minute it is known.
///
/// It is not for a small chainring on the wheels up to 10 kg, nor for a usual one on those of 3 and 4, for two reasons
/// that have nothing to do with the wheel:
///
/// - In his first turn the pedals say 0 W while the wheel is told to move, so what he gave counts from the next order on.
///   A stretch may begin a second before that, and between two readings it is a second *and* the moment that an order
///   comes after its readings: too much by that moment (`flywheel.rs`, `a_start_teaches_whenever_...`).
/// - A told speed is held against the cadence of a second before. The wheel has run off and is slowing down, so with a
///   small chainring, whose gear is not known yet, it seems slower than the legs that drive it and is refused.
#[test]
#[ignore = "open (issues 89 and 91): with 34 teeth in front it is not known on 3 to 10 kg, and on 3 and 4 kg not with 50 either"]
fn a_start_teaches_what_a_light_wheel_weighs() {
    let mut unknown = Vec::new();
    for flywheel in [3.0, 4.0, 5.0, 7.0, 10.0] {
        for development in [5.1, 7.5, 9.545, 10.7] {
            let mut knows = None;
            let stop = Stop {
                development,
                stands: 3,
                rides: 30,
                ..stop(0, flywheel, 0, 2, (9, 0.0))
            };
            ridden(
                stop,
                Known::ByThisRide,
                |gears, _, at| {
                    if at.0 < 33_000 {
                        knows = gears.flywheel.lighter();
                    }
                },
                |_| {},
            );
            if knows.is_none() {
                unknown.push(format!("{flywheel} kg, {development} m a turn"));
            }
        }
    }
    assert!(unknown.is_empty(), "not known:\n{}", unknown.join("\n"));
}

/// One stop from three seconds before he goes on, five times a second, and what each order is made of:
/// `WHEEL=4 LONG=8 GEAR=15 SLOPE=-4 SEED=29 cargo test -p coach-core --lib one_stop -- --ignored --nocapture`.
#[test]
#[ignore = "one stop to look at, second by second"]
fn one_stop_second_by_second() {
    let read = |name: &str, or: f64| {
        let read = std::env::var(name).ok();
        read.and_then(|read| read.parse().ok()).unwrap_or(or)
    };
    let road = (read("GEAR", 15.0) as i8, read("SLOPE", -4.0) as f32);
    let (late, long) = (read("LATE", 0.0) as usize, read("LONG", 8.0) as u32);
    let stop = stop(
        read("SEED", 0.0) as u64,
        read("WHEEL", 4.0),
        late,
        long,
        road,
    );
    println!("{stop:?}");
    let from = f64::from(stop.stands + stop.rides + stop.long) - 3.0;
    let came = ridden(
        stop,
        Known::ByThisRide,
        |gears, on, at| {
            if at.0 as f64 / 1000.0 < from {
                return;
            }
            let mut gears = gears.clone();
            gears.roll_on(at);
            let (cadence, had) = (gears.legs.cadence(at), gears.had(false));
            let span = gears.span(cadence, &had, at);
            println!(
                "  told {:.1?} m/s, believed {:.1?}, {:.0?}, {:?}, {:.2} m a turn, known {}, {:.0?} kg at most",
                gears.wheel.told_now(at),
                gears.wheel.believed(at),
                cadence,
                gears.legs.power(at),
                gears.development(),
                gears.development.is_known(),
                gears.flywheel_at_most(),
            );
            let road = gears.road(on, at);
            println!("  {span:.1?}");
            println!("  order: {} %, wind {}", road.grade.0, road.wind_resistance);
        },
        |now| {
            if now.at >= from && now.since < 6.0 && (now.at * 5.0).fract() < 0.01 {
                println!(
                    "{:5.2} s: {:4.1} m/s, {:3.0} rpm, gives {:3.0} W; takes {:3.0} W, by the order before {:3.0}, the whole road {:4.0}",
                    now.since, now.speed, now.rpm, now.power, now.takes, now.took, now.whole
                );
            }
        },
    );
    println!("{came:.1?}");
}
