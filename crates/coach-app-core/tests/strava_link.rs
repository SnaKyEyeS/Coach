//! The link to Strava as the app has it, against a stand-in: linking, sending a ride, what
//! is shown of it, and that no secret gets anywhere but its file.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;
#[path = "../../coach-sync/tests/strava_stand_in/mod.rs"]
mod strava_stand_in;

use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use coach_app_core::App;
use coach_app_core::command::Command;
use coach_app_core::ride::RideAction;
use coach_app_core::wire::Revisions;
use coach_core::model::{Id, Ride};
use coach_sync::strava::Servers;
use common::{Bench, Door, TODAY, clock, make_worlds, options};
use serde_json::{Value, json};
use strava_stand_in::{
    ACCESS, CLIENT_ID, CLIENT_SECRET, CODE, Forced, REFRESH, Stand, agree, answer, inactive,
};

const SECRETS: [&str; 4] = [CLIENT_SECRET, ACCESS, REFRESH, CODE];

struct Linked {
    bench: Bench,
    stand: Stand,
    log: Arc<Mutex<Vec<String>>>,
}

/// An app with a rider, his devices and a world, not linked.
async fn ready() -> Linked {
    let stand = Stand::new();
    let setup = stand.setup();
    let log = Arc::new(Mutex::new(Vec::new()));
    let lines = Arc::clone(&log);
    let bench = Bench::with(|root, options| {
        let worlds = root.path().join("worlds");
        make_worlds(&worlds);
        options.worlds = Some(worlds);
        let downloads = root.path().join("Downloads");
        fs::create_dir_all(&downloads).unwrap();
        options.downloads = Some(downloads);
        options.strava = setup;
        options.log = Arc::new(move |line| lines.lock().unwrap().push(line.to_owned()));
    });
    bench.set_rider(200).await;
    bench.connect().await;
    send(&bench.app, &json!({"choose": {"ride": "free"}}))
        .await
        .unwrap();
    send(
        &bench.app,
        &json!({"choose_place": {"place": {"world": "round_hill"}}}),
    )
    .await
    .unwrap();
    Linked { bench, stand, log }
}

fn link_command() -> Value {
    json!({"link_strava": {"client_id": CLIENT_ID, "client_secret": CLIENT_SECRET}})
}

async fn linked() -> Linked {
    let linked = ready().await;
    link(&linked.bench.app).await;
    linked
}

async fn link(app: &App) {
    send(app, &link_command()).await.unwrap();
    let state = strava(app);
    assert_eq!(state["link"], "signing_in", "{state}");
    come_back(app).await;
}

/// The rider agrees in his browser, and the app takes the link.
async fn come_back(app: &App) {
    let url = strava(app)["sign_in_url"].as_str().unwrap().to_owned();
    tokio::task::spawn_blocking(move || agree(&url))
        .await
        .unwrap();
    until(app, "linked", || strava(app)["link"] != "signing_in").await;
}

/// Waits, for a while of the app's time, until something holds. The stand-in answers in real
/// time, and the clock of a test does not go on by itself while a thread of the app waits for
/// it: it is put forward here.
async fn until(app: &App, what: &str, holds: impl Fn() -> bool) {
    for _ in 0..20_000 {
        if holds() {
            // The areas are all refreshed by the time a later command is answered.
            app.close_plan().await.unwrap();
            return;
        }
        std::thread::sleep(Duration::from_millis(1));
        tokio::time::advance(Duration::from_millis(100)).await;
    }
    panic!("never: {what}");
}

async fn pass(time: Duration) {
    tokio::time::sleep(time).await;
}

async fn send(app: &App, command: &Value) -> Result<(), String> {
    let command: Command =
        serde_json::from_value(command.clone()).map_err(|error| error.to_string())?;
    let done = app.dispatch(command).await;
    done.map(|_| ()).map_err(|error| error.to_string())
}

fn area(app: &App, name: &str) -> Value {
    let area = serde_json::from_value(json!(name)).expect("there is no such area");
    let snapshot = serde_json::to_value(app.snapshot(area)).unwrap();
    snapshot["state"][name].clone()
}

fn strava(app: &App) -> Value {
    area(app, "strava")
}

fn review(app: &App) -> Value {
    area(app, "ride_review")["ride"].clone()
}

/// The row of a service of the ride that is looked at; null if it has none.
fn row(app: &App, service: &str) -> Value {
    let rows = review(app)["services"].clone();
    let mut rows = rows.as_array().unwrap().iter();
    let found = rows.find(|row| row["service"] == service);
    found.cloned().unwrap_or_default()
}

fn offer(offers: &Value, label: &str) -> Value {
    let offers = offers.as_array().unwrap().iter();
    let mut offers = offers.filter(|offer| offer["label"] == label);
    offers.next().cloned().unwrap_or_default()
}

fn labels(offers: &Value) -> Vec<String> {
    let offers = offers.as_array().unwrap().iter();
    offers
        .map(|offer| offer["label"].as_str().unwrap().to_owned())
        .collect()
}

async fn press(app: &App, offers: &Value, label: &str) {
    let command = offer(offers, label)["command"].clone();
    send(app, &command).await.unwrap();
}

