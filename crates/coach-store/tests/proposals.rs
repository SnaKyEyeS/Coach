//! Proposals: all or nothing, and only once.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::time::Duration;

use coach_core::model::settings::SettingValue;
use coach_core::model::{
    Change, Draft, EntityLink, LibraryWorkout, Plan, PlannedSession, PlannedWorkout, ProfileEntry,
    ProfileValue, Proposal, ProposalStatus, Record, SessionStatus, SettingChange, Source, Standing,
};
use coach_core::units::Watts;
use coach_store::{Error, Store};
use common::{Bench, example_plan, library, workout};
use jiff::civil::date;

fn draft(changes: Vec<Change>) -> Draft {
    Draft {
        changes,
        reason: "Because.".to_owned(),
        evidence: Vec::new(),
        about: None,
        expires_at: None,
    }
}

fn ftp(watts: u16) -> Change {
    Change::SetProfile(ProfileEntry {
        from: date(2026, 12, 24),
        value: ProfileValue::Ftp(watts),
        note: "test".to_owned(),
    })
}

fn session(store: &Store) -> Record<PlannedSession> {
    let session = PlannedSession::with_workout(date(2026, 12, 26), workout("Tempo"));
    store.write(|w| w.insert(Source::User, session)).unwrap()
}

fn status(store: &Store, proposal: &Record<Proposal>) -> ProposalStatus {
    store.read(|r| r.get(proposal.id)).unwrap().data.status
}

#[test]
fn an_accepted_proposal_is_carried_out_and_marked() {
    let bench = Bench::new();
    let store = &bench.store;
    let planned = session(store);
    let to = date(2026, 12, 27);
    let changes = vec![
        ftp(205),
        Change::MoveSession {
            id: planned.id,
            revision: None,
            to,
        },
        Change::CreateWorkout(library("NEW", "New")),
        Change::SetSetting(SettingChange {
            key: "ride.auto_pause".to_owned(),
            value: SettingValue::Bool(false),
        }),
    ];
    let proposal = store
        .write(|w| w.propose(Source::Coach, draft(changes)))
        .unwrap();
    assert_eq!(proposal.data.status, ProposalStatus::Pending);
    // Only rehearsed so far.
    store
        .read(|r| {
            assert_eq!(r.profile()?.on(to).ftp, None);
            assert_eq!(r.get(planned.id)?, planned);
            assert!(r.all::<LibraryWorkout>()?.is_empty());
            assert_eq!(
                r.proposals(ProposalStatus::Pending)?,
                std::slice::from_ref(&proposal)
            );
            Ok(())
        })
        .unwrap();

    bench.wait(Duration::from_secs(60));
    let accepted = store.write(|w| w.accept(proposal.id, "Good.")).unwrap();
    store
        .read(|r| {
            assert_eq!(r.profile()?.on(to).ftp, Some(Watts(205)));
            assert_eq!(r.get(planned.id)?.data.date, to);
            let new = r.workout_by_code(None, "NEW")?.unwrap();
            assert_eq!(new.source, Source::Coach);
            let decision = accepted.data.decision.clone().unwrap();
            assert_eq!(decision.created, [EntityLink::Workout(new.id)]);
            assert_eq!(
                (decision.at, decision.note.as_str()),
                (bench.now(), "Good.")
            );
            assert_eq!(r.get(proposal.id)?, accepted);
            assert!(r.proposals(ProposalStatus::Pending)?.is_empty());
            Ok(())
        })
        .unwrap();

    let again = store.write(|w| w.accept(proposal.id, ""));
    assert!(matches!(
        again,
        Err(Error::NotPending(ProposalStatus::Accepted))
    ));
}

