//! Lines that the real host has sent, for whoever draws the interface without a host:
//! `godot/ui/dev/fixtures/recorded/*.jsonl`. Made again with
//!
//! ```text
//! COACH_WRITE_RECORDINGS=1 cargo test -p coach-host --test record
//! ```
//!
//! A host on simulated devices is driven through a script of commands, in simulated time,
//! and what it says to a client is written down as it is. Each file is a scene:
//!
//! - the first line says what it is: `{"scene": "ride", "after": "start", "about": "..."}`.
//!   Its states begin where the scene `after` ends; without one, at nothing;
//! - each other line is `{"at_ms": 1200, "line": ...}` with a message of the host
//!   ([`FromHost`]), or `{"at_ms": 1200, "sent": ...}` with a command that was sent. The
//!   time counts from the beginning of the scene.
//!
//! Of `live_ride`, which comes five times a second, one a second is kept.
//!
//! Made twice from the same sources, the files are the same byte for byte. The clock is
//! fixed and identifiers are counted. The threads of the host are not in step, though: what
//! it says at one instant of the simulated time comes in one order and grouping or another,
//! and with or without a state that is replaced at once. So a recording has not the messages
//! as they came but, for each instant, what the host had said when it was over: see
//! [`ByInstant`], and [`Settled`] for what is of one computer or build.
//!
//! Without the variable, every line of the files is held to the types of now: one that is
//! older than a change of the protocol is found here, and not as a dash on a screen.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use coach_app_core::command::Command;
use coach_app_core::prepare::{Place, RideChoice};
use coach_app_core::ride::RideAction;
use coach_app_core::wire::AreaState;
use coach_app_core::{App, DataDir, DeviceSource, IdSource, Options, counted_ids};
use coach_core::race::presets::Temper;
use coach_core::workout::{Step, Target, Workout};
use coach_devices::transport::sim::SimTransport;
use coach_host::BUILD;
use coach_host::host::{Host, HostOptions};
use coach_host::place::RuntimeDir;
use coach_host::protocol::{FromHost, ToHost};
use common::hello;
use jiff::Zoned;
use jiff::civil::date;
use serde_json::{Value, json};
use tempfile::TempDir;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;
use tokio::net::unix::OwnedWriteHalf;
use tokio::sync::{oneshot, watch};
use tokio::time::Instant;

const REPOSITORY: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
/// Where the rider of the recordings keeps his things.
const HOME: &str = "/home/rider/.local/share/coach";
/// How often the live state is kept.
const LIVE_EVERY: Duration = Duration::from_secs(1);

fn directory() -> PathBuf {
    Path::new(REPOSITORY).join("godot/ui/dev/fixtures/recorded")
}

/// Something said, by either side.
#[derive(Clone)]
struct Said {
    at: Instant,
    /// "line" or "sent".
    by: &'static str,
    what: Value,
}

/// A host in this process with a client that writes down what it hears.
struct Recorder {
    root: TempDir,
    said: Arc<Mutex<Vec<Said>>>,
    heard: watch::Receiver<usize>,
    writer: OwnedWriteHalf,
    last_id: u64,
    /// Ends the host.
    stop: Option<oneshot::Sender<()>>,
    app: App,
    /// The instant from which on the present scene is.
    begin: Instant,
    /// What the scenes are made of.
    told: ByInstant,
}