async fn ride(bench: &Bench) -> Id<Ride> {
    send(&bench.app, &json!({"start_ride": null}))
        .await
        .unwrap();
    bench.ride_for(Duration::from_secs(90)).await;
    bench.app.act(RideAction::Save);
    bench.end().await.ride.unwrap()
}

async fn setting(app: &App, key: &str, value: &str) {
    send(app, &json!({"set_setting": {"key": key, "value": value}}))
        .await
        .unwrap();
}

fn uploads(stand: &Stand) -> usize {
    stand.asked("POST /api/v3/uploads").len()
}

async fn until_shows(app: &App, state: &str) {
    until(app, state, || review(app)["publication_state"] == state).await;
}

/// Everything the interface is told.
fn told(app: &App) -> String {
    serde_json::to_string(&app.changed_since(&Revisions::new())).unwrap()
}

fn assert_no_secret(what: &str, text: &str) {
    for secret in SECRETS {
        assert!(!text.contains(secret), "{secret} in {what}: {text}");
    }
}

/// No file of the app holds a secret but the one that is for it.
fn assert_secrets_stay_in_their_file(folder: &Path) {
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            assert_secrets_stay_in_their_file(&path);
        } else if path.file_name().unwrap() != "strava.json" {
            let bytes = fs::read(&path).unwrap_or_default();
            assert_no_secret(
                &path.display().to_string(),
                &String::from_utf8_lossy(&bytes),
            );
        }
    }
}

#[tokio::test(start_paused = true)]
async fn linking_takes_the_two_codes_and_a_sign_in() {
    let linked = ready().await;
    let app = &linked.bench.app;
    let state = strava(app);
    assert_eq!(state["link"], "not_linked");
    assert_eq!(state["link_text"], "Not linked");
    assert_eq!(labels(&state["offers"]), ["Link"]);
    assert_eq!(
        state["application_url"],
        "https://www.strava.com/settings/api"
    );
    let refused = send(
        app,
        &json!({"send_to_strava": {"ride_id": "0198b000-0000-7000-8000-000000000000"}}),
    )
    .await;
    assert_eq!(refused.unwrap_err(), "Strava is not linked.");
    for (id, code) in [("x", CLIENT_SECRET), (CLIENT_ID, "PLANTED secret")] {
        let command = json!({"link_strava": {"client_id": id, "client_secret": code}});
        let error = send(app, &command).await.unwrap_err();
        assert_no_secret("an error", &error);
    }

    link(app).await;
    let state = strava(app);
    assert_eq!(
        (&state["link"], &state["link_text"], &state["sign_in_url"]),
        (&json!("linked"), &json!("Linked"), &Value::Null)
    );
    assert_eq!(labels(&state["offers"]), ["Unlink"]);
    let file = app.data_directory().join("strava.json");
    let mode = fs::metadata(&file).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    let kept = fs::read_to_string(&file).unwrap();
    for secret in [CLIENT_SECRET, ACCESS, REFRESH] {
        assert!(kept.contains(secret), "{secret}");
    }
}

#[tokio::test(start_paused = true)]
async fn after_a_ride_send_sends_at_once_with_the_words_of_the_upload_by_hand() {
    let linked = ready().await;
    let (bench, stand) = (&linked.bench, &linked.stand);
    let app = &bench.app;
    let id = ride(bench).await;
    // What the upload by hand says of this ride, before there is a link.
    let question = review(app)["publication_question"].clone();
    assert_eq!(question["text"], "Publish to Strava?");
    press(app, &question["offers"], "Prepare for Strava").await;
    let by_hand = area(app, "strava_post")["post"].clone();

    link(app).await;
    assert_eq!(review(app)["can_publish"], true);
    assert_eq!(review(app)["publication_question"], Value::Null);
    assert_eq!(review(app)["publication_url"], Value::Null);
    let shown = row(app, "strava");
    assert_eq!(
        (
            &shown["state_text"],
            &shown["status"],
            &shown["offer"]["label"]
        ),
        (&json!("Not sent"), &json!("none"), &json!("Send"))
    );
    assert_eq!(uploads(stand), 0);

    send(app, &shown["offer"]["command"]).await.unwrap();
    until_shows(app, "published").await;
    let shown = review(app);
    assert_eq!(shown["publication_text"], "Published to Strava");
    assert_eq!(
        shown["publication_url"],
        "https://www.strava.com/activities/990000007001"
    );
    let sent = row(app, "strava");
    assert_eq!(
        (&sent["state_text"], &sent["status"], &sent["offer"]),
        (&json!("Sent"), &json!("good"), &Value::Null)
    );
    assert_eq!(sent["link_text"], "View on Strava");
    assert_eq!(sent["link_url"], shown["publication_url"]);
    assert_eq!(shown["can_publish"], false);
    assert!(
        !labels(&shown["offers"])
            .iter()
            .any(|l| l.contains("Strava"))
    );

    let post = &stand.asked("POST /api/v3/uploads")[0];
    assert_eq!(post.field("name").as_deref(), by_hand["title"].as_str());
    assert_eq!(
        post.field("description").as_deref(),
        by_hand["description"].as_str()
    );
    assert_eq!(post.field("external_id"), Some(format!("ride-{id}")));
    assert_eq!(post.field("sport_type").as_deref(), Some("VirtualRide"));
    assert_eq!(
        (post.field("visibility"), post.field("trainer")),
        (None, None)
    );
    let by_hand_file = fs::read(by_hand["file_path"].as_str().unwrap()).unwrap();
    assert!(
        post.body
            .windows(by_hand_file.len())
            .any(|part| part == by_hand_file),
        "the same file"
    );
    let words = format!(
        "{}{}{}",
        post.field("name").unwrap(),
        post.field("description").unwrap(),
        post.field("external_id").unwrap()
    );
    assert!(!words.to_lowercase().contains("coach"), "{words}");

    // Sent once: asking again sends nothing.
    send(app, &json!({"send_to_strava": {"ride_id": id}}))
        .await
        .unwrap();
    pass(Duration::from_secs(600)).await;
    assert_eq!(uploads(stand), 1);
}

