//! Proposals through the tools: the rider's answers, the coach's freedom, and
//! what it is refused.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::sync::Arc;
use std::time::Duration;

use coach_app_core::coach::SessionChange;
use coach_app_core::library::FileImport;
use coach_app_core::proposals::ProposalCard;
use coach_core::model::Source;
use coach_core::model::settings::{COACH_FREEDOM, SettingValue};
use coach_core::model::{PlannedSession, ProfileField, ProfileValue, SessionStatus};
use coach_mcp::ServeOptions;
use common::{Bench, Told, call, client};
use serde_json::{Value, json};

/// The next session still to do: its identifier, day and revision.
async fn next_session(bench: &Bench) -> (Value, String, u64) {
    let calendar = bench.get("get_calendar", json!({})).await;
    let weeks = calendar["weeks"].as_array().unwrap();
    for day in weeks
        .iter()
        .flat_map(|week| week["days"].as_array().unwrap())
    {
        let date = day["date"].as_str().unwrap();
        for entry in day["entries"].as_array().unwrap() {
            if entry["status"] == "planned" && date > "2026-12-22" {
                let revision = entry["revision"].as_u64().unwrap();
                return (entry["session_id"].clone(), date.to_owned(), revision);
            }
        }
    }
    panic!("nothing planned: {calendar}");
}

async fn day_of(bench: &Bench, session: &Value) -> String {
    let id = session.as_str().unwrap().parse().unwrap();
    let stored = bench.app.planned_session(id).await.unwrap();
    stored.data.date.to_string()
}

fn move_to(session: &Value, to: &str) -> Value {
    json!({"reason": "A rest day helps.", "changes": [{"move_session": {"id": session, "to": to}}]})
}

/// Calls a tool while the rider looks at what comes and answers it.
async fn answered(
    bench: &Bench,
    tool: &str,
    arguments: Value,
    answer: impl AsyncFnOnce(Arc<ProposalCard>),
) -> Told {
    let mut proposals = bench.app.proposals();
    let before: Vec<_> = proposals
        .latest()
        .pending
        .iter()
        .map(|card| card.id)
        .collect();
    let rider = async {
        let state = proposals
            .until(|state| state.pending.iter().any(|card| !before.contains(&card.id)))
            .await
            .unwrap();
        let card = state
            .pending
            .iter()
            .find(|card| !before.contains(&card.id))
            .unwrap();
        answer(Arc::new(card.clone())).await;
    };
    let (told, ()) = tokio::join!(call(&bench.client, tool, arguments), rider);
    told
}

#[tokio::test]
async fn accepted_is_applied_and_declined_is_not() {
    let bench = Bench::new().await;
    let (session, date, _) = next_session(&bench).await;

    let told = answered(
        &bench,
        "propose",
        move_to(&session, "2027-02-01"),
        async |card| {
            assert_eq!(card.reason, "A rest day helps.");
            bench.app.decline(card.id, "Not this week.").await.unwrap();
        },
    )
    .await
    .json();
    assert_eq!(told["outcome"], "declined");
    assert_eq!(told["rider_comment"], "Not this week.");
    assert!(
        told["meaning"]
            .as_str()
            .unwrap()
            .starts_with("The rider said no")
    );
    assert_eq!(day_of(&bench, &session).await, date);

    let told = answered(
        &bench,
        "propose",
        move_to(&session, "2027-02-01"),
        async |card| {
            bench.app.accept(card.id).await.unwrap();
        },
    )
    .await
    .json();
    assert_eq!(told["outcome"], "accepted");
    assert!(told["changes"][0].as_str().unwrap().contains("moves to"));
    assert_eq!(day_of(&bench, &session).await, "2027-02-01");

    let calls = bench.app.coach_calls(5).await.unwrap();
    let outcomes: Vec<&str> = calls
        .iter()
        .filter(|call| call.tool == "propose")
        .map(|call| call.outcome.as_str())
        .collect();
    assert_eq!(outcomes, ["accepted", "declined"]);
}

