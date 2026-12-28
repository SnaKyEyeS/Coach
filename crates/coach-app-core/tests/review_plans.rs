//! Independent review of the plans in the app: what the coach can do without asking, and
//! that what the dialog of following says is what following does.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use coach_app_core::library::FileImport;
use coach_core::model::settings::{COACH_FREEDOM, SettingValue};
use coach_core::model::{
    Change, Draft, GoalEvent, Id, Plan, PlanDay, PlanSession, PlannedSession, ProposalStatus,
    Record, SessionStatus, Standing,
};
use common::Bench;
use jiff::civil::{Date, date};
use serde_json::json;

/// Today is Tuesday 22 December.
const THIS_MONDAY: Date = date(2026, 12, 21);
const NEXT_MONDAY: Date = date(2026, 12, 28);

/// Four weeks with sessions on Tuesday and Friday, and a goal on Saturday of the week of
/// `goal`.
async fn four_weeks(bench: &Bench, goal: Option<&str>) -> Id<Plan> {
    let sessions: Vec<_> = (1..=4)
        .flat_map(|week| ["tuesday", "friday"].map(|day| (week, day)))
        .map(|(week, day)| json!({"week": week, "day": day, "title": format!("{day} {week}")}))
        .collect();
    let mut plan = json!({"format": "coach-plan", "version": 2, "name": "Four", "weeks": 4,
        "sessions": sessions});
    if let Some(goal) = goal {
        plan["goal"] = json!({"name": "Race", "date": goal});
    }
    let brought = bench.app.import("plan.json", plan.to_string().into_bytes());
    let FileImport::Plan { plan, .. } = brought.await.unwrap() else {
        panic!("it is a plan");
    };
    plan
}

fn entries(bench: &Bench) -> Vec<Record<PlannedSession>> {
    let store = bench.app.store();
    store.read(|r| r.all::<PlannedSession>()).unwrap()
}

fn plan_sessions(bench: &Bench, plan: Id<Plan>) -> Vec<Record<PlanSession>> {
    let store = bench.app.store();
    store.read(|r| r.plan_sessions_of(plan)).unwrap()
}

async fn leave_plans_to_the_coach(bench: &Bench) {
    let value = SettingValue::Text("plan".to_owned());
    bench
        .app
        .set_setting(COACH_FREEDOM.spec.key, value)
        .await
        .unwrap();
}

async fn propose(bench: &Bench, changes: Vec<Change>) -> ProposalStatus {
    let draft = Draft {
        changes,
        reason: "r".to_owned(),
        evidence: Vec::new(),
        about: None,
        expires_at: None,
    };
    bench.app.propose_as_coach(draft).await.unwrap().status
}

/// However free the coach is, taking sessions off the calendar is asked. A plan followed
/// from its third week has no place for a session of its first: moving all of them there
/// is stopping the plan by another name.
#[tokio::test(start_paused = true)]
async fn the_coach_cannot_empty_the_calendar_by_moving_sessions_into_weeks_left_out() {
    let bench = Bench::new();
    let plan = four_weeks(&bench, None).await;
    leave_plans_to_the_coach(&bench).await;
    bench.app.follow_plan(plan, NEXT_MONDAY, 3).await.unwrap();
    let before = entries(&bench).len();
    assert_eq!(before, 4);
    let moves = plan_sessions(&bench, plan)
        .into_iter()
        .filter(|session| session.data.week >= 3)
        .map(|session| Change::ChangePlanSession {
            id: session.id,
            revision: None,
            session: PlanSession {
                week: 1,
                ..session.data
            },
        })
        .collect();
    let status = propose(&bench, moves).await;
    assert_eq!(
        (status, entries(&bench).len()),
        (ProposalStatus::Pending, before),
        "the rider was not asked"
    );
    bench.app.close().await;
}

/// Everything else that the coach is free to do leaves every entry on the calendar, and
/// whether a plan is followed.
#[tokio::test(start_paused = true)]
async fn what_the_coach_does_without_asking_follows_and_stops_nothing() {
    let bench = Bench::new();
    let plan = four_weeks(&bench, Some("2027-01-16")).await;
    leave_plans_to_the_coach(&bench).await;
    bench.app.follow_plan(plan, THIS_MONDAY, 1).await.unwrap();
    let there: Vec<_> = entries(&bench).iter().map(|entry| entry.id).collect();
    let standing = || {
        let store = bench.app.store();
        store.read(|r| r.get(plan)).unwrap().data.standing
    };
    let followed = standing();
    assert!(matches!(followed, Standing::Followed { .. }));
    let first = plan_sessions(&bench, plan)[0].clone();
    let written = bench.app.store().read(|r| r.get(plan)).unwrap().data;
    let changes = [
        // Whatever it says of its standing.
        Change::ReplacePlan {
            id: plan,
            revision: None,
            plan: Plan {
                name: "Other".to_owned(),
                goal: Some(GoalEvent {
                    name: "Race".to_owned(),
                    date: None,
                    notes: String::new(),
                }),
                weeks: 9,
                standing: Standing::NotFollowed,
                ..written
            },
        },
        Change::DuplicatePlan {
            id: plan,
            revision: None,
            name: None,
        },
        Change::AddPlanSession(PlanSession {
            week: 4,
            day: PlanDay::Sunday,
            title: "More".to_owned(),
            ..first.data.clone()
        }),
        Change::ChangePlanSession {
            id: first.id,
            revision: None,
            session: PlanSession {
                week: 2,
                day: PlanDay::Sunday,
                ..first.data.clone()
            },
        },
    ];
    for change in changes {
        assert_eq!(
            propose(&bench, vec![change]).await,
            ProposalStatus::Accepted
        );
        assert_eq!(standing(), followed);
        let now: Vec<_> = entries(&bench).iter().map(|entry| entry.id).collect();
        assert!(there.iter().all(|entry| now.contains(entry)));
    }
    let store = bench.app.store();
    let plans = store.read(|r| r.all::<Plan>()).unwrap();
    let followed = plans
        .iter()
        .filter(|plan| matches!(plan.data.standing, Standing::Followed { .. }));
    assert_eq!((plans.len(), followed.count()), (2, 1));
    // One change that is asked makes the whole of a proposal wait.
    let both = vec![
        Change::DuplicatePlan {
            id: plan,
            revision: None,
            name: Some("Again".to_owned()),
        },
        Change::StopPlan {
            id: plan,
            revision: None,
        },
    ];
    assert_eq!(propose(&bench, both).await, ProposalStatus::Pending);
    bench.app.close().await;
}

