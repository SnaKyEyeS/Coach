//! The race that is prepared, as it is shown.

use std::time::Duration;

use coach_core::race::laps::{Laps, Misplaced};
use coach_core::race::plan::{
    Attack, AttackStart, BotPlan, Level, MASS_KG, MOST_BOTS, Order, RIDER_FTP_PERCENT, Style,
};
use coach_core::race::presets::{FieldLevel, MOST_LAPS, Temper};
use coach_core::race::resolve::ResolvedRace;

use super::edit::{AttackChange, BotChange, MOST_ATTACKS, attack_id};
use super::times::Time;
use super::{Amount, MarkKind, RaceAttack, RaceBot, RaceMark, RaceSetup, Setup};
use crate::command::Command;
use crate::offer::{Action, Offer};
use crate::review::FigureLine;
use crate::view::format::{MISSING, climbs_text, height, length, power, road_length};
use crate::wire::Span;

/// The lengths of an attack to choose from, in seconds.
const DURATIONS: [u32; 8] = [15, 30, 45, 60, 90, 120, 180, 300];
/// How hard it can be, to choose from, in percent of the FTP of the one who attacks.
const STRENGTHS: [f64; 9] = [
    110.0, 120.0, 130.0, 140.0, 150.0, 160.0, 175.0, 200.0, 250.0,
];
/// A time that is only estimated is told in steps of a minute, and from this one on in steps
/// of five.
const COARSE_FROM_MIN: f64 = 20.0;

pub(super) fn of(setup: &Setup, resolved: &Result<ResolvedRace, String>, time: Time) -> RaceSetup {
    let (last, laps) = (&setup.last, &setup.laps);
    let has_road = setup.ground.problem.is_none();
    let is_loop = setup.ground.is_loop();
    let percents: Vec<f64> = last.plan.bots.iter().map(|b| percent(setup, b)).collect();
    let watts = |index: usize| {
        let race = resolved.as_ref().ok()?;
        Some(race.bots.get(index)?.ftp_w)
    };
    let bots: Vec<RaceBot> = last
        .plan
        .bots
        .iter()
        .enumerate()
        .map(|(index, plan)| bot(setup, plan, percents[index], watts(index)))
        .collect();
    let attacks = bots.iter().map(|bot| bot.attacks.len()).sum();
    let count = bots.len() as u32;
    let (level_text, temper_text) = (level_text(&percents), attacks_text(attacks));
    let duration = match time {
        Time::About(time) => Some(rounded(time)),
        Time::Unfinished | Time::Unknown => None,
    };
    let time_text = match (time, &duration) {
        (_, Some(duration)) => format!("about {}", duration.text),
        (Time::Unfinished, None) => "estimating…".to_owned(),
        (_, None) => MISSING.to_owned(),
    };
    let left_out = bots
        .iter()
        .flat_map(|bot| &bot.attacks)
        .filter(|attack| attack.problem_text.is_some())
        .count();
    let problems = [
        setup.ground.problem.clone(),
        resolved.as_ref().err().cloned(),
        match left_out {
            0 => None,
            _ if !has_road => None,
            1 => Some("One attack does not fit this road and is left out.".to_owned()),
            count => Some(format!(
                "{count} attacks do not fit this road and are left out."
            )),
        },
    ];
    let problems: Vec<String> = problems.into_iter().flatten().collect();
    let duration_s = duration.as_ref().map_or(0.0, |span| span.s);
    RaceSetup {
        about_text: format!(
            "Race against {} at {level_text}, {temper_text}",
            match count {
                1 => "one rider".to_owned(),
                count => format!("{count} riders"),
            }
        ),
        laps: Amount {
            value: laps.count(),
            least: 1,
            most: if is_loop { MOST_LAPS } else { 1 },
            text: match laps.count() {
                _ if !is_loop => "Start to finish".to_owned(),
                1 => "1 lap".to_owned(),
                count => format!("{count} laps"),
            },
        },
        is_loop,
        length_m: if has_road { laps.finish_m() } else { 0.0 },
        duration,
        figures: if has_road {
            figures(setup, time_text, duration_s)
        } else {
            Vec::new()
        },
        start_text: "0 km".to_owned(),
        end_text: if has_road {
            road_length(laps.finish_m())
        } else {
            String::new()
        },
        bot_count: Amount {
            value: count,
            least: 1,
            most: MOST_BOTS,
            text: riders_text(count),
        },
        levels: levels(setup),
        level_text,
        tempers: tempers(setup),
        temper_text,
        attacks_text: match attacks {
            0 => "None planned".to_owned(),
            count => format!("{count} planned"),
        },
        marks: marks(setup, &bots),
        bots,
        is_customized: last.is_customized,
        offers: vec![
            Offer::new(Action::Add, "Add a rider", Command::AddRaceBot)
                .unless((count >= MOST_BOTS).then(|| format!("There are {MOST_BOTS} at most."))),
            Offer {
                about_text: Some(
                    "The same riders, and other events. Without it the race is the same one again."
                        .to_owned(),
                ),
                ..Offer::new(Action::Shuffle, "Shuffle", Command::ShuffleRace)
            },
        ],
        problem_text: (!problems.is_empty()).then(|| problems.join(" ")),
    }
}

