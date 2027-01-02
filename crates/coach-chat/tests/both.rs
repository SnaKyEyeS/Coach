//! Claude over the Agent Client Protocol beside the direct adapter: every row of the parity
//! list run against both, each with its own stand-in (`fake/claude`, `fake/claude-agent-acp`),
//! with the same expectations. The two stand-ins speak the words `fake:…` of a message alike.
//!
//! | Row | Test |
//! |---|---|
//! | allowance and reset time | `the_allowance_and_when_it_starts_afresh`, `a_limit_through_the_chat` |
//! | sign-in without a terminal | `signing_in`, `a_sign_in_is_given_up_with_all_it_started`, `whether_somebody_is_signed_in` |
//! | resume | `a_conversation_of_the_direct_adapter_goes_on`, `a_lost_session_is_given_up_once` |
//! | start check | `nothing_is_taken_before_the_start_check`, `our_server_turning_it_away` |
//! | a proposal waiting 55 minutes | `a_proposal_waits_for_the_rider`, `the_limits_hold_a_proposal_for_an_hour` |
//! | effort and model | `a_rider_who_chose_nothing_gets_the_profile_s_default`, `the_rider_s_model_and_effort`, `a_model_that_is_not_offered_leaves_the_agent_s_default`, `an_effort_that_is_not_known` |
//! | working line, tools, cancel, crash, look | `the_chat_is_told_the_same…` and the rest |
//!
//! Where the two truly differ, the difference is named here, each with the test that holds
//! it: nothing else is left out of a comparison.
//!
//! | Difference | Held by |
//! |---|---|
//! | no tokens are read over the protocol, which can tell them; the time of a turn is measured here | `same` |
//! | an effort that is not offered is left out and the rider told, where Claude Code refuses the option | `an_effort_that_is_not_known` |
//! | a model that is not offered leaves the agent's default and the rider told, where Claude Code has no list and answers that there is no such model | `a_model_that_is_not_offered_leaves_the_agent_s_default` |
//! | a tool that is not the app's, after a good start, is refused and shown, not fatal (decided for every agent) | `a_foreign_tool_after_the_start` |
//! | a message that begins with a slash is told as the rider's words, where Claude Code has its commands switched off | `a_message_that_begins_with_a_slash` |
//! | the agent takes a session up before it is told anything, so a busy service or a limit can be said there, and the session stays. The direct adapter has no such step: it keeps a session too where Claude Code began before it failed (`a_conversation_is_not_lost_to_a_busy_service`), and by its code gives up one where it failed before beginning | `a_session_that_cannot_be_had_just_now_stays` |
//! | the allowance is asked for after every turn, so it is told with each; Claude Code tells it when it changes | `the_allowance_is_asked_for_after_every_turn` |

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::time::Duration;

use coach_app_core::{App, DataDir, DeviceSource, Options};
use coach_chat::{
    AcpBackend, AcpConfig, Chat, ChatBackend, ChatCommand, ChatEvent, ClaudeCodeBackend,
    ClaudeConfig, Failure, FailureKind, Said, SignIn, SignInStep, Start, Status, Turn, TurnEvent,
    Usage,
};
use coach_mcp::{Endpoint, Handle, ServeOptions};
use serde_json::{Value, json};
use tempfile::TempDir;
use tokio::sync::mpsc::UnboundedReceiver;

const SECRET: &str = "0123456789abcdef0123456789abcdef";
const LONG: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Way {
    Direct,
    Acp,
}

const WAYS: [Way; 2] = [Way::Direct, Way::Acp];

fn fake(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fake")
        .join(name)
}

/// How both are run, where a test narrows a limit.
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
}

impl Bench {
    fn new(way: Way) -> Self {
        Self::with(way, Limits::default())
    }

    fn with(way: Way, limits: Limits) -> Self {
        Self {
            way,
            directory: tempfile::tempdir().unwrap(),
            server: Endpoint {
                url: "http://127.0.0.1:1/mcp".to_owned(),
                secret: SECRET.to_owned(),
            },
            limits,
        }
    }

