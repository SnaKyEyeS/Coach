//! Rides at random with one thing or another wrong, by the learning of now and that of before.

use super::*;
use crate::flywheel::remembered;

pub(super) fn read(name: &str, or: f64) -> f64 {
    let read = std::env::var(name).ok();
    read.and_then(|read| read.parse().ok()).unwrap_or(or)
}

/// The sensors and what is wrong with them.
pub(super) const ODD: [&str; 25] = [
    "as it should be",
    "10 % too little",
    "10 % too much",
    "whole turns",
    "whole turns, 5 % too little",
    "one leg of two, 50 %",
    "one leg of two, 45 %",
    "one leg, whole turns, 45 %",
    "power a second late",
    "speed a second late",
    "speed two seconds late",
    "moments of their own",
    "moments of their own, whole turns",
    "4 Hz speed",
    "4 Hz speed, whole turns",
    "4 Hz both",
    "jitter and one in ten dropped",
    "the same, whole turns",
    "speed smoothed over 1.5 s",
    "0.62 of the speed",
    "0.6 of the speed",
    "1.3 of the speed",
    "says nothing when it stands",
    "says the last when it stands",
    "a motor down the hill",
];

pub(super) fn odd(mut trip: Trip, which: usize, chance: &mut Chance) -> Trip {
    let own = |chance: &mut Chance, trip: &mut Trip| {
        trip.speed.first = chance.between(0.0, 1.0);
        trip.pedals.first = chance.between(0.0, 1.0);
        trip.orders = (chance.between(0.0, 0.99) * 100.0).round() / 100.0;
    };
    match which {
        1 => trip.shows = 0.9,
        2 => trip.shows = 1.1,
        3 => trip.meter = Pedals::Turns,
        4 => (trip.meter, trip.shows) = (Pedals::Turns, 0.95),
        5 => trip.meter = Pedals::OneLeg(0.5),
        6 => trip.meter = Pedals::OneLeg(0.45),
        7 => trip.meter = Pedals::OneLegTurns(0.45),
        8 => trip.power_late = 1.0,
        9 => trip.late = 1.0,
        10 => trip.late = 2.0,
        11 => own(chance, &mut trip),
        12 => {
            own(chance, &mut trip);
            trip.meter = Pedals::Turns;
        }
        13 | 14 => {
            own(chance, &mut trip);
            trip.speed.every = 0.25;
            if which == 14 {
                trip.meter = Pedals::Turns;
            }
        }
        15 => {
            own(chance, &mut trip);
            (trip.speed.every, trip.pedals.every) = (0.25, 0.25);
        }
        16 | 17 => {
            own(chance, &mut trip);
            (trip.speed.jitter, trip.speed.drops) = (0.4, 10.0);
            (trip.pedals.jitter, trip.pedals.drops) = (0.4, 10.0);
            if which == 17 {
                trip.meter = Pedals::Turns;
            }
        }
        18 => trip.smooth = 1.5,
        19 => trip.tells = 0.62,
        20 => trip.tells = 0.6,
        21 => trip.tells = 1.3,
        22 => trip.standing = Standing::Nothing,
        23 => trip.standing = Standing::Last,
        24 => {
            let at = chance.between(5.0, 40.0);
            trip.motor = Some((at, at + 20.0, chance.between(5.0, 40.0)));
        }
        _ => {}
    }
    if which >= ODD.len() + super::second::MORE.len() {
        return super::third::odd(trip, which - ODD.len() - super::second::MORE.len(), chance);
    }
    if which >= ODD.len() {
        return super::second::odd(trip, which - ODD.len(), chance);
    }
    trip
}

