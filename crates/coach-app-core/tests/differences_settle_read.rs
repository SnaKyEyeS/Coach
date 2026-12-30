//! A third reading of the differences with intervals.icu (issue 156), by somebody who did
//! not write them, after they became "choose, then settle": that choosing writes nothing,
//! that the foot says what settling then does, that no answer counts for what was not
//! shown, and what becomes of the others when one goes wrong. Against a server of our own;
//! nothing here talks to the real one.
//!
//! The server and its helpers are those of `differences_read.rs`, as far as they are needed
//! here; this one can also lose a request, or its answer.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::io::{Read as _, Write as _};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use coach_app_core::command::{Answer, Command};
use coach_app_core::offer::Offer;
use coach_app_core::prepare::RideChoice;
use coach_app_core::ride::RideAction;
use coach_app_core::sync::{
    DifferenceAction, DifferenceAnswer, DifferenceResult, Secret, SyncDifference, SyncOverview,
};
use coach_app_core::{App, AppError, Reply};
use coach_core::model::settings::SettingValue;
use coach_core::model::{
    Change, Draft, Id, PlannedSession, ProfileEntry, ProfileField, ProfileValue, Ride,
    SessionStatus, Source,
};
use common::{Bench, TODAY, clock, options};
use serde_json::{Value, json};
use tokio::sync::oneshot;

use DifferenceAction::{KeepMine, Leave, TakeTheirs};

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
    /// It says no length of any entry: what an app that did not read lengths made of them.
    hides_lengths: AtomicBool,
    /// Its answer to a write has the entry without what it has read in the text.
    answers_without_steps: AtomicBool,
    /// What goes wrong with a request, by its first line and its body; none: nothing.
    fault: Mutex<Option<Fault>>,
    /// Holds the next request that begins so: see [`Server::hold`].
    held: Mutex<Option<(&'static str, Gate)>>,
}

/// Decides what goes wrong with a request.
type Fault = Box<dyn FnMut(&str, &[u8]) -> Option<Wrong> + Send>;

/// How a request goes wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Wrong {
    /// It gets this answer, and nothing is done.
    Status(u32),
    /// The connection is gone before anything is done.
    Lost,
    /// It is done, and the connection is gone before the answer.
    Unanswered,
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
        if path.ends_with("/activities") {
            return (200, json(self.activities.lock().unwrap().clone().into()));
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
                let listed = listed(&events, query).into_iter();
                (
                    200,
                    json(listed.map(|event| self.told(event, true)).collect()),
                )
            }
            ("POST", ..) => {
                let mut event: Value = serde_json::from_slice(body).unwrap();
                event["id"] = number.into();
                events.push(event.clone());
                (200, json(self.told(event, false)))
            }
            (_, _, None) => (404, b"{}".to_vec()),
            ("PUT", _, Some(at)) => {
                let changes: Value = serde_json::from_slice(body).unwrap();
                for (key, value) in changes.as_object().unwrap() {
                    events[at][key] = value.clone();
                }
                (200, json(self.told(events[at].clone(), false)))
            }
            ("DELETE", _, Some(at)) => (200, json(events.remove(at))),
            (_, _, Some(at)) => (200, json(self.told(events[at].clone(), true))),
        }
    }

    /// An entry as it is told: with the steps that are in its text, from which its length is
    /// worked out whatever was given for it.
    fn told(&self, mut event: Value, is_read: bool) -> Value {
        let text = event["description"].as_str().unwrap_or_default();
        let steps = text.lines().filter(|line| line.starts_with("- ")).count();
        if steps > 0 {
            event["moving_time"] = (601 * steps).into();
            let steps = vec![json!({"duration": 601}); steps];
            event["workout_doc"] = json!({"steps": steps, "duration": event["moving_time"]});
        }
        let entry = event.as_object_mut().unwrap();
        if self.hides_lengths.load(Ordering::Relaxed) {
            entry.remove("moving_time");
        }
        if !is_read && self.answers_without_steps.load(Ordering::Relaxed) {
            entry.remove("workout_doc");
        }
        event
    }
}

