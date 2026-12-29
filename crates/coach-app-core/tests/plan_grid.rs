//! A plan made and changed by hand in its grid: every change and every refusal, what a
//! followed plan's calendar does, and taking changes back.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use coach_app_core::command::{Answer, Command};
use coach_core::model::{
    Id, LibraryWorkout, Plan, PlanSession, PlannedSession, Record, SessionStatus, Source,
};
use common::Bench;
use jiff::civil::{Date, date};
use serde_json::{Value, json};

/// The bench's today is Tuesday 22 December; this is its Monday.
const THIS_MONDAY: Date = date(2026, 12, 21);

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

fn grid(bench: &Bench) -> Value {
    let area = serde_json::from_value(json!("plan_grid")).unwrap();
    let snapshot = serde_json::to_value(bench.app.snapshot(area)).unwrap();
    snapshot["state"]["plan_grid"]["grid"].clone()
}

fn day(bench: &Bench, week: usize, day: usize) -> Value {
    grid(bench)["weeks"][week - 1]["days"][day].clone()
}

/// The names of the sessions of a day.
fn titles(bench: &Bench, week: usize, of: usize) -> Vec<String> {
    let sessions = day(bench, week, of)["sessions"].clone();
    let sessions = sessions.as_array().unwrap();
    sessions
        .iter()
        .map(|one| one["title"].as_str().unwrap().to_owned())
        .collect()
}

fn session(bench: &Bench, week: usize, of: usize) -> Value {
    day(bench, week, of)["sessions"][0].clone()
}

fn workout(bench: &Bench, name: &str) -> Id<LibraryWorkout> {
    let steps = json!([{"duration_s": 3600,
        "target": {"type": "steady", "value": 60, "unit": "percent_ftp"}}]);
    let data = serde_json::from_value(json!({"workout": {"name": name, "steps": steps}})).unwrap();
    let record = bench
        .app
        .store()
        .write(|writer| writer.insert(Source::User, data))
        .unwrap();
    record.id
}

async fn made(bench: &Bench, weeks: u16) -> Id<Plan> {
    let command =
        json!({"create_plan": {"name": "Mine", "weeks": weeks, "goal": "", "goal_date": ""}});
    let Answer::MadePlan(plan) = send(bench, &command).await.unwrap() else {
        panic!("no plan");
    };
    done(bench, json!({"open_plan_grid": {"id": plan}})).await;
    plan
}

async fn edit(bench: &Bench, plan: Id<Plan>, change: Value) {
    done(bench, json!({"edit_plan": {"id": plan, "change": change}})).await;
}

async fn undo(bench: &Bench, plan: Id<Plan>) {
    done(bench, json!({"undo_plan_edit": {"id": plan}})).await;
}

fn add(week: u16, weekday: &str, what: Value) -> Value {
    json!({"add": {"week": week, "weekday": weekday, "session": what}})
}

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

/// What is stored of a plan, without the revisions, which only count.
fn stored(bench: &Bench, plan: Id<Plan>) -> (Plan, Vec<(Id<PlanSession>, PlanSession)>) {
    bench
        .app
        .store()
        .read(|reader| {
            let mut sessions: Vec<_> = reader
                .plan_sessions_of(plan)?
                .into_iter()
                .map(|record| (record.id, record.data))
                .collect();
            sessions.sort_by_key(|(id, _)| *id);
            Ok((reader.get(plan)?.data, sessions))
        })
        .unwrap()
}

async fn follow(bench: &Bench, plan: Id<Plan>) {
    let command = json!({"follow_plan": {"id": plan, "starts": THIS_MONDAY, "from_week": 1}});
    done(bench, command).await;
}

