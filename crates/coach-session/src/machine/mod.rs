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
//!   itself without a sign that the cranks turn. On a route without a workout it runs
//!   on with the legs at rest for as long as the bicycle rolls; the trainer then
//!   holds no more than a level road.
//! - **Cadence** is that of the power reference. When that reads zero while another
//!   device shows that the cranks turn, the other's counts: legs that turn do not
//!   pause a ride.
//! - **Resistance.** What the trainer is asked to do comes from the source chosen
//!   for the ride (see `resistance`): a workout's targets, a slope, the course, a
//!   level, or nothing. Whatever it is, the trainer is free unless the timer runs,
//!   and no heavy load meets legs at rest. Every order is passed on, also while
//!   the trainer is gone: its control remembers the last wish and sees to it when
//!   the link is back. Only after a failure the next load waits a moment; the
//!   source is made to forget it, so that it asks again. A release never waits.
//! - **Virtual gears** are felt where a road is: in a ride without power targets, and in
//!   the free steps of a workout. The gear shows in the load only, never in the speed.
//! - **Speed and place** come from the power and the gradient of the road, also in
//!   a workout: a climb slows the rider down, whatever the trainer holds.
//! - **A race.** The others ride for as long as the timer runs, and stand still when it does.
//!   Legs at rest never stop it: he rolls on, or out, as on the road, and pauses by hand. What
//!   is no doing of his does: the trainer gone for a while, no meter left that tells his
//!   power, the computer's sleep. The others wait then, and it goes on from the very same
//!   state when he pedals again and what was gone is back. It ends when he ends the ride,
//!   before the finish or long after it.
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
use coach_core::gears::ShiftMode;
use coach_core::metrics::{MetricsConfig, RideMetrics};
use coach_core::physics::RidingParameters;
use coach_core::road_load::RoadLoad;
use coach_core::sample::{Capability, Reading, Sample, SourceId};
use coach_core::units::{Bpm, Instant, MetresPerSecond, Rpm, Watts};
use coach_core::workout::{Limits, ResolvedWorkout, WorkoutError};
use coach_devices::button::Shift;
use coach_devices::control::{
    Asked, ControlError, Load, RELEASE_ANSWERED_WITHIN, SETTING_ANSWERED_WITHIN,
};
use coach_devices::device::{DeviceEvent, Notice};
use coach_record::journal::{
    self, AnswerRecord, AnswerResult, Body, ControlState, DeviceRecord, Entry, FlywheelRecord,
    LinkStatus, ModeRecord, RaceRecord, ReferenceReason, Role, TrainerCommand, WorkoutRecord,
};

use crate::alert::Alert;
use crate::config::RideConfig;
use crate::device::{Device, DeviceInfo, elapsed};
use crate::mode::{PositionSource, ResistanceSource, RideMode};
use crate::refusal::Refusal;
use crate::roles::{RoleError, Roles};
use crate::snapshot::{RaceStage, Step, StepPosition};
use history::{History, Recent};
use resistance::{Decision, Meter, Resistance, Situation};
use road::Road;

pub use restore::{ResumeError, ResumeFrom, Resumption};

