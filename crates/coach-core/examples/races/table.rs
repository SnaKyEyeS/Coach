//! The table: one row for each thing that a real race does.

use std::time::Instant;

use coach_core::course::Course;
use coach_core::race::events::EventKind;
use coach_core::race::hold::Stance;
use coach_core::race::plan::{BotPlan, Style};
use coach_core::race::race::Race;
use coach_core::race::result::RiderId;

use crate::Failure;
use crate::field::{Human, attack_at, bot, bots, bots_by_rank, flat, hills, race, ride, summit};

/// All of it, with so many races for each row.
pub fn print(races: u32) -> Result<(), Failure> {
    println!("{races} races for each row. FTP 250 W and 70 kg unless said otherwise.\n");
    equal_bots(races)?;
    a_stronger_bot(races)?;
    a_lone_attack(races)?;
    sprinter_and_climber(races)?;
    a_group(races.min(10))
}

fn row(what: &str, found: &str, wanted: &str) {
    println!("{what:58} {found:34} {wanted}");
}

/// The results of many races without the person: the bots by rank.
fn results(
    races: u32,
    course: &Course,
    field: impl Fn(u32) -> Vec<BotPlan>,
) -> Result<Vec<Vec<usize>>, Failure> {
    (0..races)
        .map(|seed| {
            let mut race = race(field(seed), course, seed)?;
            ride(&mut race, Human::Absent, |_| {});
            Ok(bots_by_rank(&race))
        })
        .collect()
}

fn percent(count: usize, of: u32) -> f64 {
    100.0 * count as f64 / f64::from(of.max(1))
}

fn wins(results: &[Vec<usize>], bot: usize) -> usize {
    results
        .iter()
        .filter(|order| order.first() == Some(&bot))
        .count()
}

fn equal_bots(races: u32) -> Result<(), Failure> {
    const COUNT: usize = 12;
    let results = results(races, &flat(10_000.0)?, |_| {
        bots(COUNT, 100.0, Style::Steady)
    })?;
    let wins: Vec<usize> = (0..COUNT).map(|bot| wins(&results, bot)).collect();
    let expected = f64::from(races) / COUNT as f64;
    let chi_squared: f64 = wins
        .iter()
        .map(|wins| (*wins as f64 - expected).powi(2) / expected)
        .sum();
    row(
        "12 equal steady bots, 10 km flat: chi² of the wins",
        &format!("{chi_squared:.1} {wins:?}"),
        "below 19.7 (5 % at 11 degrees)",
    );
    Ok(())
}

pub fn a_stronger_bot(races: u32) -> Result<(), Failure> {
    for (name, course, more, wanted) in [
        (
            "10 km flat",
            flat(10_000.0)?,
            5.0,
            "clearly above 8 %, below 80 %",
        ),
        (
            "20 km hills",
            hills()?,
            5.0,
            "clearly above 8 %, below 80 %",
        ),
        (
            "10 km flat",
            flat(10_000.0)?,
            15.0,
            "more often than that; no target was set",
        ),
    ] {
        let results = results(races, &course, |_| {
            let mut field = bots(12, 100.0, Style::Steady);
            field[4] = bot(5, 100.0 + more, Style::Steady);
            field
        })?;
        row(
            &format!("One of 12 is {more} % stronger, {name}: wins"),
            &format!("{:.0} %", percent(wins(&results, 4), races)),
            wanted,
        );
    }
    Ok(())
}

pub fn a_lone_attack(races: u32) -> Result<(), Failure> {
    for (count, metres) in [(20, 15_000.0), (12, 15_000.0)] {
        let (mut away, mut wins, mut ahead) = (0, 0, 0);
        for seed in 0..races {
            let mut field = bots(count, 100.0, Style::Steady);
            field[4].orders.push(attack_at(metres / 2.0, 170.0, 50));
            let mut race = race(field, &flat(metres)?, seed)?;
            ride(&mut race, Human::Absent, |_| {});
            let ranking = race.ranking();
            let me = RiderId::Bot(4);
            let mut events = race.events().iter().filter(|event| event.rider == me);
            away += usize::from(events.clone().any(|event| event.kind == EventKind::Away));
            let last = events.rfind(|e| matches!(e.kind, EventKind::Away | EventKind::Caught));
            let is_first = ranking.first().is_some_and(|first| first.rider == me);
            wins += usize::from(is_first);
            // He is still away when he crosses the line.
            let stayed = last.is_some_and(|event| event.kind == EventKind::Away);
            ahead += usize::from(is_first && stayed);
        }
        row(
            &format!("One of {count} attacks half way, {metres} m flat: stays away"),
            &format!(
                "{:.0} % (away {:.0} %, wins {:.0} %)",
                percent(ahead, races),
                percent(away, races),
                percent(wins, races)
            ),
            "3 to 30 %",
        );
    }
    Ok(())
}

