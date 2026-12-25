//! A race while it is ridden, and as it is looked at afterwards.
//!
//! - [`LiveRace`], a part of the live ride: the rider's own race, small, several times a
//!   second.
//! - [`RideRace`]: who takes part, what has happened and who is home. It is told again when
//!   one of these has changed.
//! - [`RaceField`]: where everybody is, for whoever draws them on the road.
//!
//! Riders have a number: 0 is the person on the trainer, the others follow as in the head of
//! the journal. So a race looks the same while it is ridden and when it is opened again.

use std::time::Duration;

use coach_core::model::RaceFacts;
use coach_core::race::events::Event;
use coach_core::race::hold::Stance;
use coach_core::race::plan::Style;
use coach_core::race::resolve::ResolvedRace;
use coach_core::race::result::Ranked;
use coach_core::race::shelter::BICYCLE_LENGTH;
use coach_core::units::Watts;
use coach_record::PERSON;
use coach_record::journal::{RaceEventKind, RaceEventRecord, RaceRankRecord, rider_number};
use coach_session::{RaceGroup, RaceStage, RaceStatus, RideSnapshot, RideState};
use serde::{Deserialize, Serialize};

use crate::view::format::{ordinal, road_length};
use crate::wire::Span;

/// So many of the latest events are told.
const MOST_EVENTS: usize = 50;
/// A new place counts as a change once it has been held for so long: riders side by side
/// change places all the time.
const HELD: Duration = Duration::from_secs(2);
/// So little shelter, in percent, is none to speak of.
const HARDLY: f64 = 2.5;

// ---- What is told -----------------------------------------------------------------------

/// The race of the ride; nothing without one.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct RideRaceState {
    /// It.
    pub race: Option<Box<RideRace>>,
}

/// A race: who takes part, what has happened, who is home.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RideRace {
    /// How many laps it has.
    pub laps: u32,
    /// From the beginning of the course to the finish, every lap counted.
    pub length_m: f64,
    /// That in words: "28.8 km".
    pub length_text: String,
    /// How far it is.
    pub stage: RaceStageWord,
    /// Everybody, the rider first.
    pub riders: Vec<Racer>,
    /// What has happened, in the order of time; the latest 50.
    pub events: Vec<RaceNews>,
    /// Who is home, the first one first. After the ride everybody, also who did not finish.
    pub result: Vec<RaceResultLine>,
    /// How many are not home.
    pub riding_count: u32,
    /// That in words: "7 still riding"; none once everybody is home, and after the ride.
    pub riding_count_text: Option<String>,
}

/// How far a race is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RaceStageWord {
    /// The rider has not crossed the line. Before the start, too.
    Racing,
    /// He is over the line, and others are not.
    Finished,
    /// Everybody is, or the ride has been ended.
    Over,
}

/// Somebody who takes part.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Racer {
    /// What he is known by in this race.
    pub id: String,
    /// His name; "You" is the rider.
    pub name: String,
    /// Whether he is the rider.
    pub is_me: bool,
    /// How he rides; none of the rider.
    pub style: Option<Style>,
    /// That in words.
    pub style_text: Option<String>,
    /// Which jersey he has, counted from 0, which is the rider's. The colours are the
    /// interface's own.
    pub colour: u32,
}

/// Something that happened.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RaceNews {
    /// Which, counted from 0 in the order of time.
    pub number: u32,
    /// When, in riding time.
    pub at: Span,
    /// Who.
    pub rider_id: String,
    /// What.
    pub kind: RaceNewsKind,
    /// It in words: "Anna attacks", "You are away".
    pub text: String,
}

/// What can happen to a rider.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RaceNewsKind {
    /// He tries to get away.
    Attack,
    /// He is ahead of the bunch.
    Away,
    /// The bunch has him back.
    Caught,
    /// He could not stay with the bunch.
    Dropped,
    /// He is in the bunch again.
    Back,
    /// He crossed the line.
    Finished,
}

/// How somebody has done.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RaceResultLine {
    /// Who.
    pub rider_id: String,
    /// His name.
    pub name: String,
    /// Whether he is the rider.
    pub is_me: bool,
    /// Which jersey he has, as in [`Racer`].
    pub colour: u32,
    /// His place.
    pub rank: u32,
    /// That in words: "7th".
    pub rank_text: String,
    /// His time; none if he did not finish.
    pub time: Option<Span>,
    /// How far behind the winner he was, in seconds; none of the winner, and of who did not
    /// finish.
    pub gap_s: Option<f64>,
    /// That in words: "+11 s".
    pub gap_text: Option<String>,
    /// What stands in the place of a time: "Not finished".
    pub unfinished_text: Option<String>,
}

/// Where everybody is; nobody without a race.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct RaceFieldState {
    /// They, the first of the race first.
    pub riders: Vec<FieldRider>,
    /// How wide the road is that the race is ridden on, in metres; none without a race.
    pub road_width_m: Option<f64>,
}