/// A ride with starts, stops of all lengths, stamps, spin-ups with no load, slopes and shifts.
pub(super) fn any(seed: u64, flywheel: f64) -> (Trip, Chance) {
    let mut chance = Chance(seed.wrapping_mul(0xd134_2543_de82_ef95) ^ 0x9e37);
    let mut trip = Trip::new(flywheel);
    trip.seed = seed;
    let one = |chance: &mut Chance, all: &[f64]| {
        all[(chance.between(0.0, all.len() as f64) as usize).min(all.len() - 1)]
    };
    trip.development = one(&mut chance, &[7.5, 7.5, 5.1, 6.2, 9.545, 10.7]);
    trip.gain = one(&mut chance, &[1.0, 1.0, 0.85, 1.15]);
    trip.friction = chance.between(3.0, 10.0);
    trip.lag = chance.between(0.2, 1.0);
    trip.orders = (chance.between(0.02, 0.5) * 100.0).round() / 100.0;
    trip.answers = chance.between(0.03, 0.4);
    let usual = Do::Legs {
        rpm: chance.between(70.0, 100.0),
        most: chance.between(180.0, 380.0),
    };
    let legs = |chance: &mut Chance| match chance.between(0.0, 6.0) as u32 {
        0..=2 => usual,
        3 => Do::Legs {
            rpm: chance.between(40.0, 170.0),
            most: chance.between(200.0, 900.0),
        },
        4 => Do::Stamp(chance.between(300.0, 900.0)),
        _ => Do::Legs {
            rpm: chance.between(85.0, 120.0),
            most: chance.between(250.0, 600.0),
        },
    };
    let mut does = vec![
        (0.0, Do::Shift(-30)),
        (0.0, Do::Shift(chance.between(0.0, 16.0) as i8)),
        (0.0, Do::Slope(chance.between(-8.0, 8.0) as f32)),
    ];
    let mut at = one(&mut chance, &[0.3, 1.0, 3.0, 6.0]) + chance.between(0.0, 1.0);
    for part in 0..4 {
        let how = if part == 0 && chance.one_in(1.5) {
            usual
        } else {
            legs(&mut chance)
        };
        does.push((at, how));
        let is_stamp = matches!(how, Do::Stamp(_)) || chance.one_in(3.0);
        let rides = if chance.one_in(4.0) {
            chance.between(1.0, 6.0)
        } else {
            chance.between(6.0, 30.0)
        };
        if chance.one_in(3.0) {
            let when = at + rides * chance.between(0.3, 0.9);
            does.push((when, Do::Slope(chance.between(-8.0, 8.0) as f32)));
        }
        if chance.one_in(4.0) {
            let when = at + rides * chance.between(0.3, 0.9);
            does.push((when, Do::Shift(chance.between(-6.0, 6.0) as i8)));
        }
        // A stamp in the first second or a few, and then as usual.
        let long = one(&mut chance, &[0.5, 1.0, 2.0, 5.0]);
        if is_stamp && long < rides {
            does.push((at + long, usual));
        }
        at += rides;
        does.push((at, Do::Rest));
        let long = match chance.between(0.0, 3.0) as u32 {
            0 | 1 => chance.between(0.5, 5.0),
            _ => chance.between(5.0, 30.0),
        };
        if long > 1.0 && chance.one_in(2.0) {
            does.push((at + 0.3, Do::Pause));
            does.push((at + long - 0.1, Do::Resume));
        }
        at += long;
    }
    does.push((at, usual));
    does.sort_by(|a, b| a.0.total_cmp(&b.0));
    trip.seconds = at + 15.0;
    trip.does = does;
    (trip, chance)
}

pub(super) fn on_threads<T: Send>(count: u64, of: impl Fn(u64) -> T + Sync) -> Vec<T> {
    let threads = read("THREADS", 12.0) as u64;
    let next = std::sync::atomic::AtomicU64::new(0);
    let mut all: Vec<(u64, T)> = std::thread::scope(|scope| {
        let each: Vec<_> = (0..threads)
            .map(|_| {
                scope.spawn(|| {
                    let mut done = Vec::new();
                    loop {
                        let n = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        if n >= count {
                            return done;
                        }
                        done.push((n, of(n)));
                    }
                })
            })
            .collect();
        each.into_iter()
            .flat_map(|one| one.join().unwrap_or_default())
            .collect()
    });
    all.sort_by_key(|(n, _)| *n);
    all.into_iter().map(|(_, it)| it).collect()
}

