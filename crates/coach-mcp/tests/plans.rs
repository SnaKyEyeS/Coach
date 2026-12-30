//! Plans through the tools: reading them, making and changing them, following and
//! stopping, what is always asked and what is refused.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::time::Duration;

use coach_core::model::settings::{COACH_FREEDOM, SettingValue};
use coach_core::model::{Id, Plan, PlannedSession, SessionStatus, Standing};
use common::Bench;
use jiff::civil::date;
use serde_json::{Value, json};

/// The Monday of the week the clock stands in: today is its Tuesday.
const THIS_MONDAY: &str = "2026-12-21";
const NEXT_MONDAY: &str = "2026-12-28";

/// The demo data, a coach that may change plans on its own, and nobody who answers.
async fn free() -> Bench {
    let bench = Bench::with_wait(Duration::from_millis(50)).await;
    let value = SettingValue::Text("plan".to_owned());
    let key = COACH_FREEDOM.spec.key;
    bench.app.set_setting(key, value).await.unwrap();
    bench
}

/// A plan of three weeks: Tuesday and Saturday of the first, Tuesday of the second, its
/// goal on Saturday 9 January.
fn written(name: &str) -> Value {
    let easy = json!({"duration_s": 3600,
        "target": {"type": "steady", "value": 60, "unit": "percent_ftp"}});
    json!({
        "name": name,
        "goal": {"name": "Gran Fondo", "date": "2027-01-09"},
        "weeks": 3,
        "phases": [{"name": "Base", "first_week": 1, "last_week": 2}],
        "workouts": [{"code": "E", "workout": {"name": "Easy", "steps": [easy]}}],
        "sessions": [
            {"week": 1, "day": "tuesday", "workout": "E"},
            {"week": 1, "day": "saturday", "title": "Long ride", "duration_s": 7200},
            {"week": 2, "day": "tuesday", "workout": "E"}
        ]
    })
}

/// Proposes, and gives what the coach is told: the outcome, and the proposal.
async fn propose(bench: &Bench, changes: Value) -> Value {
    bench
        .get("propose", json!({"reason": "r", "changes": changes}))
        .await
}

async fn accept(bench: &Bench, told: &Value) {
    assert_eq!(told["outcome"], "pending", "{told}");
    let id = told["proposal_id"].as_str().unwrap().parse().unwrap();
    bench.app.accept(id).await.unwrap();
}

async fn refused(bench: &Bench, changes: Value, why: &str) {
    let arguments = json!({"reason": "r", "changes": changes});
    let told = bench.call("propose", arguments).await;
    let error = told.error();
    assert!(error.contains(why), "{why}: {error}");
}

async fn plan_id(bench: &Bench, name: &str) -> Value {
    let listed = bench.get("list_plans", json!({})).await;
    let plans = listed["plans"].as_array().unwrap();
    let found = plans.iter().find(|plan| plan["name"] == name);
    found.unwrap_or_else(|| panic!("{listed}"))["id"].clone()
}

/// Makes [`written`] under this name, not followed.
async fn made(bench: &Bench, name: &str) -> Value {
    let arguments = json!({"reason": "r", "plan": written(name)});
    let told = bench.get("propose_plan", arguments).await;
    assert_eq!(told["outcome"], "applied", "{told}");
    plan_id(bench, name).await
}

async fn get_plan(bench: &Bench, plan: &Value) -> Value {
    bench.get("get_plan", json!({"id": plan})).await
}

/// The sessions of a plan as `get_plan` tells them, week after week.
async fn sessions(bench: &Bench, plan: &Value) -> Vec<Value> {
    let told = get_plan(bench, plan).await;
    let weeks = told["weeks"].as_array().unwrap();
    weeks
        .iter()
        .flat_map(|week| week["sessions"].as_array().unwrap().clone())
        .collect()
}

/// The dates the sessions of a plan have on the calendar; null where they have none.
async fn dates(bench: &Bench, plan: &Value) -> Vec<Value> {
    let sessions = sessions(bench, plan).await;
    sessions
        .iter()
        .map(|session| session["calendar"]["date"].clone())
        .collect()
}

async fn standing(bench: &Bench, plan: &Value) -> Standing {
    let id: Id<Plan> = plan.as_str().unwrap().parse().unwrap();
    let store = bench.app.store();
    store.read(|reader| reader.get(id)).unwrap().data.standing
}

