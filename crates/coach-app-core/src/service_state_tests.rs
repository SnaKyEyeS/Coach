use coach_core::model::{EntityLink, Id, PendingOperation, Ride, SyncOperation};

use super::*;

fn at(second: i64) -> Timestamp {
    Timestamp::from_second(second).unwrap_or_default()
}

/// A ride that waits, whose last attempt met this, and that is tried again then.
fn waiting(last: Option<ProblemKind>, not_before: Option<i64>) -> SyncState {
    let ride = Id::<Ride>::derived(at(0), "ride");
    SyncState {
        pending: Some(PendingOperation {
            operation: SyncOperation::Push,
            since: at(0),
            attempts: 1,
            not_before: not_before.map(at),
        }),
        last_error: last.map(SyncProblem::of),
        ..crate::sync::new_state("service", EntityLink::Ride(ride))
    }
}

#[test]
fn one_rule_says_why_something_waits() {
    use ProblemKind::{Local, Offline, RateLimited, ServerFault, Unauthorised, Unreadable};
    let now = at(100);
    for (own, not_before, service, said) in [
        // Not tried, or tried: the service says it for both.
        (None, None, Some(Unauthorised), Some(Unauthorised)),
        (Some(Offline), None, Some(Unauthorised), Some(Unauthorised)),
        (Some(ServerFault), Some(160), Some(Offline), Some(Offline)),
        // A reason of its own stays, whatever the service's.
        (Some(Local), Some(160), Some(Offline), Some(Local)),
        (Some(Unreadable), None, None, Some(Unreadable)),
        // Nothing in the way any more: it goes, unless it waits for a time.
        (Some(Unauthorised), None, None, None),
        (Some(RateLimited), Some(99), None, None),
        (Some(RateLimited), Some(160), None, Some(RateLimited)),
        (None, None, None, None),
    ] {
        let state = waiting(own, not_before);
        let service = service.map(SyncProblem::of);
        let why = why_it_waits(&state, service.as_ref(), now);
        assert_eq!(why.map(|why| why.kind), said, "{own:?} {not_before:?}");
    }
}

#[test]
fn what_does_not_wait_speaks_for_itself() {
    let mut given_up = waiting(Some(ProblemKind::Refused), None);
    given_up.pending = None;
    let service = SyncProblem::of(ProblemKind::Offline);
    let shown = as_shown(given_up.clone(), Some(&service), at(100));
    assert_eq!(shown, given_up);
}

#[test]
fn a_service_stands_as_it_last_answered() {
    let offline = || Some(SyncProblem::of(ProblemKind::Offline));
    let limited = SyncProblem::of(ProblemKind::RateLimited);
    let nothing_asked = RunReport::default();
    let answered = RunReport {
        is_answered: true,
        ..RunReport::default()
    };
    let ended = RunReport {
        is_answered: true,
        halted_by: Some(limited.clone()),
        ..RunReport::default()
    };
    assert_eq!(after(offline(), &nothing_asked), offline());
    assert_eq!(after(offline(), &answered), None);
    assert_eq!(after(offline(), &ended), Some(limited));
    assert_eq!(after(None, &nothing_asked), None);
}

#[test]
fn an_account_says_what_keeps_all_before_what_keeps_one() {
    let (untried, unread) = (
        waiting(None, None),
        waiting(Some(ProblemKind::Local), Some(160)),
    );
    let offline = SyncProblem::of(ProblemKind::Offline);
    let now = at(100);
    let both = || [&untried, &unread].into_iter();
    assert_eq!(
        why_all_wait(both(), Some(&offline), now),
        Some(offline.clone())
    );
    let own = Some(SyncProblem::of(ProblemKind::Local));
    assert_eq!(why_all_wait(both(), None, now), own);
    assert_eq!(
        why_all_wait(std::iter::empty(), Some(&offline), now),
        None,
        "nothing waits"
    );
}
