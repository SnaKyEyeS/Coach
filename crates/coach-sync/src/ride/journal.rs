//! A foreign ride as a journal of our own.
//!
//! The journal is the form from which every number and every curve of a ride is
//! made. Writing one for an imported ride gives it the same metrics as a recorded
//! one, by the same code, and nothing further on has to know the difference.
//!
//! Each record of the file becomes one second of the journal, with every value it
//! has:
//!
//! - Most recorders write the first record when the timer starts; it then stands
//!   for the second that begins there. If the first record comes later, as in
//!   our own files, a record stands for the second that ends there.
//! - Up to ten seconds without a record while the timer runs repeat the last one:
//!   some recorders only write when something changes. A longer hole is a pause,
//!   whether or not the file says so.
//! - A value that a record lacks is missing in the journal too; it is not held.
//! - The recorder's own count of the time ridden decides on the last second, where
//!   it is within a second or so of the records.
//!
//! Altitudes of a ride outdoors ripple. If the rises between the records add up to
//! the recorder's own climbing, they are taken as they are; if not, they are
//! smoothed as those of a route are (see [`Smoothing`]).

use coach_core::units::Instant;
use coach_record::journal::{
    Athlete, Body, Capability, DeviceRecord, Entry, FinishCause, Header, LapEndCause, LinkStatus,
    PauseCause, PositionRecord, Role, TravelRecord,
};
use jiff::Timestamp;

use super::activity::{Activity, Record};
use crate::route::{Profile, Smoothing};

/// Longest time between two records that is no pause, in seconds.
const LONGEST_HOLD_S: i64 = 10;
/// The number of the one device: the recorder.
const RECORDER: u32 = 1;

/// Records without a pause between them.
struct Run<'a> {
    records: &'a [Record],
    /// Whole seconds, one for each record or time between records.
    seconds: i64,
}

/// Altitude and gradient of the road at a distance.
enum Heights {
    None,
    /// As recorded.
    Recorded,
    Smoothed(Profile),
}

pub(super) struct Journal {
    pub(super) header: Header,
    pub(super) entries: Vec<Entry>,
}

pub(super) fn write(
    activity: &Activity,
    athlete: Athlete,
    utc_offset_s: i32,
    smoothing: Smoothing,
) -> Journal {
    let mut runs = runs(activity);
    let first = activity.records.first().map_or(0, |record| record.at);
    let started_at = activity
        .started_at
        .filter(|start| (0..=LONGEST_HOLD_S).contains(&(first - start)));
    // Whether a record stands for the second before it.
    let is_end = started_at.is_some_and(|start| first > start);
    let base = started_at.unwrap_or(first).min(first - i64::from(is_end));

    let tail_ms = settle_timer(&mut runs, activity.timer_ms);
    let mut writer = Writer {
        entries: Vec::new(),
        heights: heights(activity, smoothing),
        last: Record::default(),
    };
    let millis = |at: i64| u64::try_from((at - base) * 1000).unwrap_or(0);
    let mut end = 0;
    for (index, run) in runs.iter().enumerate() {
        let from = if index == 0 {
            // The first second of the ride, also where the records begin later.
            writer.push(0, Body::Start);
            millis(run.records.first().map_or(base, |record| record.at) - i64::from(is_end))
        } else {
            let from = millis(run.records.first().map_or(base, |r| r.at) - i64::from(is_end));
            let from = from.max(end);
            writer.push(
                end,
                Body::Pause {
                    reason: PauseCause::User,
                },
            );
            writer.push(from, Body::Resume);
            from
        };
        writer.run(run, from);
        end = from + millis(base + run.seconds);
    }
    end += tail_ms;
    let elapsed = activity.elapsed_ms.unwrap_or(0);
    if elapsed > end {
        writer.push(
            end,
            Body::Pause {
                reason: PauseCause::User,
            },
        );
        end = elapsed;
    }
    writer.push(
        end,
        Body::Finished {
            reason: FinishCause::Stopped,
        },
    );
    writer.laps(activity.laps.iter().map(|at| millis(*at)), end);

    let recorded_at = Timestamp::from_second(base).unwrap_or_default();
    let mut header = Header::new(env!("CARGO_PKG_VERSION"), recorded_at, athlete);
    header.utc_offset_s = Some(utc_offset_s);
    header.devices = vec![recorder(activity)];
    Journal {
        header,
        entries: writer.entries,
    }
}

