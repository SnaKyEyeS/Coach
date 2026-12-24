//! The ride as a state machine: what happened goes in with its time, what to do
//! about it comes out. No I/O, no clock, no waiting: every rule of a ride can be
//! tested by calling [`RideMachine::handle`].
//!
//! # Rules
//!
//! - **Power reference.** The chosen meter's power is the ride's power. When it
//!   is lost another meter stands in, the trainer first, until the chosen one is
//!   heard again. The controller keeps what it learned meanwhile and learns
//!   nothing.
//! - **Pause.** The timer stops when the rider asks, when the rider stops
//!   pedalling, and when the trainer has been gone for a while. The last two end
//!   by themselves; the first only when the rider asks. A rider who resumes
//!   while the trainer is gone rides on without it. The timer never goes on by
//!   itself without a sign that the cranks turn.
//! - **Resistance.** What the trainer is asked to do comes from the source chosen
//!   for the ride (see `resistance`): a workout's targets, a slope, the course, a
//!   level, or nothing. Whatever it is, the trainer is free unless the timer runs,
//!   and no heavy load meets legs at rest. Every order is passed on, also while
//!   the trainer is gone: its control remembers the last wish and sees to it when
//!   the link is back. Only after a failure the next load waits a moment; the
//!   source is made to forget it, so that it asks again. A release never waits.
//! - **Speed and place** come from the power and the gradient of the road, also in
//!   a workout: a climb slows the rider down, whatever the trainer holds.
//! - **A ride carried on** after a crash is rebuilt from its journal and waits in
//!   a pause (see `restore`).
//! - **Sleep of the computer.** It stops the timer, like legs that stop.
//! - **Journal.** Everything received, decided and commanded is recorded in the
//!   order it was handled.

mod history;
mod resistance;
mod restore;
mod road;
#[cfg(test)]
mod tests;
mod view;

use std::sync::Arc;
use std::time::Duration;

use coach_core::control::{ConfigError, Matching};
use coach_core::engine::{self, Engine, EventKind, PauseReason, Phase};
use coach_core::metrics::{MetricsConfig, RideMetrics};
use coach_core::physics::RidingParameters;
use coach_core::sample::{Capability, Reading, Sample, SourceId};
use coach_core::units::{Bpm, GradePercent, Instant, Rpm, Watts};
use coach_core::workout::{Limits, ResolvedWorkout, WorkoutError};
use coach_devices::control::Load;
use coach_devices::device::{DeviceEvent, Notice};
use coach_record::journal::{
    self, AnswerRecord, AnswerResult, Body, ControlState, DeviceRecord, Entry, LinkStatus,
    ModeRecord, ReferenceReason, Role, TrainerCommand,
};

use crate::config::RideConfig;
use crate::device::{Device, DeviceInfo, elapsed};
use crate::mode::{PositionSource, ResistanceSource, RideMode};
use crate::roles::{RoleError, Roles};
use crate::snapshot::{Step, StepPosition};
use history::{History, Recent};
use resistance::{Decision, Meter, Resistance, Situation};
use road::Road;

pub use restore::{ResumeError, ResumeFrom, Resumption};

/// After a command failed, how long until the next target is given.
const COMMAND_RETRY_MS: u64 = 2000;
/// After the rider starts or resumes by hand, how long pedalling may take to
/// begin before the timer stops for the lack of it.
const PEDALLING_GRACE_MS: u64 = 10_000;
/// How long after a step has begun a wish to skip is taken to mean the step
/// before: the key was on its way when the step ended by itself, or was pressed
/// twice.
const SKIP_GUARD_MS: u64 = 1000;

/// What the rider can ask for.
#[derive(Debug, Clone, PartialEq)]
pub enum RideCommand {
    /// Start the ride without waiting for the first pedal stroke.
    Start,
    /// Stop the timer.
    Pause,
    /// Run the timer again.
    Resume,
    /// Start, pause or resume, whichever makes sense now.
    TogglePause,
    /// Go to the next step. This and the next four do nothing in a ride without
    /// a workout.
    SkipStep,
    /// Go to the step with this index, if it is further on.
    SkipTo(usize),
    /// Restart the step, or go to the previous one if it has just begun.
    Back,
    /// Make the current step longer.
    ExtendStep(Duration),
    /// Change the intensity by this many percent points.
    AdjustIntensity(i16),
    /// Make the slope steeper by so many percent points, in a ride on a slope
    /// that is up to the rider.
    AdjustSlope(f32),
    /// Turn the brake up by so many percent points, in a ride at a fixed level.
    AdjustLevel(f32),
    /// Use this device as the power reference.
    SetReference(SourceId),
    /// Use the next power meter as the reference.
    SwitchReference,
    /// Turn the matching of trainer and reference on or off.
    ToggleMatching,
    /// Put a note in the journal.
    Mark(String),
    /// End the ride and keep it.
    Finish,
    /// End the ride and delete it.
    Discard,
}

