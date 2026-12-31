//! Every subcommand, run as a process against the simulator. Real time passes,
//! so the runs are short.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::process::{Command, Output, Stdio};
use std::time::Duration;

use coach_record::store::RideStore;

fn coach(args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_coach"));
    command.arg("--sim").args(args);
    command
}

fn run(args: &[&str]) -> Output {
    coach(args).output().unwrap()
}

fn stdout(output: &Output) -> String {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout.clone()).unwrap()
}

/// The control-point bytes of the default release: a level road without wind.
const RELEASE: &str = "11000000000000";

#[test]
fn scan_lists_the_devices_with_named_services() {
    let text = stdout(&run(&["scan", "--seconds", "1"]));
    for expected in [
        "SIM Trainer",
        "SIM Pedals",
        "SIM HR Strap",
        "0x1826 Fitness Machine",
        "3 device(s)",
    ] {
        assert!(text.contains(expected), "{expected}: {text}");
    }
}

#[test]
fn dump_prints_reads_and_notifications() {
    let text = stdout(&run(&["dump", "trainer", "--listen", "2"]));
    for expected in [
        "service 0x1826 Fitness Machine",
        "0x2AD9 Fitness Machine Control Point  [write, indicate]",
        "hex 000008070100",
        "SupportedPowerRange",
        "\"SIM Trainer\"",
        "IndoorBikeData",
    ] {
        assert!(text.contains(expected), "{expected}: {text}");
    }
}