impl Recorder {
    async fn new(root: TempDir, ids: IdSource) -> Self {
        let zone = jiff::tz::TimeZone::fixed(jiff::tz::offset(1));
        let start: Zoned = date(2026, 12, 22).at(17, 30, 0, 0).to_zoned(zone).unwrap();
        let origin = Instant::now();
        let clock = move || {
            let passed = Instant::now().saturating_duration_since(origin);
            start.checked_add(passed).unwrap()
        };
        let options = Options {
            clock: Arc::new(clock),
            ids,
            worlds: Some(Path::new(REPOSITORY).join("godot/world/worlds")),
            ..Options::new(
                DataDir::at(root.path().join("data")),
                DeviceSource::Other(Arc::new(SimTransport::new(3))),
            )
        };
        let runtime = RuntimeDir::at(root.path().join("run"));
        let options = HostOptions {
            // Hours pass at once: nobody has to say that he is still there.
            client_silence: Duration::from_secs(24 * 3600),
            ..HostOptions::new(options, runtime)
        };
        let host = Host::start(options).await.unwrap();
        let address = host.address().clone();
        // Measured beside everything else, and in real time as long as the disk takes.
        let mut system = host.app().system();
        let measured = system.until(|system| system.data_size_bytes.is_some());
        assert!(measured.await.is_some(), "the data was not measured");
        let app = host.app().clone();
        let (stop, stopped) = oneshot::channel::<()>();
        tokio::spawn(host.run(async {
            let _ = stopped.await;
        }));

        let stream = UnixStream::connect(&address.socket).await.unwrap();
        let (reader, writer) = stream.into_split();
        let said = Arc::new(Mutex::new(Vec::new()));
        let (tell, heard) = watch::channel(0);
        let (noted, settled) = (Arc::clone(&said), Settled::of(root.path()));
        tokio::spawn(async move {
            let mut lines = BufReader::new(reader).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let mut what: Value = serde_json::from_str(&settled.hide(&line)).unwrap();
                if what != "alive" {
                    settled.settle(&mut what);
                    let at = Instant::now();
                    noted.lock().unwrap().push(Said {
                        at,
                        by: "line",
                        what,
                    });
                    tell.send_modify(|count| *count += 1);
                }
            }
        });
        let mut recorder = Self {
            root,
            said,
            heard,
            writer,
            last_id: 0,
            stop: Some(stop),
            app,
            begin: Instant::now(),
            told: ByInstant::default(),
        };
        recorder.say(&hello(&address)).await;
        let everything = ToHost::Subscribe {
            areas: None,
            services: Vec::new(),
        };
        recorder.say(&everything).await;
        recorder
    }

    async fn say(&mut self, message: &ToHost) {
        let line = serde_json::to_string(message).unwrap() + "\n";
        self.writer.write_all(line.as_bytes()).await.unwrap();
    }

    /// Has a command carried out.
    async fn send(&mut self, command: Command) {
        let what = serde_json::to_value(&command).unwrap();
        self.last_id += 1;
        let (id, from) = (self.last_id, self.said.lock().unwrap().len());
        let sent = Said {
            at: Instant::now(),
            by: "sent",
            what: what.clone(),
        };
        self.said.lock().unwrap().push(sent);
        self.say(&ToHost::Command { id, command: what }).await;
        let answered = self
            .until(from, |line| {
                let is_it = |kind: &str| line[kind]["id"] == json!(id);
                (is_it("answer") || is_it("failure")).then(|| line.clone())
            })
            .await;
        assert!(answered.get("answer").is_some(), "{command:?}: {answered}");
    }

    /// The first line from `from` on in which something is found.
    async fn until<T>(&mut self, from: usize, look: impl Fn(&Value) -> Option<T>) -> T {
        let mut next = from;
        let limit = Instant::now() + Duration::from_secs(2 * 3600);
        loop {
            {
                let said = self.said.lock().unwrap();
                while next < said.len() {
                    let this = &said[next];
                    next += 1;
                    if this.by == "line"
                        && let Some(found) = look(&this.what)
                    {
                        return found;
                    }
                }
            }
            let more = tokio::time::timeout_at(limit, self.heard.changed()).await;
            more.expect("it does not come").unwrap();
        }
    }

    /// Waits until a state has what is looked for, the present one or one to come.
    async fn state(&mut self, area: &str, is_wanted: impl Fn(&Value) -> bool) {
        let from = {
            let said = self.said.lock().unwrap();
            let has = |said: &Said| said.by == "line" && in_line(&said.what, area).is_some();
            said.iter().rposition(has).unwrap_or(0)
        };
        self.until(from, |line| {
            in_line(line, area)
                .filter(|state| is_wanted(state))
                .map(|_| ())
        })
        .await;
    }

    /// Waits until so much was ridden.
    async fn ridden(&mut self, seconds: f64) {
        self.state("live_ride", |live| {
            live["ride"]["elapsed"]["s"]
                .as_f64()
                .is_some_and(|s| s >= seconds)
        })
        .await;
    }

    /// What follows is the next scene; what was said since the last one is no part of any.
    /// The states as they are now are its beginning.
    async fn begin(&mut self) {
        self.begin = over().await;
        // Nothing of before is taken together with what comes.
        self.told.up_to(self.begin, &self.said.lock().unwrap());
    }

    /// Writes down what was said since [`begin`](Self::begin). `after` names the scene
    /// that has the states from before; what changed between the two comes first.
    async fn end(
        &mut self,
        scene: &str,
        after: Option<&str>,
        about: &str,
        recorded: &mut Vec<Scene>,
    ) {
        let end = over().await;
        self.told.up_to(end, &self.said.lock().unwrap());
        let said = &self.told.said;
        let since = after.map(|after| {
            let earlier = recorded.iter().find(|scene| scene.name == after);
            earlier.expect("no such scene").end
        });
        let mut lines = vec![json!({"scene": scene, "after": after, "about": about})];
        // Everything that has changed since, once, as it was when the scene began.
        let mut before: Vec<(String, Value)> = Vec::new();
        let since = said
            .iter()
            .filter(|said| since.is_none_or(|since| said.at >= since))
            .filter(|said| after.is_some() && said.by == "line" && said.at < self.begin);
        for line in since {
            for state in line.what["states"].as_array().into_iter().flatten() {
                let area = area_of(state);
                before.retain(|(known, _)| *known != area);
                before.push((area, state.clone()));
            }
        }
        if !before.is_empty() {
            let states: Vec<Value> = before.into_iter().map(|(_, state)| state).collect();
            lines.push(json!({"at_ms": 0, "line": {"states": states}}));
        }
        let within = |said: &&Said| said.at >= self.begin && said.at < end;
        let scene_lines: Vec<&Said> = said.iter().filter(within).collect();
        let start = scene_lines.first().map_or(self.begin, |said| said.at);
        let mut live_at: Option<Instant> = None;
        for (index, this) in scene_lines.iter().enumerate() {
            let mut what = this.what.clone();
            let is_last = index + 1 == scene_lines.len();
            // The rule: every line written is a state the host sent, whole. States may be left
            // out, but a message that tells more than what moves all the time keeps all.
            if let Some(states) = what.get_mut("states").and_then(Value::as_array_mut)
                && states.iter().any(|state| is_fast(&area_of(state)))
                && !is_last
            {
                let is_thinned = |area: &str| is_fast(area) || area == "readings";
                let is_alone = states.iter().all(|state| is_thinned(&area_of(state)));
                if is_alone && live_at.is_some_and(|at| this.at - at < LIVE_EVERY) {
                    states.retain(|state| !is_fast(&area_of(state)));
                    if states.is_empty() {
                        continue;
                    }
                } else {
                    live_at = Some(this.at);
                }
            }
            let at_ms = (this.at - start).as_millis() as u64;
            lines.push(json!({"at_ms": at_ms, this.by: what}));
        }
        recorded.push(Scene {
            name: scene.to_owned(),
            lines,
            end,
        });
    }

    /// The data as another run finds it if this one dies now: with every entry that the ride
    /// has handed to its journal. They are written in real time, which the simulated one runs
    /// ahead of: it stands while they are waited for.
    async fn crash(mut self) -> TempDir {
        let started = std::time::Instant::now();
        while !self.app.is_ride_written() {
            let waited = started.elapsed();
            assert!(waited < Duration::from_secs(60), "the journal is behind");
            std::thread::sleep(Duration::from_millis(1));
        }
        let after = tempfile::tempdir().unwrap();
        copy(&self.root.path().join("data"), &after.path().join("data"));
        let _ = self.stop.take().unwrap().send(());
        self.until(0, |line| line.get("bye").map(|_| ())).await;
        after
    }
}

