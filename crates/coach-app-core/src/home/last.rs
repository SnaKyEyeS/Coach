//! The latest ride: its figures, a small chart of it, and the way to ride it again.
//!
//! The chart is made from the ride's recording, which takes a while to read. So it is read
//! beside the page's way, the page shown without it until it is there, and kept in memory
//! until the latest ride is another or its recording changed.

use std::sync::{Arc, Mutex};

use coach_core::model::{Id, JournalStamp, Record, Ride};
use coach_core::units::Watts;
use coach_record::Ride as Replayed;
use coach_record::store::RideDir;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use super::{quick, week};
use crate::app::{Core, Rider, lock};
use crate::calendar::{CardNumbers, ride_numbers};
use crate::command::Command;
use crate::error::Result;
use crate::offer::{Action, Offer};
use crate::review::sampled;
use crate::ride_link;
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
    /// The small chart of it; none for a ride with neither power nor heart rate, and none
    /// yet while [`Self::trace_is_coming`].
    pub trace: Option<RideTrace>,
    /// The recording is being read: the chart keeps its room.
    pub trace_is_coming: bool,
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

/// The means of one recording, by its directory and stamp. A recording that cannot be read
/// is kept too, so that it is not tried again and again.
#[derive(Default)]
pub(crate) struct Traces(Option<(String, JournalStamp, Reading)>);

#[derive(Clone)]
enum Reading {
    UnderWay,
    Done(Option<Means>),
}

fn read(directory: &RideDir) -> Option<Means> {
    let mut journal = directory.read_journal().ok()?;
    let replayed = Replayed::read(&mut journal).ok()?;
    let seconds: Vec<_> = replayed.seconds().collect();
    let step = seconds.len().div_ceil(POINTS).max(1);
    let power = sampled(&seconds, step, |second| second.power);
    let heart_rate = sampled(&seconds, step, |second| second.heart_rate);
    Some(Arc::new((power, heart_rate)))
}

/// The means of a ride, as far as they are known. The first time they are asked for, the
/// reading begins; once it is done the page is made again.
fn means(core: &Core, ride: &Ride) -> Reading {
    let mut known = lock(&core.traces);
    if let Some((directory, stamp, reading)) = &known.0
        && (directory, stamp) == (&ride.directory, &ride.journal)
    {
        return reading.clone();
    }
    let key = (ride.directory.clone(), ride.journal);
    known.0 = Some((key.0.clone(), key.1, Reading::UnderWay));
    drop(known);
    let directory = core.store.ride_dir(ride);
    let traces = Arc::downgrade(&core.traces);
    let show = core.shows(super::refresh);
    core.handle().spawn_blocking(move || {
        let means = read(&directory);
        if let Some(traces) = traces.upgrade()
            && keep(&traces, key, means)
        {
            show();
        }
    });
    Reading::UnderWay
}

/// Notes what was read, if it is still the latest ride's. Whether it was.
fn keep(traces: &Mutex<Traces>, key: (String, JournalStamp), means: Option<Means>) -> bool {
    let mut known = lock(traces);
    match &mut known.0 {
        Some((directory, stamp, reading)) if (&*directory, &*stamp) == (&key.0, &key.1) => {
            *reading = Reading::Done(means);
            true
        }
        _ => false,
    }
}

/// Power from nothing to the hardest stretch; heart rate in the upper part of the chart, from
/// somewhat below its lowest to somewhat above its highest.
fn trace(means: &Means, ride: &Ride, rider: &Rider) -> Option<RideTrace> {
    let (power, heart_rate) = &**means;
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
    let named = core
        .store
        .read(|reader| ride_link::session_name(core, reader, record))?;
    let mut title = week::ride_title(core, &record.data);
    if let Some(text) = named {
        title = week::Title {
            text,
            is_place: false,
        };
    }
    if title.is_place {
        title.text = format!("Free ride, {}", title.text);
    }
    let (trace, trace_is_coming) = match means(core, &record.data) {
        Reading::UnderWay => (None, true),
        Reading::Done(means) => (
            means.and_then(|means| trace(&means, &record.data, rider)),
            false,
        ),
    };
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
        trace,
        trace_is_coming,
        open: Offer::new(Action::Open, "Open", Command::OpenRide { id: record.id }),
        again: quick::again(core, &record.data)?,
    }))
}