fn riders_text(count: u32) -> String {
    match count {
        1 => "1 rider".to_owned(),
        count => format!("{count} riders"),
    }
}

/// "90 to 105 % of your FTP".
fn level_text(percents: &[f64]) -> String {
    let least = percents.iter().copied().fold(f64::INFINITY, f64::min);
    let most = percents.iter().copied().fold(0.0, f64::max);
    if format!("{least:.0}") == format!("{most:.0}") {
        format!("{most:.0} % of your FTP")
    } else {
        format!("{least:.0} to {most:.0} % of your FTP")
    }
}

/// How many attacks are planned, in a few words.
fn attacks_text(count: usize) -> String {
    match count {
        0 => "no planned attacks",
        1 => "one attack",
        2 | 3 => "a few attacks",
        _ => "many attacks",
    }
    .to_owned()
}

/// A time that is only estimated, no finer than it is known.
fn rounded(time: Duration) -> Span {
    let minutes = time.as_secs_f64() / 60.0;
    let step = if minutes < COARSE_FROM_MIN { 1.0 } else { 5.0 };
    let minutes = ((minutes / step).round() * step).max(1.0);
    Span::length(Duration::from_secs(minutes as u64 * 60))
}

fn figures(setup: &Setup, time_text: String, duration_s: f64) -> Vec<FigureLine> {
    let (course, laps) = (&setup.ground.course, &setup.laps);
    let ascent = course.ascent().0 * f64::from(laps.count());
    // Downhill all the way it is none, and no "-0 %".
    let steepest = f64::from(course.steepest().0.max(0.0));
    let climbs = laps.climb_count();
    [
        (
            "distance",
            "distance",
            laps.finish_m(),
            road_length(laps.finish_m()),
        ),
        ("climbing", "climbing", ascent, height(ascent)),
        ("time", "time", duration_s, time_text),
        (
            "steepest",
            "steepest 100 m",
            steepest,
            format!("{steepest:.0} %"),
        ),
        (
            "climbs",
            if climbs == 1 { "climb" } else { "climbs" },
            f64::from(climbs),
            climbs.to_string(),
        ),
    ]
    .map(|(key, name, value, text)| FigureLine {
        key: key.to_owned(),
        name: name.to_owned(),
        value,
        text,
    })
    .into()
}

/// The question before a race that was changed by hand is made anew.
fn asked(setup: &Setup, offer: Offer) -> Offer {
    if setup.last.is_customized {
        offer.asking(
            "Make the riders and their attacks anew? What you have changed about them is lost.",
        )
    } else {
        offer
    }
}

fn levels(setup: &Setup) -> Vec<Offer> {
    let last = &setup.last;
    let offer = |level: FieldLevel| {
        let command = Command::ChooseRaceLevel { level };
        let percent = level.percent();
        let about = level_text(&[percent.from, percent.to]);
        Offer {
            is_chosen: !last.is_customized && last.preset.level == level,
            about_text: Some(about),
            ..asked(setup, Offer::new(Action::Choose, level.label(), command))
        }
    };
    FieldLevel::ALL.map(offer).into()
}

fn tempers(setup: &Setup) -> Vec<Offer> {
    let last = &setup.last;
    let offer = |temper: Temper| {
        let command = Command::ChooseRaceTemper { temper };
        Offer {
            is_chosen: !last.is_customized && last.preset.temper == temper,
            ..asked(setup, Offer::new(Action::Choose, temper.label(), command))
        }
    };
    Temper::ALL.map(offer).into()
}

/// How strong he is, in percent of the rider's FTP; 0 if that is not known.
fn percent(setup: &Setup, bot: &BotPlan) -> f64 {
    match bot.level {
        Level::PercentRiderFtp(percent) => percent,
        Level::WattsPerKg(watts) => {
            let mass = bot.mass_kg.unwrap_or(setup.ground.mass_kg);
            let ftp = setup.ground.ftp.map(|ftp| ftp.as_f64());
            ftp.map_or(0.0, |ftp| watts * mass / ftp * 100.0)
        }
    }
}

