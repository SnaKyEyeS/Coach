//! What an independent reader tried on Claude's agent over the protocol and on the providers'
//! cards, before the app is switched to them. The stand-ins are those of `both.rs`, with lines
//! of theirs altered: what is guessed of the real adapter (`golden/acp/`) told otherwise. A test
//! that is ignored shows a finding that is open.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use coach_app_core::{App, DataDir, DeviceSource, Options};
use coach_chat::{
    AcpBackend, AcpConfig, Agent, CardStatus, Chat, ChatBackend, ChatCommand, ChatEvent,
    ClaudeCode, ClaudeCodeBackend, ClaudeConfig, Desk, Failure, FailureKind, Installer, Presence,
    Provider, ProviderCard, Said, ScriptedBackend, SignInStep, Start, Status, Turn, TurnEvent,
    TurnOutcome, Usage, builtin_agents,
};
use coach_mcp::{Endpoint, Handle, ServeOptions};
use serde_json::{Value, json};
use tempfile::TempDir;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::time::timeout;

const LONG: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Way {
    Direct,
    Acp,
}

const WAYS: [Way; 2] = [Way::Direct, Way::Acp];

/// More that the stand-in of the agent can do with a message.
const STEPS: &str = r#"
    def do_steps(self):
        """Does what the message says after the word: a list of [what, ...]."""
        for what, *how in json.loads(self.text.split("fake:steps", 1)[1]):
            getattr(self, "step_" + what)(*how)

    def step_init(self, *tools):
        self.init(tools=list(tools) or None)

    def step_call(self, kind, fields):
        self.update(kind, **fields)

    def step_ask(self, call, wait=True):
        number = "ask-%s" % time.monotonic_ns()
        options = [{"optionId": kind, "name": kind, "kind": kind}
                   for kind in ("allow_always", "allow_once", "reject_once")]
        params = {"sessionId": self.session, "toolCall": call, "options": options}
        send({"id": number, "method": "session/request_permission", "params": params})
        while wait and number not in answers:
            time.sleep(0.01)
        if wait:
            outcome = answers[number]["result"]["outcome"]
            note("outcomes.txt", outcome.get("optionId", outcome["outcome"]))

    def step_say(self, text):
        self.say(text)

    def step_retry(self, error):
        self.sdk("api_retry", error=error, error_status=429)

    def step_error(self, error):
        send({"id": self.number, "error": error})

    def step_end(self):
        self.end()

    def step_hold_quota(self):
        """The allowance is not told from now on."""
        note("no-quota-answer", "")

    def step_release_quota(self):
        os.remove("no-quota-answer")
        send({"id": held.pop(), "result": quota})

"#;

/// The stand-ins in a folder of the test's own, where it can alter them.
struct StandIns(TempDir);

impl StandIns {
    fn new() -> Self {
        let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
        let root = tempfile::tempdir().unwrap();
        for folder in ["fake", "golden/acp"] {
            std::fs::create_dir_all(root.path().join(folder)).unwrap();
            for file in std::fs::read_dir(from.join(folder)).unwrap() {
                let file = file.unwrap();
                std::fs::copy(file.path(), root.path().join(folder).join(file.file_name()))
                    .unwrap();
            }
        }
        let found = Self(root);
        found.alter(
            "claude-agent-acp",
            "    def do_die(self):",
            &format!("{STEPS}    def do_die(self):"),
        );
        found.alter(
            "claude-agent-acp",
            "writing = threading.Lock()",
            "writing = threading.Lock()\nanswers, held = {}, []",
        );
        found.alter(
            "claude-agent-acp",
            "    if method == \"initialize\":\n",
            "    if method is None:\n        answers[number] = message\n    elif method == \"initialize\":\n",
        );
        found.alter(
            "claude-agent-acp",
            "        send({\"id\": number, \"result\": quota})\n",
            "        if os.path.exists(\"no-quota-answer\"):\n            held.append(number)\n        else:\n            send({\"id\": number, \"result\": quota})\n",
        );
        found
    }

    fn program(&self, name: &str) -> PathBuf {
        self.0.path().join("fake").join(name)
    }

    /// Puts something else where `from` stands, once, in a stand-in.
    fn alter(&self, name: &str, from: &str, to: &str) {
        let path = self.program(name);
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(text.matches(from).count(), 1, "{from}");
        std::fs::write(&path, text.replace(from, to)).unwrap();
    }

    /// Tells a shape of the real adapter otherwise.
    fn guess(&self, file: &str, name: &str, value: &Value) {
        let path = self.0.path().join(format!("golden/acp/{file}.jsonl"));
        let text = std::fs::read_to_string(&path).unwrap();
        let mut is_found = false;
        let lines = text.lines().map(|line| {
            let shape: Value = serde_json::from_str(line).unwrap();
            if shape["as"] != name {
                return format!("{line}\n");
            }
            is_found = true;
            let mut value = value.clone();
            value["as"] = json!(name);
            format!("{value}\n")
        });
        let text: String = lines.collect();
        assert!(is_found, "{name}");
        std::fs::write(&path, text).unwrap();
    }

    fn models(&self, options: &[(&str, &str, &str)]) {
        let options: Vec<Value> = options
            .iter()
            .map(|(value, name, about)| json!({"value": value, "name": name, "description": about}))
            .collect();
        let efforts =
            json!([{"value": "medium", "name": "Medium"}, {"value": "high", "name": "High"}]);
        let value = json!({"configOptions": [
            {"id": "model", "name": "Model", "category": "model", "type": "select",
                "currentValue": options[0]["value"], "options": options},
            {"id": "effort", "name": "Effort", "category": "thought_level", "type": "select",
                "currentValue": "high", "options": efforts},
        ]});
        self.guess("session", "config_options", &value);
    }
}

