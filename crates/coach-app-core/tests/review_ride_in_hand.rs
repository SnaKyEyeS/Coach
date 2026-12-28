//! Independent review of the session that is being ridden: the doors that are shut, and what
//! the ride says once it is saved where one was left open. Today is Tuesday 22 December.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::time::Duration;

use coach_app_core::App;
use coach_app_core::prepare::RideChoice;
use coach_core::model::settings::{COACH_FREEDOM, SettingValue};
use coach_core::model::{
    Change, Draft, Id, LibraryWorkout, Plan, PlanSession, PlannedSession, PlannedWorkout,
    ProposalStatus, SessionStatus, Source,
};
use coach_core::workout::{Step, Target, Workout};
use coach_devices::transport::sim::SimTransport;
use common::{Bench, TODAY, clock, open};
use jiff::ToSpan as _;

struct Ridden {
    plan: Id<Plan>,
    entry: Id<PlannedSession>,
    slot: Id<PlanSession>,
}

fn entry(app: &App, id: Id<PlannedSession>) -> PlannedSession {
    app.store().read(|r| r.get(id)).unwrap().data
}

/// The next session of the example plan has been ridden for two minutes.
async fn begin(bench: &Bench) -> Ridden {
    let app = &bench.app;
    let plan = common::follow_example(app).await;
    bench.set_rider(190).await;
    bench.connect().await;
    let next = app.calendar().latest().next.clone().unwrap().id;
    app.choose(RideChoice::Session(next)).await.unwrap();
    let mut preparation = app.preparation();
    preparation.until(|state| state.can_start).await.unwrap();
    app.start_ride().await.unwrap();
    bench.ride_for(Duration::from_secs(120)).await;
    Ridden {
        plan,
        entry: next,
        slot: entry(app, next).slot.unwrap(),
    }
}

fn draft(change: Change) -> Draft {
    Draft {
        changes: vec![change],
        reason: "r".to_owned(),
        evidence: Vec::new(),
        about: None,
        expires_at: None,
    }
}

/// Ten minutes that are nothing like what is ridden.
fn other_workout() -> Workout {
    let step = Step::new(Duration::from_secs(600), Target::percent(40.0));
    Workout::new("Ten easy minutes").step(step)
}

#[tokio::test(start_paused = true)]
async fn a_rewriting_waits_for_the_ride_and_that_of_another_plan_does_not() {
    let bench = Bench::new();
    let app = &bench.app;
    let ridden = begin(&bench).await;
    let other = app.duplicate_plan(ridden.plan, None).await.unwrap();
    app.follow_plan(other, common::EXAMPLE_START, 1)
        .await
        .unwrap();
    let file = app.store().read(|r| r.export_plan(ridden.plan)).unwrap();
    for (plan, is_free) in [(ridden.plan, false), (other, true)] {
        let mut file = file.clone();
        file.name = format!("{} anew", file.name);
        let rewrite = Change::RewritePlan {
            id: plan,
            revision: None,
            plan: file,
            follow: None,
        };
        let made = app.propose_as_coach(draft(rewrite)).await.unwrap();
        assert_eq!(app.accept(made.id).await.is_ok(), is_free);
    }
    let end = bench.end().await;
    assert_eq!(entry(app, ridden.entry).ride, end.ride);
    app.close().await;
}

/// Skipped, taken up again, or its workout gone from the library: it is done all the same.
#[tokio::test(start_paused = true)]
async fn a_session_that_was_skipped_or_lost_its_workout_meanwhile_is_done_by_the_ride() {
    for door in 0..3 {
        let bench = Bench::new();
        let app = &bench.app;
        let ridden = begin(&bench).await;
        let origin = entry(app, ridden.entry).workout.unwrap().origin.unwrap().id;
        match door {
            0 => app.skip_session(ridden.entry).await.unwrap(),
            1 => app.restore_session(ridden.entry).await.unwrap(),
            _ => app.delete_workout(origin).await.unwrap(),
        }
        let end = bench.end().await;
        let after = entry(app, ridden.entry);
        assert_eq!((after.status, after.ride), (SessionStatus::Done, end.ride));
        assert_eq!(after.date, TODAY);
        app.close().await;
    }
}

/// Another workout is put in the place of the one that is being ridden, on the same day: by
/// the rider in the plan, and by a coach who is free to change sessions. The ride is judged
/// by what was planned when it was ridden, not by a workout that he never saw.
async fn is_judged_by_what_was_ridden(is_by_coach: bool) {
    let bench = Bench::new();
    let app = &bench.app;
    let ridden = begin(&bench).await;
    let before = entry(app, ridden.entry);
    let was_accepted = if is_by_coach {
        let freedom = SettingValue::Text("sessions".to_owned());
        let set = app.set_setting(COACH_FREEDOM.spec.key, freedom);
        set.await.unwrap();
        let change = Change::ReplaceSession {
            id: ridden.entry,
            revision: None,
            session: PlannedSession {
                workout: Some(PlannedWorkout::from(other_workout())),
                ..before.clone()
            },
        };
        let made = app.propose_as_coach(draft(change)).await.unwrap();
        made.status == ProposalStatus::Accepted
    } else {
        let known = LibraryWorkout {
            code: None,
            plan: None,
            workout: other_workout(),
        };
        let known = app.store().write(|w| w.insert(Source::User, known));
        let known = known.unwrap().id;
        app.replace_plan_session_workout(ridden.slot, known)
            .await
            .is_ok()
    };
    let end = bench.end().await;
    app.open_ride(end.ride.unwrap()).await.unwrap();
    let review = app.review().latest();
    let planned = review.ride().unwrap().planned.clone().unwrap();
    let length = before.workout.unwrap().workout.duration().as_secs_f64();
    assert_eq!(
        planned.planned.duration.map(|span| span.s),
        Some(length),
        "by the coach: {is_by_coach}, let through: {was_accepted}: \"{}\"",
        planned.text
    );
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_ride_is_not_judged_by_a_workout_the_rider_put_there_while_he_rode() {
    is_judged_by_what_was_ridden(false).await;
}

#[tokio::test(start_paused = true)]
async fn a_ride_is_not_judged_by_a_workout_the_coach_put_there_while_it_was_ridden() {
    is_judged_by_what_was_ridden(true).await;
}

/// A ride that was interrupted more than a day ago cannot be carried on, and can still be
/// saved: its session has to be there then.
#[tokio::test(start_paused = true)]
async fn a_ride_that_can_only_be_saved_holds_its_session_too() {
    let bench = Bench::new();
    let ridden = begin(&bench).await;
    let after = bench.crashed();
    let day = TODAY.saturating_add(2.days());
    let app = open(&after, &SimTransport::new(3), clock(day));
    let unfinished = app.launched().latest().unfinished[0].clone();
    assert!(unfinished.cannot_carry_on.is_some());
    let stopped = app.stop_plan(ridden.plan).await;
    app.save_unfinished(&unfinished.directory).await.unwrap();
    let left = app.store().read(|r| r.find(ridden.entry)).unwrap();
    assert!(
        left.is_some_and(|entry| entry.data.ride.is_some()),
        "the ride is saved without its session; the plan was stopped: {stopped:?}"
    );
    app.close().await;
}
