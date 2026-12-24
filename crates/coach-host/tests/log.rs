//! What the host writes into its log: nothing of what a client sends it, the key of
//! an account least of all.
//!
//! The log is the standard error of the process, so the host is run in a process of
//! its own, which is this test program once more.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::io::{Read as _, Write as _};
use std::net::TcpListener;
use std::process::Command;

use coach_app_core::{DataDir, DeviceSource, Options};
use coach_host::coach;
use coach_host::host::{Host, HostOptions};
use coach_host::place::RuntimeDir;
use coach_host::protocol::FromHost;
use common::{Raw, soon};

const KEY: &str = "MARKER-KEY-4f1c9a";
const AS_HOST: &str = "COACH_TEST_IS_THE_HOST";

/// intervals.icu, as far as connecting an account needs it: it knows every athlete.
fn intervals() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut request = [0; 4096];
            let _ = stream.read(&mut request);
            let body = r#"{"id":"i7"}"#;
            let answer = format!(
                "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Type: application/json\r\n\
                 Content-Length: {}\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(answer.as_bytes());
        }
    });
    address
}

/// The answer to the command with this number, past whatever else is told.
async fn answer_to(raw: &mut Raw, number: u64) -> FromHost {
    loop {
        match soon(raw.hear()).await.expect("the host has gone") {
            message @ (FromHost::Answer { .. } | FromHost::Failure { .. }) => {
                let (FromHost::Answer { id, .. } | FromHost::Failure { id, .. }) = &message else {
                    unreachable!()
                };
                assert_eq!(*id, number);
                return message;
            }
            _ => {}
        }
    }
}

async fn be_the_host() {
    let root = tempfile::tempdir().unwrap();
    let data = DataDir::at(root.path().join("data"));
    let mut app = Options::new(data, DeviceSource::Simulated { seed: 1 });
    app.intervals_server = Some(intervals());
    let mut options = HostOptions::new(app, RuntimeDir::at(root.path().join("run")));
    options.services = vec![coach::claude_code(&root.path().join("data"))];
    let host = Host::start(options).await.unwrap();
    let address = host.address().clone();
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let running = tokio::spawn(host.run(async {
        let _ = stopped.await;
    }));
    let mut raw = Raw::welcomed(&address).await;
    let connect = format!(r#"{{"athlete_id":"i7","api_key":"{KEY}"}}"#);
    raw.say_text(&format!(
        r#"{{"command":{{"id":1,"command":{{"connect_intervals":{connect}}}}}}}"#
    ))
    .await;
    let answer = answer_to(&mut raw, 1).await;
    assert!(matches!(answer, FromHost::Answer { .. }), "{answer:?}");
    // And what a defect of a client might send: none of it is repeated in the log.
    for mistake in [
        format!(r#""{KEY}""#),
        format!(r#"{{"{KEY}":1}}"#),
        format!(r#"{{"command":{{"id":"{KEY}","command":{{}}}}}}"#),
        format!(r#"{{"tell":{{"service":"chat","message":"{KEY}"}}}}"#),
        format!(r#"{{"tell":{{"service":"{KEY}","message":1}}}}"#),
    ] {
        raw.say_text(&mistake).await;
        let heard = loop {
            match soon(raw.hear()).await.expect("the host has gone") {
                FromHost::NotUnderstood { message } => break message,
                _ => {}
            }
        };
        assert!(!heard.is_empty());
    }
    let _ = stop.send(());
    soon(running).await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn the_log_has_no_key_and_nothing_else_that_a_client_sent() {
    if std::env::var_os(AS_HOST).is_some() {
        return be_the_host().await;
    }
    let run = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "the_log_has_no_key_and_nothing_else_that_a_client_sent",
            "--nocapture",
        ])
        .env(AS_HOST, "1")
        .output()
        .unwrap();
    let log = String::from_utf8_lossy(&run.stderr);
    assert!(run.status.success(), "{log}");
    assert!(log.contains("is served at"), "{log}");
    assert_eq!(log.matches("was not understood").count(), 5, "{log}");
    let said = String::from_utf8_lossy(&run.stdout);
    assert!(!log.contains(KEY) && !said.contains(KEY), "{log}{said}");
}