/// Old and new, for each odd thing: `KG=62 EACH=2000 FIRST=0`.
#[test]
#[ignore = "figures only"]
fn what_differs_by_what_is_wrong() {
    let (kg, each, first) = (
        read("KG", 62.0),
        read("EACH", 400.0) as u64,
        read("FIRST", 0.0) as u64,
    );
    let only = read("ODD", -1.0);
    for (which, name) in ODD
        .iter()
        .chain(&super::second::MORE)
        .chain(&super::third::RHYTHMS)
        .enumerate()
    {
        if only >= 0.0 && only as usize != which {
            continue;
        }
        let all = on_threads(each, |n| {
            let (trip, mut chance) = any(first + n, kg);
            let trip = odd(trip, which, &mut chance);
            let old = ridden(&trip, Code::Before, None, false, None);
            let new = ridden(&trip, Code::Now, None, true, None);
            (first + n, old, new)
        });
        let count =
            |is: &dyn Fn(&Came, &Came) -> bool| all.iter().filter(|(_, a, b)| is(a, b)).count();
        let light = |came: &Came| came.shown.is_some_and(|kg| kg < 62.0);
        let lightest = |of: fn(&(u64, Came, Came)) -> &Came| {
            all.iter()
                .filter_map(|it| of(it).shown)
                .fold(f64::INFINITY, f64::min)
        };
        let differs = count(&|a, b| a.orders != b.orders);
        let larger = count(&|a, b| b.order > a.order + 5.0);
        let up = all
            .iter()
            .map(|(_, a, b)| b.order - a.order)
            .fold(0.0, f64::max);
        let larger85 = all
            .iter()
            .filter(|(_, a, b)| b.order > 85.0 && b.order > a.order + 5.0)
            .count();
        let gone85 = all
            .iter()
            .filter(|(_, a, b)| a.order > 85.0 && b.order < a.order - 5.0)
            .count();
        let above = |of: fn(&(u64, Came, Came)) -> &Came| {
            all.iter().filter(|it| of(it).order > 85.0).count()
        };
        let most = |of: fn(&(u64, Came, Came)) -> &Came| {
            all.iter().map(|it| of(it).order).fold(0.0, f64::max)
        };
        let meets = all
            .iter()
            .map(|(_, a, b)| b.feels - a.feels)
            .fold(0.0, f64::max);
        let met = all
            .iter()
            .filter(|(_, a, b)| b.feels > 150.0 && b.feels > a.feels + 20.0)
            .count();
        let unmet = all
            .iter()
            .filter(|(_, a, b)| a.feels > 150.0 && b.feels < a.feels - 20.0)
            .count();
        let (mut earlier, mut later, mut most_earlier, mut most_later, mut goes) =
            (0, 0, 0.0_f64, 0.0_f64, 0);
        for (_, a, b) in &all {
            for (a, b) in a.goes.iter().zip(&b.goes) {
                goes += 1;
                if a.whole.is_finite() && b.whole.is_finite() {
                    let by = b.whole - a.whole;
                    earlier += usize::from(by < -0.5);
                    later += usize::from(by > 0.5);
                    most_earlier = most_earlier.max(-by);
                    most_later = most_later.max(by);
                }
            }
        }
        let more = all.iter().map(|it| it.2.more).fold(0.0, f64::max);
        let mored = all.iter().filter(|it| it.2.more > 1.0).count();
        let heavier = all.iter().filter(|it| it.2.heavier > 1.01).count();
        let heaviest = all.iter().map(|it| it.2.heavier).fold(0.0, f64::max);
        println!(
            "{name:34} differ {differs:4} light {:4} -> {:4} ({:4.1} -> {:4.1} kg) | order {:4.0} ({:3}) -> {:4.0} ({:3}), larger {larger:3} (>85: {larger85:3}, gone {gone85:3}) up {up:4.0} | feels>150 more {met:3} by {meets:4.0} less {unmet:3} | goes {goes}: later {later:4} by {most_later:4.1}, earlier {earlier:3} by {most_earlier:4.1} | same state more {mored:3} by {more:4.1} W, heavier {heavier:3} x{heaviest:4.2}",
            count(&|a, _| light(a)),
            count(&|_, b| light(b)),
            lightest(|it| &it.1),
            lightest(|it| &it.2),
            most(|it| &it.1),
            above(|it| &it.1),
            most(|it| &it.2),
            above(|it| &it.2),
        );
        if read("SHOW", 0.0) > 0.0 {
            let by = |a: &Came, b: &Came| {
                let goes = || {
                    let two = a.goes.iter().zip(&b.goes);
                    two.map(|(a, b)| b.whole - a.whole)
                        .filter(|by| by.is_finite())
                };
                match read("BY", 0.0) as u32 {
                    1 => goes().fold(0.0, f64::max),
                    2 => goes().map(|by| -by).fold(0.0, f64::max),
                    3 => b.feels - a.feels,
                    4 => b.heavier,
                    5 => b.more,
                    6 => a.shown.unwrap_or(99.0) - b.shown.unwrap_or(99.0),
                    8 => a.shown.unwrap_or(99.0).min(62.0) - b.shown.unwrap_or(99.0).min(62.0),
                    7 => b.shown.unwrap_or(99.0) - a.shown.unwrap_or(99.0),
                    _ => b.order - a.order,
                }
            };
            let mut worst: Vec<_> = all.iter().collect();
            worst.sort_by(|a, b| by(&b.1, &b.2).total_cmp(&by(&a.1, &a.2)));
            for (seed, a, b) in worst.iter().take(read("SHOW", 0.0) as usize) {
                println!(
                    "    seed {seed}, {:.2}: {:.0} W @{:.1} -> {:.0} W @{:.1}, feels {:.0} -> {:.0}, shown {:.1?} -> {:.1?}, for a while {:.2} times as heavy",
                    by(a, b),
                    a.order,
                    a.order_at,
                    b.order,
                    b.order_at,
                    a.feels,
                    b.feels,
                    a.shown,
                    b.shown,
                    b.heavier,
                );
            }
        }
    }
}

