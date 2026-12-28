//! The session of the calendar that is ridden is left where it is, whichever door would
//! take it away, until the ride is saved or discarded.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::time::Duration;

use coach_app_core::App;
use coach_app_core::library::FileImport;
use coach_app_core::prepare::RideChoice;
use coach_app_core::ride::RideAction;
use coach_core::model::settings::{COACH_FREEDOM, SettingValue};
use coach_core::model::{
    Change, Draft, Follow, Id, LibraryWorkout, Plan, PlanDay, PlanSession, PlannedSession,
    PlannedTest, PlannedWorkout, Proposal, ProposalStatus, Ride, Source,
};
use coach_core::workout::{Step, Target, Workout};
use coach_devices::transport::sim::SimTransport;
use common::{Bench, EXAMPLE_PLAN, TODAY, clock, open};
use jiff::ToSpan as _;
use jiff::civil::Date;

const RIDDEN: &str = "That would take away, move or change the session that is being ridden: \
                      finish or discard the ride first.";

fn draft(change: Change) -> Draft {
    Draft {
        changes: vec![change],
        reason: "r".to_owned(),
        evidence: Vec::new(),
        about: None,
        expires_at: None,
    }
}

/// The ridden entry, the session of the plan it stands for and another one of the plan.
struct Ridden {
    plan: Id<Plan>,
    entry: Id<PlannedSession>,
    slot: Id<PlanSession>,
    other: Id<PlanSession>,
    /// A ride that was there before.
    earlier: Id<Ride>,
    /// The following of the plan, which undone would take the entry away.
    following: Id<Proposal>,
}

fn entry(app: &App, id: Id<PlannedSession>) -> PlannedSession {
    app.store().read(|reader| reader.get(id)).unwrap().data
}

fn session(app: &App, id: Id<PlanSession>) -> PlanSession {
    app.store().read(|reader| reader.get(id)).unwrap().data
}

fn monday(day: Date) -> Date {
    day.saturating_sub(i64::from(day.weekday().to_monday_zero_offset()).days())
}

fn another_day(day: PlanDay) -> PlanDay {
    PlanDay::ALL
        .into_iter()
        .find(|other| *other != day)
        .unwrap()
}

/// Whether the ridden session can be dragged: in the plan, and on the calendar.
fn picked_up(app: &App, ridden: &Ridden, date: Date) -> (bool, bool) {
    let calendar = app.calendar().latest();
    let cards = &calendar.day(date).unwrap().cards;
    let card = cards.iter().find(|card| card.session == Some(ridden.entry));
    let open = app.open_plan_state().latest();
    let days = &open.plan.as_ref().unwrap().week.days;
    let mut sessions = days.iter().flat_map(|day| &day.sessions);
    let session = sessions.find(|session| session.id == ridden.slot);
    (session.unwrap().is_draggable, card.unwrap().drag.is_some())
}

/// Follows the example plan through the coach, and begins the ride of its next session.
async fn begin(bench: &Bench) -> Ridden {
    let app = &bench.app;
    bench.set_rider(190).await;
    bench.connect().await;
    app.choose(RideChoice::Free).await.unwrap();
    app.start_ride().await.unwrap();
    bench.ride_for(Duration::from_secs(60)).await;
    app.act(RideAction::Save);
    let earlier = bench.end().await.ride.unwrap();
    app.leave_ride();

    let imported = app.import_file(EXAMPLE_PLAN).await.unwrap();
    let FileImport::Plan { plan, .. } = imported else {
        panic!("{imported:?}");
    };
    let follow = Change::FollowPlan {
        id: plan,
        revision: None,
        follow: Follow {
            starts: Some(monday(TODAY)),
            ..Follow::default()
        },
    };
    let following = app.propose_as_coach(draft(follow)).await.unwrap().id;
    app.accept(following).await.unwrap();
    let next = app.calendar().latest().next.clone().unwrap();
    let slot = entry(app, next.id).slot.unwrap();
    let sessions = app.store().read(|reader| reader.plan_sessions_of(plan));
    let other = sessions.unwrap().into_iter().rfind(|s| s.id != slot);
    app.choose(RideChoice::Session(next.id)).await.unwrap();
    let mut preparation = app.preparation();
    preparation.until(|state| state.can_start).await.unwrap();
    app.start_ride().await.unwrap();
    bench.ride_for(Duration::from_secs(120)).await;
    Ridden {
        plan,
        entry: next.id,
        slot,
        other: other.unwrap().id,
        earlier,
        following,
    }
}

/// Nothing like what is ridden.
fn ten_minutes() -> Workout {
    let step = Step::new(Duration::from_secs(600), Target::percent(40.0));
    Workout::new("Ten easy minutes").step(step)
}

