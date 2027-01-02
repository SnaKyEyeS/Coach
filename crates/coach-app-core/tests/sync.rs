//! The connection to intervals.icu, against a server of our own. Nothing here talks
//! to the real one.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::io::{Read as _, Write as _};
use std::net::{TcpListener, TcpStream};
use std::os::unix::fs::PermissionsExt as _;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use coach_app_core::command::{Answer, Command, Failure, FailureKind};
use coach_app_core::library::FileImport;
use coach_app_core::offer::Offer;
use coach_app_core::prepare::RideChoice;
use coach_app_core::review::{Annotation, AnnotationWord, Transfer, TransferWord};
use coach_app_core::ride::RideAction;
use coach_app_core::ride_link::RideLink;
use coach_app_core::settings::SettingItem;
use coach_app_core::sync::{AccountState, Secret};
use coach_app_core::sync::{
    DifferenceAction, DifferenceAnswer, DifferenceEffect, DifferenceKind, SyncDifference,
    SyncOverview,
};
use coach_app_core::{App, AppError};
use coach_core::model::settings::{SettingValue, UPLOAD_RIDES};
use coach_core::model::{
    Change, Draft, Id, PlannedSession, ProfileEntry, ProfileField, ProfileValue, ProposalStatus,
    Ride, SessionStatus, SettingChange, Source, SyncState,
};
use common::{Bench, Door, SettleOne as _, TODAY, clock, options};
use serde_json::{Value, json};
use tokio::sync::oneshot;

const KEY: &str = "not-a-real-key";

/// How the server behaves.
#[derive(Default)]
struct Behaviour {
    /// Status that every request gets; 0: as it should be.
    status: AtomicU32,
    /// The first line of every request.
    requests: Mutex<Vec<String>>,
    /// What it says of the rider, if not [`RIDER`].
    rider: Mutex<Option<String>>,
    /// Its calendar.
    events: Mutex<Vec<Value>>,
    /// Its rides, as it lists them.
    activities: Mutex<Vec<Value>>,
    /// The file of each of them.
    file: Mutex<Vec<u8>>,
    /// One activity, asked for by itself.
    activity: Mutex<serde_json::Map<String, Value>>,
    /// What each change of it was sent.
    changes: Mutex<Vec<Value>>,
    /// Holds the next listing of the calendar: see [`Server::hold_listing`].
    gate: Mutex<Option<Gate>>,
    /// Holds the next request that begins so: see [`Server::hold`].
    held: Mutex<Option<(&'static str, Gate)>>,
}

/// Says that a request has come, and keeps its answer until it is let go.
type Gate = (oneshot::Sender<()>, mpsc::Receiver<()>);

impl Behaviour {
    /// What it says to a request that is as it should be.
    fn reply(&self, line: &str, number: usize, body: &[u8]) -> (u32, Vec<u8>) {
        let mut parts = line.split(' ');
        let (method, path) = (parts.next().unwrap(), parts.next().unwrap());
        let (path, query) = path.split_once('?').unwrap_or((path, ""));
        let json = |value: Value| value.to_string().into_bytes();
        if path.ends_with("/file") {
            return (200, self.file.lock().unwrap().clone());
        }
        if let Some((_, id)) = path.split_once("/activity/") {
            let mut activity = self.activity.lock().unwrap();
            if method == "PUT" {
                // A partial update.
                let change: Value = serde_json::from_slice(body).unwrap();
                activity.extend(change.as_object().unwrap().clone());
                self.changes.lock().unwrap().push(change);
            }
            activity.insert("id".to_owned(), id.into());
            return (200, json(activity.clone().into()));
        }
        if path.ends_with("/activities") {
            return match method {
                "GET" => (200, json(self.activities.lock().unwrap().clone().into())),
                _ => (
                    201,
                    json(json!({"id": "i99", "activities": [{"id": "i99"}]})),
                ),
            };
        }
        let Some((_, id)) = path.split_once("/events") else {
            // Whoever is asked for.
            let id = path.rsplit('/').next().unwrap();
            let rider = self.rider.lock().unwrap().clone();
            let rider = rider.unwrap_or_else(|| RIDER.to_owned());
            return (200, rider.replace("i7", id).into_bytes());
        };
        let id: Option<usize> = id.trim_start_matches('/').parse().ok();
        let mut events = self.events.lock().unwrap();
        let known = events.iter().position(|event| event["id"] == json!(id));
        match (method, id, known) {
            ("GET", None, _) => {
                if let Some((arrived, release)) = self.gate.lock().unwrap().take() {
                    arrived.send(()).unwrap();
                    release.recv().unwrap();
                }
                (200, json(listed(&events, query)))
            }
            ("POST", ..) => {
                let mut event: Value = serde_json::from_slice(body).unwrap();
                event["id"] = number.into();
                events.push(event.clone());
                (200, json(event))
            }
            (_, _, None) => (404, b"{}".to_vec()),
            ("PUT", _, Some(at)) => {
                let changes: Value = serde_json::from_slice(body).unwrap();
                for (key, value) in changes.as_object().unwrap() {
                    events[at][key] = value.clone();
                }
                (200, json(events[at].clone()))
            }
            ("DELETE", _, Some(at)) => (200, json(events.remove(at))),
            (_, _, Some(at)) => (200, json(events[at].clone())),
        }
    }
}

/// The events of the days that are asked for, both ends included.
fn listed(events: &[Value], query: &str) -> Value {
    let day = |name: &str| {
        let mut parts = query.split('&').filter_map(|part| part.split_once('='));
        parts.find(|(key, _)| *key == name).unwrap().1
    };
    let (oldest, newest) = (day("oldest"), day("newest"));
    let is_asked = |event: &&Value| {
        let day = &event["start_date_local"].as_str().unwrap()[..10];
        (oldest..=newest).contains(&day)
    };
    events.iter().filter(is_asked).cloned().collect()
}

/// A server that answers as intervals.icu does, as far as the app asks.
struct Server {
    address: String,
    behaviour: Arc<Behaviour>,
}

const RIDER: &str = r#"{"id": "i7", "icu_weight": 60.0, "icu_api_key": "SECRET",
    "sportSettings": [{"types": ["Ride"], "ftp": 200, "max_hr": 191}]}"#;

impl Server {
    fn new() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let behaviour = Arc::new(Behaviour::default());
        let theirs = Arc::clone(&behaviour);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                // Each on its own, so that one that is held keeps no other waiting.
                let theirs = Arc::clone(&theirs);
                std::thread::spawn(move || answer(&mut stream.unwrap(), &theirs));
            }
        });
        Self { address, behaviour }
    }

    fn says(&self, status: u32) {
        self.behaviour.status.store(status, Ordering::Relaxed);
    }

    /// Changes the event of a session, as the rider can on the platform's own page.
    fn edit(&self, title: &str, change: impl FnOnce(&mut Value)) {
        let mut events = self.behaviour.events.lock().unwrap();
        change(events.iter_mut().find(|e| e["name"] == title).unwrap());
    }

    /// Keeps the answer to the next listing of the calendar, which is what a comparison
    /// waits for. The first tells that it was asked; sending on the second lets it go.
    fn hold_listing(&self) -> (oneshot::Receiver<()>, mpsc::Sender<()>) {
        let (arrived, asked) = oneshot::channel();
        let (let_go, release) = mpsc::channel();
        *self.behaviour.gate.lock().unwrap() = Some((arrived, release));
        (asked, let_go)
    }

    /// Keeps the next request that begins so waiting before it is looked at: what is there
    /// can still be changed meanwhile, and is served as it is when it is let go.
    fn hold(&self, beginning: &'static str) -> (oneshot::Receiver<()>, mpsc::Sender<()>) {
        let (arrived, asked) = oneshot::channel();
        let (let_go, release) = mpsc::channel();
        *self.behaviour.held.lock().unwrap() = Some((beginning, (arrived, release)));
        (asked, let_go)
    }

    fn requests(&self, beginning: &str) -> usize {
        let requests = self.behaviour.requests.lock().unwrap();
        requests
            .iter()
            .filter(|line| line.starts_with(beginning))
            .count()
    }
}

