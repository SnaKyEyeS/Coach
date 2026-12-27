//! The race that is prepared, as it is shown.

use std::time::Duration;

use coach_core::course::{Climb, Course, LEAST_GAIN};
use coach_core::model::{KeptAttack, KeptBot, MOST_ATTACKS, NEUTRAL_M};
use coach_core::race::estimate::roll_out_time;
use coach_core::race::laps::{Laps, Misplaced};
use coach_core::race::plan::{AttackStart, MASS_KG, MOST_BOTS, RIDER_FTP_PERCENT, Style};
use coach_core::race::presets::{FieldLevel, MOST_LAPS, Temper};
use coach_core::units::Metres;

use super::edit::{AttackChange, BotChange, ENOUGH, FULL, LAST_ONE};
use super::times::Time;
use super::{Amount, MarkKind, RaceAttack, RaceBot, RaceMark, RaceRollOut, RaceSetup, Road, Setup};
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
/// A roll-out whose steepest 100 m go down more than this, in percent, is told to run downhill:
/// there the brake has nothing to do and the trainer's gear is not learned. A judgement.
const STEEP_DOWN_PERCENT: f32 = 4.0;
/// One that goes up more than this is told to climb: there its easy pace is not easy. A judgement.
const STEEP_UP_PERCENT: f32 = 6.0;

