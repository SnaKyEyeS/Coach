//! The short second look (2026-12-29, at how often a power meter tells): meters that tell at a rhythm of their own, change it, or
//! lose what they tell.

use super::figures::{ODD, any, on_threads, read};
use super::second::MORE;
use super::*;

/// Still more sensors, after those of [`MORE`]; each at moments of its own.
pub(super) const RHYTHMS: [&str; 28] = [
    "power every 1.001 s",
    "power every 1.01 s",
    "power every 1.1 s",
    "power every 1.25 s, jitter 0.1",
    "power every 1.5 s, jitter 0.3",
    "power every 2.4 s, jitter 0.3",
    "1.6 s, one in ten lost",
    "2 s, one in ten lost",
    "2 s, 10 % too little",
    "2 s, told 2 s late",
    "2 s, speed 2 s late",
    "2 s, of the last second only",
    "last turn, every 2 s",
    "turns, every 1.6 s",
    "2 s at rest, 1 s when he turns",
    "2 s at rest, 1 s, one in ten lost",
    "2 s at rest, 1 s, turns",
    "1 s at rest, 2 s when he turns",
    "from 1 s to 2 s on the way",
    "from 2 s to 1 s on the way",
    "from 2 s to 1 s, one in ten lost",
    "1 s, every other one lost",
    "1 s, every third one lost",
    "1 s, one in three lost",
    "1 s, one in two lost",
    "2 s at rest, 1 s, one in three lost",
    "power a second late, one in ten lost",
    "speed 2 s late, one in ten lost",
];

pub(super) fn odd(mut trip: Trip, which: usize, chance: &mut Chance) -> Trip {
    trip.speed.first = chance.between(0.0, 1.0);
    trip.pedals.first = chance.between(0.0, 1.0);
    trip.orders = (chance.between(0.0, 0.99) * 100.0).round() / 100.0;
    let changes = chance.between(15.0, 70.0);
    trip.pedals.every = match which {
        0 => 1.001,
        1 => 1.01,
        2 => 1.1,
        3 => 1.25,
        4 => 1.5,
        5 => 2.4,
        6 | 13 => 1.6,
        7..=12 | 17 | 19 | 20 => 2.0,
        _ => 1.0,
    };
    match which {
        3 => trip.pedals.jitter = 0.1,
        4 | 5 => trip.pedals.jitter = 0.3,
        6 | 7 | 15 | 20 | 26 | 27 => trip.pedals.drops = 10.0,
        23 | 25 => trip.pedals.drops = 3.0,
        24 => trip.pedals.drops = 2.0,
        8 => trip.shows = 0.9,
        21 => trip.loses = 2,
        22 => trip.loses = 3,
        _ => {}
    }
    match which {
        9 => trip.power_late = 2.0,
        26 => trip.power_late = 1.0,
        10 | 27 => trip.late = 2.0,
        11 => trip.meter = Pedals::LastSecond,
        12 => trip.meter = Pedals::LastTurn,
        13 | 16 => trip.meter = Pedals::Turns,
        _ => {}
    }
    match which {
        14..=16 | 25 => trip.at_rest = Some(2.0),
        17 => trip.at_rest = Some(1.0),
        18 => trip.changes = Some((changes, 2.0)),
        19 | 20 => trip.changes = Some((changes, 1.0)),
        _ => {}
    }
    trip
}

fn which(name: &str) -> usize {
    let all = ODD.iter().chain(&MORE).chain(&RHYTHMS);
    let found = all.into_iter().position(|odd| *odd == name);
    assert!(found.is_some(), "{name}");
    found.unwrap_or(0)
}

fn trip_of(seed: u64, kg: f64, which: usize) -> Trip {
    let (trip, mut chance) = any(seed, kg);
    super::figures::odd(trip, which, &mut chance)
}