/// An answer that takes longer is later than those of any trainer usually are: a KICKR CORE 2 took
/// 1.7 s at worst. What the order brought has only just come to the legs then, and the next one
/// will be faster: that rise is a second away from now and not from when this one was given.
const USUALLY_ANSWERED_WITHIN: Duration = Duration::from_secs(2);
/// After a command failed, how long until the next target is given.
const COMMAND_RETRY_MS: u64 = 2000;
/// A road that stays as it is is told again after so long. A trainer that another app has taken
/// without a word holds nothing, and as long as it is told nothing it has nothing to refuse: the rider
/// would be without a load until the road changes. A power target is not told again: what does not
/// follow it is seen by the power.
const TOLD_AGAIN_AFTER: Duration = Duration::from_secs(10);
/// After the rider starts or resumes by hand, how long pedalling may take to
/// begin before the timer stops for the lack of it.
const PEDALLING_GRACE_MS: u64 = 10_000;
/// How long after a step has begun a wish to skip is taken to mean the step
/// before: the key was on its way when the step ended by itself, or was pressed
/// twice.
const SKIP_GUARD_MS: u64 = 1000;
/// A bicycle slower than this, about walking pace, has come to a stop.
const ROLLING: MetresPerSecond = MetresPerSecond(1.0);
/// For how long the rider is told that the trainer was taken by another program and
/// is back: long enough to be read on the bike.
const TAKEN_BACK_SHOWN: Duration = Duration::from_secs(20);
/// An app that takes the trainer back does so sooner than this. The control asks for it again every
/// five seconds at most.
const TAKEN_AGAIN_WITHIN: Duration = Duration::from_secs(8);
/// How long a load that he waits for may be kept from him before he is told why. An app that has had
/// the trainer before gives it up at once if it does not want it now.
const MISSED_AFTER: Duration = Duration::from_secs(2);
/// How long the control is waited for once the link to the trainer is back. If it says nothing for
/// longer the load goes on, as far as it is taken.
const CONTROL_IS_BACK_WITHIN: Duration = Duration::from_secs(5);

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
    /// Shift by so many virtual gears, up if positive.
    Shift(i8),
    /// Go to a larger chainring, or a smaller one if negative. Only where the rider shifts
    /// chainrings and sprockets apart.
    ShiftFront(i8),
    /// Choose who decides on the virtual gear.
    SetShifting(ShiftMode),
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
    /// How an [`Order`] went. One overtaken by a newer one needs no answer; one that comes
    /// all the same changes nothing.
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
    /// The number the order was given with.
    pub number: u64,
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
    /// The trainer has nothing of it: it is not connected, or another app has it. It is told when
    /// it is back.
    Kept,
    /// The trainer refused it or did not answer. Why.
    Failed(String),
    /// The same, from the control of the trainer: the journal keeps its words, the rider
    /// gets ours.
    Error(ControlError),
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
    Trainer {
        /// Counts the orders of the ride, from 1. The answer has it, too: two orders may
        /// be the same.
        number: u64,
        /// What it is to do.
        order: Order,
    },
    /// Tell whoever gave the command that it did nothing, and why.
    Refuse(Refusal),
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
    /// The FTP makes no sense.
    #[error(transparent)]
    Ftp(#[from] WorkoutError),
    /// A race in which something else than its road sets the resistance.
    #[error("a race is ridden on the resistance of its road")]
    RaceWithoutItsRoad,
    /// A race that was made for another course, or by hand.
    #[error("the race does not fit the course")]
    Race,
}

/// Another program has taken the trainer, whatever it held then.
#[derive(Debug, Clone, Copy)]
struct Taken {
    /// Since when he misses it: a load was taken from his legs, or one was wanted and did not
    /// come. As long as nothing is wanted there is nothing to tell.
    missed_since: Option<Instant>,
    /// It took a load from them, which he feels at once. One that does not come yet is only told
    /// after a moment.
    had_load: bool,
    /// How many orders had been given by then. That one of them was still carried out says
    /// nothing about whose the trainer is now.
    after_order: u64,
    /// Since when it is ours again.
    back_since: Option<Instant>,
    /// It had been ours again for a moment only: the other app does not give up.
    is_again: bool,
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
    /// How many orders the trainer was given.
    orders_given: u64,
    /// When the last one was given.
    told_at: Instant,
    /// Since when it has said nothing to them, if one is to be answered.
    waiting_since: Option<Instant>,
    commands_held_until: Instant,
    /// Why the trainer did not do what it was told.
    refusal: Option<Arc<str>>,
    /// The last time another program took it, while that is worth telling.
    taken: Option<Taken>,
    /// Since when its link is back while its control has not told it yet what is wanted.
    link_back_since: Option<Instant>,
    /// Commands failed in a row.
    failures: u32,
    step_began: Instant,