    fn direct_config(&self) -> ClaudeConfig {
        let mut config = ClaudeConfig::new(self.directory.path(), self.server.clone());
        config.program = Some(fake("claude"));
        config.secret_directory = Some(self.directory.path().to_owned());
        config.silence_limit = self.limits.silence;
        config.turn_limit = self.limits.turn;
        config.sign_in_limit = self.limits.sign_in;
        config.interrupt_limit = Duration::from_secs(5);
        config
    }

    fn acp_config(&self) -> AcpConfig {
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
            Way::Direct => Box::new(ClaudeCodeBackend::new(self.direct_config())),
            Way::Acp => Box::new(AcpBackend::new(self.acp_config())),
        }
    }

    /// Where both work: the same directory, so that one takes up the other's conversations.
    /// Where each way runs: the direct adapter in the rider's terms, the agent in its own.
    fn workspace(&self) -> PathBuf {
        match self.way {
            Way::Direct => self.directory.path().join("workspace"),
            Way::Acp => self.directory.path().join("agents/claude/work"),
        }
    }

    fn file(&self, name: &str) -> String {
        std::fs::read_to_string(self.workspace().join(name)).unwrap_or_default()
    }

    fn write(&self, name: &str) {
        std::fs::create_dir_all(self.workspace()).unwrap();
        std::fs::write(self.workspace().join(name), "").unwrap();
    }

    /// The messages that the coach was sent, as their words.
    fn prompts(&self) -> Vec<String> {
        let (name, pointer) = match self.way {
            Way::Direct => ("input.txt", "/message/content"),
            Way::Acp => ("received.jsonl", "/params/prompt/0/text"),
        };
        self.file(name)
            .lines()
            .filter_map(|line| {
                let line: Value = serde_json::from_str(line).unwrap();
                line.pointer(pointer)?.as_str().map(str::to_owned)
            })
            .collect()
    }

    /// The parameters of the agent's requests of this method.
    fn received(&self, method: &str) -> Vec<Value> {
        self.file("received.jsonl")
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap())
            .filter(|line| line["method"] == method)
            .map(|line| line["params"].clone())
            .collect()
    }

    fn starts(&self) -> usize {
        self.file("starts.txt").lines().count()
    }
}

/// A turn with what the protocol does not tell taken out of it: tokens, and the time, which
/// Claude Code says of itself and the other way measures here.
fn same(mut events: Vec<TurnEvent>) -> Vec<TurnEvent> {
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
    same(events)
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

/// The turn that a word makes, with each; they must be the same, and are returned.
async fn both_say_with(limits: &Limits, word: &str) -> Vec<TurnEvent> {
    let mut found = Vec::new();
    for way in WAYS {
        let bench = Bench::with(way, limits.clone());
        let mut backend = bench.backend();
        found.push(finish(backend.send(said(word))).await);
        backend.shutdown().await;
    }
    let acp = found.pop().unwrap();
    assert_eq!(found[0], acp, "{word}: direct, then the agent");
    acp
}

async fn both_say(word: &str) -> Vec<TurnEvent> {
    both_say_with(&Limits::default(), word).await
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
    let events = both_say("fake:quota").await;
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

    let events = both_say("fake:limit").await;
    let failure = failure(&events);
    assert_eq!(failure.kind, FailureKind::UsageLimit);
    assert_eq!(failure.retry_at_unix_ms, Some(1_800_000_000_000));

    // The agent may say it by the category of its error instead of the draft's code.
    let bench = Bench::new(Way::Acp);
    let events = finish(bench.backend().send(said("fake:limit-kind"))).await;
    assert_eq!(events, both_say("fake:limit").await);
}

#[tokio::test]
async fn the_allowance_is_asked_for_after_every_turn() {
    for way in WAYS {
        let bench = Bench::new(way);
        let mut backend = bench.backend();
        finish(backend.send(said("fake:quota"))).await;
        let events = finish(backend.send(said("Hi"))).await;
        let Some(TurnEvent::Ended(usage)) = events.last() else {
            panic!("{events:?}");
        };
        assert_eq!(usage.quota.is_some(), way == Way::Acp, "{way:?}");
        backend.shutdown().await;
    }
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
        let events = both_say(word).await;
        assert_eq!(events[0], session(), "{word}");
        assert_eq!(failure(&events).kind, kind, "{word}");
        assert!(!failure(&events).message.contains("API Error"), "{word}");
    }
    // Words of its own that tell nothing are the usual sentence.
    let bench = Bench::new(Way::Acp);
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
    let events = both_say("fake:retry").await;
    assert!(matches!(events[1], TurnEvent::Retrying(_)), "{events:?}");
    assert_eq!(events.last(), Some(&ended()));
    let events = both_say("fake:long-wait").await;
    assert_eq!(failure(&events).kind, FailureKind::UsageLimit);
}