/// One of them second by second, with both: `KG=5 SEED=3 ODD=0 FROM=0 TO=100`.
#[test]
#[ignore = "one ride to look at, second by second"]
fn one_ride_with_both() {
    let (trip, mut chance) = any(read("SEED", 0.0) as u64, read("KG", 62.0));
    let trip = odd(trip, read("ODD", 0.0) as usize, &mut chance);
    println!("{trip:?}");
    for code in [Code::Before, Code::Now] {
        let mut looks = Vec::new();
        let came = ridden(&trip, code, None, true, Some(&mut looks));
        println!(
            "{code:?}: {:.0} W @{:.2}, {:?}",
            came.order, came.order_at, came.goes
        );
        let (from, to) = (read("FROM", 0.0), read("TO", 100.0));
        for look in looks {
            let at: f64 = look
                .split_whitespace()
                .next()
                .and_then(|at| at.parse().ok())
                .unwrap_or(0.0);
            if (from..=to).contains(&at) {
                println!("{look}");
            }
        }
    }
}

/// How close to the truth is what a ride shows, by either code: `KGS=4,20,62 EACH=400 FIRST=50000 ONLY=turns`.
#[test]
#[ignore = "figures only"]
fn how_close_what_is_shown_is() {
    let each = read("EACH", 400.0) as u64;
    let first = read("FIRST", 50_000.0) as u64;
    let only = std::env::var("ONLY").unwrap_or_default();
    let wheels = std::env::var("KGS").unwrap_or("4,20,62".to_owned());
    for kg in wheels.split(',').filter_map(|kg| kg.parse::<f64>().ok()) {
        for (which, name) in ODD
            .iter()
            .chain(&super::second::MORE)
            .chain(&super::third::RHYTHMS)
            .enumerate()
        {
            if !name.contains(&only) {
                continue;
            }
            let all = on_threads(each, |n| {
                let (trip, mut chance) = any(first + n, kg);
                let trip = odd(trip, which, &mut chance);
                [Code::Before, Code::Now].map(|code| ridden(&trip, code, None, false, None).shown)
            });
            let line = |code: usize| {
                let mut times: Vec<f64> = all.iter().filter_map(|it| it[code]).collect();
                times.sort_by(f64::total_cmp);
                let lighter = times.iter().filter(|most| **most < 62.0).count();
                let at = |share: f64| {
                    let at = (times.len().saturating_sub(1)) as f64 * share;
                    times.get(at as usize).map_or(f64::NAN, |most| most / kg)
                };
                let of = [0.0, 0.1, 0.5, 0.9].map(at);
                format!("lighter in {lighter:4}, times the truth {of:.2?}")
            };
            println!("{kg:3} kg, {name:34}: {} -> {}", line(0), line(1));
        }
    }
}

