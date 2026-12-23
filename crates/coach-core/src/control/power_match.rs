//! The power-match controller.
//!
//! ```text
//! learned:   reference = gain × command + offset
//! command    = what makes the reference read the target
//!              × easing for a slow cadence, × share while starting, bounded
//! ```
//!
//! # Why the trainer's own power is not used
//!
//! In ERG mode the trainer imposes the load, so what the pedals read once it has
//! settled is a function of what it was told, close to a straight line. That
//! line is learned from the log of our commands and from the pedals alone. What
//! the trainer reports is not needed, and cannot be relied on: a KICKR CORE 2
//! reports its target within 1 W whatever the rider does (its power smoothing),
//! others may report an average, or nothing. It only goes to the record. So the
//! controller does the same whatever the trainer reports.
//!
//! # What the pedals are not blamed for
//!
//! Learning from (target − pedals) alone would build up a correction whenever
//! the two differ for another reason. So a few seconds of riding are used only
//! when
//!
//! 1. the target has not just changed, the load is not eased or still growing,
//!    and cadence is steady;
//! 2. the pedals are alive and read what healthy pedals can;
//! 3. the reading is in line with what was learned, or has been out of line for
//!    a minute;
//! 4. the pedals still follow the command. If they do not, the trainer is at a
//!    limit: what was learned since the target was last met is dropped.
//!
//! The first condition that fails is reported in [`Diagnostics::state`].
//! Whatever happens, the correction stays within a share of the target and moves
//! slowly within a step. A lost or broken reference changes nothing in what was
//! learned before: that remains the best guess.
//!
//! # Safety of the legs
//!
//! When ERG is taken up again, the load starts low and grows to the target
//! within seconds, but only once something shows that the cranks turn: a full
//! target on legs at rest would lock them. A slow cadence is eased at once.

use core::time::Duration;

use super::calibration::{Calibration, Learner};
use super::campaign::{Campaign, Progress, RECENT};
use super::command_log::CommandLog;
use super::config::{ConfigError, PowerMatchConfig};
use super::demand::Demand;
use super::response::ResponseTime;
use super::window::{Comparison, Window};
use crate::units::{Instant, Rpm, Watts};
use crate::workout::CadenceTarget;

/// Longest time one update may account for. After a stall the correction goes
/// on from where it was instead of leaping.
const MAX_UPDATE_STEP: Duration = Duration::from_secs(2);

/// A change of command between two steps that the pedals must show, in watts,
/// and the least share of it.
const LEVEL_CHANGE: f64 = 25.0;
const LEVEL_SHARE: f64 = 0.3;

/// Whether and how the trainer is corrected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Matching {
    /// A separate reference (the pedals) is to read the target.
    On,
    /// The trainer is itself the reference: nothing to correct.
    TrainerIsReference,
    /// The user turned matching off.
    Off,
}

/// Why nothing is being learned although the reference is there. What was
/// learned stays in use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FreezeReason {
    /// The target changed, ERG was just taken up, or cadence has just recovered.
    Settling,
    /// Cadence is low or zero, or was when it was last known.
    LowCadence,
    /// Cadence is changing.
    UnsteadyCadence,
    /// The averages are not complete yet.
    Collecting,
    /// The pedals do not follow what the trainer is told, or not enough: it is at
    /// the lowest or highest power it can hold at this speed, or does not obey.
    TrainerNotFollowing,
    /// The pedals read something else than before for the same command. If it
    /// lasts, it is learned anew.
    ReferenceUnexpected,
}

/// What the matching is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MatchState {
    /// No power target: the controller commands nothing.
    Idle,
    /// Matching is off or pointless; the target is passed on.
    PassThrough,
    /// The trainer is being corrected from the reference.
    Tracking,
    /// Nothing is learned for a moment.
    Frozen(FreezeReason),
    /// The reference is silent.
    ReferenceLost,
    /// The reference reads far less than the trainer was told: one pedal lost,
    /// or zero while the cranks turn.
    ReferenceImplausible,
}

