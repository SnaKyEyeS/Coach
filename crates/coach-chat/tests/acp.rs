//! The backend for agents of the Agent Client Protocol against an agent that is a script
//! (`tests/fake/acp-agent`): no model, no account, no network but the app's own server.
//!
//! # What answers to the tests of the Claude Code backend
//!
//! | `tests/claude.rs` | Here |
//! |---|---|
//! | a turn is answered by a child that stays | the same name |
//! | the child is given nothing but our tools | the same name; no file holds the secret |
//! | a child that dies is reported and the next turn resumes | the same name |
//! | a silent child is stopped | the same name |
//! | garbage is passed over | the same name |
//! | a turn is cancelled and the child goes on | the same name; `however_a_cancelled_turn_ends…` |
//! | a child deaf to the interrupt is killed | the same name |
//! | a child with a shell is stopped before it answers | `another_s_tool_is_refused_and_shown`: decided otherwise, it is refused and not fatal |
//! | no login and no claude are told to the rider | `no_login_and_no_agent_are_told_to_the_rider` |
//! | a conversation that cannot be resumed goes on afresh | the same name |
//! | another conversation has another child | the same name |
//! | what the service refuses is told in words with what to do | the same name; without the long wait before another try, which the protocol does not tell |
//! | a turn without end is ended and noise is no sign of life | the same name |
//! | a turn has an end well before two hours | the same name |
//! | a child made ready is told nothing until a message is sent | the same name |
//! | another conversation takes the place of the child that waits | the same name |
//! | a child that waited for a lost session goes on afresh | the same name |
//! | the rider's model is the one run; his effort is told; an effort that is not known | wait for the agents' own settings (P2) |
//! | the rider signs in without a terminal; a sign-in is given up | wait for the agents' own sign-in (P2) |
//!
//! | `tests/real_failures.rs` | Here |
//! |---|---|
//! | not installed; not signed in | `no_login_and_no_agent_are_told_to_the_rider` |
//! | 401, 403, billing, 429, 529, 404, garbage of the service | `what_the_service_refuses…`, with the protocol's codes or in words; an agent's own words wait for P2 |
//! | the service is silent | `a_silent_child_is_stopped` |
//! | killed in the middle of an answer | `one_killed_from_outside_is_reported` |
//! | our server refuses | an agent without HTTP is refused (`one_that_cannot_use_our_tools…`); one that is turned away does not say so by the protocol: P2 |
//!
//! # What holds the rules of `src/acp/mod.rs`
//!
//! | Rule | Test |
//! |---|---|
//! | 1 one owner | `a_child_made_ready…`, `many_orders_at_once_start_one_child` |
//! | 2 what hears never waits | `an_open_request_holds_nothing_up` |
//! | 3 one queue | `everything_said_before_the_end_is_heard` |
//! | 4 what waits is short | `one_that_floods_has_to_wait`, `read::one_that_asks_and_does_not_read_has_to_wait`, `cures::one_that_asks_and_never_reads_is_ended`; `connection::tests` |
//! | 5 everything at once | `a_turn_that_nobody_reads_is_cancelled_all_the_same`, `read::one_that_dies_is_noticed_though_its_own_child_lives`, the limits |
//! | 6 a request is answered once, in its turn | `a_cancel_answers_an_open_request`, `a_request_after_the_turn_is_answered`, `one_that_is_withdrawn_is_answered`, `read::leave_is_not_given_in_a_session_that_the_app_did_not_open`, `cures::leave_that_waits_is_refused_when_its_call_turns_out_to_be_another` |
//! | 7 a cancelled turn is waited for | `however_a_cancelled_turn_ends…`, `a_cancel_at_the_very_end…`, `a_turn_cancelled_before_the_child_is_ready…` |
//! | 8 a child ends with all it started | `nothing_is_left_of_a_child` |
//!
//! Whose tool a call is of: `updates::tests` in the crate, each case by itself, and in `read` and
//! `cures` with the script.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use coach_app_core::proposals::ProposalCard;
use coach_app_core::{App, DataDir, DeviceSource, Options};
use coach_chat::{
    AcpBackend, AcpConfig, ChatBackend, FailureKind, Permission, Profile, Remedy, Said, Start,
    Status, Turn, TurnEvent,
};
use coach_mcp::{Endpoint, ServeOptions};
use serde_json::{Value, json};
use tempfile::TempDir;
use tokio::sync::oneshot;

/// What goes beyond that in the cures of what he found.
#[path = "acp/cures.rs"]
mod cures;
/// What an independent reader tried.
#[path = "acp/read.rs"]
mod read;

/// What he tried on the cures.
#[path = "acp/second_look.rs"]
mod second_look;

const SECRET: &str = "0123456789abcdef0123456789abcdef";
/// Longer than anything here takes on a busy computer.
const LONG: Duration = Duration::from_secs(60);

struct Bench {
    directory: TempDir,
    config: AcpConfig,
}

impl Bench {
    /// With an agent that starts in these ways.
    fn new(how: &[&str]) -> Self {
        let directory = tempfile::tempdir().unwrap();
        let server = Endpoint {
            url: "http://127.0.0.1:1/mcp".to_owned(),
            secret: SECRET.to_owned(),
        };
        let mut profile = Profile::new("Agent", &["no-such-agent"]);
        profile.arguments = how.iter().map(|&how| how.to_owned()).collect();
        let mut config = AcpConfig::new(profile, directory.path().join("workspace"), server);
        let agent = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fake/acp-agent");
        config.program = Some(agent);
        // Wide, for a busy computer: who tests a limit makes it narrow.
        config.silence_limit = Duration::from_secs(20);
        config.interrupt_limit = Duration::from_secs(20);
        Self { directory, config }
    }

