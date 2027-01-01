//! The protocol and the life of a host, on the simulator, in this process. Real time
//! passes: the clients are on real sockets.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use coach_app_core::command::{Answer, Command, FailureKind};
use coach_app_core::ride::{RideAction, RideStage, TrainerEnd};
use coach_app_core::settings::Zoom;
use coach_app_core::system::CoachConnection;
use coach_app_core::wire::{Area, AreaState, Snapshot};
use coach_app_core::{App, DataDir, DeviceSource, Options};
use coach_chat::{ScriptedBackend, Status, TurnEvent};
use coach_core::model::Message;
use coach_devices::transport::sim::SimTransport;
use coach_host::client::{Client, ClientError};
use coach_host::coach;
use coach_host::host::{Host, HostError, HostOptions};
use coach_host::place::{HostAddress, RuntimeDir};
use coach_host::protocol::{Farewell, FromHost, Hello, PROTOCOL, Refusal, ToHost};
use coach_host::service::{Events, Service, StartService};
use coach_record::store::RideDir;
use common::{Raw, end_of_ride, get_ready, hello, ride_until, soon, start_ride};
use serde_json::{Value, json};
use tempfile::TempDir;
use tokio::sync::oneshot;
use tokio::task::JoinHandle;
use tokio::time::sleep;

/// A host that runs in this process.
struct Bench {
    app: App,
    sim: SimTransport,
    address: HostAddress,
    stop: Option<oneshot::Sender<()>>,
    running: JoinHandle<Farewell>,
    root: TempDir,
}

fn options(root: &TempDir, sim: &SimTransport) -> HostOptions {
    let app = Options::new(
        DataDir::at(root.path().join("data")),
        DeviceSource::Other(Arc::new(sim.clone())),
    );
    HostOptions::new(app, RuntimeDir::at(root.path().join("run")))
}

impl Bench {
    async fn new() -> Self {
        Self::with(|_| {}).await
    }

    async fn with(change: impl FnOnce(&mut HostOptions)) -> Self {
        let root = tempfile::tempdir().unwrap();
        let sim = SimTransport::new(3);
        let mut options = options(&root, &sim);
        change(&mut options);
        let host = Host::start(options).await.unwrap();
        let (stop, stopped) = oneshot::channel::<()>();
        let (app, address) = (host.app().clone(), host.address().clone());
        let running = tokio::spawn(host.run(async {
            // A bench that is dropped without a word is one that panicked.
            let _ = stopped.await;
        }));
        Self {
            app,
            sim,
            address,
            stop: Some(stop),
            running,
            root,
        }
    }

    async fn client(&self) -> Client {
        Client::connect(&self.address, "test").await.unwrap()
    }

    /// A client that rides.
    async fn rider(&self) -> Client {
        let mut client = self.client().await;
        get_ready(&mut client).await;
        start_ride(&mut client).await;
        client
    }

    async fn stop(mut self) -> (Farewell, TempDir) {
        let _ = self.stop.take().unwrap().send(());
        (soon(&mut self.running).await.unwrap(), self.root)
    }

    fn assert_trainer_is_held(&self) {
        assert!(self.sim.load().is_some());
    }
}

/// How long the hosts of these tests stay with nobody there: short, and long enough for the
/// first client to come on a busy computer.
const SHORT_GRACE: Duration = Duration::from_secs(1);

/// The areas of a message with states.
fn areas(message: Option<FromHost>) -> Vec<Area> {
    match message {
        Some(FromHost::States(states)) => states.iter().map(|s| s.state.area()).collect(),
        other => panic!("{other:?}"),
    }
}

/// Areas in the order in which the host sends them.
fn in_order(wanted: &[Area]) -> Vec<Area> {
    let all = Area::ALL.iter().copied();
    all.filter(|area| wanted.contains(area)).collect()
}

