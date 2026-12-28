//! The week of today as a strip of seven days.

use std::time::Duration;

use coach_core::model::{Ride, RideOrigin};
use coach_store::Reader;
use serde::{Deserialize, Serialize};

use super::{HomeLayout, Seen, this_week};
use crate::app::Core;
use crate::calendar::{CalendarCard, CardStatus, Day, WeekTotals, weeks};
use crate::error::Result;
use crate::view::format::{count, distance, length, whole};
use crate::wire::Span;
use crate::worlds;

/// The week of today.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WeekStrip {
    /// What it adds up to: "2 h 20 of 6 h 00 planned · load 123"; none without anything.
    pub totals_text: Option<String>,
    /// Its days, from Monday.
    pub days: Vec<StripDay>,
}

/// A day of the strip.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StripDay {
    /// What stands over it: "Mon 21", today's "Fri 25 · Today" where a plan leads.
    pub label: String,
    /// Whether it is today.
    pub is_today: bool,
    /// The name of what is on it; none for an empty day.
    pub title_text: Option<String>,
    /// Its length and load: "1 h 05 · load 66", "1 h 10 · est. 72".
    pub facts_text: Option<String>,
    /// The day as the calendar has it: what a click on it opens.
    pub calendar_day: Day,
}

/// What a ride is called here.
pub(super) struct Title {
    pub(super) text: String,
    /// It is the name of the world it was ridden in, for a ride with no other.
    pub(super) is_place: bool,
}

/// The rider's name for a ride, or the workout's, or what came of a race, or else the world
/// it was ridden in.
pub(super) fn ride_title(core: &Core, ride: &Ride) -> Title {
    let named = |text: &str| Title {
        text: text.to_owned(),
        is_place: false,
    };
    if ride.annotations.title.is_none() && ride.facts.workout.is_none() {
        if let Some(race) = &ride.facts.race {
            return named(&crate::ride::race_text(race));
        }
        let world = ride.annotations.world.as_deref();
        if let Some(card) = world.and_then(|world| worlds::card_of(core, world))
            && ride.origin == RideOrigin::App
        {
            return Title {
                text: card.name,
                is_place: true,
            };
        }
    }
    named(ride.title())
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
        .map(|mut day| {
            let title_text = title(core, seen, &day.cards);
            let facts_text = facts(&day.cards);
            let is_today = day.date == seen.rider.today;
            let mut label = day.date.strftime("%a %-d").to_string();
            // Without a plan an empty day is no rest day; today's says which it is.
            if layout != HomeLayout::Today {
                let is_empty = day.cards.is_empty();
                day.empty_text = (is_today && is_empty).then(|| "Today".to_owned());
            } else if is_today {
                label.push_str(" · Today");
            }
            StripDay {
                label,
                is_today,
                title_text,
                facts_text,
                calendar_day: day,
            }
        })
        .collect::<Vec<_>>();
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

fn title(core: &Core, seen: &Seen, cards: &[CalendarCard]) -> Option<String> {
    match cards {
        [] => None,
        [card] => {
            let ride = card
                .ride
                .and_then(|id| seen.rides.iter().find(|ride| ride.id == id));
            Some(match (card.status, ride) {
                (CardStatus::Unplanned, Some(ride)) => ride_title(core, &ride.data).text,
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

/// The length and load of what is on a day, added up; an estimate as long as some of it is
/// not ridden.
fn facts(cards: &[CalendarCard]) -> Option<String> {
    if cards.is_empty() {
        return None;
    }
    let time: Duration = cards
        .iter()
        .filter_map(|card| card.numbers.duration.as_ref())
        .map(Span::time)
        .sum();
    let loads: Vec<f64> = cards.iter().filter_map(|card| card.numbers.load).collect();
    let is_ridden = cards.iter().all(|card| card.ride.is_some());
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
    let load = (totals.done_load > 0.0).then(|| format!("load {}", whole(totals.done_load)));
    let parts: Vec<Option<String>> = if layout == HomeLayout::Today {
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
