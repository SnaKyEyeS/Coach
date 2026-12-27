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
use coach_core::race::shelter::{BICYCLE_LENGTH, MOST_BEHIND_ONE};
use coach_core::race::style::most_of_anybody;
use coach_core::units::Watts;
use coach_record::PERSON;
use coach_record::journal::{RaceEventKind, RaceEventRecord, RaceRankRecord, rider_number};
use coach_session::{RaceGroup, RaceStage, RaceStatus, RideSnapshot, RideState};
use serde::{Deserialize, Serialize};

use super::lead_car::{self, LiveCar, LivePace, THE_FIELD_WAITS};
use crate::view::format::{ordinal, road_length};
use crate::wire::Span;

mod finish;

pub use finish::{DistanceMark, LiveNotice, RaceNoticeKind};
use finish::{LAST_KILOMETRE_M, Moment, Notices, flamme_m};

/// So many of the latest events are told.
const MOST_EVENTS: usize = 50;
/// A new place counts as a change once it has been held for so long: riders side by side
/// change places all the time.
const HELD: Duration = Duration::from_secs(2);
/// So little shelter, in percent, is none to speak of.
const HARDLY: f64 = 2.5;
/// For how long, in riding time, a change of place is told.
const CHANGE_TOLD: Duration = Duration::from_secs(6);
/// For how long, in seconds of riding, what has just happened is news.
const NEWS_TOLD_S: f64 = 10.0;
/// For how long, in seconds of riding, who attacked is named, if nothing ends it before.
const ATTACKER_NAMED_S: f64 = 15.0;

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
    /// Where the race begins, counted the same way: 0, but after a neutral roll-out on a road that
    /// is no loop.
    pub start_m: f64,
    /// Where the last kilometre begins and the flamme rouge stands, counted the same way; none
    /// in a race shorter than 1.2 km. The finish is at `length_m`.
    pub flamme_m: Option<f64>,
    /// Kilometre zero, counted the same way: where the flag drops after a neutral roll-out;
    /// none in a race without one.
    pub zero_m: Option<f64>,
    /// How long the race is, in words: "28.8 km".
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
    /// The rider has not crossed the line. Before the start, too, and while the field rolls out.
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
    /// When, in the time of the race: of riding since its start, which is the flag after a neutral
    /// roll-out.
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
    /// The place as a column of places shows it: "7".
    pub rank_number_text: String,
    /// His time; none if he did not finish.
    pub time: Option<Span>,
    /// How far behind the winner he was, in seconds; none of the winner, and of who did not
    /// finish.
    pub gap_s: Option<f64>,
    /// That in words: "+11 s".
    pub gap_text: Option<String>,
    /// What stands in the place of a time: "Not finished".
    pub unfinished_text: Option<String>,
    /// His own time, or what stands in its place: "8:40", "Not finished".
    pub clock_text: String,
    /// What a list of results says of him: the winner's time, how far behind him the others
    /// were, or that he did not finish: "8:40", "+11 s", "Not finished".
    pub result_text: String,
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
    /// metres. None of the rider, of who is alongside him, and of anybody once the rider is
    /// home, and while it is neutral.
    pub gap_m: Option<f64>,
    /// That in words: "46 m".
    pub gap_text: Option<String>,
}

/// The rider's own race, now.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LiveRace {
    /// How far it is.
    pub stage: RaceStageWord,
    /// The neutral roll-out before it, while the field is behind the lead car; none from the flag
    /// on, and in a race without one.
    pub roll_out: Option<LiveRollOut>,
    /// The lead car of a roll-out: from the grid on, and after the flag until it has driven out of
    /// sight. Never in a race without one.
    pub car: Option<LiveCar>,
    /// How he is to the pace of that car, to be shown where the shelter is later; none from the flag on,
    /// and in a race without a roll-out. What is told of the shelter holds meanwhile all the same.
    pub pace: Option<LivePace>,
    /// What has just happened to his race, to be read at a glance: the flag, the last
    /// kilometre, a lap over. For 10 s of riding; none once he is home.
    pub notice: Option<LiveNotice>,
    /// His place. Before the start and while it is neutral it is only where he is among the others,
    /// and counts for nothing: what a screen shows then is `standing_number_text`.
    pub rank: u32,
    /// That in words: "7th".
    pub rank_text: String,
    /// How many take part, with him.
    pub rider_count: u32,
    /// That in words: "of 12".
    pub rider_count_text: String,
    /// What a screen shows large for where he stands: his place, "7th"; before the start and while
    /// it is neutral, when nobody has one, how many there are, "12".
    pub standing_number_text: String,
    /// The words after it: "of 12"; without a place "riders".
    pub standing_word_text: String,
    /// How he came to the place he has: none before the first change, and while he has not
    /// held it for two seconds.
    pub change: Option<RankChange>,
    /// The lap he is in, from 1; the last one also after the finish.
    pub lap: u32,
    /// That in words: "Lap 2 of 3"; "Start to finish" if there is one only; "Neutral start" while
    /// none has begun.
    pub lap_text: String,
    /// Where he is on the course, every lap counted: what profile, map and graph go by. The
    /// distance ridden is another number, for the riders line up along the road. While he rolls out
    /// before the line of a loop it is below 0: the end of the lap before.
    pub place_m: f64,
    /// How far he has to go, in the race: while it is neutral, from its start.
    pub left_m: f64,
    /// That in words: "14.2 km to go".
    pub left_text: String,
    /// Its figure alone, to be shown large: "14.2".
    pub left_number_text: String,
    /// The words after the figure: "km to go".
    pub left_word_text: String,
    /// The mark beside the distance in the last kilometre.
    pub left_mark: Option<DistanceMark>,
    /// The share of the air drag that the others save him, and the lead car of a roll-out; a little
    /// below 0 level with one.
    pub shelter_percent: f64,
    /// That in words: "sheltered 35 %", "in the wind", "7 % more wind".
    pub shelter_text: String,
    /// How full the bar that shows it is, 0 to 1: empty in the wind and beside another, full
    /// with what the best place behind one wheel saves, and with more than that in a bunch.
    pub shelter_fill: f64,
    /// What he does about the wheel ahead.
    pub stance: StanceWord,
    /// The wheel that he holds or is lined up behind; none by himself, and none while he passes
    /// or rides beside somebody.
    pub wheel: Option<LiveWheel>,
    /// Who is to be named where the riders are drawn: the wheel he has ahead, then who is
    /// attacking. Nobody once he is home.
    pub name_tags: Vec<NameTag>,
    /// The groups on the road, the foremost first. Who is home is in none. There are none while it
    /// is neutral: no gap counts.
    pub groups: Vec<LiveGroup>,
    /// What happened last, for as long as it is news: 10 s of riding.
    pub news: Option<LiveNews>,
    /// How he has done, once he is home.
    pub result: Option<RaceResultLine>,
    /// What to say then: "Finished. Ride on as long as you like."
    pub finish_text: Option<String>,
}