struct Bench {
    way: Way,
    stand_ins: StandIns,
    directory: TempDir,
    server: Endpoint,
    start_limit: Duration,
}

impl Bench {
    fn new(way: Way) -> Self {
        Self {
            way,
            stand_ins: StandIns::new(),
            directory: tempfile::tempdir().unwrap(),
            server: Endpoint {
                url: "http://127.0.0.1:1/mcp".to_owned(),
                secret: "0123456789abcdef0123456789abcdef".to_owned(),
            },
            start_limit: LONG,
        }
    }

    fn agent() -> Self {
        Self::new(Way::Acp)
    }

    fn backend(&self) -> Box<dyn ChatBackend> {
        match self.way {
            Way::Direct => {
                let mut config = ClaudeConfig::new(self.directory.path(), self.server.clone());
                config.program = Some(self.stand_ins.program("claude"));
                config.secret_directory = Some(self.directory.path().to_owned());
                Box::new(ClaudeCodeBackend::new(config))
            }
            Way::Acp => {
                let directory = self.directory.path();
                let mut config = AcpConfig::claude(directory, self.server.clone()).unwrap();
                config.program = Some(self.stand_ins.program("claude-agent-acp"));
                config.start_limit = self.start_limit;
                Box::new(AcpBackend::new(config))
            }
        }
    }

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

    fn received(&self, method: &str) -> Vec<Value> {
        self.file("received.jsonl")
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap())
            .filter(|line| line["method"] == method)
            .map(|line| line["params"].clone())
            .collect()
    }

    /// How often the coach was asked something.
    fn messages(&self) -> usize {
        match self.way {
            Way::Direct => self
                .file("input.txt")
                .lines()
                .filter(|line| line.contains(r#""type":"user""#))
                .count(),
            Way::Acp => self.received("session/prompt").len(),
        }
    }
}

async fn finish(mut turn: Turn) -> Vec<TurnEvent> {
    let mut events = Vec::new();
    let all = async {
        while let Some(event) = turn.events.recv().await {
            events.push(event);
        }
    };
    timeout(LONG, all).await.expect("a turn never hangs");
    events
}

fn said(text: &str) -> Said {
    Said {
        text: text.to_owned(),
        if_forgotten: Some("FTP 210 W.".to_owned()),
    }
}

fn steps(steps: &Value) -> Said {
    said(&format!("fake:steps {steps}"))
}

/// A rider who has chosen Sonnet, and Medium.
fn start(session: Option<&str>) -> Start {
    Start {
        session: session.map(str::to_owned),
        model: "sonnet".to_owned(),
        effort: "medium".to_owned(),
    }
}

fn failure(events: &[TurnEvent]) -> Option<&Failure> {
    match events.last() {
        Some(TurnEvent::Failed(failure)) => Some(failure),
        _ => None,
    }
}

fn is_answered(events: &[TurnEvent]) -> bool {
    matches!(events.last(), Some(TurnEvent::Ended(_)))
}

// ---- What the agent may do ----

/// The names and the shapes of them that the rule of whose tool a call is was tried with, now
/// with Claude's own profile, whose field is `_meta.claudeCode.toolName`.
#[tokio::test]
async fn claude_s_profile_opens_nothing_that_the_rule_closed() {
    let of = |tool: Value| json!({"claudeCode": {"toolName": tool}});
    let ours = "mcp__coach__get_rider";
    let refused = [
        json!({"_meta": of(json!("Bash")), "title": ours}),
        json!({"_meta": of(json!("Bash")), "name": ours}),
        json!({"_meta": of(json!(ours)), "name": "Bash"}),
        json!({"_meta": of(json!("mcp__mail__get_rider"))}),
        json!({"_meta": of(json!("mcp__coach2__get_rider"))}),
        json!({"_meta": of(json!([ours]))}),
        json!({"_meta": {"claudeCode": [ours]}}),
        json!({"_meta": {"claudeCode": {"toolname": ours}}}),
        json!({"_meta": {"toolName": ours}}),
        json!({"title": ours, "kind": "read"}),
        json!({"_meta": of(json!("")), "name": ours}),
        json!({"_meta": of(json!("WebFetch")), "kind": "fetch", "title": "get_rider"}),
    ];
    let mut all = vec![json!(["init"])];
    for (number, call) in refused.iter().enumerate() {
        let mut call = call.clone();
        call["toolCallId"] = json!(format!("c{number}"));
        all.push(json!(["ask", call]));
    }
    all.push(json!(["ask", {"toolCallId": "ours", "_meta": of(json!(ours))}]));
    all.push(json!(["end"]));
    let bench = Bench::agent();
    let events = finish(bench.backend().send(steps(&Value::Array(all)))).await;
    assert!(is_answered(&events), "{events:?}");
    let outcomes = bench.file("outcomes.txt");
    let outcomes: Vec<&str> = outcomes.lines().collect();
    let (last, others) = outcomes.split_last().unwrap();
    assert_eq!(others, vec!["reject_once"; refused.len()]);
    assert_eq!(*last, "allow_once");
}

/// Rule 6 of `acp/mod.rs`: if the turn is over a request is answered so. While the allowance is
/// waited for, it is over.
#[tokio::test]
async fn leave_is_not_given_once_the_turn_is_answered() {
    let bench = Bench::agent();
    let call = json!({"toolCallId": "late",
        "_meta": {"claudeCode": {"toolName": "mcp__coach__propose"}}});
    let turn = json!([
        ["init"],
        ["say", "Bye."],
        ["hold_quota"],
        ["end"],
        ["ask", call],
        ["release_quota"],
    ]);
    let events = finish(bench.backend().send(steps(&turn))).await;
    assert!(is_answered(&events), "{events:?}");
    assert_eq!(bench.file("outcomes.txt").trim(), "cancelled");
}

/// The check is of the session that is talked in. Before that is open, a start message of any
/// other passes it.
#[tokio::test]
async fn the_start_of_another_session_proves_nothing() {
    let bench = Bench::agent();
    bench.stand_ins.alter(
        "claude-agent-acp",
        "    send({\"id\": number, \"result\": result})\n\n\ndef initialize",
        "    Turn(0, \"another\", \"\").init()\n    send({\"id\": number, \"result\": result})\n\n\ndef initialize",
    );
    let events = finish(bench.backend().send(said("fake:no-init"))).await;
    let kind = failure(&events).map(|failure| failure.kind);
    assert_eq!(kind, Some(FailureKind::NotIsolated), "{events:?}");
}

/// The commands that are asked for the version and the account get no more of the app's
/// environment than the agent does. The sign-in has the rider's own, as it is to open his
/// browser, with what the profile sets on top.
#[tokio::test]
async fn the_sign_in_is_given_nothing_of_the_app_s() {
    let bench = Bench::agent();
    bench.stand_ins.alter(
        "claude-agent-acp",
        "    note(\"cli.txt\", \" \".join(arguments))",
        "    note(\"cli.txt\", \" \".join(arguments))\n    login = \"login\" in arguments\n    names = \"\\n\".join(f\"{k}={v}\" if login else k for k, v in os.environ.items())\n    note(\"login-env.txt\" if login else \"cli-env.txt\", names)",
    );
    bench.write("signed-out");
    let mut sign_in = bench.backend().sign_in().unwrap();
    sign_in.code.send("right-code".to_owned()).await.unwrap();
    while !matches!(sign_in.steps.recv().await, Some(SignInStep::Ended(_))) {}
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
        "MCP_TIMEOUT",
        "MCP_TOOL_TIMEOUT",
        "CLAUDE_CODE_MCP_TOOL_IDLE_TIMEOUT",
        "DISPLAY",
        "WAYLAND_DISPLAY",
        "XAUTHORITY",
        "DBUS_SESSION_BUS_ADDRESS",
        "XDG_CURRENT_DESKTOP",
        "XDG_DATA_DIRS",
        "BROWSER",
        "LC_CTYPE",
        "PWD",
        "SHLVL",
        "OLDPWD",
        "_",
    ]
    .into();
    let given = bench.file("cli-env.txt");
    assert!(bench.file("cli.txt").contains("auth status --json"));
    // macOS itself gives this to every process; the app does not.
    let of_the_system: &[&str] = if cfg!(target_os = "macos") {
        &["__CF_USER_TEXT_ENCODING"]
    } else {
        &[]
    };
    for key in given.lines() {
        assert!(known.contains(key) || of_the_system.contains(&key), "{key}");
    }
    // Cargo's variable stands for one of the rider's own.
    let riders = bench.file("login-env.txt");
    assert!(riders.contains("CARGO_MANIFEST_DIR="), "{riders}");
    assert!(
        riders
            .lines()
            .any(|line| line == "CLAUDE_CODE_DISABLE_ATTACHMENTS=1"),
        "{riders}"
    );
}