fn whole(range: &std::ops::RangeInclusive<f64>) -> (u32, u32) {
    (range.start().round() as u32, range.end().round() as u32)
}

fn bot(setup: &Setup, plan: &BotPlan, percent: f64, ftp_w: Option<f64>) -> RaceBot {
    let mass = plan.mass_kg.unwrap_or(setup.ground.mass_kg);
    let edit = |change: BotChange| Command::EditRaceBot {
        bot_id: plan.name.clone(),
        change,
    };
    let style = |style: Style| Offer {
        is_chosen: style == plan.style,
        ..Offer::new(Action::Choose, style.label(), edit(BotChange::Style(style)))
    };
    let ((level_least, level_most), (mass_least, mass_most)) =
        (whole(&RIDER_FTP_PERCENT), whole(&MASS_KG));
    let is_last = setup.last.plan.bots.len() <= 1;
    let bot_id = || plan.name.clone();
    let add = Command::AddRaceAttack {
        bot_id: bot_id(),
        at_m: None,
    };
    let no_attack = if plan.orders.len() >= MOST_ATTACKS {
        Some(format!("Nobody attacks more than {MOST_ATTACKS} times."))
    } else {
        setup.no_attack()
    };
    RaceBot {
        id: bot_id(),
        name: plan.name.clone(),
        style: plan.style,
        style_text: plan.style.label().to_owned(),
        styles: Style::ALL.map(style).into(),
        level: Amount {
            value: percent.round() as u32,
            least: level_least,
            most: level_most,
            text: match ftp_w {
                Some(watts) => format!("{percent:.0} % · {:.1} W/kg", watts / mass),
                None => format!("{percent:.0} %"),
            },
        },
        ftp_w,
        mass: Amount {
            value: mass.round() as u32,
            least: mass_least,
            most: mass_most,
            text: match plan.mass_kg {
                Some(mass) => format!("{mass:.0} kg"),
                None => "as you".to_owned(),
            },
        },
        attacks: plan
            .orders
            .iter()
            .enumerate()
            .map(|(index, Order::Attack(attack))| self::attack(setup, plan, index, attack, ftp_w))
            .collect(),
        offers: vec![
            Offer::new(Action::Add, "Add an attack", add).unless(no_attack),
            Offer::to_ask(Action::Rename, "Rename"),
            Offer::new(
                Action::Remove,
                "Remove",
                Command::RemoveRaceBot { bot_id: bot_id() },
            )
            .unless(is_last.then_some(super::edit::LAST_ONE)),
        ],
    }
}

/// What is offered, with what holds now in its place among it.
fn with_present<T: PartialOrd + Copy>(offered: &[T], present: T) -> Vec<T> {
    let before = offered.iter().filter(|one| **one < present);
    let after = offered.iter().filter(|one| **one > present);
    before.chain([&present]).chain(after).copied().collect()
}

fn attack(
    setup: &Setup,
    bot: &BotPlan,
    index: usize,
    attack: &Attack,
    ftp_w: Option<f64>,
) -> RaceAttack {
    let id = attack_id(&bot.name, index);
    let edit = |change: AttackChange| Command::EditRaceAttack {
        attack_id: id.clone(),
        change,
    };
    let lasts = |seconds: u32| Offer {
        is_chosen: seconds == attack.duration_s,
        ..Offer::new(
            Action::Choose,
            length(Duration::from_secs(seconds.into())),
            edit(AttackChange::DurationS(seconds)),
        )
    };
    let strength = attack.strength_percent_own_ftp;
    let gives = |percent: f64| Offer {
        is_chosen: percent == strength,
        about_text: ftp_w.map(|ftp| power(ftp * percent / 100.0)),
        ..Offer::new(
            Action::Choose,
            format!("{percent:.0} %"),
            edit(AttackChange::StrengthPercent(percent.round() as u32)),
        )
    };
    let place = setup.laps.place(attack.start);
    let has_road = setup.ground.problem.is_none();
    let duration = Span::length(Duration::from_secs(attack.duration_s.into()));
    let at_text = place_text(attack.start, &setup.laps);
    RaceAttack {
        at_m: place.ok().filter(|_| has_road),
        text: format!("{at_text} · {}", duration.text),
        at_text,
        duration,
        durations: with_present(&DURATIONS, attack.duration_s)
            .into_iter()
            .map(lasts)
            .collect(),
        strength_percent: strength,
        strength_text: format!("{strength:.0} % of {}'s own FTP", bot.name),
        strengths: with_present(&STRENGTHS, strength)
            .into_iter()
            .map(gives)
            .collect(),
        problem_text: place.err().filter(|_| has_road).map(misplaced_text),
        offers: vec![Offer::new(
            Action::Remove,
            "Remove",
            Command::RemoveRaceAttack {
                attack_id: id.clone(),
            },
        )],
        id,
    }
}