/// Every change the coach could propose that would take the ridden session away.
fn proposals_for(app: &App, ridden: &Ridden) -> Vec<Change> {
    let entry = entry(app, ridden.entry);
    let session = session(app, ridden.slot);
    let later = entry.date.saturating_add(1.day());
    let mut replaced = entry;
    replaced.move_to(later);
    // The same day, and something else to ride.
    let other_workout = Some(PlannedWorkout::from(ten_minutes()));
    let other_content = PlannedSession {
        workout: other_workout.clone(),
        ..self::entry(app, ridden.entry)
    };
    let other_in_plan = PlanSession {
        workout: other_workout,
        ..session.clone()
    };
    let test_instead = PlanSession {
        workout: None,
        test: Some(PlannedTest::Ftp),
        ..session.clone()
    };
    let moved = PlanSession {
        day: another_day(session.day),
        ..session
    };
    let (revision, id, slot, plan) = (None, ridden.entry, ridden.slot, ridden.plan);
    vec![
        Change::RemoveSession { id, revision },
        Change::MoveSession {
            id,
            revision,
            to: later,
        },
        Change::ReplaceSession {
            id,
            revision,
            session: replaced,
        },
        Change::RemovePlanSession { id: slot, revision },
        Change::ChangePlanSession {
            id: slot,
            revision,
            session: moved,
        },
        Change::ReplaceSession {
            id,
            revision,
            session: other_content,
        },
        Change::ChangePlanSession {
            id: slot,
            revision,
            session: other_in_plan,
        },
        Change::ChangePlanSession {
            id: slot,
            revision,
            session: test_instead,
        },
        Change::StopPlan { id: plan, revision },
        Change::RemovePlan { id: plan, revision },
    ]
}