#[tokio::test]
async fn without_an_answer_in_time_it_stays_pending() {
    let bench = Bench::with_wait(Duration::from_millis(100)).await;
    let (session, date, _) = next_session(&bench).await;
    let told = bench.get("propose", move_to(&session, "2027-02-01")).await;
    assert_eq!(told["outcome"], "pending");
    let meaning = told["meaning"].as_str().unwrap();
    assert!(meaning.contains("not answered yet"), "{meaning}");
    assert_eq!(day_of(&bench, &session).await, date);
    let listed = bench.get("list_proposals", json!({})).await;
    let pending = listed["pending"].as_array().unwrap();
    assert!(pending.iter().any(|one| one["id"] == told["proposal_id"]));
    // Accepted later, it shows there.
    let id = told["proposal_id"].as_str().unwrap().parse().unwrap();
    bench.app.accept(id).await.unwrap();
    let listed = bench.get("list_proposals", json!({})).await;
    assert_eq!(listed["recent"][0]["outcome"], "accepted");
    assert_eq!(day_of(&bench, &session).await, "2027-02-01");
}

/// The look at a ride has nobody to answer it: the call returns at once.
#[tokio::test]
async fn where_nobody_can_answer_a_proposal_does_not_wait() {
    let bench = Bench::new().await;
    let (session, date, _) = next_session(&bench).await;
    let to = jiff::civil::Date::tomorrow(date.parse().unwrap()).unwrap();
    bench.app.set_coach_unattended(true);
    let before = bench.app.proposals().latest().pending.len();
    let arguments = move_to(&session, &to.to_string());
    let call = call(&bench.client, "propose", arguments);
    let told = tokio::time::timeout(Duration::from_secs(10), call)
        .await
        .expect("it does not wait");
    let told = format!("{told:?}");
    assert!(told.contains("pending"), "{told}");
    assert_eq!(bench.app.proposals().latest().pending.len(), before + 1);
    assert_eq!(day_of(&bench, &session).await, date);
}

#[tokio::test]
async fn one_that_a_newer_one_replaced_is_not_told_as_left_undecided() {
    let bench = Bench::new().await;
    let (session, date, _) = next_session(&bench).await;
    let told = answered(
        &bench,
        "propose",
        move_to(&session, "2027-02-01"),
        async |_| {
            // About the same session, from another Claude Code of the rider's.
            let second = client(&bench.app, ServeOptions::default()).await;
            let mut proposals = bench.app.proposals();
            let before = proposals.latest().pending.len();
            let decline = async {
                let state = proposals
                    .until(|state| state.pending.iter().any(|card| card.reason == "Newer."))
                    .await
                    .unwrap();
                assert_eq!(state.pending.len(), before);
                let newer = state.pending.iter().find(|card| card.reason == "Newer.");
                bench.app.decline(newer.unwrap().id, "").await.unwrap();
            };
            let mut newer = move_to(&session, "2027-02-02");
            newer["reason"] = "Newer.".into();
            let (_, ()) = tokio::join!(call(&second, "propose", newer), decline);
        },
    )
    .await
    .json();
    assert_eq!(told["outcome"], "closed", "{told}");
    let meaning = told["meaning"].as_str().unwrap();
    assert!(
        meaning.contains("replaced by a newer proposal") && meaning.contains("not said no"),
        "{meaning}"
    );
    assert_eq!(day_of(&bench, &session).await, date);
    let listed = bench.get("list_proposals", json!({})).await;
    let closed = listed["recent"]
        .as_array()
        .unwrap()
        .iter()
        .find(|card| card["id"] == told["proposal_id"])
        .unwrap();
    assert_eq!(closed["outcome"], "closed");
    assert_eq!(closed["closed_because"], "replaced by a newer proposal");
}

/// The coach is told which of its changes a newer proposal has taken over, or it would take
/// them for made.
#[tokio::test]
async fn what_a_newer_one_took_over_is_not_told_as_accepted() {
    let bench = Bench::with_wait(Duration::from_millis(50)).await;
    let (session, _, _) = next_session(&bench).await;
    let mut both = move_to(&session, "2027-02-01");
    let easy = json!({"create_session": {"date": "2027-02-03", "title": "Easy hour"}});
    both["changes"].as_array_mut().unwrap().push(easy);
    let first = bench.get("propose", both).await;
    assert_eq!(first.get("taken_over"), None, "{first}");
    bench.get("propose", move_to(&session, "2027-02-02")).await;
    let id = &first["proposal_id"];
    let listed = |of: Value, which: &str| {
        let mut all = of[which].as_array().unwrap().clone().into_iter();
        all.find(|card| card["id"] == *id).unwrap()
    };
    let waiting = listed(bench.get("list_proposals", json!({})).await, "pending");
    assert_eq!(waiting["changes"].as_array().unwrap().len(), 1);
    let taken = waiting["taken_over"][0].as_str().unwrap();
    assert!(
        taken.contains("Mon 1 Feb") && taken.contains("replaced by a newer"),
        "{taken}"
    );

    bench
        .app
        .accept(id.as_str().unwrap().parse().unwrap())
        .await
        .unwrap();
    let done = listed(bench.get("list_proposals", json!({})).await, "recent");
    assert_eq!(done["outcome"], "accepted");
    let meaning = done["meaning"].as_str().unwrap();
    assert!(
        meaning.contains("what is in `taken_over` was not done"),
        "{meaning}"
    );
}