#[tokio::test(start_paused = true)]
async fn always_sends_when_the_ride_is_saved_and_never_offers_nothing() {
    let linked = linked().await;
    let (bench, stand) = (&linked.bench, &linked.stand);
    let app = &bench.app;
    setting(app, "strava.publish", "always").await;
    ride(bench).await;
    assert_eq!(review(app)["publication_question"], Value::Null);
    until_shows(app, "published").await;
    let post = &stand.asked("POST /api/v3/uploads")[0];
    assert_eq!(post.field("visibility"), None);

    setting(app, "strava.publish", "never").await;
    send(app, &json!({"close_ride": null})).await.unwrap();
    ride(bench).await;
    let shown = review(app);
    assert_eq!(shown["publication_question"], Value::Null);
    assert_eq!(shown["publication_state"], "open");
    assert_eq!(shown["can_publish"], false);
    assert_eq!(row(app, "strava"), Value::Null);
    assert!(
        !labels(&shown["offers"])
            .iter()
            .any(|l| l.contains("Strava"))
    );
    pass(Duration::from_secs(600)).await;
    assert_eq!(uploads(stand), 1);
}

#[tokio::test(start_paused = true)]
async fn what_waits_by_the_rule_waits_no_longer_once_the_rule_is_another() {
    let linked = linked().await;
    let (bench, stand) = (&linked.bench, &linked.stand);
    let app = &bench.app;
    setting(app, "strava.publish", "always").await;
    // Strava takes nothing for now: the ride waits.
    stand.force("POST /api/v3/uploads", inactive());
    ride(bench).await;
    until(app, "tried", || uploads(stand) == 1).await;
    until(app, "told", || strava(app)["problem_text"] != Value::Null).await;
    assert_eq!(
        review(app)["publication_text"],
        "Waiting: Strava takes nothing from the application now"
    );
    assert_eq!(strava(app)["link"], "linked");
    assert_eq!(
        row(app, "strava")["state_text"],
        "Subscription ended: not sent"
    );
    setting(app, "strava.publish", "ask").await;
    until_shows(app, "open").await;
    pass(Duration::from_secs(2 * 3600)).await;
    assert_eq!(uploads(stand), 1);
}

#[tokio::test(start_paused = true)]
async fn an_application_that_is_taken_again_gets_what_waited() {
    let linked = linked().await;
    let (bench, stand) = (&linked.bench, &linked.stand);
    let app = &bench.app;
    setting(app, "strava.publish", "always").await;
    stand.force("POST /api/v3/uploads", inactive());
    ride(bench).await;
    until(app, "tried", || uploads(stand) == 1).await;
    until_shows(app, "waiting").await;
    pass(Duration::from_secs(1800)).await;
    assert_eq!(uploads(stand), 1, "not hammered");
    until_shows(app, "published").await;
    assert_eq!(uploads(stand), 2);
    assert_eq!(strava(app)["problem_text"], Value::Null);
}

#[tokio::test(start_paused = true)]
async fn faults_and_the_limit_are_waited_out() {
    let linked = linked().await;
    let (bench, stand) = (&linked.bench, &linked.stand);
    let app = &bench.app;
    setting(app, "strava.publish", "always").await;
    stand.force("POST /api/v3/uploads", answer(502, "{}"));
    stand.force(
        "POST /api/v3/uploads",
        Forced::Answer {
            status: 429,
            headers: "Retry-After: 1200\r\n".to_owned(),
            body: "{}".to_owned(),
        },
    );
    stand.force("POST /api/v3/uploads", Forced::Silence);
    ride(bench).await;
    until_shows(app, "published").await;
    assert_eq!(uploads(stand), 4);
    assert_eq!(stand.activities(), 1);
}

#[tokio::test(start_paused = true)]
async fn one_that_strava_does_not_take_is_tried_again_only_when_asked() {
    let linked = linked().await;
    let (bench, stand) = (&linked.bench, &linked.stand);
    let app = &bench.app;
    setting(app, "strava.publish", "always").await;
    stand.rejects("ride.fit: The file is malformed");
    ride(bench).await;
    until_shows(app, "refused").await;
    let shown = review(app);
    assert_eq!(
        shown["publication_text"],
        "Strava did not take it: The file is malformed"
    );
    pass(Duration::from_secs(8 * 3600)).await;
    assert_eq!(uploads(stand), 1);
    let refused = row(app, "strava");
    assert_eq!(refused["status"], "trouble");
    assert_eq!(refused["state_text"], "Refused: The file is malformed");
    assert_eq!(refused["offer"]["label"], "Try again");
    press(app, &shown["offers"], "Try again").await;
    until_shows(app, "published").await;
    assert_eq!(uploads(stand), 2);
}