/// What is said within this of the first of it is said at one instant. The devices speak
/// every quarter of a second, and what another thread has published is heard within some
/// milliseconds of the simulated time.
const AT_ONCE: Duration = Duration::from_millis(100);

/// Waits until the host has said all of the present instant, and gives the next. The clock
/// of a test moves when nothing is left to do; a word between threads can be on its way
/// then, so it is moved in small steps.
async fn over() -> Instant {
    for _ in 0..20 {
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    Instant::now()
}

/// What was said, as it is the same in every run: for each instant the commands sent, then
/// one message with the last state of each area that has changed, then the rest.
#[derive(Default)]
struct ByInstant {
    said: Vec<Said>,
    /// How much of what was said is in it.
    taken: usize,
    /// Of each area what was last written, and how often that was.
    written: BTreeMap<String, (Value, u64)>,
}

impl ByInstant {
    /// Takes in what was said before `end`, an instant that is [`over`].
    fn up_to(&mut self, end: Instant, said: &[Said]) {
        let new = &said[self.taken..];
        let new = &new[..new.partition_point(|said| said.at < end)];
        self.taken += new.len();
        let mut rest = new;
        while let Some(first) = rest.first() {
            let (instant, later) =
                rest.split_at(rest.partition_point(|said| said.at < first.at + AT_ONCE));
            self.take(instant);
            rest = later;
        }
    }

    fn take(&mut self, instant: &[Said]) {
        let mut states: BTreeMap<String, Value> = BTreeMap::new();
        let mut rest = Vec::new();
        let at = instant[0].at;
        for this in instant {
            let this = Said { at, ..this.clone() };
            match this.what.get("states").and_then(Value::as_array) {
                Some(said) => {
                    for state in said {
                        states.insert(area_of(state), state.clone());
                    }
                }
                None if this.by == "line" => rest.push(this),
                None => self.said.push(this),
            }
        }
        let mut changed = Vec::new();
        for (area, mut state) in states {
            let (content, count) = self.written.entry(area).or_default();
            if *content != state["state"] {
                content.clone_from(&state["state"]);
                *count += 1;
                // The host counts also the states that no client came to see, and how
                // many those are is up to the threads.
                state["revision"] = json!(count);
                changed.push(state);
            }
        }
        if !changed.is_empty() {
            self.said.push(Said {
                at,
                by: "line",
                what: json!({"states": changed}),
            });
        }
        self.said.extend(rest);
    }
}

/// A scene as it is written.
struct Scene {
    name: String,
    lines: Vec<Value>,
    /// The instant before which it ends.
    end: Instant,
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let to = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy(&entry.path(), &to);
        } else if !["host.lock"].contains(&&*entry.file_name().to_string_lossy()) {
            std::fs::copy(entry.path(), to).unwrap();
        }
    }
}

