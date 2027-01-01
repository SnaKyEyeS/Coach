//! Commanding a trainer, whatever protocol it speaks.
//!
//! Callers only see [`TrainerControl`]. Over GATT, a protocol is a
//! [`GattControl`] with a [`ControlFactory`] that recognises it from the
//! services; another protocol (a vendor's, FE-C over Bluetooth) is one more
//! factory, not a change to the device supervisor.

mod ftms;
mod load;

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use coach_core::codec::ftms::{ResultCode, SimulationParameters, SupportedPowerRange};
use coach_core::units::Watts;

use crate::event::Reporter;
use crate::transport::{Connection, Service, TransportError};

pub use ftms::{
    DEFAULT_COMMAND_TIMEOUT, FtmsControl, RELEASE_ANSWERED_WITHIN, SETTING_ANSWERED_WITHIN,
};
pub use load::{Load, ResistanceLevel};

/// Why a command failed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ControlError {
    /// The trainer is not connected.
    #[error("the trainer is not connected")]
    NotConnected,
    /// Another app has taken the trainer. A setting is kept, and told when it is back.
    #[error("another app has the trainer")]
    Taken,
    /// The trainer does not implement the command.
    #[error("the trainer does not support this command")]
    NotSupported,
    /// The value is out of the trainer's range.
    #[error("the trainer rejected the value (out of range?)")]
    InvalidParameter,
    /// The trainer could not carry the command out.
    #[error("the trainer could not perform the command")]
    OperationFailed,
    /// Control was refused.
    #[error("the trainer refused control (is another app or a phone controlling it?)")]
    ControlNotPermitted,
    /// A result code the standard reserves.
    #[error("the trainer answered with unknown result code {0:#04x}")]
    UnknownResult(u8),
    /// No answer in time.
    #[error("the trainer did not answer in time")]
    Timeout,
    /// Given up for a release or a newer setting asked for meanwhile.
    #[error("given up: the trainer is told something newer")]
    Overtaken,
    /// The transport failed.
    #[error(transparent)]
    Transport(#[from] TransportError),
}

impl ControlError {
    /// What the trainer did not do, in words for the rider, as the end of a sentence.
    #[must_use]
    pub fn in_plain_words(&self) -> &'static str {
        match self {
            Self::NotConnected => "it is not connected",
            Self::Taken => "another app has it",
            Self::NotSupported => "it does not support that",
            Self::InvalidParameter => "it rejected the value",
            Self::OperationFailed => "it could not do it",
            Self::ControlNotPermitted => "it refused control",
            Self::UnknownResult(_) => "its answer was not understood",
            Self::Timeout => "it did not answer in time",
            Self::Overtaken => "it was told something newer",
            Self::Transport(_) => "Bluetooth did not work",
        }
    }

    /// The same of what the trainer was asked for: of a release also what it means for the
    /// legs. What the trainer holds is not known: in either case it may be the load of before.
    #[must_use]
    pub fn in_plain_words_of(&self, asked: Asked) -> String {
        let why = self.in_plain_words();
        match asked {
            Asked::Load => why.to_owned(),
            Asked::Release => format!("{why}; it may still hold its load"),
        }
    }
}

/// What a trainer was asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asked {
    /// To be controlled and hold what it is to hold.
    Load,
    /// To let go of what it held.
    Release,
}

/// A trainer that is there again did not do what was to be made up for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotRestored {
    /// What it was asked for.
    pub asked: Asked,
    /// Why not.
    pub error: ControlError,
}

/// One way of taking the load off a trainer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ReleaseStep {
    /// Return it to its defaults. The standard's way; control is given up.
    Reset,
    /// Stop the training session.
    Stop,
    /// Ask for the lowest power it accepts.
    LowestPower,
    /// Simulate a level road without wind.
    LevelRoad,
}

impl ReleaseStep {
    /// The order tried unless told otherwise.
    ///
    /// The level road comes first because it is the one seen to work on a
    /// real trainer: a KICKR CORE 2 (2026-12-23) left ERG at once on it,
    /// whereas it answered "success" to a reset and kept holding the old
    /// target. Since the ladder stops at the first step a trainer accepts, a
    /// step that can be accepted without effect must come last.
    pub const DEFAULT_ORDER: [Self; 4] =
        [Self::LevelRoad, Self::Stop, Self::LowestPower, Self::Reset];

    /// A name for files and the command line.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Reset => "reset",
            Self::Stop => "stop",
            Self::LowestPower => "lowest-power",
            Self::LevelRoad => "level-road",
        }
    }

    /// The step with this name.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::DEFAULT_ORDER
            .into_iter()
            .find(|step| step.name() == name)
    }
}