/// Marks the entry of a session done, as a ride would.
async fn ride(bench: &Bench, plan: &Value, session: usize) {
    let entry = sessions(bench, plan).await[session]["calendar"]["session_id"].clone();
    let id: Id<PlannedSession> = entry.as_str().unwrap().parse().unwrap();
    let done = |session: &mut PlannedSession| session.status = SessionStatus::Done;
    let store = bench.app.store();
    store.write(|writer| writer.edit(id, done)).unwrap();
}

/// Follows a plan from this week and rides its first session.
async fn follow_and_ride(bench: &Bench, plan: &Value) {
    let change = json!([{"follow_plan": {"id": plan, "starts": THIS_MONDAY}}]);
    let told = propose(bench, change).await;
    accept(bench, &told).await;
    ride(bench, plan, 0).await;
}

#[tokio::test]
async fn a_plan_is_read_whole_with_its_standing_and_what_became_of_it() {
    let bench = free().await;
    let plan = made(&bench, "Mine").await;
    let listed = bench.get("list_plans", json!({})).await;
    let plans = listed["plans"].as_array().unwrap();
    let mine = plans.iter().find(|one| one["id"] == plan).unwrap();
    assert_eq!(mine["weeks"], 3);
    assert_eq!(mine["standing"], "not_followed");
    assert_eq!(mine["goal"]["date"], "2027-01-09");

    let told = get_plan(&bench, &plan).await;
    assert_eq!(told["standing"], "not_followed");
    assert_eq!(told["phases"][0]["last_week"], 2);
    assert_eq!(told["workouts"], json!(["E: Easy"]));
    let weeks = told["weeks"].as_array().unwrap();
    assert_eq!(weeks.len(), 3);
    assert!(weeks[0].get("monday").is_none());
    let first = &weeks[0]["sessions"][0];
    assert_eq!(first["day"], "tuesday");
    assert_eq!(first["workout"]["name"], "Easy");
    assert!(first["load"].as_f64().unwrap() > 0.0, "{first}");
    assert!(first.get("calendar").is_none() && first["workout"].get("steps").is_none());
    assert_eq!(weeks[0]["sessions"][1]["duration_s"], 7200);

    follow_and_ride(&bench, &plan).await;
    let told = get_plan(&bench, &plan).await;
    assert_eq!(told["standing"]["followed"]["starts"], THIS_MONDAY);
    assert_eq!(told["weeks"][0]["monday"], THIS_MONDAY);
    let calendar = &told["weeks"][0]["sessions"][0]["calendar"];
    assert_eq!(calendar["date"], "2026-12-22");
    assert_eq!(calendar["status"], "done");

    // One week alone: with the steps.
    let arguments = json!({"id": plan, "from_week": 2, "to_week": 2});
    let week = bench.get("get_plan", arguments).await;
    assert_eq!(week["weeks"].as_array().unwrap().len(), 1);
    assert!(week["weeks"][0]["sessions"][0]["workout"]["steps"].is_array());
    for (arguments, why) in [
        (json!({"id": plan, "from_week": 4}), "there is no week 4"),
        (
            json!({"id": plan, "from_week": 3, "to_week": 2}),
            "is after",
        ),
    ] {
        let told = bench.call("get_plan", arguments).await;
        assert!(told.error().contains(why), "{}", told.text);
    }

    // Stopped: what was ridden stays on the calendar.
    let told = propose(&bench, json!([{"stop_plan": {"id": plan}}])).await;
    accept(&bench, &told).await;
    let told = get_plan(&bench, &plan).await;
    assert_eq!(told["standing"]["stopped"]["after_week"], 1);
    assert_eq!(
        dates(&bench, &plan).await,
        [json!("2026-12-22"), Value::Null, Value::Null]
    );
}

