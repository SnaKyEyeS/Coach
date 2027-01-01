//! `coach ride`, run as processes on simulated
//! devices and a fast clock.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs::{self, File};
use std::io::{Read, Write};
use std::os::fd::OwnedFd;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use coach_record::recover::finalise;
use coach_record::store::RideDir;
use rustix::pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt};
use rustix::termios::{LocalModes, Termios, Winsize, tcgetattr, tcsetwinsize};

const LONG_WAIT: Duration = Duration::from_secs(60);

/// A workout of the example plan.
macro_rules! example {
    ($code:literal) => {
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../examples/plans/ronde-van-vlaanderen.json#",
            $code
        )
    };
}
const SS1: &str = example!("SS1");
const OPEN: &str = example!("OPEN");

struct Bench {
    root: tempfile::TempDir,
}

impl Bench {
    fn new() -> Self {
        Self {
            root: tempfile::tempdir().unwrap(),
        }
    }

    fn rides(&self) -> PathBuf {
        self.root.path().join("rides")
    }

    fn log(&self) -> PathBuf {
        self.root.path().join("capture.jsonl")
    }

    /// A command whose rides are those of this bench.
    fn coach(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_coach"));
        command
            .arg("--sim")
            .args(args)
            .arg("--rides-dir")
            .arg(self.rides());
        command
    }

    fn ride(&self, workout: &str, speed: &str) -> Command {
        let mut command = self.coach(&["ride", workout, "--ftp", "190", "--speed", speed]);
        command.arg("--log").arg(self.log());
        command
    }

    fn only_ride(&self) -> PathBuf {
        let rides: Vec<PathBuf> = fs::read_dir(self.rides())
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect();
        assert_eq!(rides.len(), 1, "{rides:?}");
        rides[0].clone()
    }

    /// The trainer was engaged, and the last thing it heard is Reset.
    fn assert_released(&self) {
        let writes: Vec<String> = fs::read_to_string(self.log())
            .unwrap()
            .lines()
            .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
            .filter(|record| record["kind"] == "write")
            .map(|record| record["data"].as_str().unwrap().to_owned())
            .collect();
        assert!(writes.iter().any(|data| data.starts_with("05")));
        // The default release: a level road without wind.
        assert_eq!(writes.last().map(String::as_str), Some("11000000000000"));
    }