/// Where a rider is, to be drawn there. Between two states he glides on with his speed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FieldRider {
    /// Who, as in `ride_race`.
    pub id: String,
    /// Where on the road, in metres from the beginning of the course, every lap counted. The
    /// foremost point of his bicycle.
    pub along_m: f64,
    /// How far to the right of its middle; negative to the left.
    pub aside_m: f64,
    /// His speed; 0 while the race waits.
    pub speed_mps: f64,
    /// His power; 0 then as well.
    pub power_w: i16,
    /// His place in the race.
    pub rank: u32,
    /// How far the road is clear between his bicycle and the rider's, ahead or behind, in
    /// metres. None of the rider, and of who is alongside him.
    pub gap_m: Option<f64>,
    /// That in words: "46 m".
    pub gap_text: Option<String>,
}

/// The rider's own race, now.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LiveRace {
    /// How far it is.
    pub stage: RaceStageWord,
    /// His place.
    pub rank: u32,
    /// That in words: "7th".
    pub rank_text: String,
    /// How many take part, with him.
    pub rider_count: u32,
    /// That in words: "of 12".
    pub rider_count_text: String,
    /// How he came to the place he has: none before the first change, and while he has not
    /// held it for two seconds.
    pub change: Option<RankChange>,
    /// The lap he is in, from 1; the last one also after the finish.
    pub lap: u32,
    /// That in words: "Lap 2 of 3"; "Start to finish" if there is one only.
    pub lap_text: String,
    /// Where he is on the course, every lap counted: what profile, map and graph go by. The
    /// distance ridden is another number, for the riders line up along the road.
    pub place_m: f64,
    /// How far he has to go.
    pub left_m: f64,
    /// That in words: "14.2 km to go".
    pub left_text: String,
    /// The share of the air drag that the others save him; a little below 0 level with one.
    pub shelter_percent: f64,
    /// That in words: "sheltered 35 %", "in the wind", "7 % more wind".
    pub shelter_text: String,
    /// What he does about the wheel ahead.
    pub stance: StanceWord,
    /// The wheel that he holds or is lined up behind; none by himself, and none while he passes
    /// or rides beside somebody.
    pub wheel: Option<LiveWheel>,
    /// The groups on the road, the foremost first. Who is home is in none.
    pub groups: Vec<LiveGroup>,
    /// What happened last, for as long as it is news.
    pub news: Option<LiveNews>,
    /// How he has done, once he is home.
    pub result: Option<RaceResultLine>,
    /// What to say then: "Finished. Ride on as long as you like."
    pub finish_text: Option<String>,
}

/// A change of place.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RankChange {
    /// The place before.
    pub from_rank: u32,
    /// That in words: "8th".
    pub from_rank_text: String,
    /// Whether it is a better one now.
    pub is_gain: bool,
    /// How long ago it was, in seconds of riding.
    pub age_s: f64,
}

/// What the rider does about the wheel ahead.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StanceWord {
    /// He rides by himself.
    Free,
    /// He is kept on a wheel.
    Holding,
    /// He goes past.
    Passing,
    /// He was at the front, has eased off, and lets the others by.
    FallingBack,
}

/// The wheel ahead.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LiveWheel {
    /// Whose it is.
    pub rider_id: String,
    /// His name.
    pub name: String,
    /// How far ahead it is.
    pub gap_m: f64,
    /// That in words: "0.8 m".
    pub gap_text: String,
    /// What the rider has to give to stay there; none unless he is held on it and moving, and
    /// none once he is home.
    pub hold_power_w: Option<u32>,
    /// That in words: "168 W to hold this wheel".
    pub hold_power_text: Option<String>,
}

/// Riders who ride together.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LiveGroup {
    /// How far ahead of the rider it is, in seconds; negative behind him, 0 his own.
    pub gap_s: f64,
    /// That in words: "24 s ahead", "31 s behind"; none of his own.
    pub gap_text: Option<String>,
    /// The time of that alone, where its place says which: "24 s".
    pub gap_number_text: Option<String>,
    /// How many they are.
    pub size: u32,
    /// Whether the rider is among them.
    pub has_me: bool,
    /// Who it is, if it is one only.
    pub rider_id: Option<String>,
    /// Who it is, in words: "Kato", "3 riders", "You and 5", "You".
    pub name: String,
    /// Where the first of them is, counted as `place_m`.
    pub at_m: f64,
}

/// Something that just happened.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LiveNews {
    /// Which, as in `ride_race`.
    pub number: u32,
    /// Who.
    pub rider_id: String,
    /// What.
    pub kind: RaceNewsKind,
    /// It in words: "Anna attacks".
    pub text: String,
    /// How long ago it was, in seconds of riding.
    pub age_s: f64,
}

// ---- How it is worded -------------------------------------------------------------------