    still_since: Option<Instant>,
    /// The computer's sleep has stopped the timer, and it has not run since.
    has_slept: bool,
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
        let riding = match config.weight_kg {
            Some(weight) => RidingParameters {
                mass: f64::from(weight) + config.equipment_kg,
                ..config.riding
            },
            None => config.riding,
        };
        Self::with_bicycle(mode, devices, roles, config, riding, now)
    }

    /// The same with this rider on his bicycle.
    fn with_bicycle(
        mode: RideMode,
        devices: Vec<DeviceInfo>,
        roles: Roles,
        config: RideConfig,
        riding: RidingParameters,
        now: Instant,
    ) -> Result<Self, SetupError> {
        let assigned = roles.assign(&devices)?;
        let trainer = assigned
            .trainer
            .filter(|_| mode.resistance != ResistanceSource::None);
        if mode.resistance == ResistanceSource::Course && mode.course().is_none() {
            return Err(SetupError::NoCourse);
        }
        if matches!(mode.position, PositionSource::Race(_))
            && mode.resistance != ResistanceSource::Course
        {
            return Err(SetupError::RaceWithoutItsRoad);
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
        let matching = config.matching;
        let resistance = Resistance::new(
            &mode.resistance,
            &config.resistance,
            config.gears.clone(),
            &riding,
            power_match,
            matching_mode(assigned.power_reference, trainer, matching),
            now,
        )?;
        let record = mode.record();
        let road = Road::new(&mode.position, riding, config.shelter.clone())?;
        let (engine, steps, workout_name) = match mode.resistance {
            ResistanceSource::Workout(workout) => {
                let steps = workout.steps().iter().map(Step::from).collect();
                let name = workout.name().into();
                (Engine::new(workout, config.engine), steps, Some(name))
            }
            _ => {
                config.ftp.map_or(Ok(()), check_ftp)?;
                let ftp = config.ftp.unwrap_or(Watts(0));
                (Engine::open_ended(ftp, config.engine), Arc::from([]), None)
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
            taken: None,
            link_back_since: None,
            orders_given: 0,
            told_at: now,
            waiting_since: None,
            failures: 0,
            step_began: now,
            still_since: None,
            has_slept: false,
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

    /// The rider's FTP in this ride, if it was known when it began.
    #[must_use]
    pub fn ftp(&self) -> Option<Watts> {
        Some(self.engine.ftp()).filter(|ftp| ftp.0 > 0 && !self.config.is_ftp_assumed)
    }

    /// The FTP that the workout's watts were computed from, if it is not the rider's.
    #[must_use]
    pub fn assumed_ftp(&self) -> Option<Watts> {
        self.config.is_ftp_assumed.then(|| self.engine.ftp())
    }

    /// The workout as the journal holds it.
    pub(crate) fn workout_record(&self) -> Option<WorkoutRecord> {
        let workout = self.workout()?;
        Some(workout_record(workout, &self.config))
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

    /// The race, for the head of the journal; none if it is no race.
    #[must_use]
    pub fn race(&self) -> Option<RaceRecord> {
        self.road.as_ref().and_then(Road::race_record)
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
        self.give_up_waiting();
        self.control(false);
        self.progress();
    }

    /// Feeds the engine and records what it says. Returns whether that was anything.
    fn drive(&mut self, input: engine::Input) -> bool {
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
        self.note_added();
        if is_over {
            self.control(true);
            self.finish(End::Finished);
        }
        !update.events.is_empty()
    }

    /// Has the steps say what was added to them.
    fn note_added(&mut self) {
        let mut added = (0..).map(|step| self.engine.added(step));
        let is_said = self
            .steps
            .iter()
            .all(|step| Some(step.added) == added.next());
        if !is_said {
            let steps = self.steps.iter().enumerate().map(|(index, step)| Step {
                added: self.engine.added(index),
                ..step.clone()
            });
            self.steps = steps.collect();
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
        self.record_race();
        if !self.history.is_due(timer) {
            return;
        }
        let sample = self.history_sample(timer);
        self.history.push(sample, self.step_position());
        let Some(road) = &self.road else { return };
        // A workout has an end of its own, and a race goes on until the rider ends it.
        let is_over = road.is_over() && !road.is_race();
        let (place, record) = (road.race_place(), road.record());
        if let Some(place) = place {
            self.record(place);
        }
        self.record(record);
        if is_over && self.workout_name.is_none() && self.config.finish_at_course_end {
            self.drive(engine::Input::Stop);
        }
    }

    fn record_race(&mut self) {
        let records = self.road.as_mut().map(Road::take_race_records);
        for body in records.unwrap_or_default() {
            self.record(body);
        }
    }

    /// The load of the road here. The gradient is that of the course, level without one.
    fn road_load(&self) -> RoadLoad {
        self.road.as_ref().map(Road::load).unwrap_or_default()
    }

    fn finish(&mut self, end: End) {
        self.end = Some(end);
        self.effects.push(Effect::End(end));
    }

    // ---- The rider's commands -----------------------------------------------

    fn command(&mut self, command: RideCommand) {
        if let Err(refusal) = self.carry_out(command) {
            self.effects.push(Effect::Refuse(refusal));
        }
        if self.end.is_none() {
            // The rider expects to feel it at once.
            self.control(true);
        }
    }

    fn carry_out(&mut self, command: RideCommand) -> Result<(), Refusal> {
        let phase = self.engine.snapshot().phase;
        let did = |has_acted: bool, or: Refusal| if has_acted { Ok(()) } else { Err(or) };
        match command {
            RideCommand::Pause
            | RideCommand::Resume
            | RideCommand::SkipStep
            | RideCommand::SkipTo(_)
            | RideCommand::Back
            | RideCommand::ExtendStep(_)
                if phase == Phase::Ready =>
            {
                return Err(Refusal::NotStarted);
            }
            RideCommand::Start => self.start(),
            RideCommand::Pause => {
                self.drive(engine::Input::Pause);
            }
            RideCommand::Resume => self.resume(),
            RideCommand::TogglePause => match phase {
                Phase::Ready => self.start(),
                Phase::Running => {
                    self.drive(engine::Input::Pause);
                }
                Phase::Paused(_) => self.resume(),
                Phase::Finished(_) => {}
            },
            RideCommand::SkipStep
            | RideCommand::SkipTo(_)
            | RideCommand::Back
            | RideCommand::ExtendStep(_)
                if !self.has_workout() =>
            {
                return Err(Refusal::NoSteps);
            }
            RideCommand::AdjustIntensity(_) if !self.has_workout() => {
                return Err(Refusal::NotUpToTheRider);
            }
            RideCommand::SkipStep => {
                if self.now.millis_since(self.step_began) < SKIP_GUARD_MS {
                    return Err(Refusal::StepJustBegun);
                }
                self.drive(engine::Input::Skip);
            }
            RideCommand::SkipTo(step) => {
                return did(self.drive(engine::Input::SkipTo(step)), Refusal::StepIsPast);
            }
            RideCommand::Back => {
                self.drive(engine::Input::Back);
            }
            RideCommand::ExtendStep(by) => {
                return did(
                    self.drive(engine::Input::Extend(by)),
                    Refusal::StepIsLongest,
                );
            }
            RideCommand::AdjustIntensity(delta) => {
                let intensity = self
                    .engine
                    .snapshot()
                    .intensity
                    .saturating_add_signed(delta);
                let is_changed = self.drive(engine::Input::SetIntensity(intensity));
                return did(is_changed, Refusal::AtTheLimit);
            }
            RideCommand::AdjustSlope(by) => {
                self.resistance.adjust_slope(by)?;
                self.record_target();
            }
            RideCommand::AdjustLevel(by) => {
                self.resistance.adjust_level(by)?;
                self.record_target();
            }
            RideCommand::Shift(by) => {
                let gears = self.resistance.gears(&self.engine);
                gears.ok_or(Refusal::NoGears)?.shift(by)?;
                self.record_gears();
            }
            RideCommand::ShiftFront(by) => {
                let gears = self.resistance.gears(&self.engine);
                gears.ok_or(Refusal::NoGears)?.shift_front(by)?;
                self.record_gears();
            }
            RideCommand::SetShifting(mode) => {
                self.resistance.set_shift_mode(mode)?;
                self.record_gears();
            }
            RideCommand::SwitchReference => return self.switch_reference(),
            RideCommand::ToggleMatching if !self.resistance.follows_workout() => {
                return Err(Refusal::NothingToMatch);
            }
            RideCommand::ToggleMatching => {
                self.matching = !self.matching;
                self.resistance.set_matching(self.matching_mode());
                self.record(Body::Matching { on: self.matching });
            }
            RideCommand::Mark(text) => self.record(Body::Marker { text }),
            RideCommand::Finish if phase == Phase::Ready => self.finish(End::NothingRidden),
            RideCommand::Finish => {
                if let Some(road) = &mut self.road {
                    road.end_race();
                }
                self.record_race();
                self.drive(engine::Input::Stop);
            }
            RideCommand::Discard => self.finish(End::Discarded),
        }
        Ok(())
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
        // Somebody whose legs had stopped before has more to know than that.
        self.has_slept |= self.engine.snapshot().phase == Phase::Running;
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
                self.has_slept = false;
                let has_stopped = self.has_stopped_pedalling() && !self.is_rolling();
                let is_power_missed = self.is_power_missed();
                let has_reason = self.is_trainer_missed() || has_stopped || is_power_missed;
                // Once he is home he may do what he likes until the others are, too: a pause
                // would keep them from the line.
                if has_reason && self.race_stage() != Some(RaceStage::Finished) {
                    self.drive(engine::Input::RiderStopped);
                }
                if is_power_missed {
                    // What was last heard is no sign that he pedals now.
                    self.recent_power.clear();
                }
            }
            Phase::Paused(PauseReason::Auto) if !trainer_lost => {
                // Only on a sign that the cranks turn: a trainer that is back is
                // none, and its load would meet legs at rest.
                if pedalling == Some(true) && !self.lacks_race_power() {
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

    /// Whether his legs have rested for too long. In a race they may: one rolls there, and
    /// nobody waits. When it is over it is a ride like any other.
    fn has_stopped_pedalling(&self) -> bool {
        self.race_stage()
            .is_none_or(|stage| stage == RaceStage::Over)
            && self.now >= self.pedalling_due
            && self
                .config
                .auto_pause
                .zip(self.still_since)
                .is_some_and(|(delay, since)| elapsed(since, self.now) >= delay)
    }

    /// Whether the simulated bicycle still moves on a route: legs may rest there
    /// without stopping the ride. A workout's clock stands still with them.
    fn is_rolling(&self) -> bool {
        let is_route = !self.has_workout() && self.road.as_ref().is_some_and(Road::is_course);
        is_route
            && self
                .road
                .as_ref()
                .is_some_and(|road| road.speed() >= ROLLING)
    }

    fn is_trainer_lost(&self) -> bool {
        self.trainer_device().is_some_and(Device::is_lost)
    }

    /// Whether it holds nothing of ours: it is gone, or back so lately that its control has not
    /// told it anything yet, or another app has it. What it is told
    /// meanwhile its control keeps, and tells it when it has it again.
    fn is_trainer_away(&self) -> bool {
        let since = self.link_back_since;
        let waits = since.is_some_and(|since| elapsed(since, self.now) < CONTROL_IS_BACK_WITHIN);
        self.is_trainer_taken() || waits || self.is_trainer_lost()
    }

    /// Whether another app has it now, as far as is known.
    fn is_trainer_taken(&self) -> bool {
        self.taken.is_some_and(|taken| taken.back_since.is_none())
    }

    /// The trainer has been gone for too long to go on without it.
    fn is_trainer_missed(&self) -> bool {
        !self.rides_without_trainer
            && self
                .trainer_device()
                .and_then(|trainer| trainer.lost_for(self.now))
                .is_some_and(|gone| gone >= self.config.trainer_grace)
    }

    /// Nobody can tell his power while he races: the others would ride away from him through
    /// no fault of his. By himself he only loses some metres, and the ride goes on.
    fn lacks_race_power(&self) -> bool {
        self.race_stage() == Some(RaceStage::Racing) && !self.has_power(self.reference)
    }

    fn is_power_missed(&self) -> bool {
        self.lacks_race_power() && self.now >= self.pedalling_due
    }

    /// How far the race is; none if it is no race.
    fn race_stage(&self) -> Option<RaceStage> {
        self.road.as_ref().and_then(Road::race_stage)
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
            DeviceEvent::Button { change, .. } => match change.shift() {
                Some(Shift::Up) => self.shift_pressed(1),
                Some(Shift::Down) => self.shift_pressed(-1),
                None => {}
            },
            DeviceEvent::Sample(sample) => self.sample(sample),
            DeviceEvent::Notice { notice, .. } => self.notice(source, notice),
            DeviceEvent::Battery { percent, .. } => {
                if let Some(device) = self.device_mut(source) {
                    device.battery = Some(*percent);
                }
            }
        }
    }

    /// The rider shifts with a button on a device: what [`RideCommand::Shift`] does.
    /// Where there is nothing to shift the press is nothing at all, as there is nobody to
    /// tell.
    fn shift_pressed(&mut self, by: i8) {
        if self.carry_out(RideCommand::Shift(by)).is_ok() {
            self.control(true);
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
                    self.resistance.effort(watts, at);
                    if source == self.chosen {
                        self.resistance.ride_power(watts, at);
                    }
                    if let Some(metrics) = &mut self.metrics {
                        metrics.power(watts, at);
                    }
                }
            }
            Reading::Cadence(rpm) => {
                if let Some(meter) = meter.filter(|_| !self.is_overruled(source)) {
                    self.resistance.cadence(meter, rpm, at);
                }
                let is_used = self
                    .cadence_source()
                    .is_some_and(|device| device.info.source == source);
                if is_used {
                    self.resistance.ride_cadence(rpm, at);
                }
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
            Reading::Speed(speed) => {
                if Some(source) == self.trainer {
                    self.resistance.trainer_speed(speed, at);
                }
            }
            Reading::Balance(_) | Reading::RrIntervals(_) | Reading::Temperature(_) => {}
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
                    self.taken = None;
                }
                link(LinkStatus::Lost, None)
            }
            // The journal knows links that are up or down, and this one is down.
            Notice::Mute => {
                device.mute(now);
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
            // The journal keeps the control's own words, the rider gets ours, below.
            Notice::ControlNotRestored(failed) => {
                control(ControlState::NotRestored, Some(&failed.error.to_string()))
            }
            Notice::Silent
            | Notice::Locked(_)
            | Notice::ReconnectFailed { .. }
            | Notice::Unavailable { .. }
            | Notice::ControlUnavailable(_)
            | Notice::Malformed { .. } => {
                if matches!(notice, Notice::ReconnectFailed { .. }) {
                    device.unreachable();
                }
                Body::Diagnostic {
                    message: format!("{}: {notice:?}", device.name),
                }
            }
        };
        self.record(body);
        if is_trainer {
            match notice {
                // Whatever is wanted when it comes back, it is told at once then.
                Notice::Lost => self.control(true),
                Notice::ControlLost => {
                    self.trainer_was_taken(self.held.is_some() && !self.is_trainer_away());
                    // Its control asks for it again at once, and puts back what is wanted by
                    // then: that is to be light.
                    self.control(true);
                }
                Notice::ControlRestored => {
                    self.refusal = None;
                    self.has_trainer_back();
                }
                Notice::Released(_) => {
                    self.refusal = None;
                    self.taken = None;
                }
                Notice::ControlNotRestored(failed) => {
                    // Tried again by its control, and commanded again as well.
                    self.resistance.forget_command();
                    self.refusal = Some(failed.error.in_plain_words_of(failed.asked).into());
                }
                _ => {}
            }
        }
        self.update_reference();
    }

    /// It is not ours any more. That does not depend on what it held: whoever has nothing on his
    /// legs now has nothing on them when it is back.
    fn trainer_was_taken(&mut self, had_load: bool) {
        if self.is_trainer_taken() {
            // It is told by whoever hears of it first.
            return;
        }
        let was_back = self.taken.and_then(|taken| taken.back_since);
        let is_again = |since| elapsed(since, self.now) < TAKEN_BACK_SHOWN;
        self.taken = Some(Taken {
            missed_since: self.held.map(|_| self.now),
            had_load,
            after_order: self.orders_given,
            back_since: None,
            is_again: was_back.is_some_and(is_again),
        });
    }

    /// It carries out what it is told again.
    fn has_trainer_back(&mut self) {
        if self.is_trainer_away() {
            self.resistance.holds_again(self.now);
        }
        self.link_back_since = None;
        if let Some(taken) = &mut self.taken {
            taken.back_since.get_or_insert(self.now);
        }
    }

    fn taken_alert(&self) -> Option<Alert> {
        let taken = self.taken?;
        let missed = taken.back_since.unwrap_or(self.now);
        let missed = elapsed(taken.missed_since?, missed);
        if !taken.had_load && missed < MISSED_AFTER {
            return None;
        }
        match taken.back_since.map(|since| elapsed(since, self.now)) {
            None => Some(Alert::TrainerTaken),
            // Not said before it has lasted, if it did not the last time.
            Some(ours) if taken.is_again && ours < TAKEN_AGAIN_WITHIN => Some(Alert::TrainerTaken),
            Some(ours) => (ours < TAKEN_BACK_SHOWN).then_some(Alert::TrainerTakenBack),
        }
    }

    /// Its control tells it what is wanted now.
    fn trainer_is_back(&mut self) {
        self.link_back_since = self.held.map(|_| self.now);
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

    fn can_be_reference(&self, source: SourceId) -> bool {
        self.device(source)
            .is_some_and(|device| device.info.can(Capability::Power))
    }

    fn set_reference(&mut self, source: SourceId) -> Result<(), Refusal> {
        if !self.can_be_reference(source) {
            return Err(Refusal::NoOtherMeter);
        }
        if source != self.chosen {
            self.chosen = source;
            self.resistance.set_matching(self.matching_mode());
            self.use_reference(source, ReferenceReason::User);
            self.update_reference();
        }
        Ok(())
    }

    fn switch_reference(&mut self) -> Result<(), Refusal> {
        let meters: Vec<SourceId> = self.power_meters().collect();
        let next = meters
            .iter()
            .position(|&source| source == self.chosen)
            .and_then(|index| meters.get((index + 1) % meters.len()));
        match next {
            Some(&next) if next != self.chosen => self.set_reference(next),
            _ => Err(Refusal::NoOtherMeter),
        }
    }

    /// The device whose cadence counts now: the preferred one that reads any, unless
    /// it reads zero and another one [shows](Self::shows_pedalling) that the cranks
    /// turn. Pedals may stay connected and count nothing.
    fn cadence_source(&self) -> Option<&Device> {
        let preferred = self.preferred_cadence_source()?;
        if self.is_overruled(preferred.info.source) {
            return self.devices.iter().find(|d| self.shows_pedalling(d));
        }
        Some(preferred)
    }

    /// Whether a device reads no cadence although the cranks turn.
    fn is_overruled(&self, source: SourceId) -> bool {
        let cadence = self.device(source).and_then(|d| d.cadence.at(self.now));
        cadence.is_some_and(|rpm| rpm.0 <= 0.0)
            && self.devices.iter().any(|d| self.shows_pedalling(d))
    }

    /// Whether a device by itself shows that the cranks turn: it reads a cadence, and
    /// power with it if it measures any. A KICKR CORE 2 repeats its last cadence for
    /// two or three seconds after the legs have stopped, but reads 0 W in the next
    /// one (`data/erg-release-2.jsonl`): legs at rest are noticed as fast as before.
    fn shows_pedalling(&self, device: &Device) -> bool {
        let turns = device.cadence.at(self.now).is_some_and(|rpm| rpm.0 > 0.0);
        let least = self.config.power_match.pedalling_power;
        let is_confirmed = !device.info.can(Capability::Power)
            || device
                .power
                .at(self.now)
                .is_some_and(|watts| watts >= least);
        turns && is_confirmed
    }

    fn preferred_cadence_source(&self) -> Option<&Device> {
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
            is_trainer_away: self.is_trainer_away(),
            road: self.road_load(),
            speed: self.road.as_ref().map_or(MetresPerSecond(0.0), Road::speed),
            now: self.now,
        };
        let order = match self.resistance.decide(&self.engine, &situation, force) {
            Decision::NotDue => return,
            Decision::Unchanged => self.told_again(),
            Decision::Tell(order) => Some(order),
        };
        self.record_gears();
        let sent = order.filter(|&order| {
            // Taking the load off never waits. Nor does what a lost trainer is to
            // hold on its return: that goes no further than its control.
            order == Order::Release
                || self.is_trainer_away()
                || self.now >= self.commands_held_until
        });
        if let Some(order) = sent {
            self.held = match order {
                Order::Hold(load) => Some(load),
                Order::Release => None,
            };
            if let (Some(taken), Some(_)) = (&mut self.taken, self.held) {
                taken.missed_since.get_or_insert(self.now);
            }
            self.orders_given += 1;
            self.told_at = self.now;
            self.waiting_since.get_or_insert(self.now);
            self.record(Body::Command(order.into()));
            self.effects.push(Effect::Trainer {
                number: self.orders_given,
                order,
            });
        } else if order.is_some() {
            // Not told: it has to be asked for again.
            self.resistance.forget_command();
        }
        if let Some(record) = self.resistance.report(sent.is_some()) {
            self.record(Body::Controller(record));
        }
    }

    /// The order that the trainer has had for long, if it is a road and nothing is known to be amiss.
    fn told_again(&self) -> Option<Order> {
        let is_well = self.waiting_since.is_none() && !self.is_trainer_away();
        let is_long_ago = elapsed(self.told_at, self.now) >= TOLD_AGAIN_AFTER;
        let road = self.held.filter(|load| matches!(load, Load::Road(_)));
        road.filter(|_| is_well && is_long_ago).map(Order::Hold)
    }

    fn record_gears(&mut self) {
        for body in self.resistance.gear_records() {
            self.record(body);
        }
        let trainer = self.trainer.zip(self.resistance.take_flywheel());
        if let Some((trainer, at_most_kg)) = trainer {
            self.record(Body::Flywheel(FlywheelRecord {
                src: trainer.0,
                meter: self.reference.0,
                at_most_kg,
            }));
        }
    }

    /// Takes the last order for failed if the trainer has said nothing for longer than its
    /// control tries one command. Until the order is answered the load does not rise, and an
    /// answer that never comes would leave it there, without a word.
    ///
    /// Most often the control has given up by then, and has said why. Not always: the order may
    /// wait for others that go unanswered as well, for minutes at worst. The rider is not made
    /// to wait for that. It does no harm to be early: the order is given again, and of those
    /// that wait the control sends only the newest.
    fn give_up_waiting(&mut self) {
        let order = self.held.map_or(Order::Release, Order::Hold);
        let limit = match order {
            Order::Hold(_) => SETTING_ANSWERED_WITHIN,
            Order::Release => RELEASE_ANSWERED_WITHIN,
        };
        let is_over = |since| elapsed(since, self.now) > limit;
        if self.waiting_since.is_some_and(is_over) {
            self.trainer_answer(Answer {
                number: self.orders_given,
                order,
                reply: Reply::Failed("the trainer does not answer".to_owned()),
            });
        }
    }

    fn trainer_answer(&mut self, answer: Answer) {
        // It was under way when a newer order was given: what the trainer makes of that one
        // is still to be heard. An answer to an order never given says nothing either.
        let is_overtaken = answer.number != self.orders_given;
        let mut is_late = false;
        if !is_overtaken {
            let since = self.waiting_since.take();
            is_late = since.is_some_and(|since| elapsed(since, self.now) > USUALLY_ANSWERED_WITHIN);
        } else if let (Reply::Done(_), Some(since)) = (&answer.reply, &mut self.waiting_since) {
            // It is slow, but it does what it is told.
            *since = self.now;
        }
        // What the rider is told of it, where that is not what the journal keeps.
        let (reply, said) = match answer.reply {
            Reply::Error(error) => (
                Reply::Failed(error.to_string()),
                Some(error.in_plain_words_of(match answer.order {
                    Order::Hold(_) => Asked::Load,
                    Order::Release => Asked::Release,
                })),
            ),
            reply => (reply, None),
        };
        let (result, how, error) = match reply {
            Reply::Done(how) if is_overtaken => (AnswerResult::Done, how, None),
            Reply::Kept if is_overtaken => (AnswerResult::Kept, None, None),
            Reply::Failed(reason) if is_overtaken => (AnswerResult::Failed, None, Some(reason)),
            Reply::Done(how) => {
                self.failures = 0;
                self.refusal = None;
                let is_back = self.link_back_since.take().is_some() && !self.is_trainer_away();
                if is_back || is_late {
                    self.resistance.holds_again(self.now);
                }
                self.resistance.command_taken(answer.order);
                match answer.order {
                    Order::Hold(_) => {
                        let is_since = |taken: Taken| answer.number > taken.after_order;
                        if self.taken.is_some_and(is_since) {
                            self.has_trainer_back();
                        }
                    }
                    // Let go by it, and so ours. Where nothing was held that says nothing.
                    Order::Release if how.is_some() => self.taken = None,
                    Order::Release => {}
                }
                (AnswerResult::Done, how, None)
            }
            Reply::Kept => {
                if self.is_trainer_away() {
                    // It is light, and told when the trainer is back.
                    self.resistance.command_taken(answer.order);
                } else {
                    // Another app has had it since before the ride began, and nobody said so. It is
                    // told once more: by now it may be back, and that not be said either.
                    self.trainer_was_taken(false);
                    self.resistance.forget_command();
                }
                (AnswerResult::Kept, None, None)
            }
            Reply::Failed(reason) => {
                self.failures += 1;
                self.resistance.forget_command();
                self.commands_held_until = Instant(self.now.0 + COMMAND_RETRY_MS);
                // A lost link explains itself.
                if !self.is_trainer_lost() {
                    self.refusal = Some(said.unwrap_or_else(|| reason.clone()).into());
                }
                (AnswerResult::Failed, None, Some(reason))
            }
            // Made a `Failed` above.
            Reply::Error(_) => return,
        };
        self.record(Body::Answer(AnswerRecord {
            command: answer.order.into(),
            result,
            how: how.map(str::to_owned),
            count: (error.is_some() && !is_overtaken).then_some(self.failures),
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
        step_position(&self.engine)
    }
}

/// Where in the workout it is, if there is one.
fn step_position(engine: &Engine) -> Option<StepPosition> {
    let snapshot = engine.snapshot();
    snapshot.step.map(|index| StepPosition {
        index,
        elapsed: snapshot.time_in_step,
        remaining: snapshot.time_left_in_step,
    })
}

impl From<Order> for TrainerCommand {
    fn from(order: Order) -> Self {
        match order {
            Order::Hold(Load::Power(watts)) => Self::TargetPower { watts: watts.0 },
            Order::Hold(Load::Road(road)) => Self::Gradient {
                percent: road.grade.0,
                rolling: road.rolling_resistance,
                wind: road.wind_resistance,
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

/// A workout as the journal holds it: with no FTP if its own is not the rider's.
fn workout_record(workout: &ResolvedWorkout, config: &RideConfig) -> WorkoutRecord {
    let mut record = WorkoutRecord::from(workout);
    if config.is_ftp_assumed {
        record.ftp_w = 0;
    }
    record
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
            let ftp = if config.is_ftp_assumed { Watts(0) } else { ftp };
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