/// However free the coach is.
#[tokio::test]
async fn following_stopping_and_removing_are_always_asked() {
    let bench = free().await;
    let plan = made(&bench, "Mine").await;

    // A plan that comes followed.
    let told = bench
        .get(
            "propose_plan",
            json!({"reason": "r", "plan": written("Followed"), "follow": {"starts": NEXT_MONDAY}}),
        )
        .await;
    accept(&bench, &told).await;
    let followed = plan_id(&bench, "Followed").await;
    assert!(matches!(
        standing(&bench, &followed).await,
        Standing::Followed { .. }
    ));

    let change = json!([{"follow_plan": {"id": plan, "starts": NEXT_MONDAY}}]);
    let told = propose(&bench, change).await;
    accept(&bench, &told).await;
    assert_eq!(
        dates(&bench, &plan).await,
        [
            json!("2026-12-29"),
            json!("2027-01-02"),
            json!("2027-01-05")
        ]
    );

    let told = propose(&bench, json!([{"stop_plan": {"id": plan}}])).await;
    accept(&bench, &told).await;
    assert_eq!(standing(&bench, &plan).await, Standing::NotFollowed);

    let session = sessions(&bench, &plan).await[2]["id"].clone();
    let change = json!([{"remove_plan_session": {"id": session}}]);
    let told = propose(&bench, change).await;
    accept(&bench, &told).await;
    assert_eq!(sessions(&bench, &plan).await.len(), 2);

    // Replacing its content removes what was there.
    let arguments = json!({"reason": "r", "plan": written("Mine"), "replaces_plan_id": plan});
    let told = bench.get("propose_plan", arguments).await;
    accept(&bench, &told).await;

    let told = propose(&bench, json!([{"remove_plan": {"id": plan}}])).await;
    accept(&bench, &told).await;
    let listed = bench.get("list_plans", json!({})).await;
    assert!(!listed.to_string().contains("\"Mine\""), "{listed}");
}

/// What only writes a plan is the coach's to do, if the rider lets him.
#[tokio::test]
async fn writing_a_plan_needs_no_answer_from_a_rider_who_leaves_it_to_him() {
    let bench = free().await;
    let plan = made(&bench, "Mine").await;
    let [tuesday, saturday, _] = sessions(&bench, &plan).await.try_into().unwrap();

    let applied = async |changes: Value| {
        let told = propose(&bench, changes).await;
        assert_eq!(told["outcome"], "applied", "{told}");
    };
    applied(json!([
        {"change_plan": {"id": plan, "weeks": 4, "notes": "Longer."}},
        {"add_plan_session": {"plan_id": plan, "week": 4, "day": "sunday", "workout": "E"}},
        {"change_plan_session": {"id": tuesday["id"], "day": "wednesday"}},
        {"change_plan_session": {"id": tuesday["id"], "notes": "Gently."}},
    ]))
    .await;
    let told = get_plan(&bench, &plan).await;
    assert_eq!(told["weeks_in_all"], 4);
    assert_eq!(told["notes"], "Longer.");
    assert_eq!(told["weeks"][3]["sessions"][0]["title"], "Easy");
    // The second change was built on the first.
    let moved = &told["weeks"][0]["sessions"][0];
    assert_eq!(
        (&moved["day"], &moved["notes"]),
        (&json!("wednesday"), &json!("Gently."))
    );

    // A title that was the workout's name follows another workout; another one stays.
    let steps = json!([{"duration_s": 600,
        "target": {"type": "steady", "value": 90, "unit": "percent_ftp"}}]);
    let hard = json!({"name": "Hard", "steps": steps});
    applied(json!([
        {"change_plan_session": {"id": tuesday["id"], "workout": hard}},
        {"change_plan_session": {"id": saturday["id"], "workout": hard}},
    ]))
    .await;
    let titles: Vec<Value> = sessions(&bench, &plan)
        .await
        .into_iter()
        .map(|session| session["title"].clone())
        .collect();
    assert_eq!(titles[..2], [json!("Hard"), json!("Long ride")]);

    applied(json!([{"duplicate_plan": {"id": plan, "name": "Again"}}])).await;
    let copy = plan_id(&bench, "Again").await;
    assert_eq!(standing(&bench, &copy).await, Standing::NotFollowed);
    assert_eq!(sessions(&bench, &copy).await.len(), 4);
}