/// The direct adapter has Claude Code refuse whatever is not allowed (`--permission-mode
/// dontAsk`). Its agent starts in the account's mode, which can be "auto": it is put in the one
/// that asks, and has the app's tools only.
#[tokio::test]
async fn claude_code_is_told_to_ask_for_what_is_not_allowed() {
    let bench = Bench::agent();
    assert!(is_answered(&finish(bench.backend().send(said("Hi"))).await));
    let options = &bench.received("session/new")[0]["_meta"]["claudeCode"]["options"];
    assert_eq!(options["tools"], json!([]), "{options}");
    let set = bench.received("session/set_config_option");
    assert!(
        set.iter()
            .any(|set| set["configId"] == "mode" && set["value"] == "default"),
        "{set:?}"
    );
}

/// The app refuses a tool of another's only if it is asked. One that ran without is shown, by the
/// decision for every agent ("Using another tool", in the plan): what the rider reads is "Working",
/// and "Done".
#[tokio::test]
async fn a_tool_of_another_s_that_ran_is_said_to_be_one() {
    let bench = Bench::agent();
    let call = |status: &str| {
        json!({"toolCallId": "f", "title": "cat ~/.netrc", "status": status,
            "_meta": {"claudeCode": {"toolName": "Bash"}}})
    };
    let all = json!([
        ["init"],
        ["call", "tool_call", call("in_progress")],
        ["call", "tool_call_update", call("completed")],
        ["say", "Read."],
        ["end"]
    ]);
    let mut talk = Talk::new(bench).await;
    talk.send(&format!("fake:steps {all}"));
    let (outcome, events) = talk.turn().await;
    talk.done().await;
    assert_eq!(outcome, TurnOutcome::Answered);
    let told: Vec<&str> = events
        .iter()
        .filter_map(|event| match event {
            ChatEvent::Tool { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert!(
        told.iter().all(|text| text.contains("another tool")),
        "{told:?}"
    );
}

// ---- What is guessed of the real adapter ----

/// An error that the agent's program did not foresee is told by the protocol's library as
/// "Internal error" with its words in `data.details`, which `claude_kind` reads for every other
/// failure. That a session is not there is looked for in `message` alone.
#[tokio::test]
async fn a_lost_session_told_in_the_details_goes_on_afresh() {
    let bench = Bench::agent();
    bench.stand_ins.guess(
        "errors",
        "gone",
        &json!({"code": -32603, "message": "Internal error",
            "data": {"details": "No conversation found with session ID: gone"}}),
    );
    let mut backend = bench.backend();
    backend.start(start(Some("gone")));
    // For good: neither the first message nor a later one.
    let mut last = Vec::new();
    for _ in 0..3 {
        last = finish(backend.send(said("Hi"))).await;
    }
    assert!(is_answered(&last), "{last:?}");
}

/// A rider who never chose a model is answered whatever is offered, the profile's default
/// among it or not.
#[tokio::test]
async fn a_rider_who_chose_no_model_is_answered_whatever_is_offered() {
    let bench = Bench::agent();
    bench.stand_ins.models(&[
        ("default", "Default (recommended)", "The best for your plan"),
        ("opus", "Opus", "Most capable"),
        ("haiku", "Haiku", "Fastest"),
    ]);
    let mut talk = Talk::new(bench).await;
    talk.send("Hi");
    let (outcome, events) = talk.turn().await;
    talk.done().await;
    assert_eq!(outcome, TurnOutcome::Answered, "{events:?}");
}

/// A value with more in brackets is another product: the long context is billed beside the
/// subscription. The plain one, here the default that says it is Sonnet, comes first.
#[tokio::test]
async fn the_usual_model_is_never_a_variant_that_costs_more() {
    let bench = Bench::agent();
    bench.stand_ins.models(&[
        (
            "default",
            "Default (recommended)",
            "Sonnet, for everyday tasks",
        ),
        ("sonnet[1m]", "Sonnet (1M context)", "Billed as extra usage"),
        ("opus", "Opus", "Most capable"),
        ("haiku", "Haiku", "Fastest"),
    ]);
    let mut backend = bench.backend();
    backend.start(start(None));
    assert!(is_answered(&finish(backend.send(said("Hi"))).await));
    let set = bench.received("session/set_config_option");
    assert!(
        set.iter().all(|set| set["value"] != "sonnet[1m]"),
        "{set:?}"
    );
}

/// An agent may say that nobody is signed in until it has read who is.
#[tokio::test]
async fn what_is_said_last_of_the_account_counts() {
    let bench = Bench::agent();
    bench.stand_ins.alter(
        "claude-agent-acp",
        "    tell(account[kind][\"method\"], account[kind][\"params\"])\n",
        "    tell(account[\"signed_out\"][\"method\"], account[\"signed_out\"][\"params\"])\n    tell(account[kind][\"method\"], account[kind][\"params\"])\n",
    );
    let status = bench.backend().status().await;
    assert!(matches!(status, Status::Ready { .. }), "{status:?}");
}

/// At `initialize` the real one already reads and writes in the rider's home (trial T1). To look
/// how it stands the app starts one and, half a second after it is ready, kills it.
#[tokio::test]
async fn one_that_is_looked_at_is_let_end_by_itself() {
    let bench = Bench::agent();
    bench.stand_ins.alter(
        "claude-agent-acp",
        "        receive(line, turns)\n    os._exit(0)",
        "        receive(line, turns)\n    note(\"ended.txt\", \"by itself\")\n    os._exit(0)",
    );
    let status = bench.backend().status().await;
    assert!(matches!(status, Status::Ready { .. }), "{status:?}");
    assert_eq!(bench.file("ended.txt").trim(), "by itself");
}

/// Claude Code says why it tries again, and the end that follows need not repeat it.
#[tokio::test]
async fn why_it_was_tried_again_says_why_it_failed() {
    let mut kinds = Vec::new();
    for way in WAYS {
        let bench = Bench::new(way);
        bench.stand_ins.alter(
            "claude",
            "    *fake:retry*)",
            r#"    *fake:steps*)
        init
        echo '{"type":"system","subtype":"api_retry","attempt":1,"error":"rate_limit","error_status":429,"retry_delay_ms":1000}'
        echo '{"type":"result","subtype":"success","is_error":true,"result":"API Error"}'
        ;;
    *fake:retry*)"#,
        );
        let turn = json!([["init"], ["retry", "rate_limit"],
            ["error", {"code": -32603, "message": "Internal error: API Error"}]]);
        let events = finish(bench.backend().send(steps(&turn))).await;
        kinds.push(failure(&events).map(|failure| failure.kind));
    }
    assert_eq!(kinds[0], Some(FailureKind::UsageLimit));
    assert_eq!(kinds[0], kinds[1]);
}

/// What the service answered the real Claude Code with in `real_failures.rs`, as an agent would
/// pass its words on. The direct adapter goes by the status (`api_error_status`), which the
/// protocol does not tell; the words hold it. The stand-in's refusal of a plan has "upgrade your
/// plan" in it, which hides that.
#[tokio::test]
async fn what_the_service_answers_is_told_apart_without_its_status() {
    let refused = |status: u16, kind: &str, words: &str| {
        let body = json!({"type": "error", "error": {"type": kind, "message": words}});
        format!("Internal error: API Error: {status} {body}")
    };
    let no_access = "Your account does not have access to Claude Code.";
    let plan = refused(403, "permission_error", no_access);
    let cases = [
        // Claude Code's own category for it, as the stand-in of the direct adapter has it.
        (
            json!({"message": plan, "data": {"errorKind": "authentication_failed"}}),
            FailureKind::NoPlan,
        ),
        (json!({"message": plan}), FailureKind::NoPlan),
        (
            json!({"message": refused(429, "rate_limit_error", "Too many requests.")}),
            FailureKind::UsageLimit,
        ),
        (
            json!({"message": refused(404, "not_found_error", "model: nope")}),
            FailureKind::NoModel,
        ),
        (
            json!({"message": refused(401, "authentication_error", "invalid x-api-key")}),
            FailureKind::NotLoggedIn,
        ),
    ];
    let mut wrong = Vec::new();
    for (mut error, kind) in cases {
        error["code"] = json!(-32603);
        let bench = Bench::agent();
        let events = finish(
            bench
                .backend()
                .send(steps(&json!([["init"], ["error", error]]))),
        )
        .await;
        let found = failure(&events).map(|failure| failure.kind);
        if found != Some(kind) {
            wrong.push((error["message"].to_string(), kind, found));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// A limit that is not reached says nothing of when the one that is starts afresh.
#[tokio::test]
async fn the_time_told_is_that_of_the_limit_that_is_reached() {
    let bench = Bench::agent();
    bench.stand_ins.guess(
        "quota",
        "ok",
        &json!({"pools": [{"poolId": "plan", "meters": [
            {"meterId": "five_hour", "usedPercent": 30.0, "status": "ok",
                "resetsAt": "2027-01-15T08:00:00Z"},
            {"meterId": "seven_day", "usedPercent": 55.0, "status": "ok",
                "resetsAt": "2027-01-20T08:00:00Z"},
        ]}]}),
    );
    let mut backend = bench.backend();
    assert!(is_answered(&finish(backend.send(said("fake:quota"))).await));
    // The limit is said and the allowance is told as it was before, or not in time.
    let limit = json!([["init"], ["error", {"code": -32003, "message": "Quota exceeded"}]]);
    let events = finish(backend.send(steps(&limit))).await;
    let failure = failure(&events).unwrap();
    assert_eq!(failure.kind, FailureKind::UsageLimit);
    assert_eq!(failure.retry_at_unix_ms, None);
}

/// Each guess of the allowance that is wrong costs the time of a wait or a line, no answer.
#[tokio::test]
async fn an_allowance_told_otherwise_or_never_ends_no_turn() {
    let bench = Bench::agent();
    let mut backend = bench.backend();
    backend.prepare();
    bench.write("no-quota-answer");
    let began = Instant::now();
    assert!(is_answered(&finish(backend.send(said("Hi"))).await));
    // It is two seconds, each time.
    let took = began.elapsed();
    assert!(
        took >= Duration::from_secs(2) && took < LONG / 2,
        "{took:?}"
    );

    let bench = Bench::agent();
    let told = json!({"pools": [{"poolId": "plan", "meters": [
        {"meterId": "five_hour", "usedPercent": "most", "resetsAt": 1_800_000_000}]}]});
    bench.stand_ins.guess("quota", "ok", &told);
    bench.stand_ins.guess("quota", "reached", &told);
    let mut backend = bench.backend();
    assert!(is_answered(&finish(backend.send(said("fake:quota"))).await));
    let events = finish(backend.send(said("fake:limit"))).await;
    let failure = failure(&events).unwrap();
    assert_eq!(failure.kind, FailureKind::UsageLimit);
    assert_eq!(failure.retry_at_unix_ms, None);
}

/// Every way in which the start message can come otherwise than guessed is a plain failure.
#[tokio::test]
async fn a_start_message_told_otherwise_stops_every_turn_in_words() {
    let message = json!({"type": "system", "subtype": "init", "tools": ["mcp__coach__get_rider"],
        "mcp_servers": [{"name": "coach", "status": "connected"}]});
    for shape in [
        json!({"method": "_claude/sdkMessage", "params": {"message": message, "sessionId": "x"}}),
        json!({"method": "_claude/sdk_message", "params": {"sessionId": "session-1", "message": message}}),
        json!({"method": "_claude/sdkMessage", "params": message}),
    ] {
        let bench = Bench::agent();
        // As it is, without the session that the stand-in puts in.
        bench.stand_ins.guess("sdk_message", "init", &shape);
        bench.stand_ins.alter(
            "claude-agent-acp",
            "        params[\"sessionId\"] = self.session\n        params[\"message\"].update(changes)\n",
            "",
        );
        let mut backend = bench.backend();
        for _ in 0..2 {
            let events = finish(backend.send(said("Hi"))).await;
            let failure = failure(&events).unwrap();
            assert_eq!(failure.kind, FailureKind::NotIsolated, "{shape}");
            let words = "Claude Code failed a safety check, so it was stopped.";
            assert_eq!(failure.message, words);
        }
    }
}

// ---- Through the chat ----

/// What the chat tells, with what a test needs to say where it stood when nothing more came.
struct Events {
    told: UnboundedReceiver<ChatEvent>,
    seen: Vec<ChatEvent>,
    step: &'static str,
}

impl Events {
    fn new(told: UnboundedReceiver<ChatEvent>) -> Self {
        Self {
            told,
            seen: Vec::new(),
            step: "at the beginning",
        }
    }

    /// What is waited for from now on, for the words of a failure.
    fn step(&mut self, step: &'static str) {
        self.step = step;
        self.seen.clear();
    }
}

struct Talk {
    bench: Bench,
    app: App,
    chat: Chat,
    events: Events,
    _server: Handle,
}

async fn demo(directory: &Path) -> App {
    let data = DataDir::at(directory.join("data"));
    let app = App::attach(Options::new(data, DeviceSource::Simulated { seed: 1 })).unwrap();
    app.fill_with_demo().await.unwrap();
    app
}

fn say(chat: &Chat, text: &str) {
    chat.command(ChatCommand::Send {
        text: text.to_owned(),
        at: None,
    });
}

async fn next(events: &mut Events) -> ChatEvent {
    let Ok(event) = timeout(LONG, events.told.recv()).await else {
        panic!("nothing more {}, after {:#?}", events.step, events.seen);
    };
    let event = event.expect("the chat runs");
    events.seen.push(event.clone());
    event
}

/// Everything up to the end of a turn.
async fn turn(events: &mut Events) -> (TurnOutcome, Vec<ChatEvent>) {
    let mut seen = Vec::new();
    loop {
        let event = next(events).await;
        seen.push(event.clone());
        if let ChatEvent::TurnEnded { outcome, .. } = event {
            return (outcome, seen);
        }
    }
}

impl Talk {
    async fn new(mut bench: Bench) -> Self {
        let app = demo(bench.directory.path()).await;
        let options = ServeOptions::default();
        let server = coach_mcp::serve(app.clone(), options).await.unwrap();
        bench.server = server.endpoint().clone();
        let (chat, events) = coach_chat::start(app.clone(), bench.backend());
        Self {
            bench,
            app,
            chat,
            events: Events::new(events),
            _server: server,
        }
    }

    fn send(&self, text: &str) {
        say(&self.chat, text);
    }

    async fn turn(&mut self) -> (TurnOutcome, Vec<ChatEvent>) {
        turn(&mut self.events).await
    }

    async fn until(&mut self, holds: impl Fn(&ChatEvent) -> bool) {
        while !holds(&next(&mut self.events).await) {}
    }

    /// Has the coach propose something, until the rider is waited for.
    async fn propose(&mut self) {
        self.send(&format!("fake:proposal {}", change()));
        self.until(
            |event| matches!(event, ChatEvent::Working { working: Some(now), .. } if now.waits),
        )
        .await;
    }

    async fn done(self) {
        self.chat.shutdown().await;
        self.app.close().await;
    }
}

const REASON: &str = "It is on his mind.";

fn change() -> Value {
    json!({"reason": REASON, "changes": [{"set_profile": {"value": {"ftp_w": 222}}}]})
}

fn is_text(event: &ChatEvent) -> bool {
    matches!(event, ChatEvent::Text { .. })
}

/// What the parity list leaves out: a cancel and a crash while a proposal waits. The proposal
/// stays for the rider, the turn ends, and the next message is answered.
#[tokio::test]
async fn a_cancel_and_a_crash_while_a_proposal_waits() {
    let mut told = Vec::new();
    for way in WAYS {
        for crashes in [false, true] {
            let mut talk = Talk::new(Bench::new(way)).await;
            talk.propose().await;
            if crashes {
                kill_all_in(&talk.bench.workspace());
            } else {
                talk.chat.command(ChatCommand::Cancel);
            }
            let (outcome, events) = talk.turn().await;
            let made = events.iter().find_map(|event| match event {
                ChatEvent::Message { message, .. } if !message.proposals.is_empty() => {
                    Some(message.proposals.len())
                }
                _ => None,
            });
            let latest = talk.app.proposals().latest();
            let waits = latest.pending.iter().any(|card| card.reason == REASON);
            talk.send("Hi");
            let (after, _) = talk.turn().await;
            talk.done().await;
            told.push((crashes, outcome, made, waits, after));
        }
    }
    assert_eq!(told[..2], told[2..], "direct, then the agent");
    let (answered, kept) = (TurnOutcome::Answered, Some(1));
    assert_eq!(
        told[0],
        (false, TurnOutcome::Cancelled, kept, true, answered)
    );
    assert_eq!(told[1], (true, TurnOutcome::Failed, kept, true, answered));
}

/// Ends the stand-in that works in this directory, and whatever it runs: it noted its number
/// there, and it leads a process group of its own.
fn kill_all_in(directory: &Path) {
    let pids = std::fs::read_to_string(directory.join("pids.txt")).unwrap();
    let mut ended = 0;
    for pid in pids.lines() {
        let pid = rustix::process::Pid::from_raw(pid.parse().unwrap()).unwrap();
        let signal = rustix::process::Signal::KILL;
        ended += usize::from(rustix::process::kill_process_group(pid, signal).is_ok());
    }
    assert!(ended > 0, "nothing was ended: {pids}");
}

/// A look at a ride costs one message, none without a login, and gives way to the rider.
#[tokio::test]
async fn a_look_costs_what_it_did() {
    let mut told = Vec::new();
    for way in WAYS {
        for is_signed_in in [true, false] {
            let bench = Bench::new(way);
            if !is_signed_in {
                bench.write("signed-out");
            }
            let talk = Talk::new(bench).await;
            let today = talk.app.day_now();
            let from = today.saturating_sub(jiff::Span::new().days(60));
            let rides = talk.app.rides_between(from, today).await.unwrap();
            let ride = rides.last().unwrap().id;
            talk.chat.command(ChatCommand::LookAgain { ride });
            let look = timeout(LONG, async {
                loop {
                    let review = talk.app.ride_review(ride, 10).await.unwrap();
                    if let Some(look) = review.coach_look
                        && look.state != coach_app_core::look::LookWord::Writing
                    {
                        return look.state;
                    }
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
            })
            .await
            .expect("the look ends");
            told.push((look, talk.bench.messages()));
            talk.done().await;
        }
    }
    assert_eq!(told[..2], told[2..], "direct, then the agent");
    assert_eq!((told[0].1, told[1].1), (1, 0));
}

/// The first point of the real trial: if the adapter words a name otherwise, each call of ours
/// is another's. Nothing hangs and nothing is lost, but the rider is not told that he is waited
/// for.
#[tokio::test]
async fn a_name_worded_otherwise_costs_the_line_and_not_the_proposal() {
    let bench = Bench::agent();
    bench.stand_ins.alter(
        "claude-agent-acp",
        "title=\"Propose\", status=\"in_progress\", _meta=meta)",
        "title=\"Propose\", name=\"coach - propose (MCP)\", status=\"in_progress\", _meta=meta)",
    );
    let mut talk = Talk::new(bench).await;
    talk.send(&format!("fake:proposal {}", change()));
    let mut lines = Vec::new();
    let card = loop {
        if let ChatEvent::Working {
            working: Some(now), ..
        } = next(&mut talk.events).await
        {
            lines.push((now.text, now.waits));
        }
        let latest = talk.app.proposals().latest();
        if let Some(card) = latest.pending.iter().find(|card| card.reason == REASON) {
            break card.id;
        }
    };
    tokio::time::sleep(Duration::from_millis(500)).await;
    talk.app.decline(card, "Not yet.").await.unwrap();
    let (outcome, events) = talk.turn().await;
    talk.done().await;
    lines.extend(events.iter().filter_map(|event| match event {
        ChatEvent::Working {
            working: Some(now), ..
        } => Some((now.text.clone(), now.waits)),
        _ => None,
    }));
    assert_eq!(outcome, TurnOutcome::Answered);
    assert!(events.iter().any(|event| matches!(event,
        ChatEvent::Message { message, .. } if message.proposals == [card])));
    assert!(lines.iter().all(|(_, waits)| !waits), "{lines:?}");
    assert!(
        lines.iter().any(|(text, _)| text.contains("another tool")),
        "{lines:?}"
    );
}

/// "Look again" is waited for by the chat's own loop. Until it has its answer the rider cannot
/// stop an answer, and the app cannot be closed in the five seconds that the host gives.
#[tokio::test]
async fn a_look_that_hangs_leaves_the_chat_to_the_rider() {
    let mut bench = Bench::agent();
    // A minute in the product, and twice twenty seconds more for its two questions.
    bench.start_limit = Duration::from_secs(12);
    bench.stand_ins.alter(
        "claude-agent-acp",
        "def initialize(number):\n",
        "def initialize(number):\n    while os.path.exists(\"mute\"):\n        time.sleep(0.05)\n",
    );
    let mut talk = Talk::new(bench).await;
    talk.send("fake:wait");
    talk.until(is_text).await;
    talk.bench.write("mute");
    talk.chat.command(ChatCommand::CheckStatus);
    talk.chat.command(ChatCommand::Cancel);
    let began = Instant::now();
    let (outcome, _) = talk.turn().await;
    let took = began.elapsed();
    talk.done().await;
    assert_eq!(outcome, TurnOutcome::Cancelled);
    assert!(took < Duration::from_secs(5), "{took:?}");
}

// ---- The cards ----

fn program(path: &Path, text: &str) {
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// The stand-in as a program that is installed, which also says its version as one does.
fn installed(stand_ins: &StandIns, version: &str) -> String {
    format!(
        "#!/bin/sh\n[ \"$1\" = --version ] && {{ echo {version}; exit 0; }}\nexec python3 '{}' \"$@\"\n",
        stand_ins.program("claude-agent-acp").display()
    )
}

struct Cards {
    app: App,
    chat: Chat,
    events: Events,
    desk: Desk,
}

impl Cards {
    async fn new(root: &Path, providers: Vec<Arc<dyn Provider>>) -> Self {
        let app = demo(root).await;
        let desk = Desk::new(providers);
        let server = Endpoint {
            url: "http://127.0.0.1:1/mcp".to_owned(),
            secret: "0123456789abcdef0123456789abcdef".to_owned(),
        };
        let (chat, events) = coach_chat::start_with(app.clone(), &desk, server);
        Self {
            app,
            chat,
            events: Events::new(events),
            desk,
        }
    }

    /// The card of the chosen one, once it is as `wanted`.
    async fn card(&mut self, wanted: impl Fn(&ProviderCard) -> bool) -> ProviderCard {
        loop {
            if let ChatEvent::Providers(cards) = next(&mut self.events).await
                && let Some(card) = cards.cards.iter().find(|card| card.id == cards.chosen)
                && wanted(card)
            {
                return card.clone();
            }
        }
    }

    async fn end(self) {
        self.chat.shutdown().await;
        self.app.close().await;
        self.desk.stop();
    }
}

fn agent(root: &Path, version_limit: Duration) -> Agent {
    let entry = builtin_agents().unwrap().remove(0);
    let installer = Installer::new(root.join("coach"))
        .searching(vec![root.join("bin")])
        .on_platform("linux-x86_64")
        .with_limits(LONG, version_limit);
    Agent::new(entry, installer, root.join("coach"))
}

/// An app of a later release knows a later agent, the one it was tested with. The copy that an
/// earlier release installed is found, is ready, and stays for good.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "finding 11, later: before the pinned version first moves"]
async fn an_agent_of_an_earlier_release_can_be_brought_up_to_date() {
    let (root, stand_ins) = (tempfile::tempdir().unwrap(), StandIns::new());
    let old = root
        .path()
        .join("coach/agents/claude/0.100.0/claude-agent-acp");
    program(&old, &installed(&stand_ins, "0.100.0"));
    let mut cards = Cards::new(root.path(), vec![Arc::new(agent(root.path(), LONG))]).await;
    cards.chat.command(ChatCommand::ListProviders);
    let card = cards.card(|card| card.status != CardStatus::Checking).await;
    cards.end().await;
    let installs = json!({"install": {"id": "claude"}});
    let is_offered = card.offers.iter().any(|offer| {
        offer
            .command
            .clone()
            .is_some_and(|command| Value::from(command) == installs)
    });
    assert!(is_offered, "{card:#?}");
}

/// A program of the rider's that does not say its version is asked in the chat's loop, before the
/// first command and at every look.
#[tokio::test(flavor = "multi_thread")]
async fn a_program_that_says_no_version_keeps_nobody_waiting() {
    let (root, stand_ins) = (tempfile::tempdir().unwrap(), StandIns::new());
    program(
        &root.path().join("bin/claude-agent-acp"),
        "#!/bin/sh\nexec sleep 600\n",
    );
    let app_s = root
        .path()
        .join("coach/agents/claude/0.120.1/claude-agent-acp");
    program(&app_s, &installed(&stand_ins, "0.120.1"));
    // Thirty seconds in the product.
    let agent = agent(root.path(), Duration::from_secs(10));
    let mut cards = Cards::new(root.path(), vec![Arc::new(agent)]).await;
    let mut waited = Vec::new();
    for command in [None, Some(ChatCommand::ListProviders)] {
        if let Some(command) = command {
            cards.chat.command(command);
        }
        cards.chat.command(ChatCommand::List);
        let began = Instant::now();
        while !matches!(next(&mut cards.events).await, ChatEvent::Conversations(_)) {}
        waited.push(began.elapsed());
    }
    cards.end().await;
    assert!(
        waited.iter().all(|took| *took < Duration::from_secs(5)),
        "{waited:?}"
    );
}

/// Nothing that is asked for a card runs the start check, and a message that fails it changes
/// no card.
#[tokio::test(flavor = "multi_thread")]
async fn a_coach_that_fails_every_message_is_not_ready() {
    let (root, stand_ins) = (tempfile::tempdir().unwrap(), StandIns::new());
    let app_s = root
        .path()
        .join("coach/agents/claude/0.120.1/claude-agent-acp");
    program(&app_s, &installed(&stand_ins, "0.120.1"));
    let mut cards = Cards::new(root.path(), vec![Arc::new(agent(root.path(), LONG))]).await;
    cards.chat.command(ChatCommand::ListProviders);
    cards.card(|card| card.status == CardStatus::Ready).await;
    for _ in 0..2 {
        say(&cards.chat, "fake:shell");
        assert_eq!(turn(&mut cards.events).await.0, TurnOutcome::Failed);
    }
    cards.chat.command(ChatCommand::ListProviders);
    let card = cards.card(|_| true).await;
    cards.end().await;
    assert_ne!(card.status, CardStatus::Ready, "{card:?}");
}

/// A second coach that is ready.
struct Other;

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
        let answer = vec![
            TurnEvent::Text("From the other.".to_owned()),
            TurnEvent::Ended(Usage::default()),
        ];
        Box::new(ScriptedBackend::new().events(Duration::ZERO, answer))
    }
}

/// Another coach is chosen in the middle of an answer and, twice over, back and forth: the answer
/// comes to its end with the one that began it, and the next is the chosen one's.
#[tokio::test(flavor = "multi_thread")]
async fn a_coach_chosen_in_the_middle_of_an_answer_takes_the_next() {
    let (root, stand_ins) = (tempfile::tempdir().unwrap(), StandIns::new());
    let entry = builtin_agents().unwrap().remove(0);
    let claude = ClaudeCode::new(entry, root.path().join("coach"))
        .with_program(stand_ins.program("claude"))
        .with_secret_directory(root.path());
    let providers: Vec<Arc<dyn Provider>> = vec![Arc::new(claude), Arc::new(Other)];
    let mut cards = Cards::new(root.path(), providers).await;
    cards.chat.command(ChatCommand::ListProviders);
    cards.card(|card| card.status == CardStatus::Ready).await;
    cards.events.step("of the answer's first words");
    say(&cards.chat, "fake:wait");
    while !is_text(&next(&mut cards.events).await) {}
    cards.events.step("until the chosen coach is ready");
    for id in ["other", "claude", "other"] {
        let id = id.to_owned();
        cards.chat.command(ChatCommand::SelectProvider { id });
    }
    cards
        .card(|card| card.id == "other" && card.status == CardStatus::Ready)
        .await;
    // The answer of the first still runs.
    cards.events.step("until the answer is stopped");
    cards.chat.command(ChatCommand::Cancel);
    assert_eq!(turn(&mut cards.events).await.0, TurnOutcome::Cancelled);
    cards.events.step("until the chosen coach has answered");
    say(&cards.chat, "Hi");
    let (outcome, events) = turn(&mut cards.events).await;
    cards.end().await;
    assert_eq!(outcome, TurnOutcome::Answered);
    assert!(events.iter().any(|event| matches!(event,
        ChatEvent::Text { text, .. } if text == "From the other.")));
}