/// The events of the days and of the kind that are asked for, both ends included.
fn listed(events: &[Value], query: &str) -> Vec<Value> {
    let day = |name: &str| {
        let mut parts = query.split('&').filter_map(|part| part.split_once('='));
        parts.find(|(key, _)| *key == name).unwrap().1
    };
    let (oldest, newest, kind) = (day("oldest"), day("newest"), day("category"));
    let is_asked = |event: &&Value| {
        let day = &event["start_date_local"].as_str().unwrap()[..10];
        (oldest..=newest).contains(&day) && event["category"] == kind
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
    let wrong = match behaviour.fault.lock().unwrap().as_mut() {
        Some(fault) => fault(&line, &body),
        None => None,
    };
    match wrong {
        Some(Wrong::Lost) => return,
        Some(Wrong::Unanswered) => {
            behaviour.reply(&line, number, &body);
            return;
        }
        _ => {}
    }
    let usual = match wrong {
        Some(Wrong::Status(status)) => status,
        _ => behaviour.status.load(Ordering::Relaxed),
    };
    let (status, body) = match usual {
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
    let on = SettingValue::Bool(true);
    app.set_setting("sync.calendar", on).await.unwrap();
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

/// Waits until nothing is on its way any more.
async fn settled(app: &App) -> Arc<SyncOverview> {
    tokio::time::sleep(Duration::from_secs(60)).await;
    until(app, |s| !s.is_busy && s.waiting == 0).await
}

/// Lets time go on while a request is held. It stands still by itself then, as whoever waits
/// for the answer is at work; and the request is given up after half a minute of real time,
/// so nothing may wait for that.
async fn pass_until(app: &App, is_wanted: impl Fn(&SyncOverview) -> bool) {
    pass(Duration::from_secs(3)).await;
    for _ in 0..200 {
        if is_wanted(&app.sync().latest()) {
            return;
        }
        pass(Duration::from_millis(500)).await;
    }
    panic!("{:?}", app.sync().latest());
}

async fn pass(time: Duration) {
    const STEP: Duration = Duration::from_millis(100);
    for _ in 0..time.as_millis() / STEP.as_millis() {
        tokio::time::advance(STEP).await;
        tokio::task::spawn_blocking(|| std::thread::sleep(Duration::from_millis(3)))
            .await
            .unwrap();
    }
}

/// Looks there again and waits until all of that is over.
async fn look_again(app: &App) -> Arc<SyncOverview> {
    app.sync_now().await.unwrap();
    settled(app).await
}

impl Server {
    /// Changes the entry of a session, as the rider can on the platform's own page.
    fn edit(&self, id: Id<PlannedSession>, change: impl FnOnce(&mut Value)) {
        let name = format!("coach-session-{id}");
        let mut events = self.behaviour.events.lock().unwrap();
        let mut events = events.iter_mut();
        change(events.find(|e| e["external_id"] == name.as_str()).unwrap());
    }

    fn delete(&self, id: Id<PlannedSession>) {
        let name = format!("coach-session-{id}");
        let mut events = self.behaviour.events.lock().unwrap();
        events.retain(|e| e["external_id"] != name.as_str());
    }

    /// All that is there of a session: more than one if it was sent twice.
    fn entries(&self, id: Id<PlannedSession>) -> Vec<Value> {
        let name = format!("coach-session-{id}");
        let events = self.behaviour.events.lock().unwrap();
        let of_it = events.iter().filter(|e| e["external_id"] == name.as_str());
        of_it.cloned().collect()
    }

    /// What goes wrong from now on.
    fn goes_wrong(&self, fault: impl FnMut(&str, &[u8]) -> Option<Wrong> + Send + 'static) {
        *self.behaviour.fault.lock().unwrap() = Some(Box::new(fault));
    }

    fn is_well(&self) {
        *self.behaviour.fault.lock().unwrap() = None;
    }

    /// What has been written there so far: POST, PUT, DELETE.
    fn writes(&self) -> [usize; 3] {
        ["POST", "PUT", "DELETE"].map(|method| self.requests(method))
    }

    fn since(&self, before: [usize; 3]) -> [usize; 3] {
        let now = self.writes();
        [0, 1, 2].map(|i| now[i] - before[i])
    }
}

/// One side of a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    Here,
    There,
}
use Side::{Here, There};

const FTP: &str = "figure:ftp_w";
const WEIGHT: &str = "figure:weight_kg";
const RIDE: &str = "ride:i55";
const GROUP: &str = "deleted_here";
const CHANGED: &str = "This changed meanwhile. Look again.";
const GONE: &str = "This difference is not there any more.";
const NO_CHOICE: &str = "That cannot be done about this difference.";
/// None was refused.
const NONE: [(&str, &str); 0] = [];
const UNTOUCHED: &str = "Nothing is written until you press Settle.";

fn row_of(app: &App, id: &str) -> Option<SyncDifference> {
    let state = app.sync().latest();
    state.differences.iter().find(|d| d.id == id).cloned()
}

fn rows(app: &App) -> Vec<String> {
    let state = app.sync().latest();
    state.differences.iter().map(|d| d.id.clone()).collect()
}

fn line(app: &App) -> String {
    app.sync().latest().foot.line.clone()
}

fn command_of(offer: &Offer) -> Command {
    let command = offer.command.clone().unwrap();
    serde_json::from_value(command.into()).unwrap()
}

/// Presses a value of a row: its offer, as it is.
async fn choose(app: &App, id: &str, side: Side) {
    let row = row_of(app, id).unwrap_or_else(|| panic!("no row {id}: {:?}", rows(app)));
    let side = match side {
        Here => row.here,
        There => row.there,
    };
    app.dispatch(command_of(&side.offer)).await.unwrap();
}

/// The answers that "Settle" would send now.
fn answers(app: &App) -> Vec<DifferenceAnswer> {
    let settle = app.sync().latest().foot.settle.clone().unwrap();
    match command_of(&settle) {
        Command::SettleDifferences { answers } => answers,
        other => panic!("{other:?}"),
    }
}

/// Presses "Settle".
async fn settle(app: &App) -> Vec<DifferenceResult> {
    let settle = app.sync().latest().foot.settle.clone().unwrap();
    match app.dispatch(command_of(&settle)).await.unwrap() {
        Answer::Settled(results) => results,
        other => panic!("{other:?}"),
    }
}

fn answer_to(app: &App, id: &str, action: DifferenceAction) -> DifferenceAnswer {
    DifferenceAnswer {
        id: id.to_owned(),
        mark: row_of(app, id).unwrap().mark,
        action,
    }
}

/// Which were refused, and why.
fn refused(results: &[DifferenceResult]) -> Vec<(&str, &str)> {
    let why = |r: &DifferenceResult| r.refused_text.is_some();
    let refused = results.iter().filter(|r| why(r));
    refused
        .map(|r| (&*r.id, r.refused_text.as_deref().unwrap()))
        .collect()
}

/// Every row of every table of the store.
fn all_that_is_kept(app: &App) -> String {
    let file = app.store().data_dir().root().join("coach.db");
    let database = rusqlite::Connection::open(file).unwrap();
    let mut names = database
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name")
        .unwrap();
    let names: Vec<String> = names
        .query_map([], |row| row.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    let mut all = String::new();
    for name in names {
        let mut query = database
            .prepare(&format!("SELECT * FROM \"{name}\""))
            .unwrap();
        let wide = query.column_count();
        let mut rows = query.query([]).unwrap();
        while let Some(row) = rows.next().unwrap() {
            all.push_str(&name);
            for at in 0..wide {
                let cell = row.get::<_, rusqlite::types::Value>(at).unwrap();
                all.push_str(&format!(" {cell:?}"));
            }
            all.push('\n');
        }
    }
    all
}

fn session_of(app: &App, id: Id<PlannedSession>) -> Option<PlannedSession> {
    app.store()
        .read(|r| r.find(id))
        .unwrap()
        .map(|record| record.data)
}

fn rides(app: &App) -> usize {
    app.store().read(|r| r.all::<Ride>()).unwrap().len()
}

fn row_name(id: Id<PlannedSession>) -> String {
    format!("session:{id}")
}

/// The file of a real ride of the app, as another recorder would have it there.
async fn some_file() -> Vec<u8> {
    let elsewhere = Bench::ready().await;
    let app = &elsewhere.app;
    app.choose(RideChoice::Free).await.unwrap();
    app.start_ride().await.unwrap();
    elsewhere.ride_for(Duration::from_secs(40)).await;
    app.act(RideAction::Save);
    let ride = elsewhere.end().await.ride.unwrap();
    let file = std::fs::read(app.fit_file(ride).await.unwrap()).unwrap();
    app.close().await;
    file
}

/// One of every kind of difference, and which session each is of.
struct Everything {
    bench: Bench,
    /// Moved and renamed there, to five in the afternoon.
    moved: Id<PlannedSession>,
    /// Its steps were rewritten there.
    rewritten: Id<PlannedSession>,
    /// Deleted there.
    deleted_there: Id<PlannedSession>,
    /// Moved on both sides, to different days.
    both: Id<PlannedSession>,
    /// Renamed there and deleted here: told in one row.
    group: Vec<Id<PlannedSession>>,
}

impl Everything {
    /// The names of all rows: three sessions that were changed, one that was deleted
    /// there, those deleted here, two figures and a ride.
    fn names(&self) -> Vec<String> {
        let sessions = [self.moved, self.rewritten, self.deleted_there, self.both];
        let mut names: Vec<String> = sessions.into_iter().map(row_name).collect();
        names.extend([GROUP, FTP, WEIGHT, RIDE].map(str::to_owned));
        names
    }
}

/// An app in sync, whose sessions are there.
async fn in_sync(server: &Server) -> (Bench, Vec<Id<PlannedSession>>) {
    let bench = bench(server);
    let app = &bench.app;
    bench.set_rider(200).await;
    let heart = ProfileValue::MaxHeartRate(191);
    app.set_figure(heart, None).await.unwrap();
    common::follow_example(app).await;
    connect(app).await;
    let state = settled(app).await;
    assert_eq!(state.status, "in sync");
    let last = TODAY.saturating_add(jiff::Span::new().days(60));
    let coming = app.store().read(|r| r.sessions_between(TODAY, last));
    let coming = coming.unwrap().into_iter();
    let planned = coming.filter(|s| s.data.status == SessionStatus::Planned);
    (bench, planned.map(|s| s.id).collect())
}

async fn everything(server: &Server) -> Everything {
    let (bench, ids) = in_sync(server).await;
    let app = &bench.app;
    server.edit(ids[0], |event| {
        event["name"] = "Theirs".into();
        event["start_date_local"] = "2027-02-10T17:00:00".into();
    });
    server.edit(ids[1], |event| event["description"] = "- 3x20m 95%".into());
    server.delete(ids[2]);
    server.edit(ids[3], |event| {
        event["start_date_local"] = "2027-02-11T00:00:00".into();
    });
    let other_day = jiff::civil::date(2027, 2, 12);
    app.move_session(ids[3], other_day).await.unwrap();
    for id in &ids[4..8] {
        server.edit(*id, |event| event["name"] = "Theirs too".into());
        app.delete_session(*id).await.unwrap();
    }
    for value in [ProfileValue::Ftp(190), ProfileValue::Weight(61.0)] {
        app.set_figure(value, None).await.unwrap();
    }
    *server.behaviour.activities.lock().unwrap() = vec![
        json!({"id": "i55", "start_date_local": "2026-12-20T09:00:00", "type": "Ride",
            "name": "Sunday ride", "elapsed_time": 2700}),
    ];
    look_again(app).await;
    let made = Everything {
        moved: ids[0],
        rewritten: ids[1],
        deleted_there: ids[2],
        both: ids[3],
        group: ids[4..8].to_vec(),
        bench,
    };
    let mut shown = rows(&made.bench.app);
    let mut names = made.names();
    shown.sort();
    names.sort();
    assert_eq!(shown, names);
    made
}

// ---- Choosing -------------------------------------------------------------------------

/// Every value of every row is chosen and taken back, the list is closed, and the app is
/// started again: not one row of the store is another, and nothing is asked there.
#[tokio::test(start_paused = true)]
async fn choosing_leaves_every_row_of_the_store_and_asks_nothing_there() {
    let server = Server::new();
    let all = everything(&server).await;
    let app = &all.bench.app;
    let kept = all_that_is_kept(app);
    let asked = server.requests("");
    let writes = server.writes();
    for side in [Here, There] {
        for name in all.names() {
            choose(app, &name, side).await;
        }
        assert_eq!(answers(app).len(), 8, "{side:?}");
    }
    // Pressed again, a value is chosen no more.
    for name in all.names() {
        choose(app, &name, There).await;
    }
    assert_eq!(line(app), UNTOUCHED);
    for name in all.names() {
        choose(app, &name, There).await;
    }
    app.dispatch(Command::ForgetDifferenceChoices)
        .await
        .unwrap();
    assert_eq!(line(app), UNTOUCHED);
    assert_eq!(server.requests(""), asked);
    assert!(all_that_is_kept(app) == kept, "the store was written to");
    // Chosen, and closed for good without settling.
    for name in all.names() {
        choose(app, &name, Here).await;
    }
    assert!(all_that_is_kept(app) == kept, "the store was written to");
    app.close().await;
    let mut again = options(&all.bench.root, &all.bench.sim, clock(TODAY));
    again.intervals_server = Some(server.address.clone());
    let app = App::attach(again).unwrap();
    until(&app, |s| s.differences.len() == 8 && !s.is_busy).await;
    settled(&app).await;
    assert_eq!(line(&app), UNTOUCHED);
    assert_eq!(server.since(writes), [0; 3]);
    app.close().await;
}

// ---- What the foot says ---------------------------------------------------------------

/// Ours of everything: what is replaced, sent again and deleted there is what the line
/// says, and nothing changes here.
#[tokio::test(start_paused = true)]
async fn the_foot_is_true_of_ours_of_everything() {
    let server = Server::new();
    let all = everything(&server).await;
    let app = &all.bench.app;
    for name in all.names() {
        choose(app, &name, Here).await;
    }
    assert_eq!(
        line(app),
        "Replaces 3, sends 1 again and deletes 4 on intervals.icu. Leaves 3 as they are."
    );
    let before = server.writes();
    let ours = |id| session_of(app, id).unwrap();
    let sessions = [all.moved, all.rewritten, all.deleted_there, all.both];
    let here = sessions.map(ours);
    assert_eq!(refused(&settle(app).await), NONE);
    settled(app).await;
    look_again(app).await;
    assert_eq!(server.since(before), [1, 3, 4]);
    assert_eq!(sessions.map(ours), here, "nothing changed here");
    for (id, ours) in sessions.into_iter().zip(&here) {
        let there = server.entries(id);
        assert_eq!(there.len(), 1);
        assert_eq!(there[0]["name"], ours.title.as_str());
        let day = there[0]["start_date_local"].as_str().unwrap();
        assert!(day.starts_with(&ours.date.to_string()), "{day}");
    }
    for id in &all.group {
        assert_eq!(server.entries(*id), [] as [Value; 0]);
    }
    let ftp = all.bench.rider_value(ProfileField::Ftp);
    assert_eq!(ftp, Some(ProfileValue::Ftp(190)));
    assert_eq!(rides(app), 0);
    assert_eq!(rows(app), [""; 0]);
    assert_eq!(app.sync().latest().status, "in sync");
    app.close().await;
}

/// Theirs of everything: what is taken over, deleted here and left is what the line says.
/// It says of no change there, and there is none, though what was taken over is sent back:
/// every entry is as the rider left it, also its time of day.
#[tokio::test(start_paused = true)]
async fn the_foot_is_true_of_theirs_of_everything() {
    let file = some_file().await;
    let server = Server::new();
    *server.behaviour.file.lock().unwrap() = file;
    let all = everything(&server).await;
    let app = &all.bench.app;
    for name in all.names() {
        choose(app, &name, There).await;
    }
    assert_eq!(
        line(app),
        "Takes 5 over and deletes 1 here. Leaves 5 as they are."
    );
    let before = server.writes();
    let there = server.behaviour.events.lock().unwrap().clone();
    let rewritten = session_of(app, all.rewritten);
    assert_eq!(refused(&settle(app).await), NONE);
    // At once, before anything was asked there.
    let moved = session_of(app, all.moved).unwrap();
    let day = |id| session_of(app, id).unwrap().date.to_string();
    assert_eq!((&*moved.title, &*day(all.moved)), ("Theirs", "2027-02-10"));
    assert_eq!(day(all.both), "2027-02-11");
    assert_eq!(session_of(app, all.deleted_there), None);
    assert_eq!(session_of(app, all.rewritten), rewritten);
    let figure = |field| all.bench.rider_value(field);
    assert_eq!(figure(ProfileField::Ftp), Some(ProfileValue::Ftp(200)));
    let weight = Some(ProfileValue::Weight(60.0));
    assert_eq!(figure(ProfileField::Weight), weight);
    let heart = Some(ProfileValue::MaxHeartRate(191));
    assert_eq!(figure(ProfileField::MaxHeartRate), heart);
    assert_eq!(rides(app), 1);
    assert!(app.proposals().latest().pending.is_empty());
    settled(app).await;
    look_again(app).await;
    assert_eq!(rows(app), [""; 0]);
    // The two sessions that were taken over go back, whole.
    assert_eq!(server.since(before), [0, 2, 0]);
    let now = server.behaviour.events.lock().unwrap().clone();
    assert_eq!(now, there, "an entry there is another");
    app.close().await;
}

/// Moved there and its steps rewritten. The day is taken over, the steps stay different and
/// are a row of their own; nothing of it is written there.
#[tokio::test(start_paused = true)]
async fn a_day_taken_over_leaves_the_rewritten_steps_and_asks_about_them() {
    let server = Server::new();
    let (bench, ids) = in_sync(&server).await;
    let app = &bench.app;
    server.edit(ids[0], |event| {
        event["start_date_local"] = "2027-02-10T00:00:00".into();
        event["description"] = "- 3x20m 95%".into();
    });
    look_again(app).await;
    let name = row_name(ids[0]);
    choose(app, &name, There).await;
    assert_eq!(line(app), "Takes 1 over here.");
    let caption = row_of(app, &name).unwrap().there.caption;
    assert_eq!(caption, "the steps stay different");
    let before = server.writes();
    let there = server.entries(ids[0]);
    assert_eq!(refused(&settle(app).await), NONE);
    look_again(app).await;
    assert_eq!(
        row_of(app, &name).unwrap().there.text,
        "Other steps or text"
    );
    choose(app, &name, There).await;
    assert_eq!(line(app), "Leaves 1 as it is.");
    assert_eq!(refused(&settle(app).await), NONE);
    look_again(app).await;
    assert_eq!(rows(app), [""; 0]);
    assert_eq!(server.since(before), [0; 3]);
    assert_eq!(server.entries(ids[0]), there);
    app.close().await;
}

/// The row that is left after its day was taken over is there at once. What he chooses of
/// it then is still chosen when the next comparison has ended: nothing has changed there.
#[tokio::test(start_paused = true)]
async fn what_is_chosen_of_the_steps_right_after_the_day_was_taken_stays_chosen() {
    let server = Server::new();
    let (bench, ids) = in_sync(&server).await;
    let app = &bench.app;
    server.edit(ids[0], |event| {
        event["start_date_local"] = "2027-02-10T00:00:00".into();
        event["description"] = "- 3x20m 95%".into();
    });
    look_again(app).await;
    let name = row_name(ids[0]);
    choose(app, &name, There).await;
    assert_eq!(refused(&settle(app).await), NONE);
    choose(app, &name, Here).await;
    settled(app).await;
    let row = row_of(app, &name).unwrap();
    app.close().await;
    assert_eq!((row.note_text, row.here.chosen), (None, true));
}

/// One of four that were deleted here is back, and nothing has been compared since: the
/// line says how many are deleted there.
#[tokio::test(start_paused = true)]
async fn the_foot_does_not_count_one_that_is_back_here() {
    let server = Server::new();
    let (bench, ids) = in_sync(&server).await;
    let app = &bench.app;
    let mut last = None;
    for id in &ids[..4] {
        server.edit(*id, |event| event["name"] = "Theirs".into());
        let change = Change::RemoveSession {
            id: *id,
            revision: None,
        };
        let made = app.store().write(|writer| {
            let made = writer.propose(Source::Coach, draft(change))?;
            writer.accept(made.id, "")
        });
        last = Some(made.unwrap().id);
    }
    look_again(app).await;
    server.goes_wrong(|_, _| Some(Wrong::Status(503)));
    app.undo(last.unwrap()).await.unwrap();
    choose(app, GROUP, Here).await;
    let said = line(app);
    assert_eq!(refused(&settle(app).await), NONE);
    server.is_well();
    let before = server.writes();
    look_again(app).await;
    let deleted = server.since(before)[2];
    app.close().await;
    assert_eq!(deleted, 3, "the one that is back stays");
    assert_eq!(said, "Deletes 3 on intervals.icu.");
}

fn draft(change: Change) -> Draft {
    Draft {
        changes: vec![change],
        reason: "A test.".to_owned(),
        evidence: Vec::new(),
        about: None,
        expires_at: None,
    }
}

/// Two recorders have sent the same ride: two rows. He takes both in. The line says that
/// two are taken over, and either two are, or it is not called gone without a reason.
#[tokio::test(start_paused = true)]
async fn the_same_ride_twice_there_is_taken_in_once_and_the_foot_says_so() {
    let file = some_file().await;
    let server = Server::new();
    *server.behaviour.file.lock().unwrap() = file;
    let (bench, _) = in_sync(&server).await;
    let app = &bench.app;
    *server.behaviour.activities.lock().unwrap() = ["i55", "i56"]
        .map(|id| {
            json!({"id": id, "start_date_local": "2026-12-22T17:30:00", "type": "Ride",
                "name": "Evening ride", "elapsed_time": 40})
        })
        .to_vec();
    look_again(app).await;
    assert_eq!(rows(app), [RIDE, "ride:i56"]);
    choose(app, RIDE, There).await;
    choose(app, "ride:i56", There).await;
    let said = line(app);
    let results = settle(app).await;
    let taken = rides(app);
    let left = rows(app);
    app.close().await;
    assert_eq!(taken, 1, "one ride, not two");
    assert_eq!(left, [""; 0]);
    assert_eq!(refused(&results), NONE, "it said: {said}");
}

/// Of one ride that is listed twice, taking one in and doing anything about the other are
/// not chosen together; leaving both is.
#[tokio::test(start_paused = true)]
async fn of_one_ride_listed_twice_only_one_choice_that_takes_it_in_stands() {
    let server = Server::new();
    let (bench, _) = in_sync(&server).await;
    let app = &bench.app;
    *server.behaviour.activities.lock().unwrap() = ["i55", "i56"]
        .map(|id| {
            json!({"id": id, "start_date_local": "2026-12-22T17:30:00", "type": "Ride",
                "name": "Evening ride", "elapsed_time": 2700})
        })
        .to_vec();
    look_again(app).await;
    let chosen = || {
        let of = |id| row_of(app, id).unwrap();
        [RIDE, "ride:i56"].map(|id| (of(id).here.chosen, of(id).there.chosen))
    };
    choose(app, RIDE, There).await;
    choose(app, "ride:i56", Here).await;
    assert_eq!(chosen(), [(false, false), (true, false)]);
    choose(app, RIDE, Here).await;
    assert_eq!(chosen(), [(true, false), (true, false)]);
    choose(app, "ride:i56", There).await;
    assert_eq!(chosen(), [(false, false), (false, true)]);
    assert_eq!(line(app), "Takes 1 over here.");
    app.close().await;
}

/// He changed the duration there along with the day, and takes theirs: what he takes over
/// is not replaced by ours.
#[tokio::test(start_paused = true)]
async fn a_duration_changed_there_with_the_day_is_not_replaced_by_taking_theirs() {
    let server = Server::new();
    let (bench, ids) = in_sync(&server).await;
    let app = &bench.app;
    // What has a workout is as long as that, and no length is sent of it.
    let hour = |session: &mut PlannedSession| {
        session.workout = None;
        session.test = None;
        session.duration_s = Some(3600);
    };
    app.store().write(|w| w.edit(ids[0], hour)).unwrap();
    settled(app).await;
    assert_eq!(server.entries(ids[0])[0]["moving_time"], 3600);
    server.edit(ids[0], |event| {
        event["start_date_local"] = "2027-02-10T00:00:00".into();
        event["moving_time"] = 7200.into();
    });
    look_again(app).await;
    choose(app, &row_name(ids[0]), There).await;
    assert_eq!(line(app), "Takes 1 over here.");
    assert_eq!(refused(&settle(app).await), NONE);
    look_again(app).await;
    let there = server.entries(ids[0]);
    app.close().await;
    assert_eq!(there[0]["moving_time"], 7200);
}

/// Made another kind of entry there, with another day or without: taken over, it stays
/// that kind, also when ours is sent the next time.
#[tokio::test(start_paused = true)]
async fn a_kind_of_entry_that_is_taken_over_is_not_set_back() {
    for is_moved in [false, true] {
        let server = Server::new();
        let (bench, ids) = in_sync(&server).await;
        let app = &bench.app;
        server.edit(ids[0], |event| {
            event["category"] = "NOTE".into();
            if is_moved {
                event["start_date_local"] = "2027-02-10T00:00:00".into();
            }
        });
        look_again(app).await;
        let name = row_name(ids[0]);
        choose(app, &name, There).await;
        assert_eq!(line(app), "Takes 1 over here.");
        assert_eq!(refused(&settle(app).await), NONE);
        look_again(app).await;
        assert_eq!(rows(app), [""; 0], "moved: {is_moved}");
        assert_eq!(server.entries(ids[0])[0]["category"], "NOTE");
        let next = jiff::civil::date(2027, 2, 15);
        app.move_session(ids[0], next).await.unwrap();
        look_again(app).await;
        let there = server.entries(ids[0]);
        app.close().await;
        assert_eq!(there[0]["category"], "NOTE", "moved: {is_moved}");
        assert_eq!(there[0]["start_date_local"], "2027-02-15T00:00:00");
    }
}

/// Ours is kept of one that was made another kind of entry: it is a workout again.
#[tokio::test(start_paused = true)]
async fn keeping_mine_of_another_kind_of_entry_makes_it_a_workout_again() {
    let server = Server::new();
    let (bench, ids) = in_sync(&server).await;
    let app = &bench.app;
    server.edit(ids[0], |event| event["category"] = "NOTE".into());
    look_again(app).await;
    let name = row_name(ids[0]);
    let row = row_of(app, &name).unwrap();
    assert_eq!(
        (&*row.what_text, &*row.here.text, &*row.there.text),
        ("kind changed there", "Workout", "Note")
    );
    choose(app, &name, Here).await;
    assert_eq!(refused(&settle(app).await), NONE);
    look_again(app).await;
    let there = server.entries(ids[0]);
    assert_eq!(rows(app), [""; 0]);
    app.close().await;
    assert_eq!(there[0]["category"], "WORKOUT");
}

// ---- An answer counts only for what was shown -----------------------------------------

/// Among good answers: one whose entry has changed since, one for a row that never was, one
/// with a mark of another row, actions that do not belong to their rows, and one given
/// twice. Each of these is refused and does nothing; the good ones are done.
#[tokio::test(start_paused = true)]
async fn stale_and_foreign_answers_do_nothing_and_the_others_are_done() {
    let server = Server::new();
    let all = everything(&server).await;
    let app = &all.bench.app;
    for name in all.names() {
        choose(app, &name, Here).await;
    }
    let mut given = answers(app);
    // Changed there after he had chosen, and seen by a comparison.
    server.edit(all.moved, |event| event["name"] = "Not seen yet".into());
    look_again(app).await;
    let find = |name: &str| given.iter().find(|a| a.id == name).unwrap().clone();
    let foreign = vec![
        DifferenceAnswer {
            id: "session:nobody".to_owned(),
            ..find(FTP)
        },
        DifferenceAnswer {
            id: "ride:i77".to_owned(),
            action: TakeTheirs,
            ..find(RIDE)
        },
        DifferenceAnswer {
            mark: find(WEIGHT).mark,
            action: TakeTheirs,
            ..find(FTP)
        },
        DifferenceAnswer {
            action: Leave,
            ..find(&row_name(all.both))
        },
        DifferenceAnswer {
            action: Leave,
            ..find(GROUP)
        },
        DifferenceAnswer {
            action: KeepMine,
            ..find(WEIGHT)
        },
        DifferenceAnswer {
            action: KeepMine,
            ..find(RIDE)
        },
    ];
    let twice = find(&row_name(all.both));
    let how_many = foreign.len();
    given.splice(0..0, foreign);
    given.push(twice.clone());
    let before = server.writes();
    let results = app.settle_differences(given).await.unwrap();
    let why: Vec<_> = results.iter().map(|r| r.refused_text.as_deref()).collect();
    assert_eq!(
        why[..how_many],
        [
            Some(GONE),
            Some(GONE),
            Some(CHANGED),
            Some(NO_CHOICE),
            Some(NO_CHOICE),
            Some(NO_CHOICE),
            Some(NO_CHOICE)
        ]
    );
    let moved = row_name(all.moved);
    assert_eq!(
        refused(&results[how_many..]),
        [(&*moved, CHANGED), (&*twice.id, GONE)]
    );
    settled(app).await;
    look_again(app).await;
    // The rewritten one and that of both; the one deleted there; the four.
    assert_eq!(server.since(before), [1, 2, 4]);
    assert_eq!(server.entries(all.moved)[0]["name"], "Not seen yet");
    assert_eq!(rows(app), [&*moved]);
    let ftp = all.bench.rider_value(ProfileField::Ftp);
    assert_eq!(ftp, Some(ProfileValue::Ftp(190)));
    assert_eq!(rides(app), 0);
    app.close().await;
}

/// It changes there after he has pressed, before ours arrives; no comparison has seen it.
/// Neither the replaced nor the deleted ones go over it.
#[tokio::test(start_paused = true)]
async fn what_changes_there_between_the_press_and_the_sending_is_not_written_over() {
    let server = Server::new();
    let all = everything(&server).await;
    let app = &all.bench.app;
    for name in all.names() {
        choose(app, &name, Here).await;
    }
    let before = server.writes();
    assert_eq!(refused(&settle(app).await), NONE);
    for id in [all.moved, all.rewritten, all.group[0]] {
        server.edit(id, |event| event["name"] = "Not seen yet".into());
    }
    settled(app).await;
    look_again(app).await;
    assert_eq!(server.since(before), [1, 1, 3]);
    for id in [all.moved, all.rewritten, all.group[0]] {
        assert_eq!(server.entries(id)[0]["name"], "Not seen yet");
        assert!(row_of(app, &row_name(id)).is_some());
    }
    assert_eq!(rows(app).len(), 3);
    app.close().await;
}

/// The same command twice, one right behind the other, also while the sides are being
/// compared: everything is done once.
#[tokio::test(start_paused = true)]
async fn the_same_settle_twice_does_everything_once() {
    let file = some_file().await;
    for (side, written) in [(Here, [1, 3, 4]), (There, [0, 2, 0])] {
        for is_compared in [false, true] {
            let server = Server::new();
            *server.behaviour.file.lock().unwrap() = file.clone();
            let all = everything(&server).await;
            let app = &all.bench.app;
            for name in all.names() {
                choose(app, &name, side).await;
            }
            let given = answers(app);
            let before = server.writes();
            let held = is_compared.then(|| server.hold("GET /api/v1/athlete/i7/events?"));
            if let Some((asked, let_go)) = held {
                app.sync_now().await.unwrap();
                asked.await.unwrap();
                both(app, &given).await;
                let_go.send(()).unwrap();
            } else {
                both(app, &given).await;
            }
            settled(app).await;
            look_again(app).await;
            let name = format!("{side:?}, compared: {is_compared}");
            assert_eq!(server.since(before), written, "{name}");
            assert_eq!(rows(app), [""; 0], "{name}");
            assert_eq!(rides(app), usize::from(side == There), "{name}");
            let done = app.proposals().latest().recent.len();
            assert_eq!(done, if side == There { 5 } else { 0 }, "{name}");
            app.close().await;
        }
    }
}

async fn both(app: &App, given: &[DifferenceAnswer]) {
    let one = app.settle_differences(given.to_vec());
    let other = app.settle_differences(given.to_vec());
    let (one, other) = (one.await.unwrap(), other.await.unwrap());
    // Whichever comes first: each answer is done by one of the two and refused by the other.
    for (one, other) in one.iter().zip(&other) {
        let done = [one, other].map(|r| r.refused_text.is_none());
        assert_ne!(done[0], done[1], "{one:?}, {other:?}");
    }
}

/// While a ride's file is read he chooses another row, and one that is being settled is
/// asked anew and chosen again: the end of the first press takes neither choice away.
#[tokio::test(start_paused = true)]
async fn what_is_chosen_during_a_settle_is_still_chosen_after_it() {
    let file = some_file().await;
    let server = Server::new();
    *server.behaviour.file.lock().unwrap() = file;
    let all = everything(&server).await;
    let app = &all.bench.app;
    choose(app, RIDE, There).await;
    choose(app, FTP, There).await;
    let given = answers(app);
    let (asked, let_go) = server.hold(FILE);
    let settling = app.settle_differences(given);
    asked.await.unwrap();
    choose(app, WEIGHT, There).await;
    *server.behaviour.rider.lock().unwrap() = Some(RIDER.replace("200", "210"));
    app.sync_now().await.unwrap();
    pass_until(app, |s| {
        let ftp = s.differences.iter().find(|d| d.id == FTP);
        ftp.unwrap().there.text == "210 W" && !s.is_busy
    })
    .await;
    choose(app, FTP, There).await;
    let_go.send(()).unwrap();
    let results = settling.await.unwrap();
    assert_eq!(refused(&results), [(FTP, CHANGED)]);
    let ftp = all.bench.rider_value(ProfileField::Ftp);
    assert_eq!(ftp, Some(ProfileValue::Ftp(190)), "210 was not settled");
    assert!(row_of(app, WEIGHT).unwrap().there.chosen);
    let is_chosen = row_of(app, FTP).unwrap().there.chosen;
    app.close().await;
    assert!(is_chosen, "210 W was chosen, and is not any more");
}

const FILE: &str = "GET /api/v1/activity/i55/file";

/// The account is left while a ride's file is read, and connected again or another one
/// instead: none of the answers counts for that.
#[tokio::test(start_paused = true)]
async fn an_account_that_is_left_during_a_settle_takes_all_answers_with_it() {
    let file = some_file().await;
    for next in ["i7", "i8"] {
        let server = Server::new();
        *server.behaviour.file.lock().unwrap() = file.clone();
        let all = everything(&server).await;
        let app = &all.bench.app;
        for name in all.names() {
            choose(app, &name, There).await;
        }
        let given = answers(app);
        let moved = session_of(app, all.moved);
        let before = server.writes();
        let (asked, let_go) = server.hold(FILE);
        let settling = app.settle_differences(given);
        asked.await.unwrap();
        app.disconnect_intervals().await.unwrap();
        app.connect_intervals(next, Secret::new(KEY)).await.unwrap();
        pass_until(app, |s| s.compared_unix_ms.is_some() && !s.is_busy).await;
        let_go.send(()).unwrap();
        let results = settling.await.unwrap();
        let no_account = "No account of intervals.icu is connected.";
        let why: Vec<_> = refused(&results).iter().map(|(_, why)| *why).collect();
        assert_eq!(why, [no_account; 8], "{next}");
        assert_eq!(session_of(app, all.moved), moved);
        assert!(session_of(app, all.deleted_there).is_some());
        let ftp = all.bench.rider_value(ProfileField::Ftp);
        assert_eq!(ftp, Some(ProfileValue::Ftp(190)));
        assert_eq!(rides(app), 0);
        settled(app).await;
        assert_eq!(server.since(before), [0; 3]);
        app.close().await;
    }
}

/// The list is closed while it settles: what was pressed is done, and what is opened
/// afterwards says nothing of it.
#[tokio::test(start_paused = true)]
async fn a_list_that_is_closed_while_it_settles_says_nothing_of_it_when_it_is_opened() {
    let file = some_file().await;
    let server = Server::new();
    *server.behaviour.file.lock().unwrap() = file;
    let all = everything(&server).await;
    let app = &all.bench.app;
    choose(app, RIDE, There).await;
    choose(app, FTP, There).await;
    let (asked, let_go) = server.hold(FILE);
    let settling = app.settle_differences(answers(app));
    asked.await.unwrap();
    app.forget_difference_choices().await.unwrap();
    choose(app, WEIGHT, Here).await;
    let_go.send(()).unwrap();
    assert_eq!(refused(&settling.await.unwrap()), NONE);
    assert_eq!(rides(app), 1);
    assert_eq!(line(app), "Leaves 1 as it is.");
    choose(app, WEIGHT, Here).await;
    assert_eq!(line(app), UNTOUCHED);
    app.close().await;
}

// ---- Taking theirs --------------------------------------------------------------------

/// Taken over and undone, before anything was sent: it is asked again and nothing goes
/// there. Undone after it was sent: ours goes there, as after any change of his.
#[tokio::test(start_paused = true)]
async fn what_was_taken_over_can_be_undone() {
    for is_sent in [false, true] {
        let server = Server::new();
        let all = everything(&server).await;
        let app = &all.bench.app;
        let sessions = [all.moved, all.deleted_there, all.both];
        let ours = sessions.map(|id| session_of(app, id).unwrap());
        for id in sessions {
            choose(app, &row_name(id), There).await;
        }
        choose(app, FTP, There).await;
        let there = [all.moved, all.both].map(|id| server.entries(id));
        let before = server.writes();
        assert_eq!(refused(&settle(app).await), NONE);
        if is_sent {
            look_again(app).await;
            assert_eq!(server.since(before), [0, 2, 0]);
        }
        let done = app.proposals().latest().recent.clone();
        assert_eq!(done.len(), 4);
        for card in done.iter() {
            assert_eq!(card.source, Source::Sync);
            app.undo(card.id).await.unwrap();
        }
        let back = sessions.map(|id| session_of(app, id).unwrap());
        assert_eq!(back, ours);
        let ftp = all.bench.rider_value(ProfileField::Ftp);
        assert_eq!(ftp, Some(ProfileValue::Ftp(190)));
        look_again(app).await;
        if is_sent {
            assert_eq!(server.since(before), [1, 4, 0]);
            let name = &server.entries(all.moved)[0]["name"];
            assert_eq!(name, ours[0].title.as_str());
            assert_eq!(server.entries(all.deleted_there).len(), 1);
        } else {
            assert_eq!(server.since(before), [0; 3]);
            let now = [all.moved, all.both].map(|id| server.entries(id));
            assert_eq!(now, there);
            for id in sessions {
                assert!(row_of(app, &row_name(id)).is_some(), "asked again");
            }
        }
        assert!(row_of(app, FTP).is_some(), "asked again");
        app.close().await;
    }
}

/// What it takes over changes that and nothing else: what the coach proposed of other
/// things waits still, and the figures that were not chosen are as they were.
#[tokio::test(start_paused = true)]
async fn taking_one_figure_changes_no_other_and_leaves_other_proposals_waiting() {
    let server = Server::new();
    let all = everything(&server).await;
    let app = &all.bench.app;
    let heart = Change::SetProfile(ProfileEntry {
        from: TODAY,
        value: ProfileValue::MaxHeartRate(188),
        note: String::new(),
    });
    let made = app.propose_as_coach(draft(heart)).await.unwrap();
    let before = app.store().read(|r| r.profile()).unwrap();
    choose(app, FTP, There).await;
    assert_eq!(app.store().read(|r| r.profile()).unwrap(), before);
    assert_eq!(refused(&settle(app).await), NONE);
    look_again(app).await;
    let figure = |field| all.bench.rider_value(field);
    assert_eq!(figure(ProfileField::Ftp), Some(ProfileValue::Ftp(200)));
    let weight = Some(ProfileValue::Weight(61.0));
    assert_eq!(figure(ProfileField::Weight), weight);
    let heart = Some(ProfileValue::MaxHeartRate(191));
    assert_eq!(figure(ProfileField::MaxHeartRate), heart);
    let pending: Vec<_> = app
        .proposals()
        .latest()
        .pending
        .iter()
        .map(|p| p.id)
        .collect();
    assert_eq!(pending, [made.id]);
    app.close().await;
}

/// The ride of a session starts while the file of another ride is read: that session is
/// left as it is, says why, and everything else is done.
#[tokio::test(start_paused = true)]
async fn a_ride_that_starts_during_a_settle_keeps_its_session_and_the_rest_is_done() {
    let file = some_file().await;
    let server = Server::new();
    *server.behaviour.file.lock().unwrap() = file;
    let all = everything(&server).await;
    let app = &all.bench.app;
    all.bench.connect().await;
    for name in all.names() {
        choose(app, &name, There).await;
    }
    let ridden = session_of(app, all.moved);
    let (asked, let_go) = server.hold(FILE);
    let settling = app.settle_differences(answers(app));
    asked.await.unwrap();
    app.choose(RideChoice::Session(all.moved)).await.unwrap();
    let preparation = app.preparation();
    while !preparation.latest().can_start {
        pass(Duration::from_millis(500)).await;
    }
    let starting = app.start_ride();
    while !app.ride().latest().is_active() {
        pass(Duration::from_millis(500)).await;
    }
    starting.await.unwrap();
    let_go.send(()).unwrap();
    let results = settling.await.unwrap();
    let name = row_name(all.moved);
    let why = "Finish or discard the current ride first.";
    assert_eq!(refused(&results), [(&*name, why)]);
    assert_eq!(session_of(app, all.moved), ridden);
    assert_eq!(session_of(app, all.deleted_there), None);
    let ftp = all.bench.rider_value(ProfileField::Ftp);
    assert_eq!(ftp, Some(ProfileValue::Ftp(200)));
    assert_eq!(rides(app), 1);
    assert!(app.proposals().latest().pending.is_empty());
    let row = row_of(app, &name).unwrap();
    assert_eq!(
        (row.note_text.as_deref(), row.there.chosen),
        (Some(why), false)
    );
    app.act(RideAction::Save);
    all.bench.end().await;
    app.close().await;
}

/// Moved there to a day gone by, or given a name with room around it. Taken over it is
/// settled: it is not a row again, and nothing of theirs is written over.
#[tokio::test(start_paused = true)]
async fn an_odd_day_or_name_that_is_taken_over_is_settled() {
    is_settled_by_taking("start_date_local", "2026-12-20T00:00:00").await;
    is_settled_by_taking("name", "  Theirs, with room  ").await;
}

/// The same of a name longer than ours may be.
#[tokio::test(start_paused = true)]
#[ignore = "finding 9: a name of more than 200 letters is cut here, and so differs for ever"]
async fn a_very_long_name_that_is_taken_over_is_settled() {
    is_settled_by_taking("name", &"A name ".repeat(40)).await;
}

async fn is_settled_by_taking(key: &str, value: &str) {
    let server = Server::new();
    let (bench, ids) = in_sync(&server).await;
    let app = &bench.app;
    server.edit(ids[0], |event| event[key] = value.into());
    look_again(app).await;
    choose(app, &row_name(ids[0]), There).await;
    assert_eq!(refused(&settle(app).await), NONE, "{value}");
    settled(app).await;
    look_again(app).await;
    let (left, there) = (rows(app), server.entries(ids[0]));
    app.close().await;
    assert_eq!(left, [""; 0], "{value}");
    let now = there[0][key].as_str().unwrap();
    assert_eq!(now.trim(), value.trim(), "written over");
}

/// The app is closed while the file of a ride is read: none of it is half done, and all of
/// it is asked again the next time.
#[tokio::test(start_paused = true)]
async fn an_app_that_closes_during_a_settle_leaves_nothing_half_done() {
    let server = Server::new();
    let all = everything(&server).await;
    let app = &all.bench.app;
    for name in all.names() {
        choose(app, &name, There).await;
    }
    let kept = all_that_is_kept(app);
    let before = server.writes();
    let (asked, let_go) = server.hold(FILE);
    let settling = app.settle_differences(answers(app));
    asked.await.unwrap();
    app.close().await;
    let_go.send(()).unwrap();
    if let Ok(results) = settling.await {
        assert_eq!(refused(&results).len(), 8, "{results:?}");
    }
    assert!(all_that_is_kept(app) == kept, "something was done");
    let mut again = options(&all.bench.root, &all.bench.sim, clock(TODAY));
    again.intervals_server = Some(server.address.clone());
    let app = App::attach(again).unwrap();
    until(&app, |s| s.differences.len() == 8 && !s.is_busy).await;
    settled(&app).await;
    assert_eq!(rows(&app).len(), 8);
    assert_eq!(server.since(before), [0; 3]);
    app.close().await;
}

// ---- One of them goes wrong -----------------------------------------------------------

/// The file of the ride cannot be had: the ride stays and says why, all else is done; at
/// the next press it is taken in.
#[tokio::test(start_paused = true)]
async fn a_ride_whose_file_does_not_come_stays_and_the_rest_is_done() {
    let file = some_file().await;
    for wrong in [
        Wrong::Status(404),
        Wrong::Status(500),
        Wrong::Status(401),
        Wrong::Lost,
    ] {
        let server = Server::new();
        *server.behaviour.file.lock().unwrap() = file.clone();
        let all = everything(&server).await;
        let app = &all.bench.app;
        for name in all.names() {
            choose(app, &name, There).await;
        }
        server.goes_wrong(move |line, _| line.starts_with(FILE).then_some(wrong));
        let results = settle(app).await;
        let failed = refused(&results);
        assert_eq!(failed.len(), 1, "{wrong:?}: {failed:?}");
        assert_eq!(failed[0].0, RIDE);
        assert!(!failed[0].1.is_empty());
        assert_eq!(rides(app), 0);
        assert_eq!(session_of(app, all.deleted_there), None);
        let row = row_of(app, RIDE).unwrap();
        assert_eq!(row.note_text.as_deref(), Some(failed[0].1), "{wrong:?}");
        assert!(!row.there.chosen);
        let said = "7 settled. The rest waits for later.";
        assert_eq!(line(app), said, "{wrong:?}");
        server.is_well();
        choose(app, RIDE, There).await;
        assert_eq!(refused(&settle(app).await), NONE);
        assert_eq!(rides(app), 1);
        app.close().await;
    }
}

/// The first write of each kind goes wrong for a while. In the end each has been done
/// there, once, and nothing is asked again: also when the server did it and only its
/// answer was lost.
#[tokio::test(start_paused = true)]
async fn a_write_that_fails_for_a_while_is_done_once_and_so_are_the_others() {
    for wrong in [
        Wrong::Status(500),
        Wrong::Status(429),
        Wrong::Lost,
        Wrong::Unanswered,
    ] {
        for method in ["POST", "PUT", "DELETE"] {
            let server = Server::new();
            let all = everything(&server).await;
            let app = &all.bench.app;
            for name in all.names() {
                choose(app, &name, Here).await;
            }
            let mut left = 2;
            server.goes_wrong(move |line, _| {
                let is_it = line.starts_with(method) && left > 0;
                left -= i32::from(is_it);
                is_it.then_some(wrong)
            });
            assert_eq!(refused(&settle(app).await), NONE);
            tokio::time::sleep(Duration::from_secs(3 * 3600)).await;
            settled(app).await;
            let name = format!("{wrong:?}, {method}");
            for id in [all.moved, all.rewritten, all.deleted_there, all.both] {
                let there = server.entries(id);
                assert_eq!(there.len(), 1, "{name}");
                let ours = session_of(app, id).unwrap();
                assert_eq!(there[0]["name"], ours.title.as_str(), "{name}");
                let day = there[0]["start_date_local"].as_str().unwrap();
                assert!(day.starts_with(&ours.date.to_string()), "{name}");
                assert_ne!(there[0]["description"], "- 3x20m 95%", "{name}");
            }
            for id in &all.group {
                assert_eq!(server.entries(*id), [] as [Value; 0], "{name}");
            }
            assert_eq!(rows(app), [""; 0], "{name}");
            assert_eq!(app.sync().latest().status, "in sync", "{name}");
            app.close().await;
        }
    }
}

/// The service refuses one of the four deletions, for good. The other three are deleted,
/// the one is asked about again, and is not tried again by itself.
#[tokio::test(start_paused = true)]
async fn a_deletion_that_is_refused_there_is_asked_again_and_the_others_are_done() {
    let server = Server::new();
    let all = everything(&server).await;
    let app = &all.bench.app;
    choose(app, GROUP, Here).await;
    let id = server.entries(all.group[1])[0]["id"].to_string();
    let which = format!("DELETE /api/v1/athlete/i7/events/{id} ");
    server.goes_wrong(move |line, _| line.starts_with(&which).then_some(Wrong::Status(422)));
    let before = server.writes();
    assert_eq!(refused(&settle(app).await), NONE);
    settled(app).await;
    look_again(app).await;
    look_again(app).await;
    assert_eq!(server.since(before), [0, 0, 4], "each once");
    let row = row_of(app, &row_name(all.group[1])).unwrap();
    assert!(!row.here.chosen);
    assert_eq!(server.entries(all.group[1]).len(), 1);
    assert_eq!(rows(app).len(), 8);
    app.close().await;
}

/// The service refuses for good to replace one. It is still different there: something
/// says so where he settled it, by the name of that session.
#[tokio::test(start_paused = true)]
async fn a_replacement_that_is_refused_there_is_still_told_as_different() {
    let server = Server::new();
    let (bench, ids) = in_sync(&server).await;
    let app = &bench.app;
    for id in &ids[..2] {
        server.edit(*id, |event| event["name"] = "Theirs".into());
    }
    look_again(app).await;
    for id in &ids[..2] {
        choose(app, &row_name(*id), Here).await;
    }
    let id = server.entries(ids[0])[0]["id"].to_string();
    let which = format!("PUT /api/v1/athlete/i7/events/{id} ");
    server.goes_wrong(move |line, _| line.starts_with(&which).then_some(Wrong::Status(422)));
    let before = server.writes();
    assert_eq!(refused(&settle(app).await), NONE);
    settled(app).await;
    let state = look_again(app).await;
    assert_eq!(server.since(before), [0, 2, 0], "each once");
    assert_eq!(server.entries(ids[0])[0]["name"], "Theirs");
    let ours = session_of(app, ids[1]).unwrap().title;
    assert_eq!(server.entries(ids[1])[0]["name"], ours.as_str());
    // At the least it is counted.
    let told = "1 refused by intervals.icu.";
    assert_eq!(state.refused_text.as_deref(), Some(told));
    app.close().await;
    assert_eq!(
        rows(app),
        [row_name(ids[0])],
        "it says: {}",
        state.foot.line
    );
}

/// The replacement of rewritten steps is refused: leaving them as they are is then one
/// answer, and nothing is sent; keeping ours again, once it is taken, the other.
#[tokio::test(start_paused = true)]
async fn what_becomes_of_a_refused_replacement_is_what_he_answers() {
    for (side, sent, name_there) in [(There, 0, "Theirs"), (Here, 1, "ours")] {
        let server = Server::new();
        let (bench, ids) = in_sync(&server).await;
        let app = &bench.app;
        server.edit(ids[0], |event| {
            event["name"] = "Theirs".into();
            event["description"] = "- 3x20m 95%".into();
        });
        look_again(app).await;
        let name = row_name(ids[0]);
        choose(app, &name, Here).await;
        server.goes_wrong(|line, _| line.starts_with("PUT").then_some(Wrong::Status(422)));
        assert_eq!(refused(&settle(app).await), NONE);
        let state = settled(app).await;
        server.is_well();
        let row = row_of(app, &name).unwrap();
        assert_eq!(row.what_text, "refused by intervals.icu");
        assert_eq!(state.refused, 1);
        let before = server.writes();
        choose(app, &name, side).await;
        assert_eq!(refused(&settle(app).await), NONE);
        settled(app).await;
        let state = look_again(app).await;
        assert_eq!(server.since(before), [0, sent, 0], "{side:?}");
        let there = server.entries(ids[0]).remove(0);
        let ours = session_of(app, ids[0]).unwrap().title;
        let expected = if side == Here { &ours } else { name_there };
        assert_eq!(there["name"], expected, "{side:?}");
        assert_eq!(state.refused, 0, "{side:?}");
        if side == There {
            assert_eq!(ours, "Theirs");
            assert_eq!(there["description"], "- 3x20m 95%", "not written over");
            // The steps are still another: asked as what they are now.
            let row = row_of(app, &name).unwrap();
            assert_eq!(row.what_text, "steps or text changed there");
        } else {
            assert_eq!(rows(app), [""; 0]);
        }
        app.close().await;
    }
}

/// What the service refuses of something that was never there has no row: with nothing
/// else to answer, the list says that it was refused.
#[tokio::test(start_paused = true)]
async fn the_list_does_not_say_that_nothing_is_left_while_something_was_refused() {
    let server = Server::new();
    let (bench, ids) = in_sync(&server).await;
    let app = &bench.app;
    server.goes_wrong(|line, _| line.starts_with("POST").then_some(Wrong::Status(422)));
    server.delete(ids[0]);
    look_again(app).await;
    choose(app, &row_name(ids[0]), Here).await;
    assert_eq!(refused(&settle(app).await), NONE);
    let state = settled(app).await;
    let told = "1 refused by intervals.icu.";
    assert_eq!(rows(app), [""; 0]);
    assert_eq!((&*state.foot.line, state.refused), (told, 1));
    app.close().await;
}

// ---- What the status says -------------------------------------------------------------

/// A session is moved, and the comparison that this starts takes its time. Until ours is
/// there nothing says "in sync".
#[tokio::test(start_paused = true)]
async fn nothing_says_in_sync_while_a_change_waits_for_the_comparison() {
    let server = Server::new();
    let (bench, ids) = in_sync(&server).await;
    let app = &bench.app;
    let (asked, let_go) = server.hold("GET /api/v1/athlete/i7/events?");
    let day = jiff::civil::date(2027, 2, 10);
    app.move_session(ids[0], day).await.unwrap();
    let first = app.sync().latest().status.clone();
    asked.await.unwrap();
    // The page is made again, as it is by anything that happens meanwhile.
    app.forget_difference_choices().await.unwrap();
    let meanwhile = app.sync().latest().status.clone();
    let there = server.entries(ids[0])[0]["start_date_local"].clone();
    let_go.send(()).unwrap();
    settled(app).await;
    let last = app.sync().latest().status.clone();
    app.close().await;
    assert_eq!((&*first, &*last), ("sending", "in sync"));
    assert!(!there.as_str().unwrap().starts_with("2027-02-10"));
    assert_ne!(meanwhile, "in sync", "it is not there yet");
}

/// The status is not "sending" for ever: whatever keeps the comparison from ending, it
/// says that, and all is in sync once it is over.
#[tokio::test(start_paused = true)]
async fn no_status_stays_at_sending() {
    for wrong in [
        Wrong::Status(503),
        Wrong::Status(401),
        Wrong::Status(422),
        Wrong::Status(429),
        Wrong::Lost,
    ] {
        let server = Server::new();
        let (bench, ids) = in_sync(&server).await;
        let app = &bench.app;
        server.goes_wrong(move |_, _| Some(wrong));
        let day = jiff::civil::date(2027, 2, 10);
        app.move_session(ids[0], day).await.unwrap();
        tokio::time::sleep(Duration::from_secs(120)).await;
        let state = until(app, |s| !s.is_busy).await;
        assert!(
            !["sending", "in sync"].contains(&&*state.status),
            "{wrong:?}: {state:?}"
        );
        server.is_well();
        look_again(app).await;
        assert_eq!(app.sync().latest().status, "in sync", "{wrong:?}");
        let there = server.entries(ids[0])[0]["start_date_local"].clone();
        assert!(there.as_str().unwrap().starts_with("2027-02-10"));
        app.close().await;
    }
}

/// With the calendar not mirrored, or no account, a change here is nothing to be sent.
#[tokio::test(start_paused = true)]
async fn without_a_mirror_or_an_account_nothing_is_said_to_be_sent() {
    for leaves in [false, true] {
        let server = Server::new();
        let (bench, ids) = in_sync(&server).await;
        let app = &bench.app;
        let status = || app.sync().latest().status.clone();
        let expected = if leaves {
            app.disconnect_intervals().await.unwrap();
            "not connected"
        } else {
            let off = SettingValue::Bool(false);
            app.set_setting("sync.calendar", off).await.unwrap();
            "in sync"
        };
        assert_eq!(status(), expected);
        let day = jiff::civil::date(2027, 2, 10);
        app.move_session(ids[0], day).await.unwrap();
        assert_eq!(status(), expected);
        settled(app).await;
        assert_eq!(status(), expected);
        app.close().await;
    }
}

// ---- Locks ----------------------------------------------------------------------------

/// Settles, twice each and of everything, choices, comparisons, closings of the list, rides
/// that start and end, settings and pages, all at once and for many rounds: as long as the
/// rounds come to an end nobody waits for ever.
#[test]
fn settling_choosing_comparing_and_riding_never_wait_for_each_other() {
    const ROUNDS: u32 = 40;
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
    let all = everything(&server).await;
    let app = &all.bench.app;
    all.bench.connect().await;
    let is_on = Arc::new(AtomicBool::new(true));
    let mut others = Vec::new();
    for _ in 0..2 {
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
    for round in 0..count {
        // Something is another every time.
        let ftp = (205 + round % 7).to_string();
        *server.behaviour.rider.lock().unwrap() = Some(RIDER.replace("200", &ftp));
        let other_day = format!("2027-02-{:02}T00:00:00", 10 + round % 9);
        for id in [all.moved, all.both] {
            server.edit(id, |event| {
                event["start_date_local"] = other_day.as_str().into();
            });
        }
        app.sync_now().await.unwrap();
        let state = app.sync().latest();
        let mut given = Vec::new();
        let mut asked: Vec<Reply<()>> = Vec::new();
        for (at, row) in state.differences.iter().enumerate() {
            let side = if (at as u32 + round).is_multiple_of(2) {
                &row.here
            } else {
                &row.there
            };
            if let Command::ChooseDifference { id, mark, action } = command_of(&side.offer) {
                asked.push(app.choose_difference(id, mark, action));
            }
            let action = match (row.id.split(':').next().unwrap(), round % 2) {
                ("figure" | "ride", 0) => Leave,
                (_, 0) => KeepMine,
                _ => TakeTheirs,
            };
            given.push(answer_to(app, &row.id, action));
        }
        let one = app.settle_differences(given.clone());
        if round % 3 == 0 {
            asked.push(app.forget_difference_choices());
        }
        let other = app.settle_differences(given);
        if round % 10 == 0 {
            app.choose(RideChoice::Free).await.unwrap();
            app.start_ride().await.unwrap();
        }
        if round % 10 == 5 {
            app.act(RideAction::Save);
            all.bench.end().await;
        }
        if round % 8 == 7 {
            for is_mirrored in [false, true] {
                let value = SettingValue::Bool(is_mirrored);
                app.set_setting("sync.calendar", value).await.unwrap();
            }
        }
        one.await.unwrap();
        other.await.unwrap();
        for reply in asked {
            // Refused or not: it is answered.
            let _: Result<(), AppError> = reply.await;
        }
        tokio::time::sleep(Duration::from_millis(1500)).await;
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

// ---- The length and the kind of an entry ----------------------------------------------

/// What every write from now on is sent with: its first line and its body.
fn watched(server: &Server) -> Arc<Mutex<Vec<(String, Value)>>> {
    let bodies = Arc::new(Mutex::new(Vec::new()));
    let kept = Arc::clone(&bodies);
    server.goes_wrong(move |line, body| {
        if !line.starts_with("GET") {
            let body = serde_json::from_slice(body).unwrap_or_default();
            kept.lock().unwrap().push((line.to_owned(), body));
        }
        None
    });
    bodies
}

/// An app in sync whose first eight sessions have no workout: the first six are an hour
/// long, the other two have no length.
async fn in_sync_without_steps(server: &Server) -> (Bench, Vec<Id<PlannedSession>>) {
    let (bench, ids) = in_sync(server).await;
    let app = &bench.app;
    for (at, id) in ids[..8].iter().enumerate() {
        let plain = |session: &mut PlannedSession| {
            session.workout = None;
            session.test = None;
            session.notes = "Outdoors.".to_owned();
            session.duration_s = (at < 6).then_some(3600);
        };
        app.store().write(|writer| writer.edit(*id, plain)).unwrap();
    }
    look_again(app).await;
    assert_eq!(rows(app), [""; 0]);
    // As they are when the app makes them.
    let mut events = server.behaviour.events.lock().unwrap();
    for event in events.iter_mut() {
        if event["description"] == "Outdoors." {
            event.as_object_mut().unwrap().remove("workout_doc");
        }
    }
    drop(events);
    (bench, ids)
}

const A_DAY: &str = "2027-02-10T00:00:00";

/// With steps the length is worked out there: another one than ours, or one that was given
/// besides, is no difference, and nothing of it is sent back.
#[tokio::test(start_paused = true)]
async fn the_length_of_an_entry_with_steps_is_no_difference_and_is_never_sent() {
    let server = Server::new();
    let (bench, ids) = in_sync(&server).await;
    let app = &bench.app;
    let sent = watched(&server);
    server.edit(ids[0], |event| event["moving_time"] = 7200.into());
    look_again(app).await;
    assert_eq!(rows(app), [""; 0]);
    app.move_session(ids[0], jiff::civil::date(2027, 2, 10))
        .await
        .unwrap();
    look_again(app).await;
    assert_eq!(rows(app), [""; 0]);
    let sent = sent.lock().unwrap().clone();
    app.close().await;
    assert_eq!(sent.len(), 1, "{sent:?}");
    let mut keys: Vec<&String> = sent[0].1.as_object().unwrap().keys().collect();
    keys.sort();
    let expected = [
        "category",
        "description",
        "external_id",
        "name",
        "start_date_local",
    ];
    assert_eq!(keys, expected);
    assert_eq!(sent[0].1["category"], "WORKOUT");
}

/// Without steps, however the service says that there are none: a length that was changed
/// there is asked about and not written over, and taken with theirs; the next change here
/// carries it.
#[tokio::test(start_paused = true)]
async fn the_length_of_an_entry_without_steps_is_asked_about_and_taken() {
    let server = Server::new();
    let (bench, ids) = in_sync_without_steps(&server).await;
    let app = &bench.app;
    let docs = [
        None,
        Some(Value::Null),
        Some(json!({})),
        Some(json!({"steps": []})),
        Some(json!({"steps": null, "duration": 7200})),
    ];
    for (id, doc) in ids.iter().zip(&docs) {
        server.edit(*id, |event| {
            event["moving_time"] = 7200.into();
            if let Some(doc) = doc {
                event["workout_doc"] = doc.clone();
            }
        });
    }
    let before = server.writes();
    look_again(app).await;
    for id in &ids[..5] {
        let row = row_of(app, &row_name(*id)).unwrap();
        assert_eq!(row.what_text, "length changed there");
        assert_ne!(row.here.text, row.there.text);
        choose(app, &row_name(*id), There).await;
    }
    assert_eq!(rows(app).len(), 5);
    assert_eq!(
        server.since(before),
        [0; 3],
        "nothing before he has said so"
    );
    assert_eq!(line(app), "Takes 5 over here.");
    assert_eq!(refused(&settle(app).await), NONE);
    look_again(app).await;
    assert_eq!(rows(app), [""; 0]);
    for id in &ids[..5] {
        assert_eq!(session_of(app, *id).unwrap().duration_s, Some(7200));
        assert_eq!(server.entries(*id)[0]["moving_time"], 7200);
    }
    let sent = watched(&server);
    app.move_session(ids[0], jiff::civil::date(2027, 2, 10))
        .await
        .unwrap();
    look_again(app).await;
    let sent = sent.lock().unwrap().clone();
    assert_eq!(rows(app), [""; 0]);
    app.close().await;
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert_eq!(sent[0].1["moving_time"], 7200);
}

/// The length was taken away there: absent, none or nought. Asked; ours puts it back, and
/// theirs takes it away here.
#[tokio::test(start_paused = true)]
async fn a_length_that_was_taken_away_there_is_asked_about() {
    let server = Server::new();
    let (bench, ids) = in_sync_without_steps(&server).await;
    let app = &bench.app;
    for (id, at) in ids[..6].iter().zip(0..) {
        server.edit(*id, |event| match at % 3 {
            0 => {
                event.as_object_mut().unwrap().remove("moving_time");
            }
            1 => event["moving_time"] = Value::Null,
            _ => event["moving_time"] = 0.into(),
        });
    }
    let before = server.writes();
    look_again(app).await;
    assert_eq!(rows(app).len(), 6);
    assert_eq!(server.since(before), [0; 3]);
    for (at, id) in ids[..6].iter().enumerate() {
        let row = row_of(app, &row_name(*id)).unwrap();
        assert_eq!(row.there.text, "No length");
        choose(app, &row_name(*id), if at < 3 { Here } else { There }).await;
    }
    assert_eq!(refused(&settle(app).await), NONE);
    look_again(app).await;
    assert_eq!(rows(app), [""; 0]);
    for (at, id) in ids[..6].iter().enumerate() {
        let ours = session_of(app, *id).unwrap().duration_s;
        let there = server.entries(*id)[0]["moving_time"].as_u64();
        if at < 3 {
            assert_eq!((ours, there), (Some(3600), Some(3600)));
        } else {
            assert_eq!((ours, there.unwrap_or(0)), (None, 0));
        }
    }
    app.close().await;
}

/// Ours has no length and he has given it one there: kept as ours is, it is taken away
/// there; theirs, it is ours. What has none on either side is sent none and nothing to
/// clear.
#[tokio::test(start_paused = true)]
async fn a_length_is_cleared_there_only_where_he_keeps_ours_without_one() {
    let server = Server::new();
    let (bench, ids) = in_sync_without_steps(&server).await;
    let app = &bench.app;
    let sent = watched(&server);
    app.move_session(ids[6], jiff::civil::date(2027, 2, 10))
        .await
        .unwrap();
    look_again(app).await;
    {
        let sent = sent.lock().unwrap();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].1.get("moving_time"), None, "{sent:?}");
    }
    for id in &ids[6..8] {
        server.edit(*id, |event| event["moving_time"] = 7200.into());
    }
    look_again(app).await;
    assert_eq!(rows(app).len(), 2);
    assert_eq!(sent.lock().unwrap().len(), 1, "nothing unasked");
    // A change here of the same session changes nothing of that: it is asked still.
    app.move_session(ids[6], jiff::civil::date(2027, 2, 12))
        .await
        .unwrap();
    look_again(app).await;
    assert_eq!(rows(app).len(), 2);
    assert_eq!(sent.lock().unwrap().len(), 1, "nothing unasked");
    choose(app, &row_name(ids[6]), Here).await;
    choose(app, &row_name(ids[7]), There).await;
    assert_eq!(refused(&settle(app).await), NONE);
    look_again(app).await;
    let sent = sent.lock().unwrap().clone();
    assert_eq!(rows(app), [""; 0]);
    let theirs = session_of(app, ids[7]).unwrap().duration_s;
    let kept = server.entries(ids[7])[0]["moving_time"].clone();
    app.close().await;
    assert_eq!(theirs, Some(7200));
    assert_eq!(kept, 7200);
    let cleared: Vec<_> = sent
        .iter()
        .filter(|(_, body)| body.get("moving_time") == Some(&Value::Null))
        .collect();
    assert_eq!(cleared.len(), 1, "{sent:?}");
}

/// Day, length and kind at once. Theirs: all three are his, and stay through whatever is
/// changed here next, also through a lost answer. Ours: all three are ours again.
#[tokio::test(start_paused = true)]
async fn day_length_and_kind_changed_at_once_go_one_way_or_the_other() {
    let server = Server::new();
    let (bench, ids) = in_sync_without_steps(&server).await;
    let app = &bench.app;
    for id in &ids[..2] {
        server.edit(*id, |event| {
            event["start_date_local"] = A_DAY.into();
            event["moving_time"] = 7200.into();
            event["category"] = "RACE_A".into();
        });
    }
    let before = server.writes();
    look_again(app).await;
    assert_eq!(server.since(before), [0; 3]);
    let row = row_of(app, &row_name(ids[0])).unwrap();
    assert_eq!(
        row.what_text,
        "moved, length changed and kind changed there"
    );
    let ours = session_of(app, ids[0]).unwrap();
    choose(app, &row_name(ids[0]), Here).await;
    choose(app, &row_name(ids[1]), There).await;
    assert_eq!(refused(&settle(app).await), NONE);
    look_again(app).await;
    assert_eq!(rows(app), [""; 0]);
    let there = |id| {
        let entry = server.entries(id).remove(0);
        let day = entry["start_date_local"].as_str().unwrap()[..10].to_owned();
        let kind = entry["category"].as_str().unwrap().to_owned();
        (day, entry["moving_time"].clone(), kind)
    };
    let of_ours = (ours.date.to_string(), json!(3600), "WORKOUT".to_owned());
    assert_eq!(there(ids[0]), of_ours);
    let theirs = ("2027-02-10".to_owned(), json!(7200), "RACE_A".to_owned());
    assert_eq!(there(ids[1]), theirs);
    // A change here, whose answer is lost.
    let mut left = 1;
    server.goes_wrong(move |line, _| {
        let is_it = line.starts_with("PUT") && left > 0;
        left -= i32::from(is_it);
        is_it.then_some(Wrong::Unanswered)
    });
    app.move_session(ids[1], jiff::civil::date(2027, 2, 12))
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_secs(3600)).await;
    look_again(app).await;
    assert_eq!(rows(app), [""; 0]);
    let moved = ("2027-02-12".to_owned(), json!(7200), "RACE_A".to_owned());
    assert_eq!(there(ids[1]), moved);
    // Another kind again is another question.
    server.edit(ids[1], |event| event["category"] = "NOTE".into());
    let before = server.writes();
    look_again(app).await;
    assert_eq!(rows(app), [row_name(ids[1])]);
    app.move_session(ids[1], jiff::civil::date(2027, 2, 13))
        .await
        .unwrap();
    look_again(app).await;
    assert_eq!(server.since(before), [0; 3]);
    choose(app, &row_name(ids[1]), Here).await;
    assert_eq!(refused(&settle(app).await), NONE);
    look_again(app).await;
    let back = ("2027-02-13".to_owned(), json!(7200), "WORKOUT".to_owned());
    assert_eq!(there(ids[1]), back);
    // One whose kind was taken over and that is deleted here is deleted there.
    server.edit(ids[2], |event| event["category"] = "NOTE".into());
    look_again(app).await;
    choose(app, &row_name(ids[2]), There).await;
    assert_eq!(refused(&settle(app).await), NONE);
    app.delete_session(ids[2]).await.unwrap();
    look_again(app).await;
    assert_eq!(rows(app), [""; 0]);
    assert_eq!(server.entries(ids[2]), [] as [Value; 0]);
    app.close().await;
}

/// Taken over with the day and undone: the day is ours again, there too, and the kind that
/// he gave it there is not set back by that.
#[tokio::test(start_paused = true)]
async fn undoing_what_was_taken_over_does_not_set_the_kind_back_unasked() {
    for is_compared in [false, true] {
        let server = Server::new();
        let (bench, ids) = in_sync(&server).await;
        let app = &bench.app;
        server.edit(ids[0], |event| {
            event["start_date_local"] = A_DAY.into();
            event["category"] = "NOTE".into();
        });
        look_again(app).await;
        let name = row_name(ids[0]);
        choose(app, &name, There).await;
        assert_eq!(refused(&settle(app).await), NONE);
        if is_compared {
            look_again(app).await;
        }
        let done = app.proposals().latest().recent[0].id;
        app.undo(done).await.unwrap();
        look_again(app).await;
        let kind = server.entries(ids[0])[0]["category"].clone();
        app.close().await;
        assert_eq!(kind, "NOTE", "compared: {is_compared}");
    }
}

/// A length there that ours cannot have: refused in words, and nothing changes.
#[tokio::test(start_paused = true)]
async fn a_length_that_ours_cannot_have_is_refused_and_changes_nothing() {
    let server = Server::new();
    let (bench, ids) = in_sync_without_steps(&server).await;
    let app = &bench.app;
    server.edit(ids[0], |event| event["moving_time"] = 20.into());
    server.edit(ids[1], |event| event["moving_time"] = 7200.into());
    look_again(app).await;
    let kept = session_of(app, ids[0]);
    let before = server.writes();
    for id in &ids[..2] {
        choose(app, &row_name(*id), There).await;
    }
    let results = settle(app).await;
    let name = row_name(ids[0]);
    let refused = refused(&results);
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert_eq!(refused[0].0, name);
    look_again(app).await;
    assert_eq!(session_of(app, ids[0]), kept);
    assert_eq!(rows(app), [name]);
    // That of the other goes back as it was taken over.
    assert_eq!(server.since(before), [0, 1, 0]);
    assert_eq!(server.entries(ids[0])[0]["moving_time"], 20);
    assert!(app.proposals().latest().pending.is_empty());
    app.close().await;
}

/// Day, text, length and kind were changed there. What ours says of itself, that it
/// replaces theirs, does not name some of that and leave out the rest.
#[tokio::test(start_paused = true)]
#[ignore = "finding 12: with a day and a text, the length and the kind that ours replaces are left out"]
async fn ours_says_of_all_that_it_replaces() {
    let server = Server::new();
    let (bench, ids) = in_sync_without_steps(&server).await;
    let app = &bench.app;
    server.edit(ids[0], |event| {
        event["start_date_local"] = A_DAY.into();
        event["moving_time"] = 7200.into();
        event["category"] = "NOTE".into();
        event["description"] = "Indoors.".into();
    });
    look_again(app).await;
    let row = row_of(app, &row_name(ids[0])).unwrap();
    app.close().await;
    let said = row.here.caption;
    let names_all = said.contains("length") && said.contains("kind");
    assert!(said == "replaces theirs" || names_all, "only: {said}");
}

/// What a new entry is made with, word for word as before lengths and kinds were read.
#[tokio::test(start_paused = true)]
async fn a_new_entry_is_made_with_what_it_always_was() {
    let server = Server::new();
    let (bench, ids) = in_sync_without_steps(&server).await;
    let app = &bench.app;
    // One that had another kind and length there, too: made anew it has neither.
    server.edit(ids[0], |event| event["category"] = "NOTE".into());
    look_again(app).await;
    choose(app, &row_name(ids[0]), There).await;
    assert_eq!(refused(&settle(app).await), NONE);
    look_again(app).await;
    for id in [ids[0], ids[6], ids[8]] {
        server.delete(id);
    }
    look_again(app).await;
    let sent = watched(&server);
    for id in [ids[0], ids[6], ids[8]] {
        choose(app, &row_name(id), Here).await;
    }
    assert_eq!(refused(&settle(app).await), NONE);
    look_again(app).await;
    let sent = sent.lock().unwrap().clone();
    let ours = [ids[0], ids[6], ids[8]].map(|id| (id, session_of(app, id).unwrap()));
    app.close().await;
    assert_eq!(sent.len(), 3, "{sent:?}");
    for (id, session) in ours {
        let name = format!("coach-session-{id}");
        let (line, body) = sent
            .iter()
            .find(|(_, b)| b["external_id"] == *name)
            .unwrap();
        assert!(line.starts_with("POST"), "{line}");
        let mut expected = json!({
            "category": "WORKOUT",
            "type": "Ride",
            "start_date_local": format!("{}T00:00:00", session.date),
            "name": session.title,
            "description": body["description"],
            "external_id": name,
        });
        if let Some(length) = session.duration_s {
            expected["moving_time"] = length.into();
        }
        assert_eq!(*body, expected);
    }
}

/// An account as an app left it that did not read lengths. With steps, as every session of
/// a plan with workouts has: nothing is asked, a change here goes there and what is deleted
/// here is deleted there.
#[tokio::test(start_paused = true)]
async fn entries_with_steps_from_before_lengths_were_read_ask_nothing() {
    let server = Server::new();
    server
        .behaviour
        .hides_lengths
        .store(true, Ordering::Relaxed);
    let (bench, ids) = in_sync(&server).await;
    let app = &bench.app;
    let how_many = server.behaviour.events.lock().unwrap().len();
    assert!(how_many > 60, "{how_many}");
    server
        .behaviour
        .hides_lengths
        .store(false, Ordering::Relaxed);
    let before = server.writes();
    look_again(app).await;
    assert_eq!(rows(app), [""; 0]);
    assert_eq!(server.since(before), [0; 3]);
    app.move_session(ids[0], jiff::civil::date(2027, 2, 10))
        .await
        .unwrap();
    for id in &ids[1..6] {
        app.delete_session(*id).await.unwrap();
    }
    look_again(app).await;
    assert_eq!(rows(app), [""; 0]);
    assert_eq!(server.since(before), [0, 1, 5]);
    app.close().await;
}

/// The same without steps and with a length: nothing is asked of those that stay as they
/// are; one that is changed or deleted here is asked about, and nothing replaces it.
#[tokio::test(start_paused = true)]
async fn entries_without_steps_from_before_lengths_were_read_are_asked_about_one_by_one() {
    let server = Server::new();
    server
        .behaviour
        .hides_lengths
        .store(true, Ordering::Relaxed);
    let (bench, ids) = in_sync_without_steps(&server).await;
    let app = &bench.app;
    server
        .behaviour
        .hides_lengths
        .store(false, Ordering::Relaxed);
    let before = server.writes();
    look_again(app).await;
    assert_eq!(rows(app), [""; 0], "none that is as it was");
    app.move_session(ids[0], jiff::civil::date(2027, 2, 10))
        .await
        .unwrap();
    app.delete_session(ids[1]).await.unwrap();
    // One without a length is as it always was.
    app.move_session(ids[6], jiff::civil::date(2027, 2, 11))
        .await
        .unwrap();
    look_again(app).await;
    assert_eq!(server.since(before), [0, 1, 0]);
    let mut shown = rows(app);
    shown.sort();
    let mut expected = [row_name(ids[0]), row_name(ids[1])];
    expected.sort();
    assert_eq!(shown, expected);
    for id in [ids[0], ids[1]] {
        choose(app, &row_name(id), Here).await;
    }
    assert_eq!(refused(&settle(app).await), NONE);
    look_again(app).await;
    // Answered once, it is as every other.
    app.move_session(ids[0], jiff::civil::date(2027, 2, 14))
        .await
        .unwrap();
    look_again(app).await;
    assert_eq!(rows(app), [""; 0]);
    app.close().await;
}

/// The answer to a write says the length and not yet the steps, which are there when it is
/// read. The length of what has a workout is nobody's: it does not make a difference of
/// what the app itself has sent.
#[tokio::test(start_paused = true)]
#[ignore = "finding 11: the length of what has a workout is part of what was agreed, if the answer to the write has no steps"]
async fn an_answer_to_a_write_without_the_steps_makes_no_difference_later() {
    let server = Server::new();
    let lean = &server.behaviour.answers_without_steps;
    lean.store(true, Ordering::Relaxed);
    let (bench, ids) = in_sync(&server).await;
    let app = &bench.app;
    let before = server.writes();
    app.move_session(ids[0], jiff::civil::date(2027, 2, 10))
        .await
        .unwrap();
    app.delete_session(ids[1]).await.unwrap();
    look_again(app).await;
    let (shown, written) = (rows(app), server.since(before));
    app.close().await;
    assert_eq!(shown, [""; 0]);
    assert_eq!(written, [0, 1, 1]);
}

// ---- "sending", and what comes back --------------------------------------------------

/// Two changes in a row, of which the second comes while the first is compared; then a
/// comparison that fails twice, with a change in between. At no moment is anything said to
/// be in sync that is not there, and in the end it is.
#[tokio::test(start_paused = true)]
async fn nothing_is_in_sync_before_the_last_of_several_changes_is_there() {
    const LISTING: &str = "GET /api/v1/athlete/i7/events?";
    let server = Server::new();
    let (bench, ids) = in_sync(&server).await;
    let app = &bench.app;
    let day = |at: i8| jiff::civil::date(2027, 2, at);
    let is_there = |id, at: i8| {
        let there = server.entries(id)[0]["start_date_local"].clone();
        there.as_str().unwrap().starts_with(&day(at).to_string())
    };
    let status = || app.sync().latest().status.clone();

    let (asked, let_go) = server.hold(LISTING);
    app.move_session(ids[0], day(10)).await.unwrap();
    assert_eq!(status(), "sending");
    asked.await.unwrap();
    app.move_session(ids[1], day(11)).await.unwrap();
    assert_eq!(status(), "sending");
    let_go.send(()).unwrap();
    until(app, |s| {
        let all = is_there(ids[0], 10) && is_there(ids[1], 11);
        assert!(all || s.status != "in sync", "{s:?}");
        s.status == "in sync"
    })
    .await;

    let failing = Arc::new(AtomicU32::new(2));
    let left = Arc::clone(&failing);
    server.goes_wrong(move |line, _| {
        let is_it = line.starts_with(LISTING) && left.load(Ordering::Relaxed) > 0;
        if is_it {
            left.fetch_sub(1, Ordering::Relaxed);
        }
        is_it.then_some(Wrong::Status(503))
    });
    app.move_session(ids[0], day(12)).await.unwrap();
    until(app, |s| s.status == "could not be compared" && !s.is_busy).await;
    app.move_session(ids[1], day(13)).await.unwrap();
    until(app, |s| {
        let all = is_there(ids[0], 12) && is_there(ids[1], 13);
        assert!(all || s.status != "in sync", "{s:?}");
        s.status == "in sync"
    })
    .await;
    assert_eq!(failing.load(Ordering::Relaxed), 0);
    settled(app).await;
    assert_eq!(status(), "in sync");
    app.close().await;
}

/// The answer to four that were deleted here, from before one of them came back: that one
/// is neither deleted there nor forgotten, whichever answer it was, also if it comes back
/// only after the press; and the others are done.
#[tokio::test(start_paused = true)]
async fn an_old_answer_to_the_group_leaves_the_one_that_is_back() {
    for side in [Here, There] {
        for is_back_first in [true, false] {
            let server = Server::new();
            let (bench, ids) = in_sync(&server).await;
            let app = &bench.app;
            let mut last = None;
            for id in &ids[..4] {
                server.edit(*id, |event| event["name"] = "Theirs".into());
                let change = Change::RemoveSession {
                    id: *id,
                    revision: None,
                };
                let made = app.store().write(|writer| {
                    let made = writer.propose(Source::Coach, draft(change))?;
                    writer.accept(made.id, "")
                });
                last = Some(made.unwrap().id);
            }
            look_again(app).await;
            choose(app, GROUP, side).await;
            let old = answers(app);
            let before = server.writes();
            if is_back_first {
                app.undo(last.unwrap()).await.unwrap();
                let results = app.settle_differences(old).await.unwrap();
                assert_eq!(refused(&results), NONE);
            } else {
                let settling = app.settle_differences(old);
                let undone = app.undo(last.unwrap());
                assert_eq!(refused(&settling.await.unwrap()), NONE);
                undone.await.unwrap();
            }
            look_again(app).await;
            look_again(app).await;
            let name = format!("{side:?}, back first: {is_back_first}");
            assert!(session_of(app, ids[3]).is_some(), "{name}");
            assert_eq!(server.entries(ids[3]).len(), 1, "{name}");
            assert_eq!(server.entries(ids[3])[0]["name"], "Theirs", "{name}");
            let deleted = if side == Here { 3 } else { 0 };
            assert_eq!(server.since(before)[2], deleted, "{name}");
            app.close().await;
        }
    }
}

/// A replacement that is refused is tried once, however often it is compared, also in
/// another run; a change here tries once more.
#[tokio::test(start_paused = true)]
async fn a_refused_replacement_is_not_tried_again_by_itself() {
    let server = Server::new();
    let (bench, ids) = in_sync(&server).await;
    let app = &bench.app;
    server.goes_wrong(|line, _| line.starts_with("PUT").then_some(Wrong::Status(422)));
    let before = server.writes();
    app.move_session(ids[0], jiff::civil::date(2027, 2, 10))
        .await
        .unwrap();
    for _ in 0..3 {
        look_again(app).await;
    }
    assert_eq!(server.since(before), [0, 1, 0]);
    let name = row_name(ids[0]);
    let row = row_of(app, &name).unwrap();
    assert_eq!(row.what_text, "refused by intervals.icu");
    app.close().await;
    let mut again = options(&bench.root, &bench.sim, clock(TODAY));
    again.intervals_server = Some(server.address.clone());
    let app = App::attach(again).unwrap();
    until(&app, |s| !s.differences.is_empty() && !s.is_busy).await;
    look_again(&app).await;
    assert_eq!(server.since(before), [0, 1, 0], "in another run");
    server.is_well();
    app.move_session(ids[0], jiff::civil::date(2027, 2, 11))
        .await
        .unwrap();
    let state = look_again(&app).await;
    assert_eq!(server.since(before), [0, 2, 0]);
    assert_eq!((rows(&app), state.refused), (Vec::new(), 0));
    app.close().await;
}
