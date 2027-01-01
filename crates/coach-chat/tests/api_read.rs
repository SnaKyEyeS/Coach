//! An independent read of the coach on a model's API with a key: what it spends and what it
//! changes. Each finding is a test that was seen failing and is ignored under its number;
//! the others hold. Against a stand-in of the API on this computer only.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod api_stand_in;

use std::collections::BTreeMap;
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::TcpListener;
use std::sync::{Mutex, OnceLock, mpsc};
use std::thread::{self, ThreadId};
use std::time::{Duration, Instant};

use api_stand_in::{
    Asked, Reply, StandIn, Step, answer, calls, said, start_message, stop, stop_after, text_block,
    thinking_block, tool_block,
};
use coach_app_core::{App, DataDir, DeviceSource, Options};
use coach_chat::{
    ApiBackend, ApiConfig, ApiKey, Chat, ChatBackend, ChatCommand, ChatEvent, Said, Turn, TurnEvent,
};
use coach_core::model::{LogEntry, Source};
use coach_mcp::{ServeOptions, Toolbox};
use serde_json::{Value, json};
use tempfile::TempDir;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio_util::sync::CancellationToken;

/// Obviously no key.
const KEY: &str = "sk-test-read-not-a-real-key-4711";
const LONG: Duration = Duration::from_secs(60);

struct Bench {
    app: App,
    toolbox: Toolbox,
    root: TempDir,
}

impl Bench {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let data = DataDir::at(root.path().join("data"));
        let app = App::attach(Options::new(data, DeviceSource::Simulated { seed: 1 })).unwrap();
        let options = ServeOptions {
            answer_wait: Some(LONG),
        };
        let toolbox = Toolbox::new(app.clone(), options, CancellationToken::new());
        Self { app, toolbox, root }
    }

    fn backend(&self, address: &str) -> ApiBackend {
        self.backend_with(address, |_| ())
    }

    fn backend_with(&self, address: &str, change: impl FnOnce(&mut ApiConfig)) -> ApiBackend {
        let key = ApiKey::new(KEY, address).unwrap();
        let mut config = ApiConfig::anthropic(key, "claude-test-1");
        config.limits.retry_pause = Duration::from_millis(20);
        change(&mut config);
        ApiBackend::new(config, self.toolbox.clone())
    }

    /// How often a tool was run.
    async fn runs(&self, tool: &str) -> usize {
        let calls = self.app.coach_calls(100).await.unwrap();
        calls.iter().filter(|call| call.tool == tool).count()
    }
}

async fn finish(mut turn: Turn) -> Vec<TurnEvent> {
    let mut events = Vec::new();
    let all = async {
        while let Some(event) = turn.events.recv().await {
            events.push(event);
        }
    };
    tokio::time::timeout(LONG, all).await.expect("it ends");
    events
}

async fn send(backend: &mut ApiBackend, text: &str) -> Vec<TurnEvent> {
    finish(backend.send(Said::from(text))).await
}

/// Every call of a tool has its result at the start of the next message.
fn check_pairs(asked: &Asked) {
    let messages = asked.messages();
    let ids = |message: &Value, kind: &str, id: &str| -> Vec<String> {
        let blocks = message["content"].as_array().cloned().unwrap_or_default();
        let blocks = blocks.iter().filter(|block| block["type"] == kind);
        blocks
            .map(|block| block[id].as_str().unwrap().to_owned())
            .collect()
    };
    for (number, message) in messages.iter().enumerate() {
        let used = ids(message, "tool_use", "id");
        let next = messages.get(number + 1);
        let answered = next.map_or_else(Vec::new, |next| ids(next, "tool_result", "tool_use_id"));
        assert_eq!(used, answered, "{messages:#?}");
    }
}

// ---- Money: a request that nobody waits for ----

/// A service that answers the first request with `says` and then nothing, and tells when the
/// other end has closed the connection.
fn watched(says: &'static str) -> (String, mpsc::Receiver<()>, mpsc::Receiver<Instant>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let (asked, was_asked) = mpsc::channel();
    let (closed, was_closed) = mpsc::channel();
    thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut out = stream.try_clone().unwrap();
        let mut reader = BufReader::new(stream);
        let (mut line, mut length) = (String::new(), 0);
        loop {
            line.clear();
            reader.read_line(&mut line).unwrap();
            if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                length = value.trim().parse().unwrap();
            }
            if line.trim().is_empty() {
                break;
            }
        }
        reader.read_exact(&mut vec![0; length]).unwrap();
        out.write_all(says.as_bytes()).unwrap();
        asked.send(()).unwrap();
        // Nothing more comes from the other end: this returns when it has closed.
        let _ = reader.read(&mut [0; 1]);
        let _ = closed.send(Instant::now());
    });
    (address, was_asked, was_closed)
}

