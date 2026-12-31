//! A second look at who shows the devices: the queue of commands alone. What a rider asks of a
//! ride, and what he is told of it, is heard while that queue is held up; the newest is what is
//! shown in the end; and a flood of changes keeps no command waiting.
//!
//! In real time, on two threads as the host has them.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use coach_app_core::prepare::RideChoice;
use coach_app_core::ride::{Progress, RideAction, RideResult, RideStage};
use coach_app_core::{App, DeviceSource, Reply};
use coach_core::model::{DeviceRole, ProfileValue};
use coach_devices::button::Button;
use coach_devices::hub::{DeviceHub, DeviceState, LeaseState, Link};
use coach_devices::transport::sim::{CLICK_RIGHT, HEART_RATE, SimTransport, TRAINER};
use coach_devices::transport::{Connection, DeviceId, Scan, Transport, TransportError};
use tempfile::TempDir;

fn millis(millis: u64) -> Duration {
    Duration::from_millis(millis)
}

fn on_two_threads<T>(test: impl Future<Output = T>) -> T {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let result = runtime.block_on(test);
    runtime.shutdown_timeout(Duration::from_secs(5));
    result
}

/// Finds what is around again and again, as a real scan does; the simulated one tells it once.
struct Chatty(SimTransport, Duration);

#[async_trait::async_trait]
impl Transport for Chatty {
    async fn scan(&self) -> Result<Scan, TransportError> {
        let (sender, receiver) = tokio::sync::mpsc::unbounded_channel();
        let (sim, pace) = (self.0.clone(), self.1);
        tokio::spawn(async move {
            while !sender.is_closed() {
                let Ok(mut scan) = sim.scan().await else {
                    break;
                };
                tokio::time::sleep(pace).await;
                while let Ok(found) = scan.try_recv() {
                    let _ = sender.send(found);
                }
            }
        });
        Ok(receiver)
    }

    async fn connect(&self, id: &DeviceId) -> Result<Box<dyn Connection>, TransportError> {
        self.0.connect(id).await
    }
}

/// Holds the queue, and the store, in the middle of the home page: the page asks what day it is.
#[derive(Default)]
struct Hold {
    millis: AtomicU64,
    /// Pages pass until a ride has the trainer of this hub.
    until_ridden: OnceLock<DeviceHub>,
    is_on: AtomicBool,
}

impl Hold {
    fn pass(&self) {
        if self.millis.load(Ordering::SeqCst) == 0 {
            return;
        }
        let stack = std::backtrace::Backtrace::force_capture().to_string();
        if stack.contains("home::load") {
            let is_free = |hub: &DeviceHub| {
                let states = hub.states();
                let states = states.borrow();
                states.iter().all(|state| state.lease == LeaseState::Free)
            };
            if self.until_ridden.get().is_some_and(is_free) {
                return;
            }
            let held = self.millis.swap(0, Ordering::SeqCst);
            if held > 0 {
                self.is_on.store(true, Ordering::SeqCst);
                let begun = Instant::now();
                while self.is_on() && begun.elapsed() < millis(held) {
                    std::thread::sleep(millis(1));
                }
                self.is_on.store(false, Ordering::SeqCst);
            }
        }
    }

    fn is_on(&self) -> bool {
        self.is_on.load(Ordering::SeqCst)
    }

    fn end(&self) {
        self.is_on.store(false, Ordering::SeqCst);
    }

    /// Holds the page that comes next, and has one made.
    async fn begin(&self, app: &App, held: Duration) {
        self.millis.store(held.as_millis() as u64, Ordering::SeqCst);
        app.set_figure(ProfileValue::Weight(61.0), None).forget();
        app.set_figure(ProfileValue::Weight(62.0), None).forget();
        while !self.is_on() {
            tokio::time::sleep(millis(1)).await;
        }
    }
}

struct Ridden {
    app: App,
    sim: SimTransport,
    hold: Arc<Hold>,
    _root: TempDir,
}

