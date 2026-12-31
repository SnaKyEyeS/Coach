//! A ride and its devices have a thread of their own: whatever the app's other tasks do to
//! the threads that they share, the ride keeps its pace, the trainer gets its orders, and the
//! rider is heard.
//!
//! In real time, on two threads as the host has them.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Barrier};
use std::time::{Duration, Instant};

use coach_app_core::prepare::RideChoice;
use coach_app_core::ride::{RideAction, RideResult, RideStage};
use coach_app_core::{App, RideThread};
use coach_core::model::ProfileValue;
use coach_devices::hub::{LeaseState, Link};
use coach_devices::transport::sim::SimTransport;
use coach_session::{RideSnapshot, RideState};
use tokio::runtime::{Builder, Runtime};

fn millis(millis: u64) -> Duration {
    Duration::from_millis(millis)
}

/// The longest that anything of a ride may take: it is told four times a second.
const SOON: Duration = Duration::from_secs(1);

/// The threads of the host for everything but the ride.
fn shared_threads() -> Runtime {
    Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap()
}

/// Both shared threads stand still in a task, as in a call that blocks, until this is dropped.
struct StandingStill(Arc<AtomicBool>);

impl StandingStill {
    fn of(runtime: &Runtime) -> Self {
        let (goes_on, both) = (Arc::new(AtomicBool::new(false)), Arc::new(Barrier::new(3)));
        for _ in 0..2 {
            let (goes_on, both) = (Arc::clone(&goes_on), Arc::clone(&both));
            runtime.spawn(async move {
                both.wait();
                while !goes_on.load(Ordering::SeqCst) {
                    std::thread::sleep(millis(1));
                }
            });
        }
        both.wait();
        Self(goes_on)
    }
}

impl Drop for StandingStill {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

/// How long it takes until this holds; none if it does not within five seconds. On a thread
/// of the test's own.
fn until(holds: impl Fn() -> bool) -> Option<Duration> {
    let begun = Instant::now();
    while begun.elapsed() < Duration::from_secs(5) {
        if holds() {
            return Some(begun.elapsed());
        }
        std::thread::sleep(millis(1));
    }
    None
}

/// On a slope, the first load on the trainer.
async fn riding(app: &App, sim: &SimTransport) {
    for value in [ProfileValue::Ftp(190), ProfileValue::Weight(60.0)] {
        app.set_figure(value, None).await.unwrap();
    }
    app.search_devices().await.unwrap();
    let mut devices = app.devices();
    let found = devices.until(|state| state.nearby.len() == 3).await;
    for near in found.unwrap().nearby.iter() {
        app.remember_device(&*near.address).await.unwrap();
    }
    app.stop_search().await.unwrap();
    let mut states = app.hub().states();
    let there = states.wait_for(|states| states.iter().all(|s| s.link == Link::Connected));
    there.await.unwrap();
    app.choose(RideChoice::Slope(3.0)).await.unwrap();
    app.start_ride().await.unwrap();
    while sim.load().is_none() {
        tokio::time::sleep(millis(5)).await;
    }
    tokio::time::sleep(Duration::from_secs(3)).await;
}

/// Every task of the app that is not the ride's could block at the same time: a store that is
/// written by another program, a disk that hangs, a mistake to come. With the ride among
/// them the trainer held its last load for as long, and nobody could take it off.
#[test]
fn a_ride_goes_on_while_both_shared_threads_stand_still() {
    let shared = shared_threads();
    let root = tempfile::tempdir().unwrap();
    let sim = SimTransport::new(3);
    let rides = RideThread::start().unwrap();
    let app = {
        let _inside = shared.enter();
        let mut options = common::options(&root, &sim, common::clock(common::TODAY));
        options.rides = Some(rides.handle().clone());
        App::attach(options).unwrap()
    };
    shared.block_on(riding(&app, &sim));

    let mut snapshots = app.session_snapshots().unwrap();
    let look = snapshots.clone();
    let ride = move || -> Arc<RideSnapshot> { Arc::clone(&look.borrow()) };
    let standing_still = StandingStill::of(&shared);
    let mut took: Vec<(&str, Option<Duration>)> = Vec::new();

    let (begun, mut last, mut silence) = (Instant::now(), Instant::now(), Duration::ZERO);
    while begun.elapsed() < Duration::from_secs(4) {
        if snapshots.has_changed().unwrap() {
            snapshots.borrow_and_update();
            last = Instant::now();
        }
        silence = silence.max(last.elapsed());
        std::thread::sleep(millis(1));
    }
    took.push(("the longest silence of the ride", Some(silence)));

    sim.set_cadence(101.0);
    let is_read = || ride().cadence.is_some_and(|rpm| rpm.0 > 98.0);
    took.push(("another cadence is read", until(is_read)));

    let before = sim.load();
    app.act(RideAction::Harder(20));
    took.push(("an order is there", until(|| sim.load() != before)));

    app.act(RideAction::Pause);
    let is_paused = || matches!(ride().state, RideState::Paused(_)) && sim.load().is_none();
    took.push(("a pause, the load off", until(is_paused)));

    app.act(RideAction::Resume);
    took.push(("on again, a load", until(|| sim.load().is_some())));

    app.act(RideAction::Save);
    let is_free = || {
        let states = app.hub().states();
        let states = states.borrow();
        sim.load().is_none() && states.iter().all(|s| s.lease == LeaseState::Free)
    };
    took.push(("the end, the trainer free", until(is_free)));
    drop(standing_still);

    println!("{took:#?}");
    for (what, time) in &took {
        // A cadence is worked out from whole turns of the crank, over some of them.
        let limit = if what.contains("read") {
            4 * SOON
        } else {
            SOON
        };
        assert!(time.is_some_and(|time| time < limit), "{what}: {time:?}");
    }
    // What the shared threads do comes when they can: the ride is kept.
    shared.block_on(async {
        let mut stage = app.ride();
        let over = stage.until(|stage| !stage.is_active()).await.unwrap();
        let RideStage::Over(end) = &*over else {
            panic!("{over:?}")
        };
        assert_eq!(end.result, RideResult::Saved);
        app.close().await;
    });
    shared.shutdown_timeout(Duration::from_secs(5));
}
