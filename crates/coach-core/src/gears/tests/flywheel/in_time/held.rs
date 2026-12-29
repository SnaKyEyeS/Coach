//! What the learning is held to, against that of before in the very same rides.

use super::figures::{CELLS, ODD, WHEELS, any, odd, of_a_stop, on_threads, short_stop};
use super::*;
use crate::flywheel::remembered;

/// Which of [`ODD`] that is.
fn which(name: &str) -> usize {
    let found = ODD.iter().position(|odd| *odd == name);
    assert!(found.is_some(), "{name}");
    found.unwrap_or(0)
}

fn is_light(came: &Came) -> bool {
    came.shown.is_some_and(|most| most < 62.0)
}

/// One start from a wheel that the trainer has told to stand for three seconds, and half a minute of riding.
fn a_start(flywheel: f64, development: f64, meter: Pedals) -> Trip {
    let mut trip = Trip::new(flywheel);
    (trip.development, trip.meter) = (development, meter);
    trip.does = vec![
        (0.0, Do::Shift(-30)),
        (0.0, Do::Shift(9)),
        (
            3.4,
            Do::Legs {
                rpm: 82.0,
                most: 300.0,
            },
        ),
    ];
    trip.seconds = 33.0;
    trip
}

/// **The trainer that was measured is told what it was told before, order for order**, by whatever is wrong with a meter
/// that counts every moment: it shows a tenth too little or too much, it counts one leg twice, its power or the speed is
/// told late, the speed is smoothed, too low or too high, or told four times a second. The one exception is where the wheel was
/// taken for a lighter one before, and is not any more.
#[test]
fn the_measured_trainer_is_told_the_same_by_every_meter_that_does_not_count_turns() {
    const SAME: [&str; 14] = [
        "as it should be",
        "10 % too little",
        "10 % too much",
        "one leg of two, 50 %",
        "one leg of two, 45 %",
        "power a second late",
        "speed a second late",
        "speed two seconds late",
        "4 Hz speed",
        "speed smoothed over 1.5 s",
        "0.62 of the speed",
        "0.6 of the speed",
        "says nothing when it stands",
        "says the last when it stands",
    ];
    let all = on_threads(14 * 40, |n| {
        let (trip, mut chance) = any(500_000 + n, 62.0);
        let name = SAME[(n % 14) as usize];
        let trip = odd(trip, which(name), &mut chance);
        let [before, now] =
            [Code::Before, Code::Now].map(|code| ridden(&trip, code, None, false, None));
        let differs = before.orders != now.orders;
        let of = format!("{name}, {n}: {:.1?} and {:.1?}", before.shown, now.shown);
        (
            differs,
            differs && !(is_light(&before) && !is_light(&now)),
            of,
        )
    });
    let differ = all.iter().filter(|it| it.0).count();
    assert!(differ < 14, "{differ}");
    let wrong: Vec<_> = all.iter().filter(|it| it.1).map(|it| &it.2).collect();
    assert!(wrong.is_empty(), "{wrong:?}");
}

/// **And it is taken for a lighter one no more often than before**, whatever its sensors are: above all with pedals that count
/// whole turns, which is what it is ridden with. Where an order is another one for it, none is above what any may bring.
#[test]
fn the_measured_trainer_is_taken_for_a_lighter_one_no_more_often_than_before() {
    const ALL: [&str; 12] = [
        "10 % too little",
        "10 % too much",
        "whole turns",
        "whole turns, 5 % too little",
        "one leg of two, 50 %",
        "one leg of two, 45 %",
        "one leg, whole turns, 45 %",
        "power a second late",
        "speed a second late",
        "moments of their own",
        "moments of their own, whole turns",
        "the same, whole turns",
    ];
    let each = 600;
    let all = on_threads(12 * each, |n| {
        let (trip, mut chance) = any(700_000 + n, 62.0);
        let trip = odd(trip, which(ALL[(n % 12) as usize]), &mut chance);
        [Code::Before, Code::Now].map(|code| ridden(&trip, code, None, false, None))
    });
    let light = |of: usize, code: usize| {
        let of_these = all.iter().skip(of).step_by(12);
        of_these.filter(|both| is_light(&both[code])).count()
    };
    let mut sum = [0, 0];
    for (of, name) in ALL.iter().enumerate() {
        let [before, now] = [0, 1].map(|code| light(of, code));
        // Two of 600 are chance.
        assert!(now <= before + 2, "{name}: {before} before, {now} now");
        sum = [sum[0] + before, sum[1] + now];
    }
    assert!(2 * sum[1] < sum[0], "{sum:?}");
    for (n, [before, now]) in all.iter().enumerate() {
        let of = format!("{n}: {:.0} W before, {:.0} now", before.order, now.order);
        assert!(now.order <= 85.0 || now.order <= before.order + 0.1, "{of}");
    }
}

