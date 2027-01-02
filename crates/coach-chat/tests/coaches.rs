//! One coach is in use at a time: the model and effort that are set are its own, and so is a
//! conversation's session. Two stand-ins, `claude`
//! and `other`, on an app with the demo data, in a time that the tests do not wait for.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::path::Path;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use coach_chat::{
    CardStatus, ChatBackend, ChatCommand, ChatEvent, Desk, Failure, Presence, Provider,
    ProviderCards, Said, Start, Status, Turn, TurnEvent, Usage,
};
use coach_core::model::settings::{COACH_EFFORT, COACH_LOOKS_AT_RIDES, COACH_MODEL, SettingValue};
use coach_core::model::{Conversation, Id};
use coach_mcp::Endpoint;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use common::Bench;

/// What a stand-in was asked, and how it answers.
#[derive(Default)]
struct Hands {
    starts: Mutex<Vec<Start>>,
    said: Mutex<Vec<Said>>,
    deleted: Mutex<Vec<String>>,
    /// It is not ready while this holds a failure.
    unready: Mutex<Option<Failure>>,
    /// How many sessions it has begun.
    sessions: Mutex<u32>,
}

impl Hands {
    fn last_start(&self) -> Start {
        self.starts.lock().unwrap().last().unwrap().clone()
    }

    fn last_said(&self) -> Said {
        self.said.lock().unwrap().last().unwrap().clone()
    }

    fn deleted(&self) -> Vec<String> {
        self.deleted.lock().unwrap().clone()
    }

    fn is_unready(&self, unready: bool) {
        let failure = Failure::new(coach_chat::FailureKind::NotLoggedIn, "Not signed in.");
        *self.unready.lock().unwrap() = unready.then_some(failure);
    }
}

