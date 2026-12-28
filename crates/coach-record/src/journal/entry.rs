//! The lines of a journal after the header.

use coach_core::units::Instant;
use serde::{Deserialize, Serialize};

use super::header::{Capability, DeviceRecord};
use super::race::{RaceEventRecord, RacePlaceRecord, RaceRankRecord};

/// One line of a journal.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    /// Session time in milliseconds.
    #[serde(rename = "t", with = "millis")]
    pub at: Instant,
    /// What happened.
    #[serde(flatten)]
    pub body: Body,
}

impl Entry {
    /// An entry at `at`.
    #[must_use]
    pub fn new(at: Instant, body: Body) -> Self {
        Self { at, body }
    }
}

mod millis {
    use coach_core::units::Instant;
    use serde::{Deserialize, Deserializer, Serializer};

    pub(super) fn serialize<S: Serializer>(at: &Instant, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_u64(at.0)
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Instant, D::Error> {
        u64::deserialize(d).map(Instant)
    }
}

/// What an [`Entry`] records. New kinds may be added at any time: a reader that
/// does not know one sees [`Body::Unknown`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "k", rename_all = "snake_case")]
pub enum Body {
    /// Instantaneous power.
    Power {
        /// Device.
        src: u32,
        /// Watts.
        w: i16,
    },
    /// Left/right split.
    Balance {
        /// Device.
        src: u32,
        /// Share of `leg`, in percent.
        percent: f32,
        /// The leg it refers to.
        leg: Leg,
    },
    /// Cadence.
    Cadence {
        /// Device.
        src: u32,
        /// Revolutions per minute.
        rpm: f32,
    },
    /// Heart rate.
    HeartRate {
        /// Device.
        src: u32,
        /// Beats per minute.
        bpm: u16,
    },
    /// Beat-to-beat intervals.
    Rr {
        /// Device.
        src: u32,
        /// Milliseconds, oldest first.
        ms: Vec<f32>,
    },
    /// Speed reported by a device.
    Speed {
        /// Device.
        src: u32,
        /// Metres per second.
        mps: f32,
    },
    /// Temperature.
    Temperature {
        /// Device.
        src: u32,
        /// Degrees Celsius.
        c: f32,
    },
    /// The ride starts.
    Start,
    /// The timer stops.
    Pause {
        /// Why.
        reason: PauseCause,
    },
    /// The timer runs again.
    Resume,
    /// A workout step begins.
    StepStarted {
        /// Index in the workout.
        step: usize,
    },
    /// A lap ends.
    Lap {
        /// Position among the laps, from 0.
        index: usize,
        /// Index of its step.
        step: usize,
        /// Time ridden according to the engine.
        timer_ms: u64,
        /// Time including pauses according to the engine.
        elapsed_ms: u64,
        /// How it ended.
        end: LapEndCause,
    },
    /// The intensity adjustment changed.
    Intensity {
        /// Percent of the plan.
        percent: u16,
    },
    /// The current step was made longer.
    StepExtended {
        /// By this much.
        ms: u64,
    },
    /// The ride is over.
    Finished {
        /// How.
        reason: FinishCause,
    },
    /// The target from this moment on.
    Target(Setpoint),
    /// A command sent to the trainer.
    Command(TrainerCommand),
    /// What became of a command. One without an answer was overtaken by a later
    /// one.
    Answer(AnswerRecord),
    /// Control over the trainer was lost or put back, other than by a command.
    Control {
        /// Device.
        src: u32,
        /// What happened.
        state: ControlState,
        /// How it was released, or why it could not be put back.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        detail: Option<String>,
    },
    /// The power-match controller's view.
    Controller(ControllerRecord),
    /// Free-form diagnostics: a failed command, a protocol error.
    Diagnostic {
        /// What.
        message: String,
    },
    /// A device joined, or its description or roles changed.
    Device(DeviceRecord),
    /// Another device is the power reference from now on.
    Reference {
        /// Device.
        src: u32,
        /// Why.
        reason: ReferenceReason,
    },
    /// The state of a device's link changed.
    Link {
        /// Device.
        src: u32,
        /// New state.
        state: LinkStatus,
        /// The quantity concerned, for stale and resumed.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        capability: Option<Capability>,
    },
    /// Where on the course the rider is.
    Position(PositionRecord),
    /// How fast and how far the simulated bicycle is on the flat road that a
    /// ride without a course goes along.
    Travel(TravelRecord),
    /// The computer slept: session time goes on by this much from here to the
    /// next entry.
    Suspended {
        /// For how long.
        ms: u64,
    },
    /// A note.
    Marker {
        /// Its text.
        text: String,
    },
    /// The rider turned the matching of trainer and power reference on or off.
    Matching {
        /// Whether it is on from now on.
        on: bool,
    },
    /// The virtual gear from this moment on.
    Gear(GearRecord),
    /// A comparison of the power meter with what the road of a virtual gear should take.
    GearTrim(GearTrimRecord),
    /// How the wheel of the trainer answered the legs, with virtual gears: the most that its flywheel can
    /// weigh. Written when a ride has shown less than it had before; one that has shown nothing has none.
    Flywheel(FlywheelRecord),
    /// The race is ridden at this power from a time on, until the next entry of this kind:
    /// exactly what was put into it. Before the first it is none.
    RacePower {
        /// Riding time, pauses left out. A little before the entry itself, which is written
        /// when the time that follows has been ridden.
        from_ms: u64,
        /// Watts.
        w: i16,
    },
    /// Something happened in the race.
    RaceEvent(RaceEventRecord),
    /// Where the person is among the others, once a second.
    RacePlace(RacePlaceRecord),
    /// How the race stood when the ride was ended, the first one first.
    RaceResult {
        /// Every rider.
        riders: Vec<RaceRankRecord>,
    },
    /// A kind written by a newer version. Never written.
    #[serde(other)]
    Unknown,
}

impl Body {
    /// Whether every number in it can be written as JSON.
    pub(crate) fn is_finite(&self) -> bool {
        let all = |values: &[Option<f64>]| values.iter().flatten().all(|v| v.is_finite());
        match self {
            Self::Balance { percent, .. } => percent.is_finite(),
            Self::Cadence { rpm, .. } => rpm.is_finite(),
            Self::Rr { ms, .. } => ms.iter().all(|v| v.is_finite()),
            Self::Speed { mps, .. } => mps.is_finite(),
            Self::Temperature { c, .. } => c.is_finite(),
            Self::Command(command) | Self::Answer(AnswerRecord { command, .. }) => {
                command.is_finite()
            }
            Self::Target(Setpoint::Slope { percent } | Setpoint::Level { percent }) => {
                percent.is_finite()
            }
            Self::Controller(c) => all(&[
                c.command_average,
                c.reference_average,
                c.trainer_average,
                c.uncertainty_w,
                c.cadence_rpm.map(f64::from),
                c.gain,
                c.offset_w,
                Some(c.correction),
                Some(c.easing),
            ]),
            Self::Position(p) => all(&[
                Some(p.distance_m),
                Some(p.altitude_m),
                Some(f64::from(p.gradient_pct)),
                p.lat,
                p.lon,
                p.speed_mps.map(f64::from),
            ]),
            Self::GearTrim(t) => all(&[
                Some(t.expected_w),
                Some(t.measured_w),
                Some(t.trim),
                Some(t.applied),
                Some(t.development_m),
            ]),
            Self::Flywheel(shown) => shown.at_most_kg.is_finite(),
            Self::Travel(t) => t.distance_m.is_finite() && t.speed_mps.is_finite(),
            Self::RaceEvent(event) => event.is_finite(),
            Self::RacePlace(place) => place.is_finite(),
            Self::RaceResult { riders } => riders.iter().all(RaceRankRecord::is_finite),
            _ => true,
        }
    }
}

/// A virtual gear.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct GearRecord {
    /// Teeth of the chainring.
    pub front: u8,
    /// Teeth of the sprocket.
    pub rear: u8,
    /// Who decides on the gear.
    pub mode: ShiftMode,
    /// Why it is written now.
    pub reason: GearReason,
}