/// An order comes once a second at a moment that hangs on when the ride was opened, and the trainer tells at one of its own:
/// anything from nothing to a second lies between them, and it stays so for the whole ride. It makes no difference to
/// what a start teaches.
#[test]
fn a_start_teaches_at_whatever_moment_of_the_second_the_orders_come() {
    let mut unknown = Vec::new();
    for tenth in 0..10 {
        for flywheel in [5.0, 7.0, 10.0] {
            let mut trip = a_start(flywheel, 7.5, Pedals::Turns);
            trip.orders = 0.05 + 0.1 * f64::from(tenth);
            let shown = ridden(&trip, Code::Now, None, false, None).shown;
            if shown.is_none_or(|most| most >= 62.0) {
                unknown.push(format!("{flywheel} kg, {:.2} s: {shown:?}", trip.orders));
            }
        }
    }
    assert!(unknown.is_empty(), "{}", unknown.join("\n"));
}

/// Two or four speeds a second say of a start what one does. (The last but one of them is no second old: as long as only that
/// one was looked at such a trainer taught nothing.)
#[test]
fn a_trainer_that_tells_its_speed_more_often_teaches_as_well() {
    let mut unknown = Vec::new();
    for every in [1.0, 0.5, 0.25] {
        for flywheel in [5.0, 10.0, 20.0] {
            let mut trip = a_start(flywheel, 7.5, Pedals::Mean);
            trip.speed.every = every;
            let shown = ridden(&trip, Code::Now, None, false, None).shown;
            if shown.is_none_or(|most| most >= 62.0) {
                unknown.push(format!("{flywheel} kg, every {every} s: {shown:?}"));
            }
        }
    }
    assert!(unknown.is_empty(), "{}", unknown.join("\n"));
}

/// Nor less than it did before in any kind of ride, though that was only through the holes that refused speeds leave.
#[test]
fn a_trainer_that_tells_four_times_a_second_teaches_no_less_than_before() {
    let all = on_threads(500, |n| {
        let (trip, mut chance) = any(300_000 + n, 4.0);
        let trip = odd(trip, which("4 Hz speed"), &mut chance);
        [Code::Before, Code::Now].map(|code| ridden(&trip, code, None, false, None).shown.is_some())
    });
    let [before, now] = [0, 1].map(|code| all.iter().filter(|it| it[code]).count());
    assert!(now >= before && now > 450, "{before} before, {now} now");
}

/// **Short stops bring no more blows on any wheel than before**, with sensors and orders at moments of their own and every
/// other pedal by whole turns: two stops in each of 2,025 cells of wheel, lateness, length, gear and slope. (By the
/// cell, with a hundred times as many: `a_finer_grid_of_short_stops_on_another_stage`.)
#[test]
fn short_stops_bring_no_more_blows_on_any_wheel() {
    let all = on_threads(2 * CELLS, |n| {
        let stop = short_stop(40_000 + n / CELLS, n % CELLS);
        let trip = of_a_stop(&stop, n);
        let [before, now] = [Code::Before, Code::Now].map(|code| {
            let came = ridden(&trip, code, None, false, None);
            came.goes.last().map_or(0.0, |go| go.order)
        });
        (stop.flywheel, before, now)
    });
    let mut sum = [0, 0];
    for flywheel in WHEELS {
        let of_these = || all.iter().filter(|it| it.0.total_cmp(&flywheel).is_eq());
        let above = |of: fn(&(f64, f64, f64)) -> f64| of_these().filter(|it| of(it) > 85.0).count();
        let most = |of: fn(&(f64, f64, f64)) -> f64| of_these().map(of).fold(0.0, f64::max);
        let (before, now) = (above(|it| it.1), above(|it| it.2));
        assert!(now <= before, "{flywheel} kg: {before} before, {now} now");
        let (worst, of_now) = (most(|it| it.1), most(|it| it.2));
        assert!(
            of_now <= worst + 10.0,
            "{flywheel} kg: {worst:.0} W before, {of_now:.0} now"
        );
        sum = [sum[0] + before, sum[1] + now];
    }
    assert!(sum[1] < sum[0], "{sum:?}");
}

