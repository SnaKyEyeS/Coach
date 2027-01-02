//! The parity list: what the app promises of its coach, each row held through the backend or
//! the chat service against the stand-in of Claude's agent (`fake/claude-agent-acp`); and, as a
//! second column, the API with a key against a stand-in of the API (`api_words`), wherever a row
//! can apply to it. The words `fake:…` of a message say what the stand-in does with it.
//!
//! | Row | Test |
//! |---|---|
//! | allowance and reset time | `the_allowance_and_when_it_starts_afresh`, `a_limit_through_the_chat` |
//! | sign-in without a terminal | `signing_in`, `a_sign_in_is_given_up_with_all_it_started`, `whether_somebody_is_signed_in` |
//! | resume | `a_lost_session_is_given_up_once`, `a_conversation_is_not_lost_to_a_busy_service` |
//! | start check | `nothing_is_taken_before_the_start_check`, `our_server_turning_it_away` |
//! | a proposal waiting 55 minutes | `a_proposal_waits_for_the_rider`, `the_limits_hold_a_proposal_for_an_hour` |
//! | effort and model | `a_rider_who_chose_nothing_gets_the_profile_s_default`, `the_rider_s_model_and_effort`, `a_model_that_is_not_offered_leaves_the_agent_s_default`, `an_effort_that_is_not_known` |
//! | working line, tools, cancel, crash, look | `what_the_rider_sees_of_turns` and the rest |
//!
//! Only the real agent can show (`real_acp.rs`): that its start message, its errors and its
//! allowance are shaped as the stand-in has them, that a browser opens and the sign-in is heard,
//! that a session is taken up after a restart, and that a proposal can really wait 55 minutes.
//!
//! Rows that cannot apply to the API, which has no program, no account that is signed in to
//! and no allowance: `the_allowance_is_asked_for_after_every_turn` (no allowance),
//! `nothing_is_taken_before_the_start_check`, `the_check_is_passed_once_for_a_child`,
//! `our_server_turning_it_away` (no start check and no server: the tools run in the app),
//! `a_session_that_cannot_be_had_just_now_stays` (a session is not asked for),
//! `a_tool_that_the_agent_names_twice`, `a_model_that_is_not_offered_leaves_the_agent_s_default`,
//! `an_agent_that_offers_nothing_to_choose…`, `an_agent_that_tells_no_allowance_is_not_asked`
//! (all of an agent's options), `the_environment` (no child), `signing_in`,
//! `a_sign_in_is_given_up_with_all_it_started`.
//!
//! Where the API differs, the test of the row says so: the reset time is what the service
//! says to wait, not a fixed moment; a key is not accepted where an account is signed out; a
//! busy service is tried again three times before it is said; without a choice no effort is
//! named; the conversation is in the app's memory, so it is the same after a failure whatever
//! the service did.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod api_stand_in;
#[path = "common/notes.rs"]
mod notes;

use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use api_stand_in::{
    Asked, Reply, StandIn, Step, answer, calls, said as answered, start_message, text_block,
    tool_block,
};

use coach_app_core::system::CoachState;
use coach_app_core::{App, DataDir, DeviceSource, Options};
use coach_chat::{
    AcpBackend, AcpConfig, ApiBackend, ApiConfig, ApiKey, Chat, ChatBackend, ChatCommand,
    ChatEvent, Failure, FailureKind, Said, SignIn, SignInStep, Start, Status, Turn, TurnEvent,
    Usage,
};
use coach_mcp::{Endpoint, Handle, ServeOptions, Toolbox};
use serde_json::{Value, json};
use tempfile::TempDir;
use tokio::sync::mpsc::UnboundedReceiver;

const SECRET: &str = "0123456789abcdef0123456789abcdef";
const LONG: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Way {
    Acp,
    Api,
}

const BOTH: [Way; 2] = [Way::Acp, Way::Api];

/// The moment that the agent's stand-in says its allowance starts afresh.
const AFRESH: u64 = 1_800_000_000;

fn fake(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fake")
        .join(name)
}

/// How the agent is run, where a test narrows a limit.
#[derive(Clone)]
struct Limits {
    silence: Duration,
    turn: Duration,
    sign_in: Duration,
    /// How the stand-in of the agent starts.
    how: Vec<String>,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            silence: Duration::from_secs(20),
            turn: Duration::from_secs(3600),
            sign_in: Duration::from_secs(600),
            how: Vec::new(),
        }
    }
}

struct Bench {
    way: Way,
    directory: TempDir,
    server: Endpoint,
    limits: Limits,
    /// The app whose tools the API's way runs; made when it is first needed.
    app: OnceLock<App>,
    stand_in: OnceLock<StandIn>,
}

impl Bench {
    fn new() -> Self {
        Self::with(Limits::default())
    }

    fn with(limits: Limits) -> Self {
        Self::of(Way::Acp, limits)
    }

    fn of(way: Way, limits: Limits) -> Self {
        Self {
            way,
            directory: tempfile::tempdir().unwrap(),
            server: Endpoint {
                url: "http://127.0.0.1:1/mcp".to_owned(),
                secret: SECRET.to_owned(),
            },
            limits,
            app: OnceLock::new(),
            stand_in: OnceLock::new(),
        }
    }

    fn stand_in(&self) -> &StandIn {
        self.stand_in.get_or_init(|| {
            let signed_out = self.workspace().join("signed-out");
            StandIn::new(move |asked, _| api_words(asked, &signed_out))
        })
    }

    fn api_config(&self) -> ApiConfig {
        let key = ApiKey::new("sk-test-not-a-real-key", &self.stand_in().address).unwrap();
        let mut config = ApiConfig::anthropic(key, "claude-test-sonnet");
        config.models = vec![("opus".into(), "claude-test-opus".into())];
        config.limits.silence = self.limits.silence;
        config.limits.response = self.limits.silence.saturating_mul(2);
        config.limits.turn = self.limits.turn;
        config.limits.retry_pause = Duration::from_millis(20);
        config
    }

    fn toolbox(&self) -> Toolbox {
        let app = self.app.get_or_init(|| {
            let data = DataDir::at(self.directory.path().join("api-data"));
            App::attach(Options::new(data, DeviceSource::Simulated { seed: 1 })).unwrap()
        });
        Toolbox::new(app.clone(), ServeOptions::default(), Default::default())
    }

    fn config(&self) -> AcpConfig {
        let mut config = AcpConfig::claude(self.directory.path(), self.server.clone()).unwrap();
        config.program = Some(fake("claude-agent-acp"));
        config.silence_limit = self.limits.silence;
        config.turn_limit = self.limits.turn;
        config.sign_in_limit = self.limits.sign_in;
        config.interrupt_limit = Duration::from_secs(5);
        let mut profile = (*config.profile).clone();
        profile.arguments.clone_from(&self.limits.how);
        config.profile = std::sync::Arc::new(profile);
        config
    }

    fn backend(&self) -> Box<dyn ChatBackend> {
        match self.way {
            Way::Acp => Box::new(AcpBackend::new(self.config())),
            Way::Api => Box::new(ApiBackend::new(self.api_config(), self.toolbox())),
        }
    }

    /// Where the agent runs. The key's way runs no program; its bench keeps what it notes
    /// there all the same.
    fn workspace(&self) -> PathBuf {
        self.directory.path().join("agents/claude/work")
    }