impl MatchState {
    /// A name for files and logs. It never changes, whatever becomes of the
    /// Rust name.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::PassThrough => "pass_through",
            Self::Tracking => "tracking",
            Self::Frozen(FreezeReason::Settling) => "frozen_settling",
            Self::Frozen(FreezeReason::LowCadence) => "frozen_low_cadence",
            Self::Frozen(FreezeReason::UnsteadyCadence) => "frozen_unsteady_cadence",
            Self::Frozen(FreezeReason::Collecting) => "frozen_collecting",
            Self::Frozen(FreezeReason::TrainerNotFollowing) => "frozen_trainer_not_following",
            Self::Frozen(FreezeReason::ReferenceUnexpected) => "frozen_reference_unexpected",
            Self::ReferenceLost => "reference_lost",
            Self::ReferenceImplausible => "reference_implausible",
        }
    }
}

/// What to tell the trainer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    /// Nothing: what it was told last still holds.
    Hold,
    /// ERG at this power.
    SetPower(Watts),
    /// End ERG: there is no power target. Given once, then [`Command::Hold`].
    Release,
}

/// What the controller sees and does, for the journal and the display.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Diagnostics {
    /// What the matching is doing.
    pub state: MatchState,
    /// Cadence relied on: the reference's, else the trainer's; `None` when
    /// neither is known.
    pub cadence: Option<Rpm>,
    /// The target asked for; `None` without a power target.
    pub target: Option<Watts>,
    /// Command in force during the last complete comparison.
    pub command_average: Option<f64>,
    /// Reference's power in it.
    pub reference_average: Option<f64>,
    /// Power the trainer reported meanwhile. Not used, only recorded.
    pub trainer_average: Option<f64>,
    /// What was learned: the reference against the command.
    pub calibration: Calibration,
    /// How surely the reference will read the target: the standard deviation in
    /// watts of what `calibration` says at the present target.
    pub uncertainty: f64,
    /// How long the reference took to show the large steps so far.
    pub response_time: Option<Duration>,
    /// Watts added to the target.
    pub correction: f64,
    /// Share of the corrected target asked for; below 1 when cadence is low and
    /// just after ERG was taken up.
    pub easing: f64,
    /// The power the trainer was told to hold; `None` when released or unknown.
    pub commanded: Option<Watts>,
}

/// Outcome of an update.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Decision {
    /// What to tell the trainer.
    pub command: Command,
    /// The state behind it.
    pub diagnostics: Diagnostics,
}

/// What the trainer was told last.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Told {
    /// Nothing yet, or it may have been lost.
    Unknown,
    Released,
    Power(Watts, Instant),
}

/// How far the load has come since ERG was taken up.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Onset {
    /// Nothing shows yet that the cranks turn.
    Waiting,
    /// They have turned since then.
    Since(Instant),
}

/// A value and when it was received.
type Received<T> = Option<(T, Instant)>;

/// The controller. Feed it samples as they arrive and call
/// [`update`](Self::update) about once per second.
#[derive(Debug, Clone)]
pub struct PowerMatch {
    config: PowerMatchConfig,
    matching: Matching,

    learner: Learner,
    /// As it was when the reference last read the target.
    proven: Learner,
    campaign: Campaign,
    response: ResponseTime,
    /// The comparison in progress.
    window: Option<Window>,
    /// The last complete comparison.
    comparison: Option<Comparison>,
    /// What came of it.
    verdict: MatchState,
    /// Nothing has been compared yet since the last large change of target.
    is_first_since_step: bool,
    is_implausible: bool,
    is_not_following: bool,
    /// Comparisons refused in a row, however long ago the first was: a minute of
    /// stops and starts is no minute of steady riding.
    unexpected: u32,
    /// Samples received before this moment are not representative.
    settled_at: Instant,

    trainer_power: Received<Watts>,
    reference_power: Received<Watts>,
    reference_cadence: Received<Rpm>,
    trainer_cadence: Received<Rpm>,

    easing: f64,
    onset: Onset,
    /// The last command was still part of the start.
    is_starting: bool,
    correction: f64,
    demand: Option<Demand>,
    updated_at: Option<Instant>,
    told: Told,
    commands: CommandLog,
}

fn elapsed(from: Instant, to: Instant) -> Duration {
    Duration::from_millis(to.millis_since(from))
}

fn later(at: Instant, by: Duration) -> Instant {
    Instant(at.0 + by.as_millis() as u64)
}