/// What is lost on a usual wheel that was taken for a lighter one: how much later than with nothing known nine tenths of the
/// load are there, in the ride in which it happened and in the next one, that remembers it. `KG=62 EACH=4000 KINDS=a;b`.
#[test]
#[ignore = "figures only"]
fn what_a_wheel_that_is_taken_for_a_lighter_one_costs() {
    let (each, kg) = (read("EACH", 1000.0) as u64, read("KG", 62.0));
    let first = read("FIRST", 84e6) as u64;
    let kinds = std::env::var("KINDS").unwrap_or(
        "power every 2 s;power every 1.6 s;turns, told every 2 s;2 s, 10 % too little;2 s, one in ten lost"
            .to_owned(),
    );
    for name in kinds.split(';') {
        let kind = which(name);
        let all = on_threads(each, |n| {
            let trip = trip_of(first + n, kg, kind);
            let now = ridden(&trip, Code::Now, None, true, None);
            let shown = now.shown.filter(|most| *most < 62.0)?;
            let next = trip_of(first + n + 1_000_000, kg, kind);
            let nothing = |trip| ridden(trip, Code::Nothing, None, false, None);
            let remembers = ridden(&next, Code::Now, Some(shown), false, None);
            Some((shown, [(now, nothing(&trip)), (remembers, nothing(&next))]))
        });
        let all: Vec<_> = all.into_iter().flatten().collect();
        let mut shown: Vec<f64> = all.iter().map(|it| it.0).collect();
        shown.sort_by(f64::total_cmp);
        println!(
            "{name:34} {:4} of {each}, for {:.1} to {:.1} kg, half of them under {:.1}",
            all.len(),
            shown.first().unwrap_or(&0.0),
            shown.last().unwrap_or(&0.0),
            shown.get(shown.len() / 2).unwrap_or(&0.0)
        );
        for (n, of) in ["that ride", "the next"].into_iter().enumerate() {
            let two = || all.iter().map(|it| &it.1[n]);
            let mut by: Vec<f64> = two()
                .flat_map(|(a, b)| a.goes.iter().zip(&b.goes))
                .filter(|(a, b)| a.whole.is_finite() && b.whole.is_finite())
                .map(|(a, b)| a.whole - b.whole)
                .collect();
            by.sort_by(f64::total_cmp);
            let at = |share: f64| by.get((by.len() as f64 * share) as usize).unwrap_or(&0.0);
            println!(
                "    {of}: load later by {:.2} s on average, {:.1} in one of ten, {:.1} at most; largest order {:.0} W for {:.0} with nothing known, larger in {}; in one state over that by {:.1} W",
                by.iter().sum::<f64>() / by.len().max(1) as f64,
                at(0.9),
                by.last().unwrap_or(&0.0),
                two().map(|it| it.0.order).fold(0.0, f64::max),
                two().map(|it| it.1.order).fold(0.0, f64::max),
                two().filter(|(a, b)| a.order > b.order + 1.0).count(),
                two().map(|it| it.0.over_nothing).fold(0.0, f64::max),
            );
        }
    }
}

/// **What is learned only ever takes from an order**, with meters that tell seldom, change their way or lose what they tell, too.
#[test]
fn however_often_a_meter_tells_no_order_asks_for_more_than_with_nothing_known() {
    let kinds = RHYTHMS.len() as u64;
    let more = on_threads(8 * kinds, |n| {
        let kg = [3.0, 5.0, 7.0, 10.0, 20.0, 35.0, 56.0, 62.0][(n / kinds) as usize];
        let kind = ODD.len() + MORE.len() + (n % kinds) as usize;
        let trip = trip_of(85_000_000 + n, kg, kind);
        ridden(&trip, Code::Now, None, true, None).over_nothing
    });
    let most = more.into_iter().fold(0.0, f64::max);
    assert!(most <= 0.1, "{most:.1} W");
}

/// The same whatever wrong thing a ride has learned, by a gap or by anything else, and from the first second on: a wheel of any
/// weight taken for one of 2.6 to 61 kg.
#[test]
fn whatever_wrong_thing_was_learned_no_order_asks_for_more_than_with_nothing_known() {
    let kinds = (ODD.len() + MORE.len() + RHYTHMS.len()) as u64;
    let more = on_threads(4 * kinds, |n| {
        let most = [2.6, 7.1, 30.0, 61.0][(n / kinds) as usize];
        let kg = [62.0, 62.0, 35.0, 10.0][(n % 4) as usize];
        let trip = trip_of(86_000_000 + n, kg, (n % kinds) as usize);
        ridden(&trip, Code::Taught(most), None, true, None).over_nothing
    });
    let most = more.into_iter().fold(0.0, f64::max);
    assert!(most <= 0.1, "{most:.1} W");
}

/// He gives 100 W all the time, and from the twentieth second on a wheel of 10 kg keeps all of it. However often the meter
/// tells, what he gave in that time is the same, and so is what the wheel is found to weigh: a reading of two seconds is
/// not counted for one, nor for four.
#[test]
fn a_reading_counts_for_the_time_since_the_one_before() {
    let found = |every: u64| {
        let mut flywheel = Flywheel::new(&TrainerFigures::default());
        for tick in 100..4000_u64 {
            let at = Instant(tick * 10);
            let gains = (at.0 as f64 / 1000.0 - 20.0).max(0.0);
            if tick % 100 == 7 {
                let speed = (16.0 + 20.0 * gains).sqrt();
                flywheel.turn(MetresPerSecond(speed as f32), false, at);
            }
            if tick % (every / 10) == 31 {
                flywheel.push(Watts(100), at);
                flywheel.learn();
            }
        }
        flywheel.at_most().unwrap_or(f64::INFINITY)
    };
    let once = found(1000);
    assert!((10.0..15.0).contains(&once), "{once:.2}");
    for every in [1100, 1300, 1600, 2000, 2400] {
        assert!(
            (found(every) - once).abs() < 0.01,
            "{every}: {once:.2}, {:.2}",
            found(every)
        );
    }
}