#[tokio::test]
async fn freedom_applies_at_once_but_never_to_figures_and_settings() {
    let bench = Bench::with_wait(Duration::from_millis(100)).await;
    bench
        .app
        .set_setting(
            COACH_FREEDOM.spec.key,
            SettingValue::Text("plan".to_owned()),
        )
        .await
        .unwrap();
    let (session, _, _) = next_session(&bench).await;
    let told = bench.get("propose", move_to(&session, "2027-02-01")).await;
    assert_eq!(told["outcome"], "applied");
    assert_eq!(day_of(&bench, &session).await, "2027-02-01");
    // It is still recorded.
    let listed = bench.get("list_proposals", json!({})).await;
    assert_eq!(listed["recent"][0]["id"], told["proposal_id"]);
    // The rider takes it back, and the coach sees that he has.
    let id = told["proposal_id"].as_str().unwrap().parse().unwrap();
    bench.app.undo(id).await.unwrap();
    assert_ne!(day_of(&bench, &session).await, "2027-02-01");
    let listed = bench.get("list_proposals", json!({})).await;
    assert_eq!(listed["recent"][0]["outcome"], "undone");
    let meaning = listed["recent"][0]["meaning"].as_str().unwrap();
    assert!(meaning.contains("took it back"), "{meaning}");

    let ftp = bench.app.rider().latest().value(ProfileField::Ftp).cloned();
    for change in [
        json!({"set_profile": {"value": {"ftp_w": 230}}}),
        json!({"set_setting": {"key": "strava.publish", "value": "never"}}),
    ] {
        let arguments = json!({"reason": "r", "changes": [change]});
        let told = bench.get("propose", arguments).await;
        assert_eq!(told["outcome"], "pending", "{told}");
    }
    assert_eq!(
        bench.app.rider().latest().value(ProfileField::Ftp).cloned(),
        ftp
    );
    assert_eq!(ftp, Some(ProfileValue::Ftp(210)));

    let own = json!({"reason": "r", "changes": [{"set_setting": {"key": "coach.freedom", "value": "plan"}}]});
    assert_eq!(
        bench.call("propose", own).await.error(),
        "changes[0]: coach.freedom: only the rider changes how the coach may act; tell the rider that \
         it is in the settings"
    );
}

#[tokio::test(start_paused = true)]
async fn a_session_that_is_in_the_calendar_already_is_refused_with_why() {
    let bench = Bench::new().await;
    let arguments = json!({"reason": "r", "changes": [
        {"create_session": {"date": "2027-02-03", "title": "Easy hour", "duration_s": 3600}},
    ]});
    let there = PlannedSession::new(jiff::civil::date(2027, 2, 3), "Easy hour");
    bench
        .app
        .store()
        .write(|writer| writer.insert(Source::User, there))
        .unwrap();
    let refused = bench.call("propose", arguments).await;
    assert_eq!(
        refused.error(),
        "Easy hour is in the calendar on Wed 3 Feb already."
    );
}