/// By which code, the how manieth ride, what was remembered as it began and what came of it.
type Row = (usize, u64, Option<f64>, Came);

/// Rides in a row on one trainer, each with what the last five that showed anything have shown: by an ordinary rider whose
/// pedals measure whole turns and whose sensors tell at moments of their own. `KG=62 SHOWS=100 EACH=400`.
#[test]
#[ignore = "figures only"]
fn rides_in_a_row_on_the_measured_trainer() {
    let riders = read("EACH", 200.0) as u64;
    for kg in [56.0, 62.0, 69.0] {
        for (shows, phase, development) in [
            (1.0, None, 7.5),
            (0.98, None, 7.5),
            (0.95, None, 7.5),
            (1.0, Some(0.2), 7.5),
            (1.0, Some(0.8), 7.5),
        ] {
            let rides = on_threads(riders, |rider| {
                let mut chance = Chance(rider.wrapping_mul(0x9e6c_63d0_876a_3f6b) ^ kg as u64);
                let speed_at = chance.between(0.0, 1.0);
                let mut left: [Vec<f64>; 2] = [vec![], vec![]];
                let mut found = Vec::new();
                for ride in 0..12_u64 {
                    let mut trip = Trip::new(kg);
                    trip.development = development;
                    (trip.shows, trip.meter) = (shows, Pedals::Turns);
                    trip.seed = rider * 100 + ride;
                    trip.speed.first = speed_at;
                    trip.pedals.first = chance.between(0.0, 1.0);
                    let after = phase.unwrap_or_else(|| chance.between(0.0, 1.0));
                    trip.orders = ((speed_at + after).fract() * 99.0).round() / 100.0;
                    let mut at = chance.between(1.0, 6.0);
                    trip.does = vec![
                        (0.0, Do::Shift(-30)),
                        (0.0, Do::Shift(chance.between(5.0, 15.0) as i8)),
                        (0.0, Do::Slope(chance.between(-3.0, 5.0) as f32)),
                    ];
                    for _ in 0..6 {
                        let usual = Do::Legs {
                            rpm: chance.between(75.0, 95.0),
                            most: chance.between(200.0, 400.0),
                        };
                        trip.does.push((at, usual));
                        at += chance.between(20.0, 60.0);
                        trip.does.push((at, Do::Rest));
                        at += chance.between(2.0, 40.0);
                    }
                    trip.seconds = at;
                    for (n, code) in [Code::Before, Code::Now].into_iter().enumerate() {
                        let memory = remembered(left[n].iter().rev().copied());
                        let came = ridden(&trip, code, memory, false, None);
                        left[n].extend(came.shown.map(|kg| (kg * 10.0).ceil() / 10.0));
                        found.push((n, ride, memory, came));
                    }
                }
                found
            });
            let all: Vec<_> = rides.concat();
            let line = |n: usize| {
                let of: Vec<_> = all.iter().filter(|it| it.0 == n && it.1 >= 5).collect();
                let share = |is: &dyn Fn(&&&Row) -> bool| {
                    100.0 * of.iter().filter(is).count() as f64 / of.len() as f64
                };
                let goes: Vec<_> = of
                    .iter()
                    .flat_map(|it| &it.3.goes)
                    .filter(|go| go.whole.is_finite())
                    .collect();
                format!(
                    "shows less than 62: {:4.1} %, taken for lighter from the first second: {:4.1} %, order {:3.0} W, nine tenths after {:5.2} s ({:4.1}), little {:4.2} s, work {:6.0} kJ",
                    share(&|it| it.3.shown.is_some_and(|kg| kg < 62.0)),
                    share(&|it| it.2.is_some_and(|kg| kg < 62.0)),
                    of.iter().map(|it| it.3.order).fold(0.0, f64::max),
                    goes.iter().map(|go| go.whole).sum::<f64>() / goes.len() as f64,
                    goes.iter().map(|go| go.whole).fold(0.0, f64::max),
                    goes.iter().map(|go| go.gone).sum::<f64>() / goes.len() as f64,
                    of.iter().map(|it| it.3.work).sum::<f64>() / 1000.0,
                )
            };
            println!(
                "{kg} kg, shows {shows}, orders {phase:?} s after the speed\n    before: {}\n    now:    {}",
                line(0),
                line(1)
            );
        }
    }
}