    fn profile(&mut self) -> &mut Profile {
        Arc::get_mut(&mut self.config.profile).unwrap()
    }

    fn backend(&self) -> AcpBackend {
        AcpBackend::new(self.config.clone())
    }

    /// What the child wrote into its directory; empty if it did not.
    fn file(&self, name: &str) -> String {
        std::fs::read_to_string(self.config.workspace.join(name)).unwrap_or_default()
    }

    fn starts(&self) -> usize {
        self.file("starts.txt").lines().count()
    }

    /// The requests and notifications of this kind that the child was sent.
    fn received(&self, method: &str) -> Vec<Value> {
        self.file("received.jsonl")
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap())
            .filter(|message| message["method"] == method)
            .map(|message| message["params"].clone())
            .collect()
    }

    fn prompts(&self) -> Vec<String> {
        self.received("session/prompt")
            .iter()
            .map(|prompt| prompt["prompt"][0]["text"].as_str().unwrap().to_owned())
            .collect()
    }

    /// Until this holds of what the child wrote.
    async fn until(&self, what: &str, holds: impl Fn(&Self) -> bool) {
        let waiting = async {
            while !holds(self) {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        };
        tokio::time::timeout(LONG, waiting).await.expect(what);
    }

    /// Until none of the processes that the children were lives.
    async fn until_all_are_gone(&self) {
        let pids = self.file("pids.txt");
        assert!(!pids.is_empty());
        let lives = |pid: &str| {
            let pid = rustix::process::Pid::from_raw(pid.parse().unwrap()).unwrap();
            rustix::process::test_kill_process(pid).is_ok()
        };
        self.until("they end", |_| !pids.lines().any(lives)).await;
    }
}

async fn finish(mut turn: Turn) -> Vec<TurnEvent> {
    let mut events = Vec::new();
    let all = async {
        while let Some(event) = turn.events.recv().await {
            events.push(event);
        }
    };
    tokio::time::timeout(LONG, all)
        .await
        .expect("a turn never hangs");
    assert!(events.last().is_some_and(TurnEvent::is_last), "{events:?}");
    assert_eq!(events.iter().filter(|event| event.is_last()).count(), 1);
    events
}

/// Reads up to the first event that this holds of.
async fn until(turn: &mut Turn, holds: impl Fn(&TurnEvent) -> bool) {
    let waiting = async {
        loop {
            let event = turn.events.recv().await.expect("the turn goes on");
            assert!(!event.is_last(), "{event:?}");
            if holds(&event) {
                return;
            }
        }
    };
    tokio::time::timeout(LONG, waiting).await.expect("an event");
}

fn is_text(event: &TurnEvent) -> bool {
    matches!(event, TurnEvent::Text(_))
}

