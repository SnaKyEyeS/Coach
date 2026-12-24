//! The connection to intervals.icu, against a server of our own. Nothing here talks
//! to the real one.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::io::{Read as _, Write as _};
use std::net::{TcpListener, TcpStream};
use std::os::unix::fs::PermissionsExt as _;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use coach_app_core::command::{Answer, Command, Failure, FailureKind};
use coach_app_core::prepare::RideChoice;
use coach_app_core::review::Transfer;
use coach_app_core::ride::RideAction;
use coach_app_core::sync::{AccountState, Secret};
use coach_app_core::{App, AppError};
use coach_core::model::settings::{SettingValue, UPLOAD_RIDES};
use coach_core::model::{Id, ProfileField, ProfileValue, ProposalStatus, Ride, Source};
use common::{Bench, EXAMPLE_PLAN, TODAY, clock, options};

const KEY: &str = "not-a-real-key";

/// How the server behaves.
#[derive(Default)]
struct Behaviour {
    /// Status that every request gets; 0: as it should be.
    status: AtomicU32,
    /// The first line of every request.
    requests: Mutex<Vec<String>>,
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
                answer(&mut stream.unwrap(), &theirs);
            }
        });
        Self { address, behaviour }
    }

    fn says(&self, status: u32) {
        self.behaviour.status.store(status, Ordering::Relaxed);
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
    let status = behaviour.status.load(Ordering::Relaxed);
    let (status, body) = if status != 0 {
        (status, "{}".to_owned())
    } else if line.contains("/activities") {
        (
            201,
            r#"{"id": "i99", "activities": [{"id": "i99"}]}"#.to_owned(),
        )
    } else if line.contains("/events") && line.starts_with("DELETE") {
        (200, "{}".to_owned())
    } else if line.contains("/events") {
        let mut event: serde_json::Value = serde_json::from_slice(&body).unwrap();
        event["id"] = number.into();
        (200, event.to_string())
    } else {
        (200, RIDER.to_owned())
    };
    let answer = format!(
        "HTTP/1.1 {status} X\r\nConnection: close\r\nContent-Type: application/json\r\n\
         Content-Length: {}\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(answer.as_bytes());
}

fn bench(server: &Server) -> Bench {
    Bench::with(|_, options| options.intervals_server = Some(server.address.clone()))
}

/// Connects the account with the calendar mirrored, which is off by default.
async fn connect(app: &App) {
    app.set_setting("sync.calendar", SettingValue::Bool(true))
        .await
        .unwrap();
    app.connect_intervals("i7", Secret::new(KEY)).await.unwrap();
}

async fn until_in_sync(app: &App) {
    let mut sync = app.sync();
    let state = sync
        .until(|state| state.status == "in sync" && !state.is_busy && state.last_sync.is_some())
        .await;
    assert!(state.is_some());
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
    app.import_file(EXAMPLE_PLAN).await.unwrap();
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
    assert_eq!(server.requests("DELETE /api/v1/athlete/i7/events/"), 1);
    assert_eq!(server.requests("POST /api/v1/athlete/i7/events"), sent);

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
    app.import_file(EXAMPLE_PLAN).await.unwrap();
    // The default: an account is connected, the plan stays here.
    app.connect_intervals("i7", Secret::new(KEY)).await.unwrap();
    tokio::time::sleep(Duration::from_secs(120)).await;
    assert_eq!(server.requests("POST"), 0);
    assert_eq!(server.requests("PUT"), 0);
    assert_eq!(server.requests("DELETE"), 0);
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

    // No.
    let id = ride(&bench).await;
    assert!(review().asks_to_upload);
    app.answer_upload(id, false).await.unwrap();
    assert!(!review().asks_to_upload && review().upload == Transfer::NotSent);

    // Always.
    let always = SettingValue::Text("always".to_owned());
    app.set_setting(UPLOAD_RIDES.spec.key, always)
        .await
        .unwrap();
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
    app.answer_upload(id, true).await.unwrap();
    let state = sync
        .until(|s| s.account == AccountState::KeyRefused)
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
    let tried = server.requests("");
    tokio::time::sleep(Duration::from_secs(3600)).await;
    assert_eq!(server.requests(""), tried);

    // Refused for good.
    server.says(422);
    app.sync_now().await.unwrap();
    let state = sync.until(|s| s.refused == 1 && !s.is_busy).await.unwrap();
    assert_eq!(state.waiting, 0);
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
    upload_says(&app, "Waiting for a connection").await;
    let failure = Failure::from(&app.dispatch(Command::PullProfile).await.unwrap_err());
    assert_eq!(failure.kind, FailureKind::Offline);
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