#[test]
fn a_proposal_that_no_longer_applies_changes_nothing() {
    let bench = Bench::new();
    let store = &bench.store;
    let planned = session(store);
    let remove = Change::RemoveSession {
        id: planned.id,
        revision: None,
    };
    // The change that fails comes last: the ones before it must not stay.
    let changes = vec![
        ftp(205),
        Change::CreateWorkout(library("NEW", "New")),
        remove,
    ];
    let proposal = store
        .write(|w| w.propose(Source::Coach, draft(changes)))
        .unwrap();
    let nothing_changed = || {
        store
            .read(|r| {
                assert_eq!(r.profile()?.on(date(2027, 1, 1)).ftp, None);
                assert!(r.all::<LibraryWorkout>()?.is_empty());
                Ok(())
            })
            .unwrap();
        assert_eq!(status(store, &proposal), ProposalStatus::Pending);
    };

    // The rider changes the session after the coach has looked at it.
    store
        .write(|w| w.edit(planned.id, |s| s.notes = "With Jan.".to_owned()))
        .unwrap();
    let stale = store.write(|w| w.accept(proposal.id, ""));
    assert!(matches!(
        stale,
        Err(Error::Stale {
            seen: 1,
            current: 2,
            ..
        })
    ));
    nothing_changed();
    // Then takes its place in the library too.
    let taken = store
        .write(|w| w.insert(Source::User, library("NEW", "Mine")))
        .unwrap();
    assert!(store.write(|w| w.accept(proposal.id, "")).is_err());
    store.write(|w| w.delete(taken.id)).unwrap();
    // Then deletes the session.
    store.write(|w| w.delete(planned.id)).unwrap();
    let gone = store.write(|w| w.accept(proposal.id, ""));
    assert!(matches!(gone, Err(Error::NotFound { .. })));
    nothing_changed();

    let declined = store.write(|w| w.decline(proposal.id, "No.")).unwrap();
    assert_eq!(declined.data.status, ProposalStatus::Declined);
}

#[test]
fn a_failure_half_way_through_accepting_undoes_what_was_done() {
    let bench = Bench::new();
    let store = &bench.store;
    // Both hold when proposed; the second does not any more when accepted.
    let changes = vec![ftp(205), Change::CreateWorkout(library("NEW", "New"))];
    let proposal = store
        .write(|w| w.propose(Source::Coach, draft(changes)))
        .unwrap();
    store
        .write(|w| w.insert(Source::User, library("new", "Mine")))
        .unwrap();
    let result = store.write(|w| w.accept(proposal.id, ""));
    assert!(matches!(result, Err(Error::Duplicate { .. })));
    assert_eq!(
        store
            .read(|r| r.profile())
            .unwrap()
            .on(date(2027, 1, 1))
            .ftp,
        None
    );
    assert_eq!(status(store, &proposal), ProposalStatus::Pending);
}

#[test]
fn a_proposal_that_cannot_work_is_refused_at_once() {
    let bench = Bench::new();
    let store = &bench.store;
    let planned = session(store);
    store
        .write(|w| w.insert(Source::User, library("SS1", "One")))
        .unwrap();
    let refused = |changes| {
        let error = store
            .write(|w| w.propose(Source::Coach, draft(changes)))
            .unwrap_err();
        assert!(store.read(|r| r.all::<Proposal>()).unwrap().is_empty());
        error
    };
    assert!(matches!(refused(vec![]), Error::Invalid { .. }));
    assert!(matches!(
        refused(vec![Change::CreateWorkout(library("SS1", "Two"))]),
        Error::Duplicate { .. }
    ));
    let to = date(2026, 12, 27);
    assert!(matches!(
        refused(vec![Change::MoveSession {
            id: planned.id,
            revision: Some(7),
            to
        }]),
        Error::Stale {
            seen: 7,
            current: 1,
            ..
        }
    ));
    assert_eq!(
        refused(vec![ftp(205), ftp(20)]).to_string(),
        "proposal is not valid: changes[1].set_profile.value.ftp_w: must be from 50 to 600, not 20"
    );
}

#[test]
fn one_thing_can_be_changed_twice_in_a_proposal() {
    let bench = Bench::new();
    let store = &bench.store;
    let planned = session(store);
    store
        .write(|w| w.edit(planned.id, |s| s.status = SessionStatus::Skipped))
        .unwrap();
    let better = PlannedSession::with_workout(date(2026, 12, 26), workout("Better"));
    let changes = vec![
        Change::ReplaceSession {
            id: planned.id,
            revision: None,
            session: better,
        },
        Change::MoveSession {
            id: planned.id,
            revision: None,
            to: date(2026, 12, 28),
        },
    ];
    store
        .write(|w| {
            let proposal = w.propose(Source::Coach, draft(changes))?;
            w.accept(proposal.id, "")
        })
        .unwrap();
    let session = store.read(|r| r.get(planned.id)).unwrap().data;
    assert_eq!(
        (session.title.as_str(), session.date),
        ("Better", date(2026, 12, 28))
    );
    assert_eq!(session.moved_from, Some(date(2026, 12, 26)));
    // What became of it is not the coach's to say.
    assert_eq!(session.status, SessionStatus::Skipped);
}

