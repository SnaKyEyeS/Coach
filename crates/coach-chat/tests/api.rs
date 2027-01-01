//! The coach on a model's API with a key, against a stand-in of the API on this computer
//! and the app's real tools on a data directory of its own.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod api_stand_in;

use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use api_stand_in::{
    Asked, Reply, StandIn, Step, answer, calls, said, start_message, stop, stop_after, text_block,
    thinking_block, tool_block,
};
use coach_app_core::{App, DataDir, DeviceSource, Options};
use coach_chat::{
    ApiBackend, ApiConfig, ApiKey, ChatBackend, Failure, FailureKind, Remedy, Said, Start, Status,
    Turn, TurnEvent,
};
use coach_mcp::{ServeOptions, Toolbox};
use serde_json::{Value, json};
use tempfile::TempDir;
use tokio_util::sync::CancellationToken;

/// Obviously no key.
const KEY: &str = "sk-test-not-a-real-key-000";
const LONG: Duration = Duration::from_secs(60);

// What the libraries below write to a log, at every level.

static LOGGED: Mutex<String> = Mutex::new(String::new());

struct Catch;

impl log::Log for Catch {
    fn enabled(&self, _: &log::Metadata<'_>) -> bool {
        true
    }

    fn log(&self, record: &log::Record<'_>) {
        let mut logged = LOGGED.lock().unwrap();
        logged.push_str(&format!("{} {}\n", record.target(), record.args()));
    }

    fn flush(&self) {}
}

fn catch_the_log() {
    static CAUGHT: OnceLock<()> = OnceLock::new();
    CAUGHT.get_or_init(|| {
        log::set_logger(&Catch).unwrap();
        log::set_max_level(log::LevelFilter::Trace);
    });
}

struct Bench {
    stand_in: StandIn,
    app: App,
    toolbox: Toolbox,
    _root: TempDir,
}

impl Bench {
    async fn new(stand_in: StandIn) -> Self {
        catch_the_log();
        let root = tempfile::tempdir().unwrap();
        let data = DataDir::at(root.path().join("data"));
        let app = App::attach(Options::new(data, DeviceSource::Simulated { seed: 1 })).unwrap();
        let options = ServeOptions {
            answer_wait: Some(Duration::from_secs(60)),
        };
        let toolbox = Toolbox::new(app.clone(), options, CancellationToken::new());
        Self {
            stand_in,
            app,
            toolbox,
            _root: root,
        }
    }

    fn config(&self) -> ApiConfig {
        let key = ApiKey::new(KEY, &self.stand_in.address).unwrap();
        let mut config = ApiConfig::anthropic(key, "claude-test-1");
        config.limits.retry_pause = Duration::from_millis(20);
        config.limits.interrupt = Duration::from_millis(500);
        config
    }

    fn backend(&self) -> ApiBackend {
        ApiBackend::new(self.config(), self.toolbox.clone())
    }

    fn backend_with(&self, change: impl FnOnce(&mut ApiConfig)) -> ApiBackend {
        let mut config = self.config();
        change(&mut config);
        ApiBackend::new(config, self.toolbox.clone())
    }

