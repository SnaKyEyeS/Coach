//! Scripted terminal driver. `--help` is the source below.

mod approval;
mod chat;
mod mcp;
mod store;

use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use chat::claude::{ClaudeCode, Config, args};
use chat::{ChatBackend, ChatEvent};
use mcp::{ApprovalMode, PROMPT_TOOL, READ_TOOLS, WRITE_TOOLS};

const SYSTEM: &str = "You are the cycling coach inside the rider's trainer app. You can only use the app's tools. \
Read the plan with them instead of guessing; today's date is in their results. When the rider asks for a change, \
call the write tool directly: the app itself asks him to accept or decline. Answer in one or two short sentences.";

struct Options {
    mode: ApprovalMode,
    per_turn: bool,
    model: String,
    claude: String,
    die_with_parent: bool,
    delay: u64,
    cancel_after_ms: Option<u64>,
    die_after_ms: Option<u64>,
    env: Vec<(String, String)>,
    raw: bool,
    serve_only: bool,
    /// (message, answer to any approval it raises)
    script: Vec<(String, bool)>,
}

fn options() -> Result<Options, String> {
    let mut o = Options {
        mode: ApprovalMode::Gate,
        per_turn: false,
        model: "haiku".into(),
        claude: "claude".into(),
        die_with_parent: true,
        delay: 0,
        cancel_after_ms: None,
        die_after_ms: None,
        env: Vec::new(),
        raw: false,
        serve_only: false,
        script: Vec::new(),
    };
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        let mut val = || args.next().ok_or(format!("{a} needs a value"));
        let num = |v: String| v.parse::<u64>().map_err(|e| e.to_string());
        match a.as_str() {
            "--approval" => {
                o.mode = if val()? == "prompt-tool" { ApprovalMode::PromptTool } else { ApprovalMode::Gate }
            }
            "--per-turn" => o.per_turn = true,
            "--model" => o.model = val()?,
            "--claude" => o.claude = val()?,
            "--no-pdeathsig" => o.die_with_parent = false,
            "--delay" => o.delay = num(val()?)?,
            "--cancel-after-ms" => o.cancel_after_ms = Some(num(val()?)?),
            "--die-after-ms" => o.die_after_ms = Some(num(val()?)?),
            "--env" => {
                let kv = val()?;
                let (k, v) = kv.split_once('=').ok_or("--env K=V")?;
                o.env.push((k.into(), v.into()));
            }
            "--raw" => o.raw = true,
            "--serve-only" => o.serve_only = true,
            "--say" => o.script.push((val()?, true)),
            "--decline" => o.script.push((val()?, false)),
            _ => return Err(format!("unknown argument {a}")),
        }
    }
    if o.script.is_empty() {
        o.script = vec![
            ("What is planned this week?".into(), true),
            ("Move Friday's session to Saturday.".into(), true),
            ("Add a 45 minute easy recovery ride on Monday the 28th.".into(), false),
        ];
    }
    Ok(o)
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let o = options()?;
    let store = store::Store::sample();
    let (gate, approvals) = approval::Gate::new();
    let server = mcp::serve(store.clone(), gate, o.mode).await?;

    let work = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("work");
    let cwd = work.join("cwd");
    std::fs::create_dir_all(&cwd)?;
    // The secret goes in a private file, not on the command line.
    let mcp_config = work.join(format!("mcp-{}.json", std::process::id()));
    let json = serde_json::json!({ "mcpServers": { "coach": {
        "type": "http",
        "url": format!("http://{}/mcp", server.addr),
        "headers": { "Authorization": format!("Bearer {}", server.secret) },
        // Lifts the 5 min idle limit of HTTP tool calls while the rider decides.
        "timeout": 3_600_000,
    }}});
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&mcp_config)?
        .write_all(json.to_string().as_bytes())?;

    let name = |t: &&str| format!("mcp__coach__{t}");
    let reads: Vec<String> = READ_TOOLS.iter().map(name).collect();
    let writes: Vec<String> = WRITE_TOOLS.iter().map(name).collect();
    let all: Vec<String> = reads.iter().chain(&writes).cloned().collect();
    let prompt_tool = (o.mode == ApprovalMode::PromptTool).then(|| name(&PROMPT_TOOL));
    let config = Config {
        claude: o.claude.clone().into(),
        cwd,
        mcp_config: mcp_config.clone(),
        model: o.model.clone(),
        system_prompt: SYSTEM.into(),
        allowed_tools: if prompt_tool.is_some() { reads } else { all.clone() },
        visible_tools: all.into_iter().chain(prompt_tool.clone()).collect(),
        prompt_tool,
        per_turn: o.per_turn,
        die_with_parent: o.die_with_parent,
        extra_env: o.env.clone(),
        raw: o.raw,
    };
    let quoted: Vec<String> = args(&config, None)
        .into_iter()
        .map(|a| if a.is_empty() || a.contains(' ') { format!("'{}'", a.replace('\'', "'\\''")) } else { a })
        .collect();
    println!("cmd: {} {}", o.claude, quoted.join(" "));
    println!("mcp: http://{}/mcp | approval: {:?} | per_turn: {}", server.addr, o.mode, o.per_turn);
    if o.serve_only {
        println!("secret: {}", server.secret);
        tokio::signal::ctrl_c().await?;
        std::fs::remove_file(&mcp_config)?;
        return Ok(());
    }

    let mut chat = ClaudeCode::new(config, approvals);
    if let Some(ms) = o.die_after_ms {
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(ms)).await;
            println!("\n!! app dies now (SIGKILL to itself)");
            let _ = rustix::process::kill_process(rustix::process::getpid(), rustix::process::Signal::KILL);
        });
    }
    for (i, (text, accept)) in o.script.iter().enumerate() {
        println!("\n=== turn {} | user: {text}", i + 1);
        println!("store: {}", store.summary());
        let t0 = Instant::now();
        let mut first_text = None;
        let mut rx = chat.send(text.clone()).await;
        if let (0, Some(ms)) = (i, o.cancel_after_ms) {
            let cancel = chat.canceller();
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_millis(ms)).await;
                cancel.notify_one();
            });
        }
        while let Some(event) = rx.recv().await {
            let at = t0.elapsed().as_millis();
            match event {
                ChatEvent::TextDelta(t) => {
                    if first_text.is_none() {
                        first_text = Some(at);
                        println!("[{at:>6}] TextDelta (first)");
                    }
                    print!("{t}");
                    std::io::stdout().flush()?;
                }
                ChatEvent::PermissionRequest(a) => {
                    println!("\n[{at:>6}] PermissionRequest #{} {}: {}", a.id, a.tool, a.summary);
                    println!("         store before answer: {}", store.summary());
                    tokio::time::sleep(Duration::from_secs(o.delay)).await;
                    println!("         rider {} after {} s", if *accept { "ACCEPTS" } else { "DECLINES" }, o.delay);
                    if a.reply.send(*accept).is_err() {
                        println!("         (request no longer waiting)");
                    }
                }
                other => println!("\n[{at:>6}] {other:?}"),
            }
        }
        println!("[{:>6}] turn over; first text at {first_text:?} ms", t0.elapsed().as_millis());
        println!("store: {}", store.summary());
    }
    chat.shutdown().await;
    std::fs::remove_file(&mcp_config)?;
    Ok(())
}
