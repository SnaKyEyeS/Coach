//! What the number is worth that the person is told for a wheel, and whether he is told it, judged
//! from places and speeds alone: what it takes is worked out here, with its numbers written out.
#![allow(clippy::unwrap_used)]

use super::*;
use crate::race::plan::{BotPlan, Level, RacePlan, Style};
use crate::race::shelter::BICYCLE_LENGTH;

/// Bots of all kinds and not quite equal, on a level road.
fn race(seed: u32, bots: usize, metres: f64, width_m: f64) -> Race {
    let styles = [
        Style::Steady,
        Style::Climber,
        Style::Sprinter,
        Style::Attacker,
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
    let course = Course::from_gradients(&[(Metres(metres), GradePercent(0.0))]).unwrap();
    let course = course.on_a_road_of(Metres(width_m));
    let resolved = plan.resolve(Watts(250), 70.0, &course).unwrap();
    Race::new(
        &resolved,
        course,
        RidingParameters::default().with_rider(70.0),
    )
}

/// The number as a screen has it: only while he holds the wheel; and whose wheel it is.
fn number(race: &Race) -> Option<(usize, f64)> {
    let human = race.human();
    let wheel = human.wheel.filter(|_| human.stance == Stance::Holding)?;
    Some((wheel.rider.index(), wheel.power_w.round()))
}

/// What it took in the last step to do as this one did who was so fast before, in the air that he
/// had: 81.4 kg with the wheels, 80 kg on tyres of 0.004, 0.32 m² of 1.225 kg/m³, and 0.976 of it
/// gets to the road. Where that is less than nothing the brakes did it.
fn took_w(race: &Race, index: usize, before_mps: f64) -> f64 {
    let speed = race.state.riders[index].bike.state().speed_mps;
    let motion = 0.5 * 81.4 * (speed * speed - before_mps * before_mps) / 0.1;
    let air = 0.196 * (1.0 - race.human().shelter) * speed.powi(3);
    ((motion + 3.138 * speed + air) / 0.976).max(0.0)
}

/// Rides a race by the number, for so many tenths of a second at most: where he is told none his
/// legs go on as they were. `look` sees every step with the speeds before it.
fn ride(race: &mut Race, tenths: u32, mut look: impl FnMut(&Race, &[f64], u32)) {
    let mut legs = 230.0;
    for tenth in 1..=tenths {
        if race.state.riders[HUMAN].finished_s.is_some() {
            break;
        }
        legs = number(race).map_or(legs, |(_, watts)| watts);
        let riders = race.state.riders.iter();
        let speeds: Vec<_> = riders.map(|r| r.bike.state().speed_mps).collect();
        race.advance(Watts(legs as i16), STEP);
        look(race, &speeds, tenth);
    }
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

/// From 1 to 5 s after the start he is told what it takes to speed up with the row ahead, and who
/// gives that is with somebody still after 20 s. With a number that came too slowly it was half of
/// it, and most of them rode alone.
#[test]
fn in_the_first_seconds_the_number_keeps_him_with_the_row_ahead() {
    for width_m in [6.0, 3.0] {
        let (mut told, mut took, mut steps, mut with_somebody) = (0.0, 0.0, 0, 0);
        for seed in 0..40 {
            let mut race = race(seed, 11, 3000.0, width_m);
            ride(&mut race, 200, |race, speeds, tenth| {
                if let Some((wheel, watts)) = number(race)
                    && (10..50).contains(&tenth)
                {
                    told += watts;
                    took += took_w(race, wheel, speeds[wheel]);
                    steps += 1;
                }
            });
            let near = |(gap, _): &(f64, f64)| (0.0..4.0).contains(gap);
            with_somebody += usize::from(around(&race).iter().any(near));
        }
        let share = told / took;
        assert!(steps > 800 && (0.88..1.12).contains(&share), "{share}");
        assert!(with_somebody >= 26, "{with_somebody} of 40");
    }
}

/// Over whole races the number is neither too large nor too small: where the push makes up for
/// what he has lost it is on average what the wheel takes, whether that gains speed or loses it.
/// With one that rose faster than it fell it was 18 W more. A few watts are left: there is more
/// in the account after a wheel has slowed down, and the number follows a little later.
#[test]
fn over_a_race_the_number_is_what_the_wheels_took() {
    let (mut told, mut took, mut steps) = (0.0, 0.0, 0.0);
    for seed in 0..24 {
        let bots = [4, 11, 20][seed as usize % 3];
        let mut race = race(seed, bots, 4000.0, if seed % 2 == 0 { 6.0 } else { 3.0 });
        ride(&mut race, 9000, |race, speeds, tenth| {
            if let Some((wheel, watts)) = number(race)
                && tenth > 200
                && race.human().kept_j > 100.0
            {
                told += watts;
                took += took_w(race, wheel, speeds[wheel]);
                steps += 1.0;
            }
        });
    }
    let more_w = (told - took) / steps;
    assert!(
        steps > 15_000.0 && more_w.abs() < 9.0,
        "{steps}: {more_w} W"
    );
}

/// Whoever gives just the number, looking at it once a second, is still with the others after
/// 6 km. With one that said what the wheel takes, and not what he had lost, a third were not.
#[test]
fn who_gives_the_number_stays_with_the_others() {
    let mut alone = Vec::new();
    for seed in 0..40 {
        let mut race = race(seed, [8, 11, 20][seed as usize % 3], 9000.0, 6.0);
        for _ in 0..500 {
            let watts = race.human().wheel.map_or(230.0, |wheel| wheel.power_w);
            race.advance(Watts(watts.min(500.0) as i16), Duration::from_secs(1));
        }
        let near = |(gap, _): &(f64, f64)| (-15.0..12.0).contains(gap);
        if !around(&race).iter().any(near) {
            alone.push(seed);
        }
    }
    assert!(alone.len() <= 3, "{alone:?}");
}

/// Everybody stands in his row behind somebody or in the first one: nobody falls back there, and
/// the one before him is his wheel from the first moment.
#[test]
fn the_one_in_the_row_ahead_is_his_wheel_at_once() {
    let mut rows = 0;
    for seed in 0..30 {
        let mut race = race(seed, [4, 11, 20][seed as usize % 3], 3000.0, 6.0);
        let ahead = around(&race);
        let ahead = ahead
            .iter()
            .position(|(gap, aside)| (0.0..1.5).contains(gap) && *aside < 0.1);
        ride(&mut race, 5, |race, _, tenth| {
            let falls_back = race.state.seen().iter().any(|rider| rider.falls_back);
            assert!(!falls_back, "{seed}, {tenth}");
            let wheel = race.human().wheel.map(|wheel| wheel.rider.index() - 1);
            assert_eq!(wheel, ahead, "{seed}, {tenth}");
        });
        rows += u32::from(ahead.is_some());
    }
    assert!(rows > 15, "{rows}");
}

/// Plainly behind somebody who rides on, in his line and with a gap, he is told of a wheel; or he
/// has just come there, for a second and little more.
#[test]
fn plainly_behind_somebody_he_is_not_left_without_a_wheel() {
    let (mut without, mut longest, mut steps) = (0, 0, 0);
    for seed in 0..40 {
        let mut race = race(seed, 20, 4000.0, if seed % 2 == 0 { 6.0 } else { 3.0 });
        let mut since = 0;
        ride(&mut race, 9000, |race, _, _| {
            let mut near = around(race).into_iter().zip(&race.state.bots);
            let is_behind = near.any(|((gap, aside), bot)| {
                let rides_on = !bot.falls_back() && !bot.comes_through();
                rides_on && (0.35..2.4).contains(&gap) && aside < 0.2
            });
            let human = race.human();
            let has_none = is_behind && human.wheel.is_none() && human.stance == Stance::Free;
            since = if has_none { since + 1 } else { 0 };
            longest = longest.max(since);
            without += u32::from(has_none);
            steps += 1;
        });
    }
    let share = f64::from(without) / f64::from(steps);
    assert!(longest <= 15 && share < 0.0022, "{longest} {share}");
}
