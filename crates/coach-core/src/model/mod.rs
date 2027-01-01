//! What the app knows about: the rider, the plan, the rides, the devices.
//!
//! These are plain values. Nothing here is saved, looked up or timed: the store
//! does that, and hands every stored value out inside a [`Record`] that says
//! what it is called, where it came from and when it changed. Every type can
//! judge itself through [`Validate`](crate::problem::Validate).
//!
//! In JSON a choice between kinds is an object with one field, the kind:
//! `{"ftp_w": 190}`, `{"ride": "0194…"}`. That keeps the place of a mistake
//! exact, which an inner `type` field does not.

mod activity;
mod chat;
mod course;
mod gear;
mod id;
mod placing;
mod plan;
mod plan_file;
mod profile;
mod proposal;
mod race;
mod record;
pub mod settings;
mod sync;

pub use activity::{
    BestPower, FEELS, JournalStamp, LookState, RaceFacts, Ride, RideAnnotations, RideBar,
    RideFacts, RideLook, RideOrigin, feel_word,
};
pub use chat::{Conversation, LogEntry, Message, Speaker};
pub use course::CourseInfo;
pub use gear::{Bike, Device, DeviceRole, Gearing, LONGEST_DEVICE_NAME};
pub use id::Id;
pub use placing::{
    Follow, InWeeks, PlanDay, Start, date_of, ending_on, monday_of, place, week_number,
};
pub use plan::{
    GoalEvent, LibraryWorkout, Phase, Plan, PlanSession, PlannedSession, PlannedTest,
    PlannedWorkout, SessionStatus, Standing, WorkoutOrigin, is_code,
};
pub use plan_file::{
    Document, FileSession, PLAN_FORMAT, PLAN_VERSION, PlanFile, PlanWorkout, WorkoutRef,
};
pub use profile::{
    HeartRateZones, Profile, ProfileEntry, ProfileField, ProfileValue, RiderOn, Sex, ZoneBasis,
};
pub use proposal::{
    Change, Decision, Draft, Fallen, Former, Proposal, ProposalStatus, Reversal, SettingChange,
};
pub use race::{
    KeptAttack, KeptBot, LONGEST_BOT_NAME, LastRace, MOST_ATTACKS, NEUTRAL_M, is_name, seen_name,
};
pub use record::{EntityLink, Record, Source};
pub use sync::{
    PendingOperation, ProblemKind, SyncOperation, SyncProblem, SyncState, Told, ToldAnnotations,
};

/// Longest title or other single line, in characters.
const LINE: usize = 200;
/// Longest note, in characters.
const NOTE: usize = 20_000;