/// The riders of a race by their numbers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Racers(Vec<Racer>);

impl Racers {
    pub(crate) fn of(race: &ResolvedRace) -> Self {
        let me = Racer {
            id: "me".to_owned(),
            name: "You".to_owned(),
            is_me: true,
            style: None,
            style_text: None,
            colour: 0,
        };
        let others = (1..).zip(&race.bots).map(|(number, bot)| Racer {
            id: format!("b{number}"),
            name: bot.name.clone(),
            is_me: false,
            style: Some(bot.style),
            style_text: Some(bot.style.label().to_owned()),
            colour: number,
        });
        Self(std::iter::once(me).chain(others).collect())
    }

    /// The rider of this number; none if a journal names one who is not there.
    fn get(&self, number: usize) -> Option<&Racer> {
        self.0.get(number)
    }

    fn count(&self) -> u32 {
        self.0.len() as u32
    }

    fn news(&self, number: usize, event: &RaceEventRecord) -> Option<RaceNews> {
        let racer = self.get(event.rider)?;
        let (kind, others, mine) = match event.event {
            RaceEventKind::Attack => (RaceNewsKind::Attack, "attacks", "attack"),
            RaceEventKind::Away => (RaceNewsKind::Away, "is away", "are away"),
            RaceEventKind::Caught => (RaceNewsKind::Caught, "is caught", "are caught"),
            RaceEventKind::Dropped => (RaceNewsKind::Dropped, "is dropped", "are dropped"),
            RaceEventKind::Back => (RaceNewsKind::Back, "is back", "are back"),
            RaceEventKind::Finished => (RaceNewsKind::Finished, "finishes", "finish"),
            // Written by a newer version.
            RaceEventKind::Unknown => return None,
        };
        let does = if racer.is_me { mine } else { others };
        let rank = event.rank.map(|rank| format!(" {}", ordinal(rank)));
        Some(RaceNews {
            number: number as u32,
            at: ridden(event.time_s),
            rider_id: racer.id.clone(),
            kind,
            text: format!("{} {does}{}", racer.name, rank.unwrap_or_default()),
        })
    }

    /// The latest of what has happened.
    fn latest(&self, events: &[RaceEventRecord]) -> Vec<RaceNews> {
        let first = events.len().saturating_sub(MOST_EVENTS);
        let events = events.iter().enumerate().skip(first);
        events
            .filter_map(|(number, event)| self.news(number, event))
            .collect()
    }

    fn results(&self, result: &[RaceRankRecord]) -> Vec<RaceResultLine> {
        let best = result.iter().filter_map(|ranked| ranked.time_s);
        let best = best.reduce(f64::min);
        let line = |ranked: &RaceRankRecord| {
            let racer = self.get(ranked.rider)?;
            let gap_s = ranked.time_s.zip(best).map(|(time, best)| time - best);
            let gap_s = gap_s.filter(|gap| *gap > 0.0);
            Some(RaceResultLine {
                rider_id: racer.id.clone(),
                name: racer.name.clone(),
                is_me: racer.is_me,
                colour: racer.colour,
                rank: ranked.rank as u32,
                rank_text: ordinal(ranked.rank),
                time: ranked.time_s.map(ridden),
                gap_s,
                gap_text: gap_s.map(|gap| format!("+{}", gap_time(gap))),
                unfinished_text: ranked.time_s.is_none().then(|| "Not finished".to_owned()),
            })
        };
        result.iter().filter_map(line).collect()
    }
}

/// A gap on the road: "0.8 m", "46 m", "1.2 km".
fn gap_metres(metres: f64) -> String {
    if metres < 9.95 {
        format!("{metres:.1} m")
    } else if metres < 995.0 {
        format!("{metres:.0} m")
    } else {
        road_length(metres)
    }
}

/// What it takes to stay on the wheel he holds: only while the race keeps him on it, under way
/// and not yet home. The card's number and the mark on the zone bar are this one.
pub(super) fn hold_power(ride: &RideSnapshot, race: &RaceStatus) -> Option<Watts> {
    let is_moving =
        ride.state == RideState::Riding && ride.speed.is_some_and(|speed| speed.0 > 0.0);
    let is_held = is_moving && race.stance == Stance::Holding && race.stage == RaceStage::Racing;
    let wheel = race.wheel.filter(|wheel| is_held && wheel.gap_m > 0.0)?;
    Some(Watts(wheel.power_w.max(0.0).round() as i16))
}

/// A time of the race, which is one of riding.
fn ridden(seconds: f64) -> Span {
    Span::ridden(Duration::try_from_secs_f64(seconds).unwrap_or_default())
}

/// "24 s", "1:35".
fn gap_time(seconds: f64) -> String {
    let whole = seconds.abs().round();
    if whole < 60.0 {
        // Those who are home within the same second are told apart: it is never nothing.
        if seconds.abs() < 1.0 {
            return format!("{:.1} s", seconds.abs().max(0.1));
        }
        return format!("{whole:.0} s");
    }
    ridden(whole).text
}

