//! An app on simulated devices, in simulated time, in a temporary directory.

// Each test binary uses its own part of this.
#![allow(dead_code)]

use std::sync::Arc;
use std::time::Duration;

use coach_app_core::devices::{Connection, Search};
use coach_app_core::ride::{LiveRide, RideEnd, RideStage};
use coach_app_core::{App, Clock, DataDir, DeviceSource, Options};
use coach_core::model::{ProfileField, ProfileValue};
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

pub fn open(root: &TempDir, sim: &SimTransport, clock: Clock) -> App {
    let options = Options {
        clock,
        ..Options::new(
            DataDir::at(root.path().join("data")),
            DeviceSource::Other(Arc::new(sim.clone())),
        )
    };
    App::attach(options).unwrap()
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
        self.app.search_devices();
        let mut devices = self.app.devices();
        let found = devices.until(|state| state.nearby.len() == 3).await;
        for device in found.unwrap().nearby.iter() {
            self.app.remember_device(&*device.address).await.unwrap();
        }
        self.app.stop_search();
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
        assert!(reached.is_ok(), "the ride does not come so far");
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
