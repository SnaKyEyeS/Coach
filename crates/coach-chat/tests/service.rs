//! The chat service with a scripted backend, on an app with the demo data: what
//! the interface is told, and what is kept.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::time::Duration;

use coach_app_core::{App, DataDir, DeviceSource, Options};
use coach_chat::{
    Chat, ChatCommand, ChatEvent, Failure, FailureKind, ScriptedBackend, Sent, TurnEvent,
    TurnOutcome, Usage,
};
use coach_core::model::{Change, Conversation, Draft, Id, ProfileEntry, ProfileValue, Speaker};
use tempfile::TempDir;
use tokio::sync::mpsc::UnboundedReceiver;

struct Bench {
    app: App,
    chat: Chat,
    events: UnboundedReceiver<ChatEvent>,
    sent: std::sync::Arc<std::sync::Mutex<Vec<Sent>>>,
    _root: TempDir,
}

impl Bench {
    async fn new(backend: ScriptedBackend) -> Self {
        let root = tempfile::tempdir().unwrap();
        let data = DataDir::at(root.path().join("data"));
        let app = App::attach(Options::new(data, DeviceSource::Simulated { seed: 1 })).unwrap();
        app.fill_with_demo().await.unwrap();
        let sent = backend.sent();
        let (chat, events) = coach_chat::start(app.clone(), Box::new(backend));
        Self {
            app,
            chat,
            events,
            sent,
            _root: root,
        }
    }

    async fn next(&mut self) -> ChatEvent {
        tokio::time::timeout(Duration::from_secs(20), self.events.recv())
            .await
            .expect("an event")
            .expect("the chat runs")
    }

    /// Everything up to the end of the turn.
    async fn turn(&mut self) -> Vec<ChatEvent> {
        let mut events = Vec::new();
        loop {
            let event = self.next().await;
            let is_end = matches!(event, ChatEvent::TurnEnded { .. });
            events.push(event);
            if is_end {
                return events;
            }
        }
    }

    fn send(&self, text: &str) {
        self.chat.command(ChatCommand::Send {
            text: text.to_owned(),
        });
    }
}

fn conversation(events: &[ChatEvent]) -> Id<Conversation> {
    events
        .iter()
        .find_map(|event| match event {
            ChatEvent::TurnEnded { conversation, .. } => Some(*conversation),
            _ => None,
        })
        .unwrap()
}

