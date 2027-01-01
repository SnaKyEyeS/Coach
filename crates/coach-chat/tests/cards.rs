//! The providers' cards as a client of the chat sees them: each status reached and left by
//! the commands. The agent is a stand-in (`fake/claude-agent-acp`) that is installed from a
//! server this test runs on this computer; Claude Code is `fake/claude`. No real agent,
//! download or account.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use coach_app_core::{App, DataDir, DeviceSource, Options};
use coach_chat::{
    Agent, AgentEntry, CardStatus, Chat, ChatBackend, ChatCommand, ChatEvent, ClaudeCode, Desk,
    Installer, Presence, Provider, ProviderCard, ProviderCards, ScriptedBackend, Status, TurnEvent,
    TurnOutcome, Usage, builtin_agents,
};
use coach_core::model::Speaker;
use coach_mcp::Endpoint;
use flate2::Compression;
use flate2::write::GzEncoder;
use sha2::{Digest, Sha256};
use tempfile::TempDir;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::time::timeout;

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

    /// Where the stand-ins run: Claude Code, and the app's agent.
    fn workspaces(&self) -> [PathBuf; 2] {
        ["workspace", "agents/claude/work"].map(|folder| self.coach().join(folder))
    }

    fn sign_out(&self) {
        for workspace in self.workspaces() {
            std::fs::create_dir_all(&workspace).unwrap();
            std::fs::write(workspace.join("signed-out"), "").unwrap();
        }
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

    /// The installed Claude Code, which is `program`.
    fn claude_code(&self, program: PathBuf) -> ClaudeCode {
        let entry = builtin_agents().unwrap().remove(0);
        ClaudeCode::new(entry, self.coach())
            .with_program(program)
            .with_secret_directory(self.root.path())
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
    talk.say(ChatCommand::SignInCode {
        code: "right-code".to_owned(),
    });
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
async fn the_installed_claude_code_is_ready_signed_out_or_missing() {
    let place = Place::new();
    let desk = Desk::new(vec![Arc::new(place.claude_code(fake("claude")))]);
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
    talk.say(ChatCommand::SignInCode {
        code: "wrong-code".to_owned(),
    });
    let card = talk
        .card_that(|card| card.status_text == "Signing in did not work.")
        .await;
    assert_eq!(
        (card.status, label(&card)),
        (CardStatus::SignIn, "Try again")
    );
    talk.press(&card);
    talk.card(CardStatus::SigningIn).await;
    talk.say(ChatCommand::SignInCode {
        code: "right-code".to_owned(),
    });
    talk.card(CardStatus::Ready).await;
    talk.end().await;
    desk.stop();

    // The app has nothing to fetch for it: the link, and another look.
    let desk = Desk::new(vec![Arc::new(
        place.claude_code(place.root.path().join("nothing")),
    )]);
    let mut talk = Talk::new(place.app(), &desk);
    talk.say(ChatCommand::ListProviders);
    let card = talk.card(CardStatus::NotInstalled).await;
    assert_eq!(card.status_text, "Claude Code is not installed.");
    assert_eq!(label(&card), "Look again");
    assert!(card.link.is_some());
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
            Arc::new(place.claude_code(fake("claude"))) as Arc<dyn Provider>,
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
        Arc::new(place.claude_code(fake("claude"))) as Arc<dyn Provider>,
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
    let program = place.root.path().join("claude");
    let text = format!(
        "#!/bin/sh\ncase \"$1\" in --version | auth) exec '{}' \"$@\" ;; esac\nexec sleep 600\n",
        fake("claude").display()
    );
    executable(&program, &text);
    let desk = Desk::new(vec![
        Arc::new(place.claude_code(program)) as Arc<dyn Provider>,
        ready_other(),
    ]);
    let mut talk = Talk::new(place.app(), &desk);
    talk.say(ChatCommand::ListProviders);
    talk.card(CardStatus::Ready).await;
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

/// A program that is installed, of this text.
fn executable(path: &Path, text: &str) {
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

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
    /// A desk with Claude's agent as the rider has it himself: `program`, in the search path.
    fn riders_agent(&self, program: &str) -> Desk {
        executable(&self.root.path().join("bin/claude-agent-acp"), program);
        let built_in = builtin_agents().unwrap().remove(0);
        let installer = self.installer().with_limits(LONG, Duration::from_secs(30));
        let agent = Agent::new(built_in, installer, self.coach());
        Desk::new(vec![Arc::new(agent)])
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
    talk.say(ChatCommand::SignInCode {
        code: "right-code".to_owned(),
    });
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

#[tokio::test(flavor = "multi_thread")]
async fn the_rider_s_own_claude_code_is_not_given_the_app_s_folder() {
    let place = Place::new();
    let log = place.root.path().join("log");
    let program = place.root.path().join("bin/claude");
    executable(&program, &logging(&log, &fake("claude")));
    let desk = Desk::new(vec![Arc::new(place.claude_code(program))]);
    let mut talk = Talk::new(place.app(), &desk);
    talk.say(ChatCommand::ListProviders);
    talk.card(CardStatus::Ready).await;
    assert_eq!(talk.answer().await, "Hello.");
    talk.end().await;
    desk.stop();

    // Whatever this computer's own variable says goes on to it, and nothing of the app's.
    let riders = std::env::var("CLAUDE_CONFIG_DIR").unwrap_or_default();
    let said = std::fs::read_to_string(&log).unwrap();
    assert!(!said.is_empty());
    for line in said.lines() {
        assert!(line.contains(&format!("|{riders}|")), "{line}");
    }
    assert!(!place.coach().join("agents/claude/settings").exists());
}
