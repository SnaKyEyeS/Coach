//! What leaves for a public account, and when, as somebody who did not write it tried to
//! break it. Against the stand-in.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;
#[path = "../../coach-sync/tests/strava_stand_in/mod.rs"]
mod strava_stand_in;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use coach_app_core::App;
use coach_app_core::command::Command;
use coach_app_core::prepare::RideChoice;
use coach_app_core::ride::RideAction;
use coach_core::model::{Id, Ride};
use coach_devices::transport::sim::SimTransport;
use common::{Bench, TODAY, clock, copy, options};
use serde_json::{Value, json};
use strava_stand_in::{
    ACCESS, CLIENT_ID, CLIENT_SECRET, CODE, Forced, REFRESH, Request, Stand, agree, answer, browse,
    value_of,
};
use tempfile::TempDir;

const SECRETS: [&str; 4] = [CLIENT_SECRET, ACCESS, REFRESH, CODE];
const HOUR: Duration = Duration::from_secs(3600);

struct Tried {
    bench: Bench,
    stand: Stand,
    log: Arc<Mutex<Vec<String>>>,
}

impl std::ops::Deref for Tried {
    type Target = App;

    fn deref(&self) -> &App {
        &self.bench.app
    }
}

/// An app that can ride, not linked.
async fn ready() -> Tried {
    let stand = Stand::new();
    let log = Arc::new(Mutex::new(Vec::new()));
    let lines = Arc::clone(&log);
    let setup = stand.setup();
    let bench = Bench::with(|root, options| {
        let downloads = root.path().join("Downloads");
        fs::create_dir_all(&downloads).unwrap();
        options.downloads = Some(downloads);
        options.strava = setup;
        options.log = Arc::new(move |line| lines.lock().unwrap().push(line.to_owned()));
    });
    bench.set_rider(200).await;
    bench.connect().await;
    bench.app.choose(RideChoice::Free).await.unwrap();
    Tried { bench, stand, log }
}

/// The same, linked, with this rule.
async fn linked(rule: &str) -> Tried {
    let tried = ready().await;
    link(&tried).await;
    set_rule(&tried, rule).await;
    tried
}

async fn link(app: &App) {
    let codes = json!({"client_id": CLIENT_ID, "client_secret": CLIENT_SECRET});
    send(app, json!({"link_strava": codes})).await.unwrap();
    come_back(app).await;
}

async fn come_back(app: &App) {
    let url = strava(app)["sign_in_url"].as_str().unwrap().to_owned();
    off(move || agree(&url)).await;
    until(app, "signed in", || strava(app)["link"] != "signing_in").await;
}

async fn off<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    tokio::task::spawn_blocking(work).await.unwrap()
}

async fn set_rule(app: &App, rule: &str) {
    let set = json!({"set_setting": {"key": "strava.publish", "value": rule}});
    send(app, set).await.unwrap();
}

/// Waits until something holds, with the app's clock put forward: the stand-in answers in
/// real time.
async fn until(app: &App, what: &str, holds: impl Fn() -> bool) {
    for _ in 0..20_000 {
        if holds() {
            app.close_plan().await.unwrap();
            return;
        }
        std::thread::sleep(Duration::from_millis(1));
        tokio::time::advance(Duration::from_millis(100)).await;
    }
    panic!("never: {what}");
}

/// Lets the app's time go by, with real time for what is under way. Long waits go in
/// strides, or the simulated devices would tell of every second of them.
async fn pass(time: Duration) {
    const STRIDE: Duration = Duration::from_secs(30);
    let mut left = time;
    while left > STRIDE {
        tokio::time::advance(STRIDE).await;
        tokio::time::sleep(Duration::from_millis(1)).await;
        left -= STRIDE;
    }
    tokio::time::sleep(left).await;
    std::thread::sleep(Duration::from_millis(30));
    tokio::time::sleep(Duration::from_secs(5)).await;
}