#[tokio::test(start_paused = true)]
async fn every_door_to_the_ridden_session_is_shut_and_opens_again() {
    let bench = Bench::new();
    let app = &bench.app;
    let ridden = begin(&bench).await;
    let before = entry(app, ridden.entry);
    let later = before.date.saturating_add(1.day());
    let planned = session(app, ridden.slot);
    let elsewhere = another_day(planned.day);

    // The rider's own commands.
    let (id, slot, earlier) = (ridden.entry, ridden.slot, ridden.earlier);
    let known = LibraryWorkout {
        code: None,
        plan: None,
        workout: ten_minutes(),
    };
    let known = app.store().write(|w| w.insert(Source::User, known));
    let known = known.unwrap().id;
    let refused = [
        (
            "replace",
            app.replace_plan_session_workout(slot, known).await,
        ),
        ("delete", app.delete_session(id).await),
        ("move", app.move_session(id, later).await.map(drop)),
        ("fulfil", app.fulfil_session(id, earlier).await),
        ("remove from plan", app.remove_plan_session(slot).await),
        (
            "move in plan",
            app.move_plan_session(slot, planned.week, elsewhere)
                .await
                .map(drop),
        ),
        ("stop", app.stop_plan(ridden.plan).await),
        ("delete plan", app.delete_plan(ridden.plan).await),
        ("undo following", app.undo(ridden.following).await),
    ];
    for (door, result) in refused {
        assert_eq!(result.expect_err(door).to_string(), RIDDEN, "{door}");
    }
    assert_eq!(entry(app, id), before);
    assert_eq!(session(app, slot), planned);
    // Neither page lets it be picked up.
    app.open_plan(ridden.plan).await.unwrap();
    assert_eq!(picked_up(app, &ridden, before.date), (false, false));
    let card = app.proposals().latest().find(ridden.following).cloned();
    let card = card.unwrap();
    assert_eq!(card.cannot_undo.as_deref(), Some(RIDDEN));
    assert_eq!(card.offers[0].refused_text.as_deref(), Some(RIDDEN));

    // What the coach proposes waits, and says why: even with leave to move sessions.
    let freedom = SettingValue::Text("plan".to_owned());
    let set = app.set_setting(COACH_FREEDOM.spec.key, freedom);
    set.await.unwrap();
    for change in proposals_for(app, &ridden) {
        let made = app.propose_as_coach(draft(change.clone())).await.unwrap();
        assert_eq!(made.status, ProposalStatus::Pending, "{change:?}");
        let refused = app.accept(made.id).await.expect_err("accept");
        assert_eq!(refused.to_string(), RIDDEN, "{change:?}");
        let card = app.proposals().latest().find(made.id).cloned().unwrap();
        assert_eq!(card.status, ProposalStatus::Pending);
        assert!(card.warnings.iter().any(|w| w == RIDDEN), "{change:?}");
        assert_eq!(card.offers[0].refused_text.as_deref(), Some(RIDDEN));
        app.decline(made.id, "").await.unwrap();
    }

    // Other sessions of the same plan are his to change.
    let other = session(app, ridden.other);
    let day = another_day(other.day);
    let moved = app.move_plan_session(ridden.other, other.week, day);
    moved.await.unwrap();
    app.remove_plan_session(ridden.other).await.unwrap();

    let end = bench.end().await;
    assert_eq!(entry(app, id).ride, end.ride);
    // The ride is over: nothing of it holds the plan any more.
    let mut proposals = app.proposals();
    let free = proposals.until(|state| {
        let card = state.find(ridden.following);
        card.is_some_and(|card| card.cannot_undo.as_deref() != Some(RIDDEN))
    });
    free.await.unwrap();
    app.stop_plan(ridden.plan).await.unwrap();
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn the_doors_open_once_the_ride_is_discarded() {
    let bench = Bench::new();
    let app = &bench.app;
    let ridden = begin(&bench).await;
    app.delete_session(ridden.entry).await.expect_err("ridden");
    app.act(RideAction::Discard);
    bench.end().await;
    app.open_plan(ridden.plan).await.unwrap();
    let date = entry(app, ridden.entry).date;
    assert_eq!(picked_up(app, &ridden, date), (true, true));
    let day = date.saturating_add(1.day());
    app.move_session(ridden.entry, day).await.unwrap();
    app.delete_session(ridden.entry).await.unwrap();
    app.stop_plan(ridden.plan).await.unwrap();
    app.close().await;
}

/// After a crash, while the ride can be carried on.
#[tokio::test(start_paused = true)]
async fn an_interrupted_ride_holds_its_session_until_it_is_saved() {
    let bench = Bench::new();
    let ridden = begin(&bench).await;
    let after = bench.crashed();
    let app = open(&after, &SimTransport::new(3), clock(TODAY));
    let unfinished = app.launched().latest().unfinished[0].clone();
    assert_eq!(unfinished.cannot_carry_on, None);
    for refused in [
        app.delete_session(ridden.entry).await,
        app.remove_plan_session(ridden.slot).await,
        app.undo(ridden.following).await,
    ] {
        assert_eq!(refused.unwrap_err().to_string(), RIDDEN);
    }
    app.save_unfinished(&unfinished.directory).await.unwrap();
    assert!(entry(&app, ridden.entry).ride.is_some());
    app.stop_plan(ridden.plan).await.unwrap();
    app.close().await;
}

/// A change of workout that was accepted before the ride is not taken back during it.
#[tokio::test(start_paused = true)]
async fn another_workout_is_not_taken_back_while_it_is_ridden() {
    let bench = Bench::new();
    let app = &bench.app;
    let ridden = begin(&bench).await;
    app.act(RideAction::Discard);
    bench.end().await;
    app.leave_ride();
    let mut replaced = entry(app, ridden.entry);
    replaced.workout = Some(PlannedWorkout::from(ten_minutes()));
    let change = Change::ReplaceSession {
        id: ridden.entry,
        revision: None,
        session: replaced,
    };
    let made = app.propose_as_coach(draft(change)).await.unwrap();
    app.accept(made.id).await.unwrap();
    app.choose(RideChoice::Session(ridden.entry)).await.unwrap();
    let mut preparation = app.preparation();
    preparation.until(|state| state.can_start).await.unwrap();
    app.start_ride().await.unwrap();
    bench.ride_for(Duration::from_secs(60)).await;
    let refused = app.undo(made.id).await.unwrap_err();
    assert_eq!(refused.to_string(), RIDDEN);
    bench.end().await;
    app.close().await;
}
/// Today's session chosen on the home page is the ride of it, as from the calendar: the
/// same command, and what would take the session away is refused.
#[tokio::test(start_paused = true)]
async fn a_session_ridden_from_the_home_page_is_held_like_any_other() {
    let bench = Bench::new();
    let app = &bench.app;
    bench.set_rider(190).await;
    bench.connect().await;
    common::follow_example(app).await;
    let state = common::home(app).await;
    let today = &state.today.as_ref().unwrap().sessions[0];
    let id = today.id;
    let command = today.offer.as_ref().unwrap().command.clone().unwrap();
    let calendar = serde_json::to_value(&*app.calendar().latest()).unwrap();
    let offered = serde_json::Value::from(command.clone());
    assert!(holds(&calendar, &offered), "not the calendar's: {offered}");

    let command = serde_json::from_value(offered).unwrap();
    app.dispatch(command).await.unwrap();
    let mut preparation = app.preparation();
    preparation.until(|state| state.can_start).await.unwrap();
    app.start_ride().await.unwrap();
    bench.ride_for(Duration::from_secs(120)).await;

    let refused = app.delete_session(id).await.expect_err("ridden");
    assert_eq!(refused.to_string(), RIDDEN);
    app.act(RideAction::Save);
    let end = bench.end().await;
    assert_eq!(entry(app, id).ride, end.ride);
    app.close().await;
}

/// Whether `part` is somewhere in `whole`.
fn holds(whole: &serde_json::Value, part: &serde_json::Value) -> bool {
    use serde_json::Value;
    whole == part
        || match whole {
            Value::Array(all) => all.iter().any(|one| holds(one, part)),
            Value::Object(all) => all.values().any(|one| holds(one, part)),
            _ => false,
        }
}
