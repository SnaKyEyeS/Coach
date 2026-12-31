//! A call that never comes back on the ride's own thread, in the middle of a ride: nobody can
//! reach the trainer then. What is left is that the program can end, says why, and that the
//! next one finds the trainer written down and frees it.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use coach_app_core::prepare::RideChoice;
use coach_app_core::{App, RideThread};
use coach_core::model::ProfileValue;
use coach_devices::hub::Link;
use coach_devices::transport::sim::{HEART_RATE, PEDALS, SimTransport, TRAINER};
use tempfile::TempDir;
use tokio::runtime::Runtime;

/// A run of the program on this data, with this trainer.
fn run(root: &TempDir, sim: &SimTransport, rides: &RideThread) -> (Runtime, App) {
    let work = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let app = {
        let _there = work.enter();
        let mut options = common::options(root, sim, common::clock(common::TODAY));
        options.rides = Some(rides.handle().clone());
        App::attach(options).unwrap()
    };
    (work, app)
}

async fn until(what: &str, holds: impl Fn() -> bool) {
    let begun = Instant::now();
    while !holds() {
        assert!(begun.elapsed() < Duration::from_secs(20), "{what}");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

#[test]
fn a_program_whose_ride_hangs_ends_and_the_next_one_frees_the_trainer() {
    let root = tempfile::tempdir().unwrap();
    let sim = SimTransport::new(3);
    let owed = root.path().join("data/held-trainers.json");
    let said = Arc::new(Mutex::new(Vec::new()));
    let lines = Arc::clone(&said);
    let rides = RideThread::start().unwrap();
    let rides = rides.with_log(Arc::new(move |line| {
        lines.lock().unwrap().push(line.to_owned())
    }));
    let (work, app) = run(&root, &sim, &rides);
    work.block_on(async {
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
        drop(there.await.unwrap());
        app.choose(RideChoice::Slope(3.0)).await.unwrap();
        app.start_ride().await.unwrap();
        until("a load", || sim.load().is_some()).await;
    });

    let (goes_on, waits) = std::sync::mpsc::channel::<()>();
    let (hangs, it_hangs) = std::sync::mpsc::channel();
    rides.handle().spawn(async move {
        let _ = hangs.send(());
        let _ = waits.recv();
    });
    // Else the ride could hear its end first, on a computer that has much to do.
    it_hangs.recv().unwrap();
    // As the host does: it gives the app some time, and goes.
    let begun = Instant::now();
    work.block_on(async {
        let closed = tokio::time::timeout(Duration::from_secs(2), app.close()).await;
        assert!(closed.is_err(), "the trainer cannot be told");
    });
    drop(app);
    work.shutdown_background();
    assert_eq!(said.lock().unwrap().len(), 0);
    drop(rides);
    assert!(begun.elapsed() < Duration::from_secs(12), "{begun:?}");
    let said = said.lock().unwrap().join("\n");
    assert!(said.contains("does not end"), "{said}");
    assert!(sim.load().is_some(), "the trainer holds what it was told");
    assert!(owed.is_file(), "and that is written down");

    // The first program is gone, and its links with it. The trainer is as it was left.
    for name in [TRAINER, PEDALS, HEART_RATE] {
        sim.drop_link(name);
    }
    assert!(sim.load().is_some());
    let rides = RideThread::start().unwrap();
    let (work, app) = run(&root, &sim, &rides);
    work.block_on(async {
        until("freed", || sim.load().is_none()).await;
        until("struck out", || !owed.exists()).await;
        app.close().await;
    });
    drop(goes_on);
}
