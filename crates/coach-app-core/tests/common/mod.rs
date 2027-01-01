//! An app on simulated devices, in simulated time, in a temporary directory.

// Each test binary uses its own part of this.
#![allow(dead_code)]

use std::future::{Future, IntoFuture};
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use coach_app_core::Reply;
use coach_app_core::devices::{Connection, Search};
use coach_app_core::home::HomeState;
use coach_app_core::library::FileImport;
use coach_app_core::ride::{LiveRide, RideEnd, RideStage};
use coach_app_core::sync::{DifferenceAction, DifferenceAnswer, DifferenceResult};
use coach_app_core::{App, AppError, Clock, DataDir, DeviceSource, Options};
use coach_core::model::{Id, Plan, ProfileField, ProfileValue};
use coach_devices::hub::{LeaseState, Link};
use coach_devices::transport::sim::{SimTransport, TRAINER};
use jiff::Zoned;
use jiff::civil::Date;
use tempfile::TempDir;
use tokio::time::Instant;

pub const EXAMPLE_PLAN: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../examples/plans/ronde-van-vlaanderen.json"
);

/// A day with a sweet-spot session in the example plan.
pub const TODAY: Date = jiff::civil::date(2026, 12, 22);

/// The Monday from which the example plan is followed: [`TODAY`] is in its third week.
pub const EXAMPLE_START: Date = jiff::civil::date(2026, 12, 7);

/// Imports the example plan and follows it from [`EXAMPLE_START`], with the days gone by
/// placed too, as if it had been followed since then.
pub async fn follow_example(app: &App) -> Id<Plan> {
    let imported = app.import_file(EXAMPLE_PLAN).await.unwrap();
    let FileImport::Plan { plan, .. } = imported else {
        panic!("{imported:?}");
    };
    follow_since_start(app, plan);
    // The areas are refreshed by the time a later command is answered.
    app.close_plan().await.unwrap();
    plan
}

/// Follows a plan as [`follow_example`] does.
pub fn follow_since_start(app: &App, plan: Id<Plan>) {
    app.store()
        .write(|writer| writer.follow_from(plan, EXAMPLE_START, 1, EXAMPLE_START))
        .unwrap();
}

pub struct Bench {
    pub app: App,
    pub sim: SimTransport,
    pub root: TempDir,
}

/// A clock that starts on the evening of a day and runs with tokio's.
pub fn clock(day: Date) -> Clock {
    let zone = jiff::tz::TimeZone::fixed(jiff::tz::offset(1));
    let start: Zoned = day.at(17, 30, 0, 0).to_zoned(zone).unwrap();
    let origin = Instant::now();
    Arc::new(move || {
        let passed = Instant::now().saturating_duration_since(origin);
        start.checked_add(passed).unwrap()
    })
}

pub fn options(root: &TempDir, sim: &SimTransport, clock: Clock) -> Options {
    Options {
        clock,
        // Where nothing listens: an account on the data of a test must never be asked about
        // at intervals.icu itself. A test with a stand-in puts its address here.
        intervals_server: Some("http://127.0.0.1:9".to_owned()),
        ..Options::new(
            DataDir::at(root.path().join("data")),
            DeviceSource::Other(Arc::new(sim.clone())),
        )
    }
}

pub fn open(root: &TempDir, sim: &SimTransport, clock: Clock) -> App {
    App::attach(options(root, sim, clock)).unwrap()
}

