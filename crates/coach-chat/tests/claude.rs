//! The Claude Code backend against a `claude` that is a script: no account, no
//! network. What can go wrong with the child is made to go wrong.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

use coach_chat::{
    ChatBackend, ClaudeCodeBackend, ClaudeConfig, FailureKind, Remedy, Said, SignIn, SignInStep,
    Start, Status, Turn, TurnEvent,
};
use coach_mcp::Endpoint;
use tempfile::TempDir;

const SECRET: &str = "0123456789abcdef0123456789abcdef";

fn fake(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fake")
        .join(name)
}

struct Bench {
    directory: TempDir,
    config: ClaudeConfig,
}

impl Bench {
    fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let server = Endpoint {
            url: "http://127.0.0.1:1/mcp".to_owned(),
            secret: SECRET.to_owned(),
        };
        let mut config = ClaudeConfig::new(directory.path(), server);
        config.program = Some(fake("claude"));
        config.secret_directory = Some(directory.path().to_owned());
        // Wide, for a busy computer: who tests a limit makes it narrow.
        config.silence_limit = Duration::from_secs(20);
        config.interrupt_limit = Duration::from_secs(20);
        Self { directory, config }
    }

    fn backend(&self) -> ClaudeCodeBackend {
        ClaudeCodeBackend::new(self.config.clone())
    }

    /// What the child wrote into its directory.
    fn file(&self, name: &str) -> String {
        std::fs::read_to_string(self.directory.path().join("workspace").join(name)).unwrap()
    }

    fn starts(&self) -> usize {
        self.file("starts.txt").lines().count()
    }
}

