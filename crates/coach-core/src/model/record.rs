//! What every stored thing has in common.

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use super::{
    Conversation, CourseInfo, Id, LibraryWorkout, Plan, PlanSession, PlannedSession, Proposal, Ride,
};

/// Who or what something came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    /// The rider, by hand.
    User,
    /// The coach.
    Coach,
    /// The app itself, from what it measured.
    App,
    /// A file.
    Import,
    /// A platform it is synchronised with.
    Sync,
}

/// A stored value with its identity and history.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(bound(deserialize = "T: Deserialize<'de>"))]
pub struct Record<T> {
    /// What it is called. Never changes.
    pub id: Id<T>,
    /// Who made it. A later change by someone else does not alter this.
    pub source: Source,
    /// When it was made.
    pub created_at: Timestamp,
    /// When it was last changed.
    pub updated_at: Timestamp,
    /// Counts its changes, from 1. Whoever wants to change what he has seen
    /// names the revision he saw.
    pub revision: u32,
    /// The value.
    pub data: T,
}

/// A reference to something stored, whatever its kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EntityLink {
    /// A workout of the library.
    Workout(Id<LibraryWorkout>),
    /// A plan.
    Plan(Id<Plan>),
    /// A planned session.
    Session(Id<PlannedSession>),
    /// A session of a plan.
    PlanSession(Id<PlanSession>),
    /// A ride.
    Ride(Id<Ride>),
    /// A course.
    Course(Id<CourseInfo>),
    /// A proposal.
    Proposal(Id<Proposal>),
    /// A conversation with the coach.
    Conversation(Id<Conversation>),
}