/// What is of this computer or of this build, and so no part of a recording.
struct Settled {
    /// What is written in place of a text.
    texts: Vec<(String, &'static str)>,
}

impl Settled {
    fn of(root: &Path) -> Self {
        let text = |path: &Path| path.display().to_string();
        let repository = Path::new(REPOSITORY);
        let worlds = "/usr/share/coach/worlds";
        Self {
            texts: vec![
                (text(&root.join("data")), HOME),
                (text(root), "/home/rider"),
                (text(&repository.join("godot/world/worlds")), worlds),
                // A digest of the sources: it would change with every change of code.
                (format!("\"{BUILD}\""), "\"recorded\""),
            ],
        }
    }

    fn hide(&self, line: &str) -> String {
        let mut line = line.to_owned();
        for (here, there) in &self.texts {
            line = line.replace(here, there);
        }
        line
    }

    /// Rounds the one figure that depends on the computer.
    fn settle(&self, what: &mut Value) {
        let Some(states) = what.get_mut("states").and_then(Value::as_array_mut) else {
            return;
        };
        for state in states {
            // Some bytes of the data are as long as this computer makes them: the number
            // of the process, the path of the temporary directory, the fraction of a
            // second of the real time. Three figures of the size are left as they are.
            if let Some(size) = state["state"]["system"]["data_size_bytes"].as_u64() {
                let unit = 10_u64.pow(size.max(100).ilog10() - 2);
                state["state"]["system"]["data_size_bytes"] =
                    json!((size + unit / 2) / unit * unit);
            }
        }
    }
}

fn area_of(state: &Value) -> String {
    let state = state["state"].as_object().unwrap();
    state.keys().next().unwrap().clone()
}

/// Whether an area changes several times a second.
fn is_fast(area: &str) -> bool {
    ["live_ride", "race_field"].contains(&area)
}

/// The state of an area in a line, if it has one.
fn in_line<'a>(line: &'a Value, area: &str) -> Option<&'a Value> {
    let mut states = line["states"].as_array()?.iter();
    states.find_map(|state| state["state"].get(area))
}