async fn send(app: &App, command: Value) -> Result<(), String> {
    let command: Command = serde_json::from_value(command).map_err(|error| error.to_string())?;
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

async fn begin(tried: &Tried, time: Duration) {
    send(tried, json!({"start_ride": null})).await.unwrap();
    tried.bench.ride_for(time).await;
}

async fn ride_for(tried: &Tried, time: Duration) -> Id<Ride> {
    begin(tried, time).await;
    tried.act(RideAction::Save);
    let id = tried.bench.end().await.ride.unwrap();
    send(tried, json!({"close_ride": null})).await.unwrap();
    id
}

async fn ride(tried: &Tried) -> Id<Ride> {
    ride_for(tried, Duration::from_secs(60)).await
}

async fn press_send(app: &App, id: Id<Ride>) -> Result<(), String> {
    send(app, json!({"send_to_strava": {"ride_id": id}})).await
}

/// How a ride stands with Strava, as its page has it.
async fn open(app: &App, id: Id<Ride>) -> Value {
    send(app, json!({"open_ride": {"id": id}})).await.unwrap();
    area(app, "review")["open"].clone()
}

async fn row(app: &App, id: Id<Ride>) -> Value {
    let rows = open(app, id).await["services"].clone();
    let mut rows = rows.as_array().unwrap().iter();
    let found = rows.find(|row| row["service"] == "strava");
    found.cloned().unwrap_or_default()
}

async fn until_shows(app: &App, id: Id<Ride>, state: &str) {
    open(app, id).await;
    until(app, state, || {
        area(app, "review")["open"]["publication_state"] == state
    })
    .await;
}

fn posts(stand: &Stand) -> Vec<Request> {
    stand.asked("POST /api/v3/uploads")
}

fn posted(stand: &Stand, id: Id<Ride>) -> usize {
    let id = Some(format!("ride-{id}"));
    let posts = posts(stand);
    posts
        .iter()
        .filter(|p| p.field("external_id") == id)
        .count()
}

fn assert_no_secret(what: &str, text: &str) {
    for secret in SECRETS {
        assert!(!text.contains(secret), "{secret} in {what}: {text}");
    }
}

/// The files under a folder that have a secret in them.
fn with_secrets(folder: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.extend(with_secrets(&path));
        } else if fs::read(&path).is_ok_and(|bytes| {
            let text = String::from_utf8_lossy(&bytes).into_owned();
            SECRETS.iter().any(|secret| text.contains(secret))
        }) {
            found.push(path);
        }
    }
    found
}

/// The app started again on a copy of its data, as after a kill at this moment.
fn started_again(root: &TempDir, stand: &Stand) -> App {
    let mut again = options(root, &SimTransport::new(3), clock(TODAY));
    again.strava = stand.setup();
    App::attach(again).unwrap()
}

fn killed(tried: &Tried) -> TempDir {
    let root = tempfile::tempdir().unwrap();
    copy(tried.bench.root.path(), root.path());
    root
}

// ---- What leaves, and when ----------------------------------------------------------

#[tokio::test(start_paused = true)]
async fn with_ask_nothing_leaves_by_itself_whatever_happens() {
    let tried = linked("ask").await;
    let id = ride(&tried).await;
    let before = tried.stand.requests().len();
    // Whatever a rider does with a ride but press "Send".
    open(&tried, id).await;
    let named = json!({"id": id, "annotation": {"title": "Mine"}});
    send(&tried, json!({"annotate_ride": named})).await.unwrap();
    set_rule(&tried, "always").await;
    set_rule(&tried, "ask").await;
    press_unlink(&tried).await;
    link(&tried).await;
    pass(2 * HOUR).await;
    let root = killed(&tried);
    tried.close().await;
    let again = started_again(&root, &tried.stand);
    open(&again, id).await;
    pass(2 * HOUR).await;
    assert!(posts(&tried.stand).is_empty());
    let asked: Vec<_> = tried.stand.requests()[before..]
        .iter()
        .map(|request| request.path.clone())
        .collect();
    assert!(
        asked.iter().all(|path| path.starts_with("/oauth/")),
        "{asked:?}"
    );
}