    /// Waits until the journal on the disk holds so many seconds ridden.
    fn wait_for_seconds_ridden(&self, seconds: u64) {
        let started = Instant::now();
        loop {
            let reached = fs::read_dir(self.rides())
                .into_iter()
                .flatten()
                .filter_map(|entry| {
                    fs::read_to_string(entry.ok()?.path().join("journal.jsonl")).ok()
                })
                .any(|journal| seconds_ridden(&journal) >= seconds);
            if reached {
                return;
            }
            assert!(started.elapsed() < LONG_WAIT, "the ride does not advance");
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

/// Whether the ride was finished and its FIT file made.
fn is_saved(ride: &Path) -> bool {
    let state = RideDir::open(ride).state();
    state.finished && state.exported
}

/// The name of the workout a ride was of; `None` for a ride without one.
fn workout_of(ride: &Path) -> Option<String> {
    let journal = RideDir::open(ride).read_journal().unwrap();
    journal.header().workout.as_ref().map(|w| w.name.clone())
}

/// How many whole seconds a journal holds of the ride: from the entry with which it begins to
/// the last one there is, without the pauses. Each of them is a record of the FIT file.
///
/// The time of the header is no beginning. After it the ride's files are made safe on the disk,
/// which takes the machine's time, and on a fast clock that is seconds; the samples of that
/// while are in the journal as well, and some from before the header.
fn seconds_ridden(journal: &str) -> u64 {
    let (mut now, mut ridden, mut running_since) = (0, 0, None);
    for line in journal.lines().skip(1) {
        // The last line may be half written.
        let Ok(entry) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        // A sample may be written after something that came later.
        now = entry["t"].as_u64().unwrap().max(now);
        match entry["k"].as_str().unwrap() {
            "start" | "resume" => running_since = Some(now),
            "pause" | "finished" => ridden += running_since.take().map_or(0, |since| now - since),
            _ => {}
        }
    }
    (ridden + running_since.map_or(0, |since| now - since)) / 1000
}

fn journal(ride: &Path) -> String {
    fs::read_to_string(ride.join("journal.jsonl")).unwrap()
}

fn stdout(output: &Output) -> String {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout.clone()).unwrap()
}

fn signal(child: &Child, name: &str) {
    let status = Command::new("kill")
        .args([name, &child.id().to_string()])
        .status()
        .unwrap();
    assert!(status.success());
}

fn fit_records(ride: &Path) -> usize {
    fitparser::from_bytes(&fs::read(ride.join("ride.fit")).unwrap())
        .unwrap()
        .iter()
        .filter(|message| message.kind().to_string() == "record")
        .count()
}

#[test]
fn a_whole_session_is_ridden_listed_and_exported_again() {
    let bench = Bench::new();
    let text = stdout(&bench.ride(example!("ss1"), "2000").output().unwrap());
    for expected in [
        "Sweet spot 3 × 10, 65 min at an FTP of 190 W",
        "SIM Trainer: power",
        "RIDING",
        "matched to the power meter",
        "1:05:00 ridden in 1:05:00",
        "lap  8",
        "ride saved in",
        "trainer released",
    ] {
        assert!(text.contains(expected), "{expected}: {text}");
    }
    let ride = bench.only_ride();
    assert_eq!(fit_records(&ride), 3900);
    bench.assert_released();

    assert!(is_saved(&ride));
    assert_eq!(workout_of(&ride).as_deref(), Some("Sweet spot 3 × 10"));

    // The FIT file can be made again, the same.
    let first = fs::read(ride.join("ride.fit")).unwrap();
    fs::remove_file(ride.join("ride.fit")).unwrap();
    finalise(&RideDir::open(&ride)).unwrap();
    assert_eq!(fs::read(ride.join("ride.fit")).unwrap(), first);
}

#[test]
fn a_workout_from_a_file_with_the_options() {
    let bench = Bench::new();
    let file = bench.root.path().join("event.json");
    fs::write(
        &file,
        r#"{"name":"From intervals","workout_doc":{"steps":[
            {"duration":60,"power":{"value":80,"units":"%ftp"}},
            {"duration":30,"freeride":true}],"ftp":200}}"#,
    )
    .unwrap();
    let output = bench
        .coach(&["ride", file.to_str().unwrap(), "--speed", "40"])
        .args(["--device", "trainer", "--device", "pedals"])
        .args(["--reference", "trainer", "--no-match"])
        .output()
        .unwrap();
    let text = stdout(&output);
    for expected in [
        "From intervals, 1 min at an FTP of 200 W",
        "riding without",
        "the trainer is the reference",
        "1:30 ridden",
    ] {
        assert!(text.contains(expected), "{expected}: {text}");
    }
}

#[test]
fn what_cannot_be_ridden_is_said_plainly() {
    let bench = Bench::new();
    for (args, expected) in [
        (&["ride", SS1][..], "--ftp"),
        (
            &["ride", example!("SS9"), "--ftp", "190"],
            "no workout \"SS9\"",
        ),
        (
            &["ride", SS1, "--ftp", "190", "--device", "pedals"],
            "none of these devices is a trainer",
        ),
        (
            &["ride", SS1, "--ftp", "190", "--reference", "watch"],
            "no connected device",
        ),
        (
            &[
                "ride", SS1, "--ftp", "190", "--device", "kickr", "--wait", "1", "--speed", "100",
            ],
            "\"kickr\" not found",
        ),
    ] {
        let output = bench.coach(args).output().unwrap();
        let error = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(1), "{args:?}: {error}");
        assert!(error.contains(expected), "{args:?}: {error}");
        assert!(!error.contains("panicked"), "{error}");
        assert!(!bench.rides().exists(), "{args:?}");
    }
}

#[test]
fn a_signal_or_a_closed_pipe_saves_the_ride() {
    for ending in ["-INT", "-TERM", "-HUP", "pipe"] {
        let bench = Bench::new();
        let mut child = bench
            .ride(SS1, "60")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut output = child.stdout.take().unwrap();
        bench.wait_for_seconds_ridden(20);
        if ending == "pipe" {
            drop(output);
            child.wait().unwrap();
        } else {
            signal(&child, ending);
            let mut text = String::new();
            output.read_to_string(&mut text).unwrap();
            assert!(child.wait().unwrap().success(), "{ending}: {text}");
            assert!(text.contains("ride saved"), "{ending}: {text}");
        }
        bench.assert_released();
        let ride = bench.only_ride();
        let ridden = seconds_ridden(&journal(&ride));
        assert!(ridden >= 20, "{ending}: {ridden} s");
        assert_eq!(fit_records(&ride) as u64, ridden, "{ending}");
    }
}