fn text(events: &[TurnEvent]) -> String {
    events
        .iter()
        .filter_map(|event| match event {
            TurnEvent::Text(text) => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

fn failure(events: &[TurnEvent]) -> Option<FailureKind> {
    match events.last() {
        Some(TurnEvent::Failed(failure)) => Some(failure.kind),
        _ => None,
    }
}

/// A message as the service gives it: what a child that remembers nothing needs too.
fn said(text: &str) -> Said {
    Said {
        text: text.to_owned(),
        if_forgotten: Some("FTP 210 W.".to_owned()),
    }
}

fn start(session: Option<&str>) -> Start {
    Start {
        session: session.map(str::to_owned),
        model: String::new(),
        effort: String::new(),
    }
}

fn session(name: &str) -> TurnEvent {
    TurnEvent::Session(name.to_owned())
}

fn started(call: &str, tool: &str) -> TurnEvent {
    TurnEvent::ToolStarted {
        call: call.to_owned(),
        tool: tool.to_owned(),
    }
}

fn finished(call: &str, tool: &str, failed: bool) -> TurnEvent {
    TurnEvent::ToolFinished {
        call: call.to_owned(),
        tool: tool.to_owned(),
        failed,
    }
}

/// The backend answers as if nothing had been.
async fn assert_usable(backend: &mut AcpBackend) {
    let events = finish(backend.send(said("again"))).await;
    assert_eq!(text(&events), "Hello.", "{events:?}");
    assert!(matches!(events.last(), Some(TurnEvent::Ended(_))));
}

// ---- As the Claude Code backend ----

#[tokio::test]
async fn a_turn_is_answered_by_a_child_that_stays() {
    let bench = Bench::new(&[]);
    let mut backend = bench.backend();
    backend.start(start(None));
    let events = finish(backend.send(said("Hi"))).await;
    assert_eq!(events[0], session("session-1"));
    assert_eq!(text(&events), "Hello.");
    assert!(matches!(events.last(), Some(TurnEvent::Ended(_))));

    let events = finish(backend.send(said("fake:tool"))).await;
    let expected = [
        session("session-1"),
        TurnEvent::Text("Looking.".to_owned()),
        started("t1", "get_calendar"),
        finished("t1", "get_calendar", false),
        TurnEvent::Text("Done.".to_owned()),
    ];
    assert_eq!(events[..5], expected);
    assert_eq!(bench.starts(), 1);

    // What it cannot remember is told once, with the first message.
    let prompts = bench.prompts();
    assert!(prompts[0].contains("FTP 210 W.") && prompts[0].contains("Hi"));
    assert!(!prompts[1].contains("FTP 210 W."));
    backend.shutdown().await;
    // It was let end by itself.
    assert_eq!(bench.file("ends.txt").lines().count(), 1);
    bench.until_all_are_gone().await;
}

/// Every file under a directory, as text.
fn files(directory: &Path) -> Vec<String> {
    let entries = std::fs::read_dir(directory).unwrap();
    entries
        .flat_map(|entry| {
            let path = entry.unwrap().path();
            if path.is_dir() {
                files(&path)
            } else {
                vec![String::from_utf8_lossy(&std::fs::read(path).unwrap()).into_owned()]
            }
        })
        .collect()
}

/// Whether a value offers nothing: no `true`, no number, no word.
fn is_nothing(value: &Value) -> bool {
    match value {
        Value::Null | Value::Bool(false) => true,
        Value::Array(items) => items.iter().all(is_nothing),
        Value::Object(fields) => fields.values().all(is_nothing),
        _ => false,
    }
}

#[tokio::test]
async fn the_child_is_given_nothing_but_our_tools() {
    let mut bench = Bench::new(&["its-argument"]);
    bench.profile().environment = vec![("OF_THE_PROFILE".to_owned(), "1".to_owned())];
    let own = json!({"vendor": {"tools": []}});
    bench.profile().session_meta = own.as_object().cloned();
    let mut backend = bench.backend();
    finish(backend.send(said("Hi"))).await;

    // No files, no terminal, nothing else either.
    let hello = &bench.received("initialize")[0];
    let offered = &hello["clientCapabilities"];
    assert!(is_nothing(offered), "{offered}");

    let begun = &bench.received("session/new")[0];
    let servers = begun["mcpServers"].as_array().unwrap();
    assert_eq!(servers.len(), 1);
    assert_eq!(servers[0]["type"], "http");
    assert_eq!(servers[0]["name"], "coach");
    assert_eq!(servers[0]["url"], bench.config.server.url);
    let headers = json!([{"name": "Authorization", "value": "Bearer"}]);
    assert_eq!(servers[0]["headers"], headers);
    assert_eq!(begun["cwd"], json!(bench.config.workspace));
    assert_eq!(begun["_meta"], own);
    assert_eq!(begun["systemPrompt"]["mode"], "override");
    let instructions = begun["systemPrompt"]["content"][0]["text"].as_str();
    assert!(
        instructions
            .unwrap()
            .contains("You are the rider's cycling coach")
    );

    // The secret is in no argument, no variable and no file: the script leaves it out of what
    // it writes, and that it had it is seen where it calls the server.
    assert_eq!(bench.file("args.txt"), "its-argument\n");
    for file in files(bench.directory.path()) {
        assert!(!file.contains(SECRET), "{file}");
    }

    // Its environment holds only what is passed on, and what the system adds.
    let known: BTreeSet<&str> = [
        "HOME",
        "PATH",
        "USER",
        "LOGNAME",
        "LANG",
        "XDG_RUNTIME_DIR",
        "XDG_CONFIG_HOME",
        "OF_THE_PROFILE",
        "LC_CTYPE",
        "PWD",
        "SHLVL",
        "OLDPWD",
        "_",
        "__CF_USER_TEXT_ENCODING",
    ]
    .into();
    let environment = bench.file("env.txt");
    assert!(environment.contains("OF_THE_PROFILE=1"));
    for line in environment.lines() {
        if let Some((key, _)) = line.split_once('=') {
            assert!(known.contains(key), "{key}");
        }
    }
}

#[tokio::test]
async fn a_child_that_dies_is_reported_and_the_next_turn_resumes() {
    // Between two lines, and in the middle of one.
    for word in ["fake:die", "fake:half-line"] {
        let bench = Bench::new(&[]);
        let mut backend = bench.backend();
        let events = finish(backend.send(said(word))).await;
        assert_eq!(text(&events), "Half an");
        assert_eq!(failure(&events), Some(FailureKind::Stopped));
        assert_usable(&mut backend).await;
        assert_eq!(bench.starts(), 2);
        assert_eq!(
            bench.received("session/resume")[0]["sessionId"],
            "session-1"
        );
        // It has not forgotten.
        assert!(!bench.prompts()[1].contains("FTP 210 W."));
    }
}

#[tokio::test]
async fn a_silent_child_is_stopped() {
    let mut bench = Bench::new(&[]);
    // The next one has to answer within that, too.
    bench.config.silence_limit = Duration::from_secs(3);
    let mut backend = bench.backend();
    let events = finish(backend.send(said("fake:silent"))).await;
    assert_eq!(failure(&events), Some(FailureKind::Stalled));
    assert_usable(&mut backend).await;
}

#[tokio::test]
async fn garbage_is_passed_over() {
    let bench = Bench::new(&[]);
    let mut backend = bench.backend();
    let events = finish(backend.send(said("fake:garbage"))).await;
    assert_eq!(text(&events), "still fine");
    assert!(matches!(events.last(), Some(TurnEvent::Ended(_))));
    assert_usable(&mut backend).await;
    assert_eq!(bench.starts(), 1);
    // And not answered: of what the child was sent only one line is an error, for the
    // request that nobody knows.
    let received = bench.file("received.jsonl");
    let errors: Vec<Value> = received
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .filter(|line: &Value| !line["error"].is_null())
        .collect();
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert_eq!(errors[0]["error"]["code"], -32601);
}

#[tokio::test]
async fn a_turn_is_cancelled_and_the_child_goes_on() {
    let bench = Bench::new(&[]);
    let mut backend = bench.backend();
    let mut turn = backend.send(said("fake:wait"));
    until(&mut turn, is_text).await;
    turn.cancel.cancel();
    assert_eq!(finish(turn).await, [TurnEvent::Cancelled]);
    assert_usable(&mut backend).await;
    assert_eq!(bench.starts(), 1);
}

#[tokio::test]
async fn a_child_deaf_to_the_interrupt_is_killed() {
    let mut bench = Bench::new(&[]);
    bench.config.interrupt_limit = Duration::from_millis(300);
    let mut backend = bench.backend();
    let mut turn = backend.send(said("fake:silent"));
    until(&mut turn, is_text).await;
    turn.cancel.cancel();
    assert_eq!(finish(turn).await, [TurnEvent::Cancelled]);
    assert_usable(&mut backend).await;
    assert_eq!(bench.starts(), 2);
}

#[tokio::test]
async fn another_s_tool_is_refused_and_shown() {
    let bench = Bench::new(&[]);
    let mut backend = bench.backend();
    let events = finish(backend.send(said("fake:shell"))).await;
    let expected = [
        session("session-1"),
        started("s1", "Bash"),
        TurnEvent::Text("reject_once".to_owned()),
        finished("s1", "Bash", true),
    ];
    assert_eq!(events[..4], expected);
    assert!(matches!(events.last(), Some(TurnEvent::Ended(_))));
    assert_eq!(bench.starts(), 1);
}

#[tokio::test]
async fn no_login_and_no_agent_are_told_to_the_rider() {
    let bench = Bench::new(&[]);
    let mut backend = bench.backend();
    let events = finish(backend.send(said("fake:logged-out"))).await;
    assert_eq!(failure(&events), Some(FailureKind::NotLoggedIn));
    let version = "acp-agent 9.9.9".to_owned();
    assert_eq!(backend.status().await, Status::Ready { version });

    // One that says so before there is a session.
    let bench = Bench::new(&["signed-out"]);
    let mut backend = bench.backend();
    backend.start(start(Some("earlier")));
    let events = finish(backend.send(said("Hi"))).await;
    assert_eq!(failure(&events), Some(FailureKind::NotLoggedIn));
    // The conversation is not given up for that.
    assert!(bench.received("session/new").is_empty());

    let kind = |status| match status {
        Status::Unavailable(failure) => Some(failure.kind),
        Status::Ready { .. } => None,
    };
    let mut config = bench.config.clone();
    for program in [Some(bench.directory.path().join("no-such-agent")), None] {
        config.program = program;
        let mut backend = AcpBackend::new(config.clone());
        assert_eq!(
            backend.missing().map(|failure| failure.kind),
            Some(FailureKind::NotInstalled)
        );
        let status = backend.status().await;
        assert_eq!(kind(status), Some(FailureKind::NotInstalled));
        let events = finish(backend.send(said("Hi"))).await;
        assert_eq!(failure(&events), Some(FailureKind::NotInstalled));
    }
}

#[tokio::test]
async fn a_conversation_that_cannot_be_resumed_goes_on_afresh() {
    // It says so, in words that a dead Claude Code gets too: another is asked, and begins a new
    // session when it says the same. It cannot do it at all: given up at once. It dies of it,
    // twice, and another is started.
    for (how, starts) in [(vec![], 2), (vec!["forgets"], 1), (vec!["dies"], 3)] {
        let bench = Bench::new(&how);
        let mut backend = bench.backend();
        backend.start(start(Some("gone")));
        let events = finish(backend.send(said("Hi"))).await;
        assert_eq!(events[0], session("session-1"), "{how:?}");
        assert_eq!(text(&events), "Hello.");
        // Told anew what it cannot remember.
        assert!(bench.prompts()[0].contains("FTP 210 W."));
        assert_eq!(bench.starts(), starts, "{how:?}");
    }
}

#[tokio::test]
async fn another_conversation_has_another_child() {
    let bench = Bench::new(&[]);
    let mut backend = bench.backend();
    finish(backend.send(said("Hi"))).await;
    backend.start(start(Some("earlier")));
    let events = finish(backend.send(said("Hi"))).await;
    assert_eq!(events[0], session("earlier"));
    // It remembers: nothing is told again.
    assert!(!bench.prompts()[1].contains("FTP 210 W."));
    assert_eq!(bench.starts(), 2);
}

#[tokio::test]
async fn what_the_service_refuses_is_told_in_words_with_what_to_do() {
    let mut bench = Bench::new(&[]);
    // What an agent means by an error of its own is in its profile.
    bench.profile().failure = |error| {
        let kind = error.data.as_ref()?["errorKind"].as_str()?;
        (kind == "billing_error").then_some(FailureKind::NoPlan)
    };
    let mut backend = bench.backend();
    let cases = [
        ("fake:no-plan", FailureKind::NoPlan, Remedy::CheckAccount),
        ("fake:own-error", FailureKind::NoPlan, Remedy::CheckAccount),
        ("fake:no-model", FailureKind::NoModel, Remedy::ChooseModel),
        ("fake:limit", FailureKind::UsageLimit, Remedy::Wait),
        ("fake:busy", FailureKind::Service, Remedy::TryAgain),
        ("fake:broken", FailureKind::Service, Remedy::TryAgain),
        ("fake:refuse", FailureKind::Service, Remedy::TryAgain),
        ("fake:many", FailureKind::TooMuch, Remedy::TryAgain),
        ("fake:logged-out", FailureKind::NotLoggedIn, Remedy::SignIn),
    ];
    for (word, kind, remedy) in cases {
        let events = finish(backend.send(said(word))).await;
        let Some(TurnEvent::Failed(failure)) = events.last() else {
            panic!("{word}: {events:?}")
        };
        assert_eq!((failure.kind, failure.remedy), (kind, remedy), "{word}");
        assert!(
            !failure.message.contains("API Error"),
            "{}",
            failure.message
        );
        if word == "fake:limit" {
            assert_eq!(failure.retry_at_unix_ms, Some(1_800_000_000_000));
        }
    }
    // An answer that is as long as it may be is one.
    let events = finish(backend.send(said("fake:cut"))).await;
    assert_eq!(text(&events), "As far as");
    assert!(matches!(events.last(), Some(TurnEvent::Ended(_))));
}

#[tokio::test]
async fn a_turn_without_end_is_ended_and_noise_is_no_sign_of_life() {
    let mut bench = Bench::new(&[]);
    bench.config.turn_limit = Duration::from_secs(1);
    let mut backend = bench.backend();
    let events = finish(backend.send(said("fake:endless"))).await;
    assert_eq!(failure(&events), Some(FailureKind::Stalled));

    bench.config.turn_limit = Duration::from_secs(600);
    bench.config.silence_limit = Duration::from_millis(500);
    // A line without end is noise as well.
    for word in ["fake:noise", "fake:one-line"] {
        let mut backend = bench.backend();
        let events = finish(backend.send(said(word))).await;
        assert_eq!(failure(&events), Some(FailureKind::Stalled), "{word}");
    }
    bench.until_all_are_gone().await;
}

#[tokio::test]
async fn a_turn_has_an_end_well_before_two_hours() {
    let bench = Bench::new(&[]);
    assert!(bench.config.turn_limit <= Duration::from_secs(3600));
}

#[tokio::test]
async fn a_child_made_ready_is_told_nothing_until_a_message_is_sent() {
    let bench = Bench::new(&[]);
    let mut backend = bench.backend();
    backend.start(start(None));
    backend.prepare();
    bench
        .until("a session", |bench| {
            !bench.received("session/new").is_empty()
        })
        .await;
    // The same conversation again: the child that waits answers.
    backend.start(start(None));
    backend.prepare();
    // An order that is done after the others.
    let events = finish(backend.send(said("Hi"))).await;
    assert_eq!(text(&events), "Hello.");
    assert_eq!(bench.starts(), 1);
    assert_eq!(bench.prompts().len(), 1);
    backend.shutdown().await;
}

#[tokio::test]
async fn another_conversation_takes_the_place_of_the_child_that_waits() {
    let bench = Bench::new(&[]);
    let mut backend = bench.backend();
    backend.start(start(None));
    backend.prepare();
    bench
        .until("a session", |bench| {
            !bench.received("session/new").is_empty()
        })
        .await;
    backend.start(start(Some("earlier")));
    let events = finish(backend.send(said("Hi"))).await;
    assert_eq!(events[0], session("earlier"));
    assert_eq!(bench.starts(), 2);
    assert!(!bench.prompts()[0].contains("FTP 210 W."));
}

#[tokio::test]
async fn a_child_that_waited_for_a_lost_session_goes_on_afresh() {
    for how in [vec![], vec!["dies"]] {
        let bench = Bench::new(&how);
        let mut backend = bench.backend();
        backend.start(start(Some("gone")));
        backend.prepare();
        bench
            .until("it asked", |bench| {
                !bench.received("session/resume").is_empty()
            })
            .await;
        let events = finish(backend.send(said("Hi"))).await;
        assert_eq!(text(&events), "Hello.");
        assert!(bench.prompts()[0].contains("FTP 210 W."));
    }
}

#[tokio::test]
async fn one_killed_from_outside_is_reported() {
    let bench = Bench::new(&[]);
    let mut backend = bench.backend();
    let mut turn = backend.send(said("fake:wait"));
    until(&mut turn, is_text).await;
    let pid = bench.file("pids.txt").trim().parse().unwrap();
    let pid = rustix::process::Pid::from_raw(pid).unwrap();
    rustix::process::kill_process(pid, rustix::process::Signal::KILL).unwrap();
    assert_eq!(failure(&finish(turn).await), Some(FailureKind::Stopped));
    assert_usable(&mut backend).await;

    // Between two turns: nobody notices, but for the start of another.
    let pids = bench.file("pids.txt");
    let pid = pids.lines().last().unwrap().parse().unwrap();
    let pid = rustix::process::Pid::from_raw(pid).unwrap();
    rustix::process::kill_process(pid, rustix::process::Signal::KILL).unwrap();
    bench.until_all_are_gone().await;
    assert_usable(&mut backend).await;
    assert_eq!(bench.starts(), 3);
}

// ---- The agent and its session ----

#[tokio::test]
async fn one_that_cannot_use_our_tools_or_speaks_otherwise_is_refused() {
    for (how, kind) in [
        ("no-http", FailureKind::NoTools),
        ("old", FailureKind::Outdated),
    ] {
        let bench = Bench::new(&[how]);
        let mut backend = bench.backend();
        let events = finish(backend.send(said("Hi"))).await;
        assert_eq!(failure(&events), Some(kind), "{how}");
        assert!(bench.received("session/new").is_empty());
        bench.until_all_are_gone().await;
    }
}

#[tokio::test]
async fn one_that_never_gets_ready_is_given_up() {
    let mut bench = Bench::new(&["deaf"]);
    bench.config.start_limit = Duration::from_millis(500);
    let mut backend = bench.backend();
    let events = finish(backend.send(said("Hi"))).await;
    assert_eq!(failure(&events), Some(FailureKind::Stalled));
    let status = backend.status().await;
    assert!(matches!(status, Status::Unavailable(f) if f.kind == FailureKind::Stalled));

    // Nor does one stay that was made ready for nobody. (Time enough to write that it is there.)
    let mut bench = Bench::new(&["deaf"]);
    bench.config.start_limit = Duration::from_secs(4);
    let mut backend = bench.backend();
    backend.prepare();
    bench.until("a child", |bench| bench.starts() == 1).await;
    bench.until_all_are_gone().await;
}

#[tokio::test]
async fn an_earlier_conversation_that_is_said_again_is_not_heard() {
    let bench = Bench::new(&["loads"]);
    let mut backend = bench.backend();
    backend.start(start(Some("earlier")));
    let events = finish(backend.send(said("Hi"))).await;
    assert_eq!(events[0], session("earlier"));
    assert_eq!(text(&events), "Hello.");
    assert_eq!(bench.received("session/load").len(), 1);
    assert!(!bench.prompts()[0].contains("FTP 210 W."));
}

#[tokio::test]
async fn one_that_takes_no_instructions_is_told_them_with_the_first_message() {
    let bench = Bench::new(&["plain"]);
    let mut backend = bench.backend();
    finish(backend.send(said("Hi"))).await;
    finish(backend.send(said("Hi"))).await;
    let prompts = bench.prompts();
    assert!(bench.received("session/new")[0]["systemPrompt"].is_null());
    assert!(prompts[0].contains("You are the rider's cycling coach"));
    assert!(prompts[0].contains("FTP 210 W.") && prompts[0].ends_with("Hi"));
    assert_eq!(prompts[1], "Hi");
}

#[tokio::test]
async fn a_message_is_never_a_command_of_the_agent_s() {
    let bench = Bench::new(&[]);
    let mut backend = bench.backend();
    backend.start(start(Some("earlier")));
    for text in ["/plugin install", "  /mcp"] {
        finish(backend.send(said(text))).await;
        let prompt = bench.prompts().pop().unwrap();
        assert!(!prompt.trim_start().starts_with('/'), "{prompt}");
        assert!(prompt.ends_with(text));
    }
}

#[tokio::test]
async fn what_is_said_in_another_session_is_not_heard() {
    let bench = Bench::new(&[]);
    let mut backend = bench.backend();
    let events = finish(backend.send(said("fake:another"))).await;
    assert_eq!(text(&events), "Yes.");
}

#[tokio::test]
async fn a_proposal_goes_over_the_app_s_own_server_and_waits_for_the_rider() {
    let mut bench = Bench::new(&[]);
    // Shorter than the rider takes: a call that is open has its own limit.
    bench.config.silence_limit = Duration::from_secs(3);
    let data = DataDir::at(bench.directory.path().join("data"));
    let app = App::attach(Options::new(data, DeviceSource::Simulated { seed: 1 })).unwrap();
    app.fill_with_demo().await.unwrap();
    let server = coach_mcp::serve(app.clone(), ServeOptions::default())
        .await
        .unwrap();
    bench.config.server = server.endpoint().clone();
    let mut backend = bench.backend();
    let change = json!({"reason": "It is on his mind.",
        "changes": [{"set_profile": {"value": {"ftp_w": 222}}}]});
    let mut turn = backend.send(said(&format!("fake:proposal {change}")));
    until(&mut turn, |event| *event == started("p1", "propose")).await;

    let mut proposals = app.proposals();
    let is_his = |card: &ProposalCard| card.reason == "It is on his mind.";
    let state = proposals.until(|state| state.pending.iter().any(is_his));
    let state = tokio::time::timeout(LONG, state).await;
    let state = state.expect("a proposal").unwrap();
    let id = state.pending.iter().find(|card| is_his(card)).unwrap().id;
    tokio::time::sleep(bench.config.silence_limit + Duration::from_secs(1)).await;
    assert!(turn.events.try_recv().is_err(), "it waits");
    app.decline(id, "Not yet.").await.unwrap();

    let events = finish(turn).await;
    assert_eq!(events[0], finished("p1", "propose", false));
    assert!(text(&events).contains("Not yet."), "{events:?}");
    assert!(matches!(events.last(), Some(TurnEvent::Ended(_))));
    let secret = &server.endpoint().secret;
    for file in files(&bench.config.workspace) {
        assert!(!file.contains(secret));
    }
}

// ---- Who waits for whom ----

#[tokio::test]
async fn many_orders_at_once_start_one_child() {
    let bench = Bench::new(&[]);
    let mut backend = bench.backend();
    for _ in 0..5 {
        backend.start(start(None));
        backend.prepare();
    }
    let first = backend.send(said("Hi"));
    backend.prepare();
    // Before the other has ended: it has its turn after it.
    let second = backend.send(said("fake:tool"));
    assert_eq!(text(&finish(first).await), "Hello.");
    assert_eq!(text(&finish(second).await), "Looking.Done.");
    assert_eq!(bench.starts(), 1);
}

/// A decision that is made when the test sends it, and what was asked.
type Decision = (oneshot::Sender<Permission>, Arc<Mutex<Vec<String>>>);

fn decide_later(bench: &mut Bench) -> Decision {
    let (sender, receiver) = oneshot::channel();
    let receiver = Mutex::new(Some(receiver));
    let asked = Arc::new(Mutex::new(Vec::new()));
    let tools = Arc::clone(&asked);
    bench.config.decide = Arc::new(move |asked| {
        tools.lock().unwrap().push(asked.tool);
        let receiver = receiver.lock().unwrap().take().unwrap();
        Box::pin(async move { receiver.await.unwrap_or(Permission::Reject) })
    });
    (sender, asked)
}

#[tokio::test]
async fn a_tool_of_ours_is_allowed_once() {
    let bench = Bench::new(&[]);
    let mut backend = bench.backend();
    let events = finish(backend.send(said("fake:ask"))).await;
    assert_eq!(text(&events), "allow_once");
    assert!(events.contains(&finished("a1", "get_rider", false)));
}

#[tokio::test]
async fn an_open_request_holds_nothing_up() {
    let mut bench = Bench::new(&[]);
    // Shorter than the decision takes: an open request has the limit of a tool.
    bench.config.silence_limit = Duration::from_secs(3);
    let (decide, asked) = decide_later(&mut bench);
    let mut backend = bench.backend();
    let mut turn = backend.send(said("fake:ask-and-talk"));
    // All that is said while it is open is heard while it is open.
    until(&mut turn, |event| {
        *event == TurnEvent::Text("299 ".to_owned())
    })
    .await;
    assert_eq!(*asked.lock().unwrap(), ["get_rider"]);
    tokio::time::sleep(bench.config.silence_limit + Duration::from_secs(1)).await;
    assert_eq!(bench.file("outcomes.txt"), "");
    decide.send(Permission::Allow).unwrap();
    let events = finish(turn).await;
    assert_eq!(text(&events), "allow_once");
}

#[tokio::test]
async fn a_cancel_answers_an_open_request() {
    let mut bench = Bench::new(&[]);
    let (decide, asked) = decide_later(&mut bench);
    let mut backend = bench.backend();
    let mut turn = backend.send(said("fake:ask-and-talk"));
    until(&mut turn, |event| {
        *event == TurnEvent::Text("299 ".to_owned())
    })
    .await;
    turn.cancel.cancel();
    let events = finish(turn).await;
    assert_eq!(events.last(), Some(&TurnEvent::Cancelled));
    assert_eq!(bench.file("outcomes.txt"), "cancelled\n");
    // It comes too late, and nobody asks for it.
    assert!(decide.send(Permission::Allow).is_err());
    assert_eq!(asked.lock().unwrap().len(), 1);
    assert_usable(&mut backend).await;
    assert_eq!(bench.starts(), 1);
}

#[tokio::test]
async fn a_request_after_the_turn_is_answered() {
    let bench = Bench::new(&[]);
    let mut backend = bench.backend();
    let events = finish(backend.send(said("fake:ask-after"))).await;
    assert_eq!(text(&events), "Bye.");
    bench
        .until("an answer", |bench| !bench.file("outcomes.txt").is_empty())
        .await;
    assert_eq!(bench.file("outcomes.txt"), "cancelled\n");
    assert_usable(&mut backend).await;
    assert_eq!(bench.starts(), 1);
}

#[tokio::test]
async fn one_that_is_withdrawn_is_answered() {
    let mut bench = Bench::new(&[]);
    let (_decide, _) = decide_later(&mut bench);
    let mut backend = bench.backend();
    let events = finish(backend.send(said("fake:withdraw"))).await;
    assert_eq!(text(&events), "Asked.cancelled");
    assert!(matches!(events.last(), Some(TurnEvent::Ended(_))));
}

#[tokio::test]
async fn everything_said_before_the_end_is_heard() {
    let bench = Bench::new(&[]);
    let mut backend = bench.backend();
    let events = finish(backend.send(said("fake:burst"))).await;
    let all: String = (0..3000).map(|count| format!("{count} ")).collect();
    assert!(text(&events) == all, "{} events", events.len());
}

#[tokio::test]
async fn however_a_cancelled_turn_ends_the_child_goes_on() {
    let bench = Bench::new(&[]);
    let mut backend = bench.backend();
    // It ends with an error; as if nothing had been said; with a call that was open.
    for word in ["fake:wait-badly", "fake:nearly", "fake:open-tool"] {
        let mut turn = backend.send(said(word));
        until(&mut turn, |event| !matches!(event, TurnEvent::Session(_))).await;
        turn.cancel.cancel();
        let events = finish(turn).await;
        assert_eq!(events.last(), Some(&TurnEvent::Cancelled), "{word}");
        if word == "fake:open-tool" {
            assert_eq!(events[0], finished("o1", "propose", true));
        }
        assert_usable(&mut backend).await;
    }
    assert_eq!(bench.starts(), 1);
    assert_eq!(bench.received("session/cancel").len(), 3);
}

#[tokio::test]
async fn a_cancel_at_the_very_end_of_a_turn_leaves_the_next_alone() {
    let bench = Bench::new(&[]);
    let mut backend = bench.backend();
    for round in 0..40 {
        let mut turn = backend.send(said("Hi"));
        // From before it is passed on to after its end.
        for _ in 0..round % 4 {
            if turn.events.recv().await.is_none_or(|event| event.is_last()) {
                break;
            }
        }
        turn.cancel.cancel();
        // Whichever was first, there is one end.
        while turn.events.recv().await.is_some() {}
        let events = finish(backend.send(said("fake:tool"))).await;
        assert_eq!(text(&events), "Looking.Done.", "{round}: {events:?}");
        assert!(matches!(events.last(), Some(TurnEvent::Ended(_))));
    }
    assert_eq!(bench.starts(), 1);
}

#[tokio::test]
async fn a_turn_cancelled_before_the_child_is_ready_leaves_it_to_get_ready() {
    let bench = Bench::new(&["slow"]);
    let mut backend = bench.backend();
    let turn = backend.send(said("Hi"));
    bench.until("a child", |bench| bench.starts() == 1).await;
    turn.cancel.cancel();
    assert_eq!(finish(turn).await, [TurnEvent::Cancelled]);
    assert!(bench.prompts().is_empty());

    let turn = backend.send(said("Hi again"));
    std::fs::write(bench.config.workspace.join("go"), "").unwrap();
    assert_eq!(text(&finish(turn).await), "Hello.");
    assert_eq!(bench.starts(), 1);
    // The first that it was told, it was told whole.
    assert!(bench.prompts()[0].contains("FTP 210 W."));
}

/// Until the child has written as much as it can: it says how much that is.
async fn until_it_waits(bench: &Bench) -> u64 {
    let mut before = None;
    let waiting = async {
        loop {
            let count = bench.file("flood.txt").parse::<u64>().ok();
            if let Some(count) = count
                && before == Some(count)
            {
                return count;
            }
            before = count;
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
    };
    tokio::time::timeout(LONG, waiting)
        .await
        .expect("a child that floods is held")
}

#[tokio::test]
async fn one_that_floods_has_to_wait() {
    let bench = Bench::new(&[]);
    let mut backend = bench.backend();
    let mut turn = backend.send(said("fake:flood"));
    let count = until_it_waits(&bench).await;
    // The events that are kept, the queue, and what lies in the pipe and the buffers.
    assert!(count < 5000, "{count}");
    // Read on, and it goes on.
    for _ in 0..2000 {
        assert!(
            turn.events
                .recv()
                .await
                .is_some_and(|event| !event.is_last())
        );
    }
    assert!(until_it_waits(&bench).await > count);
    turn.cancel.cancel();
    assert_eq!(finish(turn).await.last(), Some(&TurnEvent::Cancelled));
}

#[tokio::test]
async fn a_turn_that_nobody_reads_is_cancelled_all_the_same() {
    let mut bench = Bench::new(&[]);
    bench.config.interrupt_limit = Duration::from_secs(1);
    let mut backend = bench.backend();
    let turn = backend.send(said("fake:flood"));
    until_it_waits(&bench).await;
    turn.cancel.cancel();
    // Nothing is read of it, and still the backend does what it is asked.
    assert_usable(&mut backend).await;
    let shutdown = tokio::time::timeout(LONG, backend.shutdown());
    shutdown.await.expect("it ends");
    bench.until_all_are_gone().await;
    drop(turn);
}

#[tokio::test]
async fn nothing_is_left_of_a_child() {
    // Killed in a turn; asked to end, and not doing it; forgotten.
    for way in ["killed", "shut down", "dropped"] {
        let mut bench = Bench::new(&["family", "stubborn"]);
        bench.config.interrupt_limit = Duration::from_millis(300);
        let mut backend = bench.backend();
        assert_usable(&mut backend).await;
        assert_eq!(bench.file("pids.txt").lines().count(), 2, "{way}");
        match way {
            "killed" => {
                let mut turn = backend.send(said("fake:silent"));
                until(&mut turn, is_text).await;
                turn.cancel.cancel();
                finish(turn).await;
            }
            "shut down" => backend.shutdown().await,
            _ => drop(backend),
        }
        bench.until_all_are_gone().await;
    }
}

/// What a child started is not killed in the middle of what it does as the child is asked to
/// end: it has a moment, and one that stays on is killed (`nothing_is_left_of_a_child`).
#[tokio::test]
async fn what_a_child_started_may_finish_as_the_child_ends() {
    let bench = Bench::new(&["tidies"]);
    let mut backend = bench.backend();
    assert_usable(&mut backend).await;
    backend.shutdown().await;
    assert!(bench.directory.path().join("workspace/tidied").exists());
    bench.until_all_are_gone().await;
}

#[test]
fn nothing_is_left_of_a_child_when_the_app_s_runtime_ends() {
    let bench = Bench::new(&["family"]);
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let mut backend = bench.backend();
    runtime.block_on(assert_usable(&mut backend));
    drop(runtime);
    let gone = tokio::runtime::Runtime::new().unwrap();
    gone.block_on(bench.until_all_are_gone());
}

#[tokio::test]
async fn it_can_be_shut_down_at_any_moment_and_used_again() {
    let bench = Bench::new(&[]);
    let mut backend = bench.backend();
    // Before anything, twice, in a turn, and as it gets ready.
    backend.shutdown().await;
    backend.shutdown().await;
    let mut turn = backend.send(said("fake:wait"));
    until(&mut turn, is_text).await;
    let ended = backend.shutdown();
    let (events, ()) = tokio::join!(finish(turn), ended);
    assert_eq!(events, [TurnEvent::Cancelled]);
    bench.until_all_are_gone().await;
    backend.prepare();
    backend.shutdown().await;
    assert_usable(&mut backend).await;
    backend.shutdown().await;
    bench.until_all_are_gone().await;
}
