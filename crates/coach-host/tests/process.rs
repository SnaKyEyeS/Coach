//! The program itself: signals, kills, starting it from elsewhere.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::path::PathBuf;
use std::process::{Command as Process, Output, Stdio};
use std::time::{Duration, Instant};

use coach_app_core::command::{Answer, Command};
use coach_app_core::ride::TrainerEnd;
use coach_app_core::wire::{Area, AreaState};
use coach_host::client::{Client, ClientError};
use coach_host::place::{HostAddress, RuntimeDir};
use coach_host::protocol::Farewell;
use coach_host::start::{ALREADY_RUNNING, Starter, ensure, find};
use coach_record::store::RideDir;
use common::{end_of_ride, get_ready, is_running, soon, start_ride};
use rustix::process::{Pid, Signal, getsid, kill_process};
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
///
/// Also after a host was killed and its client has noticed: the client's connection closing
/// does not say that the process has let go of its listening socket, and a search for a host
/// in that instant finds the one that is dying.
async fn wait_for_end(address: &HostAddress) {
    soon(async {
        // One that ended is a zombie as long as this process lives.
        while is_running(address.pid) {
            sleep(Duration::from_millis(20)).await;
        }
    })
    .await;
}

/// The program gives the ride and its devices, the clients, and the app's other work threads
/// of their own, and the devices are on theirs: what `blocked.rs` tries holds for it.
#[cfg(target_os = "linux")]
#[tokio::test(flavor = "multi_thread")]
async fn the_ride_the_clients_and_the_work_have_threads_of_their_own() {
    let bench = Bench::new();
    let address = bench.host().await;
    let mut client = Client::connect(&address, "test").await.unwrap();
    get_ready(&mut client).await;
    start_ride(&mut client).await;
    // How often each has gone to sleep so far: one that carries nothing does not wake.
    let threads = |name: &str| -> Vec<u64> {
        let tasks = std::fs::read_dir(format!("/proc/{}/task", address.pid)).unwrap();
        let of = |task: std::io::Result<std::fs::DirEntry>| {
            let path = task.ok()?.path();
            let given = std::fs::read_to_string(path.join("comm")).ok()?;
            let status = std::fs::read_to_string(path.join("status")).ok()?;
            let slept = status.lines().find_map(|line| {
                let count = line.strip_prefix("voluntary_ctxt_switches:")?;
                count.trim().parse().ok()
            });
            slept.filter(|_| given.trim() == name)
        };
        tasks.filter_map(of).collect()
    };
    let both = || ["coach-ride", "coach-work"].map(threads);
    let before = both();
    sleep(Duration::from_secs(2)).await;
    let after = both();
    let has_clients = !threads("coach-host").is_empty();
    // Before anything is judged: a test that fails leaves no host behind.
    kill_process(pid(&address), Signal::TERM).unwrap();
    wait_for_end(&address).await;
    assert_eq!((before[0].len(), after[0].len()), (1, 1));
    // The simulated devices are told of several times a second, and so is the ride by what
    // shows it, which is the app's.
    for (before, after) in before.iter().zip(&after) {
        let slept = |counts: &[u64]| counts.iter().sum::<u64>();
        assert!(slept(after) > slept(before) + 8, "{before:?} {after:?}");
    }
    assert!(has_clients);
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
    wait_for_end(&killed).await;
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
    // A sentence for the rider, not a line of the log; that has the cause.
    assert_eq!(
        said,
        "Coach's background program did not start. Your data cannot be read or written."
    );
    assert!(bench.log().contains("error: "), "{}", bench.log());

    let nowhere = Starter {
        program: "/no/such/coach-host".into(),
        arguments: Vec::new(),
    };
    let failed = ensure(&bench.runtime, &bench.data, &nowhere).await;
    let said = failed.unwrap_err().to_string();
    assert_eq!(said, "Coach's background program cannot be started.");
    assert!(
        bench.log().contains("/no/such/coach-host"),
        "{}",
        bench.log()
    );

    // And as the interface gets it: the sentence and nothing around it.
    std::fs::write(bench.data.join("coach.db"), "not a database, but a text").unwrap();
    let refused = bench.run(&["start", "--sim"]);
    let said = String::from_utf8(refused.stderr).unwrap();
    assert!(
        said.starts_with("Coach's background program did not start. "),
        "{said}"
    );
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
    assert_eq!(getsid(Some(pid(&address))).unwrap(), pid(&address));
    kill_process(pid(&address), Signal::TERM).unwrap();
    wait_for_end(&address).await;
}

