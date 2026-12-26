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
//! 3. the pedals still follow the command. If they do not, the trainer is at a
//!    limit or the meter is wrong: what was learned since the target was last met
//!    is dropped. Healthy meters that differ by much can look the same, so the
//!    correction is changed a little after a while, to see whether they follow.
//!
//! What a changing cadence puts into the flywheel, or takes out of it, is
//! allowed for. A reading out of line with what was learned counts for less, and
//! in full once a minute of readings leans to the same side.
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
//!
//! Within a step the load rises by limited steps, counted from the least that the
//! trainer may be holding: what it is known to have
//! [taken](PowerMatch::command_taken), or less if less was asked for since. So
//! nothing that fails, hangs in the link or is answered late ends in a jump.

use core::time::Duration;

use super::calibration::{Calibration, Learned, Learner};
use super::campaign::{Campaign, JUDGED, Progress, RECENT, SURE, enough, is_against_following};
use super::command_log::CommandLog;
use super::config::{ConfigError, PowerMatchConfig};
use super::demand::Demand;
use super::response::ResponseTime;
use super::window::{CadenceFrom, Comparison, Window};
use crate::rise::{A_SECOND, AT_ONCE};
use crate::units::{Instant, Rpm, Watts};
use crate::workout::CadenceTarget;

/// Longest time one update may account for. After a stall the correction goes
/// on from where it was instead of leaping.
const MAX_UPDATE_STEP: Duration = Duration::from_secs(2);

/// The growth of the load at the start is given in steps of a second or so. A
/// command that takes longer does not make the next one larger than this.
const LONGEST_START_STEP: Duration = Duration::from_millis(1250);

/// How long a single slow turn is not believed if no other sample follows.
const SLOW_TURN: Duration = Duration::from_millis(1500);

/// Windows in a row in which the reference read zero now and then, although the
/// cranks turned, before it is taken to be broken: 30 s of 5 s.
const INTERRUPTED_FOR: u32 = 6;

/// Change of the correction, in watts, that shows whether the reference follows.
/// Enough to tell within half a minute or so, too little to trouble the rider.
const TRIAL: f64 = 10.0;
/// Comparisons after which a trial that shows nothing ends: 2 min of 5 s.
const LONGEST_TRIAL: u32 = 24;

/// How far the correction may move, in watts, from where the target was last met
/// before the reference has shown that it follows, and how far at the start. Healthy
/// meters mostly stay within it; a trainer that is a little short would otherwise be
/// told more and more, as long as the scatter hides that nothing comes of it.
const UNSHOWN: f64 = 12.0;

/// The wait before trying again whether the reference follows is doubled each
/// time in vain, up to this many times the first.
const LONGEST_WAIT: u32 = 8;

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
    /// The reference read zero for a part of the last average: the rider coasted,
    /// or the meter drops out.
    Interrupted,
    /// The averages are not complete yet.
    Collecting,
    /// The pedals do not follow what the trainer is told, or not enough: it is at
    /// the lowest or highest power it can hold at this speed, or does not obey, or
    /// the meter is stuck or reads far too much. It is tried again after a while,
    /// and this stays until the target is met.
    TrainerNotFollowing,
    /// The pedals read something else than before for the same command. It counts
    /// for little; if it lasts, it is learned anew.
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
            Self::Frozen(FreezeReason::Interrupted) => "frozen_interrupted",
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

/// Why the rider is told that the reference does not follow. That the correction is given
/// back is no reason yet: see [`PowerMatch::is_worth_more`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Alarm {
    /// Two comparisons in a row further from the target than any healthy meters are.
    FarOff,
    /// A hundred to one that it stays where it is whatever the command.
    Odds,
}

/// Whether the reference follows the command: what the correction goes by.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Following {
    Yes,
    /// It did not. Nothing is learned for `wait` comparisons, of which there have
    /// been `waited`.
    No {
        waited: u32,
        wait: u32,
    },
    /// The correction is changed by `by` watts to see whether it does, for
    /// `tried` comparisons so far, after a wait of `waited`.
    Trying {
        by: f64,
        tried: u32,
        waited: u32,
    },
}