#[tokio::test]
async fn what_cannot_work_is_refused_at_once() {
    let bench = Bench::new().await;
    let (session, _, revision) = next_session(&bench).await;
    // The session changed since the coach looked.
    let id = session.as_str().unwrap().parse().unwrap();
    bench.app.skip_session(id).await.unwrap();
    bench.app.restore_session(id).await.unwrap();
    let stale = json!({"reason": "r", "changes": [
        {"move_session": {"id": session, "to": "2027-02-01", "revision": revision}}
    ]});
    assert_eq!(
        bench.call("propose", stale).await.error(),
        format!(
            "the planned session has changed: revision {revision} was seen, it is at {} now",
            revision + 2
        )
    );

    let cases = [
        (
            json!({"reason": "r", "changes": [{"move_session": {"id": session, "to": "soon"}}]}),
            "invalid arguments: changes[0].move_session.to: must be a day like 2026-12-31, not \"soon\"",
        ),
        (
            json!({"reason": "r", "changes": [{"create_session": {"date": "2027-01-01"}}]}),
            "changes[0]: title: is needed without a workout",
        ),
        (
            json!({"reason": "r", "changes": [{"create_session": {"date": "2027-01-01", "workout": {"name": "x", "steps": []}}}]}),
            "changes[0]: workout: steps: ",
        ),
        (
            json!({"reason": "r", "changes": [{"set_profile": {"value": {"ftp_w": 20}}}]}),
            "proposal is not valid: changes[0].set_profile.value.ftp_w: must be from 50 to 600, not 20",
        ),
        (
            json!({"reason": "r", "changes": []}),
            "proposal is not valid: changes: must be 1 to 200 changes, not 0",
        ),
    ];
    for (arguments, expected) in cases {
        let told = bench.call("propose", arguments).await;
        assert!(told.error().contains(expected), "{}", told.text);
    }

    // What was ridden is not planned anew.
    let calendar = bench.get("get_calendar", json!({})).await;
    let done = calendar["weeks"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|week| week["days"].as_array().unwrap())
        .flat_map(|day| day["entries"].as_array().unwrap())
        .find(|entry| entry["status"] == "done" && entry.get("session_id").is_some())
        .unwrap()["session_id"]
        .clone();
    for change in [
        json!({"remove_session": {"id": done}}),
        json!({"move_session": {"id": done, "to": "2027-01-01"}}),
        json!({"change_session": {"id": done, "title": "Other"}}),
    ] {
        let arguments = json!({"reason": "r", "changes": [change]});
        assert_eq!(
            bench.call("propose", arguments).await.error(),
            "changes[0]: the session is done: it stays as it was"
        );
    }
    let pending = bench.get("list_proposals", json!({})).await;
    // Only the one of the demo data.
    assert_eq!(pending["pending"].as_array().unwrap().len(), 1, "{pending}");
}

#[tokio::test]
async fn sessions_and_workouts_are_made_and_changed() {
    let bench = Bench::with_wait(Duration::from_millis(100)).await;
    bench
        .app
        .set_setting(
            COACH_FREEDOM.spec.key,
            SettingValue::Text("plan".to_owned()),
        )
        .await
        .unwrap();
    let steps = json!([{"duration_s": 1800, "target": {"type": "steady", "value": 65, "unit": "percent_ftp"}}]);
    let arguments = json!({"reason": "r", "changes": [
        {"create_workout": {"workout": {"name": "Easy half hour", "steps": steps}, "code": "EZ"}},
        {"create_session": {"date": "2027-02-02", "workout": "SS1", "notes": "Fan on."}},
        {"create_session": {"date": "2027-02-03", "title": "Outdoors", "duration_s": 3600}},
    ]});
    assert_eq!(bench.get("propose", arguments).await["outcome"], "applied");
    let workout = bench.get("get_workout", json!({"code": "EZ"})).await;
    let replace = json!({"reason": "r", "changes": [{"replace_workout": {
        "id": workout["id"], "workout": {"name": "Easy half hour, renamed", "steps": steps}
    }}]});
    assert_eq!(bench.get("propose", replace).await["outcome"], "applied");
    assert_eq!(
        bench.get("get_workout", json!({"code": "EZ"})).await["revision"],
        2
    );

    let week = json!({"from": "2027-02-01", "to": "2027-02-07"});
    let calendar = bench.get("get_calendar", week.clone()).await;
    let entry = entry_with_notes(&calendar, "Fan on.");
    let change = json!({"reason": "r", "changes": [
        {"change_session": {"id": entry["session_id"], "title": "Sweet spot, gently"}}
    ]});
    assert_eq!(bench.get("propose", change).await["outcome"], "applied");
    let calendar = bench.get("get_calendar", week).await;
    let entry = entry_with_notes(&calendar, "Fan on.");
    assert_eq!(entry["title"], "Sweet spot, gently");
    // What was not mentioned stays.
    assert!(entry.get("workout").is_some());
}