async fn press_unlink(app: &App) {
    send(app, json!({"unlink_strava": null})).await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn always_takes_nothing_that_was_ridden_before_it_was_the_rule() {
    let tried = linked("ask").await;
    let old = ride(&tried).await;
    set_rule(&tried, "always").await;
    let new = ride(&tried).await;
    until_shows(&tried, new, "published").await;
    pass(2 * HOUR).await;
    assert_eq!(
        (posted(&tried.stand, old), posted(&tried.stand, new)),
        (0, 1)
    );
}

#[tokio::test(start_paused = true)]
async fn making_the_file_of_an_old_ride_does_not_publish_it() {
    let tried = linked("ask").await;
    let old = ride(&tried).await;
    set_rule(&tried, "always").await;
    // The file was lost: a disk that was full, or a folder that was tidied.
    let dir = tried.store().read(|reader| reader.get(old)).unwrap().data;
    let dir = tried.store().ride_dir(&dir);
    fs::remove_file(dir.fit_path()).unwrap();
    send(&tried, json!({"make_fit_file": {"id": old}}))
        .await
        .unwrap();
    pass(HOUR).await;
    assert_eq!(posted(&tried.stand, old), 0, "he has not pressed \"Send\"");
}

#[tokio::test(start_paused = true)]
async fn a_start_that_makes_a_missing_file_does_not_publish_an_old_ride() {
    let tried = linked("ask").await;
    let old = ride(&tried).await;
    set_rule(&tried, "always").await;
    let dir = tried.store().read(|reader| reader.get(old)).unwrap().data;
    let dir = tried.store().ride_dir(&dir);
    fs::remove_file(dir.fit_path()).unwrap();
    // As it is left when the file could not be made after the ride.
    let state = dir.path().join("state.json");
    let mut kept: Value = serde_json::from_slice(&fs::read(&state).unwrap()).unwrap();
    assert_eq!(kept["exported"], true, "{kept}");
    kept["exported"] = json!(false);
    fs::write(&state, kept.to_string()).unwrap();
    let root = killed(&tried);
    tried.close().await;
    let again = started_again(&root, &tried.stand);
    let mut launched = again.launched();
    launched.until(|state| state.is_ready).await.unwrap();
    pass(HOUR).await;
    assert_eq!(posted(&tried.stand, old), 0, "he has not pressed \"Send\"");
}

#[tokio::test(start_paused = true)]
async fn after_never_nothing_that_waited_by_the_rule_leaves() {
    let tried = linked("always").await;
    tried.stand.force("POST /api/v3/uploads", answer(500, "{}"));
    let id = ride(&tried).await;
    until(&tried, "tried", || posts(&tried.stand).len() == 1).await;
    until(&tried, "waits", || area(&tried, "review")["open"].is_null()).await;
    until_shows(&tried, id, "waiting").await;
    set_rule(&tried, "never").await;
    pass(2 * HOUR).await;
    assert_eq!(posted(&tried.stand, id), 1, "sent after \"never\"");
}

#[tokio::test(start_paused = true)]
async fn after_ask_or_never_what_was_not_tried_yet_does_not_leave() {
    for rule in ["ask", "never"] {
        let tried = linked("always").await;
        tried.stand.voids_all();
        let id = ride(&tried).await;
        until(&tried, "refused", || strava(&tried)["link"] == "refused").await;
        set_rule(&tried, rule).await;
        send(&tried, json!({"sign_in_strava": null})).await.unwrap();
        come_back(&tried).await;
        let before = posted(&tried.stand, id);
        pass(2 * HOUR).await;
        assert_eq!(posted(&tried.stand, id), before, "{rule}");
        assert_eq!(tried.stand.activities(), 0, "{rule}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_ride_that_is_discarded_or_deleted_does_not_leave() {
    let tried = linked("always").await;
    begin(&tried, Duration::from_secs(60)).await;
    tried.act(RideAction::Discard);
    tried.bench.end().await;
    send(&tried, json!({"close_ride": null})).await.unwrap();
    pass(HOUR).await;
    assert!(posts(&tried.stand).is_empty());

    tried.stand.force("POST /api/v3/uploads", answer(500, "{}"));
    let id = ride(&tried).await;
    until(&tried, "tried", || posts(&tried.stand).len() == 1).await;
    pass(Duration::from_secs(10)).await;
    send(&tried, json!({"delete_ride": {"id": id}}))
        .await
        .unwrap();
    pass(2 * HOUR).await;
    assert_eq!(posts(&tried.stand).len(), 1, "sent after it was deleted");
}

#[tokio::test(start_paused = true)]
async fn an_imported_ride_does_not_leave_even_when_it_is_asked_for() {
    let tried = ready().await;
    let id = ride(&tried).await;
    send(&tried, json!({"prepare_strava_post": {"ride_id": id}}))
        .await
        .unwrap();
    let post = area(&tried, "strava_post")["post"].clone();
    let file = post["file_path"].as_str().unwrap().to_owned();

    let other = linked("always").await;
    other.import_file(&file).await.unwrap();
    let rides = other.store().read(|reader| reader.all::<Ride>()).unwrap();
    assert_eq!(rides.len(), 1);
    pass(HOUR).await;
    assert!(posts(&other.stand).is_empty());
    let error = press_send(&other, rides[0].id).await.unwrap_err();
    assert!(error.contains("elsewhere"), "{error}");
    pass(HOUR).await;
    assert!(posts(&other.stand).is_empty());
    assert_eq!(row(&other, rides[0].id).await["offer"], Value::Null);
}

#[tokio::test(start_paused = true)]
async fn one_that_the_rider_put_there_himself_is_not_sent_again() {
    let tried = ready().await;
    let id = ride(&tried).await;
    let note = json!({"note_publication": {"ride_id": id, "is_published": true}});
    send(&tried, note).await.unwrap();
    link(&tried).await;
    set_rule(&tried, "always").await;
    press_send(&tried, id).await.unwrap();
    pass(HOUR).await;
    assert!(posts(&tried.stand).is_empty());
}

#[tokio::test(start_paused = true)]
async fn pressing_many_times_and_two_rides_at_once_send_each_once() {
    let tried = linked("ask").await;
    let first = ride(&tried).await;
    let second = ride(&tried).await;
    tried.stand.slow(3);
    for _ in 0..5 {
        press_send(&tried, first).await.unwrap();
        press_send(&tried, second).await.unwrap();
    }
    until_shows(&tried, second, "published").await;
    until_shows(&tried, first, "published").await;
    for _ in 0..5 {
        press_send(&tried, first).await.unwrap();
    }
    pass(2 * HOUR).await;
    assert_eq!(
        (posted(&tried.stand, first), posted(&tried.stand, second)),
        (1, 1)
    );
    assert_eq!(tried.stand.activities(), 2);
}

/// Killed after the file has left and before the answer: it is sent once more, and what is
/// sent must be the same to the last byte, or Strava does not know it again.
#[tokio::test(start_paused = true)]
async fn killed_in_the_middle_of_an_upload_there_is_one_ride_in_the_end() {
    let tried = linked("always").await;
    tried.stand.force("POST /api/v3/uploads", Forced::Held);
    let id = ride(&tried).await;
    until(&tried, "sent", || posts(&tried.stand).len() == 1).await;
    let root = killed(&tried);
    tried.stand.release();
    tried.close().await;
    let again = started_again(&root, &tried.stand);
    until_shows(&again, id, "published").await;
    pass(2 * HOUR).await;
    let posts = posts(&tried.stand);
    assert_eq!(posts.len(), 2);
    assert_eq!(posts[0].text(), posts[1].text());
    assert_eq!(tried.stand.activities(), 1);
    let page = open(&again, id).await["publication_url"].clone();
    assert_eq!(page, "https://www.strava.com/activities/990000007001");
}

/// The question for the owner: what is saved under "always" is posted, however short.
#[tokio::test(start_paused = true)]
async fn a_ride_of_a_few_seconds_is_posted_under_always_as_any_other() {
    let tried = linked("always").await;
    let id = ride_for(&tried, Duration::from_secs(5)).await;
    until_shows(&tried, id, "published").await;
    let post = &posts(&tried.stand)[0];
    let words = post.field("description").unwrap();
    assert!(words.contains("0:0"), "{words}");
}

// ---- How often it is tried ----------------------------------------------------------

#[tokio::test(start_paused = true)]
async fn a_server_with_a_fault_is_asked_a_dozen_times_in_days_and_then_no_more() {
    let tried = linked("always").await;
    for _ in 0..200 {
        tried.stand.force("POST /api/v3/uploads", answer(503, "{}"));
    }
    let id = ride(&tried).await;
    until(&tried, "tried", || !posts(&tried.stand).is_empty()).await;
    for _ in 0..24 {
        pass(Duration::from_secs(150)).await;
    }
    let of_an_hour = posts(&tried.stand).len();
    assert!(of_an_hour <= 7, "{of_an_hour}");
    for _ in 0..21 {
        pass(HOUR).await;
    }
    assert_eq!(posts(&tried.stand).len(), 12);
    let row = row(&tried, id).await;
    assert_eq!(row["offer"]["label"], "Try again", "{row}");
}

#[tokio::test(start_paused = true)]
async fn a_limit_that_names_no_wait_is_not_stormed() {
    let tried = linked("always").await;
    let limit = Forced::Answer {
        status: 429,
        headers: "Retry-After: 0\r\n".to_owned(),
        body: "{}".to_owned(),
    };
    for _ in 0..5000 {
        tried.stand.force("POST /api/v3/uploads", limit.clone());
    }
    ride(&tried).await;
    until(&tried, "tried", || !posts(&tried.stand).is_empty()).await;
    let (before, begun) = (posts(&tried.stand).len(), tokio::time::Instant::now());
    for _ in 0..60 {
        pass(Duration::from_secs(10)).await;
    }
    let sent = posts(&tried.stand).len() - before;
    // At most one a minute of the time that went by, which is more than the sum of the passes.
    let minutes = begun.elapsed().as_secs() / 60;
    assert!(
        sent as u64 <= minutes + 1,
        "{sent} uploads in {minutes} minutes"
    );
}

/// An upload that never comes to an end is asked about less and less.
#[tokio::test(start_paused = true)]
async fn an_upload_that_never_ends_is_asked_about_and_not_sent_again() {
    let tried = linked("always").await;
    tried.stand.slow(1_000_000);
    ride(&tried).await;
    until(&tried, "tried", || !posts(&tried.stand).is_empty()).await;
    for _ in 0..12 {
        pass(HOUR).await;
    }
    let asked = tried.stand.asked("GET /api/v3/uploads/").len();
    assert_eq!(posts(&tried.stand).len(), 1);
    // The stand-in's round is of four questions; the real one is of ten.
    assert!(asked <= 4 * 20, "{asked}");
    println!("asked {asked} times in 12 h, in rounds of four");
}

// ---- Accounts and the sign-in -------------------------------------------------------

#[tokio::test(start_paused = true)]
async fn what_waited_for_one_account_never_goes_to_another() {
    for is_unlinked_first in [false, true] {
        let tried = linked("always").await;
        tried.stand.voids_all();
        let id = ride(&tried).await;
        until(&tried, "refused", || strava(&tried)["link"] == "refused").await;
        until_shows(&tried, id, "waiting").await;
        tried.stand.athlete(901);
        if is_unlinked_first {
            press_unlink(&tried).await;
        }
        link(&tried).await;
        assert_eq!(strava(&tried)["link"], "linked");
        pass(2 * HOUR).await;
        assert_eq!(tried.stand.activities(), 0, "{is_unlinked_first}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_ride_sent_to_one_account_can_be_sent_to_the_next() {
    let tried = linked("ask").await;
    let id = ride(&tried).await;
    press_send(&tried, id).await.unwrap();
    until_shows(&tried, id, "published").await;
    press_unlink(&tried).await;
    tried.stand.athlete(901);
    link(&tried).await;
    let row = row(&tried, id).await;
    assert_eq!(row["state_text"], "Not sent", "{row}");
}

/// The first account's upload is under way as the second is linked, and the rider sends the
/// same ride to that one: the first's number must not pass for the second's.
#[tokio::test(start_paused = true)]
async fn an_upload_under_way_to_one_account_does_not_pass_for_the_next_ones() {
    let tried = linked("ask").await;
    let id = ride(&tried).await;
    tried.stand.force("POST /api/v3/uploads", Forced::Held);
    press_send(&tried, id).await.unwrap();
    until(&tried, "sent", || posts(&tried.stand).len() == 1).await;
    tried.stand.athlete(901);
    link(&tried).await;
    press_send(&tried, id).await.unwrap();
    tried.stand.release();
    pass(HOUR).await;
    assert_eq!(
        posted(&tried.stand, id),
        2,
        "the second account never got it"
    );
}

/// Under "always" a server that has taken a ride and says nothing of it leaves the row at
/// "Sending…", with nothing to press, for as long as it says nothing.
#[tokio::test(start_paused = true)]
async fn an_upload_that_never_ends_is_said_to_be_stuck() {
    let tried = linked("always").await;
    tried.stand.slow(1_000_000);
    let id = ride(&tried).await;
    until(&tried, "tried", || !posts(&tried.stand).is_empty()).await;
    for _ in 0..48 {
        pass(HOUR).await;
    }
    let given_up = row(&tried, id).await;
    assert_eq!(
        given_up["state_text"], "Strava has not finished it",
        "{given_up}"
    );
    assert_eq!(given_up["offer"]["label"], "Try again");
    // It asks about the same upload, and sends no file again.
    let asked = tried.stand.asked("GET /api/v3/uploads/").len();
    press_send(&tried, id).await.unwrap();
    until(&tried, "asked again", || {
        tried.stand.asked("GET /api/v3/uploads/").len() > asked
    })
    .await;
    assert_eq!(posts(&tried.stand).len(), 1);
}

#[tokio::test(start_paused = true)]
async fn always_does_not_outlive_the_link_it_was_said_of() {
    let tried = linked("always").await;
    press_unlink(&tried).await;
    let rule = || {
        let items = area(&tried, "settings")["items"].clone();
        let mut items = items.as_array().unwrap().iter();
        let item = items.find(|item| item["key"] == "strava.publish").unwrap();
        item["value"].clone()
    };
    assert_eq!(rule(), "ask", "what Settings says without a link");
    tried.stand.athlete(901);
    link(&tried).await;
    let id = ride(&tried).await;
    pass(HOUR).await;
    assert_eq!(
        posted(&tried.stand, id),
        0,
        "sent, though the last word was \"Ask\""
    );
}

#[tokio::test(start_paused = true)]
async fn a_second_sign_in_takes_the_place_of_the_first() {
    let tried = ready().await;
    let codes = json!({"link_strava": {"client_id": CLIENT_ID, "client_secret": CLIENT_SECRET}});
    send(&tried, codes.clone()).await.unwrap();
    let first = strava(&tried)["sign_in_url"].as_str().unwrap().to_owned();
    send(&tried, codes).await.unwrap();
    let second = strava(&tried)["sign_in_url"].as_str().unwrap().to_owned();
    assert_ne!(first, second);
    assert_no_secret("the address of the page", &first);
    // The first one's listener is gone as the command answers: nothing is waited for.
    let place = |url: &str| value_of(url.split_once('?').unwrap().1, "redirect_uri").unwrap();
    let (of_first, of_second) = (place(&first), place(&second));
    // Unless the computer gave the second the port that the first had let go.
    if of_first != of_second {
        let is_deaf = off(move || {
            let host = of_first.strip_prefix("http://").unwrap().to_owned();
            std::net::TcpStream::connect(host.split_once('/').unwrap().0).is_err()
        });
        assert!(is_deaf.await);
    }
    // The first one's state is not good at the second.
    assert_eq!(strava(&tried)["link"], "signing_in");
    come_back(&tried).await;
    assert_eq!(strava(&tried)["link"], "linked");
    assert_eq!(tried.stand.asked("POST /oauth/token").len(), 1);
}

#[tokio::test(start_paused = true)]
async fn a_sign_in_that_fails_leaves_the_link_there_was() {
    let tried = linked("always").await;
    tried.stand.denies();
    link(&tried).await;
    assert_eq!(strava(&tried)["link"], "linked");
    let id = ride(&tried).await;
    until_shows(&tried, id, "published").await;
}

#[tokio::test(start_paused = true)]
async fn nothing_listens_once_the_app_has_closed() {
    let tried = ready().await;
    let codes = json!({"client_id": CLIENT_ID, "client_secret": CLIENT_SECRET});
    send(&tried, json!({"link_strava": codes})).await.unwrap();
    let url = strava(&tried)["sign_in_url"].as_str().unwrap().to_owned();
    let place = value_of(url.split_once('?').unwrap().1, "redirect_uri").unwrap();
    tried.close().await;
    std::thread::sleep(Duration::from_millis(200));
    let host = place.strip_prefix("http://").unwrap().to_owned();
    let host = host.split_once('/').unwrap().0.to_owned();
    assert!(
        off(move || std::net::TcpStream::connect(host))
            .await
            .is_err()
    );
    assert!(!tried.data_directory().join("strava.json").exists());
}

// ---- Tokens -------------------------------------------------------------------------

/// The one cut that is known: the new tokens are on their way and the app is killed.
#[tokio::test(start_paused = true)]
async fn killed_before_new_tokens_are_written_the_rider_links_again_and_the_ride_goes() {
    let tried = linked("always").await;
    tried.stand.voids_access();
    tried.stand.force("POST /oauth/token", Forced::Held);
    let id = ride(&tried).await;
    until(&tried, "renewing", || {
        tried.stand.asked("POST /oauth/token").len() == 2
    })
    .await;
    let root = killed(&tried);
    tried.stand.release();
    tried.close().await;
    // The old access token is void too, so that the old refresh token is needed.
    tried.stand.voids_access();
    let before = tried.stand.activities();
    let again = started_again(&root, &tried.stand);
    if before == 0 {
        until(&again, "refused", || strava(&again)["link"] == "refused").await;
        until_shows(&again, id, "waiting").await;
        send(&again, json!({"sign_in_strava": null})).await.unwrap();
        come_back(&again).await;
    }
    until_shows(&again, id, "published").await;
    assert_eq!(tried.stand.activities(), 1);
}

#[tokio::test(start_paused = true)]
async fn unlinking_leaves_no_secret_on_the_disk() {
    let tried = linked("always").await;
    let id = ride(&tried).await;
    until_shows(&tried, id, "published").await;
    let root = tried.bench.root.path();
    let holding = with_secrets(root);
    assert_eq!(holding, [tried.data_directory().join("strava.json")]);
    press_unlink(&tried).await;
    assert_eq!(with_secrets(root), Vec::<PathBuf>::new());
    let revoked = || !tried.stand.asked("POST /oauth/revoke").is_empty();
    until(&tried, "revoked", revoked).await;
    assert_eq!(tried.stand.refresh_token(), None);
}

#[tokio::test(start_paused = true)]
async fn unlinking_that_does_not_reach_strava_is_said() {
    let tried = linked("ask").await;
    for _ in 0..50 {
        tried.stand.force("POST /oauth/revoke", answer(503, "{}"));
    }
    press_unlink(&tried).await;
    pass(HOUR).await;
    assert!(
        tried.stand.refresh_token().is_some(),
        "still good at Strava"
    );
    let notices = area(&tried, "notices")["notices"].clone();
    let problem = strava(&tried)["problem_text"].clone();
    assert!(
        notices != json!([]) || problem != Value::Null,
        "the rider is told nothing"
    );
}

/// Once more with everything that goes wrong, and whatever the app says of it.
#[tokio::test(start_paused = true)]
async fn no_secret_is_told_while_everything_goes_wrong() {
    let tried = ready().await;
    let mut told = String::new();
    let mut listen = |app: &App| {
        let all = app.changed_since(&coach_app_core::wire::Revisions::new());
        told.push_str(&serde_json::to_string(&all).unwrap());
        told.push_str(&format!("{all:?}"));
    };
    let bad = format!(r#"{{"access_token":1,"refresh_token":"{REFRESH}9","expires_at":0}}"#);
    tried.stand.force("POST /oauth/token", answer(200, &bad));
    link(&tried).await;
    listen(&tried);
    // The two codes in each other's fields.
    let swapped = json!({"client_id": CLIENT_SECRET, "client_secret": CLIENT_ID});
    let error = send(&tried, json!({"link_strava": swapped}))
        .await
        .unwrap_err();
    assert_no_secret("an error", &error);
    link(&tried).await;
    listen(&tried);
    set_rule(&tried, "always").await;
    for forced in [
        answer(401, &bad),
        answer(418, &bad),
        answer(200, &bad),
        Forced::Silence,
    ] {
        tried.stand.force("POST /api/v3/uploads", forced);
        tried.stand.voids_access();
        tried.stand.force("POST /oauth/token", answer(200, &bad));
        ride(&tried).await;
        for _ in 0..20 {
            pass(Duration::from_secs(20)).await;
            listen(&tried);
        }
    }
    // The file cannot be read at the next start.
    let root = killed(&tried);
    tried.close().await;
    let file = root.path().join("data/strava.json");
    let half = fs::read(&file).unwrap();
    fs::write(&file, &half[..half.len() / 2]).unwrap();
    let again = started_again(&root, &tried.stand);
    listen(&again);
    assert_eq!(strava(&again)["link"], "not_linked");
    told.push_str(&tried.log.lock().unwrap().join("\n"));
    assert_no_secret("what is told", &told);
    let held = with_secrets(tried.bench.root.path());
    assert_eq!(held, [tried.data_directory().join("strava.json")]);
}

/// A stranger's request at the port does nothing to a link that stands.
#[tokio::test(start_paused = true)]
async fn a_stray_answer_links_nothing() {
    let tried = ready().await;
    let codes = json!({"client_id": CLIENT_ID, "client_secret": CLIENT_SECRET});
    send(&tried, json!({"link_strava": codes})).await.unwrap();
    let url = strava(&tried)["sign_in_url"].as_str().unwrap().to_owned();
    let place = value_of(url.split_once('?').unwrap().1, "redirect_uri").unwrap();
    let (status, ..) = off(move || browse(&format!("{place}?state=theirs&code={CODE}"))).await;
    assert_eq!(status, 404);
    // Not `pass`: with the sign-in's thread at work the app's clock does not go by itself.
    std::thread::sleep(Duration::from_millis(100));
    tried.close_plan().await.unwrap();
    assert_eq!(strava(&tried)["link"], "signing_in");
    assert!(tried.stand.asked("POST /oauth/token").is_empty());
    assert!(!tried.data_directory().join("strava.json").exists());
    // The rider's own answer still counts.
    come_back(&tried).await;
    assert_eq!(strava(&tried)["link"], "linked");
}
