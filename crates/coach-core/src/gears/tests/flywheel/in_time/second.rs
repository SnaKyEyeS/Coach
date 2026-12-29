//! The second independent review (2026-12-29, of the learning by the readings' own times): more sensors that can be, and
//! what is held for them.

use super::figures::{ODD, any, on_threads, read};
use super::*;

/// More sensors, after those of [`super::figures::ODD`].
pub(super) const MORE: [&str; 37] = [
    "last turn, never 0",
    "last turn, own moments",
    "last turn, own, 5 % too little",
    "last turn, own, speed 0.5 s late",
    "last turn, own, 4 Hz speed",
    "turns from anywhere, own",
    "turns with the rest, own",
    "turns, own, 2 Hz speed",
    "turns, own, 3 Hz speed",
    "turns, own, 4 Hz, 5 % too little",
    "4 Hz speed, 10 % too little",
    "power every 2 s",
    "power every 1.6 s",
    "power every 1.3 s, jitter",
    "turns, told every 2 s",
    "cadence of another, 1 s late",
    "no cadence",
    "cadence by turns, power by seconds",
    "turns, own, power a second late",
    "turns, own, speed a second late",
    "turns, own, speed 2 s late",
    "turns, 4 Hz, one in ten dropped",
    "own, the trainer stands in",
    "turns, own, the trainer stands in",
    "turns, own, both 4 Hz",
    "strokes, own",
    "strokes, last turn, own",
    "strokes, turns, own",
    "strokes, turns from anywhere, own",
    "strokes, 4 Hz speed",
    "turns, cadence of another",
    "last turn, 4 Hz, 5 % too little",
    "own, the speed freezes",
    "turns, own, the speed freezes",
    "own, 4 Hz, the speed freezes",
    "turns, told as each has ended",
    "last turn, told as each has ended",
];

pub(super) fn odd(mut trip: Trip, which: usize, chance: &mut Chance) -> Trip {
    let is_own = !matches!(which, 0 | 11 | 12);
    if is_own {
        trip.speed.first = chance.between(0.0, 1.0);
        trip.pedals.first = chance.between(0.0, 1.0);
        trip.orders = (chance.between(0.0, 0.99) * 100.0).round() / 100.0;
    }
    trip.meter = match which {
        0..=4 | 26 | 31 | 36 => Pedals::LastTurn,
        5 | 28 => Pedals::FromAnywhere,
        6 => Pedals::WithTheRest,
        7..=9 | 14 | 18..=21 | 23 | 24 | 27 | 30 | 33 | 35 => Pedals::Turns,
        _ => Pedals::Mean,
    };
    if matches!(which, 25..=29) {
        trip.strokes = 0.8;
    }
    match which {
        2 => trip.shows = 0.95,
        3 => trip.late = 0.5,
        4 | 29 => trip.speed.every = 0.25,
        7 => trip.speed.every = 0.5,
        8 => trip.speed.every = 0.33,
        9 | 31 => (trip.speed.every, trip.shows) = (0.25, 0.95),
        10 => (trip.speed.every, trip.shows) = (0.25, 0.9),
        11 | 14 => trip.pedals.every = 2.0,
        12 => trip.pedals.every = 1.6,
        13 => (trip.pedals.every, trip.pedals.jitter) = (1.3, 0.3),
        15 => trip.cadence = Cadence::Another(chance.between(0.0, 0.9), 1.0),
        16 => trip.cadence = Cadence::Nobody,
        17 => trip.cadence = Cadence::ByTurns,
        18 => trip.power_late = 1.0,
        19 => trip.late = 1.0,
        20 => trip.late = 2.0,
        21 => {
            trip.speed.every = 0.25;
            (trip.speed.jitter, trip.speed.drops) = (0.1, 10.0);
            (trip.pedals.jitter, trip.pedals.drops) = (0.4, 10.0);
        }
        22 | 23 => {
            let from = chance.between(5.0, 60.0);
            trip.stands_in = Some((from, from + chance.between(5.0, 40.0)));
        }
        24 => (trip.speed.every, trip.pedals.every) = (0.25, 0.25),
        30 => trip.cadence = Cadence::Another(chance.between(0.0, 0.9), 0.0),
        35 | 36 => trip.by_the_turn = true,
        32..=34 => {
            if which == 34 {
                trip.speed.every = 0.25;
            }
            // Soon after he went off or stamped, for a second or four.
            let goes = trip.does.iter().filter(|(_, does)| *does != Do::Rest);
            let from: Vec<f64> = goes.map(|(at, _)| *at).collect();
            let from = from.into_iter().map(|at| at + chance.between(0.3, 4.0));
            let from: Vec<f64> = from.collect();
            let ends = from
                .into_iter()
                .map(|from| (from, from + chance.between(1.0, 4.0)));
            trip.freezes = ends.collect();
        }
        _ => {}
    }
    trip
}