const COLLECTING: MatchState = MatchState::Frozen(FreezeReason::Collecting);
const NOT_FOLLOWING: MatchState = MatchState::Frozen(FreezeReason::TrainerNotFollowing);

impl PowerMatch {
    /// A controller that has not commanded anything yet.
    ///
    /// # Errors
    /// [`ConfigError`] if a constant is unusable.
    pub fn new(config: PowerMatchConfig, matching: Matching) -> Result<Self, ConfigError> {
        config.validate()?;
        let learner = Learner::new(config.uncertainty());
        Ok(Self {
            config,
            matching,
            proven: learner.clone(),
            learner,
            campaign: Campaign::new(config.measurement_noise),
            response: ResponseTime::default(),
            window: None,
            comparison: None,
            verdict: COLLECTING,
            is_first_since_step: true,
            is_implausible: false,
            is_not_following: false,
            unexpected: 0,
            settled_at: Instant::default(),
            trainer_power: None,
            reference_power: None,
            reference_cadence: None,
            trainer_cadence: None,
            easing: 1.0,
            onset: Onset::Waiting,
            is_starting: false,
            correction: 0.0,
            demand: None,
            updated_at: None,
            told: Told::Unknown,
            commands: CommandLog::default(),
        })
    }

    /// Changes the matching mode and forgets what was learned; the command
    /// follows at the usual limited pace. Use it also when another device
    /// becomes the reference.
    pub fn set_matching(&mut self, matching: Matching) {
        self.matching = matching;
        self.learner = Learner::new(self.config.uncertainty());
        self.proven = self.learner.clone();
        self.correction = 0.0;
        self.reference_power = None;
        self.reference_cadence = None;
        self.is_implausible = false;
        self.is_not_following = false;
        self.unexpected = 0;
        self.comparison = None;
        self.response = ResponseTime::default();
        self.campaign.clear();
        self.discard_window();
    }

    /// Forgets what the trainer was told, so that the next update tells it
    /// again, a release included. Call it when a command failed or the trainer
    /// reconnected.
    pub fn forget_command(&mut self) {
        self.told = Told::Unknown;
    }

    /// Takes a power sample of the trainer. It is recorded, and shows that the
    /// cranks turn where nothing better does; the matching does not use it.
    pub fn trainer_power(&mut self, watts: Watts, at: Instant) {
        self.trainer_power = Some((watts, at));
        if let Some(window) = &mut self.window {
            window.trainer(watts.as_f64());
        }
    }

    /// Takes a power sample of the reference.
    pub fn reference_power(&mut self, watts: Watts, at: Instant) {
        self.reference_power = Some((watts, at));
        self.response.sample(watts.as_f64(), at);
        if let Some(window) = &mut self.window {
            window.reference(watts.as_f64());
        }
    }

    /// Takes a cadence sample of the reference. It is preferred to the
    /// trainer's, which some trainers only estimate.
    pub fn reference_cadence(&mut self, cadence: Rpm, at: Instant) {
        self.reference_cadence = Some((cadence, at));
    }

    /// Takes a cadence sample of the trainer, used while the reference reports
    /// none.
    pub fn trainer_cadence(&mut self, cadence: Rpm, at: Instant) {
        self.trainer_cadence = Some((cadence, at));
    }

