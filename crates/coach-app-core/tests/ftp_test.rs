//! The FTP tests: the way to them, and the long one ridden from its start to its proposal.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::sync::Arc;
use std::time::Duration;

use coach_app_core::command::Command;
use coach_app_core::ride::RideAction;
use coach_app_core::{DeviceSource, Options};
use coach_core::model::settings::{FTP_TEST, SettingValue, VIRTUAL_GEARS};
use coach_core::model::{PlannedSession, PlannedTest, Source};
use coach_devices::control::Load;
use coach_devices::transport::sim::SimTransport;
use common::{Bench, TODAY, make_worlds};
use serde_json::{Value, json};

/// A rider on a trainer with a single sprocket, as the owner's.
async fn ready() -> Bench {
    let sim = SimTransport::new(3).with_one_gear();
    let mut bench = Bench::with(|root, options: &mut Options| {
        options.devices = DeviceSource::Other(Arc::new(sim.clone()));
        let worlds = root.path().join("worlds");
        make_worlds(&worlds);
        options.worlds = Some(worlds);
    });
    bench.sim = sim;
    bench.set_rider(190).await;
    bench.connect().await;
    bench
}

async fn send(bench: &Bench, command: &Value) -> Result<(), String> {
    let command: Command = serde_json::from_value(command.clone()).unwrap();
    let done = bench.app.dispatch(command).await;
    done.map(|_| ()).map_err(|error| error.to_string())
}

fn area(bench: &Bench, name: &str) -> Value {
    let area = serde_json::from_value(json!(name)).unwrap();
    let snapshot = serde_json::to_value(bench.app.snapshot(area)).unwrap();
    snapshot["state"][name].clone()
}

fn preparation(bench: &Bench) -> Value {
    area(bench, "preparation")
}

/// The tests as they are offered on their page: each label, and whether it is chosen.
fn switch(bench: &Bench) -> Vec<(String, bool)> {
    let offers = preparation(bench)["test_offers"].clone();
    let offers = offers.as_array().unwrap().iter();
    offers
        .map(|one| {
            (
                one["label"].as_str().unwrap().to_owned(),
                one["is_chosen"] == true,
            )
        })
        .collect()
}

fn are(ramp: bool) -> Vec<(String, bool)> {
    vec![
        ("Ramp test · 35 min".to_owned(), ramp),
        ("20-minute test · 1 h 11".to_owned(), !ramp),
    ]
}

async fn set(bench: &Bench, key: &str, value: SettingValue) {
    bench.app.set_setting(key, value).await.unwrap();
}

fn seconds(seconds: u64) -> Duration {
    Duration::from_secs(seconds)
}

#[tokio::test(start_paused = true)]
async fn the_long_test_is_ridden_from_its_start_to_its_proposal() {
    let bench = ready().await;
    let app = &bench.app;
    send(
        &bench,
        &json!({"choose": {"ride": {"ftp_test": "twenty_minutes"}}}),
    )
    .await
    .unwrap();
    assert_eq!(
        preparation(&bench)["start_offer"]["refused_text"],
        Value::Null
    );
    // The stretch that is his is told apart from a rest.
    let blocks = preparation(&bench)["ride"]["workout"]["blocks"].clone();
    let free: Vec<_> = blocks
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["is_free"] == true)
        .collect();
    assert_eq!(free.iter().filter(|is_free| **is_free).count(), 1);
    assert!(free[10], "{free:?}");

    send(&bench, &json!({"start_ride": null})).await.unwrap();
    // Up to there the trainer holds the targets.
    bench.ride_for(seconds(2400)).await;
    assert_eq!(bench.live().target_w, Some(105));
    assert!(
        matches!(bench.sim.load(), Some(Load::Power(_))),
        "{:?}",
        bench.sim.load()
    );
    assert!(bench.live().gears.is_none());

    // The twenty minutes: no target, a road, and gears to choose the power with.
    bench.ride_for(seconds(2520)).await;
    assert_eq!(bench.live().target_w, None);
    let shift = json!({"act": {"action": {"shift": {"by": 3}}}});
    let gears = |bench: &Bench| bench.live().gears.unwrap().text;
    // The simulated rider keeps his power: a harder gear slows his legs.
    let (easy, quick) = (gears(&bench), bench.live().cadence_rpm.unwrap());
    send(&bench, &shift).await.unwrap();
    bench.ride_for(seconds(2640)).await;
    assert!(
        matches!(bench.sim.load(), Some(Load::Road(_))),
        "{:?}",
        bench.sim.load()
    );
    assert_ne!(gears(&bench), easy);
    let slow = bench.live().cadence_rpm.unwrap();
    assert!(slow < quick * 0.85, "{quick} {slow}");
    let held = f64::from(bench.live().power_w.unwrap());

    // Then the cool-down, held again, and the end by itself.
    bench.ride_for(seconds(3720)).await;
    assert!(bench.live().target_w.is_some() && bench.live().gears.is_none());
    let ride = bench.end().await.ride.unwrap();
    let review = area(&bench, "ride_review")["ride"].clone();
    assert_eq!(review["id"], json!(ride));
    let test = &review["test"];
    assert_eq!(test["protocol"], "twenty_minutes");
    let (best, ftp) = (
        test["best_w"].as_f64().unwrap(),
        test["ftp_w"].as_i64().unwrap(),
    );
    assert_eq!(ftp, (best * 0.95).round() as i64);
    // Those twenty minutes and no others: they begin after 41.
    assert_eq!(test["at"]["s"], 2460.0);
    assert!((best - held).abs() < 10.0, "{best} {held}");

    // What it found is proposed, and nothing has changed.
    let proposals = area(&bench, "proposals");
    let pending = proposals["pending"].as_array().unwrap();
    let change = format!("FTP 190 → {ftp} W");
    let proposed = pending
        .iter()
        .find(|one| one["changes"][0] == change.as_str());
    assert!(proposed.is_some(), "{change}: {pending:?}");
    assert_eq!(app.rider().latest().past_tests.len(), 1);
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn on_a_hill_the_twenty_minutes_are_hilly() {
    let bench = ready().await;
    let place = json!({"choose_place": {"place": {"world": "round_hill"}}});
    send(&bench, &place).await.unwrap();
    let long = json!({"choose": {"ride": {"ftp_test": "twenty_minutes"}}});
    send(&bench, &long).await.unwrap();
    send(&bench, &json!({"start_ride": null})).await.unwrap();
    let mut steepest: f32 = 0.0;
    for at in 0..20 {
        bench.ride_for(seconds(2470 + at * 10)).await;
        assert_eq!(bench.live().target_w, None);
        let Some(Load::Road(road)) = bench.sim.load() else {
            panic!("{:?}", bench.sim.load());
        };
        steepest = steepest.max(road.grade.0);
    }
    assert!(steepest > 2.0, "{steepest}");
    bench.app.act(RideAction::Discard);
    bench.end().await;
    bench.app.close().await;
}

