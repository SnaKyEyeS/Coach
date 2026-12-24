//! Turning the entries of a journal into the ride they describe: one value per
//! second of timer time, the laps, and the timer's stops and starts. The
//! summary and the FIT file are both made from this, so they agree.
//!
//! # Seconds
//!
//! The same rule as [`coach_core::metrics`], applied per device:
//!
//! - Seconds are whole seconds of *timer* time (pauses cut out). The second in
//!   progress at the end is not part of the ride's seconds.
//! - The value of a second is the mean of the samples received in it (for a
//!   position, the last one). Samples during a pause are ignored.
//! - A second without a sample repeats the previous value, at most
//!   [`HOLD_SECONDS`] times; then there is no value. Nothing is held across a
//!   pause or a lost link.
//! - Which device gives a quantity is chosen when the second closes: power from
//!   the reference in force; cadence and balance from the reference, else the
//!   first device that has one; the second power from the lowest-numbered other
//!   device that ever reported power.
//! - Speed and distance are those of the simulated bicycle, on the course or on
//!   the flat road. A trainer's own speed is only that of its flywheel, and
//!   depends on the gear: it is not used.
//!
//! The wall-clock time of a second is the moment it ended, so two seconds are
//! never closer than one second, pause or not.

mod channel;

use std::collections::BTreeMap;
use std::io::{self, BufRead};
use std::time::Duration;

use coach_core::metrics;
use coach_core::units::Instant;

use crate::journal::{
    Body, DeviceRecord, Entry, FinishCause, Header, JournalReader, Leg, LinkStatus, PositionRecord,
    Role, Setpoint,
};
use channel::{Channel, Latest, Mean};

/// Seconds without a sample during which the last value is repeated.
pub const HOLD_SECONDS: u32 = coach_core::metrics::DEFAULT_HOLD_SECONDS;
/// Longest jump in time between two entries that is believed; so a ride cannot
/// be carried on after a longer interruption.
pub const LONGEST_GAP: Duration = Duration::from_secs(24 * 3600);
const MAX_JUMP_MS: u64 = LONGEST_GAP.as_secs() * 1000;
/// Longest ride, in seconds of timer time.
const MAX_SECONDS: u64 = 48 * 3600;

/// Where on a course a second ended.
pub type Position = PositionRecord;

/// The ride during one second of timer time.
#[derive(Debug, Clone, PartialEq)]
pub struct Second {
    /// When it ended, on the session clock.
    pub at: Instant,
    /// Power according to the reference, never negative.
    pub power: Option<f64>,
    /// Power asked for by the workout at the end of the second, if any was.
    pub target: Option<f64>,
    /// Power according to the other meter.
    pub power2: Option<f64>,
    /// Cadence in rpm.
    pub cadence: Option<f64>,
    /// Heart rate in bpm.
    pub heart_rate: Option<f64>,
    /// Speed in m/s.
    pub speed: Option<f64>,
    /// Temperature in °C.
    pub temperature: Option<f64>,
    /// Right leg's share of the power, in percent.
    pub right_balance: Option<f64>,
    /// Position on the course.
    pub position: Option<Position>,
    /// Distance covered since the start, once anything says so.
    pub distance_m: Option<f64>,
    /// Metres climbed since the start, on a course.
    pub ascent_m: Option<f64>,
}

/// The extent of a lap.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LapSpan {
    /// Index of its workout step, if it has one.
    pub step: Option<usize>,
    /// When it started.
    pub started_at: Instant,
    /// When it ended.
    pub ended_at: Instant,
    /// Time ridden.
    pub timer: Duration,
    /// Time including pauses.
    pub elapsed: Duration,
}

/// The timer stopping or starting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimerChange {
    /// It runs from here.
    Start,
    /// It stands from here.
    Stop,
    /// The ride ends here.
    End,
}

/// The parts of a ride, in the order they happened.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Item {
    Timer(Instant, TimerChange),
    Second(Box<Second>),
    /// Beat-to-beat intervals in milliseconds.
    Rr(Vec<f32>),
    Lap(LapSpan),
}