fn entry_with_notes(calendar: &Value, notes: &str) -> Value {
    calendar["weeks"][0]["days"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|day| day["entries"].as_array().unwrap())
        .find(|entry| entry["notes"] == notes)
        .unwrap_or_else(|| panic!("{calendar}"))
        .clone()
}

#[tokio::test]
async fn a_plan_is_checked_put_to_the_rider_and_imported() {
    let bench = Bench::new().await;
    let plan = json!({
        "name": "Spring",
        "goal": {"name": "Gran Fondo", "date": "2027-04-03"},
        "weeks": 13,
        "workouts": [{"code": "E", "workout": {"name": "Easy", "steps": [
            {"duration_s": 600, "target": {"type": "steady", "value": 60, "unit": "percent_ftp"}}
        ]}}],
        "sessions": [{"week": 9, "day": "monday", "workout": "E"}]
    });
    let mut bad = plan.clone();
    bad["sessions"][0]["day"] = json!("March");
    let told = bench
        .call("propose_plan", json!({"reason": "r", "plan": bad}))
        .await;
    assert!(
        told.error().starts_with("plan.sessions[0].day: "),
        "{}",
        told.text
    );

    let arguments = json!({"reason": "Towards April.", "plan": plan});
    let told = answered(&bench, "propose_plan", arguments, async |card| {
        assert_eq!(card.changes, ["New plan: Spring, 1 session and 1 workout"]);
        bench.app.accept(card.id).await.unwrap();
    })
    .await
    .json();
    assert_eq!(told["outcome"], "accepted");
    let plans = bench.get("list_plans", json!({})).await;
    // The two of the demo and the new one, which is not followed.
    assert_eq!(plans["plans"].as_array().unwrap().len(), 3);
}

#[tokio::test]
async fn a_call_that_is_given_up_leaves_the_proposal_to_the_rider() {
    let bench = Bench::new().await;
    let (session, date, _) = next_session(&bench).await;
    let Value::Object(arguments) = move_to(&session, "2027-02-01") else {
        unreachable!()
    };
    let request = rmcp::model::CallToolRequestParams::new("propose").with_arguments(arguments);
    let mut proposals = bench.app.proposals();
    let before = proposals.latest().pending.len();
    let waiting = tokio::time::timeout(Duration::from_secs(20), async {
        tokio::select! {
            _ = bench.client.call_tool(request) => panic!("nobody has answered"),
            state = proposals.until(|state| state.pending.len() > before) => assert!(state.is_some()),
        }
    });
    waiting.await.unwrap();
    assert_eq!(day_of(&bench, &session).await, date);
}

#[tokio::test]
async fn a_new_plan_is_shown_whole_enough_to_be_judged_and_can_replace_the_old() {
    let bench = Bench::with_wait(Duration::from_millis(100)).await;
    let plans = bench.get("list_plans", json!({})).await;
    let old = plans["plans"][0]["id"].clone();
    let easy = json!({"duration_s": 3600, "target": {"type": "steady", "value": 60, "unit": "percent_ftp"}});
    let sessions: Vec<Value> = (1..=8)
        .map(|week| json!({"week": week, "day": "tuesday", "workout": "E"}))
        .collect();
    let plan = json!({
        "name": "New",
        "weeks": 8,
        "phases": [{"name": "Base", "first_week": 1, "last_week": 4}],
        "workouts": [{"code": "E", "workout": {"name": "Easy", "steps": [easy]}}],
        "sessions": sessions
    });
    // Beside the plan that is there: not on the calendar until it is followed.
    let told = bench
        .get("propose_plan", json!({"reason": "r", "plan": plan}))
        .await;
    let id = told["proposal_id"].as_str().unwrap().parse().unwrap();
    let preview = bench.app.proposal_preview(id).await.unwrap().unwrap();
    let outline = preview.plan.as_ref().unwrap();
    assert_eq!((outline.name.as_str(), outline.sessions), ("New", 8));
    assert_eq!(outline.phases[0].dates_text, "Weeks 1 to 4");
    assert!(preview.sessions.is_empty() && preview.weeks.is_empty());
    let summary = preview.summary.join(" ");
    assert!(
        summary.contains("Following the new plan puts it on the calendar"),
        "{summary}"
    );

    // In its place.
    let told = bench
        .get(
            "propose_plan",
            json!({"reason": "r", "plan": plan, "replaces_plan_id": old}),
        )
        .await;
    let id = told["proposal_id"].as_str().unwrap().parse().unwrap();
    let preview = bench.app.proposal_preview(id).await.unwrap().unwrap();
    let summary = preview.summary.join(" ");
    assert!(
        summary.contains("is replaced. It keeps being followed"),
        "{summary}"
    );
    assert_eq!(preview.plan.as_ref().unwrap().name, "New");
    assert!(
        preview
            .weeks
            .iter()
            .any(|week| week.after.sessions < week.before.sessions)
    );
    bench.app.accept(id).await.unwrap();
    assert!(bench.app.proposal_preview(id).await.unwrap().is_none());
    let plans = bench.get("list_plans", json!({})).await;
    let names: Vec<&str> = plans["plans"]
        .as_array()
        .unwrap()
        .iter()
        .map(|plan| plan["name"].as_str().unwrap())
        .collect();
    // The same plan, in the place it had.
    assert_eq!(names, ["New", "Club hill climb"]);
}