fn answer(stream: &mut TcpStream, behaviour: &Behaviour) {
    let mut bytes = Vec::new();
    let mut buffer = [0; 65536];
    let head = loop {
        if let Some(end) = bytes.windows(4).position(|w| w == b"\r\n\r\n") {
            break String::from_utf8_lossy(&bytes[..end]).into_owned();
        }
        match stream.read(&mut buffer) {
            Ok(0) | Err(_) => return,
            Ok(count) => bytes.extend_from_slice(&buffer[..count]),
        }
    };
    let length: usize = head
        .lines()
        .find_map(|line| {
            line.to_lowercase()
                .strip_prefix("content-length:")?
                .trim()
                .parse()
                .ok()
        })
        .unwrap_or(0);
    let mut body = bytes[head.len() + 4..].to_vec();
    while body.len() < length {
        let count = stream.read(&mut buffer).unwrap();
        body.extend_from_slice(&buffer[..count]);
    }
    let line = head.lines().next().unwrap().to_owned();
    let number = {
        let mut requests = behaviour.requests.lock().unwrap();
        requests.push(line.clone());
        requests.len()
    };
    let held = {
        let mut held = behaviour.held.lock().unwrap();
        held.take_if(|(beginning, _)| line.starts_with(*beginning))
    };
    if let Some((_, (arrived, release))) = held {
        arrived.send(()).unwrap();
        release.recv().unwrap();
    }
    let status = behaviour.status.load(Ordering::Relaxed);
    let (status, body) = match status {
        0 => behaviour.reply(&line, number, &body),
        status => (status, b"{}".to_vec()),
    };
    let head = format!(
        "HTTP/1.1 {status} X\r\nConnection: close\r\nContent-Type: application/json\r\n\
         Content-Length: {}\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(&[head.as_bytes(), &body].concat());
}

fn bench(server: &Server) -> Bench {
    Bench::with(|_, options| options.intervals_server = Some(server.address.clone()))
}

/// Connects the account and has the calendar mirrored, which is off until the rider says
/// so of it.
async fn connect(app: &App) {
    app.connect_intervals("i7", Secret::new(KEY)).await.unwrap();
    app.set_setting("sync.calendar", SettingValue::Bool(true))
        .await
        .unwrap();
}

/// The value of a setting as the page of the settings has it.
fn setting(app: &App, key: &str) -> SettingItem {
    let settings = app.settings().latest();
    settings
        .items
        .iter()
        .find(|item| item.key == key)
        .unwrap()
        .clone()
}

async fn until_in_sync(app: &App) {
    until(app, |state| {
        let is_settled = state.status == "in sync" || state.status.ends_with(" to settle");
        is_settled && state.waiting == 0 && !state.is_busy && state.last_sync.is_some()
    })
    .await;
}

/// Waits until the ride on show says this of its upload. The areas are published one
/// after the other, so the overview may be ahead of the ride.
async fn upload_says(app: &App, beginning: &str) {
    let mut review = app.review();
    let says = |ride: &coach_app_core::review::RideReview| {
        let text = ride.upload_text.as_deref();
        text.is_some_and(|text| text.starts_with(beginning))
    };
    let wait = review.until(|state| state.ride().is_some_and(|ride| says(ride)));
    let shown = tokio::time::timeout(Duration::from_secs(20), wait).await;
    assert!(
        shown.is_ok_and(|shown| shown.is_some()),
        "not {beginning:?} but {:?}",
        app.review()
            .latest()
            .ride()
            .map(|ride| ride.upload_text.clone())
    );
}

/// A short ride, saved.
async fn ride(bench: &Bench) -> Id<Ride> {
    bench.app.choose(RideChoice::Free).await.unwrap();
    bench.app.start_ride().await.unwrap();
    bench.ride_for(Duration::from_secs(40)).await;
    bench.app.act(RideAction::Save);
    bench.end().await.ride.unwrap()
}

#[tokio::test(start_paused = true)]
async fn an_account_is_tried_kept_apart_and_forgotten() {
    let server = Server::new();
    let bench = bench(&server);
    let app = &bench.app;
    assert_eq!(app.sync().latest().account, AccountState::NotConnected);
    assert_eq!(app.sync().latest().status, "not connected");
    for command in [Command::SyncNow, Command::PullProfile] {
        let failure = Failure::from(&app.dispatch(command).await.unwrap_err());
        assert_eq!(failure.kind, FailureKind::NotNow);
    }

    let file = app.store().data_dir().root().join("intervals-icu.json");
    server.says(401);
    let command = Command::ConnectIntervals {
        athlete_id: "i7".to_owned(),
        api_key: Secret::new(KEY),
    };
    assert!(!format!("{command:?}").contains(KEY));
    let failure = Failure::from(&app.dispatch(command.clone()).await.unwrap_err());
    assert_eq!(failure.kind, FailureKind::Unauthorised);
    assert!(!format!("{failure:?}").contains(KEY));
    assert!(!file.exists());
    let nonsense = app.connect_intervals("i 7", Secret::new("a b")).await;
    assert!(matches!(nonsense, Err(AppError::Account(_))));

    server.says(0);
    assert_eq!(app.dispatch(command).await.unwrap(), Answer::Done);
    // Nothing that is invented may get there.
    let invented = Failure::from(&app.fill_with_demo().await.unwrap_err());
    assert_eq!(invented.kind, FailureKind::NotNow);
    assert_eq!(app.sync().latest().account, AccountState::Connected);
    let mode = std::fs::metadata(&file).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    // Neither in the database nor in anything that is shown.
    for entry in std::fs::read_dir(file.parent().unwrap()).unwrap() {
        let path = entry.unwrap().path();
        if path.is_file() && path != file {
            let bytes = std::fs::read(&path).unwrap();
            let has_key = bytes.windows(KEY.len()).any(|w| w == KEY.as_bytes());
            assert!(!has_key, "{}", path.display());
        }
    }
    let everything = app.changed_since(&coach_app_core::wire::Revisions::new());
    let shown = serde_json::to_string(&everything).unwrap();
    assert!(!shown.contains(KEY) && !shown.contains("SECRET"));

    // Another run takes it up again, and puts permissions right.
    app.close().await;
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
    let mut again = options(&bench.root, &bench.sim, clock(TODAY));
    again.intervals_server = Some(server.address.clone());
    let app = App::attach(again).unwrap();
    assert_eq!(app.sync().latest().account, AccountState::Connected);
    let mode = std::fs::metadata(&file).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    app.disconnect_intervals().await.unwrap();
    assert!(!file.exists());
    assert_eq!(app.sync().latest().account, AccountState::NotConnected);
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn the_calendar_is_mirrored_as_it_changes() {
    let server = Server::new();
    let bench = bench(&server);
    let app = &bench.app;
    bench.set_rider(190).await;
    common::follow_example(app).await;
    assert_eq!(server.requests(""), 0);
    connect(app).await;
    until_in_sync(app).await;
    // The sessions from today on; those that are over are nobody's business.
    let sent = server.requests("POST /api/v1/athlete/i7/events");
    assert!((60..81).contains(&sent), "{sent}");
    assert!(
        app.sync()
            .latest()
            .last_sync
            .as_ref()
            .unwrap()
            .starts_with("today 17:3")
    );

    let session = app.calendar().latest().next.clone().unwrap().id;
    app.move_session(session, TODAY.tomorrow().unwrap())
        .await
        .unwrap();
    let mut sync = app.sync();
    sync.until(|state| state.waiting > 0 || state.is_busy)
        .await
        .unwrap();
    until_in_sync(app).await;
    assert_eq!(server.requests("PUT /api/v1/athlete/i7/events/"), 1);
    app.delete_session(session).await.unwrap();
    sync.until(|state| state.waiting > 0 || state.is_busy)
        .await
        .unwrap();
    until_in_sync(app).await;
    // Deleted here, it is deleted there, too, without a question.
    assert_eq!(server.requests("DELETE /api/v1/athlete/i7/events/"), 1);
    assert_eq!(server.requests("POST /api/v1/athlete/i7/events"), sent);

    // Unless it was changed there: then the rider says what becomes of it.
    let still = |s: &SyncOverview| of_kind(s, DifferenceKind::SessionStillThere).cloned();
    let other = app.calendar().latest().next.clone().unwrap();
    server.edit(&other.title, |event| event["name"] = "Mine".into());
    app.delete_session(other.id).await.unwrap();
    let shown = still(&*until(app, |s| still(s).is_some()).await).unwrap();
    assert!(
        shown.name == "Mine" && shown.there.text == "Still there, changed",
        "{shown:?}"
    );
    assert_eq!(labels(&shown), ["Delete it there too", "Leave it there"]);
    app.sync_now().await.unwrap();
    tokio::time::sleep(Duration::from_secs(60)).await;
    assert_eq!(server.requests("DELETE"), 1);
    app.settle_one(&*shown.id, &*shown.mark, DifferenceAction::TakeTheirs)
        .await
        .unwrap();
    assert!(still(&app.sync().latest()).is_none());

    // One that is skipped stays there.
    let skipped = app.calendar().latest().next.clone().unwrap();
    app.skip_session(skipped.id).await.unwrap();
    app.sync_now().await.unwrap();
    tokio::time::sleep(Duration::from_secs(60)).await;
    assert_eq!(server.requests("DELETE"), 1);
    server.edit(&skipped.title, |_| {});

    // A plan goes with its sessions, but for those that were changed there: told in one.
    let mut count = 0;
    for event in server.behaviour.events.lock().unwrap().iter_mut() {
        if event["name"] != "Mine" && event["name"] != skipped.title.as_str() && count < 5 {
            event["description"] = "- 3x20m 95%".into();
            count += 1;
        }
    }
    assert_eq!(count, 5);
    let plan = app.plan().latest().plans[0].id;
    app.delete_plan(plan).await.unwrap();
    let shown = still(&*until(app, |s| still(s).is_some()).await).unwrap();
    assert!(
        shown.name == "5 sessions" && shown.there.text == "Still there, some changed",
        "{shown:?}"
    );
    until(app, |s| s.waiting == 0 && !s.is_busy).await;
    let deleted = server.requests("DELETE");
    assert!(deleted > 50, "{deleted}");
    app.settle_one(&*shown.id, &*shown.mark, DifferenceAction::TakeTheirs)
        .await
        .unwrap();
    app.sync_now().await.unwrap();
    tokio::time::sleep(Duration::from_secs(60)).await;
    assert!(still(&app.sync().latest()).is_none());
    assert_eq!(server.requests("DELETE"), deleted);
    common::follow_example(app).await;
    until(app, |s| s.waiting > 0 || s.is_busy).await;
    until_in_sync(app).await;

    // Switched off, nothing more goes there.
    let off = SettingValue::Bool(false);
    app.set_setting("sync.calendar", off).await.unwrap();
    let other = app.calendar().latest().next.clone().unwrap().id;
    app.skip_session(other).await.unwrap();
    app.restore_session(other).await.unwrap();
    app.move_session(other, TODAY).await.unwrap();
    tokio::time::sleep(Duration::from_secs(60)).await;
    assert_eq!(server.requests("PUT"), 1);
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn connecting_an_account_writes_nothing_until_mirroring_is_on() {
    let server = Server::new();
    let bench = bench(&server);
    let app = &bench.app;
    bench.set_rider(190).await;
    common::follow_example(app).await;
    bench.connect().await;
    assert_eq!(app.sync().latest().question, None);
    // An account is connected, and nothing is written before he has answered: neither the
    // plan nor a ride.
    let writes = || ["POST", "PUT", "DELETE"].map(|method| server.requests(method));
    app.connect_intervals("i7", Secret::new(KEY)).await.unwrap();
    let state = app.sync().latest();
    let question = state.question.clone().unwrap();
    let count = state.would_mirror.unwrap();
    assert!(
        question.text.starts_with(&format!(
            "Send {count} planned sessions to your intervals.icu"
        )),
        "{question:?}"
    );
    assert_eq!(question.no, "Not the sessions");
    let told: Vec<_> = question
        .offers
        .iter()
        .map(|offer| (&*offer.label, offer.is_advised))
        .collect();
    assert_eq!(told, [("Send them", false), ("Not the sessions", true)]);
    let answer = serde_json::to_value(&question.offers[1].command).unwrap();
    assert_eq!(answer["set_setting"]["value"], false);
    assert!(
        question
            .rides
            .contains("After you answer, rides are sent automatically")
    );
    let review = || app.review().latest().ride().cloned().unwrap();
    let before = ride(&bench).await;
    assert!(review().asks_to_upload);
    tokio::time::sleep(Duration::from_secs(4000)).await;
    assert_eq!(writes(), [0; 3]);
    assert!(setting(app, "sync.rides").unavailable.is_some());
    // The question is still there in another run of the app.
    app.close().await;
    let mut again = options(&bench.root, &bench.sim, clock(TODAY));
    again.intervals_server = Some(server.address.clone());
    let bench = Bench {
        app: App::attach(again).unwrap(),
        ..bench
    };
    let app = &bench.app;
    assert_eq!(app.sync().latest().question, Some(question));
    // It finds its devices again by itself.
    let mut devices = app.devices();
    let connected = |state: &coach_app_core::devices::DevicesState| {
        let connected = coach_app_core::devices::Connection::Connected;
        state
            .remembered
            .iter()
            .all(|card| card.connection == connected)
    };
    devices.until(connected).await.unwrap();

    // No: the calendar stays here, and his rides go there from now on.
    let no = SettingValue::Bool(false);
    app.set_setting("sync.calendar", no).await.unwrap();
    assert_eq!(app.sync().latest().question, None);
    let rides = setting(app, "sync.rides");
    assert_eq!(
        (rides.value, rides.unavailable),
        (SettingValue::Text("always".to_owned()), None)
    );
    ride(&bench).await;
    let uploads = "POST /api/v1/athlete/i7/activities";
    until(app, |s| {
        s.waiting == 0 && !s.is_busy && server.requests(uploads) == 1
    })
    .await;
    tokio::time::sleep(Duration::from_secs(4000)).await;
    assert_eq!(writes(), [1, 0, 0]);
    // About the one from before he is still asked.
    app.open_ride(before).await.unwrap();
    assert!(app.review().latest().ride().unwrap().asks_to_upload);
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_ride_goes_there_when_the_rider_says_so() {
    let server = Server::new();
    let bench = bench(&server);
    let app = &bench.app;
    bench.set_rider(190).await;
    bench.connect().await;
    let review = || app.review().latest().ride().cloned().unwrap();
    // Without an account nobody is asked.
    ride(&bench).await;
    assert!(!review().asks_to_upload && review().upload_text.is_none());
    assert!(
        review()
            .saved_text
            .starts_with("Saved on this computer · 17:3")
    );
    connect(app).await;
    assert!(review().asks_to_upload);

    // Yes.
    let id = review().id;
    app.answer_upload(id, true).await.unwrap();
    assert!(!review().asks_to_upload);
    let text = review().upload_text.clone().unwrap();
    assert_eq!(text, "Waiting to be sent to intervals.icu");
    assert_eq!(review().upload_page, None);
    let mut shown = app.review();
    let sent = shown.until(|state| {
        state
            .ride()
            .is_some_and(|ride| matches!(ride.upload, Transfer::Sent { .. }))
    });
    assert!(sent.await.is_some());
    let text = review().upload_text.clone().unwrap();
    assert!(
        text.starts_with("Uploaded to intervals.icu · 17:3"),
        "{text}"
    );
    assert_eq!(server.requests("POST /api/v1/athlete/i7/activities"), 1);
    let page = review().upload_page.clone();
    assert_eq!(
        page.as_deref(),
        Some("https://intervals.icu/activities/i99")
    );

    // No, of one ride, once he wants to be asked.
    let ask = SettingValue::Text("ask".to_owned());
    app.set_setting(UPLOAD_RIDES.spec.key, ask).await.unwrap();
    let id = ride(&bench).await;
    assert!(review().asks_to_upload);
    app.answer_upload(id, false).await.unwrap();
    assert!(!review().asks_to_upload && review().upload == Transfer::NotSent);

    // Always, which is the default.
    app.reset_setting(UPLOAD_RIDES.spec.key).await.unwrap();
    ride(&bench).await;
    assert!(!review().asks_to_upload);
    until_in_sync(app).await;
    assert_eq!(server.requests("POST /api/v1/athlete/i7/activities"), 2);
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn what_cannot_be_sent_waits_or_is_refused_and_says_why() {
    let server = Server::new();
    let bench = bench(&server);
    let app = &bench.app;
    bench.set_rider(190).await;
    bench.connect().await;
    connect(app).await;
    let mut sync = app.sync();

    // The key is no longer accepted: nothing is tried again by itself.
    server.says(401);
    let id = ride(&bench).await;
    let state = sync
        .until(|s| s.account == AccountState::KeyRefused && s.waiting == 1 && !s.is_busy)
        .await
        .unwrap();
    assert_eq!(
        (state.waiting, &*state.status),
        (1, "the key is no longer accepted")
    );
    upload_says(
        app,
        "Waiting to be sent to intervals.icu: the key is no longer",
    )
    .await;
    // That is said of it before it has been tried.
    tokio::time::sleep(Duration::from_secs(60)).await;
    let tried = server.requests("");
    tokio::time::sleep(Duration::from_secs(3600)).await;
    assert_eq!(server.requests(""), tried);

    // Refused for good.
    server.says(422);
    app.sync_now().await.unwrap();
    let state = sync.until(|s| s.refused == 1 && !s.is_busy).await.unwrap();
    assert_eq!((state.waiting, &*state.status), (0, "1 refused"));
    upload_says(app, "Refused by intervals.icu: ").await;
    app.close().await;

    // No connection at all: a port where nobody listens.
    let mut again = options(&bench.root, &bench.sim, clock(TODAY));
    let nobody = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", nobody.local_addr().unwrap());
    drop(nobody);
    again.intervals_server = Some(address);
    let app = App::attach(again).unwrap();
    app.open_ride(id).await.unwrap();
    app.answer_upload(id, true).await.unwrap();
    let mut sync = app.sync();
    let state = sync
        .until(|s| s.problem.is_some() && !s.is_busy)
        .await
        .unwrap();
    assert_eq!(state.status, "1 waiting for a connection");
    upload_says(&app, "Offline").await;
    let failure = Failure::from(&app.dispatch(Command::PullProfile).await.unwrap_err());
    assert_eq!(failure.kind, FailureKind::Offline);
    app.close().await;
}

/// A test that forgets to name a stand-in, with an account on its data: intervals.icu
/// itself is not asked, and the app says that it cannot be reached.
#[tokio::test(start_paused = true)]
async fn an_account_and_no_stand_in_asks_nobody_and_says_so() {
    // Else this test would ask intervals.icu itself.
    assert!(coach_sync::net::is_loopback_only());
    let server = Server::new();
    let bench = bench(&server);
    connect(&bench.app).await;
    bench.app.close().await;

    let mut again = options(&bench.root, &bench.sim, clock(TODAY));
    again.intervals_server = None;
    let app = App::attach(again).unwrap();
    // Something to send, so that there is something to ask about.
    common::follow_example(&app).await;
    app.sync_now().await.unwrap();
    let mut sync = app.sync();
    let tried = sync.until(|s| s.problem.is_some() && !s.is_busy);
    // By the test's own clock: a problem that never comes fails, and does not hang.
    let state = tokio::time::timeout(Duration::from_secs(3600), tried)
        .await
        .unwrap()
        .unwrap();
    assert!(
        state.status.ends_with("waiting for a connection"),
        "{}",
        state.status
    );
    let failure = Failure::from(&app.dispatch(Command::PullProfile).await.unwrap_err());
    assert_eq!(failure.kind, FailureKind::Offline);
    assert_eq!(
        failure.message,
        "intervals.icu cannot be reached: are you online?"
    );
    app.close().await;
}

/// How each of these rides is told: the row's words and the sentence on the ride's page.
async fn told_of(app: &App, rides: &[Id<Ride>]) -> Vec<(String, String)> {
    let mut told = Vec::new();
    for id in rides {
        app.open_ride(*id).await.unwrap();
        let ride = app.review().latest().ride().cloned().unwrap();
        let sentence = ride.upload_text.clone().unwrap_or_default();
        told.push((ride.services[0].state_text.clone(), sentence));
    }
    told
}

async fn until_all_are_there(app: &App, rides: &[Id<Ride>]) {
    // A limit is waited for for a quarter of an hour.
    tokio::time::sleep(Duration::from_secs(1000)).await;
    until(app, |s| {
        s.waiting == 0 && !s.is_busy && s.last_sync.is_some()
    })
    .await;
    for (row, sentence) in told_of(app, rides).await {
        assert_eq!(row, "Sent");
        assert!(sentence.starts_with("Uploaded to"), "{sentence}");
    }
    assert_eq!(app.sync().latest().problem_text, None);
}

/// A run ends at the first ride, or the third, that it meets something for that holds for all.
/// Each ride that waits says it, tried or not, as Settings does; and none once it is over.
async fn is_said_of_every_ride(
    status: u32,
    count: usize,
    settings: &str,
    row: &str,
    sentence: &str,
) {
    let server = Server::new();
    let bench = bench(&server);
    let app = &bench.app;
    bench.set_rider(190).await;
    bench.connect().await;
    app.connect_intervals("i7", Secret::new(KEY)).await.unwrap();
    until(app, |s| s.compared_unix_ms.is_some() && !s.is_busy).await;
    let mut rides = Vec::new();
    for _ in 0..count {
        rides.push(ride(&bench).await);
    }
    server.says(status);
    // All in one run, if the computer is not too busy for that.
    for id in &rides {
        app.answer_upload(*id, true).await.unwrap();
    }
    let state = until(app, |s| s.problem.is_some() && !s.is_busy).await;
    assert_eq!(state.problem_text.as_deref(), Some(settings));
    let expected = vec![(row.to_owned(), sentence.to_owned()); count];
    assert_eq!(told_of(app, &rides).await, expected);

    server.says(0);
    if status == 401 {
        // Another key: none says the old one is refused, though nothing has gone yet.
        let (asked, let_go) = server.hold("GET /api/v1/athlete/i7/activities");
        app.connect_intervals("i7", Secret::new("another-key"))
            .await
            .unwrap();
        asked.await.unwrap();
        let waits = (
            "Sending…".to_owned(),
            "Waiting to be sent to intervals.icu".to_owned(),
        );
        assert_eq!(told_of(app, &rides).await, [waits.clone(), waits]);
        assert_eq!(app.sync().latest().account, AccountState::Connected);
        assert_eq!(app.sync().latest().problem_text, None);
        let_go.send(()).unwrap();
    }
    until_all_are_there(app, &rides).await;
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_key_that_is_refused_is_said_of_every_ride() {
    is_said_of_every_ride(
        401,
        2,
        "The key is no longer accepted.",
        "Key no longer accepted",
        "Waiting to be sent to intervals.icu: the key is no longer accepted",
    )
    .await;
}

#[tokio::test(start_paused = true)]
async fn the_limit_of_intervals_icu_is_said_of_every_ride() {
    is_said_of_every_ride(
        429,
        2,
        "Too many requests.",
        "Limit reached: sent later",
        "Waiting to be sent to intervals.icu, tried again later: too many requests",
    )
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_fault_of_intervals_icu_is_said_of_every_ride() {
    is_said_of_every_ride(
        503,
        4,
        "The server has a fault.",
        "Sent later",
        "Waiting to be sent to intervals.icu, tried again later: the server has a fault",
    )
    .await;
}

/// Without a connection, from the start of the app on; then there is one.
#[tokio::test(start_paused = true)]
async fn without_a_connection_to_intervals_icu_every_ride_that_waits_says_so() {
    let server = Server::new();
    let bench = bench(&server);
    bench.set_rider(190).await;
    bench.connect().await;
    let connected = bench.app.connect_intervals("i7", Secret::new(KEY));
    connected.await.unwrap();
    let rides = [ride(&bench).await, ride(&bench).await];
    bench.app.close().await;
    let mut door = Door::shut();
    let mut again = options(&bench.root, &bench.sim, clock(TODAY));
    again.intervals_server = Some(door.address.clone());
    let app = &App::attach(again).unwrap();
    for id in &rides {
        app.answer_upload(*id, true).await.unwrap();
    }
    let state = until(app, |s| s.problem.is_some() && !s.is_busy).await;
    assert_eq!(state.status, "2 waiting for a connection");
    let offline = (
        "Offline: sent later".to_owned(),
        "Offline: the ride is sent later".to_owned(),
    );
    assert_eq!(told_of(app, &rides).await, [offline.clone(), offline]);

    door.open(&server.address);
    until_all_are_there(app, &rides).await;
    app.close().await;
}

/// What was refused of a ride itself stays said of it, whatever keeps the others.
#[tokio::test(start_paused = true)]
async fn a_ride_that_intervals_icu_refused_keeps_its_own_words() {
    let server = Server::new();
    let bench = bench(&server);
    let app = &bench.app;
    bench.set_rider(190).await;
    bench.connect().await;
    app.connect_intervals("i7", Secret::new(KEY)).await.unwrap();
    let rides = [ride(&bench).await, ride(&bench).await];
    server.says(422);
    app.answer_upload(rides[0], true).await.unwrap();
    until(app, |s| s.refused == 1 && !s.is_busy).await;
    let own = told_of(app, &rides[..1]).await;
    assert!(own[0].0.starts_with("Refused: "), "{own:?}");
    server.says(401);
    app.answer_upload(rides[1], true).await.unwrap();
    until(app, |s| s.account == AccountState::KeyRefused && !s.is_busy).await;
    let told = told_of(app, &rides).await;
    assert_eq!(told[0], own[0]);
    assert_eq!(told[1].0, "Key no longer accepted");
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn the_profile_there_is_only_a_proposal_here() {
    let server = Server::new();
    let bench = bench(&server);
    let app = &bench.app;
    bench.set_rider(190).await;
    connect(app).await;
    let made = app.pull_profile().await.unwrap().unwrap();
    assert_eq!(made.status, ProposalStatus::Pending);
    let shown = app.proposals().latest();
    let card = &shown.pending[0];
    assert_eq!(card.source, Source::Sync);
    assert_eq!(
        card.changes,
        ["FTP 190 → 200 W", "Maximum heart rate 191 bpm"]
    );
    let ftp = || bench.rider_value(ProfileField::Ftp);
    assert_eq!(ftp(), Some(ProfileValue::Ftp(190)));
    // Asked again, the first one is out of date.
    let again = app.pull_profile().await.unwrap().unwrap();
    assert_eq!(app.proposals().latest().pending.len(), 1);
    app.accept(again.id).await.unwrap();
    assert_eq!(ftp(), Some(ProfileValue::Ftp(200)));
    assert_eq!(app.pull_profile().await.unwrap(), None);
    app.undo(again.id).await.unwrap();
    assert_eq!(ftp(), Some(ProfileValue::Ftp(190)));
    app.close().await;
}

/// A figure that waits for the rider stays, whoever else says another one.
#[tokio::test(start_paused = true)]
async fn the_figures_there_close_no_figure_of_another_source_that_waits() {
    let server = Server::new();
    let bench = bench(&server);
    let app = &bench.app;
    bench.set_rider(190).await;
    connect(app).await;
    let measured = app
        .propose_as_coach(Draft {
            changes: vec![Change::SetProfile(ProfileEntry {
                from: TODAY,
                value: ProfileValue::MaxHeartRate(193),
                note: "coach".to_owned(),
            })],
            reason: "You held 193 bpm.".to_owned(),
            evidence: Vec::new(),
            about: None,
            expires_at: None,
        })
        .await
        .unwrap();
    let there = app.pull_profile().await.unwrap().unwrap();
    let waiting = || {
        let shown = app.proposals().latest();
        let mut ids: Vec<_> = shown.pending.iter().map(|card| card.id).collect();
        ids.sort();
        ids
    };
    let mut both = vec![measured.id, there.id];
    both.sort();
    assert_eq!(waiting(), both);
    // Each is answered on its own.
    app.accept(there.id).await.unwrap();
    assert_eq!(waiting(), [measured.id]);
    app.decline(measured.id, "").await.unwrap();
    assert_eq!(waiting(), []);
    app.close().await;
}

/// The button on the rider's page: offered with an account only, says so while the figures are
/// read, and says when nothing differs. What it brings is a proposal and nothing else.
#[tokio::test(start_paused = true)]
async fn the_figures_are_taken_at_a_press_and_nothing_differing_is_said() {
    let server = Server::new();
    let bench = bench(&server);
    let app = &bench.app;
    bench.set_rider(200).await;
    let value = ProfileValue::MaxHeartRate(191);
    app.set_figure(value, None).await.unwrap();
    let weight = ProfileValue::Weight(60.0);
    app.set_figure(weight, None).await.unwrap();
    assert_eq!(app.sync().latest().take_profile, None, "no account");
    connect(app).await;
    until(app, |s| s.compared_unix_ms.is_some() && !s.is_busy).await;
    let offer = app.sync().latest().take_profile.clone().unwrap();
    assert_eq!(
        (&*offer.label, offer.refused_text.as_deref()),
        ("Take from intervals.icu", None)
    );
    let (asked, let_go) = server.hold("GET /api/v1/athlete/i7 ");
    let pulling = app.pull_profile();
    asked.await.unwrap();
    app.close_plan().await.unwrap();
    let busy = app.sync().latest().take_profile.clone().unwrap();
    assert_eq!(
        (&*busy.label, busy.refused_text.is_some()),
        ("Reading intervals.icu…", true)
    );
    let_go.send(()).unwrap();
    assert_eq!(pulling.await.unwrap(), None);
    let said = |app: &App| {
        let notices = app.notices().latest();
        let texts: Vec<String> = notices.notices.iter().map(|n| n.text.clone()).collect();
        texts
    };
    assert_eq!(said(app), ["No figure differs at intervals.icu."]);
    assert_eq!(app.sync().latest().take_profile.clone().unwrap(), offer);
    // Another press that finds something takes the sentence back.
    bench.set_rider(190).await;
    app.pull_profile().await.unwrap().unwrap();
    assert_eq!(said(app), [""; 0]);
    server.says(401);
    let refused = Failure::from(&app.dispatch(Command::PullProfile).await.unwrap_err());
    assert_eq!(refused.kind, FailureKind::Unauthorised, "{refused:?}");
    app.close_plan().await.unwrap();
    assert_eq!(
        app.sync()
            .latest()
            .take_profile
            .as_ref()
            .unwrap()
            .refused_text,
        None,
        "it can be pressed again"
    );
    app.close().await;
}

/// The owner's rule: the app is the source of truth for the profile, and it is read there
/// only when the rider asks. A comparison lists none of the figures, proposes none, and does
/// not read them.
#[tokio::test(start_paused = true)]
async fn a_comparison_neither_reads_nor_shows_the_figures_there() {
    let server = Server::new();
    let bench = bench(&server);
    let app = &bench.app;
    bench.set_rider(190).await;
    connect(app).await;
    until(app, |s| s.compared_unix_ms.is_some() && !s.is_busy).await;
    let read = || server.requests("GET /api/v1/athlete/i7 ");
    let at_connecting = read();
    app.sync_now().await.unwrap();
    until(app, |s| !s.is_busy).await;
    tokio::time::sleep(Duration::from_secs(4000)).await;
    assert_eq!(read(), at_connecting);
    let state = app.sync().latest();
    let ids: Vec<&str> = state.differences.iter().map(|d| &*d.id).collect();
    assert_eq!(ids, Vec::<&str>::new());
    assert_eq!(app.proposals().latest().pending.len(), 0);
    app.close().await;
}

/// What a row says: the name, its day, what happened, and the two sides.
fn row(d: &SyncDifference) -> [&str; 5] {
    let day = d.day_text.as_deref().unwrap_or_default();
    [&d.name, day, &d.what_text, &d.here.text, &d.there.text]
}

/// The answers of a row, that which keeps ours first.
fn offers(d: &SyncDifference) -> impl Iterator<Item = &Offer> {
    [&d.here, &d.there].into_iter().map(|side| &side.offer)
}

fn labels(d: &SyncDifference) -> Vec<&str> {
    offers(d).map(|offer| &*offer.label).collect()
}

fn labels_of_two(d: &SyncDifference) -> [&str; 2] {
    let labels = labels(d);
    [labels[0], labels[1]]
}

/// What is said under each side.
fn captions(d: &SyncDifference) -> [&str; 2] {
    [&d.here, &d.there].map(|side| &*side.caption)
}

/// Waits for an overview like this, for a while.
async fn until(app: &App, is_wanted: impl Fn(&SyncOverview) -> bool) -> Arc<SyncOverview> {
    let mut sync = app.sync();
    let wait = tokio::time::timeout(Duration::from_secs(600), sync.until(is_wanted));
    match wait.await {
        Ok(state) => state.unwrap(),
        Err(_) => panic!("{:?}", app.sync().latest()),
    }
}

/// The rider with the figures that the server has.
async fn same_rider(bench: &Bench) {
    bench.set_rider(200).await;
    let value = ProfileValue::MaxHeartRate(191);
    bench.app.set_figure(value, None).await.unwrap();
}

fn of_kind(state: &SyncOverview, kind: DifferenceKind) -> Option<&SyncDifference> {
    state.differences.iter().find(|d| d.kind == kind)
}

#[tokio::test(start_paused = true)]
async fn a_session_changed_there_is_told_and_becomes_a_proposal() {
    let server = Server::new();
    let bench = bench(&server);
    let app = &bench.app;
    same_rider(&bench).await;
    common::follow_example(app).await;
    connect(app).await;
    until_in_sync(app).await;
    let next = || app.calendar().latest().next.clone().unwrap();
    let ours = next();
    let is_changed = |s: &SyncOverview| of_kind(s, DifferenceKind::SessionChanged).is_some();

    server.edit(&ours.title, |event| {
        event["start_date_local"] = "2026-12-23T00:00:00".into();
        event["name"] = "Moved by hand".into();
    });
    app.sync_now().await.unwrap();
    let state = until(app, is_changed).await;
    let shown = of_kind(&state, DifferenceKind::SessionChanged)
        .unwrap()
        .clone();
    assert_eq!(
        row(&shown),
        [
            ours.title.as_str(),
            "Tue 22 Dec",
            "moved and renamed there",
            &format!("Tue 22 Dec, {}", ours.title),
            "Wed 23 Dec, Moved by hand",
        ]
    );
    assert_eq!(
        labels(&shown),
        ["Keep mine and send it again", "Take it over"]
    );
    assert_eq!(shown.session, Some(ours.id));
    assert_eq!(
        shown.session_text.as_deref(),
        Some("Differs from intervals.icu: moved and renamed there.")
    );
    assert_eq!(app.sync().latest().state_text, "1 to settle");
    assert_eq!(app.sync().latest().account_text, "Connected");
    assert_eq!(next().title, ours.title);

    // Settled it is taken over at once: no proposal waits.
    let take = Command::SettleDifferences {
        answers: vec![DifferenceAnswer {
            id: shown.id.clone(),
            mark: shown.mark.clone(),
            action: DifferenceAction::TakeTheirs,
        }],
    };
    let workout = || {
        let read = app.store().read(|reader| reader.get(ours.id));
        read.unwrap().data.workout.unwrap()
    };
    // Taken over, it keeps its workout and which one that is.
    let held = workout();
    assert!(held.origin.is_some());
    let Answer::Settled(results) = app.dispatch(take.clone()).await.unwrap() else {
        panic!("no results");
    };
    assert_eq!(results[0].refused_text, None);
    assert!(app.proposals().latest().pending.is_empty());
    assert_eq!(workout(), held);
    assert_eq!(next().title, "Moved by hand");
    assert_eq!(next().date, TODAY.tomorrow().unwrap());
    let Answer::Settled(again) = app.dispatch(take).await.unwrap() else {
        panic!("no results");
    };
    assert_eq!(
        again[0].refused_text.as_deref(),
        Some("This difference is not there any more.")
    );
    let is_settled =
        |s: &SyncOverview| s.differences.is_empty() && s.status == "in sync" && !s.is_busy;
    until(app, is_settled).await;
    app.sync_now().await.unwrap();
    tokio::time::sleep(Duration::from_secs(10)).await;
    until(app, is_settled).await;

    // Deleted there, and kept.
    let sent = server.requests("POST");
    server
        .behaviour
        .events
        .lock()
        .unwrap()
        .retain(|e| e["name"] != "Moved by hand");
    app.sync_now().await.unwrap();
    let state = until(app, |s| {
        of_kind(s, DifferenceKind::SessionDeleted).is_some()
    })
    .await;
    let shown = of_kind(&state, DifferenceKind::SessionDeleted).unwrap();
    assert_eq!(
        row(shown),
        [
            "Moved by hand",
            "Wed 23 Dec",
            "deleted there",
            "Wed 23 Dec",
            "Deleted",
        ]
    );
    assert_eq!(
        labels(shown),
        ["Keep it and send it again", "Delete it here too"]
    );
    // Nothing is replaced or deleted there by either.
    assert_eq!(captions(shown), ["", "deletes it here"]);
    assert_eq!(server.requests("POST"), sent);
    app.settle_one(&*shown.id, &*shown.mark, DifferenceAction::KeepMine)
        .await
        .unwrap();
    until(app, is_settled).await;
    server.edit("Moved by hand", |_| {});
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn what_was_changed_on_both_sides_is_not_replaced_unasked() {
    let server = Server::new();
    let bench = bench(&server);
    let app = &bench.app;
    same_rider(&bench).await;
    common::follow_example(app).await;
    connect(app).await;
    until_in_sync(app).await;
    let ours = app.calendar().latest().next.clone().unwrap();
    server.edit(&ours.title, |event| {
        event["start_date_local"] = "2026-12-24T00:00:00".into();
    });
    app.move_session(ours.id, TODAY.tomorrow().unwrap())
        .await
        .unwrap();
    let both = |s: &SyncOverview| of_kind(s, DifferenceKind::SessionChangedBoth).cloned();
    let shown = both(&*until(app, |s| both(s).is_some() && !s.is_busy).await).unwrap();
    assert_eq!(
        row(&shown),
        [
            ours.title.as_str(),
            "Wed 23 Dec",
            "changed on both sides",
            "Wed 23 Dec",
            "Thu 24 Dec",
        ]
    );
    assert_eq!(
        labels(&shown),
        ["Keep mine and send it again", "Take theirs"]
    );
    assert_eq!(captions(&shown), ["replaces theirs", ""]);
    assert_eq!(shown.here.effect, DifferenceEffect::ReplacesThere);
    // However long it takes, and also for another run of the app.
    app.sync_now().await.unwrap();
    tokio::time::sleep(Duration::from_secs(7200)).await;
    assert_eq!(server.requests("PUT"), 0);
    app.close().await;
    // Closed, it leaves the rest to the next one, though it is still held here.
    let closed = server.requests("");
    app.move_session(ours.id, TODAY.tomorrow().unwrap())
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_secs(7200)).await;
    assert_eq!(server.requests(""), closed);
    let mut again = options(&bench.root, &bench.sim, clock(TODAY));
    again.intervals_server = Some(server.address.clone());
    let app = &App::attach(again).unwrap();
    let shown = both(&*until(app, |s| both(s).is_some() && !s.is_busy).await).unwrap();
    assert_eq!(server.requests("PUT"), 0);

    app.settle_one(&*shown.id, &*shown.mark, DifferenceAction::KeepMine)
        .await
        .unwrap();
    until(app, |s| {
        s.differences.is_empty() && s.waiting == 0 && server.requests("PUT") == 1
    })
    .await;
    server.edit(&ours.title, |event| {
        let date = event["start_date_local"].as_str().unwrap();
        assert!(date.starts_with("2026-12-23"), "{date}");
    });
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn nothing_of_one_account_reaches_another() {
    let server = Server::new();
    let bench = bench(&server);
    let app = &bench.app;
    bench.set_rider(190).await;
    bench.connect().await;
    common::follow_example(app).await;
    connect(app).await;
    until_in_sync(app).await;
    let review = || app.review().latest().ride().cloned().unwrap();
    // One ride is there; another, and a session, wait for the server to come back.
    let sent = ride(&bench).await;
    app.answer_upload(sent, true).await.unwrap();
    until(app, |s| {
        s.waiting == 0 && server.requests("POST /api/v1/athlete/i7/activities") == 1
    })
    .await;
    app.pull_profile().await.unwrap().unwrap();
    server.says(503);
    let waiting = ride(&bench).await;
    app.answer_upload(waiting, true).await.unwrap();
    let next = app.calendar().latest().next.clone().unwrap().id;
    app.move_session(next, TODAY.tomorrow().unwrap())
        .await
        .unwrap();
    until(app, |s| s.waiting > 0 && s.problem.is_some() && !s.is_busy).await;

    // Another one, as somebody types it who does not know what the platform calls him.
    server.says(0);
    app.connect_intervals("i8", Secret::new(KEY)).await.unwrap();
    until(app, |s| s.compared_unix_ms.is_some() && !s.is_busy).await;
    app.sync_now().await.unwrap();
    tokio::time::sleep(Duration::from_secs(4000)).await;
    let state = app.sync().latest();
    assert_eq!(
        (state.waiting, state.refused, &state.last_sync),
        (0, 0, &None)
    );
    for id in [sent, waiting] {
        app.open_ride(id).await.unwrap();
        assert_eq!(review().upload, Transfer::NotSent);
        assert_eq!(
            (review().upload_text.clone(), review().upload_page.clone()),
            (None, None)
        );
        assert!(review().asks_to_upload);
    }
    for writing in ["POST", "PUT", "DELETE"] {
        assert_eq!(server.requests(&format!("{writing} /api/v1/athlete/i8")), 0);
    }
    // What the first one's profile said is not proposed for the second any more.
    let proposals = app.proposals().latest();
    assert!(proposals.pending.is_empty());
    let because = proposals.recent[0].closed_because.as_deref();
    assert_eq!(because, Some("its account is no longer connected"));

    // Without an account there is nothing either.
    app.disconnect_intervals().await.unwrap();
    assert_eq!(app.sync().latest().waiting, 0);
    assert!(review().upload_text.is_none() && !review().asks_to_upload);

    // The first comes back, with everything off again: what waited for him does not go out
    // because of that. The rider is asked about the ride once more.
    let before = server.requests("POST");
    app.connect_intervals("i7", Secret::new(KEY)).await.unwrap();
    app.sync_now().await.unwrap();
    tokio::time::sleep(Duration::from_secs(4000)).await;
    assert_eq!(server.requests("POST"), before);
    assert_eq!(app.sync().latest().waiting, 0);
    assert!(review().asks_to_upload && review().upload_text.is_none());
    // What is there is known, and is not sent a second time.
    app.open_ride(sent).await.unwrap();
    assert!(review().upload_page.is_some() && !review().asks_to_upload);
    let entries = server.requests("POST /api/v1/athlete/i7/events");
    app.set_setting("sync.calendar", SettingValue::Bool(true))
        .await
        .unwrap();
    until_in_sync(app).await;
    assert_eq!(server.requests("POST /api/v1/athlete/i7/events"), entries);
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn rides_there_are_told_without_changing_anything() {
    // A ride that another recorder has sent there.
    let elsewhere = Bench::ready().await;
    let there = ride(&elsewhere).await;
    let path = elsewhere.app.fit_file(there).await.unwrap();
    let file = std::fs::read(path).unwrap();
    elsewhere.app.close().await;

    let server = Server::new();
    *server.behaviour.file.lock().unwrap() = file;
    *server.behaviour.activities.lock().unwrap() = vec![
        json!({"id": "i55", "start_date_local": "2026-12-22T17:30:00", "type": "Ride",
            "name": "Evening ride", "elapsed_time": 2700}),
        json!({"id": "i56", "start_date_local": "2026-12-20T09:00:00", "type": "Run",
            "name": "A run"}),
        json!({"id": "1", "start_date_local": "2026-12-19T09:00:00", "source": "STRAVA",
            "_note": "STRAVA activities are not available via the API"}),
        json!({"id": "i57", "start_date_local": "2026-12-18T09:00:00", "type": "Ride",
            "name": "Deleted here", "external_id": "coach-ride-1"}),
    ];
    let bench = bench(&server);
    let app = &bench.app;
    bench.set_rider(190).await;
    // Not mirrored: looking only reads.
    app.connect_intervals("i7", Secret::new(KEY)).await.unwrap();
    let state = until(app, |s| s.compared_unix_ms.is_some()).await;
    let rows: Vec<[&str; 5]> = state.differences.iter().map(row).collect();
    assert_eq!(
        rows,
        [[
            "Evening ride",
            "Tue 22 Dec, 17:30",
            "only there",
            "Not here",
            "45 min"
        ]]
    );
    let offered: Vec<[&str; 2]> = state.differences.iter().map(labels_of_two).collect();
    assert_eq!(offered, [["Leave it", "Take it in"]]);
    // What cannot be read is told, and is nothing to settle.
    assert_eq!(
        state.held_back_text.as_deref(),
        Some("1 recent ride cannot be read from there (e.g. from Strava). Import its file.")
    );
    assert_eq!(state.state_text, "1 to settle");
    assert_eq!(
        state.differences_text.as_deref(),
        Some("1 difference with intervals.icu")
    );
    assert!(app.proposals().latest().pending.is_empty());

    let settle = |id: &str| {
        let mark = mark_of(app, id);
        app.settle_one(id, mark, DifferenceAction::TakeTheirs)
    };
    settle("ride:i55").await.unwrap();
    assert!(of_kind(&app.sync().latest(), DifferenceKind::Ride).is_none());
    let today = app.calendar().latest().day(TODAY).unwrap().clone();
    let id = today.cards[0].ride.unwrap();
    app.open_ride(id).await.unwrap();
    let review = app.review().latest().ride().cloned().unwrap();
    assert!(!review.asks_to_upload);
    assert_eq!(
        review.upload_text.as_deref(),
        Some("Taken in from intervals.icu")
    );
    assert_eq!(
        review.upload_page.as_deref(),
        Some("https://intervals.icu/activities/i55")
    );
    for writing in ["POST", "PUT", "DELETE"] {
        assert_eq!(server.requests(writing), 0);
    }
    // Every hour again, and no oftener.
    let looked = server.requests("GET");
    tokio::time::sleep(Duration::from_secs(3000)).await;
    assert_eq!(server.requests("GET"), looked);
    tokio::time::sleep(Duration::from_secs(1200)).await;
    assert!(server.requests("GET") > looked);
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn turning_the_mirror_on_and_off_counts_at_once() {
    let server = Server::new();
    let bench = bench(&server);
    let app = &bench.app;
    same_rider(&bench).await;
    common::follow_example(app).await;
    app.connect_intervals("i7", Secret::new(KEY)).await.unwrap();
    until(app, |s| s.compared_unix_ms.is_some() && !s.is_busy).await;
    let mirror = |on| app.set_setting("sync.calendar", SettingValue::Bool(on));

    // Everything is noted, the server is down, and the rider thinks better of it.
    server.says(503);
    mirror(true).await.unwrap();
    until(app, |s| s.waiting > 60 && s.problem.is_some() && !s.is_busy).await;
    let tried = server.requests("POST");
    server.says(0);
    mirror(false).await.unwrap();
    app.sync_now().await.unwrap();
    tokio::time::sleep(Duration::from_secs(1000)).await;
    assert_eq!(server.requests("POST"), tried);
    assert_eq!(app.sync().latest().waiting, 0);

    // Turned on it goes there without waiting for the next change.
    mirror(true).await.unwrap();
    until(app, |s| {
        s.waiting == 0 && s.last_sync.is_some() && !s.is_busy
    })
    .await;
    assert!(server.requests("POST") > tried + 60);
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn an_account_starts_with_nothing_sent_whatever_the_last_one_was_told() {
    let server = Server::new();
    let bench = bench(&server);
    let app = &bench.app;
    same_rider(&bench).await;
    bench.connect().await;
    common::follow_example(app).await;
    // Without an account there is nothing to say it of.
    let mirror = |on| app.set_setting("sync.calendar", SettingValue::Bool(on));
    assert!(mirror(true).await.is_err());
    assert!(setting(app, "sync.calendar").unavailable.is_some());

    connect(app).await;
    let always = SettingValue::Text("always".to_owned());
    app.set_setting(UPLOAD_RIDES.spec.key, always.clone())
        .await
        .unwrap();
    until_in_sync(app).await;
    ride(&bench).await;
    until(app, |s| {
        s.waiting == 0 && server.requests("POST /api/v1/athlete/i7/activities") == 1
    })
    .await;
    assert_eq!(setting(app, "sync.rides").value, always);

    // Straight to another one, by way of none, and back: with a ride on the way.
    for (athlete, disconnects) in [("i8", false), ("i9", true), ("i7", true)] {
        if disconnects {
            app.disconnect_intervals().await.unwrap();
            assert_eq!(
                setting(app, "sync.calendar").value,
                SettingValue::Bool(false)
            );
        }
        let writes = || ["POST", "PUT", "DELETE"].map(|method| server.requests(method));
        let before = writes();
        app.connect_intervals(athlete, Secret::new(KEY))
            .await
            .unwrap();
        assert_eq!(
            setting(app, "sync.calendar").value,
            SettingValue::Bool(false)
        );
        assert!(app.sync().latest().question.is_some());
        assert!(setting(app, "sync.rides").unavailable.is_some());
        ride(&bench).await;
        app.sync_now().await.unwrap();
        tokio::time::sleep(Duration::from_secs(4000)).await;
        assert_eq!(writes(), before, "{athlete}");
    }

    // The same account with a new key is no other account.
    connect(app).await;
    until(app, |s| s.waiting == 0 && !s.is_busy).await;
    app.connect_intervals("i7", Secret::new("another-key"))
        .await
        .unwrap();
    assert_eq!(
        setting(app, "sync.calendar").value,
        SettingValue::Bool(true)
    );
    // And another run of the app knows what was said of it.
    app.close().await;
    let mut again = options(&bench.root, &bench.sim, clock(TODAY));
    again.intervals_server = Some(server.address.clone());
    let app = App::attach(again).unwrap();
    assert_eq!(
        setting(&app, "sync.calendar").value,
        SettingValue::Bool(true)
    );
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn turning_the_mirror_on_says_beforehand_how_much_goes() {
    let server = Server::new();
    let bench = bench(&server);
    let app = &bench.app;
    same_rider(&bench).await;
    common::follow_example(app).await;
    assert_eq!(app.sync().latest().would_mirror, None);
    app.connect_intervals("i7", Secret::new(KEY)).await.unwrap();
    let would = app.sync().latest().would_mirror.unwrap();
    let confirm = setting(app, "sync.calendar").confirm.unwrap();
    assert!(
        confirm.contains(&format!("Send {would} planned sessions")),
        "{confirm}"
    );
    // It follows the calendar.
    let next = app.calendar().latest().next.clone().unwrap().id;
    app.skip_session(next).await.unwrap();
    assert_eq!(app.sync().latest().would_mirror, Some(would - 1));
    assert!(
        setting(app, "sync.calendar")
            .confirm
            .unwrap()
            .contains(&(would - 1).to_string())
    );
    app.restore_session(next).await.unwrap();

    app.set_setting("sync.calendar", SettingValue::Bool(true))
        .await
        .unwrap();
    assert_eq!(setting(app, "sync.calendar").confirm, None);
    assert_eq!(app.sync().latest().would_mirror, None);
    until_in_sync(app).await;
    let sent = server.requests("POST /api/v1/athlete/i7/events");
    assert_eq!(sent, usize::try_from(would).unwrap());
    // Off and on again, there is nothing new to send, and what was deleted meanwhile is
    // told.
    app.set_setting("sync.calendar", SettingValue::Bool(false))
        .await
        .unwrap();
    assert_eq!(app.sync().latest().would_mirror, Some(0));
    app.delete_session(next).await.unwrap();
    let confirm = setting(app, "sync.calendar").confirm.unwrap();
    assert!(
        confirm.starts_with("Send planned sessions to intervals.icu?")
            && confirm.ends_with("including the one already deleted."),
        "{confirm}"
    );
    tokio::time::sleep(Duration::from_secs(4000)).await;
    assert_eq!(server.requests("DELETE"), 0);
    // Waited for in the store: a deletion that is done need not change what is shown.
    let (told, mut written) = tokio::sync::mpsc::unbounded_channel();
    app.store().on_change(move |_| {
        let _ = told.send(());
    });
    app.set_setting("sync.calendar", SettingValue::Bool(true))
        .await
        .unwrap();
    let deleted = async {
        while server.requests("DELETE") == 0 {
            written.recv().await.unwrap();
        }
    };
    let deleted = tokio::time::timeout(Duration::from_secs(600), deleted).await;
    assert!(deleted.is_ok(), "{:?}", app.sync().latest());
    assert_eq!(server.requests("DELETE"), 1);
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn rides_that_wait_by_rule_do_not_outlive_the_rule() {
    let server = Server::new();
    let bench = bench(&server);
    let app = &bench.app;
    bench.set_rider(190).await;
    bench.connect().await;
    app.connect_intervals("i7", Secret::new(KEY)).await.unwrap();
    let rides = |rule: &str| {
        let rule = SettingValue::Text(rule.to_owned());
        app.set_setting(UPLOAD_RIDES.spec.key, rule)
    };
    let review = || app.review().latest().ride().cloned().unwrap();
    server.says(503);
    // One because of the rule, one because he said so.
    rides("always").await.unwrap();
    let by_rule = ride(&bench).await;
    rides("ask").await.unwrap();
    let wanted = ride(&bench).await;
    app.answer_upload(wanted, true).await.unwrap();
    rides("always").await.unwrap();
    app.open_ride(by_rule).await.unwrap();
    // The first was let go when he wanted to be asked: so he is.
    assert!(review().upload_text.is_none());
    rides("never").await.unwrap();
    assert_eq!(app.sync().latest().waiting, 1);
    server.says(0);
    app.sync_now().await.unwrap();
    until(app, |s| {
        s.waiting == 0 && !s.is_busy && s.last_sync.is_some()
    })
    .await;
    tokio::time::sleep(Duration::from_secs(4000)).await;
    let uploads = "POST /api/v1/athlete/i7/activities";
    // Tried once in vain, and then the one he wanted.
    app.open_ride(wanted).await.unwrap();
    assert!(review().upload_page.is_some());
    app.open_ride(by_rule).await.unwrap();
    assert_eq!(review().upload, Transfer::NotSent);
    assert!(server.requests(uploads) >= 1);
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn steps_rewritten_there_are_asked_about_until_the_rider_has_said() {
    let server = Server::new();
    let bench = bench(&server);
    let app = &bench.app;
    same_rider(&bench).await;
    common::follow_example(app).await;
    connect(app).await;
    until_in_sync(app).await;
    let next = app.calendar().latest().next.clone().unwrap();
    let rewrite = |event: &mut Value| {
        event["start_date_local"] = "2026-12-24T00:00:00".into();
        event["description"] = "- 3x20m 95%".into();
    };
    server.edit(&next.title, rewrite);
    app.sync_now().await.unwrap();
    let changed = |s: &SyncOverview| of_kind(s, DifferenceKind::SessionChanged).cloned();
    let shown = changed(&*until(app, |s| changed(s).is_some()).await).unwrap();
    assert_eq!(shown.what_text, "moved there, steps or text next");
    // Ours goes there whole: the day is replaced along with the steps.
    let said = ["replaces their day and steps", "the steps stay different"];
    assert_eq!(captions(&shown), said);
    // The day is taken over. The steps are still in question, and nothing replaces them.
    let take = app.settle_one(&*shown.id, &*shown.mark, DifferenceAction::TakeTheirs);
    take.await.unwrap();
    assert!(app.proposals().latest().pending.is_empty());
    let both = |s: &SyncOverview| of_kind(s, DifferenceKind::SessionChangedBoth).cloned();
    let shown = both(&*until(app, |s| both(s).is_some()).await).unwrap();
    assert_eq!(
        row(&shown)[2..],
        ["changed on both sides", "Your steps", "Other steps or text"]
    );
    assert_eq!(
        labels(&shown),
        [
            "Keep mine and replace the steps there",
            "Leave the steps there as they are"
        ]
    );
    app.sync_now().await.unwrap();
    tokio::time::sleep(Duration::from_secs(4000)).await;
    assert_eq!(server.requests("PUT"), 0);

    // Left there; the next change here asks again.
    let left = app.settle_one(&*shown.id, &*shown.mark, DifferenceAction::TakeTheirs);
    left.await.unwrap();
    app.sync_now().await.unwrap();
    tokio::time::sleep(Duration::from_secs(60)).await;
    assert!(app.sync().latest().differences.is_empty());
    app.move_session(next.id, TODAY).await.unwrap();
    let shown = both(&*until(app, |s| both(s).is_some()).await).unwrap();
    assert_eq!(server.requests("PUT"), 0);
    app.settle_one(&*shown.id, &*shown.mark, DifferenceAction::KeepMine)
        .await
        .unwrap();
    until(app, |s| {
        s.differences.is_empty() && s.waiting == 0 && !s.is_busy
    })
    .await;
    assert_eq!(server.requests("PUT"), 1);
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn what_is_kept_while_the_sides_are_compared_is_never_called_in_sync_unsent() {
    let server = Server::new();
    let bench = bench(&server);
    let app = &bench.app;
    same_rider(&bench).await;
    common::follow_example(app).await;
    connect(app).await;
    until_in_sync(app).await;
    let ours = app.calendar().latest().next.clone().unwrap();
    server.edit(&ours.title, |event| event["name"] = "Theirs".into());
    app.sync_now().await.unwrap();
    let changed = |s: &SyncOverview| of_kind(s, DifferenceKind::SessionChanged).cloned();
    let shown = changed(&*until(app, |s| changed(s).is_some() && !s.is_busy).await).unwrap();

    // The next comparison is under way when he says to keep his.
    let (asked, let_go) = server.hold_listing();
    app.sync_now().await.unwrap();
    asked.await.unwrap();
    app.settle_one(&*shown.id, &*shown.mark, DifferenceAction::KeepMine)
        .await
        .unwrap();
    let state = until(app, |s| s.is_busy && s.waiting == 1).await;
    assert_ne!(state.status, "in sync");
    assert_eq!(server.requests("PUT"), 0);
    let_go.send(()).unwrap();

    // Sent by the run that was under way, and not called in sync a moment before.
    until(app, |s| {
        let is_sent = server.requests("PUT") == 1;
        assert!(s.status != "in sync" || is_sent, "in sync, unsent: {s:?}");
        !s.is_busy
    })
    .await;
    assert_eq!(server.requests("PUT"), 1);
    until(app, |s| {
        s.differences.is_empty() && s.status == "in sync" && !s.is_busy
    })
    .await;
    assert_eq!(server.requests("PUT"), 1);
    server.edit(&ours.title, |_| {});
    app.close().await;
}

// ---- The rider answers while the two sides are compared -------------------------------

/// The mark of what the page shows under this name; empty if it shows nothing under it.
fn mark_of(app: &App, id: &str) -> String {
    let state = app.sync().latest();
    let shown = state.differences.iter().find(|d| d.id == id);
    shown.map(|d| d.mark.clone()).unwrap_or_default()
}

/// What has been written there so far.
fn writes(server: &Server) -> [usize; 3] {
    ["POST", "PUT", "DELETE"].map(|method| server.requests(method))
}

/// How a session comes to differ.
#[derive(Debug, Clone, Copy)]
enum Differ {
    ChangedThere,
    TextChangedThere,
    ChangedBoth,
    DeletedThere,
    DeletedHere,
    /// More than are told one by one.
    ManyDeletedHere,
}

/// Makes the difference and returns what it is named by, and its mark.
async fn differ(server: &Server, app: &App, how: Differ) -> (String, String) {
    let next = app.calendar().latest().next.clone().unwrap();
    let rename = |event: &mut Value| event["name"] = "Theirs".into();
    match how {
        Differ::ChangedThere => server.edit(&next.title, rename),
        Differ::TextChangedThere => server.edit(&next.title, |event| {
            event["description"] = "- 3x20m 95%".into();
        }),
        Differ::ChangedBoth => {
            server.edit(&next.title, |event| {
                event["start_date_local"] = "2026-12-24T00:00:00".into();
            });
            app.move_session(next.id, TODAY.tomorrow().unwrap())
                .await
                .unwrap();
        }
        Differ::DeletedThere => {
            let mut events = server.behaviour.events.lock().unwrap();
            events.retain(|event| event["name"] != next.title.as_str());
        }
        Differ::DeletedHere => {
            server.edit(&next.title, rename);
            app.delete_session(next.id).await.unwrap();
        }
        Differ::ManyDeletedHere => {
            let coming = app.store().read(|r| {
                r.sessions_between(TODAY, TODAY.saturating_add(jiff::Span::new().days(60)))
            });
            for session in coming.unwrap().into_iter().take(4) {
                let id = format!("coach-session-{}", session.id);
                for event in server.behaviour.events.lock().unwrap().iter_mut() {
                    if event["external_id"] == id.as_str() {
                        rename(event);
                    }
                }
                app.delete_session(session.id).await.unwrap();
            }
        }
    }
    app.sync_now().await.unwrap();
    let kind = match how {
        Differ::ChangedThere | Differ::TextChangedThere => DifferenceKind::SessionChanged,
        Differ::ChangedBoth => DifferenceKind::SessionChangedBoth,
        Differ::DeletedThere => DifferenceKind::SessionDeleted,
        Differ::DeletedHere | Differ::ManyDeletedHere => DifferenceKind::SessionStillThere,
    };
    let is_shown = |s: &SyncOverview| {
        let many = matches!(how, Differ::ManyDeletedHere);
        of_kind(s, kind).is_some_and(|d| !many || d.id == "deleted_here")
    };
    let state = until(app, |s| is_shown(s) && s.waiting == 0 && !s.is_busy).await;
    let shown = of_kind(&state, kind).unwrap();
    (shown.id.clone(), shown.mark.clone())
}

/// What an answer does in the end.
#[derive(Debug, Clone, Copy, Default)]
struct Outcome {
    /// Written there: POST, PUT, DELETE.
    written: [usize; 3],
}

const NOTHING: Outcome = Outcome { written: [0, 0, 0] };
const POSTED: Outcome = Outcome { written: [1, 0, 0] };
const PUT: Outcome = Outcome { written: [0, 1, 0] };

/// The rider answers while a comparison is held open; then the comparison ends.
async fn answer_while_compared(
    server: &Server,
    app: &App,
    (id, mark): (&str, &str),
    action: DifferenceAction,
    outcome: Outcome,
) {
    let before = writes(server);
    let written = || {
        let now = writes(server);
        [0, 1, 2].map(|i| now[i] - before[i])
    };
    let again = || app.settle_one(id, mark, action);
    let is_as_answered = |state: &SyncOverview| {
        let shown = state.differences.iter().find(|d| d.id == id);
        assert_eq!(shown, None, "answered and asked again");
        assert!(app.proposals().latest().pending.is_empty());
    };

    let (asked, let_go) = server.hold_listing();
    app.sync_now().await.unwrap();
    asked.await.unwrap();
    again().await.unwrap();
    assert!(again().await.is_err(), "answered twice");
    until(app, |s| s.is_busy).await;
    let_go.send(()).unwrap();

    // The run that was under way ends: nothing is called in sync before it is sent.
    let state = until(app, |s| {
        let is_sent = written() == outcome.written;
        assert!(s.status != "in sync" || is_sent, "in sync, unsent: {s:?}");
        !s.is_busy
    })
    .await;
    is_as_answered(&state);
    assert!(again().await.is_err(), "answered again");
    tokio::time::sleep(Duration::from_secs(60)).await;
    let state = until(app, |s| !s.is_busy && s.waiting == 0).await;
    is_as_answered(&state);
    assert_eq!(written(), outcome.written);
}

async fn answered(how: Differ, action: DifferenceAction, outcome: Outcome) {
    let server = Server::new();
    let bench = bench(&server);
    let app = &bench.app;
    same_rider(&bench).await;
    common::follow_example(app).await;
    connect(app).await;
    until_in_sync(app).await;
    let (id, mark) = differ(&server, app, how).await;
    answer_while_compared(&server, app, (&id, &mark), action, outcome).await;
    app.close().await;
}

macro_rules! answered_while_compared {
    ($($name:ident: $how:ident, $action:ident, $outcome:expr;)*) => {$(
        #[tokio::test(start_paused = true)]
        async fn $name() {
            answered(Differ::$how, DifferenceAction::$action, $outcome).await;
        }
    )*};
}

answered_while_compared! {
    compared_keep_mine_and_send_it_again: ChangedThere, KeepMine, PUT;
    compared_take_it_over: ChangedThere, TakeTheirs, PUT;
    compared_leave_the_steps_there: TextChangedThere, TakeTheirs, NOTHING;
    compared_keep_mine_and_replace_the_steps: TextChangedThere, KeepMine, PUT;
    compared_keep_mine_of_both: ChangedBoth, KeepMine, PUT;
    compared_take_theirs_of_both: ChangedBoth, TakeTheirs, PUT;
    compared_keep_it_and_send_it_again: DeletedThere, KeepMine, POSTED;
    compared_delete_it_here_too: DeletedThere, TakeTheirs, NOTHING;
    compared_delete_it_there_too: DeletedHere, KeepMine,
        Outcome { written: [0, 0, 1] };
    compared_leave_it_there: DeletedHere, TakeTheirs, NOTHING;
    compared_delete_them_there_too: ManyDeletedHere, KeepMine,
        Outcome { written: [0, 0, 4] };
    compared_leave_them_there: ManyDeletedHere, TakeTheirs, NOTHING;
}

#[tokio::test(start_paused = true)]
async fn compared_take_in_a_ride() {
    let elsewhere = Bench::ready().await;
    let there = ride(&elsewhere).await;
    let path = elsewhere.app.fit_file(there).await.unwrap();
    let file = std::fs::read(path).unwrap();
    elsewhere.app.close().await;

    {
        let id = "ride:i55";
        let server = Server::new();
        *server.behaviour.file.lock().unwrap() = file.clone();
        *server.behaviour.activities.lock().unwrap() = vec![json!({"id": "i55",
            "start_date_local": "2026-12-22T17:30:00", "type": "Ride",
            "name": "Evening ride", "elapsed_time": 2700})];
        let bench = bench(&server);
        let app = &bench.app;
        bench.set_rider(190).await;
        let value = ProfileValue::MaxHeartRate(191);
        app.set_figure(value, None).await.unwrap();
        common::follow_example(app).await;
        connect(app).await;
        let is_shown = |s: &SyncOverview| s.differences.iter().any(|d| d.id == id);
        until(app, |s| is_shown(s) && s.waiting == 0 && !s.is_busy).await;
        let outcome = NOTHING;
        let asked = (id, &*mark_of(app, id));
        answer_while_compared(&server, app, asked, DifferenceAction::TakeTheirs, outcome).await;
        app.close().await;
    }
}

// ---- The other orders of an answer and a comparison -----------------------------------

const LISTING: &str = "GET /api/v1/athlete/i7/events?";
/// The look at one session, right before it is replaced or deleted.
const LOOK: &str = "GET /api/v1/athlete/i7/events/";

/// An app in sync, with one difference on the page; and what that is named by.
async fn differing(server: &Server, how: Differ) -> (Bench, String, String) {
    let bench = bench(server);
    same_rider(&bench).await;
    common::follow_example(&bench.app).await;
    connect(&bench.app).await;
    until_in_sync(&bench.app).await;
    let (id, mark) = differ(server, &bench.app, how).await;
    (bench, id, mark)
}

/// Moves a session that nobody asks about: the next run has something to send.
async fn move_another(app: &App) {
    let first = TODAY.saturating_add(jiff::Span::new().days(20));
    let last = TODAY.saturating_add(jiff::Span::new().days(40));
    let sessions = app.store().read(|r| r.sessions_between(first, last));
    let other = sessions.unwrap().remove(0);
    let day = other.data.date.tomorrow().unwrap();
    app.move_session(other.id, day).await.unwrap();
}

/// Lets the threads that wait for the network or the store go on until something is so.
/// Without the clock: it stands still while they are at work.
fn block_until(what: &str, is_so: impl Fn() -> bool) {
    for _ in 0..2000 {
        if is_so() {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("never: {what}");
}

/// Holds up whoever writes next what is known of the exchange, right after the write.
fn hold_after_write(app: &App) -> (oneshot::Receiver<()>, mpsc::Sender<()>) {
    let (arrived, written) = oneshot::channel();
    let (let_go, release) = mpsc::channel::<()>();
    let once = Mutex::new(Some((arrived, release)));
    app.store().on_change(move |areas| {
        if !areas.contains(&coach_store::Area::Sync) {
            return;
        }
        let first = once.lock().unwrap().take();
        if let Some((arrived, release)) = first {
            arrived.send(()).unwrap();
            release.recv().unwrap();
        }
    });
    (written, let_go)
}

/// Holds up whoever writes the calendar next, right after the write.
fn hold_calendar_write(app: &App) -> (oneshot::Receiver<()>, mpsc::Sender<()>) {
    let (arrived, written) = oneshot::channel();
    let (let_go, release) = mpsc::channel::<()>();
    let once = Mutex::new(Some((arrived, release)));
    app.store().on_change(move |areas| {
        if !areas.contains(&coach_store::Area::Calendar) {
            return;
        }
        let first = once.lock().unwrap().take();
        if let Some((arrived, release)) = first {
            arrived.send(()).unwrap();
            release.recv().unwrap();
        }
    });
    (written, let_go)
}

fn is_anything_waiting(app: &App) -> bool {
    let states = app.store().read(|r| r.all::<SyncState>()).unwrap();
    states.iter().any(|state| state.data.pending.is_some())
}

/// The comparison has ended, and the run it belongs to is still sending something else.
#[tokio::test(start_paused = true)]
async fn an_answer_right_after_the_comparison_is_sent_once() {
    for (how, written) in [
        (Differ::ChangedThere, [0, 1, 0]),
        (Differ::DeletedThere, [1, 0, 0]),
        (Differ::DeletedHere, [0, 0, 1]),
        (Differ::ManyDeletedHere, [0, 0, 4]),
    ] {
        let server = Server::new();
        let (bench, id, mark) = differing(&server, how).await;
        let app = &bench.app;
        let (sending, let_go) = server.hold("PUT");
        move_another(app).await;
        sending.await.unwrap();
        let before = writes(&server);
        let keep = || app.settle_one(&*id, &*mark, DifferenceAction::KeepMine);
        keep().await.unwrap();
        assert!(keep().await.is_err(), "{how:?}: answered twice");
        let_go.send(()).unwrap();
        let so_far = || {
            let now = writes(&server);
            [0, 1, 2].map(|i| now[i] - before[i])
        };
        until(app, |s| {
            assert!(
                s.status != "in sync" || so_far() == written,
                "in sync, unsent: {how:?}, {s:?}"
            );
            assert!(s.differences.iter().all(|d| d.id != id), "{how:?}: {s:?}");
            !s.is_busy && s.waiting == 0
        })
        .await;
        tokio::time::sleep(Duration::from_secs(7200)).await;
        let state = until(app, |s| !s.is_busy && s.waiting == 0).await;
        // Others of the same name are deleted there with it.
        assert!(state.differences.iter().all(|d| d.id != id), "{how:?}");
        assert_eq!(so_far(), written, "{how:?}");
        app.close().await;
    }
}

/// Theirs changes once more after the comparison and before ours arrives: the look right
/// before it is replaced finds that, and he is asked about what he has not seen.
#[tokio::test(start_paused = true)]
async fn what_changes_there_once_more_before_it_is_sent_is_asked_about() {
    for how in [
        Differ::ChangedThere,
        Differ::ChangedBoth,
        Differ::DeletedHere,
    ] {
        let server = Server::new();
        let (bench, id, mark) = differing(&server, how).await;
        let app = &bench.app;
        let before = writes(&server);
        let (asked, let_go) = server.hold(LISTING);
        app.sync_now().await.unwrap();
        asked.await.unwrap();
        app.settle_one(&*id, &*mark, DifferenceAction::KeepMine)
            .await
            .unwrap();
        let (looked, let_look) = server.hold(LOOK);
        let_go.send(()).unwrap();
        looked.await.unwrap();
        let name = |event: &mut Value| event["name"] = "Theirs once more".into();
        let title = match how {
            Differ::ChangedBoth => app.calendar().latest().next.clone().unwrap().title,
            _ => "Theirs".to_owned(),
        };
        server.edit(&title, name);
        let_look.send(()).unwrap();
        let state = until(app, |s| {
            !s.is_busy && s.differences.iter().any(|d| d.id == id)
        })
        .await;
        let shown = state.differences.iter().find(|d| d.id == id).unwrap();
        assert!(
            format!("{shown:?}").contains("Theirs once more"),
            "{how:?}: {shown:?}"
        );
        tokio::time::sleep(Duration::from_secs(7200)).await;
        assert_eq!(writes(&server), before, "{how:?}");
        server.edit("Theirs once more", |_| {});
        app.close().await;
    }
}

/// Two answers to one difference are both on their way. The first is noted, sent, and
/// known to have arrived before the second is looked at: the queue cannot tell any more
/// that the second is an old one, and only that its difference is not shown refuses it.
#[tokio::test(start_paused = true)]
async fn an_answer_that_comes_after_the_first_was_sent_is_refused() {
    use DifferenceAction::{KeepMine, TakeTheirs};
    for (how, written) in [
        (Differ::ChangedThere, [0, 1, 0]),
        (Differ::TextChangedThere, [0, 1, 0]),
        (Differ::ChangedBoth, [0, 1, 0]),
        (Differ::DeletedThere, [1, 0, 0]),
        (Differ::DeletedHere, [0, 0, 1]),
        (Differ::ManyDeletedHere, [0, 0, 4]),
    ] {
        for second in [KeepMine, TakeTheirs] {
            let server = Server::new();
            let (bench, id, mark) = differing(&server, how).await;
            let app = &bench.app;
            let count = || {
                app.store()
                    .read(|r| r.all::<coach_core::model::PlannedSession>())
            };
            let sessions = count().unwrap();
            let before = writes(&server);
            let so_far = || {
                let now = writes(&server);
                [0, 1, 2].map(|i| now[i] - before[i])
            };
            let (asked, let_go) = server.hold(LISTING);
            app.sync_now().await.unwrap();
            asked.await.unwrap();
            let (noted, go_on) = hold_after_write(app);
            let answer = app.settle_one(&*id, &*mark, KeepMine);
            let old = app.settle_one(&*id, &*mark, second);
            noted.await.unwrap();
            let_go.send(()).unwrap();
            block_until("the first is sent", || {
                so_far() == written && !is_anything_waiting(app)
            });
            go_on.send(()).unwrap();
            answer.await.unwrap();
            assert!(old.await.is_err(), "{how:?}, then {second:?}");
            tokio::time::sleep(Duration::from_secs(7200)).await;
            let state = until(app, |s| !s.is_busy && s.waiting == 0).await;
            let is_shown = state.differences.iter().any(|d| d.id == id);
            assert!(!is_shown, "{how:?}, then {second:?}");
            assert_eq!(so_far(), written, "{how:?}, then {second:?}");
            assert!(app.proposals().latest().pending.is_empty());
            assert_eq!(count().unwrap(), sessions, "{how:?}, then {second:?}");
            app.close().await;
        }
    }
}

/// The page showed one thing when he pressed, and another is asked by the time that
/// arrives. An answer counts only for what was shown.
#[tokio::test(start_paused = true)]
async fn an_answer_to_what_the_page_showed_before_does_not_replace_what_is_there_now() {
    let server = Server::new();
    let (bench, id, _) = differing(&server, Differ::ChangedThere).await;
    let app = &bench.app;
    let shown = app.sync().latest();
    let shown = shown.differences.iter().find(|d| d.id == id).unwrap();
    // As the page sends it.
    let mut commands = offers(shown).filter_map(|o| o.command.clone());
    let keep = commands.find(|c| c["choose_difference"]["action"] == "keep_mine");
    let choose: Command = serde_json::from_value(keep.unwrap().into()).unwrap();
    app.dispatch(choose).await.unwrap();
    // "Settle" as the page has it then.
    let settle = app.sync().latest().foot.settle.clone().unwrap();
    let keep: Command = serde_json::from_value(settle.command.unwrap().into()).unwrap();
    server.edit("Theirs", |event| event["name"] = "Not seen yet".into());
    app.sync_now().await.unwrap();
    let is_new = |s: &SyncOverview| {
        s.differences
            .iter()
            .any(|d| d.there.text.contains("Not seen yet"))
    };
    until(app, |s| is_new(s) && !s.is_busy).await;
    let Ok(Answer::Settled(results)) = app.dispatch(keep).await else {
        panic!("no results");
    };
    assert_eq!(results[0].refused_text.as_deref(), Some(CHANGED));
    tokio::time::sleep(Duration::from_secs(60)).await;
    assert_eq!(server.requests("PUT"), 0, "replaced, and never seen");
    // The question as it is now is on the page, and can be answered.
    let mark = mark_of(app, &id);
    app.settle_one(&*id, mark, DifferenceAction::KeepMine)
        .await
        .unwrap();
    until(app, |s| {
        s.differences.is_empty() && s.waiting == 0 && !s.is_busy
    })
    .await;
    assert_eq!(server.requests("PUT"), 1);
    app.close().await;
}

const CHANGED: &str = "This changed meanwhile. Look again.";

/// What the rider is told of an answer that is refused.
fn told<T: std::fmt::Debug>(answer: Result<T, AppError>) -> String {
    Failure::from(&answer.unwrap_err()).message
}

/// The same of all that were deleted here: one of them is another one by the time the
/// answer arrives, or there is one more.
#[tokio::test(start_paused = true)]
async fn an_answer_about_several_counts_only_for_the_several_that_were_shown() {
    for is_one_more in [false, true] {
        for action in [DifferenceAction::KeepMine, DifferenceAction::TakeTheirs] {
            let server = Server::new();
            let (bench, id, mark) = differing(&server, Differ::ManyDeletedHere).await;
            let app = &bench.app;
            let before = app.sync().latest().differences.clone();
            if is_one_more {
                let next = app.calendar().latest().next.clone().unwrap();
                server.edit(&next.title, |event| event["name"] = "One more".into());
                app.delete_session(next.id).await.unwrap();
            } else {
                server.edit("Theirs", |event| event["name"] = "Not seen yet".into());
            }
            app.sync_now().await.unwrap();
            until(app, |s| {
                s.differences != before && s.waiting == 0 && !s.is_busy
            })
            .await;
            let written = writes(&server);
            let old = app.settle_one(&*id, &*mark, action);
            assert_eq!(told(old.await), CHANGED, "{is_one_more}, {action:?}");
            tokio::time::sleep(Duration::from_secs(60)).await;
            assert_eq!(writes(&server), written);
            assert!(app.sync().latest().differences.iter().any(|d| d.id == id));
            // As they are now, they can be answered.
            let mark = mark_of(app, &id);
            app.settle_one(&*id, mark, action).await.unwrap();
            assert!(app.sync().latest().differences.iter().all(|d| d.id != id));
            app.close().await;
        }
    }
}

/// A ride that is another one there than the page showed.
#[tokio::test(start_paused = true)]
async fn an_answer_about_a_ride_counts_only_for_what_was_shown() {
    let server = Server::new();
    let activity = |name: &str| {
        vec![
            json!({"id": "i55", "start_date_local": "2026-12-22T17:30:00",
            "type": "Ride", "name": name, "elapsed_time": 2700}),
        ]
    };
    *server.behaviour.activities.lock().unwrap() = activity("Evening ride");
    let bench = bench(&server);
    let app = &bench.app;
    bench.set_rider(190).await;
    common::follow_example(app).await;
    connect(app).await;
    let both = ["ride:i55"];
    let is_shown = |s: &SyncOverview| {
        let shown = |id: &&str| s.differences.iter().any(|d| d.id == *id);
        both.iter().all(shown)
    };
    until(app, |s| is_shown(s) && s.waiting == 0 && !s.is_busy).await;
    let marks = both.map(|id| mark_of(app, id));
    *server.behaviour.activities.lock().unwrap() = activity("Another name");
    app.sync_now().await.unwrap();
    until(app, |s| {
        let text = |part: &str| {
            let mut all = s.differences.iter();
            all.any(|d| d.name.contains(part) || d.there.text.contains(part))
        };
        text("Another name") && !s.is_busy
    })
    .await;
    for (id, mark) in both.into_iter().zip(marks) {
        let old = app.settle_one(id, mark, DifferenceAction::TakeTheirs);
        assert_eq!(told(old.await), CHANGED, "{id}");
    }
    assert!(app.proposals().latest().pending.is_empty());
    app.close().await;
}

/// A double click.
#[tokio::test(start_paused = true)]
async fn two_answers_at_once_count_as_one() {
    use DifferenceAction::{KeepMine, TakeTheirs};
    for (first, second, written) in [
        (KeepMine, KeepMine, [0, 1, 0]),
        (KeepMine, TakeTheirs, [0, 1, 0]),
        // What was taken over is sent back as it now is here.
        (TakeTheirs, TakeTheirs, [0, 1, 0]),
        // The first counts: the difference is not there for the second.
        (TakeTheirs, KeepMine, [0, 1, 0]),
    ] {
        let server = Server::new();
        let (bench, id, mark) = differing(&server, Differ::ChangedThere).await;
        let app = &bench.app;
        let before = writes(&server);
        let one = app.settle_one(&*id, &*mark, first);
        let other = app.settle_one(&*id, &*mark, second);
        one.await.unwrap();
        let _ = other.await;
        tokio::time::sleep(Duration::from_secs(60)).await;
        until(app, |s| !s.is_busy && s.waiting == 0).await;
        let now = writes(&server);
        let name = format!("{first:?}, {second:?}");
        assert_eq!([0, 1, 2].map(|i| now[i] - before[i]), written, "{name}");
        assert!(app.proposals().latest().pending.is_empty(), "{name}");
        app.close().await;
    }
}

/// The comparison finds that theirs has changed once more, between the moment an answer is
/// noted and the moment its difference is taken off the page.
async fn asked_otherwise_meanwhile(how: Differ, action: DifferenceAction, within: Duration) {
    let server = Server::new();
    let (bench, id, mark) = differing(&server, how).await;
    let app = &bench.app;
    let ours = app.calendar().latest().next.clone().unwrap().title;
    let (asked, let_go) = server.hold(LISTING);
    // Its sending tells that the comparison has ended.
    move_another(app).await;
    asked.await.unwrap();
    let before = writes(&server);
    let (noted, go_on) = hold_after_write(app);
    let answer = app.settle_one(&*id, &*mark, action);
    noted.await.unwrap();
    match how {
        Differ::TextChangedThere => server.edit(&ours, |event| {
            event["description"] = "- 4x20m 95%".into();
        }),
        _ => server.edit("Theirs", |event| event["name"] = "Theirs again".into()),
    }
    let_go.send(()).unwrap();
    block_until("the comparison has ended", || {
        server.requests("PUT") == before[1] + 1 && !is_anything_waiting(app)
    });
    go_on.send(()).unwrap();
    answer.await.unwrap();
    tokio::time::sleep(within).await;
    let state = until(app, |s| !s.is_busy && s.waiting == 0).await;
    let now = writes(&server);
    assert_eq!([0, 1, 2].map(|i| now[i] - before[i]), [0, 1, 0]);
    assert!(
        state.differences.iter().any(|d| d.id == id),
        "changed once more there, and he is not told: {state:?}"
    );
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn what_is_kept_is_asked_again_if_theirs_changed_while_it_was_noted() {
    let (how, soon) = (Differ::ChangedThere, Duration::from_secs(60));
    asked_otherwise_meanwhile(how, DifferenceAction::KeepMine, soon).await;
}

/// Nothing is lost for good: the hourly comparison finds it.
#[tokio::test(start_paused = true)]
async fn steps_left_there_that_changed_while_it_was_noted_are_asked_about_in_the_end() {
    let (how, later) = (Differ::TextChangedThere, Duration::from_secs(2 * 3600));
    asked_otherwise_meanwhile(how, DifferenceAction::TakeTheirs, later).await;
}

#[tokio::test(start_paused = true)]
async fn steps_left_there_that_changed_while_it_was_noted_are_asked_about_soon() {
    let (how, soon) = (Differ::TextChangedThere, Duration::from_secs(60));
    asked_otherwise_meanwhile(how, DifferenceAction::TakeTheirs, soon).await;
}

#[tokio::test(start_paused = true)]
async fn a_mirror_turned_off_while_the_sides_are_compared_leaves_nothing_to_ask() {
    let server = Server::new();
    let (bench, ..) = differing(&server, Differ::ChangedThere).await;
    let app = &bench.app;
    let before = writes(&server);
    let (asked, let_go) = server.hold(LISTING);
    app.sync_now().await.unwrap();
    asked.await.unwrap();
    app.set_setting("sync.calendar", SettingValue::Bool(false))
        .await
        .unwrap();
    assert_eq!(app.sync().latest().differences, []);
    let_go.send(()).unwrap();
    // However often it is looked there afterwards.
    tokio::time::sleep(Duration::from_secs(3 * 3600)).await;
    let state = until(app, |s| !s.is_busy).await;
    assert_eq!(writes(&server), before);
    assert_eq!(state.differences, []);
    app.close().await;
}

// ---- Reading of issue 136's cure: what an answer may not get past ---------------------

impl Server {
    /// Changes the entry of a session by the app's own name for it.
    fn edit_entry(&self, id: Id<PlannedSession>, change: impl FnOnce(&mut Value)) {
        let name = format!("coach-session-{id}");
        let mut events = self.behaviour.events.lock().unwrap();
        let mut events = events.iter_mut();
        change(events.find(|e| e["external_id"] == name.as_str()).unwrap());
    }

    fn entry(&self, id: Id<PlannedSession>) -> Option<Value> {
        let name = format!("coach-session-{id}");
        let events = self.behaviour.events.lock().unwrap();
        let mut events = events.iter();
        events.find(|e| e["external_id"] == name.as_str()).cloned()
    }
}

/// Looks there again and waits until all of that is over.
async fn look_again(app: &App) {
    app.sync_now().await.unwrap();
    tokio::time::sleep(Duration::from_secs(60)).await;
    until(app, |s| !s.is_busy && s.waiting == 0).await;
}

fn session_named(id: &str) -> Id<PlannedSession> {
    id.strip_prefix("session:").unwrap().parse().unwrap()
}

/// The same content has the same mark, however often it is compared and in another run of
/// the app: an honest answer is not refused, also one given to a page drawn before that.
#[tokio::test(start_paused = true)]
async fn a_mark_holds_through_comparisons_and_a_restart() {
    for (how, written) in [
        (Differ::ChangedThere, [0, 1, 0]),
        (Differ::TextChangedThere, [0, 1, 0]),
        (Differ::ChangedBoth, [0, 1, 0]),
        (Differ::DeletedThere, [1, 0, 0]),
        (Differ::DeletedHere, [0, 0, 1]),
        (Differ::ManyDeletedHere, [0, 0, 4]),
    ] {
        let server = Server::new();
        let (bench, id, mark) = differing(&server, how).await;
        for _ in 0..3 {
            look_again(&bench.app).await;
            assert_eq!(mark_of(&bench.app, &id), mark, "{how:?}");
        }
        bench.app.close().await;
        let mut again = options(&bench.root, &bench.sim, clock(TODAY));
        again.intervals_server = Some(server.address.clone());
        let app = &App::attach(again).unwrap();
        until(app, |s| {
            !s.is_busy && s.differences.iter().any(|d| d.id == id)
        })
        .await;
        assert_eq!(mark_of(app, &id), mark, "{how:?}, in another run");
        let before = writes(&server);
        app.settle_one(&*id, &*mark, DifferenceAction::KeepMine)
            .await
            .unwrap();
        tokio::time::sleep(Duration::from_secs(60)).await;
        until(app, |s| !s.is_busy && s.waiting == 0).await;
        let now = writes(&server);
        assert_eq!([0, 1, 2].map(|i| now[i] - before[i]), written, "{how:?}");
        app.close().await;
    }
}

/// Everything there that the app reads and would replace or delete is in the mark. The
/// time of day is not, and is not replaced either.
#[tokio::test(start_paused = true)]
async fn an_answer_is_refused_for_every_change_there_that_it_would_undo() {
    for how in [
        Differ::ChangedThere,
        Differ::TextChangedThere,
        Differ::ChangedBoth,
        Differ::DeletedHere,
    ] {
        for (key, value, counts) in [
            ("name", json!("Not seen yet"), false),
            ("start_date_local", json!("2026-12-29T00:00:00"), false),
            ("description", json!("- 10m 50%"), false),
            ("id", json!(777_777), false),
            ("start_date_local", json!(""), true),
        ] {
            let name = format!("{how:?}, {key}, {value}");
            let server = Server::new();
            let (bench, id, mark) = differing(&server, how).await;
            let app = &bench.app;
            let session = session_named(&id);
            server.edit_entry(session, |event| {
                event[key] = if counts {
                    let day = event[key].as_str().unwrap()[..10].to_owned();
                    format!("{day}T18:30:00").into()
                } else {
                    value.clone()
                };
            });
            look_again(app).await;
            let (there, before) = (server.entry(session), writes(&server));
            let answer = app.settle_one(&*id, &*mark, DifferenceAction::KeepMine);
            let answer = answer.await;
            tokio::time::sleep(Duration::from_secs(60)).await;
            until(app, |s| !s.is_busy && s.waiting == 0).await;
            if counts {
                answer.expect(&name);
                if let Some(there) = server.entry(session) {
                    let at = there["start_date_local"].as_str().unwrap();
                    assert!(at.ends_with("T18:30:00"), "{name}: {at}");
                    assert!(!matches!(how, Differ::DeletedHere));
                }
            } else {
                assert!(answer.is_err(), "{name}");
                assert_eq!(writes(&server), before, "{name}");
                assert_eq!(server.entry(session), there, "{name}");
            }
            app.close().await;
        }
    }
}

/// Two sessions that differ, whose entries there change places.
#[tokio::test(start_paused = true)]
async fn an_answer_is_refused_when_two_entries_there_have_changed_places() {
    let server = Server::new();
    let (bench, one, one_mark) = differing(&server, Differ::ChangedThere).await;
    let app = &bench.app;
    let coming = app
        .store()
        .read(|r| r.sessions_between(TODAY, TODAY.saturating_add(jiff::Span::new().days(30))));
    let first = session_named(&one);
    let mut second = coming.unwrap().into_iter().map(|s| s.id);
    let second = second.rfind(|id| *id != first).unwrap();
    server.edit_entry(second, |event| event["name"] = "The other".into());
    look_again(app).await;
    let other = format!("session:{second}");
    let other_mark = mark_of(app, &other);
    assert_ne!(other_mark, "");
    let content = |id| {
        let entry = server.entry(id).unwrap();
        ["name", "start_date_local", "description"].map(|key| entry[key].clone())
    };
    for (id, theirs) in [(first, content(second)), (second, content(first))] {
        server.edit_entry(id, |event| {
            for (key, value) in ["name", "start_date_local", "description"]
                .into_iter()
                .zip(theirs)
            {
                event[key] = value;
            }
        });
    }
    look_again(app).await;
    let before = writes(&server);
    for (id, mark) in [
        (&one, &one_mark),
        (&other, &other_mark),
        (&one, &other_mark),
    ] {
        let old = app.settle_one(&**id, &**mark, DifferenceAction::KeepMine);
        assert_eq!(told(old.await), CHANGED);
    }
    tokio::time::sleep(Duration::from_secs(60)).await;
    assert_eq!(writes(&server), before);
    app.close().await;
}

/// Deletes a session here so that it can be taken back.
async fn delete_for_now(app: &App, id: Id<PlannedSession>) -> Id<coach_core::model::Proposal> {
    let draft = Draft {
        changes: vec![Change::RemoveSession { id, revision: None }],
        reason: "Rest.".to_owned(),
        evidence: Vec::new(),
        about: None,
        expires_at: None,
    };
    let made = app.store().write(|writer| {
        let made = writer.propose(Source::Coach, draft)?;
        writer.accept(made.id, "")
    });
    made.unwrap().id
}

/// Of several that were deleted here, one is taken back right before he says to delete them
/// there too, or to leave them: that one is no longer among them, whatever was shown.
#[tokio::test(start_paused = true)]
async fn one_of_several_that_is_back_here_is_not_deleted_there() {
    for (action, deleted) in [
        (DifferenceAction::KeepMine, 4),
        (DifferenceAction::TakeTheirs, 0),
    ] {
        let server = Server::new();
        let (bench, id, _) = differing(&server, Differ::ManyDeletedHere).await;
        let app = &bench.app;
        let back = app.calendar().latest().next.clone().unwrap().id;
        server.edit_entry(back, |event| event["name"] = "Theirs too".into());
        let removal = delete_for_now(app, back).await;
        look_again(app).await;
        let shown = app.sync().latest();
        let shown = shown.differences.iter().find(|d| d.id == id).unwrap();
        assert_eq!(shown.name, "5 sessions");
        let before = writes(&server);
        // Before anything is compared again.
        let undone = app.undo(removal);
        let answer = app.settle_one(&*id, &*shown.mark, action);
        undone.await.unwrap();
        answer.await.unwrap();
        tokio::time::sleep(Duration::from_secs(60)).await;
        let state = until(app, |s| !s.is_busy && s.waiting == 0).await;
        let now = writes(&server);
        let written = [0, 1, 2].map(|i| now[i] - before[i]);
        assert_eq!(written, [0, 0, deleted], "{action:?}");
        assert_eq!(server.entry(back).unwrap()["name"], "Theirs too");
        // It is another question now.
        let name = format!("session:{back}");
        let asked = state.differences.iter().find(|d| d.id == name).unwrap();
        assert_eq!(asked.kind, DifferenceKind::SessionChanged);
        app.close().await;
    }
}

/// The same of a single one, and of a group that has become too small to be told as one.
#[tokio::test(start_paused = true)]
async fn an_answer_to_a_group_that_is_none_any_more_deletes_nothing() {
    let server = Server::new();
    let (bench, id, mark) = differing(&server, Differ::DeletedHere).await;
    let app = &bench.app;
    // Taken back by hand, as far as the store goes: the same identifier.
    let next = app.calendar().latest().next.clone().unwrap().id;
    server.edit_entry(next, |event| event["name"] = "Theirs too".into());
    let removal = delete_for_now(app, next).await;
    look_again(app).await;
    let name = format!("session:{next}");
    let shown = mark_of(app, &name);
    assert_ne!(shown, "");
    let before = writes(&server);
    let undone = app.undo(removal);
    let answer = app.settle_one(&*name, &*shown, DifferenceAction::KeepMine);
    undone.await.unwrap();
    assert!(answer.await.is_err());
    look_again(app).await;
    assert_eq!(writes(&server), before);
    // The other is still to be answered.
    assert_eq!(mark_of(app, &id), mark);
    app.close().await;

    let server = Server::new();
    let (bench, id, mark) = differing(&server, Differ::ManyDeletedHere).await;
    let app = &bench.app;
    {
        let mut events = server.behaviour.events.lock().unwrap();
        let gone = events.iter().position(|e| e["name"] == "Theirs").unwrap();
        events.remove(gone);
    }
    look_again(app).await;
    let state = app.sync().latest();
    let single = |d: &&SyncDifference| d.kind == DifferenceKind::SessionStillThere;
    assert_eq!(state.differences.iter().filter(single).count(), 3);
    let before = writes(&server);
    for action in [DifferenceAction::KeepMine, DifferenceAction::TakeTheirs] {
        let old = app.settle_one(&*id, &*mark, action);
        assert!(old.await.is_err());
    }
    look_again(app).await;
    assert_eq!(writes(&server), before);
    assert_eq!(app.sync().latest().differences.len(), 3);
    app.close().await;
}

/// The other order: the answer is noted while the comparison still waits for the platform,
/// so it is about what was shown. What has changed there meanwhile is not replaced or
/// deleted by it, and is asked about.
#[tokio::test(start_paused = true)]
async fn an_answer_noted_before_the_comparison_has_ended_replaces_nothing_unseen() {
    for (how, action, written) in [
        (Differ::ChangedThere, DifferenceAction::KeepMine, [0, 0, 0]),
        (
            Differ::TextChangedThere,
            DifferenceAction::TakeTheirs,
            [0, 0, 0],
        ),
        (
            Differ::ManyDeletedHere,
            DifferenceAction::KeepMine,
            [0, 0, 3],
        ),
        (
            Differ::ManyDeletedHere,
            DifferenceAction::TakeTheirs,
            [0, 0, 0],
        ),
    ] {
        let server = Server::new();
        let (bench, id, mark) = differing(&server, how).await;
        let app = &bench.app;
        let ours = app.calendar().latest().next.clone().unwrap().title;
        let (asked, let_go) = server.hold(LISTING);
        app.sync_now().await.unwrap();
        asked.await.unwrap();
        let before = writes(&server);
        app.settle_one(&*id, &*mark, action).await.unwrap();
        let (field, unseen, name) = match how {
            Differ::TextChangedThere => ("description", "- 4x20m 95%", ours.as_str()),
            _ => ("name", "Not seen yet", "Theirs"),
        };
        server.edit(name, |event| event[field] = unseen.into());
        let_go.send(()).unwrap();
        tokio::time::sleep(Duration::from_secs(60)).await;
        until(app, |s| !s.is_busy && s.waiting == 0).await;
        look_again(app).await;
        let now = writes(&server);
        assert_eq!([0, 1, 2].map(|i| now[i] - before[i]), written, "{how:?}");
        let is_there = server
            .behaviour
            .events
            .lock()
            .unwrap()
            .iter()
            .any(|event| event[field] == unseen);
        assert!(
            is_there,
            "{how:?}, {action:?}: what he had not seen is gone"
        );
        // All that were deleted here and left there are forgotten: nothing to ask.
        let is_left =
            matches!(how, Differ::ManyDeletedHere) && action == DifferenceAction::TakeTheirs;
        let differences = app.sync().latest().differences.clone();
        assert_eq!(differences.is_empty(), is_left, "{how:?}: {differences:?}");
        assert!(differences.iter().all(|d| d.mark != mark), "{how:?}");
        app.close().await;
    }
}

/// The comparison gives the page another question after the answer was looked up and before
/// it is noted.
#[tokio::test(start_paused = true)]
async fn an_answer_whose_question_is_replaced_right_before_it_is_noted_is_refused() {
    for (how, action) in [
        (Differ::ChangedThere, DifferenceAction::KeepMine),
        (Differ::TextChangedThere, DifferenceAction::TakeTheirs),
        (Differ::ManyDeletedHere, DifferenceAction::KeepMine),
        (Differ::ManyDeletedHere, DifferenceAction::TakeTheirs),
    ] {
        let server = Server::new();
        let (bench, id, mark) = differing(&server, how).await;
        let app = &bench.app;
        let ours = app.calendar().latest().next.clone().unwrap().title;
        let (asked, let_go) = server.hold(LISTING);
        app.sync_now().await.unwrap();
        asked.await.unwrap();
        let before = writes(&server);
        // The one thread that carries out commands is kept busy by another, so that the
        // answer cannot be looked up before the rider's next command waits behind it.
        let (skipped, release_skip) = hold_calendar_write(app);
        let first = TODAY.saturating_add(jiff::Span::new().days(20));
        let last = TODAY.saturating_add(jiff::Span::new().days(40));
        let others = app.store().read(|r| r.sessions_between(first, last));
        let others = others.unwrap();
        let skip = app.skip_session(others[1].id);
        skipped.await.unwrap();
        let answer = app.settle_one(&*id, &*mark, action);
        // It asks for the look-up, which waits; then the next command does.
        tokio::task::yield_now().await;
        let (moved, go_on) = hold_calendar_write(app);
        let other = &others[0];
        let moving = app.move_session(other.id, other.data.date.tomorrow().unwrap());
        release_skip.send(()).unwrap();
        // Now it is looked up, and the next command comes before it is noted.
        moved.await.unwrap();
        skip.await.unwrap();
        let mut answer = answer;
        assert!(answer.poll_now().is_none(), "{how:?}, {action:?}");
        match how {
            Differ::TextChangedThere => server.edit(&ours, |event| {
                event["description"] = "- 4x20m 95%".into();
            }),
            _ => server.edit("Theirs", |event| event["name"] = "Not seen yet".into()),
        }
        let_go.send(()).unwrap();
        block_until("the comparison has ended", || {
            server.requests("PUT") == before[1] + 1 && !is_anything_waiting(app)
        });
        go_on.send(()).unwrap();
        moving.await.unwrap();
        assert_eq!(told(answer.await), CHANGED, "{how:?}, {action:?}");
        let new = mark_of(app, &id);
        assert!(!new.is_empty() && new != mark, "{how:?}, {action:?}");
        look_again(app).await;
        let now = writes(&server);
        assert_eq!([0, 1, 2].map(|i| now[i] - before[i]), [0, 1, 0], "{how:?}");
        assert_eq!(mark_of(app, &id), new, "{how:?}, {action:?}");
        app.close().await;
    }
}

/// An answer that arrives when the calendar is not mirrored, or the account is gone, does
/// nothing, then or later; mirrored again, the same question has the same mark.
#[tokio::test(start_paused = true)]
async fn an_answer_without_a_mirror_or_an_account_does_nothing() {
    for how in [
        Differ::ChangedThere,
        Differ::DeletedThere,
        Differ::DeletedHere,
        Differ::ManyDeletedHere,
    ] {
        for leaves in [false, true] {
            let server = Server::new();
            let (bench, id, mark) = differing(&server, how).await;
            let app = &bench.app;
            let before = writes(&server);
            // Both on their way at once.
            if leaves {
                let left = app.disconnect_intervals();
                let answer = app.settle_one(&*id, &*mark, DifferenceAction::KeepMine);
                left.await.unwrap();
                assert!(answer.await.is_err(), "{how:?}");
                app.connect_intervals("i7", Secret::new(KEY)).await.unwrap();
                let early = app.settle_one(&*id, &*mark, DifferenceAction::KeepMine);
                assert!(early.await.is_err(), "{how:?}");
            } else {
                let off = app.set_setting("sync.calendar", SettingValue::Bool(false));
                let answer = app.settle_one(&*id, &*mark, DifferenceAction::KeepMine);
                off.await.unwrap();
                assert!(answer.await.is_err(), "{how:?}");
            }
            tokio::time::sleep(Duration::from_secs(3 * 3600)).await;
            assert_eq!(writes(&server), before, "{how:?}");
            app.set_setting("sync.calendar", SettingValue::Bool(true))
                .await
                .unwrap();
            until(app, |s| {
                !s.is_busy && s.differences.iter().any(|d| d.id == id)
            })
            .await;
            assert_eq!(mark_of(app, &id), mark, "{how:?}");
            assert_eq!(writes(&server), before, "{how:?}");
            app.close().await;
        }
    }
}

/// He is told to look again, so there has to be something new to look at: also while the
/// calendar is still being compared, which can take as long as the service does.
#[tokio::test(start_paused = true)]
async fn a_refused_answer_about_a_ride_shows_what_is_there_now() {
    let server = Server::new();
    let activity = |name: &str| {
        vec![
            json!({"id": "i55", "start_date_local": "2026-12-22T17:30:00",
            "type": "Ride", "name": name, "elapsed_time": 2700}),
        ]
    };
    *server.behaviour.activities.lock().unwrap() = activity("Evening ride");
    let bench = bench(&server);
    let app = &bench.app;
    bench.set_rider(190).await;
    common::follow_example(app).await;
    connect(app).await;
    let both = ["ride:i55"];
    until(app, |s| {
        let is_there = |id: &&str| s.differences.iter().any(|d| d.id == *id);
        both.iter().all(is_there) && s.waiting == 0 && !s.is_busy
    })
    .await;
    *server.behaviour.activities.lock().unwrap() = activity("Another name");
    let (looked, let_look) = server.hold("GET /api/v1/athlete/i7/activities?");
    let (asked, let_go) = server.hold_listing();
    app.sync_now().await.unwrap();
    looked.await.unwrap();
    // The areas are refreshed by the time a later command is answered.
    app.close_plan().await.unwrap();
    let_look.send(()).unwrap();
    asked.await.unwrap();
    // The rides are known by now, and the calendar is still being compared.
    let mut stuck = Vec::new();
    // As the page has them before any press: one refusal has all of it made again.
    let before = both.map(|id| mark_of(app, id));
    for (id, shown) in both.into_iter().zip(before) {
        let answer = app.settle_one(id, &*shown, DifferenceAction::TakeTheirs);
        assert_eq!(told(answer.await), CHANGED, "{id}");
        if mark_of(app, id) == shown {
            stuck.push(id);
        }
    }
    let_go.send(()).unwrap();
    until(app, |s| !s.is_busy).await;
    assert_eq!(stuck, [""; 0], "refused, and the page still shows the same");
    app.close().await;
}

/// The store fails on the third of four that are answered in one: nothing of it is noted, he
/// is told that it failed, and he can still answer.
#[tokio::test(start_paused = true)]
async fn an_answer_that_could_not_be_noted_is_still_to_be_given() {
    let server = Server::new();
    let (bench, id, mark) = differing(&server, Differ::ManyDeletedHere).await;
    let app = &bench.app;
    let before = writes(&server);
    let file = app.store().data_dir().root().join("coach.db");
    let database = rusqlite::Connection::open(file).unwrap();
    let is_third = "WHEN (SELECT count(*) FROM sync_state WHERE waiting_since IS NOT NULL) >= 2
         BEGIN SELECT RAISE(ABORT, 'no room'); END";
    for (name, event) in [("on_update", "UPDATE"), ("on_insert", "INSERT")] {
        let trigger = format!("CREATE TRIGGER {name} BEFORE {event} ON sync_state {is_third}");
        database.execute_batch(&trigger).unwrap();
    }
    let answer = app.settle_one(&*id, &*mark, DifferenceAction::KeepMine);
    assert!(answer.await.is_err());
    database
        .execute_batch("DROP TRIGGER on_update; DROP TRIGGER on_insert;")
        .unwrap();
    assert!(!is_anything_waiting(app), "none of it is noted");
    tokio::time::sleep(Duration::from_secs(60)).await;
    let state = until(app, |s| !s.is_busy && s.waiting == 0).await;
    assert_eq!(writes(&server), before);
    let shown = state.differences.iter().map(|d| (&*d.id, &*d.mark));
    assert_eq!(shown.collect::<Vec<_>>(), [(&*id, &*mark)]);
    app.close().await;
}

/// Kept and sent again, it is deleted there a second time: the answer to the first is none
/// to that.
#[tokio::test(start_paused = true)]
async fn an_answer_to_one_deletion_there_is_none_to_the_next() {
    let server = Server::new();
    let (bench, id, mark) = differing(&server, Differ::DeletedThere).await;
    let app = &bench.app;
    let keep = || app.settle_one(&*id, &*mark, DifferenceAction::KeepMine);
    keep().await.unwrap();
    look_again(app).await;
    assert_eq!(mark_of(app, &id), "");
    let session = session_named(&id);
    let sent = server.entry(session).unwrap();
    {
        let mut events = server.behaviour.events.lock().unwrap();
        events.retain(|event| event["id"] != sent["id"]);
    }
    look_again(app).await;
    let before = writes(&server);
    let _ = keep().await;
    look_again(app).await;
    assert_eq!(writes(&server), before, "sent again by an old answer");
    app.close().await;
}

/// In sync, with a session that has a duration; then that and the kind of entry are changed
/// there, `after` something else.
async fn otherwise_there(
    server: &Server,
    after: impl AsyncFnOnce(&App, Id<PlannedSession>),
) -> (Bench, Id<PlannedSession>) {
    let bench = bench(server);
    let app = &bench.app;
    same_rider(&bench).await;
    common::follow_example(app).await;
    let next = app.calendar().latest().next.clone().unwrap().id;
    // What has a workout is as long as that.
    let hour = |session: &mut PlannedSession| {
        session.workout = None;
        session.test = None;
        session.duration_s = Some(3600);
    };
    app.store().write(|writer| writer.edit(next, hour)).unwrap();
    connect(app).await;
    until_in_sync(app).await;
    assert_eq!(server.entry(next).unwrap()["moving_time"], 3600);
    after(app, next).await;
    server.edit_entry(next, |event| {
        event["moving_time"] = 7200.into();
        event["category"] = "NOTE".into();
    });
    look_again(app).await;
    (bench, next)
}

/// The duration and the kind of entry are read there like the rest: an answer given before
/// they were changed does not replace them.
#[tokio::test(start_paused = true)]
async fn an_answer_is_refused_when_the_duration_or_the_category_there_has_changed() {
    let server = Server::new();
    let mut shown = String::new();
    let differs = async |app: &App, id| {
        server.edit_entry(id, |event| event["name"] = "Theirs".into());
        look_again(app).await;
        shown = mark_of(app, &format!("session:{id}"));
    };
    let (bench, session) = otherwise_there(&server, differs).await;
    let app = &bench.app;
    assert_ne!(shown, "");
    let id = format!("session:{session}");
    let _ = app.settle_one(id, shown, DifferenceAction::KeepMine).await;
    look_again(app).await;
    let there = server.entry(session).unwrap();
    let there = ["moving_time", "category"].map(|key| there[key].clone());
    assert_eq!(there, [json!(7200), json!("NOTE")]);
    app.close().await;
}

/// The same without any question: he is asked, and until he answers nothing replaces them.
#[tokio::test(start_paused = true)]
async fn a_duration_or_a_category_changed_there_is_not_replaced_unasked() {
    let server = Server::new();
    let (bench, session) = otherwise_there(&server, async |_, _| {}).await;
    let app = &bench.app;
    let asked = app.sync().latest().differences.clone();
    let asked: Vec<_> = asked.iter().map(|d| (d.session, &*d.what_text)).collect();
    assert_eq!(
        asked,
        [(Some(session), "length changed and kind changed there")]
    );
    app.move_session(session, TODAY.tomorrow().unwrap())
        .await
        .unwrap();
    look_again(app).await;
    let there = server.entry(session).unwrap();
    let there = ["moving_time", "category"].map(|key| there[key].clone());
    assert_eq!(there, [json!(7200), json!("NOTE")]);
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn the_coach_does_not_decide_what_leaves_the_computer() {
    let server = Server::new();
    let bench = bench(&server);
    let app = &bench.app;
    app.connect_intervals("i7", Secret::new(KEY)).await.unwrap();
    for (key, value) in [
        ("sync.calendar", SettingValue::Bool(true)),
        ("sync.rides", SettingValue::Text("always".to_owned())),
    ] {
        let draft = Draft {
            changes: vec![Change::SetSetting(SettingChange {
                key: key.to_owned(),
                value,
            })],
            reason: "Handy.".to_owned(),
            evidence: Vec::new(),
            about: None,
            expires_at: None,
        };
        let error = app.propose_as_coach(draft).await.unwrap_err().to_string();
        assert!(error.contains("Only you can change"), "{error}");
    }
    app.close().await;
}

/// The same ride as if another recorder had written the file.
fn written_by(file: &[u8], recorder: &str) -> Vec<u8> {
    use rustyfit::profile::{mesgdef, typedef};
    let mut rest = file;
    let mut fit = rustyfit::Decoder::new().decode(&mut rest).unwrap().unwrap();
    for message in &mut fit.messages {
        if message.num == typedef::MesgNum::FILE_ID {
            let mut id = mesgdef::FileId::from(&*message);
            id.product_name = recorder.into();
            *message = id.into();
        }
    }
    let mut bytes = std::io::Cursor::new(Vec::new());
    let mut file = embedded_io_adapters::std::FromStd::new(&mut bytes);
    rustyfit::Encoder::new()
        .encode(&mut file, &mut fit)
        .unwrap();
    bytes.into_inner()
}

#[tokio::test(start_paused = true)]
async fn a_ride_of_his_history_is_never_offered_nor_sent_back() {
    let elsewhere = Bench::ready().await;
    let there = ride(&elsewhere).await;
    let path = elsewhere.app.fit_file(there).await.unwrap();
    let file = std::fs::read(path).unwrap();
    elsewhere.app.close().await;

    for (recorder, may_go) in [("Intervals.icu", false), ("Bryton", true)] {
        let server = Server::new();
        let bench = bench(&server);
        let app = &bench.app;
        bench.set_rider(190).await;
        // As he did: the files first, the account later.
        app.import("i1_Morning.fit", written_by(&file, recorder))
            .await
            .unwrap();
        connect(app).await;
        let always = SettingValue::Text("always".to_owned());
        app.set_setting(UPLOAD_RIDES.spec.key, always)
            .await
            .unwrap();
        let id = app.rides_between(TODAY, TODAY).await.unwrap()[0].id;
        app.open_ride(id).await.unwrap();
        let review = app.review().latest().ride().cloned().unwrap();
        let offered = |action: &str| {
            let offers = serde_json::to_value(&review.offers).unwrap();
            offers
                .as_array()
                .unwrap()
                .iter()
                .any(|offer| offer["action"] == action)
        };
        assert_eq!(
            (review.asks_to_upload, offered("upload")),
            (may_go, may_go),
            "{recorder}"
        );
        assert_eq!(offered("keep_here"), may_go);
        let told = (!may_go).then_some("Taken in from intervals.icu");
        assert_eq!(review.upload_text.as_deref(), told);
        // Whatever an interface sends.
        let answer = app.answer_upload(id, true).await;
        if may_go {
            answer.unwrap();
            until_in_sync(app).await;
        } else {
            let why = answer.unwrap_err().to_string();
            assert!(why.contains("came from intervals.icu"), "{why}");
            app.reindex_rides().await.unwrap();
            app.sync_now().await.unwrap();
            tokio::time::sleep(Duration::from_secs(4000)).await;
        }
        let sent = server.requests("POST /api/v1/athlete/i7/activities");
        assert_eq!(sent, usize::from(may_go), "{recorder}");
        app.close().await;
    }
}

/// A ride there, as the list of the platform has it.
fn there(id: &str, start: &str) -> Value {
    json!({"id": id, "start_date_local": start, "type": "VirtualRide", "name": "By hand",
        "elapsed_time": 40})
}

const RIDES: &str = "/api/v1/athlete/i7/activities";

/// The owner's case: rides of the app that he has uploaded by hand before the account was
/// connected, one of them seen there only through Strava.
#[tokio::test(start_paused = true)]
async fn rides_that_were_uploaded_by_hand_are_known_there() {
    let server = Server::new();
    let bench = bench(&server);
    let app = &bench.app;
    let review = || app.review().latest().ride().cloned().unwrap();
    bench.set_rider(190).await;
    bench.connect().await;
    let mut rides = Vec::new();
    for _ in 0..3 {
        let id = ride(&bench).await;
        rides.push((id, review().started_at));
        tokio::time::sleep(Duration::from_secs(1800)).await;
    }
    let [by_hand, through_strava, not_there] = rides[..] else {
        panic!("{rides:?}");
    };
    *server.behaviour.activities.lock().unwrap() = vec![
        there("i41", &by_hand.1.to_string()),
        json!({"id": "42", "start_date_local": through_strava.1.to_string(),
            "source": "STRAVA", "_note": "not available via the API"}),
    ];
    app.connect_intervals("i7", Secret::new(KEY)).await.unwrap();
    let state = until(app, |s| s.compared_unix_ms.is_some() && !s.is_busy).await;
    // Neither is a difference, and nothing was sent.
    assert!(of_kind(&state, DifferenceKind::Ride).is_none());
    assert_eq!(state.held_back_text, None);
    // The rider's figures there are others than here, which is nothing to settle.
    assert_eq!((&*state.status, state.last_sent_unix_ms), ("in sync", None));
    let says = async |id: Id<Ride>| {
        app.open_ride(id).await.unwrap();
        let ride = review();
        (
            ride.asks_to_upload,
            ride.upload_text.clone(),
            ride.upload_page.clone(),
        )
    };
    let page = |id: &str| Some(format!("https://intervals.icu/activities/{id}"));
    let known = || Some("Already on intervals.icu".to_owned());
    assert_eq!(says(by_hand.0).await, (false, known(), page("i41")));
    assert_eq!(says(through_strava.0).await, (false, known(), page("42")));
    assert_eq!(says(not_there.0).await, (true, None, None));

    // Whatever an interface sends, and whatever the rule: they do not go.
    for (id, _) in [by_hand, through_strava] {
        app.answer_upload(id, true).await.unwrap();
    }
    connect(app).await;
    let always = SettingValue::Text("always".to_owned());
    app.set_setting(UPLOAD_RIDES.spec.key, always)
        .await
        .unwrap();
    app.sync_now().await.unwrap();
    tokio::time::sleep(Duration::from_secs(4000)).await;
    // Without the account nothing is said of it; back at it, it is known at once.
    app.disconnect_intervals().await.unwrap();
    assert_eq!(says(by_hand.0).await, (false, None, None));
    app.connect_intervals("i7", Secret::new(KEY)).await.unwrap();
    assert_eq!(says(by_hand.0).await, (false, known(), page("i41")));
    assert_eq!(server.requests("POST"), 0);
    app.close().await;
}

/// He is offline while he rides, and uploads the ride by hand before the app is online again.
#[tokio::test(start_paused = true)]
async fn a_ride_saved_offline_is_compared_before_it_is_sent() {
    let server = Server::new();
    let bench = bench(&server);
    let app = &bench.app;
    let review = || app.review().latest().ride().cloned().unwrap();
    bench.set_rider(190).await;
    bench.connect().await;
    connect(app).await;
    until(app, |s| s.compared_unix_ms.is_some() && !s.is_busy).await;
    // It has just been looked there, so that is not due for an hour.
    server.says(503);
    ride(&bench).await;
    until(app, |s| s.waiting == 1 && s.problem.is_some() && !s.is_busy).await;
    let start = review().started_at.to_string();
    *server.behaviour.activities.lock().unwrap() = vec![there("i41", &start)];
    server.says(0);
    let posts = || server.requests(&format!("POST {RIDES}"));
    until(app, |s| s.waiting == 0 && !s.is_busy).await;
    upload_says(app, "Already on intervals.icu").await;
    assert_eq!(posts(), 0);

    // By the rule, right away: not there, so it goes, and once.
    tokio::time::sleep(Duration::from_secs(900)).await;
    ride(&bench).await;
    upload_says(app, "Uploaded to intervals.icu").await;
    app.sync_now().await.unwrap();
    tokio::time::sleep(Duration::from_secs(4000)).await;
    assert_eq!(posts(), 1);
    app.close().await;
}

/// He connects the account long after: it is looked as far back as there is a ride to ask
/// about, once.
#[tokio::test(start_paused = true)]
async fn an_old_ride_is_looked_for_when_the_account_is_new() {
    let server = Server::new();
    let bench = bench(&server);
    bench.set_rider(190).await;
    bench.connect().await;
    let id = ride(&bench).await;
    let start = bench.app.review().latest().ride().unwrap().started_at;
    bench.app.close().await;
    *server.behaviour.activities.lock().unwrap() = vec![
        there("i41", &start.to_string()),
        there("i40", "2026-12-22T09:00:00"),
    ];

    let later = TODAY.saturating_add(jiff::Span::new().days(90));
    let mut again = options(&bench.root, &bench.sim, clock(later));
    again.intervals_server = Some(server.address.clone());
    let app = App::attach(again).unwrap();
    app.connect_intervals("i7", Secret::new(KEY)).await.unwrap();
    let state = until(&app, |s| s.compared_unix_ms.is_some() && !s.is_busy).await;
    app.open_ride(id).await.unwrap();
    let review = app.review().latest().ride().cloned().unwrap();
    assert!(!review.asks_to_upload);
    assert_eq!(
        review.upload_text.as_deref(),
        Some("Already on intervals.icu")
    );
    // What else was there so long ago is not told: only the last weeks are.
    assert!(of_kind(&state, DifferenceKind::Ride).is_none());
    let from = |day: &str| server.requests(&format!("GET {RIDES}?oldest={day}"));
    assert_eq!((from("2026-12-21"), from("2027-02-20")), (1, 0));
    tokio::time::sleep(Duration::from_secs(4000)).await;
    assert_eq!((from("2026-12-21"), from("2027-02-20")), (1, 1));
    app.close().await;
}

/// Waits until the ride on show says this of how it felt.
async fn annotation_says(app: &App, expected: &str) {
    let mut review = app.review();
    let wait = review.until(|state| {
        state
            .ride()
            .is_some_and(|ride| ride.annotation_text.as_deref() == Some(expected))
    });
    let shown = tokio::time::timeout(Duration::from_secs(20), wait).await;
    assert!(
        shown.is_ok_and(|shown| shown.is_some()),
        "not {expected:?} but {:?}",
        app.review()
            .latest()
            .ride()
            .map(|ride| ride.annotation_text.clone())
    );
}

#[tokio::test(start_paused = true)]
async fn how_it_felt_follows_the_ride_and_replaces_nothing_there() {
    let server = Server::new();
    server
        .behaviour
        .activity
        .lock()
        .unwrap()
        .insert("description".to_owned(), "His own words".into());
    let bench = bench(&server);
    let app = &bench.app;
    let review = || app.review().latest().ride().cloned().unwrap();
    bench.set_rider(190).await;
    bench.connect().await;
    connect(app).await;
    let id = ride(&bench).await;
    upload_says(app, "Uploaded to intervals.icu").await;
    assert_eq!(review().annotation_state, None);
    assert_eq!(review().annotation_text, None);

    // Said after the ride has gone.
    app.annotate_ride(id, Annotation::Feel(Some(2)))
        .await
        .unwrap();
    annotation_says(app, "How it felt is on intervals.icu").await;
    assert_eq!(review().annotation_state, Some(AnnotationWord::Sent));
    let upload = review().upload_text.clone();
    assert!(upload.unwrap().starts_with("Uploaded to"));

    // He has said another effort there.
    server
        .behaviour
        .activity
        .lock()
        .unwrap()
        .insert("icu_rpe".to_owned(), 9.into());
    app.annotate_ride(id, Annotation::Effort(Some(6)))
        .await
        .unwrap();
    annotation_says(
        app,
        "intervals.icu has another effort (9 of 10) for this ride, kept there",
    )
    .await;
    assert_eq!(review().annotation_state, Some(AnnotationWord::Kept));

    // A note does not go over words that are there, and nothing cleared here clears there.
    app.annotate_ride(id, Annotation::Note("Legs fine".to_owned()))
        .await
        .unwrap();
    annotation_says(
        app,
        "intervals.icu has another effort (9 of 10) and description for this ride, kept there",
    )
    .await;
    app.annotate_ride(id, Annotation::Feel(None)).await.unwrap();
    tokio::time::sleep(Duration::from_secs(4000)).await;
    assert_eq!(
        *server.behaviour.changes.lock().unwrap(),
        [json!({"feel": 2})]
    );
    let activity = server.behaviour.activity.lock().unwrap().clone();
    assert_eq!(activity["description"], "His own words");
    assert_eq!(
        (&activity["feel"], &activity["icu_rpe"]),
        (&json!(2), &json!(9))
    );
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn what_is_said_of_a_ride_found_there_stays_here_if_rides_are_never_to_go() {
    let server = Server::new();
    let bench = bench(&server);
    let app = &bench.app;
    let review = || app.review().latest().ride().cloned().unwrap();
    bench.set_rider(190).await;
    bench.connect().await;
    let id = ride(&bench).await;
    let start = review().started_at.to_string();
    *server.behaviour.activities.lock().unwrap() = vec![there("i41", &start)];
    connect(app).await;
    let never = SettingValue::Text("never".to_owned());
    app.set_setting(UPLOAD_RIDES.spec.key, never).await.unwrap();
    app.open_ride(id).await.unwrap();
    upload_says(app, "Already on intervals.icu").await;
    app.annotate_ride(id, Annotation::Feel(Some(2)))
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_secs(4000)).await;
    assert_eq!(review().annotation_text, None);
    assert_eq!(app.sync().latest().waiting, 0);
    assert!(server.behaviour.changes.lock().unwrap().is_empty());

    // He thinks otherwise: it goes.
    app.reset_setting(UPLOAD_RIDES.spec.key).await.unwrap();
    app.sync_now().await.unwrap();
    annotation_says(app, "How it felt is on intervals.icu").await;
    assert_eq!(
        *server.behaviour.changes.lock().unwrap(),
        [json!({"feel": 2})]
    );
    app.close().await;
}

// ---- Independent review of the plans in weeks ---------------------------------------

/// Whatever takes a plan's sessions off the calendar takes them off intervals.icu, too. The
/// rider settles that by his yes: so every question that leads there says it.
#[tokio::test(start_paused = true)]
async fn whoever_is_asked_to_take_a_plan_off_is_told_that_it_leaves_intervals_too() {
    let server = Server::new();
    let bench = bench(&server);
    let app = &bench.app;
    let plan = common::follow_example(app).await;
    connect(app).await;
    until_in_sync(app).await;
    let mut silent = Vec::new();
    let row = app.plan().latest().plans[0].clone();
    for offer in row
        .offers
        .iter()
        .filter(|offer| ["Stop following", "Delete"].contains(&&*offer.label))
    {
        let asks = offer.confirm_text.clone().unwrap();
        if !asks.contains("intervals.icu") {
            silent.push(asks);
        }
    }
    let file = app.store().read(|r| r.export_plan(plan)).unwrap();
    for change in [
        Change::StopPlan {
            id: plan,
            revision: None,
        },
        Change::RemovePlan {
            id: plan,
            revision: None,
        },
        Change::RewritePlan {
            id: plan,
            revision: None,
            plan: file,
            follow: None,
        },
    ] {
        let draft = Draft {
            changes: vec![change],
            reason: "r".to_owned(),
            evidence: Vec::new(),
            about: None,
            expires_at: None,
        };
        let made = app.propose_as_coach(draft).await.unwrap();
        let proposals = app.proposals().latest();
        let card = proposals.find(made.id).unwrap();
        let preview = app.proposal_preview(made.id).await.unwrap().unwrap();
        let said = format!(
            "{} {} {}",
            card.changes.join(" "),
            card.warnings.join(" "),
            preview.summary.join(" ")
        );
        if !said.contains("intervals.icu") {
            silent.push(said);
        }
    }
    let there = server.behaviour.events.lock().unwrap().len();
    app.delete_plan(plan).await.unwrap();
    tokio::time::sleep(Duration::from_secs(60)).await;
    until(app, |s| s.waiting == 0 && !s.is_busy).await;
    let deleted = server.requests("DELETE");
    assert_eq!(deleted, there);
    assert!(
        silent.is_empty(),
        "{deleted} events were deleted there, and nothing of that in: {silent:#?}"
    );
    app.close().await;
}

/// Without the mirror nothing of the calendar is at intervals.icu, so no question says that
/// anything leaves it: neither the list's, nor a session's, nor the coach's cards.
#[tokio::test(start_paused = true)]
async fn a_calendar_that_is_not_mirrored_is_taken_off_nowhere_else() {
    let server = Server::new();
    let bench = bench(&server);
    let app = &bench.app;
    let plan = common::follow_example(app).await;
    app.open_plan(plan).await.unwrap();
    let mut said = vec![format!("{:?}", app.plan().latest().plans[0].offers)];
    said.push(format!("{:?}", app.open_plan_state().latest()));
    let stop = Change::StopPlan {
        id: plan,
        revision: None,
    };
    let draft = Draft {
        changes: vec![stop],
        reason: "r".to_owned(),
        evidence: Vec::new(),
        about: None,
        expires_at: None,
    };
    let made = app.propose_as_coach(draft).await.unwrap();
    let card = app.proposals().latest().find(made.id).unwrap().clone();
    let preview = app.proposal_preview(made.id).await.unwrap().unwrap();
    said.push(format!("{:?} {:?}", card.warnings, preview.summary));
    assert!(
        !said
            .iter()
            .any(|text| text.contains("taken off intervals.icu")),
        "{said:#?}"
    );
    app.close().await;
}

/// The card of a proposal that takes a plan off a mirrored calendar says once that it leaves
/// intervals.icu too, with its details unfolded as well.
#[tokio::test(start_paused = true)]
async fn a_card_says_once_that_intervals_loses_the_sessions_too() {
    let server = Server::new();
    let bench = bench(&server);
    let app = &bench.app;
    let plan = common::follow_example(app).await;
    connect(app).await;
    until_in_sync(app).await;
    let stop = Change::StopPlan {
        id: plan,
        revision: None,
    };
    let draft = Draft {
        changes: vec![stop],
        reason: "r".to_owned(),
        evidence: Vec::new(),
        about: None,
        expires_at: None,
    };
    let made = app.propose_as_coach(draft).await.unwrap();
    let card = app.proposals().latest().find(made.id).unwrap().clone();
    let preview = app.proposal_preview(made.id).await.unwrap().unwrap();
    let unfolded: Vec<&String> = card
        .changes
        .iter()
        .chain(&card.warnings)
        .chain(&preview.summary)
        .filter(|line| line.contains("taken off intervals.icu"))
        .collect();
    assert_eq!(unfolded.len(), 1, "{unfolded:?}");
    app.close().await;
}

/// The coach's card for one session taken off the calendar: its event goes as well.
#[tokio::test(start_paused = true)]
async fn the_card_that_takes_one_session_off_says_that_it_leaves_intervals_too() {
    let server = Server::new();
    let bench = bench(&server);
    let app = &bench.app;
    common::follow_example(app).await;
    connect(app).await;
    until_in_sync(app).await;
    let id = app.calendar().latest().next.clone().unwrap().id;
    let removal = Draft {
        changes: vec![Change::RemoveSession { id, revision: None }],
        reason: "r".to_owned(),
        evidence: Vec::new(),
        about: None,
        expires_at: None,
    };
    let made = app.propose_as_coach(removal).await.unwrap();
    let card = app.proposals().latest().find(made.id).unwrap().clone();
    app.accept(made.id).await.unwrap();
    tokio::time::sleep(Duration::from_secs(60)).await;
    assert_eq!(server.requests("DELETE"), 1);
    let said = [card.changes, card.warnings].concat();
    assert!(
        said.iter().any(|line| line.contains("intervals.icu")),
        "its event was deleted there, and the card said: {said:?}"
    );
    app.close().await;
}

const RIDDEN: &str = "Finish or discard the current ride first.";

/// He deleted at intervals.icu the session that he is riding, and takes that over: it waits
/// until the ride is saved, like every other way to lose it.
#[tokio::test(start_paused = true)]
async fn a_deletion_taken_over_from_there_waits_for_the_ride() {
    let server = Server::new();
    let bench = bench(&server);
    let app = &bench.app;
    common::follow_example(app).await;
    bench.set_rider(190).await;
    bench.connect().await;
    connect(app).await;
    until_in_sync(app).await;
    let next = app.calendar().latest().next.clone().unwrap();
    app.choose(RideChoice::Session(next.id)).await.unwrap();
    let mut preparation = app.preparation();
    preparation.until(|state| state.can_start).await.unwrap();
    app.start_ride().await.unwrap();
    bench.ride_for(Duration::from_secs(60)).await;
    {
        let mut events = server.behaviour.events.lock().unwrap();
        events.retain(|event| event["name"] != next.title.as_str());
    }
    app.sync_now().await.unwrap();
    let is_gone = |s: &SyncOverview| {
        let gone = s.differences.iter().find(|d| d.name == next.title);
        gone.cloned()
    };
    let shown = is_gone(&*until(app, |s| is_gone(s).is_some()).await).unwrap();
    let settled = app.settle_one(&*shown.id, &*shown.mark, DifferenceAction::TakeTheirs);
    assert_eq!(told(settled.await), RIDDEN);
    assert!(app.proposals().latest().pending.is_empty());
    assert!(app.store().read(|r| r.get(next.id)).is_ok());
    let end = bench.end().await;
    let entry = app.store().read(|r| r.get(next.id)).unwrap();
    assert_eq!(entry.data.ride, end.ride);
    app.close().await;
}

/// The rider's own question before he deletes one session says it as well.
#[tokio::test(start_paused = true)]
async fn the_question_before_one_session_is_deleted_says_that_it_leaves_intervals() {
    let server = Server::new();
    let bench = bench(&server);
    let app = &bench.app;
    common::follow_example(app).await;
    let question = || {
        let calendar = app.calendar().latest().clone();
        let next = calendar.next.as_ref().unwrap().id;
        let days = calendar.weeks.iter().flat_map(|week| week.days.iter());
        let mut cards = days.flat_map(|day| day.cards.iter());
        let card = cards.find(|card| card.session == Some(next)).unwrap();
        let mut asked = card.offers.iter().filter_map(|o| o.confirm_text.clone());
        asked.next().unwrap()
    };
    assert!(!question().contains("intervals.icu"));
    connect(app).await;
    until_in_sync(app).await;
    // The calendar is told again as soon as it is mirrored.
    tokio::time::sleep(Duration::from_secs(60)).await;
    let question = question();
    assert!(question.contains("intervals.icu"), "{question}");
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_workout_changed_in_the_sessions_to_come_reaches_the_mirror_as_their_edits() {
    let server = Server::new();
    let bench = bench(&server);
    let app = &bench.app;
    bench.set_rider(190).await;
    common::follow_example(app).await;
    connect(app).await;
    until_in_sync(app).await;
    let posted = server.requests("POST /api/v1/athlete/i7/events");
    let described = || -> Vec<Value> {
        let events = server.behaviour.events.lock().unwrap();
        events.iter().map(|e| e["description"].clone()).collect()
    };
    let before = described();
    let entries = app
        .store()
        .read(|reader| reader.all::<PlannedSession>())
        .unwrap();
    let to_come = |id| {
        entries
            .iter()
            .filter(|e| e.data.date >= TODAY && e.data.status != SessionStatus::Done)
            .filter(|e| {
                let origin = e.data.workout.as_ref().and_then(|w| w.origin);
                origin.is_some_and(|origin| origin.id == id)
            })
            .count()
    };
    let (used, sessions) = app
        .library()
        .latest()
        .workouts
        .iter()
        .map(|card| (card.id, to_come(card.id)))
        .max_by_key(|(_, sessions)| *sessions)
        .unwrap();
    assert!(sessions > 1);

    let send = async |command: Value| {
        let command: Command = serde_json::from_value(command).unwrap();
        app.dispatch(command).await.unwrap();
    };
    let alter_and_save = async || {
        send(serde_json::json!({"open_workout_editor": {"of": {"edit": used}}})).await;
        let editor = app.workout_editor().latest();
        let step = editor.editor.as_ref().unwrap().rows[0].id;
        let change = serde_json::json!({"step": {"id": step, "change": {"minutes": 33}}});
        send(serde_json::json!({"change_workout_draft": {"change": change}})).await;
        send(serde_json::json!("save_workout_draft")).await;
    };

    // Asked, nothing goes; kept as a copy, nothing goes either.
    alter_and_save().await;
    send(serde_json::json!("save_workout_draft_as_copy")).await;
    tokio::time::sleep(Duration::from_secs(60)).await;
    assert_eq!(server.requests("PUT"), 0);

    alter_and_save().await;
    send(serde_json::json!("save_workout_draft_in_sessions")).await;
    let mut sync = app.sync();
    sync.until(|state| state.waiting > 0 || state.is_busy)
        .await
        .unwrap();
    until_in_sync(app).await;
    assert_eq!(server.requests("PUT /api/v1/athlete/i7/events/"), sessions);
    assert_eq!(server.requests("POST /api/v1/athlete/i7/events"), posted);
    assert_eq!(server.requests("DELETE"), 0);
    let after = described();
    let changed = before.iter().zip(&after).filter(|(a, b)| a != b).count();
    assert_eq!((before.len(), changed), (after.len(), sessions));
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn steps_left_there_are_asked_about_again_before_a_changed_workout_replaces_them() {
    let server = Server::new();
    let bench = bench(&server);
    let app = &bench.app;
    same_rider(&bench).await;
    common::follow_example(app).await;
    connect(app).await;
    until_in_sync(app).await;
    let next = app.calendar().latest().next.clone().unwrap();
    let (id, mark) = differ(&server, app, Differ::TextChangedThere).await;
    app.settle_one(&*id, &*mark, DifferenceAction::TakeTheirs)
        .await
        .unwrap();
    until_in_sync(app).await;
    let used = app.store().read(|reader| reader.get(next.id)).unwrap();
    let used = used.data.workout.unwrap().origin.unwrap().id;
    let send = async |command: Value| {
        let command: Command = serde_json::from_value(command).unwrap();
        app.dispatch(command).await.unwrap();
    };
    send(serde_json::json!({"open_workout_editor": {"of": {"edit": used}}})).await;
    let step = app.workout_editor().latest().editor.as_ref().unwrap().rows[0].id;
    let change = serde_json::json!({"step": {"id": step, "change": {"minutes": 33}}});
    send(serde_json::json!({"change_workout_draft": {"change": change}})).await;
    send(serde_json::json!("save_workout_draft")).await;
    send(serde_json::json!("save_workout_draft_in_sessions")).await;
    let is_asked = |s: &SyncOverview| of_kind(s, DifferenceKind::SessionChangedBoth).is_some();
    until(app, |s| is_asked(s) && s.waiting == 0 && !s.is_busy).await;
    let events = server.behaviour.events.lock().unwrap().clone();
    let theirs = events.iter().find(|e| e["name"] == next.title.as_str());
    assert_eq!(theirs.unwrap()["description"], "- 3x20m 95%");
    app.close().await;
}

// ---- A session moved to a day that is over (issue 109) --------------------------------

/// The day of the entry of a session there.
fn day_there(server: &Server, id: Id<PlannedSession>) -> String {
    let start = server.entry(id).unwrap()["start_date_local"].clone();
    start.as_str().unwrap()[..10].to_owned()
}

/// An app in sync with the example plan; and its next session.
async fn in_sync_with_the_next(server: &Server) -> (Bench, Id<PlannedSession>) {
    let bench = bench(server);
    same_rider(&bench).await;
    common::follow_example(&bench.app).await;
    connect(&bench.app).await;
    until_in_sync(&bench.app).await;
    let next = bench.app.calendar().latest().next.clone().unwrap().id;
    (bench, next)
}

/// Moved while the two sides are compared, or compared again while the move is being
/// sent: it goes there once, and nothing is asked.
#[tokio::test(start_paused = true)]
async fn a_move_into_the_past_is_sent_once_and_asks_nothing() {
    let yesterday = TODAY.yesterday().unwrap();
    for held in [LISTING, "PUT"] {
        let server = Server::new();
        let (bench, next) = in_sync_with_the_next(&server).await;
        let app = &bench.app;
        let before = writes(&server);
        let (asked, let_go) = server.hold(held);
        if held == LISTING {
            app.sync_now().await.unwrap();
        } else {
            app.move_session(next, yesterday).await.unwrap();
        }
        asked.await.unwrap();
        if held == LISTING {
            app.move_session(next, yesterday).await.unwrap();
        } else {
            app.sync_now().await.unwrap();
        }
        let_go.send(()).unwrap();
        tokio::time::sleep(Duration::from_secs(60)).await;
        look_again(app).await;
        look_again(app).await;
        assert_eq!(day_there(&server, next), yesterday.to_string(), "{held}");
        let now = writes(&server);
        let written = [0, 1, 2].map(|i| now[i] - before[i]);
        assert_eq!(written, [0, 1, 0], "{held}");
        let state = app.sync().latest();
        assert_eq!(state.differences, [], "{held}");
        assert_eq!(state.status, "in sync", "{held}");
        app.close().await;
    }
}

/// Changed there as well: nothing is replaced until he has said, and then it goes once.
#[tokio::test(start_paused = true)]
async fn a_move_into_the_past_of_one_changed_there_waits_for_the_rider() {
    let yesterday = TODAY.yesterday().unwrap();
    let server = Server::new();
    let (bench, next) = in_sync_with_the_next(&server).await;
    let app = &bench.app;
    server.edit_entry(next, |event| event["name"] = "Theirs".into());
    let before = writes(&server);
    app.move_session(next, yesterday).await.unwrap();
    look_again(app).await;
    assert_eq!(writes(&server), before);
    let state = app.sync().latest();
    let shown = of_kind(&state, DifferenceKind::SessionChangedBoth).unwrap();
    app.settle_one(&*shown.id, &*shown.mark, DifferenceAction::KeepMine)
        .await
        .unwrap();
    look_again(app).await;
    assert_eq!(day_there(&server, next), yesterday.to_string());
    assert_eq!(server.requests("PUT"), before[1] + 1);
    assert_eq!(app.sync().latest().differences, []);
    app.close().await;
}

// ---- Reading of issue 109's cure ------------------------------------------------------

/// Taken back with "Undo" after it was sent: it is there again on its day, by one more
/// request.
#[tokio::test(start_paused = true)]
async fn a_move_into_the_past_that_is_undone_is_undone_there() {
    let yesterday = TODAY.yesterday().unwrap();
    let server = Server::new();
    let (bench, next) = in_sync_with_the_next(&server).await;
    let app = &bench.app;
    let (day, before) = (day_there(&server, next), writes(&server));
    let moved = app.move_session(next, yesterday).await.unwrap().unwrap();
    look_again(app).await;
    assert_eq!(day_there(&server, next), yesterday.to_string());
    let undo = Value::Object(moved.undo.command.unwrap());
    app.dispatch(serde_json::from_value(undo).unwrap())
        .await
        .unwrap();
    look_again(app).await;
    look_again(app).await;
    assert_eq!(day_there(&server, next), day);
    assert_eq!(writes(&server), [before[0], before[1] + 2, before[2]]);
    assert_eq!(app.sync().latest().differences, []);
    app.close().await;
}

/// Changed there and shown, and then moved here into the past. An answer right after the
/// move is about what is still there, and counts. Once it was looked again, it is changed on
/// both sides, and the answer to what was shown before does not count.
#[tokio::test(start_paused = true)]
async fn an_answer_from_before_a_move_into_the_past_counts_until_it_is_asked_anew() {
    let yesterday = TODAY.yesterday().unwrap();
    for is_asked_anew in [false, true] {
        let server = Server::new();
        let (bench, next) = in_sync_with_the_next(&server).await;
        let app = &bench.app;
        let there = day_there(&server, next);
        server.edit_entry(next, |event| event["name"] = "Theirs".into());
        look_again(app).await;
        let shown_as = |kind| of_kind(&app.sync().latest(), kind).unwrap().clone();
        let shown = shown_as(DifferenceKind::SessionChanged);
        let settle = |shown: &SyncDifference, action| {
            app.settle_one(shown.id.as_str(), shown.mark.as_str(), action)
        };
        let before = writes(&server);
        app.move_session(next, yesterday).await.unwrap();
        if !is_asked_anew {
            settle(&shown, DifferenceAction::KeepMine).await.unwrap();
            look_again(app).await;
            assert_eq!(day_there(&server, next), yesterday.to_string());
            assert_eq!(writes(&server), [before[0], before[1] + 1, before[2]]);
            assert_eq!(app.sync().latest().differences, []);
            app.close().await;
            continue;
        }
        look_again(app).await;
        for action in [DifferenceAction::KeepMine, DifferenceAction::TakeTheirs] {
            settle(&shown, action).await.unwrap_err();
        }
        look_again(app).await;
        assert_eq!(writes(&server), before);
        // Theirs, taken over, is there and here on its day.
        let shown = shown_as(DifferenceKind::SessionChangedBoth);
        settle(&shown, DifferenceAction::TakeTheirs).await.unwrap();
        look_again(app).await;
        let ours = app.store().read(|r| r.get(next)).unwrap().data;
        assert_eq!((&*ours.title, ours.date.to_string()), ("Theirs", there));
        assert_eq!(server.entry(next).unwrap()["name"], "Theirs");
        assert_eq!(day_there(&server, next), ours.date.to_string());
        assert_eq!(app.sync().latest().differences, []);
        app.close().await;
    }
}

/// Moved while the calendar is not mirrored. Before he has it mirrored again he is told how
/// many sessions go there at once.
#[tokio::test(start_paused = true)]
async fn a_move_into_the_past_is_told_before_the_calendar_is_mirrored_again() {
    let server = Server::new();
    let (bench, next) = in_sync_with_the_next(&server).await;
    let app = &bench.app;
    let mirror = |is: bool| app.set_setting("sync.calendar", SettingValue::Bool(is));
    mirror(false).await.unwrap();
    app.move_session(next, TODAY.yesterday().unwrap())
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_secs(60)).await;
    let before = writes(&server);
    let told = app.sync().latest().would_mirror;
    mirror(true).await.unwrap();
    look_again(app).await;
    let sent = writes(&server)[1] - before[1];
    assert_eq!(told, Some(u32::try_from(sent).unwrap()));
    app.close().await;
}

// ---- The list of differences ----------------------------------------------------------

#[tokio::test(start_paused = true)]
async fn a_session_deleted_here_is_a_row_with_its_question() {
    let server = Server::new();
    let (bench, id, _) = differing(&server, Differ::DeletedHere).await;
    let app = &bench.app;
    let state = app.sync().latest();
    let shown = state.differences.iter().find(|d| d.id == id).unwrap();
    assert_eq!(
        row(shown),
        [
            "Theirs",
            "Tue 22 Dec",
            "deleted here",
            "Deleted",
            "Still there, changed"
        ]
    );
    assert_eq!(labels(shown), ["Delete it there too", "Leave it there"]);
    assert_eq!(captions(shown), ["deletes it there", "stays only there"]);
    assert_eq!(
        [shown.here.effect, shown.there.effect],
        [DifferenceEffect::DeletesThere, DifferenceEffect::Leaves]
    );
    // There is no card of it in the calendar.
    assert_eq!((shown.session, &shown.session_text), (None, &None));
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn several_deleted_here_are_one_row_that_asks_for_all() {
    let server = Server::new();
    let (bench, id, _) = differing(&server, Differ::ManyDeletedHere).await;
    let app = &bench.app;
    let state = app.sync().latest();
    let shown = state.differences.iter().find(|d| d.id == id).unwrap();
    assert_eq!(
        [&*shown.name, &shown.what_text, &shown.here.text],
        ["4 sessions", "deleted here", "Deleted"]
    );
    assert!(
        shown.day_text.as_ref().unwrap().contains(" to "),
        "{shown:?}"
    );
    assert_eq!(labels(shown), ["Delete them there too", "Leave them there"]);
    assert_eq!(captions(shown), ["deletes them there", "stay only there"]);
    // One row, one to settle.
    assert_eq!(state.state_text, "1 to settle");
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn what_is_left_as_it_is_is_asked_again_only_when_it_changes_there() {
    let activity = |name: &str| {
        vec![
            json!({"id": "i55", "start_date_local": "2026-12-22T09:00:00", "type": "Ride",
                "name": name, "elapsed_time": 2700}),
        ]
    };
    let server = Server::new();
    *server.behaviour.activities.lock().unwrap() = activity("Sunday ride");
    let bench = bench(&server);
    let app = &bench.app;
    app.connect_intervals("i7", Secret::new(KEY)).await.unwrap();
    until(app, |s| s.differences.len() == 1).await;

    for id in ["ride:i55"] {
        app.settle_one(id, mark_of(app, id), DifferenceAction::Leave)
            .await
            .unwrap();
        assert_eq!(mark_of(app, id), "", "{id}");
    }
    let state = app.sync().latest();
    assert_eq!(state.state_text, "in sync");
    assert_eq!(state.account_text, "Connected · in sync");
    assert_eq!(state.differences_text, None);
    // Nothing of it went anywhere.
    assert_eq!(writes(&server), [0, 0, 0]);

    // Looked at again, and by another run of the app: still left. So it is when only ours
    // changes.
    app.sync_now().await.unwrap();
    tokio::time::sleep(Duration::from_secs(60)).await;
    bench.set_rider(185).await;
    assert!(app.sync().latest().differences.is_empty());
    app.close().await;
    let mut again = options(&bench.root, &bench.sim, clock(TODAY));
    again.intervals_server = Some(server.address.clone());
    let app = &App::attach(again).unwrap();
    until(app, |s| s.compared_unix_ms.is_some() && !s.is_busy).await;
    assert!(app.sync().latest().differences.is_empty());

    // Changed there, it is asked about again; and so it is when it then changes back.
    *server.behaviour.activities.lock().unwrap() = activity("Another name");
    app.sync_now().await.unwrap();
    let ids =
        |s: &SyncOverview| -> Vec<String> { s.differences.iter().map(|d| d.id.clone()).collect() };
    let state = until(app, |s| s.differences.len() == 1 && !s.is_busy).await;
    assert_eq!(ids(&state), ["ride:i55"]);
    *server.behaviour.activities.lock().unwrap() = activity("Sunday ride");
    app.sync_now().await.unwrap();
    let state = until(app, |s| s.differences.len() == 1 && !s.is_busy).await;
    assert_eq!(ids(&state), ["ride:i55"]);
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn only_rides_can_be_left() {
    let server = Server::new();
    let (bench, id, mark) = differing(&server, Differ::ChangedThere).await;
    let app = &bench.app;
    let leave = app.settle_one(&*id, &*mark, DifferenceAction::Leave);
    assert_eq!(
        told(leave.await),
        "That cannot be done about this difference."
    );
    assert_eq!(mark_of(app, &id), mark);
    app.close().await;
}

/// Saying that a ride from a file was a session, parting them and taking the link back
/// write nothing there: the session keeps the day it has there, and the ride is not sent.
#[tokio::test(start_paused = true)]
async fn linking_a_ride_from_a_file_writes_nothing_there() {
    let bytes = {
        let bench = Bench::ready().await;
        let id = ride(&bench).await;
        std::fs::read(bench.app.fit_file(id).await.unwrap()).unwrap()
    };
    let server = Server::new();
    let bench = bench(&server);
    let app = &bench.app;
    // The figures are those of the account, so that nothing is asked about them.
    bench.set_rider(200).await;
    app.set_figure(ProfileValue::MaxHeartRate(191), None)
        .await
        .unwrap();
    common::follow_example(app).await;
    connect(app).await;
    let always = SettingValue::Text("always".to_owned());
    app.set_setting(UPLOAD_RIDES.spec.key, always)
        .await
        .unwrap();
    until_in_sync(app).await;
    let weeks = app
        .weeks_between(TODAY.tomorrow().unwrap(), TODAY.tomorrow().unwrap())
        .await
        .unwrap();
    let later = weeks
        .iter()
        .flat_map(|week| &week.days)
        .filter(|day| day.date > TODAY)
        .find_map(|day| day.cards.iter().find_map(|card| card.session))
        .unwrap();
    let day = app.planned_session(later).await.unwrap().data.date;
    let FileImport::Ride { ride, .. } = app.import("ride.fit", bytes).await.unwrap() else {
        panic!("not a ride");
    };
    let writes = || ["POST", "PUT", "DELETE"].map(|method| server.requests(method));
    let before = writes();
    assert!(before[0] > 0, "the calendar is there");
    // Nothing is written, nothing is asked, and "sending" ends: by itself, without being
    // told to synchronise, and after it.
    until_in_sync(app).await;
    let told = || {
        let state = app.sync().latest();
        let rows = state.differences.iter();
        let rows: Vec<_> = rows
            .map(|d| (d.id.clone(), d.name.clone(), d.what_text.clone()))
            .collect();
        (state.status.clone(), state.waiting, rows)
    };
    let was_told = told();
    assert_eq!(was_told, ("in sync".to_owned(), 0, Vec::new()));
    let is_quiet = async || {
        until_in_sync(app).await;
        assert_eq!(told(), was_told);
        app.sync_now().await.unwrap();
        tokio::time::sleep(Duration::from_secs(60)).await;
        until_in_sync(app).await;
        assert_eq!(told(), was_told);
        assert_eq!(writes(), before);
    };
    is_quiet().await;

    let link = Command::LinkRides {
        links: vec![RideLink {
            ride,
            session: later,
        }],
        refused: Vec::new(),
    };
    let Answer::Moved(made) = app.dispatch(link.clone()).await.unwrap() else {
        panic!("no link");
    };
    assert_eq!(app.planned_session(later).await.unwrap().data.date, TODAY);
    is_quiet().await;
    let undo = Value::Object(made.undo.command.clone().unwrap());
    app.dispatch(serde_json::from_value(undo).unwrap())
        .await
        .unwrap();
    is_quiet().await;
    app.dispatch(link).await.unwrap();
    app.unlink_ride(ride).await.unwrap();
    assert_eq!(app.planned_session(later).await.unwrap().data.date, day);
    is_quiet().await;
    app.close().await;
}

// --- Try-out of rides linked to sessions ----------------------------------------------------

/// A mirrored calendar in sync, a ride from a file of today and a session of a later day.
async fn linkable(server: &Server) -> (Bench, Id<Ride>, Id<PlannedSession>) {
    let bytes = {
        let bench = Bench::ready().await;
        let id = ride(&bench).await;
        std::fs::read(bench.app.fit_file(id).await.unwrap()).unwrap()
    };
    let bench = bench(server);
    let app = &bench.app;
    same_rider(&bench).await;
    common::follow_example(app).await;
    connect(app).await;
    until_in_sync(app).await;
    let later = later_session(app).await;
    let FileImport::Ride { ride, .. } = app.import("ride.fit", bytes).await.unwrap() else {
        panic!("not a ride");
    };
    (bench, ride, later)
}

async fn later_session(app: &App) -> Id<PlannedSession> {
    let tomorrow = TODAY.tomorrow().unwrap();
    let weeks = app.weeks_between(tomorrow, tomorrow).await.unwrap();
    weeks
        .iter()
        .flat_map(|week| &week.days)
        .filter(|day| day.date > TODAY)
        .find_map(|day| day.cards.iter().find_map(|card| card.session))
        .unwrap()
}

async fn compare(app: &App) {
    app.sync_now().await.unwrap();
    tokio::time::sleep(Duration::from_secs(60)).await;
    until_in_sync(app).await;
}

/// The event there of a session, by its name and the day it has here.
async fn event_of(server: &Server, app: &App, id: Id<PlannedSession>) -> usize {
    let session = app.planned_session(id).await.unwrap().data;
    let day = session.date.to_string();
    let events = server.behaviour.events.lock().unwrap();
    events
        .iter()
        .position(|event| {
            event["name"] == session.title.as_str()
                && event["start_date_local"]
                    .as_str()
                    .unwrap()
                    .starts_with(&day)
        })
        .unwrap()
}

fn rows_told(app: &App) -> Vec<(String, String)> {
    let state = app.sync().latest();
    let rows = state.differences.iter();
    rows.map(|d| (d.name.clone(), d.what_text.clone()))
        .collect()
}

fn link_of(ride: Id<Ride>, session: Id<PlannedSession>) -> Command {
    Command::LinkRides {
        links: vec![RideLink { ride, session }],
        refused: Vec::new(),
    }
}

#[tokio::test(start_paused = true)]
async fn tryout_compared_and_restarted_while_linked_then_unlinked_writes_nothing() {
    let server = Server::new();
    let (bench, ride, later) = linkable(&server).await;
    let app = &bench.app;
    let before = writes(&server);
    app.dispatch(link_of(ride, later)).await.unwrap();
    compare(app).await;
    compare(app).await;
    assert_eq!((writes(&server), rows_told(app)), (before, Vec::new()));
    app.unlink_ride(ride).await.unwrap();
    compare(app).await;
    assert_eq!((writes(&server), rows_told(app)), (before, Vec::new()));
    app.close().await;
}

/// What is done there to the event while the session is linked is not overwritten, nor
/// the event deleted, by a link, a comparison or an unlink.
async fn changed_there_while_linked(change: &str) {
    let server = Server::new();
    let (bench, ride, later) = linkable(&server).await;
    let app = &bench.app;
    let at = event_of(&server, app, later).await;
    let before = writes(&server);
    app.dispatch(link_of(ride, later)).await.unwrap();
    compare(app).await;
    {
        let mut events = server.behaviour.events.lock().unwrap();
        match change {
            "renamed" => events[at]["name"] = "Renamed there".into(),
            "moved" => events[at]["start_date_local"] = "2026-12-31T00:00:00".into(),
            _ => {
                events.remove(at);
            }
        }
    }
    let theirs = server.behaviour.events.lock().unwrap().clone();
    compare(app).await;
    let linked = rows_told(app);
    app.unlink_ride(ride).await.unwrap();
    compare(app).await;
    println!("{change}: linked {linked:?}; unlinked {:?}", rows_told(app));
    assert_eq!(writes(&server), before, "{change}");
    assert_eq!(*server.behaviour.events.lock().unwrap(), theirs, "{change}");
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn tryout_renamed_there_while_linked_is_not_replaced() {
    changed_there_while_linked("renamed").await;
}

#[tokio::test(start_paused = true)]
async fn tryout_moved_there_while_linked_is_not_replaced() {
    changed_there_while_linked("moved").await;
}

#[tokio::test(start_paused = true)]
async fn tryout_deleted_there_while_linked_is_not_made_again_unasked() {
    changed_there_while_linked("deleted").await;
}

/// A move made while the other side is away, then a link before it is back.
#[tokio::test(start_paused = true)]
async fn tryout_a_move_that_waits_when_the_link_is_made() {
    let server = Server::new();
    let (bench, ride, later) = linkable(&server).await;
    let app = &bench.app;
    let at = event_of(&server, app, later).await;
    let original = app.planned_session(later).await.unwrap().data.date;
    let new_day = original.tomorrow().unwrap();
    let before = writes(&server);
    server.says(503);
    app.move_session(later, new_day).await.unwrap();
    tokio::time::sleep(Duration::from_secs(5)).await;
    app.dispatch(link_of(ride, later)).await.unwrap();
    let asked = server.behaviour.requests.lock().unwrap().len();
    server.says(0);
    compare(app).await;
    let sent: Vec<_> = server.behaviour.requests.lock().unwrap()[asked..]
        .iter()
        .filter(|line| !line.starts_with("GET"))
        .cloned()
        .collect();
    let there = server.behaviour.events.lock().unwrap()[at]["start_date_local"].clone();
    println!(
        "while linked: sent {sent:?}, there {there}, was {original}, moved to {new_day}, ridden {TODAY}, {:?}, writes {before:?} -> {:?}",
        rows_told(app),
        writes(&server)
    );
    app.unlink_ride(ride).await.unwrap();
    assert_eq!(app.planned_session(later).await.unwrap().data.date, new_day);
    compare(app).await;
    let there = server.behaviour.events.lock().unwrap()[at]["start_date_local"].clone();
    println!(
        "unlinked: there {there}, {:?}, {:?}",
        rows_told(app),
        writes(&server)
    );
    assert!(there.as_str().unwrap().starts_with(&new_day.to_string()));
    app.close().await;
}

/// A session that was never sent when it is linked, and is to do again after.
#[tokio::test(start_paused = true)]
async fn tryout_a_session_never_sent_is_sent_once_after_unlink() {
    let server = Server::new();
    let (bench, ride, _) = linkable(&server).await;
    let app = &bench.app;
    let day = TODAY.tomorrow().unwrap().tomorrow().unwrap();
    server.says(503);
    let session = PlannedSession::new(day, "Made while away");
    let id = app
        .store()
        .write(|writer| Ok(writer.insert(Source::User, session.clone())?.id))
        .unwrap();
    app.sync_now().await.unwrap_or(());
    app.dispatch(link_of(ride, id)).await.unwrap();
    server.says(0);
    compare(app).await;
    app.unlink_ride(ride).await.unwrap();
    compare(app).await;
    let events = server.behaviour.events.lock().unwrap().clone();
    let ours: Vec<_> = events
        .iter()
        .filter(|event| event["name"] == "Made while away")
        .map(|event| event["start_date_local"].clone())
        .collect();
    assert_eq!(ours.len(), 1, "{ours:?}, {:?}", rows_told(app));
    assert!(ours[0].as_str().unwrap().starts_with(&day.to_string()));
    app.close().await;
}

/// The query of a request's line, as it was before it was encoded.
fn decoded(line: &str) -> String {
    let mut bytes = Vec::new();
    let mut rest = line.as_bytes();
    while let Some((&byte, after)) = rest.split_first() {
        rest = after;
        bytes.push(match byte {
            b'+' => b' ',
            b'%' => {
                let (hex, after) = rest.split_at(2);
                rest = after;
                u8::from_str_radix(std::str::from_utf8(hex).unwrap(), 16).unwrap()
            }
            byte => byte,
        });
    }
    String::from_utf8(bytes).unwrap()
}

/// A ride from a file that is sent after it was said to be a session is called there what
/// it is called here.
#[tokio::test(start_paused = true)]
async fn a_linked_ride_from_a_file_is_sent_by_the_sessions_name() {
    let server = Server::new();
    let bytes = {
        let bench = Bench::ready().await;
        let id = ride(&bench).await;
        std::fs::read(bench.app.fit_file(id).await.unwrap()).unwrap()
    };
    let bench = bench(&server);
    let app = &bench.app;
    same_rider(&bench).await;
    common::follow_example(app).await;
    connect(app).await;
    let ask = SettingValue::Text("ask".to_owned());
    app.set_setting(UPLOAD_RIDES.spec.key, ask).await.unwrap();
    until_in_sync(app).await;
    let later = later_session(app).await;
    let title = app.planned_session(later).await.unwrap().data.title;
    let FileImport::Ride { ride, .. } = app.import("ride.fit", bytes).await.unwrap() else {
        panic!("not a ride");
    };
    app.dispatch(link_of(ride, later)).await.unwrap();
    app.answer_upload(ride, true).await.unwrap();
    let uploads = "POST /api/v1/athlete/i7/activities";
    until(app, |s| {
        s.waiting == 0 && !s.is_busy && server.requests(uploads) == 1
    })
    .await;
    let requests = server.behaviour.requests.lock().unwrap().clone();
    let sent = requests
        .iter()
        .find(|line| line.starts_with(uploads))
        .unwrap();
    let sent = decoded(sent);
    assert!(sent.contains(&format!("name={title}&")), "{sent}");
    app.close().await;
}

// ---- The read of `consolidation-faults`: a saved ride is deleted -----------------------

/// The names of the files under a folder, and what is in them.
fn files_under(folder: &std::path::Path) -> Vec<(std::path::PathBuf, Vec<u8>)> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files.extend(files_under(&path));
        } else {
            files.push((path.clone(), std::fs::read(&path).unwrap()));
        }
    }
    files.sort();
    files
}

/// Another run of the app on the same data.
async fn started_again(bench: &Bench, server: &Server) -> App {
    let mut again = options(&bench.root, &bench.sim, clock(TODAY));
    again.intervals_server = Some(server.address.clone());
    App::attach(again).unwrap()
}

/// What the page says of the service: its status, what waits and what is asked.
fn overview(app: &App) -> (String, u32, u32, usize) {
    let state = app.sync().latest();
    let asked = state.differences.len();
    (state.status.clone(), state.waiting, state.refused, asked)
}

/// Deletes the open ride by its own offer, and says what was asked first.
async fn delete_by_the_offer(app: &App) -> String {
    let review = app.review().latest().ride().cloned().unwrap();
    let offers = serde_json::to_value(&review.offers).unwrap();
    let offers = offers.as_array().unwrap();
    let delete = offers.iter().find(|o| o["action"] == "delete").unwrap();
    let command = serde_json::from_value(delete["command"].clone()).unwrap();
    app.dispatch(command).await.unwrap();
    delete["confirm_text"].as_str().unwrap().to_owned()
}

const WAYS: [&str; 3] = ["POST", "PUT", "DELETE"];

/// A ride that is there, sent by the app or found there under another name, is deleted here.
/// Nothing is written or deleted there, and no comparison ever offers it as "only there":
/// not the next one, not a later one, not that of another run of the app. Its folder goes,
/// and nothing of another ride.
#[tokio::test(start_paused = true)]
async fn a_deleted_ride_stays_there_and_is_not_offered_back() {
    for how in ["sent", "sent, listed without our name", "found"] {
        let server = Server::new();
        let bench = bench(&server);
        let app = &bench.app;
        same_rider(&bench).await;
        bench.connect().await;
        // Another ride, an hour before.
        ride(&bench).await;
        let rides = app.store().data_dir().rides();
        let others = files_under(&rides);
        tokio::time::sleep(Duration::from_secs(3600)).await;
        let started = |app: &App| {
            let ride = app.review().latest().ride().cloned().unwrap();
            ride.started_at.to_string()
        };
        let id = if how == "found" {
            let id = ride(&bench).await;
            *server.behaviour.activities.lock().unwrap() = vec![there("i55", &started(app))];
            app.connect_intervals("i7", Secret::new(KEY)).await.unwrap();
            until(app, |s| s.compared_unix_ms.is_some() && !s.is_busy).await;
            id
        } else {
            app.connect_intervals("i7", Secret::new(KEY)).await.unwrap();
            app.set_setting("sync.calendar", SettingValue::Bool(true))
                .await
                .unwrap();
            let id = ride(&bench).await;
            until_in_sync(app).await;
            upload_says(app, "Uploaded").await;
            let mut listed = there("i99", &started(app));
            if how == "sent" {
                listed["external_id"] = format!("coach-ride-{id}").into();
            }
            *server.behaviour.activities.lock().unwrap() = vec![listed];
            id
        };
        app.open_ride(id).await.unwrap();
        let wrote = WAYS.map(|way| server.requests(way));
        let asked = delete_by_the_offer(app).await;
        assert!(
            asked.ends_with("The copy on intervals.icu stays there."),
            "{how}: {asked}"
        );
        assert!(app.review().latest().ride().is_none(), "{how}");
        assert_eq!(app.rides_between(TODAY, TODAY).await.unwrap().len(), 1);
        assert_eq!(files_under(&rides), others, "{how}");
        assert_eq!(std::fs::read_dir(&rides).unwrap().count(), 1, "{how}");
        for _ in 0..3 {
            app.sync_now().await.unwrap();
            tokio::time::sleep(Duration::from_secs(4000)).await;
            assert_eq!(overview(app), ("in sync".to_owned(), 0, 0, 0), "{how}");
        }
        app.close().await;
        let app = &started_again(&bench, &server).await;
        until(app, |s| s.compared_unix_ms.is_some() && !s.is_busy).await;
        tokio::time::sleep(Duration::from_secs(4000)).await;
        assert_eq!(overview(app), ("in sync".to_owned(), 0, 0, 0), "{how}");
        assert_eq!(app.rides_between(TODAY, TODAY).await.unwrap().len(), 1);
        assert_eq!(WAYS.map(|way| server.requests(way)), wrote, "{how}");
        app.close().await;
    }
}

/// A head unit has recorded the same ride and sent it there. The app's own is deleted: the
/// other one is a ride that is only there by then. It is asked about once, and left for good.
#[tokio::test(start_paused = true)]
async fn the_second_copy_of_a_deleted_ride_is_asked_about_once() {
    let server = Server::new();
    let bench = bench(&server);
    let app = &bench.app;
    same_rider(&bench).await;
    bench.connect().await;
    connect(app).await;
    let id = ride(&bench).await;
    upload_says(app, "Uploaded").await;
    let started = app.review().latest().ride().unwrap().started_at.to_string();
    let mut ours = there("i99", &started);
    ours["external_id"] = format!("coach-ride-{id}").into();
    *server.behaviour.activities.lock().unwrap() = vec![ours, there("i55", &started)];
    app.sync_now().await.unwrap();
    tokio::time::sleep(Duration::from_secs(60)).await;
    assert_eq!(overview(app).3, 0);
    app.delete_ride(id).await.unwrap();
    app.sync_now().await.unwrap();
    let state = until(app, |s| !s.differences.is_empty() && !s.is_busy).await;
    let ids: Vec<&str> = state.differences.iter().map(|d| &*d.id).collect();
    assert_eq!(ids, ["ride:i55"]);
    let mark = mark_of(app, "ride:i55");
    app.settle_one("ride:i55", mark, DifferenceAction::Leave)
        .await
        .unwrap();
    app.sync_now().await.unwrap();
    tokio::time::sleep(Duration::from_secs(4000)).await;
    assert_eq!(overview(app), ("in sync".to_owned(), 0, 0, 0));
    app.close().await;
    let app = &started_again(&bench, &server).await;
    until(app, |s| s.compared_unix_ms.is_some() && !s.is_busy).await;
    assert_eq!(overview(app), ("in sync".to_owned(), 0, 0, 0));
    app.close().await;
}

/// A ride that could not be sent for now is deleted: it never goes, and nothing waits.
#[tokio::test(start_paused = true)]
async fn a_ride_that_waits_to_be_sent_and_is_deleted_never_goes() {
    for status in [502, 401] {
        let server = Server::new();
        let bench = bench(&server);
        let app = &bench.app;
        same_rider(&bench).await;
        bench.connect().await;
        connect(app).await;
        until(app, |s| s.compared_unix_ms.is_some() && !s.is_busy).await;
        server.says(status);
        let id = ride(&bench).await;
        until(app, |s| s.waiting == 1 && s.problem.is_some() && !s.is_busy).await;
        app.delete_ride(id).await.unwrap();
        server.says(0);
        app.sync_now().await.unwrap();
        tokio::time::sleep(Duration::from_secs(30_000)).await;
        assert_eq!(overview(app), ("in sync".to_owned(), 0, 0, 0), "{status}");
        let files = "POST /api/v1/athlete/i7/activities";
        assert_eq!(server.requests(files), 0, "{status}");
        app.close().await;
    }
}

/// A ride that the service refused is deleted here. Then there is nothing any more that was
/// refused, and nothing he could do about it.
#[tokio::test(start_paused = true)]
async fn a_refused_ride_that_is_deleted_is_not_counted_as_refused_any_more() {
    let server = Server::new();
    let bench = bench(&server);
    let app = &bench.app;
    same_rider(&bench).await;
    bench.connect().await;
    connect(app).await;
    until(app, |s| s.compared_unix_ms.is_some() && !s.is_busy).await;
    server.says(422);
    let id = ride(&bench).await;
    until(app, |s| s.refused == 1 && !s.is_busy).await;
    app.delete_ride(id).await.unwrap();
    server.says(0);
    app.sync_now().await.unwrap();
    tokio::time::sleep(Duration::from_secs(4000)).await;
    let state = app.sync().latest();
    assert_eq!(
        (&*state.status, state.refused_text.as_deref()),
        ("in sync", None)
    );
    app.close().await;
}

/// The ride of a planned session is deleted: the session is to do again, on its day, and the
/// calendar there stays as it is. The session's other data is what it was before the ride.
#[tokio::test(start_paused = true)]
async fn deleting_the_ride_of_a_session_writes_nothing_there() {
    let server = Server::new();
    let bench = bench(&server);
    let app = &bench.app;
    same_rider(&bench).await;
    bench.connect().await;
    common::follow_example(app).await;
    connect(app).await;
    until_in_sync(app).await;
    let session = app.calendar().latest().next.clone().unwrap().id;
    let before = app.planned_session(session).await.unwrap().data;
    app.choose(RideChoice::Session(session)).await.unwrap();
    app.start_ride().await.unwrap();
    bench.ride_for(Duration::from_secs(40)).await;
    app.act(RideAction::Save);
    let id = bench.end().await.ride.unwrap();
    until_in_sync(app).await;
    assert_eq!(
        app.planned_session(session).await.unwrap().data.status,
        SessionStatus::Done
    );
    let uploads = server.requests("POST /api/v1/athlete/i7/activities");
    assert_eq!(uploads, 1);
    let events = server.behaviour.events.lock().unwrap().clone();
    let wrote = WAYS.map(|way| server.requests(way));
    app.delete_ride(id).await.unwrap();
    let after = app.planned_session(session).await.unwrap().data;
    assert_eq!(after, before);
    until_in_sync(app).await;
    app.sync_now().await.unwrap();
    tokio::time::sleep(Duration::from_secs(4000)).await;
    assert_eq!(overview(app), ("in sync".to_owned(), 0, 0, 0));
    assert_eq!(WAYS.map(|way| server.requests(way)), wrote);
    assert_eq!(*server.behaviour.events.lock().unwrap(), events);
    app.close().await;
}

/// The account is not connected any more. The copy there stays all the same, and the
/// question before the ride is deleted is the last moment to say so.
#[tokio::test(start_paused = true)]
async fn the_question_names_the_copy_there_also_without_the_account() {
    let server = Server::new();
    let bench = bench(&server);
    let app = &bench.app;
    same_rider(&bench).await;
    bench.connect().await;
    connect(app).await;
    let id = ride(&bench).await;
    upload_says(app, "Uploaded").await;
    app.disconnect_intervals().await.unwrap();
    app.open_ride(id).await.unwrap();
    let asked = delete_by_the_offer(app).await;
    app.close().await;
    assert!(asked.contains("intervals.icu"), "{asked}");
}

// ---- The read of `consolidation-faults`: the rider's figures --------------------------

/// What the way before left in a rider's data: figures he left alone, and a proposal that
/// waits. None of it is asked, blocks a comparison or is applied; and no start of the app,
/// timer or comparison reads the figures there or proposes any.
#[tokio::test(start_paused = true)]
async fn what_the_old_way_left_of_the_figures_neither_comes_back_nor_blocks() {
    let server = Server::new();
    let bench = bench(&server);
    let app = &bench.app;
    bench.set_rider(190).await;
    connect(app).await;
    until(app, |s| s.compared_unix_ms.is_some() && !s.is_busy).await;
    let waits = app.pull_profile().await.unwrap().unwrap();
    app.store()
        .write(|writer| {
            for field in ["ftp_w", "indoor_ftp_w", "max_heart_rate", "weight_kg"] {
                writer.leave_alone("intervals.icu/i7", &format!("figure:{field}"), "old")?;
            }
            Ok(())
        })
        .unwrap();
    app.close().await;
    let app = &started_again(&bench, &server).await;
    let read = || server.requests("GET /api/v1/athlete/i7 ");
    let before = (read(), app.store().read(|r| r.profile()).unwrap());
    until(app, |s| s.compared_unix_ms.is_some() && !s.is_busy).await;
    // A figure changes there, a ride comes, and time passes.
    *server.behaviour.rider.lock().unwrap() = Some(RIDER.replace("200", "222"));
    *server.behaviour.activities.lock().unwrap() = vec![there("i55", "2026-12-20T09:00:00")];
    app.sync_now().await.unwrap();
    let state = until(app, |s| !s.differences.is_empty() && !s.is_busy).await;
    let ids: Vec<&str> = state.differences.iter().map(|d| &*d.id).collect();
    assert_eq!(ids, ["ride:i55"]);
    let mark = mark_of(app, "ride:i55");
    app.settle_one("ride:i55", mark, DifferenceAction::Leave)
        .await
        .unwrap();
    // An answer to a question of before does nothing.
    for action in [DifferenceAction::TakeTheirs, DifferenceAction::Leave] {
        let answer = app.settle_one("figure:ftp_w", "old", action).await;
        assert!(answer.is_err(), "{answer:?}");
    }
    tokio::time::sleep(Duration::from_secs(90_000)).await;
    assert_eq!(overview(app), ("in sync".to_owned(), 0, 0, 0));
    assert_eq!((read(), app.store().read(|r| r.profile()).unwrap()), before);
    // The proposal of before is as it was: his to answer.
    let pending: Vec<_> = app
        .proposals()
        .latest()
        .pending
        .iter()
        .map(|p| p.id)
        .collect();
    assert_eq!(pending, [waits.id]);
    app.decline(waits.id, "").await.unwrap();
    assert_eq!(app.store().read(|r| r.profile()).unwrap(), before.1);
    app.close().await;
}

/// The press reads the figures and writes nothing: nothing there, whatever comes of it, and
/// nothing here before he accepts. Declined, nothing comes back by itself.
#[tokio::test(start_paused = true)]
async fn the_press_for_the_figures_writes_nothing_there_and_applies_nothing_here() {
    let server = Server::new();
    let bench = bench(&server);
    let app = &bench.app;
    bench.set_rider(190).await;
    app.connect_intervals("i7", Secret::new(KEY)).await.unwrap();
    until(app, |s| s.compared_unix_ms.is_some() && !s.is_busy).await;
    // Also where the coach may change things by himself.
    app.set_setting("coach.freedom", SettingValue::Text("plan".to_owned()))
        .await
        .unwrap();
    let profile = || app.store().read(|r| r.profile()).unwrap();
    let before = profile();
    for status in [0, 502, 0, 401, 0] {
        server.says(status);
        let made = app.pull_profile().await;
        assert_eq!(made.is_ok(), status == 0, "{made:?}");
        assert_eq!(profile(), before);
        if let Ok(made) = made {
            app.decline(made.unwrap().id, "").await.unwrap();
        }
        assert_eq!(profile(), before);
    }
    tokio::time::sleep(Duration::from_secs(90_000)).await;
    assert_eq!(profile(), before);
    assert!(app.proposals().latest().pending.is_empty());
    assert_eq!(writes(&server), [0, 0, 0]);
    app.close().await;
}

/// The account is changed or left while the figures are read: nothing of it is proposed,
/// and the button can be pressed again.
#[tokio::test(start_paused = true)]
async fn figures_read_from_an_account_that_was_left_are_not_proposed() {
    let server = Server::new();
    let bench = bench(&server);
    let app = &bench.app;
    bench.set_rider(190).await;
    app.connect_intervals("i7", Secret::new(KEY)).await.unwrap();
    until(app, |s| s.compared_unix_ms.is_some() && !s.is_busy).await;
    let (asked, let_go) = server.hold("GET /api/v1/athlete/i7 ");
    let pulling = app.pull_profile();
    asked.await.unwrap();
    // Pressed twice, it is read once.
    let second = app.pull_profile().await;
    assert!(matches!(second, Err(AppError::NotNow(_))), "{second:?}");
    app.connect_intervals("i8", Secret::new(KEY)).await.unwrap();
    let_go.send(()).unwrap();
    assert!(pulling.await.is_err());
    assert!(app.proposals().latest().pending.is_empty());
    let offer = app.sync().latest().take_profile.clone().unwrap();
    assert_eq!(offer.refused_text, None);
    app.pull_profile().await.unwrap().unwrap();
    app.close().await;
}

/// Nothing of it was ever handed to the service, so the service is not said to have
/// refused it.
#[tokio::test(start_paused = true)]
async fn a_ride_without_a_file_is_told_as_not_sent() {
    let server = Server::new();
    let bench = bench(&server);
    let app = &bench.app;
    bench.set_rider(190).await;
    bench.connect().await;
    connect(app).await;
    let ask = SettingValue::Text("ask".to_owned());
    app.set_setting(UPLOAD_RIDES.spec.key, ask).await.unwrap();
    let id = ride(&bench).await;
    std::fs::remove_file(app.fit_file(id).await.unwrap()).unwrap();
    app.answer_upload(id, true).await.unwrap();
    let mut shown = app.review();
    let given_up = shown.until(|state| {
        state
            .ride()
            .is_some_and(|ride| ride.upload_state == TransferWord::Refused)
    });
    assert!(given_up.await.is_some());
    let review = app.review().latest().ride().cloned().unwrap();
    assert_eq!(
        review.upload_text.as_deref(),
        Some("Not sent to intervals.icu: the ride has no FIT file")
    );
    let row = &review.services[0];
    assert_eq!(row.state_text, "Not sent: the ride has no FIT file");
    let state = until(app, |state| state.waiting == 0 && !state.is_busy).await;
    assert_eq!((state.refused, state.refused_text.as_deref()), (0, None));
    assert_eq!(server.requests("POST /api/v1/athlete/i7/activities"), 0);
    bench.app.close().await;
}