/// The trainer, the pedals, the strap and a pod connected, and a rider who pedals.
async fn app_with_devices() -> Ridden {
    let (sim, hold) = (
        SimTransport::new(3).with_shifters(),
        Arc::new(Hold::default()),
    );
    let root = tempfile::tempdir().unwrap();
    let mut options = common::options(&root, &sim, common::clock(common::TODAY));
    options.devices = DeviceSource::Other(Arc::new(Chatty(sim.clone(), millis(20))));
    let (clock, held) = (Arc::clone(&options.clock), Arc::clone(&hold));
    options.clock = Arc::new(move || {
        held.pass();
        clock()
    });
    let app = App::attach(options).unwrap();
    for value in [ProfileValue::Ftp(190), ProfileValue::Weight(60.0)] {
        app.set_figure(value, None).await.unwrap();
    }
    app.search_devices().forget();
    let mut devices = app.devices();
    for name in [TRAINER, "SIM Pedals", HEART_RATE, "Zwift Click, right (+)"] {
        let found = devices.until(|state| state.nearby.iter().any(|near| near.name == name));
        let found = found.await.unwrap();
        let near = found.nearby.iter().find(|near| near.name == name);
        let address = near.unwrap().address.clone();
        app.remember_device(address).await.unwrap();
    }
    app.stop_search().forget();
    let there = |states: &Arc<[DeviceState]>| {
        states.iter().filter(|s| s.link == Link::Connected).count() == 4
    };
    app.hub().states().wait_for(there).await.unwrap();
    Ridden {
        app,
        sim,
        hold,
        _root: root,
    }
}

/// From the start on: when the first command of the rider's was answered, whatever the answer,
/// and when a pause was first accepted. The start itself is answered once every page says it.
async fn first_heard(app: &App) -> (Duration, Duration, Reply<()>) {
    let begun = Instant::now();
    let started = app.start_ride();
    let mut heard = None;
    let paused = loop {
        let answer = app.ask(RideAction::Pause).await;
        heard.get_or_insert(begun.elapsed());
        if answer.is_ok() {
            break begun.elapsed();
        }
        assert!(begun.elapsed() < Duration::from_secs(60), "{answer:?}");
        tokio::time::sleep(millis(5)).await;
    };
    (heard.unwrap(), paused, started)
}

async fn put_away(app: &App) {
    app.act(RideAction::Discard);
    let over = |stage: &RideStage| !stage.is_active();
    app.ride().until(over).await.unwrap();
    app.leave_ride();
}

/// How long it is from the start of a ride to the first command that is heard, and to the
/// first pause, while devices are searched and come and go.
#[test]
fn a_new_ride_hears_its_first_pause_soon_while_devices_come_and_go() {
    let times = on_two_threads(async {
        let Ridden { app, sim, .. } = app_with_devices().await;
        let is_over = Arc::new(AtomicBool::new(false));
        let (over, shaken) = (Arc::clone(&is_over), sim.clone());
        let shaker = std::thread::spawn(move || {
            while !over.load(Ordering::SeqCst) {
                shaken.drop_link(HEART_RATE);
                std::thread::sleep(millis(30));
            }
        });
        let mut times = Vec::new();
        for _ in 0..12 {
            app.choose(RideChoice::Free).await.unwrap();
            app.search_devices().forget();
            let (heard, paused, started) = first_heard(&app).await;
            started.await.unwrap();
            times.push((heard, paused));
            put_away(&app).await;
        }
        is_over.store(true, Ordering::SeqCst);
        shaker.join().unwrap();
        app.close().await;
        times
    });
    let mut heard: Vec<_> = times.iter().map(|(heard, _)| *heard).collect();
    let mut paused: Vec<_> = times.iter().map(|(_, paused)| *paused).collect();
    heard.sort();
    paused.sort();
    println!(
        "heard: median {:?}, longest {:?}; paused: median {:?}, longest {:?}",
        heard[6], heard[11], paused[6], paused[11]
    );
    // The longest is the disk's, where many tests write at once.
    assert!(heard[6] < Duration::from_secs(1), "{heard:?}");
}

