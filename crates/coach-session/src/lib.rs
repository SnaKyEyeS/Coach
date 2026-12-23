//! The ride session: what joins devices, workout engine, power matching,
//! metrics and journal into a ride.
//!
//! ```text
//!  devices ──events──▶ ┌─────────────────────────┐ ──orders──▶ trainer
//!  commands ─────────▶ │ Session (tokio task)    │ ──entries─▶ journal ─▶ FIT
//!  clock ────ticks───▶ │   RideMachine (pure)    │ ──────────▶ snapshots
//!                      └─────────────────────────┘
//! ```
//!
//! Every decision is taken by the [`RideMachine`]: inputs with their time go
//! in, [`Effect`]s come out, nothing else happens in it. The [`Session`] around
//! it only waits, passes on, writes and cleans up.
//!
//! A user of this crate (the command line, the app) gathers devices with a
//! [`Connector`], gives them to [`Session::start`], sends [`RideCommand`]s and
//! shows [`RideSnapshot`]s.

mod alert;
mod awake;
mod config;
mod connect;
mod device;
pub mod format;
mod machine;
mod recorder;
mod recovery;
mod rig;
mod roles;
mod session;
mod sleep;
mod snapshot;
mod zone;

pub use alert::Alert;
pub use awake::KeepAwake;
pub use config::RideConfig;
pub use connect::{ConnectedDevice, Connector, Gathered};
pub use device::DeviceInfo;
pub use machine::{Answer, Effect, End, Input, Order, Reply, RideCommand, RideMachine, SetupError};
pub use recovery::{Recovered, recover_unfinished};
pub use roles::{Assignment, RoleError, Roles};
pub use session::{Outcome, SavedRide, Session, SessionError, Setup, StartError, WallClock};
pub use sleep::{SleepMeter, SystemSleep};
pub use snapshot::{
    ControlStatus, CourseProgress, DeviceStatus, HistorySample, LinkState, PauseCause,
    PowerReading, RideSnapshot, RideState, Step, StepPosition, StepTarget, total_duration,
};
pub use zone::Zone;
