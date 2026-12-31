//! A second reading of the differences with intervals.icu (issue 156), by somebody who did
//! not write them: what each answer writes there and here, what an answer may not get past,
//! what is left as it is, and what the overview says. Against a server of our own; nothing
//! here talks to the real one.
//!
//! The server and its helpers are those of `sync.rs`, as far as they are needed here; this
//! one can also refuse what is written while it answers what is read.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::io::{Read as _, Write as _};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use coach_app_core::command::{Answer, Command, Failure};
use coach_app_core::offer::Offer;
use coach_app_core::prepare::RideChoice;
use coach_app_core::ride::RideAction;
use coach_app_core::sync::{
    AccountState, DifferenceAction, DifferenceEffect, DifferenceKind, Secret, SyncDifference,
    SyncOverview,
};
use coach_app_core::{App, AppError};
use coach_core::model::settings::SettingValue;
use coach_core::model::{
    Change, Draft, Id, PlannedSession, ProfileEntry, ProfileField, ProfileValue, Ride, Source,
};
use common::{Bench, SettleOne as _, TODAY, clock, options};
use serde_json::{Value, json};
use tokio::sync::oneshot;

const KEY: &str = "not-a-real-key";

/// How the server behaves.
#[derive(Default)]
struct Behaviour {
    /// Status that every request gets; 0: as it should be.
    status: AtomicU32,
    /// The same for what would write there only.
    writes: AtomicU32,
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
            ("GET", None, _) => (200, json(listed(&events, query))),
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
    let status = match behaviour.status.load(Ordering::Relaxed) {
        0 if !line.starts_with("GET") => behaviour.writes.load(Ordering::Relaxed),
        status => status,
    };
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

async fn until_in_sync(app: &App) {
    until(app, |state| {
        let is_settled = state.status == "in sync" || state.status.ends_with(" to settle");
        is_settled && state.waiting == 0 && !state.is_busy && state.last_sync.is_some()
    })
    .await;
}

/// A short ride, saved.
async fn ride(bench: &Bench) -> Id<Ride> {
    bench.app.choose(RideChoice::Free).await.unwrap();
    bench.app.start_ride().await.unwrap();
    bench.ride_for(Duration::from_secs(40)).await;
    bench.app.act(RideAction::Save);
    bench.end().await.ride.unwrap()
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

/// Looks there again and waits until all of that is over.
async fn look_again(app: &App) {
    app.sync_now().await.unwrap();
    tokio::time::sleep(Duration::from_secs(60)).await;
    until(app, |s| !s.is_busy && s.waiting == 0).await;
}

/// The look at one session, right before it is replaced or deleted.
const LOOK: &str = "GET /api/v1/athlete/i7/events/";

const CHANGED: &str = "This changed meanwhile. Look again.";

/// What the rider is told of an answer that is refused.
fn told<T: std::fmt::Debug>(answer: Result<T, AppError>) -> String {
    Failure::from(&answer.unwrap_err()).message
}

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

// ---- What the tests here ask ----------------------------------------------------------

/// One side of a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    Here,
    There,
}

fn row_of(app: &App, id: &str) -> Option<SyncDifference> {
    let state = app.sync().latest();
    state.differences.iter().find(|d| d.id == id).cloned()
}

fn left(app: &App, account: &str) -> Vec<(String, String)> {
    let left = app.store().read(|r| r.left_alone(account)).unwrap();
    left.into_iter().collect()
}

fn left_ids(app: &App, account: &str) -> Vec<String> {
    left(app, account).into_iter().map(|(id, _)| id).collect()
}

/// Sends the command of an offer, as it is.
async fn send(app: &App, offer: &Offer) -> Result<Answer, AppError> {
    let command = offer.command.clone().unwrap();
    let command: Command = serde_json::from_value(command.into()).unwrap();
    app.dispatch(command).await
}

/// Chooses a side of a row. Nothing is written by it.
async fn choose(app: &App, id: &str, side: Side) -> Result<(), AppError> {
    let row = row_of(app, id).unwrap_or_else(|| panic!("no row {id}"));
    let side = match side {
        Side::Here => row.here,
        Side::There => row.there,
    };
    send(app, &side.offer).await.map(drop)
}

/// Presses "Settle": what is chosen is done. An error if a row of it was refused.
async fn settle_chosen(app: &App) -> Result<(), AppError> {
    let offer = app.sync().latest().foot.settle.clone().unwrap();
    let Answer::Settled(results) = send(app, &offer).await? else {
        panic!("no results");
    };
    let refused = results.into_iter().find_map(|result| result.refused_text);
    match refused {
        Some(why) => Err(AppError::Conflict(why)),
        None => Ok(()),
    }
}

/// Chooses a side of a row and settles it.
async fn press(app: &App, id: &str, side: Side) -> Result<(), AppError> {
    choose(app, id, side).await?;
    settle_chosen(app).await
}

fn since(server: &Server, before: [usize; 3]) -> [usize; 3] {
    let now = writes(server);
    [0, 1, 2].map(|i| now[i] - before[i])
}

async fn settled(app: &App) -> Arc<SyncOverview> {
    tokio::time::sleep(Duration::from_secs(60)).await;
    until(app, |s| !s.is_busy && s.waiting == 0).await
}

fn evening_ride(name: &str) -> Vec<Value> {
    vec![
        json!({"id": "i55", "start_date_local": "2026-12-20T09:00:00", "type": "Ride",
            "name": name, "elapsed_time": 2700}),
    ]
}

/// The file of a real ride of the app, as another recorder would have it there.
async fn some_file() -> Vec<u8> {
    let elsewhere = Bench::ready().await;
    let there = ride(&elsewhere).await;
    let path = elsewhere.app.fit_file(there).await.unwrap();
    let file = std::fs::read(path).unwrap();
    elsewhere.app.close().await;
    file
}

/// An app with an account and no calendar, and the rider's FTP 190 W here, 200 there; the
/// other figures are the same.
async fn with_a_figure(server: &Server) -> Bench {
    let bench = bench(server);
    bench.set_rider(190).await;
    let value = ProfileValue::MaxHeartRate(191);
    bench.app.set_figure(value, None).await.unwrap();
    bench
        .app
        .connect_intervals("i7", Secret::new(KEY))
        .await
        .unwrap();
    until(&bench.app, |s| s.compared_unix_ms.is_some() && !s.is_busy).await;
    bench
}

async fn again(bench: &Bench, server: &Server) -> App {
    bench.app.close().await;
    let mut again = options(&bench.root, &bench.sim, clock(TODAY));
    again.intervals_server = Some(server.address.clone());
    let app = App::attach(again).unwrap();
    until(&app, |s| s.compared_unix_ms.is_some() && !s.is_busy).await;
    app
}

const FTP: &str = "figure:ftp_w";
const RIDE: &str = "ride:i55";

// ---- 1. What each answer writes -------------------------------------------------------

/// How it came to differ, the value chosen and its words, and what is written there once it
/// is settled (POST, PUT, DELETE).
type Case = (Differ, Side, &'static str, [usize; 3]);

/// Every kind of row about a session and both its values, as the page sends them: nothing is
/// written by choosing, and what is written once it is settled.
#[tokio::test(start_paused = true)]
async fn each_answer_about_a_session_writes_there_what_its_words_say() {
    use Side::{Here, There};
    let cases: [Case; 12] = [
        (
            Differ::ChangedThere,
            Here,
            "Keep mine and send it again",
            [0, 1, 0],
        ),
        (Differ::ChangedThere, There, "Take it over", [0, 1, 0]),
        (
            Differ::TextChangedThere,
            Here,
            "Keep mine and replace the steps there",
            [0, 1, 0],
        ),
        (
            Differ::TextChangedThere,
            There,
            "Leave the steps there as they are",
            [0; 3],
        ),
        (
            Differ::ChangedBoth,
            Here,
            "Keep mine and send it again",
            [0, 1, 0],
        ),
        (Differ::ChangedBoth, There, "Take theirs", [0, 1, 0]),
        (
            Differ::DeletedThere,
            Here,
            "Keep it and send it again",
            [1, 0, 0],
        ),
        (Differ::DeletedThere, There, "Delete it here too", [0; 3]),
        (Differ::DeletedHere, Here, "Delete it there too", [0, 0, 1]),
        (Differ::DeletedHere, There, "Leave it there", [0; 3]),
        (
            Differ::ManyDeletedHere,
            Here,
            "Delete them there too",
            [0, 0, 4],
        ),
        (Differ::ManyDeletedHere, There, "Leave them there", [0; 3]),
    ];
    for (how, side, label, written) in cases {
        let name = format!("{how:?}, {label}");
        let server = Server::new();
        let (bench, id, _) = differing(&server, how).await;
        let app = &bench.app;
        let row = row_of(app, &id).unwrap();
        let (answer, other) = match side {
            Here => (&row.here, &row.there),
            There => (&row.there, &row.here),
        };
        let offer = &answer.offer;
        assert_eq!(offer.label, label, "{name}");
        // What replaces or deletes there says so under the value, and nothing else does
        // either of the two.
        let harms = written[1] + written[2] > 0 && answer.effect != DifferenceEffect::TakesOver;
        let is_harm = matches!(
            answer.effect,
            DifferenceEffect::ReplacesThere | DifferenceEffect::DeletesThere
        );
        assert_eq!(is_harm, harms, "{name}");
        assert!(!harms || !answer.caption.is_empty(), "{name}");
        assert_ne!(other.offer.action, offer.action, "{name}");
        let before = writes(&server);
        let entries = server.behaviour.events.lock().unwrap().len();
        choose(app, &id, side).await.unwrap();
        settled(app).await;
        assert_eq!(since(&server, before), [0; 3], "{name}, chosen");
        settle_chosen(app).await.unwrap();
        settled(app).await;
        assert_eq!(since(&server, before), written, "{name}");
        assert_eq!(row_of(app, &id), None, "{name}");
        assert!(app.proposals().latest().pending.is_empty(), "{name}");
        // Whatever comes later, an answer goes there once.
        look_again(app).await;
        assert_eq!(since(&server, before), written, "{name}, later");
        let now = server.behaviour.events.lock().unwrap().len();
        assert_eq!(now, entries + written[0] - written[2], "{name}");
        app.close().await;
    }
}

/// A figure and a ride that is only there: neither answer writes anything there, at once,
/// applied, looked at again or in another run; and here each does what it says.
#[tokio::test(start_paused = true)]
async fn no_answer_about_a_figure_or_a_ride_writes_anything_there() {
    let file = some_file().await;
    for side in [Side::Here, Side::There] {
        let server = Server::new();
        *server.behaviour.file.lock().unwrap() = file.clone();
        *server.behaviour.activities.lock().unwrap() = evening_ride("Sunday ride");
        let bench = with_a_figure(&server).await;
        let app = &bench.app;
        let rides = || app.store().read(|r| r.all::<Ride>()).unwrap().len();
        assert_eq!(rides(), 0);
        for id in [FTP, RIDE] {
            press(app, id, side).await.unwrap();
        }
        if side == Side::There {
            assert_eq!(rides(), 1);
            let ours = bench.rider_value(ProfileField::Ftp);
            assert_eq!(ours, Some(ProfileValue::Ftp(200)), "at once");
            assert!(app.proposals().latest().pending.is_empty());
            assert_eq!(left_ids(app, "intervals.icu/i7"), [""; 0]);
        } else {
            assert_eq!(rides(), 0);
            let ours = bench.rider_value(ProfileField::Ftp);
            assert_eq!(ours, Some(ProfileValue::Ftp(190)));
            assert_eq!(left_ids(app, "intervals.icu/i7"), [FTP, RIDE]);
        }
        assert_eq!(settled(app).await.differences, []);
        // The rides go there by themselves from now on; this one not.
        app.set_setting("sync.calendar", SettingValue::Bool(true))
            .await
            .unwrap();
        look_again(app).await;
        tokio::time::sleep(Duration::from_secs(4000)).await;
        assert_eq!(writes(&server), [0; 3], "{side:?}");
        let app = again(&bench, &server).await;
        settled(&app).await;
        assert_eq!(writes(&server), [0; 3], "{side:?}, in another run");
        assert_eq!(app.sync().latest().differences, []);
        app.close().await;
    }
}

/// When theirs was moved and its steps rewritten as well, "Keep mine" puts back the day and
/// the name along with the steps. The question before that is to say what it replaces: it
/// says "the steps", and the row says "steps or text next", as if the day were another
/// matter.
#[tokio::test(start_paused = true)]
async fn the_question_before_a_moved_and_rewritten_session_says_all_that_is_replaced() {
    let server = Server::new();
    let bench = bench(&server);
    same_rider(&bench).await;
    let app = &bench.app;
    common::follow_example(app).await;
    connect(app).await;
    until_in_sync(app).await;
    let next = app.calendar().latest().next.clone().unwrap();
    server.edit_entry(next.id, |event| {
        event["start_date_local"] = "2026-12-24T00:00:00".into();
        event["description"] = "- 3x20m 95%".into();
    });
    look_again(app).await;
    let id = format!("session:{}", next.id);
    let row = row_of(app, &id).unwrap();
    let said = row.here.caption.clone();
    press(app, &id, Side::Here).await.unwrap();
    settled(app).await;
    let entry = server.entry(next.id).unwrap();
    let day = entry["start_date_local"].as_str().unwrap();
    assert!(day.starts_with("2026-12-22"), "the day is replaced: {day}");
    app.close().await;
    assert!(
        !said.contains("steps") || said.contains("day"),
        "the day was replaced, too, and it says only: {said}"
    );
}

// ---- 2. What an answer may not get past -----------------------------------------------

/// He answers while the server is down; then something changes there; then it is up again.
/// What he has not seen is neither replaced nor deleted, and is asked about.
#[tokio::test(start_paused = true)]
async fn an_answer_given_while_the_server_is_down_does_not_reach_what_changed_since() {
    for (how, written) in [
        (Differ::ChangedThere, [0, 0, 0]),
        (Differ::DeletedHere, [0, 0, 0]),
        // The three that are as he saw them.
        (Differ::ManyDeletedHere, [0, 0, 3]),
    ] {
        let server = Server::new();
        let (bench, id, _) = differing(&server, how).await;
        let app = &bench.app;
        server.says(503);
        let before = writes(&server);
        press(app, &id, Side::Here).await.unwrap();
        tokio::time::sleep(Duration::from_secs(120)).await;
        server.edit("Theirs", |event| event["name"] = "Not seen yet".into());
        server.says(0);
        let refused = writes(&server);
        assert_eq!(
            refused, before,
            "nothing was even tried: it is compared first"
        );
        look_again(app).await;
        look_again(app).await;
        assert_eq!(since(&server, before), written, "{how:?}");
        let events = server.behaviour.events.lock().unwrap().clone();
        assert!(events.iter().any(|e| e["name"] == "Not seen yet"));
        let state = app.sync().latest();
        assert_eq!(state.differences.len(), 1, "{how:?}: {state:?}");
        let shown = format!("{:?}", state.differences[0]);
        assert!(shown.contains("Not seen yet"), "{how:?}: {shown}");
        app.close().await;
    }
}

/// "Delete them there too" is given and under way when one of them changes there: right
/// before the first is looked at. The others go, that one stays and is asked about.
#[tokio::test(start_paused = true)]
async fn of_several_being_deleted_there_one_that_changes_meanwhile_stays() {
    let server = Server::new();
    let (bench, id, _) = differing(&server, Differ::ManyDeletedHere).await;
    let app = &bench.app;
    let before = writes(&server);
    let entries = server.behaviour.events.lock().unwrap().len();
    let (looked, let_go) = server.hold(LOOK);
    press(app, &id, Side::Here).await.unwrap();
    looked.await.unwrap();
    server.edit("Theirs", |event| event["name"] = "Not seen yet".into());
    let_go.send(()).unwrap();
    settled(app).await;
    look_again(app).await;
    assert_eq!(since(&server, before), [0, 0, 3]);
    assert_eq!(
        server.behaviour.events.lock().unwrap().len(),
        entries - 3,
        "exactly three are gone"
    );
    let state = app.sync().latest();
    assert_eq!(state.differences.len(), 1, "{state:?}");
    assert_eq!(state.differences[0].name, "Not seen yet");
    app.close().await;
}

/// A figure is chosen to be taken over, and before he settles it is yet another one there.
/// Then nothing is chosen any more, the row says so, and what is taken is what it shows.
#[tokio::test(start_paused = true)]
async fn a_figure_that_changes_again_does_not_keep_the_old_choice_in_its_row() {
    let server = Server::new();
    let bench = with_a_figure(&server).await;
    let app = &bench.app;
    choose(app, FTP, Side::There).await.unwrap();
    assert!(row_of(app, FTP).unwrap().there.chosen);
    let old = app.sync().latest().foot.settle.clone().unwrap();
    *server.behaviour.rider.lock().unwrap() = Some(RIDER.replace("200", "210"));
    look_again(app).await;
    let row = row_of(app, FTP).unwrap();
    assert_eq!((&*row.there.text, row.there.chosen), ("210 W", false));
    assert_eq!(
        row.note_text.as_deref(),
        Some("This changed meanwhile. Look again.")
    );
    // The button as it was pressed before does nothing.
    let Answer::Settled(results) = send(app, &old).await.unwrap() else {
        panic!("no results");
    };
    assert!(results[0].refused_text.is_some());
    let ours = bench.rider_value(ProfileField::Ftp);
    assert_eq!(ours, Some(ProfileValue::Ftp(190)));
    press(app, FTP, Side::There).await.unwrap();
    assert!(app.proposals().latest().pending.is_empty());
    let ours = bench.rider_value(ProfileField::Ftp);
    assert_eq!(ours, Some(ProfileValue::Ftp(210)));
    app.close().await;
}

/// The same of a session: moved there, chosen, and moved there once more before he
/// settles. The row then says the new day, and that is the one that can be taken.
#[tokio::test(start_paused = true)]
async fn a_session_that_changes_again_does_not_keep_the_old_choice_in_its_row() {
    let server = Server::new();
    let bench = bench(&server);
    same_rider(&bench).await;
    let app = &bench.app;
    common::follow_example(app).await;
    connect(app).await;
    until_in_sync(app).await;
    let next = app.calendar().latest().next.clone().unwrap();
    let to = |day: &str| {
        let at = format!("{day}T00:00:00");
        server.edit_entry(next.id, |event| event["start_date_local"] = at.into());
    };
    to("2026-12-24");
    look_again(app).await;
    let id = format!("session:{}", next.id);
    choose(app, &id, Side::There).await.unwrap();
    to("2026-12-26");
    look_again(app).await;
    let row = row_of(app, &id).unwrap();
    assert_eq!((&*row.there.text, row.there.chosen), ("Sat 26 Dec", false));
    let offer = app.sync().latest().foot.settle.clone().unwrap();
    assert!(offer.refused_text.is_some(), "nothing is chosen: {offer:?}");
    press(app, &id, Side::There).await.unwrap();
    let ours = app.store().read(|r| r.get(next.id)).unwrap().data.date;
    app.close().await;
    assert_eq!(ours.to_string(), "2026-12-26", "the row said Sat 26 Dec");
}

/// The same when it is deleted there after its move was chosen: the row says "Deleted",
/// and settling what was chosen before moves nothing.
#[tokio::test(start_paused = true)]
async fn a_session_deleted_after_its_move_was_chosen_is_not_moved_from_its_row() {
    let server = Server::new();
    let bench = bench(&server);
    same_rider(&bench).await;
    let app = &bench.app;
    common::follow_example(app).await;
    connect(app).await;
    until_in_sync(app).await;
    let next = app.calendar().latest().next.clone().unwrap();
    server.edit_entry(next.id, |event| {
        event["start_date_local"] = "2026-12-24T00:00:00".into();
    });
    look_again(app).await;
    let id = format!("session:{}", next.id);
    choose(app, &id, Side::There).await.unwrap();
    let old = app.sync().latest().foot.settle.clone().unwrap();
    let entry = server.entry(next.id).unwrap();
    server
        .behaviour
        .events
        .lock()
        .unwrap()
        .retain(|event| *event != entry);
    look_again(app).await;
    let row = row_of(app, &id).unwrap();
    assert_eq!(row.there.text, "Deleted");
    assert!(!row.there.chosen && !row.here.chosen, "{row:?}");
    send(app, &old).await.unwrap();
    let ours = app.store().read(|r| r.get(next.id)).unwrap().data.date;
    assert!(app.proposals().latest().pending.is_empty());
    app.close().await;
    assert_eq!(ours, next.date);
}

/// Both places at once: nothing is done twice.
#[tokio::test(start_paused = true)]
async fn the_same_answer_twice_about_a_figure_or_a_ride_counts_once() {
    let file = some_file().await;
    let server = Server::new();
    *server.behaviour.file.lock().unwrap() = file;
    *server.behaviour.activities.lock().unwrap() = evening_ride("Sunday ride");
    let bench = with_a_figure(&server).await;
    let app = &bench.app;
    for id in [FTP, RIDE] {
        let mark = mark_of(app, id);
        let take = || app.settle_one(id, &*mark, DifferenceAction::TakeTheirs);
        // Each reads the file of a ride on its own, so either may be done first: the
        // other is then refused.
        let (one, other) = (take(), take());
        let answers = [one.await, other.await];
        let done = answers.iter().filter(|answer| answer.is_ok()).count();
        assert_eq!(done, 1, "{id}: {answers:?}");
    }
    let fetched = server.requests("GET /api/v1/activity/i55/file");
    assert!((1..=2).contains(&fetched), "{fetched}");
    settled(app).await;
    let rides = app.store().read(|r| r.all::<Ride>()).unwrap();
    assert_eq!(rides.len(), 1, "taken in once");
    let proposals = app.proposals().latest();
    assert_eq!((proposals.pending.len(), proposals.recent.len()), (0, 1));
    // Another value there, to be left.
    *server.behaviour.rider.lock().unwrap() = Some(RIDER.replace("200", "210"));
    look_again(app).await;
    let mark = mark_of(app, FTP);
    let leave = || app.settle_one(FTP, &*mark, DifferenceAction::Leave);
    let (one, other) = (leave(), leave());
    one.await.unwrap();
    let _ = other.await;
    assert_eq!(app.proposals().latest().pending.len(), 0);
    assert_eq!(left_ids(app, "intervals.icu/i7"), [FTP]);
    assert_eq!(
        told(leave().await),
        "This difference is not there any more."
    );
    assert_eq!(writes(&server), [0; 3]);
    app.close().await;
}

/// A figure is taken over at the very moment the account is disconnected: no proposal of an
/// account that is not connected any more stays.
#[tokio::test(start_paused = true)]
async fn no_proposal_of_an_account_outlives_it() {
    for _ in 0..20 {
        let server = Server::new();
        let bench = with_a_figure(&server).await;
        let app = &bench.app;
        let mark = mark_of(app, FTP);
        let take = app.settle_one(FTP, &*mark, DifferenceAction::TakeTheirs);
        tokio::task::yield_now().await;
        app.disconnect_intervals().await.unwrap();
        let taken = take.await;
        app.close_plan().await.unwrap();
        let pending = app.proposals().latest().pending.len();
        app.close().await;
        assert_eq!(pending, 0, "{taken:?}, and nobody is connected");
    }
}

// ---- Choose, then settle ---------------------------------------------------------------

/// Takes a choice back: the offer of the side that is chosen.
async fn unchoose(app: &App, id: &str, side: Side) {
    let row = row_of(app, id).unwrap();
    let side = match side {
        Side::Here => row.here,
        Side::There => row.there,
    };
    assert!(side.chosen);
    send(app, &side.offer).await.unwrap();
}

/// Which values of a row are chosen.
fn chosen(app: &App, id: &str) -> [bool; 2] {
    let row = row_of(app, id).unwrap();
    [row.here.chosen, row.there.chosen]
}

/// The line of the foot and what its button says; and whether it is refused.
fn foot(app: &App) -> (String, String, bool) {
    let foot = app.sync().latest().foot.clone();
    let settle = foot.settle.unwrap();
    (foot.line, settle.label, settle.refused_text.is_some())
}

fn said(line: &str, label: &str, is_refused: bool) -> (String, String, bool) {
    (line.to_owned(), label.to_owned(), is_refused)
}

const WEIGHT: &str = "figure:weight_kg";
const UNTOUCHED: &str = "Nothing is written until you press Settle.";

/// Three differences: the FTP, the weight and a ride that is only there.
async fn with_three(server: &Server) -> Bench {
    *server.behaviour.activities.lock().unwrap() = evening_ride("Sunday ride");
    let bench = with_a_figure(server).await;
    let value = ProfileValue::Weight(61.0);
    bench.app.set_figure(value, None).await.unwrap();
    look_again(&bench.app).await;
    assert_eq!(bench.app.sync().latest().differences.len(), 3);
    bench
}

#[tokio::test(start_paused = true)]
async fn choosing_and_taking_back_write_nothing_and_ask_nothing_there() {
    let server = Server::new();
    let bench = with_three(&server).await;
    let app = &bench.app;
    assert_eq!(foot(app), said(UNTOUCHED, "Settle", true));
    let asked = server.requests("GET");

    choose(app, FTP, Side::There).await.unwrap();
    assert_eq!(chosen(app, FTP), [false, true]);
    assert_eq!(foot(app), said("Takes 1 over here.", "Settle 1", false));
    // The other value of the same row takes its place.
    choose(app, FTP, Side::Here).await.unwrap();
    assert_eq!(chosen(app, FTP), [true, false]);
    assert_eq!(foot(app), said("Leaves 1 as it is.", "Settle 1", false));
    choose(app, RIDE, Side::There).await.unwrap();
    let both = said("Takes 1 over here. Leaves 1 as it is.", "Settle 2", false);
    assert_eq!(foot(app), both);
    choose(app, WEIGHT, Side::There).await.unwrap();
    let all = said("Takes 2 over here. Leaves 1 as it is.", "Settle 3", false);
    assert_eq!(foot(app), all);

    unchoose(app, FTP, Side::Here).await;
    unchoose(app, RIDE, Side::There).await;
    unchoose(app, WEIGHT, Side::There).await;
    assert_eq!(chosen(app, FTP), [false, false]);
    assert_eq!(foot(app), said(UNTOUCHED, "Settle", true));

    choose(app, FTP, Side::There).await.unwrap();
    choose(app, RIDE, Side::There).await.unwrap();
    assert_eq!(server.requests("GET"), asked);
    assert_eq!(writes(&server), [0; 3]);
    let ours = bench.rider_value(ProfileField::Ftp);
    assert_eq!(ours, Some(ProfileValue::Ftp(190)));
    assert_eq!(app.store().read(|r| r.all::<Ride>()).unwrap(), []);
    assert_eq!(left(app, "intervals.icu/i7"), []);
    let proposals = app.proposals().latest();
    assert_eq!((proposals.pending.len(), proposals.recent.len()), (0, 0));

    // Closed without settling: nothing is chosen when it is opened again.
    app.dispatch(Command::ForgetDifferenceChoices)
        .await
        .unwrap();
    assert_eq!(chosen(app, FTP), [false, false]);
    assert_eq!(chosen(app, RIDE), [false, false]);
    assert_eq!(foot(app), said(UNTOUCHED, "Settle", true));
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn the_foot_says_what_each_kind_of_choice_will_do() {
    use Side::{Here, There};
    let cases = [
        (Differ::ChangedThere, Here, "Replaces 1 on intervals.icu."),
        (Differ::ChangedThere, There, "Takes 1 over here."),
        (Differ::TextChangedThere, There, "Leaves 1 as it is."),
        (
            Differ::DeletedThere,
            Here,
            "Sends 1 again on intervals.icu.",
        ),
        (Differ::DeletedThere, There, "Deletes 1 here."),
        (Differ::DeletedHere, Here, "Deletes 1 on intervals.icu."),
        (Differ::ManyDeletedHere, Here, "Deletes 4 on intervals.icu."),
        (Differ::ManyDeletedHere, There, "Leaves 4 as they are."),
    ];
    for (how, side, line) in cases {
        let server = Server::new();
        let (bench, id, _) = differing(&server, how).await;
        let app = &bench.app;
        let before = writes(&server);
        choose(app, &id, side).await.unwrap();
        assert_eq!(
            foot(app),
            said(line, "Settle 1", false),
            "{how:?}, {side:?}"
        );
        assert_eq!(since(&server, before), [0; 3], "{how:?}, {side:?}");
        app.close().await;
    }
}

/// One of three changes there between the choosing and the press: it alone is refused.
#[tokio::test(start_paused = true)]
async fn of_several_answers_the_one_that_is_stale_is_refused_and_the_rest_are_done() {
    let server = Server::new();
    let bench = with_three(&server).await;
    let app = &bench.app;
    choose(app, FTP, Side::There).await.unwrap();
    choose(app, WEIGHT, Side::There).await.unwrap();
    choose(app, RIDE, Side::Here).await.unwrap();
    let offer = app.sync().latest().foot.settle.clone().unwrap();
    *server.behaviour.rider.lock().unwrap() = Some(RIDER.replace("200", "210"));
    look_again(app).await;
    // What is chosen of the others stays; of that one nothing does.
    assert_eq!(chosen(app, FTP), [false, false]);
    assert_eq!(chosen(app, WEIGHT), [false, true]);
    assert_eq!(chosen(app, RIDE), [true, false]);

    let Answer::Settled(results) = send(app, &offer).await.unwrap() else {
        panic!("no results");
    };
    let refused: Vec<(&str, Option<&str>)> = results
        .iter()
        .map(|r| (&*r.id, r.refused_text.as_deref()))
        .collect();
    // In the order of the rows.
    assert_eq!(
        refused,
        [(WEIGHT, None), (FTP, Some(CHANGED)), (RIDE, None)]
    );
    let weight = bench.rider_value(ProfileField::Weight);
    assert_eq!(weight, Some(ProfileValue::Weight(60.0)));
    let ftp = bench.rider_value(ProfileField::Ftp);
    assert_eq!(ftp, Some(ProfileValue::Ftp(190)));
    assert_eq!(left_ids(app, "intervals.icu/i7"), [RIDE]);
    assert!(app.proposals().latest().pending.is_empty());
    let row = row_of(app, FTP).unwrap();
    assert_eq!(row.note_text.as_deref(), Some(CHANGED));
    assert_eq!(app.sync().latest().differences.len(), 1);
    let rest = "2 settled. The rest waits for later.";
    assert_eq!(foot(app), said(rest, "Settle", true));

    // The last one, chosen anew.
    press(app, FTP, Side::There).await.unwrap();
    let state = app.sync().latest();
    assert_eq!(state.differences, []);
    assert_eq!(state.foot.line, "Nothing left to settle.");
    assert_eq!(state.foot.settle, None);
    app.close().await;
}

// ---- 3. What is left as it is ---------------------------------------------------------

/// What was left of one account says nothing of another, and is still left when the first
/// comes back.
#[tokio::test(start_paused = true)]
async fn what_is_left_is_left_of_that_account_alone() {
    let server = Server::new();
    *server.behaviour.activities.lock().unwrap() = evening_ride("Sunday ride");
    let bench = with_a_figure(&server).await;
    let app = &bench.app;
    for id in [FTP, RIDE] {
        press(app, id, Side::Here).await.unwrap();
    }
    let kept = left(app, "intervals.icu/i7");
    assert_eq!(kept.len(), 2);
    app.disconnect_intervals().await.unwrap();
    assert_eq!(app.sync().latest().differences, []);
    assert_eq!(left(app, "intervals.icu/i7"), kept);

    app.connect_intervals("i8", Secret::new(KEY)).await.unwrap();
    let state = until(app, |s| s.compared_unix_ms.is_some() && !s.is_busy).await;
    assert_eq!(state.state_text, "2 to settle", "{state:?}");
    assert_eq!(left(app, "intervals.icu/i8"), []);
    press(app, FTP, Side::Here).await.unwrap();
    // Changed there for that account: only its own is asked anew.
    *server.behaviour.rider.lock().unwrap() = Some(RIDER.replace("200", "210"));
    look_again(app).await;
    assert_eq!(left(app, "intervals.icu/i8"), []);
    assert_eq!(left(app, "intervals.icu/i7"), kept);
    *server.behaviour.rider.lock().unwrap() = None;

    app.connect_intervals("i7", Secret::new(KEY)).await.unwrap();
    let state = until(app, |s| s.compared_unix_ms.is_some() && !s.is_busy).await;
    assert_eq!(state.differences, []);
    assert_eq!(state.state_text, "in sync");
    assert_eq!(left(app, "intervals.icu/i7"), kept);
    app.close().await;
}

/// A ride that was left disappears there, comes back as it was, comes back otherwise.
#[tokio::test(start_paused = true)]
async fn a_ride_that_was_left_and_goes_away_there_asks_nothing() {
    let server = Server::new();
    let rides = |name: Option<&str>| {
        *server.behaviour.activities.lock().unwrap() = name.map(evening_ride).unwrap_or_default();
    };
    rides(Some("Sunday ride"));
    let bench = with_a_figure(&server).await;
    let app = &bench.app;
    press(app, FTP, Side::Here).await.unwrap();
    press(app, RIDE, Side::Here).await.unwrap();
    for name in [None, Some("Sunday ride")] {
        rides(name);
        look_again(app).await;
        assert_eq!(app.sync().latest().differences, [], "{name:?}");
        assert_eq!(left_ids(app, "intervals.icu/i7"), [FTP, RIDE]);
    }
    rides(Some("Another name"));
    look_again(app).await;
    assert!(row_of(app, RIDE).is_some());
    assert_eq!(left_ids(app, "intervals.icu/i7"), [FTP]);
    assert_eq!(writes(&server), [0; 3]);
    app.close().await;
}

/// A ride that was left is then imported by its file: it is known there, not asked about,
/// and never sent.
#[tokio::test(start_paused = true)]
async fn a_ride_that_was_left_can_still_be_imported_by_hand() {
    let file = some_file().await;
    let server = Server::new();
    *server.behaviour.activities.lock().unwrap() = vec![
        json!({"id": "i55", "start_date_local": "2026-12-22T17:30:00", "type": "Ride",
            "name": "Mine", "elapsed_time": 40}),
    ];
    let bench = with_a_figure(&server).await;
    let app = &bench.app;
    press(app, RIDE, Side::Here).await.unwrap();
    let path = bench.root.path().join("mine.fit");
    std::fs::write(&path, &file).unwrap();
    app.import_file(path).await.unwrap();
    app.set_setting("sync.calendar", SettingValue::Bool(true))
        .await
        .unwrap();
    look_again(app).await;
    tokio::time::sleep(Duration::from_secs(4000)).await;
    let rides = app.store().read(|r| r.all::<Ride>()).unwrap();
    assert_eq!(rides.len(), 1);
    assert_eq!(row_of(app, RIDE), None);
    assert_eq!(writes(&server), [0; 3]);
    app.close().await;
}

/// Leaving a figure answers the proposal to take over that figure and no other: not one that
/// takes over more, not that of another figure, not the coach's.
#[tokio::test(start_paused = true)]
async fn leaving_a_figure_declines_nothing_else() {
    let server = Server::new();
    let bench = bench(&server);
    let app = &bench.app;
    bench.set_rider(190).await;
    app.connect_intervals("i7", Secret::new(KEY)).await.unwrap();
    until(app, |s| s.compared_unix_ms.is_some() && !s.is_busy).await;
    let pending = || {
        app.store()
            .read(|r| r.proposals(coach_core::model::ProposalStatus::Pending))
            .unwrap()
    };
    let heart = "figure:max_heart_rate";
    // A proposal that waits to take over the heart rate alone.
    let made = app.store().write(|writer| {
        let change = Change::SetProfile(ProfileEntry {
            from: TODAY,
            value: ProfileValue::MaxHeartRate(191),
            note: String::new(),
        });
        let draft = Draft {
            changes: vec![change],
            reason: "From there.".to_owned(),
            evidence: Vec::new(),
            about: None,
            expires_at: None,
        };
        writer.propose(Source::Sync, draft)
    });
    made.unwrap();
    app.close_plan().await.unwrap();
    press(app, FTP, Side::Here).await.unwrap();
    assert_eq!(pending().len(), 1, "that of the heart rate waits still");
    press(app, heart, Side::Here).await.unwrap();
    assert_eq!(pending().len(), 0);

    // Both in one, as an interface may ask for them: they are not taken apart.
    let made = app.pull_profile().await.unwrap().unwrap();
    app.store()
        .write(|writer| writer.forget_left_alone("intervals.icu/i7", FTP))
        .unwrap();
    app.close_plan().await.unwrap();
    press(app, FTP, Side::Here).await.unwrap();
    let waits = pending();
    assert_eq!(waits.len(), 1);
    assert_eq!(
        (waits[0].id, waits[0].data.draft.changes.len()),
        (made.id, 2)
    );

    // The coach's own is about the same figure and is his to answer apart.
    app.decline(made.id, "").await.unwrap();
    let change = coach_core::model::Change::SetProfile(coach_core::model::ProfileEntry {
        from: TODAY,
        value: ProfileValue::Ftp(200),
        note: String::new(),
    });
    let draft = coach_core::model::Draft {
        changes: vec![change],
        reason: "You are stronger.".to_owned(),
        evidence: Vec::new(),
        about: None,
        expires_at: None,
    };
    app.store()
        .write(|writer| {
            writer.propose(coach_core::model::Source::Coach, draft)?;
            writer.forget_left_alone("intervals.icu/i7", FTP)
        })
        .unwrap();
    app.close_plan().await.unwrap();
    press(app, FTP, Side::Here).await.unwrap();
    assert_eq!(pending().len(), 1, "the coach's");
    app.close().await;
}

/// The value there is another by the time "Leave it" arrives: it is refused, nothing is
/// kept, and what is there now is asked. Also when a look is under way meanwhile.
#[tokio::test(start_paused = true)]
async fn leaving_what_has_changed_since_it_was_shown_keeps_nothing() {
    let server = Server::new();
    *server.behaviour.activities.lock().unwrap() = evening_ride("Sunday ride");
    let bench = with_a_figure(&server).await;
    let app = &bench.app;
    let marks = [FTP, RIDE].map(|id| mark_of(app, id));
    let change = || {
        *server.behaviour.rider.lock().unwrap() = Some(RIDER.replace("200", "210"));
        *server.behaviour.activities.lock().unwrap() = evening_ride("Another name");
    };
    // The look has begun, and he answers what is on the page before it is over.
    let (looked, let_go) = server.hold("GET /api/v1/athlete/i7/activities?");
    app.sync_now().await.unwrap();
    looked.await.unwrap();
    for (id, mark) in [FTP, RIDE].into_iter().zip(&marks) {
        app.settle_one(id, &**mark, DifferenceAction::Leave)
            .await
            .unwrap();
    }
    change();
    let_go.send(()).unwrap();
    settled(app).await;
    look_again(app).await;
    let state = app.sync().latest();
    assert_eq!(state.differences.len(), 2, "{state:?}");
    assert_eq!(left(app, "intervals.icu/i7"), []);
    // The old answers once more: refused now.
    for (id, mark) in [FTP, RIDE].into_iter().zip(&marks) {
        let late = app.settle_one(id, &**mark, DifferenceAction::Leave);
        assert_eq!(told(late.await), CHANGED, "{id}");
    }
    assert_eq!(left(app, "intervals.icu/i7"), []);
    app.close().await;
}

// ---- 5. What the overview says --------------------------------------------------------

/// The count is that of the rows, and what cannot be read is not among them.
#[tokio::test(start_paused = true)]
async fn the_count_is_that_of_the_rows() {
    let server = Server::new();
    let mut rides = evening_ride("Sunday ride");
    for number in 0..3 {
        rides.push(json!({"id": format!("s{number}"), "source": "STRAVA",
            "start_date_local": format!("2026-12-1{number}T09:00:00"),
            "_note": "STRAVA activities are not available via the API"}));
    }
    *server.behaviour.activities.lock().unwrap() = rides;
    let (bench, ..) = differing(&server, Differ::ChangedThere).await;
    let app = &bench.app;
    let counted = |app: &App, count: usize| {
        let state = app.sync().latest();
        assert_eq!(state.differences.len(), count, "{state:?}");
        assert_eq!(state.state_text, format!("{count} to settle"));
        assert_eq!(state.status, state.state_text);
        let said = state.differences_text.clone().unwrap();
        assert!(said.starts_with(&format!("{count} difference")), "{said}");
        let held = state.held_back_text.clone().unwrap();
        assert!(held.starts_with("3 recent rides cannot be read"), "{held}");
        // A mark in the calendar for each session that is there, and for nothing else.
        let marked = state.differences.iter().filter(|d| d.session.is_some());
        let of_a_session = |d: &&SyncDifference| {
            matches!(
                d.kind,
                DifferenceKind::SessionChanged
                    | DifferenceKind::SessionDeleted
                    | DifferenceKind::SessionChangedBoth
            )
        };
        assert_eq!(
            marked.count(),
            state.differences.iter().filter(of_a_session).count()
        );
    };
    counted(app, 2);
    press(app, RIDE, Side::Here).await.unwrap();
    counted(app, 1);
    let id = app.sync().latest().differences[0].id.clone();
    press(app, &id, Side::Here).await.unwrap();
    let state = settled(app).await;
    assert_eq!(state.state_text, "in sync");
    assert!(state.held_back_text.is_some() && state.differences_text.is_none());
    app.close().await;
}

/// Everything the overview says in words, for whoever looks for something in it.
fn all_said(state: &SyncOverview) -> String {
    let said = [
        Some(&state.state_text),
        Some(&state.account_text),
        state.problem_text.as_ref(),
        state.compare_problem_text.as_ref(),
    ];
    let said: Vec<&str> = said.into_iter().flatten().map(|text| &**text).collect();
    said.join(" | ")
}

/// A session that intervals.icu has refused was told in the bar and in the settings ("1
/// refused"), and nowhere else. A figure that differs is there most of the time: then nothing
/// of it is said any more, and the session is missing there without a word.
#[tokio::test(start_paused = true)]
async fn what_was_refused_is_still_told_while_a_difference_waits() {
    for with_a_difference in [false, true] {
        let server = Server::new();
        let bench = bench(&server);
        same_rider(&bench).await;
        let app = &bench.app;
        common::follow_example(app).await;
        connect(app).await;
        until_in_sync(app).await;
        server.behaviour.writes.store(422, Ordering::Relaxed);
        let next = app.calendar().latest().next.clone().unwrap().id;
        app.move_session(next, TODAY.tomorrow().unwrap())
            .await
            .unwrap();
        settled(app).await;
        assert_eq!(app.sync().latest().refused, 1);
        if with_a_difference {
            bench.set_rider(190).await;
        }
        let said = all_said(&app.sync().latest());
        app.close().await;
        assert!(
            said.contains("refused"),
            "with a difference: {with_a_difference}: {said}"
        );
    }
}

/// With the key no longer accepted that is said first, and what waits for the rider beside
/// it; with a server that is down the settings say why.
#[tokio::test(start_paused = true)]
async fn a_key_that_is_refused_and_a_server_that_is_down_are_told_beside_the_differences() {
    let server = Server::new();
    let (bench, ..) = differing(&server, Differ::ChangedThere).await;
    let app = &bench.app;
    server.says(503);
    app.sync_now().await.unwrap();
    tokio::time::sleep(Duration::from_secs(60)).await;
    let state = until(app, |s| !s.is_busy).await;
    assert_eq!(state.state_text, "1 to settle");
    assert!(state.compare_problem_text.is_some(), "{state:?}");
    server.says(401);
    app.sync_now().await.unwrap();
    let state = until(app, |s| s.account == AccountState::KeyRefused && !s.is_busy).await;
    assert_eq!(state.state_text, "the key is no longer accepted");
    assert_eq!(state.account_text, "The key is no longer accepted");
    assert_eq!(
        state.differences_text.as_deref(),
        Some("1 difference with intervals.icu")
    );
    app.close().await;
}

// ---- 6. Locks -------------------------------------------------------------------------

/// Looks, comparisons, answers, settings and pages all at once, for many rounds. The figures
/// and the rides change there every time, so that each look has something to forget in the
/// store while pages are made from it. As long as rounds come to an end nobody waits for
/// ever; tried with the look forgetting under the lock of what was seen, it is stuck within
/// the first rounds.
#[test]
fn nobody_waits_for_ever() {
    const ROUNDS: u32 = 60;
    let (told, rounds_done) = mpsc::channel();
    std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .start_paused(true)
            .build()
            .unwrap();
        runtime.block_on(rounds(ROUNDS, &told));
    });
    let mut last = None;
    while last != Some(ROUNDS) {
        match rounds_done.recv_timeout(Duration::from_secs(60)) {
            Ok(round) => last = Some(round),
            Err(why) => panic!("stuck or failed after round {last:?}: {why}"),
        }
    }
}

async fn rounds(count: u32, told: &mpsc::Sender<u32>) {
    let server = Server::new();
    let (bench, ..) = differing(&server, Differ::ManyDeletedHere).await;
    let app = &bench.app;
    let is_on = Arc::new(AtomicBool::new(true));
    // Pages are made again and the store is written to by others all the while.
    let mut others = Vec::new();
    for _ in 0..3 {
        let (app, is_on) = (app.clone(), Arc::clone(&is_on));
        let runtime = tokio::runtime::Handle::current();
        others.push(std::thread::spawn(move || {
            while is_on.load(Ordering::Relaxed) {
                let note = |writer: &mut coach_store::Writer<'_>| {
                    writer.leave_alone("nobody", "figure:none", "x")
                };
                app.store().write(note).unwrap();
                // No faster than the pages can be made, or they fall behind without end.
                runtime.block_on(app.close_plan()).unwrap();
            }
        }));
    }
    let action = |id: &str| match id {
        "deleted_here" => DifferenceAction::KeepMine,
        _ => DifferenceAction::Leave,
    };
    for round in 0..count {
        let ftp = (205 + round % 7).to_string();
        *server.behaviour.rider.lock().unwrap() = Some(RIDER.replace("200", &ftp));
        *server.behaviour.activities.lock().unwrap() = evening_ride(&format!("Ride {round}"));
        app.sync_now().await.unwrap();
        for id in [FTP, RIDE, "deleted_here"] {
            app.settle_one(id, mark_of(app, id), action(id)).forget();
        }
        if round % 5 == 0 {
            app.pull_profile().forget();
            let is_mirrored = SettingValue::Bool(round % 2 == 0);
            app.set_setting("sync.calendar", is_mirrored).await.unwrap();
        }
        tokio::time::sleep(Duration::from_millis(1500)).await;
        // Everything asked before is done.
        app.close_plan().await.unwrap();
        told.send(round).unwrap();
    }
    is_on.store(false, Ordering::Relaxed);
    for other in others {
        let joined = tokio::task::spawn_blocking(move || other.join()).await;
        joined.unwrap().unwrap();
    }
    until(app, |s| !s.is_busy).await;
    app.close().await;
    told.send(count).unwrap();
}