/// "14.2 km to go", "7 m to go". It is 0 on the line and never before it.
fn left_text(metres: f64) -> String {
    if metres > 0.0 && metres < 10.0 {
        format!("{:.0} m to go", metres.ceil())
    } else {
        format!("{} to go", road_length(metres))
    }
}

/// "Race, 7th of 12"; "Race, not finished".
pub(crate) fn race_text(race: &RaceFacts) -> String {
    if race.is_finished {
        format!("Race, {} of {}", ordinal(race.rank as usize), race.riders)
    } else {
        "Race, not finished".to_owned()
    }
}

/// Everything there is to know of a race that is over, from its journal.
pub(crate) fn as_ridden(
    race: &ResolvedRace,
    laps: u32,
    ridden: &coach_record::RiddenRace,
) -> RideRace {
    let racers = Racers::of(race);
    let home = ridden
        .result
        .iter()
        .filter(|ranked| ranked.time_s.is_some());
    RideRace {
        laps,
        length_m: race.finish_m,
        length_text: road_length(race.finish_m),
        stage: RaceStageWord::Over,
        riding_count: racers.count().saturating_sub(home.count() as u32),
        riding_count_text: None,
        events: racers.latest(&ridden.events),
        result: racers.results(&ridden.result),
        riders: racers.0,
    }
}

// ---- While it is ridden -----------------------------------------------------------------

/// Tells a race from one moment to the next.
pub(super) struct Teller {
    racers: Racers,
    road_width_m: f64,
    /// The last place that he has held, the one before it and when it changed.
    rank: Option<usize>,
    change: Option<(usize, Duration)>,
    /// A new place, and since when he has it.
    new_rank: Option<(usize, Duration)>,
    /// What was told last of what changes now and then.
    told: Option<(usize, usize, RaceStage)>,
}

impl Teller {
    pub(super) fn new(race: &ResolvedRace) -> Self {
        Self {
            racers: Racers::of(race),
            road_width_m: race.road_width_m,
            rank: None,
            change: None,
            new_rank: None,
            told: None,
        }
    }

    /// The race as a whole, if something in it has changed since the last time.
    pub(super) fn news(&mut self, race: &RaceStatus) -> Option<RideRace> {
        let now = (race.events.len(), race.result.len(), race.stage);
        if self.told.replace(now) == Some(now) {
            return None;
        }
        let events: Vec<_> = race.events.iter().map(RaceEventRecord::from).collect();
        let result: Vec<_> = race.result.iter().map(RaceRankRecord::from).collect();
        let riding = self.racers.count().saturating_sub(result.len() as u32);
        Some(RideRace {
            laps: race.laps,
            length_m: race.length.0,
            length_text: road_length(race.length.0),
            stage: stage_word(race.stage),
            riders: self.racers.0.clone(),
            events: self.racers.latest(&events),
            result: self.racers.results(&result),
            riding_count: riding,
            riding_count_text: (riding > 0).then(|| format!("{riding} still riding")),
        })
    }

    /// Notes his place, and when it has become another one.
    fn note_rank(&mut self, rank: usize, now: Duration) {
        let Some(told) = self.rank else {
            self.rank = Some(rank);
            return;
        };
        if rank == told {
            self.new_rank = None;
            return;
        }
        let since = match self.new_rank {
            Some((new, since)) if new == rank => since,
            _ => now,
        };
        self.new_rank = Some((rank, since));
        if now.saturating_sub(since) >= HELD {
            self.change = Some((told, now));
            self.rank = Some(rank);
            self.new_rank = None;
        }
    }