pub(super) const WHEELS: [f64; 9] = [3.0, 4.0, 5.0, 7.0, 10.0, 14.0, 20.0, 35.0, 62.0];
/// Gears above the easiest, from and to, and slopes.
const GEARS: [(f64, f64); 3] = [(0.0, 6.0), (6.0, 12.0), (12.0, 16.0)];
const SLOPES: [(f64, f64); 5] = [
    (-8.0, -4.0),
    (-4.0, -1.0),
    (-1.0, 2.0),
    (2.0, 6.0),
    (6.0, 12.0),
];

/// A stop of nothing to five seconds in a gear and on a slope between those of a cell, and off again at 40 to 170 rpm with
/// up to 200 to 900 W.
pub(super) fn short_stop(seed: u64, cell: u64) -> super::super::stops::Stop {
    let mut chance = Chance((seed ^ (cell << 32)).wrapping_mul(0xa076_1d64_78bd_642f) ^ 0x2911);
    let of = |n: u64, count: u64| (cell / n % count) as usize;
    let (gear, slope) = (GEARS[of(135, 3)], SLOPES[of(405, 5)]);
    super::super::stops::Stop {
        flywheel: WHEELS[of(1, 9)],
        slope: chance.between(slope.0, slope.1) as f32,
        gear: chance.between(gear.0, gear.1) as i8,
        development: [7.5, 5.1, 6.2, 9.545, 10.7][chance.between(0.0, 5.0) as usize],
        late: Some(of(9, 3)),
        stands: [0, 1, 3, 5][chance.between(0.0, 4.0) as usize],
        rides: chance.between(20.0, 60.0) as u32,
        long: of(27, 5) as u32,
        pauses: chance.one_in(2.0),
        rpm: chance.between(40.0, 170.0),
        strongest: chance.between(200.0, 900.0),
        moment: chance.between(0.0, 20.0) as u32,
    }
}
pub(super) const CELLS: u64 = 9 * 3 * 5 * 3 * 5;

/// The author's own stage on another grid, finer where it matters: for each stop the largest order, the time until nine
/// tenths of the load are there and the longest without, into the file `OUT`, to be held against another code's.
#[test]
#[ignore = "figures only: for another code's to be held against"]
fn a_finer_grid_of_short_stops() {
    let each = read("EACH", 40.0) as u64;
    let all = on_threads(CELLS, |cell| {
        let mut out = Vec::new();
        for n in 0..each {
            let stop = short_stop(read("FIRST", 0.0) as u64 + n, cell);
            let known = super::super::stops::Known::ByThisRide;
            let came = super::super::stops::ridden(stop, known, |_, _, _| {}, |_| {});
            for figure in [came.most, came.whole, came.gone] {
                out.extend((figure as f32).to_le_bytes());
            }
        }
        out
    });
    if let Some(path) = std::env::var_os("OUT") {
        assert!(std::fs::write(path, all.concat()).is_ok());
    }
}

