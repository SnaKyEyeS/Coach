//! Plans of weeks and days: the list and the opened one, following and stopping, changing by
//! hand, and what the coach proposes of them.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use coach_app_core::command::{Answer, Command};
use coach_app_core::library::FileImport;
use coach_core::model::settings::COACH_FREEDOM;
use coach_core::model::{
    Change, Draft, Follow, Id, Plan, PlanDay, PlanFile, PlanSession, PlannedSession,
    ProposalStatus, Record, SessionStatus, Source,
};
use common::{Bench, TODAY};
use jiff::civil::{Date, date};
use serde_json::{Value, json};

/// The Monday of the week of [`TODAY`], a Tuesday, and the one after.
const THIS_MONDAY: Date = date(2026, 12, 21);
const NEXT_MONDAY: Date = date(2026, 12, 28);

/// Three weeks with a session each, and a goal on the Sunday of the week of 11 Jan.
fn short(name: &str, goal: Option<&str>) -> Value {
    let goal = goal.map(|date| json!({"name": format!("{name} day"), "date": date}));
    let mut plan = json!({
        "format": "coach-plan",
        "version": 2,
        "name": name,
        "weeks": 3,
        "phases": [{"name": "Only", "first_week": 1, "last_week": 2}],
        "sessions": [
            {"week": 1, "day": "tuesday", "title": "First", "duration_s": 3600},
            {"week": 2, "day": "tuesday", "title": "Second", "duration_s": 7200},
            {"week": 3, "day": "sunday", "title": "Third", "duration_s": 1800}
        ]
    });
    if let Some(goal) = goal {
        plan["goal"] = goal;
    }
    plan
}

async fn import(bench: &Bench, plan: &Value) -> Id<Plan> {
    let bytes = plan.to_string().into_bytes();
    let brought = bench.app.import("plan.json", bytes).await.unwrap();
    let FileImport::Plan { plan, .. } = brought else {
        panic!("{brought:?}");
    };
    plan
}

/// A bench with the plan "Short".
async fn with_short() -> (Bench, Id<Plan>) {
    let bench = Bench::new();
    let plan = import(&bench, &short("Short", Some("2027-01-17"))).await;
    (bench, plan)
}

async fn send(bench: &Bench, command: &Value) -> Result<Answer, String> {
    let command: Command = serde_json::from_value(command.clone()).unwrap();
    let done = bench.app.dispatch(command).await;
    done.map_err(|error| error.to_string())
}

async fn done(bench: &Bench, command: Value) {
    send(bench, &command).await.unwrap();
}

async fn refused(bench: &Bench, command: Value, why: &str) {
    let answer = send(bench, &command).await;
    let error = answer.expect_err(&format!("{command} is not refused"));
    assert!(error.contains(why), "{command}: {error}");
}

fn area(bench: &Bench, name: &str) -> Value {
    let area = serde_json::from_value(json!(name)).expect("there is no such area");
    let snapshot = serde_json::to_value(bench.app.snapshot(area)).unwrap();
    snapshot["state"][name].clone()
}

fn row(bench: &Bench, plan: Id<Plan>) -> Value {
    let rows = area(bench, "plan")["plans"].clone();
    let rows = rows.as_array().unwrap();
    rows.iter()
        .find(|row| row["id"] == json!(plan))
        .unwrap()
        .clone()
}

async fn open(bench: &Bench, plan: Id<Plan>) -> Value {
    done(bench, json!({"open_plan": {"id": plan}})).await;
    area(bench, "open_plan")["plan"].clone()
}

async fn dialog(bench: &Bench, plan: Id<Plan>, wish: Value) -> Value {
    let mut arguments = json!({"id": plan, "starts": null, "ends_on_goal": false,
                               "from_week": null});
    for (key, value) in wish.as_object().unwrap() {
        arguments[key] = value.clone();
    }
    let answer = send(bench, &json!({"preview_follow": arguments})).await;
    let Answer::Follow(dialog) = answer.unwrap() else {
        panic!("no dialog");
    };
    serde_json::to_value(dialog).unwrap()
}

async fn follow(bench: &Bench, plan: Id<Plan>, starts: Date) {
    let command = json!({"follow_plan": {"id": plan, "starts": starts, "from_week": 1}});
    done(bench, command).await;
}

/// The entries of the calendar, by day.
fn entries(bench: &Bench) -> Vec<Record<PlannedSession>> {
    let mut entries = bench
        .app
        .store()
        .read(|reader| reader.all::<PlannedSession>())
        .unwrap();
    entries.sort_by_key(|entry| entry.data.date);
    entries
}

fn days(bench: &Bench) -> Vec<(Date, String)> {
    let entries = entries(bench).into_iter();
    entries.map(|e| (e.data.date, e.data.title)).collect()
}

fn sessions(bench: &Bench, plan: Id<Plan>) -> Vec<Record<PlanSession>> {
    let mut sessions = bench
        .app
        .store()
        .read(|reader| reader.plan_sessions_of(plan))
        .unwrap();
    sessions.sort_by_key(|session| (session.data.week, session.data.day));
    sessions
}

