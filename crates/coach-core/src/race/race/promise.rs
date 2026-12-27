//! The promise about the help that holds a wheel, judged from places on the road alone: the
//! rule of `sight.rs` and its numbers are not asked. Written by an independent reviewer of the
//! rule (2026-12-26).
#![allow(clippy::unwrap_used)]

use super::*;
use crate::race::plan::{BotPlan, Level, RacePlan, Style};
use crate::race::shelter::BICYCLE_LENGTH;

fn race(seed: u32, bots: usize, course: &Course) -> Race {
    let styles = [
        Style::Steady,
        Style::Attacker,
        Style::Sprinter,
        Style::WheelSucker,
    ];
    let bots = (0..bots).map(|n| BotPlan {
        name: format!("Bot {n}"),
        level: Level::WattsPerKg(3.1 + 0.1 * ((n * 7 + seed as usize) % 8) as f64),
        mass_kg: None,
        style: styles[(n + seed as usize) % styles.len()],
        orders: Vec::new(),
    });
    let plan = RacePlan {
        name: "Test".into(),
        seed,
        laps: 1,
        neutral_m: 0,
        bots: bots.collect(),
        groups: Vec::new(),
    };
    let resolved = plan.resolve(Watts(250), 70.0, course).unwrap();
    Race::new(
        &resolved,
        course.clone(),
        RidingParameters::default().with_rider(70.0),
    )
}

fn flat(metres: f64, width_m: f64) -> Course {
    let course = Course::from_gradients(&[(Metres(metres), GradePercent(0.0))]).unwrap();
    course.on_a_road_of(Metres(width_m))
}

/// Of every bot: the road between its rear wheel and his front wheel, and how far aside it is.
fn around(race: &Race) -> Vec<(f64, f64)> {
    let me = race.state.riders[HUMAN].place();
    let bots = race.state.riders[1..].iter().map(Rider::place);
    bots.map(|bot| {
        (
            bot.along_m - me.along_m - BICYCLE_LENGTH,
            (bot.aside_m - me.aside_m).abs(),
        )
    })
    .collect()
}

/// Somebody restless: he sprints, coasts and dawdles, and else goes by the number he is told.
fn legs(race: &Race, second: u32, seed: u32) -> Watts {
    let wheel = race
        .human()
        .wheel
        .map_or(230.0, |wheel| 1.02 * wheel.power_w);
    Watts(match (second / 11 + seed) % 7 {
        0 if second % 11 < 5 => 0,
        1 if second % 11 < 7 => 650,
        2 => 320,
        3 => 110,
        _ => wheel.min(500.0) as i16,
    })
}

/// The speed that his own bicycle would have with his power, his air and no help tells the brake;
/// a whole bicycle ahead of him in his way tells a wheel. Not one step with the first and without
/// the second, over whole races of somebody restless.
#[test]
fn a_restless_rider_is_braked_only_with_a_bicycle_ahead_of_him() {
    let (mut braked, mut beside) = (0, 0);
    for (width_m, bots, seed) in [
        (6.0, 4, 1),
        (6.0, 11, 2),
        (6.0, 20, 3),
        (3.0, 4, 4),
        (3.0, 11, 5),
        (3.0, 20, 6),
        (3.0, 20, 7),
    ] {
        let mut race = race(seed, bots, &flat(4000.0, width_m));
        let mut step = 0;
        while race.state.riders[HUMAN].finished_s.is_none() {
            let power = legs(&race, step / 10, seed);
            let (before, mut alone) = (around(&race), race.state.riders[HUMAN].bike.clone());
            race.advance(power, STEP);
            step += 1;
            let me = &race.state.riders[HUMAN];
            alone.advance_sheltered(power, GradePercent(0.0), me.shelter, 0.0, STEP);
            if me.bike.state().speed_mps < alone.state().speed_mps - 1e-9 {
                braked += 1;
                let is_behind = before
                    .iter()
                    .any(|(gap, aside)| *gap > 0.0 && *gap < 15.0 && *aside < 0.42);
                assert!(
                    is_behind,
                    "{width_m} m, {bots} bots, {seed}, step {step}: {before:?}"
                );
            }
            beside +=
                u32::from(before.iter().any(|(gap, aside)| {
                    *gap <= 0.0 && *gap > -2.0 * BICYCLE_LENGTH && *aside < 0.6
                }));
        }
    }
    assert!(braked > 300 && beside > 500, "{braked} {beside}");
}

/// The rule must not be so narrow that he loses his wheels by it: who gives what the wheel takes
/// is on one, by the places alone, for as much of the race as he was before the rule.
#[test]
fn he_still_holds_wheels_for_much_of_a_race() {
    let (mut held, mut steps) = (0, 0);
    for seed in 0..12 {
        let mut race = race(
            seed,
            11,
            &flat(4000.0, if seed % 2 == 0 { 6.0 } else { 3.0 }),
        );
        while race.state.riders[HUMAN].finished_s.is_none() {
            // By the speed of the nearest one ahead and his own air, told or not.
            let me = &race.state.riders[HUMAN];
            let near = race.state.riders[1..].iter().zip(around(&race));
            let near = near.filter(|(_, (gap, _))| (0.0..12.0).contains(gap));
            let near =
                near.min_by(|(_, one), (_, other)| (one.0 + one.1).total_cmp(&(other.0 + other.1)));
            let watts = near.map_or(230.0, |(bot, (gap, _))| {
                let takes = me.bike.parameters().power_at(
                    bot.bike.state().speed_mps,
                    GradePercent(0.0),
                    me.shelter,
                    0.0,
                );
                (1.02 * takes + 30.0 * (gap - 1.0).clamp(0.0, 5.0)).min(450.0)
            });
            race.advance(Watts(watts as i16), STEP);
            steps += 1;
            held += u32::from(race.human().stance == Stance::Holding);
        }
    }
    let share = f64::from(held) / f64::from(steps);
    assert!(share > 0.40, "{share}");
}

/// The same race twice, and one that is saved and carried on all the while, are one to the last bit;
/// on roads of widths where a line used to lie beyond the edge by a rounding too.
#[test]
fn saved_and_carried_on_it_is_the_same_race_on_any_width() {
    for (width_m, bots) in [
        (3.01, 11),
        (3.01, 20),
        (3.25, 11),
        (3.25, 20),
        (3.7, 11),
        (3.7, 20),
        (3.0, 20),
        (6.0, 20),
    ] {
        let seed = bots as u32 + (100.0 * width_m) as u32;
        let course = flat(3000.0, width_m);
        let mut one = race(seed, bots, &course);
        let (mut two, mut saved) = (one.clone(), one.clone());
        let mut step = 0;
        while !one.is_over() && step < 9000 {
            let power = legs(&one, step / 10, seed);
            one.advance(power, STEP);
            two.advance(power, Duration::from_millis(37));
            two.advance(power, Duration::from_millis(63));
            if step % 7 == 3 {
                let text = serde_json::to_string(saved.state()).unwrap();
                let state = serde_json::from_str(&text).unwrap();
                saved = Race::resume(state, course.clone()).unwrap();
            }
            saved.advance(power, STEP);
            step += 1;
            assert_eq!(
                one.state, two.state,
                "{width_m} m, {bots} bots, step {step}"
            );
            assert_eq!(
                one.state, saved.state,
                "{width_m} m, {bots} bots, step {step}"
            );
        }
    }
}