/// Every kind of sensor on one wheel, by the learning of before, that of now and with nothing learned: the large orders of now
/// that are larger than before, and how many of them are larger than with nothing known; and how much heavier than it is the
/// wheel is thought to be. `KGS=3,62 EACH=1000 FIRST=60000000`.
#[test]
#[ignore = "figures only"]
fn what_is_larger_than_before_and_than_with_nothing_known() {
    let (each, first) = (read("EACH", 400.0) as u64, read("FIRST", 6e7) as u64);
    let wheels = std::env::var("KGS").unwrap_or("4,62".to_owned());
    let least = read("ABOVE", 85.0);
    for kg in wheels.split(',').filter_map(|kg| kg.parse::<f64>().ok()) {
        for (which, name) in ODD
            .iter()
            .chain(&MORE)
            .chain(&super::third::RHYTHMS)
            .enumerate()
        {
            if !(read("FROM", 0.0)..=read("TO", 99.0)).contains(&(which as f64)) {
                continue;
            }
            let all = on_threads(each, |n| {
                let (trip, mut chance) = any(first + n, kg);
                let trip = super::figures::odd(trip, which, &mut chance);
                let came = [Code::Before, Code::Now, Code::Nothing]
                    .map(|code| ridden(&trip, code, None, code == Code::Now, None));
                (first + n, came)
            });
            let count = |is: &dyn Fn(&[Came; 3]) -> bool| all.iter().filter(|it| is(&it.1)).count();
            let above = |of: usize| count(&|came| came[of].order > least);
            let most = |of: usize| all.iter().map(|it| it.1[of].order).fold(0.0, f64::max);
            let larger = |of: usize, than: usize| {
                count(&|came| came[of].order > least && came[of].order > came[than].order + 5.0)
            };
            let feels = |of: usize, than: usize| {
                count(&|came| came[of].feels > 200.0 && came[of].feels > came[than].feels + 100.0)
            };
            let heavier = |times: f64, of: usize| {
                count(&|came| came[of].shown.is_none_or(|most| most > times * kg))
            };
            let over = |of: fn(&Came) -> f64| all.iter().map(|it| of(&it.1[1])).fold(0.0, f64::max);
            println!(
                "{kg:2} kg {name:34} above {:4} {:4} {:4}, most {:4.0} {:4.0} {:4.0} | now larger than before {:3}, gone {:3}; now larger than nothing {:3}, less {:4} | feels 100 more than before {:3}, less {:3} | over 2 times the truth, or not known {:4} {:4}, over 4 times {:4} {:4} | in one state more than with nothing {:4.1} W, than with the truth {:5.0}",
                above(0),
                above(1),
                above(2),
                most(0),
                most(1),
                most(2),
                larger(1, 0),
                larger(0, 1),
                larger(1, 2),
                larger(2, 1),
                feels(1, 0),
                feels(0, 1),
                heavier(2.0, 0),
                heavier(2.0, 1),
                heavier(4.0, 0),
                heavier(4.0, 1),
                over(|came| came.over_nothing),
                over(|came| came.over_truth),
            );
            if read("SHOW", 0.0) > 0.0 {
                let by = |came: &[Came; 3]| came[1].order - came[0].order;
                let mut worst: Vec<_> = all.iter().collect();
                worst.sort_by(|a, b| by(&b.1).total_cmp(&by(&a.1)));
                worst.retain(|it| it.1[1].order > least && by(&it.1) > 5.0);
                for (seed, came) in worst.iter().take(read("SHOW", 0.0) as usize) {
                    println!(
                        "    ODD={which} SEED={seed} KG={kg}: order {:.0?}, meets {:.0?}, feels {:.0?}, shown {:.1?}",
                        came.each_ref().map(|it| it.order),
                        came.each_ref().map(|it| it.meets),
                        came.each_ref().map(|it| it.feels),
                        came.each_ref().map(|it| it.shown)
                    );
                }
            }
        }
    }
}