/// The home page is made again once the ride's session is there, and is slow. The trainer is
/// the ride's by then and takes on its load as soon as he pedals: the ride must hear him.
#[test]
fn a_new_ride_hears_its_first_pause_soon_though_the_home_page_is_slow() {
    let (heard, paused, was_held) = on_two_threads(async {
        let Ridden { app, hold, .. } = app_with_devices().await;
        app.choose(RideChoice::Free).await.unwrap();
        assert!(hold.until_ridden.set(app.hub().clone()).is_ok());
        hold.millis.store(4000, Ordering::SeqCst);
        let mut states = app.hub().states();
        let page = async {
            let is_taken = |states: &Arc<[DeviceState]>| {
                states.iter().any(|state| state.lease != LeaseState::Free)
            };
            states.wait_for(is_taken).await.unwrap();
            // Whatever has made it, the page is made now: the rider's weight is on it.
            app.set_figure(ProfileValue::Weight(61.0), None).forget();
        };
        let ((heard, paused, started), ()) = tokio::join!(first_heard(&app), page);
        let was_held = hold.is_on();
        started.await.unwrap();
        put_away(&app).await;
        app.close().await;
        (heard, paused, was_held)
    });
    println!("heard after {heard:?}, paused after {paused:?}, page still made: {was_held}");
    assert!(heard < Duration::from_secs(1), "{heard:?}");
    // The ride begins with the first sign of the legs, after a second.
    assert!(paused < Duration::from_secs(2), "{paused:?}");
    assert!(was_held);
}