fn recorder(activity: &Activity) -> DeviceRecord {
    let has = |pick: fn(&Record) -> bool| activity.records.iter().any(pick);
    let capabilities = [
        (Capability::Power, has(|r| r.power.is_some())),
        (Capability::Cadence, has(|r| r.cadence.is_some())),
        (Capability::HeartRate, has(|r| r.heart_rate.is_some())),
        (Capability::Speed, has(|r| r.speed.is_some())),
        (Capability::Temperature, has(|r| r.temperature.is_some())),
    ];
    DeviceRecord {
        source: RECORDER,
        id: "import".to_owned(),
        name: activity.recorder.clone(),
        capabilities: capabilities
            .into_iter()
            .filter_map(|(capability, has)| has.then_some(capability))
            .collect(),
        roles: vec![Role::PowerReference],
    }
}

fn runs(activity: &Activity) -> Vec<Run<'_>> {
    let is_pause = |before: &Record, after: &Record| {
        after.at - before.at > LONGEST_HOLD_S
            || activity.stops.iter().any(|stop| {
                stop.to
                    .is_some_and(|to| before.at <= stop.from && to <= after.at && to > stop.from)
            })
    };
    activity
        .records
        .chunk_by(|before, after| !is_pause(before, after))
        .map(|records| Run {
            records,
            seconds: records
                .last()
                .zip(records.first())
                .map_or(0, |(last, first)| last.at - first.at + 1),
        })
        .collect()
}