impl Bench {
    /// An app that starts for the first time.
    pub fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let sim = SimTransport::new(3);
        Self {
            app: open(&root, &sim, clock(TODAY)),
            sim,
            root,
        }
    }

    /// An app started with other options.
    pub fn with(change: impl FnOnce(&TempDir, &mut Options)) -> Self {
        let root = tempfile::tempdir().unwrap();
        let sim = SimTransport::new(3);
        let mut options = options(&root, &sim, clock(TODAY));
        change(&root, &mut options);
        Self {
            app: App::attach(options).unwrap(),
            sim,
            root,
        }
    }

    /// An app with a rider and the three devices connected.
    pub async fn ready() -> Self {
        let bench = Self::new();
        bench.set_rider(190).await;
        bench.connect().await;
        bench
    }

    pub async fn set_rider(&self, ftp: u16) {
        for value in [ProfileValue::Ftp(ftp), ProfileValue::Weight(60.0)] {
            self.app.set_figure(value, None).await.unwrap();
        }
    }

    /// Searches, remembers what is found, and waits until it is connected.
    pub async fn connect(&self) {
        self.app.search_devices().await.unwrap();
        let mut devices = self.app.devices();
        let found = devices.until(|state| state.nearby.len() == 3).await;
        for device in found.unwrap().nearby.iter() {
            self.app.remember_device(&*device.address).await.unwrap();
        }
        self.app.stop_search().await.unwrap();
        let connected = devices
            .until(|state| {
                let is_there = |connection| connection == Connection::Connected;
                state.remembered.len() == 3
                    && state
                        .remembered
                        .iter()
                        .all(|card| is_there(card.connection))
                    && state.status.iter().all(|item| item.device.is_some())
            })
            .await;
        assert_eq!(connected.unwrap().search, Search::Idle);
    }

    /// Waits until the ride has gone on for so long.
    pub async fn ride_for(&self, time: Duration) {
        let mut live = self.app.live_ride();
        let reached = live.until(|state| {
            let ride = state.ride.as_ref();
            ride.is_some_and(|ride| ride.elapsed.time() >= time)
        });
        let limit = time * 2 + Duration::from_secs(60);
        let reached = tokio::time::timeout(limit, reached).await;
        let live = self.app.live_ride().latest();
        let now = live.ride.as_ref().map(|r| (&*r.elapsed.text, r.progress));
        assert!(
            reached.is_ok(),
            "the ride does not come to {time:?}: {now:?}"
        );
    }

    /// The data as another run of the app would find it if this one died now. The
    /// journal is written in real time, which the simulated one runs ahead of: this
    /// waits for it first.
    pub fn crashed(&self) -> TempDir {
        let now = self.app.hub().clock().now().0;
        let written = |path: &std::path::Path| {
            let journal = std::fs::read_to_string(path.join("journal.jsonl")).unwrap();
            let last = journal.lines().last().and_then(|line| {
                let entry: serde_json::Value = serde_json::from_str(line).ok()?;
                entry["t"].as_u64()
            });
            // Something is written every second.
            last.is_some_and(|last| last + 2000 > now)
        };
        let rides = self.app.store().data_dir().rides();
        // The directories are named after the time: the last by name is the one that is on.
        let riding = std::fs::read_dir(rides)
            .into_iter()
            .flatten()
            .map(|entry| entry.unwrap().path())
            .max();
        if self.app.ride().latest().is_active()
            && let Some(path) = riding
        {
            let started = std::time::Instant::now();
            while !written(&path) {
                assert!(started.elapsed() < Duration::from_secs(60), "{path:?}");
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        let root = tempfile::tempdir().unwrap();
        copy(self.root.path(), root.path());
        root
    }

    pub fn live(&self) -> LiveRide {
        self.app.live_ride().latest().ride.clone().unwrap()
    }

    pub fn rider_value(&self, field: ProfileField) -> Option<ProfileValue> {
        self.app.rider().latest().value(field).cloned()
    }

    /// Waits until the ride is over and everything about it done.
    pub async fn end(&self) -> Arc<RideEnd> {
        let mut ride = self.app.ride();
        let stage = ride.until(|stage| !stage.is_active()).await.unwrap();
        match &*stage {
            RideStage::Over(end) => Arc::clone(end),
            stage => panic!("{stage:?}"),
        }
    }

    /// The trainer is connected, holds nothing and belongs to nobody.
    pub fn assert_trainer_is_free(&self) {
        assert_eq!(self.sim.load(), None);
        let states = self.app.hub().states();
        let states = states.borrow();
        let trainer = states.iter().find(|s| s.known.name == TRAINER).unwrap();
        assert_eq!(trainer.lease, LeaseState::Free);
        assert_eq!(trainer.link, Link::Connected);
    }
}

/// Everything in a directory, as another process would find it now.
pub fn copy(from: &std::path::Path, to: &std::path::Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// Two small worlds: a loop with a hill and an open climb; and two that are wrong.
pub fn make_worlds(directory: &std::path::Path) {
    let write = |id: &str, descriptor: &str, route: &str| {
        let world = directory.join(id);
        std::fs::create_dir_all(&world).unwrap();
        std::fs::write(world.join("world.json"), descriptor).unwrap();
        std::fs::write(world.join("route.json"), route).unwrap();
    };
    // Round a circle of 150 m, up 24 m and down again.
    let loop_points: Vec<[f64; 3]> = (0..24)
        .map(|i| {
            let turn = f64::from(i) * std::f64::consts::TAU / 24.0;
            [
                150.0 * turn.cos(),
                150.0 * turn.sin(),
                12.0 * (1.0 - turn.cos()),
            ]
        })
        .collect();
    let route = serde_json::json!({"loop": true, "points": loop_points, "trees": 7});
    write(
        "round_hill",
        r##"{"id": "round_hill", "name": "The Round Hill", "description": "Up and down",
            "route": "route.json", "length_m": 942, "climb_m": 24, "light": "evening",
            "landmarks": [{"name": "The top", "at_m": 470}],
            "anchor": {"place": "Muziekberg, Flemish Ardennes", "lat": 50.766, "lon": 3.644},
            "map": {"dark": "map-dark.webp", "light": "map-light.webp",
            "west": -180, "east": 180, "south": -240, "north": 180,
            "paper": {"dark": "#23272b", "light": "#f1efe9"}}}"##,
        &route.to_string(),
    );
    for picture in ["map-dark.webp", "map-light.webp"] {
        std::fs::write(directory.join("round_hill").join(picture), "a picture").unwrap();
    }
    let climb: Vec<[f64; 3]> = (0..11)
        .map(|i| [0.0, f64::from(i) * -50.0, f64::from(i) * 4.0])
        .collect();
    write(
        "climb",
        r#"{"id": "climb", "name": "The Climb", "description": "Only up",
            "route": "route.json", "length_m": 5000}"#,
        &serde_json::json!({"points": climb}).to_string(),
    );
    write("broken", "{", "{}");
    write(
        "leads_out",
        r#"{"id": "x", "name": "X", "description": "", "route": "../climb/route.json"}"#,
        "{}",
    );
    std::fs::create_dir_all(directory.join("no_world")).unwrap();
}