/// The same, and he ends the ride while that page is still being made: the trainer is freed at
/// once, what the ride was started as stands beside its journal already, and it is saved.
#[test]
fn a_ride_that_ends_while_its_first_page_is_made_is_saved_as_what_it_was() {
    on_two_threads(async {
        let Ridden { app, sim, hold, .. } = app_with_devices().await;
        app.choose(RideChoice::Slope(2.0)).await.unwrap();
        assert!(hold.until_ridden.set(app.hub().clone()).is_ok());
        hold.millis.store(60_000, Ordering::SeqCst);
        app.start_ride().forget();
        while sim.load().is_none() || !hold.is_on() {
            tokio::time::sleep(millis(5)).await;
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
        let rides = std::fs::read_dir(app.store().data_dir().rides()).unwrap();
        let dir = rides.last().unwrap().unwrap().path();
        let started_as = dir.join("started-as.json");
        assert!(started_as.is_file());

        let asked = Instant::now();
        app.ask(RideAction::Save).await.unwrap();
        while sim.load().is_some() {
            tokio::time::sleep(millis(1)).await;
        }
        assert!(asked.elapsed() < Duration::from_secs(1), "{asked:?}");
        assert!(hold.is_on());
        hold.end();
        let mut stage = app.ride();
        let over = stage.until(|stage| matches!(stage, RideStage::Over(_)));
        let over = over.await.unwrap();
        let RideStage::Over(end) = &*over else {
            unreachable!()
        };
        assert_eq!(end.result, RideResult::Saved, "{end:?}");
        assert!(started_as.is_file());
        app.close().await;
    });
}

/// What a rider asks of a ride that is on and what he must be told of it, with the queue and
/// the store held up all the while.
#[test]
fn a_ride_hears_and_tells_while_the_queue_is_held_up() {
    let told = on_two_threads(async {
        let Ridden { app, sim, hold, .. } = app_with_devices().await;
        app.choose(RideChoice::Free).await.unwrap();
        app.start_ride().await.unwrap();
        let mut live = app.live_ride();
        let ridden = live.until(|state| {
            let ride = state.ride.as_ref();
            ride.is_some_and(|ride| ride.elapsed.time() >= Duration::from_secs(4))
        });
        ridden.await.unwrap();
        app.search_devices().forget();
        app.devices()
            .until(|state| !state.nearby.is_empty())
            .await
            .unwrap();
        hold.begin(&app, Duration::from_secs(90)).await;
        let mut told: Vec<(&str, Duration)> = Vec::new();

        let gear = |app: &App| {
            let live = app.live_ride().latest();
            live.ride.as_ref().unwrap().gears.as_ref().unwrap().index
        };
        for (name, action) in [
            ("gear by a command", RideAction::Shift { by: 1 }),
            ("pause", RideAction::Pause),
            ("on again", RideAction::Resume),
        ] {
            let at = Instant::now();
            app.ask(action).await.unwrap();
            told.push((name, at.elapsed()));
        }
        tokio::time::sleep(millis(1500)).await;
        let (at, before) = (Instant::now(), gear(&app));
        sim.press(CLICK_RIGHT, Button::Plus, true);
        tokio::time::sleep(millis(60)).await;
        sim.press(CLICK_RIGHT, Button::Plus, false);
        let shifted = live.until(|state| {
            let gears = state.ride.as_ref().and_then(|ride| ride.gears.as_ref());
            gears.is_some_and(|gears| gears.index != before)
        });
        shifted.await.unwrap();
        told.push(("gear by a pod", at.elapsed()));

        // The trainer's link is gone and does not come back at once.
        assert_eq!(
            app.live_ride().latest().ride.as_ref().unwrap().alerts.len(),
            0
        );
        let at = Instant::now();
        sim.fail_connects(TRAINER, u32::MAX);
        sim.drop_link(TRAINER);
        let is_told = live.until(|state| {
            let ride = state.ride.as_ref();
            ride.is_some_and(|ride| !ride.alerts.is_empty())
        });
        let alerts = is_told.await.unwrap().ride.as_ref().unwrap().alerts.clone();
        told.push(("trainer lost, told", at.elapsed()));
        println!("told: {}", alerts[0].text);
        let is_paused = live.until(|state| {
            let ride = state.ride.as_ref();
            ride.is_some_and(|ride| ride.progress == Progress::PausedTrainerLost)
        });
        is_paused.await.unwrap();
        told.push(("trainer lost, paused", at.elapsed()));
        sim.fail_connects(TRAINER, 0);
        let back = |states: &Arc<[DeviceState]>| {
            states.iter().filter(|s| s.link == Link::Connected).count() == 4
        };
        app.hub().states().wait_for(back).await.unwrap();
        let _ = app.ask(RideAction::Resume).await;
        let is_loaded = async {
            while sim.load().is_none() {
                tokio::time::sleep(millis(10)).await;
            }
        };
        tokio::time::timeout(Duration::from_secs(8), is_loaded)
            .await
            .expect("the trainer is loaded again");

        let at = Instant::now();
        app.ask(RideAction::Save).await.unwrap();
        while sim.load().is_some() {
            tokio::time::sleep(millis(1)).await;
        }
        told.push(("end, trainer free", at.elapsed()));
        assert!(
            hold.is_on(),
            "the queue was held to the end of it: {told:?}"
        );
        hold.end();
        app.ride().until(|stage| !stage.is_active()).await.unwrap();
        app.close().await;
        told
    });
    println!("{told:#?}");
    for (what, time) in &told {
        // The ride goes on for ten seconds without its trainer; the rest is at once.
        let limit = if *what == "trainer lost, paused" {
            11_500
        } else {
            1000
        };
        assert!(*time < millis(limit), "{what}: {time:?}");
    }
}

/// The newest is shown in the end. The last change is that there is no device any more, so
/// that nothing comes after it that would heal what was lost.
#[test]
fn the_last_change_is_never_lost() {
    on_two_threads(async {
        let Ridden { app, sim, hold, .. } = app_with_devices().await;
        let known = app.hub().known();
        for round in 0..150_u64 {
            for device in &known {
                app.hub().remember(device.clone());
            }
            if round % 3 == 0 {
                app.search_devices().forget();
            }
            if round % 10 == 0 {
                hold.begin(&app, millis(60)).await;
            }
            // Many at once, from another thread, with commands between them.
            let (hub, shaken) = (app.hub().clone(), sim.clone());
            let changes = std::thread::spawn(move || {
                for turn in 0..40_u64 {
                    let source = hub.states().borrow()[0].source;
                    let role = DeviceRole::HeartRate;
                    let _ = hub.assign(role, (turn % 2 == 0).then_some(source));
                    if turn % 16 == 0 {
                        shaken.drop_link(TRAINER);
                    }
                    std::thread::sleep(Duration::from_micros((round * 7 + turn * 13) % 90));
                }
                let sources: Vec<_> = hub.states().borrow().iter().map(|s| s.source).collect();
                for source in sources {
                    // One that a ride or a release still has is forgotten a moment later.
                    while hub.forget(source).is_err() {
                        std::thread::sleep(millis(1));
                    }
                    std::thread::sleep(Duration::from_micros(round * 11 % 300));
                }
            });
            app.choose(RideChoice::Free).await.unwrap();
            changes.join().unwrap();
            app.stop_search().forget();
            assert_eq!(app.hub().states().borrow().len(), 0);
            let is_shown = async {
                loop {
                    let preparation = app.preparation().latest();
                    let home = app.home().latest();
                    let is_none = app.devices().latest().remembered.is_empty()
                        && preparation.devices.iter().all(|d| d.device.is_none())
                        && home.layout.is_some()
                        && home.steps.iter().all(|step| {
                            step.kind != coach_app_core::home::StepKind::Trainer || !step.is_done
                        });
                    if is_none {
                        break;
                    }
                    tokio::time::sleep(millis(1)).await;
                }
            };
            let shown = tokio::time::timeout(Duration::from_secs(5), is_shown).await;
            assert!(
                shown.is_ok(),
                "round {round}: {:?}",
                app.devices().latest().remembered
            );
        }
        app.close().await;
    });
}

/// A trainer that connects again and again and a search that finds devices all the time do not
/// keep the rider's commands waiting. Each is answered, in the order it was given.
#[test]
fn a_flood_of_changes_keeps_no_command_waiting() {
    let mut waits = on_two_threads(async {
        let Ridden { app, sim, .. } = app_with_devices().await;
        let is_over = Arc::new(AtomicBool::new(false));
        let (over, shaken, hub) = (Arc::clone(&is_over), sim.clone(), app.hub().clone());
        let count = Arc::new(AtomicU64::new(0));
        let counted = Arc::clone(&count);
        let flood = std::thread::spawn(move || {
            let source = hub.states().borrow()[0].source;
            let mut turn = 0_u64;
            while !over.load(Ordering::SeqCst) {
                let role = DeviceRole::HeartRate;
                let _ = hub.assign(role, turn.is_multiple_of(2).then_some(source));
                if turn.is_multiple_of(20) {
                    shaken.drop_link(TRAINER);
                }
                turn += 1;
                counted.store(turn, Ordering::SeqCst);
                std::thread::sleep(Duration::from_micros(300));
            }
        });
        app.search_devices().forget();
        let mut waits = Vec::new();
        for round in 0..100 {
            let at = Instant::now();
            let weight = ProfileValue::Weight(60.0 + f64::from(round % 9));
            app.set_figure(weight, None).await.unwrap();
            waits.push(at.elapsed());
            tokio::time::sleep(millis(10)).await;
        }
        // Many at once: each has its answer.
        let mut given = Vec::new();
        for number in 0..60_u16 {
            given.push(match number % 3 {
                0 => app.set_figure(ProfileValue::Weight(50.0 + f64::from(number)), None),
                1 => app.choose(RideChoice::Free),
                _ => app.choose(RideChoice::Slope(f32::from(number) / 10.0)),
            });
        }
        for reply in given {
            let answer = tokio::time::timeout(Duration::from_secs(20), reply).await;
            answer.expect("a command without an answer").unwrap();
        }
        // The last one given is the one that counts.
        let weight = app.rider().latest();
        let weight = weight.value(coach_core::model::ProfileField::Weight);
        assert_eq!(weight, Some(&ProfileValue::Weight(107.0)));
        is_over.store(true, Ordering::SeqCst);
        flood.join().unwrap();
        println!("{} changes of the hub", count.load(Ordering::SeqCst));
        app.close().await;
        waits
    });
    waits.sort();
    println!(
        "a command waits: median {:?}, longest {:?}",
        waits[50], waits[99]
    );
    // The longest is the disk's: each of these is written through to it.
    assert!(waits[50] < Duration::from_secs(1), "{:?}", waits[50]);
}