/// Where an attack starts, in words: "Lap 2, climb 1".
fn place_text(start: AttackStart, laps: &Laps) -> String {
    match start {
        AttackStart::DistanceM(metres) => format!("After {}", road_length(metres)),
        AttackStart::BeforeFinishM(metres) => format!("{} to go", road_length(metres)),
        AttackStart::Climb(number) => match laps.foot(number) {
            Some(foot) if laps.count() > 1 => format!("Lap {}, climb {}", foot.lap, foot.in_lap),
            _ => format!("Climb {number}"),
        },
    }
}

/// Why an attack is left out.
fn misplaced_text(why: Misplaced) -> String {
    let why = match why {
        Misplaced::NoClimbs { .. } => "This race has no climbs".to_owned(),
        Misplaced::NoSuchClimb { count, .. } => {
            format!("This race has only {}", climbs_text(count as usize))
        }
        Misplaced::AfterTheFinish { finish_m, .. }
        | Misplaced::NotBeforeTheFinish { finish_m, .. } => {
            format!("This race is only {} long", road_length(finish_m))
        }
    };
    format!("{why}: the attack is left out.")
}

/// Where the laps begin and the attacks do, in the order of the road.
fn marks(setup: &Setup, bots: &[RaceBot]) -> Vec<RaceMark> {
    if setup.ground.problem.is_some() {
        return Vec::new();
    }
    let laps = (2..=setup.laps.count()).map(|lap| {
        let at_m = setup.laps.lap_m() * f64::from(lap - 1);
        RaceMark {
            // An attack has a stroke in its identifier, and this has none.
            id: format!("lap {lap}"),
            at_m,
            at_text: road_length(at_m),
            label: format!("Lap {lap}"),
            kind: MarkKind::Lap,
            is_movable: false,
        }
    });
    let attacks = bots.iter().flat_map(|bot| {
        bot.attacks.iter().filter_map(|attack| {
            Some(RaceMark {
                id: attack.id.clone(),
                at_m: attack.at_m?,
                at_text: attack.at_text.clone(),
                label: bot.name.clone(),
                kind: MarkKind::Attack,
                is_movable: true,
            })
        })
    });
    let mut marks: Vec<RaceMark> = laps.chain(attacks).collect();
    marks.sort_by(|a, b| a.at_m.total_cmp(&b.at_m));
    marks
}

/// The mark of an attack, as it is shown.
pub(super) fn mark_of(setup: &Setup, attack_id: &str) -> Option<RaceMark> {
    let bots = setup.last.plan.bots.iter();
    let bots: Vec<_> = bots
        .map(|plan| bot(setup, plan, percent(setup, plan), None))
        .collect();
    let mut marks = marks(setup, &bots).into_iter();
    marks.find(|mark| mark.kind == MarkKind::Attack && mark.id == attack_id)
}

#[cfg(test)]
mod tests {
    use coach_core::race::plan::{DURATION_S, STRENGTH_PERCENT};

    use super::*;

    #[test]
    fn what_is_offered_for_an_attack_is_taken() {
        assert!(DURATIONS.iter().all(|one| DURATION_S.contains(one)));
        assert!(STRENGTHS.iter().all(|one| STRENGTH_PERCENT.contains(one)));
        assert!(DURATIONS.is_sorted() && STRENGTHS.is_sorted());
        assert_eq!(with_present(&[15, 30, 60], 30), [15, 30, 60]);
        assert_eq!(with_present(&[15, 30, 60], 50), [15, 30, 50, 60]);
        assert_eq!(with_present(&[15, 30, 60], 90), [15, 30, 60, 90]);
    }

    #[test]
    fn a_time_is_told_no_finer_than_it_is_known() {
        let told = |seconds| rounded(Duration::from_secs(seconds)).text;
        assert_eq!(
            [told(12), told(290), told(1290), told(3725), told(5460)],
            ["1 min", "5 min", "20 min", "1 h 00", "1 h 30"]
        );
    }
}