fn is(value: &Value, text: &str) -> bool {
    value == text
}

/// The script. What the rider would press, and what is worth a picture.
async fn record() -> Vec<Scene> {
    let mut scenes = Vec::new();
    // One source for both hosts: the second goes on with the data of the first.
    let ids = counted_ids();
    let first = tempfile::tempdir().unwrap();
    let mut host = Recorder::new(first, Arc::clone(&ids)).await;

    // The first run: nothing there yet.
    host.state("system", |_| true).await;
    host.end(
        "empty",
        None,
        "The first run, before anything is known.",
        &mut scenes,
    )
    .await;

    host.send(Command::FillWithDemo).await;
    let is_connected = |devices: &Value| {
        let known = devices["remembered"].as_array().unwrap();
        known.len() == 3
            && known
                .iter()
                .all(|card| is(&card["connection"], "connected"))
    };
    host.send(Command::SearchDevices).await;
    host.state("devices", is_connected).await;
    host.send(Command::StopSearch).await;
    host.begin().await;
    tokio::time::sleep(Duration::from_secs(3)).await;
    host.end(
        "home",
        Some("empty"),
        "A plan under way, rides, three devices.",
        &mut scenes,
    )
    .await;

    // The session of today with a workout, before it is ridden. (The demo's second plan
    // puts one without a workout on the same day, and its nearer goal puts that first.)
    let next = {
        let said = host.said.lock().unwrap();
        let mut homes = said
            .iter()
            .rev()
            .filter_map(|said| in_line(&said.what, "home"));
        let home = homes.next().unwrap();
        let sessions = home["today"]["sessions"].as_array().unwrap();
        let has_workout = |session: &&Value| !session["blocks"].as_array().unwrap().is_empty();
        sessions.iter().find(has_workout).unwrap()["id"].clone()
    };
    let ride: RideChoice = serde_json::from_value(json!({"session": next})).unwrap();
    host.begin().await;
    host.send(Command::Choose { ride, place: None }).await;
    host.state("preparation", |state| state["can_start"] == true)
        .await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    host.end(
        "start",
        Some("home"),
        "Today's session is chosen and can start.",
        &mut scenes,
    )
    .await;

    host.send(Command::StartRide).await;
    host.ridden(17.0 * 60.0).await;
    host.begin().await;
    host.ridden(17.0 * 60.0 + 20.0).await;
    host.end(
        "ride",
        Some("start"),
        "In the first effort of three, 17 min in.",
        &mut scenes,
    )
    .await;

    let act = |action| Command::Act { action };
    host.begin().await;
    host.send(act(RideAction::Pause)).await;
    tokio::time::sleep(Duration::from_secs(5)).await;
    host.send(act(RideAction::Resume)).await;
    host.ridden(17.0 * 60.0 + 25.0).await;
    host.end(
        "pause",
        Some("ride"),
        "Paused for some seconds, and on.",
        &mut scenes,
    )
    .await;

    // A minute more, on to the next step, and back.
    host.begin().await;
    for action in [
        RideAction::ExtendStep(60),
        RideAction::SkipStep,
        RideAction::Back,
    ] {
        host.send(act(action)).await;
        tokio::time::sleep(Duration::from_secs(3)).await;
    }
    let about = "A minute is added to the step, the next one begun, and gone back from.";
    host.end("steps", Some("pause"), about, &mut scenes).await;

    host.begin().await;
    host.send(act(RideAction::Save)).await;
    host.state("ride", |stage| stage.get("over").is_some())
        .await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    host.end(
        "saved",
        Some("steps"),
        "The ride is ended early and saved.",
        &mut scenes,
    )
    .await;
    host.send(Command::LeaveRide).await;

    // A free ride in a world, on its first climb.
    let place = Place::World("holloway".to_owned());
    host.send(Command::Choose {
        ride: RideChoice::Free,
        place: None,
    })
    .await;
    host.send(Command::ChoosePlace { place }).await;
    host.state("preparation", |state| state["can_start"] == true)
        .await;
    host.send(Command::StartRide).await;
    host.state("live_ride", |live| {
        live["ride"]["lap_distance_m"]
            .as_f64()
            .is_some_and(|metres| metres > 1200.0)
    })
    .await;
    host.begin().await;
    tokio::time::sleep(Duration::from_secs(20)).await;
    host.end(
        "world",
        Some("saved"),
        "A free ride in the Holloway, on a climb.",
        &mut scenes,
    )
    .await;
    host.send(act(RideAction::Discard)).await;
    host.state("ride", |stage| stage.get("over").is_some())
        .await;
    host.send(Command::LeaveRide).await;

    // A race there before it is ridden, until it is known how long it takes; then an attack is
    // put elsewhere.
    host.begin().await;
    let ride = RideChoice::Race;
    host.send(Command::Choose { ride, place: None }).await;
    let is_timed = |setup: &Value| setup["race"]["duration"].is_object();
    host.state("race_setup", is_timed).await;
    let anna = {
        let said = host.said.lock().unwrap();
        let mut setups = said
            .iter()
            .rev()
            .filter_map(|said| in_line(&said.what, "race_setup"));
        let id = &setups.next().unwrap()["race"]["bots"][0]["id"];
        id.as_str().unwrap().to_owned()
    };
    host.send(Command::AddRaceAttack {
        bot_id: anna,
        at_m: Some(8200.0),
    })
    .await;
    host.state("race_setup", is_timed).await;
    host.end(
        "race",
        Some("saved"),
        "A race of two laps in the Holloway before it is ridden, and one more attack.",
        &mut scenes,
    )
    .await;

    // One that is ridden, on the flat road: somebody attacks, the rider pauses, and later comes
    // to the finish and rides on.
    let place = Place::Numbers;
    host.send(Command::ChoosePlace { place }).await;
    host.send(Command::ChooseRaceTemper {
        temper: Temper::Lively,
    })
    .await;
    host.send(Command::SetRaceLaps { laps: 1 }).await;
    host.state("preparation", |state| state["can_start"] == true)
        .await;
    host.send(Command::StartRide).await;
    let race = |live: &Value| live["ride"]["race"].clone();
    host.state("live_ride", |live| race(live)["news"]["kind"] == "attack")
        .await;
    host.begin().await;
    tokio::time::sleep(Duration::from_secs(20)).await;
    host.send(act(RideAction::Pause)).await;
    tokio::time::sleep(Duration::from_secs(4)).await;
    host.send(act(RideAction::Resume)).await;
    tokio::time::sleep(Duration::from_secs(10)).await;
    host.end(
        "race_ride",
        Some("race"),
        "A race on the flat road: somebody attacks; a pause of the rider, and on.",
        &mut scenes,
    )
    .await;
    let is_near = |live: &Value| {
        let left = race(live)["left_m"].as_f64();
        left.is_some_and(|left| left < 150.0)
    };
    host.state("live_ride", is_near).await;
    host.begin().await;
    host.state("ride_race", |state| state["race"]["stage"] == "over")
        .await;
    tokio::time::sleep(Duration::from_secs(5)).await;
    host.end(
        "race_finish",
        Some("race_ride"),
        "The last metres of it, the finish of everybody, and the ride goes on.",
        &mut scenes,
    )
    .await;
    host.begin().await;
    host.send(act(RideAction::Save)).await;
    host.state("ride", |stage| stage.get("over").is_some())
        .await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    host.end(
        "race_saved",
        Some("race_finish"),
        "The race is saved and looked at.",
        &mut scenes,
    )
    .await;
    host.send(Command::LeaveRide).await;

    // Short intervals, from before the first set into it.
    let step = |seconds, percent, cue: &str| {
        Step::new(Duration::from_secs(seconds), Target::percent(percent)).with_cue(cue)
    };
    let set = [step(30, 130.0, "Sprint"), step(30, 50.0, "Easy")];
    let sprints = Workout::new("Sprints 2 × 8")
        .step(step(900, 60.0, "Warm-up"))
        .repeat(8, &set)
        .step(step(600, 60.0, "Easy"))
        .repeat(8, &set)
        .step(step(600, 50.0, "Cool-down"));
    let ride = RideChoice::Given(Box::new(sprints));
    host.send(Command::ChoosePlace {
        place: Place::Numbers,
    })
    .await;
    host.send(Command::Choose { ride, place: None }).await;
    host.state("preparation", |state| state["can_start"] == true)
        .await;
    host.send(Command::StartRide).await;
    host.ridden(14.0 * 60.0 + 20.0).await;
    host.begin().await;
    host.ridden(15.0 * 60.0 + 40.0).await;
    let about = "From shortly before a set of eight short sprints into its second step.";
    host.end("short_steps", Some("saved"), about, &mut scenes)
        .await;

    // It dies there, and is started again.
    let after = host.crash().await;
    let mut host = Recorder::new(after, ids).await;
    host.state("launch", |launch| {
        launch["is_ready"] == true && launch["unfinished"][0]["carrying_on"]["missing"] == json!([])
    })
    .await;
    host.end(
        "interrupted",
        None,
        "The next start after the app died in a ride.",
        &mut scenes,
    )
    .await;
    let _ = host.stop.take().unwrap().send(());
    scenes
}