#[tokio::test]
async fn what_cannot_be_done_with_a_plan_is_refused_at_once() {
    let bench = free().await;
    let plan = made(&bench, "Mine").await;
    follow_and_ride(&bench, &plan).await;
    let other = made(&bench, "Other").await;
    let done = sessions(&bench, &plan).await[0]["id"].clone();
    let waiting = bench.app.proposals().latest().pending.len();

    for change in [
        json!({"change_plan_session": {"id": done, "day": "friday"}}),
        json!({"change_plan_session": {"id": done, "notes": "x"}}),
        json!({"remove_plan_session": {"id": done}}),
    ] {
        refused(&bench, json!([change]), "It has been ridden").await;
    }
    let follow = |id: &Value, wish: Value| {
        let mut change = wish;
        change["id"] = id.clone();
        json!([{"follow_plan": change}])
    };
    refused(
        &bench,
        follow(&plan, json!({"starts": NEXT_MONDAY})),
        "is followed already",
    )
    .await;
    for (wish, why) in [
        (
            json!({"starts": "2027-01-11"}),
            "is not after Mon 11 Jan 2027",
        ),
        (json!({"starts": "2026-12-29"}), "must be a Monday"),
        (json!({}), "one of the two"),
        (
            json!({"starts": NEXT_MONDAY, "from_week": 4}),
            "there is no week 4",
        ),
    ] {
        refused(&bench, follow(&other, wish), why).await;
    }
    // A goal that has passed is not one to end on, and stands in nobody's way.
    let past = json!({"name": "Old", "date": "2026-12-01"});
    let changes = json!([
        {"change_plan": {"id": other, "goal": past}},
        {"follow_plan": {"id": other, "ends_on_goal": true}},
    ]);
    refused(&bench, changes, "the goal's day has passed").await;
    let changes = json!([
        {"change_plan": {"id": other, "goal": past}},
        {"follow_plan": {"id": other, "starts": NEXT_MONDAY}},
    ]);
    let told = propose(&bench, changes).await;
    assert_eq!(told["outcome"], "pending", "{told}");
    let waiting = waiting + 1;
    for (change, why) in [
        (
            json!({"add_plan_session": {"plan_id": plan, "week": 4, "day": "monday", "title": "x"}}),
            "is after the plan's 3 weeks",
        ),
        (
            json!({"change_plan": {"id": plan, "weeks": 1, "phases": []}}),
            "must reach week 2",
        ),
        (json!({"stop_plan": {"id": other}}), "is not followed"),
        (
            json!({"add_plan_session": {"plan_id": plan, "week": 1, "day": "monday"}}),
            "title: is needed",
        ),
    ] {
        refused(&bench, json!([change]), why).await;
    }
    for (arguments, why) in [
        (
            json!({"plan": written("x"), "follow": {"starts": "2027-01-11"}}),
            "is not after",
        ),
        (
            json!({"plan": written("x"), "replaces_plan_id": plan, "follow": {"starts": NEXT_MONDAY}}),
            "is followed already",
        ),
    ] {
        let mut arguments = arguments;
        arguments["reason"] = json!("r");
        let told = bench.call("propose_plan", arguments).await;
        assert!(told.error().contains(why), "{}", told.text);
    }
    assert_eq!(bench.app.proposals().latest().pending.len(), waiting);
}

#[tokio::test]
async fn a_followed_plan_that_is_replaced_stays_followed() {
    let bench = free().await;
    let plan = made(&bench, "Mine").await;
    follow_and_ride(&bench, &plan).await;
    let before = standing(&bench, &plan).await;
    let ridden = sessions(&bench, &plan).await[0].clone();

    let mut new = written("Second thoughts");
    new["sessions"] = json!([
        {"week": 1, "day": "tuesday", "title": "Instead", "duration_s": 1800},
        {"week": 1, "day": "friday", "workout": "E"},
        {"week": 3, "day": "monday", "workout": "E"}
    ]);
    let arguments = json!({"reason": "r", "plan": new, "replaces_plan_id": plan});
    let told = bench.get("propose_plan", arguments).await;
    assert_eq!(told["outcome"], "pending", "{told}");
    assert_eq!(
        told["changes"][0],
        "The plan Mine is replaced: 3 sessions and 1 workout"
    );
    let id = told["proposal_id"].as_str().unwrap().parse().unwrap();
    let preview = bench.app.proposal_preview(id).await.unwrap().unwrap();
    assert_eq!(
        preview.summary[..2],
        [
            "The plan Mine is replaced. It keeps being followed: ridden sessions stay, others are replaced.",
            "2 sessions are added, 2 sessions are removed."
        ]
    );
    accept(&bench, &told).await;

    assert_eq!(standing(&bench, &plan).await, before);
    let after = sessions(&bench, &plan).await;
    assert_eq!(after[0]["id"], ridden["id"]);
    assert_eq!(after[0]["calendar"], ridden["calendar"]);
    assert_eq!(
        dates(&bench, &plan).await,
        [
            json!("2026-12-22"),
            json!("2026-12-25"),
            json!("2027-01-04")
        ]
    );
    assert_eq!(get_plan(&bench, &plan).await["name"], "Second thoughts");

    // One that is not followed stays so.
    let other = made(&bench, "Other").await;
    let arguments = json!({"reason": "r", "plan": written("Other"), "replaces_plan_id": other});
    let told = bench.get("propose_plan", arguments).await;
    accept(&bench, &told).await;
    assert_eq!(standing(&bench, &other).await, Standing::NotFollowed);
    assert_eq!(dates(&bench, &other).await, vec![Value::Null; 3]);
}