// ---- 7. Migration 13 ------------------------------------------------------------------

/// A store of version 12 with data: every row that was there is there, nothing is left as it
/// is, and it can be used.
#[test]
fn a_store_of_version_12_keeps_every_row_and_has_left_nothing() {
    let old = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../coach-store/fixtures/v12.db"
    );
    let root = tempfile::tempdir().unwrap();
    let file = root.path().join("coach.db");
    std::fs::copy(old, &file).unwrap();
    let rows = || {
        let database = rusqlite::Connection::open(&file).unwrap();
        let mut names = database
            .prepare("SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name")
            .unwrap();
        let names: Vec<String> = names
            .query_map([], |row| row.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        let mut all = std::collections::BTreeMap::new();
        for name in names {
            let mut query = database
                .prepare(&format!("SELECT * FROM \"{name}\""))
                .unwrap();
            let wide = query.column_count();
            let cells = |row: &rusqlite::Row<'_>| {
                let cell = |at| format!("{:?}", row.get::<_, rusqlite::types::Value>(at).unwrap());
                Ok((0..wide).map(cell).collect::<Vec<_>>())
            };
            let mut found: Vec<_> = query
                .query_map([], cells)
                .unwrap()
                .map(Result::unwrap)
                .collect();
            found.sort();
            all.insert(name, found);
        }
        all
    };
    let before = rows();
    assert_eq!(before["migration"].len(), 12);
    assert!(!before["sync_state"].is_empty() && !before.contains_key("left_alone"));
    let store = coach_store::Store::open(coach_app_core::DataDir::at(root.path())).unwrap();
    assert!(
        store
            .read(|r| r.left_alone("intervals.icu/i7"))
            .unwrap()
            .is_empty()
    );
    let after = rows();
    assert_eq!(after["migration"].len(), 15);
    // Migration 15 keeps what an attempt met by its kind: the rows stay, in other words.
    assert_eq!(after["sync_state"].len(), before["sync_state"].len());
    for (name, rows) in before
        .iter()
        .filter(|(name, _)| !["migration", "sync_state"].contains(&name.as_str()))
    {
        assert_eq!(&after[name], rows, "{name}");
    }
    store
        .write(|w| w.leave_alone("intervals.icu/i7", FTP, "one"))
        .unwrap();
    store
        .write(|w| w.leave_alone("intervals.icu/i7", FTP, "two"))
        .unwrap();
    let left = store.read(|r| r.left_alone("intervals.icu/i7")).unwrap();
    assert_eq!(
        left.into_iter().collect::<Vec<_>>(),
        [(FTP.to_owned(), "two".to_owned())]
    );
}

