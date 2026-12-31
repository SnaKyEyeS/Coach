//! The ride session: what joins devices, workout engine, power matching,
//! metrics and journal into a ride.
//!
//! ```text
//!  DeviceHub ──events───▶ ┌─────────────────────────┐ ──orders──▶ trainer
//!  commands ────────────▶ │ Session (tokio task)    │ ──entries─▶ journal ─▶ FIT
//!  clock ───ticks───────▶ │   RideMachine (pure)    │ ──────────▶ snapshots
//!                         └─────────────────────────┘
//! ```
//!
//! Every decision is taken by the [`RideMachine`]: inputs with their time go
//! in, [`Effect`]s come out, nothing else happens in it. The [`Session`] around
//! it only waits, passes on, writes and cleans up.
//!
//! A ride owns nothing: it listens to the devices of a
//! [`DeviceHub`](coach_devices::hub::DeviceHub) and borrows the control of the
//! trainer, which it gives back released and connected.
//!
//! What is ridden is a [`RideMode`]: what makes it hard ([`ResistanceSource`]) and
//! where it goes ([`PositionSource`]). A user of this crate (the command line, the
//! app) starts a [`Session`] with one, sends [`RideCommand`]s and shows
//! [`RideSnapshot`]s. A ride that was interrupted is [carried
//! on](Beginning::CarryOn) in the same way.

mod alert;
mod awake;
mod config;
mod device;
pub mod format;
mod frame;
mod machine;
mod mode;
mod recorder;
mod recovery;
mod refusal;
mod rig;
mod roles;
mod session;
mod sleep;
mod snapshot;
mod zone;

pub use alert::Alert;
pub use awake::{KeepAwake, Wakefulness, stay_awake};
pub use config::{ResistanceConfig, RideConfig};
pub use device::DeviceInfo;
pub use machine::{
    Answer, Effect, End, Input, Order, Reply, ResumeError, ResumeFrom, Resumption, RideCommand,
    RideMachine, SetupError,
};
pub use mode::{FREE_RIDE_SLOPE, PositionSource, RaceRide, ResistanceSource, RideMode};
pub use recovery::{Recovered, recover_unfinished};
pub use refusal::Refusal;
pub use roles::{Assignment, RoleError, Roles};
pub use session::{
    Beginning, Commands, Outcome, SavedRide, Session, SessionError, Setup, StartError, Verdict,
    WallClock,
};
pub use sleep::{SleepMeter, SystemSleep};
pub use snapshot::{
    ControlStatus, CourseProgress, DeviceStatus, HistorySample, LinkState, Missing, PauseCause,
    PowerReading, RaceGroup, RaceStage, RaceStatus, ResistanceStatus, RiddenSecond, RideSnapshot,
    RideState, Step, StepPosition, StepTarget, total_duration,
};
pub use zone::Zone;
