//! The week of today as a strip of seven days.

use std::time::Duration;

use coach_core::model::{Plan, PlannedSession, Record, Ride, RideOrigin};
use coach_store::Reader;
use serde::{Deserialize, Serialize};

use super::{HomeLayout, Seen, this_week};
use crate::app::Core;
use crate::calendar::{CalendarCard, CardStatus, Day, WeekTotals, weeks};
use crate::error::Result;
use crate::offer::Offer;
use crate::view::format::{count, distance, length, whole};
use crate::week_load::WeekLoad;
use crate::wire::Span;
use crate::worlds;

/// The week of today.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WeekStrip {
    /// What it adds up to: "2 h 20 of 6 h 00 planned · load 123 of 373"; none without anything.
    pub totals_text: Option<String>,
    /// Its days, from Monday.
    pub days: Vec<StripDay>,
}

/// A day of the strip.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StripDay {
    /// What stands over it: "Mon 21", today's "Fri 25 · Today" where a plan leads.
    pub label: String,
    /// What stands over its pop-up: "Friday 25 December".
    pub heading_text: String,
    /// Whether it is today.
    pub is_today: bool,
    /// The name of what is on it; none for an empty day.
    pub title_text: Option<String>,
    /// Its length and load: "1 h 05 · load 66", "1 h 10 · est. 72"; of a session that was
    /// skipped or missed its length alone, beside [`Self::status_text`].
    pub facts_text: Option<String>,
    /// What the calendar says of a session that was not ridden when it should: "Skipped",
    /// "Missed", "1 skipped".
    pub status_text: Option<String>,
    /// The day as the calendar has it: what a click on it opens.
    pub calendar_day: Day,
    /// What the pop-up of a day of several says of each of [`Day::cards`], in their order.
    pub entries: Vec<StripEntry>,
}

/// One of a day of several, in its pop-up.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StripEntry {
    /// Its length and load, and where it stands unless it is planned and to come; without
    /// the day, which stands over the pop-up: "1 h 00 · estimated load 60".
    pub facts_text: String,
    /// The plan it is of, if more than one plan is followed.
    pub plan_name: Option<String>,
    /// For a ride: chooses the same again; none if it cannot be ridden again.
    pub again: Option<Offer>,
}

/// The rider's name for a ride, or the workout's, or what came of a race, or else the world
/// it was ridden in.
fn ride_title(core: &Core, ride: &Ride) -> String {
    if ride.annotations.title.is_none() && ride.facts.workout.is_none() {
        if let Some(race) = &ride.facts.race {
            return crate::ride::race_text(race);
        }
        let world = ride.annotations.world.as_deref();
        if let Some(card) = world.and_then(|world| worlds::card_of(core, world))
            && ride.origin == RideOrigin::App
        {
            return card.name;
        }
    }
    ride.title().to_owned()
}