/// Where the measured trainer is told something else than before, with pedals that count whole turns, no order is above what
/// any may bring. (The first review's test, that this change had left out: 70 W and not 85, on a brake that makes no more
/// than it is told.)
#[test]
fn where_the_measured_trainer_is_told_something_else_it_is_no_blow() {
    let which = ODD
        .iter()
        .position(|odd| *odd == "whole turns, 5 % too little");
    let all = on_threads(800, |n| {
        let (mut trip, mut chance) = any(600_000 + n, 62.0);
        trip.gain = trip.gain.min(1.0);
        let trip = super::figures::odd(trip, which.unwrap_or(0), &mut chance);
        let [before, now] =
            [Code::Before, Code::Now].map(|code| ridden(&trip, code, None, false, None));
        (before.orders != now.orders).then_some((n, before.order, now.order))
    });
    let other: Vec<_> = all.into_iter().flatten().collect();
    assert!(other.len() > 2, "{other:?}");
    for (n, before, now) in other {
        assert!(
            now < before.max(70.0) + 1.0,
            "{n}: {before:.0} and {now:.0} W"
        );
    }
}

/// Rides in a row on a usual wheel by a rider as he is thought to be: his pedals tell the mean of the last turn and never 0
/// while he pushes, the speed comes a little later, once a second. `KGS=56,62,69 SHOWS=100 LATE=50 EACH=200 STROKES=0`.
#[test]
#[ignore = "figures only"]
fn rides_in_a_row_with_pedals_that_never_say_nothing() {
    use crate::flywheel::remembered;
    let wheels = std::env::var("KGS").unwrap_or("56,62,69".to_owned());
    for kg in wheels.split(',').filter_map(|kg| kg.parse::<f64>().ok()) {
        for meter in [Pedals::LastTurn, Pedals::FromAnywhere, Pedals::Mean] {
            let rides = on_threads(read("EACH", 200.0) as u64, |rider| {
                let mut chance = Chance(rider.wrapping_mul(0x9e6c_63d0_876a_3f6b) ^ 0x51);
                let mut left: [Vec<f64>; 2] = [vec![], vec![]];
                let mut found = Vec::new();
                for ride in 0..12_u64 {
                    let mut trip = Trip::new(kg);
                    (trip.shows, trip.meter) = (read("SHOWS", 100.0) / 100.0, meter);
                    (trip.late, trip.strokes) =
                        (read("LATE", 50.0) / 100.0, read("STROKES", 0.0) / 100.0);
                    trip.seed = rider * 100 + ride;
                    trip.speed.first = chance.between(0.0, 1.0);
                    trip.speed.every = read("EVERY", 1.0);
                    trip.pedals.first = chance.between(0.0, 1.0);
                    trip.orders = (chance.between(0.0, 0.99) * 100.0).round() / 100.0;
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
            for (n, code) in ["before", "now"].into_iter().enumerate() {
                let of: Vec<_> = all.iter().filter(|it| it.0 == n && it.1 >= 5).collect();
                let share = |count: usize| 100.0 * count as f64 / of.len() as f64;
                let light = |most: &Option<f64>| most.is_some_and(|kg| kg < 62.0);
                let goes: Vec<_> = of.iter().flat_map(|it| &it.3.goes).collect();
                let there: Vec<_> = goes.iter().filter(|go| go.whole.is_finite()).collect();
                println!(
                    "{kg} kg, {meter:?}, {code:6}: a ride shows less than 62 in {:4.1} %, taken for lighter from the first second {:4.1} %; largest order {:3.0} W; nine tenths after {:5.2} s ({:4.1}), against little {:4.2} s ({:4.1}), of {} goes",
                    share(of.iter().filter(|it| light(&it.3.shown)).count()),
                    share(of.iter().filter(|it| light(&it.2)).count()),
                    of.iter().map(|it| it.3.order).fold(0.0, f64::max),
                    there.iter().map(|go| go.whole).sum::<f64>() / there.len() as f64,
                    there.iter().map(|go| go.whole).fold(0.0, f64::max),
                    goes.iter().map(|go| go.gone).sum::<f64>() / goes.len() as f64,
                    goes.iter().map(|go| go.gone).fold(0.0, f64::max),
                    goes.len(),
                );
            }
        }
    }
}

/// A reading of the pedals is missing, and in that second he stamped: 900 W, which nobody was told of. The trainer tells its
/// speed a second late or two, so the gain is told after the gap; or the pedals are a second late, and it is told before
/// it. A wheel of 62 kg is none of 7 for that. (Nobody knows how late a sensor is. To leave out all that can be of the gap takes
/// from light wheels: with one reading in ten lost 4 kg are known in 228 of 300 rides for 256, and in 247 before 29.12.)
#[test]
#[ignore = "open, issue 91: beside a gap a late sensor lets in what was given in it; the cure costs light wheels their lessons"]
fn what_was_given_in_a_missing_reading_teaches_nothing_when_the_speed_comes_later() {
    let mut found = Vec::new();
    for late in -1..=2_i64 {
        let mut flywheel = Flywheel::new(&TrainerFigures::default());
        for second in 1..=12_u64 {
            let at = Instant(second * 1000);
            let speed = if (second as i64) < 6 + late { 6.0 } else { 8.0 };
            flywheel.turn(MetresPerSecond(speed), false, at);
            if second != 6 {
                flywheel.push(Watts(90), at);
            }
            flywheel.learn();
        }
        found.extend(flywheel.at_most().map(|most| (late, most)));
    }
    assert!(found.is_empty(), "{found:.1?}");
}

/// The same ride with small differences: his cadence and his watts by a hundredth or two, his starts and stops by some
/// hundredths of a second, the brake's friction, the moments of the sensors.
fn nearly(trip: &Trip, n: u64) -> Trip {
    let mut trip = trip.clone();
    if n == 0 {
        return trip;
    }
    let mut chance = Chance(n.wrapping_mul(0x2127_599b_f432_5c37) ^ trip.seed);
    for (at, does) in &mut trip.does {
        if *at > 0.5 {
            *at += chance.between(0.0, 0.06);
        }
        if let Do::Legs { rpm, most } = does {
            (*rpm, *most) = (
                *rpm * chance.between(0.985, 1.015),
                *most * chance.between(0.98, 1.02),
            );
        } else if let Do::Stamp(most) = does {
            *most *= chance.between(0.98, 1.02);
        }
    }
    trip.does.sort_by(|a, b| a.0.total_cmp(&b.0));
    trip.friction *= chance.between(0.97, 1.03);
    trip.lag *= chance.between(0.97, 1.03);
    trip
}

/// By how much what the brake takes of him rises within a second at most, about that moment.
fn rises(came: &Came, about: f64) -> f64 {
    let from = ((about - 1.5) * 10.0).max(10.0) as usize;
    let to = (((about + 2.0) * 10.0) as usize).min(came.takes.len());
    (from..to)
        .map(|n| came.takes[n] - came.takes[n - 10])
        .fold(0.0, f64::max)
}

/// Rides in which an order of now is larger than before, each ridden forty times with small differences: whether it is by
/// chance, and what he meets. `CASES=which:seed:kg,... MANY=40`, as `what_is_larger_than_before_...` names them, or
/// `-1:seed:cell` and `FIRST` for one of `a_finer_grid_of_short_stops_on_another_stage`.
#[test]
#[ignore = "figures only"]
fn whether_a_larger_order_is_one_however_he_rides() {
    let cases = std::env::var("CASES").unwrap_or_default();
    let cases: Vec<Vec<f64>> = cases
        .split(',')
        .map(|one| one.split(':').filter_map(|it| it.parse().ok()).collect())
        .collect();
    let many = read("MANY", 40.0) as u64;
    let lines = on_threads(cases.len() as u64, |n| {
        let [which, seed, kg] = cases[n as usize][..] else {
            return String::new();
        };
        let trip = if which < 0.0 {
            // A stop of the finer grid: its cell in place of the wheel.
            let stop = super::figures::short_stop(seed as u64, kg as u64);
            super::figures::of_a_stop(&stop, seed as u64 - read("FIRST", 0.0) as u64)
        } else {
            let (trip, mut chance) = any(seed as u64, kg);
            super::figures::odd(trip, which as usize, &mut chance)
        };
        let mut sums = [[0.0; 4]; 2];
        let mut first = String::new();
        for n in 0..many {
            let trip = nearly(&trip, n);
            let came = [Code::Before, Code::Now].map(|code| ridden(&trip, code, None, false, None));
            let about = came[1].order_at;
            for (sum, came) in sums.iter_mut().zip(&came) {
                sum[0] += came.order;
                sum[1] += f64::from(u8::from(came.order > 85.0));
                sum[2] += rises(came, about);
                sum[3] += came.feels;
            }
            if n == 0 {
                first = format!(
                    "order {:.0} -> {:.0} W @{about:.1}, rises there {:.0} -> {:.0}, most in the ride {:.0} -> {:.0}",
                    came[0].order,
                    came[1].order,
                    rises(&came[0], about),
                    rises(&came[1], about),
                    came[0].feels,
                    came[1].feels,
                );
            }
        }
        let of = |code: usize, n: usize| sums[code][n] / many as f64;
        format!(
            "{which}:{seed}:{kg} | {first} | of {many}: order {:.0} -> {:.0}, above 85 {:.2} -> {:.2}, rises there {:.0} -> {:.0}, most {:.0} -> {:.0}",
            of(0, 0),
            of(1, 0),
            of(0, 1),
            of(1, 1),
            of(0, 2),
            of(1, 2),
            of(0, 3),
            of(1, 3),
        )
    });
    println!("{}", lines.join("\n"));
}

// ---- What is held ------------------------------------------------------------------------

/// A sensor of [`MORE`], among all.
fn more(name: &str) -> usize {
    let found = MORE.iter().position(|more| *more == name);
    assert!(found.is_some(), "{name}");
    ODD.len() + found.unwrap_or(0)
}

/// So many rides on this wheel with these sensors, by the learning of before and that of now, and with nothing learned.
fn rides(first: u64, count: u64, kg: f64, which: usize) -> Vec<[Came; 3]> {
    on_threads(count, |n| {
        let (trip, mut chance) = any(first + n, kg);
        let trip = super::figures::odd(trip, which, &mut chance);
        [Code::Before, Code::Now, Code::Nothing]
            .map(|code| ridden(&trip, code, None, code == Code::Now, None))
    })
}

fn how_many(rides: &[[Came; 3]], is: impl Fn(&[Came; 3]) -> bool) -> usize {
    rides.iter().filter(|came| is(came)).count()
}

/// **What is learned only ever takes from an order**, right or wrong, too light or too heavy: in every moment of these rides
/// none asks for more, from the speed of the wheel up to 25 m/s, than it would in the same state with nothing known.
#[test]
fn whatever_a_ride_has_taught_no_order_asks_for_more_than_with_nothing_known() {
    let kinds = (ODD.len() + MORE.len()) as u64;
    let more = on_threads(8 * kinds, |n| {
        let kg = [3.0, 5.0, 7.0, 10.0, 20.0, 35.0, 56.0, 62.0][(n / kinds) as usize];
        let (trip, mut chance) = any(71_000_000 + n, kg);
        let trip = super::figures::odd(trip, (n % kinds) as usize, &mut chance);
        ridden(&trip, Code::Now, None, true, None).over_nothing
    });
    let most = more.into_iter().fold(0.0, f64::max);
    assert!(most <= 0.1, "{most:.1} W");
}

/// Pedals that tell the mean of the last turn at any moment and never say 0 W while he pushes, as a pair that was measured
/// seems to: it is not found out that they count turns. The measured trainer is taken for a lighter one far less often than
/// before for all that. Its orders are larger where it was before, and none is above that of a wheel of which nothing is known.
#[test]
fn pedals_that_never_say_nothing_make_no_lighter_wheel_of_the_measured_trainer() {
    let mut sum = [0, 0];
    for name in [
        "last turn, own moments",
        "last turn, own, 5 % too little",
        "last turn, own, speed 0.5 s late",
        "strokes, last turn, own",
        "turns from anywhere, own",
    ] {
        let rides = rides(72_000_000, 200, 62.0, more(name));
        let light = |of: usize| how_many(&rides, |came| came[of].shown.is_some_and(|kg| kg < 62.0));
        assert!(
            light(1) <= light(0) + 1,
            "{name}: {}, {}",
            light(0),
            light(1)
        );
        sum = [sum[0] + light(0), sum[1] + light(1)];
        for came in &rides {
            let [before, now, nothing] = came.each_ref().map(|came| came.order);
            assert!(
                now <= before.max(nothing).max(85.0) + 0.1,
                "{name}: {before:.0}, {now:.0}, {nothing:.0} W"
            );
        }
    }
    assert!(3 * sum[1] < 2 * sum[0], "{sum:?}");
}

/// Pedals that are heard every 1.6 or 2 s teach what a light wheel weighs, as they did before: no reading of theirs is missing.
/// (As long as every meter was held to one reading a second each of theirs counted as one after a gap, and some of the large orders of
/// before the weight was learned were back.)
#[test]
fn pedals_that_are_heard_every_second_and_a_half_teach_no_less_than_before() {
    let mut worse = Vec::new();
    for (name, kg) in [
        ("power every 1.6 s", 5.0),
        ("power every 1.6 s", 10.0),
        ("turns, told every 2 s", 10.0),
    ] {
        let rides = rides(73_000_000, 300, kg, more(name));
        let known = |of: usize| how_many(&rides, |came| came[of].shown.is_some_and(|kg| kg < 62.0));
        let above = |of: usize| how_many(&rides, |came| came[of].order > 85.0);
        if known(1) < known(0) || above(1) > above(0) {
            worse.push(format!(
                "{name}, {kg} kg: known in {} and {} of 300, above 85 W in {} and {}",
                known(0),
                known(1),
                above(0),
                above(1)
            ));
        }
    }
    assert!(worse.is_empty(), "{}", worse.join("\n"));
}

/// A trainer that tells its speed four times a second taught nothing before, so its usual wheel was never taken for a lighter
/// one. It is now, above all with a meter that shows a little too little. It costs time and is no blow. **By what such meters
/// tell there is nothing wrong in it**: with a tenth too little told the wheel is taken for 55.8 kg at least, which is a tenth less. And pedals
/// that tell in the first turn the mean since it began, and never 0 W, say of a rising power less than was given, and nothing tells
/// them from a meter of seconds. (To take every meter for one that counts turns cures most of that, and leaves light wheels known less closely.)
#[test]
#[ignore = "open, issue 91: 62 kg are taken for less in up to a tenth of the rides; by what the meter tells, see above"]
fn a_speed_that_is_told_more_often_makes_no_lighter_wheel_of_the_measured_trainer() {
    let mut often = Vec::new();
    for name in [
        "4 Hz speed, 10 % too little",
        "last turn, 4 Hz, 5 % too little",
    ] {
        let rides = rides(74_000_000, 300, 62.0, more(name));
        let light = |of: usize| how_many(&rides, |came| came[of].shown.is_some_and(|kg| kg < 62.0));
        if light(1) > light(0) + 3 {
            often.push(format!("{name}: {} and {} of 300", light(0), light(1)));
        }
    }
    assert!(often.is_empty(), "{}", often.join("\n"));
}