    fn file(&self, name: &str) -> String {
        std::fs::read_to_string(self.workspace().join(name)).unwrap_or_default()
    }

    /// What the stand-in has noted there, whole lines only.
    fn notes(&self, name: &str) -> String {
        notes::whole_lines(&self.workspace().join(name))
    }

    fn write(&self, name: &str) {
        self.write_text(name, "");
    }

    fn write_text(&self, name: &str, text: &str) {
        std::fs::create_dir_all(self.workspace()).unwrap();
        std::fs::write(self.workspace().join(name), text).unwrap();
    }

    /// The messages that the coach was sent, as their words.
    fn prompts(&self) -> Vec<String> {
        if self.way == Way::Api {
            let asked = self.stand_in().asked().into_iter();
            return asked
                .filter(|asked| asked.method == "POST")
                .filter_map(|asked| Some(asked.last_said()).filter(|(_, results)| *results == 0))
                .map(|(words, _)| words)
                .collect();
        }
        let text = |prompt: &Value| {
            prompt
                .pointer("/prompt/0/text")?
                .as_str()
                .map(str::to_owned)
        };
        self.received("session/prompt")
            .iter()
            .filter_map(text)
            .collect()
    }

    /// The parameters of the agent's requests of this method.
    fn received(&self, method: &str) -> Vec<Value> {
        self.notes("received.jsonl")
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap())
            .filter(|line| line["method"] == method)
            .map(|line| line["params"].clone())
            .collect()
    }

    fn starts(&self) -> usize {
        self.notes("starts.txt").lines().count()
    }
}

/// What the stand-in of the API makes of the words of a message, as the stand-in of the
/// agent does of its own.
fn api_words(asked: &Asked, signed_out: &Path) -> Reply {
    let refused = |status, kind| Reply::error(status, kind, "API Error: refused");
    if signed_out.exists() {
        return refused(401, "authentication_error");
    }
    if asked.method == "GET" {
        return Reply::body(200, json!({"type": "model", "id": "claude-test-sonnet"}));
    }
    let (words, results) = asked.last_said();
    let has = |word: &str| words.contains(word);
    let words_then = |text: &str, then: Step| {
        let mut steps = vec![start_message()];
        steps.extend(text_block(0, &[text]));
        // Without its end: the block is there, the answer is not over.
        steps.push(then);
        Reply::stream(steps)
    };
    let more = Step::Event(json!({"type": "content_block_delta", "index": 0,
        "delta": {"type": "text_delta", "text": "more "}}));
    let pause = Duration::from_millis(50);
    if let Some((_, change)) = words.split_once("fake:proposal") {
        return if results == 0 {
            calls("p1", "propose", change.trim())
        } else {
            answered(&asked.last_result())
        };
    }
    if has("fake:tool") {
        return if results == 0 {
            let parts = vec![
                text_block(0, &["Looking."]),
                tool_block(1, "t1", "get_calendar", "{}"),
            ];
            answer(parts, "tool_use")
        } else {
            answered("Done.")
        };
    }
    if has("fake:foreign") && results == 0 {
        return calls("f1", "Bash", "{}");
    }
    if has("fake:garbage") {
        let mut steps = vec![
            Step::Raw(": a comment\n\nevent: nothing\n\nid: 7\n\n".to_owned()),
            Step::Event(json!({"type": "something_new"})),
            start_message(),
        ];
        steps.extend(text_block(0, &["still fine"]));
        steps.extend(api_stand_in::stop("end_turn"));
        return Reply::stream(steps);
    }
    if has("fake:limit") {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        // Rounded up: the moment told is not before the one meant. Once that has passed,
        // an hour.
        let wait = (u128::from(AFRESH) * 1000)
            .checked_sub(now.as_millis())
            .map_or(3600, |left| left.div_ceil(1000));
        return refused(429, "rate_limit_error").with("retry-after", &wait.to_string());
    }
    if has("fake:long-wait") {
        return refused(429, "rate_limit_error").with("retry-after", "3600");
    }
    if has("fake:no-plan") {
        return refused(403, "permission_error");
    }
    if has("fake:no-model") {
        return refused(404, "not_found_error");
    }
    if has("fake:busy") {
        return refused(529, "overloaded_error");
    }
    if has("fake:retry") {
        static TRIED: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
        let mut tried = TRIED.lock().unwrap();
        // Once for each stand-in.
        let mark = format!("{}{words}", asked.header("host").unwrap_or_default());
        if !tried.contains(&mark) {
            tried.push(mark);
            return refused(529, "overloaded_error");
        }
        return answered("Hello.");
    }
    if has("fake:die") {
        let mut steps = vec![start_message()];
        steps.extend(text_block(0, &["Half an"]));
        return Reply::stream(steps);
    }
    if has("fake:silent") {
        return Reply::stream([start_message(), Step::Hang]);
    }
    if has("fake:noise") {
        let ping = json!({"type": "ping"});
        return Reply::stream([start_message(), Step::Again(ping, pause)]);
    }
    if has("fake:endless") {
        let Step::Event(more) = more else {
            unreachable!()
        };
        return words_then("more ", Step::Again(more, pause));
    }
    if has("fake:wait") {
        return words_then("Waiting", Step::Hang);
    }
    // One that goes on whatever is wished: it ends when the connection does.
    if has("fake:deaf") {
        let ping = json!({"type": "ping"});
        return words_then("Waiting", Step::Again(ping, pause));
    }
    // A key that is not accepted stands where an account is signed out.
    if has("fake:logged-out") {
        return refused(401, "authentication_error");
    }
    answered("Hello.")
}

/// A turn with what differs from run to run taken out of it: the time, which is measured here.
fn untimed(mut events: Vec<TurnEvent>) -> Vec<TurnEvent> {
    events.retain(|event| !matches!(event, TurnEvent::Spent { .. }));
    for event in &mut events {
        if let TurnEvent::Ended(usage) = event {
            *usage = Usage {
                quota: usage.quota.clone(),
                ..Usage::default()
            };
        }
    }
    events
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
    untimed(events)
}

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

/// The turn that a word makes.
async fn say_with(limits: &Limits, word: &str) -> Vec<TurnEvent> {
    let bench = Bench::with(limits.clone());
    let mut backend = bench.backend();
    let events = finish(backend.send(said(word))).await;
    backend.shutdown().await;
    events
}

async fn say(word: &str) -> Vec<TurnEvent> {
    say_with(&Limits::default(), word).await
}

/// The turn that a word makes on the API, its session under the name that the agent's
/// stand-in gives its own.
async fn api_say_with(limits: &Limits, word: &str) -> Vec<TurnEvent> {
    let bench = Bench::of(Way::Api, limits.clone());
    let mut backend = bench.backend();
    let mut events = finish(backend.send(said(word))).await;
    backend.shutdown().await;
    if let Some(TurnEvent::Session(name)) = events.first_mut() {
        assert!(name.starts_with("api-"), "{name}");
        *name = "session-1".to_owned();
    }
    events
}

async fn api_say(word: &str) -> Vec<TurnEvent> {
    api_say_with(&Limits::default(), word).await
}

/// The same turn from both.
async fn both_say(word: &str) -> Vec<TurnEvent> {
    let found = say(word).await;
    assert_eq!(api_say(word).await, found, "{word}: the API");
    found
}

fn session() -> TurnEvent {
    TurnEvent::Session("session-1".to_owned())
}

