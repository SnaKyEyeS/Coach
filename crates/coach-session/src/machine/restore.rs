//! Carrying on a ride that was interrupted by a crash or a power cut.
//!
//! The engine is deterministic: given the inputs of the journal at their times it
//! comes to the state it had. Most of them can be read off its own events; what
//! follows from the passing of time is predicted and compared with the journal,
//! so that a workout that is not the one ridden, or a journal with holes, is
//! noticed. Distance and climbing are those last recorded.
//!
//! A race is deterministic as well: it is ridden again with the powers and times that the
//! journal says it was given, to the state it had, to the last bit. Every second the distance
//! that comes out is held against the recorded one, and every event as well. If they differ,
//! because a line is missing or the simulation has been changed since, the race is lost: it is
//! not to go on as another one. After the last entry of it the rider is taken to have gone on
//! at the same power until the interruption, so that the race and the timer agree.
//!
//! What the rider had switched, the matching and the power reference, is as he left
//! it.
//!
//! The ride then stands in a pause that began with the last entry before the
//! interruption. How it goes on, the trainer included, is as after any pause.

use std::collections::VecDeque;

use coach_core::engine::{self, Engine, PauseReason, Phase};
use coach_core::metrics::RideMetrics;
use coach_core::sample::SourceId;
use coach_core::units::{Bpm, Instant, Rpm, Watts};
use coach_record::LONGEST_GAP;
use coach_record::journal::{
    self, Body, DeviceRecord, Entry, GearRecord, Header, LapEndCause, LinkStatus, PauseCause,
    ReferenceReason, ResistanceKind, Role,
};

use super::history::{History, Recent};
use super::road::{Before, Differs, Road};
use super::{Effect, RideMachine, SetupError, follow, workout_record};
use crate::config::RideConfig;
use crate::device::{DeviceInfo, LIFETIME, elapsed};
use crate::mode::{ResistanceSource, RideMode};
use crate::roles::Roles;
use crate::snapshot::HistorySample;

/// Where a ride is taken up again.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ResumeFrom {
    /// Where it was interrupted.
    #[default]
    SameSecond,
    /// At the beginning of the workout step that was interrupted. What was
    /// ridden of it stays in the ride.
    StepStart,
}

/// How a ride is carried on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Resumption {
    /// Where.
    pub from: ResumeFrom,
    /// Whether pedalling is enough to go on. Default yes, as the rider wants it; else
    /// he has to say so.
    pub pedalling_resumes: bool,
}

impl Default for Resumption {
    fn default() -> Self {
        Self {
            from: ResumeFrom::default(),
            pedalling_resumes: true,
        }
    }
}

/// A ride cannot be carried on. It can still be saved as it is.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum ResumeError {
    /// It came to its end.
    #[error("the ride is finished")]
    Finished,
    /// It never started.
    #[error("nothing was ridden")]
    NothingRidden,
    /// The workout is another, or has been changed since.
    #[error("the ride was made with another workout, or another version of it")]
    DifferentWorkout,
    /// The kind of ride or the course is another.
    #[error("the ride was of another kind, or on another course")]
    DifferentRide,
    /// It is too long ago to be the same ride.
    #[error("the ride was interrupted more than a day ago")]
    TooLongAgo,
    /// The journal does not add up.
    #[error("the ride's journal is damaged at {} s", at.0 / 1000)]
    Damaged {
        /// Session time of the first entry that does not fit.
        at: Instant,
    },
    /// The race cannot be made again.
    #[error("the race cannot be made again as it was ridden, from {} s on", at.0 / 1000)]
    RaceDiffers {
        /// Session time of the first entry that does not fit.
        at: Instant,
    },
    /// It cannot be ridden with these devices or settings.
    #[error(transparent)]
    Setup(#[from] SetupError),
}

/// The state at the end of a journal.
struct Past {
    config: RideConfig,
    engine: Engine,
    metrics: Option<RideMetrics>,
    history: History,
    before: Before,
    /// A race on its way through the journal.
    road: Option<Road>,
    altitude: Option<f64>,
    /// Session time of the latest entry.
    at: Instant,
    /// What the engine said and the journal has not confirmed yet.
    expected: VecDeque<engine::Event>,
    reference: Option<u32>,
    power: Recent,
    heart_rate: Option<(Bpm, Instant)>,
    target: journal::Setpoint,
    /// The last target that says what the rider chose.
    wish: journal::Setpoint,
    /// The power reference and the matching, if the rider switched them.
    chosen: Option<u32>,
    matching: Option<bool>,
    gear: Option<GearRecord>,
    devices: Vec<DeviceRecord>,
}

