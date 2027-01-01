//! The coach that stops working: the rider is told, and a host that ends it on
//! purpose says nothing.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use coach_app_core::coach::NOT_SIGNED_IN;
use coach_app_core::system::CoachConnection;
use coach_app_core::{App, DataDir, DeviceSource, Options};
use coach_chat::{
    ChatBackend, ClaudeCodeBackend, ClaudeConfig, Desk, Presence, Provider, ScriptedBackend, Start,
    Status, Turn,
};
use coach_host::client::Client;
use coach_host::coach;
use coach_host::host::{Host, HostOptions};
use coach_host::place::{HostAddress, RuntimeDir};
use coach_host::protocol::{Farewell, FromHost};
use coach_host::service::StartService;
use coach_mcp::Endpoint;
use common::{Raw, get_ready, soon, start_ride};
use serde_json::{Value, json};
use tempfile::TempDir;

/// A backend with a defect: it breaks the chat at the first message.
struct Broken;

type Pending<T> = std::pin::Pin<Box<dyn Future<Output = T> + Send>>;

impl ChatBackend for Broken {
    fn start(&mut self, _: Start) {}

    fn send(&mut self, _: coach_chat::Said) -> Turn {
        panic!("a defect, on purpose")
    }

    fn status(&mut self) -> Pending<Status> {
        Box::pin(std::future::pending())
    }

    fn shutdown(&mut self) -> Pending<()> {
        Box::pin(async {})
    }
}

/// A host on simulated devices with this coach, running.
struct Running {
    app: App,
    address: HostAddress,
    stop: tokio::sync::oneshot::Sender<()>,
    running: tokio::task::JoinHandle<Farewell>,
    root: TempDir,
}

impl Running {
    async fn with(coach: impl FnOnce(&std::path::Path) -> StartService) -> Self {
        let root = tempfile::tempdir().unwrap();
        let options = Options::new(
            DataDir::at(root.path().join("data")),
            DeviceSource::Simulated { seed: 1 },
        );
        let mut options = HostOptions::new(options, RuntimeDir::at(root.path().join("run")));
        options.services = vec![coach(root.path())];
        let host = Host::start(options).await.unwrap();
        let (app, address) = (host.app().clone(), host.address().clone());
        let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
        let running = tokio::spawn(host.run(async {
            let _ = stopped.await;
        }));
        Self {
            app,
            address,
            stop,
            running,
            root,
        }
    }

    async fn end(self) {
        let _ = self.stop.send(());
        soon(self.running).await.unwrap();
    }