#[tokio::test(start_paused = true)]
async fn one_that_strava_is_still_at_work_on_is_asked_about_and_never_sent_again() {
    let linked = linked().await;
    let (bench, stand) = (&linked.bench, &linked.stand);
    let app = &bench.app;
    // More questions than one round asks.
    stand.slow(11);
    let id = ride(bench).await;
    send(app, &row(app, "strava")["offer"]["command"])
        .await
        .unwrap();
    until(app, "asked", || {
        stand.asked("GET /api/v3/uploads/").len() == 4
    })
    .await;
    assert_eq!(review(app)["publication_state"], "waiting");
    assert_eq!(review(app)["publication_text"], "Being sent to Strava");
    assert!(
        !labels(&review(app)["offers"])
            .iter()
            .any(|l| l.contains("Send"))
    );

    // The app stops and starts again: what Strava has is asked about.
    app.close().await;
    let mut again = options(&bench.root, &bench.sim, clock(TODAY.tomorrow().unwrap()));
    again.strava = stand.setup();
    let app = App::attach(again).unwrap();
    assert_eq!(strava(&app)["link"], "linked");
    send(&app, &json!({"open_ride": {"id": id}})).await.unwrap();
    until_shows(&app, "published").await;
    assert_eq!(uploads(stand), 1);
}

#[tokio::test(start_paused = true)]
async fn a_link_that_is_no_longer_accepted_is_made_again_and_what_waited_goes() {
    let linked = linked().await;
    let (bench, stand) = (&linked.bench, &linked.stand);
    let app = &bench.app;
    setting(app, "strava.publish", "always").await;
    stand.voids_all();
    ride(bench).await;
    until(app, "refused", || strava(app)["link"] == "refused").await;
    let state = strava(app);
    assert_eq!(state["link_text"], "Not accepted");
    assert_eq!(
        state["problem_text"],
        "Strava no longer accepts this link. Link again."
    );
    assert_eq!(labels(&state["offers"]), ["Link again", "Unlink"]);
    until_shows(app, "waiting").await;
    assert_eq!(
        review(app)["publication_text"],
        "Waiting: sign in to Strava again in Settings"
    );
    let asked = stand.requests().len();
    pass(Duration::from_secs(8 * 3600)).await;
    assert_eq!(stand.requests().len(), asked, "nothing more is asked");

    press(app, &state["offers"], "Link again").await;
    come_back(app).await;
    until_shows(app, "published").await;
}

/// A run ends at the first ride that the link is refused for: the others are not tried. They
/// wait for the sign-in all the same, and say so; signed in again, none says it any more.
#[tokio::test(start_paused = true)]
async fn every_ride_that_waits_for_a_sign_in_says_so_and_no_ride_after_it() {
    let linked = linked().await;
    let (bench, stand) = (&linked.bench, &linked.stand);
    let app = &bench.app;
    setting(app, "strava.publish", "always").await;
    stand.voids_all();
    let first = ride(bench).await;
    until(app, "refused", || strava(app)["link"] == "refused").await;
    send(app, &json!({"close_ride": null})).await.unwrap();
    let second = ride(bench).await;
    pass(Duration::from_secs(3600)).await;
    for id in [second, first] {
        send(app, &json!({"open_ride": {"id": id}})).await.unwrap();
        let shown = row(app, "strava");
        assert_eq!(shown["state_text"], "Link again in Settings");
        assert_eq!(shown["status"], "trouble");
        assert_eq!(
            review(app)["publication_text"],
            "Waiting: sign in to Strava again in Settings"
        );
    }

    // Linked again, and Strava has not answered about the first ride yet.
    stand.force("POST /api/v3/uploads", Forced::Held);
    press(app, &strava(app)["offers"], "Link again").await;
    come_back(app).await;
    for id in [second, first] {
        send(app, &json!({"open_ride": {"id": id}})).await.unwrap();
        assert_eq!(row(app, "strava")["state_text"], "Sending…");
        assert_eq!(review(app)["publication_text"], "Being sent to Strava");
    }
    stand.release();
    until_shows(app, "published").await;
}

/// How each of these rides is told: the row's words and the sentence on the ride's page.
async fn told_of(app: &App, rides: &[Id<Ride>]) -> Vec<(String, String)> {
    let mut told = Vec::new();
    for id in rides {
        send(app, &json!({"open_ride": {"id": id}})).await.unwrap();
        let of_the_row = row(app, "strava")["state_text"].clone();
        let sentence = review(app)["publication_text"].clone();
        told.push((
            of_the_row.as_str().unwrap().to_owned(),
            sentence.as_str().unwrap().to_owned(),
        ));
    }
    told
}