pub(super) fn load(
    core: &Core,
    reader: &Reader<'_>,
    seen: &Seen,
    layout: HomeLayout,
) -> Result<WeekStrip> {
    let week = weeks(core, reader, this_week(seen), 1)?.remove(0);
    let days = week
        .days
        .into_iter()
        .map(|mut day| -> Result<StripDay> {
            let entries = day
                .cards
                .iter()
                .map(|card| entry(core, reader, seen, card))
                .collect::<Result<_>>()?;
            let title_text = title(core, seen, &day.cards);
            let facts_text = facts(&day.cards);
            let status_text = status(&day.cards);
            let is_today = day.date == seen.rider.today;
            let mut label = day.date.strftime("%a %-d").to_string();
            // Without a plan an empty day is no rest day; today's says which it is.
            if !layout.has_plan() {
                let is_empty = day.cards.is_empty();
                day.empty_text = (is_today && is_empty).then(|| "Today".to_owned());
            } else if is_today {
                label.push_str(" · Today");
            }
            Ok(StripDay {
                entries,
                label,
                heading_text: day.date.strftime("%A %-d %B").to_string(),
                is_today,
                title_text,
                facts_text,
                status_text,
                calendar_day: day,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let rides = days
        .iter()
        .flat_map(|day| &day.calendar_day.cards)
        .filter(|card| card.ride.is_some())
        .count();
    Ok(WeekStrip {
        totals_text: totals(&week.totals, rides, layout),
        days,
    })
}

fn entry(core: &Core, reader: &Reader<'_>, seen: &Seen, card: &CalendarCard) -> Result<StripEntry> {
    let is_followed = |plan: &&Record<Plan>| seen.stands(&plan.data).is_followed();
    let several = seen.plans.iter().filter(is_followed).count() > 1;
    let session = match card.session.filter(|_| several) {
        Some(id) => reader.find::<PlannedSession>(id)?,
        None => None,
    };
    let of = session.and_then(|session| session.data.plan);
    let plan = of.and_then(|id| seen.plans.iter().find(|plan| plan.id == id));
    let mut facts = vec![super::length_and_load(card)];
    if card.status != CardStatus::Planned {
        facts.push(card.status_text.clone());
    }
    facts.retain(|fact| !fact.is_empty());
    Ok(StripEntry {
        facts_text: facts.join(" · "),
        plan_name: plan.map(|plan| plan.data.name.clone()),
        again: match card.ride {
            Some(id) => match reader.find::<Ride>(id)? {
                Some(ride) => super::again(core, reader, &ride.data)?,
                None => None,
            },
            None => None,
        },
    })
}

fn title(core: &Core, seen: &Seen, cards: &[CalendarCard]) -> Option<String> {
    match cards {
        [] => None,
        [card] => {
            let ride = card
                .ride
                .and_then(|id| seen.rides.iter().find(|ride| ride.id == id));
            Some(match (card.status, ride) {
                (CardStatus::Unplanned, Some(ride)) => ride_title(core, &ride.data),
                _ => card.title.clone(),
            })
        }
        cards => Some(
            if cards
                .iter()
                .all(|card| card.status == CardStatus::Unplanned)
            {
                count(cards.len(), "ride", "rides")
            } else {
                count(cards.len(), "session", "sessions")
            },
        ),
    }
}

/// What the calendar says of what was not ridden when it should: of one session its word,
/// of several how many of each.
fn status(cards: &[CalendarCard]) -> Option<String> {
    let said: Vec<String> = [CardStatus::Skipped, CardStatus::Missed]
        .into_iter()
        .filter_map(|status| {
            let many = cards.iter().filter(|card| card.status == status).count();
            match many {
                0 => None,
                _ if many == cards.len() => Some(status.label().to_owned()),
                _ => Some(format!("{many} {}", status.label().to_lowercase())),
            }
        })
        .collect();
    (!said.is_empty()).then(|| said.join(" · "))
}

/// The length and load of what is on a day, added up; an estimate as long as some of it is
/// not ridden. What was skipped is not added to the rest, and of what was skipped or missed
/// alone the length is said, without a load.
fn facts(cards: &[CalendarCard]) -> Option<String> {
    let is_left = |card: &&CalendarCard| card.status != CardStatus::Skipped;
    let mut counted: Vec<&CalendarCard> = cards.iter().filter(is_left).collect();
    if counted.is_empty() {
        counted = cards.iter().collect();
    }
    let time: Duration = counted
        .iter()
        .filter_map(|card| card.numbers.duration.as_ref())
        .map(Span::time)
        .sum();
    let is_off =
        |card: &&CalendarCard| matches!(card.status, CardStatus::Skipped | CardStatus::Missed);
    let loads: Vec<f64> = match counted.iter().all(is_off) {
        true => Vec::new(),
        false => counted
            .iter()
            .filter_map(|card| card.numbers.load)
            .collect(),
    };
    let is_ridden = counted.iter().all(|card| card.ride.is_some());
    let load = (!loads.is_empty()).then(|| {
        let load = whole(loads.iter().sum());
        match is_ridden {
            true => format!("load {load}"),
            false => format!("est. {load}"),
        }
    });
    let time = (!time.is_zero()).then(|| length(time));
    let facts: Vec<String> = [time, load].into_iter().flatten().collect();
    (!facts.is_empty()).then(|| facts.join(" · "))
}

/// What the week adds up to: against what was planned with a plan, in rides without.
fn totals(totals: &WeekTotals, rides: usize, layout: HomeLayout) -> Option<String> {
    let done = (totals.done_time.s > 0.0).then(|| totals.done_time.text.clone());
    let planned = (totals.planned_time.s > 0.0).then(|| totals.planned_time.text.clone());
    let load = WeekLoad {
        done: totals.done_load,
        to_come: totals.to_come_load,
    }
    .words("load");
    let parts: Vec<Option<String>> = if layout.has_plan() {
        let time = match (done, planned) {
            (Some(done), Some(planned)) => Some(format!("{done} of {planned} planned")),
            (done, planned) => done.or_else(|| planned.map(|time| format!("{time} planned"))),
        };
        vec![time, load]
    } else {
        let rides = (rides > 0).then(|| count(rides, "ride", "rides"));
        let km = (totals.done_distance_m > 0.0).then(|| distance(totals.done_distance_m));
        vec![rides, done, km, load]
    };
    let parts: Vec<String> = parts.into_iter().flatten().collect();
    (!parts.is_empty()).then(|| parts.join(" · "))
}
