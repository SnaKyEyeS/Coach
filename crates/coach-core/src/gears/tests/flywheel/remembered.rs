//! What earlier rides have shown of the wheel, right or wrong, taken into a ride: it only takes from an order, and
//! where it says nothing new every order is the one of before.

use super::stops::{FLYWHEELS, Known, LATE, most, stops};
use super::*;
use crate::flywheel::{REMEMBERED_RIDES, remembered};

/// From a third of a kilogram to more than anybody has. What is under [`TrainerFigures::lightest_flywheel`] by half is
/// no memory.
const MEMORIES: [f64; 7] = [0.3, 3.0, 9.0, 30.0, 61.0, 80.0, 400.0];

fn remembering(most: f64) -> TrainerFigures {
    TrainerFigures {
        shown_flywheel: Some(most),
        ..trainer()
    }
}

/// **Whatever is remembered, right or wrong, no order is larger for it than with nothing remembered, in the same state**, at
/// the speed of the wheel and at any higher one: at every moment of these rides, before the ride has shown anything of its
/// own and after.
#[test]
fn no_memory_makes_an_order_larger() {
    let mut smaller = 0;
    for mass in [5.0, 20.0, 62.0] {
        for odd in ODD {
            ride(mass, odd, 160, |gears, on, at| {
                let order = |memory: Option<f64>| {
                    let mut gears = gears.clone();
                    gears.flywheel.remember(memory);
                    (gears.road(on, at), gears.wheel.speed(at))
                };
                let (without, speed) = order(None);
                let legs = gears.legs.cadence(at).map(|rpm| gears.wheel_speed(rpm));
                let from = speed.unwrap_or(0.0).max(legs.unwrap_or(0.0));
                for memory in MEMORIES {
                    let (with, _) = order(Some(memory));
                    for more in [0.0, 0.5, 1.0, 2.0, 4.0, 8.0] {
                        let at_speed = |road| force(road, from + more, 80.0);
                        let (now, before) = (at_speed(&with), at_speed(&without));
                        let of = format!("{mass} kg, {odd:?}, {at:?}, {memory} kg, +{more} m/s");
                        let steps = 2.0 * a_step(80.0) + 0.005 * (from + more).powi(2);
                        assert!(now <= before + steps, "{of}: {now} {before} N");
                        smaller += u32::from(now < before - 1.0);
                    }
                }
            });
        }
    }
    assert!(smaller > 100, "{smaller}");
}

/// Every order of a ride with this in memory, and of the same ride without.
fn orders(mass: f64, odd: Odd, memory: f64) -> [Vec<SimulationParameters>; 2] {
    [remembering(memory), trainer()].map(|trainer| {
        let mut orders = Vec::new();
        ride_on(trainer, mass, odd, 600, |gears, _, _| {
            orders.push(gears.asked)
        });
        orders
    })
}

/// A wheel of the usual weight, or a heavier one, and what it has shown of itself, which by these sensors is never less than the
/// usual 62 kg (by pedals that measure whole turns it can be): every order is, to the bit, the one with nothing remembered. Nor does something change that no wheel can be.
#[test]
fn what_a_usual_flywheel_has_shown_changes_no_order() {
    for mass in [62.0, 100.0] {
        for odd in ODD {
            let shown = learned(mass, odd, 600).pop().flatten().unwrap_or(f64::NAN);
            assert!(shown > 62.0, "{mass} kg, {odd:?}: {shown}");
            for memory in [shown, 0.3, f64::NAN] {
                let [with, without] = orders(mass, odd, memory);
                assert_eq!(with, without, "{mass} kg, {odd:?}, {memory} kg remembered");
            }
        }
    }
}