    pub(super) fn live(&mut self, ride: &RideSnapshot, race: &RaceStatus) -> LiveRace {
        let now = ride.elapsed;
        // On the grid nobody has gained or lost anything.
        if ride.state != RideState::Ready {
            self.note_rank(race.rank, now);
        }
        // Beside a place that he does not hold yet it would be the change to another one.
        let change = self.change.filter(|_| self.rank == Some(race.rank));
        let age = |since: Duration| now.saturating_sub(since).as_secs_f64();
        let count = self.racers.count();
        let shelter = (race.shelter * 100.0).round() + 0.0;
        let stands = |number: usize| self.racers.get(number);
        let result = race
            .result
            .iter()
            .any(|ranked| rider_number(ranked.rider) == PERSON);
        let result = result.then(|| {
            let all: Vec<_> = race.result.iter().map(RaceRankRecord::from).collect();
            self.racers.results(&all)
        });
        let result = result.and_then(|lines| lines.into_iter().find(|line| line.is_me));
        // The race has the next rider ahead there also while he goes past him, or is beside him
        // and not behind yet or any more: by then there is no wheel to hold.
        let is_passing = race.stance == Stance::Passing;
        let wheel = race.wheel.as_ref();
        let wheel = wheel.filter(|wheel| !is_passing && wheel.gap_m > 0.0);
        LiveRace {
            stage: stage_word(race.stage),
            rank: race.rank as u32,
            rank_text: ordinal(race.rank),
            rider_count: count,
            rider_count_text: format!("of {count}"),
            change: change.map(|(from, since)| RankChange {
                from_rank: from as u32,
                from_rank_text: ordinal(from),
                is_gain: race.rank < from,
                age_s: age(since),
            }),
            lap: race.lap,
            lap_text: match race.laps {
                1 => "Start to finish".to_owned(),
                laps => format!("Lap {} of {laps}", race.lap),
            },
            place_m: race.place.0,
            left_m: race.left.0,
            left_text: left_text(race.left.0),
            shelter_percent: shelter,
            shelter_text: if shelter > HARDLY {
                format!("sheltered {shelter:.0} %")
            } else if shelter < -HARDLY {
                format!("{:.0} % more wind", -shelter)
            } else {
                "in the wind".to_owned()
            },
            stance: match race.stance {
                Stance::Free => StanceWord::Free,
                Stance::Holding => StanceWord::Holding,
                Stance::Passing => StanceWord::Passing,
                Stance::FallingBack => StanceWord::FallingBack,
            },
            wheel: wheel.and_then(|wheel| {
                let racer = stands(rider_number(wheel.rider))?;
                let gap_m = wheel.gap_m;
                let watts = hold_power(ride, race).map(|watts| watts.0);
                Some(LiveWheel {
                    rider_id: racer.id.clone(),
                    name: racer.name.clone(),
                    gap_m,
                    gap_text: gap_metres(gap_m),
                    hold_power_w: watts.map(|watts| u32::from(watts.unsigned_abs())),
                    hold_power_text: watts.map(|watts| format!("{watts} W to hold this wheel")),
                })
            }),
            groups: race
                .groups
                .iter()
                .enumerate()
                .map(|(index, group)| self.group(race, index, group))
                .collect(),
            news: race.events.last().and_then(|event: &Event| {
                let number = race.events.len() - 1;
                let news = self.racers.news(number, &RaceEventRecord::from(event))?;
                let age_s = (now.as_secs_f64() - event.time_s).max(0.0);
                Some(LiveNews {
                    number: news.number,
                    rider_id: news.rider_id,
                    kind: news.kind,
                    text: news.text,
                    age_s,
                })
            }),
            finish_text: result
                .is_some()
                .then(|| "Finished. Ride on as long as you like.".to_owned()),
            result,
        }
    }

    fn group(&self, race: &RaceStatus, index: usize, group: &RaceGroup) -> LiveGroup {
        let alone = (group.size == 1).then(|| {
            let member = race.riders.iter().find(|rider| rider.group == Some(index));
            self.racers.get(rider_number(member?.ranked.rider))
        });
        let alone = alone.flatten();
        let gap = gap_time(group.ahead_s);
        LiveGroup {
            gap_s: group.ahead_s,
            gap_text: (!group.has_me).then(|| {
                let side = if group.ahead_s > 0.0 {
                    "ahead"
                } else {
                    "behind"
                };
                format!("{gap} {side}")
            }),
            gap_number_text: (!group.has_me).then_some(gap),
            size: group.size as u32,
            has_me: group.has_me,
            rider_id: alone.map(|racer| racer.id.clone()),
            name: match (alone, group.has_me) {
                (Some(racer), _) => racer.name.clone(),
                (None, true) => format!("You and {}", group.size.saturating_sub(1)),
                (None, false) => format!("{} riders", group.size),
            },
            at_m: group.place.0,
        }
    }

    /// Where everybody is. Nobody moves while the timer stands.
    pub(super) fn field(&self, ride: &RideSnapshot, race: &RaceStatus) -> RaceFieldState {
        let is_riding = ride.state == RideState::Riding;
        let id = |ranked: &Ranked| match rider_number(ranked.rider) {
            PERSON => "me".to_owned(),
            number => format!("b{number}"),
        };
        // A centimetre is enough to draw by, and half as long to write.
        let rounded = |value: f64| (value * 100.0).round() / 100.0;
        let me = race.riders.iter().find(|rider| is_me(&rider.ranked));
        let clear_m = |along_m: f64| {
            let gap = (along_m - me?.place.along_m).abs() - BICYCLE_LENGTH;
            (gap > 0.0).then_some(gap)
        };
        let riders = race.riders.iter().map(|rider| {
            let gap_m = (!is_me(&rider.ranked))
                .then(|| clear_m(rider.place.along_m))
                .flatten();
            FieldRider {
                id: id(&rider.ranked),
                along_m: rounded(rider.place.along_m),
                aside_m: rounded(rider.place.aside_m),
                speed_mps: if is_riding { rounded(rider.speed) } else { 0.0 },
                power_w: if is_riding { rider.power.0 } else { 0 },
                rank: rider.ranked.rank as u32,
                gap_m: gap_m.map(rounded),
                gap_text: gap_m.map(gap_metres),
            }
        });
        RaceFieldState {
            riders: riders.collect(),
            road_width_m: Some(self.road_width_m),
        }
    }
}