#[tokio::test]
async fn several_changes_are_previewed_and_what_was_done_stays() {
    let bench = Bench::with_wait(Duration::from_millis(100)).await;
    let (session, _, _) = next_session(&bench).await;
    let arguments = json!({"reason": "Write to me@example.org.", "changes": [
        {"move_session": {"id": session, "to": "2027-02-01"}},
        {"create_session": {"date": "2027-02-03", "title": "Outdoors", "duration_s": 3600}},
    ]});
    let told = bench.get("propose", arguments).await;
    let id = told["proposal_id"].as_str().unwrap().parse().unwrap();
    let preview = bench.app.proposal_preview(id).await.unwrap().unwrap();
    assert!(preview.plan.is_none());
    let changes: Vec<_> = preview.sessions.iter().map(|one| one.change).collect();
    assert_eq!(changes, [SessionChange::Changed, SessionChange::Added]);
    assert!(preview.sessions[0].from_day.is_some());
    // The week it leaves and the week it comes to.
    assert_eq!(preview.weeks.len(), 2, "{preview:?}");
    let (left, joined) = (&preview.weeks[0], &preview.weeks[1]);
    assert_eq!(left.after.sessions + 1, left.before.sessions);
    assert_eq!(joined.after.sessions, joined.before.sessions + 2);
    assert_eq!(
        preview.summary[0],
        "1 session is added, 1 session is changed."
    );
    // No address is kept.
    let listed = bench.get("list_proposals", json!({})).await;
    assert!(
        listed.to_string().contains("Write to [address]."),
        "{listed}"
    );
    let calls = bench.app.coach_calls(5).await.unwrap();
    assert!(calls.iter().all(|call| !call.arguments.contains('@')));
}

async fn stored(bench: &Bench, session: &Value) -> coach_core::model::PlannedSession {
    let id = session.as_str().unwrap().parse().unwrap();
    bench.app.planned_session(id).await.unwrap().data
}

async fn accepted(bench: &Bench, changes: Value) -> Value {
    let arguments = json!({"reason": "r", "changes": changes});
    let told = answered(bench, "propose", arguments, async |card| {
        bench.app.accept(card.id).await.unwrap();
    });
    told.await.json()
}

#[tokio::test]
async fn several_changes_to_one_thing_build_on_each_other() {
    let bench = Bench::new().await;
    let (session, _, _) = next_session(&bench).await;
    let title = stored(&bench, &session).await.title;

    let told = accepted(
        &bench,
        json!([
            {"move_session": {"id": session, "to": "2027-02-06"}},
            {"change_session": {"id": session, "notes": "Easy."}},
        ]),
    )
    .await;
    assert_eq!(told["outcome"], "accepted", "{told}");
    let after = stored(&bench, &session).await;
    assert_eq!(after.date.to_string(), "2027-02-06", "the move is kept");
    assert_eq!((after.notes.as_str(), &after.title), ("Easy.", &title));

    accepted(
        &bench,
        json!([
            {"change_session": {"id": session, "title": "Spin"}},
            {"change_session": {"id": session, "notes": "Very easy."}},
        ]),
    )
    .await;
    let after = stored(&bench, &session).await;
    assert_eq!(
        (after.title.as_str(), after.notes.as_str()),
        ("Spin", "Very easy.")
    );

    let plan = bench.app.plan().latest().plans[0].id;
    accepted(
        &bench,
        json!([
            {"change_plan": {"id": plan, "name": "Renamed"}},
            {"change_plan": {"id": plan, "notes": "Why."}},
        ]),
    )
    .await;
    let overview = bench.app.plan_overview(plan).await.unwrap();
    assert_eq!(
        (overview.name.as_str(), overview.notes.as_str()),
        ("Renamed", "Why.")
    );
}

