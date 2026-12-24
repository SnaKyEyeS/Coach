//! Figures, not checks: what a ride sends, and how long a change takes to arrive.
//!
//! ```text
//! GODOT=.../bin/godot cargo test --release -p coach-host --test measure -- --ignored --nocapture
//! ```

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use coach_app_core::{App, DataDir, DeviceSource, Options};
use coach_host::client::Client;
use coach_host::host::{Host, HostOptions};
use coach_host::place::RuntimeDir;
use coach_host::protocol::FromHost;
use common::{Raw, get_ready, start_ride};
use tokio::io::AsyncBufReadExt;
use tokio::sync::oneshot;
use tokio::time::{Instant, sleep, timeout_at};

const TIME: Duration = Duration::from_secs(30);

fn now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs_f64()
}

type Times = Arc<Mutex<BTreeMap<u64, f64>>>;

/// Notes when each live state is made.
fn note_changes(app: &App) -> Times {
    let times = Times::default();
    let (noted, mut live) = (Arc::clone(&times), app.live_ride());
    tokio::spawn(async move {
        while live.changed().await.is_some() {
            noted.lock().unwrap().insert(live.revision(), now());
        }
    });
    times
}

fn print_delays(who: &str, made: &Times, seen: &[(u64, f64)]) {
    let made = made.lock().unwrap();
    let mut delays: Vec<f64> = seen
        .iter()
        .filter_map(|(revision, at)| Some((at - made.get(revision)?) * 1000.0))
        .collect();
    delays.sort_by(f64::total_cmp);
    let at = |share: f64| delays[((delays.len() - 1) as f64 * share) as usize];
    println!(
        "{who}: {} changes, {:.2} ms at the median, {:.2} ms at 95 %, {:.2} ms at most",
        delays.len(),
        at(0.5),
        at(0.95),
        at(1.0)
    );
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "prints figures; takes a minute and a half"]
async fn a_ride_in_figures() {
    let root = tempfile::tempdir().unwrap();
    let data = root.path().join("data");
    let host = Host::start(HostOptions::new(
        Options::new(DataDir::at(&data), DeviceSource::Simulated { seed: 3 }),
        RuntimeDir::at(root.path().join("coach")),
    ));
    let host = host.await.unwrap();
    let (address, app) = (host.address().clone(), host.app().clone());
    let (stop, stopped) = oneshot::channel::<()>();
    let running = tokio::spawn(host.run(async {
        let _ = stopped.await;
    }));
    let mut client = Client::connect(&address, "rider").await.unwrap();
    get_ready(&mut client).await;
    start_ride(&mut client).await;
    let made = note_changes(&app);

    let mut raw = Raw::welcomed(&address).await;
    raw.say_text(r#"{"subscribe":{}}"#).await;
    let mut first = String::new();
    raw.reader.read_line(&mut first).await.unwrap();
    println!("the first message with every state: {} bytes", first.len());
    let (mut messages, mut bytes, mut seen) = (0_u32, 0, Vec::new());
    let end = Instant::now() + TIME;
    loop {
        let mut line = String::new();
        let Ok(read) = timeout_at(end, raw.reader.read_line(&mut line)).await else {
            break;
        };
        let at = now();
        bytes += read.unwrap();
        messages += 1;
        if let FromHost::States(states) = serde_json::from_str(&line).unwrap() {
            let live = states.iter().find(|s| {
                line.contains("live_ride") && {
                    s.state.area() == coach_app_core::wire::Area::LiveRide
                }
            });
            seen.extend(live.map(|live| (live.revision, at)));
        }
    }
    let seconds = TIME.as_secs_f64();
    println!(
        "a ride sends {:.1} messages and {:.1} kB a second",
        f64::from(messages) / seconds,
        bytes as f64 / seconds / 1000.0
    );
    print_delays("a client in Rust", &made, &seen);
    drop(raw);

    if let Some(godot) = std::env::var_os("GODOT") {
        let core = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../godot/core"));
        let project = root.path().join("project");
        std::fs::create_dir(&project).unwrap();
        std::fs::write(project.join("project.godot"), "config_version=5\n").unwrap();
        for file in ["core_client.gd", "tests/measure.gd"] {
            let name = file.trim_start_matches("tests/");
            std::fs::copy(core.join(file), project.join(name)).unwrap();
        }
        let output = tokio::process::Command::new(godot)
            .args(["--headless", "--script", "res://measure.gd", "--path"])
            .arg(&project)
            .env("COACH_DATA_DIR", &data)
            .env("XDG_RUNTIME_DIR", root.path())
            .env("COACH_PRINT_CHANGES", "1")
            .output()
            .await
            .unwrap();
        let said = String::from_utf8_lossy(&output.stdout).into_owned();
        assert!(said.contains("DONE"), "{said}");
        let seen: Vec<(u64, f64)> = said
            .lines()
            .filter_map(|line| line.strip_prefix("CHANGED ")?.split_once(' '))
            .map(|(revision, at)| (revision.parse().unwrap(), at.parse().unwrap()))
            // The first is the state as it was.
            .skip(1)
            .collect();
        print_delays("the client in Godot, 60 frames a second", &made, &seen);
    }
    stop.send(()).unwrap();
    sleep(Duration::from_millis(10)).await;
    running.await.unwrap();
}