// ---- 8. Second read, of the cures -----------------------------------------------------

/// Deleted here, and the service refuses to delete it, twice: after "Delete it there too" it
/// is asked again, and it is the very same question, with the same mark. So whoever shows it
/// cannot tell by the mark alone that his answer came to nothing.
#[tokio::test(start_paused = true)]
async fn a_deletion_that_is_refused_twice_is_asked_again_with_the_same_mark() {
    let server = Server::new();
    let bench = bench(&server);
    same_rider(&bench).await;
    let app = &bench.app;
    common::follow_example(app).await;
    connect(app).await;
    until_in_sync(app).await;
    let next = app.calendar().latest().next.clone().unwrap().id;
    let id = format!("session:{next}");
    server.behaviour.writes.store(422, Ordering::Relaxed);
    app.delete_session(next).await.unwrap();
    settled(app).await;
    look_again(app).await;
    let first = row_of(app, &id).unwrap();
    press(app, &id, Side::Here).await.unwrap();
    assert_eq!(row_of(app, &id), None, "answered");
    settled(app).await;
    look_again(app).await;
    let again = row_of(app, &id).unwrap();
    app.close().await;
    assert_eq!(again, first);
}

/// Added with the cures of the second read: a refused deletion has a row, where it can be
/// answered, and is not counted beside it.
#[tokio::test(start_paused = true)]
async fn a_refused_deletion_is_told_by_its_row_and_not_counted_as_well() {
    let server = Server::new();
    let bench = bench(&server);
    same_rider(&bench).await;
    let app = &bench.app;
    common::follow_example(app).await;
    connect(app).await;
    until_in_sync(app).await;
    let next = app.calendar().latest().next.clone().unwrap().id;
    server.behaviour.writes.store(422, Ordering::Relaxed);
    app.delete_session(next).await.unwrap();
    settled(app).await;
    look_again(app).await;
    let state = app.sync().latest();
    app.close().await;
    assert!(
        state
            .differences
            .iter()
            .any(|d| d.id == format!("session:{next}"))
    );
    assert_eq!((state.refused, &state.refused_text), (0, &None));
    assert_eq!(state.account_text, "Connected");
}