/// Brings the seconds of the runs in line with the time the recorder counted, if
/// they are close. Returns the milliseconds to add at the end.
///
/// A recorder that writes a record at the start and at the stop has one more than
/// there are seconds in between.
fn settle_timer(runs: &mut [Run<'_>], timer_ms: Option<u64>) -> u64 {
    let Some(timer_ms) = timer_ms.and_then(|ms| i64::try_from(ms).ok()) else {
        return 0;
    };
    let counted: i64 = runs.iter().map(|run| run.seconds).sum();
    let mut excess = counted - timer_ms / 1000;
    if (1..=runs.len() as i64).contains(&excess) {
        for run in runs.iter_mut().rev().filter(|run| run.seconds > 1) {
            if excess == 0 {
                break;
            }
            run.seconds -= 1;
            excess -= 1;
        }
    }
    let counted: i64 = runs.iter().map(|run| run.seconds).sum();
    let rest = timer_ms - counted * 1000;
    if (0..1000).contains(&rest) {
        rest.unsigned_abs()
    } else {
        0
    }
}

fn heights(activity: &Activity, smoothing: Smoothing) -> Heights {
    let mut points: Vec<(f64, f64)> = Vec::new();
    let mut climbed = 0.0;
    let mut previous = None;
    for record in &activity.records {
        let (Some(distance), Some(altitude)) = (record.distance, record.altitude) else {
            continue;
        };
        climbed += previous
            .replace(altitude)
            .map_or(0.0, |previous| (altitude - previous).max(0.0));
        if points.last().is_none_or(|last| distance > last.0) {
            points.push((distance, altitude));
        }
    }
    let Some(start) = points.first().map(|point| point.0) else {
        return Heights::None;
    };
    let agrees = |own: f64| (climbed - own).abs() <= (own * 0.02).max(2.0);
    if points.len() < 2 || activity.ascent_m.is_some_and(agrees) {
        return Heights::Recorded;
    }
    if start > 0.0 {
        points.insert(0, (0.0, points[0].1));
    }
    Heights::Smoothed(Profile::new(&points, smoothing))
}

struct Writer {
    entries: Vec<Entry>,
    heights: Heights,
    /// The record before, to see what has gone missing.
    last: Record,
}

impl Writer {
    fn push(&mut self, at: u64, body: Body) {
        self.entries.push(Entry::new(Instant(at), body));
    }

    fn run(&mut self, run: &Run<'_>, from: u64) {
        let mut records = run.records.iter().peekable();
        let Some(first) = records.peek().map(|record| record.at) else {
            return;
        };
        let mut current = None;
        for second in 0..run.seconds {
            if let Some(record) = records.next_if(|record| record.at - first <= second) {
                current = Some(record);
            }
            if let Some(record) = current {
                self.second(record, from + second.unsigned_abs() * 1000);
            }
        }
    }

    /// Writes what a record says into the middle of its second.
    fn second(&mut self, record: &Record, start: u64) {
        let last = std::mem::replace(&mut self.last, record.clone());
        let is_gone = |was: bool, is: bool| was && !is;
        if is_gone(last.power.is_some(), record.power.is_some())
            || is_gone(last.cadence.is_some(), record.cadence.is_some())
            || is_gone(last.heart_rate.is_some(), record.heart_rate.is_some())
            || is_gone(last.temperature.is_some(), record.temperature.is_some())
            || is_gone(last.balance.is_some(), record.balance.is_some())
        {
            // The recorder has held the value for as long as it wanted to. A
            // lost link is what ends the holding here.
            for state in [LinkStatus::Lost, LinkStatus::Connected] {
                self.push(
                    start,
                    Body::Link {
                        src: RECORDER,
                        state,
                        capability: None,
                    },
                );
            }
        }
        let (at, src) = (start + 500, RECORDER);
        let bodies = [
            record.power.map(|watts| Body::Power {
                src,
                w: i16::try_from(watts).unwrap_or(i16::MAX),
            }),
            record.cadence.map(|rpm| Body::Cadence { src, rpm }),
            record.heart_rate.map(|bpm| Body::HeartRate {
                src,
                bpm: bpm.into(),
            }),
            record
                .temperature
                .map(|c| Body::Temperature { src, c: c.into() }),
            record
                .balance
                .map(|(percent, leg)| Body::Balance { src, percent, leg }),
            self.place(record),
        ];
        for body in bodies.into_iter().flatten() {
            self.push(at, body);
        }
    }

    fn place(&self, record: &Record) -> Option<Body> {
        let distance_m = record.distance?;
        let speed_mps = record.speed.map(|speed| speed as f32);
        let (altitude_m, gradient) = match &self.heights {
            Heights::Smoothed(profile) => (
                Some(profile.at(distance_m)),
                profile.gradient_at(distance_m),
            ),
            Heights::Recorded => (record.altitude, record.grade.unwrap_or(0.0)),
            Heights::None => (None, 0.0),
        };
        Some(match altitude_m {
            Some(altitude_m) => Body::Position(PositionRecord {
                distance_m,
                altitude_m,
                gradient_pct: gradient as f32,
                lat: record.position.map(|position| position.latitude),
                lon: record.position.map(|position| position.longitude),
                speed_mps,
            }),
            None => Body::Travel(TravelRecord {
                distance_m,
                speed_mps: speed_mps.unwrap_or(0.0),
            }),
        })
    }

    /// Puts the ends of the laps between the other entries. The last lap ends
    /// with the ride.
    fn laps(&mut self, ends: impl Iterator<Item = u64>, end: u64) {
        let mut ends: Vec<u64> = ends.filter(|at| (1..end).contains(at)).collect();
        ends.sort_unstable();
        ends.dedup();
        let laps = ends.into_iter().enumerate().map(|(index, at)| {
            Entry::new(
                Instant(at),
                Body::Lap {
                    index,
                    step: index,
                    timer_ms: at,
                    elapsed_ms: at,
                    end: LapEndCause::Completed,
                },
            )
        });
        self.entries.extend(laps);
        // Stable: at the same moment a lap ends behind everything else, but for
        // the end of the ride, which is later than any.
        self.entries.sort_by_key(|entry| entry.at);
    }
}