impl Past {
    /// What `machine`, which has not begun, is before the first entry.
    fn new(machine: &RideMachine, header: &Header) -> Self {
        let reference = header
            .devices
            .iter()
            .find(|device| device.roles.contains(&Role::PowerReference));
        Self {
            config: machine.config.clone(),
            engine: machine.engine.clone(),
            metrics: None,
            history: machine.history.clone(),
            before: Before::default(),
            road: machine.road.clone().filter(Road::is_race),
            altitude: None,
            at: Instant(header.origin_ms),
            expected: VecDeque::new(),
            reference: reference.map(|device| device.source),
            power: Recent::default(),
            heart_rate: None,
            target: journal::Setpoint::None,
            wish: journal::Setpoint::None,
            chosen: None,
            matching: None,
            gear: None,
            devices: header.devices.clone(),
        }
    }

    fn drive(&mut self, input: engine::Input, at: Instant) {
        for event in self.engine.handle(input, at).events {
            follow(&mut self.metrics, &self.config, self.engine.ftp(), &event);
            self.expected.push_back(event);
        }
    }

    /// `later` is what follows in the journal.
    fn take(&mut self, entry: &Entry, later: &[Entry]) -> Result<(), ResumeError> {
        self.at = self.at.max(entry.at);
        self.drive(engine::Input::Tick, entry.at);
        let at = entry.at;
        if let Some(road) = &mut self.road {
            let timer = self.engine.snapshot().timer;
            road.take_from_journal(&entry.body, timer)
                .map_err(|Differs| ResumeError::RaceDiffers { at })?;
        }
        match entry.body {
            Body::Start
            | Body::Pause { .. }
            | Body::Resume
            | Body::StepStarted { .. }
            | Body::Lap { .. }
            | Body::Intensity { .. }
            | Body::StepExtended { .. }
            | Body::Finished { .. } => self.confirm(entry, later)?,
            Body::Power { src, w } if Some(src) == self.reference => {
                self.power.push(Watts(w), at);
                if let Some(metrics) = &mut self.metrics {
                    metrics.power(Watts(w), at);
                }
            }
            Body::Cadence { src, rpm } if Some(src) == self.reference => {
                if let Some(metrics) = &mut self.metrics {
                    metrics.cadence(Rpm(rpm), at);
                }
            }
            Body::HeartRate { bpm, .. } => {
                self.heart_rate = Some((Bpm(bpm), at));
                if let Some(metrics) = &mut self.metrics {
                    metrics.heart_rate(Bpm(bpm), at);
                }
            }
            Body::Reference { src, reason } => {
                self.reference = Some(src);
                if reason == ReferenceReason::User {
                    self.chosen = Some(src);
                }
                self.power.clear();
            }
            Body::Gear(gear) => self.gear = Some(gear),
            // Written when the rider ends the ride, just before its end.
            Body::RaceResult { .. } => return Err(ResumeError::Finished),
            Body::Matching { on } => self.matching = Some(on),
            Body::Link {
                src,
                state: LinkStatus::Lost,
                ..
            } if Some(src) == self.reference => self.power.clear(),
            Body::Device(ref device) => {
                self.devices.retain(|known| known.source != device.source);
                self.devices.push(device.clone());
            }
            Body::Target(target) => {
                self.target = target;
                if target != journal::Setpoint::None {
                    self.wish = target;
                }
            }
            Body::Position(position) => {
                let from = self.altitude.replace(position.altitude_m);
                let rise = from.map_or(0.0, |from| position.altitude_m - from);
                self.before.climbed += rise.max(0.0);
                self.moved(position.distance_m, position.speed_mps);
            }
            Body::Travel(travel) => self.moved(travel.distance_m, Some(travel.speed_mps)),
            _ => {}
        }
        Ok(())
    }

    /// The simulated bicycle's record, one a second.
    fn moved(&mut self, distance: f64, speed: Option<f32>) {
        self.before.distance = distance;
        self.before.speed = speed.unwrap_or_default();
        self.second();
    }