#[tokio::test]
async fn a_child_that_dies_or_says_nothing_or_goes_on_for_ever() {
    let events = both_say("fake:die").await;
    assert_eq!(events[..2], [session(), text("Half an")]);
    assert_eq!(failure(&events).kind, FailureKind::Stopped);

    let limits = Limits {
        silence: Duration::from_secs(3),
        ..Limits::default()
    };
    let events = both_say_with(&limits, "fake:silent").await;
    assert_eq!(failure(&events).kind, FailureKind::Stalled);
    let events = both_say_with(&limits, "fake:noise").await;
    assert_eq!(failure(&events).kind, FailureKind::Stalled);

    let limits = Limits {
        turn: Duration::from_secs(1),
        ..Limits::default()
    };
    for way in WAYS {
        let bench = Bench::with(way, limits.clone());
        let events = finish(bench.backend().send(said("fake:endless"))).await;
        assert_eq!(failure(&events).kind, FailureKind::Stalled, "{way:?}");
    }
}

#[tokio::test]
async fn a_turn_is_cancelled() {
    for way in WAYS {
        for word in ["fake:wait", "fake:deaf"] {
            let bench = Bench::new(way);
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
            let events = finish(backend.send(said("again"))).await;
            assert_eq!(events, [session(), text("Hello."), ended()], "{way:?}");
            backend.shutdown().await;
        }
    }
}

#[tokio::test]
async fn nothing_is_taken_before_the_start_check() {
    for word in ["fake:shell", "fake:no-init"] {
        let events = both_say(word).await;
        assert_eq!(events.len(), 1, "{word}: {events:?}");
        assert_eq!(failure(&events).kind, FailureKind::NotIsolated, "{word}");
    }
    // A call before the check, or an end with nothing, are no better.
    for word in ["fake:no-init-call", "fake:no-init-end"] {
        let bench = Bench::new(Way::Acp);
        let events = finish(bench.backend().send(said(word))).await;
        assert_eq!(events.len(), 1, "{word}: {events:?}");
        assert_eq!(failure(&events).kind, FailureKind::NotIsolated, "{word}");
    }
    // Stopped before it ran to its end, a turn that has not checked is simply cancelled.
    let bench = Bench::new(Way::Acp);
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
    for way in WAYS {
        let bench = Bench::new(way);
        let mut backend = bench.backend();
        finish(backend.send(said("Hi"))).await;
        let events = finish(backend.send(said("fake:no-init"))).await;
        // Nothing is said of the start again: both take it at its word.
        assert_eq!(events.last(), Some(&ended()), "{way:?}: {events:?}");
        // One that has a shell after all is still stopped.
        let events = finish(backend.send(said("fake:shell"))).await;
        assert_eq!(failure(&events).kind, FailureKind::NotIsolated, "{way:?}");
        assert_eq!(bench.starts(), 1);
    }
}