#[test]
fn a_killed_ride_is_left_to_be_saved() {
    let bench = Bench::new();
    let mut child = bench
        .ride(SS1, "60")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    bench.wait_for_seconds_ridden(10);
    // Not touched while it is being recorded.
    let ride = bench.only_ride();
    let recorded = RideDir::open(&ride);
    assert!(recorded.is_being_recorded().unwrap());
    bench.wait_for_seconds_ridden(60);
    child.kill().unwrap();
    child.wait().unwrap();

    assert!(!recorded.is_being_recorded().unwrap());
    assert!(!recorded.state().finished);
    let left = journal(&ride);
    let ridden = seconds_ridden(&left);
    assert!(ridden >= 60, "{ridden} s");
    finalise(&recorded).unwrap();
    // Nothing of it is lost: every second is in the file, and the journal has only got its end.
    assert_eq!(fit_records(&ride) as u64, ridden);
    assert!(journal(&ride).starts_with(&left));
}

// ---- In a terminal ----------------------------------------------------------------

/// A pseudo-terminal with the program in it.
struct Terminal {
    keyboard: File,
    screen: Arc<Mutex<Vec<u8>>>,
    /// The program's end, kept open to look at its settings.
    line: OwnedFd,
    before: Termios,
    child: Child,
}

impl Terminal {
    fn run(command: &mut Command) -> Self {
        let master = openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY).unwrap();
        grantpt(&master).unwrap();
        unlockpt(&master).unwrap();
        let path = ptsname(&master, Vec::new()).unwrap();
        let line: OwnedFd = File::options()
            .read(true)
            .write(true)
            .open(path.to_str().unwrap())
            .unwrap()
            .into();
        let size = Winsize {
            ws_row: 40,
            ws_col: 100,
            ws_xpixel: 0,
            ws_ypixel: 0,
        };
        tcsetwinsize(&line, size).unwrap();
        let before = tcgetattr(&line).unwrap();
        let end = || Stdio::from(line.try_clone().unwrap());
        let child = command
            .stdin(end())
            .stdout(end())
            .stderr(end())
            .spawn()
            .unwrap();
        let keyboard = File::from(master);
        let screen = Arc::new(Mutex::new(Vec::new()));
        let (mut output, copy) = (keyboard.try_clone().unwrap(), Arc::clone(&screen));
        std::thread::spawn(move || {
            let mut buffer = [0; 4096];
            while let Ok(count @ 1..) = output.read(&mut buffer) {
                copy.lock().unwrap().extend_from_slice(&buffer[..count]);
            }
        });
        Self {
            keyboard,
            screen,
            line,
            before,
            child,
        }
    }

    fn text(&self) -> String {
        String::from_utf8_lossy(&self.screen.lock().unwrap()).into_owned()
    }

    fn press(&mut self, keys: &[u8]) {
        self.keyboard.write_all(keys).unwrap();
    }

    /// Waits until this has appeared after what was there at `from`; returns
    /// where the text ends now.
    fn wait_for(&self, expected: &str, from: usize) -> usize {
        let started = Instant::now();
        loop {
            let text = self.text();
            if text.get(from..).is_some_and(|new| new.contains(expected)) {
                return text.len();
            }
            assert!(
                started.elapsed() < LONG_WAIT,
                "no \"{expected}\" in: {}",
                text.get(from..).unwrap_or_default()
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn is_raw(&self) -> bool {
        !tcgetattr(&self.line)
            .unwrap()
            .local_modes
            .contains(LocalModes::ICANON)
    }

    /// The thread that copies the screen can be behind a program that has ended:
    /// its last lines are then not on the screen yet. A mark written at the
    /// program's end of the line is read after all of them, so this waits for the
    /// mark and takes it off the screen.
    fn read_to_the_end(&self) {
        const MARK: &[u8] = b"\x1e<all of it was read>\x1e";
        File::from(self.line.try_clone().unwrap())
            .write_all(MARK)
            .unwrap();
        let started = Instant::now();
        loop {
            let is_read = {
                let mut screen = self.screen.lock().unwrap();
                let mark = screen.windows(MARK.len()).position(|part| part == MARK);
                mark.inspect(|&at| screen.truncate(at)).is_some()
            };
            if is_read {
                return;
            }
            assert!(
                started.elapsed() < LONG_WAIT,
                "the screen was not read to its end"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Waits for the end, and checks that the terminal is as it was. All that the
    /// program wrote is on the screen when this returns.
    fn finish(&mut self) -> std::process::ExitStatus {
        let status = self.child.wait().unwrap();
        self.read_to_the_end();
        let after = tcgetattr(&self.line).unwrap();
        assert_eq!(after.local_modes, self.before.local_modes);
        assert_eq!(after.input_modes, self.before.input_modes);
        assert_eq!(after.output_modes, self.before.output_modes);
        assert!(
            self.text().contains("\u{1b}[?25h"),
            "the cursor stays hidden"
        );
        status
    }
}

#[test]
fn keys_control_the_ride() {
    let bench = Bench::new();
    let mut terminal = Terminal::run(&mut bench.ride(SS1, "20"));
    let at = terminal.wait_for("| RIDING", 0);
    assert!(terminal.is_raw());
    terminal.press(b"+");
    let at = terminal.wait_for("intensity 101 %", at);
    terminal.press(b"n");
    let at = terminal.wait_for("step 2/8 Sweet spot 1 of 3", at);
    terminal.press(b" ");
    let at = terminal.wait_for("PAUSED: space to go on", at);
    terminal.press(b" ");
    let at = terminal.wait_for("RIDING", at);
    // Asked, and declined.
    terminal.press(b"q");
    let at = terminal.wait_for("Finish the ride?", at);
    terminal.press(b"x");
    let at = terminal.wait_for("space pause", at);
    terminal.press(b"q");
    let at = terminal.wait_for("Finish the ride?", at);
    terminal.press(b"y");
    terminal.wait_for("ride saved in", at);
    assert!(terminal.finish().success());
    bench.assert_released();
    assert!(bench.only_ride().join("ride.fit").exists());
}

#[test]
fn a_discarded_ride_leaves_no_files() {
    let bench = Bench::new();
    let mut terminal = Terminal::run(&mut bench.ride(SS1, "20"));
    let at = terminal.wait_for("| RIDING", 0);
    terminal.press(b"q");
    let at = terminal.wait_for("Finish the ride?", at);
    terminal.press(b"d");
    terminal.wait_for("no ride saved", at);
    assert!(terminal.finish().success());
    bench.assert_released();
    assert_eq!(fs::read_dir(bench.rides()).unwrap().count(), 0);
}

#[test]
fn the_terminal_is_restored_on_every_way_out() {
    // Once or twice, as a key or a signal: asking again must not cut the release
    // short.
    for ending in ["key", "key twice", "-TERM", "-HUP", "signals"] {
        let bench = Bench::new();
        let mut terminal = Terminal::run(&mut bench.ride(SS1, "20"));
        terminal.wait_for("| RIDING", 0);
        bench.wait_for_seconds_ridden(5);
        match ending {
            "key" => terminal.press(b"\x03"),
            "key twice" => terminal.press(b"\x03\x03"),
            "signals" => {
                signal(&terminal.child, "-TERM");
                signal(&terminal.child, "-INT");
            }
            name => signal(&terminal.child, name),
        }
        let status = terminal.finish();
        assert!(status.success(), "{ending}: {}", terminal.text());
        assert!(terminal.text().contains("ride saved"), "{ending}");
        bench.assert_released();
    }
}

/// The hidden option that provokes it only exists in debug builds.
#[cfg(debug_assertions)]
#[test]
fn a_defect_in_the_display_still_releases_and_saves() {
    let bench = Bench::new();
    let mut command = bench.ride(SS1, "20");
    let mut terminal = Terminal::run(command.args(["--panic-after", "10"]));
    let status = terminal.finish();
    let text = terminal.text();
    assert_eq!(status.code(), Some(1), "{text}");
    for expected in [
        // Printed once the terminal was restored: in raw mode the line would not
        // return to its start.
        "asked for by a test\r\n",
        "trainer released (level-road)",
        "ride saved in",
        "a defect in the program",
    ] {
        assert!(text.contains(expected), "{expected}: {text}");
    }
    bench.assert_released();
    assert!(fit_records(&bench.only_ride()) >= 9);
}

#[test]
fn the_way_of_releasing_can_be_chosen() {
    let bench = Bench::new();
    let args = ["--release", "reset,level-road"];
    let text = stdout(&bench.ride(OPEN, "2000").args(args).output().unwrap());
    assert!(text.contains("trainer released (reset)"), "{text}");
    let output = bench
        .ride(OPEN, "2000")
        .args(["--release", "kick"])
        .output()
        .unwrap();
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(error.contains("not one of level-road, stop"), "{error}");
}

// ---- Rides without a workout -------------------------------------------------------

/// The control-point writes of a capture that set something, by op code.
fn writes_of(bench: &Bench, op_code: &str) -> Vec<String> {
    fs::read_to_string(bench.log())
        .unwrap()
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .filter(|record| record["kind"] == "write")
        .map(|record| record["data"].as_str().unwrap().to_owned())
        .filter(|data| data.starts_with(op_code))
        .collect()
}

fn free_ride(bench: &Bench, args: &[&str]) -> String {
    let mut command = bench.coach(&["ride", "--ftp", "190", "--seconds", "120", "--speed", "60"]);
    command.arg("--no-gears");
    let log = bench.log();
    stdout(&command.args(args).arg("--log").arg(log).output().unwrap())
}

#[test]
fn free_slope_level_and_course_rides() {
    // Without gears the road is told as it is.
    // Gradient in hundredths, little-endian, after the wind; rolling resistance
    // and wind resistance after it.
    for (args, op_code, held, expected) in [
        (
            &["--free"][..],
            "11",
            "11000000002827",
            "free ride, slope 0 %",
        ),
        (
            // Behind a wheel: 0.65 of the wind.
            &["--free", "--shelter", "0:0.35"],
            "11",
            "11000000002819",
            "free ride, slope 0 %",
        ),
        (
            &["--slope", "6"],
            "11",
            "11000058022827",
            "resistance 6.0 %",
        ),
        (&["--level", "50"], "04", "0464", "resistance level 50 %"),
        (
            &["--course", "200:0,3000:4"],
            "11",
            "11000090012827",
            "along 3.2 km with 120 m of climbing",
        ),
    ] {
        let bench = Bench::new();
        let text = free_ride(&bench, args);
        for expected in [expected, "ride saved in", "trainer released (level-road)"] {
            assert!(text.contains(expected), "{expected}: {text}");
        }
        let writes = writes_of(&bench, op_code);
        assert!(
            writes.iter().any(|data| data == held),
            "{args:?}: {writes:?}"
        );
        // Freed at the end, whatever it held.
        let all = writes_of(&bench, "");
        assert_eq!(all.last().map(String::as_str), Some("11000000000000"));
        assert!(fit_records(&bench.only_ride()) >= 119);
        assert_eq!(workout_of(&bench.only_ride()), None);
    }
}

#[test]
fn a_workout_along_a_course_stays_a_workout() {
    let bench = Bench::new();
    let args = ["--course", "20000:6", "--seconds", "120"];
    let text = stdout(&bench.ride(SS1, "60").args(args).output().unwrap());
    assert!(text.contains("along 20.0 km"), "{text}");
    assert!(text.contains("matched to the power meter"), "{text}");
    // The only roads it hears of are those of a release.
    let roads = writes_of(&bench, "11");
    assert!(
        roads.iter().all(|data| data == "11000000000000"),
        "{roads:?}"
    );
    bench.assert_released();
}

#[test]
fn what_to_ride_has_to_be_clear() {
    let bench = Bench::new();
    for (args, expected) in [
        (&["ride", "--ftp", "190"][..], "say what to ride"),
        (&["ride", SS1], "--ftp"),
        (&["ride", SS1, "--free"], "cannot be used with"),
        (
            &["ride", "--slope", "2", "--level", "3"],
            "cannot be used with",
        ),
        (&["ride", "--course", "5"], "LENGTH:GRADIENT"),
        (
            &["ride", "--free", "--ftp", "190", "--carry-on"],
            "nothing to carry on",
        ),
    ] {
        let output = bench.coach(args).output().unwrap();
        let error = String::from_utf8_lossy(&output.stderr);
        assert!(!output.status.success(), "{args:?}");
        assert!(error.contains(expected), "{args:?}: {error}");
    }
}

#[test]
fn a_killed_ride_is_carried_on() {
    let bench = Bench::new();
    let mut child = bench
        .ride(SS1, "60")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    bench.wait_for_seconds_ridden(60);
    child.kill().unwrap();
    child.wait().unwrap();

    // Not with something else.
    let other = bench.ride(OPEN, "60").arg("--carry-on").output().unwrap();
    let error = String::from_utf8_lossy(&other.stderr);
    assert!(error.contains("another workout"), "{error}");
    assert!(!RideDir::open(bench.only_ride()).state().finished);

    let args = ["--carry-on", "--seconds", "120"];
    let output = bench
        .ride(SS1, "200")
        .args(args)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let text = stdout(&output);
    assert!(text.contains("carrying on"), "{text}");
    let ride = bench.only_ride();
    assert!((119..125).contains(&fit_records(&ride)), "{text}");
    assert!(is_saved(&ride));
    bench.assert_released();
}