    /// Decides what to tell the trainer. `demand` is `None` when the workout
    /// has no power target now (free ride, pause, not started); what was
    /// learned is kept for later.
    pub fn update(&mut self, demand: Option<Demand>, now: Instant) -> Decision {
        let step = self
            .updated_at
            .map_or(Duration::ZERO, |last| elapsed(last, now))
            .min(MAX_UPDATE_STEP);
        self.updated_at = Some(now);
        let previous = core::mem::replace(&mut self.demand, demand);

        let Some(demand) = demand else {
            self.discard_window();
            self.response.cancel();
            // A new start, also for a rider whose cadence was lost while it was
            // low.
            self.easing = 1.0;
            self.onset = Onset::Waiting;
            let command = if self.told == Told::Released {
                Command::Hold
            } else {
                self.told = Told::Released;
                Command::Release
            };
            return self.decision(command, MatchState::Idle, now);
        };

        self.easing = self.easing(demand.cadence, now);
        if self.onset == Onset::Waiting && self.do_cranks_turn(now) {
            self.onset = Onset::Since(now);
        }
        let start = self.start_share(demand.target, now);
        let target_change = previous.map_or(f64::INFINITY, |previous| {
            (demand.target.as_f64() - previous.target.as_f64()).abs()
        });
        let is_step = target_change >= self.config.settle_threshold;
        let is_new_segment = previous.is_none_or(|p| p.segment != demand.segment);
        if is_new_segment {
            // At another power the trainer may well follow again.
            self.is_not_following = false;
        }
        // While the legs or the trainer are catching up, the reference says
        // nothing about the calibration. The same goes for a trainer that has to
        // be told again: nobody knows what it held meanwhile.
        let is_told = matches!(self.told, Told::Power(..));
        if is_step || !is_told || self.easing < 1.0 || start < 1.0 {
            self.discard_window();
            self.campaign.clear();
            self.is_first_since_step |= is_step;
            self.settled_at = later(now, self.settle_time());
        }
        let state = self.compare(demand.target, now);
        self.correct(demand.target, is_step || is_new_segment, step);

        let command = self.command(demand, start, is_new_segment, target_change > 0.0, now);
        self.is_starting = start < 1.0;
        if let Command::SetPower(watts) = command {
            self.note_command(watts, now);
        }
        self.decision(command, state, now)
    }

    fn note_command(&mut self, watts: Watts, now: Instant) {
        if let Told::Power(before, _) = self.told {
            if self.is_starting || self.easing < 1.0 {
                self.response.cancel();
            } else {
                let reads = |watts: Watts| self.learner.estimate().reference_for(watts.as_f64());
                let (from, to) = (reads(before), reads(watts));
                // Small corrections on the way do not start the clock again.
                if (to - from).abs() >= self.config.max_command_step {
                    self.response.step(from, to, now);
                }
            }
        }
        self.told = Told::Power(watts, now);
        self.commands.push(watts.as_f64(), now);
    }

    fn discard_window(&mut self) {
        self.window = None;
        self.verdict = COLLECTING;
    }

    /// How long to wait after a change: half as long again as the reference has
    /// taken so far, and a second for the last sample to be true of the whole
    /// second.
    fn settle_time(&self) -> Duration {
        let config = &self.config;
        self.response
            .measured()
            .map_or(config.settle_time, |response| {
                (response * 3 / 2 + Duration::from_secs(1))
                    .max(config.min_settle_time)
                    .min(config.max_settle_time)
            })
    }

    /// The cadence to rely on.
    fn cadence(&self, now: Instant) -> Option<Rpm> {
        [self.reference_cadence, self.trainer_cadence]
            .into_iter()
            .flatten()
            .find(|&(_, at)| elapsed(at, now) <= self.config.sample_timeout)
            .map(|(cadence, _)| cadence)
    }

    /// Whether anything shows that the cranks turn: a cadence, or where none is
    /// known the power of a meter, the reference before the trainer.
    fn do_cranks_turn(&self, now: Instant) -> bool {
        if let Some(cadence) = self.cadence(now) {
            return cadence.0 > 0.0;
        }
        [self.reference_power, self.trainer_power]
            .into_iter()
            .flatten()
            .find(|&(_, at)| elapsed(at, now) <= self.config.sample_timeout)
            .is_some_and(|(watts, _)| watts >= self.config.pedalling_power)
    }

    /// Share of the target to ask for since ERG was taken up.
    fn start_share(&self, target: Watts, now: Instant) -> f64 {
        let start = (self.config.start_power / target.as_f64().max(1.0)).min(1.0);
        match self.onset {
            Onset::Waiting => start,
            Onset::Since(since) => {
                let ramp = self.config.start_ramp.as_secs_f64();
                let done = elapsed(since, now).as_secs_f64();
                if done >= ramp {
                    1.0
                } else {
                    start + (1.0 - start) * done / ramp
                }
            }
        }
    }

