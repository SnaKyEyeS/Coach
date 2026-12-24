//! Load, fitness and fatigue over time, and the best powers of a period: from the
//! app's own rides.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use coach_core::metrics::{CURVE_SECONDS, Fitness};
use coach_core::model::{Id, Record, Ride};
use coach_store::{Area, Reader};
use jiff::ToSpan as _;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use crate::app::{App, Core};
use crate::error::Result;
use crate::reply::{Reply, Watch};
use crate::wire::Span;

/// Days shown until the rider asks for others.
const USUAL_DAYS: u32 = 90;

/// How many days back are shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Period(u32);

impl Default for Period {
    fn default() -> Self {
        Self(USUAL_DAYS)
    }
}

/// The rider's fitness over a period.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct FitnessState {
    /// Every day of the period, oldest first. Fitness and fatigue start from zero
    /// at the first ride there is: with few weeks of rides they are too low.
    pub days: Arc<[FitnessDay]>,
    /// The best power over each time, shortest first, of the rides of the period.
    pub power_curve: Arc<[CurvePoint]>,
    /// Rides of the period without a load, because nothing measured their power:
    /// they are missing in all of this.
    pub rides_without_load: usize,
}

/// A day.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FitnessDay {
    /// Which.
    pub date: Date,
    /// Load of its rides.
    pub load: f64,
    /// Long-term average of the load at its end.
    pub fitness: f64,
    /// Short-term average of the load at its end.
    pub fatigue: f64,
    /// Fitness less fatigue.
    pub form: f64,
}

/// A best power.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CurvePoint {
    /// Over how long.
    pub time: Span,
    /// In watts.
    pub power_w: f64,
    /// The ride it is from.
    pub ride: Id<Ride>,
    /// Its day.
    pub date: Date,
}

/// The fitness from one day to another, built up from the first ride there is.
fn days(rides: &[Record<Ride>], first: Date, last: Date) -> Vec<FitnessDay> {
    let mut loads: BTreeMap<Date, f64> = BTreeMap::new();
    for ride in rides {
        let facts = &ride.data.facts;
        *loads.entry(facts.date).or_default() += facts.load.unwrap_or(0.0);
    }
    let start = loads.keys().next().copied().unwrap_or(first).min(first);
    let mut fitness = Fitness::default();
    let mut days = Vec::new();
    let mut date = start;
    while date <= last {
        let load = loads.get(&date).copied().unwrap_or(0.0);
        fitness = fitness.after(load);
        if date >= first {
            days.push(FitnessDay {
                date,
                load,
                fitness: fitness.fitness,
                fatigue: fitness.fatigue,
                form: fitness.form(),
            });
        }
        let Ok(next) = date.tomorrow() else { break };
        date = next;
    }
    days
}

/// The highest of the rides' best powers, over each time.
fn curve<'a>(rides: impl Iterator<Item = &'a Record<Ride>> + Clone) -> Vec<CurvePoint> {
    CURVE_SECONDS
        .iter()
        .filter_map(|&seconds| {
            rides
                .clone()
                .filter_map(|ride| {
                    let facts = &ride.data.facts;
                    let best = facts.best_powers.iter().find(|b| b.seconds == seconds)?;
                    Some(CurvePoint {
                        time: Span::length(Duration::from_secs(seconds.into())),
                        power_w: best.watts,
                        ride: ride.id,
                        date: facts.date,
                    })
                })
                .reduce(|best, next| {
                    if next.power_w > best.power_w {
                        next
                    } else {
                        best
                    }
                })
        })
        .collect()
}

fn over(reader: &Reader<'_>, first: Date, last: Date) -> Result<FitnessState> {
    let rides = reader.rides_between(Date::MIN, last)?;
    let within = rides.iter().filter(|ride| ride.data.facts.date >= first);
    Ok(FitnessState {
        days: days(&rides, first, last).into(),
        rides_without_load: within
            .clone()
            .filter(|ride| ride.data.facts.load.is_none())
            .count(),
        power_curve: curve(within).into(),
    })
}

pub(crate) fn load(core: &Core, reader: &Reader<'_>) -> Result<FitnessState> {
    let Period(length) = core.looks().fitness;
    let today = core.today();
    let first = today.saturating_sub((i64::from(length) - 1).days());
    over(reader, first, today)
}

impl App {
    /// The rider's fitness over the period shown.
    #[must_use]
    pub fn fitness(&self) -> Watch<FitnessState> {
        self.core().states.fitness.watch()
    }

    /// Shows so many days up to today, from a week to ten years.
    pub fn show_fitness(&self, days: u32) -> Reply<()> {
        self.submit(move |core| {
            core.looks().fitness = Period(days.clamp(7, 3660));
            core.touch(&[Area::Rides]);
            Ok(())
        })
    }

    /// The fitness from one day to another, without showing it.
    pub fn fitness_between(&self, first: Date, last: Date) -> Reply<FitnessState> {
        self.submit(move |core| core.store.read(|reader| Ok(over(reader, first, last)))?)
    }
}