/// Following a plan so that it ends on its goal.
#[tokio::test]
async fn a_plan_is_followed_to_end_on_its_goal() {
    let bench = free().await;
    let plan = made(&bench, "Mine").await;
    let change = json!([{"follow_plan": {"id": plan, "ends_on_goal": true}}]);
    let told = propose(&bench, change).await;
    accept(&bench, &told).await;
    let followed = Standing::Followed {
        starts: date(2026, 12, 21),
        from_week: 1,
    };
    assert_eq!(standing(&bench, &plan).await, followed);
}

#[tokio::test(start_paused = true)]
async fn a_plan_made_by_hand_is_stored_as_the_coach_s_tools_store_it() {
    use coach_app_core::plan_grid::{NewSession, PlanEdit};
    use coach_core::model::{LibraryWorkout, PlanDay, PlanSession};

    let bench = free().await;
    let steps = json!([{"duration_s": 3600,
        "target": {"type": "steady", "value": 60, "unit": "percent_ftp"}}]);
    let data = json!({"workout": {"name": "Easy", "steps": steps}});
    let data: LibraryWorkout = serde_json::from_value(data).unwrap();
    let store = bench.app.store();
    let easy = store
        .write(|writer| writer.insert(coach_core::model::Source::User, data))
        .unwrap()
        .id;

    let arguments = json!({"reason": "r", "plan": {"name": "By the coach", "weeks": 2,
        "goal": {"name": "Gran Fondo", "date": "2027-04-03"}}});
    let told = bench.get("propose_plan", arguments).await;
    assert_eq!(told["outcome"], "applied", "{told}");
    let theirs = plan_id(&bench, "By the coach").await;
    let told = propose(
        &bench,
        json!([
            {"add_plan_session": {"plan_id": theirs, "week": 1, "day": "tuesday",
                "workout": easy.to_string()}},
            {"add_plan_session": {"plan_id": theirs, "week": 2, "day": "friday",
                "title": "Long ride", "duration_s": 9000}},
            {"add_plan_session": {"plan_id": theirs, "week": 2, "day": "sunday",
                "test": "ftp"}},
        ]),
    )
    .await;
    assert_eq!(told["outcome"], "applied", "{told}");

    let mine = bench
        .app
        .create_plan(
            "By hand".to_owned(),
            2,
            "Gran Fondo".to_owned(),
            "2027-04-03".to_owned(),
        )
        .await
        .unwrap();
    let plain = NewSession::Plain {
        title: "Long ride".to_owned(),
        length: "2 h 30".to_owned(),
    };
    for (week, weekday, session) in [
        (1, PlanDay::Tuesday, NewSession::Workout(easy)),
        (2, PlanDay::Friday, plain),
        (
            2,
            PlanDay::Sunday,
            NewSession::Test(coach_core::model::PlannedTest::Ftp),
        ),
    ] {
        let change = PlanEdit::Add {
            week,
            weekday,
            session,
        };
        bench.app.edit_plan(mine, change).await.unwrap();
    }

    let stored = |id: Id<Plan>| {
        bench
            .app
            .store()
            .read(|reader| {
                let mut plan = reader.get(id)?.data;
                plan.name.clear();
                let mut sessions: Vec<PlanSession> = reader
                    .plan_sessions_of(id)?
                    .into_iter()
                    .map(|record| PlanSession {
                        plan: mine,
                        ..record.data
                    })
                    .collect();
                sessions.sort_by_key(|session| (session.week, session.day));
                Ok((plan, sessions))
            })
            .unwrap()
    };
    let theirs: Id<Plan> = theirs.as_str().unwrap().parse().unwrap();
    assert_eq!(stored(mine), stored(theirs));
}