/// Writes each scene to its file in `directory`, which has nothing else afterwards.
fn write(scenes: Vec<Scene>, directory: &Path) {
    let _ = std::fs::remove_dir_all(directory);
    std::fs::create_dir_all(directory).unwrap();
    for mut scene in scenes {
        // Which crates are built decides whether a value keeps the order it was made in.
        scene.lines.iter_mut().for_each(Value::sort_all_objects);
        let lines: Vec<String> = scene.lines.iter().map(Value::to_string).collect();
        let path = directory.join(format!("{}.jsonl", scene.name));
        std::fs::write(path, lines.join("\n") + "\n").unwrap();
    }
}

/// The files of a directory, by name.
fn files(directory: &Path) -> BTreeMap<String, String> {
    let files = std::fs::read_dir(directory).unwrap();
    files
        .map(|file| {
            let file = file.unwrap();
            let name = file.file_name().to_string_lossy().into_owned();
            (name, std::fs::read_to_string(file.path()).unwrap())
        })
        .collect()
}

/// Else every regeneration changes files that no change of code has touched.
#[tokio::test(start_paused = true)]
async fn two_recordings_are_the_same_bytes() {
    let folder = tempfile::tempdir().unwrap();
    let (one, two) = (folder.path().join("one"), folder.path().join("two"));
    write(record().await, &one);
    write(record().await, &two);
    let (one, two) = (files(&one), files(&two));
    assert!(one.keys().eq(two.keys()));
    for (name, text) in &one {
        let mut lines = text.lines().zip(two[name].lines()).enumerate();
        if let Some((at, (first, second))) = lines.find(|(_, (a, b))| a != b) {
            panic!("{name}, line {}:\n{first}\n{second}", at + 1);
        }
        assert!(*text == two[name], "{name}: one is longer");
    }
}

