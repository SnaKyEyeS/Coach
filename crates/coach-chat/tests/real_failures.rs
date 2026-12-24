//! What the real Claude Code does when things go wrong, without an account: its
//! configuration is an empty directory of the test's and the service it talks to
//! is a stand-in on this computer. Nothing of the subscription is used. It needs
//! `claude` installed, so it only runs when asked for:
//! `cargo test -p coach-chat --test real_failures -- --ignored --nocapture`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use coach_app_core::{App, DataDir, DeviceSource, Options};
use coach_chat::{
    ChatBackend, ClaudeCodeBackend, ClaudeConfig, FailureKind, Status, Turn, TurnEvent,
};
use coach_mcp::{Endpoint, ServeOptions};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::{TcpListener, TcpStream};

/// What the stand-in answers.
type Mode = Arc<Mutex<&'static str>>;

async fn answer(mut stream: TcpStream, mode: Mode) -> std::io::Result<()> {
    let mut request = Vec::new();
    let mut part = [0; 65536];
    let head = loop {
        let read = stream.read(&mut part).await?;
        if read == 0 {
            return Ok(());
        }
        request.extend_from_slice(&part[..read]);
        if let Some(at) = request.windows(4).position(|w| w == b"\r\n\r\n") {
            break at + 4;
        }
    };
    let headers = String::from_utf8_lossy(&request[..head]).to_lowercase();
    let length: usize = headers
        .lines()
        .find_map(|line| line.strip_prefix("content-length:"))
        .and_then(|value| value.trim().parse().ok())
        .unwrap_or(0);
    while request.len() < head + length {
        let read = stream.read(&mut part).await?;
        if read == 0 {
            return Ok(());
        }
        request.extend_from_slice(&part[..read]);
    }
    let error = |status: &str, kind: &str, message: &str| {
        let body =
            format!(r#"{{"type":"error","error":{{"type":"{kind}","message":"{message}"}}}}"#);
        (status.to_owned(), "application/json", body)
    };
    let mode = *mode.lock().unwrap();
    let is_message = headers.starts_with("post /v1/messages");
    let (status, content, body) = match mode {
        _ if !is_message => error("404 Not Found", "not_found_error", "no"),
        "401" => error(
            "401 Unauthorized",
            "authentication_error",
            "invalid x-api-key",
        ),
        "403" => error(
            "403 Forbidden",
            "permission_error",
            "Your account does not have access to Claude Code.",
        ),
        "billing" => error(
            "400 Bad Request",
            "invalid_request_error",
            "Your credit balance is too low to access the Anthropic API.",
        ),
        "429" => error(
            "429 Too Many Requests",
            "rate_limit_error",
            "Too many requests.",
        ),
        "529" => error("529 Overloaded", "overloaded_error", "Overloaded"),
        "404" => error("404 Not Found", "not_found_error", "model: nope"),
        "garbage" => ("200 OK".to_owned(), "application/json", "<html>".to_owned()),
        "silent" => {
            tokio::time::sleep(Duration::from_secs(600)).await;
            return Ok(());
        }
        // The start of an answer, and then nothing.
        _ => {
            let start = r#"event: message_start
data: {"type":"message_start","message":{"id":"msg_1","type":"message","role":"assistant","model":"m","content":[],"stop_reason":null,"usage":{"input_tokens":1,"output_tokens":1}}}

event: content_block_start
data: {"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}

event: content_block_delta
data: {"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Half"}}

"#;
            let head =
                "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\nconnection: close\r\n\r\n";
            stream
                .write_all(format!("{head}{start}").as_bytes())
                .await?;
            tokio::time::sleep(Duration::from_secs(600)).await;
            return Ok(());
        }
    };
    let response = format!(
        "HTTP/1.1 {status}\r\ncontent-type: {content}\r\ncontent-length: {}\r\n\
         connection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(response.as_bytes()).await
}

fn installed() -> PathBuf {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap());
    std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
        .chain([home.join(".local/bin")])
        .map(|directory| directory.join("claude"))
        .find(|path| path.is_file())
        .expect("claude is installed")
}

/// A `claude` that is the real one with a configuration of its own.
fn wrapper(root: &Path, name: &str, api: &str, key: Option<&str>) -> PathBuf {
    use std::os::unix::fs::PermissionsExt as _;
    let key = key.map_or_else(String::new, |key| {
        format!("export ANTHROPIC_API_KEY={key}\n")
    });
    let script = format!(
        "#!/usr/bin/env bash\nexport HOME={root} CLAUDE_CONFIG_DIR={root}/config-{name}\n\
         export ANTHROPIC_BASE_URL={api} CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1\n{key}\
         echo $$ >{root}/{name}.pid\nexec {claude} \"$@\"\n",
        root = root.display(),
        claude = installed().display(),
    );
    let path = root.join(name);
    std::fs::write(&path, script).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
    path
}

async fn finish(mut turn: Turn) -> Vec<TurnEvent> {
    let mut events = Vec::new();
    let all = async {
        while let Some(event) = turn.events.recv().await {
            events.push(event);
        }
    };
    tokio::time::timeout(Duration::from_secs(60), all)
        .await
        .expect("no failure hangs");
    events
}

fn report(case: &str, events: &[TurnEvent]) -> FailureKind {
    let Some(TurnEvent::Failed(failure)) = events.last() else {
        panic!("{case}: {events:?}")
    };
    println!(
        "{case}: {:?}, {:?}: {}",
        failure.kind, failure.remedy, failure.message
    );
    failure.kind
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Claude Code installed; uses no account"]
async fn every_failure_of_the_real_child_ends_in_words() {
    let root = tempfile::tempdir().unwrap();
    let data = DataDir::at(root.path().join("data"));
    let app = App::attach(Options::new(data, DeviceSource::Simulated { seed: 1 })).unwrap();
    let server = coach_mcp::serve(app.clone(), ServeOptions::default())
        .await
        .unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let api = format!("http://{}", listener.local_addr().unwrap());
    let mode: Mode = Arc::new(Mutex::new("401"));
    let shared = Arc::clone(&mode);
    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            tokio::spawn(answer(stream, Arc::clone(&shared)));
        }
    });

    let config = |program: PathBuf, endpoint: Endpoint| {
        let mut config = ClaudeConfig::new(root.path().join("chat"), endpoint);
        config.program = Some(program);
        config.secret_directory = Some(root.path().to_owned());
        config.silence_limit = Duration::from_secs(8);
        config
    };
    let ours = || server.endpoint().clone();
    let with_key = wrapper(root.path(), "keyed", &api, Some("sk-ant-not-a-key"));

    let mut backend = ClaudeCodeBackend::new(config(root.path().join("none"), ours()));
    let events = finish(backend.send("Hi".to_owned())).await;
    assert_eq!(report("not installed", &events), FailureKind::NotInstalled);

    let without = wrapper(root.path(), "unsigned", &api, None);
    let mut backend = ClaudeCodeBackend::new(config(without, ours()));
    let status = backend.status().await;
    println!("not signed in, status: {status:?}");
    assert!(matches!(
        status,
        Status::Unavailable(failure) if failure.kind == FailureKind::NotLoggedIn
    ));
    let events = finish(backend.send("Hi".to_owned())).await;
    assert_eq!(report("not signed in", &events), FailureKind::NotLoggedIn);
    backend.shutdown().await;

    let cases = [
        ("401", FailureKind::NotLoggedIn),
        ("403", FailureKind::NoPlan),
        ("billing", FailureKind::NoPlan),
        ("429", FailureKind::UsageLimit),
        ("529", FailureKind::Service),
        ("404", FailureKind::NoModel),
        ("garbage", FailureKind::Service),
        ("silent", FailureKind::Stalled),
    ];
    for (case, kind) in cases {
        *mode.lock().unwrap() = case;
        let mut backend = ClaudeCodeBackend::new(config(with_key.clone(), ours()));
        let events = finish(backend.send("Hi".to_owned())).await;
        assert_eq!(report(case, &events), kind, "{events:?}");
        backend.shutdown().await;
    }

    *mode.lock().unwrap() = "half";
    let mut backend = ClaudeCodeBackend::new(config(with_key.clone(), ours()));
    let mut turn = backend.send("Hi".to_owned());
    while !matches!(turn.events.recv().await, Some(TurnEvent::Text(_))) {}
    let pid = std::fs::read_to_string(root.path().join("keyed.pid")).unwrap();
    let killed = std::process::Command::new("kill")
        .args(["-KILL", pid.trim()])
        .status()
        .unwrap();
    assert!(killed.success());
    let events = finish(turn).await;
    assert_eq!(report("killed mid-answer", &events), FailureKind::Stopped);
    backend.shutdown().await;

    let refused = Endpoint {
        secret: "wrong".to_owned(),
        ..ours()
    };
    let mut backend = ClaudeCodeBackend::new(config(with_key, refused));
    let events = finish(backend.send("Hi".to_owned())).await;
    assert_eq!(report("our server refuses", &events), FailureKind::NoTools);
    backend.shutdown().await;
}