    /// A client that hears of the chat.
    async fn listener(&self) -> Raw {
        let mut raw = Raw::welcomed(&self.address).await;
        raw.say_text(r#"{"subscribe":{"areas":[],"services":["chat"]}}"#)
            .await;
        raw
    }
}

async fn tell(raw: &mut Raw, message: Value) {
    let line = json!({"tell": {"service": "chat", "message": message}});
    raw.say_text(&line.to_string()).await;
}

/// The next event of the chat of this kind, past all else.
async fn event(raw: &mut Raw, kind: &str) -> Value {
    loop {
        match soon(raw.hear()).await.expect("the host has gone") {
            FromHost::Event { event, .. } if event.get(kind).is_some() => {
                return event[kind].clone();
            }
            FromHost::NotUnderstood { message } => panic!("{message}"),
            _ => {}
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_chat_that_dies_is_told_started_again_and_takes_up_its_conversation() {
    let mut chats = 0;
    let host = Running::with(|_| {
        coach::with_backend(move |_| {
            chats += 1;
            if chats == 1 {
                Box::new(Broken)
            } else {
                Box::new(ScriptedBackend::new())
            }
        })
    })
    .await;
    let mut client = Client::connect(&host.address, "rider").await.unwrap();
    get_ready(&mut client).await;
    start_ride(&mut client).await;
    // How regularly the ride is told of, from before the chat is killed until after
    // it is back.
    let mut live = host.app.live_ride();
    let cadence = tokio::spawn(async move {
        let mut gaps = Vec::new();
        let began = Instant::now();
        let mut last = Instant::now();
        while began.elapsed() < Duration::from_secs(4) {
            soon(live.changed()).await.unwrap();
            gaps.push(last.elapsed());
            last = Instant::now();
        }
        gaps
    });

    let mut system = host.app.system();
    assert!(system.latest().unavailable.is_empty());
    let mut raw = host.listener().await;
    tell(&mut raw, json!({"send": {"text": "Hi"}})).await;
    let message = event(&mut raw, "message").await;
    let conversation = message["conversation"].clone();
    // The rider is told, in the panel and by the state, and the answer he waits for
    // is over.
    let failure = event(&mut raw, "failed").await;
    assert_eq!(failure["kind"], "not_running");
    assert_eq!(failure["remedy"], "restart");
    let sentence = "The coach is unavailable: its chat stopped unexpectedly. It is being \
                    started again.";
    assert_eq!(failure["message"], sentence);
    let ended = event(&mut raw, "turn_ended").await;
    assert_eq!(ended["conversation"], conversation);
    assert_eq!(ended["outcome"], "failed");
    // Said to it now, it is not dropped in silence.
    tell(&mut raw, json!({"send": {"text": "Are you there?"}})).await;
    assert_eq!(event(&mut raw, "failed").await["message"], sentence);

    // It comes back by itself, with the conversation that was shown.
    let opened = event(&mut raw, "opened").await;
    assert_eq!(opened["conversation"], conversation);
    assert_eq!(opened["messages"][0]["text"], "Hi");
    soon(system.until(|state| state.unavailable.is_empty()))
        .await
        .unwrap();
    tell(&mut raw, json!({"send": {"text": "Back?"}})).await;
    let ended = event(&mut raw, "turn_ended").await;
    assert_eq!(ended["conversation"], conversation);
    assert_eq!(ended["outcome"], "answered");

    let gaps = cadence.await.unwrap();
    let longest = gaps.iter().max().unwrap();
    // The simulated ride tells several times a second; a second is a ride held up.
    assert!(
        gaps.len() >= 8 && *longest < Duration::from_secs(1),
        "{gaps:?}"
    );
    host.end().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failed_chat_is_started_at_once_when_asked() {
    let mut chats = 0;
    let host = Running::with(|_| {
        coach::with_backend(move |_| {
            chats += 1;
            if chats < 3 {
                Box::new(Broken)
            } else {
                Box::new(ScriptedBackend::new())
            }
        })
    })
    .await;
    let mut system = host.app.system();
    let mut raw = host.listener().await;
    for text in ["Hi", "Again"] {
        tell(&mut raw, json!({"send": {"text": text}})).await;
        event(&mut raw, "failed").await;
        assert_eq!(event(&mut raw, "turn_ended").await["outcome"], "failed");
        raw.say_text(r#"{"restart":{"service":"chat"}}"#).await;
        soon(system.until(|state| state.unavailable.is_empty()))
            .await
            .unwrap();
    }
    tell(&mut raw, json!({"send": {"text": "Now?"}})).await;
    assert_eq!(event(&mut raw, "turn_ended").await["outcome"], "answered");
    host.end().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn signing_in_while_the_app_is_open_is_enough() {
    let fake =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../coach-chat/tests/fake/claude");
    let host = Running::with(|root| {
        let (directory, secrets) = (root.join("coach"), root.to_owned());
        coach::with_backend(move |server| {
            let mut config = ClaudeConfig::new(directory.clone(), server);
            config.program = Some(fake.clone());
            config.secret_directory = Some(secrets.clone());
            Box::new(ClaudeCodeBackend::new(config))
        })
    })
    .await;
    let workspace = host.root.path().join("coach/workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    std::fs::write(workspace.join("signed-out"), "").unwrap();
    let mut system = host.app.system();
    let mut raw = host.listener().await;

    tell(&mut raw, json!("check_status")).await;
    let state = soon(system.until(|state| state.coach == CoachConnection::NotSignedIn))
        .await
        .unwrap();
    assert_eq!(state.coach_text.as_deref(), Some(NOT_SIGNED_IN));
    // Signed in elsewhere, or from the app.
    std::fs::remove_file(workspace.join("signed-out")).unwrap();
    tell(&mut raw, json!("check_status")).await;
    let state = soon(system.until(|state| state.coach != CoachConnection::NotSignedIn))
        .await
        .unwrap();
    assert!(matches!(state.coach, CoachConnection::Ready));
    assert_eq!(state.coach_text, None);
    // Not being signed in is no failure of the service: it was never started again.
    assert!(state.unavailable.is_empty());
    host.end().await;
}

/// A provider that notes that it was tidied and stopped.
#[derive(Default)]
struct Noted {
    tidied: AtomicBool,
    stopped: AtomicBool,
}

struct Noting(Arc<Noted>);

impl Provider for Noting {
    fn id(&self) -> &str {
        "noting"
    }

    fn name(&self) -> &str {
        "Noting"
    }

    fn note(&self) -> &str {
        "Nothing leaves this computer."
    }

    fn link(&self) -> &str {
        "https://example.invalid/noting"
    }

    fn look(&self) -> Presence {
        Presence::Present {
            program: None,
            version: None,
        }
    }

    fn tidy(&self) {
        self.0.tidied.store(true, Ordering::SeqCst);
    }

    fn stop(&self) {
        self.0.stopped.store(true, Ordering::SeqCst);
    }

    fn backend(&self, _: Endpoint, _: Option<&std::path::Path>) -> Box<dyn ChatBackend> {
        Box::new(ScriptedBackend::new())
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_host_tells_the_providers_and_ends_their_programs() {
    let noted = Arc::new(Noted::default());
    let desk = Desk::new(vec![Arc::new(Noting(Arc::clone(&noted)))]);
    let running = Running::with(|_| coach::with_desk(desk)).await;
    let mut raw = running.listener().await;
    raw.say_text(r#"{"tell":{"service":"chat","message":"list_providers"}}"#)
        .await;
    let card = soon(async {
        loop {
            if let Some(FromHost::Event { event, .. }) = raw.hear().await
                && let Some(card) = event["providers"]["cards"].get(0)
                && card["status"] == "ready"
            {
                return card.clone();
            }
        }
    })
    .await;
    assert_eq!(card["status_text"], "Noting is ready.");
    assert!(noted.tidied.load(Ordering::SeqCst));
    assert!(!noted.stopped.load(Ordering::SeqCst));
    running.end().await;
    assert!(noted.stopped.load(Ordering::SeqCst));
}