/// A power is told up to a reading after its end, and with a meter that tells every other second that are two. He stamps for four
/// seconds: wherever in these limits the sensors are, no wheel is found to be lighter than it is by more than a tenth. (That much,
/// and half of it with a reading each second, because a reading is taken for evenly given, and he begins in the middle of one.) With
/// the limits of a meter that tells once a second it is found to weigh 2.5 kg.
#[test]
fn a_power_that_is_told_a_long_reading_late_makes_no_wheel_lighter() {
    let mut light = Vec::new();
    for every in [100, 130, 160, 200_usize] {
        for (first, late) in (0..every).step_by(10).flat_map(|first| {
            let lates = (0..=every).step_by(10);
            lates.map(move |late| (first, late))
        }) {
            let mass = 20.0;
            let mut flywheel = Flywheel::new(&TrainerFigures::default());
            let mut gave = vec![0.0];
            for tick in 1..4000_usize {
                let at = Instant(tick as u64 * 10);
                let watts = if (2000..2400).contains(&tick) {
                    400.0
                } else {
                    40.0
                };
                gave.push(gave[tick - 1] + watts * STEP);
                if tick % 100 == 0 {
                    // The brake takes the forty.
                    let gained = (gave[tick] - 0.4 * tick as f64).max(0.0);
                    let speed = (36.0 + 2.0 * gained / mass).sqrt();
                    flywheel.turn(MetresPerSecond(speed as f32), false, at);
                }
                if tick % every == first && tick > late {
                    let until = tick - late;
                    let long = until.min(every);
                    let mean = (gave[until] - gave[until - long]) / (long as f64 * STEP);
                    flywheel.push(Watts::rounded(mean), at);
                    flywheel.learn();
                }
            }
            let found = flywheel.at_most().unwrap_or(f64::INFINITY);
            if found < 0.85 * mass {
                light.push(format!(
                    "every {every}, first {first}, late {late}: {found:.1} kg"
                ));
            }
        }
    }
    assert!(
        light.is_empty(),
        "{} of them: {:?}",
        light.len(),
        light.first()
    );
}

/// Meters that tell every other second while he rests, become quicker on the way or lose what they tell: a light wheel is no
/// more often one of which nothing is known than before the readings counted at their own times, and no more rides have a large order.
#[test]
fn a_meter_that_changes_its_way_teaches_no_less_than_before() {
    let mut worse = Vec::new();
    for name in [
        "2 s at rest, 1 s when he turns",
        "2 s at rest, 1 s, turns",
        "from 2 s to 1 s on the way",
        "from 1 s to 2 s on the way",
        "1.6 s, one in ten lost",
        "1 s, every other one lost",
    ] {
        let all = on_threads(300, |n| {
            let trip = trip_of(88_000_000 + n, 5.0, which(name));
            [Code::Before, Code::Now].map(|code| ridden(&trip, code, None, false, None))
        });
        let count = |is: &dyn Fn(&Came) -> bool| {
            [0, 1].map(|code| all.iter().filter(|came| is(&came[code])).count())
        };
        let known = count(&|came| came.shown.is_some_and(|kg| kg < 62.0));
        let above = count(&|came| came.order > 85.0);
        if known[1] + 3 < known[0] || above[1] > above[0] {
            worse.push(format!(
                "{name}: known {known:?}, above 85 W {above:?} of 300"
            ));
        }
    }
    assert!(worse.is_empty(), "{}", worse.join("\n"));
}

/// The other way round: it tells every second while he rests and every other second while he turns. After a rest its longer times
/// count as gaps until they are thirteen of the last sixteen, and that takes half a minute of legs that do not rest. A light wheel is found out
/// far less often than before the readings counted at their own times. No such meter is known: they sleep at rest, and not at work.
#[test]
#[ignore = "open, issue 91: a meter that tells less often while he turns than at rest teaches less than before"]
fn a_meter_that_is_slower_at_work_than_at_rest_teaches_no_less_than_before() {
    let all = on_threads(300, |n| {
        let kind = which("1 s at rest, 2 s when he turns");
        let trip = trip_of(89_000_000 + n, 5.0, kind);
        [Code::Before, Code::Now].map(|code| ridden(&trip, code, None, false, None).shown)
    });
    let known = [0, 1].map(|code| {
        let of = all.iter().filter_map(|shown| shown[code]);
        of.filter(|kg| *kg < 62.0).count()
    });
    assert!(known[1] + 3 >= known[0], "{known:?}");
}
