//! What a rider meets who starts with nothing set: no figure of his, no plan, no ride,
//! no Claude.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::time::Duration;

use coach_app_core::Options;
use coach_app_core::command::Command;
use coach_app_core::home::{HomeState, StepKind};
use coach_app_core::ride::RideAction;
use coach_app_core::system::CoachConnection;
use common::{Bench, TODAY, clock, home, make_worlds};
use serde_json::{Value, json};

/// An app that starts for the first time, with two worlds.
fn first() -> Bench {
    Bench::with(|root, options: &mut Options| {
        let worlds = root.path().join("worlds");
        make_worlds(&worlds);
        options.worlds = Some(worlds);
        options.clock = clock(TODAY);
    })
}

async fn send(bench: &Bench, command: Value) {
    let command: Command = serde_json::from_value(command).unwrap();
    bench.app.dispatch(command).await.map(|_| ()).unwrap();
}

fn area(bench: &Bench, name: &str) -> Value {
    let area = serde_json::from_value(json!(name)).unwrap();
    let snapshot = serde_json::to_value(bench.app.snapshot(area)).unwrap();
    snapshot["state"][name].clone()
}

async fn choose_ramp(bench: &Bench) {
    send(bench, json!({"choose": {"ride": {"ftp_test": "ramp"}}})).await;
}

/// The page before the ramp says which power it starts from. With no FTP the warm-up is
/// 92 W and the first step 104 W; "200 W" is the figure the percentages are taken of.
#[tokio::test(start_paused = true)]
async fn first_start_the_ramp_does_not_say_that_it_starts_from_200_watts() {
    let bench = first();
    bench.connect().await;
    choose_ramp(&bench).await;
    let preparation = area(&bench, "preparation");
    let remarks = preparation["remarks"].to_string();
    assert!(!remarks.contains("200"), "{remarks}");
    for told in ["92 W to warm up", "then 104 W", "12 W more each minute"] {
        assert!(remarks.contains(told), "{remarks}");
    }
    // Its steps are in the watts that the trainer will be told, with no load of an invented
    // rider.
    let workout = &preparation["ride"]["workout"];
    assert_eq!(workout["steps"][0]["target_text"], "92 W", "{workout}");
    assert_eq!(workout["load"], Value::Null, "{workout}");
    assert_eq!(workout["power_zones"], json!([]));
    assert!(!workout["facts_text"].to_string().contains("load"));
    for test in preparation["test_page"]["tests"].as_array().unwrap() {
        if test["protocol"] == "ramp" {
            assert_eq!(test["workout"]["load"], Value::Null);
        }
    }
}

/// The page says that there are no zones or load: they are not to be kept as if they were
/// his, on the screen, in the journal or in the file of the ride.
#[tokio::test(start_paused = true)]
async fn first_start_a_ramp_without_an_ftp_is_not_judged_by_one() {
    let bench = first();
    bench.connect().await;
    choose_ramp(&bench).await;
    send(&bench, json!({"start_ride": null})).await;
    bench.ride_for(Duration::from_secs(420)).await;

    // While it is ridden: its shape, and nothing that judges.
    let setup = bench.app.ride_setup().latest().ride.clone().unwrap();
    assert_eq!(setup.ftp_w, None);
    assert!(setup.zone_bar.is_empty());
    assert!(!setup.strip.is_empty());
    assert!(setup.strip.iter().all(|block| block.zone.is_none()));
    let workout = setup.workout.unwrap();
    assert!(workout.steps.iter().all(|step| step.zone.is_none()));
    assert!(workout.steps.iter().all(|step| step.share_text.is_none()));

    bench.app.act(RideAction::Save);
    let id = bench.end().await.ride.unwrap();
    let review = area(&bench, "ride_review")["ride"].clone();
    let figures = &review["figures"];
    let judged = (
        &figures["ftp_w"],
        &figures["intensity_text"],
        &figures["load"],
    );
    assert_eq!(judged, (&Value::Null, &Value::Null, &Value::Null));
    assert_eq!(review["power_zones"], json!([]), "{review}");
    assert_eq!(review["efforts"], json!([]), "{review}");

    let record: coach_core::model::Ride = {
        let found = bench.app.store().read(|reader| reader.find(id));
        found.unwrap().unwrap().data
    };
    let dir = bench.app.store().ride_dir(&record);
    let mut journal = dir.read_journal().unwrap();
    assert_eq!(journal.header().athlete.ftp_w, 0);
    assert_eq!(journal.header().workout.as_ref().unwrap().ftp_w, 0);
    let ride = coach_record::Ride::read(&mut journal).unwrap();
    assert_eq!(ride.ftp(), None);
    assert_eq!(ride.summary().totals.load, None);
}

fn coach_words(state: &HomeState) -> (Option<&str>, Option<&str>) {
    let line = state.coach.line.as_ref().map(|line| line.text.as_str());
    (line, state.coach.about_text.as_deref())
}

/// The coach's row is always drawn: after the first ride it must not be an empty box.
#[tokio::test(start_paused = true)]
async fn first_start_the_coach_row_is_not_empty_after_the_first_ride() {
    let bench = first();
    bench.connect().await;
    send(&bench, json!({"choose": {"ride": "free"}})).await;
    send(&bench, json!({"start_ride": null})).await;
    bench.ride_for(Duration::from_secs(90)).await;
    bench.app.act(RideAction::Save);
    bench.end().await.ride.unwrap();
    let state = home(&bench.app).await;
    let words = coach_words(&state);
    assert!(words.0.is_some() || words.1.is_some(), "{words:?}");
}

/// With no Claude on the computer the home page does not promise a plan from it.
#[tokio::test(start_paused = true)]
async fn first_start_the_coach_promises_nothing_without_claude() {
    let bench = first();
    bench
        .app
        .set_coach_connection(CoachConnection::NotInstalled);
    let state = home(&bench.app).await;
    let words = coach_words(&state);
    assert!(
        !words.1.unwrap_or_default().contains("I'll plan it"),
        "{words:?}"
    );
}

/// The step that is done does not go on telling how to do it.
#[tokio::test(start_paused = true)]
async fn first_start_a_connected_trainer_is_not_told_to_be_turned_on() {
    let bench = first();
    bench.connect().await;
    let state = home(&bench.app).await;
    let step = state
        .steps
        .iter()
        .find(|step| step.kind == StepKind::Trainer)
        .unwrap();
    assert!(step.is_done);
    assert_ne!(step.about_text, "Turn it on and pedal a little.");
}

/// A figure that is refused is named, as the weight and the FTP are.
#[tokio::test(start_paused = true)]
async fn first_start_a_refused_heart_rate_is_named() {
    let bench = first();
    let command: Command = serde_json::from_value(json!({"set_figure": {
        "value": {"max_heart_rate": 0}}}))
    .unwrap();
    let refused = bench.app.dispatch(command).await.map(|_| ()).unwrap_err();
    assert!(!refused.to_string().contains("That figure"), "{refused}");
}

/// The picker of worlds says a line under each name: not the name again.
#[test]
fn first_start_every_world_says_what_it_is() {
    let worlds = concat!(env!("CARGO_MANIFEST_DIR"), "/../../godot/world/worlds");
    let mut same = Vec::new();
    for world in std::fs::read_dir(worlds).unwrap() {
        let file = world.unwrap().path().join("world.json");
        let Ok(text) = std::fs::read_to_string(file) else {
            continue;
        };
        let said: Value = serde_json::from_str(&text).unwrap();
        if said["description"] == said["name"] {
            same.push(said["name"].clone());
        }
    }
    assert!(same.is_empty(), "{same:?}");
}