fn text(text: &str) -> TurnEvent {
    TurnEvent::Text(text.to_owned())
}

fn ended() -> TurnEvent {
    TurnEvent::Ended(Usage::default())
}

fn failure(events: &[TurnEvent]) -> &Failure {
    match events.last() {
        Some(TurnEvent::Failed(failure)) => failure,
        _ => panic!("{events:?}"),
    }
}

#[tokio::test]
async fn an_answer_and_a_tool() {
    assert_eq!(both_say("Hi").await, [session(), text("Hello."), ended()]);
    let tool = "get_calendar".to_owned();
    let call = "t1".to_owned();
    let expected = [
        session(),
        text("Looking."),
        TurnEvent::ToolStarted {
            call: call.clone(),
            tool: tool.clone(),
        },
        TurnEvent::ToolFinished {
            call,
            tool,
            failed: false,
        },
        text("Done."),
        ended(),
    ];
    assert_eq!(both_say("fake:tool").await, expected);
    assert_eq!(
        both_say("fake:garbage").await,
        [session(), text("still fine"), ended()]
    );
}

#[tokio::test]
async fn the_allowance_and_when_it_starts_afresh() {
    let events = say("fake:quota").await;
    let Some(TurnEvent::Ended(usage)) = events.last() else {
        panic!("{events:?}");
    };
    let quota = usage.quota.as_ref().expect("the allowance is told");
    assert_eq!(
        (
            quota.window.as_str(),
            quota.used_share,
            quota.resets_at_unix_ms
        ),
        ("five_hour", Some(0.25), Some(1_800_000_000_000))
    );

    let events = say("fake:limit").await;
    let failure = failure(&events);
    assert_eq!(failure.kind, FailureKind::UsageLimit);
    assert_eq!(failure.retry_at_unix_ms, Some(1_800_000_000_000));

    // The API says how long to wait, not when.
    let events = api_say("fake:limit").await;
    assert_eq!(events[..1], [session()]);
    let failure_of = self::failure(&events);
    assert_eq!(failure_of.kind, FailureKind::UsageLimit);
    assert!(failure_of.retry_at_unix_ms.is_some());

    // The agent may say it by the category of its error instead of the draft's code.
    let bench = Bench::new();
    let events = finish(bench.backend().send(said("fake:limit-kind"))).await;
    assert_eq!(events, say("fake:limit").await);
}

#[tokio::test]
async fn the_allowance_is_asked_for_after_every_turn() {
    let bench = Bench::new();
    let mut backend = bench.backend();
    finish(backend.send(said("fake:quota"))).await;
    let events = finish(backend.send(said("Hi"))).await;
    let Some(TurnEvent::Ended(usage)) = events.last() else {
        panic!("{events:?}");
    };
    assert!(usage.quota.is_some(), "{events:?}");
    backend.shutdown().await;
}

#[tokio::test]
async fn what_the_service_refuses() {
    let cases = [
        ("fake:no-plan", FailureKind::NoPlan),
        ("fake:no-model", FailureKind::NoModel),
        ("fake:busy", FailureKind::Service),
        ("fake:logged-out", FailureKind::NotLoggedIn),
    ];
    for (word, kind) in cases {
        let events = say(word).await;
        assert_eq!(events[0], session(), "{word}");
        assert_eq!(failure(&events).kind, kind, "{word}");
        assert!(!failure(&events).message.contains("API Error"), "{word}");

        let events = api_say(word).await;
        assert_eq!(events[0], session(), "{word}");
        // A key that is not accepted stands where an account is signed out, and a busy
        // service is tried again before it is said.
        let kind = match kind {
            FailureKind::NotLoggedIn => FailureKind::BadKey,
            other => other,
        };
        assert_eq!(failure(&events).kind, kind, "{word}");
        assert!(!failure(&events).message.contains("API Error"), "{word}");
    }
    // Words of its own that tell nothing are the usual sentence.
    let bench = Bench::new();
    let events = finish(bench.backend().send(said("fake:broken"))).await;
    let failure = failure(&events);
    assert_eq!(failure.kind, FailureKind::Service);
    assert_eq!(
        failure.message,
        "Cannot reach the coach; check your connection."
    );
}

#[tokio::test]
async fn it_tries_again_or_gives_up_a_long_wait() {
    let events = say("fake:retry").await;
    assert!(matches!(events[1], TurnEvent::Retrying(_)), "{events:?}");
    assert_eq!(events.last(), Some(&ended()));
    let events = say("fake:long-wait").await;
    assert_eq!(failure(&events).kind, FailureKind::UsageLimit);
    let events = api_say("fake:retry").await;
    assert!(matches!(events[1], TurnEvent::Retrying(_)), "{events:?}");
    assert_eq!(events.last(), Some(&ended()));
    let events = api_say("fake:long-wait").await;
    assert_eq!(failure(&events).kind, FailureKind::UsageLimit);
}

#[tokio::test]
async fn a_child_that_dies_or_says_nothing_or_goes_on_for_ever() {
    let events = say("fake:die").await;
    assert_eq!(events[..2], [session(), text("Half an")]);
    assert_eq!(failure(&events).kind, FailureKind::Stopped);
    let events = api_say("fake:die").await;
    assert_eq!(events[..2], [session(), text("Half an")]);
    assert_eq!(failure(&events).kind, FailureKind::Stopped);

    let limits = Limits {
        silence: Duration::from_secs(3),
        ..Limits::default()
    };
    let events = say_with(&limits, "fake:silent").await;
    assert_eq!(failure(&events).kind, FailureKind::Stalled);
    let events = say_with(&limits, "fake:noise").await;
    assert_eq!(failure(&events).kind, FailureKind::Stalled);
    for word in ["fake:silent", "fake:noise"] {
        let events = api_say_with(&limits, word).await;
        assert_eq!(failure(&events).kind, FailureKind::Stalled, "{word}");
    }

    let limits = Limits {
        turn: Duration::from_secs(1),
        ..Limits::default()
    };
    for way in BOTH {
        let bench = Bench::of(way, limits.clone());
        let events = finish(bench.backend().send(said("fake:endless"))).await;
        assert_eq!(failure(&events).kind, FailureKind::Stalled, "{way:?}");
    }
}

