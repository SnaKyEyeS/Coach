//! Taking an accepted proposal back: everything as it was, or nothing changed.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use coach_core::model::settings::{COACH_SEES_LIVE_RIDE, SettingValue, ZOOM};
use coach_core::model::{
    Change, Draft, EntityLink, Follow, Id, LibraryWorkout, Plan, PlanDay, PlanSession,
    PlannedSession, ProfileEntry, ProfileField, ProfileValue, Proposal, ProposalStatus, Record,
    SessionStatus, SettingChange, Source,
};
use coach_store::{Error, Store};
use common::{Bench, example_plan, library, workout};
use jiff::civil::date;
use std::time::Duration;

fn accept(store: &Store, changes: Vec<Change>) -> Id<Proposal> {
    let draft = Draft {
        changes,
        reason: "Because.".to_owned(),
        evidence: Vec::new(),
        about: None,
        expires_at: None,
    };
    let accepted = store.write(|w| {
        let proposal = w.propose(Source::Coach, draft)?;
        w.accept(proposal.id, "")
    });
    accepted.unwrap().id
}

fn undo(store: &Store, id: Id<Proposal>) -> Result<Record<Proposal>, Error> {
    store.write(|w| w.undo(id))
}

fn ftp(watts: u16) -> ProfileEntry {
    ProfileEntry {
        from: date(2026, 12, 24),
        value: ProfileValue::Ftp(watts),
        note: String::new(),
    }
}

/// Everything a proposal can change, without the revisions and times.
fn content(store: &Store) -> impl PartialEq + std::fmt::Debug + use<> {
    let content = store.read(|r| {
        let mut sessions: Vec<_> = r.all::<PlannedSession>()?;
        sessions.sort_by_key(|record| record.id);
        let mut workouts: Vec<_> = r.all::<LibraryWorkout>()?;
        workouts.sort_by_key(|record| record.id);
        let mut plans: Vec<_> = r.all::<Plan>()?;
        plans.sort_by_key(|record| record.id);
        let mut slots: Vec<_> = r.all::<PlanSession>()?;
        slots.sort_by_key(|record| record.id);
        let values = |state: coach_store::SettingState| (state.spec.key, state.value, state.is_set);
        Ok((
            sessions
                .into_iter()
                .map(|s| (s.id, s.source, s.data))
                .collect::<Vec<_>>(),
            workouts
                .into_iter()
                .map(|w| (w.id, w.source, w.data))
                .collect::<Vec<_>>(),
            plans
                .into_iter()
                .map(|p| (p.id, p.data))
                .collect::<Vec<_>>(),
            slots
                .into_iter()
                .map(|p| (p.id, p.data))
                .collect::<Vec<_>>(),
            r.all::<ProfileEntry>()?
                .into_iter()
                .map(|e| e.data)
                .collect::<Vec<_>>(),
            r.settings()?.into_iter().map(values).collect::<Vec<_>>(),
        ))
    });
    content.unwrap()
}

