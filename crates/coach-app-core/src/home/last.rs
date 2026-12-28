//! The latest ride: its figures, a small chart of it, and the way to ride it again.
//!
//! The chart is made from the ride's recording, which takes a while to read, so the trace is
//! read once and kept in memory until the latest ride is another or its recording changed.

use std::sync::Arc;

use coach_core::model::{Id, JournalStamp, Record, Ride};
use coach_core::units::Watts;
use coach_record::Ride as Replayed;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use super::{quick, week};
use crate::app::{Core, Rider, lock};
use crate::calendar::{CardNumbers, ride_numbers};
use crate::command::Command;
use crate::error::Result;
use crate::offer::{Action, Offer};
use crate::review::sampled;
use crate::view::format::day;
use crate::view::strip::{ZoneNumber, power_zone};

/// The most points of the small chart.
const POINTS: usize = 120;

/// The latest ride.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LastRide {
    /// Which.
    pub id: Id<Ride>,
    /// Its name.
    pub title: String,
    /// Its day.
    pub date: Date,
    /// That in words: "Wed 23 Dec".
    pub date_text: String,
    /// Its figures.
    pub numbers: CardNumbers,
    /// Its load as it is shown: "Load 57".
    pub load_label: Option<String>,
    /// The small chart of it; none for a ride with neither power nor heart rate.
    pub trace: Option<RideTrace>,
    /// Looks at it.
    pub open: Offer,
    /// Chooses the same again; none if it cannot be ridden again.
    pub again: Option<Offer>,
}

/// A ride over its time, in few points.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RideTrace {
    /// Evenly spread from its start to its end.
    pub points: Vec<TracePoint>,
}

/// A stretch of a ride. The heights are shares of the chart, from 0 to 1.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TracePoint {
    /// The height of the mean power; none where none was measured.
    pub power: Option<f32>,
    /// The zone of that power; none without it or without an FTP.
    pub zone: Option<ZoneNumber>,
    /// The height of the mean heart rate; none where none was measured.
    pub heart_rate: Option<f32>,
}

/// The mean power and heart rate of each stretch of a ride.
type Means = Arc<(Vec<Option<f32>>, Vec<Option<f32>>)>;

/// The means last read, by the recording they are of. A recording that cannot be read is kept
/// too, so that it is not tried again and again.
#[derive(Default)]
pub(crate) struct Traces(Option<(String, JournalStamp, Option<Means>)>);

fn read(core: &Core, ride: &Ride) -> Option<Means> {
    let mut journal = core.store.ride_dir(ride).read_journal().ok()?;
    let replayed = Replayed::read(&mut journal).ok()?;
    let seconds: Vec<_> = replayed.seconds().collect();
    let step = seconds.len().div_ceil(POINTS).max(1);
    let power = sampled(&seconds, step, |second| second.power);
    let heart_rate = sampled(&seconds, step, |second| second.heart_rate);
    Some(Arc::new((power, heart_rate)))
}

fn means(core: &Core, ride: &Ride) -> Option<Means> {
    if let Some((directory, stamp, means)) = &lock(&core.traces).0
        && (directory, stamp) == (&ride.directory, &ride.journal)
    {
        return means.clone();
    }
    // Not while the lock is held: it takes a while.
    let means = read(core, ride);
    lock(&core.traces).0 = Some((ride.directory.clone(), ride.journal, means.clone()));
    means
}

/// Power from nothing to the hardest stretch; heart rate in the upper part of the chart, from
/// somewhat below its lowest to somewhat above its highest.
fn trace(core: &Core, ride: &Ride, rider: &Rider) -> Option<RideTrace> {
    let means = means(core, ride)?;
    let (power, heart_rate) = &*means;
    let known = |series: &[Option<f32>]| series.iter().flatten().copied().collect::<Vec<_>>();
    let beats = known(heart_rate);
    let hardest = known(power).into_iter().fold(0.0, f32::max);
    if hardest <= 0.0 && beats.is_empty() {
        return None;
    }
    let low = beats.iter().copied().fold(f32::MAX, f32::min) - 30.0;
    let high = beats.iter().copied().fold(f32::MIN, f32::max) + 5.0;
    let ftp = Watts(ride.facts.ftp_w);
    let zones = rider.zones_on(ride.facts.date);
    let points = power
        .iter()
        .zip(heart_rate)
        .map(|(watts, bpm)| TracePoint {
            power: watts.map(|watts| if hardest > 0.0 { watts / hardest } else { 0.0 }),
            zone: watts.and_then(|watts| power_zone(&zones, watts.into(), ftp)),
            heart_rate: bpm.map(|bpm| (bpm - low) / (high - low)),
        })
        .collect();
    Some(RideTrace { points })
}

/// The latest of the rides, which are the latest first. Not to be called while the store is
/// read: it reads on its own.
pub(super) fn load(core: &Core, rider: &Rider, rides: &[Record<Ride>]) -> Result<Option<LastRide>> {
    let Some(record) = rides.first() else {
        return Ok(None);
    };
    let facts = &record.data.facts;
    let numbers = ride_numbers(facts);
    let mut title = week::ride_title(core, &record.data);
    if title.is_place {
        title.text = format!("Free ride, {}", title.text);
    }
    Ok(Some(LastRide {
        id: record.id,
        title: title.text,
        date: facts.date,
        date_text: day(facts.date),
        load_label: numbers
            .load_text
            .as_ref()
            .map(|load| format!("Load {load}")),
        numbers,
        trace: trace(core, &record.data, rider),
        open: Offer::new(Action::Open, "Open", Command::OpenRide { id: record.id }),
        again: quick::again(core, &record.data)?,
    }))
}