fn zoom(zoom: Zoom) -> Command {
    Command::Zoom { zoom }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_client_is_let_in_and_sees_what_it_asks_for() {
    let bench = Bench::new().await;
    let mut raw = Raw::connect(&bench.address).await;
    raw.say(&hello(&bench.address)).await;
    let Some(FromHost::Welcome(welcome)) = raw.hear().await else {
        panic!("not let in");
    };
    assert_eq!(welcome.protocol, PROTOCOL);
    assert_eq!(welcome.run, bench.address.run);
    assert_eq!(welcome.areas, Area::ALL);
    assert!(welcome.is_simulated);

    // Without a list: everything, in one message.
    raw.say_text(r#"{"subscribe":{}}"#).await;
    assert_eq!(areas(raw.hear().await), Area::ALL);

    // Asked again: that, whether or not it was seen, and from then on nothing else.
    raw.say_text(r#"{"subscribe":{"areas":["settings"]}}"#)
        .await;
    raw.hear_states_of(&[Area::Settings]).await;
    let (farewell, _) = bench.stop().await;
    assert_eq!(farewell, Farewell::Stopped);
    let bye = FromHost::Bye {
        reason: Farewell::Stopped,
    };
    let last = loop {
        match raw.hear().await {
            Some(FromHost::States(states)) => {
                assert_eq!(areas(Some(FromHost::States(states))), [Area::Settings]);
            }
            other => break other,
        }
    };
    assert_eq!(last, Some(bye));
    assert_eq!(raw.hear().await, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn whoever_does_not_belong_here_is_refused_in_words() {
    let bench = Bench::new().await;
    let secret = bench.address.secret.clone();
    let good = |protocol, secret: &str| {
        let hello = Hello {
            protocol,
            secret: secret.to_owned(),
            client: "stranger".to_owned(),
        };
        serde_json::to_string(&ToHost::Hello(hello)).unwrap()
    };
    for (line, reason, word) in [
        (good(PROTOCOL + 1, &secret), Refusal::Version, "version"),
        // What another version says may look different altogether.
        (
            r#"{"hello":{"protocol":99,"token":[1]}}"#.to_owned(),
            Refusal::Version,
            "99",
        ),
        (good(PROTOCOL, "guess"), Refusal::Secret, "secret"),
        (
            good(PROTOCOL, &secret.replace(|_: char| true, "0")),
            Refusal::Secret,
            "secret",
        ),
        (r#""alive""#.to_owned(), Refusal::NoHello, "hello"),
        ("GET / HTTP/1.1".to_owned(), Refusal::NoHello, "hello"),
    ] {
        let mut raw = Raw::connect(&bench.address).await;
        raw.say_text(&line).await;
        let Some(FromHost::Refused(refused)) = raw.hear().await else {
            panic!("{line} is let in");
        };
        assert_eq!(refused.reason, reason, "{line}");
        assert!(refused.message.contains(word), "{}", refused.message);
        assert_eq!(refused.protocol, PROTOCOL);
        assert_eq!(raw.hear().await, None);
    }
    let address = HostAddress {
        secret: "guess".to_owned(),
        ..bench.address.clone()
    };
    let refused = Client::connect(&address, "test").await;
    assert!(matches!(refused, Err(ClientError::Refused(_))));
    bench.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn only_what_has_changed_is_sent_and_before_the_answer() {
    let bench = Bench::new().await;
    let mut raw = Raw::welcomed(&bench.address).await;
    raw.say_text(r#"{"subscribe":{"areas":["settings","notices"]}}"#)
        .await;
    let asked = [Area::Notices, Area::Settings];
    let mut seen: Vec<Snapshot> = raw.hear_states_of(&in_order(&asked)).await;
    let command = serde_json::to_value(zoom(Zoom::In)).unwrap();
    raw.say(&ToHost::Command { id: 7, command }).await;
    // Whatever else changes meanwhile: each state is one that was asked for, and is news.
    let answer = loop {
        match raw.hear().await.unwrap() {
            FromHost::States(states) => {
                for state in states {
                    let is_it = |known: &&mut Snapshot| known.state.area() == state.state.area();
                    let known = seen.iter_mut().find(is_it).expect("not asked for");
                    assert!(state.revision > known.revision, "sent again: {state:?}");
                    *known = state;
                }
            }
            answer => break answer,
        }
    };
    let expected = FromHost::Answer {
        id: 7,
        answer: Answer::Done,
    };
    assert_eq!(answer, expected);
    assert!(seen.contains(&bench.app.snapshot(Area::Settings)));
    bench.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn each_command_has_one_answer_and_mistakes_have_words() {
    let bench = Bench::new().await;
    let client = bench.client().await;
    client.subscribe(&[Area::Settings]);
    assert_eq!(client.send(zoom(Zoom::In)).await.unwrap(), Answer::Done);
    let failure = |result: Result<Answer, ClientError>| match result {
        Err(ClientError::Failed(failure)) => failure,
        other => panic!("{other:?}"),
    };
    let not_ready = failure(client.send(Command::StartRide).await);
    assert_eq!(not_ready.kind, FailureKind::NotReady);
    assert!(!not_ready.details.is_empty());

    let mut raw = Raw::welcomed(&bench.address).await;
    raw.say_text(r#"{"command":{"id":1,"command":{"zoom":{"zoom":"sideways"}}}}"#)
        .await;
    match raw.hear().await {
        Some(FromHost::Failure { id: 1, failure }) => {
            assert_eq!(failure.kind, FailureKind::Invalid);
            // What was sent is for the log of whoever wrote the client, not for a page.
            assert!(!failure.message.contains("sideways"), "{}", failure.message);
            assert!(
                failure.details[0].contains("sideways"),
                "{:?}",
                failure.details
            );
        }
        other => panic!("{other:?}"),
    }
    // What is no message at all is told of, and the next one is read.
    for line in [
        "{",
        r#"{"dance":{}}"#,
        r#"{"subscribe":{"areas":["ride","rode"]}}"#,
    ] {
        raw.say_text(line).await;
        let heard = raw.hear().await;
        assert!(
            matches!(heard, Some(FromHost::NotUnderstood { .. })),
            "{line}: {heard:?}"
        );
    }
    let command = json!("show_this_week");
    raw.say(&ToHost::Command { id: 2, command }).await;
    let heard = raw.hear().await;
    assert!(matches!(heard, Some(FromHost::Answer { id: 2, .. })));

    // Many at once: every one is answered, by its number.
    let answers = (0..200).map(|_| client.send(Command::ShowThisWeek));
    let answers = soon(futures::future::join_all(answers)).await;
    assert!(answers.iter().all(Result::is_ok));
    bench.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn what_one_client_does_the_other_sees() {
    let bench = Bench::new().await;
    let (one, mut other) = (bench.client().await, bench.client().await);
    other.subscribe(&[Area::Settings]);
    let is_there = |states: &coach_host::client::States| states.get(Area::Settings).cloned();
    let before = soon(other.until(is_there)).await.unwrap();
    one.send(zoom(Zoom::In)).await.unwrap();
    let changed = other.until(|states| is_there(states).filter(|state| *state != before));
    soon(changed).await.unwrap();
    bench.stop().await;
}

/// The client asks for the ride and for more than its socket holds, and never reads.
#[tokio::test(flavor = "multi_thread")]
async fn a_client_that_does_not_read_harms_nobody() {
    let silence = Duration::from_secs(4);
    let bench = Bench::with(|options| options.client_silence = silence).await;
    let mut client = bench.rider().await;
    let mut stuck = Raw::welcomed(&bench.address).await;
    stuck.say_text(r#"{"subscribe":{}}"#).await;
    let stuck_since = Instant::now();
    // As many as fit: the host stops reading them when enough are open.
    let year = json!({"weeks_between": {"first": "2026-01-01", "last": "2026-12-31"}});
    let text = serde_json::to_string(&ToHost::Command {
        id: 1,
        command: year,
    });
    let text = text.unwrap() + "\n";
    let mut asked = 0;
    while stuck_since.elapsed() < Duration::from_secs(1) {
        match stuck.writer.try_write(text.as_bytes()) {
            Ok(_) => asked += 1,
            Err(_) => sleep(Duration::from_millis(5)).await,
        }
    }
    assert!(asked > 100, "{asked}");

    // The ride goes on, and the other client sees it as before.
    let before = client.states().revision(Area::LiveRide);
    let from = Instant::now();
    let ride = ride_until(&mut client, Duration::from_secs(5)).await;
    assert!(ride.power_w.is_some());
    let changes = client.states().revision(Area::LiveRide) - before;
    let pace = changes as f64 / from.elapsed().as_secs_f64();
    assert!(pace > 2.0, "{pace} a second");
    let asking = Instant::now();
    client.send(zoom(Zoom::In)).await.unwrap();
    assert!(asking.elapsed() < Duration::from_secs(1));

    // After a while it is given up. What it had been sent is still in its socket.
    sleep(silence.saturating_sub(stuck_since.elapsed()) + Duration::from_secs(2)).await;
    while stuck.hear().await.is_some() {}
    client.send(zoom(Zoom::Out)).await.unwrap();
    bench.assert_trainer_is_held();
    bench.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_client_that_is_silent_is_given_up() {
    let silence = Duration::from_millis(1500);
    let bench = Bench::with(|options| {
        options.client_silence = silence;
        options.grace = SHORT_GRACE;
    })
    .await;
    let mut raw = Raw::welcomed(&bench.address).await;
    // A sign of life is enough.
    for _ in 0..5 {
        sleep(silence / 3).await;
        raw.say(&ToHost::Alive).await;
    }
    assert!(!bench.running.is_finished());
    let since = Instant::now();
    assert_eq!(raw.hear().await, None);
    assert!(since.elapsed() >= silence / 2);
    // It does not keep the host either.
    assert_eq!(soon(bench.running).await.unwrap(), Farewell::Idle);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_ride_outlives_the_client_that_started_it() {
    let grace = SHORT_GRACE;
    let bench = Bench::with(|options| options.grace = grace).await;
    let client = bench.rider().await;
    drop(client);
    // Longer than the time of grace.
    sleep(grace * 2).await;
    assert!(!bench.running.is_finished());
    bench.assert_trainer_is_held();

    // The next client has the ride with the first message.
    let mut raw = Raw::welcomed(&bench.address).await;
    raw.say_text(r#"{"subscribe":{"areas":["ride","ride_setup","live_ride"]}}"#)
        .await;
    let Some(FromHost::States(states)) = raw.hear().await else {
        panic!("no states");
    };
    match &states[..] {
        [ride, setup, live] => {
            assert!(matches!(&ride.state, AreaState::Ride(stage) if **stage == RideStage::Riding));
            assert!(matches!(&setup.state, AreaState::RideSetup(s) if s.ride.is_some()));
            let AreaState::LiveRide(live) = &live.state else {
                panic!("{live:?}");
            };
            let ride = live.ride.as_ref().unwrap();
            assert!(ride.elapsed.time() >= Duration::from_secs(3));
        }
        other => panic!("{other:?}"),
    }
    let mut client = bench.client().await;
    client.subscribe(&[Area::Ride]);
    let action = RideAction::Save;
    client.send(Command::Act { action }).await.unwrap();
    let end = end_of_ride(&mut client).await;
    assert!(end.ride.is_some());
    // With the ride over and nobody there it goes.
    drop((client, raw));
    assert_eq!(soon(bench.running).await.unwrap(), Farewell::Idle);
    assert_eq!(bench.sim.load(), None);
}

fn assert_saved(directory: &str) {
    let ride = RideDir::open(directory);
    assert!(ride.state().finished && ride.state().exported);
    let mut journal = ride.read_journal().unwrap();
    let ride = coach_record::Ride::read(&mut journal).unwrap();
    assert!(ride.timer >= Duration::from_secs(2), "{:?}", ride.timer);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_host_that_is_stopped_ends_the_ride_and_shows_how() {
    let bench = Bench::new().await;
    let mut client = bench.rider().await;
    bench.assert_trainer_is_held();
    let sim = bench.sim.clone();
    let ending = tokio::spawn(bench.stop());
    let end = end_of_ride(&mut client).await;
    assert!(matches!(end.trainer, TrainerEnd::ReleasedBy(_)));
    assert_eq!(sim.load(), None);
    assert!(end.problems.is_empty(), "{:?}", end.problems);
    assert_saved(&end.directory.unwrap());
    // The client is told that it is over, and by whom.
    let gone = loop {
        if let Err(error) = soon(client.changed()).await {
            break error;
        }
    };
    assert!(matches!(gone, ClientError::Gone(Some(Farewell::Stopped))));
    let refused = client.send(zoom(Zoom::In)).await;
    assert!(matches!(refused, Err(ClientError::Gone(Some(_)))));
    let (farewell, root) = ending.await.unwrap();
    assert_eq!(farewell, Farewell::Stopped);
    // Nothing is left that a client could take for a host.
    let left = std::fs::read_dir(root.path().join("run")).unwrap();
    assert_eq!(left.count(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_defect_of_the_host_ends_the_ride_first() {
    let root = tempfile::tempdir().unwrap();
    let sim = SimTransport::new(3);
    let host = Host::start(options(&root, &sim)).await.unwrap();
    let address = host.address().clone();
    let (panic, defect) = oneshot::channel::<()>();
    let running = tokio::spawn(host.run(async {
        let _ = defect.await;
        panic!("asked for by a test");
    }));
    let mut client = Client::connect(&address, "test").await.unwrap();
    get_ready(&mut client).await;
    start_ride(&mut client).await;
    panic.send(()).unwrap();
    let end = end_of_ride(&mut client).await;
    assert_saved(&end.directory.unwrap());
    assert_eq!(soon(running).await.unwrap(), Farewell::Defect);
    assert_eq!(sim.load(), None);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_second_host_is_told_where_the_first_listens() {
    let bench = Bench::new().await;
    let again = Host::start(options(&bench.root, &bench.sim)).await;
    let Err(error @ HostError::AlreadyRunning { .. }) = again else {
        panic!("there are two");
    };
    let socket = bench.address.socket.display().to_string();
    assert!(error.to_string().contains(&socket), "{error}");
    // The first is none the worse.
    bench.client().await.send(zoom(Zoom::In)).await.unwrap();
    let (_, root) = bench.stop().await;
    let next = Host::start(options(&root, &SimTransport::new(3))).await;
    next.unwrap().run(async {}).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_host_nobody_needs_goes_after_the_time_of_grace() {
    let grace = SHORT_GRACE;
    let since = Instant::now();
    let bench = Bench::with(|options| options.grace = grace).await;
    let client = bench.client().await;
    sleep(grace * 2).await;
    assert!(!bench.running.is_finished(), "there was a client");
    drop(client);
    assert_eq!(soon(bench.running).await.unwrap(), Farewell::Idle);
    assert!(since.elapsed() >= grace * 3);
}

/// What happens to the run-time directory when the user logs out during a ride.
#[tokio::test(flavor = "multi_thread")]
async fn a_host_whose_files_were_deleted_can_be_found_again() {
    let bench = Bench::new().await;
    let data = bench.root.path().join("data");
    let runtime = RuntimeDir::at(bench.root.path().join("run"));
    std::fs::remove_dir_all(runtime.path()).unwrap();
    let address = soon(async {
        loop {
            if let Some(address) = coach_host::start::find(&runtime, &data).await {
                break address;
            }
            sleep(Duration::from_millis(50)).await;
        }
    });
    assert_eq!(address.await, bench.address);
    bench.client().await.send(zoom(Zoom::In)).await.unwrap();
    bench.stop().await;
}

/// Says what it is told back, some words at a time.
struct Parrot {
    events: Events,
    is_busy: Arc<AtomicBool>,
    is_stopped: Arc<AtomicBool>,
}

#[async_trait]
impl Service for Parrot {
    fn tell(&self, message: Value) -> Result<(), String> {
        let text = message.as_str().ok_or("not a text")?;
        for word in text.split(' ') {
            self.events.send(&json!({ "word": word }));
        }
        Ok(())
    }

    fn is_busy(&self) -> bool {
        self.is_busy.load(Ordering::Relaxed)
    }

    async fn stop(&self) {
        self.is_stopped.store(true, Ordering::Relaxed);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_service_speaks_with_those_who_ask_and_keeps_the_host() {
    let is_busy = Arc::new(AtomicBool::new(true));
    let is_stopped = Arc::new(AtomicBool::new(false));
    let flags = (Arc::clone(&is_busy), Arc::clone(&is_stopped));
    let grace = SHORT_GRACE;
    let bench = Bench::with(|options| {
        options.grace = grace;
        options.services = vec![
            // One that does not start does no harm.
            StartService {
                name: "broken",
                called: "The broken one",
                refusal: None,
                start: Box::new(|_, _| Box::pin(async { Err("no such program".into()) })),
            },
            StartService {
                name: "parrot",
                called: "The parrot",
                refusal: None,
                start: Box::new(move |_, events| {
                    let (is_busy, is_stopped) = flags.clone();
                    let parrot = Parrot {
                        events,
                        is_busy,
                        is_stopped,
                    };
                    Box::pin(async { Ok(Box::new(parrot) as Box<dyn Service>) })
                }),
            },
        ];
    })
    .await;
    let mut deaf = Raw::welcomed(&bench.address).await;
    let mut raw = Raw::connect(&bench.address).await;
    raw.say(&hello(&bench.address)).await;
    let Some(FromHost::Welcome(welcome)) = raw.hear().await else {
        panic!("not let in");
    };
    assert_eq!(welcome.services, ["broken", "parrot"]);
    raw.say_text(r#"{"subscribe":{"areas":[],"services":["parrot"]}}"#)
        .await;
    raw.say_text(r#"{"tell":{"service":"parrot","message":"hello there"}}"#)
        .await;
    for word in ["hello", "there"] {
        let event = FromHost::Event {
            service: "parrot".to_owned(),
            event: json!({ "word": word }),
        };
        assert_eq!(raw.hear().await, Some(event));
    }
    for mistake in [
        r#"{"tell":{"service":"parrot","message":7}}"#,
        r#"{"tell":{"service":"broken","message":"hello"}}"#,
    ] {
        raw.say_text(mistake).await;
        let heard = raw.hear().await;
        assert!(matches!(heard, Some(FromHost::NotUnderstood { .. })));
    }
    // Who did not ask for the events hears none: the next thing is the answer.
    let command = json!("show_this_week");
    deaf.say(&ToHost::Command { id: 1, command }).await;
    let heard = deaf.hear().await;
    assert!(matches!(heard, Some(FromHost::Answer { id: 1, .. })));

    // One that does not take them in time misses some, is told so, and hears the last.
    let mut words = "word ".repeat(20_000);
    words.push_str("end");
    let message = json!(words);
    let service = "parrot".to_owned();
    raw.say(&ToHost::Tell { service, message }).await;
    sleep(Duration::from_millis(500)).await;
    let mut missed = 0;
    loop {
        match raw.hear().await {
            Some(FromHost::Missed { events }) => missed += events,
            Some(FromHost::Event { event, .. }) if event["word"] == "end" => break,
            Some(FromHost::Event { .. }) => {}
            other => panic!("{other:?}"),
        }
    }
    assert!(missed > 0);

    drop((raw, deaf));
    sleep(grace * 2).await;
    assert!(!bench.running.is_finished());
    is_busy.store(false, Ordering::Relaxed);
    assert_eq!(soon(bench.running).await.unwrap(), Farewell::Idle);
    assert!(is_stopped.load(Ordering::Relaxed));
}

/// The coach with prepared answers: its server, the chat and the way through the host.
#[tokio::test(flavor = "multi_thread")]
async fn the_rider_talks_with_the_coach() {
    let status = Status::Ready {
        version: "test".to_owned(),
    };
    let answer = ["Well ", "done."].map(|word| TurnEvent::Text(word.to_owned()));
    let scripted = ScriptedBackend::new()
        .with_status(status)
        .events(Duration::from_millis(300), answer.into());
    let (sender, server) = std::sync::mpsc::channel();
    let grace = SHORT_GRACE;
    let mut scripted = Some(scripted);
    let bench = Bench::with(|options| {
        options.grace = grace;
        options.services = vec![coach::with_backend(move |server| {
            let _ = sender.send(server.url);
            Box::new(scripted.take().expect("the chat is started once"))
        })];
    })
    .await;
    assert!(server.recv().unwrap().starts_with("http://127.0.0.1:"));
    let mut raw = Raw::welcomed(&bench.address).await;
    raw.say_text(r#"{"subscribe":{"areas":["system"],"services":["chat"]}}"#)
        .await;
    assert_eq!(areas(raw.hear().await), [Area::System]);
    let mut tell = async |message: &str| {
        let line = format!(r#"{{"tell":{{"service":"chat","message":{message}}}}}"#);
        raw.say_text(&line).await;
    };
    tell(r#""check_status""#).await;
    tell(r#"{"send":{"text":"How was my week?"}}"#).await;
    // The state that says so comes before the event.
    let mut is_shown = false;
    let mut kinds = Vec::new();
    // The check is answered beside the message, so either may be told first.
    while !["status", "text"]
        .iter()
        .all(|wanted| kinds.iter().any(|kind| kind == wanted))
    {
        match raw.hear().await.unwrap() {
            FromHost::States(states) => {
                is_shown |= states.iter().any(|one| {
                    matches!(&one.state, AreaState::System(system)
                        if matches!(system.coach, CoachConnection::Ready))
                });
            }
            FromHost::Event { event, .. } => {
                assert!(is_shown || event.get("connection").is_none());
                kinds.push(event.as_object().unwrap().keys().next().unwrap().clone());
            }
            other => panic!("{other:?}"),
        }
    }
    assert!(is_shown);
    let (check, message): (Vec<&str>, Vec<&str>) = kinds
        .iter()
        .map(String::as_str)
        .partition(|kind| ["connection", "status"].contains(kind));
    assert_eq!(check, ["connection", "status"]);
    assert_eq!(message[..4], ["opened", "message", "working", "text"]);

    // The answer is finished and kept though nobody waits for it any more.
    drop(raw);
    let app = bench.app.clone();
    assert_eq!(soon(bench.running).await.unwrap(), Farewell::Idle);
    let conversation = app.store().read(|reader| reader.all::<Message>());
    let texts: Vec<_> = conversation
        .unwrap()
        .into_iter()
        .map(|m| m.data.text)
        .collect();
    assert_eq!(texts, ["How was my week?", "Well done."]);
}

/// The notice that a ride was left standing, by its number, once there are notices.
async fn note_of_a_left_ride(client: &mut Client) -> Option<u64> {
    client.subscribe(&[Area::Notices]);
    let shown = client.until(|states| match states.get(Area::Notices)? {
        AreaState::Notices(state) => Some(state.notices.clone()),
        _ => None,
    });
    let notices = soon(shown).await.unwrap();
    let note = notices.iter().find(|notice| {
        notice
            .text
            .starts_with("Your ride \"Free ride\" was left standing for ")
            && notice.text.ends_with(". Ride saved.")
    });
    note.map(|notice| notice.id)
}

/// The rider gets off, and closes the window or leaves it open.
#[tokio::test(flavor = "multi_thread")]
async fn a_ride_that_was_left_standing_is_saved_and_the_rider_told() {
    for has_window in [false, true] {
        let limit = Duration::from_millis(2500);
        let bench = Bench::with(|options| {
            options.left_standing = limit;
            options.grace = SHORT_GRACE;
        })
        .await;
        let client = bench.rider().await;
        let action = RideAction::Pause;
        client.send(Command::Act { action }).await.unwrap();
        let left = Instant::now();
        let window = has_window.then_some(client);
        sleep(limit / 2).await;
        assert!(bench.app.ride().latest().is_active());
        let mut ride = bench.app.ride();
        let over = soon(ride.until(|stage| matches!(stage, RideStage::Over(_)))).await;
        assert!(left.elapsed() >= limit);
        let RideStage::Over(end) = &*over.unwrap() else {
            panic!("not over");
        };
        assert!(matches!(
            end.trainer,
            TrainerEnd::ReleasedBy(_) | TrainerEnd::WasFree
        ));
        assert_saved(end.directory.as_ref().unwrap());
        assert_eq!(bench.sim.load(), None);
        let root = if let Some(mut window) = window {
            // It says so there, and stays for whoever sits down in front of it.
            soon(async {
                while note_of_a_left_ride(&mut window).await.is_none() {
                    sleep(Duration::from_millis(50)).await;
                }
            })
            .await;
            assert!(!bench.running.is_finished());
            bench.stop().await.1
        } else {
            assert_eq!(soon(bench.running).await.unwrap(), Farewell::Idle);
            bench.root
        };

        // The next start says so, and every one until the rider has put it away.
        for (is_told, is_put_away) in [(true, false), (true, true), (false, false)] {
            let host = Host::start(options(&root, &SimTransport::new(3)));
            let host = host.await.unwrap();
            let address = host.address().clone();
            let (stop, stopped) = oneshot::channel::<()>();
            let running = tokio::spawn(host.run(async {
                let _ = stopped.await;
            }));
            let mut client = Client::connect(&address, "test").await.unwrap();
            let note = note_of_a_left_ride(&mut client).await;
            assert_eq!(note.is_some(), is_told, "with a window: {has_window}");
            if let Some(id) = note.filter(|_| is_put_away) {
                client.send(Command::DismissNotice { id }).await.unwrap();
            }
            // The host looks once a second.
            sleep(Duration::from_millis(1500)).await;
            let _ = stop.send(());
            soon(running).await.unwrap();
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_ride_that_is_ridden_goes_on_with_nobody_there() {
    let bench = Bench::with(|options| {
        options.left_standing = Duration::from_secs(1);
        options.grace = SHORT_GRACE;
    })
    .await;
    drop(bench.rider().await);
    sleep(Duration::from_secs(4)).await;
    assert!(!bench.running.is_finished());
    bench.assert_trainer_is_held();
    bench.stop().await;
}

/// A coach that never comes to an end.
#[tokio::test(flavor = "multi_thread")]
async fn work_without_an_end_does_not_keep_the_host_for_ever() {
    let bench = Bench::with(|options| {
        options.grace = SHORT_GRACE;
        options.unattended_work = Duration::from_secs(1);
        options.services = vec![StartService {
            name: "parrot",
            called: "The parrot",
            refusal: None,
            start: Box::new(|_, events| {
                let parrot = Parrot {
                    events,
                    is_busy: Arc::new(AtomicBool::new(true)),
                    is_stopped: Arc::default(),
                };
                Box::pin(async { Ok(Box::new(parrot) as Box<dyn Service>) })
            }),
        }];
    })
    .await;
    let since = Instant::now();
    let client = bench.client().await;
    sleep(Duration::from_secs(2)).await;
    assert!(!bench.running.is_finished());
    drop(client);
    assert_eq!(soon(bench.running).await.unwrap(), Farewell::Idle);
    assert!(since.elapsed() >= Duration::from_secs(3));
}