#[tokio::test(start_paused = true)]
async fn a_new_plan_is_an_empty_grid() {
    let bench = Bench::new();
    let command = json!({"create_plan": {"name": " Spring build ", "weeks": 8,
        "goal": "Gran Fondo", "goal_date": "3 Apr 2027"}});
    let Answer::MadePlan(plan) = send(&bench, &command).await.unwrap() else {
        panic!("no plan");
    };
    done(&bench, json!({"open_plan_grid": {"id": plan}})).await;
    let grid = grid(&bench);
    assert_eq!(grid["name"], "Spring build");
    assert_eq!(grid["weeks"].as_array().unwrap().len(), 8);
    assert_eq!(grid["weeks"][0]["days"].as_array().unwrap().len(), 7);
    assert_eq!(grid["weeks"][0]["hours_text"], Value::Null);
    assert_eq!(grid["weeks"][0]["load_text"], "0");
    assert_eq!(grid["last_change"], Value::Null);
    assert_eq!(day(&bench, 5, 4)["add_text"], "Add to Friday, week 5");
    let goal = stored(&bench, plan).0.goal.unwrap();
    assert_eq!(
        (goal.name.as_str(), goal.date),
        ("Gran Fondo", Some(date(2027, 4, 3)))
    );

    for (name, weeks, goal, when, why) in [
        (" ", 8, "", "", "Give the plan a name."),
        ("x", 0, "", "", "Choose how many weeks"),
        ("x", 8, "", "3 Apr 2027", "Name the goal"),
        ("x", 8, "y", "April", "Give the date"),
    ] {
        let command = json!({"create_plan": {"name": name, "weeks": weeks,
            "goal": goal, "goal_date": when}});
        refused(&bench, command, why).await;
    }
    // What the store would refuse is said of the field, never as `field: reason`.
    let long = "n".repeat(201);
    for (name, goal, why) in [
        (long.as_str(), "", "The plan's name is too long."),
        ("x", long.as_str(), "The goal's name is too long."),
    ] {
        let command =
            json!({"create_plan": {"name": name, "weeks": 8, "goal": goal, "goal_date": ""}});
        refused(&bench, command, why).await;
    }
    done(&bench, json!("close_plan_grid")).await;
    assert_eq!(self::grid(&bench), Value::Null);
}

#[tokio::test(start_paused = true)]
async fn sessions_are_added_moved_changed_and_taken_out_and_each_is_taken_back() {
    let bench = Bench::new();
    let easy = workout(&bench, "Easy");
    let other = workout(&bench, "Other");
    let plan = made(&bench, 2).await;
    let mut states = vec![stored(&bench, plan)];

    edit(&bench, plan, add(1, "tuesday", json!({"workout": easy}))).await;
    states.push(stored(&bench, plan));
    assert_eq!(titles(&bench, 1, 1), ["Easy"]);
    let tile = session(&bench, 1, 1);
    assert_eq!(tile["length"]["text"], "1 h 00");
    assert!(!tile["blocks"].as_array().unwrap().is_empty());
    assert_eq!(grid(&bench)["weeks"][0]["hours_text"], "1 h 00");
    assert_eq!(
        grid(&bench)["last_change"]["text"],
        "Added Easy to Tuesday, week 1"
    );

    let plain = json!({"plain": {"title": "Long ride", "length": "2 h 30"}});
    edit(&bench, plan, add(1, "tuesday", plain)).await;
    states.push(stored(&bench, plan));
    edit(&bench, plan, add(2, "friday", json!({"test": "ftp"}))).await;
    states.push(stored(&bench, plan));
    assert_eq!(titles(&bench, 1, 1), ["Easy", "Long ride"]);
    assert_eq!(session(&bench, 2, 4)["is_test"], true);

    let id = session(&bench, 1, 1)["id"].clone();
    edit(
        &bench,
        plan,
        json!({"move": {"session": id, "week": 2, "weekday": "monday"}}),
    )
    .await;
    states.push(stored(&bench, plan));
    assert_eq!(titles(&bench, 2, 0), ["Easy"]);
    assert_eq!(
        grid(&bench)["last_change"]["text"],
        "Moved Easy to Monday, week 2"
    );

    // The name that was the workout's follows the new one.
    edit(
        &bench,
        plan,
        json!({"set_workout": {"session": id, "workout": other}}),
    )
    .await;
    states.push(stored(&bench, plan));
    assert_eq!(titles(&bench, 2, 0), ["Other"]);

    edit(&bench, plan, json!({"remove": id})).await;
    assert!(titles(&bench, 2, 0).is_empty());

    for state in states.iter().rev() {
        undo(&bench, plan).await;
        assert_eq!(&stored(&bench, plan), state);
    }
    assert_eq!(grid(&bench)["last_change"], Value::Null);
    let command = json!({"undo_plan_edit": {"id": plan}});
    refused(&bench, command, "nothing to undo").await;
}