/// Whether two messages say the same. A fraction may differ in its last places, which the
/// maths libraries of two systems do.
fn says_the_same(kept: &Value, now: &Value) -> bool {
    match (kept, now) {
        (Value::Number(a), Value::Number(b)) if a.is_f64() && b.is_f64() => {
            let (a, b) = (a.as_f64().unwrap(), b.as_f64().unwrap());
            (a - b).abs() <= 1e-6 * a.abs()
        }
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| says_the_same(a, b))
        }
        (Value::Object(a), Value::Object(b)) => {
            a.len() == b.len()
                && a.iter()
                    .all(|(name, a)| b.get(name).is_some_and(|b| says_the_same(a, b)))
        }
        _ => kept == now,
    }
}

/// Holds the files that are kept to those of a recording made now.
fn hold_to(now: &Path) {
    const AGAIN: &str = "make it again with `COACH_WRITE_RECORDINGS=1 cargo test -p coach-host \
                         --test record` and look at the difference";
    let (kept, now) = (files(&directory()), files(now));
    assert!(
        kept.keys().eq(now.keys()),
        "other scenes than are kept: {AGAIN}"
    );
    for (name, text) in &kept {
        let (kept, now): (Vec<&str>, Vec<&str>) =
            (text.lines().collect(), now[name].lines().collect());
        let read = |line: &str| serde_json::from_str::<Value>(line).unwrap();
        for (at, (kept, now)) in kept.iter().zip(&now).enumerate() {
            assert!(
                says_the_same(&read(kept), &read(now)),
                "{name}, line {}: what the host says has changed, {AGAIN}\n{kept}\n{now}",
                at + 1
            );
        }
        assert_eq!(kept.len(), now.len(), "{name}: lines, {AGAIN}");
    }
}