/// In fields of six sprinters and six climbers: how often a sprinter wins, and is ahead of a
/// climber.
fn sprinter_and_climber(races: u32) -> Result<(), Failure> {
    let field = || {
        let mut field = bots(6, 100.0, Style::Sprinter);
        field.extend(bots(6, 100.0, Style::Climber));
        field
    };
    for (name, course, wanted) in [
        ("10 km flat", flat(10_000.0)?, "well above 50 %"),
        ("4 km at 6 % to the finish", summit()?, "well below 50 %"),
    ] {
        let results = results(races, &course, |_| field())?;
        let won = results
            .iter()
            .filter(|order| order.first() < Some(&6))
            .count();
        let pairs: usize = results
            .iter()
            .map(|order| {
                let climbers_after =
                    |place: usize| order[place..].iter().filter(|bot| **bot >= 6).count();
                let sprinters = order.iter().enumerate().filter(|(_, bot)| **bot < 6);
                sprinters
                    .map(|(place, _)| climbers_after(place))
                    .sum::<usize>()
            })
            .sum();
        row(
            &format!("Sprinter against climber, {name}"),
            &format!(
                "wins {:.0} %, ahead {:.0} %",
                percent(won, races),
                percent(pairs, races * 36)
            ),
            wanted,
        );
    }
    Ok(())
}

/// What riding in a group of ten saves, against riding alone at its speed.
fn a_group(races: u32) -> Result<(), Failure> {
    let (mut held, mut alone, mut speeds, mut count) = (0.0, 0.0, 0.0, 0.0);
    let parameters = coach_core::physics::RidingParameters::default();
    for seed in 0..races {
        let mut race = race(bots(10, 112.0, Style::Steady), &flat(8000.0)?, seed)?;
        ride(&mut race, Human::Absent, |race| {
            let seconds = race.elapsed().as_secs();
            if !(180..480).contains(&seconds) || race.groups().first().map(Vec::len) < Some(8) {
                return;
            }
            for view in race.riders().iter().filter(|view| view.group == Some(0)) {
                held += view.power.as_f64();
                let level = coach_core::units::GradePercent(0.0);
                alone += parameters.power_at(view.speed, level, 1.0, 0.0);
                speeds += view.speed;
                count += 1.0;
            }
        });
    }
    row(
        "A group of 8 to 10: power against alone at its speed",
        &format!(
            "{:.0} % less at {:.1} km/h",
            100.0 * (1.0 - held / alone),
            speeds / count * 3.6
        ),
        "25 to 45 % less at 40 km/h",
    );
    Ok(())
}

/// The person on the trainer among eleven steady bots on a level road.
pub fn people(races: u32) -> Result<(), Failure> {
    for (name, human) in [
        ("140 W, constant", Human::Constant(140)),
        ("170 W, constant", Human::Constant(170)),
        ("200 W, constant", Human::Constant(200)),
        ("170 W, noisy", Human::Noisy(170)),
        ("200 W, noisy", Human::Noisy(200)),
        ("250 W, noisy", Human::Noisy(250)),
        ("up to 250 W behind a wheel", Human::Follows(250)),
        ("up to 300 W behind a wheel", Human::Follows(300)),
        ("200 W, 400 W for a minute", Human::Attacks(200, 420)),
    ] {
        let (mut with, mut holding, mut steps, mut passes, mut attacks) = (0, 0, 0, 0, 0);
        let (mut ranks, mut work) = (0, 0.0);
        for seed in 0..races {
            let mut race = race(bots(11, 100.0, Style::Steady), &flat(10_000.0)?, seed)?;
            let mut before = Stance::Free;
            ride(&mut race, human, |race| {
                let me = race.human();
                holding += usize::from(me.stance == Stance::Holding);
                passes += usize::from(me.stance == Stance::Passing && before != me.stance);
                before = me.stance;
                steps += 1;
            });
            let place = |race: &Race| {
                let ranking = race.ranking();
                ranking.iter().find(|r| r.rider == RiderId::Human).copied()
            };
            if let Some(me) = place(&race) {
                ranks += me.rank;
                let best = race.ranking().first().and_then(|first| first.time_s);
                let lost = me
                    .time_s
                    .zip(best)
                    .map_or(f64::MAX, |(time, best)| time - best);
                with += usize::from(lost < 15.0);
                work += lost.min(9999.0);
            }
            let mine = |event: &&coach_core::race::events::Event| {
                event.rider == RiderId::Human && event.kind == EventKind::Attack
            };
            attacks += race.events().iter().filter(mine).count();
        }
        let each = f64::from(races);
        row(
            &format!("A person at {name}, 11 bots, 10 km flat"),
            &format!(
                "with the first {:.0} %, rank {:.1}, {:.0} s behind",
                percent(with, races),
                ranks as f64 / each,
                work / each
            ),
            &format!(
                "holds a wheel {:.0} % of the time, passes {:.1} times, {:.1} attacks",
                100.0 * holding as f64 / f64::from(steps.max(1)),
                passes as f64 / each,
                attacks as f64 / each
            ),
        );
    }
    Ok(())
}

/// How long the computing takes for an hour of racing with 20 bots.
pub fn speed() -> Result<(), Failure> {
    let mut race = race(bots(20, 100.0, Style::Steady), &flat(60_000.0)?, 1)?;
    let begun = Instant::now();
    let mut seconds = 0;
    while seconds < 3600 {
        race.advance(
            Human::Noisy(200).power(seconds * 10, &race),
            std::time::Duration::from_secs(1),
        );
        seconds += 1;
    }
    let one = begun.elapsed().as_secs_f64();
    println!("An hour with 20 bots: {one:.2} s");
    Ok(())
}