fn is_me(ranked: &Ranked) -> bool {
    rider_number(ranked.rider) == PERSON
}

fn stage_word(stage: RaceStage) -> RaceStageWord {
    match stage {
        RaceStage::Racing => RaceStageWord::Racing,
        RaceStage::Finished => RaceStageWord::Finished,
        RaceStage::Over => RaceStageWord::Over,
    }
}

#[cfg(test)]
mod tests {
    use coach_core::race::events::EventKind;
    use coach_core::race::race::{RiderView, WheelView};
    use coach_core::race::resolve::ResolvedBot;
    use coach_core::race::result::RiderId;
    use coach_core::race::shelter::Place;
    use coach_core::units::{Metres, MetresPerSecond, Watts};

    use super::*;

    fn race() -> ResolvedRace {
        let bot = |name: &str| ResolvedBot {
            name: name.to_owned(),
            ftp_w: 200.0,
            mass_kg: 70.0,
            style: Style::WheelSucker,
            attacks: Vec::new(),
        };
        ResolvedRace {
            seed: 1,
            finish_m: 6000.0,
            road_width_m: 6.0,
            bots: vec![bot("Anna"), bot("Ben"), bot("Carl")],
        }
    }

    fn status() -> RaceStatus {
        RaceStatus {
            stage: RaceStage::Racing,
            lap: 2,
            laps: 3,
            place: Metres(3000.0),
            length: Metres(6000.0),
            left: Metres(3000.0),
            rank: 3,
            shelter: 0.0,
            stance: Stance::Free,
            wheel: None,
            groups: Vec::new(),
            riders: Vec::new(),
            events: Vec::new().into(),
            result: Vec::new().into(),
        }
    }

    /// The ride at this time, whatever else it is.
    fn at(seconds: u64) -> RideSnapshot {
        use coach_core::sample::{Capability, SourceId};
        use coach_session::{Input, RideCommand, RideConfig, RideMachine, RideMode, Roles};
        let capabilities = &[Capability::Power];
        let devices = vec![coach_session::DeviceInfo::new(
            SourceId(1),
            "pedals",
            "Pedals",
            capabilities,
        )];
        let start = coach_core::units::Instant(0);
        let config = RideConfig::default();
        let machine = RideMachine::new(RideMode::free(), devices, Roles::default(), config, start);
        #[expect(clippy::unwrap_used, reason = "a test")]
        let mut machine = machine.unwrap();
        machine.handle(Input::Command(RideCommand::Start), start);
        RideSnapshot {
            elapsed: Duration::from_secs(seconds),
            speed: Some(MetresPerSecond(9.0)),
            ..machine.snapshot()
        }
    }

    #[test]
    fn the_shelter_and_the_wheel_in_words() {
        let mut teller = Teller::new(&race());
        let mut told = |shelter: f64| {
            let race = RaceStatus {
                shelter,
                ..status()
            };
            teller.live(&at(10), &race).shelter_text
        };
        assert_eq!(told(0.348), "sheltered 35 %");
        assert_eq!(
            (told(0.0), told(-0.02)),
            ("in the wind".into(), "in the wind".into())
        );
        assert_eq!(told(-0.07), "7 % more wind");
        let wheel = WheelView {
            rider: RiderId::Bot(0),
            gap_m: 0.84,
            power_w: 167.6,
        };
        let race = RaceStatus {
            stance: Stance::Holding,
            wheel: Some(wheel),
            ..status()
        };
        let live = teller.live(&at(10), &race);
        let held = live.wheel.unwrap_or_else(|| unreachable!("he holds one"));
        assert_eq!((&*held.rider_id, &*held.name), ("b1", "Anna"));
        assert_eq!((&*held.gap_text, held.hold_power_w), ("0.8 m", Some(168)));
        assert_eq!(
            held.hold_power_text.as_deref(),
            Some("168 W to hold this wheel")
        );
        assert_eq!((&*live.lap_text, &*live.rank_text), ("Lap 2 of 3", "3rd"));
        // On his way past, or beside him, there is no wheel to hold.
        let told = |stance, gap_m| {
            let wheel = Some(WheelView { gap_m, ..wheel });
            let race = RaceStatus {
                stance,
                wheel,
                ..status()
            };
            Teller::new(&self::race()).live(&at(10), &race).wheel
        };
        assert_eq!(told(Stance::Passing, 0.84), None);
        for stance in [Stance::Free, Stance::Holding, Stance::FallingBack] {
            assert_eq!(told(stance, -1.2), None);
            assert!(told(stance, 0.84).is_some());
        }
    }