/// What the interface ends with is passed on; a launch that never became it says so with a
/// status of its own, which the launcher of the app reads.
#[tokio::test(flavor = "multi_thread")]
async fn a_launch_that_does_not_become_the_interface_has_a_status_of_its_own() {
    let bench = Bench::new();
    let arguments = [
        "launch",
        "--sim",
        "--grace",
        "5",
        "--",
        "/no/such/interface",
    ];
    let launched = bench.run(&arguments);
    assert_eq!(launched.status.code(), Some(69));
    let address = find(&bench.runtime, &bench.data).await.unwrap();
    kill_process(pid(&address), Signal::TERM).unwrap();
    wait_for_end(&address).await;
}

/// Has the address file say that the host is of another build.
fn pretend_another_build(bench: &Bench) {
    let file = bench.runtime.address_file(&bench.data);
    let mut address = bench.runtime.address(&bench.data).unwrap().unwrap();
    assert_eq!(address.build, coach_host::BUILD);
    address.build = "yesterday".to_owned();
    std::fs::write(file, serde_json::to_string(&address).unwrap()).unwrap();
}

/// The scenario of the review: the core was built again, and last night's still runs.
#[tokio::test(flavor = "multi_thread")]
async fn a_host_of_another_build_gives_way_unless_it_has_a_ride() {
    let bench = Bench::new();
    let old = bench.host().await;
    let mut client = Client::connect(&old, "test").await.unwrap();
    assert_eq!(client.welcome().build, coach_host::BUILD);
    get_ready(&mut client).await;
    start_ride(&mut client).await;
    pretend_another_build(&bench);
    let kept = bench.host().await;
    assert_eq!((kept.pid, &*kept.build), (old.pid, "yesterday"));
    // The launcher says so, and goes on.
    let launched = bench.run(&["launch", "--sim", "--grace", "5", "--", "true"]);
    assert!(launched.status.success());
    let said = String::from_utf8(launched.stderr).unwrap();
    assert!(said.contains("still running your ride"), "{said}");

    let action = coach_app_core::ride::RideAction::Save;
    client.send(Command::Act { action }).await.unwrap();
    end_of_ride(&mut client).await;
    let next = bench.host().await;
    assert_ne!(next.pid, old.pid);
    assert_eq!(next.build, coach_host::BUILD);
    wait_for_end(&old).await;
    // One of the same build stays.
    assert_eq!(bench.host().await, next);
    kill_process(pid(&next), Signal::TERM).unwrap();
    wait_for_end(&next).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn replacing_a_host_of_another_build_is_said() {
    let bench = Bench::new();
    let old = bench.host().await;
    pretend_another_build(&bench);
    let started = bench.run(&["start", "--sim", "--grace", "5"]);
    assert!(started.status.success());
    let said = String::from_utf8(started.stderr).unwrap();
    let expected = format!("another build (process {}", old.pid);
    assert!(said.contains(&expected), "{said}");
    wait_for_end(&old).await;
    let next = find(&bench.runtime, &bench.data).await.unwrap();
    // Its own build is not announced.
    let again = bench.run(&["start", "--sim", "--grace", "5"]);
    assert_eq!(String::from_utf8(again.stderr).unwrap(), "");
    kill_process(pid(&next), Signal::TERM).unwrap();
    wait_for_end(&next).await;
}

/// The address file of a host from before builds had names.
#[tokio::test(flavor = "multi_thread")]
async fn a_host_that_does_not_name_its_build_gives_way() {
    let bench = Bench::new();
    let old = bench.host().await;
    let file = bench.runtime.address_file(&bench.data);
    let text = std::fs::read_to_string(&file).unwrap();
    let mut address: serde_json::Value = serde_json::from_str(&text).unwrap();
    address.as_object_mut().unwrap().remove("build");
    std::fs::write(file, address.to_string()).unwrap();
    let next = bench.host().await;
    assert_ne!(next.pid, old.pid);
    kill_process(pid(&next), Signal::TERM).unwrap();
    wait_for_end(&next).await;
}

/// The core dies in the middle of a ride with the window open: how long until it records
/// again, if the rider says at once that he wants to go on.
#[tokio::test(flavor = "multi_thread")]
async fn a_ride_goes_on_soon_after_its_host_was_killed() {
    let bench = Bench::new();
    let killed = bench.host().await;
    let mut client = Client::connect(&killed, "test").await.unwrap();
    get_ready(&mut client).await;
    start_ride(&mut client).await;
    let since = Instant::now();
    kill_process(pid(&killed), Signal::KILL).unwrap();
    while soon(client.changed()).await.is_ok() {}
    let noticed = since.elapsed();
    wait_for_end(&killed).await;
    let next = bench.host().await;
    let mut client = Client::connect(&next, "test").await.unwrap();
    client.subscribe(Area::ALL);
    let offered = client.until(|states| match states.get(Area::Launch)? {
        AreaState::Launch(launch) => launch.unfinished.first().cloned(),
        _ => None,
    });
    let ride = soon(offered).await.unwrap();
    assert_eq!(ride.cannot_carry_on, None);
    let offered = since.elapsed();
    let ridden = ride.ridden.time();
    let carry_on = Command::CarryOn {
        directory: ride.directory,
        from: Default::default(),
    };
    // The trainer has to be found again first.
    soon(async {
        while let Err(error) = client.send(carry_on.clone()).await {
            assert!(matches!(error, ClientError::Failed(_)), "{error}");
            sleep(Duration::from_millis(50)).await;
        }
    })
    .await;
    let taken_up = since.elapsed();
    let action = coach_app_core::ride::RideAction::Resume;
    client.send(Command::Act { action }).await.unwrap();
    common::ride_until(&mut client, ridden + Duration::from_secs(1)).await;
    println!(
        "noticed after {noticed:?}, offered after {offered:?}, taken up after {taken_up:?}, \
         a second recorded after {:?}",
        since.elapsed()
    );
    assert!(taken_up < Duration::from_secs(15), "{taken_up:?}");
    let action = coach_app_core::ride::RideAction::Save;
    client.send(Command::Act { action }).await.unwrap();
    let end = end_of_ride(&mut client).await;
    assert!(matches!(end.trainer, TrainerEnd::ReleasedBy(_)), "{end:?}");
    kill_process(pid(&next), Signal::TERM).unwrap();
    wait_for_end(&next).await;
}

/// The race of the ride as it is now.
async fn race_when(
    client: &mut Client,
    is_so: impl Fn(&coach_app_core::ride::LiveRace) -> bool,
) -> coach_app_core::ride::LiveRace {
    let found = client.until(|states| match states.get(Area::LiveRide)? {
        AreaState::LiveRide(live) => live.ride.as_ref()?.race.clone().filter(|race| is_so(race)),
        _ => None,
    });
    *soon(found).await.unwrap()
}

/// In real time and between two processes: the race goes on from where it was, with the same
/// riders, and its result is that of one race.
#[tokio::test(flavor = "multi_thread")]
async fn a_race_goes_on_after_its_host_was_killed() {
    let bench = Bench::new();
    let killed = bench.host().await;
    let mut client = Client::connect(&killed, "test").await.unwrap();
    get_ready(&mut client).await;
    for command in [
        Command::Choose {
            ride: coach_app_core::prepare::RideChoice::Race,
            place: None,
        },
        Command::SetRaceLaps { laps: 1 },
        Command::SetRaceBots { count: 6 },
        // In real time nobody waits for a roll-out.
        Command::SetRaceRollOut { metres: 0 },
    ] {
        client.send(command).await.unwrap();
    }
    soon(async {
        while let Err(error) = client.send(Command::StartRide).await {
            assert!(matches!(error, ClientError::Failed(_)), "{error}");
            sleep(Duration::from_millis(50)).await;
        }
    })
    .await;
    client.subscribe(Area::ALL);
    let before = race_when(&mut client, |race| race.place_m > 60.0).await;
    kill_process(pid(&killed), Signal::KILL).unwrap();
    while soon(client.changed()).await.is_ok() {}
    wait_for_end(&killed).await;

    let next = bench.host().await;
    let mut client = Client::connect(&next, "test").await.unwrap();
    client.subscribe(Area::ALL);
    let offered = client.until(|states| match states.get(Area::Launch)? {
        AreaState::Launch(launch) => launch.unfinished.first().cloned(),
        _ => None,
    });
    let ride = soon(offered).await.unwrap();
    assert_eq!((&*ride.title, &ride.cannot_carry_on), ("Race", &None));
    let carry_on = Command::CarryOn {
        directory: ride.directory,
        from: Default::default(),
    };
    soon(async {
        while let Err(error) = client.send(carry_on.clone()).await {
            assert!(matches!(error, ClientError::Failed(_)), "{error}");
            sleep(Duration::from_millis(50)).await;
        }
    })
    .await;
    let after = race_when(&mut client, |_| true).await;
    // What was ridden in the last second may not have been on the disk.
    let lost = before.place_m - after.place_m;
    assert!(lost.abs() < 30.0, "{before:?} {after:?}");
    assert_eq!(after.rider_count, 7);
    let action = coach_app_core::ride::RideAction::Resume;
    client.send(Command::Act { action }).await.unwrap();
    race_when(&mut client, |race| race.place_m > after.place_m + 20.0).await;
    let action = coach_app_core::ride::RideAction::Save;
    client.send(Command::Act { action }).await.unwrap();
    end_of_ride(&mut client).await;
    let raced = client.until(|states| match states.get(Area::RideReview)? {
        AreaState::RideReview(review) => review.ride.as_ref()?.race.clone(),
        _ => None,
    });
    let raced = soon(raced).await.unwrap();
    assert_eq!(raced.about_text, "Race, not finished");
    assert_eq!(raced.race.result.len(), 7);
    kill_process(pid(&next), Signal::TERM).unwrap();
    wait_for_end(&next).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_data_of_a_newer_build_is_refused_in_words() {
    let bench = Bench::new();
    let host = bench.host().await;
    kill_process(pid(&host), Signal::TERM).unwrap();
    wait_for_end(&host).await;
    let database = rusqlite::Connection::open(bench.data.join("coach.db")).unwrap();
    let newer = "INSERT INTO migration (version, name, applied_ms) VALUES (999, 'later', 0)";
    database.execute(newer, []).unwrap();
    let refused = bench.run(&["start", "--sim"]);
    assert!(!refused.status.success());
    let said = String::from_utf8(refused.stderr).unwrap();
    assert!(said.contains("newer Coach"), "{said}");
}

#[test]
fn a_stand_in_for_intervals_icu_is_on_this_machine_and_for_invented_data_only() {
    let bench = Bench::new();
    let run = |address: &str, sim: &[&str]| {
        let refused = Process::new(PROGRAM)
            .args(["run", "--grace", "1", "--data-dir"])
            .arg(&bench.data)
            .args(sim)
            .env("COACH_INTERVALS_SERVER", address)
            .env("XDG_RUNTIME_DIR", bench.root.path().join("run"))
            .env_remove("COACH_SIMULATED")
            .stdin(Stdio::null())
            .output()
            .unwrap();
        assert!(!refused.status.success(), "{address}");
        String::from_utf8(refused.stderr).unwrap()
    };
    let said = run("http://127.0.0.1:8080", &[]);
    assert!(said.contains("simulated devices only"), "{said}");
    for elsewhere in [
        "https://example.org",
        "http://127.0.0.1:80@example.org",
        "http://127.0.0.1:",
    ] {
        let said = run(elsewhere, &["--sim"]);
        assert!(said.contains("must be http://127.0.0.1:"), "{said}");
    }
    assert!(!bench.data.exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn an_account_is_tried_at_the_stand_in_that_was_named() {
    let bench = Bench::new();
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", server.local_addr().unwrap());
    let asked = std::thread::spawn(move || {
        use std::io::{Read, Write};
        let (mut stream, _) = server.accept().unwrap();
        let mut buffer = [0; 4096];
        let length = stream.read(&mut buffer).unwrap();
        // A refusal does: the question is who is asked.
        let no = "HTTP/1.1 401 X\r\nConnection: close\r\nContent-Length: 0\r\n\r\n";
        stream.write_all(no.as_bytes()).unwrap();
        String::from_utf8_lossy(&buffer[..length]).into_owned()
    });
    let mut started = Process::new(PROGRAM)
        .args(["start", "--sim", "--grace", "5", "--data-dir"])
        .arg(&bench.data)
        .env("COACH_INTERVALS_SERVER", &address)
        .env("XDG_RUNTIME_DIR", bench.root.path().join("run"))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    assert!(started.wait().unwrap().success());
    let host = bench.host().await;
    let client = Client::connect(&host, "test").await.unwrap();
    let command = Command::ConnectIntervals {
        athlete_id: "i7".to_owned(),
        api_key: coach_sync::secret::Secret::new("made-up"),
    };
    assert!(soon(client.send(command)).await.is_err());
    let request = asked.join().unwrap();
    assert!(request.starts_with("GET /api/v1/athlete/i7 "), "{request}");
    kill_process(pid(&host), Signal::TERM).unwrap();
    wait_for_end(&host).await;
}