#[test]
fn every_kind_of_change_is_taken_back() {
    let bench = Bench::new();
    let store = &bench.store;
    let (session, other, kept, plan) = store
        .write(|w| {
            w.set_profile(Source::User, ftp(190))?;
            w.set_setting(Source::User, ZOOM.spec.key, &SettingValue::Integer(120))?;
            let day = date(2026, 12, 26);
            let make = |name| PlannedSession::with_workout(day, workout(name));
            let session = w.insert(Source::User, make("Tempo"))?.id;
            let other = w.insert(Source::Coach, make("Sprints"))?.id;
            let kept = w.insert(Source::User, library("SS1", "Sweet spot"))?.id;
            let plan = w.import_plan(Source::Coach, &example_plan())?.plan;
            w.follow(plan, date(2026, 12, 21), 3)?;
            // One of its sessions is left out: it goes when the plan does.
            let first = w.sessions_of(plan)?[0].id;
            w.edit(first, |s| s.status = SessionStatus::Skipped)?;
            Ok((session, other, kept, plan))
        })
        .unwrap();
    let before = content(store);
    let setting = |key: &str, value| {
        Change::SetSetting(SettingChange {
            key: key.to_owned(),
            value,
        })
    };
    let id = accept(
        store,
        vec![
            Change::SetProfile(ftp(205)),
            Change::SetProfile(ProfileEntry {
                value: ProfileValue::MaxHeartRate(190),
                ..ftp(0)
            }),
            setting(ZOOM.spec.key, SettingValue::Integer(80)),
            setting(COACH_SEES_LIVE_RIDE.spec.key, SettingValue::Bool(true)),
            // The same thing twice, and one that is made and moved away.
            Change::MoveSession {
                id: session,
                revision: None,
                to: date(2026, 12, 27),
            },
            Change::MoveSession {
                id: session,
                revision: None,
                to: date(2026, 12, 28),
            },
            Change::RemoveSession {
                id: other,
                revision: None,
            },
            Change::CreateWorkout(library("NEW", "New")),
            Change::RemoveWorkout {
                id: kept,
                revision: None,
            },
            Change::RemovePlan {
                id: plan,
                revision: None,
            },
            Change::CreatePlan {
                plan: example_plan(),
                follow: Some(Follow {
                    ends_on_goal: true,
                    ..Follow::default()
                }),
            },
        ],
    );
    assert_ne!(content(store), before);
    let undone = undo(store, id).unwrap();
    assert_eq!(content(store), before);
    assert_eq!(undone.data.status, ProposalStatus::Accepted);
    let decision = undone.data.decision.unwrap();
    assert_eq!(decision.undone_at, Some(bench.now()));
    // Its links go nowhere now, but what happened is still told.
    assert!(matches!(
        decision.created[..],
        [EntityLink::Workout(_), EntityLink::Plan(_)]
    ));
    let again = undo(store, id).unwrap_err().to_string();
    assert_eq!(again, "it cannot be taken back: it has been already");
}

#[test]
fn what_has_changed_since_is_not_destroyed() {
    let bench = Bench::new();
    let store = &bench.store;
    let day = date(2026, 12, 26);
    let session = store
        .write(|w| {
            w.insert(
                Source::User,
                PlannedSession::with_workout(day, workout("Tempo")),
            )
        })
        .unwrap()
        .id;
    let moved = |to| Change::MoveSession {
        id: session,
        revision: None,
        to,
    };
    let refused = |id, words: &str| {
        let before = content(store);
        let error = undo(store, id).unwrap_err().to_string();
        assert_eq!(error, format!("it cannot be taken back: {words}"));
        assert_eq!(content(store), before);
        let status = store.read(|r| r.get(id)).unwrap().data.status;
        assert_eq!(status, ProposalStatus::Accepted);
    };

    // The first change of the draft could be undone; nothing of it is.
    let id = accept(
        store,
        vec![Change::SetProfile(ftp(205)), moved(date(2026, 12, 27))],
    );
    store
        .write(|w| w.edit(session, |s| s.notes = "Early.".to_owned()))
        .unwrap();
    refused(id, "\"Tempo\" has been changed since");

    let id = accept(store, vec![moved(date(2026, 12, 29))]);
    store.write(|w| w.delete(session)).unwrap();
    refused(id, "\"Tempo\" has been deleted since");

    let id = accept(store, vec![Change::SetProfile(ftp(210))]);
    store
        .write(|w| w.set_profile(Source::User, ftp(200)))
        .unwrap();
    refused(id, "profile value has been changed since");

    let zoom = |zoom| SettingChange {
        key: ZOOM.spec.key.to_owned(),
        value: SettingValue::Integer(zoom),
    };
    let id = accept(store, vec![Change::SetSetting(zoom(80))]);
    let own = SettingValue::Integer(90);
    store
        .write(|w| w.set_setting(Source::User, ZOOM.spec.key, &own))
        .unwrap();
    refused(id, "the setting \"Zoom\" has been changed since");

    // A plan the rider has gone on with.
    let create = Change::CreatePlan {
        plan: example_plan(),
        follow: None,
    };
    let id = accept(store, vec![create]);
    let plan = store.read(|r| Ok(r.all::<Plan>()?[0].id)).unwrap();
    let own = PlannedSession {
        plan: Some(plan),
        ..PlannedSession::new(day, "My own")
    };
    store.write(|w| w.insert(Source::User, own)).unwrap();
    refused(id, "sessions or workouts have been added to its plan since");
}

