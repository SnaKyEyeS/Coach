//! The ride journal: its entries, and how they are written and read. The
//! format is described in the [crate documentation](crate).

mod convert;
mod entry;
mod header;
mod reader;
mod writer;

pub use entry::{
    AnswerRecord, AnswerResult, Body, ControlState, ControllerRecord, Entry, FinishCause,
    GearReason, GearRecord, GearTrimRecord, LapEndCause, Leg, LinkStatus, PauseCause,
    PositionRecord, ReferenceReason, Setpoint, ShiftMode, TrainerCommand, TravelRecord,
};
pub use header::{
    Athlete, Capability, DeviceRecord, FORMAT, Header, ModeRecord, ResistanceKind, Role,
    StepRecord, TargetRecord, VERSION, WorkoutRecord,
};
pub use reader::{JournalReader, ReadError, ReadStats};
pub use writer::{DEFAULT_SYNC_INTERVAL, JournalWriter, Sink, WriteError};