    /// Share of the target to ask for at the current cadence.
    ///
    /// In ERG mode the trainer answers a slower cadence with more torque, which
    /// slows the legs further until they stop. Below the low cadence the share
    /// is the square of how far cadence has fallen, so that the torque falls in
    /// proportion to cadence, down to nothing at a standstill.
    ///
    /// When cadence is no longer known the last share stays: pedals fall silent
    /// when the rider has stopped, and the full load must not come back then.
    fn easing(&self, planned: Option<CadenceTarget>, now: Instant) -> f64 {
        let Some(cadence) = self.cadence(now) else {
            return self.easing;
        };
        let config = &self.config;
        let low = planned
            .map(|planned| planned.low.0 * config.low_cadence_share as f32)
            .filter(|&planned| planned > 0.0)
            .map_or(config.low_cadence.0, |planned| {
                config.low_cadence.0.min(planned)
            });
        if cadence.0 >= low {
            1.0
        } else {
            // `max` also turns NaN into zero.
            f64::from((cadence.0 / low).max(0.0)).powi(2)
        }
    }

    /// Compares the reference with the command when that can be done, and says
    /// what the matching is doing.
    fn compare(&mut self, target: Watts, now: Instant) -> MatchState {
        if self.matching != Matching::On {
            return MatchState::PassThrough;
        }
        let is_lost = self
            .reference_power
            .is_none_or(|(_, at)| elapsed(at, now) > self.config.sample_timeout);
        if is_lost {
            self.discard_window();
            return MatchState::ReferenceLost;
        }
        if self.easing < 1.0 {
            return MatchState::Frozen(FreezeReason::LowCadence);
        }
        if now < self.settled_at {
            return MatchState::Frozen(FreezeReason::Settling);
        }
        self.advance_window(target, now);
        if self.is_implausible {
            MatchState::ReferenceImplausible
        } else if self.is_not_following {
            NOT_FOLLOWING
        } else {
            self.verdict
        }
    }

    fn advance_window(&mut self, target: Watts, now: Instant) {
        let cadence = self.cadence(now);
        let window = self.window.get_or_insert(Window::starting(now));
        if let Some(cadence) = cadence {
            window.cadence(cadence.0);
        }
        if elapsed(window.started_at, now) < self.config.window {
            return;
        }
        let window = *window;
        self.window = Some(Window::starting(now));
        let lagged = |at: Instant| {
            let lag = self.config.response_lag.as_millis() as u64;
            Instant(at.0.saturating_sub(lag))
        };
        let averages = self
            .commands
            .average(lagged(window.started_at), lagged(now))
            .zip(window.reference_average(self.config.min_samples));
        let Some((command, reference)) = averages else {
            self.verdict = COLLECTING;
            return;
        };
        let comparison = Comparison {
            target: target.as_f64(),
            command,
            reference,
            trainer: window.trainer_average(),
        };
        let before = self.comparison.replace(comparison);
        self.verdict = if window.cadence_range() > self.config.cadence_range {
            MatchState::Frozen(FreezeReason::UnsteadyCadence)
        } else {
            self.judge(comparison, before)
        };
    }

    /// Learns from a comparison unless there is a reason not to.
    fn judge(&mut self, comparison: Comparison, before: Option<Comparison>) -> MatchState {
        let Comparison {
            target,
            command,
            reference,
            ..
        } = comparison;
        let is_first = core::mem::take(&mut self.is_first_since_step);
        let plausible = self.config.plausible_difference + self.config.plausible_share * command;
        // Against the target too: a correction in vain widens the gap to the
        // command by itself.
        self.is_implausible = reference < command.min(target) - plausible;
        if self.is_implausible {
            // The last comparisons may have caught the beginning of it.
            self.give_up();
            return MatchState::ReferenceImplausible;
        }
        let has_not_moved = before.filter(|_| is_first).is_some_and(|before| {
            let told = command - before.command;
            told.abs() >= LEVEL_CHANGE && (reference - before.reference) / told < LEVEL_SHARE
        });
        if reference > command.max(target) + plausible || has_not_moved {
            self.is_not_following = true;
            self.give_up();
            return NOT_FOLLOWING;
        }
        let progress = self.campaign.add(comparison);
        if self.is_not_following {
            // One good reading may be chance.
            let follows_again = progress == Progress::Met
                || self.campaign.recent().is_some_and(|(command, reference)| {
                    self.learner.agrees(command, reference, RECENT)
                });
            if !follows_again {
                return NOT_FOLLOWING;
            }
            self.is_not_following = false;
        }
        if progress == Progress::NotFollowing {
            self.is_not_following = true;
            self.give_up();
            return NOT_FOLLOWING;
        }
        if !self.learner.learn(command, reference) {
            self.unexpected += 1;
            if self.config.window * self.unexpected < self.config.relearn_time {
                return MatchState::Frozen(FreezeReason::ReferenceUnexpected);
            }
            self.learner.relearn(command, reference);
            // What was read before the change says nothing about following now.
            self.campaign.keep_last(self.unexpected as usize);
        }
        self.unexpected = 0;
        if progress == Progress::Met {
            self.proven = self.learner.clone();
        }
        MatchState::Tracking
    }