    /// The wheel and its gap are told whenever there is one; what holds it only while he is
    /// on it.
    #[test]
    fn a_power_to_hold_is_told_only_while_he_holds_the_wheel() {
        let held = RaceStatus {
            stance: Stance::Holding,
            wheel: Some(WheelView {
                rider: RiderId::Bot(0),
                gap_m: 0.8,
                power_w: 167.6,
            }),
            ..status()
        };
        let told = |ride: &RideSnapshot, race: &RaceStatus| {
            let live = Teller::new(&self::race()).live(ride, race);
            let wheel = live.wheel.map(|wheel| {
                assert_eq!(
                    wheel.hold_power_w.is_some(),
                    wheel.hold_power_text.is_some()
                );
                (wheel.gap_text, wheel.hold_power_w)
            });
            assert_eq!(
                hold_power(ride, race).map(|watts| watts.0),
                wheel
                    .as_ref()
                    .and_then(|(_, watts)| *watts)
                    .map(|w| w as i16)
            );
            wheel
        };
        let riding = at(10);
        let with = |gap: &str, watts| Some((gap.to_owned(), watts));
        assert_eq!(told(&riding, &held), with("0.8 m", Some(168)));
        // Lined up behind a wheel that he does not hold, as on the grid or with a gap.
        let lined_up = RaceStatus {
            stance: Stance::Free,
            wheel: held.wheel.map(|wheel| WheelView {
                gap_m: 7.8,
                ..wheel
            }),
            ..held.clone()
        };
        assert_eq!(told(&riding, &lined_up), with("7.8 m", None));
        let still = RideSnapshot {
            speed: Some(MetresPerSecond(0.0)),
            ..riding.clone()
        };
        assert_eq!(told(&still, &held), with("0.8 m", None));
        let paused = RideSnapshot {
            state: RideState::Paused(coach_session::PauseCause::Rider),
            ..riding.clone()
        };
        assert_eq!(told(&paused, &held), with("0.8 m", None));
        let waiting = RideSnapshot {
            state: RideState::Ready,
            ..riding.clone()
        };
        assert_eq!(told(&waiting, &held), with("0.8 m", None));
        let home = RaceStatus {
            stage: RaceStage::Finished,
            ..held.clone()
        };
        assert_eq!(told(&riding, &home), with("0.8 m", None));
    }

    #[test]
    fn a_gap_on_the_road_in_words() {
        for (metres, words) in [
            (0.84, "0.8 m"),
            (9.9, "9.9 m"),
            (9.96, "10 m"),
            (46.4, "46 m"),
            (1234.0, "1.2 km"),
        ] {
            assert_eq!(gap_metres(metres), words);
        }
    }

    /// Side by side riders change places all the time: that is no news.
    #[test]
    fn a_change_of_place_is_told_once_it_holds() {
        let mut teller = Teller::new(&race());
        let mut change = |seconds: u64, rank: usize| {
            let race = RaceStatus { rank, ..status() };
            let live = teller.live(&at(seconds), &race);
            assert_eq!(live.rank as usize, rank);
            live.change
                .map(|change| (change.from_rank, change.is_gain, change.age_s))
        };
        assert_eq!(change(10, 3), None);
        assert_eq!(change(11, 2), None);
        assert_eq!(change(12, 3), None);
        assert_eq!(change(13, 2), None);
        assert_eq!(change(14, 2), None);
        assert_eq!(change(15, 2), Some((3, true, 0.0)));
        assert_eq!(change(19, 2), Some((3, true, 4.0)));
        // What was told belongs to the place it was told of, and not to the one before it.
        assert_eq!(change(20, 3), None);
        assert_eq!(change(21, 2), Some((3, true, 6.0)));
        assert_eq!(change(22, 4), None);
        // Every place has to be held for itself.
        assert_eq!(change(23, 5), None);
        assert_eq!(change(24, 5), None);
        assert_eq!(change(25, 5), Some((2, false, 0.0)));
    }

    #[test]
    fn it_is_never_nothing_before_the_line() {
        let told = [14_230.0, 940.0, 12.0, 9.2, 0.4, 1e-9, 0.0].map(left_text);
        let words = ["14.2 km", "940 m", "10 m", "10 m", "1 m", "1 m", "0 m"];
        assert_eq!(told, words.map(|word| format!("{word} to go")));
    }

