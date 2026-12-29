//! Nothing Strava answers reaches the coach by way of the chat: not in the look at a ride,
//! and not with a message sent while that ride is on the screen.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;
#[path = "../../coach-sync/tests/strava_stand_in/mod.rs"]
mod strava_stand_in;

use std::time::Duration;

use coach_app_core::command::Command;
use coach_app_core::open_page::OpenPage;
use coach_chat::{ChatCommand, ScriptedBackend, Sent};
use common::{Bench, answered};
use serde_json::{Value, json};
use strava_stand_in::{CLIENT_ID, CLIENT_SECRET, Stand, agree};

fn area(bench: &Bench, name: &str) -> Value {
    let area = serde_json::from_value(json!(name)).unwrap();
    let snapshot = serde_json::to_value(bench.app.snapshot(area)).unwrap();
    snapshot["state"][name].clone()
}

async fn send(bench: &Bench, command: Value) {
    let command: Command = serde_json::from_value(command).unwrap();
    bench.app.dispatch(command).await.unwrap();
}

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

#[tokio::test(start_paused = true)]
async fn what_strava_answers_is_in_nothing_the_chat_sends() {
    let stand = Stand::new();
    let backend = ScriptedBackend::new()
        .events(Duration::from_millis(5), answered("A good ride."))
        .events(Duration::from_millis(5), answered("Yes."));
    let mut bench = Bench::with_strava(backend, Some(stand.setup())).await;
    let link = json!({"link_strava": {"client_id": CLIENT_ID, "client_secret": CLIENT_SECRET}});
    send(&bench, link).await;
    let url = area(&bench, "strava")["sign_in_url"]
        .as_str()
        .unwrap()
        .to_owned();
    tokio::task::spawn_blocking(move || agree(&url))
        .await
        .unwrap();
    until("linked", || area(&bench, "strava")["link"] == "linked").await;
    let always = json!({"set_setting": {"key": "strava.publish", "value": "always"}});
    send(&bench, always).await;

    let ride = bench.ride_and_save().await;
    // The look at it.
    bench.turn().await;
    send(&bench, json!({"open_ride": {"id": ride}})).await;
    until("sent", || {
        area(&bench, "review")["open"]["publication_state"] == "published"
    })
    .await;
    bench.command(ChatCommand::Send {
        text: "How was it?".to_owned(),
        at: Some(OpenPage {
            page: "calendar".to_owned(),
            id: Some(ride.to_string()),
        }),
    });
    bench.turn().await;

    let sent: Vec<Sent> = bench.sent.lock().unwrap().clone();
    let sent = format!("{sent:?}");
    assert!(sent.contains(&ride.to_string()), "{sent}");
    for word in ["990000007001", "strava", "Strava", "Published"] {
        assert!(!sent.contains(word), "{word}: {sent}");
    }
    bench.shutdown().await;
}