#[tokio::test]
async fn a_change_to_what_the_same_proposal_removes_is_refused() {
    let bench = Bench::new().await;
    let (session, _, _) = next_session(&bench).await;
    let plan = stored(&bench, &session).await.plan.unwrap();
    let waiting = bench.app.proposals().latest().pending.len();
    for changes in [
        json!([{"remove_session": {"id": session}}, {"change_session": {"id": session, "notes": "x"}}]),
        json!([{"remove_session": {"id": session}}, {"move_session": {"id": session, "to": "2027-02-06"}}]),
        json!([{"remove_plan": {"id": plan}}, {"change_session": {"id": session, "notes": "x"}}]),
        json!([{"remove_plan": {"id": plan}}, {"change_plan": {"id": plan, "name": "x"}}]),
        json!([{"remove_plan": {"id": plan}}, {"add_plan_session": {"plan_id": plan, "week": 1, "day": "monday", "title": "x"}}]),
        json!([{"remove_plan": {"id": plan}}, {"follow_plan": {"id": plan, "ends_on_goal": true}}]),
        json!([{"remove_plan": {"id": plan}}, {"stop_plan": {"id": plan}}]),
        json!([{"remove_plan": {"id": plan}}, {"duplicate_plan": {"id": plan}}]),
    ] {
        let told = bench
            .call("propose", json!({"reason": "r", "changes": changes}))
            .await;
        let error = told.error();
        assert!(
            error.contains("changes[1]") && error.contains("removes"),
            "{error}"
        );
    }
    assert_eq!(bench.app.proposals().latest().pending.len(), waiting);
}

#[tokio::test]
async fn an_old_proposal_runs_out_and_the_same_creation_is_not_asked_twice() {
    let bench = Bench::with_wait(Duration::from_millis(100)).await;
    let create = |date: &str| json!({"reason": "r", "changes": [{"create_session": {"date": date, "title": "Extra"}}]});
    let card = |told: &Value| {
        let id = told["proposal_id"].as_str().unwrap().parse().unwrap();
        bench.app.proposals().latest().find(id).unwrap().clone()
    };
    let waiting = bench.app.proposals().latest().pending.len();
    let told = bench.get("propose", create("2026-12-24")).await;
    assert_eq!(told["outcome"], "pending");
    let first = card(&told);
    let expires = first.expires_at_unix_ms.expect("it runs out");
    // With the day it is about.
    assert!(
        expires - first.made_at_unix_ms < 4 * 86_400_000,
        "{first:?}"
    );

    let again = bench.call("propose", create("2026-12-24")).await;
    assert!(again.error().contains("already waits"), "{}", again.error());
    assert_eq!(bench.app.proposals().latest().pending.len(), waiting + 1);

    let later = bench.get("propose", create("2027-03-01")).await;
    assert_eq!(later["outcome"], "pending");
    let second = card(&later);
    let days = (second.expires_at_unix_ms.unwrap() - second.made_at_unix_ms) / 86_400_000;
    assert!((13..=15).contains(&days), "{days}");
}

#[tokio::test]
async fn an_ftp_test_is_planned_without_saying_which() {
    let bench = Bench::new().await;
    let create = json!([{"create_session": {"date": "2027-02-11", "test": "ftp"}}]);
    let told = accepted(&bench, create).await;
    assert_eq!(told["outcome"], "accepted", "{told}");
    let arguments = json!({"from": "2027-02-11", "to": "2027-02-11"});
    let calendar = bench.get("get_calendar", arguments).await;
    let text = calendar.to_string();
    assert!(text.contains("\"test\":\"ftp\""), "{text}");
    assert!(text.contains("\"name\":\"Ramp test\""), "{text}");

    // One that is planned already becomes a test, and one again.
    let (session, _, _) = next_session(&bench).await;
    let change = json!([{"change_session": {"id": session, "test": "ftp"}}]);
    accepted(&bench, change).await;
    let changed = stored(&bench, &session).await;
    assert!(changed.test.is_some() && changed.workout.is_none());
    let change = json!([{"change_session": {"id": session, "workout": "E60"}}]);
    accepted(&bench, change).await;
    let changed = stored(&bench, &session).await;
    assert!(changed.test.is_none() && changed.workout.is_some());
    let both = json!({"reason": "r", "changes": [
        {"create_session": {"date": "2027-02-12", "test": "ftp", "duration_s": 2700}}]});
    let told = bench.call("propose", both).await;
    let error = told.error();
    assert!(error.contains("the test says how long it takes"), "{error}");
}