#[tokio::test(start_paused = true)]
async fn weeks_phases_and_the_name_are_changed_and_taken_back() {
    let bench = Bench::new();
    let plan = made(&bench, 4).await;
    let name = |first: u16, last: u16, name: &str| {
        json!({"name_phase": {"first_week": first, "last_week": last,
            "name": name, "notes": ""}})
    };
    let phases = |bench: &Bench| {
        let phases = stored(bench, plan).0.phases.into_iter();
        phases
            .map(|p| (p.name, p.first_week, p.last_week))
            .collect::<Vec<_>>()
    };
    edit(&bench, plan, name(1, 4, "Base")).await;
    edit(&bench, plan, name(3, 3, "Easy")).await;
    assert_eq!(
        phases(&bench),
        [
            ("Base".to_owned(), 1, 2),
            ("Easy".to_owned(), 3, 3),
            ("Base".to_owned(), 4, 4)
        ]
    );
    assert_eq!(grid(&bench)["weeks"][2]["phase"]["name"], "Easy");
    edit(&bench, plan, name(1, 2, "")).await;
    assert_eq!(phases(&bench).len(), 2);
    assert_eq!(grid(&bench)["weeks"][0]["phase"], Value::Null);
    undo(&bench, plan).await;
    assert_eq!(phases(&bench).len(), 3);

    let before = stored(&bench, plan);
    edit(&bench, plan, json!("add_week")).await;
    assert_eq!(stored(&bench, plan).0.weeks, 5);
    edit(&bench, plan, add(5, "sunday", json!({"test": "ftp"}))).await;
    let remove = grid(&bench)["remove_week"].clone();
    assert_eq!(remove["confirm_text"], "Remove week 5 and its 1 session?");
    edit(&bench, plan, json!("remove_last_week")).await;
    assert_eq!(stored(&bench, plan), before);
    // One step, taken back as one.
    undo(&bench, plan).await;
    assert_eq!(titles(&bench, 5, 6), ["FTP test"]);

    edit(&bench, plan, json!({"rename": "Autumn"})).await;
    assert_eq!(grid(&bench)["name"], "Autumn");
    undo(&bench, plan).await;
    assert_eq!(grid(&bench)["name"], "Mine");
}

#[tokio::test(start_paused = true)]
async fn what_cannot_be_done_is_refused_and_changes_nothing() {
    let bench = Bench::new();
    let plan = made(&bench, 1).await;
    let other = made(&bench, 1).await;
    edit(&bench, other, add(1, "monday", json!({"test": "ftp"}))).await;
    let theirs = session(&bench, 1, 0)["id"].clone();
    done(&bench, json!({"open_plan_grid": {"id": plan}})).await;
    let before = stored(&bench, plan);
    assert_eq!(
        grid(&bench)["remove_week"]["refused_text"],
        "A plan has at least one week."
    );
    let plain = json!({"plain": {"title": "Ride", "length": "soon"}});
    for (change, why) in [
        (add(2, "monday", json!({"test": "ftp"})), "not a week"),
        (add(1, "monday", plain), "Give a length"),
        (
            add(
                1,
                "monday",
                json!({"plain": {"title": " ", "length": "1 h"}}),
            ),
            "title",
        ),
        (json!("remove_last_week"), "weeks"),
        (json!({"remove": theirs}), "another plan"),
        (
            json!({"name_phase": {"first_week": 1, "last_week": 2, "name": "x", "notes": ""}}),
            "not weeks",
        ),
    ] {
        let command = json!({"edit_plan": {"id": plan, "change": change}});
        refused(&bench, command, why).await;
    }
    assert_eq!(stored(&bench, plan), before);
    assert_eq!(grid(&bench)["last_change"], Value::Null);
}

