//! Backend driving the installed, logged-in, unmodified Claude Code.

use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader, Lines};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::sync::{Mutex, Notify, mpsc};

use super::{ChatBackend, ChatError, ChatEvent, Usage};
use crate::approval::Requests;

#[derive(Debug, Clone)]
pub struct Config {
    pub claude: PathBuf,
    /// Dedicated, empty working directory.
    pub cwd: PathBuf,
    pub mcp_config: PathBuf,
    pub model: String,
    pub system_prompt: String,
    pub allowed_tools: Vec<String>,
    /// Everything the init event may list.
    pub visible_tools: Vec<String>,
    pub prompt_tool: Option<String>,
    /// One process per turn (`--resume`) instead of one per conversation.
    pub per_turn: bool,
    /// Ask the kernel to kill the child if the app dies.
    pub die_with_parent: bool,
    pub extra_env: Vec<(String, String)>,
    /// Print every raw line (diagnostics).
    pub raw: bool,
}

struct Proc {
    child: Child,
    stdin: ChildStdin,
    lines: Lines<BufReader<ChildStdout>>,
    stderr: Arc<Mutex<String>>,
}

#[derive(Default)]
struct State {
    proc: Option<Proc>,
    session_id: Option<String>,
}

pub struct ClaudeCode {
    config: Arc<Config>,
    state: Arc<Mutex<State>>,
    approvals: Requests,
    cancel: Arc<Notify>,
}

impl ClaudeCode {
    pub fn new(config: Config, approvals: Requests) -> Self {
        ClaudeCode { config: Arc::new(config), state: Arc::default(), approvals, cancel: Arc::default() }
    }

    /// Closes stdin and reaps the child.
    pub async fn shutdown(&self) {
        if let Some(mut p) = self.state.lock().await.proc.take() {
            drop(p.stdin);
            if tokio::time::timeout(Duration::from_secs(5), p.child.wait()).await.is_err() {
                let _ = p.child.kill().await;
            }
        }
    }
}

pub fn args(c: &Config, resume: Option<&str>) -> Vec<String> {
    let mut a: Vec<String> = [
        "-p",
        "--input-format", "stream-json",
        "--output-format", "stream-json",
        "--verbose",
        "--include-partial-messages",
        "--strict-mcp-config",
        "--setting-sources", "",
        "--tools", "",
        "--disable-slash-commands",
        "--no-chrome",
    ]
    .map(String::from)
    .to_vec();
    let mut push = |k: &str, v: &str| a.extend([k.to_string(), v.to_string()]);
    push("--mcp-config", &c.mcp_config.to_string_lossy());
    push("--allowedTools", &c.allowed_tools.join(","));
    push("--model", &c.model);
    push("--system-prompt", &c.system_prompt);
    match &c.prompt_tool {
        Some(tool) => {
            push("--permission-mode", "default");
            push("--permission-prompt-tool", tool);
        }
        // Anything not pre-allowed is refused, never prompted.
        None => push("--permission-mode", "dontAsk"),
    }
    if let Some(id) = resume {
        push("--resume", id);
    }
    a
}

/// The child gets a clean environment: no inherited Claude Code variables, no API key.
fn command(c: &Config, resume: Option<&str>) -> Command {
    let mut cmd = Command::new(&c.claude);
    cmd.args(args(c, resume)).current_dir(&c.cwd).env_clear();
    for key in ["HOME", "PATH", "USER", "LANG", "XDG_RUNTIME_DIR", "XDG_CONFIG_HOME"] {
        if let Some(v) = std::env::var_os(key) {
            cmd.env(key, v);
        }
    }
    cmd.env("CLAUDE_CODE_DISABLE_AUTO_MEMORY", "1")
        .env("DISABLE_AUTOUPDATER", "1")
        .envs(c.extra_env.iter().cloned())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        // Keeps a terminal Ctrl-C from reaching the child behind our back.
        .process_group(0);
    if c.die_with_parent {
        // SAFETY: prctl is async-signal-safe and touches no memory of the parent.
        unsafe {
            cmd.pre_exec(|| {
                libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL);
                Ok(())
            });
        }
    }
    cmd
}

fn spawn(c: &Config, resume: Option<&str>) -> Result<Proc, ChatError> {
    let mut child = command(c, resume).spawn().map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => ChatError::NotInstalled(c.claude.display().to_string()),
        _ => ChatError::Process(e.to_string()),
    })?;
    let missing = || ChatError::Process("child without pipes".into());
    let stdin = child.stdin.take().ok_or_else(missing)?;
    let lines = BufReader::new(child.stdout.take().ok_or_else(missing)?).lines();
    let mut err = child.stderr.take().ok_or_else(missing)?;
    let stderr = Arc::new(Mutex::new(String::new()));
    let sink = stderr.clone();
    tokio::spawn(async move {
        let mut buf = [0u8; 1024];
        while let Ok(n @ 1..) = err.read(&mut buf).await {
            sink.lock().await.push_str(&String::from_utf8_lossy(&buf[..n]));
        }
    });
    Ok(Proc { child, stdin, lines, stderr })
}