#[tokio::test(start_paused = true)]
async fn the_recordings_are_what_the_host_says() {
    let is_writing = std::env::var_os("COACH_WRITE_RECORDINGS").is_some();
    if is_writing {
        write(record().await, &directory());
    }
    let mut names = BTreeSet::new();
    let mut areas = BTreeSet::new();
    let files = std::fs::read_dir(directory()).unwrap();
    let mut paths: Vec<_> = files.map(|file| file.unwrap().path()).collect();
    paths.retain(|path| {
        path.extension()
            .is_some_and(|extension| extension == "jsonl")
    });
    for path in &paths {
        let name = path.file_stem().unwrap().to_str().unwrap().to_owned();
        let text = std::fs::read_to_string(path).unwrap();
        for home in ["/tmp/", "/nix/", REPOSITORY] {
            assert!(
                !text.contains(home),
                "{name} names a directory of this computer: {home}"
            );
        }
        let mut lines = text
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap());
        let head = lines.next().unwrap();
        assert_eq!(head["scene"], json!(name));
        let mut last = 0;
        for line in lines {
            let at = line["at_ms"].as_u64().unwrap();
            assert!(at >= last, "{name}: time goes back");
            last = at;
            if let Some(sent) = line.get("sent") {
                let read = serde_json::from_value::<Command>(sent.clone());
                read.unwrap_or_else(|error| panic!("{name}: {error}: {sent}"));
                continue;
            }
            let said = &line["line"];
            let read: FromHost = serde_json::from_value(said.clone())
                .unwrap_or_else(|error| panic!("{name} at {at}: {error}: record it again"));
            // Through text, as it went.
            let written = serde_json::to_string(&read).unwrap();
            let written: Value = serde_json::from_str(&written).unwrap();
            assert!(
                written == *said,
                "{name} at {at}: the types have changed: record it again"
            );
            if let FromHost::States(states) = read {
                let area = |state: &AreaState| format!("{:?}", state.area());
                areas.extend(states.iter().map(|snapshot| area(&snapshot.state)));
            }
        }
        names.insert(name);
    }
    for path in &paths {
        let text = std::fs::read_to_string(path).unwrap();
        let head: Value = serde_json::from_str(text.lines().next().unwrap()).unwrap();
        if let Some(after) = head["after"].as_str() {
            assert!(names.contains(after), "{after} is missing");
        }
    }
    assert_eq!(names.len(), 14, "{names:?}");
    assert_eq!(areas.len(), 39, "{areas:?}");
    // Last: a type that has changed is named better above.
    if !is_writing {
        let folder = tempfile::tempdir().unwrap();
        let now = folder.path().join("now");
        write(record().await, &now);
        hold_to(&now);
    }
}