struct Coach(&'static str, Arc<Hands>);

impl Provider for Coach {
    fn id(&self) -> &str {
        self.0
    }

    fn name(&self) -> &str {
        self.0
    }

    fn note(&self) -> &str {
        "Nothing leaves this computer."
    }

    fn link(&self) -> &str {
        "https://example.invalid"
    }

    fn look(&self) -> Presence {
        Presence::Present {
            program: None,
            version: None,
            is_found: false,
        }
    }

    fn choices(&self) -> Option<[&'static coach_core::model::settings::Setting<String>; 2]> {
        Some([&COACH_MODEL, &COACH_EFFORT])
    }

    fn backend(&self, _server: Endpoint, _program: Option<&Path>) -> Box<dyn ChatBackend> {
        Box::new(Playing {
            id: self.0,
            hands: Arc::clone(&self.1),
            session: None,
        })
    }
}

/// Keeps the session it was started with, or begins one, and answers at once.
struct Playing {
    id: &'static str,
    hands: Arc<Hands>,
    session: Option<String>,
}

impl ChatBackend for Playing {
    fn start(&mut self, start: Start) {
        self.session.clone_from(&start.session);
        self.hands.starts.lock().unwrap().push(start);
    }

    fn send(&mut self, said: Said) -> Turn {
        self.hands.said.lock().unwrap().push(said);
        let session = self.session.get_or_insert_with(|| {
            let mut count = self.hands.sessions.lock().unwrap();
            *count += 1;
            format!("{}-{count}", self.id)
        });
        let events = [
            TurnEvent::Session(session.clone()),
            TurnEvent::Text(format!("From {}.", self.id)),
            TurnEvent::Ended(Usage::default()),
        ];
        let (sender, receiver) = mpsc::channel(events.len());
        for event in events {
            sender.try_send(event).unwrap();
        }
        Turn {
            events: receiver,
            cancel: CancellationToken::new(),
            handed_over: Arc::new(true.into()),
        }
    }

    fn status(&mut self) -> Pin<Box<dyn Future<Output = Status> + Send>> {
        let unready = self.hands.unready.lock().unwrap().clone();
        let status = unready.map_or_else(
            || Status::Ready {
                version: "1".to_owned(),
            },
            Status::Unavailable,
        );
        Box::pin(async move { status })
    }

    fn delete_session(&mut self, session: &str) {
        self.hands.deleted.lock().unwrap().push(session.to_owned());
    }

    fn shutdown(&mut self) -> Pin<Box<dyn Future<Output = ()> + Send>> {
        Box::pin(async {})
    }
}

/// Claude's stand-in and another's, and their hands.
fn desk() -> (Desk, Arc<Hands>, Arc<Hands>) {
    let claude = Arc::new(Hands::default());
    let other = Arc::new(Hands::default());
    let desk = Desk::new(vec![
        Arc::new(Coach("claude", Arc::clone(&claude))),
        Arc::new(Coach("other", Arc::clone(&other))),
    ]);
    (desk, claude, other)
}

/// Everything until the cards say what `is` looks for.
async fn until_cards(bench: &mut Bench, is: impl Fn(&ProviderCards) -> bool) -> ProviderCards {
    loop {
        if let ChatEvent::Providers(cards) = bench.next().await
            && is(&cards)
        {
            return cards;
        }
    }
}

fn status_of(cards: &ProviderCards, id: &str) -> CardStatus {
    cards
        .cards
        .iter()
        .find(|card| card.id == id)
        .unwrap()
        .status
}

/// Chooses a coach and waits until its card stands so.
async fn choose(bench: &mut Bench, id: &str, status: CardStatus) -> ProviderCards {
    bench.command(ChatCommand::SelectProvider { id: id.to_owned() });
    until_cards(bench, |cards| {
        cards.chosen == id && status_of(cards, id) == status
    })
    .await
}

async fn set(bench: &Bench, key: &str, value: SettingValue) {
    bench.app.set_setting(key, value).await.unwrap();
}

fn text(value: &str) -> SettingValue {
    SettingValue::Text(value.to_owned())
}

/// Sends a message and waits for the answer.
async fn ask(bench: &mut Bench, words: &str) {
    bench.send(words);
    bench.turn().await;
}

async fn conversation(bench: &Bench) -> Id<Conversation> {
    bench.app.conversations().await.unwrap()[0].id
}

async fn session(bench: &Bench, id: Id<Conversation>) -> Option<(String, String)> {
    bench.app.backend_session(id).await.unwrap()
}

fn owned(coach: &str, session: &str) -> Option<(String, String)> {
    Some((coach.to_owned(), session.to_owned()))
}

/// The model and effort as they are set, and whether the effort was.
fn chosen(bench: &Bench) -> (String, String, bool) {
    let settings = bench.app.settings().latest();
    let item = settings
        .items
        .iter()
        .find(|item| item.key == COACH_EFFORT.spec.key);
    (
        settings.get(&COACH_MODEL).unwrap(),
        settings.get(&COACH_EFFORT).unwrap(),
        item.unwrap().is_set,
    )
}

fn of(model: &str, effort: &str, is_set: bool) -> (String, String, bool) {
    (model.to_owned(), effort.to_owned(), is_set)
}

/// Claude's stand-in is ready and in use, with a model and an effort chosen for it.
async fn in_use(bench: &mut Bench) {
    bench.command(ChatCommand::ListProviders);
    until_cards(bench, |cards| {
        status_of(cards, "claude") == CardStatus::Ready
    })
    .await;
    set(bench, COACH_MODEL.spec.key, text("opus")).await;
    set(bench, COACH_EFFORT.spec.key, text("high")).await;
    set(
        bench,
        COACH_LOOKS_AT_RIDES.spec.key,
        SettingValue::Bool(false),
    )
    .await;
}

#[tokio::test(start_paused = true)]
async fn model_and_effort_go_back_to_default_when_another_coach_takes_over() {
    let (desk, claude, other) = desk();
    let mut bench = Bench::with_desk(&desk).await;
    in_use(&mut bench).await;
    // Chosen again, nothing changes.
    choose(&mut bench, "claude", CardStatus::Ready).await;
    ask(&mut bench, "Hi").await;
    assert_eq!(chosen(&bench), of("opus", "high", true));
    let start = claude.last_start();
    assert_eq!(
        (start.model.as_str(), start.effort.as_str()),
        ("opus", "high")
    );

    choose(&mut bench, "other", CardStatus::Ready).await;
    ask(&mut bench, "Hi").await;
    assert_eq!(chosen(&bench), of("", "medium", false));
    let start = other.last_start();
    assert_eq!((start.model.as_str(), start.effort.as_str()), ("", ""));
    // Looking at rides is not the coach's own.
    let settings = bench.app.settings().latest();
    assert_eq!(settings.get(&COACH_LOOKS_AT_RIDES), Some(false));
    assert_eq!(bench.app.coach_in_use().await.unwrap(), "other");
    bench.shutdown().await;
}

/// The other is chosen and not signed in: Claude goes on answering, with its own model.
#[tokio::test(start_paused = true)]
async fn the_choice_stays_and_one_that_is_not_ready_does_not_take_over() {
    let (first, claude, other) = desk();
    other.is_unready(true);
    let mut bench = Bench::with_desk(&first).await;
    in_use(&mut bench).await;
    choose(&mut bench, "other", CardStatus::SignIn).await;
    ask(&mut bench, "Hi").await;
    assert_eq!(claude.last_start().model, "opus");
    assert!(other.said.lock().unwrap().is_empty());

    // The chat started again, on the same desk; then the app, with a desk that knows
    // nothing.
    bench.shutdown().await;
    for is_new in [false, true] {
        let (anew, claude_anew, other_anew) = desk();
        other_anew.is_unready(true);
        let desk = if is_new { &anew } else { &first };
        let (claude, other) = if is_new {
            (&claude_anew, &other_anew)
        } else {
            (&claude, &other)
        };
        bench = bench.chat_again(desk, is_new).await;
        bench.command(ChatCommand::ListProviders);
        until_cards(&mut bench, |cards| {
            cards.chosen == "other" && status_of(cards, "other") == CardStatus::SignIn
        })
        .await;
        ask(&mut bench, "Still there?").await;
        assert!(claude.last_said().text.contains("Still there?"), "{is_new}");
        assert!(other.said.lock().unwrap().is_empty(), "{is_new}");
        assert_eq!(chosen(&bench), of("opus", "high", true), "{is_new}");
        bench.shutdown().await;
    }

    // Ready at a start of the app, the chosen one takes over, unasked.
    let (ready, claude, other) = desk();
    bench = bench.chat_again(&ready, true).await;
    bench.quiet(Duration::from_secs(5)).await;
    assert_eq!(bench.app.coach_in_use().await.unwrap(), "other");
    assert_eq!(chosen(&bench), of("", "medium", false));
    ask(&mut bench, "And now?").await;
    assert!(other.last_said().text.contains("And now?"));
    assert!(claude.said.lock().unwrap().is_empty());

    // And is in use after another start, which resets nothing.
    set(&bench, COACH_MODEL.spec.key, text("haiku")).await;
    bench.shutdown().await;
    let (again, claude, other) = desk();
    bench = bench.chat_again(&again, true).await;
    ask(&mut bench, "Once more").await;
    assert_eq!(bench.app.coach_in_use().await.unwrap(), "other");
    assert_eq!(other.last_start().model, "haiku");
    assert!(claude.said.lock().unwrap().is_empty());
    bench.shutdown().await;
}

#[tokio::test(start_paused = true)]
async fn a_session_is_resumed_by_its_own_coach_only() {
    let (desk, claude, other) = desk();
    let mut bench = Bench::with_desk(&desk).await;
    ask(&mut bench, "Remember the hills.").await;
    let id = conversation(&bench).await;
    assert_eq!(session(&bench, id).await, owned("claude", "claude-1"));

    // The other is chosen and the conversation opened and left: nothing is lost.
    choose(&mut bench, "other", CardStatus::Ready).await;
    bench.command(ChatCommand::Looking { at: None });
    bench.command(ChatCommand::Open {
        conversation: id,
        asked: false,
    });
    bench.quiet(Duration::from_secs(1)).await;
    choose(&mut bench, "claude", CardStatus::Ready).await;
    ask(&mut bench, "Back already.").await;
    assert_eq!(claude.last_start().session.as_deref(), Some("claude-1"));

    // The other answers in it: it is told the conversation, and its session takes the place.
    choose(&mut bench, "other", CardStatus::Ready).await;
    ask(&mut bench, "And you?").await;
    assert_eq!(other.last_start().session, None);
    let told = other.last_said().if_forgotten.unwrap();
    assert!(told.contains("Remember the hills."), "{told}");
    assert_eq!(session(&bench, id).await, owned("other", "other-1"));

    choose(&mut bench, "claude", CardStatus::Ready).await;
    ask(&mut bench, "Once more.").await;
    assert_eq!(claude.last_start().session, None);
    let told = claude.last_said().if_forgotten.unwrap();
    assert!(told.contains("And you?"), "{told}");
    assert_eq!(session(&bench, id).await, owned("claude", "claude-2"));
    bench.shutdown().await;
}

#[tokio::test(start_paused = true)]
async fn a_conversation_deleted_right_after_a_choice_is_deleted_by_its_own_coach() {
    let (desk, claude, other) = desk();
    let mut bench = Bench::with_desk(&desk).await;
    ask(&mut bench, "Hi").await;
    let id = conversation(&bench).await;
    // Nothing waited for in between.
    bench.command(ChatCommand::SelectProvider {
        id: "other".to_owned(),
    });
    bench.command(ChatCommand::Delete { conversation: id });
    bench.quiet(Duration::from_secs(5)).await;
    assert_eq!(claude.deleted(), ["claude-1"]);
    assert_eq!(other.deleted(), Vec::<String>::new());

    // And once the other has taken over, with no backend of Claude's left.
    choose(&mut bench, "claude", CardStatus::Ready).await;
    ask(&mut bench, "Hi again").await;
    let id = conversation(&bench).await;
    choose(&mut bench, "other", CardStatus::Ready).await;
    bench.command(ChatCommand::Delete { conversation: id });
    bench.quiet(Duration::from_secs(5)).await;
    assert_eq!(claude.deleted(), ["claude-1", "claude-2"]);
    assert_eq!(other.deleted(), Vec::<String>::new());
    bench.shutdown().await;
}

#[tokio::test(start_paused = true)]
async fn a_conversation_resumed_right_after_a_choice_gets_no_foreign_session() {
    let (desk, _claude, other) = desk();
    let mut bench = Bench::with_desk(&desk).await;
    ask(&mut bench, "Hi").await;
    let id = conversation(&bench).await;
    bench.command(ChatCommand::New);
    // Nothing waited for in between.
    bench.command(ChatCommand::SelectProvider {
        id: "other".to_owned(),
    });
    bench.command(ChatCommand::Open {
        conversation: id,
        asked: false,
    });
    bench.send("Go on");
    bench.turn().await;
    let starts = other.starts.lock().unwrap().clone();
    assert!(
        starts.iter().all(|start| start.session.is_none()),
        "{starts:?}"
    );
    bench.shutdown().await;
}