const TAKEN: &str = "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\n\r\n";

async fn is_closed_within_ten_seconds(says: &'static str, stops: impl FnOnce(ApiBackend, Turn)) {
    let bench = Bench::new();
    let (address, was_asked, was_closed) = watched(says);
    let mut backend = bench.backend(&address);
    let turn = backend.send(Said::from("Hi"));
    tokio::task::spawn_blocking(move || was_asked.recv().unwrap())
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    stops(backend, turn);
    let closed =
        tokio::task::spawn_blocking(move || was_closed.recv_timeout(Duration::from_secs(10)))
            .await
            .unwrap();
    assert!(
        closed.is_ok(),
        "the request goes on though nobody waits for its answer"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "finding 1: a stop leaves the request open until its next line or ten minutes"]
async fn a_stop_closes_the_request_before_the_service_has_answered() {
    is_closed_within_ten_seconds("", |_, turn| turn.cancel.cancel()).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "finding 1: a stop leaves the request open until its next line or ten minutes"]
async fn a_stop_closes_the_request_while_the_model_thinks() {
    is_closed_within_ten_seconds(TAKEN, |_, turn| turn.cancel.cancel()).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "finding 1: so does another coach in its place"]
async fn another_coach_closes_the_request() {
    is_closed_within_ten_seconds(TAKEN, |backend, _| drop(backend)).await;
}

/// With signs of life it does end: at the next line.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_stop_ends_a_request_that_says_something() {
    static WRITES: Mutex<Option<Instant>> = Mutex::new(None);
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream.write_all(TAKEN.as_bytes()).unwrap();
        while stream
            .write_all(b"event: ping\ndata: {\"type\": \"ping\"}\n\n")
            .is_ok()
        {
            thread::sleep(Duration::from_millis(50));
        }
        *WRITES.lock().unwrap() = Some(Instant::now());
    });
    let bench = Bench::new();
    let mut backend = bench.backend(&address);
    let turn = backend.send(Said::from("Hi"));
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(WRITES.lock().unwrap().is_none());
    turn.cancel.cancel();
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert!(WRITES.lock().unwrap().is_some());
}

// ---- Money: what is asked again, and what is counted ----

fn overloaded() -> Step {
    Step::Event(json!({"type": "error", "error": {"type": "overloaded_error"}}))
}

/// An answer of which a thought and most of a call had come is asked for again, which the
/// rider pays a second time.
#[tokio::test]
#[ignore = "finding 3: what an answer that broke off took is not counted"]
async fn what_an_answer_that_broke_off_took_is_counted() {
    let mut steps = vec![start_message()];
    steps.extend(thinking_block(0, "A long thought.", "sig"));
    steps.extend(tool_block(1, "t1", "get_rider", "{}"));
    steps.push(overloaded());
    let stand_in = StandIn::in_turn(vec![Reply::stream(steps), said("ok")]);
    let bench = Bench::new();
    let events = send(&mut bench.backend(&stand_in.address), "Hi").await;
    assert_eq!(stand_in.asked().len(), 2);
    let Some(TurnEvent::Ended(usage)) = events.last() else {
        panic!("{events:?}");
    };
    // Each of the two requests was given 123 tokens to read.
    assert_eq!(usage.input_tokens, 246);
}

#[tokio::test]
#[ignore = "finding 3: an answer half received is asked for up to four times"]
async fn an_answer_half_received_is_not_asked_for_four_times() {
    let mut steps = vec![start_message()];
    steps.extend(thinking_block(0, "A long thought.", "sig"));
    steps.extend(tool_block(1, "t1", "get_rider", "{}"));
    steps.push(overloaded());
    let stand_in = StandIn::in_turn(vec![Reply::stream(steps)]);
    let bench = Bench::new();
    send(&mut bench.backend(&stand_in.address), "Hi").await;
    let asked = stand_in.asked().len();
    assert!(asked <= 2, "asked {asked} times");
}

