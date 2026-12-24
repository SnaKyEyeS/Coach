//! A store in a temporary directory, with a clock that only moves when told.

// Each test binary uses its own part of this.
#![allow(dead_code)]

use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::Duration;

use coach_core::model::{LibraryWorkout, PlanFile};
use coach_core::workout::{Step, Target, Workout};
use coach_store::{DataDir, Store};
use jiff::Timestamp;

/// The plan kept as an example, a whole one with everything in it.
pub const EXAMPLE_PLAN: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../examples/plans/ronde-van-vlaanderen.json"
);

pub struct Bench {
    pub store: Store,
    clock: Arc<AtomicI64>,
    root: tempfile::TempDir,
}

impl Bench {
    /// A new store on the evening of 2026-12-24.
    pub fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let start: Timestamp = "2026-12-24T18:00:00Z".parse().unwrap();
        let clock = Arc::new(AtomicI64::new(start.as_millisecond()));
        Self {
            store: open(&DataDir::at(root.path().join("data")), &clock),
            clock,
            root,
        }
    }

    /// The same data opened once more, as another process would.
    pub fn another(&self) -> Store {
        open(self.store.data_dir(), &self.clock)
    }

    pub fn now(&self) -> Timestamp {
        Timestamp::from_millisecond(self.clock.load(Ordering::Relaxed)).unwrap()
    }

    pub fn wait(&self, time: Duration) {
        let millis = i64::try_from(time.as_millis()).unwrap();
        self.clock.fetch_add(millis, Ordering::Relaxed);
    }

    pub fn path(&self, name: &str) -> std::path::PathBuf {
        self.root.path().join(name)
    }
}

fn open(dir: &DataDir, clock: &Arc<AtomicI64>) -> Store {
    let clock = Arc::clone(clock);
    let clock =
        Arc::new(move || Timestamp::from_millisecond(clock.load(Ordering::Relaxed)).unwrap());
    Store::open_with_clock(dir.clone(), clock).unwrap()
}

pub fn workout(name: &str) -> Workout {
    Workout::new(name).step(Step::new(Duration::from_secs(1200), Target::percent(90.0)))
}

pub fn library(code: &str, name: &str) -> LibraryWorkout {
    LibraryWorkout {
        code: Some(code.to_owned()),
        plan: None,
        workout: workout(name),
    }
}

pub fn example_plan() -> PlanFile {
    PlanFile::from_json(&std::fs::read_to_string(EXAMPLE_PLAN).unwrap()).unwrap()
}