/// Who decides on the gear.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShiftMode {
    /// The rider, chainring and sprocket apart.
    Manual,
    /// The rider, through one sequence. The first rides with gears also knew
    /// `automatic`, on the same sequence.
    #[serde(alias = "automatic")]
    Synchro,
}

/// Why a gear is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GearReason {
    /// The bicycle set off in it.
    Start,
    /// The rider shifted.
    Rider,
    /// Another mode was chosen.
    Mode,
    /// Something else: the app itself, in the first rides with gears. Not written any
    /// more.
    #[serde(other)]
    Other,
}

/// How the trainer compares with the road of a virtual gear.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct GearTrimRecord {
    /// Average power that the road told to the trainer should take, in watts.
    pub expected_w: f64,
    /// Average power measured, without what went into the flywheel.
    pub measured_w: f64,
    /// What the forces of the road are to be multiplied by for this trainer, as learned.
    pub trim: f64,
    /// What they are multiplied by now.
    pub applied: f64,
    /// Metres the trainer's wheel goes in a turn of the cranks, as measured.
    pub development_m: f64,
}

/// What a ride has shown of a trainer's flywheel.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FlywheelRecord {
    /// The trainer.
    pub src: u32,
    /// Whose power said so. What a meter shows wrong makes the wheel lighter or heavier for this meter only.
    pub meter: u32,
    /// The most that it can weigh, in kg, felt as a mass at the speed of the wheel.
    pub at_most_kg: f64,
}

/// Which leg a balance refers to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Leg {
    /// Left.
    Left,
    /// Right.
    Right,
    /// The sensor does not say.
    Unknown,
}

/// Why the timer stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PauseCause {
    /// The rider asked.
    User,
    /// The rider stopped pedalling.
    Auto,
}