/// What is remembered says how fast the wheel may be from the first second on; once the ride has shown as much itself it has
/// no part any more.
#[test]
fn a_memory_counts_until_the_ride_has_shown_as_much() {
    let (mut before, mut after) = (0, 0);
    ride_on(remembering(9.0), 5.0, NOTHING, 120, |gears, _, at| {
        let span = gears.span(gears.legs.cadence(at), &gears.had(false), at);
        if gears.flywheel.at_most().is_none_or(|most| most > 9.0) {
            assert!(span.fastest >= span.shown, "{at:?}: {span:?}");
            before += u32::from(span.fastest > span.shown);
        } else {
            assert_eq!(span.fastest.to_bits(), span.shown.to_bits(), "{at:?}");
            after += 1;
        }
    });
    assert!(before > 3 && after > 60, "{before} and {after}");
    // No wheel is lighter than half of what is thought possible, and 62 kg are the usual ones.
    let lighter = |most| Flywheel::new(&remembering(most)).lighter_as_remembered();
    assert_eq!((lighter(9.0), lighter(2.5)), (Some(4.5), Some(1.25)));
    for nothing in [2.4, 0.0, -3.0, 62.0, 80.0, f64::NAN, f64::INFINITY] {
        assert_eq!(lighter(nothing), None, "{nothing} kg");
    }
}

/// Ride after ride on one trainer, each beginning with what those before have shown. What is wrong, too low or too high, is
/// not for ever: a wheel of 62 kg that a bad sensor once made one of 8 is the usual one again after five rides, and on a
/// light wheel under a trainer that was a heavy one the first ride that shows it is enough.
#[test]
fn a_wrong_memory_is_put_right_by_the_rides_that_follow() {
    let next = |shown: &[f64], mass: f64| {
        let before = remembered(shown.iter().rev().copied());
        let trainer = TrainerFigures {
            shown_flywheel: before,
            ..trainer()
        };
        let mut found = None;
        ride_on(trainer, mass, NOTHING, 120, |gears, _, _| {
            found = gears.flywheel_at_most();
        });
        (before, found.unwrap_or(f64::NAN))
    };
    let mut shown = vec![8.0];
    for _ in 0..REMEMBERED_RIDES {
        let (before, found) = next(&shown, 62.0);
        assert!(
            before == Some(8.0) && found > 62.0,
            "{shown:?}, then {found}"
        );
        shown.push(found);
    }
    assert!(
        next(&shown, 62.0).0.is_some_and(|most| most > 62.0),
        "{shown:?}"
    );

    let mut shown = vec![80.0; REMEMBERED_RIDES];
    let (before, found) = next(&shown, 5.0);
    shown.push(found);
    assert!(
        before == Some(80.0) && next(&shown, 5.0).0 == Some(found) && found < 12.0,
        "{shown:?}"
    );
}

