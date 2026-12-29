//! A whole host, linked to a stand-in for Strava through its socket: the secrets are in
//! nothing it writes into its log, in nothing it tells its clients, and in no file but one.
//!
//! The log is the standard error of the process, so the host is run in a process of its own,
//! which is this test program once more (as in `log.rs`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;
#[path = "../../coach-sync/tests/strava_stand_in/mod.rs"]
mod strava_stand_in;

use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use coach_app_core::{DataDir, DeviceSource, Options};
use coach_host::coach;
use coach_host::host::{Host, HostOptions};
use coach_host::place::RuntimeDir;
use common::{Raw, soon};
use serde_json::{Value, json};
use strava_stand_in::{ACCESS, CLIENT_ID, CLIENT_SECRET, CODE, REFRESH, Stand, agree, answer};
use tokio::io::AsyncBufReadExt as _;

const AS_HOST: &str = "COACH_TEST_IS_THE_STRAVA_HOST";
const SECRETS: [&str; 4] = [CLIENT_SECRET, ACCESS, REFRESH, CODE];

/// The next line as it is on the wire.
async fn line(raw: &mut Raw, heard: &mut String) -> Value {
    let mut line = String::new();
    let count = soon(raw.reader.read_line(&mut line)).await.unwrap();
    assert!(count > 0, "the host has gone");
    heard.push_str(&line);
    serde_json::from_str(&line).unwrap()
}

/// Listens until the link of Strava stands so; gives the last state of it.
async fn until_link(raw: &mut Raw, heard: &mut String, wanted: &str) -> Value {
    loop {
        let told = line(raw, heard).await;
        let states = told["states"].as_array().cloned().unwrap_or_default();
        let state = states.iter().find_map(|state| {
            let state = &state["state"]["strava"];
            state.is_object().then(|| state.clone())
        });
        if let Some(state) = state
            && state["link"] == wanted
        {
            return state;
        }
    }
}

async fn command(raw: &mut Raw, id: u64, command: Value) {
    raw.say_text(&json!({"command": {"id": id, "command": command}}).to_string())
        .await;
}

fn with_secrets(folder: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.extend(with_secrets(&path));
        } else if let Ok(bytes) = fs::read(&path) {
            let text = String::from_utf8_lossy(&bytes).into_owned();
            if SECRETS.iter().any(|secret| text.contains(secret)) {
                found.push(path);
            }
        }
    }
    found
}

async fn be_the_host() {
    let stand = Stand::new();
    let root = tempfile::tempdir().unwrap();
    let data = root.path().join("data");
    let mut app = Options::new(
        DataDir::at(data.clone()),
        DeviceSource::Simulated { seed: 1 },
    );
    app.strava = stand.setup();
    let runtime = RuntimeDir::at(root.path().join("run"));
    let mut options = HostOptions::new(app, runtime.clone());
    options.services = vec![coach::claude_code(&data, &runtime)];
    let host = Host::start(options).await.unwrap();
    let address = host.address().clone();
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let running = tokio::spawn(host.run(async {
        let _ = stopped.await;
    }));
    let mut raw = Raw::welcomed(&address).await;
    let mut heard = String::new();
    raw.say_text(r#"{"subscribe":{}}"#).await;
    until_link(&mut raw, &mut heard, "not_linked").await;

    // Codes in wrong shapes and places, as a defect of a client might send them.
    let wrong = [
        json!({"link_strava": {"client_id": CLIENT_ID, "client_secret": [CLIENT_SECRET]}}),
        json!({"link_strava": {"client_id": CLIENT_SECRET, "client_secret": CLIENT_SECRET}}),
        json!({"link_strava": {"client_id": CLIENT_ID, "client_secret": format!("{CLIENT_SECRET} x")}}),
        json!({"link_strava": {"client_id": CLIENT_ID, "client_secret": {"x": CLIENT_SECRET}}}),
    ];
    for (id, wrong) in (1..).zip(wrong) {
        command(&mut raw, id, wrong).await;
    }
    let link = json!({"link_strava": {"client_id": CLIENT_ID, "client_secret": CLIENT_SECRET}});
    command(&mut raw, 10, link).await;
    let state = until_link(&mut raw, &mut heard, "signing_in").await;
    let url = state["sign_in_url"].as_str().unwrap().to_owned();
    // The first exchange is not understood, and holds tokens.
    let bad = format!(r#"{{"access_token":["{ACCESS}0"],"refresh_token":"{REFRESH}0"}}"#);
    stand.force("POST /oauth/token", answer(200, &bad));
    tokio::task::spawn_blocking(move || agree(&url))
        .await
        .unwrap();
    until_link(&mut raw, &mut heard, "not_linked").await;

    let link = json!({"link_strava": {"client_id": CLIENT_ID, "client_secret": CLIENT_SECRET}});
    command(&mut raw, 11, link).await;
    let state = until_link(&mut raw, &mut heard, "signing_in").await;
    let url = state["sign_in_url"].as_str().unwrap().to_owned();
    tokio::task::spawn_blocking(move || agree(&url))
        .await
        .unwrap();
    until_link(&mut raw, &mut heard, "linked").await;

    let file = data.join("strava.json");
    assert_eq!(with_secrets(root.path()), std::slice::from_ref(&file));
    let mode = fs::metadata(&file).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    // A second client gets everything anew.
    let mut second = Raw::welcomed(&address).await;
    second.say_text(r#"{"subscribe":{}}"#).await;
    until_link(&mut second, &mut heard, "linked").await;
    for secret in SECRETS {
        assert!(!heard.contains(secret), "{secret} is told to a client");
    }
    println!("heard {} bytes", heard.len());
    let _ = stop.send(());
    soon(running).await.unwrap();
    assert_eq!(with_secrets(root.path()), [file]);
}

#[tokio::test(flavor = "multi_thread")]
async fn no_secret_is_in_the_log_or_told_to_a_client() {
    if std::env::var_os(AS_HOST).is_some() {
        return be_the_host().await;
    }
    let run = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "no_secret_is_in_the_log_or_told_to_a_client",
            "--nocapture",
        ])
        .env(AS_HOST, "1")
        .output()
        .unwrap();
    let log = String::from_utf8_lossy(&run.stderr);
    let said = String::from_utf8_lossy(&run.stdout);
    assert!(run.status.success(), "{log}{said}");
    assert!(
        log.contains("is served at") && said.contains("heard"),
        "{log}{said}"
    );
    for secret in SECRETS {
        assert!(!log.contains(secret) && !said.contains(secret), "{secret}");
    }
}