/// The neutral roll-out: the field rides behind a lead car up to kilometre zero, where the flag
/// drops.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LiveRollOut {
    /// How far the first of the field still have to go to kilometre zero.
    pub left_m: f64,
    /// What this is called: "Neutral start".
    pub title_text: String,
    /// That distance's figure alone, to be shown large, in steps of ten metres: "320", "1.2".
    pub left_number_text: String,
    /// The words after the figure: "m to the start".
    pub left_word_text: String,
    /// Whether everybody stands and waits for the rider.
    pub waits: bool,
    /// What to say then: "The field waits for you". None while the field rolls.
    pub waits_text: Option<String>,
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
    /// The places gained or lost: "▲ 1", "▼ 3".
    pub text: String,
    /// How long ago it was, in seconds of riding.
    pub age_s: f64,
}

/// A rider to be named over where he is drawn.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NameTag {
    /// Who, as in `ride_race`.
    pub rider_id: String,
    /// His name.
    pub name: String,
    /// How far ahead he is, if his is the wheel, in metres; none of who is only attacking.
    pub gap_m: Option<f64>,
    /// That in words, as said after the name: "0.8 m".
    pub gap_text: Option<String>,
    /// Whether he is attacking: for 15 s of riding after he did, unless he is caught,
    /// dropped or home before.
    pub is_attacking: bool,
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
    /// What the rider has to give to stay there; none unless he is held on it and moving, none
    /// once he is home, and none where it is more than anybody of his level gives (`rides_away`).
    pub hold_power_w: Option<u32>,
    /// That in words: "168 W to hold this wheel".
    pub hold_power_text: Option<String>,
    /// Whether staying there takes more than a rider with his FTP gives even for a few seconds,
    /// so that no number is told. Never for a rider without an FTP.
    pub rides_away: bool,
    /// That in words, for the number's place: "Rides away".
    pub rides_away_text: Option<String>,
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
    /// Who did it, as the sentence begins: "Anna", "You". A name too long for its place is
    /// cut, and the rest of the sentence kept.
    pub name: String,
    /// The rest of the sentence: "attacks", "finishes 3rd".
    pub deed_text: String,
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
        let (racer, kind, deed) = self.deed(event)?;
        Some(RaceNews {
            number: number as u32,
            at: ridden(event.time_s),
            rider_id: racer.id.clone(),
            kind,
            text: format!("{} {deed}", racer.name),
        })
    }

    /// Who did what, and the sentence after his name.
    fn deed(&self, event: &RaceEventRecord) -> Option<(&Racer, RaceNewsKind, String)> {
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
        Some((racer, kind, format!("{does}{}", rank.unwrap_or_default())))
    }

    /// Who attacked a short while ago and has not been caught, dropped or come home since,
    /// in the order in which they went. The rider himself is not among them.
    fn attackers(&self, events: &[Event], now_s: f64) -> Vec<&Racer> {
        let mut attackers: Vec<&Racer> = Vec::new();
        for event in events {
            let record = RaceEventRecord::from(event);
            let Some(racer) = self.get(record.rider).filter(|racer| !racer.is_me) else {
                continue;
            };
            match record.event {
                RaceEventKind::Attack if now_s - record.time_s < ATTACKER_NAMED_S => {
                    if !attackers.contains(&racer) {
                        attackers.push(racer);
                    }
                }
                RaceEventKind::Caught | RaceEventKind::Dropped | RaceEventKind::Finished => {
                    attackers.retain(|one| *one != racer);
                }
                _ => {}
            }
        }
        attackers
    }

    /// The wheel ahead, then the attackers; one who is both is one tag.
    fn name_tags(&self, wheel: Option<&LiveWheel>, events: &[Event], now_s: f64) -> Vec<NameTag> {
        let mut tags: Vec<NameTag> = wheel
            .map(|wheel| NameTag {
                rider_id: wheel.rider_id.clone(),
                name: wheel.name.clone(),
                gap_m: Some(wheel.gap_m),
                gap_text: Some(wheel.gap_text.clone()),
                is_attacking: false,
            })
            .into_iter()
            .collect();
        for racer in self.attackers(events, now_s) {
            match tags.iter_mut().find(|tag| tag.rider_id == racer.id) {
                Some(tag) => tag.is_attacking = true,
                None => tags.push(NameTag {
                    rider_id: racer.id.clone(),
                    name: racer.name.clone(),
                    gap_m: None,
                    gap_text: None,
                    is_attacking: true,
                }),
            }
        }
        tags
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
            let time = ranked.time_s.map(ridden);
            let gap_text = gap_s.map(|gap| format!("+{}", gap_time(gap)));
            let unfinished_text = time.is_none().then(|| "Not finished".to_owned());
            let clock_text = time.as_ref().map(|time| time.text.clone());
            let clock_text = clock_text
                .or_else(|| unfinished_text.clone())
                .unwrap_or_default();
            Some(RaceResultLine {
                rider_id: racer.id.clone(),
                name: racer.name.clone(),
                is_me: racer.is_me,
                colour: racer.colour,
                rank: ranked.rank as u32,
                rank_text: ordinal(ranked.rank),
                rank_number_text: ranked.rank.to_string(),
                time,
                gap_s,
                result_text: gap_text.clone().unwrap_or_else(|| clock_text.clone()),
                gap_text,
                unfinished_text,
                clock_text,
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

/// What the wheel that he holds asks of him.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Asked {
    /// So much.
    Power(Watts),
    /// More than a rider with his FTP gives even for a few seconds: that wheel rides away from
    /// him, and a number would be true and of no use.
    TooMuch,
}

/// What it takes to stay on the wheel he holds: only while the race keeps him on it, under way
/// and not yet home.
pub(super) fn asked(ride: &RideSnapshot, race: &RaceStatus) -> Option<Asked> {
    let is_moving =
        ride.state == RideState::Riding && ride.speed.is_some_and(|speed| speed.0 > 0.0);
    let is_held = is_moving && race.stance == Stance::Holding && race.stage == RaceStage::Racing;
    let wheel = race.wheel.filter(|_| is_held)?;
    let most = ride.ftp.map(|ftp| most_of_anybody(ftp.as_f64()));
    Some(match most {
        Some(most) if wheel.power_w > most => Asked::TooMuch,
        _ => Asked::Power(Watts(wheel.power_w.max(0.0).round() as i16)),
    })
}

/// That as a power, where it is one. The card's number and the mark on the zone bar are this.
pub(super) fn hold_power(ride: &RideSnapshot, race: &RaceStatus) -> Option<Watts> {
    match asked(ride, race)? {
        Asked::Power(watts) => Some(watts),
        Asked::TooMuch => None,
    }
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

/// The distance to go as figure and words, "14.2" and "km to go", "900" and "m to go". In the
/// last kilometre it counts in hundreds of metres, under 100 m in tens and under 10 m in metres,
/// always rounded up: it never says less than is left, and it is 0 on the line only.
fn left_parts(metres: f64) -> (String, String) {
    // A hair above a mark, from sums of floats, is the mark.
    let up = |step: f64| ((metres - 1e-6) / step).ceil().max(0.0) * step;
    let length = if metres > LAST_KILOMETRE_M {
        road_length(metres)
    } else if metres > 100.0 {
        match up(100.0) {
            next if next >= LAST_KILOMETRE_M => "1 km".to_owned(),
            next => road_length(next),
        }
    } else if metres > 10.0 {
        format!("{:.0} m", up(10.0))
    } else if metres > 0.0 {
        format!("{:.0} m", up(1.0).max(1.0))
    } else {
        "0 m".to_owned()
    };
    let (figure, unit) = length.split_once(' ').unwrap_or((&length, ""));
    (figure.to_owned(), format!("{unit} to go"))
}

/// What is left of a roll-out as figure and words, "320" and "m to the start", in steps of ten
/// metres: it is 0 only when the flag drops.
fn neutral_parts(metres: f64) -> (String, String) {
    let length = road_length((metres / 10.0).ceil() * 10.0);
    let (figure, unit) = length.split_once(' ').unwrap_or((&length, ""));
    (figure.to_owned(), format!("{unit} to the start"))
}

/// "7th of 12"; "Not finished".
pub(crate) fn placing_text(race: &RaceFacts) -> String {
    if race.is_finished {
        format!("{} of {}", ordinal(race.rank as usize), race.riders)
    } else {
        "Not finished".to_owned()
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
///
/// `start_m` is where it began on the course.
pub(crate) fn as_ridden(
    race: &ResolvedRace,
    laps: u32,
    start_m: f64,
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
        start_m,
        flamme_m: flamme_m(race.finish_m, start_m),
        zero_m: race.roll_out.map(|_| start_m),
        length_text: road_length(race.finish_m - start_m),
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
    /// Whether it has a neutral roll-out.
    has_roll_out: bool,
    notices: Notices,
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
            has_roll_out: race.roll_out.is_some(),
            notices: Notices::default(),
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
            start_m: race.start.0,
            flamme_m: flamme_m(race.length.0, race.start.0),
            zero_m: self.has_roll_out.then_some(race.start.0),
            length_text: road_length(race.length.0 - race.start.0),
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
        // The time of the race: what has happened in it is told by that.
        let raced = now.saturating_sub(race.began.unwrap_or(now));
        // On the grid nobody has a place, nor behind the lead car: nobody gains or loses one.
        let has_places = ride.state != RideState::Ready && race.roll_out.is_none();
        if has_places {
            self.note_rank(race.rank, now);
        }
        // Beside a place that he does not hold yet it would be the change to another one.
        let change = self.change.filter(|_| self.rank == Some(race.rank));
        let change = change.filter(|(_, since)| now.saturating_sub(*since) < CHANGE_TOLD);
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
        // The race tells a wheel only while he is behind it, in its line and with a gap; one
        // that he goes past is no wheel to show.
        let is_passing = race.stance == Stance::Passing;
        let wheel = race.wheel.as_ref().filter(|_| !is_passing);
        let wheel = wheel.and_then(|wheel| {
            let racer = stands(rider_number(wheel.rider))?;
            let gap_m = wheel.gap_m;
            let asked = asked(ride, race);
            let watts = hold_power(ride, race).map(|watts| watts.0);
            let is_away = asked == Some(Asked::TooMuch);
            Some(LiveWheel {
                rider_id: racer.id.clone(),
                name: racer.name.clone(),
                gap_m,
                gap_text: gap_metres(gap_m),
                hold_power_w: watts.map(|watts| u32::from(watts.unsigned_abs())),
                hold_power_text: watts.map(|watts| format!("{watts} W to hold this wheel")),
                rides_away: is_away,
                rides_away_text: is_away.then(|| "Rides away".to_owned()),
            })
        });
        let name_tags = match result {
            Some(_) => Vec::new(),
            None => self
                .racers
                .name_tags(wheel.as_ref(), &race.events, raced.as_secs_f64()),
        };
        // Without a place the field is counted in its stead.
        let (standing_number_text, standing_word_text) = if has_places {
            (ordinal(race.rank), format!("of {count}"))
        } else {
            (count.to_string(), "riders".to_owned())
        };
        let roll_out = race.roll_out.as_ref().map(|car| {
            let (left_number_text, left_word_text) = neutral_parts(car.left_m);
            let waits = car.waits && ride.state == RideState::Riding;
            LiveRollOut {
                left_m: car.left_m,
                title_text: "Neutral start".to_owned(),
                left_number_text,
                left_word_text,
                waits,
                waits_text: waits.then(|| THE_FIELD_WAITS.to_owned()),
            }
        });
        let is_riding = ride.state == RideState::Riding;
        let (left_number_text, left_word_text) = left_parts(race.left.0);
        let has_flamme = flamme_m(race.length.0, race.start.0).is_some();
        let notice = self.notice(ride, race, raced, has_flamme, result.is_some());
        LiveRace {
            stage: stage_word(race.stage),
            car: lead_car::car(race, is_riding),
            pace: lead_car::pace(race, is_riding),
            notice,
            left_mark: finish::distance_mark(race.left.0, has_flamme).filter(|_| result.is_none()),
            rank: race.rank as u32,
            rank_text: ordinal(race.rank),
            rider_count: count,
            rider_count_text: format!("of {count}"),
            standing_number_text,
            standing_word_text,
            change: change.map(|(from, since)| RankChange {
                from_rank: from as u32,
                from_rank_text: ordinal(from),
                is_gain: race.rank < from,
                text: format!(
                    "{} {}",
                    if race.rank < from { "▲" } else { "▼" },
                    from.abs_diff(race.rank)
                ),
                age_s: age(since),
            }),
            lap: race.lap,
            lap_text: match (&roll_out, race.laps) {
                (Some(car), _) => car.title_text.clone(),
                (None, 1) => "Start to finish".to_owned(),
                (None, laps) => format!("Lap {} of {laps}", race.lap),
            },
            roll_out,
            place_m: race.place.0,
            left_m: race.left.0,
            left_text: format!("{left_number_text} {left_word_text}"),
            left_number_text,
            left_word_text,
            shelter_percent: shelter,
            shelter_text: if shelter > HARDLY {
                format!("sheltered {shelter:.0} %")
            } else if shelter < -HARDLY {
                format!("{:.0} % more wind", -shelter)
            } else {
                "in the wind".to_owned()
            },
            shelter_fill: (race.shelter / MOST_BEHIND_ONE).clamp(0.0, 1.0),
            stance: match race.stance {
                Stance::Free => StanceWord::Free,
                Stance::Holding => StanceWord::Holding,
                Stance::Passing => StanceWord::Passing,
                Stance::FallingBack => StanceWord::FallingBack,
            },
            wheel,
            name_tags,
            groups: race
                .groups
                .iter()
                .enumerate()
                .filter(|_| race.roll_out.is_none())
                .map(|(index, group)| self.group(race, index, group))
                .collect(),
            news: race.events.last().and_then(|event: &Event| {
                let age_s = (raced.as_secs_f64() - event.time_s).max(0.0);
                if age_s >= NEWS_TOLD_S {
                    return None;
                }
                let (racer, kind, deed_text) = self.racers.deed(&RaceEventRecord::from(event))?;
                Some(LiveNews {
                    number: (race.events.len() - 1) as u32,
                    rider_id: racer.id.clone(),
                    kind,
                    text: format!("{} {deed_text}", racer.name),
                    name: racer.name.clone(),
                    deed_text,
                    age_s,
                })
            }),
            finish_text: result
                .is_some()
                .then(|| "Finished. Ride on as long as you like.".to_owned()),
            result,
        }
    }

    /// The brief notice on the card, while he races: none before the start and behind the lead
    /// car, none once he is home.
    fn notice(
        &mut self,
        ride: &RideSnapshot,
        race: &RaceStatus,
        raced: Duration,
        has_flamme: bool,
        is_home: bool,
    ) -> Option<LiveNotice> {
        let began = race.began.filter(|_| ride.state != RideState::Ready)?;
        if is_home || race.roll_out.is_some() {
            return None;
        }
        self.notices.tell(Moment {
            raced,
            // Without a roll-out it began with the ride, and there was no flag.
            had_flag: !began.is_zero(),
            lap: race.lap,
            laps: race.laps,
            left_m: race.left.0,
            has_flamme,
        })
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
        // Once he is home nobody is told of by how far he is: the others are left to ride.
        // Nor while it is neutral, when no gap counts.
        let is_racing = race.stage == RaceStage::Racing && race.roll_out.is_none();
        let riders = race.riders.iter().map(|rider| {
            let gap_m = (is_racing && !is_me(&rider.ranked))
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
    use coach_core::race::resolve::{ResolvedBot, ResolvedRollOut};
    use coach_core::race::result::RiderId;
    use coach_core::race::shelter::Place;
    use coach_core::units::{Metres, MetresPerSecond, Watts};

    use super::*;
    use crate::ride::lead_car::PaceWord;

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
            roll_out: None,
            bots: vec![bot("Anna"), bot("Ben"), bot("Carl")],
        }
    }

    fn status() -> RaceStatus {
        RaceStatus {
            stage: RaceStage::Racing,
            roll_out: None,
            lead_car: None,
            began: Some(Duration::ZERO),
            start: Metres(0.0),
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

    /// A wheel that takes more than anybody of his level gives is said to ride away, with no
    /// number and no mark; without an FTP nothing is known of his level and the number stays.
    #[test]
    fn a_wheel_that_nobody_of_his_level_holds_rides_away() {
        let held = |power_w: f64, ftp: Option<i16>| {
            let wheel = WheelView {
                rider: RiderId::Bot(0),
                gap_m: 1.5,
                power_w,
            };
            let race = RaceStatus {
                stance: Stance::Holding,
                wheel: Some(wheel),
                ..status()
            };
            let ride = RideSnapshot {
                ftp: ftp.map(Watts),
                ..at(10)
            };
            let live = Teller::new(&self::race()).live(&ride, &race);
            let wheel = live.wheel.unwrap_or_else(|| unreachable!("he holds one"));
            (
                wheel.hold_power_w,
                wheel.rides_away.then_some(wheel.rides_away_text).flatten(),
                hold_power(&ride, &race),
            )
        };
        // The best sprinter with 200 W of FTP has 1060 W for 5 s.
        assert_eq!(
            held(1060.0, Some(200)),
            (Some(1060), None, Some(Watts(1060)))
        );
        let away = Some("Rides away".to_owned());
        assert_eq!(held(1061.0, Some(200)), (None, away.clone(), None));
        assert_eq!(held(2263.0, Some(200)), (None, away, None));
        assert_eq!(held(2263.0, None), (Some(2263), None, Some(Watts(2263))));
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
        assert_eq!((held.rides_away, held.rides_away_text), (false, None));
        assert_eq!((&*live.lap_text, &*live.rank_text), ("Lap 2 of 3", "3rd"));
        // On his way past there is no wheel to hold. That a wheel is one only while he is
        // behind it, in its line and with a gap, is the race's to say (`coach-core`).
        let told = |stance| {
            let race = RaceStatus {
                stance,
                wheel: Some(wheel),
                ..status()
            };
            Teller::new(&self::race()).live(&at(10), &race).wheel
        };
        assert_eq!(told(Stance::Passing), None);
        for stance in [Stance::Free, Stance::Holding, Stance::FallingBack] {
            assert!(told(stance).is_some());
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
        // And is no longer told after six seconds.
        assert_eq!(change(21, 2), None);
        assert_eq!(change(22, 4), None);
        // Every place has to be held for itself.
        assert_eq!(change(23, 5), None);
        assert_eq!(change(24, 5), None);
        assert_eq!(change(25, 5), Some((2, false, 0.0)));
    }

    #[test]
    fn it_counts_down_in_hundreds_then_tens_then_metres_and_never_says_less() {
        for (metres, told) in [
            (14_230.0, "14.2 km"),
            (1_040.0, "1.0 km"),
            (1_001.0, "1.0 km"),
            (1_000.0, "1 km"),
            (999.0, "1 km"),
            (950.0, "1 km"),
            (901.0, "1 km"),
            (900.0, "900 m"),
            (899.9, "900 m"),
            (101.0, "200 m"),
            (100.0, "100 m"),
            (99.0, "100 m"),
            (91.0, "100 m"),
            (80.0, "80 m"),
            (12.0, "20 m"),
            (11.0, "20 m"),
            (10.0, "10 m"),
            (9.2, "10 m"),
            (9.0, "9 m"),
            (0.5, "1 m"),
            (1e-9, "1 m"),
            (0.0, "0 m"),
        ] {
            let (figure, word) = left_parts(metres);
            assert_eq!(
                format!("{figure} {word}"),
                format!("{told} to go"),
                "{metres}"
            );
        }
        let live = Teller::new(&race()).live(&at(10), &status());
        assert_eq!(
            (
                &*live.left_number_text,
                &*live.left_word_text,
                &*live.left_text
            ),
            ("3.0", "km to go", "3.0 km to go")
        );
    }

    /// What a screen shows large, and after it: nobody has a place on the grid.
    #[test]
    fn where_he_stands_before_the_start_and_after_it() {
        let mut teller = Teller::new(&race());
        let mut told = |ride: &RideSnapshot| {
            let live = teller.live(ride, &status());
            (live.standing_number_text, live.standing_word_text)
        };
        let waiting = RideSnapshot {
            state: RideState::Ready,
            ..at(0)
        };
        assert_eq!(told(&waiting), ("4".to_owned(), "riders".to_owned()));
        assert_eq!(told(&at(10)), ("3rd".to_owned(), "of 4".to_owned()));
    }

    #[test]
    fn places_gained_and_lost_in_words() {
        let mut teller = Teller::new(&race());
        let mut change = |seconds: u64, rank: usize| {
            let race = RaceStatus { rank, ..status() };
            teller
                .live(&at(seconds), &race)
                .change
                .map(|change| change.text)
        };
        change(0, 4);
        change(1, 1);
        assert_eq!(change(3, 1).as_deref(), Some("▲ 3"));
        change(10, 2);
        assert_eq!(change(12, 2).as_deref(), Some("▼ 1"));
        assert_eq!(change(17, 2).as_deref(), Some("▼ 1"));
        assert_eq!(change(18, 2), None);
    }

    #[test]
    fn the_bar_of_the_shelter_is_full_on_one_wheel_and_empty_in_the_wind() {
        let fill = |shelter| {
            let race = RaceStatus {
                shelter,
                ..status()
            };
            Teller::new(&self::race()).live(&at(10), &race).shelter_fill
        };
        assert_eq!((fill(0.0), fill(-0.07)), (0.0, 0.0));
        assert_eq!((fill(0.35), fill(0.6)), (1.0, 1.0));
        assert!((fill(0.175) - 0.5).abs() < 1e-9);
    }

    fn event(time_s: f64, rider: RiderId, kind: EventKind) -> Event {
        Event {
            time_s,
            distance_m: 100.0,
            rider,
            kind,
        }
    }

    /// The name is given apart from what follows it, so that a long one can be cut alone.
    #[test]
    fn what_happened_is_news_for_a_while_and_in_two_parts() {
        let long = "Maximiliane ".repeat(9);
        let mut long_named = race();
        long_named.bots[0].name = long.clone();
        let news = |race_of: &ResolvedRace, kind, seconds| {
            let status = RaceStatus {
                events: vec![event(100.0, RiderId::Bot(0), kind)].into(),
                ..status()
            };
            Teller::new(race_of).live(&at(seconds), &status).news
        };
        let told = news(&long_named, EventKind::Attack, 101)
            .unwrap_or_else(|| unreachable!("it has just happened"));
        assert_eq!((&*told.name, &*told.deed_text), (&*long, "attacks"));
        assert_eq!(told.text, format!("{long} attacks"));
        let told = news(&race(), EventKind::Finished(3), 109)
            .unwrap_or_else(|| unreachable!("still news"));
        assert_eq!(
            (&*told.name, &*told.deed_text, &*told.text),
            ("Anna", "finishes 3rd", "Anna finishes 3rd")
        );
        assert_eq!(news(&race(), EventKind::Attack, 110), None);
    }

    #[test]
    fn who_is_named_and_for_how_long() {
        let (anna, ben, carl) = (RiderId::Bot(0), RiderId::Bot(1), RiderId::Bot(2));
        let wheel = Some(WheelView {
            rider: anna,
            gap_m: 0.8,
            power_w: 170.0,
        });
        let told = |events: Vec<Event>, wheel: Option<WheelView>, seconds| {
            let status = RaceStatus {
                events: events.into(),
                wheel,
                ..status()
            };
            let live = Teller::new(&self::race()).live(&at(seconds), &status);
            let tag = |tag: NameTag| {
                assert_eq!(tag.gap_m.is_some(), tag.gap_text.is_some());
                let detail = tag.gap_text.unwrap_or_default();
                (tag.name, detail, tag.is_attacking)
            };
            live.name_tags.into_iter().map(tag).collect::<Vec<_>>()
        };
        let named =
            |name: &str, detail: &str, attacks| (name.to_owned(), detail.to_owned(), attacks);
        let attack = |at_s, who| event(at_s, who, EventKind::Attack);
        assert_eq!(told(vec![], wheel, 100), [named("Anna", "0.8 m", false)]);
        // The wheel first, then whoever went, for 15 s; one who is both is one name.
        let gone = vec![attack(90.0, carl), attack(95.0, anna), attack(96.0, carl)];
        assert_eq!(
            told(gone.clone(), wheel, 100),
            [named("Anna", "0.8 m", true), named("Carl", "", true)]
        );
        assert_eq!(
            told(gone.clone(), None, 109),
            [named("Anna", "", true), named("Carl", "", true)]
        );
        assert_eq!(told(gone.clone(), None, 110), [named("Carl", "", true)]);
        assert_eq!(told(gone, None, 111), []);
        // Caught, dropped or home, and he is no longer named.
        for end in [
            EventKind::Caught,
            EventKind::Dropped,
            EventKind::Finished(1),
        ] {
            let events = vec![attack(95.0, ben), event(98.0, ben, end)];
            assert_eq!(told(events, None, 100), [], "{end:?}");
        }
        // Getting away does not end it, and another attack begins it again.
        let again = vec![
            attack(80.0, ben),
            event(83.0, ben, EventKind::Caught),
            attack(95.0, ben),
            event(99.0, ben, EventKind::Away),
        ];
        assert_eq!(told(again, None, 100), [named("Ben", "", true)]);
        // The rider himself is not named to himself.
        assert_eq!(told(vec![attack(95.0, RiderId::Human)], None, 100), []);
    }

    /// Once he is home nobody is named, and nobody is told of by how far he is.
    #[test]
    fn home_he_is_told_of_nobody() {
        let ranked = |rider, rank, time_s| Ranked {
            rank,
            rider,
            time_s,
            distance_m: 6000.0,
        };
        let view = |ranked, along_m| RiderView {
            ranked,
            place: Place {
                along_m,
                aside_m: 0.0,
            },
            speed: 10.0,
            power: Watts(200),
            shelter: 0.0,
            group: None,
            gap_m: 0.0,
            gap_s: 0.0,
        };
        let (anna, me) = (RiderId::Bot(0), RiderId::Human);
        let riders = |time_s| {
            vec![
                view(ranked(anna, 1, Some(500.0)), 6000.0),
                view(ranked(me, 2, time_s), 5000.0),
            ]
        };
        let attack = vec![event(99.0, anna, EventKind::Attack)];
        let status = |stage, time_s: Option<f64>| RaceStatus {
            stage,
            riders: riders(time_s),
            events: attack.clone().into(),
            result: match time_s {
                Some(_) => vec![ranked(anna, 1, Some(500.0)), ranked(me, 2, time_s)].into(),
                None => Vec::new().into(),
            },
            ..self::status()
        };
        let mut teller = Teller::new(&race());
        let racing = status(RaceStage::Racing, None);
        assert_eq!(teller.live(&at(100), &racing).name_tags.len(), 1);
        let gap = teller.field(&at(100), &racing).riders[0].gap_text.clone();
        assert!(gap.is_some());
        let home = status(RaceStage::Finished, Some(511.4));
        let live = teller.live(&at(100), &home);
        assert_eq!(live.name_tags, []);
        let field = teller.field(&at(100), &home);
        assert!(
            field
                .riders
                .iter()
                .all(|rider| rider.gap_text.is_none() && rider.gap_m.is_none())
        );
        let mine = live.result.unwrap_or_else(|| unreachable!("he is home"));
        assert_eq!(
            (
                &*mine.rank_number_text,
                &*mine.clock_text,
                &*mine.result_text
            ),
            ("2", "8:31", "+11 s")
        );
    }

    /// The one text of a line of results: the winner's time, else the gap, else that he did
    /// not finish.
    #[test]
    fn a_result_is_a_time_a_gap_or_unfinished() {
        let line = |rider, rank, time_s| RaceRankRecord {
            rider,
            rank,
            time_s,
            place_m: 6000.0,
        };
        let told = Racers::of(&race()).results(&[
            line(1, 1, Some(500.0)),
            line(2, 2, Some(511.0)),
            line(0, 3, None),
        ]);
        let words: Vec<_> = told
            .iter()
            .map(|line| {
                (
                    &*line.rank_number_text,
                    &*line.clock_text,
                    &*line.result_text,
                )
            })
            .collect();
        assert_eq!(
            words,
            [
                ("1", "8:20", "8:20"),
                ("2", "8:31", "+11 s"),
                ("3", "Not finished", "Not finished"),
            ]
        );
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
        assert_eq!(placing_text(&facts(true)), "7th of 12");
        assert_eq!(placing_text(&facts(false)), "Not finished");
    }

    /// Behind the lead car: no place, no gap, no group, and how far it is. From the flag on the time
    /// of the race counts, and for ten seconds a screen can say so.
    #[test]
    fn a_roll_out_is_told_until_the_flag_drops() {
        use coach_core::race::pace::PaceState;
        use coach_core::race::race::{PaceView, RollOutView};
        let state = PaceState::OnPace;
        let pace = PaceView { value: 0.5, state };
        let behind = |left_m, waits| RaceStatus {
            roll_out: Some(RollOutView {
                left_m,
                waits,
                pace,
            }),
            began: None,
            rank: 2,
            groups: vec![RaceGroup {
                ahead_s: 0.0,
                size: 4,
                has_me: true,
                place: Metres(-100.0),
            }],
            ..status()
        };
        let mut teller = Teller::new(&race());
        let texts = |teller: &mut Teller, left_m, waits| {
            let told = teller.live(&at(30), &behind(left_m, waits));
            assert_eq!(
                (told.notice, told.change, told.groups.len()),
                (None, None, 0)
            );
            assert_eq!(
                told.standing_number_text + " " + &told.standing_word_text,
                "4 riders"
            );
            assert_eq!(told.lap_text, "Neutral start");
            told.roll_out.map(|car| {
                assert_eq!(car.title_text, "Neutral start");
                let distance = car.left_number_text + " " + &car.left_word_text;
                (distance, car.waits, car.waits_text)
            })
        };
        for (left_m, text) in [
            (1240.0, "1.2 km to the start"),
            (500.0, "500 m to the start"),
            (313.2, "320 m to the start"),
            (0.3, "10 m to the start"),
        ] {
            let told = Some((text.to_owned(), false, None));
            assert_eq!(texts(&mut teller, left_m, false), told);
        }
        let waits = Some("The field waits for you".to_owned());
        let told = Some(("420 m to the start".to_owned(), true, waits));
        assert_eq!(texts(&mut teller, 420.0, true), told);

        // The flag dropped after 70 s of the ride, and Anna attacks 3 s into the race.
        let attack = Event {
            time_s: 3.0,
            distance_m: 40.0,
            rider: RiderId::Bot(0),
            kind: EventKind::Attack,
        };
        let racing = RaceStatus {
            began: Some(Duration::from_secs(70)),
            rank: 3,
            events: vec![attack].into(),
            ..status()
        };
        let told = teller.live(&at(75), &racing);
        assert_eq!(told.roll_out, None);
        let flag = told.notice.map(|notice| (notice.text, notice.age_s));
        assert_eq!(flag, Some(("Racing".to_owned(), 5.0)));
        assert_eq!(told.standing_number_text, "3rd");
        // He had none before, so this is no change.
        assert_eq!(told.change, None);
        assert_eq!(told.news.map(|news| news.age_s), Some(2.0));
        assert_eq!(told.name_tags.len(), 1);
        assert_eq!(teller.live(&at(80), &racing).notice, None);
        assert_eq!(Teller::new(&race()).live(&at(5), &status()).notice, None);
        let news = teller
            .news(&racing)
            .map(|race| race.events[0].at.text.clone());
        assert_eq!(news.as_deref(), Some("0:03"));
    }

    /// The car is told as long as there is one, still while the clock stands; the pace until the flag
    /// drops, in words where the field waits or he is held and rides.
    #[test]
    fn the_lead_car_and_the_pace_are_told() {
        use coach_core::race::pace::PaceState;
        use coach_core::race::race::{LeadCarView, PaceView, RollOutView};
        let car = |is_leaving| LeadCarView {
            rear: Place {
                along_m: -120.0,
                aside_m: 0.0,
            },
            length_m: 4.7,
            ahead_m: 3.456,
            speed: 8.25,
            is_leaving,
        };
        let behind = |value, state| RaceStatus {
            roll_out: Some(RollOutView {
                left_m: 100.0,
                waits: false,
                pace: PaceView { value, state },
            }),
            began: None,
            lead_car: Some(car(false)),
            shelter: 0.7,
            ..status()
        };
        let mut teller = Teller::new(&race());
        let mut told = |ride: &RideSnapshot, value, state| {
            let live = teller.live(ride, &behind(value, state));
            // Not hidden, though the pace stands in its place.
            assert_eq!(live.shelter_text, "sheltered 70 %");
            let car = live.car.unwrap_or_else(|| unreachable!("there is one"));
            assert_eq!(
                (car.ahead_m, car.rear_m, car.is_leaving),
                (3.46, -120.0, false)
            );
            let pace = live.pace.unwrap_or_else(|| unreachable!("it is neutral"));
            assert_eq!((pace.on_pace_from, pace.on_pace_to), (0.3, 0.7));
            (car.speed_mps, pace.value, pace.state, pace.state_text)
        };
        let words = |text: &str| Some(text.to_owned());
        let waits = (
            8.25,
            0.123,
            PaceWord::FieldWaits,
            words("The field waits for you"),
        );
        assert_eq!(told(&at(30), 0.1234, PaceState::FieldWaits), waits);
        let on_pace = (8.25, 0.5, PaceWord::OnPace, None);
        assert_eq!(told(&at(30), 0.5, PaceState::OnPace), on_pace);
        let held = (8.25, 0.9, PaceWord::Held, words("Held behind the car"));
        assert_eq!(told(&at(30), 0.9, PaceState::Held), held);
        let stands = RideSnapshot {
            state: RideState::Ready,
            ..at(0)
        };
        let on_the_grid = (0.0, 0.0, PaceWord::FieldWaits, None);
        assert_eq!(told(&stands, 0.0, PaceState::FieldWaits), on_the_grid);

        let leaving = RaceStatus {
            lead_car: Some(car(true)),
            ..status()
        };
        let live = teller.live(&at(75), &leaving);
        assert_eq!(
            (live.pace, live.car.map(|car| car.is_leaving)),
            (None, Some(true))
        );
        let live = teller.live(&at(75), &status());
        assert_eq!((live.pace, live.car), (None, None));
    }

    /// Where the finish, the last kilometre and kilometre zero are, for the graph and the
    /// banners: on a loop, on a road ridden once, with a roll-out and without, and in a race
    /// too short for a flamme rouge.
    #[test]
    fn the_places_of_a_finish_are_told() {
        let told = |roll_out: bool, start_m: f64, length_m: f64| {
            let mut resolved = race();
            resolved.roll_out = roll_out.then_some(ResolvedRollOut {
                length_m: 500.0,
                power_w: 95.0,
            });
            let status = RaceStatus {
                start: Metres(start_m),
                length: Metres(length_m),
                ..status()
            };
            let race = Teller::new(&resolved).news(&status);
            race.map(|race| (race.length_m, race.flamme_m, race.zero_m))
        };
        assert_eq!(told(false, 0.0, 6000.0), Some((6000.0, Some(5000.0), None)));
        // On a loop the field starts before the line: the race is that without the roll-out.
        assert_eq!(
            told(true, 0.0, 6000.0),
            Some((6000.0, Some(5000.0), Some(0.0)))
        );
        assert_eq!(
            told(true, 500.0, 6000.0),
            Some((6000.0, Some(5000.0), Some(500.0)))
        );
        assert_eq!(told(false, 0.0, 1100.0), Some((1100.0, None, None)));
        assert_eq!(told(true, 500.0, 1600.0), Some((1600.0, None, Some(500.0))));
    }

    /// The notice of the card from one moment to the next, and none before the start or
    /// once he is home.
    #[test]
    fn a_notice_is_on_the_card_while_he_races() {
        let mut teller = Teller::new(&race());
        let at_left = |lap, left_m| RaceStatus {
            lap,
            left: Metres(left_m),
            ..status()
        };
        let texts = |teller: &mut Teller, ride: RideSnapshot, race: &RaceStatus| {
            let told = teller.live(&ride, race);
            (told.notice.map(|notice| notice.text), told.left_mark)
        };
        assert_eq!(
            texts(&mut teller, at(10), &at_left(1, 4000.0)),
            (None, None)
        );
        let lap = texts(&mut teller, at(11), &at_left(2, 2000.0));
        assert_eq!(lap, (Some("2 laps to go".to_owned()), None));
        let kilometre = texts(&mut teller, at(15), &at_left(2, 990.0));
        let mark = Some(DistanceMark::LastKilometre);
        assert_eq!(kilometre, (Some("Last kilometre".to_owned()), mark));
        let sprint = texts(&mut teller, at(60), &at_left(2, 80.0));
        assert_eq!(sprint, (None, Some(DistanceMark::Finish)));
        // Over the line there is a result, and nothing more is said.
        let home = RaceStatus {
            stage: RaceStage::Finished,
            result: vec![Ranked {
                rider: RiderId::Human,
                rank: 1,
                time_s: Some(600.0),
                distance_m: 6000.0,
            }]
            .into(),
            ..at_left(3, 0.0)
        };
        assert_eq!(texts(&mut teller, at(61), &home), (None, None));

        // On the grid there is none, whatever the race says.
        let mut grid = at(0);
        grid.state = RideState::Ready;
        let mut teller = Teller::new(&race());
        assert_eq!(teller.live(&grid, &at_left(1, 900.0)).notice, None);
    }
}