/// The home page once the launch is over and every command so far is done.
pub async fn home(app: &App) -> Arc<HomeState> {
    app.home()
        .until(|state| state.layout.is_some())
        .await
        .unwrap();
    app.show_this_week().await.unwrap();
    app.home().latest()
}

/// One answer about a difference with intervals.icu, settled alone.
pub trait SettleOne {
    /// Settles it by the batch command; an error if the command or its row was refused.
    fn settle_one(
        &self,
        id: impl Into<String>,
        mark: impl Into<String>,
        action: DifferenceAction,
    ) -> Settling;
}

impl SettleOne for App {
    fn settle_one(
        &self,
        id: impl Into<String>,
        mark: impl Into<String>,
        action: DifferenceAction,
    ) -> Settling {
        let answer = DifferenceAnswer {
            id: id.into(),
            mark: mark.into(),
            action,
        };
        Settling(self.settle_differences(vec![answer]))
    }
}

/// An answer on its way. It is carried out whether or not anybody waits for it.
pub struct Settling(Reply<Vec<DifferenceResult>>);

impl Settling {
    pub fn poll_now(&mut self) -> Option<Result<(), AppError>> {
        self.0.poll_now().map(of_one)
    }

    pub fn forget(self) {}
}

impl IntoFuture for Settling {
    type Output = Result<(), AppError>;
    type IntoFuture = Pin<Box<dyn Future<Output = Self::Output>>>;

    fn into_future(self) -> Self::IntoFuture {
        Box::pin(async { of_one(self.0.await) })
    }
}

fn of_one(results: Result<Vec<DifferenceResult>, AppError>) -> Result<(), AppError> {
    match results?.pop().and_then(|result| result.refused_text) {
        Some(why) => Err(AppError::Conflict(why)),
        None => Ok(()),
    }
}

/// The way to a stand-in of a service, which begins shut: as without a connection. Its port is
/// kept meanwhile, so that no other test gets it.
pub struct Door {
    shut: Option<tokio::net::TcpSocket>,
    pub address: String,
}

impl Door {
    pub fn shut() -> Self {
        let socket = tokio::net::TcpSocket::new_v4().unwrap();
        socket.bind("127.0.0.1:0".parse().unwrap()).unwrap();
        Self {
            address: format!("http://{}", socket.local_addr().unwrap()),
            shut: Some(socket),
        }
    }

    /// Lets everything through from now on, to this address.
    pub fn open(&mut self, to: &str) {
        let Some(socket) = self.shut.take() else {
            return;
        };
        let to = to.trim_start_matches("http://").to_owned();
        let listener = socket.listen(64).unwrap().into_std().unwrap();
        listener.set_nonblocking(false).unwrap();
        std::thread::spawn(move || {
            for from_app in listener.incoming() {
                let (from_app, to) = (from_app.unwrap(), to.clone());
                std::thread::spawn(move || {
                    let service = std::net::TcpStream::connect(to).unwrap();
                    let (mut asks, mut asked) =
                        (from_app.try_clone().unwrap(), service.try_clone().unwrap());
                    std::thread::spawn(move || {
                        let _ = std::io::copy(&mut asks, &mut asked);
                        let _ = asked.shutdown(std::net::Shutdown::Write);
                    });
                    let (mut answers, mut told) = (service, from_app);
                    let _ = std::io::copy(&mut answers, &mut told);
                    let _ = told.shutdown(std::net::Shutdown::Both);
                });
            }
        });
    }
}