/// On which side a reading is further from the command than healthy devices can
/// be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Beyond {
    Below,
    Above,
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
    /// As it was when the reference last read the target; until it has, the assumption
    /// that the meters agree.
    proven: Learner,
    /// How far the correction may be from where it was then: [`UNSHOWN`], and as
    /// much again each time the reference has shown that it follows.
    leeway: f64,
    /// Comparisons for which it has been held there.
    held: u32,
    campaign: Campaign,
    /// Why the rider is told that the reference does not follow, if he is.
    alarm: Option<Alarm>,
    response: ResponseTime,
    /// The comparison in progress.
    window: Option<Window>,
    /// The last complete comparison.
    comparison: Option<Comparison>,
    /// The last one that says something about the reference.
    usable: Option<Comparison>,
    /// Windows in a row in which the reference read zero now and then.
    interrupted: u32,
    /// What came of it.
    verdict: MatchState,
    /// Nothing has been compared yet since the last large change of target.
    is_first_since_step: bool,
    /// The reference reads too little to be followed, or drops out. While
    /// `following` says that it does not.
    is_implausible: bool,
    /// Which of the last two usable comparisons were beyond what is plausible,
    /// the latest first.
    beyond: [Option<Beyond>; 2],
    following: Following,
    /// Samples received before this moment are not representative.
    settled_at: Instant,

    trainer_power: Received<Watts>,
    reference_power: Received<Watts>,
    reference_cadence: Received<Rpm>,
    trainer_cadence: Received<Rpm>,
    /// The cadence of the reference before the last.
    cadence_before: Received<Rpm>,
    /// The trainer has shown a cadence above zero: some have the field and no sensor.
    trainer_counts: bool,

    easing: f64,
    onset: Onset,
    is_trainer_lost: bool,
    /// The last command was still part of the start.
    is_starting: bool,
    correction: f64,
    demand: Option<Demand>,
    updated_at: Option<Instant>,
    told: Told,
    /// The last power asked for, taken by the trainer or not; `None` once it was
    /// released.
    asked: Option<Watts>,
    /// The least the trainer may be holding: of the last power that it is known to
    /// have taken and all that were asked for since, the lowest.
    least_held: Option<Watts>,
    /// The corrected target before easing and the growth at a start: what the
    /// trainer would be told once the load is there.
    full: f64,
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
const CHECKING: MatchState = MatchState::Frozen(FreezeReason::ReferenceUnexpected);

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
            leeway: UNSHOWN,
            held: 0,
            learner,
            campaign: Campaign::default(),
            alarm: None,
            response: ResponseTime::default(),
            window: None,
            comparison: None,
            usable: None,
            interrupted: 0,
            verdict: COLLECTING,
            is_first_since_step: true,
            is_implausible: false,
            beyond: [None; 2],
            following: Following::Yes,
            settled_at: Instant::default(),
            trainer_power: None,
            reference_power: None,
            reference_cadence: None,
            trainer_cadence: None,
            cadence_before: None,
            trainer_counts: false,
            easing: 1.0,
            onset: Onset::Waiting,
            is_trainer_lost: false,
            is_starting: false,
            correction: 0.0,
            demand: None,
            updated_at: None,
            told: Told::Unknown,
            asked: None,
            least_held: None,
            full: 0.0,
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
        self.cadence_before = None;
        self.is_implausible = false;
        self.beyond = [None; 2];
        self.following = Following::Yes;
        self.alarm = None;
        self.comparison = None;
        self.usable = None;
        self.interrupted = 0;
        self.response = ResponseTime::default();
        self.campaign.clear();
        self.discard_window();
    }

    /// Forgets what the trainer was told, so that the next update tells it
    /// again, a release included. Call it when a command failed or the trainer
    /// reconnected. The load goes on from the last power that was
    /// [taken](Self::command_taken).
    pub fn forget_command(&mut self) {
        self.told = Told::Unknown;
    }

    /// The trainer is gone, or back. Nobody knows what load it has kept, and it is
    /// told the last command as soon as it is back. So that command is a light
    /// one while it is gone, and the load then grows as at a start.
    pub fn set_trainer_lost(&mut self, is_lost: bool) {
        if self.is_trainer_lost == is_lost {
            return;
        }
        self.is_trainer_lost = is_lost;
        self.onset = Onset::Waiting;
        self.response.cancel();
        // A release stands: the trainer's control sees to it.
        if matches!(self.told, Told::Power(..)) {
            self.told = Told::Unknown;
        }
        self.asked = None;
        self.least_held = None;
    }

    /// The trainer has taken a command. Call it for each one: within a step the
    /// load rises only from what the trainer is known to hold, or a link that is
    /// stuck for some seconds would end in a jump.
    pub fn command_taken(&mut self, watts: Watts) {
        let Some(asked) = self.asked else {
            return;
        };
        self.least_held = Some(if watts == asked {
            watts
        } else {
            // An answer to an earlier command: a later one may have arrived too.
            self.least_held.map_or(watts, |least| least.min(watts))
        });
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
        self.cadence_before = self.reference_cadence.replace((cadence, at));
    }

    /// Takes a cadence sample of the trainer, used while the reference reports
    /// none.
    pub fn trainer_cadence(&mut self, cadence: Rpm, at: Instant) {
        self.trainer_cadence = Some((cadence, at));
        self.trainer_counts |= cadence.0 > 0.0;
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
            self.interrupted = 0;
            let command = if self.told == Told::Released {
                Command::Hold
            } else {
                self.told = Told::Released;
                self.asked = None;
                self.least_held = None;
                Command::Release
            };
            return self.decision(command, MatchState::Idle, now);
        };

        self.easing = self.easing(demand.cadence, now);
        let may_grow = !self.is_trainer_lost && self.do_cranks_turn(now);
        if self.onset == Onset::Waiting && may_grow {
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
            self.following = Following::Yes;
            let before = previous.map(|previous| previous.target.as_f64());
            if before.is_some_and(|target| self.is_in_vain(target)) {
                // What was learned from a trainer that is short of the target
                // does not hold for the next one.
                self.give_up();
            }
        }
        // While the legs or the trainer are catching up, the reference says nothing about
        // the calibration. And what was read before says nothing about the trainer
        // afterwards: it may have been switched off and on, or the pedals zeroed, for
        // which the legs must rest. Only what was learned is kept, and corrected if it
        // no longer holds.
        let is_interrupted = !self.is_loaded() || self.easing < 1.0 || start < 1.0;
        if is_interrupted || self.is_reference_lost(now) {
            // Verdicts on one reading before and one after. A step of the workout is no
            // interruption: there they show whether the trainer has taken it. When the
            // reference is silent for a while the odds are kept. They rest on many
            // readings, and a radio link that fails now and then would otherwise hide a
            // trainer at its limit for good.
            self.usable = None;
            self.beyond = [None; 2];
        }
        if is_step || is_interrupted {
            self.discard_window();
            self.campaign.clear();
            // It counts the comparisons that were just dropped.
            self.held = 0;
            self.is_first_since_step |= is_step;
            self.settled_at = later(now, self.settle_time());
        }
        let state = self.compare(demand.target, now);
        self.correct(demand.target, is_step || is_new_segment, step);

        let full = self.full(demand);
        // What the workout itself adds comes at once, with the load that is there.
        let planned = is_new_segment.then_some(full - self.full);
        self.full = full;
        let command = self.command(start, planned, target_change > 0.0, now);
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
        self.asked = Some(watts);
        // It may arrive although nothing is heard of it.
        self.least_held = self.least_held.map(|least| least.min(watts));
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
        self.cadence_from(now).map(|(_, cadence)| cadence)
    }

    /// The cadence to rely on, and whose it is.
    fn cadence_from(&self, now: Instant) -> Option<(CadenceFrom, Rpm)> {
        let recent = |received: Received<Rpm>| {
            received
                .filter(|&(_, at)| elapsed(at, now) <= self.config.sample_timeout)
                .map(|(cadence, _)| cadence)
        };
        let reference = recent(self.reference_cadence).map(|c| (CadenceFrom::Reference, c));
        reference.or_else(|| recent(self.trainer_cadence).map(|c| (CadenceFrom::Trainer, c)))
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

    /// How long the load takes to the target when ERG is taken up, in seconds: no less than any
    /// load may take that legs did not have ([`crate::rise`]).
    fn ramp(&self, target: f64) -> f64 {
        let bounded = (target - self.config.start_power) / A_SECOND;
        self.config.start_ramp.as_secs_f64().max(bounded)
    }

    /// Share of the target to ask for since ERG was taken up.
    fn start_share(&self, target: Watts, now: Instant) -> f64 {
        let start = (self.config.start_power / target.as_f64().max(1.0)).min(1.0);
        match self.onset {
            Onset::Waiting => start,
            Onset::Since(since) => {
                let ramp = self.ramp(target.as_f64());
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
        let Some((from, cadence)) = self.cadence_from(now) else {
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
        } else if from == CadenceFrom::Reference && self.is_one_slow_turn(low, now) {
            self.easing
        } else {
            // `max` also turns NaN into zero.
            f64::from((cadence.0 / low).max(0.0)).powi(2)
        }
    }

    /// Whether the reference says for the first time that the legs turn slower than
    /// `low`, and nothing else does. A turn with a short coast in it reads so, although
    /// the legs go on as before. The next sample tells, a second later or so.
    fn is_one_slow_turn(&self, low: f32, now: Instant) -> bool {
        let is_slow = |cadence: Rpm| cadence.0 < low;
        // A turn before a stop says nothing about the first one after it.
        let is_first = self.cadence_before.zip(self.reference_cadence).is_some_and(
            |((before, then), (_, at))| {
                !is_slow(before) && elapsed(then, at) <= self.config.sample_timeout
            },
        );
        let is_new = self
            .reference_cadence
            .is_some_and(|(cadence, at)| cadence.0 > 0.0 && elapsed(at, now) < SLOW_TURN);
        let agrees = self.trainer_counts
            && self.trainer_cadence.is_some_and(|(cadence, at)| {
                is_slow(cadence) && elapsed(at, now) <= self.config.sample_timeout
            });
        is_first && is_new && !agrees
    }

    /// Whether the trainer is there and holds a load that it was told. It does not after
    /// a pause, when it was released, and nobody knows what one held that has to be told
    /// again.
    fn is_loaded(&self) -> bool {
        matches!(self.told, Told::Power(..)) && !self.is_trainer_lost
    }

    fn is_reference_lost(&self, now: Instant) -> bool {
        self.reference_power
            .is_none_or(|(_, at)| elapsed(at, now) > self.config.sample_timeout)
    }

    /// Compares the reference with the command when that can be done, and says
    /// what the matching is doing.
    fn compare(&mut self, target: Watts, now: Instant) -> MatchState {
        if self.matching != Matching::On {
            return MatchState::PassThrough;
        }
        if self.is_reference_lost(now) {
            self.discard_window();
            return MatchState::ReferenceLost;
        }
        if self.easing < 1.0 {
            // The rider really stops now and then.
            self.interrupted = 0;
            return MatchState::Frozen(FreezeReason::LowCadence);
        }
        if now < self.settled_at {
            return MatchState::Frozen(FreezeReason::Settling);
        }
        self.advance_window(target, now);
        if self.is_implausible {
            MatchState::ReferenceImplausible
        } else if self.following == Following::Yes {
            self.verdict
        } else if self.alarm.is_some() {
            NOT_FOLLOWING
        } else {
            CHECKING
        }
    }

    fn advance_window(&mut self, target: Watts, now: Instant) {
        let cadence = self.cadence_from(now).map(|(from, rpm)| (from, rpm.0));
        let window = self.window.get_or_insert(Window::starting(now, cadence));
        if window.cadence_from != cadence.map(|(from, _)| from) {
            *window = Window::starting(now, cadence);
        }
        if let Some((_, rpm)) = cadence {
            window.cadence(rpm);
        }
        if elapsed(window.started_at, now) < self.config.window {
            return;
        }
        let window = *window;
        self.window = Some(Window::starting(now, cadence));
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
            kinetic: window.kinetic_power(now),
            trainer: window.trainer_average(),
        };
        self.comparison = Some(comparison);
        self.verdict = if window.is_interrupted() {
            self.interrupted += 1;
            if self.interrupted >= INTERRUPTED_FOR {
                self.is_implausible = true;
                self.stop_following();
            }
            MatchState::Frozen(FreezeReason::Interrupted)
        } else if window.cadence_range() > self.config.cadence_range {
            MatchState::Frozen(FreezeReason::UnsteadyCadence)
        } else {
            self.interrupted = 0;
            let before = self.usable.replace(comparison);
            let verdict = self.judge(comparison, before);
            if self.following == Following::Yes {
                self.alarm = None;
            } else if self.alarm.is_none()
                && self.campaign.is_surely_unanswered(self.learner.noise())
            {
                self.alarm = Some(Alarm::Odds);
            }
            verdict
        };
    }

    /// Learns from a comparison unless there is a reason not to.
    fn judge(&mut self, comparison: Comparison, before: Option<Comparison>) -> MatchState {
        let reading = comparison.reading();
        let steady = |comparison: Comparison| Comparison {
            reference: self.learner.steady(comparison.reading()),
            ..comparison
        };
        let (comparison, before) = (steady(comparison), before.map(steady));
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
        let beyond = if reference < command.min(target) - plausible {
            Some(Beyond::Below)
        } else if reference > command.max(target) + plausible {
            Some(Beyond::Above)
        } else {
            None
        };
        // One alone may be the flywheel in a gear just shifted to; that changes
        // sides with the cadence.
        let is_sure = beyond.is_some() && self.beyond.contains(&beyond);
        self.beyond = [beyond, self.beyond[0]];
        // A step of the workout moves the command by so much that the first comparison
        // after it can be enough.
        let has_not_moved = before.filter(|_| is_first).is_some_and(|before| {
            is_against_following([before, comparison].iter(), self.learner.noise())
        });
        if is_sure || has_not_moved {
            self.is_implausible = beyond == Some(Beyond::Below);
            self.alarm = Some(if is_sure { Alarm::FarOff } else { Alarm::Odds });
            return self.stop_following();
        }
        if beyond.is_some() {
            return CHECKING;
        }
        let progress = self.campaign.add(comparison, self.learner.noise());
        if progress == Progress::NotFollowing {
            self.alarm = Some(Alarm::Odds);
            return self.stop_following();
        }
        if self.following != Following::Yes && !self.follows_again(progress) {
            return NOT_FOLLOWING;
        }
        self.is_implausible = false;
        let learned = self.learner.learn(reading);
        if learned == Learned::Anew {
            // What was read before the change says nothing about following now.
            self.campaign.keep_last(self.config.persistence());
        }
        let noise = self.learner.noise();
        if self.campaign.is_surely_met(target, noise) {
            self.proven = self.learner.clone();
            self.leeway = UNSHOWN;
            self.held = 0;
        } else if self.correction_wanted(target).abs() >= self.leeway {
            self.held += 1;
            match self.is_worth_more() {
                Some(true) => {
                    self.leeway += UNSHOWN;
                    self.held = 0;
                }
                Some(false) => return self.stop_following(),
                None => {}
            }
        }
        if learned == Learned::Surprising {
            CHECKING
        } else {
            MatchState::Tracking
        }
    }

    /// Whether the correction may go further than where it is held, by the better
    /// guess after a while.
    ///
    /// At odds little better than even it is given back, and no more than that: it costs
    /// little when the guess was wrong, and the rider is told nothing. But the command
    /// then moves by all of the correction, and whether the reference moves too soon
    /// settles the matter, one way or the other.
    ///
    /// If the command has hardly moved since the last step there is nothing to guess
    /// from, and waiting brings nothing: only going further shows whether the reference
    /// follows.
    fn is_worth_more(&self) -> Option<bool> {
        let noise = self.learner.noise();
        let held = self.held as usize;
        match self.campaign.odds_against(noise) {
            Some(odds) => {
                let is_over = held >= enough(noise).min(LONGEST_TRIAL as usize);
                (odds.abs() >= SURE || is_over).then_some(odds < 0.0)
            }
            None => (held >= JUDGED).then_some(true),
        }
    }

    /// Whether the correction has moved towards `target` since it was last met,
    /// and nothing came of it.
    fn is_in_vain(&self, target: f64) -> bool {
        let moved = self.correction_wanted(target);
        moved.abs() >= UNSHOWN * 2.0 / 3.0 && self.campaign.is_in_vain(moved, self.learner.noise())
    }

    /// How far the correction for `target` has to move, by what was learned, from
    /// where the target was last met.
    fn correction_wanted(&self, target: f64) -> f64 {
        let command = |learner: &Learner| learner.estimate().command_for(target);
        command(&self.learner) - command(&self.proven)
    }

    /// Whether the reference follows the command after all: it reads the target,
    /// or what was learned, or it moves with the command. If nothing has shown
    /// it for long enough, tries.
    fn follows_again(&mut self, progress: Progress) -> bool {
        // One good reading may be chance.
        let agrees = self
            .campaign
            .recent()
            .is_some_and(|(command, reference)| self.learner.agrees(command, reference, RECENT));
        // The command also moves when the correction is dropped.
        let is_answered = self.campaign.is_answered(self.learner.noise());
        self.following = match self.following {
            _ if progress == Progress::Met || agrees || is_answered => Following::Yes,
            Following::No { waited, wait } if waited + 1 < wait => Following::No {
                waited: waited + 1,
                wait,
            },
            Following::No { wait, .. } => {
                self.campaign.keep_last(enough(self.learner.noise()));
                Following::Trying {
                    by: TRIAL.copysign(self.campaign.recent_lack()),
                    tried: 0,
                    waited: wait,
                }
            }
            Following::Trying { tried, .. } if tried >= LONGEST_TRIAL => {
                self.stop_following();
                return false;
            }
            Following::Trying { by, tried, waited } => Following::Trying {
                by,
                tried: tried + 1,
                waited,
            },
            Following::Yes => Following::Yes,
        };
        self.following == Following::Yes
    }

    /// The reference does not follow the command, as far as can be seen.
    ///
    /// A trainer at its limit may stay there, but healthy meters that differ by
    /// much can look the same for a moment, and would then never be matched. So it
    /// is tried again: after as long as a surprise must last, then less and less
    /// often.
    fn stop_following(&mut self) -> MatchState {
        let first = self.config.persistence();
        let first = u32::try_from(first).unwrap_or(u32::MAX);
        self.following = match self.following {
            Following::Yes => Following::No {
                waited: 0,
                wait: first,
            },
            Following::Trying { waited, .. } => Following::No {
                waited: 0,
                wait: waited
                    .saturating_mul(2)
                    .min(first.saturating_mul(LONGEST_WAIT)),
            },
            // The wait is for readings that could be those of healthy devices.
            Following::No { wait, .. } => Following::No { waited: 0, wait },
        };
        self.give_up();
        NOT_FOLLOWING
    }

    /// Goes back to what was learned while the target was met.
    fn give_up(&mut self) {
        self.learner.restore_calibration(&self.proven);
        self.campaign.clear();
        self.leeway = UNSHOWN;
        self.held = 0;
    }

    fn correction_limit(&self, target: f64) -> f64 {
        let share = self.config.max_correction_share * target.max(0.0);
        self.config.max_correction.min(share)
    }

    /// Moves the correction towards what was learned. `is_step` means that the
    /// target jumps: the correction for the new power is then right at once, but
    /// for what was learned or dropped a moment before. No jump of the target can
    /// hide more than the largest step of a command.
    fn correct(&mut self, target: Watts, is_step: bool, step: Duration) {
        if self.matching != Matching::On {
            self.correction = 0.0;
            return;
        }
        let target = target.as_f64();
        let limit = self.correction_limit(target);
        let trial = match self.following {
            Following::Trying { by, .. } => by,
            Following::Yes | Following::No { .. } => 0.0,
        };
        let correction = |learner: &Learner| learner.estimate().command_for(target) - target;
        let mut learned = correction(&self.learner);
        let proven = correction(&self.proven);
        learned = learned.clamp(proven - self.leeway, proven + self.leeway);
        let learned = (learned + trial).clamp(-limit, limit);
        let change = if is_step {
            self.config.max_command_step
        } else {
            self.config.max_correction_rate * step.as_secs_f64()
        };
        // The limit follows the target, so it may cut off more than that.
        self.correction = (self.correction + (learned - self.correction).clamp(-change, change))
            .clamp(-limit, limit);
    }

    /// The corrected target, within what may be asked for at all.
    fn full(&self, demand: Demand) -> f64 {
        let highest = self.config.max_command.min(demand.max_power);
        (demand.target.as_f64() + self.correction).min(highest.as_f64().max(0.0))
    }

    /// What to tell the trainer. `planned` is what a new step adds to the load,
    /// `None` within a step.
    fn command(
        &self,
        start: f64,
        planned: Option<f64>,
        target_moved: bool,
        now: Instant,
    ) -> Command {
        let config = &self.config;
        let wanted = (self.full * self.easing * start).max(config.min_command.as_f64());
        // A rider in trouble must be relieved now, whatever the limits for
        // comfort.
        let last = self.asked.map(Watts::as_f64);
        let is_giving_way = self.easing < 1.0 && last.is_none_or(|last| wanted < last);
        let command = if is_giving_way {
            Watts::rounded(wanted)
        } else {
            self.limited(wanted, start, planned, now)
        };
        let Told::Power(told, told_at) = self.told else {
            return Command::SetPower(command);
        };
        let is_free = planned.is_some() || is_giving_way;
        if !is_free && elapsed(told_at, now) < config.command_interval {
            return Command::Hold;
        }
        let change = (command.as_f64() - told.as_f64()).abs();
        let is_worth_it = planned.is_some() || target_moved || change >= config.min_command_change;
        if change > 0.0 && is_worth_it {
            Command::SetPower(command)
        } else {
            Command::Hold
        }
    }

    /// What may be asked for of `wanted`: no more than a limited change from the
    /// least that the trainer may be holding, or what it was asked for already.
    /// Nothing limits the first power after a release.
    ///
    /// A new step may add what is planned, but no more: a load that is still
    /// growing goes on doing so. And it may take off as much as it likes.
    fn limited(&self, wanted: f64, start: f64, planned: Option<f64>, now: Instant) -> Watts {
        let Some(asked) = self.asked.map(Watts::as_f64) else {
            return Watts::rounded(wanted);
        };
        let config = &self.config;
        let is_starting = start < 1.0 || self.is_starting;
        let limit = if is_starting {
            // The growth of the load at the start is its own limit, up to its end.
            let since = match self.told {
                Told::Power(_, at) => elapsed(at, now).min(LONGEST_START_STEP),
                Told::Unknown | Told::Released => Duration::ZERO,
            };
            let pace = (self.full / self.ramp(self.full).max(1.0)).min(A_SECOND);
            let rise = (pace * since.as_secs_f64()).min(AT_ONCE);
            rise.max(config.max_command_step)
        } else {
            config.max_command_step
        };
        let rise = match planned {
            Some(planned) if !is_starting => limit.max(planned * self.easing),
            _ => limit,
        };
        let (low, high) = self.least_held.map_or((asked, asked), |least| {
            let least = least.as_f64();
            (asked.min(least - limit), asked.max(least + rise))
        });
        let low = if planned.is_some() { 0.0 } else { low };
        Watts::rounded(wanted.max(low).min(high))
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