/// The same stops on the stage of this file, by both codes.
#[test]
#[ignore = "figures only: 810,000 short stops by both codes, into the file OUT"]
fn a_finer_grid_of_short_stops_on_another_stage() {
    let each = read("EACH", 40.0) as u64;
    let all = on_threads(CELLS, |cell| {
        let mut out = Vec::new();
        for n in 0..each {
            let stop = short_stop(read("FIRST", 0.0) as u64 + n, cell);
            let trip = of_a_stop(&stop, n);
            for code in [Code::Before, Code::Now] {
                let came = ridden(&trip, code, None, false, None);
                let last = came.goes.last().copied();
                let (order, whole, gone) =
                    last.map_or((0.0, 0.0, 0.0), |go| (go.order, go.whole, go.gone));
                for figure in [order, whole.min(30.0), gone] {
                    out.extend((figure as f32).to_le_bytes());
                }
            }
        }
        out
    });
    if let Some(path) = std::env::var_os("OUT") {
        assert!(std::fs::write(path, all.concat()).is_ok());
    }
}

pub(super) fn of_a_stop(stop: &super::super::stops::Stop, seed: u64) -> Trip {
    let mut trip = Trip::new(stop.flywheel);
    let mut chance = Chance(seed ^ 0xf00d);
    trip.development = stop.development;
    trip.late = stop.late.unwrap_or(0) as f64;
    trip.speed.first = chance.between(0.0, 1.0);
    trip.pedals.first = chance.between(0.0, 1.0);
    trip.orders = (chance.between(0.0, 0.99) * 100.0).round() / 100.0;
    if chance.one_in(2.0) {
        trip.meter = Pedals::Turns;
    }
    let begins = f64::from(stop.stands) + 0.3;
    let rests = begins + f64::from(stop.rides);
    let goes = rests + f64::from(stop.long) + 0.05 * f64::from(stop.moment) + 0.05;
    trip.does = vec![
        (0.0, Do::Shift(-30)),
        (0.0, Do::Shift(stop.gear)),
        (0.0, Do::Slope(stop.slope)),
        (
            begins,
            Do::Legs {
                rpm: 82.0,
                most: 300.0,
            },
        ),
        (rests, Do::Rest),
        (
            goes,
            Do::Legs {
                rpm: stop.rpm,
                most: stop.strongest,
            },
        ),
    ];
    if stop.pauses && stop.long > 0 {
        trip.does.push((rests + 0.2, Do::Pause));
        trip.does.push((goes - 0.02, Do::Resume));
        trip.does.sort_by(|a, b| a.0.total_cmp(&b.0));
    }
    trip.seconds = goes + 30.0;
    trip
}

/// One of them: `CELL=7 SEED=3`.
#[test]
#[ignore = "one stop to look at"]
fn one_stop_of_the_finer_grid() {
    let stop = short_stop(read("SEED", 0.0) as u64, read("CELL", 0.0) as u64);
    println!("{stop:?}");
    if read("OTHER", 0.0) > 0.0 {
        let trip = of_a_stop(&stop, read("SEED", 0.0) as u64 - read("FIRST", 0.0) as u64);
        for code in [Code::Before, Code::Now] {
            let mut looks = Vec::new();
            let came = ridden(&trip, code, None, true, Some(&mut looks));
            println!("{code:?}: {:?}\n{}", came.goes, looks.join("\n"));
        }
        return;
    }
    let from = f64::from(stop.stands + stop.rides + stop.long) - 3.0;
    let known = super::super::stops::Known::ByThisRide;
    let came = super::super::stops::ridden(
        stop,
        known,
        |gears, on, at| {
            let mut gears = gears.clone();
            let told = (gears.wheel.told_now(at), gears.wheel.believed(at));
            let road = gears.road(on, at);
            if at.0 as f64 / 1000.0 > from || at.0 < 14_000 {
                println!(
                    "  {:6.2} told {:.2?}, shown {:?} kg, {:.2} m, {:.2} %, wind {:.2}",
                    at.0 as f64 / 1000.0,
                    told,
                    gears.flywheel.at_most(),
                    gears.development(),
                    road.grade.0,
                    road.wind_resistance
                );
            }
        },
        |now| {
            if now.at >= from && now.since < 14.0 && (now.at * 4.0).fract() < 0.01 {
                println!(
                    "{:5.2} s: {:4.1} m/s, {:3.0} rpm, gives {:3.0} W; takes {:3.0} W, by the order before {:3.0}, the whole road {:4.0}",
                    now.since, now.speed, now.rpm, now.power, now.takes, now.took, now.whole
                );
            }
        },
    );
    println!("{came:.2?}");
}