/// A run ends at the first ride, or the third, that it meets something for that holds for all.
/// Each ride that waits says it, tried or not, as Settings does; and none once it is over.
async fn is_said_of_every_ride(
    answer: Forced,
    count: usize,
    settings: &str,
    row: &str,
    sentence: &str,
) {
    let linked = linked().await;
    let (bench, stand) = (&linked.bench, &linked.stand);
    let app = &bench.app;
    let mut rides = Vec::new();
    for _ in 0..count {
        rides.push(ride(bench).await);
    }
    stand.insists("POST /api/v3/uploads", &answer);
    // All in one run, if the computer is not too busy for that.
    for id in &rides {
        send(app, &json!({"send_to_strava": {"ride_id": id}}))
            .await
            .unwrap();
    }
    until(app, settings, || strava(app)["problem_text"] == settings).await;
    // The run may still be at work on the first of them.
    for id in &rides {
        send(app, &json!({"open_ride": {"id": id}})).await.unwrap();
        until(app, sentence, || {
            review(app)["publication_text"] == sentence
        })
        .await;
    }
    let expected = vec![(row.to_owned(), sentence.to_owned()); count];
    assert_eq!(told_of(app, &rides).await, expected);

    stand.relents();
    // The longest wait is that for the subscription.
    pass(Duration::from_secs(3700)).await;
    for id in &rides {
        send(app, &json!({"open_ride": {"id": id}})).await.unwrap();
        until_shows(app, "published").await;
    }
    assert_eq!(strava(app)["problem_text"], Value::Null);
    assert_eq!(stand.activities(), count);
}

#[tokio::test(start_paused = true)]
async fn the_limit_of_strava_is_said_of_every_ride() {
    let limit = Forced::Answer {
        status: 429,
        headers: "Retry-After: 1200\r\n".to_owned(),
        body: "{}".to_owned(),
    };
    is_said_of_every_ride(
        limit,
        2,
        "Too many requests.",
        "Limit reached: sent later",
        "Waiting: Strava's limit is reached",
    )
    .await;
}