/// What came of a release.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Released {
    /// The trainer accepted this. Whether the load is really gone only the
    /// rider can tell.
    By(ReleaseStep),
    /// It was not held: there was nothing to tell it.
    NotHeld,
}

impl ControlError {
    pub(crate) fn from_result(result: ResultCode) -> Result<(), Self> {
        match result {
            ResultCode::Success => Ok(()),
            ResultCode::NotSupported => Err(Self::NotSupported),
            ResultCode::InvalidParameter => Err(Self::InvalidParameter),
            ResultCode::OperationFailed => Err(Self::OperationFailed),
            ResultCode::ControlNotPermitted => Err(Self::ControlNotPermitted),
            ResultCode::Reserved(code) => Err(Self::UnknownResult(code)),
        }
    }
}

/// A controllable trainer. Commands are carried out one at a time; control is
/// requested when needed. What was asked for is remembered and put back after
/// a reconnection or a loss of control.
#[async_trait]
pub trait TrainerControl: Send + Sync {
    /// Asks the trainer for control. Whatever it answers, it counts as held from
    /// then on: a refusal or a lost answer does not make the next release needless.
    async fn request_control(&self) -> Result<(), ControlError>;

    /// Something before this may have left it loaded, such as another run of the
    /// app: the next release is told, not thought needless.
    fn assume_held(&self);

    /// Holds a power (ERG mode). While paused, the value is only remembered,
    /// and applied on [`start`](Self::start).
    async fn set_target_power(&self, power: Watts) -> Result<(), ControlError>;

    /// Simulates a road. Held back while paused, like a target power.
    async fn set_simulation(&self, parameters: SimulationParameters) -> Result<(), ControlError>;

    /// Brakes at a fixed level. Held back while paused, like a target power.
    async fn set_resistance(&self, level: ResistanceLevel) -> Result<(), ControlError>;

    /// Holds a load of any kind; the last one asked for counts. While the trainer has
    /// not answered to one, only the newest waits; those between are
    /// [`Overtaken`](ControlError::Overtaken) and never sent.
    async fn hold(&self, load: Load) -> Result<(), ControlError> {
        match load {
            Load::Power(power) => self.set_target_power(power).await,
            Load::Road(parameters) => self.set_simulation(parameters).await,
            Load::Level(level) => self.set_resistance(level).await,
        }
    }

    /// Starts or resumes a training session.
    async fn start(&self) -> Result<(), ControlError>;

    /// Stops the training session.
    async fn stop(&self) -> Result<(), ControlError>;

    /// Pauses the training session.
    async fn pause(&self) -> Result<(), ControlError>;

    /// Takes the load off, by the first [`ReleaseStep`] the trainer accepts,
    /// and gives control up. It overtakes whatever else is under way. After
    /// this, no setting is restored on reconnection. An error means that the
    /// trainer accepted none, or cannot be reached: calling it again tries
    /// again, and a trainer that comes back is released first of all.
    async fn release(&self) -> Result<Released, ControlError>;

    /// The target powers the trainer says it accepts.
    fn power_range(&self) -> Option<SupportedPowerRange>;
}

/// Trainer control over a GATT connection. One instance lives as long as the
/// device, across reconnections.
#[async_trait]
pub trait GattControl: TrainerControl {
    /// Sets up on a new connection: subscriptions, unlocking, and whatever
    /// restores the caller's settings.
    ///
    /// # Errors
    ///
    /// If the trainer cannot be controlled over this connection.
    async fn attach(
        self: Arc<Self>,
        connection: Arc<dyn Connection>,
        reporter: Reporter,
    ) -> Result<(), TransportError>;

    /// Forgets the connection, which is already closed.
    async fn detach(&self);
}

/// Settings common to control protocols.
#[derive(Debug, Clone)]
pub struct ControlSettings {
    /// How long to wait for the trainer to answer a command.
    pub command_timeout: Duration,
    /// Ways of releasing the trainer, tried in this order until one is
    /// accepted. A trainer may accept one and keep its load all the same: then
    /// put another first.
    pub release_order: Vec<ReleaseStep>,
}

impl Default for ControlSettings {
    fn default() -> Self {
        Self {
            command_timeout: DEFAULT_COMMAND_TIMEOUT,
            release_order: ReleaseStep::DEFAULT_ORDER.to_vec(),
        }
    }
}

/// Builds a control if a peripheral's services call for it.
pub type ControlFactory = fn(&[Service], ControlSettings) -> Option<Arc<dyn GattControl>>;

/// The standard protocols, the preferred first.
#[must_use]
pub fn standard_controls() -> Vec<ControlFactory> {
    vec![ftms::factory]
}