/// **And in whole rides more large orders are gone than new**: four goes with stops, stamps, slopes and shifts, on seven
/// wheels with every kind of sensor. In single rides one is larger, for a ride goes another way.
#[test]
fn in_whole_rides_more_large_orders_are_gone_than_new() {
    const WHEELS: [f64; 7] = [3.0, 4.0, 5.0, 7.0, 10.0, 20.0, 40.0];
    let all = on_threads(7 * 25 * 24, |n| {
        let (trip, mut chance) = any(900_000 + n, WHEELS[(n % 7) as usize]);
        let trip = odd(trip, (n / 7 % 25) as usize, &mut chance);
        [Code::Before, Code::Now].map(|code| ridden(&trip, code, None, false, None).order)
    });
    let new = all
        .iter()
        .filter(|it| it[1] > 85.0 && it[1] > it[0] + 5.0)
        .count();
    let gone = all
        .iter()
        .filter(|it| it[0] > 85.0 && it[1] < it[0] - 5.0)
        .count();
    let above = |code: usize| all.iter().filter(|it| it[code] > 85.0).count();
    let of = format!(
        "{new} new, {gone} gone, {} before, {} now",
        above(0),
        above(1)
    );
    assert!(2 * new < gone && above(1) < above(0), "{of}");
}

/// Rides in a row, each with what the last five that showed anything have shown, on a usual wheel with pedals that count whole
/// turns and show 5 % too little: how many begin with it taken for a lighter one. A wrong lesson costs time for five
/// rides, and there are fewer of them.
#[test]
fn fewer_rides_begin_with_a_usual_wheel_taken_for_a_lighter_one() {
    let all = on_threads(120, |rider| {
        let mut left: [Vec<f64>; 2] = [vec![], vec![]];
        let mut light = [0, 0];
        for ride in 0..8 {
            let (trip, mut chance) = any(950_000 + 10 * rider + ride, 62.0);
            let trip = odd(
                trip,
                which("moments of their own, whole turns"),
                &mut chance,
            );
            let trip = Trip {
                shows: 0.95,
                ..trip
            };
            for (n, code) in [Code::Before, Code::Now].into_iter().enumerate() {
                let memory = remembered(left[n].iter().rev().copied());
                light[n] += u32::from(memory.is_some_and(|most| most < 62.0));
                let came = ridden(&trip, code, memory, false, None);
                left[n].extend(came.shown.map(|kg| (kg * 10.0).ceil() / 10.0));
            }
        }
        light
    });
    let [before, now] = [0, 1].map(|n| all.iter().map(|light| light[n]).sum::<u32>());
    assert!(now < before, "{before} before, {now} now, of 960");
}

/// Even riding with 100 W at 9 m/s for a minute, and then what the trainer tells; his cadence, if it is known.
fn taught_by(tells: &[f32], rpm: Option<f32>) -> Option<f64> {
    let mut gears = VirtualGears::new(GearsConfig::default(), trainer(), riding(), Instant(0));
    gears.begin(alone(0.0), MetresPerSecond(0.0), Instant(0));
    let on = Riding {
        load: alone(0.0),
        is_light: false,
        is_pending: false,
    };
    let even = core::iter::repeat_n(9.0, 60);
    for (second, speed) in (1..).zip(even.chain(tells.iter().copied())) {
        let at = Instant(second * 1000);
        if let Some(rpm) = rpm {
            gears.cadence(Rpm(rpm), at);
        }
        gears.effort(Watts(100), at);
        gears.trainer_speed(MetresPerSecond(speed), at);
        gears.road(on, Instant(second * 1000 + 100));
        gears.road_taken();
    }
    gears.flywheel.at_most()
}

/// A trainer that was caught telling a speed that cannot be is not believed again before it has told one that the energy
/// bears out, and until then it teaches nothing either: from 6.4 to 9 m/s in a second would be a wheel of some 8 kg.
#[test]
fn a_trainer_that_was_caught_teaches_nothing_until_it_is_borne_out() {
    let tells = [
        3.0, 3.0, 3.0, 3.0, 3.0, 6.4, 6.4, 6.4, 9.0, 9.0, 9.0, 9.0, 9.0,
    ];
    assert_eq!(taught_by(&tells, Some(72.0)), None);
}

/// Nor does a speed that the wheel cannot have by the energy that went into it, also where nobody tells how fast his legs
/// turn, against which it would be held.
#[test]
fn a_speed_that_the_wheel_cannot_have_teaches_nothing_without_a_cadence_either() {
    for rpm in [None, Some(20.0), Some(72.0)] {
        let tells = [0.0, 0.0, 2.0, 2.0, 9.0, 9.0, 9.0, 9.0, 9.0];
        assert_eq!(taught_by(&tells, rpm), None, "{rpm:?}");
    }
}