#[tokio::test]
async fn our_server_turning_it_away() {
    let events = both_say("fake:no-server").await;
    assert_eq!(events.len(), 1);
    let failure = failure(&events);
    assert_eq!(failure.kind, FailureKind::NoTools);
    assert_eq!(failure.message, "Claude Code cannot reach the app's tools.");
}

#[tokio::test]
async fn a_foreign_tool_after_the_start() {
    let bench = Bench::new(Way::Direct);
    let events = finish(bench.backend().send(said("fake:foreign"))).await;
    assert_eq!(failure(&events).kind, FailureKind::NotIsolated);
    let bench = Bench::new(Way::Acp);
    let events = finish(bench.backend().send(said("fake:foreign"))).await;
    assert!(
        events.contains(&TurnEvent::ToolStarted {
            call: "f1".to_owned(),
            // The service shows it as another tool's, not as one of ours.
            tool: "Bash".to_owned()
        }),
        "{events:?}"
    );
    assert_eq!(events.last(), Some(&ended()));
}

/// The app's own agent keeps its settings and sign-in apart from the rider's Claude Code, so
/// neither takes up the other's conversations; each runs where it did before.
#[tokio::test]
async fn the_agent_has_folders_of_its_own() {
    let direct = Bench::new(Way::Direct);
    let mut agent = Bench::new(Way::Acp);
    agent.directory = tempfile::tempdir().unwrap();
    let (data, mut backend) = (agent.directory.path().to_owned(), agent.backend());
    assert_ne!(direct.workspace(), agent.workspace());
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
        (Way::Direct, vec![]),
        (Way::Acp, vec![]),
        (Way::Acp, vec!["forgets"]),
    ] {
        let limits = Limits {
            how: how.iter().map(|&how| how.to_owned()).collect(),
            ..Limits::default()
        };
        let bench = Bench::with(way, limits);
        let mut backend = bench.backend();
        backend.start(start(Some("gone")));
        let events = finish(backend.send(said("Hi"))).await;
        assert_eq!(events, [session(), text("Hello."), ended()], "{way:?}");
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
        for way in WAYS {
            let bench = Bench::new(way);
            let mut backend = bench.backend();
            backend.start(start(Some("earlier")));
            let events = finish(backend.send(said(word))).await;
            assert_eq!(failure(&events).kind, kind, "{way:?} {word}");
            let kept = TurnEvent::Session("earlier".to_owned());
            let (_, before) = events.split_last().expect("an end");
            assert!(
                before == std::slice::from_ref(&kept),
                "{way:?} {word}: {events:?}"
            );
            let events = finish(backend.send(said("Hi"))).await;
            assert_eq!(events, [kept, text("Hello."), ended()], "{way:?} {word}");
            if way == Way::Acp {
                assert!(bench.received("session/new").is_empty());
            }
            backend.shutdown().await;
        }
    }
}