#[test]
fn a_whole_plan_can_be_proposed_and_removed() {
    let bench = Bench::new();
    let store = &bench.store;
    let accept = |change| {
        store
            .write(|w| {
                let proposal = w.propose(Source::Coach, draft(vec![change]))?;
                w.accept(proposal.id, "")
            })
            .unwrap()
    };
    let created = accept(Change::CreatePlan {
        plan: example_plan(),
        follow: None,
    })
    .data
    .decision
    .unwrap()
    .created;
    let [EntityLink::Plan(id)] = created[..] else {
        panic!("{created:?}");
    };
    let sessions = store.read(|r| r.plan_sessions_of(id)).unwrap();
    assert_eq!(sessions.len(), example_plan().sessions.len());
    // It was not to be followed.
    assert!(store.read(|r| r.sessions_of(id)).unwrap().is_empty());
    assert!(
        sessions
            .iter()
            .all(|session| session.source == Source::Coach)
    );

    // A replacement does not say whether the plan is followed, whatever it holds.
    let plan = Plan {
        name: "Renamed".to_owned(),
        standing: Standing::Stopped { after_week: 2 },
        ..store.read(|r| r.get(id)).unwrap().data
    };
    accept(Change::ReplacePlan {
        id,
        revision: None,
        plan,
    });
    let renamed = store.read(|r| r.get(id)).unwrap().data;
    assert_eq!(
        (renamed.name.as_str(), renamed.standing),
        ("Renamed", Standing::NotFollowed)
    );
    accept(Change::RemovePlan { id, revision: None });
    assert!(
        store
            .read(|r| r.all::<PlannedSession>())
            .unwrap()
            .is_empty()
    );
}

#[test]
fn a_replaced_workout_leaves_sessions_as_they_are() {
    let bench = Bench::new();
    let store = &bench.store;
    let known = store
        .write(|w| w.insert(Source::User, library("SS1", "One")))
        .unwrap();
    let planned = PlannedSession::with_workout(date(2026, 12, 26), PlannedWorkout::from(&known));
    let planned = store.write(|w| w.insert(Source::User, planned)).unwrap();
    let change = Change::ReplaceWorkout {
        id: known.id,
        revision: Some(1),
        workout: library("SS1", "Two"),
    };
    store
        .write(|w| {
            let proposal = w.propose(Source::Coach, draft(vec![change]))?;
            w.accept(proposal.id, "")
        })
        .unwrap();
    assert_eq!(store.read(|r| r.get(planned.id)).unwrap(), planned);
    assert_eq!(
        store.read(|r| r.get(known.id)).unwrap().data.workout.name,
        "Two"
    );
}

#[test]
fn a_proposal_expires() {
    let bench = Bench::new();
    let store = &bench.store;
    let until = |expires_at| Draft {
        expires_at,
        ..draft(vec![ftp(205)])
    };
    let hour = Duration::from_secs(3600);
    let (short, long) = store
        .write(|w| {
            let short = w.propose(Source::App, until(Some(bench.now() + hour)))?;
            Ok((short, w.propose(Source::App, until(None))?))
        })
        .unwrap();
    assert_eq!(store.write(|w| w.expire_proposals()).unwrap(), 0);
    bench.wait(hour);
    let late = store.write(|w| w.accept(short.id, ""));
    assert!(matches!(
        late,
        Err(Error::NotPending(ProposalStatus::Expired))
    ));
    assert_eq!(store.write(|w| w.expire_proposals()).unwrap(), 1);
    assert_eq!(status(store, &short), ProposalStatus::Expired);
    assert_eq!(status(store, &long), ProposalStatus::Pending);
}
