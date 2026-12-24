//! The person on the trainer among equal bots: does he get a fair race?

use std::time::Duration;

use coach_core::race::hold::Stance;
use coach_core::race::plan::Style;
use coach_core::race::race::Race;
use coach_core::race::result::RiderId;

use crate::Failure;
use crate::field::{bots, flat, race, ride, rolling};
use crate::person::{Manner, Person};
use crate::table::{percent, row};

/// Who comes home so many seconds after the winner at most is with the first.
const WITH_THE_FIRST: f64 = 15.0;

/// Who wins by more than this, in seconds, has won alone.
const SOLO: f64 = 2.0;
/// Who is saved less of the drag than this rides in the wind.
const IN_THE_WIND: f64 = 0.15;

/// One with the legs of the bots.
pub fn sensible(races: u32) -> Result<(), Failure> {
    among_equals("sensible", Manner::Sensible, 11, races)?;
    among_equals("sensible", Manner::Sensible, 4, races)
}

/// 160 km among eleven equal bots: what is left of legs like theirs a kilometre before the
/// line, where they are fresh with 260 W and 16 kJ.
pub fn a_very_long_race(races: u32) -> Result<(), Failure> {
    let races = races.min(12);
    let (mut hours, mut fresh, mut critical_w, mut with) = (0.0, 0.0, 0.0, 0);
    for seed in 0..races {
        let mut race = race(bots(11, 100.0, Style::Steady), &rolling()?, seed)?;
        let mut person = Person::new(Manner::Sensible, seed);
        let mut at_the_end = None;
        for tenths in 0..250_000 {
            let power = person.power(tenths, &race);
            race.advance(power, Duration::from_millis(100));
            let ranking = race.ranking();
            let me = ranking.iter().find(|r| r.rider == RiderId::Human);
            if at_the_end.is_none() && me.is_some_and(|me| me.distance_m > 159_000.0) {
                at_the_end = Some(person.legs());
            }
            if race.is_over() {
                break;
            }
        }
        let first = race.ranking().first().and_then(|first| first.time_s);
        let first = first.ok_or("nobody came home")?;
        let (freshness, watts) = at_the_end.ok_or("he did not come home")?;
        hours += first / 3600.0;
        fresh += freshness;
        critical_w += watts;
        let is_with = |time: &f64| time - first < WITH_THE_FIRST;
        let times: Vec<f64> = race.ranking().iter().filter_map(|r| r.time_s).collect();
        with += times.iter().filter(|time| is_with(time)).count();
    }
    let each = f64::from(races);
    row(
        &format!("12 equal riders, 160 km, {races} races"),
        &format!(
            "{:.1} h, {:.1} within 15 s; 1 km before the line {:.0} % of the reserve, CP {:.0} W",
            hours / each,
            with as f64 / each,
            100.0 * fresh / each,
            critical_w / each
        ),
        "",
    );
    Ok(())
}

/// The one whom the owner may well be: somewhat more than a wheel takes, and all the time.
pub fn steady_200(races: u32) -> Result<(), Failure> {
    among_equals("200 W", Manner::Constant(200), 11, races)
}

/// Those who look at nothing.
pub fn steady(races: u32) -> Result<(), Failure> {
    for (name, manner) in [
        ("140 W", Manner::Constant(140)),
        ("170 W", Manner::Constant(170)),
        ("200 W, noisy", Manner::Noisy(200)),
        ("250 W, noisy", Manner::Noisy(250)),
        ("200 W, a minute 400", Manner::Attacks(200, 420)),
    ] {
        among_equals(name, manner, 11, races)?;
    }
    Ok(())
}

fn among_equals(name: &str, manner: Manner, count: u32, races: u32) -> Result<(), Failure> {
    let (mut holding, mut steps, mut passes) = (0, 0_u32, 0);
    let (mut wins, mut with, mut bots_with, mut ranks) = (0, 0, 0, 0);
    let mut solos = 0;
    // The work of the person, and of a bot on average.
    let (mut own_j, mut bot_j) = (0.0, 0.0);
    let (mut own_wind, mut bot_wind) = (0, 0);
    for seed in 0..races {
        let mut race = race(
            bots(count as usize, 100.0, Style::Steady),
            &flat(10_000.0)?,
            seed,
        )?;
        let mut before = Stance::Free;
        ride(&mut race, &mut Person::new(manner, seed), |race: &Race| {
            let me = race.human();
            holding += usize::from(me.stance == Stance::Holding);
            passes += usize::from(me.stance == Stance::Passing && before != me.stance);
            before = me.stance;
            steps += 1;
            let racing = race
                .riders()
                .into_iter()
                .filter(|v| v.ranked.time_s.is_none());
            for view in racing {
                let is_in_the_wind = usize::from(view.shelter < IN_THE_WIND);
                match view.ranked.rider {
                    RiderId::Human => {
                        own_j += 0.1 * view.power.as_f64();
                        own_wind += is_in_the_wind;
                    }
                    RiderId::Bot(_) => {
                        bot_j += 0.1 * view.power.as_f64() / f64::from(count);
                        bot_wind += is_in_the_wind;
                    }
                }
            }
        });
        let ranking = race.ranking();
        let best = ranking.first().and_then(|first| first.time_s);
        let second = ranking.get(1).and_then(|second| second.time_s);
        solos += usize::from(second.zip(best).is_some_and(|(two, one)| two - one > SOLO));
        for ranked in &ranking {
            let lost = ranked.time_s.zip(best).map(|(time, best)| time - best);
            let is_with = usize::from(lost.is_some_and(|lost| lost < WITH_THE_FIRST));
            if ranked.rider == RiderId::Human {
                wins += usize::from(ranked.rank == 1);
                ranks += ranked.rank;
                with += is_with;
            } else {
                bots_with += is_with;
            }
        }
    }
    let each = f64::from(races);
    row(
        &format!("A person, {name}, {count} equal bots, 10 km flat"),
        &format!(
            "wins {:.0} % (solo wins {:.0} %), rank {:.1}, with the first {:.0} % (a bot {:.0} %)",
            percent(wins, races),
            percent(solos, races),
            ranks as f64 / each,
            percent(with, races),
            percent(bots_with, races * count),
        ),
        &format!(
            "in the wind {:.0} % (a bot {:.0} %), held {:.0} %, passes {:.1}; {:.0} kJ (a bot {:.0})",
            percent(own_wind, steps),
            percent(bot_wind, steps * count),
            percent(holding, steps),
            passes as f64 / each,
            own_j / each / 1000.0,
            bot_j / each / 1000.0,
        ),
    );
    Ok(())
}