#[test]
fn monitor_prints_values_and_writes_a_replayable_capture() {
    let path = std::env::temp_dir().join(format!("coach-capture-{}.jsonl", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let text = stdout(&run(&[
        "monitor",
        "--seconds",
        "3",
        "--log",
        path.to_str().unwrap(),
    ]));
    for expected in ["rpm", "bpm", "L ", "°C", "km/h", "records logged"] {
        assert!(text.contains(expected), "{expected}: {text}");
    }
    let capture = std::fs::read_to_string(&path).unwrap();
    let mut lines = capture.lines();
    let header: serde_json::Value = serde_json::from_str(lines.next().unwrap()).unwrap();
    assert_eq!(header["format"], "coach-capture");
    assert_eq!(header["version"], 2);
    assert_eq!(header["devices"].as_array().unwrap().len(), 3);
    let records: Vec<serde_json::Value> = lines
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert!(records.iter().any(|r| r["kind"] == "connected"));
    let traffic = records
        .iter()
        .find(|r| r["kind"] == "notification")
        .unwrap();
    for key in ["t_ms", "device", "service", "characteristic", "data"] {
        assert!(!traffic[key].is_null(), "{key}");
    }
    std::fs::remove_file(path).unwrap();
}

#[test]
fn erg_holds_and_releases() {
    let text = stdout(&run(&["erg", "trainer", "220", "--seconds", "2"]));
    for expected in ["target set to 220 W", " W  ", "trainer released"] {
        assert!(text.contains(expected), "{expected}: {text}");
    }
}

#[test]
fn the_trainer_can_be_watched_after_its_release() {
    let path = temporary("after");
    let text = stdout(&run(&[
        "erg",
        "trainer",
        "220",
        "--seconds",
        "2",
        "--after",
        "2",
        "--log",
        path.to_str().unwrap(),
    ]));
    let (_, after) = text.split_once("trainer released (level-road)").unwrap();
    assert!(after.contains(" W  "), "{text}");
    // Nothing is said to it any more, but it is listened to.
    let capture = std::fs::read_to_string(&path).unwrap();
    let (_, after) = capture.rsplit_once("\"kind\":\"write\"").unwrap();
    assert!(after.matches("\"kind\":\"notification\"").count() >= 2);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn ctrl_c_releases_the_trainer() {
    let child = coach(&["erg", "trainer", "150"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    std::thread::sleep(Duration::from_secs(3));
    let status = Command::new("kill")
        .args(["-INT", &child.id().to_string()])
        .status()
        .unwrap();
    assert!(status.success());
    let text = stdout(&child.wait_with_output().unwrap());
    assert!(text.contains("trainer released"), "{text}");
}

/// The data of every control point write in a capture.
fn writes(path: &std::path::Path) -> Vec<String> {
    std::fs::read_to_string(path)
        .unwrap()
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .filter(|r| r["kind"] == "write")
        .map(|r| r["data"].as_str().unwrap().to_owned())
        .collect()
}

fn temporary(name: &str) -> std::path::PathBuf {
    let path = std::env::temp_dir().join(format!("coach-{name}-{}.jsonl", std::process::id()));
    let _ = std::fs::remove_file(&path);
    path
}

/// The terminal closes: nobody reads the output any more, then SIGHUP.
#[test]
fn a_closed_terminal_still_releases_the_trainer() {
    let path = temporary("hangup");
    let mut child = coach(&["erg", "trainer", "150", "--log", path.to_str().unwrap()])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    std::thread::sleep(Duration::from_secs(3));
    let status = Command::new("kill")
        .args(["-HUP", &child.id().to_string()])
        .status()
        .unwrap();
    assert!(status.success());
    drop(child.stdout.take());
    drop(child.stderr.take());
    child.wait().unwrap();
    assert_eq!(writes(&path).last().map(String::as_str), Some(RELEASE));
    std::fs::remove_file(path).unwrap();
}

#[test]
fn a_closed_pipe_still_releases_the_trainer() {
    let path = temporary("pipe");
    let mut child = coach(&["erg", "trainer", "150", "--log", path.to_str().unwrap()])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    std::thread::sleep(Duration::from_secs(2));
    drop(child.stdout.take());
    child.wait().unwrap();
    assert_eq!(writes(&path).last().map(String::as_str), Some(RELEASE));
    std::fs::remove_file(path).unwrap();
}

#[test]
fn dump_can_capture_what_it_hears() {
    let path = temporary("dump");
    stdout(&run(&[
        "dump",
        "trainer",
        "--listen",
        "2",
        "--log",
        path.to_str().unwrap(),
    ]));
    let text = std::fs::read_to_string(&path).unwrap();
    for kind in ["connected", "read", "notification"] {
        assert!(
            text.contains(&format!("\"kind\":\"{kind}\"")),
            "{kind}: {text}"
        );
    }
    std::fs::remove_file(path).unwrap();
}

#[test]
fn errors_are_plain_messages() {
    for (args, expected) in [
        (&["dump", "kickr"][..], "no device matches"),
        (&["dump", "sim"], "matches several devices"),
        (
            &["erg", "pedals", "100"],
            "no standard (FTMS) trainer control",
        ),
        (&["erg", "trainer", "1900"], "outside the trainer's range"),
    ] {
        let output = run(args);
        let error = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(1), "{args:?}: {error}");
        assert!(error.contains(expected), "{args:?}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn example_data_are_made_where_there_is_nothing() {
    let root = tempfile::tempdir().unwrap();
    let data = root.path().join("demo");
    let directory = data.to_str().unwrap();
    let text = stdout(&run(&["demo", directory]));
    assert!(text.contains("plans, a rider, a course and"), "{text}");
    assert!(text.contains(&format!("COACH_DATA_DIR={directory}")));
    assert!(data.join("coach.db").is_file());
    let rides = RideStore::new(data.join("rides")).rides().unwrap();
    assert!(rides.iter().any(|ride| {
        let header = ride.read_journal().unwrap().header().clone();
        ride.state().exported
            && header
                .workout
                .is_some_and(|w| w.name == "Sweet spot 3 × 10")
    }));
    // Never over what is there.
    let again = run(&["demo", directory]);
    assert!(!again.status.success());
    let error = String::from_utf8_lossy(&again.stderr);
    assert!(error.contains("plans or rides already"), "{error}");
}

#[test]
fn gears_probe_writes_nothing_to_a_trainer_without_the_service() {
    let path = temporary("probe");
    let text = stdout(&run(&[
        "gears-probe",
        "trainer",
        "--sim-trainer",
        "no-service",
        "--log",
        path.to_str().unwrap(),
    ]));
    assert!(text.contains("does not offer the service"), "{text}");
    let log = std::fs::read_to_string(&path).unwrap();
    assert!(!log.contains("\"direction\":\"write\""), "{log}");
    std::fs::remove_file(path).unwrap();
}

/// The input ends at the first prompt: that is leaving.
#[test]
fn gears_probe_writes_nothing_before_it_is_confirmed() {
    let path = temporary("probe-leave");
    let output = coach(&["gears-probe", "trainer", "--log", path.to_str().unwrap()])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let text = stdout(&output);
    assert!(text.contains("Step 1"), "{text}");
    assert!(text.contains("Nothing had been written"), "{text}");
    let log = std::fs::read_to_string(&path).unwrap();
    assert!(!log.contains("\"direction\":\"write\""), "{log}");
    std::fs::remove_file(path).unwrap();
}

/// With a gear set. The terminal that is closed takes no more of what is said.
#[test]
fn gears_probe_leaves_when_it_is_asked_to_end_and_when_the_terminal_closes() {
    use std::io::Write;

    let trials: Vec<_> = ["-INT", "-TERM", "-HUP"]
        .into_iter()
        .map(|signal| {
            let path = temporary(&format!("probe{signal}"));
            let mut child = coach(&["gears-probe", "trainer", "--log", path.to_str().unwrap()])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap();
            // Steps 1 to 3; the prompt of step 4 stays open.
            child.stdin.as_mut().unwrap().write_all(b"\n\n\n").unwrap();
            (signal, path, child)
        })
        .collect();
    for (signal, path, mut child) in trials {
        let holds = |text: &str| std::fs::read_to_string(&path).is_ok_and(|log| log.contains(text));
        for _ in 0..600 {
            if holds("\"step\":\"4\"") {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        if signal == "-HUP" {
            drop((child.stdout.take(), child.stderr.take()));
        }
        // Kept open: waiting would close it, which is leaving too.
        let _stdin = child.stdin.take();
        let pid = child.id().to_string();
        Command::new("kill").args([signal, &pid]).status().unwrap();
        assert_eq!(child.wait().unwrap().code(), Some(1), "{signal}");
        let log = std::fs::read_to_string(&path).unwrap();
        let after = log.split("\"kind\":\"stop\"").nth(1).unwrap();
        assert!(!after.contains("\"data\":\"042a"), "{signal}: {after}");
        for expected in [
            // At rest. No gear was pedalled yet, so none is told.
            RELEASE,
            "\"all_told\":true",
        ] {
            assert!(after.contains(expected), "{signal}: {expected}: {after}");
        }
        std::fs::remove_file(path).unwrap();
    }
}
