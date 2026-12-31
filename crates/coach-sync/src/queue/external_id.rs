//! What the app calls its things on a platform.

use coach_core::model::{EntityLink, Id, Ride};

/// What every such name begins with.
const PREFIX: &str = "coach-";

/// The name of a thing.
pub(super) fn of(entity: EntityLink) -> String {
    let (kind, id) = match entity {
        EntityLink::Session(id) => ("session", id.to_string()),
        // A session of a plan is never sent anywhere: what is mirrored is the calendar, and
        // only a followed plan has entries in it.
        EntityLink::PlanSession(id) => ("plan-session", id.to_string()),
        EntityLink::Ride(id) => ("ride", id.to_string()),
        EntityLink::Workout(id) => ("workout", id.to_string()),
        EntityLink::Plan(id) => ("plan", id.to_string()),
        EntityLink::Course(id) => ("course", id.to_string()),
        EntityLink::Proposal(id) => ("proposal", id.to_string()),
        EntityLink::Conversation(id) => ("conversation", id.to_string()),
    };
    format!("{PREFIX}{kind}-{id}")
}

/// Whether a name is one that the app gives, so that what bears it was sent by the app.
#[must_use]
pub fn is_ours(name: &str) -> bool {
    name.starts_with(PREFIX)
}

/// The ride that a name says it is.
pub(super) fn ride_of(name: &str) -> Option<Id<Ride>> {
    name.strip_prefix(PREFIX)?
        .strip_prefix("ride-")?
        .parse()
        .ok()
}