fn said(events: &[ChatEvent]) -> Vec<(Speaker, String)> {
    events
        .iter()
        .filter_map(|event| match event {
            ChatEvent::Message { message, .. } => Some((message.speaker, message.text.clone())),
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn a_turn_is_told_and_kept() {
    let call = || ("c1".to_owned(), "get_calendar".to_owned());
    let (started, finished) = {
        let (one, tool) = call();
        let (two, other) = call();
        (
            TurnEvent::ToolStarted { call: one, tool },
            TurnEvent::ToolFinished {
                call: two,
                tool: other,
                failed: false,
            },
        )
    };
    let backend = ScriptedBackend::new().events(
        Duration::from_millis(5),
        vec![
            TurnEvent::Session("s-1".to_owned()),
            TurnEvent::Text("Let me look.".to_owned()),
            started,
            finished,
            TurnEvent::Text("All is well.".to_owned()),
            TurnEvent::Ended(Usage::default()),
        ],
    );
    let mut bench = Bench::new(backend).await;
    bench.send("How is my week?\nTell me.");
    let events = bench.turn().await;
    let id = conversation(&events);
    assert!(events.contains(&ChatEvent::ToolStarted {
        conversation: id,
        call: "c1".to_owned(),
        tool: "get_calendar".to_owned(),
        label: "Reading your calendar".to_owned(),
    }));
    assert_eq!(
        said(&events),
        [
            (Speaker::Rider, "How is my week?\nTell me.".to_owned()),
            (Speaker::Coach, "Let me look.\n\nAll is well.".to_owned()),
        ]
    );
    assert!(matches!(
        events.last(),
        Some(ChatEvent::TurnEnded {
            outcome: TurnOutcome::Answered,
            usage: Some(_),
            ..
        })
    ));
    let conversations = bench.app.conversations().await.unwrap();
    assert_eq!(conversations[0].title, "How is my week?");
    assert_eq!(conversations[0].backend_session.as_deref(), Some("s-1"));
    let kept = bench.app.conversation_messages(id).await.unwrap();
    assert_eq!(kept.len(), 2);

    // A new conversation is told of the rider in brief.
    let sent = bench.sent.lock().unwrap().clone();
    let Sent::Start(start) = &sent[0] else {
        panic!("{sent:?}")
    };
    assert_eq!(start.session, None);
    for expected in [
        "Rider:",
        "FTP: 210 W",
        "Plan followed:",
        "Last rides",
        "coaching log",
    ] {
        assert!(
            start.digest.contains(expected),
            "{expected}: {}",
            start.digest
        );
    }
    assert!(start.digest.len() < 4000, "{}", start.digest.len());

    // Taken up again, it goes on where it was.
    bench.chat.command(ChatCommand::New);
    bench.send("Another matter");
    let other = conversation(&bench.turn().await);
    assert_ne!(other, id);
    bench.chat.command(ChatCommand::Open { conversation: id });
    let ChatEvent::Opened { messages, .. } = bench.next().await else {
        panic!("not opened")
    };
    assert_eq!(messages.len(), 2);
    bench.send("And now?");
    bench.turn().await;
    let sent = bench.sent.lock().unwrap().clone();
    let last_start = sent.iter().rev().find_map(|sent| match sent {
        Sent::Start(start) => Some(start.session.clone()),
        _ => None,
    });
    assert_eq!(last_start, Some(Some("s-1".to_owned())));

    bench.chat.command(ChatCommand::Delete { conversation: id });
    assert!(matches!(
        bench.next().await,
        ChatEvent::Opened {
            conversation: None,
            ..
        }
    ));
    let ChatEvent::Conversations(left) = bench.next().await else {
        panic!("no list")
    };
    assert_eq!(left.len(), 1);
    bench.chat.shutdown().await;
    assert_eq!(bench.sent.lock().unwrap().last(), Some(&Sent::Shutdown));
}

#[tokio::test]
async fn one_turn_at_a_time_and_it_can_be_cancelled() {
    let backend = ScriptedBackend::new()
        .events(
            Duration::from_millis(10),
            vec![TurnEvent::Text("Well".to_owned())],
        )
        .events(
            Duration::from_secs(600),
            vec![TurnEvent::Text("never".to_owned())],
        );
    let mut bench = Bench::new(backend).await;
    bench.send("one");
    bench.turn().await;
    bench.send("two");
    bench.send("three");
    loop {
        if let ChatEvent::Failed(failure) = bench.next().await {
            assert_eq!(failure.kind, FailureKind::Busy);
            break;
        }
    }
    bench.chat.command(ChatCommand::Cancel);
    let events = bench.turn().await;
    assert!(matches!(
        events.last(),
        Some(ChatEvent::TurnEnded {
            outcome: TurnOutcome::Cancelled,
            ..
        })
    ));
    bench.chat.shutdown().await;
}

#[tokio::test]
async fn a_failure_is_told_and_kept_and_the_backend_starts_afresh() {
    let failure = Failure {
        kind: FailureKind::NotLoggedIn,
        message: "Log in.".to_owned(),
    };
    let backend = ScriptedBackend::new().events(
        Duration::from_millis(5),
        vec![TurnEvent::Failed(failure.clone())],
    );
    let mut bench = Bench::new(backend).await;
    bench.send("Hi");
    let events = bench.turn().await;
    assert!(events.contains(&ChatEvent::Failed(failure)));
    assert_eq!(
        said(&events).last(),
        Some(&(Speaker::App, "Log in.".to_owned()))
    );
    bench.send("Hi again");
    bench.turn().await;
    let starts = bench
        .sent
        .lock()
        .unwrap()
        .iter()
        .filter(|sent| matches!(sent, Sent::Start(_)))
        .count();
    assert_eq!(starts, 2);
    bench.chat.shutdown().await;
}

#[tokio::test]
async fn proposals_made_in_a_turn_go_with_its_message() {
    let backend = ScriptedBackend::new().events(
        Duration::from_millis(300),
        vec![
            TurnEvent::Text("I propose.".to_owned()),
            TurnEvent::Ended(Usage::default()),
        ],
    );
    let mut bench = Bench::new(backend).await;
    bench.send("Well?");
    // The rider's message is out: the turn has begun.
    while !matches!(bench.next().await, ChatEvent::Message { .. }) {}
    let draft = Draft {
        changes: vec![Change::SetProfile(ProfileEntry {
            from: jiff::Zoned::now().date(),
            value: ProfileValue::Ftp(220),
            note: String::new(),
        })],
        reason: "r".to_owned(),
        evidence: Vec::new(),
        about: None,
        expires_at: None,
    };
    let proposed = bench.app.propose_as_coach(draft).await.unwrap();
    let events = bench.turn().await;
    let attached = events.iter().any(|event| {
        matches!(event, ChatEvent::Message { message, .. } if message.proposals == [proposed.id])
    });
    assert!(attached, "{events:?}");
    bench.chat.shutdown().await;
}