/// With next to nothing left of the turn's tokens the whole conversation is sent for an
/// answer that cannot be one.
#[tokio::test]
#[ignore = "finding 9: the whole conversation is sent for an answer of one token"]
async fn nothing_is_asked_for_an_answer_of_a_few_tokens() {
    let stand_in = StandIn::new(|_, number| {
        let mut steps = vec![start_message()];
        steps.extend(tool_block(0, &format!("t{number}"), "get_rider", "{}"));
        steps.extend(stop_after("tool_use", 15_999));
        Reply::stream(steps)
    });
    let bench = Bench::new();
    let mut backend = bench.backend_with(&stand_in.address, |config| {
        config.limits.output_budget = 16_000
    });
    send(&mut backend, "Hi").await;
    for asked in stand_in.asked() {
        let most = asked.body["max_tokens"].as_u64().unwrap();
        assert!(most >= 256, "a request for at most {most} tokens");
    }
}

/// What a tool says is sent with every later request of the conversation. A hundred notes as
/// long as a note may be is what `get_coach_log` gives when asked for all it may be.
#[tokio::test]
#[ignore = "finding 7: a result of a tool has no bound of its own"]
async fn a_result_of_a_tool_is_bounded() {
    let bench = Bench::new();
    for number in 0..100 {
        let entry = LogEntry {
            date: bench.app.day_now(),
            text: format!("{number:03} {}", "A word. ".repeat(249)),
            links: Vec::new(),
        };
        bench.app.add_log_entry(Source::Coach, entry).await.unwrap();
    }
    let all = calls("t1", "get_coach_log", r#"{"limit": 100}"#);
    let stand_in = StandIn::in_turn(vec![all, said("ok")]);
    send(&mut bench.backend(&stand_in.address), "Hi").await;
    let length = stand_in.asked()[1].last_result().len();
    assert!(length < 100_000, "{length} bytes");
}

/// What goes with every request, and how large the usual results are (printed).
#[tokio::test]
async fn how_much_is_sent() {
    let bench = Bench::new();
    bench.app.fill_with_demo().await.unwrap();
    let stand_in = StandIn::in_turn(vec![said("ok")]);
    send(&mut bench.backend(&stand_in.address), "Hi").await;
    let body = stand_in.asked()[0].body.clone();
    let of = |field: &str| body[field].to_string().len();
    println!("tools {} system {} bytes", of("tools"), of("system"));
    assert!(of("tools") + of("system") < 20_000);
    let today = bench.app.day_now();
    let from = today.saturating_sub(jiff::Span::new().days(60));
    let ride = bench.app.rides_between(from, today).await.unwrap()[0].id;
    for (tool, arguments) in [
        ("get_rider", json!({})),
        ("get_calendar", json!({})),
        ("get_format", json!({"kind": "plan"})),
        ("get_format", json!({"kind": "workout"})),
        ("list_rides", json!({"limit": 100})),
        ("get_ride", json!({"id": ride, "series_points": 300})),
        ("get_coach_log", json!({"limit": 100})),
        ("get_fitness", json!({})),
    ] {
        let cancel = CancellationToken::new();
        let outcome = bench.toolbox.call(tool, arguments, cancel).await;
        println!("{tool}: {} bytes", outcome.text.len());
    }
}

/// What the service keeps of a conversation is found again: what was sent is sent again to
/// the letter, also by another backend and with another order of the same arguments.
#[tokio::test]
async fn what_was_sent_is_sent_again_to_the_letter() {
    let arguments = r#"{"to": "2026-12-31", "from": "2026-12-01"}"#;
    let replies = vec![
        answer(
            vec![
                thinking_block(0, "", "sig-1"),
                tool_block(1, "t1", "list_rides", arguments),
                tool_block(2, "t2", "get_rider", "{}"),
            ],
            "tool_use",
        ),
        said("One."),
        said("Two."),
    ];
    let stand_in = StandIn::in_turn(replies);
    let bench = Bench::new();
    let mut backend = bench.backend(&stand_in.address);
    send(&mut backend, "Hi").await;
    send(&mut backend, "And now?").await;
    send(&mut bench.backend(&stand_in.address), "Hi").await;
    let asked = stand_in.asked();
    let text = |asked: &Asked, field: &str| asked.body[field].to_string();
    for one in &asked {
        assert_eq!(text(one, "tools"), text(&asked[0], "tools"));
        assert_eq!(text(one, "system"), text(&asked[0], "system"));
    }
    for pair in asked[..3].windows(2) {
        let before = text(&pair[0], "messages");
        let before = before.trim_end_matches(']');
        assert!(text(&pair[1], "messages").starts_with(before));
    }
    // The arguments in the model's own order, and a thought whose words are not told.
    let thought = &asked[1].messages()[1]["content"][0];
    assert_eq!(
        *thought,
        json!({"type": "thinking", "thinking": "", "signature": "sig-1"})
    );
    assert!(text(&asked[1], "messages").contains(r#"{"to":"2026-12-31","from":"2026-12-01"}"#));
}

// ---- His data ----

const NOTE: &str = r#"{"text": "Rest tomorrow."}"#;

/// A note was written, and the answer that was to follow breaks off in each way there is.
#[tokio::test]
async fn what_was_done_is_not_done_again_when_the_answer_to_it_breaks_off() {
    let mut half = vec![start_message()];
    half.extend(text_block(0, &["Noted"]));
    for broken in [
        Reply::stream(half),
        Reply::stream([start_message(), overloaded()]),
        Reply::error(529, "overloaded_error", "x"),
        Reply::error(400, "invalid_request_error", "x"),
        answer(vec![], "refusal"),
        answer(
            vec![tool_block(0, "n2", "add_log_entry", NOTE)],
            "max_tokens",
        ),
    ] {
        let stand_in = StandIn::new(move |asked, _| match asked.last_said() {
            (words, 0) if words == "Hi" => calls("n1", "add_log_entry", NOTE),
            (words, _) if words == "Hi" => broken.clone(),
            _ => said("ok"),
        });
        let bench = Bench::new();
        let mut backend = bench.backend(&stand_in.address);
        let events = send(&mut backend, "Hi").await;
        assert!(matches!(events.last(), Some(TurnEvent::Failed(_))));
        assert_eq!(bench.runs("add_log_entry").await, 1);
        send(&mut backend, "Again").await;
        assert_eq!(bench.runs("add_log_entry").await, 1);
        let asked = stand_in.asked().pop().unwrap();
        check_pairs(&asked);
        // The model is told that it was done.
        let result = asked.messages()[2]["content"][0].clone();
        assert!(
            result["content"].as_str().unwrap().contains("noted_for"),
            "{result}"
        );
    }
}

/// An answer that ends for any other reason than to have its tools run, and has a call in it:
/// "schema_enforcement_failed", or a reason of a later version.
#[tokio::test]
#[ignore = "finding 5: a call in an answer that ended otherwise stays without a result"]
async fn a_call_that_is_not_run_does_not_stay_without_a_result() {
    for reason in ["end_turn", "stop_sequence", "schema_enforcement_failed"] {
        let odd = answer(vec![tool_block(0, "t1", "get_rider", "{}")], reason);
        let stand_in = StandIn::in_turn(vec![odd, said("ok")]);
        let bench = Bench::new();
        let mut backend = bench.backend(&stand_in.address);
        send(&mut backend, "Hi").await;
        send(&mut backend, "Again").await;
        check_pairs(&stand_in.asked()[1]);
    }
}

/// The same change of which nothing is known, written in another order.
#[tokio::test]
#[ignore = "finding 10: an unknown change in another order is made again"]
async fn an_unknown_change_is_known_again_in_another_order() {
    let other = r#"{"date": "2026-12-01", "text": "Rest."}"#;
    let one = r#"{"text": "Rest.", "date": "2026-12-01"}"#;
    let stand_in = StandIn::in_turn(vec![
        calls("n1", "add_log_entry", one),
        calls("n2", "add_log_entry", other),
        said("ok"),
    ]);
    let bench = Bench::new();
    let mut backend = bench.backend_with(&stand_in.address, |config| {
        config.limits.tool = Duration::ZERO;
        config.limits.interrupt = Duration::ZERO;
    });
    send(&mut backend, "Hi").await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(bench.runs("add_log_entry").await, 1);
}

/// What the service refused is not put to it again with the next message: it would be refused
/// again, and paid for each time.
#[tokio::test]
#[ignore = "finding 6: refused words are sent again with every later message"]
async fn what_was_refused_is_not_sent_again() {
    let stand_in = StandIn::in_turn(vec![
        said("Hello."),
        answer(vec![], "refusal"),
        said("Sure."),
    ]);
    let bench = Bench::new();
    let mut backend = bench.backend(&stand_in.address);
    send(&mut backend, "Hi").await;
    send(&mut backend, "THE REFUSED WORDS").await;
    send(&mut backend, "How was my week?").await;
    let sent = json!(stand_in.asked()[2].messages()).to_string();
    assert!(!sent.contains("THE REFUSED WORDS"), "{sent}");
}

/// A block that is no object ends the task that holds every conversation.
#[tokio::test]
#[ignore = "finding 11: a block that is no object ends the task with every conversation"]
async fn nonsense_in_an_answer_loses_no_other_conversation() {
    let mut nonsense = vec![start_message()];
    for event in [
        json!({"type": "content_block_start", "index": 0, "content_block": "text"}),
        json!({"type": "content_block_delta", "index": 0,
               "delta": {"type": "text_delta", "text": "x"}}),
    ] {
        nonsense.push(Step::Event(event));
    }
    nonsense.extend(stop("end_turn"));
    let stand_in = StandIn::in_turn(vec![said("One."), Reply::stream(nonsense), said("ok")]);
    let bench = Bench::new();
    let mut backend = bench.backend(&stand_in.address);
    send(&mut backend, "Hi").await;
    send(&mut backend, "Then").await;
    send(&mut backend, "Again").await;
    let messages = stand_in.asked()[2].messages();
    assert_eq!(messages[0]["content"][0]["text"], "Hi", "{messages:#?}");
}

// ---- An earlier conversation ----

async fn turn_of(chat: &Chat, events: &mut UnboundedReceiver<ChatEvent>, text: &str) -> String {
    chat.command(ChatCommand::Send {
        text: text.to_owned(),
        at: None,
    });
    let mut told = String::new();
    loop {
        let event = tokio::time::timeout(LONG, events.recv()).await;
        let event = event.expect("an event").expect("the chat runs");
        told.push_str(&format!("{event:?}\n"));
        if matches!(event, ChatEvent::TurnEnded { .. }) {
            return told;
        }
    }
}

/// The app was closed and opened again, and the rider goes on with a conversation whose
/// words are still on his screen: either the coach has them too, or the rider is told.
#[tokio::test]
#[ignore = "finding 4: after a restart an earlier conversation is forgotten and nobody says so"]
async fn a_conversation_that_goes_on_after_a_restart_is_not_forgotten_unsaid() {
    let stand_in = StandIn::in_turn(vec![said("Take two days off.")]);
    let bench = Bench::new();
    let (chat, mut events) = coach_chat::start(
        bench.app.clone(),
        Box::new(bench.backend(&stand_in.address)),
    );
    turn_of(&chat, &mut events, "My left knee hurts.").await;
    chat.shutdown().await;
    let conversation = bench.app.conversations().await.unwrap()[0].id;

    let (chat, mut events) = coach_chat::start(
        bench.app.clone(),
        Box::new(bench.backend(&stand_in.address)),
    );
    chat.command(ChatCommand::Open {
        conversation,
        asked: false,
    });
    let told = turn_of(&chat, &mut events, "May I ride today?").await;
    chat.shutdown().await;
    let sent = json!(stand_in.asked()[1].messages()).to_string();
    println!("sent: {sent}\ntold: {told}");
    let is_said = ["forgot", "remember", "earlier conversation", "start a new"]
        .iter()
        .any(|word| told.to_lowercase().contains(word));
    assert!(sent.contains("My left knee hurts.") || is_said);
    drop(bench.root);
}

// ---- The key ----

/// What each thread has written to the log.
static LOGGED: Mutex<BTreeMap<String, String>> = Mutex::new(BTreeMap::new());

fn here() -> String {
    let id: ThreadId = thread::current().id();
    format!("{id:?}")
}

struct Catch;

impl log::Log for Catch {
    fn enabled(&self, _: &log::Metadata<'_>) -> bool {
        true
    }

    fn log(&self, record: &log::Record<'_>) {
        let mut logged = LOGGED.lock().unwrap();
        let line = format!(
            "{:?} {} {}\n",
            record.level(),
            record.target(),
            record.args()
        );
        logged.entry(here()).or_default().push_str(&line);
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

/// The bytes that a log tells in rows of sixteen: "504f 5354 …".
fn bytes_of_the_rows(log: &str) -> Vec<u8> {
    let mut bytes = Vec::new();
    for line in log.lines() {
        let Some(row) = line.split_once("ureq_proto::util ").map(|(_, row)| row) else {
            continue;
        };
        let words = row.split(' ').take(8).collect::<String>();
        let pairs = words.as_bytes().chunks(2);
        bytes.extend(pairs.filter_map(|pair| {
            let pair = std::str::from_utf8(pair).ok()?;
            u8::from_str_radix(pair, 16).ok()
        }));
    }
    bytes
}

/// Every way a request can go wrong, and all that is said, shown and logged of it.
async fn all_that_is_said() -> (String, BTreeMap<String, String>) {
    catch_the_log();
    let raw = |text: &'static str| {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap().to_string();
        thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let _ = stream.read(&mut [0; 65536]);
                let _ = stream.write_all(text.as_bytes());
            }
        });
        address
    };
    let echo = StandIn::new(|asked, _| {
        let key = asked.header("x-api-key").unwrap_or_default().to_owned();
        Reply::error(401, "authentication_error", &key).with("x-echo", &key)
    });
    let moved = StandIn::new(|_, _| {
        Reply::body(307, json!({})).with("location", "http://127.0.0.1:1/elsewhere")
    });
    let addresses = [
        echo.address.clone(),
        moved.address.clone(),
        "http://127.0.0.1:1".to_owned(),
        // Not encrypted where it should be, and no HTTP at all.
        format!("https://{}", raw("HTTP/1.1 400 X\r\n\r\n")),
        format!("http://{}", raw("nonsense\r\n\r\n")),
        format!("http://{}", raw("")),
        format!(
            "http://{}",
            raw("HTTP/1.1 200 OK\r\ncontent-length: 9\r\n\r\ndata: {")
        ),
    ];
    let bench = Bench::new();
    let mut all = String::new();
    for address in addresses {
        let mut backend = bench.backend(&address);
        all += &format!("{:?}\n", send(&mut backend, "Hi").await);
        all += &format!("{:?}\n", backend.status().await);
    }
    let key = ApiKey::new(KEY, "https://example.org").unwrap();
    let config = ApiConfig::anthropic(key.clone(), "m");
    all += &format!("{key} {key:?} {key:#?} {config:?} {config:#?}");
    all += &format!("{:?}", bench.app.coach_calls(100).await.unwrap().len());
    (all, LOGGED.lock().unwrap().clone())
}

#[tokio::test]
async fn the_key_is_in_no_word_on_any_way_to_fail() {
    let (all, logged) = all_that_is_said().await;
    assert!(!all.contains(KEY), "{all}");
    for (thread, log) in &logged {
        for line in log
            .lines()
            .filter(|line| !line.contains("ureq_proto::util"))
        {
            assert!(!line.contains(KEY), "{thread}: {line}");
        }
    }
    assert!(logged.values().any(|log| log.contains("ureq")));
}

/// The client's protocol library writes what it sends to the log in rows of sixteen bytes,
/// headers included, at the level of traces. Nothing in the app listens to that log today.
#[tokio::test]
#[ignore = "finding 8: the key is in the client library's trace log"]
async fn the_key_is_not_in_the_bytes_that_are_logged() {
    catch_the_log();
    // It does not say the key back: what is found was sent.
    let stand_in = StandIn::in_turn(vec![said("ok")]);
    send(&mut Bench::new().backend(&stand_in.address), "Hi").await;
    let found = LOGGED.lock().unwrap().clone();
    let port = stand_in.address.rsplit(':').next().unwrap().to_owned();
    let mine = found.values().filter(|log| log.contains(&port));
    let rows: Vec<Vec<u8>> = mine.map(|log| bytes_of_the_rows(log)).collect();
    assert!(!rows.is_empty());
    for bytes in rows {
        let there = bytes
            .windows(KEY.len())
            .any(|window| window == KEY.as_bytes());
        assert!(!there, "the key is in the log, sixteen bytes a row");
    }
}