/// A replayed ride.
#[derive(Debug, Clone, PartialEq)]
pub struct Ride {
    /// The journal's header.
    pub header: Header,
    /// Every device seen, as last described.
    pub devices: Vec<DeviceRecord>,
    /// When the ride started.
    pub started_at: Instant,
    /// When it ended.
    pub ended_at: Instant,
    /// Time ridden.
    pub timer: Duration,
    /// How it ended; `None` if the journal does not say.
    pub finished: Option<FinishCause>,
    pub(crate) items: Vec<Item>,
}

/// A recording with less than this ridden is no ride: it has no second to show. It is
/// not kept.
pub const SHORTEST_RIDE: Duration = Duration::from_secs(1);

/// There is no ride to make anything of.
#[derive(Debug, thiserror::Error)]
pub enum ReplayError {
    /// The storage failed.
    #[error("could not read the journal: {0}")]
    Io(#[from] io::Error),
    /// The ride did not start, or not a single second of it was recorded.
    #[error("the journal holds no recorded ride")]
    NothingRecorded,
}

impl Ride {
    /// The ride's seconds, in order.
    pub fn seconds(&self) -> impl Iterator<Item = &Second> {
        self.items.iter().filter_map(|item| match item {
            Item::Second(second) => Some(second.as_ref()),
            _ => None,
        })
    }

    /// The ride's laps, in order.
    pub fn laps(&self) -> impl Iterator<Item = &LapSpan> {
        self.items.iter().filter_map(|item| match item {
            Item::Lap(lap) => Some(lap),
            _ => None,
        })
    }

    /// What the ride looked like, in few stretches with their average power: its
    /// laps if it has several, as a workout does, else pieces of equal length.
    #[must_use]
    pub fn shape(&self) -> Vec<(Duration, Option<f64>)> {
        const SHORTEST_S: usize = 60;
        const MOST: usize = 24;
        let series: Vec<_> = self
            .seconds()
            .map(|second| (second.at, second.power))
            .collect();
        if self.laps().nth(1).is_none() {
            let powers: Vec<_> = series.iter().map(|(_, power)| *power).collect();
            return metrics::stretches(&powers, SHORTEST_S, MOST)
                .into_iter()
                .map(|(seconds, watts)| (Duration::from_secs(seconds as u64), watts))
                .collect();
        }
        self.laps()
            .map(|lap| {
                let powers: Vec<_> = series
                    .iter()
                    .filter(|(at, _)| (lap.started_at.0 + 1..=lap.ended_at.0).contains(&at.0))
                    .map(|(_, power)| *power)
                    .collect();
                (lap.timer, metrics::mean(&powers))
            })
            .collect()
    }

    /// Time from start to end, pauses included.
    #[must_use]
    pub fn elapsed(&self) -> Duration {
        Duration::from_millis(self.ended_at.millis_since(self.started_at))
    }

    /// The FTP the ride is judged by: the workout's if there is one.
    #[must_use]
    pub fn ftp(&self) -> i16 {
        self.header
            .workout
            .as_ref()
            .map_or(self.header.athlete.ftp_w, |workout| workout.ftp_w)
    }