#[test]
fn only_what_was_carried_out_can_be_taken_back() {
    let bench = Bench::new();
    let store = &bench.store;
    let draft = Draft {
        changes: vec![Change::SetProfile(ftp(205))],
        reason: "Because.".to_owned(),
        evidence: Vec::new(),
        about: None,
        expires_at: None,
    };
    let id = store.write(|w| w.propose(Source::App, draft)).unwrap().id;
    assert!(matches!(undo(store, id), Err(Error::CannotUndo(_))));
    store.write(|w| w.decline(id, "No.")).unwrap();
    assert!(matches!(undo(store, id), Err(Error::CannotUndo(_))));
    let ftp = store.read(|r| Ok(r.profile()?.series(ProfileField::Ftp).count()));
    assert_eq!(ftp.unwrap(), 0);
}

/// Two free changes of the same session, taken back in turn: after the second the session is
/// as the first had left it, though its revision is another.
#[test]
fn of_two_changes_of_one_thing_both_can_be_taken_back() {
    let bench = Bench::new();
    let store = &bench.store;
    let session = PlannedSession::new(date(2026, 12, 28), "Easy hour");
    let id = store.write(|w| w.insert(Source::User, session)).unwrap().id;
    let day = |store: &Store| store.read(|r| r.get(id)).unwrap().data.date;
    let to = |day| {
        vec![Change::MoveSession {
            id,
            to: day,
            revision: None,
        }]
    };
    let first = accept(store, to(date(2026, 12, 29)));
    let second = accept(store, to(date(2026, 12, 30)));
    let third = accept(store, to(date(2026, 12, 31)));
    // Not before those after it.
    assert!(matches!(undo(store, first), Err(Error::CannotUndo(_))));
    undo(store, third).unwrap();
    assert_eq!(day(store), date(2026, 12, 30));
    undo(store, second).unwrap();
    assert_eq!(day(store), date(2026, 12, 29));
    undo(store, first).unwrap();
    assert_eq!(day(store), date(2026, 12, 28));

    // What the rider has changed himself in between is still not lost.
    let first = accept(store, to(date(2026, 12, 29)));
    let second = accept(store, to(date(2026, 12, 30)));
    undo(store, second).unwrap();
    store
        .write(|w| w.edit(id, |session| session.title = "Mine".to_owned()))
        .unwrap();
    assert!(matches!(undo(store, first), Err(Error::CannotUndo(_))));
}

/// A plan with a session on each of the days that are left of this week, followed or not.
fn small_plan(store: &Store) -> (Id<Plan>, Vec<Id<PlanSession>>) {
    store
        .write(|w| {
            let file = common::plan_file(
                "Small",
                &[
                    (1, PlanDay::Friday, "Fri"),
                    (1, PlanDay::Saturday, "Sat"),
                    (2, PlanDay::Monday, "Mon"),
                ],
            );
            let plan = w.import_plan(Source::User, &file)?.plan;
            let slots = w.plan_sessions_of(plan)?.iter().map(|s| s.id).collect();
            Ok((plan, slots))
        })
        .unwrap()
}

fn follow(id: Id<Plan>) -> Change {
    Change::FollowPlan {
        id,
        revision: None,
        follow: Follow {
            starts: Some(date(2026, 12, 21)),
            ..Follow::default()
        },
    }
}