#[tokio::test(start_paused = true)]
async fn a_followed_plan_s_calendar_follows_the_hand() {
    let bench = Bench::new();
    let easy = workout(&bench, "Easy");
    let plan = made(&bench, 2).await;
    follow(&bench, plan).await;

    // Today is Tuesday: Monday is gone and takes nothing.
    assert_eq!(day(&bench, 1, 0)["accepts"], false);
    assert_eq!(day(&bench, 1, 1)["accepts"], true);
    let command = json!({"edit_plan": {"id": plan,
        "change": add(1, "monday", json!({"workout": easy}))}});
    refused(&bench, command, "past").await;

    edit(&bench, plan, add(1, "friday", json!({"workout": easy}))).await;
    assert_eq!(days(&bench), [(date(2026, 12, 25), "Easy".to_owned())]);
    let id = session(&bench, 1, 4)["id"].clone();
    let remove = session(&bench, 1, 4)["remove"].clone();
    assert_eq!(
        remove["confirm_text"],
        "Remove the session \"Easy\" from the plan and the calendar?"
    );
    edit(
        &bench,
        plan,
        json!({"move": {"session": id, "week": 2, "weekday": "monday"}}),
    )
    .await;
    assert_eq!(days(&bench), [(date(2026, 12, 28), "Easy".to_owned())]);
    edit(&bench, plan, json!({"remove": id})).await;
    assert!(days(&bench).is_empty());
    undo(&bench, plan).await;
    assert_eq!(days(&bench), [(date(2026, 12, 28), "Easy".to_owned())]);
    undo(&bench, plan).await;
    assert_eq!(days(&bench), [(date(2026, 12, 25), "Easy".to_owned())]);
    undo(&bench, plan).await;
    assert!(days(&bench).is_empty());
}

#[tokio::test(start_paused = true)]
async fn a_ridden_session_stays_as_it_is() {
    let bench = Bench::new();
    let easy = workout(&bench, "Easy");
    let other = workout(&bench, "Other");
    let plan = made(&bench, 2).await;
    follow(&bench, plan).await;
    edit(&bench, plan, add(2, "tuesday", json!({"workout": easy}))).await;
    let id = session(&bench, 2, 1)["id"].clone();
    let entry = entries(&bench)[0].id;
    bench
        .app
        .store()
        .write(|writer| writer.edit(entry, |session| session.status = SessionStatus::Done))
        .unwrap();
    done(&bench, json!({"open_plan_grid": {"id": plan}})).await;
    let tile = session(&bench, 2, 1);
    assert_eq!(tile["is_ridden"], true);
    assert!(tile["refused_text"].as_str().unwrap().contains("ridden"));
    assert_eq!(tile["remove"]["refused_text"], tile["refused_text"]);
    assert!(grid(&bench)["remove_week"]["refused_text"].is_string());

    let before = (stored(&bench, plan), entries(&bench));
    for change in [
        json!({"move": {"session": id, "week": 2, "weekday": "friday"}}),
        json!({"set_workout": {"session": id, "workout": other}}),
        json!({"remove": id}),
        json!("remove_last_week"),
    ] {
        let command = json!({"edit_plan": {"id": plan, "change": change}});
        refused(&bench, command, "ridden").await;
    }
    // Nor is its adding taken back.
    refused(&bench, json!({"undo_plan_edit": {"id": plan}}), "ridden").await;
    assert_eq!((stored(&bench, plan), entries(&bench)), before);
}

/// A session dragged in the plan's week view; gives what takes it back.
async fn drag(bench: &Bench, session: &Value, week: u16, weekday: &str) -> Value {
    let command = json!({"move_plan_session": {"id": session, "week": week, "weekday": weekday}});
    let Ok(Answer::Moved(moved)) = send(bench, &command).await else {
        panic!("no answer of the move");
    };
    serde_json::to_value(&moved.undo).unwrap()["command"].clone()
}