async fn write_line(stdin: &mut ChildStdin, v: &Value) -> std::io::Result<()> {
    stdin.write_all(format!("{v}\n").as_bytes()).await?;
    stdin.flush().await
}

fn text_of(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Array(a) => a.iter().filter_map(|b| b["text"].as_str()).collect::<Vec<_>>().join(""),
        other => other.to_string(),
    }
}

fn str_of(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

fn classify(status: Option<u64>, category: &str, message: String) -> ChatError {
    if category == "authentication_failed" || status == Some(401) || message.contains("/login") {
        ChatError::NotLoggedIn(message)
    } else if category == "rate_limit" || status == Some(429) {
        ChatError::UsageLimit(message)
    } else {
        ChatError::Api { status, message }
    }
}

/// Turns one output line into events. Returns `true` when the turn is over.
fn parse(c: &Config, v: &Value, category: &mut String, out: &mut Vec<ChatEvent>) -> bool {
    match (v["type"].as_str(), v["subtype"].as_str()) {
        (Some("system"), Some("init")) => {
            let list = |k: &str| v[k].as_array().cloned().unwrap_or_default();
            let tools: Vec<String> = list("tools").iter().map(str_of).collect();
            let mcp = list("mcp_servers")
                .iter()
                .map(|s| format!("{}={}", str_of(&s["name"]), str_of(&s["status"])))
                .collect();
            let foreign: Vec<_> = tools.iter().filter(|t| !c.visible_tools.contains(t)).cloned().collect();
            out.push(ChatEvent::Started {
                session_id: str_of(&v["session_id"]),
                model: str_of(&v["model"]),
                api_key_source: str_of(&v["apiKeySource"]),
                tools,
                mcp,
            });
            if !foreign.is_empty() {
                out.push(ChatEvent::Failed(ChatError::Isolation(foreign.join(", "))));
                return true;
            }
        }
        (Some("system"), Some("api_retry")) => {
            *category = str_of(&v["error"]);
            out.push(ChatEvent::Retry { error: category.clone(), attempt: v["attempt"].as_u64().unwrap_or(0) });
        }
        (Some("rate_limit_event"), _) => {
            let i = &v["rate_limit_info"];
            let window = str_of(&i["rateLimitType"]);
            out.push(ChatEvent::RateLimit {
                status: str_of(&i["status"]),
                utilization: i["unifiedWindows"][&window]["utilization"].as_f64(),
                resets_at: i["resetsAt"].as_i64(),
                window,
            });
        }
        (Some("stream_event"), _) => {
            if v["event"]["delta"]["type"] == "text_delta" {
                out.push(ChatEvent::TextDelta(str_of(&v["event"]["delta"]["text"])));
            }
        }
        (Some("assistant"), _) => {
            if let Some(e) = v["error"].as_str() {
                *category = e.to_string();
            }
            for b in v["message"]["content"].as_array().into_iter().flatten() {
                if b["type"] == "tool_use" {
                    out.push(ChatEvent::ToolStarted {
                        id: str_of(&b["id"]),
                        name: str_of(&b["name"]),
                        input: b["input"].clone(),
                    });
                }
            }
        }
        (Some("user"), _) => {
            for b in v["message"]["content"].as_array().into_iter().flatten() {
                if b["type"] == "tool_result" {
                    out.push(ChatEvent::ToolFinished {
                        id: str_of(&b["tool_use_id"]),
                        is_error: b["is_error"].as_bool().unwrap_or(false),
                        output: text_of(&b["content"]),
                    });
                }
            }
        }
        (Some("result"), subtype) => {
            if v["is_error"].as_bool().unwrap_or(false) {
                let mut message = str_of(&v["result"]);
                if message.is_empty() {
                    message = format!("{}: {}", subtype.unwrap_or(""), v["errors"]);
                }
                out.push(ChatEvent::Failed(classify(v["api_error_status"].as_u64(), category, message)));
            } else {
                let u = &v["usage"];
                let n = |x: &Value| x.as_u64().unwrap_or(0);
                out.push(ChatEvent::Done(Usage {
                    duration_ms: n(&v["duration_ms"]),
                    api_ms: n(&v["duration_api_ms"]),
                    ttft_ms: v["ttft_ms"].as_u64(),
                    input_tokens: n(&u["input_tokens"]),
                    cache_read_tokens: n(&u["cache_read_input_tokens"]),
                    cache_write_tokens: n(&u["cache_creation_input_tokens"]),
                    output_tokens: n(&u["output_tokens"]),
                    context_window: v["modelUsage"]
                        .as_object()
                        .and_then(|m| m.values().filter_map(|x| x["contextWindow"].as_u64()).max()),
                    cost_usd: v["total_cost_usd"].as_f64().unwrap_or(0.0),
                    denials: v["permission_denials"].as_array().map_or(0, Vec::len),
                }));
            }
            return true;
        }
        _ => {}
    }
    false
}

async fn turn(
    c: &Config,
    state: &mut State,
    text: String,
    approvals: &Requests,
    cancel: &Notify,
    tx: &mpsc::Sender<ChatEvent>,
) -> Result<(), ChatError> {
    let t0 = Instant::now();
    if state.proc.is_none() {
        state.proc = Some(spawn(c, state.session_id.as_deref())?);
        eprintln!("  [proc] spawned pid {:?} resume={}", state.proc.as_ref().and_then(|p| p.child.id()), state.session_id.is_some());
    }
    let Some(p) = state.proc.as_mut() else { return Ok(()) };
    let user = json!({ "type": "user", "message": { "role": "user", "content": text } });
    // A write failure means the child is gone; its stderr says why (read below).
    let _ = write_line(&mut p.stdin, &user).await;

    let mut approvals = approvals.lock().await;
    let mut category = String::new();
    let mut first = true;
    let mut logged_out = false;
    let mut deadline: Option<tokio::time::Instant> = None;
    let finished = loop {
        tokio::select! {
            line = p.lines.next_line() => {
                let Ok(Some(line)) = line else { break false };
                if c.raw { eprintln!("  [raw] {line}"); }
                if first { first = false; eprintln!("  [time] first output line after {} ms", t0.elapsed().as_millis()); }
                let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
                if v["type"] == "control_response" { eprintln!("  [proc] control_response {}", v["response"]); }
                let mut out = Vec::new();
                let over = parse(c, &v, &mut category, &mut out);
                if let Some(id) = v["session_id"].as_str() { state.session_id = Some(id.to_string()); }
                for e in out {
                    logged_out |= matches!(e, ChatEvent::Failed(ChatError::NotLoggedIn(_)));
                    let e = match e {
                        ChatEvent::Done(_) | ChatEvent::Failed(_) if deadline.is_some() => ChatEvent::Cancelled,
                        e => e,
                    };
                    let _ = tx.send(e).await;
                }
                if over { break true }
            }
            Some(a) = approvals.recv() => { let _ = tx.send(ChatEvent::PermissionRequest(a)).await; }
            () = cancel.notified() => {
                eprintln!("  [proc] interrupt requested");
                let req = json!({ "type": "control_request", "request_id": "interrupt-1", "request": { "subtype": "interrupt" } });
                let _ = write_line(&mut p.stdin, &req).await;
                deadline = Some(tokio::time::Instant::now() + Duration::from_secs(5));
            }
            () = tokio::time::sleep_until(deadline.unwrap_or_else(tokio::time::Instant::now)), if deadline.is_some() => {
                let _ = p.child.kill().await;
                let _ = tx.send(ChatEvent::Cancelled).await;
                state.proc = None;
                return Ok(());
            }
        }
    };

    if !finished {
        let status = p.child.wait().await.map(|s| s.to_string()).unwrap_or_default();
        tokio::time::sleep(Duration::from_millis(100)).await;
        let stderr = p.stderr.lock().await.trim().to_string();
        state.proc = None;
        if deadline.is_some() {
            let _ = tx.send(ChatEvent::Cancelled).await;
            return Ok(());
        }
        return Err(ChatError::Process(format!("claude ended without a result ({status}): {stderr}")));
    }
    // A process that saw a login failure is not trusted to pick up a new login.
    if logged_out {
        state.proc = None;
        return Ok(());
    }
    if c.per_turn && let Some(mut p) = state.proc.take() {
        drop(p.stdin);
        let _ = p.child.wait().await;
        eprintln!("  [time] process exited {} ms after turn start", t0.elapsed().as_millis());
    }
    Ok(())
}

impl ChatBackend for ClaudeCode {
    async fn send(&mut self, user_text: String) -> mpsc::Receiver<ChatEvent> {
        let (tx, rx) = mpsc::channel(256);
        let (config, state, approvals, cancel) =
            (self.config.clone(), self.state.clone(), self.approvals.clone(), self.cancel.clone());
        tokio::spawn(async move {
            let mut state = state.lock().await;
            if let Err(e) = turn(&config, &mut state, user_text, &approvals, &cancel, &tx).await {
                let _ = tx.send(ChatEvent::Failed(e)).await;
            }
        });
        rx
    }

    fn canceller(&self) -> Arc<Notify> {
        self.cancel.clone()
    }
}