/// A session's copy that the coach writes anew is no longer the library's workout: the
/// editor neither counts it nor changes it. One he fills with a workout of the library is.
#[tokio::test]
async fn a_workout_the_coach_writes_for_one_session_is_nobodys_but_its_own() {
    let bench = free().await;
    let plan = made(&bench, "Mine").await;
    let change = json!([{"follow_plan": {"id": plan, "starts": THIS_MONDAY}}]);
    let told = propose(&bench, change).await;
    accept(&bench, &told).await;
    let easy = {
        let library = bench.app.library().latest();
        let mine = library.workouts.iter().find(|card| {
            let of = card.plan.as_ref();
            of.is_some_and(|of| of.id.to_string() == plan.as_str().unwrap())
        });
        mine.unwrap().id
    };
    let own = json!({"name": "Easier", "steps": [{"duration_s": 1800,
        "target": {"type": "steady", "value": 50, "unit": "percent_ftp"}}]});
    let [first, _, second] = &sessions(&bench, &plan).await[..] else {
        panic!("three sessions");
    };
    let first_entry = first["calendar"]["session_id"].clone();
    // The calendar's alone for the first; the plan's for the second; and new ones, each
    // way, one written and one of the library.
    let changes = json!([
        {"change_session": {"id": first_entry, "workout": own}},
        {"change_plan_session": {"id": second["id"], "workout": own}},
        {"add_plan_session": {"plan_id": plan, "week": 2, "day": "thursday", "workout": own}},
        {"add_plan_session": {"plan_id": plan, "week": 2, "day": "friday", "workout": "E"}},
        {"create_session": {"date": "2027-02-01", "workout": own}},
        {"create_session": {"date": "2027-02-02", "workout": easy}},
    ]);
    let told = propose(&bench, changes).await;
    assert_eq!(told["outcome"], "applied", "{told}");

    let entries = || {
        let store = bench.app.store();
        let mut entries = store.read(|r| r.all::<PlannedSession>()).unwrap();
        entries.retain(|e| {
            let is_of_plan = e
                .data
                .plan
                .is_some_and(|of| of.to_string() == plan.as_str().unwrap());
            is_of_plan || (e.data.plan.is_none() && e.data.date >= date(2027, 2, 1))
        });
        entries.sort_by_key(|e| e.data.date);
        entries
    };
    let origins = || -> Vec<(jiff::civil::Date, bool)> {
        let entries = entries().into_iter();
        entries
            .filter_map(|e| {
                let workout = e.data.workout?;
                Some((e.data.date, workout.origin.is_some_and(|o| o.id == easy)))
            })
            .collect()
    };
    assert_eq!(
        origins(),
        [
            (date(2026, 12, 22), false),
            (date(2026, 12, 29), false),
            (date(2026, 12, 31), false),
            (date(2027, 1, 1), true),
            (date(2027, 2, 1), false),
            (date(2027, 2, 2), true),
        ]
    );

    let before = entries();
    let send = async |command: Value| {
        let command = serde_json::from_value(command).unwrap();
        bench.app.dispatch(command).await.unwrap();
    };
    send(json!({"open_workout_editor": {"of": {"edit": easy}}})).await;
    send(json!({"change_workout_draft": {"change": {"name": "Gentle"}}})).await;
    send(json!("save_workout_draft")).await;
    let editor = bench.app.workout_editor().latest();
    let question = editor.editor.as_ref().unwrap().question.as_ref().unwrap();
    assert_eq!(question.title_text, "Used by 2 sessions");
    send(json!("save_workout_draft_in_sessions")).await;
    let after = entries();
    for (before, after) in before.iter().zip(&after) {
        let is_easy = before.data.workout.as_ref().and_then(|w| w.origin);
        if is_easy.is_some_and(|origin| origin.id == easy) {
            assert_eq!(after.data.workout.as_ref().unwrap().workout.name, "Gentle");
        } else {
            assert_eq!(after, before);
        }
    }
}
