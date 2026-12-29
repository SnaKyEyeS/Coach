//! Nothing Strava answers reaches the coach: not an activity's number or address, not what
//! it says of an upload. A ride that was sent and one that was refused are read with every
//! tool that reads.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;
#[path = "../../coach-sync/tests/strava_stand_in/mod.rs"]
mod strava_stand_in;

use std::time::Duration;

use coach_app_core::command::Command;
use coach_app_core::prepare::RideChoice;
use coach_app_core::ride::{RideAction, RideStage};
use coach_app_core::{App, DataDir, DeviceSource, Options};
use coach_core::model::{Id, Ride};
use coach_mcp::ServeOptions;
use common::{TODAY, call, client};
use serde_json::{Value, json};
use strava_stand_in::{CLIENT_ID, CLIENT_SECRET, Stand, agree};

async fn until(what: &str, holds: impl Fn() -> bool) {
    for _ in 0..20_000 {
        if holds() {
            return;
        }
        // The stand-in answers in real time, which the clock of a test does not wait for.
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
    let long = Duration::from_secs(6 * 60);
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

async fn state_of(app: &App, id: Id<Ride>) -> Value {
    send(app, json!({"open_ride": {"id": id}})).await;
    area(app, "review")["open"].clone()
}

#[tokio::test(start_paused = true)]
async fn what_strava_answers_never_reaches_the_coach() {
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

    send(
        &app,
        json!({"link_strava": {"client_id": CLIENT_ID, "client_secret": CLIENT_SECRET}}),
    )
    .await;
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
    let shows = async |id: Id<Ride>, state: &str| {
        send(&app, json!({"open_ride": {"id": id}})).await;
        until(state, || {
            area(&app, "review")["open"]["publication_state"] == state
        })
        .await;
    };
    shows(sent, "published").await;
    stand.rejects("PLANTEDreason of the file");
    let refused = ride(&app).await;
    send(&app, json!({"send_to_strava": {"ride_id": refused}})).await;
    shows(refused, "refused").await;
    // The app shows both; that is what must not go further.
    let shown = state_of(&app, sent).await.to_string();
    assert!(
        shown.contains("strava.com/activities/990000007001"),
        "{shown}"
    );
    let shown = state_of(&app, refused).await.to_string();
    assert!(shown.contains("PLANTEDreason"), "{shown}");

    let options = ServeOptions {
        answer_wait: Some(Duration::from_secs(60)),
    };
    let coach = client(&app, options).await;
    let mut told = String::new();
    for (tool, arguments) in [
        ("get_rider", json!({})),
        ("get_calendar", json!({})),
        ("list_rides", json!({})),
        ("get_ride", json!({"id": sent})),
        ("get_ride", json!({"id": refused})),
        ("get_fitness", json!({})),
        ("get_coach_log", json!({})),
        ("list_proposals", json!({})),
    ] {
        let answer = call(&coach, tool, arguments).await;
        assert!(!answer.is_error, "{tool}: {}", answer.text);
        told.push_str(&answer.text);
    }
    assert!(
        told.contains(&sent.to_string()),
        "the ride is among what is told"
    );
    for word in [
        "990000007001",
        "PLANTEDreason",
        "strava",
        "Strava",
        "publication",
    ] {
        let at = told.find(word);
        assert!(at.is_none(), "{word}: {}", &told[at.unwrap_or(0)..]);
    }
    app.close().await;
}
