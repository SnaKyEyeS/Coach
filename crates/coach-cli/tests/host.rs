//! `coach host` and `--host`, against a host that runs in this process.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::Path;
use std::process::Output;

use coach_app_core::{DataDir, DeviceSource, Options};
use coach_host::host::{Host, HostOptions};
use coach_host::place::RuntimeDir;
use tokio::process::Command;
use tokio::sync::oneshot;

async fn coach(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_coach"))
        .args(args)
        .env("COACH_DATA_DIR", root.join("data"))
        .env("XDG_RUNTIME_DIR", root)
        .output()
        .await
        .unwrap()
}

async fn said(root: &Path, args: &[&str]) -> String {
    let output = coach(root, args).await;
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{args:?}: {errors}");
    String::from_utf8(output.stdout).unwrap()
}

async fn refused(root: &Path, args: &[&str]) -> String {
    let output = coach(root, args).await;
    assert!(!output.status.success(), "{args:?}");
    String::from_utf8(output.stderr).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn the_commands_go_through_the_host() {
    let root = tempfile::tempdir().unwrap();
    let root = root.path();
    assert!(said(root, &["host", "status"]).await.contains("no host"));
    let missing = refused(root, &["--host", "demo"]).await;
    assert!(missing.contains("coach host start"), "{missing}");

    let host = Host::start(HostOptions::new(
        Options::new(
            DataDir::at(root.join("data")),
            DeviceSource::Simulated { seed: 0 },
        ),
        RuntimeDir::at(root.join("coach")),
    ));
    let host = host.await.unwrap();
    let (stop, stopped) = oneshot::channel::<()>();
    let running = tokio::spawn(host.run(async {
        let _ = stopped.await;
    }));

    let status = said(root, &["host", "status"]).await;
    assert!(status.contains(&std::process::id().to_string()), "{status}");
    said(root, &["--host", "demo"]).await;
    let everything = r#"{"rides_between":{"first":"1970-01-01","last":"9999-12-31"}}"#;
    let rides = said(root, &["host", "send", everything]).await;
    let rides: serde_json::Value = serde_json::from_str(&rides).unwrap();
    assert!(rides["rides"].as_array().unwrap().len() > 5, "{rides}");

    assert!(
        said(root, &["host", "send", "show_this_week"])
            .await
            .contains("done")
    );
    said(root, &["host", "send", r#"{"choose":{"ride":"free"}}"#]).await;
    let state = said(root, &["host", "state", "preparation", "ride"]).await;
    let states: Vec<serde_json::Value> = state
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(states.len(), 2, "{state}");
    assert!(
        states.iter().any(|s| s["state"]["ride"] == "idle"),
        "{state}"
    );

    let failed = refused(root, &["host", "send", "start_ridding"]).await;
    assert!(failed.contains("unknown variant"), "{failed}");
    let again = refused(root, &["--host", "demo"]).await;
    assert!(again.contains("already"), "{again}");
    let elsewhere = refused(root, &["--host", "scan"]).await;
    assert!(elsewhere.contains("does not go through the host"));

    stop.send(()).unwrap();
    running.await.unwrap();
}
