//! The program itself: signals, kills, starting it from elsewhere.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::path::PathBuf;
use std::process::{Command as Process, Output, Stdio};
use std::time::Duration;

use coach_app_core::command::{Answer, Command};
use coach_app_core::ride::TrainerEnd;
use coach_app_core::wire::{Area, AreaState};
use coach_host::client::{Client, ClientError};
use coach_host::place::{HostAddress, RuntimeDir};
use coach_host::protocol::Farewell;
use coach_host::start::{ALREADY_RUNNING, Starter, ensure, find};
use coach_record::store::RideDir;
use common::{end_of_ride, get_ready, soon, start_ride};
use rustix::process::{Pid, Signal, kill_process, test_kill_process};
use tempfile::TempDir;
use tokio::time::sleep;

const PROGRAM: &str = env!("CARGO_BIN_EXE_coach-host");

struct Bench {
    root: TempDir,
    data: PathBuf,
    runtime: RuntimeDir,
}

impl Bench {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        Self {
            data: root.path().join("data"),
            runtime: RuntimeDir::at(root.path().join("run/coach")),
            root,
        }
    }

    fn starter() -> Starter {
        Starter {
            program: PROGRAM.into(),
            // Short: a test that fails leaves no host behind.
            arguments: ["--sim", "--grace", "5"].map(Into::into).into(),
        }
    }

    async fn host(&self) -> HostAddress {
        let starter = Self::starter();
        soon(ensure(&self.runtime, &self.data, &starter))
            .await
            .unwrap()
    }

    fn run(&self, arguments: &[&str]) -> Output {
        Process::new(PROGRAM)
            .args(arguments)
            .env("COACH_DATA_DIR", &self.data)
            .env("XDG_RUNTIME_DIR", self.root.path().join("run"))
            .stdin(Stdio::null())
            .output()
            .unwrap()
    }

    fn log(&self) -> String {
        std::fs::read_to_string(self.data.join("host.log")).unwrap()
    }
}

fn pid(address: &HostAddress) -> Pid {
    Pid::from_raw(address.pid.try_into().unwrap()).unwrap()
}