    /// Adds to the history, as the ride did.
    fn second(&mut self) {
        let timer = self.engine.snapshot().timer;
        if !self.history.is_due(timer) {
            return;
        }
        let sample = HistorySample {
            at: std::time::Duration::from_secs(timer.as_secs()),
            power: self.power.latest(self.at),
            target: match self.engine.planned_setpoint() {
                Some(engine::Setpoint::Power(watts)) => Some(watts),
                _ => None,
            },
            heart_rate: self
                .heart_rate
                .filter(|&(_, at)| elapsed(at, self.at) <= LIFETIME)
                .map(|(bpm, _)| bpm),
        };
        self.history
            .push(sample, super::step_position(&self.engine));
    }

    fn is_expected(&self, entry: &Entry) -> bool {
        self.expected
            .front()
            .is_some_and(|event| Entry::from_event(event) == *entry)
    }

    /// Takes an event of the engine: one that has been foreseen, or else one that
    /// somebody asked for.
    fn confirm(&mut self, entry: &Entry, later: &[Entry]) -> Result<(), ResumeError> {
        if !self.is_expected(entry) && self.expected.is_empty() {
            // A step may end between two milliseconds: written down as the first.
            if matches!(
                entry.body,
                Body::Lap {
                    end: LapEndCause::Completed,
                    ..
                }
            ) {
                self.drive(engine::Input::Tick, Instant(entry.at.0 + 1));
            } else if let Some(input) = self.cause(&entry.body, later)? {
                self.drive(input, entry.at);
            }
        }
        if !self.is_expected(entry) {
            return Err(ResumeError::Damaged { at: entry.at });
        }
        self.expected.pop_front();
        Ok(())
    }

    /// What made the engine say this.
    fn cause(&self, body: &Body, later: &[Entry]) -> Result<Option<engine::Input>, ResumeError> {
        use engine::Input;
        Ok(Some(match *body {
            Body::Start => Input::Start,
            Body::Pause {
                reason: PauseCause::User,
            } => Input::Pause,
            Body::Pause {
                reason: PauseCause::Auto,
            } => Input::RiderStopped,
            Body::Resume => Input::Resume,
            Body::Intensity { percent } => Input::SetIntensity(percent),
            Body::StepExtended { ms } => Input::Extend(std::time::Duration::from_millis(ms)),
            Body::Lap { end, .. } => match end {
                // Which step was gone to comes right after it; none is the end.
                LapEndCause::Skipped => {
                    let next = later.iter().find_map(|entry| match entry.body {
                        Body::StepStarted { step } => Some(step),
                        _ => None,
                    });
                    next.map_or(Input::Skip, Input::SkipTo)
                }
                LapEndCause::Abandoned => Input::Back,
                LapEndCause::Stopped => return Err(ResumeError::Finished),
                LapEndCause::Completed => return Ok(None),
            },
            // Of a step in which nothing was ridden: there is no lap to tell.
            Body::StepStarted { step } => {
                if self.engine.snapshot().step.is_some_and(|now| step > now) {
                    Input::SkipTo(step)
                } else {
                    Input::Back
                }
            }
            Body::Finished { .. } => return Err(ResumeError::Finished),
            _ => return Ok(None),
        }))
    }
}

/// Whether the journal is of this ride.
fn check(mode: &RideMode, config: &RideConfig, header: &Header) -> Result<(), ResumeError> {
    let workout = match &mode.resistance {
        ResistanceSource::Workout(workout) => Some(workout_record(workout, config)),
        _ => None,
    };
    let given = mode.record();
    // Journals from before there were other rides do not say.
    let kind = header
        .mode
        .map_or(ResistanceKind::Workout, |mode| mode.resistance);
    let course = header.mode.and_then(|mode| mode.course_m);
    let is_same_course = match (given.course_m, course) {
        (Some(given), Some(ridden)) => (given - ridden).abs() < 1.0,
        (given, ridden) => given.is_none() && ridden.is_none(),
    };
    if given.resistance != kind || !is_same_course {
        Err(ResumeError::DifferentRide)
    } else if workout != header.workout {
        Err(ResumeError::DifferentWorkout)
    } else {
        Ok(())
    }
}