/// The dialog works out by itself what following would place: for every choice it has to
/// come to what the store then does, also beside what was ridden before.
#[tokio::test(start_paused = true)]
async fn the_dialog_says_what_following_then_does() {
    let bench = Bench::new();
    let app = &bench.app;
    let plan = four_weeks(&bench, Some("2027-01-09")).await;
    app.follow_plan(plan, THIS_MONDAY, 1).await.unwrap();
    let ridden = entries(&bench)[1].id;
    let done = |session: &mut PlannedSession| session.status = SessionStatus::Done;
    app.store().write(|w| w.edit(ridden, done)).unwrap();
    app.stop_plan(plan).await.unwrap();
    let mut followed = 0;
    for starts in [
        None,
        Some(THIS_MONDAY),
        Some(date(2027, 1, 4)),
        Some(date(2027, 1, 11)),
    ] {
        for from_week in [None, Some(1), Some(2), Some(4)] {
            let on_goal = starts.is_none() && from_week == Some(1);
            let asked = app.preview_follow(plan, starts, on_goal, from_week);
            let dialog = asked.await.unwrap();
            let before = entries(&bench).len();
            let made = app
                .follow_plan(plan, dialog.starts_date, dialog.from_week)
                .await;
            assert_eq!(
                made.is_err(),
                dialog.offer.refused_text.is_some(),
                "{dialog:?}"
            );
            let added = entries(&bench).len() - before;
            if made.is_ok() {
                let says = match added {
                    0 => "Nothing goes".to_owned(),
                    1 => "1 session goes".to_owned(),
                    more => format!("{more} sessions go"),
                };
                let text = &dialog.places_text;
                assert!(text.starts_with(&says), "{added}: {text}");
                app.stop_plan(plan).await.unwrap();
                followed += 1;
            }
        }
    }
    assert!(followed > 8, "{followed}");
    app.close().await;
}

/// Other ways round the question: a plan that is made longer first, a copy that is followed
/// beside it, a week before the start among changes that are harmless, a day gone by.
#[tokio::test(start_paused = true)]
async fn no_way_round_the_question_takes_an_entry_off() {
    let bench = Bench::new();
    let app = &bench.app;
    let plan = four_weeks(&bench, None).await;
    leave_plans_to_the_coach(&bench).await;
    let copy = app.duplicate_plan(plan, None).await.unwrap();
    app.follow_plan(plan, NEXT_MONDAY, 2).await.unwrap();
    app.follow_plan(copy, THIS_MONDAY, 1).await.unwrap();
    let before = entries(&bench);
    let revision = None;
    let written = app.store().read(|r| r.get(plan)).unwrap().data;
    let longer = Change::ReplacePlan {
        id: plan,
        revision,
        plan: Plan {
            weeks: 9,
            ..written
        },
    };
    let of = |plan: Id<Plan>, title: &str| {
        let sessions = plan_sessions(&bench, plan).into_iter();
        let mut found = sessions.filter(|session| session.data.title == title);
        found.next().unwrap()
    };
    let to = |session: &Record<PlanSession>, week: u16, day: PlanDay| Change::ChangePlanSession {
        id: session.id,
        revision: None,
        session: PlanSession {
            week,
            day,
            ..session.data.clone()
        },
    };
    let (last, ahead) = (of(plan, "friday 4"), of(copy, "friday 3"));
    for changes in [
        // Moved out of the way first, then before the start.
        vec![
            longer,
            to(&last, 9, PlanDay::Friday),
            to(&last, 1, PlanDay::Friday),
        ],
        vec![to(&ahead, 1, PlanDay::Monday)],
        vec![
            Change::DuplicatePlan {
                id: copy,
                revision,
                name: None,
            },
            Change::StopPlan { id: copy, revision },
        ],
    ] {
        assert_eq!(propose(&bench, changes).await, ProposalStatus::Pending);
        assert_eq!(entries(&bench), before);
    }
    app.close().await;
}