/// Waits for a process that is a child of nobody here.
async fn wait_for_end(address: &HostAddress) {
    let stat = format!("/proc/{}/stat", address.pid);
    let is_there = || {
        let text = std::fs::read_to_string(&stat).unwrap_or_default();
        // One that ended is a zombie as long as this process lives.
        test_kill_process(pid(address)).is_ok() && !text.contains(") Z")
    };
    soon(async {
        while is_there() {
            sleep(Duration::from_millis(20)).await;
        }
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_signal_ends_the_ride_and_then_the_host() {
    for signal in [Signal::TERM, Signal::INT, Signal::HUP] {
        let bench = Bench::new();
        let address = bench.host().await;
        let mut client = Client::connect(&address, "test").await.unwrap();
        get_ready(&mut client).await;
        start_ride(&mut client).await;
        kill_process(pid(&address), signal).unwrap();
        // Impatience changes nothing.
        kill_process(pid(&address), signal).unwrap();
        let end = end_of_ride(&mut client).await;
        assert!(matches!(end.trainer, TrainerEnd::ReleasedBy(_)));
        assert!(end.problems.is_empty(), "{:?}", end.problems);
        let ride = RideDir::open(end.directory.unwrap());
        assert!(ride.state().finished && ride.state().exported);
        let gone = loop {
            if let Err(error) = soon(client.changed()).await {
                break error;
            }
        };
        assert!(matches!(gone, ClientError::Gone(Some(Farewell::Stopped))));
        wait_for_end(&address).await;
        assert!(!bench.runtime.address_file(&bench.data).exists());
        assert!(bench.log().contains("ended"), "{}", bench.log());
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn what_a_killed_host_leaves_is_replaced_and_its_ride_is_offered() {
    let bench = Bench::new();
    let killed = bench.host().await;
    let mut client = Client::connect(&killed, "test").await.unwrap();
    get_ready(&mut client).await;
    start_ride(&mut client).await;
    kill_process(pid(&killed), Signal::KILL).unwrap();
    let gone = loop {
        if let Err(error) = soon(client.changed()).await {
            break error;
        }
    };
    assert!(matches!(gone, ClientError::Gone(None)));
    assert!(killed.socket.exists() && bench.data.join("host.lock").exists());
    assert_eq!(find(&bench.runtime, &bench.data).await, None);

    let next = bench.host().await;
    assert_ne!((next.pid, &next.secret), (killed.pid, &killed.secret));
    let mut client = Client::connect(&next, "test").await.unwrap();
    client.subscribe(&[Area::Launch]);
    let unfinished = client.until(|states| match states.get(Area::Launch)? {
        AreaState::Launch(launch) => launch.unfinished.first().cloned(),
        _ => None,
    });
    let ride = soon(unfinished).await.unwrap();
    assert!(ride.ridden.time() >= Duration::from_secs(1));
    let directory = ride.directory;
    let saved = client.send(Command::SaveUnfinished { directory }).await;
    assert!(matches!(saved, Ok(Answer::SavedRide(_))));
    kill_process(pid(&next), Signal::TERM).unwrap();
    wait_for_end(&next).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn however_many_start_it_there_is_one() {
    let bench = Bench::new();
    let starting = (0..4).map(|_| bench.host());
    let addresses = futures::future::join_all(starting).await;
    let first = &addresses[0];
    assert!(addresses.iter().all(|address| address == first));

    let again = bench.run(&["start", "--sim"]);
    assert!(again.status.success());
    let said = String::from_utf8(again.stdout).unwrap();
    assert!(said.contains(&first.pid.to_string()), "{said}");

    let second = bench.run(&["run", "--sim"]);
    assert_eq!(second.status.code(), Some(ALREADY_RUNNING.into()));
    let said = String::from_utf8(second.stderr).unwrap();
    assert!(said.contains(&first.socket.display().to_string()), "{said}");
    kill_process(pid(first), Signal::TERM).unwrap();
    wait_for_end(first).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_host_started_in_the_background_knows_the_worlds_it_was_told_of() {
    let bench = Bench::new();
    let worlds = bench.root.path().join("worlds");
    std::fs::create_dir_all(&worlds).unwrap();
    let named = worlds.to_str().unwrap();
    let started = bench.run(&["start", "--sim", "--grace", "5", "--worlds", named]);
    assert!(started.status.success(), "{started:?}");
    let address = bench.host().await;
    let mut client = Client::connect(&address, "test").await.unwrap();
    client.subscribe(&[Area::Worlds]);
    let looked_in = client.until(|states| match states.get(Area::Worlds)? {
        AreaState::Worlds(state) => state.directory.clone(),
        _ => None,
    });
    assert_eq!(soon(looked_in).await.unwrap(), named);
    kill_process(pid(&address), Signal::TERM).unwrap();
    wait_for_end(&address).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_host_that_cannot_start_says_why() {
    let bench = Bench::new();
    std::fs::create_dir_all(&bench.data).unwrap();
    std::fs::write(bench.data.join("coach.db"), "not a database, but a text").unwrap();
    let failed = ensure(&bench.runtime, &bench.data, &Bench::starter()).await;
    let said = failed.unwrap_err().to_string();
    assert!(
        said.contains("coach.db") || said.contains("database"),
        "{said}"
    );

    let nowhere = Starter {
        program: "/no/such/coach-host".into(),
        arguments: Vec::new(),
    };
    let failed = ensure(&bench.runtime, &bench.data, &nowhere).await;
    assert!(failed.unwrap_err().to_string().contains("/no/such"));
}

#[test]
fn simulated_rides_stay_out_of_the_riders_data() {
    let refused = Process::new(PROGRAM)
        .args(["run", "--sim"])
        .env_remove("COACH_DATA_DIR")
        .output()
        .unwrap();
    assert!(!refused.status.success());
    let said = String::from_utf8(refused.stderr).unwrap();
    assert!(said.contains("--data-dir"), "{said}");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_launcher_starts_the_host_and_becomes_the_interface() {
    let bench = Bench::new();
    let script = r#"echo "$COACH_DATA_DIR|$COACH_HOST|$COACH_SIMULATED|$1"; exit 7"#;
    let arguments = [
        "launch", "--sim", "--grace", "5", "--", "sh", "-c", script, "sh", "home",
    ];
    let launched = bench.run(&arguments);
    let expected = format!("{}|{PROGRAM}|1|home\n", bench.data.display());
    assert_eq!(String::from_utf8(launched.stdout).unwrap(), expected);
    assert_eq!(launched.status.code(), Some(7));
    // The host is there though the launcher has ended, and in a session of its own.
    let address = find(&bench.runtime, &bench.data).await.unwrap();
    let stat = std::fs::read_to_string(format!("/proc/{}/stat", address.pid)).unwrap();
    let session = stat.rsplit(')').next().unwrap().split_whitespace().nth(3);
    assert_eq!(session, Some(&*address.pid.to_string()));
    kill_process(pid(&address), Signal::TERM).unwrap();
    wait_for_end(&address).await;
}