/// An undo of the grid and one of a drag each take back the change they name, in either
/// order, and leave the other's.
#[tokio::test(start_paused = true)]
async fn the_grid_s_undo_and_a_drag_s_do_not_take_each_other_s_change() {
    let bench = Bench::new();
    let easy = workout(&bench, "Easy");
    let other = workout(&bench, "Other");
    let plan = made(&bench, 2).await;
    follow(&bench, plan).await;
    edit(&bench, plan, add(1, "friday", json!({"workout": easy}))).await;
    let id = session(&bench, 1, 4)["id"].clone();
    let added = (stored(&bench, plan), days(&bench));

    // Another session: each undo leaves the other change where it is.
    let drag_undo = drag(&bench, &id, 1, "saturday").await;
    edit(&bench, plan, add(2, "monday", json!({"workout": other}))).await;
    undo(&bench, plan).await;
    assert_eq!(titles(&bench, 1, 5), ["Easy"]);
    assert!(titles(&bench, 2, 0).is_empty());
    edit(&bench, plan, add(2, "monday", json!({"workout": other}))).await;
    done(&bench, drag_undo).await;
    assert_eq!(titles(&bench, 1, 4), ["Easy"]);
    assert_eq!(titles(&bench, 2, 0), ["Other"]);
    undo(&bench, plan).await;
    assert_eq!((stored(&bench, plan), days(&bench)), added);

    // The same session: once the drag is taken back, so can the hand's adding be.
    let drag_undo = drag(&bench, &id, 1, "saturday").await;
    done(&bench, drag_undo).await;
    assert_eq!(
        (stored(&bench, plan).1.len(), days(&bench)),
        (1, added.1.clone())
    );

    // Changed by hand after the drag, and that taken back: the drag still can be.
    let drag_undo = drag(&bench, &id, 1, "saturday").await;
    edit(
        &bench,
        plan,
        json!({"set_workout": {"session": id, "workout": other}}),
    )
    .await;
    let command = drag_undo.clone();
    refused(&bench, command, "since").await;
    undo(&bench, plan).await;
    done(&bench, drag_undo).await;
    assert_eq!(days(&bench), added.1);
    undo(&bench, plan).await;
    assert!(days(&bench).is_empty());
    assert!(stored(&bench, plan).1.is_empty());

    // With the drag not taken back, the hand's adding is refused and nothing changes.
    edit(&bench, plan, add(1, "friday", json!({"workout": easy}))).await;
    let id = session(&bench, 1, 4)["id"].clone();
    drag(&bench, &id, 2, "tuesday").await;
    let before = (stored(&bench, plan), days(&bench));
    refused(&bench, json!({"undo_plan_edit": {"id": plan}}), "since").await;
    assert_eq!((stored(&bench, plan), days(&bench)), before);
}

#[tokio::test(start_paused = true)]
async fn a_move_in_the_grid_and_one_by_drag_are_stored_alike() {
    for followed in [false, true] {
        let bench = Bench::new();
        let easy = workout(&bench, "Easy");
        let plan = made(&bench, 2).await;
        if followed {
            follow(&bench, plan).await;
        }
        edit(&bench, plan, add(1, "friday", json!({"workout": easy}))).await;
        let id = session(&bench, 1, 4)["id"].clone();
        let what = |bench: &Bench| {
            let rows = entries(bench).into_iter();
            (
                stored(bench, plan),
                rows.map(|e| (e.id, e.data)).collect::<Vec<_>>(),
            )
        };

        let change = json!({"move": {"session": id, "week": 2, "weekday": "monday"}});
        edit(&bench, plan, change).await;
        let by_hand = what(&bench);
        undo(&bench, plan).await;
        drag(&bench, &id, 2, "monday").await;
        assert_eq!(what(&bench), by_hand, "followed: {followed}");
    }
}
