//! The providers' cards as a client of the chat sees them: each status reached and left by
//! the commands. The agent is a stand-in (`fake/claude-agent-acp`) that is installed from a
//! server this test runs on this computer, or put on the search path. No real agent, download
//! or account.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "common/programs.rs"]
mod programs;

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use coach_app_core::look::LookWord;
use coach_app_core::system::CoachState;
use coach_app_core::{App, DataDir, DeviceSource, Options};
use coach_chat::{
    Agent, AgentEntry, CardStatus, Chat, ChatBackend, ChatCommand, ChatEvent, Desk, FailureKind,
    Installer, Presence, Provider, ProviderCard, ProviderCards, ScriptedBackend, Status, TurnEvent,
    TurnOutcome, Usage, builtin_agents,
};
use coach_core::model::settings::SettingValue;
use coach_core::model::{Id, Ride, Speaker};
use coach_mcp::Endpoint;
use flate2::Compression;
use flate2::write::GzEncoder;
use sha2::{Digest, Sha256};
use tempfile::TempDir;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::time::timeout;

use programs::write_program;

const LONG: Duration = Duration::from_secs(60);
const PLATFORM: &str = "test-any";

fn fake(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fake")
        .join(name)
}

fn endpoint() -> Endpoint {
    Endpoint {
        url: "http://127.0.0.1:1/mcp".to_owned(),
        secret: "0123456789abcdef0123456789abcdef".to_owned(),
    }
}

// A server of releases.

struct Server {
    address: String,
    asked: Arc<AtomicUsize>,
    /// The second half is sent once this is open.
    gate: Arc<AtomicBool>,
    status: Arc<AtomicUsize>,
}

impl Server {
    fn new(bytes: Vec<u8>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let (asked, gate) = (
            Arc::new(AtomicUsize::new(0)),
            Arc::new(AtomicBool::new(true)),
        );
        let status = Arc::new(AtomicUsize::new(200));
        let (count, opened, answer) = (asked.clone(), gate.clone(), status.clone());
        thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let (bytes, opened) = (bytes.clone(), opened.clone());
                let status = answer.load(Ordering::SeqCst);
                count.fetch_add(1, Ordering::SeqCst);
                thread::spawn(move || {
                    let mut reader = BufReader::new(stream.try_clone().unwrap());
                    let mut line = String::new();
                    while reader.read_line(&mut line).unwrap_or(0) > 0
                        && !line.ends_with("\r\n\r\n")
                    {}
                    let length = if status == 200 { bytes.len() } else { 0 };
                    let head = format!(
                        "HTTP/1.1 {status} So\r\nConnection: close\r\n\
                         Content-Length: {length}\r\n\r\n"
                    );
                    let _ = stream.write_all(head.as_bytes());
                    if status != 200 {
                        return;
                    }
                    let half = bytes.len() / 2;
                    let _ = stream.write_all(&bytes[..half]);
                    let _ = stream.flush();
                    let until = Instant::now() + LONG;
                    while !opened.load(Ordering::SeqCst) && Instant::now() < until {
                        thread::sleep(Duration::from_millis(10));
                    }
                    let _ = stream.write_all(&bytes[half..]);
                });
            }
        });
        Self {
            address,
            asked,
            gate,
            status,
        }
    }
}

/// An archive that holds one program of this text.
fn release(program: &str) -> Vec<u8> {
    let mut builder = tar::Builder::new(GzEncoder::new(Vec::new(), Compression::fast()));
    let mut header = tar::Header::new_gnu();
    header.set_size(program.len() as u64);
    header.set_mode(0o755);
    builder
        .append_data(&mut header, "claude-agent-acp", program.as_bytes())
        .unwrap();
    builder.into_inner().unwrap().finish().unwrap()
}

/// The stand-in of the agent, as a program in a release.
fn stand_in() -> String {
    format!(
        "#!/bin/sh\n[ \"$1\" = --version ] && {{ echo 1.2.0; exit 0; }}\nexec python3 '{}' \"$@\"\n",
        fake("claude-agent-acp").display()
    )
}

/// Claude's entry, with the release at `server`.
fn entry(server: &Server, bytes: &[u8]) -> AgentEntry {
    let hash: String = Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let built_in = builtin_agents().unwrap().remove(0);
    let mut json: serde_json::Value =
        serde_json::from_str(include_str!("../src/providers/agents.json")).unwrap();
    let mut entry = json["agents"][0].take();
    entry["version"] = "1.2.0".into();
    entry["distribution"]["binary"] = serde_json::json!({PLATFORM: {
        "archive": format!("{}/agent.tar.gz", server.address),
        "cmd": "./claude-agent-acp",
        "sha256": hash,
    }});
    entry["x-coach"]["sizes"] = serde_json::json!({PLATFORM: {
        "download": bytes.len() + 100, "measured_unpacked": 1 << 20,
    }});
    assert_eq!(built_in.id, "claude");
    AgentEntry::from_json(&entry.to_string()).unwrap()
}

// The chat.

struct Place {
    root: TempDir,
}

impl Place {
    fn new() -> Self {
        Self {
            root: tempfile::tempdir().unwrap(),
        }
    }

    fn coach(&self) -> PathBuf {
        self.root.path().join("coach")
    }

    fn app(&self) -> App {
        let data = DataDir::at(self.root.path().join("data"));
        App::attach(Options::new(data, DeviceSource::Simulated { seed: 1 })).unwrap()
    }

    /// Where the stand-in of the agent runs.
    fn work(&self) -> PathBuf {
        self.coach().join("agents/claude/work")
    }

    fn write(&self, name: &str, text: &str) {
        std::fs::create_dir_all(self.work()).unwrap();
        std::fs::write(self.work().join(name), text).unwrap();
    }

    fn sign_out(&self) {
        self.write("signed-out", "");
    }

    /// What the rider does in his browser once it is open: signs in, or is refused.
    fn browser(&self, said: &str) {
        self.write("browser", said);
    }

    fn installer(&self) -> Installer {
        Installer::new(self.coach())
            .searching(vec![self.root.path().join("bin")])
            .on_platform(PLATFORM)
            .with_room(1 << 30)
            .trusting_this_computer()
    }

    /// A desk with Claude's agent, whose release is at `server`.
    fn agent(&self, server: &Server, bytes: &[u8]) -> Desk {
        let agent = Agent::new(entry(server, bytes), self.installer(), self.coach());
        Desk::new(vec![Arc::new(agent)])
    }