async fn finish(mut turn: Turn) -> Vec<TurnEvent> {
    let mut events = Vec::new();
    let all = async {
        while let Some(event) = turn.events.recv().await {
            events.push(event);
        }
    };
    tokio::time::timeout(Duration::from_secs(30), all)
        .await
        .expect("the turn ends");
    assert!(events.last().is_some_and(TurnEvent::is_last), "{events:?}");
    assert_eq!(events.iter().filter(|event| event.is_last()).count(), 1);
    events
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

#[tokio::test]
async fn a_turn_is_answered_by_a_child_that_stays() {
    let bench = Bench::new();
    let mut backend = bench.backend();
    backend.start(start(None));
    let events = finish(backend.send(said("Hi"))).await;
    assert_eq!(events[0], TurnEvent::Session("session-1".to_owned()));
    assert_eq!(text(&events), "Hello.");
    assert!(matches!(events.last(), Some(TurnEvent::Ended(usage)) if usage.output_tokens == 3));

    let events = finish(backend.send(said("fake:tool"))).await;
    assert_eq!(text(&events), "Looking.Done.");
    let tool = "get_calendar".to_owned();
    let call = "t1".to_owned();
    assert!(events.contains(&TurnEvent::ToolStarted {
        call: call.clone(),
        tool: tool.clone()
    }));
    assert!(events.contains(&TurnEvent::ToolFinished {
        call,
        tool,
        failed: false
    }));
    assert_eq!(bench.starts(), 1);

    // What it cannot remember is told once, with the first message.
    let input = bench.file("input.txt");
    let lines: Vec<&str> = input.lines().collect();
    assert!(lines[0].contains("FTP 210 W.") && lines[0].contains("Hi"));
    assert!(!lines[1].contains("FTP 210 W."));
    backend.shutdown().await;
}

#[tokio::test]
async fn the_child_is_given_nothing_but_our_tools() {
    let bench = Bench::new();
    let mut backend = bench.backend();
    finish(backend.send(said("Hi"))).await;

    let arguments = bench.file("args.txt");
    let lines: Vec<&str> = arguments.lines().collect();
    for flag in [
        "--strict-mcp-config",
        "--disable-slash-commands",
        "--no-chrome",
    ] {
        assert!(lines.contains(&flag), "{flag}");
    }
    let value = |flag: &str| {
        let at = lines.iter().position(|line| *line == flag).unwrap();
        lines[at + 1]
    };
    assert_eq!(value("--tools"), "");
    assert_eq!(value("--setting-sources"), "");
    assert_eq!(value("--permission-mode"), "dontAsk");
    let allowed: Vec<&str> = value("--allowedTools").split(',').collect();
    assert_eq!(allowed.len(), coach_mcp::tools().len());
    assert!(allowed.iter().all(|tool| tool.starts_with("mcp__coach__")));
    assert!(arguments.contains("You are the rider's cycling coach"));
    assert!(!arguments.contains(SECRET) && !arguments.contains("--bare"));

    // Its environment holds only what is passed on, and what a shell adds.
    let known: BTreeSet<&str> = [
        "HOME",
        "PATH",
        "USER",
        "LOGNAME",
        "LANG",
        "XDG_RUNTIME_DIR",
        "XDG_CONFIG_HOME",
        "CLAUDE_CONFIG_DIR",
        "CLAUDE_CODE_DISABLE_ATTACHMENTS",
        "CLAUDE_CODE_DISABLE_AUTO_MEMORY",
        "CLAUDE_CODE_DISABLE_CLAUDE_MDS",
        "CLAUDE_CODE_DISABLE_ENVIRONMENT_INFO",
        "CLAUDE_CODE_MAX_RETRIES",
        "DISABLE_AUTOUPDATER",
        "PWD",
        "SHLVL",
        "OLDPWD",
        "_",
    ]
    .into();
    for line in bench.file("env.txt").lines() {
        if let Some((key, _)) = line.split_once('=') {
            assert!(known.contains(key), "{key}");
        }
    }

    // The secret is in a file that only the user reads, and goes with the backend.
    let path = PathBuf::from(value("--mcp-config"));
    use std::os::unix::fs::PermissionsExt as _;
    let mode = std::fs::metadata(&path).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    let servers = std::fs::read_to_string(&path).unwrap();
    assert!(servers.contains(&format!("Bearer {SECRET}")));
    backend.shutdown().await;
    drop(backend);
    assert!(!path.exists());
}

#[tokio::test]
async fn a_child_that_dies_is_reported_and_the_next_turn_resumes() {
    let bench = Bench::new();
    let mut backend = bench.backend();
    let events = finish(backend.send(said("fake:die"))).await;
    assert_eq!(text(&events), "Half an");
    assert_eq!(failure(&events), Some(FailureKind::Stopped));
    let events = finish(backend.send(said("again"))).await;
    assert_eq!(text(&events), "Hello.");
    assert_eq!(bench.starts(), 2);
    assert!(bench.file("args.txt").contains("--resume\nsession-1"));
}

#[tokio::test]
async fn a_silent_child_is_stopped() {
    let mut bench = Bench::new();
    // The next one has to start and to answer within that, too.
    bench.config.silence_limit = Duration::from_secs(3);
    let mut backend = bench.backend();
    let events = finish(backend.send(said("fake:silent"))).await;
    assert_eq!(failure(&events), Some(FailureKind::Stalled));
    let events = finish(backend.send(said("again"))).await;
    assert_eq!(text(&events), "Hello.");
}

#[tokio::test]
async fn garbage_is_passed_over() {
    let bench = Bench::new();
    let mut backend = bench.backend();
    let events = finish(backend.send(said("fake:garbage"))).await;
    assert_eq!(text(&events), "still fine");
    assert!(matches!(events.last(), Some(TurnEvent::Ended(_))));
}

#[tokio::test]
async fn a_turn_is_cancelled_and_the_child_goes_on() {
    let bench = Bench::new();
    let mut backend = bench.backend();
    let mut turn = backend.send(said("fake:wait"));
    loop {
        if matches!(turn.events.recv().await, Some(TurnEvent::Text(_))) {
            break;
        }
    }
    turn.cancel.cancel();
    assert_eq!(finish(turn).await, [TurnEvent::Cancelled]);
    let events = finish(backend.send(said("again"))).await;
    assert_eq!(text(&events), "Hello.");
    assert_eq!(bench.starts(), 1);
}

#[tokio::test]
async fn a_child_deaf_to_the_interrupt_is_killed() {
    let mut bench = Bench::new();
    bench.config.interrupt_limit = Duration::from_millis(300);
    let mut backend = bench.backend();
    let mut turn = backend.send(said("fake:deaf"));
    while !matches!(turn.events.recv().await, Some(TurnEvent::Text(_))) {}
    turn.cancel.cancel();
    assert_eq!(finish(turn).await, [TurnEvent::Cancelled]);
    let events = finish(backend.send(said("again"))).await;
    assert_eq!(text(&events), "Hello.");
    assert_eq!(bench.starts(), 2);
}

#[tokio::test]
async fn a_child_with_a_shell_is_stopped_before_it_answers() {
    let bench = Bench::new();
    let mut backend = bench.backend();
    let events = finish(backend.send(said("fake:shell"))).await;
    assert_eq!(failure(&events), Some(FailureKind::NotIsolated));
    assert_eq!(text(&events), "");
}

#[tokio::test]
async fn no_login_and_no_claude_are_told_to_the_rider() {
    let bench = Bench::new();
    let mut backend = bench.backend();
    let events = finish(backend.send(said("fake:logged-out"))).await;
    assert_eq!(failure(&events), Some(FailureKind::NotLoggedIn));
    assert_eq!(
        backend.status().await,
        Status::Ready {
            version: "9.9.9 (fake)".to_owned()
        }
    );

    let mut config = bench.config.clone();
    config.program = Some(fake("claude-logged-out"));
    let mut backend = ClaudeCodeBackend::new(config.clone());
    let kind = |status| match status {
        Status::Unavailable(failure) => Some(failure.kind),
        Status::Ready { .. } => None,
    };
    assert_eq!(kind(backend.status().await), Some(FailureKind::NotLoggedIn));

    config.program = Some(bench.directory.path().join("no-such-claude"));
    let mut backend = ClaudeCodeBackend::new(config);
    assert_eq!(
        kind(backend.status().await),
        Some(FailureKind::NotInstalled)
    );
    let events = finish(backend.send(said("Hi"))).await;
    assert_eq!(failure(&events), Some(FailureKind::NotInstalled));
}

#[tokio::test]
async fn a_conversation_that_cannot_be_resumed_goes_on_afresh() {
    let bench = Bench::new();
    let mut backend = bench.backend();
    backend.start(start(Some("gone")));
    let events = finish(backend.send(said("Hi"))).await;
    assert_eq!(events[0], TurnEvent::Session("session-1".to_owned()));
    assert_eq!(text(&events), "Hello.");
    // Told anew what it cannot remember.
    assert!(bench.file("input.txt").contains("FTP 210 W."));
    assert_eq!(bench.starts(), 2);
}

#[tokio::test]
async fn another_conversation_has_another_child() {
    let bench = Bench::new();
    let mut backend = bench.backend();
    finish(backend.send(said("Hi"))).await;
    backend.start(start(Some("earlier")));
    let events = finish(backend.send(said("Hi"))).await;
    assert_eq!(events[0], TurnEvent::Session("earlier".to_owned()));
    // It remembers: nothing is told again.
    assert!(
        !bench
            .file("input.txt")
            .lines()
            .last()
            .unwrap()
            .contains("FTP 210 W.")
    );
    assert_eq!(bench.starts(), 2);
}

#[tokio::test]
async fn what_the_service_refuses_is_told_in_words_with_what_to_do() {
    let bench = Bench::new();
    let mut backend = bench.backend();
    let cases = [
        ("fake:no-plan", FailureKind::NoPlan, Remedy::CheckAccount),
        ("fake:no-model", FailureKind::NoModel, Remedy::ChooseModel),
        ("fake:limit", FailureKind::UsageLimit, Remedy::Wait),
        ("fake:busy", FailureKind::Service, Remedy::TryAgain),
        ("fake:long-wait", FailureKind::UsageLimit, Remedy::Wait),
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
}

#[tokio::test]
async fn a_turn_without_end_is_ended_and_noise_is_no_sign_of_life() {
    let mut bench = Bench::new();
    bench.config.turn_limit = Duration::from_secs(1);
    let mut backend = bench.backend();
    let events = finish(backend.send(said("fake:endless"))).await;
    assert_eq!(failure(&events), Some(FailureKind::Stalled));

    bench.config.turn_limit = Duration::from_secs(600);
    bench.config.silence_limit = Duration::from_millis(500);
    let mut backend = bench.backend();
    let events = finish(backend.send(said("fake:noise"))).await;
    assert_eq!(failure(&events), Some(FailureKind::Stalled));
}

#[tokio::test]
async fn the_rider_s_model_is_the_one_run() {
    let bench = Bench::new();
    let mut backend = bench.backend();
    backend.start(Start {
        model: "opus".to_owned(),
        ..start(None)
    });
    finish(backend.send(said("Hi"))).await;
    let given = bench.file("args.txt");
    assert!(given.contains("--model\nopus"), "{given}");
    // What he has not chosen is the usual one.
    assert!(given.contains("--effort\nmedium"), "{given}");
}

#[tokio::test]
async fn the_rider_s_effort_is_told_and_the_conversation_goes_on() {
    let bench = Bench::new();
    let mut backend = bench.backend();
    finish(backend.send(said("Hi"))).await;
    // Another effort is another child that takes the same conversation up.
    backend.start(Start {
        effort: "xhigh".to_owned(),
        ..start(Some("session-1"))
    });
    let events = finish(backend.send(said("Think harder"))).await;
    assert_eq!(failure(&events), None);
    let given = bench.file("args.txt");
    assert!(given.contains("--effort\nxhigh"), "{given}");
    assert!(given.contains("--resume\nsession-1"), "{given}");
}

#[tokio::test]
async fn a_claude_code_that_does_not_know_the_effort_says_so() {
    let bench = Bench::new();
    for session in [None, Some("session-1")] {
        let mut backend = bench.backend();
        backend.start(Start {
            effort: "fake:unknown".to_owned(),
            ..start(session)
        });
        let events = finish(backend.send(said("Hi"))).await;
        assert_eq!(failure(&events), Some(FailureKind::Outdated));
        let Some(TurnEvent::Failed(failure)) = events.last() else {
            panic!("{events:?}");
        };
        assert!(
            failure.message.contains("Update Claude Code"),
            "{failure:?}"
        );
        assert!(!failure.message.contains("--"), "{failure:?}");
        // Asked once, not again without the conversation.
        assert_eq!(bench.file("starts.txt").lines().count(), 1);
        std::fs::remove_file(bench.directory.path().join("workspace/starts.txt")).unwrap();
    }
}

/// The next step of a sign-in, with a limit.
async fn step(sign_in: &mut SignIn) -> SignInStep {
    tokio::time::timeout(Duration::from_secs(20), sign_in.steps.recv())
        .await
        .expect("a step")
        .expect("the sign-in runs")
}

#[tokio::test]
async fn the_rider_signs_in_without_a_terminal() {
    let bench = Bench::new();
    let workspace = bench.directory.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    std::fs::write(workspace.join("signed-out"), "").unwrap();
    let mut backend = bench.backend();
    let kind = |status: Status| match status {
        Status::Unavailable(failure) => Some(failure.kind),
        Status::Ready { .. } => None,
    };
    assert_eq!(kind(backend.status().await), Some(FailureKind::NotLoggedIn));

    let mut sign_in = backend.sign_in().unwrap();
    assert_eq!(
        step(&mut sign_in).await,
        SignInStep::Page("https://claude.example/oauth?state=abc".to_owned())
    );
    sign_in.code.send("wrong-code".to_owned()).await.unwrap();
    let SignInStep::Ended(Status::Unavailable(failure)) = step(&mut sign_in).await else {
        panic!("a wrong code signs nobody in");
    };
    assert_eq!(failure.kind, FailureKind::NotLoggedIn);
    assert_eq!(failure.message, "Signing in did not work. Start it again.");
    assert_eq!(bench.file("login-args.txt"), "auth\nlogin\n--claudeai\n");

    let mut sign_in = backend.sign_in().unwrap();
    assert!(matches!(step(&mut sign_in).await, SignInStep::Page(_)));
    sign_in.code.send(" right-code ".to_owned()).await.unwrap();
    assert!(matches!(
        step(&mut sign_in).await,
        SignInStep::Ended(Status::Ready { .. })
    ));
}

#[tokio::test]
async fn a_sign_in_is_given_up_or_runs_out_of_time() {
    let mut bench = Bench::new();
    let mut backend = bench.backend();
    let mut sign_in = backend.sign_in().unwrap();
    assert!(matches!(step(&mut sign_in).await, SignInStep::Page(_)));
    sign_in.cancel.cancel();
    assert_eq!(step(&mut sign_in).await, SignInStep::Cancelled);

    bench.config.sign_in_limit = Duration::from_millis(300);
    let mut sign_in = bench.backend().sign_in().unwrap();
    let mut last = step(&mut sign_in).await;
    if matches!(last, SignInStep::Page(_)) {
        last = step(&mut sign_in).await;
    }
    let SignInStep::Ended(Status::Unavailable(failure)) = last else {
        panic!("it does not wait for ever: {last:?}");
    };
    assert!(failure.message.contains("too long"), "{failure:?}");
}

#[tokio::test]
async fn a_turn_has_an_end_well_before_two_hours() {
    let bench = Bench::new();
    assert!(bench.config.turn_limit <= Duration::from_secs(3600));
}

/// Until the child has said, on its way up, that it runs.
async fn started(bench: &Bench, starts: usize) {
    let path = bench.directory.path().join("workspace/starts.txt");
    for _ in 0..600 {
        if std::fs::read_to_string(&path).is_ok_and(|text| text.lines().count() >= starts) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("no child was started");
}

#[tokio::test]
async fn a_child_made_ready_is_told_nothing_until_a_message_is_sent() {
    let bench = Bench::new();
    let mut backend = bench.backend();
    backend.start(start(None));
    backend.prepare();
    started(&bench, 1).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    let input = bench.directory.path().join("workspace/input.txt");
    assert!(
        std::fs::read_to_string(&input)
            .unwrap_or_default()
            .is_empty()
    );

    // The same conversation again: the child that waits answers.
    backend.start(start(None));
    backend.prepare();
    let events = finish(backend.send(said("Hi"))).await;
    assert_eq!(text(&events), "Hello.");
    assert_eq!(bench.starts(), 1);
    assert_eq!(bench.file("input.txt").lines().count(), 1);
    backend.shutdown().await;
}

#[tokio::test]
async fn another_conversation_takes_the_place_of_the_child_that_waits() {
    let bench = Bench::new();
    let mut backend = bench.backend();
    backend.start(start(None));
    backend.prepare();
    started(&bench, 1).await;
    backend.start(start(Some("earlier")));
    let events = finish(backend.send(said("Hi"))).await;
    assert_eq!(events[0], TurnEvent::Session("earlier".to_owned()));
    assert_eq!(bench.starts(), 2);
    assert!(!bench.file("input.txt").contains("FTP 210 W."));
    backend.shutdown().await;
}

#[tokio::test]
async fn a_child_that_waited_for_a_lost_session_goes_on_afresh() {
    let bench = Bench::new();
    let mut backend = bench.backend();
    backend.start(start(Some("gone")));
    backend.prepare();
    started(&bench, 1).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    let events = finish(backend.send(said("Hi"))).await;
    assert_eq!(text(&events), "Hello.");
    assert!(bench.file("input.txt").contains("FTP 210 W."));
    backend.shutdown().await;
}
