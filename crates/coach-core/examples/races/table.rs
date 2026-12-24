//! The table: one row for each thing that a real race does.

use std::time::Instant;

use coach_core::course::Course;
use coach_core::race::events::EventKind;
use coach_core::race::plan::{BotPlan, Style};
use coach_core::race::result::RiderId;

use crate::Failure;
use crate::field::{
    all_kinds, attack_at, bot, bots, bots_by_rank, flat, hills, long_hills, race, ride, summit,
};
use crate::person::{Manner, Person};

pub fn row(what: &str, found: &str, wanted: &str) {
    println!("{what:58} {found:34} {wanted}");
}

/// The results of many races: the bots by rank, without the person.
fn results(
    races: u32,
    course: &Course,
    field: impl Fn(u32) -> Vec<BotPlan>,
) -> Result<Vec<Vec<usize>>, Failure> {
    (0..races)
        .map(|seed| {
            let mut race = race(field(seed), course, seed)?;
            ride(&mut race, &mut one_more(seed), |_| {});
            Ok(bots_by_rank(&race))
        })
        .collect()
}

pub fn percent(count: usize, of: u32) -> f64 {
    100.0 * count as f64 / f64::from(of.max(1))
}

/// Whoever is on the trainer where only the bots are looked at: one more like them. One who
/// did not ride would be in the way of those behind him.
fn one_more(seed: u32) -> Person {
    Person::new(Manner::Sensible, seed)
}

fn wins(results: &[Vec<usize>], bot: usize) -> usize {
    results
        .iter()
        .filter(|order| order.first() == Some(&bot))
        .count()
}

pub fn equal_bots(races: u32) -> Result<(), Failure> {
    const COUNT: usize = 12;
    let results = results(races, &flat(10_000.0)?, |_| {
        bots(COUNT, 100.0, Style::Steady)
    })?;
    let wins: Vec<usize> = (0..COUNT).map(|bot| wins(&results, bot)).collect();
    row(
        "12 equal steady bots, 10 km flat: chi² of the wins",
        &format!("{:.1} {wins:?}", chi_squared(&wins)),
        "below 19.7 (5 % at 11 degrees)",
    );
    Ok(())
}

pub fn a_stronger_bot(races: u32) -> Result<(), Failure> {
    let wanted = "clearly above 8 %, clearly below 80 %";
    one_is_stronger("10 km flat", &flat(10_000.0)?, 5.0, races, wanted)
}

pub fn a_much_stronger_bot(races: u32) -> Result<(), Failure> {
    one_is_stronger(
        "10 km flat",
        &flat(10_000.0)?,
        15.0,
        races,
        "clearly over 50 %",
    )
}

pub fn a_stronger_bot_in_the_hills(races: u32) -> Result<(), Failure> {
    let wanted = "clearly above 8 %, clearly below 80 %";
    one_is_stronger("20 km hills", &hills()?, 5.0, races, wanted)
}

fn one_is_stronger(
    name: &str,
    course: &Course,
    percent_more: f64,
    races: u32,
    wanted: &str,
) -> Result<(), Failure> {
    let results = results(races, course, |_| {
        let mut field = bots(12, 100.0, Style::Steady);
        field[4] = bot(5, 100.0 + percent_more, Style::Steady);
        field
    })?;
    row(
        &format!("One of 12 is {percent_more} % stronger, {name}: wins"),
        &format!("{:.0} %", percent(wins(&results, 4), races)),
        wanted,
    );
    Ok(())
}

pub fn a_lone_attack_on_twenty(races: u32) -> Result<(), Failure> {
    a_lone_attack(20, races)
}

pub fn a_lone_attack_on_twelve(races: u32) -> Result<(), Failure> {
    a_lone_attack(12, races)
}

