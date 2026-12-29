//! Every tool of the coach that reads, not only those about rides, with a ride on Strava,
//! one that was refused, and a link that has gone bad; and what he may do about Strava.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;
#[path = "../../coach-sync/tests/strava_stand_in/mod.rs"]
mod strava_stand_in;

use std::collections::BTreeSet;
use std::time::Duration;

use coach_app_core::command::Command;
use coach_app_core::prepare::RideChoice;
use coach_app_core::ride::{RideAction, RideStage};
use coach_app_core::{App, DataDir, DeviceSource, Options};
use coach_core::model::{Id, Ride};
use coach_mcp::ServeOptions;
use common::{TODAY, call, client};
use serde_json::{Value, json};
use strava_stand_in::{ACCESS, CLIENT_ID, CLIENT_SECRET, CODE, REFRESH, Stand, agree};

async fn until(what: &str, holds: impl Fn() -> bool) {
    for _ in 0..20_000 {
        if holds() {
            return;
        }
        // The stand-in answers in real time.
        std::thread::sleep(Duration::from_millis(1));
        tokio::time::advance(Duration::from_millis(100)).await;
    }
    panic!("never: {what}");
}

fn area(app: &App, name: &str) -> Value {
    let area = serde_json::from_value(json!(name)).unwrap();
    let snapshot = serde_json::to_value(app.snapshot(area)).unwrap();
    snapshot["state"][name].clone()
}

async fn send(app: &App, command: Value) {
    let command: Command = serde_json::from_value(command).unwrap();
    app.dispatch(command).await.unwrap();
}

async fn ride(app: &App) -> Id<Ride> {
    app.choose(RideChoice::Slope(1.0)).await.unwrap();
    let mut preparation = app.preparation();
    preparation.until(|state| state.can_start).await.unwrap();
    app.start_ride().await.unwrap();
    let mut live = app.live_ride();
    let long = Duration::from_secs(60);
    live.until(|state| {
        let ride = state.ride.as_ref();
        ride.is_some_and(|ride| ride.elapsed.time() >= long)
    })
    .await
    .unwrap();
    app.act(RideAction::Save);
    let mut stage = app.ride();
    let over = stage
        .until(|stage| matches!(stage, RideStage::Over(_)))
        .await;
    let RideStage::Over(end) = &*over.unwrap() else {
        panic!("the ride is over");
    };
    let id = end.ride.unwrap();
    app.close_ride().await.unwrap();
    id
}

async fn shows(app: &App, id: Id<Ride>, state: &str) {
    send(app, json!({"open_ride": {"id": id}})).await;
    until(state, || {
        area(app, "review")["open"]["publication_state"] == state
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn no_tool_that_reads_tells_anything_of_strava_and_none_sends_there() {
    let stand = Stand::new();
    let root = tempfile::tempdir().unwrap();
    let zone = jiff::tz::TimeZone::fixed(jiff::tz::offset(1));
    let start = TODAY.at(17, 30, 0, 0).to_zoned(zone).unwrap();
    let origin = tokio::time::Instant::now();
    let mut options = Options::new(
        DataDir::at(root.path().join("data")),
        DeviceSource::Simulated { seed: 3 },
    );
    options.clock = std::sync::Arc::new(move || {
        let passed = tokio::time::Instant::now().saturating_duration_since(origin);
        start.checked_add(passed).unwrap()
    });
    options.strava = stand.setup();
    let app = App::attach(options).unwrap();
    app.fill_with_demo().await.unwrap();
    let codes = json!({"client_id": CLIENT_ID, "client_secret": CLIENT_SECRET});
    send(&app, json!({"link_strava": codes})).await;
    let url = area(&app, "strava")["sign_in_url"]
        .as_str()
        .unwrap()
        .to_owned();
    tokio::task::spawn_blocking(move || agree(&url))
        .await
        .unwrap();
    until("linked", || area(&app, "strava")["link"] == "linked").await;
    let sent = ride(&app).await;
    send(&app, json!({"send_to_strava": {"ride_id": sent}})).await;
    shows(&app, sent, "published").await;
    stand.rejects("PLANTEDreason of the file");
    let refused = ride(&app).await;
    send(&app, json!({"send_to_strava": {"ride_id": refused}})).await;
    shows(&app, refused, "refused").await;
    stand.voids_all();
    let waits = ride(&app).await;
    send(&app, json!({"send_to_strava": {"ride_id": waits}})).await;
    until("refused", || area(&app, "strava")["link"] == "refused").await;
    let uploads = stand.asked("POST /api/v3/uploads").len();

    let coach = client(
        &app,
        ServeOptions {
            answer_wait: Some(Duration::from_secs(5)),
        },
    )
    .await;
    let first = |answer: Value, list: &str| answer[list][0]["id"].clone();
    let plans = call(&coach, "list_plans", json!({})).await.json();
    let workouts = call(&coach, "list_workouts", json!({})).await.json();
    let calls = [
        ("get_rider", json!({})),
        ("get_calendar", json!({})),
        ("list_rides", json!({})),
        ("get_ride", json!({"id": sent})),
        ("get_ride", json!({"id": refused})),
        ("get_ride", json!({"id": waits})),
        ("get_fitness", json!({})),
        ("get_power_curve", json!({})),
        ("list_plans", json!({})),
        ("get_plan", json!({"id": first(plans, "plans")})),
        ("list_workouts", json!({})),
        ("get_workout", json!({"id": first(workouts, "workouts")})),
        ("get_format", json!({"format": "workout"})),
        ("check_workout", json!({"workout": {}})),
        ("list_proposals", json!({})),
        ("get_coach_log", json!({})),
        ("get_live_ride", json!({})),
    ];
    let writes = ["propose", "propose_plan", "add_log_entry"];
    let named: BTreeSet<&str> = calls.iter().map(|(name, _)| *name).chain(writes).collect();
    let tools = coach.list_all_tools().await.unwrap();
    let tools: BTreeSet<&str> = tools.iter().map(|tool| &*tool.name).collect();
    assert_eq!(named, tools, "a tool that this test does not know");
    let mut told = String::new();
    for (tool, arguments) in calls {
        told.push_str(&call(&coach, tool, arguments).await.text);
    }
    assert!(told.contains(&sent.to_string()));
    for word in [
        "990000007001",
        "PLANTED",
        "strava",
        "Strava",
        "publication",
        "Sent",
        CLIENT_SECRET,
        ACCESS,
        REFRESH,
        CODE,
        CLIENT_ID,
    ] {
        let at = told.find(word);
        assert!(at.is_none(), "{word}: {}", &told[at.unwrap_or(0)..]);
    }

    // He may ask for "always", and nothing is changed before the rider says so.
    for freedom in ["nothing", "plan"] {
        let set = json!({"set_setting": {"key": "coach.freedom", "value": freedom}});
        send(&app, set).await;
        let change = json!({"set_setting": {"key": "strava.publish", "value": "always"}});
        let proposal = json!({"reason": format!("r {freedom}"), "changes": [change]});
        let answer = call(&coach, "propose", proposal).await;
        assert!(!answer.text.contains("applied"), "{}", answer.text);
        let items = area(&app, "settings")["items"].clone();
        let mut items = items.as_array().unwrap().iter();
        let rule = items.find(|item| item["key"] == "strava.publish").unwrap();
        assert_eq!(rule["value"], "ask");
    }
    assert_eq!(stand.asked("POST /api/v3/uploads").len(), uploads);
    app.close().await;
}
