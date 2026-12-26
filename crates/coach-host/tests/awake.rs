//! A ride that is paused lets the computer sleep, also when the lid is closed: with the
//! real host, the real rule and a stand-in for `systemd-inhibit` that only notes what it
//! was asked to hold. Nothing is held in truth.
//!
//! The stand-in has to be on the search path, so the host is run in a process of its
//! own, which is this test program once more.
//!
//! For Linux only: on macOS the helper is `/usr/bin/caffeinate`, called by its full path,
//! and nothing can stand in for it. What is asked of it there has its tests in
//! `coach-session` (`awake.rs`); that the whole host does so on a Mac is not tested.

#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::Command as Process;
use std::time::Duration;

use coach_app_core::command::Command;
use coach_app_core::ride::RideAction;
use coach_app_core::{DataDir, DeviceSource, Options};
use coach_host::client::Client;
use coach_host::host::{Host, HostOptions};
use coach_host::place::RuntimeDir;
use common::{get_ready, soon, start_ride};
use tokio::time::sleep;

const NOTES: &str = "COACH_TEST_NOTES";

/// What is held now, of all that was ever asked for.
fn held(notes: &Path) -> Vec<String> {
    let is_alive = |process: &str| common::is_running(process.parse().unwrap());
    let entries = std::fs::read_dir(notes).unwrap().map(Result::unwrap);
    entries
        .filter(|entry| is_alive(entry.file_name().to_str().unwrap()))
        .map(|entry| {
            std::fs::read_to_string(entry.path())
                .unwrap()
                .trim()
                .to_owned()
        })
        .collect()
}

async fn until_held(notes: &Path, wanted: impl Fn(&[String]) -> bool) -> Vec<String> {
    soon(async {
        loop {
            let held = held(notes);
            if wanted(&held) {
                return held;
            }
            sleep(Duration::from_millis(20)).await;
        }
    })
    .await
}

fn blocks_sleep(held: &[String]) -> bool {
    held.iter()
        .any(|what| what.contains("sleep") || what.contains("lid"))
}

async fn be_the_host(notes: PathBuf) {
    let root = tempfile::tempdir().unwrap();
    let data = DataDir::at(root.path().join("data"));
    let mut app = Options::new(data, DeviceSource::Simulated { seed: 3 });
    app.keep_awake = true;
    let host = Host::start(HostOptions::new(
        app,
        RuntimeDir::at(root.path().join("run")),
    ));
    let host = host.await.unwrap();
    let address = host.address().clone();
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let running = tokio::spawn(host.run(async {
        let _ = stopped.await;
    }));
    let mut client = Client::connect(&address, "window").await.unwrap();
    get_ready(&mut client).await;
    start_ride(&mut client).await;
    let ridden = until_held(&notes, blocks_sleep).await;
    assert_eq!(ridden, ["--what=idle:sleep:handle-lid-switch"]);

    // He pauses, and closes the window.
    let action = RideAction::Pause;
    client.send(Command::Act { action }).await.unwrap();
    drop(client);
    let paused = until_held(&notes, |held| !blocks_sleep(held)).await;
    assert!(
        paused.iter().all(|what| what == "--what=idle"),
        "{paused:?}"
    );
    sleep(Duration::from_secs(2)).await;
    assert!(!blocks_sleep(&held(&notes)));
    assert!(!running.is_finished(), "the ride still stands");

    // He comes back and goes on.
    let client = Client::connect(&address, "window").await.unwrap();
    let action = RideAction::Resume;
    client.send(Command::Act { action }).await.unwrap();
    until_held(&notes, blocks_sleep).await;
    let _ = stop.send(());
    soon(running).await.unwrap();
    until_held(&notes, <[String]>::is_empty).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_paused_ride_with_the_window_closed_lets_the_computer_sleep() {
    if let Some(notes) = std::env::var_os(NOTES) {
        return be_the_host(notes.into()).await;
    }
    let root = tempfile::tempdir().unwrap();
    let (bin, notes) = (root.path().join("bin"), root.path().join("notes"));
    std::fs::create_dir(&bin).unwrap();
    std::fs::create_dir(&notes).unwrap();
    let stand_in = bin.join("systemd-inhibit");
    let script = format!("#!/bin/sh\necho \"$1\" > \"${NOTES}/$$\"\nexec cat\n");
    std::fs::write(&stand_in, script).unwrap();
    std::fs::set_permissions(&stand_in, std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = std::env::var("PATH").unwrap();
    let run = Process::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "a_paused_ride_with_the_window_closed_lets_the_computer_sleep",
            "--nocapture",
        ])
        .env(NOTES, &notes)
        .env("PATH", format!("{}:{path}", bin.display()))
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&run.stderr);
    assert!(run.status.success(), "{said}");
    let asked = std::fs::read_dir(&notes).unwrap().count();
    assert!(asked >= 2, "the stand-in was not used");
}