/// As a ride would have it.
async fn mark_done(bench: &Bench, entry: Id<PlannedSession>) {
    bench
        .app
        .store()
        .write(|writer| writer.edit(entry, |session| session.status = SessionStatus::Done))
        .unwrap();
    bench.app.close_plan().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn an_imported_plan_is_listed_and_not_followed() {
    let (bench, plan) = with_short().await;
    let listed = row(&bench, plan);
    assert_eq!(listed["is_followed"], false);
    assert_eq!(listed["state_text"], "Not followed");
    assert_eq!(listed["progress"], Value::Null);
    assert_eq!(listed["weeks_text"], "3 weeks");
    assert_eq!(
        listed["goal_text"],
        "Short day · Sun 17 Jan 2027 · in 26 days"
    );
    assert_eq!(listed["shape"].as_array().unwrap().len(), 3);
    let actions: Vec<&str> = listed["offers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|offer| offer["action"].as_str().unwrap())
        .collect();
    assert_eq!(
        actions,
        [
            "open",
            "follow",
            "edit",
            "duplicate",
            "rename",
            "export",
            "delete"
        ]
    );
    // Neither on the calendar nor among the goals.
    assert!(entries(&bench).is_empty());
    assert_eq!(area(&bench, "plan")["goals"], json!([]));
    assert_eq!(area(&bench, "plan")["goals_title_text"], "Goal");

    let opened = open(&bench, plan).await;
    assert_eq!(opened["is_followed"], false);
    assert_eq!(opened["current_week"], Value::Null);
    assert_eq!(
        opened["facts_text"],
        "Not followed · 3 weeks · 30 min to 2 h a week · Short day · Sun 17 Jan 2027 · in 26 days"
    );
    assert_eq!(opened["weeks"][0]["monday_date"], Value::Null);
    assert_eq!(opened["phases"][0]["span_text"], "Weeks 1 to 2");
    assert_eq!(opened["week"]["heading_text"], "Week 1");
    assert_eq!(opened["week"]["totals_text"], "1 h 00");
    assert_eq!(opened["week"]["about_text"], "Only");
    let tuesday = &opened["week"]["days"][1];
    assert_eq!(
        (&tuesday["weekday_text"], &tuesday["date"]),
        (&json!("Tuesday"), &Value::Null)
    );
    assert_eq!(tuesday["sessions"][0]["card"], Value::Null);
    assert_eq!(tuesday["sessions"][0]["calendar_text"], Value::Null);
    let load = tuesday["sessions"][0]["load_text"]
        .as_str()
        .map(|load| format!("Est. load {load}"));
    assert_eq!(tuesday["sessions"][0]["load_label"], json!(load));
    assert_eq!(opened["week"]["days"][0]["empty_text"], "Rest");
    bench.app.close().await;
}

#[tokio::test(start_paused = true)]
async fn the_dialog_says_what_following_would_be() {
    let (bench, plan) = with_short().await;
    let usual = dialog(&bench, plan, json!({})).await;
    assert_eq!(usual["starts_date"], "2026-12-28");
    assert_eq!(usual["from_week"], 1);
    assert_eq!(usual["left_out_text"], Value::Null);
    assert_eq!(usual["shared_days_text"], Value::Null);
    assert_eq!(
        usual["places_text"],
        "3 sessions go on the calendar, from Tue 29 Dec to Sun 17 Jan."
    );
    assert_eq!(
        usual["end_on_goal_text"],
        "So that it ends on the goal, Sun 17 Jan 2027"
    );
    assert_eq!(usual["mirror_text"], Value::Null);
    assert_eq!(usual["can_end_on_goal"], true);
    let mondays = usual["mondays"].as_array().unwrap();
    assert_eq!(mondays.len(), 13);
    assert_eq!(mondays[0]["label"], "This week · 21 Dec");
    assert_eq!(mondays[1]["label"], "Next week · 28 Dec");
    assert_eq!(mondays[1]["is_chosen"], true);
    assert_eq!(
        usual["offer"]["command"],
        json!({"follow_plan": {"id": plan, "starts": "2026-12-28", "from_week": 1}})
    );

    // The goal is three weeks after the Monday of this week's next.
    let ending = dialog(&bench, plan, json!({"ends_on_goal": true})).await;
    assert_eq!(ending["starts_date"], "2026-12-28");
    for (week, starts, left_out) in [
        (2, "2027-01-04", "Week 1 is left out."),
        (3, "2027-01-11", "Weeks 1 to 2 are left out."),
    ] {
        let wish = json!({"ends_on_goal": true, "from_week": week});
        let later = dialog(&bench, plan, wish).await;
        assert_eq!(later["starts_date"], starts);
        assert_eq!(later["left_out_text"], left_out);
    }
    // Nothing was followed by looking.
    assert!(entries(&bench).is_empty());
    bench.app.close().await;
}

#[tokio::test(start_paused = true)]
async fn what_cannot_be_followed_is_refused() {
    let (bench, plan) = with_short().await;
    let preview = |id: Id<Plan>, ends_on_goal: bool, from_week: u16| {
        json!({"preview_follow": {"id": id, "starts": null, "ends_on_goal": ends_on_goal,
                                  "from_week": from_week}})
    };
    refused(&bench, preview(plan, false, 4), "there is no week 4").await;
    let follow_from = |starts: &str, week: u16| json!({"follow_plan": {"id": plan, "starts": starts, "from_week": week}});
    refused(&bench, follow_from("2026-12-29", 1), "Monday").await;
    refused(&bench, follow_from("2026-12-28", 4), "week 4").await;
    refused(
        &bench,
        json!({"stop_plan": {"id": plan}}),
        "is not followed",
    )
    .await;

    // A goal still to come is not followed past.
    let near = import(&bench, &short("Near", Some("2026-12-28"))).await;
    let told = dialog(&bench, near, json!({})).await;
    // The store would refuse it, and the dialog says so before anything is confirmed.
    assert_eq!(
        told["offer"]["refused_text"],
        "The goal's day, Mon 28 Dec 2026, is not after Mon 28 Dec 2026: change the goal first, \
         or begin earlier."
    );
    refused(
        &bench,
        json!({"follow_plan": {"id": near, "starts": "2026-12-28", "from_week": 1}}),
        "is not after",
    )
    .await;
    // A goal on the Monday the only week would begin on cannot be ended on.
    let mut one_week = short("One week", Some("2027-01-04"));
    one_week["weeks"] = json!(1);
    one_week["phases"] = json!([]);
    one_week["sessions"].as_array_mut().unwrap().truncate(1);
    let one_week = import(&bench, &one_week).await;
    let told = dialog(&bench, one_week, json!({})).await;
    assert_eq!(told["can_end_on_goal"], false);
    assert_eq!(
        told["end_on_goal_text"],
        "It is too late to end on the goal."
    );
    assert_eq!(told["goal_passed_text"], Value::Null);
    let without = import(&bench, &short("Open ended", None)).await;
    refused(&bench, preview(without, true, 1), "no goal with a date").await;
    assert_eq!(
        dialog(&bench, without, json!({})).await["end_on_goal_text"],
        Value::Null
    );

    follow(&bench, plan, NEXT_MONDAY).await;
    refused(&bench, preview(plan, false, 1), "followed already").await;
    refused(&bench, follow_from("2026-12-28", 1), "followed already").await;
    assert_eq!(entries(&bench).len(), 3);
    bench.app.close().await;
}

#[tokio::test(start_paused = true)]
async fn days_shared_with_another_followed_plan_are_counted_once() {
    let (bench, plan) = with_short().await;
    let mut other = short("Other", None);
    // Two sessions on one day are one day.
    let twice = json!({"week": 1, "day": "tuesday", "title": "Again", "duration_s": 600});
    other["sessions"].as_array_mut().unwrap().push(twice);
    let other = import(&bench, &other).await;
    let shared = async || dialog(&bench, other, json!({})).await["shared_days_text"].clone();
    // A plan that is not followed is not there.
    assert_eq!(shared().await, Value::Null);
    follow(&bench, plan, NEXT_MONDAY).await;
    assert_eq!(
        shared().await,
        "Another plan also has sessions on Tue 29 Dec, Tue 5 Jan and Sun 17 Jan."
    );
    // What is skipped or done is no longer in the way.
    let first = entries(&bench)[0].id;
    bench.app.skip_session(first).await.unwrap();
    let second = entries(&bench)[1].id;
    mark_done(&bench, second).await;
    assert_eq!(
        shared().await,
        "Another plan also has sessions on Sun 17 Jan."
    );
    bench.app.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_stopped_plan_offers_to_go_on_where_it_was_stopped() {
    let (bench, plan) = with_short().await;
    follow(&bench, plan, THIS_MONDAY).await;
    mark_done(&bench, entries(&bench)[0].id).await;
    let listed = row(&bench, plan);
    assert_eq!(listed["state_text"], "Following · week 1 of 3");
    assert_eq!(listed["progress"]["text"], "Week 1 of 3");
    let stop = listed["offers"][1].clone();
    assert_eq!(
        stop["confirm_text"],
        "Stop following \"Short\"? Its 2 unridden sessions leave the calendar. Ridden ones stay."
    );
    done(&bench, stop["command"].clone()).await;
    assert_eq!(days(&bench), [(TODAY, "First".to_owned())]);
    let listed = row(&bench, plan);
    assert_eq!(listed["state_text"], "Stopped after week 1");
    assert_eq!(listed["is_followed"], false);
    assert_eq!(listed["progress"], Value::Null);
    let again = dialog(&bench, plan, json!({})).await;
    assert_eq!(again["from_week"], 2);
    assert_eq!(again["weeks"][1]["label"], "2, after where you stopped");
    bench.app.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_followed_plan_says_where_it_stands() {
    let (bench, plan) = with_short().await;
    follow(&bench, plan, NEXT_MONDAY).await;
    assert_eq!(row(&bench, plan)["state_text"], "Begins Mon 28 Dec");
    let opened = open(&bench, plan).await;
    assert_eq!(opened["weeks"][0]["monday_text"], "28 Dec");
    assert_eq!(opened["phases"][0]["span_text"], "28 Dec to 10 Jan");

    // One followed five weeks ago is past its last week.
    let old = import(&bench, &short("Old", None)).await;
    let start = date(2026, 11, 16);
    bench
        .app
        .store()
        .write(|writer| writer.follow_from(old, start, 1, start))
        .unwrap();
    bench.app.close_plan().await.unwrap();
    let listed = row(&bench, old);
    assert_eq!(listed["state_text"], "Finished");
    assert_eq!(listed["is_followed"], true);
    assert_eq!(listed["progress"], Value::Null);
    bench.app.close().await;
}

#[tokio::test(start_paused = true)]
async fn several_plans_are_followed_at_once_and_the_nearest_goal_leads() {
    let (bench, later) = with_short().await;
    let mut sooner = short("Sooner", Some("2027-01-03"));
    sooner["sessions"][0]["title"] = json!("Core");
    let sooner = import(&bench, &sooner).await;
    follow(&bench, later, NEXT_MONDAY).await;
    follow(&bench, sooner, NEXT_MONDAY).await;
    let goals = area(&bench, "plan")["goals"].clone();
    let told: Vec<(&Value, &Value)> = goals
        .as_array()
        .unwrap()
        .iter()
        .map(|goal| (&goal["plan"], &goal["goal_date_text"]))
        .collect();
    assert_eq!(area(&bench, "plan")["goals_title_text"], "Goals");
    assert_eq!(goals[0]["plan_text"], "Sooner");
    assert_eq!(
        told,
        [
            (&json!(sooner), &json!("Sun 3 Jan 2027")),
            (&json!(later), &json!("Sun 17 Jan 2027"))
        ]
    );
    // Both have their session on the day, and neither took the other's off.
    let calendar = bench.app.calendar().latest();
    let cards = &calendar.day(date(2026, 12, 29)).unwrap().cards;
    assert_eq!(cards.len(), 2);
    assert_eq!(entries(&bench).len(), 6);
    bench.app.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_session_is_moved_replaced_and_removed_by_hand() {
    let (bench, plan) = with_short().await;
    refused(
        &bench,
        json!({"open_plan_week": {"week": 2}}),
        "No plan is open",
    )
    .await;
    follow(&bench, plan, THIS_MONDAY).await;
    let opened = open(&bench, plan).await;
    assert_eq!(opened["week"]["heading_text"], "Week 1 · 21 Dec to 27 Dec");
    assert_eq!(
        opened["facts_text"],
        "Following · week 1 of 3 · Short day · Sun 17 Jan 2027 · in 26 days"
    );
    refused(&bench, json!({"open_plan_week": {"week": 9}}), "not a week").await;
    done(&bench, json!({"open_plan_week": {"week": 2}})).await;
    let week = area(&bench, "open_plan")["plan"]["week"].clone();
    assert_eq!(week["heading_text"], "Week 2 · 28 Dec to 3 Jan");

    let [first, second, third] = sessions(&bench, plan).try_into().unwrap();
    let to = |id: Id<PlanSession>, week: u16, day: &str| json!({"move_plan_session": {"id": id, "week": week, "weekday": day}});
    done(&bench, to(second.id, 3, "monday")).await;
    assert_eq!(days(&bench)[1], (date(2027, 1, 4), "Second".to_owned()));
    refused(&bench, to(second.id, 4, "monday"), "week").await;

    let workout = coach_core::workout::Workout::from_json(
        r#"{"name": "Spin", "steps": [{"duration_s": 900,
            "target": {"type": "steady", "value": 50, "unit": "percent_ftp"}}]}"#,
    )
    .unwrap();
    let workout = bench
        .app
        .store()
        .write(|writer| {
            let workout = coach_core::model::LibraryWorkout {
                code: None,
                plan: None,
                workout,
            };
            writer.insert(Source::User, workout)
        })
        .unwrap()
        .id;
    let replace = json!({"replace_plan_session_workout": {"id": third.id, "workout": workout}});
    done(&bench, replace).await;
    let third_entry = entries(&bench).pop().unwrap().data;
    assert_eq!(third_entry.title, "Third");
    assert_eq!(third_entry.workout.unwrap().workout.name, "Spin");

    mark_done(&bench, entries(&bench)[0].id).await;
    let ridden = "It has been ridden: it stays where it is.";
    refused(&bench, to(first.id, 2, "friday"), ridden).await;
    let opened = open(&bench, plan).await;
    let offers = opened["week"]["days"][1]["sessions"][0]["offers"].clone();
    // Replace and remove.
    for offer in offers.as_array().unwrap() {
        assert_eq!(offer["refused_text"], ridden, "{offers}");
    }
    assert_eq!(offers.as_array().unwrap().len(), 2);

    done(&bench, json!({"remove_plan_session": {"id": second.id}})).await;
    assert_eq!(sessions(&bench, plan).len(), 2);
    assert_eq!(entries(&bench).len(), 2);
    done(&bench, json!({"close_plan": null})).await;
    assert_eq!(area(&bench, "open_plan")["plan"], Value::Null);
    bench.app.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_plan_is_renamed_duplicated_and_deleted() {
    let (bench, plan) = with_short().await;
    follow(&bench, plan, NEXT_MONDAY).await;
    let rename = |name: &str| json!({"rename_plan": {"id": plan, "name": name}});
    refused(&bench, rename("  "), "name").await;
    done(&bench, rename("Spring")).await;
    assert_eq!(row(&bench, plan)["name"], "Spring");
    let duplicate = json!({"duplicate_plan": {"id": plan, "name": null}});
    let Answer::MadePlan(copy) = send(&bench, &duplicate).await.unwrap() else {
        panic!("no copy");
    };
    let listed = row(&bench, copy);
    assert_eq!(listed["name"], "Spring (copy)");
    assert_eq!(listed["state_text"], "Not followed");
    assert_eq!(sessions(&bench, copy).len(), 3);
    assert_eq!(entries(&bench).len(), 3);
    done(&bench, json!({"delete_plan": {"id": plan}})).await;
    assert!(entries(&bench).is_empty());
    assert_eq!(area(&bench, "plan")["plans"].as_array().unwrap().len(), 1);
    bench.app.close().await;
}

fn draft(changes: Vec<Change>) -> Draft {
    Draft {
        changes,
        reason: "r".to_owned(),
        evidence: Vec::new(),
        about: None,
        expires_at: None,
    }
}

async fn freedom(bench: &Bench, freedom: &str) {
    let value = coach_core::model::settings::SettingValue::Text(freedom.to_owned());
    bench
        .app
        .set_setting(COACH_FREEDOM.spec.key, value)
        .await
        .unwrap();
}

async fn propose(bench: &Bench, change: Change) -> (Id<coach_core::model::Proposal>, bool) {
    let made = bench
        .app
        .propose_as_coach(draft(vec![change]))
        .await
        .unwrap();
    (made.id, made.status == ProposalStatus::Pending)
}

fn card(bench: &Bench, id: Id<coach_core::model::Proposal>) -> Value {
    let state = area(bench, "proposals");
    let cards = ["pending", "recent"]
        .iter()
        .flat_map(|list| state[list].as_array().unwrap().clone());
    cards
        .into_iter()
        .find(|card| card["id"] == json!(id))
        .unwrap()
}

fn follow_change(plan: Id<Plan>) -> Change {
    Change::FollowPlan {
        id: plan,
        revision: None,
        follow: Follow {
            starts: Some(NEXT_MONDAY),
            ends_on_goal: false,
            from_week: None,
        },
    }
}

#[tokio::test(start_paused = true)]
async fn following_and_stopping_are_always_asked_and_can_be_undone() {
    let (bench, plan) = with_short().await;
    let app = &bench.app;
    freedom(&bench, "plan").await;
    let (id, asks) = propose(&bench, follow_change(plan)).await;
    assert!(asks);
    let shown = card(&bench, id);
    assert_eq!(shown["plans"], json!([plan]));
    assert_eq!(
        shown["changes"][0],
        "The plan Short is followed from Mon 28 Dec"
    );
    let preview = app.proposal_preview(id).await.unwrap().unwrap();
    assert_eq!(
        preview.summary,
        ["The plan Short is followed.", "3 sessions are added."]
    );
    assert_eq!(preview.weeks.len(), 3);
    // A preview changes nothing.
    assert!(entries(&bench).is_empty());
    app.accept(id).await.unwrap();
    assert_eq!(entries(&bench).len(), 3);

    let stop = Change::StopPlan {
        id: plan,
        revision: None,
    };
    let (stopped, asks) = propose(&bench, stop).await;
    assert!(asks);
    let preview = app.proposal_preview(stopped).await.unwrap().unwrap();
    assert_eq!(
        preview.summary,
        [
            "The plan Short is no longer followed.",
            "3 sessions are removed."
        ]
    );
    app.accept(stopped).await.unwrap();
    assert!(entries(&bench).is_empty());
    app.undo(stopped).await.unwrap();
    assert_eq!(entries(&bench).len(), 3);
    app.undo(id).await.unwrap();
    assert!(entries(&bench).is_empty());
    assert_eq!(row(&bench, plan)["state_text"], "Not followed");
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_following_that_was_built_on_is_not_taken_back() {
    let (bench, plan) = with_short().await;
    let app = &bench.app;
    let (id, _) = propose(&bench, follow_change(plan)).await;
    app.accept(id).await.unwrap();
    tokio::time::advance(std::time::Duration::from_secs(60)).await;
    let mut added = sessions(&bench, plan)[0].data.clone();
    added.day = PlanDay::Friday;
    app.store()
        .write(|writer| writer.add_plan_session(Source::User, added))
        .unwrap();
    app.close_plan().await.unwrap();
    let why = "Its plan has put more on the calendar since.";
    assert_eq!(card(&bench, id)["cannot_undo"], why);
    let error = app.undo(id).await.unwrap_err().to_string();
    assert!(error.contains("put more on the calendar"), "{error}");
    assert_eq!(entries(&bench).len(), 4);
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_stop_with_a_change_of_a_session_can_be_taken_back() {
    let (bench, plan) = with_short().await;
    let app = &bench.app;
    follow(&bench, plan, NEXT_MONDAY).await;
    let before = days(&bench);
    let first = sessions(&bench, plan)[0].clone();
    let mut changed = first.data.clone();
    changed.title = "Another".to_owned();
    let changes = vec![
        Change::StopPlan {
            id: plan,
            revision: None,
        },
        Change::ChangePlanSession {
            id: first.id,
            revision: None,
            session: changed,
        },
    ];
    let id = app.propose_as_coach(draft(changes)).await.unwrap().id;
    tokio::time::advance(std::time::Duration::from_secs(60)).await;
    app.accept(id).await.unwrap();
    tokio::time::advance(std::time::Duration::from_secs(60)).await;
    app.undo(id).await.unwrap();
    assert_eq!(days(&bench), before);
    assert_eq!(sessions(&bench, plan)[0].data.title, "First");
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn the_coach_changes_a_plan_within_its_freedom() {
    let (bench, plan) = with_short().await;
    let app = &bench.app;
    let [first, second, _] = sessions(&bench, plan).try_into().unwrap();
    let mut friday = first.data.clone();
    friday.day = PlanDay::Friday;
    let mut longer = second.data.clone();
    longer.duration_s = Some(5400);
    let remove = Change::RemovePlanSession {
        id: second.id,
        revision: None,
    };

    freedom(&bench, "sessions").await;
    let (waits, asks) = propose(&bench, Change::AddPlanSession(friday.clone())).await;
    assert!(asks);
    let preview = app.proposal_preview(waits).await.unwrap().unwrap();
    assert_eq!(preview.summary, ["The calendar stays as it is."]);
    assert_eq!(
        card(&bench, waits)["changes"][0],
        "First is added to the plan Short, week 1, Friday"
    );
    app.decline(waits, "").await.unwrap();

    freedom(&bench, "plan").await;
    let (added, asks) = propose(&bench, Change::AddPlanSession(friday.clone())).await;
    assert!(!asks);
    assert_eq!(sessions(&bench, plan).len(), 4);
    app.undo(added).await.unwrap();
    assert_eq!(sessions(&bench, plan).len(), 3);
    let change = Change::ChangePlanSession {
        id: second.id,
        revision: None,
        session: longer,
    };
    let (changed, asks) = propose(&bench, change).await;
    assert!(!asks);
    assert_eq!(card(&bench, changed)["plans"], json!([plan]));
    assert_eq!(sessions(&bench, plan)[1].data.duration_s, Some(5400));
    // Taking a session out is asked about, however free he is.
    let (removal, asks) = propose(&bench, remove).await;
    assert!(asks);
    assert_eq!(
        card(&bench, removal)["changes"][0],
        "Second is taken out of the plan Short, week 2, Tuesday"
    );
    let duplicate = Change::DuplicatePlan {
        id: plan,
        revision: None,
        name: Some("Again".to_owned()),
    };
    let (copy, asks) = propose(&bench, duplicate).await;
    assert!(!asks);
    let plans = card(&bench, copy)["plans"].clone();
    assert_eq!(plans.as_array().unwrap().len(), 2, "{plans}");
    app.undo(copy).await.unwrap();
    assert_eq!(area(&bench, "plan")["plans"].as_array().unwrap().len(), 1);
    app.close().await;
}

/// However free the coach is, he asks before an entry leaves the calendar or is moved to a
/// day gone by, whichever change of a proposal does it. What moves nothing there stays free.
#[tokio::test(start_paused = true)]
async fn what_costs_the_calendar_an_entry_is_asked_and_the_rest_is_free() {
    let (bench, plan) = with_short().await;
    let app = &bench.app;
    freedom(&bench, "plan").await;
    let [_, second, third] = sessions(&bench, plan).try_into().unwrap();
    let change = |session: &Record<PlanSession>, week: u16, day: PlanDay| {
        let mut new = session.data.clone();
        (new.week, new.day) = (week, day);
        Change::ChangePlanSession {
            id: session.id,
            revision: None,
            session: new,
        }
    };
    // Not followed: nothing of it is on the calendar.
    let (not_followed, asks) = propose(&bench, change(&second, 1, PlanDay::Monday)).await;
    assert!(!asks);
    app.undo(not_followed).await.unwrap();

    follow(&bench, plan, THIS_MONDAY).await;
    let before = days(&bench);
    let second = sessions(&bench, plan)[1].clone();
    let third_now = sessions(&bench, plan)[2].clone();
    assert_eq!(third_now.id, third.id);
    // A week the plan does not have is no week to move to.
    let past_the_end = draft(vec![change(&second, 4, PlanDay::Tuesday)]);
    let error = app.propose_as_coach(past_the_end).await.unwrap_err();
    assert!(error.to_string().contains("3 weeks"), "{error}");
    // Today is Tuesday: the Monday of week 1 is gone by.
    let two = vec![
        change(&second, 2, PlanDay::Friday),
        change(&third_now, 1, PlanDay::Monday),
    ];
    let made = app.propose_as_coach(draft(two)).await.unwrap();
    assert_eq!(made.status, ProposalStatus::Pending);
    assert_eq!(days(&bench), before);
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn the_coach_does_not_move_what_was_ridden() {
    let (bench, plan) = with_short().await;
    let app = &bench.app;
    follow(&bench, plan, THIS_MONDAY).await;
    mark_done(&bench, entries(&bench)[0].id).await;
    let first = sessions(&bench, plan)[0].clone();
    let mut moved = first.data.clone();
    moved.day = PlanDay::Friday;
    let change = Change::ChangePlanSession {
        id: first.id,
        revision: None,
        session: moved,
    };
    let error = app.propose_as_coach(draft(vec![change])).await.unwrap_err();
    assert!(error.to_string().contains("has been ridden"), "{error}");
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_new_plan_is_put_on_the_calendar_only_if_that_is_said() {
    let bench = Bench::new();
    let app = &bench.app;
    freedom(&bench, "plan").await;
    let file = PlanFile::from_json(&short("New", Some("2027-01-17")).to_string()).unwrap();
    let followed = Change::CreatePlan {
        plan: file.clone(),
        follow: Some(Follow {
            starts: None,
            ends_on_goal: true,
            from_week: None,
        }),
    };
    let (id, asks) = propose(&bench, followed).await;
    assert!(asks);
    let preview = app.proposal_preview(id).await.unwrap().unwrap();
    let outline = preview.plan.unwrap();
    assert_eq!(outline.dates_text.as_deref(), Some("29 Dec to 17 Jan"));
    assert_eq!(outline.phases[0].dates_text, "28 Dec to 10 Jan");
    assert_eq!(preview.sessions.len(), 3);
    assert!(area(&bench, "plan")["plans"].as_array().unwrap().is_empty());
    app.decline(id, "").await.unwrap();

    let only = Change::CreatePlan {
        plan: file.clone(),
        follow: None,
    };
    freedom(&bench, "sessions").await;
    let (id, asks) = propose(&bench, only.clone()).await;
    assert!(asks);
    let preview = app.proposal_preview(id).await.unwrap().unwrap();
    assert_eq!(
        preview.summary,
        ["Following the new plan puts it on the calendar."]
    );
    let outline = preview.plan.unwrap();
    assert_eq!(outline.dates_text, None);
    assert_eq!(outline.phases[0].dates_text, "Weeks 1 to 2");
    assert!(preview.weeks.is_empty() && preview.sessions.is_empty());
    app.decline(id, "").await.unwrap();
    freedom(&bench, "plan").await;
    let (made, asks) = propose(&bench, only).await;
    assert!(!asks);
    assert!(entries(&bench).is_empty());
    assert_eq!(card(&bench, made)["plans"].as_array().unwrap().len(), 1);
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn the_followed_plans_lead_the_list() {
    let (bench, first) = with_short().await;
    let second = import(&bench, &short("Second", None)).await;
    let third = import(&bench, &short("Third", None)).await;
    let listed = || {
        let rows = area(&bench, "plan")["plans"].clone();
        rows.as_array()
            .unwrap()
            .iter()
            .map(|row| row["id"].clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(listed(), [json!(first), json!(second), json!(third)]);
    follow(&bench, third, NEXT_MONDAY).await;
    assert_eq!(listed(), [json!(third), json!(first), json!(second)]);
    bench.app.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_session_moved_in_the_calendar_says_the_day_it_stands_on() {
    let (bench, plan) = with_short().await;
    follow(&bench, plan, NEXT_MONDAY).await;
    let first = |opened: &Value| opened["week"]["days"][1]["sessions"][0].clone();
    let session = first(&open(&bench, plan).await);
    assert_eq!(session["calendar_date"], "2026-12-29");
    let entry = session["card"]["session"].clone();
    done(
        &bench,
        json!({"move_session": {"id": entry, "to": "2026-12-31"}}),
    )
    .await;
    let session = first(&area(&bench, "open_plan")["plan"]);
    assert_eq!(session["calendar_date"], "2026-12-31");
    assert_eq!(session["calendar_text"], "In the calendar on Thu 31 Dec");
    bench.app.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_goal_that_has_passed_reads_so_and_stands_in_nobody_s_way() {
    let bench = Bench::new();
    let old = import(&bench, &short("Old", Some("2026-12-01"))).await;
    assert_eq!(
        row(&bench, old)["goal_text"],
        "Old day · was Tue 1 Dec 2026"
    );
    let facts = open(&bench, old).await["facts_text"].clone();
    let facts = facts.as_str().unwrap();
    assert!(facts.ends_with("Old day · was Tue 1 Dec 2026"), "{facts}");
    let told = dialog(&bench, old, json!({})).await;
    assert_eq!(
        told["goal_passed_text"],
        "The goal (Tue 1 Dec 2026) has passed and is ignored."
    );
    assert_eq!(told["end_on_goal_text"], Value::Null);
    assert_eq!(told["can_end_on_goal"], false);
    assert_eq!(told["offer"]["refused_text"], Value::Null);
    refused(
        &bench,
        json!({"preview_follow": {"id": old, "starts": null, "ends_on_goal": true,
                                  "from_week": null}}),
        "has passed",
    )
    .await;
    follow(&bench, old, NEXT_MONDAY).await;
    assert_eq!(row(&bench, old)["is_followed"], true);
    assert_eq!(area(&bench, "plan")["goals"], json!([]));
    // A proposed plan's goal reads the same way.
    freedom(&bench, "sessions").await;
    let file = PlanFile::from_json(&short("New", Some("2026-12-01")).to_string()).unwrap();
    let change = Change::CreatePlan {
        plan: file,
        follow: None,
    };
    let (id, _) = propose(&bench, change).await;
    let preview = bench.app.proposal_preview(id).await.unwrap().unwrap();
    let goal = preview.plan.unwrap().goal_text.unwrap();
    assert!(goal.starts_with("New day, was "), "{goal}");
    bench.app.close().await;
}

/// The weekdays of a week of the opened plan that take a session.
fn takes(opened: &Value, week: usize) -> Vec<String> {
    let days = opened["weeks"][week]["drop_days"]
        .as_array()
        .unwrap()
        .iter();
    days.map(|day| day.as_str().unwrap().to_owned()).collect()
}

fn calendar_day(bench: &Bench, date: Date) -> Value {
    let weeks = area(bench, "calendar")["weeks"].clone();
    let days = weeks.as_array().unwrap().iter();
    days.flat_map(|week| week["days"].as_array().unwrap())
        .find(|day| day["date"] == json!(date))
        .unwrap()
        .clone()
}

#[tokio::test(start_paused = true)]
async fn what_can_be_dragged_and_where_to_is_told() {
    let (bench, plan) = with_short().await;
    let opened = open(&bench, plan).await;
    for week in 0..3 {
        assert_eq!(takes(&opened, week).len(), 7, "not followed: any day");
    }
    let tuesday = &opened["week"]["days"][1];
    assert_eq!(tuesday["holds_text"], "Tuesday will hold both");
    assert_eq!(opened["week"]["days"][0]["holds_text"], Value::Null);
    assert_eq!(tuesday["sessions"][0]["is_draggable"], true);

    follow(&bench, plan, THIS_MONDAY).await;
    let opened = open(&bench, plan).await;
    // Today is Tuesday: the Monday of this week is over.
    let from_today = [
        "tuesday",
        "wednesday",
        "thursday",
        "friday",
        "saturday",
        "sunday",
    ];
    assert_eq!(takes(&opened, 0), from_today);
    assert_eq!(takes(&opened, 2).len(), 7, "the last week");
    assert_eq!(opened["weeks"][1]["hold_text"], "Hold to open week 2");
    assert_eq!(
        opened["move_days"][3]["bar_text"],
        "drop to move to its Thursday"
    );
    assert_eq!(calendar_day(&bench, THIS_MONDAY)["drop_text"], Value::Null);
    assert_eq!(calendar_day(&bench, TODAY)["drop_text"], "To Tue 22");
    let card = &calendar_day(&bench, TODAY)["cards"][0];
    assert_eq!(
        card["drag"]["note_text"],
        "moves the day only, not the plan"
    );

    mark_done(&bench, entries(&bench)[0].id).await;
    let opened = open(&bench, plan).await;
    assert_eq!(
        opened["week"]["days"][1]["sessions"][0]["is_draggable"],
        false
    );
    assert_eq!(calendar_day(&bench, TODAY)["cards"][0]["drag"], Value::Null);
    bench.app.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_move_is_undone_exactly() {
    let (bench, plan) = with_short().await;
    follow(&bench, plan, THIS_MONDAY).await;
    let [_, second, _] = sessions(&bench, plan).try_into().unwrap();
    // Moved on the calendar and skipped: what moving it back by hand would not restore.
    let entry = entries(&bench)[1].id;
    done(
        &bench,
        json!({"move_session": {"id": entry, "to": "2026-12-31"}}),
    )
    .await;
    done(&bench, json!({"skip_session": {"id": entry}})).await;
    let state = || {
        let entries: Vec<_> = entries(&bench)
            .into_iter()
            .map(|e| (e.id, e.data))
            .collect();
        let sessions: Vec<_> = sessions(&bench, plan).into_iter().map(|s| s.data).collect();
        (entries, sessions)
    };
    let before = state();
    open(&bench, plan).await;

    let to = |week: u16, day: &str| json!({"move_plan_session": {"id": second.id, "week": week, "weekday": day}});
    // To where it is: nothing to undo.
    assert!(matches!(
        send(&bench, &to(2, "tuesday")).await,
        Ok(Answer::Done)
    ));
    let Ok(Answer::Moved(moved)) = send(&bench, &to(3, "friday")).await else {
        panic!("no answer of the move");
    };
    assert_eq!(moved.text, "Moved to Friday, week 3");
    assert_eq!(moved.id, second.id.to_string());
    assert_ne!(state(), before);
    let undo = serde_json::to_value(&moved.undo).unwrap()["command"].clone();
    done(&bench, undo.clone()).await;
    assert_eq!(state(), before);
    refused(&bench, undo, "no longer").await;

    // A move on the calendar, and what has changed since it.
    let on = json!({"move_session": {"id": entry, "to": "2027-01-02"}});
    let Ok(Answer::Moved(moved)) = send(&bench, &on).await else {
        panic!("no answer of the move");
    };
    assert_eq!(moved.text, "Moved to Sat 2 Jan");
    done(&bench, json!({"restore_session": {"id": entry}})).await;
    let undo = serde_json::to_value(&moved.undo).unwrap()["command"].clone();
    refused(&bench, undo, "since").await;
    bench.app.close().await;
}

#[tokio::test(start_paused = true)]
async fn plans_made_at_one_instant_keep_the_order_they_were_made_in() {
    let bench = Bench::new();
    let names = ["One", "Two", "Three", "Four", "Five", "Six"];
    for name in names {
        let mut plan = short(name, None);
        plan["workouts"] = json!([{"code": "A", "workout": {"name": name, "steps":
            [{"duration_s": 600, "target": {"type": "steady", "value": 60, "unit": "percent_ftp"}}]}}]);
        import(&bench, &plan).await;
    }
    let listed = |app: &coach_app_core::App| {
        let plans = app.plan().latest().plans.clone();
        let library = app.library().latest();
        let groups: Vec<String> = library
            .workouts
            .iter()
            .filter(|card| card.plan.is_some())
            .map(|card| card.group_text.clone())
            .collect();
        let rows: Vec<String> = plans.iter().map(|row| row.name.clone()).collect();
        (rows, groups)
    };
    let made: Vec<String> = names.map(str::to_owned).into();
    for _ in 0..3 {
        assert_eq!(listed(&bench.app), (made.clone(), made.clone()));
        // Another write, and the areas are made anew.
        let id = bench.app.plan().latest().plans[0].id;
        bench.app.rename_plan(id, "One".to_owned()).await.unwrap();
    }
    bench.app.close().await;
    let again = common::open(&bench.root, &bench.sim, common::clock(TODAY));
    assert_eq!(listed(&again), (made.clone(), made));
}