#[test]
fn following_stopping_and_the_changes_of_a_followed_plan_are_taken_back() {
    let bench = Bench::new();
    let store = &bench.store;
    let (plan, slots) = small_plan(store);
    let unfollowed = content(store);
    let followed = accept(store, vec![follow(plan)]);
    let on_calendar = content(store);
    assert_ne!(on_calendar, unfollowed);
    bench.wait(Duration::from_secs(60));

    let mut changed = store.read(|r| r.get(slots[0])).unwrap().data;
    changed.week = 2;
    let added = PlanSession {
        week: 2,
        day: PlanDay::Friday,
        title: "Added".to_owned(),
        ..changed.clone()
    };
    let changes = accept(
        store,
        vec![
            Change::ChangePlanSession {
                id: slots[0],
                revision: None,
                session: changed,
            },
            Change::AddPlanSession(added),
            Change::RemovePlanSession {
                id: slots[1],
                revision: None,
            },
            Change::DuplicatePlan {
                id: plan,
                revision: None,
                name: None,
            },
        ],
    );
    assert_ne!(content(store), on_calendar);
    undo(store, changes).unwrap();
    assert_eq!(content(store), on_calendar);

    let stopped = accept(
        store,
        vec![Change::StopPlan {
            id: plan,
            revision: None,
        }],
    );
    assert!(store.read(|r| r.sessions_of(plan)).unwrap().is_empty());
    undo(store, stopped).unwrap();
    assert_eq!(content(store), on_calendar);
    undo(store, followed).unwrap();
    assert_eq!(content(store), unfollowed);
}

/// What was accepted while the plan was not followed, and is taken back once it is, does
/// not leave the calendar saying other than the plan.
#[test]
fn a_change_taken_back_after_the_plan_was_followed_reaches_the_calendar() {
    let bench = Bench::new();
    let store = &bench.store;
    let (plan, slots) = small_plan(store);
    let mut changed = store.read(|r| r.get(slots[0])).unwrap().data;
    changed.title = "Renamed".to_owned();
    let change = accept(
        store,
        vec![Change::ChangePlanSession {
            id: slots[0],
            revision: None,
            session: changed,
        }],
    );
    let removal = accept(
        store,
        vec![Change::RemovePlanSession {
            id: slots[1],
            revision: None,
        }],
    );
    store
        .write(|w| w.follow(plan, date(2026, 12, 21), 1))
        .unwrap();
    let titles = || {
        let rows = store.read(|r| r.sessions_of(plan)).unwrap();
        rows.into_iter().map(|r| r.data.title).collect::<Vec<_>>()
    };
    assert_eq!(titles(), ["Renamed", "Mon"]);
    undo(store, removal).unwrap();
    assert_eq!(titles(), ["Renamed", "Sat", "Mon"]);
    undo(store, change).unwrap();
    assert_eq!(titles(), ["Fri", "Sat", "Mon"]);
}

#[test]
fn following_and_stopping_are_not_taken_back_over_what_the_plan_gained_since() {
    let bench = Bench::new();
    let store = &bench.store;
    let (plan, slots) = small_plan(store);
    let followed = accept(store, vec![follow(plan)]);
    bench.wait(Duration::from_secs(60));
    let added = PlanSession {
        title: "Added".to_owned(),
        week: 2,
        ..store.read(|r| r.get(slots[0])).unwrap().data
    };
    store
        .write(|w| w.add_plan_session(Source::User, added.clone()))
        .unwrap();
    let before = content(store);
    let error = undo(store, followed).unwrap_err().to_string();
    assert_eq!(
        error,
        "it cannot be taken back: its plan has put more on the calendar since"
    );
    assert_eq!(content(store), before);

    let stopped = accept(
        store,
        vec![Change::StopPlan {
            id: plan,
            revision: None,
        }],
    );
    bench.wait(Duration::from_secs(60));
    store
        .write(|w| w.add_plan_session(Source::User, added))
        .unwrap();
    let before = content(store);
    let error = undo(store, stopped).unwrap_err().to_string();
    assert_eq!(
        error,
        "it cannot be taken back: its plan has been changed since"
    );
    assert_eq!(content(store), before);
}