/// Something that happened.
#[derive(Debug, Clone, PartialEq)]
pub enum Input {
    /// Time has passed. Give it several times a second.
    Tick,
    /// The rider asked for something.
    Command(RideCommand),
    /// A device said something.
    Device(DeviceEvent),
    /// How an [`Order`] went. One overtaken by a newer one needs no answer.
    TrainerAnswer(Answer),
    /// The computer slept for so long. To be given with the time of falling
    /// asleep, before any other input; later times count the sleep.
    Slept(Duration),
    /// Whether the journal can be written; if not, why.
    Journal(Result<(), String>),
}

/// What the trainer is to do.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Order {
    /// Hold this load.
    Hold(Load),
    /// Hold nothing: in pauses, at the end, and in a free-ride step of a workout
    /// too (decision 61).
    Release,
}

/// What became of an order.
#[derive(Debug, Clone, PartialEq)]
pub struct Answer {
    /// The order.
    pub order: Order,
    /// The outcome.
    pub reply: Reply,
}

/// The outcome of an [`Order`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reply {
    /// The trainer accepted it; for a release, in this way.
    Done(Option<&'static str>),
    /// The trainer is not connected. It is told when it is back.
    Kept,
    /// The trainer refused it or did not answer. Why.
    Failed(String),
}

/// How a ride ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    /// There is a ride to keep.
    Finished,
    /// It never started.
    NothingRidden,
    /// The rider does not want to keep it.
    Discarded,
}

/// Something to do, in the order given.
#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    /// Write this to the journal.
    Record(Entry),
    /// Tell the trainer.
    Trainer(Order),
    /// The ride is over: free the trainer and close everything. Always the last
    /// effect; the machine ignores every later input.
    End(End),
}