/// Memories of a wheel of so many kg: a true one, one that is too high, as of a heavier wheel, and one that is too low.
pub(super) fn memories(flywheel: f64) -> [(&'static str, f64); 3] {
    [
        ("true", 1.25 * flywheel),
        ("too high", (3.0 * flywheel).max(40.0)),
        ("too low", 3.0),
    ]
}

/// **After no stop is an order worse for what is remembered**, true, too high or too low: stops of three and eight seconds
/// in any gear on any slope, by a ride that begins with a memory and by the same one without. In each cell the worst until
/// the next order is no more than 10 W above the worst without.
///
/// But for a speed that is told two seconds late while the bicycle's own gear is not known yet, as with the weight itself:
/// there a smaller order can leave more to come when the wheel is faster (68 and 153 W found, on 6 kg).
#[test]
fn after_no_stop_is_an_order_worse_for_what_is_remembered() {
    let cells = |flywheel: f64| {
        let mut found = Vec::new();
        for (late, long, is_known) in LATE.into_iter().flat_map(|late| {
            [3, 8]
                .into_iter()
                .flat_map(move |long| [true, false].map(|known| (late, long, known)))
        }) {
            let each = |known| -> Vec<f64> {
                let some = stops(flywheel, late, long, is_known).step_by(2);
                some.map(|stop| most(stop, known, |_, _, _| {})).collect()
            };
            let without = each(Known::ByThisRide);
            let more = if late == Some(2) && !is_known {
                100.0
            } else {
                10.0
            };
            for (what, memory) in memories(flywheel) {
                let gear = if is_known { "known" } else { "not known" };
                let of = format!("{flywheel} kg, {what}, {late:?} s late, {long} s, gear {gear}");
                found.push((of, more, without.clone(), each(Known::Remembered(memory))));
            }
        }
        found
    };
    let wheels = [3.0, 5.0, 6.0, 7.0, 14.0, 62.0];
    let all: Vec<_> = std::thread::scope(|scope| {
        let each = wheels.map(|flywheel| scope.spawn(move || cells(flywheel)));
        each.into_iter()
            .flat_map(|cell| cell.join().unwrap_or_default())
            .collect()
    });
    assert_eq!(all.len(), 288);
    let worst = |of: &[f64]| of.iter().copied().fold(0.0, f64::max);
    let above = |of: &[f64]| of.iter().filter(|watts| **watts > 85.0).count();
    let mut worse = Vec::new();
    let mut blows = [0, 0];
    for (of, more, without, with) in &all {
        let (before, now) = (worst(without), worst(with));
        blows = [blows[0] + above(without), blows[1] + above(with)];
        if now > before + more {
            worse.push(format!("{of}: {before:.0} W without, {now:.0} with"));
        }
    }
    assert!(worse.is_empty(), "{}", worse.join("\n"));
    assert!(2 * blows[1] < blows[0], "above 85 W: {blows:?}");
}

/// What rides of this kind show of a wheel of so many kg, one after the other: a minute in any gear on any slope, one
/// stop, and some seconds more.
fn shown_by_rides(flywheel: f64, late: usize) -> Vec<Option<f64>> {
    let all = stops(flywheel, Some(late), 8, true);
    // A stop's neighbours are of the same gear: rides follow each other in any order.
    let all: Vec<_> = all.collect();
    let mixed = (0..all.len()).map(|n| all[n * 77 % all.len()]);
    mixed
        .map(|stop| {
            let mut shown = None;
            most(stop, Known::ByThisRide, |gears, _, _| {
                shown = gears.flywheel.at_most();
            });
            shown
        })
        .collect()
}

/// In how many of such rides the weight is known from the first second on, for the memory of those before, and how near
/// it is to the true one.
#[test]
#[ignore = "figures only: how often a ride shows the wheel, and what several remember"]
fn how_often_the_wheel_is_known_from_the_first_second() {
    for late in [0, 1, 2] {
        for flywheel in FLYWHEELS {
            let shown = shown_by_rides(flywheel, late);
            let light = |most: &Option<f64>| most.is_some_and(|most| most < 62.0);
            let by_itself = shown.iter().filter(|most| light(most)).count();
            print!(
                "{late} s late, {flywheel:4} kg: {by_itself:3} of {} show it",
                shown.len()
            );
            for rides in [1, 3, 5, 8] {
                let known: Vec<_> = (30..shown.len())
                    .map(|ride| {
                        let before = shown[..ride].iter().rev().flatten().copied();
                        remembered(before.take(rides))
                    })
                    .collect();
                let light: Vec<f64> = known
                    .iter()
                    .filter(|most| light(most))
                    .flatten()
                    .copied()
                    .collect();
                let mean = light.iter().sum::<f64>() / light.len().max(1) as f64;
                let (least, most) = light.iter().fold((f64::INFINITY, 0.0_f64), |(a, b), kg| {
                    (a.min(*kg), b.max(*kg))
                });
                print!(
                    " | {rides}: {:3.0} %, {:.2} ({:.2} to {:.2}) times",
                    100.0 * light.len() as f64 / known.len() as f64,
                    mean / flywheel,
                    least / flywheel,
                    most / flywheel
                );
            }
            println!();
        }
    }
}
