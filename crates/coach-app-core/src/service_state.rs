//! Why nothing goes to a service for now, and what that says of a ride that waits for it.
//!
//! The link or key refused, no connection, the service's limit, its server down, the
//! subscription ended: each is a fact **of the service**. It is kept once for each service, in
//! memory ([`after`]), and both what Settings says and what every ride that waits says are read
//! from it. It is not noted with the rides: a run ends at the first one it holds for, and the
//! others are not tried.

use coach_core::model::{ProblemKind, SyncProblem, SyncState};
use coach_sync::queue::RunReport;
use jiff::Timestamp;

/// Whether a problem is the service's, and not one of what was to be sent.
fn is_of_the_service(problem: &SyncProblem) -> bool {
    match problem.kind {
        ProblemKind::Offline
        | ProblemKind::NoAnswer
        | ProblemKind::Unauthorised
        | ProblemKind::RateLimited
        | ProblemKind::Suspended
        | ProblemKind::ServerFault
        | ProblemKind::NotUnderstood => true,
        ProblemKind::NotFound
        | ProblemKind::Refused
        | ProblemKind::Unsendable
        | ProblemKind::NotSupported
        | ProblemKind::UnwritableWorkout
        | ProblemKind::Unfinished
        | ProblemKind::Local
        | ProblemKind::Unreadable
        | ProblemKind::SessionsUnread
        | ProblemKind::Earlier => false,
    }
}

/// How a service stands after a run, from how it stood before: what ended the run, or nothing
/// if it has answered. A run that asked nothing has learned nothing.
pub(crate) fn after(before: Option<SyncProblem>, report: &RunReport) -> Option<SyncProblem> {
    match &report.halted_by {
        Some(problem) => Some(problem.clone()),
        None => before.filter(|_| !report.is_answered),
    }
}

/// Whether it is not tried again before a time that is still to come.
fn is_waited_for(state: &SyncState, now: Timestamp) -> bool {
    let pending = state.pending.as_ref();
    pending.is_some_and(|pending| pending.not_before.is_some_and(|time| time > now))
}

/// Why something that waits has not gone: a reason of its own, or else that of the service,
/// whether it was tried itself or not.
///
/// With nothing in the way of the service, what an attempt met there is past: the thing goes
/// now, unless it waits for a time of its own.
pub(crate) fn why_it_waits(
    state: &SyncState,
    service: Option<&SyncProblem>,
    now: Timestamp,
) -> Option<SyncProblem> {
    match &state.last_error {
        Some(own) if !is_of_the_service(own) => Some(own.clone()),
        last => service
            .or(last.as_ref().filter(|_| is_waited_for(state, now)))
            .cloned(),
    }
}

/// Why what waits for a service has not gone, as its account says it: what is in the way of
/// the service, or else what the first of them says of itself. None if nothing waits, or if it
/// goes now.
pub(crate) fn why_all_wait<'a>(
    mut waiting: impl Iterator<Item = &'a SyncState>,
    service: Option<&SyncProblem>,
    now: Timestamp,
) -> Option<SyncProblem> {
    let first = waiting.next()?;
    service.cloned().or_else(|| {
        std::iter::once(first)
            .chain(waiting)
            .find_map(|state| why_it_waits(state, None, now))
    })
}

/// A state as it is shown: if it waits, with why it does by [`why_it_waits`].
pub(crate) fn as_shown(
    mut state: SyncState,
    service: Option<&SyncProblem>,
    now: Timestamp,
) -> SyncState {
    if state.pending.is_some() {
        state.last_error = why_it_waits(&state, service, now);
    }
    state
}

#[cfg(test)]
#[path = "service_state_tests.rs"]
mod tests;