fn a_lone_attack(count: usize, races: u32) -> Result<(), Failure> {
    let metres = 15_000.0;
    let (mut away, mut wins, mut ahead) = (0, 0, 0);
    for seed in 0..races {
        let mut field = bots(count, 100.0, Style::Steady);
        field[4].orders.push(attack_at(metres / 2.0, 170.0, 50));
        let mut race = race(field, &flat(metres)?, seed)?;
        ride(&mut race, &mut one_more(seed), |_| {});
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
    Ok(())
}

pub fn sprinters_on_the_flat(races: u32) -> Result<(), Failure> {
    sprinter_and_climber("10 km flat", &flat(10_000.0)?, races, "well above 50 %")
}

pub fn sprinters_on_a_summit(races: u32) -> Result<(), Failure> {
    let name = "4 km at 6 % to the finish";
    sprinter_and_climber(name, &summit()?, races, "well below 50 %")
}

/// In fields of six sprinters and six climbers: how often a sprinter wins, and is ahead of a
/// climber.
fn sprinter_and_climber(
    name: &str,
    course: &Course,
    races: u32,
    wanted: &str,
) -> Result<(), Failure> {
    let field = || {
        let mut field = bots(6, 100.0, Style::Sprinter);
        field.extend(bots(6, 100.0, Style::Climber));
        field
    };
    let results = results(races, course, |_| field())?;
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
    Ok(())
}

/// What riding in a group of ten saves, against riding alone at its speed.
pub fn a_group(races: u32) -> Result<(), Failure> {
    let races = races.min(10);
    let (mut held, mut alone, mut speeds, mut count) = (0.0, 0.0, 0.0, 0.0);
    let parameters = coach_core::physics::RidingParameters::default();
    for seed in 0..races {
        let mut race = race(bots(10, 112.0, Style::Steady), &flat(8000.0)?, seed)?;
        ride(&mut race, &mut one_more(seed), |race| {
            let seconds = race.elapsed().as_secs();
            if !(180..480).contains(&seconds) || race.groups().first().map(Vec::len) < Some(8) {
                return;
            }
            for view in race.riders().iter().filter(|view| view.group == Some(0)) {
                held += view.power.as_f64();
                let level = coach_core::units::GradePercent(0.0);
                alone += parameters.power_at(view.speed, level, 0.0, 0.0);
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

/// Equal riders, one of them on the trainer: whether the row in which one starts decides who
/// wins. Five stand one behind another; the distances end at different moments of their turns.
pub fn starting_rows_of_five(races: u32) -> Result<(), Failure> {
    for metres in [10_000.0, 10_500.0, 20_000.0] {
        starting_rows(5, 1, metres, races)?;
    }
    Ok(())
}

/// The same for twelve, who stand two abreast.
pub fn starting_rows_of_twelve(races: u32) -> Result<(), Failure> {
    starting_rows(12, 2, 10_000.0, races)
}

fn starting_rows(riders: usize, abreast: usize, metres: f64, races: u32) -> Result<(), Failure> {
    let (mut by_row, mut own) = (vec![0; riders / abreast], 0);
    for seed in 0..races {
        let bots = bots(riders - 1, 100.0, Style::Steady);
        let mut race = race(bots, &flat(metres)?, seed)?;
        // The foremost comes first in it.
        let line_up: Vec<RiderId> = race.ranking().iter().map(|r| r.rider).collect();
        ride(&mut race, &mut one_more(seed), |_| {});
        let first = race.ranking().first().map(|first| first.rider);
        own += usize::from(first == Some(RiderId::Human));
        if let Some(place) = line_up.iter().position(|rider| Some(*rider) == first) {
            by_row[place / abreast] += 1;
        }
    }
    let limit = match by_row.len() {
        5 => "9.5 (5 % at 4",
        _ => "11.1 (5 % at 5",
    };
    row(
        &format!(
            "{riders} equal riders, {} km: wins by row, from the front",
            metres / 1000.0
        ),
        &format!(
            "chi² {:.1} {by_row:?}, the person {:.0} %",
            chi_squared(&by_row),
            percent(own, races)
        ),
        &format!("below {limit} degrees); {:.0} %", 100.0 / riders as f64),
    );
    Ok(())
}

/// How uneven these counts are.
fn chi_squared(counts: &[usize]) -> f64 {
    let expected = counts.iter().sum::<usize>() as f64 / counts.len() as f64;
    let off = |count: &usize| (*count as f64 - expected).powi(2) / expected;
    counts.iter().map(off).sum()
}

/// How fast equal bots are over 20 km by themselves, by how many they are. The
/// person does not ride: the bots go round him.
pub fn company(races: u32) -> Result<(), Failure> {
    let races = races.min(40);
    let mut speeds = Vec::new();
    for count in [1, 2, 3, 5, 10] {
        let mut seconds = 0.0;
        for seed in 0..races {
            let mut race = race(bots(count, 100.0, Style::Steady), &flat(20_000.0)?, seed)?;
            ride(&mut race, &mut Person::new(Manner::Absent, seed), |_| {});
            let first = race.ranking().first().and_then(|first| first.time_s);
            seconds += first.ok_or("nobody came home")?;
        }
        speeds.push((count, 72_000.0 * f64::from(races) / seconds));
    }
    let alone = speeds[0].1;
    let told: Vec<String> = speeds
        .iter()
        .map(|(count, kmh)| format!("{count}: {kmh:.1} ({:+.0} %)", 100.0 * (kmh / alone - 1.0)))
        .collect();
    row(
        "Equal bots by themselves, 20 km flat, km/h",
        &told.join(", "),
        "3: +5 % or more, 5: +10 % or more",
    );
    Ok(())
}

/// How much of their time bots ride alone although others are near: on the level parts of 20 km
/// with two climbs, for they lose one another on those.
pub fn alone(races: u32) -> Result<(), Failure> {
    const NEAR_S: f64 = 15.0;
    let (mut all, mut near, mut joined, mut stints) = (0, 0, 0, Vec::new());
    for seed in 0..races {
        let mut race = race(all_kinds(), &hills()?, seed)?;
        let mut stint = [0; 12];
        let mut steps = 0;
        ride(&mut race, &mut one_more(seed), |race| {
            steps += 1;
            if steps % 10 != 0 {
                return;
            }
            let riders = race.riders();
            let sizes: Vec<usize> = race.groups().iter().map(Vec::len).collect();
            for view in riders.iter().filter(|view| view.ranked.time_s.is_none()) {
                let along = view.place.along_m;
                let RiderId::Bot(bot) = view.ranked.rider else {
                    continue;
                };
                if !(8000.0..11_000.0).contains(&along) && along < 14_000.0 {
                    continue;
                }
                let is_alone = view.group.and_then(|group| sizes.get(group)) == Some(&1);
                let is_near = riders.iter().any(|other| {
                    let away = (other.place.along_m - along).abs() / view.speed.max(3.0);
                    other.ranked.rider != view.ranked.rider
                        && other.ranked.time_s.is_none()
                        && away < NEAR_S
                });
                all += 1;
                if is_alone && is_near {
                    near += 1;
                    stint[bot] += 1;
                } else if stint[bot] > 0 {
                    joined += usize::from(!is_alone);
                    stints.push(stint[bot]);
                    stint[bot] = 0;
                }
            }
        });
    }
    stints.sort_unstable();
    row(
        "All kinds, 20 km hills: alone within 15 s of others, level",
        &format!(
            "{:.1} % of the time, half of the stints over {} s, {} of {} end in company",
            100.0 * f64::from(near) / f64::from(all.max(1)),
            stints.get(stints.len() / 2).unwrap_or(&0),
            joined,
            stints.len(),
        ),
        "as little as can be",
    );
    Ok(())
}

/// A race of about 90 minutes over hills with bots of all kinds: who wins, how spread out
/// they are, and what they give.
pub fn a_long_race(races: u32) -> Result<(), Failure> {
    const FIELD: [(Style, usize); 5] = [
        (Style::Steady, 4),
        (Style::Climber, 2),
        (Style::Sprinter, 2),
        (Style::Attacker, 2),
        (Style::WheelSucker, 2),
    ];
    let field = || {
        let styles = FIELD.iter().flat_map(|(style, count)| vec![*style; *count]);
        let field = (1..)
            .zip(styles)
            .map(|(number, style)| bot(number, 100.0, style));
        field.collect::<Vec<_>>()
    };
    let course = long_hills()?;
    let (mut wins, mut first_s, mut last_s) = ([0; 5], 0.0, 0.0);
    let (mut with, mut work_j, mut seconds) = (0, 0.0, 0.0);
    for seed in 0..races {
        let mut race = race(field(), &course, seed)?;
        ride(&mut race, &mut one_more(seed), |race| {
            let racing = race
                .riders()
                .into_iter()
                .filter(|v| v.ranked.time_s.is_none());
            for view in racing.filter(|view| view.ranked.rider != RiderId::Human) {
                work_j += 0.1 * view.power.as_f64();
                seconds += 0.1;
            }
        });
        let times: Vec<f64> = race.ranking().iter().filter_map(|r| r.time_s).collect();
        let (first, last) = times.first().zip(times.last()).ok_or("nobody came home")?;
        first_s += first;
        last_s += last;
        with += times.iter().filter(|time| *time - first < 15.0).count();
        if let Some(winner) = bots_by_rank(&race).first() {
            let mut before = 0;
            for (wins, (_, count)) in wins.iter_mut().zip(FIELD) {
                *wins += usize::from((before..before + count).contains(winner));
                before += count;
            }
        }
    }
    let each = f64::from(races);
    let wins: Vec<String> = wins
        .iter()
        .zip(FIELD)
        .map(|(wins, (style, count))| format!("{count} {style:?} {:.0} %", percent(*wins, races)))
        .collect();
    row(
        "12 of all kinds, 48 km with five climbs",
        &format!(
            "{:.0} min, the last {:.1} min later, {:.1} within 15 s, {:.0} W on average",
            first_s / each / 60.0,
            (last_s - first_s) / each / 60.0,
            with as f64 / each,
            work_j / seconds
        ),
        &format!("wins: {}", wins.join(", ")),
    );
    Ok(())
}

/// How long the computing takes for an hour of racing with 20 bots.
pub fn speed() -> Result<(), Failure> {
    let mut race = race(bots(20, 100.0, Style::Steady), &flat(60_000.0)?, 1)?;
    let mut person = Person::new(Manner::Noisy(200), 1);
    let begun = Instant::now();
    let mut seconds = 0;
    while seconds < 3600 {
        race.advance(
            person.power(seconds * 10, &race),
            std::time::Duration::from_secs(1),
        );
        seconds += 1;
    }
    let one = begun.elapsed().as_secs_f64();
    println!("An hour with 20 bots: {one:.2} s");
    Ok(())
}
