//! The end of the ride's thread, and how long anything of the program's own holds it.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::future::IntoFuture;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use coach_app_core::prepare::{Place, RideChoice};
use coach_app_core::ride::RideAction;
use coach_app_core::{App, RideThread};
use coach_core::model::ProfileValue;
use coach_devices::hub::Link;
use coach_devices::transport::sim::{PEDALS, SimTransport, TRAINER};
use common::make_worlds;

/// A program that is told to stop ends within a minute, whatever hangs in it: a host that stays
/// keeps the trainer's link from the next one.
#[test]
#[ignore = "letting go of the ride's thread waits for a call that blocks on it, for as long as that takes"]
fn a_call_that_never_returns_on_the_rides_thread_does_not_keep_the_program() {
    let rides = RideThread::start().unwrap();
    let (goes_on, waits) = std::sync::mpsc::channel::<()>();
    rides.handle().spawn(async move {
        let _ = waits.recv();
    });
    std::thread::sleep(Duration::from_millis(100));
    let (done, is_done) = std::sync::mpsc::channel();
    let dropping = std::thread::spawn(move || {
        drop(rides);
        let _ = done.send(());
    });
    let ended = is_done.recv_timeout(Duration::from_secs(20));
    drop(goes_on);
    dropping.join().unwrap();
    assert!(ended.is_ok());
}

/// The longest that the ride's thread was away from a task that asks for it every 2 ms.
#[derive(Clone, Default)]
struct Longest(Arc<AtomicU64>);

impl Longest {
    fn watch(&self, rides: &RideThread) {
        let longest = Arc::clone(&self.0);
        rides.handle().spawn(async move {
            loop {
                let before = Instant::now();
                tokio::time::sleep(Duration::from_millis(2)).await;
                let away = before.elapsed().saturating_sub(Duration::from_millis(3));
                longest.fetch_max(away.as_micros() as u64, Ordering::SeqCst);
            }
        });
    }

    fn take(&self) -> Duration {
        Duration::from_micros(self.0.swap(0, Ordering::SeqCst))
    }
}