    /// Replays a whole journal.
    ///
    /// # Errors
    /// [`ReplayError`].
    pub fn read<R: BufRead>(journal: &mut JournalReader<R>) -> Result<Self, ReplayError> {
        let mut replay = Replay::new(journal.header().clone());
        for entry in journal {
            replay.apply(&entry?);
        }
        replay.finish()
    }
}

#[derive(Debug, Clone, Default)]
struct Source {
    power: Channel<Mean>,
    cadence: Channel<Mean>,
    heart_rate: Channel<Mean>,
    temperature: Channel<Mean>,
    right_balance: Channel<Mean>,
    has_reported_power: bool,
}

impl Source {
    fn forget(&mut self) {
        self.power.forget();
        self.cadence.forget();
        self.heart_rate.forget();
        self.temperature.forget();
        self.right_balance.forget();
    }
}

/// What the simulated bicycle's instruments show.
#[derive(Debug, Clone, Copy)]
struct Travel {
    distance_m: f64,
    speed: Option<f64>,
}

#[derive(Debug, Clone, Copy)]
struct Closed {
    power: Option<f64>,
    cadence: Option<f64>,
    heart_rate: Option<f64>,
    temperature: Option<f64>,
    right_balance: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Ready,
    Running,
    Paused,
    Finished(FinishCause),
}

#[derive(Debug, Clone, Copy)]
struct LapStart {
    at: Instant,
    active_ms: u64,
    step: Option<usize>,
}

/// Builds a [`Ride`] entry by entry, as the session writes them.
#[derive(Debug, Clone)]
pub struct Replay {
    header: Header,
    devices: BTreeMap<u32, DeviceRecord>,
    sources: BTreeMap<u32, Source>,
    reference: Option<u32>,
    /// The power asked for now.
    target: Option<f64>,
    position: Channel<Latest<Position>>,
    /// The odometer of the simulated bicycle, on a course or not.
    travel: Channel<Latest<Travel>>,
    phase: Phase,
    /// Latest session time seen since the start.
    now: Instant,
    started_at: Instant,
    active_ms: u64,
    closed_seconds: u64,
    lap: LapStart,
    /// The latest moment a lap boundary cannot lie before: the last closed
    /// second or change of the timer.
    settled_at: Instant,
    distance_m: Option<f64>,
    ascent_m: Option<f64>,
    previous_position: Option<Position>,
    previous_distance: Option<f64>,
    items: Vec<Item>,
}

impl Replay {
    /// A replay of the journal with this header.
    #[must_use]
    pub fn new(header: Header) -> Self {
        let devices: BTreeMap<_, _> = header
            .devices
            .iter()
            .map(|device| (device.source, device.clone()))
            .collect();
        let reference = header
            .devices
            .iter()
            .find(|device| device.roles.contains(&Role::PowerReference))
            .map(|device| device.source);
        Self {
            header,
            devices,
            sources: BTreeMap::new(),
            reference,
            target: None,
            position: Channel::default(),
            travel: Channel::default(),
            phase: Phase::Ready,
            now: Instant(0),
            started_at: Instant(0),
            active_ms: 0,
            closed_seconds: 0,
            lap: LapStart {
                at: Instant(0),
                active_ms: 0,
                step: None,
            },
            settled_at: Instant(0),
            distance_m: None,
            ascent_m: None,
            previous_position: None,
            previous_distance: None,
            items: Vec::new(),
        }
    }