#[tokio::test]
async fn a_link_of_a_ride_is_proposed_and_always_asked() {
    let bench = Bench::with_wait(Duration::from_millis(100)).await;
    bench
        .app
        .set_setting(
            COACH_FREEDOM.spec.key,
            SettingValue::Text("plan".to_owned()),
        )
        .await
        .unwrap();
    let range = json!({"from": "2026-11-23", "to": "2026-12-28"});
    let entries = async |bench: &Bench| -> Vec<Value> {
        let calendar = bench.get("get_calendar", range.clone()).await;
        let weeks = calendar["weeks"].as_array().unwrap().iter();
        weeks
            .flat_map(|week| week["days"].as_array().unwrap())
            .flat_map(|day| day["entries"].as_array().unwrap().clone())
            .collect()
    };
    let ridden = entries(&bench)
        .await
        .into_iter()
        .find(|entry| !entry["ride_id"].is_null() && !entry["session_id"].is_null())
        .unwrap();
    let (session, ride) = (ridden["session_id"].clone(), ridden["ride_id"].clone());
    assert_eq!(ridden["linked_to_a_session"], true);
    let link = json!({"reason": "It was that session.",
        "changes": [{"link_ride": {"id": session, "ride_id": ride}}]});
    let refused = bench.call("propose", link.clone()).await;
    assert_eq!(
        refused.error(),
        "changes[0]: the session is done: it stays as it was"
    );

    let ride_id = ride.as_str().unwrap().parse().unwrap();
    let session_id = session.as_str().unwrap().parse().unwrap();
    // One the app recorded is what it was ridden as: it is not the coach's to link.
    let (next, _, _) = next_session(&bench).await;
    let of_own = json!({"reason": "It was that session.",
        "changes": [{"link_ride": {"id": next, "ride_id": ride}}]});
    let refused = bench.call("propose", of_own).await;
    assert_eq!(
        refused.error(),
        "changes[0]: only a ride from a file can be linked"
    );

    // The same ride as one from a file, which is no session's until it is said to be.
    let file = bench.app.fit_file(ride_id).await.unwrap();
    let bytes = std::fs::read(file).unwrap();
    bench.app.delete_ride(ride_id).await.unwrap();
    let taken = bench.app.import("ride.fit", bytes).await.unwrap();
    let FileImport::Ride { ride: ride_id, .. } = taken else {
        panic!("not a ride: {taken:?}");
    };
    let ride = json!(ride_id);
    let parted = entries(&bench).await;
    let alone = parted
        .iter()
        .find(|entry| entry["ride_id"] == ride)
        .unwrap();
    assert_eq!(alone["linked_to_a_session"], false);
    let link = json!({"reason": "It was that session.",
        "changes": [{"link_ride": {"id": session, "ride_id": ride}}]});

    // However free the coach is, the rider is asked.
    let told = bench.get("propose", link).await;
    assert_eq!(told["outcome"], "pending", "{told}");
    let line = told["changes"][0].as_str().unwrap();
    assert!(line.contains(": The ride of "), "{line}");
    assert!(line.contains(" is linked to "), "{line}");
    let status = async |bench: &Bench| {
        let stored = bench.app.planned_session(session_id).await.unwrap().data;
        (stored.status, stored.ride)
    };
    assert_eq!(status(&bench).await, (SessionStatus::Planned, None));
    let id = told["proposal_id"].as_str().unwrap().parse().unwrap();
    bench.app.accept(id).await.unwrap();
    assert_eq!(status(&bench).await, (SessionStatus::Done, Some(ride_id)));
    bench.app.undo(id).await.unwrap();
    assert_eq!(status(&bench).await, (SessionStatus::Planned, None));
}