/// Nothing of the program's own holds the ride's thread for long: not the start, not a race with
/// its riders, no lost link, no disk, no end. (The connection to the system's Bluetooth service
/// is another matter: `ride_thread_bluetooth.rs`.)
#[test]
fn nothing_of_the_programs_own_holds_the_rides_thread() {
    let shared = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let root = tempfile::tempdir().unwrap();
    let sim = SimTransport::new(3).with_one_gear();
    let rides = RideThread::start().unwrap();
    let longest = Longest::default();
    longest.watch(&rides);
    let mut took: Vec<(String, Duration)> = Vec::new();
    let app = {
        let _inside = shared.enter();
        let mut options = common::options(&root, &sim, common::clock(common::TODAY));
        let worlds = root.path().join("worlds");
        make_worlds(&worlds);
        options.worlds = Some(worlds);
        options.rides = Some(rides.handle().clone());
        App::attach(options).unwrap()
    };
    shared.block_on(async {
        let mut note = |what: &str| took.push((what.to_owned(), longest.take()));
        note("the app's start");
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
        note("a search and three devices");
        for ride in [RideChoice::Slope(3.0), RideChoice::Race] {
            let name = format!("{ride:?}");
            let is_race = matches!(ride, RideChoice::Race);
            app.choose(ride).await.unwrap();
            if is_race {
                app.choose_place(Place::World("round_hill".to_owned()))
                    .await
                    .unwrap();
            }
            for end in [RideAction::Save, RideAction::Discard] {
                app.start_ride().await.unwrap();
                while sim.load().is_none() {
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
                note(&format!("{name}: its start"));
                tokio::time::sleep(Duration::from_secs(12)).await;
                note(&format!("{name}: twelve seconds"));
                sim.drop_link(PEDALS);
                app.search_devices().await.unwrap();
                app.act(RideAction::Pause);
                tokio::time::sleep(Duration::from_secs(2)).await;
                app.act(RideAction::Resume);
                tokio::time::sleep(Duration::from_secs(4)).await;
                note(&format!("{name}: a lost meter, a search, a pause"));
                app.act(end);
                let mut stage = app.ride();
                stage.until(|stage| !stage.is_active()).await.unwrap();
                app.leave_ride();
                note(&format!("{name}: its end"));
            }
        }
        app.close().await;
        note("the app's end");
    });
    for (what, time) in &took {
        println!("{time:>12.1?}  {what}");
    }
    let longest = took.iter().map(|(_, time)| *time).max().unwrap();
    // A quarter of a second is the ride's own pace. Most of it is the computer's own.
    assert!(longest < Duration::from_millis(250), "{took:#?}");
}

/// The threads of the host, the devices connected, and what is left of the data.
struct Rig {
    root: tempfile::TempDir,
    sim: SimTransport,
    shared: tokio::runtime::Runtime,
    app: App,
    /// Last, as in the program.
    rides: RideThread,
}

impl Rig {
    fn at(root: tempfile::TempDir) -> Self {
        let shared = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let sim = SimTransport::new(3);
        let rides = RideThread::start().unwrap();
        let app = {
            let _inside = shared.enter();
            let mut options = common::options(&root, &sim, common::clock(common::TODAY));
            options.rides = Some(rides.handle().clone());
            App::attach(options).unwrap()
        };
        Self {
            root,
            sim,
            shared,
            app,
            rides,
        }
    }

    /// Rides up a slope for some seconds.
    fn riding() -> Self {
        let rig = Self::at(tempfile::tempdir().unwrap());
        rig.shared.block_on(ride_a_slope(&rig.app, &rig.sim));
        rig
    }

    fn left(&self) -> (usize, bool) {
        left(self.root.path())
    }

    /// As the program ends: the app, its threads, and the ride's last. How long that takes.
    fn end(self) -> (tempfile::TempDir, SimTransport, Duration) {
        let begun = Instant::now();
        self.shared.block_on(self.app.close());
        drop(self.app);
        self.shared.shutdown_background();
        drop(self.rides);
        (self.root, self.sim, begun.elapsed())
    }
}

/// How many rides are on the disk, and whether a trainer is written down as held.
fn left(root: &std::path::Path) -> (usize, bool) {
    let data = root.join("data");
    let rides = std::fs::read_dir(data.join("rides")).map_or(0, Iterator::count);
    (rides, data.join("held-trainers.json").exists())
}

async fn connect_all(app: &App) {
    let mut states = app.hub().states();
    let there = states.wait_for(|s| s.len() == 3 && s.iter().all(|s| s.link == Link::Connected));
    drop(there.await.unwrap());
}

async fn ride_a_slope(app: &App, sim: &SimTransport) {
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
    connect_all(app).await;
    app.choose(RideChoice::Slope(3.0)).await.unwrap();
    app.start_ride().await.unwrap();
    while sim.load().is_none() {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    tokio::time::sleep(Duration::from_secs(3)).await;
}

fn within(limit: Duration, holds: impl Fn() -> bool) -> bool {
    let begun = Instant::now();
    while !holds() {
        if begun.elapsed() > limit {
            return false;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    true
}

const SOON: Duration = Duration::from_secs(1);

/// With threads of its own for the ride, in real time: the program ends in the middle of a ride,
/// the rider discards one, the trainer drops out at the end, or it answers nobody. The load is
/// off wherever that can be told, the ride is kept unless he did not want it, and what could not
/// be told is written down for the next start.
#[test]
fn every_end_of_a_ride_with_its_own_thread_frees_the_trainer() {
    std::thread::scope(|scope| {
        scope.spawn(|| {
            let rig = Rig::riding();
            assert_eq!(rig.left(), (1, true));
            let (root, sim, took) = rig.end();
            assert_eq!(sim.load(), None, "the program ends");
            assert_eq!(left(root.path()), (1, false));
            assert!(took < Duration::from_secs(10), "{took:?}");
        });
        scope.spawn(|| {
            let rig = Rig::riding();
            rig.app.act(RideAction::Discard);
            assert!(within(SOON, || rig.sim.load().is_none()), "discarded");
            assert!(within(5 * SOON, || rig.left() == (0, false)));
            rig.end();
        });
        scope.spawn(|| {
            let rig = Rig::riding();
            rig.sim.drop_link(TRAINER);
            rig.app.act(RideAction::Save);
            // Its link comes back within the time that a release is tried.
            assert!(within(20 * SOON, || rig.sim.load().is_none()), "dropped");
            let (root, sim, _) = rig.end();
            assert_eq!(sim.load(), None);
            assert_eq!(left(root.path()), (1, false));
        });
        scope.spawn(|| {
            let rig = Rig::riding();
            rig.sim.silence_control(TRAINER, true);
            rig.sim.ignore_writes(TRAINER, u32::MAX);
            let (root, _, took) = rig.end();
            println!("a trainer that answers nobody: the program ends after {took:?}");
            assert!(took < Duration::from_secs(45), "{took:?}");
            assert_eq!(left(root.path()), (1, true), "it is still owed");
        });
        scope.spawn(|| {
            // The program is killed: what is on the disk then is all the next one has.
            let rig = Rig::riding();
            let root = tempfile::tempdir().unwrap();
            common::copy(rig.root.path(), root.path());
            rig.end();
            let next = Rig::at(root);
            // Its trainer is another here, and holds what the first had been told.
            assert!(next.left().1);
            next.shared.block_on(connect_all(&next.app));
            assert!(within(10 * SOON, || !next.left().1), "freed at once");
            let mut launched = next.app.launched();
            let directory = next.shared.block_on(async {
                let ready = launched.until(|state| {
                    let ride = state.unfinished.first();
                    ride.is_some_and(|ride| ride.carrying_on.is_some())
                });
                ready.await.unwrap().unfinished[0].directory.clone()
            });
            let how = coach_session::Resumption::default();
            next.shared
                .block_on(next.app.carry_on(&directory, how).into_future())
                .unwrap();
            next.app.act(RideAction::Resume);
            assert!(within(10 * SOON, || next.sim.load().is_some()), "on again");
            let (root, sim, _) = next.end();
            assert_eq!(sim.load(), None);
            assert_eq!(left(root.path()), (1, false));
        });
        scope.spawn(|| {
            // With threads of its own making, as a program without any has it.
            let world = tokio::runtime::Runtime::new().unwrap();
            let root = tempfile::tempdir().unwrap();
            let (sim, options) = {
                let _there = world.enter();
                let sim = SimTransport::new(3);
                let options = common::options(&root, &sim, common::clock(common::TODAY));
                (sim, options)
            };
            let app = App::launch(options).unwrap();
            world.block_on(ride_a_slope(&app, &sim));
            drop(app);
            assert_eq!(sim.load(), None, "let go of");
            assert_eq!(left(root.path()), (1, false));
        });
    });
}