    /// Takes the next entry. Entries after the end of the ride, and ones too far
    /// in the future to be believed, are ignored.
    pub fn apply(&mut self, entry: &Entry) {
        if matches!(self.phase, Phase::Finished(_))
            || (self.phase != Phase::Ready && entry.at.millis_since(self.now) > MAX_JUMP_MS)
        {
            return;
        }
        if self.phase != Phase::Ready {
            self.advance(entry.at);
        }
        let running = self.phase == Phase::Running;
        match entry.body {
            Body::Start if self.phase == Phase::Ready => {
                self.phase = Phase::Running;
                self.now = entry.at;
                self.started_at = entry.at;
                self.lap.at = entry.at;
                self.settled_at = entry.at;
                self.items.push(Item::Timer(entry.at, TimerChange::Start));
            }
            Body::Pause { .. } if running => {
                self.phase = Phase::Paused;
                self.settled_at = self.now;
                self.items.push(Item::Timer(self.now, TimerChange::Stop));
            }
            Body::Resume if self.phase == Phase::Paused => {
                self.phase = Phase::Running;
                self.settled_at = self.now;
                self.sources.values_mut().for_each(Source::forget);
                self.position.forget();
                self.travel.forget();
                self.items.push(Item::Timer(self.now, TimerChange::Start));
            }
            Body::StepStarted { step } => self.lap.step = Some(step),
            Body::Lap { step, .. } if self.phase != Phase::Ready => {
                self.close_lap(Some(step), entry.at);
            }
            Body::Finished { reason } if self.phase != Phase::Ready => self.end(reason),
            Body::Device(ref device) => {
                // A later change of reference is a `reference` entry: a device
                // described again after a reconnection must not undo one.
                if self.reference.is_none() && device.roles.contains(&Role::PowerReference) {
                    self.reference = Some(device.source);
                }
                self.devices.insert(device.source, device.clone());
            }
            Body::Reference { src, .. } => self.reference = Some(src),
            Body::Target(target) => {
                self.target = match target {
                    Setpoint::Erg { watts } => Some(f64::from(watts)),
                    _ => None,
                };
            }
            Body::Link {
                src,
                state: LinkStatus::Lost,
                ..
            } => {
                if let Some(source) = self.sources.get_mut(&src) {
                    source.forget();
                }
            }
            Body::Power { src, w } => {
                let source = self.sources.entry(src).or_default();
                source.has_reported_power = true;
                if running {
                    source.power.push(f64::from(w.max(0)));
                }
            }
            Body::Cadence { src, rpm } if running => {
                self.source(src).cadence.push(f64::from(rpm));
            }
            Body::HeartRate { src, bpm } if running => {
                self.source(src).heart_rate.push(f64::from(bpm));
            }
            Body::Temperature { src, c } if running => {
                self.source(src).temperature.push(f64::from(c));
            }
            Body::Balance { src, percent, leg } if running => {
                let right = match leg {
                    Leg::Right => Some(f64::from(percent)),
                    Leg::Left => Some(100.0 - f64::from(percent)),
                    Leg::Unknown => None,
                };
                if let Some(right) = right {
                    self.source(src).right_balance.push(right);
                }
            }
            // Beats keep coming during a pause, and a series with holes in it
            // would be read as a different series: all from start to end.
            Body::Rr { ref ms, .. } if self.phase != Phase::Ready => {
                self.items.push(Item::Rr(ms.clone()));
            }
            Body::Position(position) if running => {
                self.position.push(position);
                self.travel.push(Travel {
                    distance_m: position.distance_m,
                    speed: position.speed_mps.map(f64::from),
                });
            }
            Body::Travel(travel) if running => self.travel.push(Travel {
                distance_m: travel.distance_m,
                speed: Some(f64::from(travel.speed_mps)),
            }),
            _ => {}
        }
    }

    /// The latest session time seen since the start.
    pub(crate) fn now(&self) -> Instant {
        self.now
    }

    /// Ends the ride where the journal does and returns it.
    ///
    /// # Errors
    /// [`ReplayError::NothingRecorded`].
    pub fn finish(mut self) -> Result<Ride, ReplayError> {
        if self.phase == Phase::Ready || self.closed_seconds < SHORTEST_RIDE.as_secs() {
            return Err(ReplayError::NothingRecorded);
        }
        let finished = match self.phase {
            Phase::Finished(reason) => Some(reason),
            _ => {
                self.close_end();
                None
            }
        };
        Ok(Ride {
            devices: self.devices.into_values().collect(),
            header: self.header,
            started_at: self.started_at,
            ended_at: self.now,
            timer: Duration::from_millis(self.active_ms),
            finished,
            items: self.items,
        })
    }

    fn source(&mut self, src: u32) -> &mut Source {
        self.sources.entry(src).or_default()
    }

    /// Accounts for the time up to `at`, closing the seconds completed.
    fn advance(&mut self, at: Instant) {
        if at <= self.now {
            return;
        }
        let passed = at.0 - self.now.0;
        if self.phase == Phase::Running {
            let active = self
                .active_ms
                .saturating_add(passed)
                .min(MAX_SECONDS * 1000);
            while (self.closed_seconds + 1) * 1000 <= active {
                let boundary = (self.closed_seconds + 1) * 1000;
                self.close_second(Instant(self.now.0 + (boundary - self.active_ms)));
            }
            self.active_ms = active;
        }
        self.now = at;
    }