#[tokio::test]
async fn a_turn_is_cancelled() {
    for way in BOTH {
        for word in ["fake:wait", "fake:deaf"] {
            let bench = Bench::of(way, Limits::default());
            let mut backend = bench.backend();
            let mut turn = backend.send(said(word));
            loop {
                let event = tokio::time::timeout(LONG, turn.events.recv()).await;
                if matches!(event.expect("an event"), Some(TurnEvent::Text(_))) {
                    break;
                }
            }
            turn.cancel.cancel();
            assert_eq!(finish(turn).await, [TurnEvent::Cancelled], "{way:?} {word}");
            // The request itself is over, silent or not: its connection is closed.
            if way == Way::Api {
                let until = tokio::time::Instant::now() + Duration::from_secs(2);
                while bench.stand_in().closed() == 0 {
                    assert!(tokio::time::Instant::now() < until, "{word}: still open");
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
            }
            let mut events = finish(backend.send(said("again"))).await;
            if way == Way::Api {
                events[0] = session();
            }
            assert_eq!(events, [session(), text("Hello."), ended()], "{way:?}");
            backend.shutdown().await;
        }
    }
}

#[tokio::test]
async fn nothing_is_taken_before_the_start_check() {
    for word in ["fake:shell", "fake:no-init"] {
        let events = say(word).await;
        assert_eq!(events.len(), 1, "{word}: {events:?}");
        assert_eq!(failure(&events).kind, FailureKind::NotIsolated, "{word}");
    }
    // A call before the check, or an end with nothing, are no better.
    for word in ["fake:no-init-call", "fake:no-init-end"] {
        let bench = Bench::new();
        let events = finish(bench.backend().send(said(word))).await;
        assert_eq!(events.len(), 1, "{word}: {events:?}");
        assert_eq!(failure(&events).kind, FailureKind::NotIsolated, "{word}");
    }
    // Stopped before it ran to its end, a turn that has not checked is simply cancelled.
    let bench = Bench::new();
    let mut backend = bench.backend();
    let turn = backend.send(said("fake:no-init-wait"));
    while bench.prompts().is_empty() {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    turn.cancel.cancel();
    assert_eq!(finish(turn).await, [TurnEvent::Cancelled]);
}

#[tokio::test]
async fn the_check_is_passed_once_for_a_child() {
    let bench = Bench::new();
    let mut backend = bench.backend();
    finish(backend.send(said("Hi"))).await;
    let events = finish(backend.send(said("fake:no-init"))).await;
    // Nothing is said of the start again: it is taken at its word.
    assert_eq!(events.last(), Some(&ended()), "{events:?}");
    // One that has a shell after all is still stopped.
    let events = finish(backend.send(said("fake:shell"))).await;
    assert_eq!(failure(&events).kind, FailureKind::NotIsolated);
    assert_eq!(bench.starts(), 1);
}

#[tokio::test]
async fn our_server_turning_it_away() {
    let events = say("fake:no-server").await;
    assert_eq!(events.len(), 1);
    let failure = failure(&events);
    assert_eq!(failure.kind, FailureKind::NoTools);
    assert_eq!(failure.message, "Claude Code cannot reach the app's tools.");
}

#[tokio::test]
async fn a_foreign_tool_after_the_start() {
    let events = say("fake:foreign").await;
    assert!(
        events.contains(&TurnEvent::ToolStarted {
            call: "f1".to_owned(),
            // The service shows it as another tool's, not as one of ours.
            tool: "Bash".to_owned()
        }),
        "{events:?}"
    );
    assert_eq!(events.last(), Some(&ended()));
    // On the API the model is told that there is no such tool, and it is shown as failed.
    let events = api_say("fake:foreign").await;
    assert!(
        events.contains(&TurnEvent::ToolFinished {
            call: "f1".to_owned(),
            tool: "Bash".to_owned(),
            failed: true
        }),
        "{events:?}"
    );
    assert_eq!(events.last(), Some(&ended()));
}

/// The app's agent keeps its settings and sign-in in the app's folder, apart from any Claude
/// Code of the rider's.
#[tokio::test]
async fn the_agent_has_folders_of_its_own() {
    let agent = Bench::new();
    let (data, mut backend) = (agent.directory.path().to_owned(), agent.backend());
    finish(backend.send(said("Hi"))).await;
    assert_eq!(
        agent.received("session/new")[0]["cwd"],
        json!(data.join("agents/claude/work"))
    );
    use std::os::unix::fs::PermissionsExt as _;
    let settings = std::fs::metadata(data.join("agents/claude/settings")).unwrap();
    assert_eq!(settings.permissions().mode() & 0o777, 0o700);
    backend.shutdown().await;
}

#[tokio::test]
async fn a_lost_session_is_given_up_once() {
    for (way, how) in [
        (Way::Acp, vec![]),
        (Way::Acp, vec!["forgets"]),
        (Way::Api, vec![]),
    ] {
        let limits = Limits {
            how: how.iter().map(|&how| how.to_owned()).collect(),
            ..Limits::default()
        };
        let bench = Bench::of(way, limits);
        let mut backend = bench.backend();
        backend.start(start(Some("gone")));
        let mut events = finish(backend.send(said("Hi"))).await;
        if way == Way::Api {
            events[0] = session();
        }
        assert_eq!(
            events,
            [session(), text("Hello."), ended()],
            "{way:?} {how:?}"
        );
        assert!(bench.prompts().last().unwrap().contains("FTP 210 W."));
        backend.shutdown().await;
    }
}

#[tokio::test]
async fn a_conversation_is_not_lost_to_a_busy_service() {
    for (word, kind) in [
        ("fake:busy", FailureKind::Service),
        ("fake:limit", FailureKind::UsageLimit),
    ] {
        let bench = Bench::new();
        let mut backend = bench.backend();
        backend.start(start(Some("earlier")));
        let events = finish(backend.send(said(word))).await;
        assert_eq!(failure(&events).kind, kind, "{word}");
        let kept = TurnEvent::Session("earlier".to_owned());
        let (_, before) = events.split_last().expect("an end");
        assert!(before == std::slice::from_ref(&kept), "{word}: {events:?}");
        let events = finish(backend.send(said("Hi"))).await;
        assert_eq!(events, [kept, text("Hello."), ended()], "{word}");
        assert!(bench.received("session/new").is_empty());
        backend.shutdown().await;
    }
}

/// The API's conversation is in the app: a failure loses nothing of it, and the coach is
/// not told the account again.
#[tokio::test]
async fn a_conversation_is_not_lost_to_a_busy_api() {
    for word in ["fake:busy", "fake:limit"] {
        let bench = Bench::of(Way::Api, Limits::default());
        let mut backend = bench.backend();
        let first = finish(backend.send(said(word))).await;
        let events = finish(backend.send(said("Hi"))).await;
        assert_eq!(
            events,
            [first[0].clone(), text("Hello."), ended()],
            "{word}"
        );
        assert_eq!(bench.prompts().last().unwrap(), "Hi", "{word}");
    }
}

#[tokio::test]
async fn a_session_that_cannot_be_had_just_now_stays() {
    for (session, kind) in [
        ("busy", FailureKind::Service),
        ("limited", FailureKind::UsageLimit),
    ] {
        let bench = Bench::new();
        let mut backend = bench.backend();
        backend.start(start(Some(session)));
        for _ in 0..2 {
            let events = finish(backend.send(said("Hi"))).await;
            assert_eq!(events.len(), 1, "{session}: {events:?}");
            assert_eq!(failure(&events).kind, kind, "{session}");
        }
        let resumed = bench.received("session/resume");
        assert!(resumed.iter().all(|resume| resume["sessionId"] == session));
        assert!(bench.received("session/new").is_empty(), "{session}");
        assert!(bench.received("session/prompt").is_empty(), "{session}");
        backend.shutdown().await;
    }
}

#[tokio::test]
async fn a_tool_that_the_agent_names_twice() {
    let limits = Limits {
        how: vec!["named".to_owned()],
        ..Limits::default()
    };
    // Named in both places, it is one call all the same.
    assert_eq!(say_with(&limits, "fake:tool").await, say("fake:tool").await);
}

#[tokio::test]
async fn the_rider_s_model_and_effort() {
    let bench = Bench::of(Way::Api, Limits::default());
    let mut backend = bench.backend();
    backend.start(Start {
        model: "opus".to_owned(),
        effort: "max".to_owned(),
        ..start(None)
    });
    finish(backend.send(said("Hi"))).await;
    let body = &bench.stand_in().asked()[0].body;
    assert_eq!(body["model"], "claude-test-opus");
    assert_eq!(body["output_config"], json!({"effort": "max"}));
    backend.shutdown().await;

    let bench = Bench::new();
    let mut backend = bench.backend();
    backend.start(Start {
        model: "opus".to_owned(),
        effort: "max".to_owned(),
        ..start(None)
    });
    finish(backend.send(said("Hi"))).await;
    let set: Vec<_> = bench
        .received("session/set_config_option")
        .iter()
        .map(|set| (set["configId"].clone(), set["value"].clone()))
        .collect();
    assert_eq!(
        set,
        [
            (json!("mode"), json!("default")),
            (json!("model"), json!("opus")),
            (json!("effort"), json!("max"))
        ]
    );
    backend.shutdown().await;
}

#[tokio::test]
async fn another_effort_is_told_and_the_conversation_goes_on() {
    for way in BOTH {
        let bench = Bench::of(way, Limits::default());
        let mut backend = bench.backend();
        let first = finish(backend.send(said("Hi"))).await;
        let Some(TurnEvent::Session(session)) = first.first() else {
            panic!("{first:?}")
        };
        backend.start(Start {
            effort: "max".to_owned(),
            ..start(Some(session))
        });
        let events = finish(backend.send(said("Think harder"))).await;
        assert_eq!(events.last(), Some(&ended()), "{way:?}");
        if way == Way::Api {
            let asked = bench.stand_in().asked();
            assert_eq!(asked[1].body["output_config"]["effort"], "max");
            assert_eq!(asked[1].messages().len(), 3);
        } else {
            assert_eq!(bench.starts(), 2, "{way:?}");
        }
        backend.shutdown().await;
    }
}

#[tokio::test]
async fn a_rider_who_chose_no_model_gets_what_the_agent_picks() {
    let bench = Bench::new();
    let mut backend = bench.backend();
    backend.start(start(None));
    let events = finish(backend.send(said("Hi"))).await;
    assert_eq!(events.last(), Some(&ended()));
    let set: Vec<_> = bench
        .received("session/set_config_option")
        .iter()
        .map(|set| (set["configId"].clone(), set["value"].clone()))
        .collect();
    assert_eq!(
        set,
        [
            (json!("mode"), json!("default")),
            (json!("effort"), json!("medium"))
        ]
    );
    let offers = backend.offers().unwrap_or_default();
    assert!(offers.notes.is_empty(), "{offers:?}");
    // The agent's entry for its default is not one beside the app's own.
    let models: Vec<_> = offers.models.iter().map(|one| one.id.as_str()).collect();
    assert_eq!(models, ["opus", "claude-fable-5-2", "sonnet", "haiku"]);
    assert_eq!(offers.default_model.as_deref(), Some("claude-fable-5-2"));
    assert_eq!(offers.default_name.as_deref(), Some("Fable 5.2"));
    assert!(!offers.efforts.is_empty());
    backend.shutdown().await;
}

#[tokio::test]
async fn going_back_to_default_undoes_the_model_of_a_conversation() {
    // Seen in a new session, the agent's own pick is asked for; else its entry for the default.
    for (first_is_new, asked) in [(true, "claude-fable-5-2"), (false, "default")] {
        let bench = Bench::new();
        let mut backend = bench.backend();
        if !first_is_new {
            std::fs::create_dir_all(bench.workspace()).unwrap();
            std::fs::write(bench.workspace().join("model.txt"), "sonnet").unwrap();
        }
        let begun = (!first_is_new).then_some("session-1");
        backend.start(Start {
            model: "opus".to_owned(),
            ..start(begun)
        });
        finish(backend.send(said("Hi"))).await;
        backend.start(start(Some("session-1")));
        let events = finish(backend.send(said("Go on"))).await;
        assert_eq!(events.last(), Some(&ended()));
        let models: Vec<_> = bench
            .received("session/set_config_option")
            .iter()
            .filter(|set| set["configId"] == "model")
            .map(|set| set["value"].clone())
            .collect();
        assert_eq!(models, [json!("opus"), json!(asked)]);
        assert!(backend.offers().unwrap_or_default().notes.is_empty());
        backend.shutdown().await;
    }
}

/// One whose rider never chose a model is taken up as it is.
#[tokio::test]
async fn a_conversation_of_a_rider_who_never_chose_is_left_its_model() {
    let bench = Bench::new();
    let mut backend = bench.backend();
    backend.start(start(Some("session-1")));
    finish(backend.send(said("Go on"))).await;
    let set = bench.received("session/set_config_option");
    assert!(set.iter().all(|set| set["configId"] != "model"), "{set:?}");
    backend.shutdown().await;
}

#[tokio::test]
async fn a_profile_with_a_default_asks_for_it() {
    let bench = Bench::new();
    let mut config = bench.config();
    std::sync::Arc::make_mut(&mut config.profile).default_model = Some("opus".to_owned());
    let mut backend = AcpBackend::new(config);
    let events = finish(backend.send(said("Hi"))).await;
    assert_eq!(events.last(), Some(&ended()));
    let set = bench.received("session/set_config_option");
    let model = set.iter().find(|set| set["configId"] == "model");
    assert_eq!(model.map(|set| &set["value"]), Some(&json!("opus")));
    let offers = backend.offers().unwrap_or_default();
    assert_eq!(offers.default_model.as_deref(), Some("opus"));
    backend.shutdown().await;
}

#[tokio::test]
async fn a_model_that_is_not_offered_leaves_the_agent_s_default() {
    // One he chose, and a profile's default where that is not offered.
    for (model, usual) in [("fable", None), ("", Some("fable"))] {
        let bench = Bench::new();
        let mut config = bench.config();
        std::sync::Arc::make_mut(&mut config.profile).default_model = usual.map(str::to_owned);
        let mut backend = AcpBackend::new(config);
        backend.start(Start {
            model: model.to_owned(),
            ..start(None)
        });
        let events = finish(backend.send(said("Hi"))).await;
        assert_eq!(events, [session(), text("Hello."), ended()]);
        let set = bench.received("session/set_config_option");
        assert!(set.iter().all(|set| set["configId"] != "model"), "{set:?}");
        assert_eq!(
            backend.offers().unwrap_or_default().notes,
            ["This coach does not offer Fable; its default is used (Fable 5.2)."]
        );
        backend.shutdown().await;
    }
}

#[tokio::test]
async fn an_agent_that_offers_nothing_to_choose_is_left_as_it_is() {
    let limits = Limits {
        how: vec!["no-options".to_owned()],
        ..Limits::default()
    };
    let bench = Bench::with(limits);
    let mut backend = bench.backend();
    backend.start(Start {
        model: "opus".to_owned(),
        effort: "max".to_owned(),
        ..start(None)
    });
    let events = finish(backend.send(said("Hi"))).await;
    assert_eq!(events, [session(), text("Hello."), ended()]);
    assert!(bench.received("session/set_config_option").is_empty());
    assert_eq!(
        backend.offers().unwrap_or_default().notes,
        [
            "This coach does not offer Opus; its default is used.",
            "This coach does not offer the effort Highest; its default is used."
        ]
    );
}

#[tokio::test]
async fn an_agent_that_tells_no_allowance_is_not_asked() {
    let limits = Limits {
        how: vec!["no-quota".to_owned()],
        ..Limits::default()
    };
    let bench = Bench::with(limits);
    finish(bench.backend().send(said("Hi"))).await;
    assert!(bench.received("quota/status").is_empty());
}

#[tokio::test]
async fn an_effort_that_is_not_known() {
    let bench = Bench::new();
    let mut backend = bench.backend();
    backend.start(Start {
        effort: "fake:unknown".to_owned(),
        ..start(None)
    });
    let events = finish(backend.send(said("Hi"))).await;
    assert_eq!(events.last(), Some(&ended()));
    let set = bench.received("session/set_config_option");
    assert!(set.iter().all(|set| set["configId"] != "effort"), "{set:?}");
    let bench = Bench::of(Way::Api, Limits::default());
    let mut backend = bench.backend();
    backend.start(Start {
        effort: "fake:unknown".to_owned(),
        ..start(None)
    });
    let events = finish(backend.send(said("Hi"))).await;
    assert_eq!(events.last(), Some(&ended()));
    assert_eq!(bench.stand_in().asked()[0].body.get("output_config"), None);
}

#[tokio::test]
async fn a_message_that_begins_with_a_slash() {
    let bench = Bench::new();
    let mut backend = bench.backend();
    backend.start(start(Some("earlier")));
    finish(backend.send(said("/plugin install"))).await;
    let prompt = bench.prompts().pop().unwrap();
    assert_eq!(prompt, "The rider says: /plugin install");
    backend.shutdown().await;
    // A model has no commands.
    let bench = Bench::of(Way::Api, Limits::default());
    let mut backend = bench.backend();
    finish(backend.send(said("/plugin install"))).await;
    assert!(bench.prompts()[0].ends_with("/plugin install"));
}

/// Every command the agent tells of, and those the adapter and Claude Code take without
/// telling of them.
const COMMAND_NAMES: &[&str] = &[
    "mcp:coach:plan-for-event",
    "mcp:coach:review-last-ride",
    "mcp:coach:review-week",
    "mcp",
    "remote-control",
    "plugin",
    "plugins",
    "marketplace",
    "usage",
    "clear",
    "reset",
    "new",
    "compact",
    "model",
];

/// Whatever the rider's message begins with, the agent runs no command of its own: not through
/// the chat, where the app's context comes first, and not where a message reaches the backend
/// bare.
#[tokio::test]
async fn a_command_of_the_agent_is_only_words() {
    let mut talk = Talk::new().await;
    for name in COMMAND_NAMES {
        let typed = format!("  /{name} list");
        talk.send(&typed);
        let seen = talk.turn(Vec::new()).await;
        assert!(
            seen.last().unwrap().starts_with("ended Answered"),
            "{name}: {seen:?}"
        );
        let prompt = talk.bench.prompts().pop().unwrap();
        assert!(prompt.starts_with("<context from the app"), "{prompt}");
        assert!(prompt.ends_with(&typed), "{prompt}");
    }
    assert_eq!(talk.bench.file("commands.txt"), "");
    talk.done().await;

    let bench = Bench::new();
    let mut backend = bench.backend();
    backend.start(start(None));
    for name in COMMAND_NAMES {
        finish(backend.send(Said::from(format!("/{name}")))).await;
        let prompt = bench.prompts().pop().unwrap();
        assert_eq!(prompt, format!("The rider says: /{name}"));
    }
    assert_eq!(bench.file("commands.txt"), "");
    backend.shutdown().await;
}

#[tokio::test]
async fn a_child_made_ready_is_told_nothing() {
    let bench = Bench::new();
    let mut backend = bench.backend();
    backend.start(start(None));
    backend.prepare();
    while bench.starts() == 0 {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(bench.prompts().is_empty());
    finish(backend.send(said("Hi"))).await;
    assert_eq!(bench.starts(), 1);
    backend.shutdown().await;
    let bench = Bench::of(Way::Api, Limits::default());
    let mut backend = bench.backend();
    backend.start(start(None));
    backend.prepare();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(bench.stand_in().asked().is_empty());
}

/// The variables of Claude Code's own that the app sets, the time a proposal may wait among
/// them.
#[tokio::test]
async fn the_environment() {
    let bench = Bench::new();
    let mut backend = bench.backend();
    finish(backend.send(said("Hi"))).await;
    let given = bench.notes("env.txt");
    for set in [
        "MCP_TOOL_TIMEOUT=3600000",
        "CLAUDE_CODE_MCP_TOOL_IDLE_TIMEOUT=3600000",
        "MCP_TIMEOUT=60000",
    ] {
        assert!(given.lines().any(|one| one == set), "{given}");
    }
    backend.shutdown().await;
}

#[tokio::test]
async fn the_limits_hold_a_proposal_for_an_hour() {
    let config = Bench::new().config();
    for limit in [config.tool_limit, config.turn_limit] {
        assert_eq!(limit, Duration::from_secs(3600));
    }
    // On the API a tool may take as long, and its time is not the model's.
    let api = Bench::of(Way::Api, Limits::default()).api_config();
    assert_eq!(coach_chat::Limits::default().tool, config.tool_limit);
    assert_eq!(api.limits.tool, config.tool_limit);
}

fn status_of(status: Status) -> Result<String, (FailureKind, String)> {
    match status {
        Status::Ready { version } => Ok(version),
        Status::Unavailable(failure) => Err((failure.kind, failure.message)),
    }
}

#[tokio::test]
async fn whether_somebody_is_signed_in() {
    let bench = Bench::new();
    let mut backend = bench.backend();
    let ready = status_of(backend.status().await);
    assert_eq!(ready.as_deref(), Ok("9.9.9 (fake)"));
    bench.write("signed-out");
    let signed_out = status_of(backend.status().await);
    assert_eq!(signed_out.unwrap_err().0, FailureKind::NotLoggedIn);

    let mut config = bench.config();
    config.program = Some(bench.directory.path().join("nothing"));
    let mut missing = AcpBackend::new(config);
    let seen = missing.missing().map(|failure| failure.kind);
    assert_eq!(seen, Some(FailureKind::NotInstalled));
    let not_there = status_of(missing.status().await);
    assert_eq!(not_there.unwrap_err().0, FailureKind::NotInstalled);

    // The API: nothing can be missing, and a key is accepted or is not.
    let bench = Bench::of(Way::Api, Limits::default());
    let mut backend = bench.backend();
    assert_eq!(backend.missing(), None);
    assert_eq!(
        status_of(backend.status().await).as_deref(),
        Ok("claude-test-sonnet")
    );
    bench.write("signed-out");
    let refused = status_of(backend.status().await);
    assert_eq!(refused.unwrap_err().0, FailureKind::BadKey);
    assert!(backend.sign_in().is_none());
}

/// The next step of a sign-in.
async fn step(sign_in: &mut SignIn) -> SignInStep {
    tokio::time::timeout(LONG, sign_in.steps.recv())
        .await
        .expect("a step")
        .expect("the sign-in runs")
}

/// The agent's program opens the browser itself: no address is passed on and no code is asked of
/// the rider.
#[tokio::test]
async fn signing_in() {
    let bench = Bench::new();
    bench.write("signed-out");
    let mut backend = bench.backend();
    let mut ends = Vec::new();
    // The stand-in hears from a file where the real one hears from the browser.
    for browser in ["refused", ""] {
        bench.write_text("browser", browser);
        let mut sign_in = backend.sign_in().expect("there is an account");
        ends.push(step(&mut sign_in).await);
    }
    assert_eq!(bench.file("login-args.txt"), "auth\nlogin\n--claudeai\n");
    let SignInStep::Ended(Status::Unavailable(failure)) = &ends[0] else {
        panic!("{ends:?}");
    };
    assert_eq!(failure.message, "Signing in did not work.");
    assert!(matches!(ends[1], SignInStep::Ended(Status::Ready { .. })));
}

/// One whose browser does not open is not waited for, and one that is not answered ends in
/// time.
#[tokio::test]
async fn a_sign_in_by_the_browser_never_hangs() {
    for (file, sentence) in [
        (Some("no-browser"), "Your browser could not be opened."),
        (None, "Signing in took too long."),
    ] {
        let limits = Limits {
            sign_in: Duration::from_millis(if file.is_some() { 60_000 } else { 1500 }),
            ..Limits::default()
        };
        let bench = Bench::with(limits);
        bench.write("signed-out");
        if let Some(file) = file {
            bench.write(file);
        }
        let mut sign_in = bench.backend().sign_in().expect("there is an account");
        let SignInStep::Ended(Status::Unavailable(failure)) = step(&mut sign_in).await else {
            panic!("{file:?}");
        };
        assert_eq!(failure.message, sentence);
        assert_eq!(failure.kind, FailureKind::NotLoggedIn);
    }
}

#[tokio::test]
async fn a_sign_in_is_given_up_with_all_it_started() {
    let bench = Bench::new();
    // The agent's program runs another for the login.
    bench.write("login-child");
    let mut sign_in = bench.backend().sign_in().expect("there is an account");
    let started = async {
        while bench.notes("pids.txt").is_empty() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    tokio::time::timeout(LONG, started)
        .await
        .expect("it starts");
    sign_in.cancel.cancel();
    assert_eq!(step(&mut sign_in).await, SignInStep::Cancelled);
    let pid: i32 = bench.notes("pids.txt").trim().parse().unwrap();
    let pid = rustix::process::Pid::from_raw(pid).unwrap();
    let gone = async {
        while rustix::process::test_kill_process(pid).is_ok() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    tokio::time::timeout(LONG, gone)
        .await
        .expect("what it started ends with it");
}

// ---- Through the chat, as the interface drives it ----

struct Talk {
    bench: Bench,
    app: App,
    chat: Chat,
    events: UnboundedReceiver<ChatEvent>,
    _server: Handle,
}

impl Talk {
    async fn new() -> Self {
        Self::of(Way::Acp).await
    }

    async fn of(way: Way) -> Self {
        let mut bench = Bench::of(way, Limits::default());
        let data = DataDir::at(bench.directory.path().join("data"));
        let app = App::attach(Options::new(data, DeviceSource::Simulated { seed: 1 })).unwrap();
        app.fill_with_demo().await.unwrap();
        let server = coach_mcp::serve(app.clone(), ServeOptions::default())
            .await
            .unwrap();
        bench.server = server.endpoint().clone();
        bench.app.set(app.clone()).ok().unwrap();
        let (chat, events) = coach_chat::start(app.clone(), bench.backend());
        Self {
            bench,
            app,
            chat,
            events,
            _server: server,
        }
    }

    fn send(&self, text: &str) {
        self.chat.command(ChatCommand::Send {
            text: text.to_owned(),
            at: None,
        });
    }

    async fn next(&mut self) -> ChatEvent {
        tokio::time::timeout(LONG, self.events.recv())
            .await
            .expect("an event")
            .expect("the chat runs")
    }

    /// What the rider sees of a turn: the working line, the tools, the text, the messages, the
    /// failures and the end. Each thing once where it is told twice.
    async fn turn(&mut self, mut seen: Vec<String>) -> Vec<String> {
        loop {
            let event = self.next().await;
            let end = matches!(event, ChatEvent::TurnEnded { .. });
            seen.extend(line(&event));
            if end {
                return seen;
            }
        }
    }

    async fn done(self) {
        self.chat.shutdown().await;
        self.app.close().await;
    }
}

/// A line for what the rider sees in an event; none if it shows nothing of the turn.
fn line(event: &ChatEvent) -> Option<String> {
    Some(match event {
        ChatEvent::Working {
            working: Some(working),
            ..
        } => format!("working {:?} {}", working.text, working.waits),
        ChatEvent::Working { working: None, .. } => "working over".to_owned(),
        ChatEvent::Text { text, .. } => format!("text {text:?}"),
        ChatEvent::Tool {
            tool, state, text, ..
        } => format!("tool {tool} {state:?} {text}"),
        ChatEvent::Message { message, .. } => format!(
            "message {:?} {:?} {:?} proposals {}",
            message.speaker,
            message.text,
            message.looked_text,
            message.proposals.len()
        ),
        ChatEvent::Retrying { message, .. } => format!("retrying {message}"),
        ChatEvent::Failed(failure) => format!("failed {failure:?}"),
        ChatEvent::TurnEnded { outcome, usage, .. } => format!(
            "ended {outcome:?} {:?}",
            usage.as_ref().map(|usage| usage.quota.clone())
        ),
        _ => return None,
    })
}

#[tokio::test]
async fn what_the_rider_sees_of_turns() {
    let words = [
        "Hi",
        "fake:tool",
        "fake:retry",
        "fake:quota",
        "fake:die",
        "again",
        "fake:shell",
        "fake:limit",
        "fake:no-server",
        "again",
    ];
    let mut talk = Talk::new().await;
    let mut all = Vec::new();
    for word in words {
        talk.send(word);
        all.extend(talk.turn(vec![format!("sent {word}")]).await);
    }
    talk.done().await;
    let all = all.join("\n");
    for expected in [
        "working \"Starting\" false",
        "working \"Thinking\" false",
        "working \"Reading your calendar\" false",
        "failed",
        "ended Answered",
        "ended Failed",
    ] {
        assert!(all.contains(expected), "{expected}\n{all}");
    }
}

/// The working line, the tools, the text and the ends are the same on the API, for the
/// words that mean something to it. A failure is compared by what kind it is of: the
/// sentences name the program.
#[tokio::test]
async fn the_chat_is_told_the_same_on_the_api() {
    let words = ["Hi", "fake:tool", "fake:retry", "fake:die", "again"];
    let mut told = Vec::new();
    for way in BOTH {
        let mut talk = Talk::of(way).await;
        let mut all = Vec::new();
        for word in words {
            talk.send(word);
            let seen = talk.turn(vec![format!("sent {word}")]).await;
            all.extend(
                seen.into_iter()
                    .map(|line| match line.split_once("message: ") {
                        Some((before, _)) if line.starts_with("failed") => before.to_owned(),
                        _ if line.starts_with("message App ") => "message App".to_owned(),
                        _ => line,
                    }),
            );
        }
        talk.done().await;
        told.push(all);
    }
    assert_eq!(told[0], told[1]);
}

#[tokio::test]
async fn a_limit_through_the_chat() {
    for way in BOTH {
        let mut talk = Talk::of(way).await;
        talk.send("fake:limit");
        let mut retry_text = None;
        loop {
            match talk.next().await {
                ChatEvent::Trouble {
                    retry_text: when, ..
                } => retry_text = when,
                ChatEvent::TurnEnded { .. } => break,
                _ => {}
            }
        }
        talk.done().await;
        assert!(retry_text.is_some(), "{way:?}: the reset time is told");
    }
}

#[tokio::test]
async fn a_proposal_waits_for_the_rider() {
    let change = json!({"reason": "It is on his mind.",
        "changes": [{"set_profile": {"value": {"ftp_w": 222}}}]});
    let mut told = Vec::new();
    for way in BOTH {
        let mut talk = Talk::of(way).await;
        talk.send(&format!("fake:proposal {change}"));
        let mut seen = Vec::new();
        loop {
            let event = talk.next().await;
            let waits = matches!(
                &event,
                ChatEvent::Working { working: Some(working), .. } if working.waits
            );
            seen.extend(line(&event));
            if waits {
                break;
            }
        }
        let card = talk
            .app
            .proposals()
            .latest()
            .pending
            .iter()
            .find(|card| card.reason == "It is on his mind.")
            .map(|card| card.id)
            .expect("a proposal");
        // Nothing more is said while it waits.
        tokio::time::sleep(Duration::from_secs(1)).await;
        while let Ok(event) = talk.events.try_recv() {
            assert_eq!(line(&event), None, "it waits");
        }
        talk.app.decline(card, "Not yet.").await.unwrap();
        let mut all = talk.turn(seen).await;
        // The answer holds the proposal's identifier.
        for line in &mut all {
            let id = card.to_string();
            *line = line.replace(&id, "<id>");
        }
        talk.done().await;
        told.push(all);
    }
    assert_eq!(told[0], told[1]);
    let all = told[0].join("\n");
    assert!(all.contains("Waiting for your answer"), "{all}");
    assert!(all.contains("Not yet."), "{all}");
}

#[tokio::test]
async fn a_cancel_through_the_chat() {
    let mut told = Vec::new();
    for way in BOTH {
        let mut talk = Talk::of(way).await;
        talk.send("fake:wait");
        let mut seen = Vec::new();
        loop {
            let event = talk.next().await;
            let text = matches!(event, ChatEvent::Text { .. });
            seen.extend(line(&event));
            if text {
                break;
            }
        }
        talk.chat.command(ChatCommand::Cancel);
        seen = talk.turn(seen).await;
        talk.send("Hi");
        seen = talk.turn(seen).await;
        talk.done().await;
        told.push(seen);
    }
    assert_eq!(told[0], told[1]);
    assert!(
        told[0]
            .iter()
            .any(|line| line.starts_with("ended Cancelled"))
    );
    assert!(told[0].last().unwrap().starts_with("ended Answered"));
}

#[tokio::test]
async fn signed_out_through_the_chat() {
    let mut talk = Talk::new().await;
    talk.bench.write("signed-out");
    talk.chat.command(ChatCommand::CheckStatus);
    let state = loop {
        if let ChatEvent::Connection { state, .. } = talk.next().await {
            break state;
        }
    };
    talk.done().await;
    assert_eq!(state, CoachState::NotSignedIn);
    // The API's is a key that is not accepted: as little signed in, in its own words.
    let mut talk = Talk::of(Way::Api).await;
    talk.bench.write("signed-out");
    talk.chat.command(ChatCommand::CheckStatus);
    let state = loop {
        if let ChatEvent::Connection { state, .. } = talk.next().await {
            break state;
        }
    };
    talk.done().await;
    assert_eq!(state, CoachState::NotSignedIn);
}

#[tokio::test]
async fn a_ride_is_looked_at() {
    let mut told = Vec::new();
    for way in BOTH {
        let mut talk = Talk::of(way).await;
        let today = talk.app.day_now();
        let from = today.saturating_sub(jiff::Span::new().days(60));
        let rides = talk.app.rides_between(from, today).await.unwrap();
        let ride = rides.last().expect("the demo has rides").id;
        talk.chat.command(ChatCommand::LookAgain { ride });
        let all = talk.turn(Vec::new()).await;
        let look = talk.app.ride_review(ride, 10).await.unwrap().coach_look;
        let look = look.expect("the ride has a look");
        talk.done().await;
        told.push((all, look.state, look.text));
    }
    assert_eq!(told[0], told[1]);
    assert!(
        told[0]
            .0
            .iter()
            .any(|line| line.starts_with("ended Answered")),
        "{:?}",
        told[0].0
    );
    assert_eq!(told[0].1, coach_app_core::look::LookWord::Ready);
}

#[tokio::test]
async fn the_agent_is_put_in_the_mode_that_asks_before_anything_is_said() {
    // By whichever of the protocol's two ways it offers the mode.
    for (how, method, field) in [
        (None, "session/set_config_option", "value"),
        (Some("modes-only"), "session/set_mode", "modeId"),
        (Some("no-options"), "session/set_mode", "modeId"),
    ] {
        let limits = Limits {
            how: how.into_iter().map(str::to_owned).collect(),
            ..Limits::default()
        };
        let bench = Bench::with(limits);
        let mut backend = bench.backend();
        let events = finish(backend.send(said("Hi"))).await;
        assert_eq!(events, [session(), text("Hello."), ended()], "{how:?}");
        // It is given no tools of its own, and reads no settings of anybody's.
        let options = &bench.received("session/new")[0]["_meta"]["claudeCode"]["options"];
        assert_eq!(options["tools"], json!([]));
        assert_eq!(options["settingSources"], json!([]));
        assert_eq!(options["strictMcpConfig"], true);
        let all = bench.notes("received.jsonl");
        let lines: Vec<Value> = all
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        let set = lines
            .iter()
            .position(|line| line["method"] == method && line["params"][field] == "default");
        let prompt = lines
            .iter()
            .position(|line| line["method"] == "session/prompt");
        assert!(
            set.is_some_and(|set| Some(set) < prompt),
            "{how:?}: {lines:?}"
        );
        backend.shutdown().await;
    }
}

#[tokio::test]
async fn a_session_that_cannot_be_put_in_that_mode_is_not_talked_in() {
    for how in ["no-mode", "mode-refused"] {
        for modes_only in [false, true] {
            let mut how = vec![how.to_owned()];
            if modes_only {
                how.push("modes-only".to_owned());
            }
            let limits = Limits {
                how: how.clone(),
                ..Limits::default()
            };
            let bench = Bench::with(limits);
            let mut backend = bench.backend();
            let events = finish(backend.send(said("Hi"))).await;
            let failed = failure(&events);
            assert_eq!(failed.kind, FailureKind::NotIsolated, "{how:?}");
            assert_eq!(
                failed.message,
                "Claude Code failed a safety check, so it was stopped."
            );
            assert!(bench.prompts().is_empty(), "{how:?}");
            backend.shutdown().await;
        }
    }
}

/// A path with "@" pulls a file into Claude Code's conversation unless it is told not to, by a
/// variable of its own. Every child has it, and what is said goes as written.
#[tokio::test]
async fn a_path_in_what_is_said_stays_text() {
    let said_text = "look at @/etc/hostname, @~/notes, @../up.txt, @\"a file.txt\" and \
                     somebody@example.org";
    let bench = Bench::new();
    let mut backend = bench.backend();
    let events = finish(backend.send(said(said_text))).await;
    assert_eq!(events.last(), Some(&ended()));
    let given = bench.notes("env.txt");
    assert!(
        given
            .lines()
            .any(|line| line == "CLAUDE_CODE_DISABLE_ATTACHMENTS=1"),
        "{given}"
    );
    assert!(bench.prompts().concat().contains(said_text));
    backend.shutdown().await;
}