impl RideMachine {
    /// A ride rebuilt from its journal, waiting to go on. `devices` and `now` are
    /// in the journal's terms: its numbers for the devices it knows, its time.
    /// The figures of the rider stay those the ride began with. What comes back
    /// with the machine is to be done first, as after [`handle`](Self::handle).
    ///
    /// # Errors
    /// [`ResumeError`].
    pub fn carry_on(
        mode: RideMode,
        devices: Vec<DeviceInfo>,
        roles: Roles,
        config: RideConfig,
        (header, entries): (&Header, &[Entry]),
        now: Instant,
        how: Resumption,
    ) -> Result<(Self, Vec<Effect>), ResumeError> {
        check(&mode, &config, header)?;
        let config = RideConfig {
            // One he has set since is not that of this ride.
            ftp: Some(Watts(header.athlete.ftp_w)).filter(|ftp| ftp.0 > 0),
            weight_kg: header.athlete.weight_kg.or(config.weight_kg),
            ..config
        };
        let mut machine = match &header.race {
            // To the last bit the rider and the bicycle that it was begun with.
            Some(race) => Self::with_bicycle(mode, devices, roles, config, race.rider.into(), now)?,
            None => Self::new(mode, devices, roles, config, now)?,
        };
        if machine.race() != header.race {
            return Err(ResumeError::DifferentRide);
        }
        let mut past = Past::new(&machine, header);
        let has_road = machine.road.is_some();
        for (index, entry) in entries.iter().enumerate() {
            past.take(entry, &entries[index + 1..])?;
            if !has_road && past.metrics.is_some() {
                past.second();
            }
        }
        match past.engine.snapshot().phase {
            Phase::Ready => return Err(ResumeError::NothingRidden),
            // Its last step ended just before the interruption.
            Phase::Finished(_) => return Err(ResumeError::Finished),
            Phase::Running | Phase::Paused(_) => {}
        }
        if elapsed(past.at, now) > LONGEST_GAP {
            return Err(ResumeError::TooLongAgo);
        }
        machine.take_over(past, now, how);
        let effects = core::mem::take(&mut machine.effects);
        Ok((machine, effects))
    }

    fn take_over(&mut self, past: Past, now: Instant, how: Resumption) {
        let timer = past.engine.snapshot().timer;
        self.engine = past.engine;
        self.metrics = past.metrics;
        self.history = past.history;
        if let Some(mut road) = past.road {
            road.ride_again(timer);
            self.road = Some(road);
        } else if let Some(road) = &mut self.road {
            road.restore(past.before, timer);
        }
        self.resistance.restore(past.wish);
        if let Some(gear) = past.gear {
            self.resistance.restore_gear(gear);
        }
        self.matching = past.matching.unwrap_or(self.matching);
        let chosen = past.chosen.map(SourceId);
        if let Some(chosen) = chosen.filter(|&source| self.can_be_reference(source)) {
            self.chosen = chosen;
            self.reference = chosen;
        }
        self.resistance.set_matching(self.matching_mode());
        self.recorded_target = past.target;

        // First what belongs to the moment of the interruption.
        self.now = past.at;
        for event in &past.expected {
            self.effects.push(Effect::Record(Entry::from_event(event)));
        }
        if how.pedalling_resumes {
            // Also out of a pause that the rider had asked for: that he carries on
            // ends it.
            if self.engine.snapshot().phase == Phase::Paused(PauseReason::User) {
                self.drive(engine::Input::Resume);
            }
            self.drive(engine::Input::RiderStopped);
        } else {
            self.drive(engine::Input::Pause);
        }
        if how.from == ResumeFrom::StepStart && self.has_workout() {
            self.restart_step();
        }

        self.now = now.max(past.at);
        self.record(Body::Diagnostic {
            message: format!(
                "carried on after an interruption of {} s",
                elapsed(past.at, self.now).as_secs()
            ),
        });
        for device in self.device_records() {
            if !past.devices.contains(&device) {
                self.record(Body::Device(device));
            }
        }
        let SourceId(chosen) = self.chosen;
        if past.reference != Some(chosen) {
            self.record(Body::Reference {
                src: chosen,
                reason: ReferenceReason::User,
            });
        }
    }

    fn restart_step(&mut self) {
        let step = self.engine.snapshot().step;
        self.drive(engine::Input::Back);
        // Back from a step that has just begun leads to the one before.
        if self.engine.snapshot().step < step {
            self.drive(engine::Input::Skip);
        }
    }
}