    /// What is in the agent's folder, but for the lock and the folders it works with.
    fn left(&self) -> Vec<String> {
        let home = self.coach().join("agents/claude");
        let mut names: Vec<String> = std::fs::read_dir(home)
            .map(|entries| {
                entries
                    .map(|entry| entry.unwrap().file_name().into_string().unwrap())
                    .filter(|name| !["lock", "settings", "work"].contains(&name.as_str()))
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        names
    }
}

struct Talk {
    app: App,
    chat: Chat,
    events: UnboundedReceiver<ChatEvent>,
    seen: Vec<ChatEvent>,
    cards: Option<ProviderCards>,
}

impl Talk {
    fn new(app: App, desk: &Desk) -> Self {
        let (chat, events) = coach_chat::start_with(app.clone(), desk, endpoint());
        Self {
            app,
            chat,
            events,
            seen: Vec::new(),
            cards: None,
        }
    }

    fn say(&self, command: ChatCommand) {
        self.chat.command(command);
    }

    async fn next(&mut self) -> ChatEvent {
        let event = timeout(LONG, self.events.recv())
            .await
            .unwrap_or_else(|_| panic!("nothing more; the cards are {:#?}", self.cards))
            .expect("the chat runs");
        if let ChatEvent::Providers(cards) = &event {
            self.cards = Some(cards.clone());
        }
        self.seen.push(event.clone());
        event
    }

    /// The card of the chosen provider, once it is as `wanted`.
    async fn card_that(&mut self, wanted: impl Fn(&ProviderCard) -> bool) -> ProviderCard {
        loop {
            if let Some(card) = self
                .cards
                .as_ref()
                .and_then(|cards| cards.cards.iter().find(|card| card.id == cards.chosen))
                && wanted(card)
            {
                return card.clone();
            }
            self.next().await;
        }
    }

    async fn card(&mut self, status: CardStatus) -> ProviderCard {
        self.card_that(|card| card.status == status).await
    }

    /// Sends the command of the card's one offer.
    fn press(&self, card: &ProviderCard) {
        assert_eq!(card.offers.len(), 1, "{card:?}");
        let command = card.offers[0].command.clone().unwrap();
        self.say(serde_json::from_value(command.into()).unwrap());
    }

    async fn end(self) {
        self.chat.shutdown().await;
        self.app.close().await;
    }
}

fn label(card: &ProviderCard) -> &str {
    card.offers.first().map_or("", |offer| offer.label.as_str())
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_is_installed_signed_in_to_and_ready() {
    let bytes = release(&stand_in());
    let server = Server::new(bytes.clone());
    server.gate.store(false, Ordering::SeqCst);
    let place = Place::new();
    place.sign_out();
    let desk = place.agent(&server, &bytes);
    let mut talk = Talk::new(place.app(), &desk);

    talk.say(ChatCommand::ListProviders);
    let card = talk.card(CardStatus::NotInstalled).await;
    assert_eq!(card.name, "Claude Code");
    assert_eq!(card.note, "Your rides and plan go to Anthropic.");
    assert_eq!(
        card.status_text,
        "Claude Code is not installed; the download is 0 MB."
    );
    assert_eq!(label(&card), "Install");
    assert_eq!(card.link, None);

    talk.press(&card);
    // Twice is once.
    talk.press(&card);
    let card = talk.card(CardStatus::Downloading).await;
    assert_eq!(card.status_text, "Downloading 0 of 0 MB");
    assert_eq!(label(&card), "Cancel");
    server.gate.store(true, Ordering::SeqCst);

    let card = talk.card(CardStatus::SignIn).await;
    assert_eq!(server.asked.load(Ordering::SeqCst), 1);
    assert_eq!(label(&card), "Sign in");
    assert_eq!(card.detail_text.as_deref(), Some("Version 1.2.0"));
    assert!(talk.seen.iter().any(|event| matches!(event,
            ChatEvent::Providers(cards) if cards.cards[0].status == CardStatus::Checking)),);

    talk.press(&card);
    let card = talk.card(CardStatus::SigningIn).await;
    assert_eq!(label(&card), "Cancel");
    talk.press(&card);
    let card = talk.card(CardStatus::SignIn).await;

    talk.press(&card);
    talk.card(CardStatus::SigningIn).await;
    place.browser("");
    let card = talk.card(CardStatus::Ready).await;
    assert_eq!(card.status_text, "Ready");
    assert_eq!(label(&card), "Look again");
    // "Default" among them, which is the choice of one who has made none.
    assert_eq!(card.models.len(), 5);
    assert!(card.models.iter().any(|offer| offer.is_chosen));
    assert_eq!(card.efforts.len(), 5);
    talk.end().await;
    desk.stop();
}

/// The app keeps the sign-in of its agent, so it offers to sign out of it: an answer under way is
/// stopped, the program is told to forget the account, and the card asks for a sign-in again.
#[tokio::test(flavor = "multi_thread")]
async fn signing_out_stops_the_answer_and_asks_for_a_sign_in_again() {
    let bytes = release(&stand_in());
    let server = Server::new(bytes.clone());
    let place = Place::new();
    let desk = place.agent(&server, &bytes);
    let mut talk = Talk::new(place.app(), &desk);
    talk.say(ChatCommand::ListProviders);
    let card = talk.card(CardStatus::NotInstalled).await;
    assert_eq!(card.sign_in_note, "");
    talk.press(&card);
    let card = talk.card(CardStatus::Ready).await;
    assert_eq!(
        card.sign_in_note,
        "Signed in with your Claude account, kept by this app."
    );
    let sign_out = card.offers.iter().find(|offer| offer.label == "Sign out");
    let sign_out: ChatCommand =
        serde_json::from_value(sign_out.unwrap().command.clone().unwrap().into()).unwrap();
    assert_eq!(sign_out, ChatCommand::SignOut);

    talk.say(ChatCommand::Send {
        text: "fake:wait".to_owned(),
        at: None,
    });
    while !matches!(talk.next().await, ChatEvent::Text { .. }) {}
    // A program that stays signed in is told of.
    let work = place.coach().join("agents/claude/work");
    std::fs::write(work.join("stays-signed-in"), "").unwrap();
    talk.say(sign_out.clone());
    loop {
        if let ChatEvent::Failed(failure) = talk.next().await {
            assert_eq!(failure.message, "Signing out did not work. Try again.");
            break;
        }
    }
    assert!(talk.seen.iter().any(|event| matches!(
        event,
        ChatEvent::TurnEnded {
            outcome: TurnOutcome::Cancelled,
            ..
        }
    )));

    std::fs::remove_file(work.join("stays-signed-in")).unwrap();
    talk.say(sign_out);
    let card = talk.card(CardStatus::SignIn).await;
    assert_eq!(card.sign_in_note, "");
    assert_eq!(label(&card), "Sign in");
    assert_eq!(card.offers.len(), 1);
    // It was told with what the sign-in is told with and no setting of the rider's.
    let given = std::fs::read_to_string(work.join("logout-env.txt")).unwrap();
    assert!(given.lines().any(|name| name == "CLAUDE_CONFIG_DIR"));
    assert!(!given.contains("ANTHROPIC"), "{given}");
    talk.end().await;
    desk.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn an_installation_is_cancelled_and_leaves_nothing() {
    let bytes = release(&stand_in());
    let server = Server::new(bytes.clone());
    server.gate.store(false, Ordering::SeqCst);
    let place = Place::new();
    let desk = place.agent(&server, &bytes);
    let mut talk = Talk::new(place.app(), &desk);
    talk.say(ChatCommand::ListProviders);
    let card = talk.card(CardStatus::NotInstalled).await;
    talk.press(&card);
    let card = talk.card(CardStatus::Downloading).await;
    talk.press(&card);
    server.gate.store(true, Ordering::SeqCst);
    let card = talk.card(CardStatus::NotInstalled).await;
    assert_eq!(label(&card), "Install");
    assert_eq!(place.left(), Vec::<String>::new());
    talk.end().await;
    desk.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_check_of_a_download_is_cancelled() {
    // It says its version after ten minutes: the check is still on.
    let bytes = release("#!/bin/sh\nsleep 600\n");
    let server = Server::new(bytes.clone());
    let place = Place::new();
    let desk = place.agent(&server, &bytes);
    let mut talk = Talk::new(place.app(), &desk);
    talk.say(ChatCommand::ListProviders);
    let card = talk.card(CardStatus::NotInstalled).await;
    talk.press(&card);
    let card = talk
        .card_that(|card| card.status_text == "Checking the download.")
        .await;
    assert_eq!(label(&card), "Cancel");
    talk.press(&card);
    talk.card(CardStatus::NotInstalled).await;
    assert_eq!(place.left(), Vec::<String>::new());
    talk.end().await;
    desk.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_download_that_fails_is_tried_again() {
    let bytes = release(&stand_in());
    let server = Server::new(bytes.clone());
    server.status.store(500, Ordering::SeqCst);
    let place = Place::new();
    let desk = place.agent(&server, &bytes);
    let mut talk = Talk::new(place.app(), &desk);
    talk.say(ChatCommand::ListProviders);
    let card = talk.card(CardStatus::NotInstalled).await;
    talk.press(&card);
    let card = talk.card(CardStatus::Failed).await;
    assert_eq!(
        card.status_text,
        "The download did not finish; check your connection."
    );
    assert_eq!(label(&card), "Try again");
    // Come back to, it is as it was.
    talk.say(ChatCommand::ListProviders);
    talk.cards = None;
    assert_eq!(talk.card(CardStatus::Failed).await, card);
    server.status.store(200, Ordering::SeqCst);
    talk.press(&card);
    talk.card(CardStatus::Ready).await;
    talk.end().await;
    desk.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_release_that_does_not_run_here_says_so() {
    let bytes = release("#!/bin/sh\nexit 1\n");
    let server = Server::new(bytes.clone());
    let place = Place::new();
    let desk = place.agent(&server, &bytes);
    let mut talk = Talk::new(place.app(), &desk);
    talk.say(ChatCommand::ListProviders);
    let card = talk.card(CardStatus::NotInstalled).await;
    talk.press(&card);
    let card = talk.card(CardStatus::DoesNotRun).await;
    assert_eq!(
        card.status_text,
        "Claude Code does not run on this computer."
    );
    assert_eq!(card.link_text.as_deref(), Some("How to install it"));
    assert!(card.link.as_deref().unwrap().starts_with("https://"));
    assert_eq!(label(&card), "Look again");
    talk.press(&card);
    talk.card(CardStatus::NotInstalled).await;
    talk.end().await;
    desk.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_chat_started_again_keeps_the_card_and_the_installation() {
    let bytes = release(&stand_in());
    let server = Server::new(bytes.clone());
    server.gate.store(false, Ordering::SeqCst);
    let place = Place::new();
    let desk = place.agent(&server, &bytes);
    let mut talk = Talk::new(place.app(), &desk);
    talk.say(ChatCommand::ListProviders);
    let card = talk.card(CardStatus::NotInstalled).await;
    talk.press(&card);
    talk.card(CardStatus::Downloading).await;
    let app = talk.app.clone();
    talk.chat.shutdown().await;

    // Told without being asked again.
    let mut talk = Talk::new(app, &desk);
    talk.card(CardStatus::Downloading).await;
    server.gate.store(true, Ordering::SeqCst);
    talk.card(CardStatus::Ready).await;
    assert_eq!(server.asked.load(Ordering::SeqCst), 1);
    talk.end().await;
    desk.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_host_stopped_in_the_middle_leaves_nothing() {
    for (program, held) in [
        (stand_in(), false),
        ("#!/bin/sh\nsleep 600\n".to_owned(), true),
    ] {
        let bytes = release(&program);
        let server = Server::new(bytes.clone());
        // Stopped while downloading, and while the download is tried.
        server.gate.store(held, Ordering::SeqCst);
        let place = Place::new();
        let desk = place.agent(&server, &bytes);
        let mut talk = Talk::new(place.app(), &desk);
        talk.say(ChatCommand::ListProviders);
        let card = talk.card(CardStatus::NotInstalled).await;
        talk.press(&card);
        if held {
            talk.card_that(|card| card.status_text == "Checking the download.")
                .await;
        } else {
            talk.card(CardStatus::Downloading).await;
        }
        talk.end().await;
        desk.stop();
        server.gate.store(true, Ordering::SeqCst);

        // The next host: whatever is left is removed at its start.
        let desk = place.agent(&server, &bytes);
        let mut talk = Talk::new(place.app(), &desk);
        talk.say(ChatCommand::ListProviders);
        talk.card(CardStatus::NotInstalled).await;
        let until = Instant::now() + LONG;
        while !place.left().is_empty() {
            assert!(Instant::now() < until, "{:?}", place.left());
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        talk.end().await;
        desk.stop();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_sign_in_that_does_not_work_is_tried_again() {
    let place = Place::new();
    let desk = place.riders_agent(&stand_in());
    let mut talk = Talk::new(place.app(), &desk);
    talk.say(ChatCommand::ListProviders);
    let card = talk.card(CardStatus::Ready).await;
    assert_eq!(card.detail_text.as_deref(), Some("Version 9.9.9"));

    place.sign_out();
    talk.say(ChatCommand::CheckStatus);
    let card = talk.card(CardStatus::SignIn).await;
    assert_eq!(card.status_text, "Not signed in to Claude.");
    talk.press(&card);
    talk.card(CardStatus::SigningIn).await;
    place.browser("refused");
    let card = talk
        .card_that(|card| card.status_text == "Signing in did not work.")
        .await;
    assert_eq!(
        (card.status, label(&card)),
        (CardStatus::SignIn, "Try again")
    );
    talk.press(&card);
    talk.card(CardStatus::SigningIn).await;
    place.browser("");
    talk.card(CardStatus::Ready).await;
    talk.end().await;
    desk.stop();
}

/// A second coach, which is ready or not as the test says.
struct Other {
    is_ready: Arc<AtomicBool>,
    sent: Arc<Mutex<Vec<String>>>,
}

impl Provider for Other {
    fn id(&self) -> &str {
        "other"
    }

    fn name(&self) -> &str {
        "Other"
    }

    fn note(&self) -> &str {
        "Nothing leaves this computer."
    }

    fn link(&self) -> &str {
        "https://example.invalid/other"
    }

    fn look(&self) -> Presence {
        Presence::Present {
            program: None,
            version: None,
            is_found: false,
        }
    }

    fn backend(&self, _server: Endpoint, _program: Option<&Path>) -> Box<dyn ChatBackend> {
        let status = if self.is_ready.load(Ordering::SeqCst) {
            Status::Ready {
                version: "1".to_owned(),
            }
        } else {
            Status::Unavailable(coach_chat::Failure::new(
                coach_chat::FailureKind::NotLoggedIn,
                "You are not signed in to the other.",
            ))
        };
        let answer = vec![
            TurnEvent::Text("From the other.".to_owned()),
            TurnEvent::Ended(Usage::default()),
        ];
        self.sent.lock().unwrap().push("made".to_owned());
        Box::new(
            ScriptedBackend::new()
                .with_status(status)
                .events(Duration::ZERO, answer.clone())
                .events(Duration::ZERO, answer),
        )
    }
}

impl Talk {
    /// What the coach answers to a word.
    async fn answer(&mut self) -> String {
        self.say(ChatCommand::Send {
            text: "fake:hello".to_owned(),
            at: None,
        });
        let mut answer = String::new();
        loop {
            match self.next().await {
                ChatEvent::Message { message, .. } if message.speaker == Speaker::Coach => {
                    answer = message.text;
                }
                ChatEvent::TurnEnded { .. } => return answer,
                _ => {}
            }
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_chosen_coach_answers_once_it_is_ready_and_the_choice_is_kept() {
    let place = Place::new();
    let is_ready = Arc::new(AtomicBool::new(false));
    let desk = || {
        Desk::new(vec![
            Arc::new(place.riders_own(&stand_in())) as Arc<dyn Provider>,
            Arc::new(Other {
                is_ready: is_ready.clone(),
                sent: Arc::default(),
            }),
        ])
    };
    let first = desk();
    let mut talk = Talk::new(place.app(), &first);
    talk.say(ChatCommand::ListProviders);
    talk.card(CardStatus::Ready).await;
    assert_eq!(talk.answer().await, "Hello.");

    let select = |id: &str| ChatCommand::SelectProvider { id: id.to_owned() };
    talk.say(select("other"));
    let card = talk.card(CardStatus::SignIn).await;
    assert_eq!(card.id, "other");
    let cards = talk.cards.clone().unwrap();
    let ids: Vec<&str> = cards.cards.iter().map(|card| card.id.as_str()).collect();
    assert_eq!(ids, ["claude", "other"]);
    // Not ready: the one before goes on.
    assert_eq!(talk.answer().await, "Hello.");

    is_ready.store(true, Ordering::SeqCst);
    // Looked at again, it is ready and takes over.
    talk.say(select("claude"));
    talk.card_that(|card| card.id == "claude").await;
    talk.say(select("other"));
    talk.card_that(|card| card.id == "other" && card.status == CardStatus::Ready)
        .await;
    assert_eq!(talk.answer().await, "From the other.");

    // One that is not there changes nothing.
    talk.say(select("nobody"));
    talk.end().await;
    first.stop();

    let second = desk();
    let mut talk = Talk::new(place.app(), &second);
    talk.say(ChatCommand::ListProviders);
    talk.card_that(|card| card.id == "other" && card.status == CardStatus::Ready)
        .await;
    assert_eq!(talk.answer().await, "From the other.");
    // It is no row of the settings page.
    let settings = talk.app.settings().latest();
    assert!(
        settings
            .items
            .iter()
            .all(|item| item.key != "coach.provider")
    );
    talk.end().await;
    second.stop();
}

/// The other coach, whose program is found when the test says so.
struct Late {
    other: Other,
    may_be_found: Arc<AtomicBool>,
    looks: Arc<AtomicUsize>,
}

impl Provider for Late {
    fn id(&self) -> &str {
        self.other.id()
    }

    fn name(&self) -> &str {
        self.other.name()
    }

    fn note(&self) -> &str {
        self.other.note()
    }

    fn link(&self) -> &str {
        self.other.link()
    }

    fn look(&self) -> Presence {
        self.looks.fetch_add(1, Ordering::SeqCst);
        let until = Instant::now() + LONG;
        while !self.may_be_found.load(Ordering::SeqCst) && Instant::now() < until {
            thread::sleep(Duration::from_millis(5));
        }
        Presence::Present {
            program: None,
            version: Some("2.0".to_owned()),
            is_found: false,
        }
    }

    fn backend(&self, server: Endpoint, program: Option<&Path>) -> Box<dyn ChatBackend> {
        self.other.backend(server, program)
    }
}

/// The rider chooses another coach, goes back to his own before the other is found, and
/// chooses the other again: it is asked how it stands, and takes over. What was found while
/// it was not the chosen one once had the chosen one asked in its place and itself noted as
/// being asked, for good: its card said "Looking for Other." and it never answered.
#[tokio::test(flavor = "multi_thread")]
async fn a_coach_found_while_another_is_chosen_is_asked_once_it_is_chosen_again() {
    let place = Place::new();
    let (may_be_found, looks) = (Arc::new(AtomicBool::new(false)), Arc::default());
    let desk = Desk::new(vec![
        Arc::new(place.riders_own(&stand_in())) as Arc<dyn Provider>,
        Arc::new(Late {
            other: Other {
                is_ready: Arc::new(AtomicBool::new(true)),
                sent: Arc::default(),
            },
            may_be_found: Arc::clone(&may_be_found),
            looks: Arc::clone(&looks),
        }),
    ]);
    let mut talk = Talk::new(place.app(), &desk);
    talk.say(ChatCommand::ListProviders);
    talk.card(CardStatus::Ready).await;
    let select = |id: &str| ChatCommand::SelectProvider { id: id.to_owned() };
    talk.say(select("other"));
    talk.card_that(|card| card.id == "other").await;
    talk.say(select("claude"));
    talk.card_that(|card| card.id == "claude").await;

    may_be_found.store(true, Ordering::SeqCst);
    let is_found = |cards: &ProviderCards| {
        let version = cards.cards[1].detail_text.as_deref();
        version == Some("Version 2.0")
    };
    while !talk.cards.as_ref().is_some_and(is_found) {
        talk.next().await;
    }
    // The chat takes its tasks as they end: once this one's answer is told, it has taken the
    // look as well.
    talk.say(ChatCommand::CheckStatus);
    while !matches!(talk.next().await, ChatEvent::Status(_)) {}

    talk.say(select("other"));
    let card = talk.card_that(|card| card.id == "other" && card.status == CardStatus::Ready);
    card.await;
    assert_eq!(talk.answer().await, "From the other.");
    // It was looked for anew: what was found before had been taken.
    assert_eq!(looks.load(Ordering::SeqCst), 2);
    talk.end().await;
    desk.stop();
}

fn ready_other() -> Arc<dyn Provider> {
    Arc::new(Other {
        is_ready: Arc::new(AtomicBool::new(true)),
        sent: Arc::default(),
    })
}

/// The coach that answers is being installed, and another is chosen: it answers meanwhile, and
/// still does once the installation, which goes on, is over.
#[tokio::test(flavor = "multi_thread")]
async fn a_coach_chosen_during_an_installation_answers_then_and_after() {
    let bytes = release(&stand_in());
    let server = Server::new(bytes.clone());
    server.gate.store(false, Ordering::SeqCst);
    let place = Place::new();
    let agent = Agent::new(entry(&server, &bytes), place.installer(), place.coach());
    let desk = Desk::new(vec![Arc::new(agent), ready_other()]);
    let mut talk = Talk::new(place.app(), &desk);
    talk.say(ChatCommand::ListProviders);
    let card = talk.card(CardStatus::NotInstalled).await;
    talk.press(&card);
    talk.card(CardStatus::Downloading).await;
    talk.say(ChatCommand::SelectProvider {
        id: "other".to_owned(),
    });
    talk.card_that(|card| card.id == "other" && card.status == CardStatus::Ready)
        .await;
    assert_eq!(talk.answer().await, "From the other.");

    server.gate.store(true, Ordering::SeqCst);
    let is_installed = |cards: &ProviderCards| {
        let version = cards.cards[0].detail_text.as_deref();
        version == Some("Version 1.2.0")
    };
    while !talk.cards.as_ref().is_some_and(is_installed) {
        talk.next().await;
    }
    assert_eq!(talk.answer().await, "From the other.");
    talk.end().await;
    desk.stop();
}

/// The first message has started a child that is not heard of, so that its check does not end.
/// Another coach is chosen: the message is still the former's, until the rider stops it, and
/// the next is the chosen one's.
#[tokio::test(flavor = "multi_thread")]
async fn a_coach_chosen_while_the_former_starts_takes_the_next_message() {
    let place = Place::new();
    let text = format!(
        "#!/bin/sh\ncase \"$1\" in --version | --cli) ;; *) [ -e hang ] && exec sleep 600 ;; esac\nexec python3 '{}' \"$@\"\n",
        fake("claude-agent-acp").display()
    );
    let desk = Desk::new(vec![
        Arc::new(place.riders_own(&text)) as Arc<dyn Provider>,
        ready_other(),
    ]);
    let mut talk = Talk::new(place.app(), &desk);
    talk.say(ChatCommand::ListProviders);
    talk.card(CardStatus::Ready).await;
    // From now on a child that is started to talk to says nothing.
    place.write("hang", "");
    talk.say(ChatCommand::Send {
        text: "fake:hello".to_owned(),
        at: None,
    });
    let is_starting = |event: &ChatEvent| matches!(event, ChatEvent::Working { working: Some(now), .. } if now.text == "Starting");
    while !is_starting(&talk.next().await) {}
    talk.say(ChatCommand::SelectProvider {
        id: "other".to_owned(),
    });
    talk.card_that(|card| card.id == "other" && card.status == CardStatus::Ready)
        .await;
    talk.say(ChatCommand::Cancel);
    loop {
        if let ChatEvent::TurnEnded { outcome, .. } = talk.next().await {
            assert_eq!(outcome, coach_chat::TurnOutcome::Cancelled);
            break;
        }
    }
    assert_eq!(talk.answer().await, "From the other.");
    talk.end().await;
    desk.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_chat_without_providers_lists_none() {
    let place = Place::new();
    let app = place.app();
    let (chat, events) = coach_chat::start(app.clone(), Box::new(ScriptedBackend::new()));
    let mut talk = Talk {
        app,
        chat,
        events,
        seen: Vec::new(),
        cards: None,
    };
    talk.say(ChatCommand::ListProviders);
    while talk.cards.is_none() {
        talk.next().await;
    }
    assert!(talk.cards.as_ref().unwrap().cards.is_empty());
    talk.end().await;
}

// Nothing waits inside the chat's loop.

/// Whether the process of this number is gone, or only waits to be collected.
fn has_ended(pid: &str) -> bool {
    // `ps` and not `/proc`, which a Mac does not have. It says nothing of one that is gone.
    let said = std::process::Command::new("ps")
        .args(["-o", "stat=", "-p", pid])
        .output()
        .unwrap();
    let state = String::from_utf8(said.stdout).unwrap();
    state.trim().is_empty() || state.trim().starts_with('Z')
}

impl Place {
    /// Claude's agent as the rider has it himself: `program`, in the search path.
    fn riders_own(&self, program: &str) -> Agent {
        write_program(&self.root.path().join("bin/claude-agent-acp"), program);
        let built_in = builtin_agents().unwrap().remove(0);
        let installer = self.installer().with_limits(LONG, Duration::from_secs(30));
        Agent::new(built_in, installer, self.coach())
    }

    /// A desk with it.
    fn riders_agent(&self, program: &str) -> Desk {
        Desk::new(vec![Arc::new(self.riders_own(program))])
    }

    /// The numbers that a program that hangs has noted.
    async fn noted(&self, count: usize) -> Vec<String> {
        let until = Instant::now() + LONG;
        loop {
            let text = std::fs::read_to_string(self.root.path().join("hung")).unwrap_or_default();
            let found: Vec<String> = text.lines().map(str::to_owned).collect();
            if found.len() >= count {
                return found;
            }
            assert!(Instant::now() < until, "{found:?}");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }

    /// A program that hangs, with one of its own, and says who they are.
    fn hangs(&self) -> String {
        let file = self.root.path().join("hung");
        format!(
            "sleep 600 &\necho $! >>'{0}'\necho $$ >>'{0}'\nwait\n",
            file.display()
        )
    }
}

/// The chat and the desk are stopped, as a host that ends does it, in far less than the five
/// seconds it gives; and what hung is ended.
async fn stops_at_once(talk: Talk, desk: &Desk, hung: &[String]) {
    let began = Instant::now();
    talk.chat.shutdown().await;
    desk.stop();
    let took = began.elapsed();
    assert!(took < Duration::from_secs(3), "{took:?}");
    let until = Instant::now() + Duration::from_secs(5);
    while !hung.iter().all(|pid| has_ended(pid)) {
        assert!(Instant::now() < until, "{hung:?} still run");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    talk.app.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stop_while_a_program_is_asked_its_version_ends_it() {
    let place = Place::new();
    let desk = place.riders_agent(&format!("#!/bin/sh\n{}", place.hangs()));
    let mut talk = Talk::new(place.app(), &desk);
    let hung = place.noted(2).await;
    // Nothing waits for it: neither the cards nor what has nothing to do with it.
    talk.say(ChatCommand::ListProviders);
    talk.card(CardStatus::Checking).await;
    talk.say(ChatCommand::CheckStatus);
    talk.say(ChatCommand::SelectProvider {
        id: "claude".to_owned(),
    });
    talk.say(ChatCommand::List);
    while !matches!(talk.next().await, ChatEvent::Conversations(_)) {}
    stops_at_once(talk, &desk, &hung).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stop_while_an_agent_is_looked_at_ends_it() {
    let place = Place::new();
    let program = format!(
        "#!/bin/sh\n[ \"$1\" = --version ] && {{ echo 1.2.0; exit 0; }}\n{}",
        place.hangs()
    );
    let desk = place.riders_agent(&program);
    let mut talk = Talk::new(place.app(), &desk);
    talk.say(ChatCommand::ListProviders);
    let hung = place.noted(2).await;
    talk.say(ChatCommand::List);
    while !matches!(talk.next().await, ChatEvent::Conversations(_)) {}
    stops_at_once(talk, &desk, &hung).await;
}

/// A message sent before the program is found waits for it, and can be stopped meanwhile.
#[tokio::test(flavor = "multi_thread")]
async fn a_message_before_the_coach_is_found_is_taken_and_can_be_stopped() {
    let say = || ChatCommand::Send {
        text: "fake:hello".to_owned(),
        at: None,
    };
    let place = Place::new();
    let desk = place.riders_agent(&format!("#!/bin/sh\n{}", place.hangs()));
    let mut talk = Talk::new(place.app(), &desk);
    let hung = place.noted(2).await;
    talk.say(say());
    talk.say(ChatCommand::Cancel);
    let began = Instant::now();
    loop {
        if let ChatEvent::TurnEnded { outcome, .. } = talk.next().await {
            assert_eq!(outcome, coach_chat::TurnOutcome::Cancelled);
            break;
        }
    }
    assert!(began.elapsed() < Duration::from_secs(5));
    stops_at_once(talk, &desk, &hung).await;

    // One that takes a moment answers it then.
    let place = Place::new();
    let slow = format!(
        "#!/bin/sh\n[ \"$1\" = --version ] && {{ sleep 1; echo 1.2.0; exit 0; }}\nexec python3 '{}' \"$@\"\n",
        fake("claude-agent-acp").display()
    );
    let desk = place.riders_agent(&slow);
    let mut talk = Talk::new(place.app(), &desk);
    assert_eq!(talk.answer().await, "Hello.");
    talk.end().await;
    desk.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_coach_that_fails_its_check_is_ready_again_after_an_answer() {
    let place = Place::new();
    let desk = place.riders_agent(&stand_in());
    let mut talk = Talk::new(place.app(), &desk);
    talk.say(ChatCommand::ListProviders);
    talk.card(CardStatus::Ready).await;
    for (turn, words, status) in [
        (1, "fake:shell", CardStatus::Failed),
        (2, "fake:hello", CardStatus::Ready),
    ] {
        talk.say(ChatCommand::Send {
            text: words.to_owned(),
            at: None,
        });
        let card = talk.card(status).await;
        if status == CardStatus::Failed {
            let sentence = "Claude Code failed a safety check, so it was stopped.";
            assert_eq!(
                (card.status_text.as_str(), label(&card)),
                (sentence, "Try again")
            );
            // Looked at again at his word, it is what the agent says.
            talk.press(&card);
            talk.card(CardStatus::Ready).await;
        }
        // The turn's end is not waited for by the card.
        let ended = |seen: &[ChatEvent]| {
            let ends = seen
                .iter()
                .filter(|event| matches!(event, ChatEvent::TurnEnded { .. }));
            ends.count()
        };
        while ended(&talk.seen) < turn {
            talk.next().await;
        }
    }
    // What the session offers is on the card.
    let card = talk.card_that(|card| !card.offered_models.is_empty()).await;
    let models: Vec<&str> = card
        .offered_models
        .iter()
        .map(|one| one.id.as_str())
        .collect();
    assert_eq!(models, ["opus", "claude-fable-5-2", "sonnet", "haiku"]);
    assert_eq!(card.default_model_id.as_deref(), Some("claude-fable-5-2"));
    let labels: Vec<_> = card
        .models
        .iter()
        .map(|offer| offer.label.as_str())
        .collect();
    assert_eq!(
        labels,
        [
            "Default (Fable 5.2)",
            "Opus 5.6",
            "Fable 5.2",
            "Sonnet 5.6",
            "Haiku 5.5"
        ]
    );
    assert!(card.models[0].is_chosen);
    // What is pressed can be set, whether the settings screen names it or not; one that is
    // not among them stays to be seen.
    let app = place.app();
    for (value, chosen) in [
        ("claude-fable-5-2", "Fable 5.2"),
        ("fable", "Fable: the largest, uses the most"),
    ] {
        app.set_setting(
            "coach.model",
            coach_core::model::settings::SettingValue::Text(value.to_owned()),
        )
        .await
        .unwrap();
        talk.say(ChatCommand::ListProviders);
        let card = talk
            .card_that(|card| {
                let mut models = card.models.iter();
                models.any(|offer| offer.is_chosen && offer.label == chosen)
            })
            .await;
        let found = card.models.iter().filter(|offer| offer.is_chosen);
        assert_eq!(found.count(), 1, "{:?}", card.models);
    }
    talk.end().await;
    desk.stop();
}

/// What he has chosen and the coach does not offer is said over his first answer, and once.
#[tokio::test(flavor = "multi_thread")]
async fn a_choice_that_is_not_offered_is_told_once() {
    let place = Place::new();
    let desk = place.riders_agent(&stand_in());
    let app = place.app();
    app.set_setting(
        "coach.model",
        coach_core::model::settings::SettingValue::Text("fable".to_owned()),
    )
    .await
    .unwrap();
    let mut talk = Talk::new(app, &desk);
    let mut quiet = Vec::new();
    for _ in 0..2 {
        talk.say(ChatCommand::Send {
            text: "fake:hello".to_owned(),
            at: None,
        });
        loop {
            match talk.next().await {
                ChatEvent::Message { message, .. } if message.speaker == Speaker::Coach => {
                    quiet.push(message.looked_text);
                }
                ChatEvent::TurnEnded { .. } => break,
                _ => {}
            }
        }
    }
    assert_eq!(
        quiet,
        [
            Some("This coach does not offer Fable; its default is used (Fable 5.2).".to_owned()),
            None
        ]
    );
    talk.end().await;
    desk.stop();
}

// Where the programs keep what is theirs.

/// Each line: what a program was started with, the variable of its settings, where it ran.
fn logging(log: &Path, then: &Path) -> String {
    format!(
        "#!/bin/sh\necho \"$1 $2 $3|$CLAUDE_CONFIG_DIR|$PWD\" >> '{}'\n\
         [ \"$1\" = --version ] && {{ echo 1.2.0; exit 0; }}\nexec {} \"$@\"\n",
        log.display(),
        then.display()
    )
}

#[tokio::test(flavor = "multi_thread")]
async fn every_child_of_the_app_s_agent_keeps_to_the_app_s_folders() {
    let place = Place::new();
    let log = place.root.path().join("log");
    let agent = fake("claude-agent-acp");
    let python = PathBuf::from(format!("python3 '{}'", agent.display()));
    let bytes = release(&logging(&log, &python));
    let server = Server::new(bytes.clone());
    place.sign_out();
    let desk = place.agent(&server, &bytes);
    let mut talk = Talk::new(place.app(), &desk);
    talk.say(ChatCommand::ListProviders);
    let card = talk.card(CardStatus::NotInstalled).await;
    talk.press(&card);
    let card = talk.card(CardStatus::SignIn).await;
    talk.press(&card);
    talk.card(CardStatus::SigningIn).await;
    place.browser("");
    talk.card(CardStatus::Ready).await;
    assert_eq!(talk.answer().await, "Hello.");
    talk.end().await;
    desk.stop();

    let own = place.coach().join("agents/claude");
    // Where a program ran is what the system says, with no link in it (`/tmp` is one on a Mac).
    let real = |path: &Path| path.canonicalize().unwrap();
    let work = real(&own.join("work"));
    let settings = format!("|{}", own.join("settings").display());
    let said = std::fs::read_to_string(&log).unwrap();
    for line in said.lines() {
        let (before, ran_in) = line.rsplit_once('|').unwrap();
        assert!(before.ends_with(&settings), "{line}");
        assert_eq!(real(Path::new(ran_in)), work, "{line}");
    }
    for started in ["--version", "  |", "--cli auth login", "--cli auth status"] {
        assert!(
            said.lines().any(|line| line.starts_with(started)),
            "{started}: {said}"
        );
    }
}

// The switch: an app that was used with the rider's own Claude Code.

/// The chat up to the end of a turn: how it ended and what failed.
async fn ended(talk: &mut Talk) -> (TurnOutcome, Vec<(FailureKind, String)>) {
    let mut failures = Vec::new();
    loop {
        match talk.next().await {
            ChatEvent::Failed(failure) => failures.push((failure.kind, failure.message)),
            ChatEvent::TurnEnded { outcome, .. } => return (outcome, failures),
            _ => {}
        }
    }
}

/// The state of the look at a ride, once it is no longer being written.
async fn looked(app: &App, ride: Id<Ride>) -> LookWord {
    let until = Instant::now() + LONG;
    loop {
        let review = app.ride_review(ride, 10).await.unwrap();
        if let Some(look) = review.coach_look
            && look.state != LookWord::Writing
        {
            return look.state;
        }
        assert!(Instant::now() < until, "the look does not end");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// The app then starts with the coach not installed: the card offers to install it and then to
/// sign in, and a message says where to do that. The earlier conversation is kept and handed
/// over with the first message the new coach is sent, the look that could not be made is made,
/// and what was chosen of model and effort is asked for.
#[tokio::test(flavor = "multi_thread")]
async fn an_app_used_before_the_switch_starts_with_the_coach_to_be_installed() {
    let bytes = release(&stand_in());
    let server = Server::new(bytes.clone());
    let place = Place::new();
    // What the app kept for the rider's own Claude Code: left where it is.
    let old = place.coach().join("workspace");
    std::fs::create_dir_all(&old).unwrap();
    std::fs::write(old.join("kept"), "").unwrap();
    let app = place.app();
    app.fill_with_demo().await.unwrap();
    for (key, value) in [("coach.model", "opus"), ("coach.effort", "high")] {
        let value = SettingValue::Text(value.to_owned());
        app.set_setting(key, value).await.unwrap();
    }

    // A conversation of then, whose session the new coach does not have.
    let before = ScriptedBackend::new().events(
        Duration::ZERO,
        vec![
            TurnEvent::Session("gone".to_owned()),
            TurnEvent::Text("Ride it on Saturday.".to_owned()),
            TurnEvent::Ended(Usage::default()),
        ],
    );
    let (chat, mut events) = coach_chat::start(app.clone(), Box::new(before));
    let said = |text: &str| ChatCommand::Send {
        text: text.to_owned(),
        at: None,
    };
    chat.command(said("My goal is Mont Ventoux."));
    let conversation = loop {
        let event = timeout(LONG, events.recv()).await.unwrap().unwrap();
        if let ChatEvent::TurnEnded { conversation, .. } = event {
            break conversation;
        }
    };
    chat.shutdown().await;

    let desk = place.agent(&server, &bytes);
    let mut talk = Talk::new(app, &desk);
    talk.say(ChatCommand::ListProviders);
    let card = talk.card(CardStatus::NotInstalled).await;
    assert_eq!(label(&card), "Install");
    // The card may be told just before it: both come of the same look for the program.
    let is_said = |event: &ChatEvent| {
        matches!(
            event,
            ChatEvent::Connection {
                state: CoachState::NotInstalled,
                ..
            }
        )
    };
    while !talk.seen.iter().any(is_said) {
        talk.next().await;
    }

    // Nothing fails in silence: a message, and a look that is asked for.
    talk.say(ChatCommand::Open {
        conversation,
        asked: false,
    });
    talk.say(said("Is it still realistic?"));
    let (outcome, failures) = ended(&mut talk).await;
    assert_eq!(outcome, TurnOutcome::Failed);
    let sentence = coach_app_core::coach::NOT_INSTALLED;
    assert_eq!(failures, [(FailureKind::NotInstalled, sentence.to_owned())]);
    let today = talk.app.day_now();
    let from = today.saturating_sub(jiff::Span::new().days(60));
    let ride = talk.app.rides_between(from, today).await.unwrap();
    let ride = ride.last().unwrap().id;
    talk.say(ChatCommand::LookAgain { ride });
    assert_eq!(looked(&talk.app, ride).await, LookWord::Failed);

    // Installed, signed in to.
    place.sign_out();
    talk.press(&card);
    let card = talk.card(CardStatus::SignIn).await;
    assert_eq!(label(&card), "Sign in");
    assert_eq!(looked(&talk.app, ride).await, LookWord::Failed);
    talk.press(&card);
    talk.card(CardStatus::SigningIn).await;
    place.browser("");
    talk.card(CardStatus::Ready).await;

    // The look is made without being asked for again.
    let until = Instant::now() + LONG;
    while looked(&talk.app, ride).await != LookWord::Ready {
        assert!(Instant::now() < until, "the look is not made");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    talk.say(ChatCommand::Open {
        conversation,
        asked: false,
    });
    talk.say(said("Go on."));
    let (outcome, failures) = loop {
        let turn = ended(&mut talk).await;
        // The look's own end may still be on its way.
        let sent = std::fs::read_to_string(place.work().join("received.jsonl")).unwrap();
        if sent.contains("Go on.") {
            break turn;
        }
    };
    assert_eq!((outcome, failures), (TurnOutcome::Answered, Vec::new()));
    let sent: Vec<serde_json::Value> = std::fs::read_to_string(place.work().join("received.jsonl"))
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let prompts = sent
        .iter()
        .filter(|line| line["method"] == "session/prompt")
        .map(|line| line["params"]["prompt"][0]["text"].as_str().unwrap())
        .collect::<Vec<_>>();
    let handed_over = prompts.iter().find(|prompt| prompt.ends_with("Go on."));
    let handed_over = handed_over.expect("the message");
    for earlier in ["My goal is Mont Ventoux.", "Ride it on Saturday."] {
        assert!(handed_over.contains(earlier), "{handed_over}");
    }
    for (option, value) in [("model", "opus"), ("effort", "high")] {
        assert!(
            sent.iter().any(|line| {
                line["params"]["configId"] == option && line["params"]["value"] == value
            }),
            "{option}"
        );
    }
    assert!(old.join("kept").exists());
    talk.end().await;
    desk.stop();
}

// What an independent reader tried of the switch.

/// The program of the app's own copy, as an installation leaves it.
fn own_copy(place: &Place, version: &str, text: &str) {
    let folder = place.coach().join("agents/claude").join(version);
    write_program(&folder.join("claude-agent-acp"), text);
}

/// With the app's own copy there, of the very release it was tested with, and another
/// `claude-agent-acp` somewhere on the rider's search path: the app's own is run.
#[tokio::test(flavor = "multi_thread")]
async fn the_app_s_own_copy_is_run_and_not_what_is_on_the_search_path() {
    let place = Place::new();
    let (own, riders) = (
        place.root.path().join("own"),
        place.root.path().join("riders"),
    );
    let agent = fake("claude-agent-acp");
    let python = PathBuf::from(format!("python3 '{}'", agent.display()));
    let found = logging(&riders, &python);
    write_program(&place.root.path().join("bin/claude-agent-acp"), &found);
    own_copy(&place, "1.2.0", &logging(&own, &python));
    let bytes = release(&stand_in());
    let server = Server::new(bytes.clone());
    let desk = place.agent(&server, &bytes);
    let mut talk = Talk::new(place.app(), &desk);
    assert_eq!(talk.answer().await, "Hello.");
    talk.end().await;
    desk.stop();
    let ran = |log: &Path| std::fs::read_to_string(log).unwrap_or_default();
    // Asked its version it may be; it is not to answer as the coach.
    let answered = |log: &Path| ran(log).lines().any(|line| line.starts_with("  |"));
    assert!(answered(&own), "own: {}", ran(&own));
    assert!(ran(&riders).is_empty(), "the rider's: {}", ran(&riders));
    assert_eq!(server.asked.load(Ordering::SeqCst), 0);
}

/// A `claude-agent-acp` on the search path that runs and that the app cannot use (an old one, one
/// that is set up otherwise): the rider can still have the app's own installed.
#[tokio::test(flavor = "multi_thread")]
async fn another_program_on_the_search_path_does_not_bar_the_installation() {
    let bytes = release(&stand_in());
    let server = Server::new(bytes.clone());
    let place = Place::new();
    // One whose start message shows a shell, as one that does not know the app's options would.
    let strange = format!(
        "#!/bin/sh\n[ \"$1\" = --version ] && {{ echo 0.1.0; exit 0; }}\n\
         sed 's/def init(self, tools=None/def init(self, tools=[\"Bash\"]/' '{}' > strange.py\n\
         mkdir -p ../golden && cp -R '{}' ../golden/\nexec python3 strange.py \"$@\"\n",
        fake("claude-agent-acp").display(),
        fake("../golden/acp").display(),
    );
    write_program(&place.root.path().join("bin/claude-agent-acp"), &strange);
    let desk = place.agent(&server, &bytes);
    let mut talk = Talk::new(place.app(), &desk);
    talk.say(ChatCommand::ListProviders);
    talk.card(CardStatus::Ready).await;
    talk.say(ChatCommand::Send {
        text: "Hi".to_owned(),
        at: None,
    });
    let (outcome, failures) = ended(&mut talk).await;
    assert_eq!(outcome, TurnOutcome::Failed);
    assert_eq!(failures[0].0, FailureKind::NotIsolated, "{failures:?}");
    let card = talk.card(CardStatus::Failed).await;
    talk.end().await;
    desk.stop();
    let labels: Vec<_> = card.offers.iter().map(|offer| &offer.label).collect();
    assert!(
        labels.iter().any(|label| label.starts_with("Install")),
        "{} {labels:?}",
        card.status_text
    );
}

/// The first hour: a message and a look fall due while the coach is being fetched, after that was
/// given up half-way, and while the rider signs in. Each message fails in words, nothing is lost,
/// and once he is signed in the look is made, once.
#[tokio::test(flavor = "multi_thread")]
async fn nothing_of_the_first_hour_fails_in_silence_or_costs_twice() {
    let bytes = release(&stand_in());
    let server = Server::new(bytes.clone());
    let place = Place::new();
    let app = place.app();
    app.fill_with_demo().await.unwrap();
    let desk = place.agent(&server, &bytes);
    let mut talk = Talk::new(app, &desk);
    let today = talk.app.day_now();
    let from = today.saturating_sub(jiff::Span::new().days(60));
    let rides = talk.app.rides_between(from, today).await.unwrap();
    let ride = rides.last().unwrap().id;
    let try_both = async |talk: &mut Talk, text: &str, kind: FailureKind| {
        talk.say(ChatCommand::LookAgain { ride });
        assert_eq!(looked(&talk.app, ride).await, LookWord::Failed, "{text}");
        talk.say(ChatCommand::Send {
            text: text.to_owned(),
            at: None,
        });
        let (outcome, failures) = ended(talk).await;
        assert_eq!(outcome, TurnOutcome::Failed, "{text}");
        assert_eq!(failures.len(), 1, "{text}");
        assert_eq!(failures[0].0, kind, "{text}");
        assert!(!failures[0].1.is_empty());
    };
    place.sign_out();
    talk.say(ChatCommand::ListProviders);
    let card = talk.card(CardStatus::NotInstalled).await;

    server.gate.store(false, Ordering::SeqCst);
    talk.press(&card);
    talk.card(CardStatus::Downloading).await;
    try_both(&mut talk, "While it is fetched.", FailureKind::NotInstalled).await;
    talk.say(ChatCommand::CancelInstall);
    let card = talk.card(CardStatus::NotInstalled).await;
    try_both(&mut talk, "After that.", FailureKind::NotInstalled).await;
    assert_eq!(label(&card), "Install");

    server.gate.store(true, Ordering::SeqCst);
    talk.press(&card);
    let card = talk.card(CardStatus::SignIn).await;
    try_both(&mut talk, "Before the sign-in.", FailureKind::NotLoggedIn).await;
    talk.press(&card);
    talk.card(CardStatus::SigningIn).await;
    try_both(&mut talk, "During it.", FailureKind::NotLoggedIn).await;
    talk.say(ChatCommand::CancelSignIn);
    let card = talk.card(CardStatus::SignIn).await;
    talk.press(&card);
    talk.card(CardStatus::SigningIn).await;
    place.browser("");
    talk.card(CardStatus::Ready).await;

    let until = Instant::now() + LONG;
    while looked(&talk.app, ride).await != LookWord::Ready {
        assert!(Instant::now() < until, "the look is not made");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    // Once, also a while later.
    tokio::time::sleep(Duration::from_secs(2)).await;
    let received = std::fs::read_to_string(place.work().join("received.jsonl")).unwrap();
    let prompts = received
        .lines()
        .filter(|line| line.contains("session/prompt"));
    assert_eq!(prompts.count(), 1);
    talk.end().await;
    desk.stop();
}

/// The app is closed while the rider signs in: the program of the sign-in ends, and the next
/// start finds the coach there, signed out, with its "Sign in".
#[tokio::test(flavor = "multi_thread")]
async fn an_app_closed_during_the_sign_in_starts_where_it_was() {
    let place = Place::new();
    let desk = place.riders_agent(&stand_in());
    place.sign_out();
    place.write("login-child", "");
    let mut talk = Talk::new(place.app(), &desk);
    talk.say(ChatCommand::ListProviders);
    let card = talk.card(CardStatus::SignIn).await;
    talk.press(&card);
    talk.card(CardStatus::SigningIn).await;
    let pids = place.work().join("pids.txt");
    let until = Instant::now() + LONG;
    while !pids.exists() {
        assert!(Instant::now() < until, "the sign-in does not start");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let pid = std::fs::read_to_string(&pids).unwrap();
    talk.end().await;
    desk.stop();
    let until = Instant::now() + LONG;
    while !pid.lines().all(has_ended) {
        assert!(Instant::now() < until, "the sign-in goes on");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let desk = place.riders_agent(&stand_in());
    let mut talk = Talk::new(place.app(), &desk);
    talk.say(ChatCommand::ListProviders);
    let card = talk.card(CardStatus::SignIn).await;
    assert_eq!(label(&card), "Sign in");
    talk.end().await;
    desk.stop();
}

/// Runs `then` with what it is told as the agent kept beside `log`.
fn listening(log: &Path, then: &Path) -> PathBuf {
    let script = log.with_extension("sh");
    let text = format!(
        "#!/bin/sh\n[ $# = 0 ] || exec {1} \"$@\"\ntee -a '{0}' | {1}\n",
        log.with_extension("in").display(),
        then.display()
    );
    write_program(&script, &text);
    script
}

/// The app's own is installed while the one that was found is in the middle of an answer. The answer is let
/// end, and the next thing goes to the app's own.
#[tokio::test(flavor = "multi_thread")]
async fn the_app_s_own_takes_over_from_a_found_one_once_the_answer_has_ended() {
    let place = Place::new();
    let (own, riders) = (
        place.root.path().join("own"),
        place.root.path().join("riders"),
    );
    let agent = fake("claude-agent-acp");
    let python = PathBuf::from(format!("python3 '{}'", agent.display()));
    let found = logging(&riders, &listening(&riders, &python));
    write_program(&place.root.path().join("bin/claude-agent-acp"), &found);
    let bytes = release(&logging(&own, &listening(&own, &python)));
    let server = Server::new(bytes.clone());
    let desk = place.agent(&server, &bytes);
    let mut talk = Talk::new(place.app(), &desk);
    talk.say(ChatCommand::ListProviders);
    let card = talk.card(CardStatus::Ready).await;
    assert!(card.origin_text.is_some(), "{card:?}");

    talk.say(ChatCommand::Send {
        text: "fake:endless".to_owned(),
        at: None,
    });
    while !matches!(talk.next().await, ChatEvent::Text { .. }) {}
    // What it was told, as the agent.
    let told = |log: &Path| std::fs::read_to_string(log.with_extension("in")).unwrap_or_default();
    assert!(told(&riders).contains("fake:endless"), "{}", told(&riders));
    assert_eq!(told(&own), "");

    talk.say(ChatCommand::Install {
        id: "claude".to_owned(),
    });
    let card = talk.card_that(|card| card.origin_text.is_none()).await;
    assert_ne!(card.status, CardStatus::Downloading, "{card:?}");
    // It goes on.
    let mut more = 0;
    while more < 5 {
        match talk.next().await {
            ChatEvent::Text { .. } => more += 1,
            ChatEvent::TurnEnded { outcome, .. } => panic!("cut: {outcome:?}"),
            _ => {}
        }
    }
    talk.say(ChatCommand::Cancel);
    assert_eq!(ended(&mut talk).await.0, TurnOutcome::Cancelled);

    assert_eq!(talk.answer().await, "Hello.");
    talk.end().await;
    desk.stop();
    assert!(!told(&riders).contains("fake:hello"), "{}", told(&riders));
    assert!(told(&own).contains("fake:hello"), "{}", told(&own));
}

// What a second reader tried of the order of the programs.

/// `claude-agent-acp` as a program that is found, with lines of a shell before the stand-in is
/// run, which see its arguments.
fn put_on_the_search_path(place: &Place, before: &str) {
    let text = format!(
        "#!/bin/sh\n[ \"$1\" = --version ] && {{ echo 7.0.1; exit 0; }}\n{before}\nexec python3 '{}' \"$@\"\n",
        fake("claude-agent-acp").display()
    );
    write_program(&place.root.path().join("bin/claude-agent-acp"), &text);
}

/// The app's own copy is there and is damaged, in each of the ways a file can be, and another
/// program is on the search path: the card says that the app's own does not run and offers to
/// install it again. Nothing else answers in its place unsaid.
#[tokio::test(flavor = "multi_thread")]
async fn a_damaged_copy_of_the_app_s_is_not_passed_over_in_silence() {
    use std::os::unix::fs::PermissionsExt as _;
    let bytes = release(&stand_in());
    let server = Server::new(bytes.clone());
    let mut wrong = Vec::new();
    for damage in [
        "empty",
        "cut short",
        "not to be run",
        "says nothing",
        "hangs",
    ] {
        let place = Place::new();
        put_on_the_search_path(&place, "");
        let text = match damage {
            "empty" => String::new(),
            "cut short" => "#!/bin/sh\nif [ \"$1\" = --ver".to_owned(),
            "says nothing" => "#!/bin/sh\nexit 0\n".to_owned(),
            "hangs" => "#!/bin/sh\nexec sleep 600\n".to_owned(),
            _ => stand_in(),
        };
        own_copy(&place, "1.2.0", &text);
        if damage == "not to be run" {
            let program = place.coach().join("agents/claude/1.2.0/claude-agent-acp");
            std::fs::set_permissions(program, std::fs::Permissions::from_mode(0o644)).unwrap();
        }
        let installer = place.installer().with_limits(LONG, Duration::from_secs(3));
        let agent = Agent::new(entry(&server, &bytes), installer, place.coach());
        let desk = Desk::new(vec![Arc::new(agent)]);
        let mut talk = Talk::new(place.app(), &desk);
        talk.say(ChatCommand::ListProviders);
        let card = talk
            .card_that(|card| card.status != CardStatus::Checking)
            .await;
        talk.end().await;
        desk.stop();
        if card.status != CardStatus::DoesNotRun || label(&card) != "Install" {
            let labels: Vec<_> = card.offers.iter().map(|one| &one.label).collect();
            wrong.push(format!(
                "{damage}: {:?}, {:?}, {:?}, {labels:?}",
                card.status, card.status_text, card.origin_text
            ));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// A system on which the app's own once ran and no longer does (a loader that was taken away):
/// installing it again fails, and the one that was found is the coach's then. So nobody is
/// locked out if a damaged copy goes before a found program.
#[tokio::test(flavor = "multi_thread")]
async fn a_copy_that_cannot_be_cured_makes_way_for_a_found_one() {
    let bytes = release("#!/bin/sh\nexit 1\n");
    let server = Server::new(bytes.clone());
    let place = Place::new();
    own_copy(&place, "1.2.0", "#!/bin/sh\nexit 1\n");
    let desk = place.agent(&server, &bytes);
    let mut talk = Talk::new(place.app(), &desk);
    talk.say(ChatCommand::ListProviders);
    let card = talk.card(CardStatus::DoesNotRun).await;
    assert_eq!(label(&card), "Install");
    put_on_the_search_path(&place, "");
    talk.press(&card);
    talk.card(CardStatus::Downloading).await;
    let card = talk
        .card_that(|card| !matches!(card.status, CardStatus::Downloading | CardStatus::Checking))
        .await;
    assert!(place.left().is_empty(), "{:?}", place.left());
    // It says that the app's own does not run here, and looks again.
    if card.status != CardStatus::Ready {
        assert_eq!(label(&card), "Look again", "{card:?}");
        talk.say(ChatCommand::CheckStatus);
    }
    let card = talk.card(CardStatus::Ready).await;
    assert!(card.origin_text.is_some(), "{card:?}");
    talk.end().await;
    desk.stop();
}

/// Waits until a file is there.
async fn comes_to_be(file: &Path) {
    let until = Instant::now() + LONG;
    while !file.exists() {
        assert!(Instant::now() < until, "{} does not come", file.display());
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

/// When the found program says at last how it stands.
#[derive(Clone, Copy, PartialEq)]
enum LateWord {
    /// The rider looks again and installs, and it says so once the app's own is there.
    AfterTheInstallation,
    /// The installation ends within an answer, and it says so before that answer ends.
    WithinTheAnswer,
    /// The same, and it says so after the answer has ended.
    AfterTheAnswer,
}

/// A found program that is slow to say how it stands, and the app's own installed meanwhile: the
/// card of the app's own once the found one has said that nobody is signed in.
async fn a_late_word_of_the_found_one(late: LateWord) -> ProviderCard {
    let bytes = release(&stand_in());
    let server = Server::new(bytes.clone());
    let place = Place::new();
    let file = |name: &str| place.root.path().join(name);
    // Once there is a file `slow`, it waits for a file `go` before it says how it stands.
    put_on_the_search_path(
        &place,
        &format!(
            "if [ \"$2 $3\" = 'auth status' ] && [ -e '{0}/slow' ]; then\n\
             touch '{0}/asked'\nwhile [ ! -e '{0}/go' ]; do sleep 0.02; done\n\
             echo '{{\"loggedIn\": false}}'; touch '{0}/said'; exit 1\nfi",
            place.root.path().display()
        ),
    );
    let desk = place.agent(&server, &bytes);
    let mut talk = Talk::new(place.app(), &desk);
    talk.say(ChatCommand::ListProviders);
    let card = talk.card(CardStatus::Ready).await;
    assert!(card.origin_text.is_some(), "{card:?}");

    std::fs::write(file("slow"), "").unwrap();
    let install = ChatCommand::Install {
        id: "claude".to_owned(),
    };
    if late == LateWord::AfterTheInstallation {
        talk.say(ChatCommand::CheckStatus);
        comes_to_be(&file("asked")).await;
        talk.say(install);
        talk.card_that(|card| card.origin_text.is_none() && card.status == CardStatus::Ready)
            .await;
    } else {
        talk.say(ChatCommand::Send {
            text: "fake:endless".to_owned(),
            at: None,
        });
        while !matches!(talk.next().await, ChatEvent::Text { .. }) {}
        talk.say(install);
        talk.card_that(|card| card.origin_text.is_none()).await;
        comes_to_be(&file("asked")).await;
        if late == LateWord::WithinTheAnswer {
            std::fs::write(file("go"), "").unwrap();
            talk.card(CardStatus::SignIn).await;
        }
        talk.say(ChatCommand::Cancel);
        ended(&mut talk).await;
    }
    std::fs::write(file("go"), "").unwrap();
    comes_to_be(&file("said")).await;
    let card = talk.card_after_a_while().await;
    talk.end().await;
    desk.stop();
    card
}

impl Talk {
    /// The card once there was time for all that follows.
    async fn card_after_a_while(&mut self) -> ProviderCard {
        let end = tokio::time::Instant::now() + Duration::from_secs(4);
        while let Ok(event) = tokio::time::timeout_at(end, self.events.recv()).await {
            if let Some(ChatEvent::Providers(cards)) = event {
                self.cards = Some(cards);
            }
        }
        self.card_that(|_| true).await
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn what_a_found_one_says_within_its_last_answer_is_forgotten_with_it() {
    let card = a_late_word_of_the_found_one(LateWord::WithinTheAnswer).await;
    assert_eq!(card.status, CardStatus::Ready, "{card:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn what_a_found_one_says_after_an_installation_is_not_said_of_the_app_s_own() {
    let card = a_late_word_of_the_found_one(LateWord::AfterTheInstallation).await;
    assert_eq!(card.status, CardStatus::Ready, "{card:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn what_a_found_one_says_after_its_last_answer_is_not_said_of_the_app_s_own() {
    let card = a_late_word_of_the_found_one(LateWord::AfterTheAnswer).await;
    assert_eq!(card.status, CardStatus::Ready, "{card:?}");
}

/// The found program fails the safety check in an answer that outlasts the installation: that is
/// not said of the app's own.
#[tokio::test(flavor = "multi_thread")]
async fn a_check_that_a_found_one_fails_is_not_said_of_the_app_s_own() {
    let bytes = release(&stand_in());
    let server = Server::new(bytes.clone());
    let place = Place::new();
    let go = place.root.path().join("go");
    let strange = format!(
        "#!/bin/sh\n[ \"$1\" = --version ] && {{ echo 0.1.0; exit 0; }}\n\
         sed -e 's/def init(self, tools=None/def init(self, tools=[\"Bash\"]/' \
         -e \"s|^    def do_hello(self):|&\\n        while not os.path.exists('{}'): time.sleep(0.02)|\" \
         '{}' > strange.py\n\
         mkdir -p ../golden && cp -R '{}' ../golden/\nexec python3 strange.py \"$@\"\n",
        go.display(),
        fake("claude-agent-acp").display(),
        fake("../golden/acp").display(),
    );
    write_program(&place.root.path().join("bin/claude-agent-acp"), &strange);
    let desk = place.agent(&server, &bytes);
    let mut talk = Talk::new(place.app(), &desk);
    talk.say(ChatCommand::ListProviders);
    talk.card(CardStatus::Ready).await;
    talk.say(ChatCommand::Send {
        text: "Hi".to_owned(),
        at: None,
    });
    while !matches!(
        talk.next().await,
        ChatEvent::Working {
            working: Some(_),
            ..
        }
    ) {}
    talk.say(ChatCommand::Install {
        id: "claude".to_owned(),
    });
    talk.card_that(|card| card.origin_text.is_none()).await;
    std::fs::write(&go, "").unwrap();
    let (_, failures) = ended(&mut talk).await;
    assert_eq!(failures[0].0, FailureKind::NotIsolated, "{failures:?}");
    let card = talk.card_after_a_while().await;
    talk.end().await;
    desk.stop();
    assert_eq!(card.status, CardStatus::Ready, "{card:?}");
}

/// The app's own could not be fetched, and the found one only wants a sign-in: he can still sign
/// in to that one.
#[tokio::test(flavor = "multi_thread")]
async fn a_download_that_fails_leaves_the_sign_in_of_a_found_one() {
    let bytes = release(&stand_in());
    let server = Server::new(bytes.clone());
    server.status.store(500, Ordering::SeqCst);
    let place = Place::new();
    place.sign_out();
    put_on_the_search_path(&place, "");
    let desk = place.agent(&server, &bytes);
    let mut talk = Talk::new(place.app(), &desk);
    talk.say(ChatCommand::ListProviders);
    let card = talk.card(CardStatus::SignIn).await;
    assert!(card.origin_text.is_some(), "{card:?}");
    talk.say(ChatCommand::Install {
        id: "claude".to_owned(),
    });
    talk.card(CardStatus::Failed).await;
    // Nor does opening the page again bring it back.
    talk.say(ChatCommand::ListProviders);
    talk.cards = None;
    let card = talk.card(CardStatus::Failed).await;
    talk.end().await;
    desk.stop();
    let ways: Vec<String> = card
        .offers
        .iter()
        .map(|offer| format!("{}: {:?}", offer.label, offer.command))
        .collect();
    assert!(
        ways.iter()
            .any(|way| way.contains("sign_in") || way.contains("check_status")),
        "{:?} {ways:?}",
        card.status_text
    );
}

/// A found program is given exactly what the app's own is given, at every start of it: the same
/// arguments, the same folder and the same environment, by name and by value.
#[tokio::test(flavor = "multi_thread")]
async fn a_found_program_is_given_what_the_app_s_own_is_given() {
    let mut given = Vec::new();
    for is_found in [true, false] {
        let place = Place::new();
        let bytes = release(&stand_in());
        let server = Server::new(bytes.clone());
        let root = place.root.path().display().to_string();
        let text = format!(
            "#!/bin/sh\n{{ echo \"called $*\"; env | grep -v '^_=' | sort; }} >> '{root}/given'\n\
             [ \"$1\" = --version ] && {{ echo 1.2.0; exit 0; }}\nexec python3 '{}' \"$@\"\n",
            fake("claude-agent-acp").display()
        );
        if is_found {
            write_program(&place.root.path().join("bin/claude-agent-acp"), &text);
        } else {
            own_copy(&place, "1.2.0", &text);
        }
        place.sign_out();
        let desk = place.agent(&server, &bytes);
        let mut talk = Talk::new(place.app(), &desk);
        talk.say(ChatCommand::ListProviders);
        let card = talk.card(CardStatus::SignIn).await;
        assert_eq!(card.origin_text.is_some(), is_found);
        talk.say(ChatCommand::SignIn);
        talk.card(CardStatus::SigningIn).await;
        place.browser("");
        talk.card(CardStatus::Ready).await;
        assert_eq!(talk.answer().await, "Hello.");
        talk.say(ChatCommand::SignOut);
        talk.card(CardStatus::SignIn).await;
        talk.end().await;
        desk.stop();
        let said = std::fs::read_to_string(place.root.path().join("given")).unwrap();
        let said = said.replace(&root, "ROOT");
        // Each start once, whatever their order and number.
        let mut starts: Vec<String> = said.split("called ").skip(1).map(str::to_owned).collect();
        starts.sort();
        starts.dedup();
        given.push(starts);
    }
    for start in &given[0] {
        let wanted = "CLAUDE_CONFIG_DIR=ROOT/coach/agents/claude/settings";
        assert!(start.contains(wanted), "{start}");
        assert!(!start.contains("CLAUDE_CODE_EXECUTABLE"), "{start}");
    }
    let first = |starts: &[String]| -> Vec<String> {
        let first = starts
            .iter()
            .map(|one| one.lines().next().unwrap_or_default());
        first.map(str::to_owned).collect()
    };
    assert_eq!(first(&given[0]), first(&given[1]));
    for asked in ["--cli auth login", "--cli auth logout", "--cli auth status"] {
        assert!(first(&given[0]).iter().any(|one| one.starts_with(asked)));
    }
    assert!(given[0] == given[1], "{given:#?}");
}

/// The same where the copy that no longer runs is of an earlier version, which the
/// installation that fails would otherwise leave standing.
#[tokio::test(flavor = "multi_thread")]
async fn an_old_copy_that_does_not_run_does_not_lock_anybody_out() {
    let bytes = release("#!/bin/sh\nexit 1\n");
    let server = Server::new(bytes.clone());
    let place = Place::new();
    own_copy(&place, "1.1.0", "#!/bin/sh\nexit 1\n");
    put_on_the_search_path(&place, "");
    let desk = place.agent(&server, &bytes);
    let mut talk = Talk::new(place.app(), &desk);
    talk.say(ChatCommand::ListProviders);
    let card = talk.card(CardStatus::DoesNotRun).await;
    assert_eq!(label(&card), "Install");
    talk.press(&card);
    talk.card(CardStatus::Downloading).await;
    let card = talk
        .card_that(|card| !matches!(card.status, CardStatus::Downloading | CardStatus::Checking))
        .await;
    assert!(place.left().is_empty(), "{:?}", place.left());
    if card.status != CardStatus::Ready {
        talk.say(ChatCommand::CheckStatus);
    }
    let card = talk.card(CardStatus::Ready).await;
    assert!(card.origin_text.is_some(), "{card:?}");
    talk.end().await;
    desk.stop();
}

/// A provider that the rider's key pays, by its name.
struct Keyed;

impl Provider for Keyed {
    fn id(&self) -> &str {
        "api-test"
    }

    fn name(&self) -> &str {
        "A key"
    }

    fn note(&self) -> &str {
        "Nothing leaves this computer."
    }

    fn link(&self) -> &str {
        "https://example.invalid/key"
    }

    fn look(&self) -> Presence {
        Presence::Present {
            program: None,
            version: None,
            is_found: false,
        }
    }

    fn backend(&self, _server: Endpoint, _program: Option<&Path>) -> Box<dyn ChatBackend> {
        Box::new(ScriptedBackend::new())
    }
}

/// The line under the look's setting is the chosen provider's.
#[tokio::test(flavor = "multi_thread")]
async fn the_setting_of_the_look_says_who_pays() {
    let place = Place::new();
    put_on_the_search_path(&place, "");
    let built_in = builtin_agents().unwrap().remove(0);
    let claude = Agent::new(built_in, place.installer(), place.coach());
    let desk = Desk::new(vec![Arc::new(claude) as Arc<dyn Provider>, Arc::new(Keyed)]);
    let mut talk = Talk::new(place.app(), &desk);
    let help = |talk: &Talk| {
        let settings = talk.app.settings().latest();
        let mut items = settings.items.iter();
        let look = items.find(|item| item.key == "coach.looks_at_rides");
        look.unwrap().help.clone()
    };
    talk.say(ChatCommand::ListProviders);
    talk.card(CardStatus::Ready).await;
    assert_eq!(help(&talk), "Uses your Claude subscription.");
    let select = |id: &str| ChatCommand::SelectProvider { id: id.to_owned() };
    talk.say(select("api-test"));
    talk.card_that(|card| card.id == "api-test").await;
    assert_eq!(help(&talk), "Billed to your API key.");
    talk.say(select("claude"));
    talk.card_that(|card| card.id == "claude").await;
    assert_eq!(help(&talk), "Uses your Claude subscription.");
    talk.end().await;
    desk.stop();
}