/// How a lap ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LapEndCause {
    /// Its step was ridden to the end.
    Completed,
    /// Skipped.
    Skipped,
    /// Restarted or went back.
    Abandoned,
    /// The ride was stopped.
    Stopped,
}

/// How the ride ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FinishCause {
    /// The workout was ridden to the end.
    Completed,
    /// The rider stopped.
    Stopped,
    /// The app did not finish it; added by crash recovery.
    Recovered,
}

/// The target in force.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum Setpoint {
    /// ERG at this power.
    Erg {
        /// Watts.
        watts: i16,
    },
    /// ERG off, or the road of a course.
    FreeRide,
    /// A road of this gradient.
    Slope {
        /// Percent.
        percent: f32,
    },
    /// The brake at a fixed level.
    Level {
        /// Percent of what the trainer can do.
        percent: f32,
    },
    /// No target: paused or not running.
    None,
}

/// A command to the trainer.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum TrainerCommand {
    /// ERG target.
    TargetPower {
        /// Watts.
        watts: i16,
    },
    /// ERG off.
    ErgOff,
    /// Simulated road. In a virtual gear it is that of the gear, not the one ridden on.
    Gradient {
        /// Gradient in percent.
        percent: f32,
        /// Coefficient of rolling resistance.
        #[serde(default)]
        rolling: f32,
        /// Wind resistance coefficient in kg/m.
        #[serde(default)]
        wind: f32,
    },
    /// The brake at a fixed level.
    Level {
        /// Percent of what the trainer can do.
        percent: f32,
    },
}

impl TrainerCommand {
    fn is_finite(&self) -> bool {
        match self {
            Self::TargetPower { .. } | Self::ErgOff => true,
            Self::Gradient {
                percent,
                rolling,
                wind,
            } => percent.is_finite() && rolling.is_finite() && wind.is_finite(),
            Self::Level { percent } => percent.is_finite(),
        }
    }
}

/// What became of a command to the trainer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnswerRecord {
    /// The command.
    #[serde(flatten)]
    pub command: TrainerCommand,
    /// Its outcome.
    pub result: AnswerResult,
    /// For ERG off: the way the trainer accepted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub how: Option<String>,
    /// Why it failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// How many commands in a row have failed, this one included.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count: Option<u32>,
}

/// The outcome of a command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnswerResult {
    /// The trainer accepted it.
    Done,
    /// The trainer is not connected; it is told when it is back.
    Kept,
    /// The trainer refused it, or did not answer.
    Failed,
}

/// What happened to the control over the trainer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ControlState {
    /// The trainer took it away.
    Lost,
    /// Control and target were put back.
    Restored,
    /// The trainer was released as soon as it was back.
    Released,
    /// Putting them back failed.
    NotRestored,
}

/// The power-match controller's state at one update.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ControllerRecord {
    /// What the matching is doing:
    /// [`MatchState::name`](coach_core::control::MatchState::name). Rides before
    /// the pedals closed the loop also have names that no longer exist.
    pub state: String,
    /// Target asked for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<i16>,
    /// Command in force during the last comparison, averaged. Absent in rides
    /// before the pedals closed the loop.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command_average: Option<f64>,
    /// Reference power averaged over the last comparison.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference_average: Option<f64>,
    /// What the trainer reported meanwhile. Not used by the matching.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trainer_average: Option<f64>,
    /// Cadence the controller relied on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cadence_rpm: Option<f32>,
    /// Learned reading of the reference per watt of command. Where
    /// `command_average` is absent: per watt of the trainer's own reading.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gain: Option<f64>,
    /// Learned constant part of the reference's reading, watts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offset_w: Option<f64>,
    /// Standard deviation of what the two say at the target, watts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uncertainty_w: Option<f64>,
    /// Measured time from a step of the command to the reference showing it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub response_ms: Option<u64>,
    /// Watts added to the target.
    pub correction: f64,
    /// Share of the corrected target asked for.
    pub easing: f64,
    /// Command in force at the trainer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commanded: Option<i16>,
}

/// Why the power reference changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReferenceReason {
    /// The rider chose it.
    User,
    /// The previous one was lost.
    Fallback,
    /// The lost one is back.
    Restored,
}

/// The state of a device's link.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkStatus {
    /// Connected, or connected again.
    Connected,
    /// Disconnected.
    Lost,
    /// A quantity stopped arriving.
    Stale,
    /// It arrives again.
    Resumed,
}

/// Speed and distance without a course.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TravelRecord {
    /// Distance covered, in metres.
    pub distance_m: f64,
    /// Simulated speed in metres per second.
    pub speed_mps: f32,
}

/// The position on a course.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PositionRecord {
    /// Distance covered, in metres.
    pub distance_m: f64,
    /// Altitude in metres.
    pub altitude_m: f64,
    /// Road gradient in percent.
    pub gradient_pct: f32,
    /// Latitude in degrees.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lat: Option<f64>,
    /// Longitude in degrees.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lon: Option<f64>,
    /// Simulated speed in metres per second.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speed_mps: Option<f32>,
}