    fn close_second(&mut self, at: Instant) {
        let closed: BTreeMap<u32, Closed> = self
            .sources
            .iter_mut()
            .map(|(&id, source)| {
                let closed = Closed {
                    power: source.power.close_second(),
                    cadence: source.cadence.close_second(),
                    heart_rate: source.heart_rate.close_second(),
                    temperature: source.temperature.close_second(),
                    right_balance: source.right_balance.close_second(),
                };
                (id, closed)
            })
            .collect();
        let reference = self.reference.or_else(|| {
            self.sources
                .iter()
                .find(|(_, source)| source.has_reported_power)
                .map(|(&id, _)| id)
        });
        let of_reference = reference.and_then(|id| closed.get(&id));
        let other = self
            .sources
            .iter()
            .find(|&(&id, source)| source.has_reported_power && Some(id) != reference)
            .and_then(|(id, _)| closed.get(id));
        let first = |preferred: Option<&Closed>, pick: fn(&Closed) -> Option<f64>| {
            preferred
                .and_then(pick)
                .or_else(|| closed.values().find_map(pick))
        };
        let position = self.position.close_second();
        let travel = self.travel.close_second();
        self.advance_odometer(travel, position);
        let second = Second {
            at,
            power: of_reference.and_then(|c| c.power),
            target: self.target,
            power2: other.and_then(|c| c.power),
            cadence: first(of_reference, |c| c.cadence),
            heart_rate: first(None, |c| c.heart_rate),
            speed: travel.and_then(|travel| travel.speed),
            temperature: first(None, |c| c.temperature),
            right_balance: first(of_reference, |c| c.right_balance),
            position,
            distance_m: self.distance_m,
            ascent_m: self.ascent_m,
        };
        self.items.push(Item::Second(Box::new(second)));
        self.closed_seconds += 1;
        self.settled_at = at;
    }

    /// Adds what was covered and climbed since the last second.
    fn advance_odometer(&mut self, travel: Option<Travel>, position: Option<Position>) {
        if let Some(travel) = travel {
            let from = self.previous_distance.replace(travel.distance_m);
            let covered = travel.distance_m - from.unwrap_or(0.0);
            self.distance_m = Some(self.distance_m.unwrap_or(0.0) + covered.max(0.0));
        }
        if let Some(position) = position {
            let from = self.previous_position.replace(position);
            let rise = from.map_or(0.0, |from| position.altitude_m - from.altitude_m);
            self.ascent_m = Some(self.ascent_m.unwrap_or(0.0) + rise.max(0.0));
        }
    }

    /// Ends the lap at `at`. A boundary found late, after samples that
    /// followed it, is still put where it was, as long as no second has been
    /// closed and the timer has not changed since.
    fn close_lap(&mut self, step: Option<usize>, at: Instant) {
        let at = at.max(self.settled_at).max(self.lap.at).min(self.now);
        let after = if self.phase == Phase::Running {
            self.now.millis_since(at)
        } else {
            0
        };
        let active_ms = self.active_ms.saturating_sub(after).max(self.lap.active_ms);
        let timer = Duration::from_millis(active_ms - self.lap.active_ms);
        if timer.is_zero() {
            return;
        }
        self.items.push(Item::Lap(LapSpan {
            step,
            started_at: self.lap.at,
            ended_at: at,
            timer,
            elapsed: Duration::from_millis(at.millis_since(self.lap.at)),
        }));
        self.lap = LapStart {
            at,
            active_ms,
            step: self.lap.step,
        };
    }

    /// Stops the timer for good and closes the lap in progress.
    fn close_end(&mut self) {
        let last_change = self.items.iter_mut().rev().find_map(|item| match item {
            Item::Timer(_, change) => Some(change),
            _ => None,
        });
        match last_change {
            // Already stopped: that stop is the end of the timer events.
            Some(change) if *change == TimerChange::Stop => *change = TimerChange::End,
            _ => {
                // The last lap follows the stop, also when the engine reported
                // it just before the end of the ride.
                let at = match self.items.last() {
                    Some(Item::Lap(lap)) if lap.ended_at == self.now => self.items.len() - 1,
                    _ => self.items.len(),
                };
                self.items
                    .insert(at, Item::Timer(self.now, TimerChange::End));
            }
        }
        self.close_lap(self.lap.step, self.now);
    }

    fn end(&mut self, reason: FinishCause) {
        self.close_end();
        self.phase = Phase::Finished(reason);
    }
}

#[cfg(test)]
mod tests;