    async fn journal(&self) -> Vec<(String, String)> {
        let calls = self.app.coach_calls(100).await.unwrap();
        let calls = calls.into_iter().rev();
        calls.map(|call| (call.tool, call.outcome)).collect()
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
    // Nothing of the key is in anything that the backend says.
    assert!(!format!("{events:?}").contains(KEY), "{events:?}");
    // What each request took is asked of in `api_cures.rs`.
    events.retain(|event| !matches!(event, TurnEvent::Spent { .. }));
    events
}

/// The events up to the first that is so.
async fn until(turn: &mut Turn, is: impl Fn(&TurnEvent) -> bool) {
    loop {
        let event = tokio::time::timeout(LONG, turn.events.recv()).await;
        let event = event.expect("an event").expect("the turn goes on");
        if is(&event) {
            return;
        }
    }
}

async fn send(backend: &mut ApiBackend, text: &str) -> Vec<TurnEvent> {
    finish(backend.send(Said::from(text))).await
}

fn failure(events: &[TurnEvent]) -> &Failure {
    match events.last() {
        Some(TurnEvent::Failed(failure)) => failure,
        _ => panic!("{events:?}"),
    }
}

/// The events without the name of the session, which is new each time.
fn rest(events: &[TurnEvent]) -> &[TurnEvent] {
    match events.first() {
        Some(TurnEvent::Session(_)) => &events[1..],
        _ => events,
    }
}

fn session_of(events: &[TurnEvent]) -> String {
    match events.first() {
        Some(TurnEvent::Session(session)) => session.clone(),
        _ => panic!("{events:?}"),
    }
}

fn text(text: &str) -> TurnEvent {
    TurnEvent::Text(text.to_owned())
}

fn is_ended(event: Option<&TurnEvent>) -> bool {
    matches!(event, Some(TurnEvent::Ended(_)))
}

/// What the API asks of a history: it begins with the rider's side, and every call of a
/// tool has its result at the start of the message that follows.
fn check_history(asked: &Asked) {
    let messages = asked.messages();
    assert_eq!(messages.first().map(|m| &m["role"]), Some(&json!("user")));
    let ids = |message: &Value, kind: &str, id: &str| -> Vec<String> {
        let blocks = message["content"].as_array().cloned().unwrap_or_default();
        blocks
            .iter()
            .filter(|block| block["type"] == kind)
            .map(|block| block[id].as_str().unwrap().to_owned())
            .collect()
    };
    for (number, message) in messages.iter().enumerate() {
        assert!(!message["content"].as_array().unwrap().is_empty());
        let used = ids(message, "tool_use", "id");
        let answered = messages
            .get(number + 1)
            .map_or_else(Vec::new, |next| ids(next, "tool_result", "tool_use_id"));
        assert_eq!(used, answered, "{messages:#?}");
        for block in message["content"].as_array().unwrap() {
            if block["type"] == "text" {
                assert_ne!(block["text"], "", "{messages:#?}");
            }
            if block["type"] == "tool_use" {
                assert!(block["input"].is_object(), "{messages:#?}");
            }
        }
    }
}

/// Each request says again what the one before said, and then more.
fn check_append_only(asked: &[Asked]) {
    for pair in asked.windows(2) {
        let (before, after) = (pair[0].messages(), pair[1].messages());
        assert!(after.starts_with(&before), "{before:#?}\n{after:#?}");
    }
}

// ---- What is asked and what comes of it ----

#[tokio::test]
async fn an_answer_and_a_tool() {
    let stand_in = StandIn::in_turn(vec![
        answer(
            vec![
                thinking_block(0, "The calendar.", "sig-1"),
                text_block(1, &["Look", "ing."]),
                tool_block(2, "t1", "get_calendar", "{}"),
            ],
            "tool_use",
        ),
        said("Done."),
    ]);
    let bench = Bench::new(stand_in).await;
    let events = send(&mut bench.backend(), "Hi").await;
    let (call, tool) = ("t1".to_owned(), "get_calendar".to_owned());
    assert_eq!(
        rest(&events)[..5],
        [
            text("Look"),
            text("ing."),
            TurnEvent::ToolStarted {
                call: call.clone(),
                tool: tool.clone()
            },
            TurnEvent::ToolFinished {
                call,
                tool,
                failed: false
            },
            text("Done."),
        ]
    );
    let Some(TurnEvent::Ended(usage)) = events.last() else {
        panic!("{events:?}");
    };
    assert_eq!((usage.input_tokens, usage.output_tokens), (246, 20));
    assert_eq!(usage.quota, None);
    assert_eq!(
        bench.journal().await,
        [("get_calendar".into(), "ok".into())]
    );

    let asked = bench.stand_in.asked();
    assert_eq!(asked.len(), 2);
    let first = &asked[0];
    assert_eq!(
        (first.method.as_str(), first.path.as_str()),
        ("POST", "/v1/messages")
    );
    assert_eq!(first.header("x-api-key"), Some(KEY));
    assert_eq!(first.header("authorization"), None);
    assert_eq!(first.header("anthropic-version"), Some("2026-10-21"));
    let body = &first.body;
    assert_eq!(body["model"], "claude-test-1");
    assert_eq!(body["max_tokens"], 16_000);
    assert_eq!(body["stream"], true);
    assert_eq!(body.get("temperature"), None);
    assert_eq!(body.get("tool_choice"), None);
    // The instructions and the tools are kept by the service between requests.
    assert_eq!(body["cache_control"], json!({"type": "ephemeral"}));
    assert_eq!(
        body["system"][0]["cache_control"],
        json!({"type": "ephemeral"})
    );
    let system = body["system"][0]["text"].as_str().unwrap();
    assert!(system.starts_with(coach_mcp::brief()), "{system}");
    // The tools are the app's, as its server offers them, and stay as they are.
    let offered: Vec<Value> = bench
        .toolbox
        .list()
        .into_iter()
        .map(|tool| {
            json!({"name": tool.name, "description": tool.description,
                   "input_schema": tool.schema})
        })
        .collect();
    assert_eq!(body["tools"], json!(offered));
    assert_eq!(asked[1].body["tools"], body["tools"]);
    assert_eq!(asked[1].body["system"], body["system"]);

    // The model's own blocks go back as they came, its thought with its signature.
    let messages = asked[1].messages();
    assert_eq!(
        messages[1],
        json!({"role": "assistant", "content": [
            {"type": "thinking", "thinking": "The calendar.", "signature": "sig-1"},
            {"type": "text", "text": "Looking."},
            {"type": "tool_use", "id": "t1", "name": "get_calendar", "input": {}},
        ]})
    );
    let result = &messages[2]["content"][0];
    assert_eq!(result["type"], "tool_result");
    assert_eq!(result.get("is_error"), None);
    assert!(result["content"].as_str().unwrap().starts_with('{'));
    check_history(&asked[1]);
}

#[tokio::test]
async fn a_conversation_keeps_its_history_and_only_adds_to_it() {
    let bench = Bench::new(StandIn::in_turn(vec![
        calls("t1", "get_rider", "{}"),
        said("One."),
        said("Two."),
        said("Other."),
        said("Three."),
    ]))
    .await;
    let mut backend = bench.backend();
    let forgotten = |text: &str| Said {
        text: text.to_owned(),
        if_forgotten: Some("FTP 210 W.".to_owned()),
    };
    // Nothing is known of this conversation: the account of the rider goes with it.
    backend.start(Start {
        session: Some("of-another".into()),
        model: String::new(),
        effort: String::new(),
    });
    let first = finish(backend.send(forgotten("A"))).await;
    let session = session_of(&first);
    assert_ne!(session, "of-another");
    let second = finish(backend.send(forgotten("B"))).await;
    assert_eq!(session_of(&second), session);
    let asked = bench.stand_in.asked();
    check_append_only(&asked);
    asked.iter().for_each(check_history);
    let words = |asked: &Asked| asked.last_said().0;
    assert!(words(&asked[0]).contains("FTP 210 W."), "{asked:#?}");
    // It remembers: nothing is told again.
    assert_eq!(words(&asked[2]), "B");

    // Another conversation has its own history, and the first is there afterwards.
    let start = |session: Option<&str>| Start {
        session: session.map(str::to_owned),
        model: String::new(),
        effort: String::new(),
    };
    backend.start(start(None));
    let other = finish(backend.send(forgotten("C"))).await;
    assert_ne!(session_of(&other), session);
    assert_eq!(bench.stand_in.asked()[3].messages().len(), 1);
    backend.start(start(Some(&session)));
    backend.shutdown().await;
    let third = finish(backend.send(forgotten("D"))).await;
    assert_eq!(session_of(&third), session);
    let asked = bench.stand_in.asked();
    assert!(asked[4].messages().starts_with(&asked[2].messages()));
    assert_eq!(words(&asked[4]), "D");
}

#[tokio::test]
async fn the_model_and_the_effort() {
    let bench = Bench::new(StandIn::in_turn(vec![said("ok")])).await;
    let mut backend = bench.backend_with(|config| {
        config.models = vec![("opus".into(), "claude-test-big".into())];
    });
    let start = |model: &str, effort: &str| Start {
        session: None,
        model: model.into(),
        effort: effort.into(),
    };
    for (model, effort) in [("opus", "max"), ("sonnet", "fake:unknown"), ("", "")] {
        backend.start(start(model, effort));
        assert!(is_ended(send(&mut backend, "Hi").await.last()));
    }
    let bodies: Vec<Value> = bench.stand_in.asked().into_iter().map(|a| a.body).collect();
    assert_eq!(bodies[0]["model"], "claude-test-big");
    assert_eq!(bodies[0]["output_config"], json!({"effort": "max"}));
    assert_eq!(bodies[1]["model"], "claude-test-1");
    assert_eq!(bodies[1].get("output_config"), None);
    assert_eq!(bodies[2].get("output_config"), None);
    // A model that takes no effort is sent none.
    let mut backend = bench.backend_with(|config| config.sends_effort = false);
    backend.start(start("", "high"));
    send(&mut backend, "Hi").await;
    assert_eq!(bench.stand_in.asked()[3].body.get("output_config"), None);
}

#[tokio::test]
async fn getting_ready_asks_nothing() {
    let bench = Bench::new(StandIn::in_turn(vec![said("ok")])).await;
    let mut backend = bench.backend();
    backend.start(Start {
        session: None,
        model: String::new(),
        effort: String::new(),
    });
    backend.prepare();
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(bench.stand_in.asked().is_empty());
    assert_eq!(backend.missing(), None);
    assert!(backend.sign_in().is_none());
}

#[tokio::test]
async fn whether_the_key_and_the_model_are_taken() {
    let found = |reply: Reply| async {
        let bench = Bench::new(StandIn::in_turn(vec![reply])).await;
        let status = bench.backend().status().await;
        let asked = bench.stand_in.asked().pop().unwrap();
        assert_eq!(
            (asked.method.as_str(), asked.path.as_str()),
            ("GET", "/v1/models/claude-test-1")
        );
        assert_eq!(asked.header("x-api-key"), Some(KEY));
        assert!(!format!("{status:?}").contains(KEY));
        status
    };
    let model = Reply::body(200, json!({"type": "model", "id": "claude-test-1"}));
    let version = "claude-test-1".to_owned();
    assert_eq!(found(model).await, Status::Ready { version });
    for (status, kind, expected) in [
        (401, "authentication_error", FailureKind::BadKey),
        (404, "not_found_error", FailureKind::NoModel),
        (529, "overloaded_error", FailureKind::Service),
    ] {
        let reply = Reply::error(status, kind, KEY);
        let Status::Unavailable(failure) = found(reply).await else {
            panic!("{status}");
        };
        assert_eq!(failure.kind, expected);
        assert!(!failure.message.contains(KEY));
    }
}

// ---- Trying again ----

#[tokio::test]
async fn a_busy_service_is_tried_again_and_what_it_says_to_wait_is_waited() {
    let overloaded = || Reply::error(529, "overloaded_error", "Overloaded");
    let bench = Bench::new(StandIn::in_turn(vec![
        overloaded(),
        Reply::error(500, "api_error", "Internal").with("retry-after", "1"),
        said("ok"),
    ]))
    .await;
    let began = Instant::now();
    let events = send(&mut bench.backend(), "Hi").await;
    assert!(began.elapsed() >= Duration::from_secs(1));
    let retries = events
        .iter()
        .filter(|event| matches!(event, TurnEvent::Retrying(_)))
        .count();
    assert_eq!(retries, 2, "{events:?}");
    assert!(is_ended(events.last()), "{events:?}");
    let asked = bench.stand_in.asked();
    assert_eq!(asked.len(), 3);
    assert_eq!(asked[0].body, asked[2].body);

    // It is not tried for ever.
    let bench = Bench::new(StandIn::in_turn(vec![overloaded()])).await;
    let events = send(&mut bench.backend(), "Hi").await;
    assert_eq!(failure(&events).kind, FailureKind::Service);
    assert_eq!(bench.stand_in.asked().len(), 4);

    // Nor where the service says not to.
    let reply = overloaded().with("x-should-retry", "false");
    let bench = Bench::new(StandIn::in_turn(vec![reply])).await;
    send(&mut bench.backend(), "Hi").await;
    assert_eq!(bench.stand_in.asked().len(), 1);
}

#[tokio::test]
async fn a_wait_that_is_too_long_is_not_sat_out() {
    let reply = Reply::error(429, "rate_limit_error", "Slow down").with("retry-after", "3600");
    let bench = Bench::new(StandIn::in_turn(vec![reply])).await;
    let now = jiff::Timestamp::now().as_millisecond();
    let events = send(&mut bench.backend(), "Hi").await;
    let failure = failure(&events);
    assert_eq!(failure.kind, FailureKind::UsageLimit);
    let wait = failure.retry_at_unix_ms.expect("when") - now;
    assert!((3_590_000..3_610_000).contains(&wait), "{wait}");
    assert_eq!(bench.stand_in.asked().len(), 1);
}

#[tokio::test]
async fn a_key_or_a_bill_is_never_tried_again() {
    let spent = json!({"type": "error", "error": {"type": "rate_limit_error",
        "message": "spent", "details": {"error_code": "enforced_spend_limit_reached"}}});
    for (reply, kind) in [
        (
            Reply::error(401, "authentication_error", KEY),
            FailureKind::BadKey,
        ),
        (
            Reply::error(402, "billing_error", KEY),
            FailureKind::NoCredit,
        ),
        (
            Reply::error(403, "permission_error", KEY),
            FailureKind::NoPlan,
        ),
        (
            Reply::error(404, "not_found_error", KEY),
            FailureKind::NoModel,
        ),
        (Reply::body(429, spent), FailureKind::NoCredit),
        (
            Reply::error(
                400,
                "invalid_request_error",
                "Your credit balance is too low",
            ),
            FailureKind::NoCredit,
        ),
        (
            Reply::error(400, "invalid_request_error", KEY),
            FailureKind::Service,
        ),
        (
            Reply::error(413, "request_too_large", KEY),
            FailureKind::TooMuch,
        ),
    ] {
        let bench = Bench::new(StandIn::in_turn(vec![reply])).await;
        let events = send(&mut bench.backend(), "Hi").await;
        let failure = failure(&events);
        assert_eq!(failure.kind, kind, "{events:?}");
        // The service's own words are never shown.
        assert!(!failure.message.contains("credit balance"), "{failure:?}");
        assert_eq!(bench.stand_in.asked().len(), 1, "{kind:?}");
        assert!(matches!(events[0], TurnEvent::Session(_)), "{events:?}");
    }
}

#[tokio::test]
async fn an_error_in_the_stream() {
    let error = |kind: &str| Step::Event(json!({"type": "error", "error": {"type": kind}}));
    // Before a word: tried again.
    let bench = Bench::new(StandIn::in_turn(vec![
        Reply::stream([start_message(), error("overloaded_error")]),
        said("ok"),
    ]))
    .await;
    let events = send(&mut bench.backend(), "Hi").await;
    assert!(is_ended(events.last()), "{events:?}");
    assert_eq!(bench.stand_in.asked().len(), 2);
    // After a word it is not, for the rider has read it.
    let mut steps = vec![start_message()];
    steps.extend(text_block(0, &["Half"]));
    steps.push(error("overloaded_error"));
    let bench = Bench::new(StandIn::in_turn(vec![Reply::stream(steps)])).await;
    let events = send(&mut bench.backend(), "Hi").await;
    assert_eq!(failure(&events).kind, FailureKind::Service);
    assert_eq!(bench.stand_in.asked().len(), 1);
    // A bill is not, whenever it comes.
    let bench = Bench::new(StandIn::in_turn(vec![Reply::stream([
        start_message(),
        error("billing_error"),
    ])]))
    .await;
    let events = send(&mut bench.backend(), "Hi").await;
    assert_eq!(failure(&events).kind, FailureKind::NoCredit);
    assert_eq!(bench.stand_in.asked().len(), 1);
}

// ---- Caps ----

#[tokio::test]
async fn the_requests_of_a_turn_are_bounded() {
    let stand_in = StandIn::new(|_, number| calls(&format!("t{number}"), "get_rider", "{}"));
    let bench = Bench::new(stand_in).await;
    let mut backend = bench.backend_with(|config| config.limits.max_rounds = 4);
    let events = send(&mut backend, "Hi").await;
    let failure = failure(&events);
    assert_eq!(failure.kind, FailureKind::TooMuch);
    assert_eq!(
        failure.message,
        "The coach did too much for one answer and was stopped. Ask for less."
    );
    assert_eq!(bench.stand_in.asked().len(), 4);
    // What was run has its result, and the conversation goes on.
    assert_eq!(bench.journal().await.len(), 4);
    send(&mut backend, "Again").await;
    let asked = bench.stand_in.asked();
    check_history(&asked[4]);
    check_append_only(&asked[..5]);
}

#[tokio::test]
async fn the_tools_of_a_turn_are_bounded() {
    let many: Vec<Vec<Step>> = (0..5)
        .map(|n| tool_block(n, &format!("t{n}"), "get_rider", "{}"))
        .collect();
    let bench = Bench::new(StandIn::in_turn(vec![answer(many, "tool_use"), said("ok")])).await;
    let mut backend = bench.backend_with(|config| config.limits.max_calls = 3);
    let events = send(&mut backend, "Hi").await;
    assert_eq!(failure(&events).kind, FailureKind::TooMuch);
    assert_eq!(bench.journal().await.len(), 3);
    assert_eq!(bench.stand_in.asked().len(), 1);
    send(&mut backend, "Again").await;
    check_history(&bench.stand_in.asked()[1]);
}

#[tokio::test]
async fn the_length_of_an_answer_is_bounded() {
    // Cut by the service at the most it was asked for: a call in it is not run.
    let cut = answer(
        vec![
            text_block(0, &["A long"]),
            tool_block(1, "t1", "get_rider", "{}"),
        ],
        "max_tokens",
    );
    let bench = Bench::new(StandIn::in_turn(vec![cut, said("ok")])).await;
    let mut backend = bench.backend();
    let events = send(&mut backend, "Hi").await;
    let failure_ = failure(&events);
    assert_eq!(failure_.kind, FailureKind::TooMuch);
    assert_eq!(
        failure_.message,
        "The coach's answer grew too long and was stopped. Ask for less."
    );
    assert!(bench.journal().await.is_empty());
    send(&mut backend, "Again").await;
    let asked = bench.stand_in.asked();
    check_history(&asked[1]);
    assert_eq!(
        asked[1].messages()[1]["content"],
        json!([{"type": "text", "text": "A long"}])
    );

    // All the answers of a turn together.
    let stand_in = StandIn::new(|_, number| {
        let mut steps = vec![start_message()];
        steps.extend(tool_block(0, &format!("t{number}"), "get_rider", "{}"));
        steps.extend(stop_after("tool_use", 600));
        Reply::stream(steps)
    });
    let bench = Bench::new(stand_in).await;
    let mut backend = bench.backend_with(|config| {
        config.limits.output_budget = 1000;
        config.limits.min_answer_tokens = 100;
    });
    let events = send(&mut backend, "Hi").await;
    assert_eq!(failure(&events).kind, FailureKind::TooMuch);
    assert_eq!(bench.stand_in.asked().len(), 2);
    assert_eq!(bench.journal().await.len(), 1);
}

#[tokio::test]
async fn silence_and_endlessness_end() {
    let quick = |config: &mut ApiConfig| {
        config.limits.silence = Duration::from_millis(600);
        config.limits.response = Duration::from_secs(2);
    };
    let ping = json!({"type": "ping"});
    let word = json!({"type": "content_block_delta", "index": 0,
        "delta": {"type": "text_delta", "text": "more "}});
    let pause = Duration::from_millis(100);
    let open = Step::Event(json!({"type": "content_block_start", "index": 0,
        "content_block": {"type": "text", "text": ""}}));
    for steps in [
        vec![Step::Hang],
        vec![start_message(), Step::Hang],
        vec![start_message(), Step::Again(ping.clone(), pause)],
        vec![start_message(), open.clone(), Step::Again(word, pause)],
    ] {
        let bench = Bench::new(StandIn::in_turn(vec![Reply::stream(steps)])).await;
        let began = Instant::now();
        let events = send(&mut bench.backend_with(quick), "Hi").await;
        assert_eq!(failure(&events).kind, FailureKind::Stalled, "{events:?}");
        assert!(began.elapsed() < Duration::from_secs(20));
        assert_eq!(bench.stand_in.asked().len(), 1);
    }
    // Signs of life keep a slow answer going past the silence that would end it.
    let mut steps = vec![start_message()];
    for _ in 0..10 {
        steps.extend([Step::Wait(pause), Step::Event(ping.clone())]);
    }
    steps.extend(text_block(0, &["ok"]));
    steps.extend(stop("end_turn"));
    let bench = Bench::new(StandIn::in_turn(vec![Reply::stream(steps)])).await;
    let events = send(&mut bench.backend_with(quick), "Hi").await;
    assert!(is_ended(events.last()), "{events:?}");
    // The model's time of a whole turn is bounded too.
    let stand_in = StandIn::new(|_, number| {
        let mut reply = calls(&format!("t{number}"), "get_rider", "{}");
        reply
            .steps
            .insert(0, Step::Wait(Duration::from_millis(300)));
        reply
    });
    let bench = Bench::new(stand_in).await;
    let mut backend = bench.backend_with(|config| config.limits.turn = Duration::from_secs(1));
    let events = send(&mut backend, "Hi").await;
    assert_eq!(failure(&events).kind, FailureKind::Stalled);
}

#[tokio::test]
async fn a_cut_stream() {
    let mut steps = vec![start_message()];
    steps.extend(text_block(0, &["Half an"]));
    steps.extend(tool_block(1, "t1", "get_rider", "{}"));
    let bench = Bench::new(StandIn::in_turn(vec![Reply::stream(steps), said("ok")])).await;
    let mut backend = bench.backend();
    let events = send(&mut backend, "Hi").await;
    assert_eq!(rest(&events)[0], text("Half an"));
    assert_eq!(failure(&events).kind, FailureKind::Stopped);
    // A call of an answer that never ended is not run.
    assert!(bench.journal().await.is_empty());
    assert_eq!(bench.stand_in.asked().len(), 1);
    assert!(is_ended(send(&mut backend, "Again").await.last()));
    let asked = bench.stand_in.asked();
    check_history(&asked[1]);
    check_append_only(&asked);
    assert_eq!(asked[1].messages().len(), 3);
}

#[tokio::test]
async fn an_unreachable_service() {
    let bench = Bench::new(StandIn::in_turn(vec![said("ok")])).await;
    let mut config = bench.config();
    config.key = ApiKey::new(KEY, "http://127.0.0.1:1").unwrap();
    let mut backend = ApiBackend::new(config, bench.toolbox.clone());
    let events = send(&mut backend, "Hi").await;
    let failure = failure(&events);
    assert_eq!(failure.kind, FailureKind::Service);
    assert_eq!(
        failure.message,
        "Cannot reach the coach. Check your connection."
    );
}

#[tokio::test]
async fn a_redirect_is_not_followed() {
    // 302 and 303 are followed with a GET by the client's own rule, 307 is not for a POST.
    for status in [302, 303, 307] {
        let other = StandIn::in_turn(vec![said("elsewhere")]);
        let reply = Reply::body(status, json!({}))
            .with("location", &format!("{}/v1/messages", other.address));
        let bench = Bench::new(StandIn::in_turn(vec![reply])).await;
        let mut backend = bench.backend();
        let events = send(&mut backend, "Hi").await;
        assert_eq!(failure(&events).kind, FailureKind::Service, "{status}");
        let checked = backend.status().await;
        assert!(matches!(checked, Status::Unavailable(_)), "{status}");
        // The key goes to its own address and nowhere else.
        assert!(other.asked().is_empty(), "{status}");
    }
}

// ---- Tools ----

#[tokio::test]
async fn a_bad_call_is_answered_and_not_fatal() {
    let bench = Bench::new(StandIn::in_turn(vec![
        answer(
            vec![
                tool_block(0, "a", "get_rider", "{\"date\": "),
                tool_block(1, "b", "get_rider", "[1]"),
                tool_block(2, "c", "Bash", "{}"),
                tool_block(3, "d", "get_rider", ""),
            ],
            "tool_use",
        ),
        said("Sorry."),
    ]))
    .await;
    let events = send(&mut bench.backend(), "Hi").await;
    assert!(is_ended(events.last()), "{events:?}");
    let failed: Vec<(String, bool)> = events
        .iter()
        .filter_map(|event| match event {
            TurnEvent::ToolFinished { tool, failed, .. } => Some((tool.clone(), *failed)),
            _ => None,
        })
        .collect();
    let of = |tool: &str, failed| (tool.to_owned(), failed);
    assert_eq!(
        failed,
        [
            of("get_rider", true),
            of("get_rider", true),
            of("Bash", true),
            of("get_rider", false)
        ]
    );
    let asked = bench.stand_in.asked();
    check_history(&asked[1]);
    let results = asked[1].messages()[2]["content"].clone();
    let raw: Value = serde_json::from_str(results[0]["content"].as_str().unwrap()).unwrap();
    assert_eq!(raw, json!({"INVALID_JSON": "{\"date\": "}));
    assert_eq!(results[0]["is_error"], true);
    assert_eq!(results[1]["is_error"], true);
    assert_eq!(results[2]["content"], "there is no tool \"Bash\"");
    assert_eq!(results[3].get("is_error"), None);
    // Arguments that are no object reach no tool.
    assert_eq!(bench.journal().await.len(), 2);

    // A model that goes on like that is stopped.
    let stand_in = StandIn::new(|_, number| calls(&format!("t{number}"), "Bash", "{}"));
    let bench = Bench::new(stand_in).await;
    let events = send(&mut bench.backend(), "Hi").await;
    assert_eq!(failure(&events).kind, FailureKind::TooMuch);
    assert_eq!(bench.stand_in.asked().len(), 6);
}

#[tokio::test]
async fn the_same_call_twice_is_run_once() {
    let twice = answer(
        vec![
            tool_block(0, "t1", "get_rider", "{}"),
            tool_block(1, "t1", "get_rider", "{}"),
        ],
        "tool_use",
    );
    let bench = Bench::new(StandIn::in_turn(vec![twice, said("ok")])).await;
    assert!(is_ended(send(&mut bench.backend(), "Hi").await.last()));
    assert_eq!(bench.journal().await.len(), 1);
    check_history(&bench.stand_in.asked()[1]);
}

#[tokio::test]
async fn a_refusal_of_the_model_keeps_nothing_of_it() {
    let refused = answer(vec![text_block(0, &["I"])], "refusal");
    let bench = Bench::new(StandIn::in_turn(vec![refused, said("ok")])).await;
    let mut backend = bench.backend();
    let events = send(&mut backend, "Hi").await;
    assert_eq!(failure(&events).kind, FailureKind::Service);
    send(&mut backend, "Again").await;
    // The declined words are not put to it again.
    assert_eq!(bench.stand_in.asked()[1].messages().len(), 1);
}

#[tokio::test]
async fn a_conversation_that_is_full() {
    let full = answer(vec![], "model_context_window_exceeded");
    let bench = Bench::new(StandIn::in_turn(vec![full])).await;
    let events = send(&mut bench.backend(), "Hi").await;
    assert_eq!(failure(&events).kind, FailureKind::TooMuch);
    assert_eq!(failure(&events).remedy, Remedy::NewConversation);
}

fn proposal(ftp: u32) -> String {
    json!({"reason": "Tested.", "changes": [{"set_profile": {"value": {"ftp_w": ftp}}}]})
        .to_string()
}

#[tokio::test]
async fn no_limit_ends_a_wait_for_the_rider() {
    let bench = Bench::new(StandIn::in_turn(vec![
        calls("p1", "propose", &proposal(221)),
        said("ok"),
    ]))
    .await;
    let mut backend = bench.backend_with(|config| {
        config.limits.silence = Duration::from_millis(500);
        config.limits.response = Duration::from_millis(800);
        config.limits.turn = Duration::from_secs(1);
    });
    let mut turn = backend.send(Said::from("Hi"));
    until(&mut turn, |event| {
        matches!(event, TurnEvent::ToolStarted { .. })
    })
    .await;
    tokio::time::sleep(Duration::from_millis(1500)).await;
    let state = bench.app.proposals().latest();
    bench
        .app
        .decline(state.pending[0].id, "Not yet.")
        .await
        .unwrap();
    let events = finish(turn).await;
    assert!(is_ended(events.last()), "{events:?}");
    let asked = bench.stand_in.asked();
    assert!(asked[1].last_result().contains("Not yet."));
    // The usual limit holds a proposal for 55 minutes.
    let usual = coach_chat::Limits::default();
    assert!(usual.tool >= Duration::from_secs(3600));
}

#[tokio::test]
async fn a_change_that_may_have_been_made_is_not_made_again() {
    // The tool does not answer within what it may take, nor when it is stopped.
    let bench = Bench::new(StandIn::in_turn(vec![
        calls("p1", "propose", &proposal(231)),
        calls("p2", "propose", &proposal(231)),
        calls("r1", "get_rider", "{}"),
        said("I do not know whether it was done."),
        calls("p3", "propose", &proposal(231)),
        said("ok"),
    ]))
    .await;
    let mut backend = bench.backend_with(|config| {
        config.limits.tool = Duration::ZERO;
        config.limits.interrupt = Duration::ZERO;
    });
    let events = send(&mut backend, "Hi").await;
    assert!(is_ended(events.last()), "{events:?}");
    let asked = bench.stand_in.asked();
    let unknown = asked[1].last_result();
    assert!(
        unknown.contains("unknown") && unknown.contains("ask the rider"),
        "{unknown}"
    );
    // Asked for again, it is not run, and is said to be as unknown.
    assert_eq!(asked[2].last_result(), unknown);
    // One that only reads is no such thing.
    assert!(!asked[3].last_result().contains("ask the rider"));
    // The first call goes on by itself, and is one proposal.
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(bench.app.proposals().latest().pending.len(), 1);
    // When the rider has spoken again it may be asked for again.
    send(&mut backend, "Yes, do it.").await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    let proposes = bench.journal().await;
    let proposes = proposes
        .iter()
        .filter(|(tool, _)| tool == "propose")
        .count();
    assert_eq!(proposes, 2);
}

// ---- Cancel, at whatever moment ----

/// Cancels the turn once `is_there` has come of it, and says what the next request holds.
async fn cancel_at(
    replies: Vec<Reply>,
    is_there: impl AsyncFnOnce(&Bench, &mut Turn),
) -> (Bench, Asked) {
    let mut replies = replies;
    let count = replies.len();
    replies.push(said("ok"));
    let stand_in = StandIn::new(move |asked, number| {
        if asked.last_said().0 == "Again" {
            replies[count].clone()
        } else {
            replies[number.min(count - 1)].clone()
        }
    });
    let bench = Bench::new(stand_in).await;
    let mut backend = bench.backend();
    let mut turn = backend.send(Said::from("Hi"));
    is_there(&bench, &mut turn).await;
    let began = Instant::now();
    turn.cancel.cancel();
    let events = finish(turn).await;
    assert_eq!(events.last(), Some(&TurnEvent::Cancelled), "{events:?}");
    assert!(began.elapsed() < Duration::from_secs(5));
    assert!(is_ended(send(&mut backend, "Again").await.last()));
    let asked = bench.stand_in.asked();
    check_append_only(&asked);
    asked.iter().for_each(check_history);
    let last = asked.last().unwrap().clone();
    (bench, last)
}

async fn asked_once(bench: &Bench) {
    while bench.stand_in.asked().is_empty() {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

#[tokio::test]
async fn cancel_before_the_service_answers() {
    let (_, asked) = cancel_at(vec![Reply::stream([Step::Hang])], async |bench, _| {
        asked_once(bench).await;
    })
    .await;
    assert_eq!(asked.messages().len(), 2);
}

#[tokio::test]
async fn cancel_while_words_or_a_call_come() {
    let mut steps = vec![start_message()];
    steps.extend(text_block(0, &["Wait"]));
    steps.extend(tool_block(1, "t1", "get_rider", "{}"));
    steps.push(Step::Hang);
    let (bench, asked) = cancel_at(vec![Reply::stream(steps)], async |_, turn| {
        until(turn, |event| matches!(event, TurnEvent::Text(_))).await;
    })
    .await;
    assert!(bench.journal().await.is_empty());
    assert_eq!(
        asked.messages()[1],
        json!({"role": "assistant", "content": [{"type": "text", "text": "Wait"}]})
    );
}

#[tokio::test]
async fn cancel_while_a_proposal_waits_and_before_the_calls_after_it() {
    let two = answer(
        vec![
            tool_block(0, "p1", "propose", &proposal(240)),
            tool_block(1, "r1", "get_rider", "{}"),
        ],
        "tool_use",
    );
    let (bench, asked) = cancel_at(vec![two], async |bench, turn| {
        until(turn, |event| matches!(event, TurnEvent::ToolStarted { .. })).await;
        let mut proposals = bench.app.proposals();
        proposals.until(|state| !state.pending.is_empty()).await;
    })
    .await;
    let results = asked.messages()[2]["content"].clone();
    assert!(results[0]["content"].as_str().unwrap().contains("pending"));
    assert!(
        results[1]["content"]
            .as_str()
            .unwrap()
            .starts_with("Not run")
    );
    assert_eq!(results[1]["is_error"], true);
    assert_eq!(
        bench.journal().await,
        [("propose".into(), "pending".into())]
    );
    // What was proposed stays.
    assert_eq!(bench.app.proposals().latest().pending.len(), 1);
}

#[tokio::test]
async fn cancel_during_a_wait_before_another_try() {
    let busy = Reply::error(529, "overloaded_error", "x").with("retry-after", "20");
    let (_, asked) = cancel_at(vec![busy], async |_, turn| {
        until(turn, |event| matches!(event, TurnEvent::Retrying(_))).await;
    })
    .await;
    assert_eq!(asked.messages().len(), 2);
}

#[tokio::test]
async fn a_shutdown_and_a_turn_that_nobody_reads() {
    let bench = Bench::new(StandIn::in_turn(vec![Reply::stream([Step::Hang])])).await;
    let mut backend = bench.backend();
    let first = backend.send(Said::from("Hi"));
    let second = backend.send(Said::from("Then"));
    asked_once(&bench).await;
    tokio::time::timeout(Duration::from_secs(5), backend.shutdown())
        .await
        .expect("it ends");
    assert_eq!(finish(first).await.last(), Some(&TurnEvent::Cancelled));
    assert_eq!(finish(second).await.last(), Some(&TurnEvent::Cancelled));

    // One whose events are dropped holds nothing up.
    let mut steps = vec![start_message()];
    let words = ["word "; 1000];
    steps.extend(text_block(0, &words));
    steps.extend(stop("end_turn"));
    let bench = Bench::new(StandIn::in_turn(vec![Reply::stream(steps), said("ok")])).await;
    let mut backend = bench.backend();
    drop(backend.send(Said::from("Hi")));
    assert!(is_ended(send(&mut backend, "Again").await.last()));
}

// ---- The key ----

#[tokio::test]
async fn the_key_is_in_nothing_that_is_said_or_logged() {
    let bench = Bench::new(StandIn::in_turn(vec![
        Reply::error(529, "overloaded_error", KEY),
        calls("t1", "get_rider", "{}"),
        Reply::error(401, "authentication_error", KEY),
        Reply::error(400, "invalid_request_error", KEY),
    ]))
    .await;
    let mut backend = bench.backend();
    let mut all = String::new();
    for _ in 0..2 {
        all.push_str(&format!("{:?}", send(&mut backend, "Hi").await));
    }
    all.push_str(&format!("{:?}", backend.status().await));
    all.push_str(&format!("{:?}", bench.config()));
    all.push_str(&format!(
        "{:?}",
        bench.app.coach_calls(10).await.unwrap().len()
    ));
    assert!(!all.contains(KEY), "{all}");
    assert!(all.contains("ApiKey(…)"), "{all}");
    // It was sent, and the libraries logged what they did without it.
    assert_eq!(bench.stand_in.asked()[0].header("x-api-key"), Some(KEY));
    let logged = LOGGED.lock().unwrap().clone();
    assert!(logged.contains("ureq"), "the log is caught: {logged}");
    assert!(!logged.contains(KEY), "{logged}");
}