    /// Goes back to what was learned while the target was met.
    fn give_up(&mut self) {
        self.learner = self.proven.clone();
        self.campaign.clear();
        self.unexpected = 0;
    }

    fn correction_limit(&self, target: f64) -> f64 {
        let share = self.config.max_correction_share * target.max(0.0);
        self.config.max_correction.min(share)
    }

    /// Moves the correction towards what was learned. `is_step` means that the
    /// target jumps: the correction for the new power is then right at once.
    fn correct(&mut self, target: Watts, is_step: bool, step: Duration) {
        if self.matching != Matching::On {
            self.correction = 0.0;
            return;
        }
        let target = target.as_f64();
        let limit = self.correction_limit(target);
        let learned = (self.learner.estimate().command_for(target) - target).clamp(-limit, limit);
        if is_step {
            self.correction = learned;
        } else {
            let change = self.config.max_correction_rate * step.as_secs_f64();
            self.correction += (learned - self.correction).clamp(-change, change);
        }
    }

    fn command(
        &self,
        demand: Demand,
        start: f64,
        is_new_segment: bool,
        target_moved: bool,
        now: Instant,
    ) -> Command {
        let config = &self.config;
        let highest = config.max_command.min(demand.max_power).as_f64().max(0.0);
        let wanted = ((demand.target.as_f64() + self.correction) * self.easing * start)
            .max(config.min_command.as_f64())
            .min(highest);
        let Told::Power(told, told_at) = self.told else {
            return Command::SetPower(Watts::rounded(wanted));
        };
        let last = told.as_f64();
        // A rider in trouble must be relieved now, whatever the limits for
        // comfort.
        let is_giving_way = self.easing < 1.0 && wanted < last;
        let command = if is_new_segment || is_giving_way {
            Watts::rounded(wanted)
        } else if elapsed(told_at, now) < config.command_interval {
            return Command::Hold;
        } else if start < 1.0 || self.is_starting {
            // The ramp is its own limit, up to its end.
            Watts::rounded(wanted)
        } else {
            let limit = config.max_command_step;
            Watts::rounded(last + (wanted - last).clamp(-limit, limit))
        };
        let change = (command.as_f64() - last).abs();
        let is_worth_it = is_new_segment || target_moved || change >= config.min_command_change;
        if change > 0.0 && is_worth_it {
            Command::SetPower(command)
        } else {
            Command::Hold
        }
    }

    fn decision(&self, command: Command, state: MatchState, now: Instant) -> Decision {
        let share = self
            .demand
            .map_or(1.0, |demand| self.start_share(demand.target, now));
        Decision {
            command,
            diagnostics: Diagnostics {
                state,
                cadence: self.cadence(now),
                target: self.demand.map(|demand| demand.target),
                command_average: self.comparison.map(|c| c.command),
                reference_average: self.comparison.map(|c| c.reference),
                trainer_average: self.comparison.and_then(|c| c.trainer),
                calibration: self.learner.estimate(),
                uncertainty: self.learner.uncertainty_at(
                    self.demand
                        .map_or(0.0, |demand| demand.target.as_f64())
                        .max(0.0),
                ),
                response_time: self.response.measured(),
                correction: self.correction,
                easing: self.easing * share,
                commanded: match self.told {
                    Told::Power(watts, _) => Some(watts),
                    Told::Unknown | Told::Released => None,
                },
            },
        }
    }
}

#[cfg(test)]
mod tests;