    /// Who is ahead, who behind, and who it is.
    #[test]
    fn the_groups_in_words() {
        // The first group is Ben, the second he and Anna, the third Carl.
        let groups = [(24.4, 1, false), (0.0, 2, true), (-31.0, 1, false)];
        let groups = groups.map(|(ahead_s, size, has_me)| RaceGroup {
            ahead_s,
            size,
            has_me,
            place: Metres(3000.0 + 10.0 * ahead_s),
        });
        let (anna, ben, carl) = (RiderId::Bot(0), RiderId::Bot(1), RiderId::Bot(2));
        let order = [(ben, 0), (anna, 1), (RiderId::Human, 1), (carl, 2)];
        let riders = order.map(|(rider, group)| RiderView {
            ranked: Ranked {
                rank: 1,
                rider,
                time_s: None,
                distance_m: 3000.0,
            },
            place: Place {
                along_m: 3000.0,
                aside_m: 0.0,
            },
            speed: 10.0,
            power: Watts(200),
            shelter: 0.0,
            group: Some(group),
            gap_m: 0.0,
            gap_s: 0.0,
        });
        let race = RaceStatus {
            groups: groups.into(),
            riders: riders.into(),
            ..status()
        };
        let live = Teller::new(&self::race()).live(&at(10), &race);
        let told: Vec<_> = live
            .groups
            .iter()
            .map(|group| {
                let words = (&*group.name, group.gap_text.as_deref());
                (words, group.rider_id.as_deref())
            })
            .collect();
        assert_eq!(
            told,
            [
                (("Ben", Some("24 s ahead")), Some("b2")),
                (("You and 1", None), None),
                (("Carl", Some("31 s behind")), Some("b3")),
            ]
        );
    }

    #[test]
    fn what_happens_is_told_once_and_its_age_grows() {
        let mut teller = Teller::new(&race());
        assert!(
            teller
                .news(&status())
                .is_some_and(|race| race.events.is_empty())
        );
        assert_eq!(teller.news(&status()), None);
        let event = |rider, kind, time_s| Event {
            time_s,
            distance_m: 2900.0,
            rider,
            kind,
        };
        let events = vec![
            event(RiderId::Bot(1), EventKind::Attack, 100.0),
            event(RiderId::Human, EventKind::Dropped, 104.0),
            event(RiderId::Bot(1), EventKind::Finished(1), 200.0),
        ];
        let race = RaceStatus {
            events: events.into(),
            ..status()
        };
        let news = teller
            .news(&race)
            .map(|race| race.events)
            .unwrap_or_default();
        let texts: Vec<_> = news
            .iter()
            .map(|news| (&*news.text, &*news.at.text))
            .collect();
        assert_eq!(
            texts,
            [
                ("Ben attacks", "1:40"),
                ("You are dropped", "1:44"),
                ("Ben finishes 1st", "3:20")
            ]
        );
        let latest = teller.live(&at(207), &race).news;
        let latest = latest.map(|news| (news.number, news.rider_id, news.age_s));
        assert_eq!(latest, Some((2, "b2".to_owned(), 7.0)));
    }

    #[test]
    fn gaps_and_results_in_words() {
        let told: Vec<_> = [0.3, 8.2, -24.4, 59.7, 95.0].map(gap_time).into();
        assert_eq!(told, ["0.3 s", "8 s", "24 s", "1:00", "1:35"]);
        let racers = Racers::of(&race());
        let line = |rider, rank, time_s| RaceRankRecord {
            rider,
            rank,
            time_s,
            place_m: 6000.0,
        };
        let result = [
            line(2, 1, Some(600.0)),
            line(0, 2, Some(611.4)),
            line(1, 3, None),
        ];
        let lines = racers.results(&result);
        let texts: Vec<_> = lines
            .iter()
            .map(|line| (&*line.name, &*line.rank_text, line.gap_text.as_deref()))
            .collect();
        assert_eq!(
            texts,
            [
                ("Ben", "1st", None),
                ("You", "2nd", Some("+11 s")),
                ("Anna", "3rd", None)
            ]
        );
        assert_eq!(lines[2].unfinished_text.as_deref(), Some("Not finished"));
        // He wins, by less than can be read; those behind him come in together.
        let result = [
            line(0, 1, Some(600.0)),
            line(3, 2, Some(600.004)),
            line(1, 3, Some(607.0)),
            line(2, 3, Some(607.0)),
        ];
        let told = |lines: &[RaceResultLine]| -> Vec<_> {
            let words = |line: &RaceResultLine| {
                let gap = line.gap_text.clone().unwrap_or_default();
                format!("{} {} {gap}", line.rank_text, line.name)
            };
            lines.iter().map(words).collect()
        };
        assert_eq!(
            told(&racers.results(&result)),
            [
                "1st You ",
                "2nd Carl +0.1 s",
                "3rd Anna +7 s",
                "3rd Ben +7 s"
            ]
        );
        // Two have won.
        let result = [line(0, 1, Some(600.0)), line(1, 1, Some(600.0))];
        assert_eq!(told(&racers.results(&result)), ["1st You ", "1st Anna "]);
        let facts = |is_finished| RaceFacts {
            rank: 7,
            riders: 12,
            is_finished,
        };
        assert_eq!(race_text(&facts(true)), "Race, 7th of 12");
        assert_eq!(race_text(&facts(false)), "Race, not finished");
    }
}