#[tokio::test]
async fn a_session_that_cannot_be_had_just_now_stays() {
    for (session, kind) in [
        ("busy", FailureKind::Service),
        ("limited", FailureKind::UsageLimit),
    ] {
        let bench = Bench::new(Way::Acp);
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
    let bench = Bench::with(Way::Acp, limits);
    let events = finish(bench.backend().send(said("fake:tool"))).await;
    let direct = Bench::new(Way::Direct);
    assert_eq!(
        events,
        finish(direct.backend().send(said("fake:tool"))).await
    );
}

#[tokio::test]
async fn the_rider_s_model_and_effort() {
    for way in WAYS {
        let bench = Bench::new(way);
        let mut backend = bench.backend();
        backend.start(Start {
            model: "opus".to_owned(),
            effort: "max".to_owned(),
            ..start(None)
        });
        finish(backend.send(said("Hi"))).await;
        match way {
            Way::Direct => {
                let given = bench.file("args.txt");
                assert!(given.contains("--model\nopus\n--effort\nmax"), "{given}");
            }
            Way::Acp => {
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
            }
        }
        backend.shutdown().await;
    }
}

#[tokio::test]
async fn another_effort_is_told_and_the_conversation_goes_on() {
    for way in WAYS {
        let bench = Bench::new(way);
        let mut backend = bench.backend();
        finish(backend.send(said("Hi"))).await;
        backend.start(Start {
            effort: "max".to_owned(),
            ..start(Some("session-1"))
        });
        let events = finish(backend.send(said("Think harder"))).await;
        assert_eq!(events.last(), Some(&ended()), "{way:?}");
        assert_eq!(bench.starts(), 2, "{way:?}");
        backend.shutdown().await;
    }
}

#[tokio::test]
async fn a_rider_who_chose_no_model_gets_what_the_agent_picks() {
    for way in WAYS {
        let bench = Bench::new(way);
        let mut backend = bench.backend();
        backend.start(start(None));
        let events = finish(backend.send(said("Hi"))).await;
        assert_eq!(events.last(), Some(&ended()), "{way:?}");
        match way {
            Way::Direct => {
                let given = bench.file("args.txt");
                assert!(!given.contains("--model"), "{given}");
                assert!(given.contains("--effort\nmedium"), "{given}");
            }
            Way::Acp => {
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
            }
        }
        backend.shutdown().await;
    }
}

#[tokio::test]
async fn going_back_to_default_undoes_the_model_of_a_conversation() {
    // Seen in a new session, the agent's own pick is asked for; else its entry for the default.
    for (first_is_new, asked) in [(true, "claude-fable-5-2"), (false, "default")] {
        let bench = Bench::new(Way::Acp);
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
    let bench = Bench::new(Way::Acp);
    let mut backend = bench.backend();
    backend.start(start(Some("session-1")));
    finish(backend.send(said("Go on"))).await;
    let set = bench.received("session/set_config_option");
    assert!(set.iter().all(|set| set["configId"] != "model"), "{set:?}");
    backend.shutdown().await;
}

#[tokio::test]
async fn a_profile_with_a_default_asks_for_it() {
    let bench = Bench::new(Way::Acp);
    let mut config = bench.acp_config();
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
        let bench = Bench::new(Way::Acp);
        let mut config = bench.acp_config();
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
    let bench = Bench::with(Way::Acp, limits);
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
    let bench = Bench::with(Way::Acp, limits);
    finish(bench.backend().send(said("Hi"))).await;
    assert!(bench.received("quota/status").is_empty());
}

#[tokio::test]
async fn an_effort_that_is_not_known() {
    let chosen = || Start {
        effort: "fake:unknown".to_owned(),
        ..start(None)
    };
    let bench = Bench::new(Way::Direct);
    let mut backend = bench.backend();
    backend.start(chosen());
    let events = finish(backend.send(said("Hi"))).await;
    assert_eq!(failure(&events).kind, FailureKind::Outdated);
    let bench = Bench::new(Way::Acp);
    let mut backend = bench.backend();
    backend.start(chosen());
    let events = finish(backend.send(said("Hi"))).await;
    assert_eq!(events.last(), Some(&ended()));
    let set = bench.received("session/set_config_option");
    assert!(set.iter().all(|set| set["configId"] != "effort"), "{set:?}");
}

#[tokio::test]
async fn a_message_that_begins_with_a_slash() {
    for way in WAYS {
        let bench = Bench::new(way);
        let mut backend = bench.backend();
        backend.start(start(Some("earlier")));
        finish(backend.send(said("/plugin install"))).await;
        let prompt = bench.prompts().pop().unwrap();
        match way {
            Way::Direct => assert_eq!(prompt, "/plugin install"),
            Way::Acp => assert_eq!(prompt, "The rider says: /plugin install"),
        }
        backend.shutdown().await;
    }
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
    let mut talk = Talk::new(Way::Acp).await;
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

    let bench = Bench::new(Way::Acp);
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
    for way in WAYS {
        let bench = Bench::new(way);
        let mut backend = bench.backend();
        backend.start(start(None));
        backend.prepare();
        while bench.starts() == 0 {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert!(bench.prompts().is_empty(), "{way:?}");
        finish(backend.send(said("Hi"))).await;
        assert_eq!(bench.starts(), 1, "{way:?}");
        backend.shutdown().await;
    }
}

/// Every variable of Claude Code's own that the direct adapter sets is set over the protocol,
/// which adds the time a proposal may wait; nothing else of Claude's is.
#[tokio::test]
async fn the_environment() {
    let mut of = Vec::new();
    for way in WAYS {
        let bench = Bench::new(way);
        let mut backend = bench.backend();
        finish(backend.send(said("Hi"))).await;
        let mut claude: Vec<String> = bench
            .file("env.txt")
            .lines()
            .filter(|line| line.starts_with("CLAUDE_CODE_") || line.contains("MCP_"))
            .chain(
                bench
                    .file("env.txt")
                    .lines()
                    .filter(|line| line.starts_with("DISABLE_")),
            )
            .map(str::to_owned)
            .collect();
        claude.sort();
        of.push(claude);
        backend.shutdown().await;
    }
    let acp = of.pop().unwrap();
    assert!(
        of[0].iter().all(|set| acp.contains(set)),
        "{:?} {acp:?}",
        of[0]
    );
    for set in [
        "MCP_TOOL_TIMEOUT=3600000",
        "CLAUDE_CODE_MCP_TOOL_IDLE_TIMEOUT=3600000",
        "MCP_TIMEOUT=60000",
    ] {
        assert!(acp.iter().any(|one| one == set), "{acp:?}");
    }
}

#[tokio::test]
async fn the_limits_hold_a_proposal_for_an_hour() {
    let bench = Bench::new(Way::Acp);
    let config = bench.acp_config();
    let direct = bench.direct_config();
    for limit in [config.tool_limit, config.turn_limit] {
        assert_eq!(limit, Duration::from_secs(3600));
    }
    assert_eq!(config.tool_limit, direct.tool_limit);
    assert_eq!(config.turn_limit, direct.turn_limit);
}

fn status_of(status: Status) -> Result<String, (FailureKind, String)> {
    match status {
        Status::Ready { version } => Ok(version),
        Status::Unavailable(failure) => Err((failure.kind, failure.message)),
    }
}

#[tokio::test]
async fn whether_somebody_is_signed_in() {
    let mut told = Vec::new();
    for way in WAYS {
        let bench = Bench::new(way);
        let mut backend = bench.backend();
        let ready = status_of(backend.status().await);
        bench.write("signed-out");
        let signed_out = status_of(backend.status().await);
        let mut missing_bench = bench;
        missing_bench.directory = tempfile::tempdir().unwrap();
        let mut missing: Box<dyn ChatBackend> = match way {
            Way::Direct => {
                let mut config = missing_bench.direct_config();
                config.program = Some(missing_bench.directory.path().join("nothing"));
                Box::new(ClaudeCodeBackend::new(config))
            }
            Way::Acp => {
                let mut config = missing_bench.acp_config();
                config.program = Some(missing_bench.directory.path().join("nothing"));
                Box::new(AcpBackend::new(config))
            }
        };
        let seen = missing
            .missing()
            .map(|failure| (failure.kind, failure.message));
        let not_there = status_of(missing.status().await);
        told.push((ready, signed_out, seen, not_there));
    }
    assert_eq!(told[0], told[1]);
    let (ready, signed_out, seen, not_there) = &told[1];
    assert_eq!(ready.as_deref(), Ok("9.9.9 (fake)"));
    assert_eq!(signed_out.as_ref().unwrap_err().0, FailureKind::NotLoggedIn);
    assert_eq!(seen.as_ref().unwrap().0, FailureKind::NotInstalled);
    assert_eq!(not_there.as_ref().unwrap_err().0, FailureKind::NotInstalled);
}

/// The next step of a sign-in.
async fn step(sign_in: &mut SignIn) -> SignInStep {
    tokio::time::timeout(LONG, sign_in.steps.recv())
        .await
        .expect("a step")
        .expect("the sign-in runs")
}

/// The direct adapter shows the page's address and takes the code that it gives. The agent's
/// program opens the browser itself: no address is passed on, so no code is asked of the rider.
#[tokio::test]
async fn signing_in() {
    let mut told = Vec::new();
    for way in WAYS {
        let bench = Bench::new(way);
        bench.write("signed-out");
        let mut backend = bench.backend();
        let mut ends = Vec::new();
        for code in ["wrong-code", " right-code "] {
            let mut sign_in = backend.sign_in().expect("there is an account");
            if way == Way::Direct {
                assert_eq!(
                    step(&mut sign_in).await,
                    SignInStep::Page("https://claude.example/oauth?state=abc".to_owned())
                );
            }
            // The stand-in takes a code where the real one hears from the browser.
            sign_in.code.send(code.to_owned()).await.unwrap();
            ends.push(step(&mut sign_in).await);
        }
        assert_eq!(
            bench.file("login-args.txt"),
            "auth\nlogin\n--claudeai\n",
            "{way:?}"
        );
        told.push(ends);
    }
    assert_eq!(told[0], told[1]);
    let SignInStep::Ended(Status::Unavailable(failure)) = &told[1][0] else {
        panic!("{:?}", told[1]);
    };
    assert_eq!(failure.message, "Signing in did not work.");
    assert!(matches!(
        told[1][1],
        SignInStep::Ended(Status::Ready { .. })
    ));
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
        let bench = Bench::with(Way::Acp, limits);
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
    let mut told = Vec::new();
    for way in WAYS {
        let bench = Bench::new(way);
        if way == Way::Acp {
            // The agent's program runs another for the login.
            bench.write("login-child");
        }
        let mut sign_in = bench.backend().sign_in().expect("there is an account");
        if way == Way::Direct {
            assert!(matches!(step(&mut sign_in).await, SignInStep::Page(_)));
        } else {
            let started = async {
                while bench.file("pids.txt").is_empty() {
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
            };
            tokio::time::timeout(LONG, started)
                .await
                .expect("it starts");
        }
        sign_in.cancel.cancel();
        let last = step(&mut sign_in).await;
        if way == Way::Acp {
            let pid: i32 = bench.file("pids.txt").trim().parse().unwrap();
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

        let limits = Limits {
            sign_in: Duration::from_millis(1500),
            ..Limits::default()
        };
        let bench = Bench::with(way, limits);
        let mut sign_in = bench.backend().sign_in().unwrap();
        let mut over = step(&mut sign_in).await;
        if matches!(over, SignInStep::Page(_)) {
            over = step(&mut sign_in).await;
        }
        told.push((last, over));
    }
    assert_eq!(told[0], told[1]);
    assert_eq!(told[1].0, SignInStep::Cancelled);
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
    async fn new(way: Way) -> Self {
        let mut bench = Bench::new(way);
        let data = DataDir::at(bench.directory.path().join("data"));
        let app = App::attach(Options::new(data, DeviceSource::Simulated { seed: 1 })).unwrap();
        app.fill_with_demo().await.unwrap();
        let server = coach_mcp::serve(app.clone(), ServeOptions::default())
            .await
            .unwrap();
        bench.server = server.endpoint().clone();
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
async fn the_chat_is_told_the_same() {
    let words = [
        "Hi",
        "fake:tool",
        "fake:retry",
        // The last thing of its child: see `the_allowance_is_asked_for_after_every_turn`.
        "fake:quota",
        "fake:die",
        "again",
        "fake:shell",
        "fake:limit",
        "fake:no-server",
        "again",
    ];
    let mut told = Vec::new();
    for way in WAYS {
        let mut talk = Talk::new(way).await;
        let mut all = Vec::new();
        for word in words {
            talk.send(word);
            all.extend(talk.turn(vec![format!("sent {word}")]).await);
        }
        talk.done().await;
        told.push(all);
    }
    assert_eq!(told[0], told[1]);
    let all = told[1].join("\n");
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

#[tokio::test]
async fn a_limit_through_the_chat() {
    let mut told = Vec::new();
    for way in WAYS {
        let mut talk = Talk::new(way).await;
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
        told.push(retry_text);
    }
    assert_eq!(told[0], told[1]);
    assert!(told[1].is_some(), "the reset time is told");
}

#[tokio::test]
async fn a_proposal_waits_for_the_rider() {
    let change = json!({"reason": "It is on his mind.",
        "changes": [{"set_profile": {"value": {"ftp_w": 222}}}]});
    let mut told = Vec::new();
    for way in WAYS {
        let mut talk = Talk::new(way).await;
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
    let all = told[1].join("\n");
    assert!(all.contains("Waiting for your answer"), "{all}");
    assert!(all.contains("Not yet."), "{all}");
}

#[tokio::test]
async fn a_cancel_and_a_lost_session_through_the_chat() {
    let mut told = Vec::new();
    for way in WAYS {
        let mut talk = Talk::new(way).await;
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
        told[1]
            .iter()
            .any(|line| line.starts_with("ended Cancelled"))
    );
}

#[tokio::test]
async fn signed_out_through_the_chat() {
    let mut told = Vec::new();
    for way in WAYS {
        let mut talk = Talk::new(way).await;
        talk.bench.write("signed-out");
        talk.chat.command(ChatCommand::CheckStatus);
        let found = loop {
            if let ChatEvent::Connection {
                state,
                text,
                version,
            } = talk.next().await
            {
                break (state, text, version);
            }
        };
        talk.done().await;
        told.push(found);
    }
    assert_eq!(told[0], told[1]);
}

#[tokio::test]
async fn a_ride_is_looked_at() {
    let mut told = Vec::new();
    for way in WAYS {
        let mut talk = Talk::new(way).await;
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
        told[1]
            .0
            .iter()
            .any(|line| line.starts_with("ended Answered"))
    );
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
        let bench = Bench::with(Way::Acp, limits);
        let mut backend = bench.backend();
        let events = finish(backend.send(said("Hi"))).await;
        assert_eq!(events, [session(), text("Hello."), ended()], "{how:?}");
        // It is given no tools of its own, and reads no settings of anybody's.
        let options = &bench.received("session/new")[0]["_meta"]["claudeCode"]["options"];
        assert_eq!(options["tools"], json!([]));
        assert_eq!(options["settingSources"], json!([]));
        assert_eq!(options["strictMcpConfig"], true);
        let all = bench.file("received.jsonl");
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
            let bench = Bench::with(Way::Acp, limits);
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
/// variable of its own. Every child of both ways has it, and what is said goes as written.
#[tokio::test]
async fn a_path_in_what_is_said_stays_text() {
    let said_text = "look at @/etc/hostname, @~/notes, @../up.txt, @\"a file.txt\" and \
                     somebody@example.org";
    for way in WAYS {
        let bench = Bench::new(way);
        let mut backend = bench.backend();
        let events = finish(backend.send(said(said_text))).await;
        assert_eq!(events.last(), Some(&ended()), "{way:?}");
        let given = bench.file("env.txt");
        assert!(
            given
                .lines()
                .any(|line| line == "CLAUDE_CODE_DISABLE_ATTACHMENTS=1"),
            "{way:?}: {given}"
        );
        if way == Way::Acp {
            assert!(bench.prompts().concat().contains(said_text));
        }
        backend.shutdown().await;
    }
}