/// `problems` is what keeps the race from being ridden, besides its road.
pub(super) fn of(setup: &Setup, problems: &[String], time: Time) -> RaceSetup {
    let last = &setup.last;
    let laps = setup.laps();
    let percents: Vec<f64> = last.bots.iter().map(|bot| bot.level_percent).collect();
    let bots: Vec<RaceBot> = last.bots.iter().map(|kept| bot(setup, kept)).collect();
    let attacks = bots.iter().flat_map(|bot| &bot.attacks);
    let (left_out, planned): (Vec<_>, Vec<_>) =
        attacks.partition(|attack| attack.problem_text.is_some());
    let (left_out, attack_count) = (left_out.len(), planned.len() as u32);
    let count = bots.len() as u32;
    let (level_min_percent, level_max_percent) = span_of(&percents);
    let level_text = level_text(level_min_percent, level_max_percent);
    let duration = match time {
        Time::About(time) => Some(rounded(time)),
        Time::Unfinished | Time::Unknown => None,
    };
    let left_out = match left_out {
        0 => None,
        1 => Some("One attack does not fit this road and is left out.".to_owned()),
        count => Some(format!(
            "{count} attacks do not fit this road and are left out."
        )),
    };
    let no_road = setup.road.as_ref().err().cloned();
    let problems = no_road.into_iter().chain(problems.iter().cloned());
    let problems: Vec<String> = problems.chain(left_out).collect();
    let about = format!("Race against {}", field_text(count, &level_text));
    let road = setup.road.as_ref().ok();
    RaceSetup {
        about_text: match laps {
            Some(_) => format!("{about}, {}", attacks_text(attack_count)),
            None => about,
        },
        laps: road.map(laps_amount),
        is_loop: road.is_some_and(Road::is_loop),
        length_m: laps.map(Laps::finish_m),
        figures: road.map_or_else(Vec::new, |road| figures(road, time, duration.as_ref())),
        duration,
        start_text: laps.map(|_| "0 km".to_owned()),
        end_text: laps.map(|laps| road_length(laps.finish_m())),
        bot_count: Amount {
            value: count,
            min: 1,
            max: MOST_BOTS,
            unit: String::new(),
            value_text: riders_text(count),
        },
        levels: levels(setup),
        level_min_percent,
        level_max_percent,
        level_text,
        tempers: tempers(setup),
        attack_count: laps.map(|_| attack_count),
        attack_count_text: laps.map(|_| match attack_count {
            0 => "None planned".to_owned(),
            count => format!("{count} planned"),
        }),
        marks: laps.map_or_else(Vec::new, |laps| marks(laps, &bots)),
        bots,
        roll_out: roll_out(setup),
        is_customized: last.is_customized,
        offers: vec![
            Offer::new(Action::Add, "Add a rider", Command::AddRaceBot).unless(
                setup
                    .no_hand()
                    .or_else(|| (count >= MOST_BOTS).then(|| FULL.to_owned())),
            ),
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

/// Who rides besides the rider: "11 riders at 90 to 105 % of your FTP".
fn field_text(count: u32, level_text: &str) -> String {
    let who = match count {
        1 => "one rider".to_owned(),
        count => format!("{count} riders"),
    };
    format!("{who} at {level_text}")
}

/// The same of riders whose levels are these, in percent.
pub(crate) fn field_of(percents: &[f64]) -> String {
    let (least, most) = span_of(percents);
    field_text(percents.len() as u32, &level_text(least, most))
}

fn riders_text(count: u32) -> String {
    match count {
        1 => "1 rider".to_owned(),
        count => format!("{count} riders"),
    }
}

/// The lowest and the highest of some; nothing of none.
fn span_of(values: &[f64]) -> (f64, f64) {
    let values = || values.iter().copied();
    let (least, most) = (values().reduce(f64::min), values().reduce(f64::max));
    (least.unwrap_or_default(), most.unwrap_or_default())
}

/// "90 to 105 % of your FTP".
fn level_text(least: f64, most: f64) -> String {
    if format!("{least:.0}") == format!("{most:.0}") {
        format!("{most:.0} % of your FTP")
    } else {
        format!("{least:.0} to {most:.0} % of your FTP")
    }
}

/// How many attacks are planned, in a few words.
fn attacks_text(count: u32) -> &'static str {
    match count {
        0 => "no planned attacks",
        1 => "one planned attack",
        2 | 3 => "a few planned attacks",
        _ => "many planned attacks",
    }
}

/// A time that is only estimated, no finer than it is known.
fn rounded(time: Duration) -> Span {
    let minutes = time.as_secs_f64() / 60.0;
    let step = if minutes < COARSE_FROM_MIN { 1.0 } else { 5.0 };
    let minutes = ((minutes / step).round() * step).max(1.0);
    Span::length(Duration::from_secs(minutes as u64 * 60))
}

fn laps_amount(road: &Road) -> Amount {
    let is_loop = road.is_loop();
    Amount {
        value: road.laps.count(),
        min: 1,
        max: if is_loop { MOST_LAPS } else { 1 },
        unit: String::new(),
        value_text: match road.laps.count() {
            _ if !is_loop => "Start to finish".to_owned(),
            1 => "1 lap".to_owned(),
            count => format!("{count} laps"),
        },
    }
}

fn figures(road: &Road, time: Time, duration: Option<&Span>) -> Vec<FigureLine> {
    let Road { course, laps } = road;
    let (duration_s, time_text) = match (time, duration) {
        (_, Some(duration)) => (Some(duration.s), format!("about {}", duration.text)),
        (Time::Unfinished, None) => (None, "estimating…".to_owned()),
        (_, None) => (None, MISSING.to_owned()),
    };
    let (ascent, steepest, climbs) = heights(course, laps);
    [
        (
            "distance",
            "distance",
            Some(laps.race_m()),
            road_length(laps.race_m()),
        ),
        ("climbing", "climbing", Some(ascent), height(ascent)),
        ("time", "time", duration_s, time_text),
        (
            "steepest",
            "steepest 100 m",
            Some(steepest),
            format!("{steepest:.0} %"),
        ),
        (
            "climbs",
            if climbs == 1 { "climb" } else { "climbs" },
            Some(f64::from(climbs)),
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

/// The climbing of the race, its steepest 100 m and how many climbs it has. A road that is ridden
/// once begins with the roll-out, which counts for none of them; a climb that begins in it is one
/// of the race if what is left of it at the flag would still make one by its gain.
fn heights(course: &Course, laps: &Laps) -> (f64, f64, u32) {
    let start_m = laps.start_m();
    let (ascent, steepest, climbs) = if start_m > 0.0 {
        let flag_m = course.altitude_at(Metres(start_m)).0;
        let past = |climb: &&Climb| {
            climb.start.0 >= start_m || course.altitude_at(climb.end).0 - flag_m >= LEAST_GAIN
        };
        (
            course.ascent_from(Metres(start_m)).0,
            course.steepest_between(Metres(start_m), course.length()).1,
            course.climbs().iter().filter(past).count() as u32,
        )
    } else {
        (
            course.ascent().0 * f64::from(laps.count()),
            course.steepest(),
            laps.climb_count(),
        )
    };
    // Downhill all the way it is none, and no "-0 %".
    (ascent, f64::from(steepest.0.max(0.0)), climbs)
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
        let about = level_text(percent.from, percent.to);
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

/// How long a roll-out is, in words.
fn neutral_text(metres: f64) -> String {
    if metres <= 0.0 {
        "None".to_owned()
    } else if metres % 1000.0 == 0.0 {
        format!("{:.0} km", metres / 1000.0)
    } else {
        road_length(metres)
    }
}

/// The neutral metres before the race, and what they are on this road.
fn roll_out(setup: &Setup) -> RaceRollOut {
    let wanted = setup.last.neutral_m;
    let offer = |metres: u32| {
        let command = Command::SetRaceRollOut { metres };
        Offer {
            is_chosen: metres == wanted,
            ..Offer::new(Action::Choose, neutral_text(metres.into()), command)
        }
    };
    let laps = setup.laps();
    let length_m = laps.map_or(f64::from(wanted), Laps::neutral_m);
    let is_first = laps.is_some_and(|laps| laps.start_m() > 0.0);
    let road = setup.road.as_ref().ok();
    let is_told = wanted > 0 && road.is_some();
    let about_text = match road {
        Some(road) if length_m > 0.0 => roll_out_text(setup, road, is_first),
        Some(_) if wanted > 0 => {
            "This road is too short for one: the race begins from a standstill.".to_owned()
        }
        _ => "The race begins from a standstill.".to_owned(),
    };
    RaceRollOut {
        lengths: NEUTRAL_M.map(offer).into(),
        length_m,
        length_text: neutral_text(length_m),
        about_text,
        is_told,
        start_m: laps.map(Laps::start_m),
    }
}

/// What a roll-out on this road means: its own time, from where the figures count, and where it
/// is steep. `is_first` is whether it is the first metres of the road.
fn roll_out_text(setup: &Setup, road: &Road, is_first: bool) -> String {
    let Road { course, laps } = road;
    let length_m = laps.neutral_m();
    let ground = &setup.ground;
    // Known only with an FTP, which the car's pace is made of.
    let time = ground
        .ftp
        .and_then(|ftp| roll_out_time(course, ground.riding, ftp, length_m))
        .map(|time| rounded(time).text);
    // On a loop the list beside the line already says how long it is.
    let before = match (is_first, time) {
        (false, Some(time)) => format!("About {time} behind the lead car"),
        (false, None) => "Behind the lead car".to_owned(),
        (true, Some(time)) => {
            let long = road_length(length_m);
            format!("The road's first {long}, about {time} behind the lead car")
        }
        (true, None) => {
            let long = road_length(length_m);
            format!("The road's first {long}, behind the lead car")
        }
    };
    let mut text = format!("{before}. The race counts from the flag.");
    let end_m = laps.start_m();
    let (down, up) = course.steepest_between(Metres(end_m - length_m), Metres(end_m));
    let (down, up) = (-down.0, up.0);
    if down > STEEP_DOWN_PERCENT {
        text += &format!(" Downhill, up to {down:.0} %: the trainer's gear is not learned there.");
    }
    if up > STEEP_UP_PERCENT {
        text += &format!(" Uphill, up to {up:.0} %.");
    }
    text
}

fn whole(range: &std::ops::RangeInclusive<f64>) -> (u32, u32) {
    (range.start().round() as u32, range.end().round() as u32)
}

fn bot(setup: &Setup, plan: &KeptBot) -> RaceBot {
    let percent = plan.level_percent;
    // Known if he has one of his own, or the rider has said his.
    let known_mass = plan.mass_kg.or(setup.ground.mass_kg);
    let mass = plan.mass_kg.unwrap_or_else(|| setup.ground.mass_kg());
    let ftp_w = setup.ground.ftp.map(|ftp| ftp.as_f64() * percent / 100.0);
    let edit = |change: BotChange| Command::EditRaceBot {
        bot_id: plan.id.clone(),
        change,
    };
    let no_hand = setup.no_hand();
    let by_hand = |label: &str, command: Command| {
        Offer::new(Action::Choose, label, command).unless(no_hand.clone())
    };
    let style = |style: Style| Offer {
        is_chosen: style == plan.style,
        ..by_hand(style.label(), edit(BotChange::Style(style)))
    };
    let ((level_least, level_most), (mass_least, mass_most)) =
        (whole(&RIDER_FTP_PERCENT), whole(&MASS_KG));
    let is_last = setup.last.bots.len() <= 1;
    let bot_id = || plan.id.clone();
    let add = Command::AddRaceAttack {
        bot_id: bot_id(),
        at_m: None,
    };
    let no_attack = if no_hand.is_some() {
        no_hand.clone()
    } else if plan.attacks.len() >= MOST_ATTACKS {
        Some(ENOUGH.to_owned())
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
            min: level_least,
            max: level_most,
            unit: "%".to_owned(),
            value_text: match ftp_w.zip(known_mass) {
                Some((watts, mass)) => format!("{percent:.0} % · {:.1} W/kg", watts / mass),
                None => format!("{percent:.0} %"),
            },
        },
        ftp_w,
        mass: Amount {
            value: mass.round() as u32,
            min: mass_least,
            max: mass_most,
            unit: "kg".to_owned(),
            value_text: match plan.mass_kg {
                Some(mass) => format!("{mass:.0} kg"),
                None => "as you".to_owned(),
            },
        },
        mass_as_you: Offer {
            is_chosen: plan.mass_kg.is_none(),
            ..by_hand("As you", edit(BotChange::MassKg(None)))
        },
        attacks: setup.laps().map_or_else(Vec::new, |laps| {
            let kept = plan.attacks.iter();
            let mut attacks: Vec<_> = kept.map(|kept| attack(laps, plan, kept, ftp_w)).collect();
            // Those without a place last.
            let at = |attack: &RaceAttack| attack.at_m.unwrap_or(f64::INFINITY);
            attacks.sort_by(|a, b| at(a).total_cmp(&at(b)));
            attacks
        }),
        offers: vec![
            Offer::new(Action::Add, "Add an attack", add).unless(no_attack),
            Offer::to_ask(Action::Rename, "Rename").unless(no_hand.clone()),
            Offer::new(
                Action::Remove,
                "Remove",
                Command::RemoveRaceBot { bot_id: bot_id() },
            )
            .unless(no_hand.or_else(|| is_last.then(|| LAST_ONE.to_owned()))),
        ],
    }
}

/// What is offered, with what holds now in its place among it.
fn with_present<T: PartialOrd + Copy>(offered: &[T], present: T) -> Vec<T> {
    let before = offered.iter().filter(|one| **one < present);
    let after = offered.iter().filter(|one| **one > present);
    before.chain([&present]).chain(after).copied().collect()
}

fn attack(laps: &Laps, bot: &KeptBot, kept: &KeptAttack, ftp_w: Option<f64>) -> RaceAttack {
    let (id, attack) = (kept.id.clone(), &kept.attack);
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
    let place = laps.place(attack.start);
    let duration = Span::length(Duration::from_secs(attack.duration_s.into()));
    let at_text = place_text(attack.start, laps);
    RaceAttack {
        at_m: place.ok(),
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
        problem_text: place.err().map(misplaced_text),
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
        Misplaced::BeforeTheStart { start_m, .. } => format!(
            "The race begins only after the first {}",
            road_length(start_m)
        ),
        Misplaced::AfterTheFinish { finish_m, .. }
        | Misplaced::NotBeforeTheFinish { finish_m, .. } => {
            format!("This race is only {} long", road_length(finish_m))
        }
    };
    format!("{why}: the attack is left out.")
}

/// Where the laps begin and the attacks do, in the order of the road.
fn marks(laps: &Laps, bots: &[RaceBot]) -> Vec<RaceMark> {
    let seams = (2..=laps.count()).map(|lap| {
        let at_m = laps.lap_m() * f64::from(lap - 1);
        RaceMark {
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
    let mut marks: Vec<RaceMark> = seams.chain(attacks).collect();
    marks.sort_by(|a, b| a.at_m.total_cmp(&b.at_m));
    marks
}

/// The mark of an attack, as it is shown.
pub(super) fn mark_of(setup: &Setup, attack_id: &str) -> Option<RaceMark> {
    let bots: Vec<_> = setup
        .last
        .bots
        .iter()
        .map(|kept| bot(setup, kept))
        .collect();
    let mut marks = marks(setup.laps()?, &bots).into_iter();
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