/// A ride cannot be set up.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum SetupError {
    /// The devices cannot fill the roles.
    #[error(transparent)]
    Roles(#[from] RoleError),
    /// A constant of the controller is unusable.
    #[error("power matching: {0}")]
    Controller(#[from] ConfigError),
    /// The resistance is to follow a course, and there is none.
    #[error("the resistance follows a course, but no course is ridden")]
    NoCourse,
    /// A ride without a workout, and no FTP.
    #[error("the rider's FTP is not known")]
    NoFtp,
    /// The FTP makes no sense.
    #[error(transparent)]
    Ftp(#[from] WorkoutError),
}

/// A ride in progress.
#[derive(Debug, Clone)]
pub struct RideMachine {
    config: RideConfig,
    roles: Roles,
    engine: Engine,
    /// None without a workout: the engine then only keeps the time.
    steps: Arc<[Step]>,
    workout_name: Option<Arc<str>>,
    mode: ModeRecord,
    resistance: Resistance,
    /// From the start of the ride.
    metrics: Option<RideMetrics>,
    devices: Vec<Device>,
    /// The trainer that is commanded.
    trainer: Option<SourceId>,
    /// The power reference the rider wants.
    chosen: SourceId,
    /// The one in use: another while the chosen one is lost.
    reference: SourceId,
    matching: bool,

    created_at: Instant,
    now: Instant,
    effects: Vec<Effect>,
    end: Option<End>,

    recorded_target: journal::Setpoint,
    /// What the trainer was last told to hold.
    held: Option<Load>,
    commands_held_until: Instant,
    /// Why the trainer did not do what it was told.
    refusal: Option<Arc<str>>,
    /// Commands failed in a row.
    failures: u32,
    step_began: Instant,

    still_since: Option<Instant>,
    pedalling_due: Instant,
    /// The rider resumed although the trainer is gone.
    rides_without_trainer: bool,

    recent_power: Recent,
    history: History,
    /// None if the ride goes nowhere.
    road: Option<Road>,
    journal_failure: Option<Arc<str>>,
}

impl RideMachine {
    /// A ride not yet started.
    ///
    /// # Errors
    /// [`SetupError`].
    pub fn new(
        mode: RideMode,
        devices: Vec<DeviceInfo>,
        roles: Roles,
        config: RideConfig,
        now: Instant,
    ) -> Result<Self, SetupError> {
        let assigned = roles.assign(&devices)?;
        let trainer = assigned
            .trainer
            .filter(|_| mode.resistance != ResistanceSource::None);
        if mode.resistance == ResistanceSource::Course && mode.course().is_none() {
            return Err(SetupError::NoCourse);
        }
        let range = devices
            .iter()
            .find(|device| Some(device.source) == trainer)
            .and_then(|device| device.power_range)
            .filter(|range| range.maximum.0 > 0);
        let mut power_match = config.power_match;
        if let Some(range) = range {
            power_match.min_command = power_match.min_command.max(range.minimum);
            power_match.max_command = power_match.max_command.min(range.maximum);
        }
        let riding = match config.weight_kg {
            Some(weight) => RidingParameters {
                mass: f64::from(weight) + config.equipment_kg,
                ..config.riding
            },
            None => config.riding,
        };
        let matching = config.matching;
        let resistance = Resistance::new(
            &mode.resistance,
            &config.resistance,
            &riding,
            power_match,
            matching_mode(assigned.power_reference, trainer, matching),
            now,
        )?;
        let record = mode.record();
        let road = (mode.position != PositionSource::None)
            .then(|| Road::new(mode.course().cloned(), riding));
        let (engine, steps, workout_name) = match mode.resistance {
            ResistanceSource::Workout(workout) => {
                let steps = workout.steps().iter().map(Step::from).collect();
                let name = workout.name().into();
                (Engine::new(workout, config.engine), steps, Some(name))
            }
            _ => {
                let ftp = config.ftp.ok_or(SetupError::NoFtp)?;
                check_ftp(ftp)?;
                (
                    Engine::open_ended(ftp, config.engine),
                    Arc::from([]),
                    None,
                )
            }
        };
        Ok(Self {
            resistance,
            steps,
            workout_name,
            mode: record,
            engine,
            metrics: None,
            devices: devices.into_iter().map(Device::new).collect(),
            trainer,
            chosen: assigned.power_reference,
            reference: assigned.power_reference,
            matching,
            created_at: now,
            now,
            effects: Vec::new(),
            end: None,
            recorded_target: journal::Setpoint::None,
            held: None,
            commands_held_until: now,
            refusal: None,
            failures: 0,
            step_began: now,
            still_since: None,
            pedalling_due: now,
            rides_without_trainer: false,
            recent_power: Recent::default(),
            history: History::new(config.history),
            road,
            journal_failure: None,
            config,
            roles,
        })
    }

    /// The devices with their roles, for the head of the journal.
    #[must_use]
    pub fn device_records(&self) -> Vec<DeviceRecord> {
        self.devices
            .iter()
            .map(|device| {
                let source = device.info.source;
                let roles = [
                    (source == self.chosen, Role::PowerReference),
                    (Some(source) == self.trainer, Role::ControlledTrainer),
                ];
                DeviceRecord {
                    source: source.0,
                    id: device.info.id.clone(),
                    name: Some(device.info.name.clone()),
                    capabilities: device
                        .info
                        .capabilities
                        .iter()
                        .map(|&capability| capability.into())
                        .collect(),
                    roles: roles
                        .into_iter()
                        .filter_map(|(has, role)| has.then_some(role))
                        .collect(),
                }
            })
            .collect()
    }

    /// The trainer being controlled, if there is one.
    #[must_use]
    pub fn trainer(&self) -> Option<SourceId> {
        self.trainer
    }

    /// The workout being ridden, if there is one.
    #[must_use]
    pub fn workout(&self) -> Option<&ResolvedWorkout> {
        self.engine.workout()
    }

    /// The rider's FTP in this ride.
    #[must_use]
    pub fn ftp(&self) -> Watts {
        self.engine.ftp()
    }

    /// The rider's body mass, if known.
    #[must_use]
    pub fn weight_kg(&self) -> Option<f32> {
        self.config.weight_kg
    }

    /// The kind of ride, for the head of the journal.
    #[must_use]
    pub fn mode(&self) -> ModeRecord {
        self.mode
    }

    fn has_workout(&self) -> bool {
        !self.steps.is_empty()
    }

    /// How the ride ended, once it has.
    #[must_use]
    pub fn end(&self) -> Option<End> {
        self.end
    }

    /// Takes what happened at `now` and says what to do. A time earlier than the
    /// last counts as the last.
    pub fn handle(&mut self, input: Input, now: Instant) -> Vec<Effect> {
        if let Input::Journal(result) = input {
            // Also worth showing after the end.
            self.journal_failure = result.err().map(Into::into);
            return Vec::new();
        }
        if self.end.is_some() {
            return Vec::new();
        }
        self.now = self.now.max(now);
        match input {
            Input::Tick => self.tick(),
            Input::Command(command) => self.command(command),
            Input::Device(event) => self.device_event(&event),
            Input::TrainerAnswer(answer) => self.trainer_answer(answer),
            Input::Slept(gap) => self.slept(gap),
            Input::Journal(_) => {}
        }
        core::mem::take(&mut self.effects)
    }

    // ---- Time ---------------------------------------------------------------

    fn tick(&mut self) {
        self.drive(engine::Input::Tick);
        if self.end.is_some() {
            return;
        }
        self.update_reference();
        self.watch_rider();
        self.control(false);
        self.progress();
    }

    /// Feeds the engine and records what it says.
    fn drive(&mut self, input: engine::Input) {
        let update = self.engine.handle(input, self.now);
        let mut is_over = false;
        for event in &update.events {
            self.effects.push(Effect::Record(Entry::from_event(event)));
            follow(&mut self.metrics, &self.config, self.engine.ftp(), event);
            match event.kind {
                EventKind::StepStarted(_) => self.step_began = event.at,
                EventKind::Finished(_) => is_over = true,
                _ => {}
            }
        }
        self.record_target();
        if is_over {
            self.control(true);
            self.finish(End::Finished);
        }
    }

    fn record_target(&mut self) {
        let target = self.resistance.setpoint(self.engine.snapshot().setpoint);
        if target != self.recorded_target {
            self.recorded_target = target;
            self.record(Body::Target(target));
        }
    }

    /// What advances with the timer.
    fn progress(&mut self) {
        let Some(metrics) = &mut self.metrics else {
            return;
        };
        metrics.advance(self.now);
        let timer = self.engine.snapshot().timer;
        let power = self.recent_power.latest(self.now).unwrap_or_default();
        if let Some(road) = &mut self.road {
            road.advance(power, self.resistance.slope(), timer);
        }
        if !self.history.is_due(timer) {
            return;
        }
        let sample = self.history_sample(timer);
        self.history.push(sample);
        let Some(road) = &self.road else { return };
        let is_over = road.is_over();
        self.record(road.record());
        if is_over && self.config.finish_at_course_end {
            self.drive(engine::Input::Stop);
        }
    }

    /// Gradient of the course here; level without one.
    fn gradient(&self) -> GradePercent {
        let gradient = self.road.as_ref().and_then(Road::gradient);
        gradient.unwrap_or_default()
    }

    fn finish(&mut self, end: End) {
        self.end = Some(end);
        self.effects.push(Effect::End(end));
    }

    // ---- The rider's commands -----------------------------------------------

    fn command(&mut self, command: RideCommand) {
        let phase = self.engine.snapshot().phase;
        match command {
            RideCommand::Start => self.start(),
            RideCommand::Pause => self.drive(engine::Input::Pause),
            RideCommand::Resume => self.resume(),
            RideCommand::TogglePause => match phase {
                Phase::Ready => self.start(),
                Phase::Running => self.drive(engine::Input::Pause),
                Phase::Paused(_) => self.resume(),
                Phase::Finished(_) => {}
            },
            RideCommand::SkipStep
            | RideCommand::SkipTo(_)
            | RideCommand::Back
            | RideCommand::ExtendStep(_)
            | RideCommand::AdjustIntensity(_)
                if !self.has_workout() => {}
            RideCommand::SkipStep => {
                if self.now.millis_since(self.step_began) >= SKIP_GUARD_MS {
                    self.drive(engine::Input::Skip);
                }
            }
            RideCommand::SkipTo(step) => self.drive(engine::Input::SkipTo(step)),
            RideCommand::Back => self.drive(engine::Input::Back),
            RideCommand::ExtendStep(by) => self.drive(engine::Input::Extend(by)),
            RideCommand::AdjustIntensity(delta) => {
                let intensity = self
                    .engine
                    .snapshot()
                    .intensity
                    .saturating_add_signed(delta);
                self.drive(engine::Input::SetIntensity(intensity));
            }
            RideCommand::AdjustSlope(by) => {
                self.resistance.adjust_slope(by);
                self.record_target();
            }
            RideCommand::AdjustLevel(by) => {
                self.resistance.adjust_level(by);
                self.record_target();
            }
            RideCommand::SetReference(source) => self.set_reference(source),
            RideCommand::SwitchReference => self.switch_reference(),
            RideCommand::ToggleMatching if !self.resistance.follows_workout() => {}
            RideCommand::ToggleMatching => {
                self.matching = !self.matching;
                self.resistance.set_matching(self.matching_mode());
                let state = if self.matching { "on" } else { "off" };
                self.record(Body::Diagnostic {
                    message: format!("power matching turned {state}"),
                });
            }
            RideCommand::Mark(text) => self.record(Body::Marker { text }),
            RideCommand::Finish if phase == Phase::Ready => self.finish(End::NothingRidden),
            RideCommand::Finish => self.drive(engine::Input::Stop),
            RideCommand::Discard => self.finish(End::Discarded),
        }
        if self.end.is_none() {
            // The rider expects to feel it at once.
            self.control(true);
        }
    }

    fn start(&mut self) {
        self.expect_pedalling();
        self.rides_without_trainer = self.is_trainer_lost();
        self.drive(engine::Input::Start);
    }

    fn resume(&mut self) {
        if matches!(self.engine.snapshot().phase, Phase::Paused(_)) {
            self.expect_pedalling();
            self.rides_without_trainer = self.is_trainer_lost();
            self.drive(engine::Input::Resume);
        }
    }

    fn expect_pedalling(&mut self) {
        self.pedalling_due = Instant(self.now.0 + PEDALLING_GRACE_MS);
    }

    fn slept(&mut self, gap: Duration) {
        self.drive(engine::Input::RiderStopped);
        self.control(true);
        self.record(Body::Suspended {
            ms: u64::try_from(gap.as_millis()).unwrap_or(u64::MAX),
        });
    }

    // ---- Automatic start, pause and resume ----------------------------------

    /// Starts, pauses or resumes for reasons other than a command.
    fn watch_rider(&mut self) {
        let pedalling = self.is_pedalling();
        if pedalling == Some(false) {
            self.still_since.get_or_insert(self.now);
        } else {
            self.still_since = None;
        }
        let trainer_lost = self.is_trainer_lost();
        match self.engine.snapshot().phase {
            Phase::Ready => {
                if self.config.auto_start && pedalling == Some(true) && !trainer_lost {
                    self.drive(engine::Input::Start);
                }
            }
            Phase::Running => {
                if self.is_trainer_missed() || self.has_stopped_pedalling() {
                    self.drive(engine::Input::RiderStopped);
                }
            }
            Phase::Paused(PauseReason::Auto) if !trainer_lost => {
                // Only on a sign that the cranks turn: a trainer that is back is
                // none, and its load would meet legs at rest.
                if pedalling == Some(true) {
                    self.drive(engine::Input::RiderResumed);
                }
            }
            Phase::Paused(_) | Phase::Finished(_) => {}
        }
    }

    /// Whether the cranks turn; `None` if no sensor says anything.
    fn is_pedalling(&self) -> Option<bool> {
        let power = self.recent_power.latest(self.now);
        let makes_power =
            power.is_some_and(|watts| watts >= self.config.power_match.pedalling_power);
        let cadence = self
            .cadence_source()
            .and_then(|device| Some((device.cadence.at(self.now)?, device.counts_cadence)));
        match cadence {
            Some((cadence, _)) if cadence.0 > 0.0 => Some(true),
            Some((_, true)) => Some(false),
            Some((_, false)) => Some(makes_power),
            None => power.map(|_| makes_power),
        }
    }

    fn has_stopped_pedalling(&self) -> bool {
        self.now >= self.pedalling_due
            && self
                .config
                .auto_pause
                .zip(self.still_since)
                .is_some_and(|(delay, since)| elapsed(since, self.now) >= delay)
    }

    fn is_trainer_lost(&self) -> bool {
        self.trainer_device().is_some_and(Device::is_lost)
    }

    /// The trainer has been gone for too long to go on without it.
    fn is_trainer_missed(&self) -> bool {
        !self.rides_without_trainer
            && self
                .trainer_device()
                .and_then(|trainer| trainer.lost_for(self.now))
                .is_some_and(|gone| gone >= self.config.trainer_grace)
    }

    // ---- Devices ------------------------------------------------------------

    fn device(&self, source: SourceId) -> Option<&Device> {
        self.devices.iter().find(|d| d.info.source == source)
    }

    fn device_mut(&mut self, source: SourceId) -> Option<&mut Device> {
        self.devices.iter_mut().find(|d| d.info.source == source)
    }

    fn trainer_device(&self) -> Option<&Device> {
        self.device(self.trainer?)
    }

    /// A device's name, for messages.
    fn name_of(&self, source: SourceId) -> Arc<str> {
        self.device(source)
            .map_or_else(|| "?".into(), |device| Arc::clone(&device.name))
    }

    fn device_event(&mut self, event: &DeviceEvent) {
        let source = event.source();
        if self.device(source).is_none() {
            return;
        }
        match event {
            DeviceEvent::Raw { .. } => {}
            DeviceEvent::Sample(sample) => self.sample(sample),
            DeviceEvent::Notice { notice, .. } => self.notice(source, notice),
            DeviceEvent::Battery { percent, .. } => {
                if let Some(device) = self.device_mut(source) {
                    device.battery = Some(*percent);
                }
            }
        }
    }

    fn sample(&mut self, sample: &Sample) {
        if let Some(entry) = Entry::from_sample(sample) {
            self.effects.push(Effect::Record(entry));
        }
        let (source, at) = (sample.source, sample.at);
        if let Some(device) = self.device_mut(source) {
            device.take(sample);
        }
        // The trainer's own readings and those of a separate reference go to the
        // controller. A meter that only stands in for the reference does not:
        // what was learned is about the other one.
        let meter = if Some(source) == self.trainer {
            Some(Meter::Trainer)
        } else {
            (source == self.chosen).then_some(Meter::Reference)
        };
        match sample.reading {
            Reading::Power(watts) => {
                if let Some(meter) = meter {
                    self.resistance.power(meter, watts, at);
                }
                // May be the sign of life that makes it the reference again.
                self.update_reference();
                if source == self.reference {
                    self.recent_power.push(watts, at);
                    if let Some(metrics) = &mut self.metrics {
                        metrics.power(watts, at);
                    }
                }
            }
            Reading::Cadence(rpm) => {
                if let Some(meter) = meter {
                    self.resistance.cadence(meter, rpm, at);
                }
                let is_used = self
                    .cadence_source()
                    .is_some_and(|device| device.info.source == source);
                if let Some(metrics) = self.metrics.as_mut().filter(|_| is_used) {
                    metrics.cadence(rpm, at);
                }
            }
            Reading::HeartRate(bpm) => {
                let is_used = self
                    .heart_rate_source()
                    .is_some_and(|device| device.info.source == source);
                if let Some(metrics) = self.metrics.as_mut().filter(|_| is_used) {
                    metrics.heart_rate(bpm, at);
                }
            }
            Reading::Balance(_)
            | Reading::RrIntervals(_)
            | Reading::Speed(_)
            | Reading::Temperature(_) => {}
        }
    }

    fn notice(&mut self, source: SourceId, notice: &Notice) {
        let is_trainer = Some(source) == self.trainer;
        let now = self.now;
        let link = |state, capability: Option<Capability>| Body::Link {
            src: source.0,
            state,
            capability: capability.map(Into::into),
        };
        let control = |state, detail: Option<&str>| Body::Control {
            src: source.0,
            state,
            detail: detail.map(str::to_owned),
        };
        let Some(device) = self.device_mut(source) else {
            return;
        };
        let body = match notice {
            Notice::Connected | Notice::Reconnected => {
                device.connected();
                if is_trainer {
                    self.trainer_is_back();
                }
                link(LinkStatus::Connected, None)
            }
            Notice::Lost => {
                device.lost(now);
                if is_trainer {
                    self.refusal = None;
                }
                link(LinkStatus::Lost, None)
            }
            Notice::Stale(capability) => {
                device.stale(*capability);
                link(LinkStatus::Stale, Some(*capability))
            }
            Notice::Resumed(capability) => {
                device.resumed(*capability);
                link(LinkStatus::Resumed, Some(*capability))
            }
            Notice::ControlLost => control(ControlState::Lost, None),
            Notice::ControlRestored => control(ControlState::Restored, None),
            Notice::Released(step) => control(ControlState::Released, Some(step.name())),
            Notice::ControlNotRestored(reason) => control(ControlState::NotRestored, Some(reason)),
            Notice::Silent
            | Notice::ReconnectFailed { .. }
            | Notice::Unavailable { .. }
            | Notice::Malformed { .. } => Body::Diagnostic {
                message: format!("{}: {notice:?}", device.name),
            },
        };
        self.record(body);
        if is_trainer {
            match notice {
                Notice::ControlRestored | Notice::Released(_) => self.refusal = None,
                Notice::ControlNotRestored(reason) => {
                    // Tried again by its control, and commanded again as well.
                    self.resistance.forget_command();
                    self.refusal = Some(reason.as_str().into());
                }
                _ => {}
            }
        }
        self.update_reference();
    }

    /// Its control tells it what is wanted now.
    fn trainer_is_back(&mut self) {
        self.commands_held_until = self.now;
        self.refusal = None;
        self.rides_without_trainer = false;
    }

    // ---- Roles --------------------------------------------------------------

    fn matching_mode(&self) -> Matching {
        matching_mode(self.chosen, self.trainer, self.matching)
    }

    fn has_power(&self, source: SourceId) -> bool {
        self.device(source).is_some_and(|device| {
            device.has_power(self.now, self.created_at, self.config.stale_after)
        })
    }

    /// Every power meter, the preferred stand-in first.
    fn power_meters(&self) -> impl Iterator<Item = SourceId> {
        let others = self
            .devices
            .iter()
            .filter(|device| device.info.can(Capability::Power))
            .map(|device| device.info.source);
        let trainer = self
            .trainer_device()
            .filter(|trainer| trainer.info.can(Capability::Power))
            .map(|trainer| trainer.info.source);
        trainer
            .into_iter()
            .chain(others.filter(move |&source| Some(source) != trainer))
    }

    /// Falls back to another meter when the reference is lost, and returns to
    /// it when it is back.
    fn update_reference(&mut self) {
        let wanted = [self.chosen, self.reference]
            .into_iter()
            .chain(self.power_meters())
            .find(|&source| self.has_power(source))
            // Nothing measures power now: no use in changing.
            .unwrap_or(self.reference);
        if wanted != self.reference {
            let reason = if wanted == self.chosen {
                ReferenceReason::Restored
            } else {
                ReferenceReason::Fallback
            };
            self.use_reference(wanted, reason);
        }
    }

    fn use_reference(&mut self, source: SourceId, reason: ReferenceReason) {
        self.reference = source;
        // An average over two meters would be neither's.
        self.recent_power.clear();
        self.record(Body::Reference {
            src: source.0,
            reason,
        });
    }

    fn set_reference(&mut self, source: SourceId) {
        let can = self
            .device(source)
            .is_some_and(|device| device.info.can(Capability::Power));
        if can && source != self.chosen {
            self.chosen = source;
            self.resistance.set_matching(self.matching_mode());
            self.use_reference(source, ReferenceReason::User);
            self.update_reference();
        }
    }

    fn switch_reference(&mut self) {
        let meters: Vec<SourceId> = self.power_meters().collect();
        let next = meters
            .iter()
            .position(|&source| source == self.chosen)
            .and_then(|index| meters.get((index + 1) % meters.len()));
        if let Some(&next) = next {
            self.set_reference(next);
        }
    }

    /// The device whose cadence counts now.
    fn cadence_source(&self) -> Option<&Device> {
        let has_cadence = |device: &&Device| device.cadence.at(self.now).is_some();
        if let Some(pinned) = self.roles.cadence {
            return self.device(pinned).filter(has_cadence);
        }
        [Some(self.reference), Some(self.chosen), self.trainer]
            .into_iter()
            .flatten()
            .filter_map(|source| self.device(source))
            .chain(&self.devices)
            .find(has_cadence)
    }

    /// The devices that may give the heart rate, the preferred first. The
    /// trainer is last: it only relays what a strap says.
    fn heart_rate_devices(&self) -> impl Iterator<Item = &Device> {
        let pinned = self.roles.heart_rate;
        let (relays, straps): (Vec<&Device>, Vec<&Device>) = self
            .devices
            .iter()
            .filter(|device| device.info.can(Capability::HeartRate))
            .filter(|device| pinned.is_none_or(|source| device.info.source == source))
            .partition(|device| Some(device.info.source) == self.trainer);
        straps.into_iter().chain(relays)
    }

    fn heart_rate_source(&self) -> Option<&Device> {
        self.heart_rate_devices()
            .find(|device| device.heart_rate.at(self.now).is_some())
    }

    fn cadence(&self) -> Option<Rpm> {
        self.cadence_source()?.cadence.at(self.now)
    }

    fn heart_rate(&self) -> Option<Bpm> {
        self.heart_rate_source()?.heart_rate.at(self.now)
    }

    // ---- Resistance ---------------------------------------------------------

    /// Lets the source of the resistance decide, at its own pace or at once when
    /// `force` says so.
    fn control(&mut self, force: bool) {
        if self.trainer.is_none() || self.engine.snapshot().phase == Phase::Ready {
            return;
        }
        let situation = Situation {
            is_pedalling: self.is_pedalling(),
            is_trainer_lost: self.is_trainer_lost(),
            gradient: self.gradient(),
            now: self.now,
        };
        let order = match self.resistance.decide(&self.engine, &situation, force) {
            Decision::NotDue => return,
            Decision::Unchanged => None,
            Decision::Tell(order) => Some(order),
        };
        let sent = order.filter(|&order| {
            // Taking the load off never waits.
            order == Order::Release || self.now >= self.commands_held_until
        });
        if let Some(order) = sent {
            self.held = match order {
                Order::Hold(load) => Some(load),
                Order::Release => None,
            };
            self.record(Body::Command(order.into()));
            self.effects.push(Effect::Trainer(order));
        } else if order.is_some() {
            // Not told: it has to be asked for again.
            self.resistance.forget_command();
        }
        if let Some(record) = self.resistance.report(sent.is_some()) {
            self.record(Body::Controller(record));
        }
    }

    fn trainer_answer(&mut self, answer: Answer) {
        let (result, how, error) = match answer.reply {
            Reply::Done(how) => {
                self.failures = 0;
                self.refusal = None;
                (AnswerResult::Done, how, None)
            }
            Reply::Kept => (AnswerResult::Kept, None, None),
            Reply::Failed(reason) => {
                self.failures += 1;
                self.resistance.forget_command();
                self.commands_held_until = Instant(self.now.0 + COMMAND_RETRY_MS);
                // A lost link explains itself.
                if !self.is_trainer_lost() {
                    self.refusal = Some(reason.as_str().into());
                }
                (AnswerResult::Failed, None, Some(reason))
            }
        };
        self.record(Body::Answer(AnswerRecord {
            command: answer.order.into(),
            result,
            how: how.map(str::to_owned),
            count: error.is_some().then_some(self.failures),
            error,
        }));
    }

    // ---- Journal ------------------------------------------------------------

    fn record(&mut self, body: Body) {
        self.effects
            .push(Effect::Record(Entry::new(self.now, body)));
    }

    // ---- For the view -------------------------------------------------------

    fn step_position(&self) -> Option<StepPosition> {
        let snapshot = self.engine.snapshot();
        snapshot.step.map(|index| StepPosition {
            index,
            elapsed: snapshot.time_in_step,
            remaining: snapshot.time_left_in_step,
        })
    }
}

impl From<Order> for TrainerCommand {
    fn from(order: Order) -> Self {
        match order {
            Order::Hold(Load::Power(watts)) => Self::TargetPower { watts: watts.0 },
            Order::Hold(Load::Road(road)) => Self::Gradient {
                percent: road.grade.0,
            },
            Order::Hold(Load::Level(level)) => Self::Level {
                percent: level.as_percent(),
            },
            Order::Release => Self::ErgOff,
        }
    }
}

/// A workout is checked when it is made for an FTP; a ride without one is here.
fn check_ftp(ftp: Watts) -> Result<(), WorkoutError> {
    let Limits {
        min_ftp: min,
        max_ftp: max,
        ..
    } = Limits::default();
    if (min..=max).contains(&ftp) {
        Ok(())
    } else {
        Err(WorkoutError::ImplausibleFtp { ftp, min, max })
    }
}

/// Has the metrics follow what the engine says.
fn follow(
    metrics: &mut Option<RideMetrics>,
    config: &RideConfig,
    ftp: Watts,
    event: &engine::Event,
) {
    match (event.kind, metrics) {
        (EventKind::Started, metrics) => {
            let config = MetricsConfig {
                zones: config.zones,
                ..MetricsConfig::new(ftp)
            };
            *metrics = Some(RideMetrics::new(config, event.at));
        }
        (EventKind::LapCompleted(_), Some(metrics)) => {
            metrics.lap(event.at);
        }
        (EventKind::Paused(_), Some(metrics)) => metrics.pause(event.at),
        (EventKind::Resumed, Some(metrics)) => metrics.resume(event.at),
        _ => {}
    }
}

fn matching_mode(reference: SourceId, trainer: Option<SourceId>, is_on: bool) -> Matching {
    if Some(reference) == trainer {
        Matching::TrainerIsReference
    } else if is_on {
        Matching::On
    } else {
        Matching::Off
    }
}