/// Ten rides in a row on a light wheel, each with what the last five that showed anything have shown: what is remembered by
/// either code, and the largest orders. A ride that shows a loose bound now and showed none before takes the place of one that
/// showed a good one.
#[test]
#[ignore = "figures only"]
fn rides_in_a_row_on_a_light_trainer() {
    for name in [
        "as it should be",
        "whole turns",
        "moments of their own",
        "moments of their own, whole turns",
        "4 Hz speed",
    ] {
        let which = ODD.iter().position(|odd| *odd == name).unwrap_or(0);
        for kg in [4.0, 5.0, 7.0, 10.0, 20.0] {
            let rides = on_threads(read("EACH", 150.0) as u64, |rider| {
                let mut left: [Vec<f64>; 2] = [vec![], vec![]];
                let mut found = Vec::new();
                for ride in 0..10 {
                    let (trip, mut chance) = any(800_000 + 100 * rider + ride, kg);
                    let trip = odd(trip, which, &mut chance);
                    let mut both = [(None, 0.0, 0.0); 2];
                    for (n, code) in [Code::Before, Code::Now].into_iter().enumerate() {
                        let memory = remembered(left[n].iter().rev().copied());
                        let came = ridden(&trip, code, memory, false, None);
                        left[n].extend(came.shown.map(|kg| (kg * 10.0).ceil() / 10.0));
                        let goes: Vec<_> = came
                            .goes
                            .iter()
                            .map(|go| go.whole)
                            .filter(|by| by.is_finite())
                            .collect();
                        both[n] = (
                            memory,
                            came.order,
                            goes.iter().sum::<f64>() / goes.len().max(1) as f64,
                        );
                    }
                    if ride > 0 {
                        found.push(both);
                    }
                }
                found
            });
            let all = rides.concat();
            let known = |n: usize| {
                all.iter()
                    .filter(|it| it[n].0.is_some_and(|kg| kg < 62.0))
                    .count()
            };
            let above = |n: usize| all.iter().filter(|it| it[n].1 > 85.0).count();
            let most = |n: usize| all.iter().map(|it| it[n].1).fold(0.0, f64::max);
            let whole = |n: usize| all.iter().map(|it| it[n].2).sum::<f64>() / all.len() as f64;
            let kg_of = |memory: Option<f64>| memory.unwrap_or(62.0).min(62.0);
            let heavier = all
                .iter()
                .filter(|it| kg_of(it[1].0) > 1.2 * kg_of(it[0].0))
                .count();
            let lighter = all
                .iter()
                .filter(|it| kg_of(it[0].0) > 1.2 * kg_of(it[1].0))
                .count();
            let new = all
                .iter()
                .filter(|it| it[1].1 > 85.0 && it[1].1 > it[0].1 + 5.0)
                .count();
            println!(
                "{name}, {kg} kg, {} rides: remembered {} -> {}, heavier {heavier}, lighter {lighter}; above 85 W {} ({:.0} W) -> {} ({:.0} W), new or larger {new}; nine tenths after {:.2} -> {:.2} s",
                all.len(),
                known(0),
                known(1),
                above(0),
                most(0),
                above(1),
                most(1),
                whole(0),
                whole(1),
            );
        }
    }
}