#[tokio::test(start_paused = true)]
async fn without_virtual_gears_it_says_what_to_do() {
    let bench = ready().await;
    let long = json!({"choose": {"ride": {"ftp_test": "twenty_minutes"}}});
    send(&bench, &long).await.unwrap();
    let refused = |bench: &Bench| preparation(bench)["start_offer"]["refused_text"].clone();
    let of_rider = |bench: &Bench| area(bench, "rider")["tests"][1]["unavailable"].clone();
    assert_eq!(
        (refused(&bench), of_rider(&bench)),
        (Value::Null, Value::Null)
    );
    set(&bench, VIRTUAL_GEARS.spec.key, SettingValue::Bool(false)).await;
    let why = refused(&bench);
    assert!(
        why.as_str()
            .unwrap()
            .contains("Turn them on in the settings"),
        "{why}"
    );
    // Wherever it is offered.
    assert_eq!(of_rider(&bench), why);
    let offers = &preparation(&bench)["test_offers"];
    assert_eq!(
        (&offers[0]["refused_text"], &offers[1]["refused_text"]),
        (&Value::Null, &why)
    );
    assert!(send(&bench, &json!({"start_ride": null})).await.is_err());
    // The other one needs none.
    send(&bench, &offers[0]["command"]).await.unwrap();
    assert_eq!(refused(&bench), Value::Null);
    bench.app.close().await;
}

#[tokio::test(start_paused = true)]
async fn the_tests_have_a_way_and_a_page_of_their_own() {
    let bench = ready().await;
    let ways = preparation(&bench)["ride_offers"].clone();
    let ways = ways.as_array().unwrap();
    let way = ways.iter().find(|one| one["label"] == "FTP test").unwrap();
    // On no other page.
    assert_eq!(switch(&bench), []);
    send(&bench, &way["command"]).await.unwrap();
    assert_eq!(preparation(&bench)["ride"]["page"], "ftp_test");
    assert_eq!(switch(&bench), are(true));
    let long = preparation(&bench)["test_offers"][1].clone();
    assert!(
        long["about_text"]
            .as_str()
            .unwrap()
            .starts_with("One long even effort")
    );
    send(&bench, &long["command"]).await.unwrap();
    assert_eq!(switch(&bench), are(false));
    assert_eq!(preparation(&bench)["ride"]["protocol"], "twenty_minutes");
    // The way leads to the one he prefers.
    let prefers = SettingValue::Text("twenty_minutes".to_owned());
    set(&bench, FTP_TEST.spec.key, prefers).await;
    let ways = preparation(&bench)["ride_offers"].clone();
    let mut ways = ways.as_array().unwrap().iter();
    let way = ways.find(|one| one["label"] == "FTP test").unwrap().clone();
    assert_eq!(
        way["command"],
        json!({"choose": {"ride": {"ftp_test": "twenty_minutes"}}})
    );

    // One that is planned stays planned, whichever he takes.
    let session = PlannedSession {
        test: Some(PlannedTest::Ftp),
        ..PlannedSession::new(TODAY, "FTP test")
    };
    let session = bench
        .app
        .store()
        .write(|w| w.insert(Source::App, session))
        .unwrap()
        .id;
    send(&bench, &json!({"choose": {"ride": {"session": session}}}))
        .await
        .unwrap();
    assert_eq!(switch(&bench), are(false));
    let ramp = preparation(&bench)["test_offers"][0]["command"].clone();
    send(&bench, &ramp).await.unwrap();
    assert_eq!(switch(&bench), are(true));
    let ride = preparation(&bench)["ride"].clone();
    assert_eq!(
        (&ride["session"], &ride["protocol"]),
        (&json!(session), &json!("ramp"))
    );
    send(&bench, &json!({"choose": {"ride": "free"}}))
        .await
        .unwrap();
    assert_eq!(switch(&bench), []);
    bench.app.close().await;
}