#[tokio::test(start_paused = true)]
async fn the_end_of_the_subscription_is_said_of_every_ride() {
    is_said_of_every_ride(
        inactive(),
        2,
        "Your Strava subscription has ended: rides are not sent.",
        "Subscription ended: not sent",
        "Waiting: Strava takes nothing from the application now",
    )
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_fault_of_strava_is_said_of_every_ride() {
    is_said_of_every_ride(
        answer(502, "{}"),
        4,
        "The server has a fault.",
        "Sent later",
        "Sent to Strava later: the server has a fault",
    )
    .await;
}

/// Without a connection, from the start of the app on; then there is one.
#[tokio::test(start_paused = true)]
async fn without_a_connection_to_strava_every_ride_that_waits_says_so() {
    let linked = linked().await;
    let (bench, stand) = (&linked.bench, &linked.stand);
    let rides = [ride(bench).await, ride(bench).await];
    bench.app.close().await;
    let mut door = Door::shut();
    let mut again = options(&bench.root, &bench.sim, clock(TODAY.tomorrow().unwrap()));
    again.strava = stand.setup();
    let to_the_stand = again.strava.servers.clone();
    again.strava.servers = Servers::at(&door.address);
    let app = &App::attach(again).unwrap();
    for id in &rides {
        send(app, &json!({"send_to_strava": {"ride_id": id}}))
            .await
            .unwrap();
    }
    until(app, "offline", || {
        strava(app)["problem_text"] == "No connection."
    })
    .await;
    assert_eq!(strava(app)["link"], "linked");
    let offline = (
        "Offline: sent later".to_owned(),
        "Offline: sent to Strava later".to_owned(),
    );
    assert_eq!(told_of(app, &rides).await, [offline.clone(), offline]);

    door.open(to_the_stand.api.trim_end_matches("/api/v3"));
    for id in &rides {
        send(app, &json!({"open_ride": {"id": id}})).await.unwrap();
        until_shows(app, "published").await;
    }
    assert_eq!(strava(app)["problem_text"], Value::Null);
}

/// The limit is waited for over a start of the app: nothing is asked meanwhile, and every ride
/// still says why.
#[tokio::test(start_paused = true)]
async fn a_limit_of_strava_is_still_said_after_a_start_of_the_app() {
    let linked = linked().await;
    let (bench, stand) = (&linked.bench, &linked.stand);
    let app = &bench.app;
    let rides = [ride(bench).await, ride(bench).await];
    let limit = Forced::Answer {
        status: 429,
        headers: "Retry-After: 20000\r\n".to_owned(),
        body: "{}".to_owned(),
    };
    stand.force("POST /api/v3/uploads", limit);
    send(app, &json!({"send_to_strava": {"ride_id": rides[0]}}))
        .await
        .unwrap();
    until(app, "limit", || {
        strava(app)["problem_text"] == "Too many requests."
    })
    .await;
    let now = app.store().write(|writer| Ok(writer.now())).unwrap();
    app.close().await;
    let mut again = options(&bench.root, &bench.sim, clock(TODAY));
    again.strava = stand.setup();
    let started = tokio::time::Instant::now();
    again.clock = Arc::new(move || {
        let at = now.checked_add(started.elapsed()).unwrap();
        at.to_zoned(jiff::tz::TimeZone::UTC)
    });
    let app = &App::attach(again).unwrap();
    assert_eq!(strava(app)["problem_text"], "Too many requests.");
    let limited = (
        "Limit reached: sent later".to_owned(),
        "Waiting: Strava's limit is reached".to_owned(),
    );
    assert_eq!(told_of(app, &rides[..1]).await, [limited]);
}

/// What was refused of a ride itself stays said of it, whatever keeps the others.
#[tokio::test(start_paused = true)]
async fn a_ride_that_strava_refused_keeps_its_own_words() {
    let linked = linked().await;
    let (bench, stand) = (&linked.bench, &linked.stand);
    let app = &bench.app;
    setting(app, "strava.publish", "always").await;
    stand.rejects("ride.fit: The file is malformed");
    let refused = ride(bench).await;
    until_shows(app, "refused").await;
    stand.voids_all();
    let waits = ride(bench).await;
    until(app, "refused", || strava(app)["link"] == "refused").await;
    let told = told_of(app, &[refused, waits]).await;
    assert_eq!(told[0].0, "Refused: The file is malformed");
    assert_eq!(told[1].0, "Link again in Settings");
}

#[tokio::test(start_paused = true)]
async fn unlinking_forgets_everything_whether_strava_answers_or_not() {
    for silent in [false, true] {
        let linked = linked().await;
        let (bench, stand) = (&linked.bench, &linked.stand);
        let app = &bench.app;
        if silent {
            stand.force("POST /oauth/revoke", Forced::Silence);
        }
        press(app, &strava(app)["offers"], "Unlink").await;
        assert_eq!(strava(app)["link"], "not_linked");
        assert!(!app.data_directory().join("strava.json").exists());
        until(app, "revoked", || {
            !stand.asked("POST /oauth/revoke").is_empty()
        })
        .await;
        assert_secrets_stay_in_their_file(bench.root.path());
        // The way by hand is back.
        ride(bench).await;
        assert_eq!(
            review(app)["publication_question"]["text"],
            "Publish to Strava?"
        );
    }
}

#[tokio::test(start_paused = true)]
async fn unlinking_while_a_ride_is_on_its_way_brings_nothing_back() {
    let linked = linked().await;
    let (bench, stand) = (&linked.bench, &linked.stand);
    let app = &bench.app;
    setting(app, "strava.publish", "always").await;
    // The token is refused, and the renewal waits.
    stand.voids_access();
    stand.force("POST /oauth/token", Forced::Held);
    ride(bench).await;
    until(app, "renewing", || {
        stand.asked("POST /oauth/token").len() == 2
    })
    .await;
    send(app, &json!({"unlink_strava": null})).await.unwrap();
    stand.release();
    until(app, "revoked", || {
        !stand.asked("POST /oauth/revoke").is_empty()
    })
    .await;
    pass(Duration::from_secs(600)).await;
    assert!(!app.data_directory().join("strava.json").exists());
    assert_eq!(uploads(stand), 1, "not sent after");
    // What was taken back is the last token.
    let revoked = &stand.asked("POST /oauth/revoke")[0];
    assert_eq!(revoked.form("token"), Some(format!("{REFRESH}2")));
}

/// The end of the app tells the ride to end, and then waits: for a renewal of the tokens, whose
/// answer is the only one that will do, and for the ride. One that began in between would
/// never be told, and the end would wait for as long as he pedals.
#[tokio::test(start_paused = true)]
async fn no_ride_begins_while_the_app_closes_and_waits_for_a_renewal() {
    let linked = linked().await;
    let (bench, stand) = (&linked.bench, &linked.stand);
    let app = &bench.app;
    setting(app, "strava.publish", "always").await;
    stand.voids_access();
    stand.force("POST /oauth/token", Forced::Held);
    ride(bench).await;
    until(app, "renewing", || {
        stand.asked("POST /oauth/token").len() == 2
    })
    .await;
    app.leave_ride();
    let ending = app.clone();
    let closed = tokio::spawn(async move { ending.close().await });
    for _ in 0..20 {
        tokio::task::yield_now().await;
    }
    assert!(!closed.is_finished(), "it waits for the renewal");
    let started = app.start_ride().await;
    stand.release();
    let hour = Duration::from_secs(3600);
    let closed = tokio::time::timeout(hour, closed).await;
    assert!(closed.is_ok(), "the app does not close: {started:?}");
    assert!(started.is_err());
    assert_eq!(bench.sim.load(), None);
}

#[tokio::test(start_paused = true)]
async fn a_sign_in_that_is_called_off_links_nothing() {
    let linked = ready().await;
    let (app, stand) = (&linked.bench.app, &linked.stand);
    send(app, &link_command()).await.unwrap();
    press(app, &strava(app)["offers"], "Cancel").await;
    assert_eq!(strava(app)["link"], "not_linked");
    assert_eq!(strava(app)["problem_text"], Value::Null);

    // Called off as the browser comes back: the exchange is under way.
    stand.force("POST /oauth/token", Forced::Held);
    send(app, &link_command()).await.unwrap();
    let url = strava(app)["sign_in_url"].as_str().unwrap().to_owned();
    tokio::task::spawn_blocking(move || agree(&url))
        .await
        .unwrap();
    until(app, "exchanging", || {
        !stand.asked("POST /oauth/token").is_empty()
    })
    .await;
    send(app, &json!({"cancel_strava_sign_in": null}))
        .await
        .unwrap();
    stand.release();
    until(app, "taken back", || {
        !stand.asked("POST /oauth/revoke").is_empty()
    })
    .await;
    assert_eq!(strava(app)["link"], "not_linked");
    assert!(!app.data_directory().join("strava.json").exists());

    // The other order: it has linked, and calling off changes nothing.
    link(app).await;
    send(app, &json!({"cancel_strava_sign_in": null}))
        .await
        .unwrap();
    assert_eq!(strava(app)["link"], "linked");
}

#[tokio::test(start_paused = true)]
async fn what_stands_in_the_way_of_a_sign_in_is_said() {
    let linked = ready().await;
    let (app, stand) = (&linked.bench.app, &linked.stand);
    stand.grants(Some("read"));
    link(app).await;
    assert_eq!(strava(app)["link"], "not_linked");
    assert_eq!(
        strava(app)["problem_text"],
        "Uploading was not allowed. Try again and leave it ticked on Strava's page."
    );
    stand.grants(Some("activity:write"));
    stand.force(
        "POST /oauth/token",
        answer(400, r#"{"message":"Bad Request"}"#),
    );
    link(app).await;
    assert_eq!(
        strava(app)["problem_text"],
        "Strava refused it. Check the Client ID and Client Secret."
    );
    stand.denies();
    link(app).await;
    assert_eq!(
        strava(app)["problem_text"],
        "You did not allow it in the browser."
    );
}

#[tokio::test(start_paused = true)]
async fn no_secret_reaches_a_state_a_log_a_journal_or_another_file() {
    let linked = linked().await;
    let (bench, stand) = (&linked.bench, &linked.stand);
    let app = &bench.app;
    setting(app, "strava.publish", "always").await;
    // Through a renewal, a refusal and a success, with every answer looked at.
    stand.voids_access();
    stand.force("POST /api/v3/uploads", answer(401, "{}"));
    stand.force("POST /api/v3/uploads", answer(500, "{}"));
    ride(bench).await;
    let mut everything = String::new();
    for _ in 0..3000 {
        everything.push_str(&told(app));
        if review(app)["publication_state"] == "published" {
            break;
        }
        pass(Duration::from_millis(500)).await;
    }
    assert_eq!(review(app)["publication_state"], "published");
    stand.voids_all();
    send(app, &json!({"close_ride": null})).await.unwrap();
    ride(bench).await;
    until(app, "refused", || strava(app)["link"] == "refused").await;
    everything.push_str(&told(app));
    let command: Command = serde_json::from_value(link_command()).unwrap();
    everything.push_str(&format!("{command:?}"));
    everything.push_str(&linked.log.lock().unwrap().join("\n"));
    // The wrong shape of a secret is not repeated either.
    let wrong = json!({"link_strava": {"client_id": "1", "client_secret": [CLIENT_SECRET]}});
    everything.push_str(&send(app, &wrong).await.unwrap_err());
    assert_no_secret("what is told", &everything);
    app.close().await;
    assert_secrets_stay_in_their_file(bench.root.path());
}

#[tokio::test(start_paused = true)]
async fn the_rows_and_the_settings_of_a_rider_without_a_link() {
    let linked = ready().await;
    let (bench, app) = (&linked.bench, &linked.bench.app);
    let item = |key: &str| {
        let items = area(app, "settings")["items"].clone();
        let mut items = items.as_array().unwrap().iter();
        items.find(|item| item["key"] == key).cloned()
    };
    let publish = item("strava.publish").unwrap();
    assert_eq!(
        labels(&publish["options"]),
        ["Ask after each ride", "Never"]
    );
    assert_eq!(publish["section"], "Strava");
    ride(bench).await;
    let shown = review(app);
    let services: Vec<&Value> = shown["services"].as_array().unwrap().iter().collect();
    assert_eq!(services[0]["service"], "intervals_icu");
    assert_eq!(services[0]["state_text"], "Not connected");
    assert_eq!(services[0]["offer"], Value::Null);
    assert_eq!(services[1]["state_text"], "Not linked");
    assert_eq!(services[1]["offer"]["label"], "Prepare…");
    assert_eq!(shown["local_row"]["state_text"], "Saved");
    assert_eq!(shown["publication_question"]["text"], "Publish to Strava?");
    setting(app, "strava.publish", "never").await;
    until(app, "no row", || row(app, "strava") == Value::Null).await;

    setting(app, "strava.publish", "always").await;
    assert_eq!(item("strava.publish").unwrap()["value"], "ask");
    link(app).await;
    assert_eq!(item("strava.publish").unwrap()["value"], "always");
}

/// The new tokens cannot be saved: the link there was stays as it was, and what waits for
/// it still goes.
#[tokio::test(start_paused = true)]
async fn signing_in_again_leaves_the_link_alone_until_the_new_one_is_saved() {
    let linked = linked().await;
    let (bench, stand) = (&linked.bench, &linked.stand);
    let app = &bench.app;
    setting(app, "strava.publish", "always").await;
    stand.force("POST /api/v3/uploads", answer(502, "{}"));
    ride(bench).await;
    until(app, "tried", || uploads(stand) == 1).await;
    // Where the tokens are kept, there is no place for them.
    let kept = app.data_directory().join("strava.json");
    fs::remove_file(&kept).unwrap();
    fs::create_dir(&kept).unwrap();
    link(app).await;
    let problem = strava(app)["problem_text"].as_str().unwrap().to_owned();
    assert!(problem.starts_with("The link was not saved."), "{problem}");
    fs::remove_dir(&kept).unwrap();
    until_shows(app, "published").await;
    assert_eq!(uploads(stand), 2);
}

#[tokio::test(start_paused = true)]
async fn a_ride_that_is_on_strava_offers_nothing_to_prepare_once_unlinked() {
    let linked = linked().await;
    let (bench, _stand) = (&linked.bench, &linked.stand);
    let app = &bench.app;
    setting(app, "strava.publish", "always").await;
    ride(bench).await;
    until_shows(app, "published").await;
    press(app, &strava(app)["offers"], "Unlink").await;
    assert_eq!(strava(app)["link"], "not_linked");
    assert_eq!(review(app)["publication_state"], "published");
    let offers = labels(&review(app)["offers"]);
    assert!(
        !offers
            .iter()
            .any(|label| label.contains("Strava") || label.contains("Prepare")),
        "{offers:?}"
    );
    // And its row still leads there.
    assert_eq!(row(app, "strava")["link_text"], "View on Strava");
}

#[tokio::test(start_paused = true)]
async fn a_sent_ride_that_cannot_be_noted_in_its_own_files_is_logged() {
    let linked = linked().await;
    let (bench, _stand) = (&linked.bench, &linked.stand);
    let app = &bench.app;
    ride(bench).await;
    let rides = fs::read_dir(app.data_directory().join("rides")).unwrap();
    for ride in rides {
        let state = ride.unwrap().path().join("state.json");
        let _ = fs::remove_file(&state);
        fs::create_dir(&state).unwrap();
    }
    let offer = row(app, "strava")["offer"].clone();
    send(app, &offer["command"]).await.unwrap();
    until_shows(app, "published").await;
    let logged = linked.log.lock().unwrap().join("\n");
    assert!(
        logged.contains("not noted in the ride's own files"),
        "{logged}"
    );
}

// ---- The read of `consolidation-faults` ------------------------------------------------

/// The recording of a ride cannot be read for now, as with a disk that answers with an error:
/// this computer's own fault. The ride goes to Strava once it can be read, and is not given up.
#[tokio::test(start_paused = true)]
async fn a_ride_whose_recording_cannot_be_read_for_now_is_not_given_up() {
    let linked = linked().await;
    let (bench, stand) = (&linked.bench, &linked.stand);
    let app = &bench.app;
    ride(bench).await;
    let command = row(app, "strava")["offer"]["command"].clone();
    let rides = fs::read_dir(app.data_directory().join("rides")).unwrap();
    let journal = rides.last().unwrap().unwrap().path().join("journal.jsonl");
    // Another ride, so that the first is read from the disk again.
    pass(Duration::from_secs(3600)).await;
    ride(bench).await;
    let away = journal.with_extension("away");
    fs::rename(&journal, &away).unwrap();
    fs::create_dir(&journal).unwrap();
    send(app, &command).await.unwrap();
    until(app, "tried", || {
        linked
            .log
            .lock()
            .unwrap()
            .join("\n")
            .contains("cannot be used")
    })
    .await;
    pass(Duration::from_secs(30)).await;
    fs::remove_dir(&journal).unwrap();
    fs::rename(&away, &journal).unwrap();
    for _ in 0..30 {
        pass(Duration::from_secs(600)).await;
        std::thread::sleep(Duration::from_millis(5));
        if uploads(stand) > 0 {
            break;
        }
    }
    let id: Id<Ride> = serde_json::from_value(command["send_to_strava"]["ride_id"].clone())
        .unwrap_or_else(|_| panic!("{command}"));
    app.open_ride(id).await.unwrap();
    assert_eq!(uploads(stand), 1, "{}", row(app, "strava"));
}

/// The recording is gone for good: the ride is given up at once, and he reads why.
#[tokio::test(start_paused = true)]
async fn a_ride_whose_recording_is_gone_is_given_up_with_the_reason() {
    let linked = linked().await;
    let (bench, stand) = (&linked.bench, &linked.stand);
    let app = &bench.app;
    let id = ride(bench).await;
    let command = row(app, "strava")["offer"]["command"].clone();
    let rides = fs::read_dir(app.data_directory().join("rides")).unwrap();
    let journal = rides.last().unwrap().unwrap().path().join("journal.jsonl");
    // Another ride, so that the first is read from the disk again.
    pass(Duration::from_secs(3600)).await;
    ride(bench).await;
    let away = journal.with_extension("away");
    fs::rename(&journal, &away).unwrap();
    send(app, &command).await.unwrap();
    let is_said = || {
        let log = linked.log.lock().unwrap().join("\n");
        log.contains("cannot be used")
    };
    until(app, "tried", is_said).await;
    pass(Duration::from_secs(30)).await;
    // Back, only so that the page of the ride can be opened.
    fs::rename(&away, &journal).unwrap();
    pass(Duration::from_secs(6 * 3600)).await;
    app.open_ride(id).await.unwrap();
    let row = row(app, "strava");
    assert_eq!(uploads(stand), 0, "{row}");
    assert_eq!(row["state_text"], "Not sent: the ride has no recording");
}
