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
    let page = preparation(bench)["test_page"].clone();
    let tests = page["tests"].as_array().into_iter().flatten();
    tests
        .map(|one| &one["offer"])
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
    let found = format!("Your best 20 minutes: {best:.0} W, from 41:00");
    assert_eq!(review["test_text"], found);
    assert_eq!(review["page"], "ftp_test");
    assert_eq!(area(&bench, "ride")["over"]["title"], "Test saved");
    // Where they are on the chart.
    let stretch = &review["test_stretch"];
    assert_eq!(
        (&stretch["start_s"], &stretch["length_s"]),
        (&json!(2460.0), &json!(1200.0))
    );
    assert_eq!(stretch["text"], format!("Best 20 minutes · {best:.0} W"));
    let whole = review["figures"]["duration"]["s"].as_f64().unwrap();
    for (end, at) in [("from", 2460.0), ("to", 3660.0)] {
        let share = stretch[end].as_f64().unwrap();
        assert!(
            (share * whole - at).abs() < 3.0,
            "{end}: {share} of {whole}"
        );
    }
    // Its strip, for the page that says it is saved.
    let blocks = review["blocks"].as_array().unwrap();
    assert!(blocks.len() > 5, "{blocks:?}");

    // What it found is proposed, and nothing has changed.
    let proposals = area(&bench, "proposals");
    let pending = proposals["pending"].as_array().unwrap();
    let change = format!("FTP 190 → {ftp} W");
    let proposed = pending
        .iter()
        .find(|one| one["changes"][0] == change.as_str());
    // With the zones that would follow, as the rider's are given: those of now stay.
    let after = proposed.unwrap()["power_zones_after"].clone();
    let now = area(&bench, "rider")["power_zones"].clone();
    assert_eq!(after.as_array().unwrap().len(), 7);
    assert_eq!(
        (&after[0]["name"], &now[0]["high"]),
        (&now[0]["name"], &json!(105))
    );
    // Its title is the change: it is not said once more under it.
    assert_eq!(proposed.unwrap()["lines"][0]["text"], change);
    assert_eq!(proposed.unwrap()["lines"][0]["fields"], json!([]));
    // And the test says what its figure is, which is not yet his FTP.
    let row = |bench: &Bench| {
        let page = preparation(bench)["test_page"].clone();
        page["past_tests"][0]["ftp_text"].clone()
    };
    assert_eq!(row(&bench), format!("{change} proposed"));
    let heading = |list: &str| area(&bench, "proposals")[list][0]["power_zones_after_text"].clone();
    assert_eq!(
        proposed.unwrap()["power_zones_after_text"],
        "Zones if you accept"
    );
    let id = proposed.unwrap()["id"].clone();
    send(&bench, &json!({"accept": {"id": id}})).await.unwrap();
    assert_eq!(heading("recent"), "Zones with the new FTP");
    assert_eq!(area(&bench, "rider")["power_zones"], after);
    // The page before a test is whole: it has those that were ridden, and is not older than
    // the last of them.
    let page = &preparation(&bench)["test_page"];
    let past = page["past_tests"].clone();
    assert_eq!(past.as_array().unwrap().len(), 1);
    assert_eq!(past[0]["ftp_text"], change);
    // What it changed then, and not what it would change now. The change was of the same day
    // as the figure before it, which it has replaced.
    let text = format!("20-minute test · {change} · Applied.");
    assert_eq!(
        (&past[0]["proposed"], &past[0]["text"]),
        (&json!(change), &json!(text))
    );
    assert_eq!(area(&bench, "proposals")["recent"][0]["changes"][0], change);
    send(&bench, &json!({"undo": {"id": id}})).await.unwrap();
    assert_eq!(row(&bench), format!("{change}, undone"));
    let later = json!({"set_figure": {"value": {"ftp_w": 240}, "from": null}});
    send(&bench, &later).await.unwrap();
    assert_eq!(row(&bench), format!("{change}, undone"));
    assert_eq!(
        past[0]["offers"][0]["command"],
        json!({"open_ride": {"id": ride}})
    );
    let taken_away = json!({"delete_ride": {"id": ride}});
    send(&bench, &taken_away).await.unwrap();
    assert_eq!(preparation(&bench)["test_page"]["past_tests"], json!([]));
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
    let page = &preparation(&bench)["test_page"];
    let offers = [0, 1].map(|at| &page["tests"][at]["offer"]);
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
    let page = preparation(&bench)["test_page"].clone();
    let head = page["head_text"].as_str().unwrap();
    assert!(head.contains("FTP 190 W, set on Tue 22 Dec 2026"), "{head}");
    // Each with its workout, as it would be ridden.
    for (test, name, long) in [(0, "Ramp test", "35 min"), (1, "20-minute test", "1 h 11")] {
        let test = &page["tests"][test];
        assert_eq!(
            (&test["name"], &test["duration_text"]),
            (&json!(name), &json!(long))
        );
        assert_eq!(test["workout"]["duration"]["text"], long);
        assert!(!test["workout"]["lines"].as_array().unwrap().is_empty());
    }
    let is_free = |test: usize| {
        let blocks = page["tests"][test]["workout"]["blocks"].as_array().unwrap();
        blocks
            .iter()
            .filter(|block| block["is_free"] == true)
            .count()
    };
    assert_eq!([is_free(0), is_free(1)], [0, 1]);
    // Its twenty minutes stand as high as they are meant to be ridden: 95 % of them is the
    // FTP. The hardest step around them, at 110 %, reaches the top.
    let blocks = page["tests"][1]["workout"]["blocks"].clone();
    let mut blocks = blocks.as_array().unwrap().iter();
    let free = blocks.find(|block| block["is_free"] == true).unwrap();
    assert_eq!(
        (&free["has_height"], &free["zone"]),
        (&json!(true), &Value::Null)
    );
    let height = free["left_height"].as_f64().unwrap();
    assert!((height - 1.0 / 0.95 / 1.10).abs() < 1e-3, "{height}");
    let lines = page["tests"][1]["workout"]["lines"].clone();
    let mut lines = lines.as_array().unwrap().iter();
    let line = lines.find(|line| line["length"] == "20 min").unwrap();
    assert_eq!(line["target"], "your choice");
    let ridden = &preparation(&bench)["ride"]["workout"]["blocks"];
    assert_eq!(&page["tests"][0]["workout"]["blocks"], ridden);
    let long = page["tests"][1]["offer"].clone();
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
    // The rider's page has the same way.
    assert_eq!(area(&bench, "rider")["test_offer"], way);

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
    let ramp = preparation(&bench)["test_page"]["tests"][0]["offer"]["command"].clone();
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
