//! What a trainer is told by a ride whose own thread stood still for seconds, as in a call that
//! blocks, while the trainer, the meters and the legs went on: what comes at once afterwards is
//! still what the bound allows, and with real gears no more than two seconds of the road's own
//! pace. (Before a ride had a thread of its own it came out the same when both threads that it
//! shared stood still.)
//!
//! In real time: the devices run in a runtime of their own, as real ones do.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::sync::Arc;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use coach_app_core::prepare::RideChoice;
use coach_app_core::ride::RideAction;
use coach_app_core::{App, DeviceSource, RideThread};
use coach_core::model::ProfileValue;
use coach_core::model::settings::{SettingValue, VIRTUAL_GEARS};
use coach_core::workout::{Step, Target, Workout};
use coach_devices::control::Load;
use coach_devices::hub::Link;
use coach_devices::transport::sim::SimTransport;
use coach_devices::transport::{Connection, DeviceId, Scan, Transport, TransportError};
use tokio::runtime::{Builder, Handle, Runtime};

fn secs(seconds: f64) -> Duration {
    Duration::from_secs_f64(seconds)
}

/// The simulated devices, living somewhere else than the app.
struct Elsewhere(SimTransport, Handle);

#[async_trait]
impl Transport for Elsewhere {
    async fn scan(&self) -> Result<Scan, TransportError> {
        self.0.scan().await
    }

    async fn connect(&self, id: &DeviceId) -> Result<Box<dyn Connection>, TransportError> {
        let (sim, id) = (self.0.clone(), id.clone());
        let connecting = self.1.spawn(async move { sim.connect(&id).await });
        connecting.await.unwrap()
    }
}

fn threads(count: usize) -> Runtime {
    let mut builder = Builder::new_multi_thread();
    builder.worker_threads(count).enable_all().build().unwrap()
}

/// Who stands still, and for how long.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Held {
    Nobody,
    /// The thread that carries the ride.
    Ride(f64),
    /// The app's others.
    Others(f64),
}

/// A road or a power, as watts at this speed of the wheel (as in `coach-session/tests/legs`).
fn watts(load: Option<Load>, wheel: f64) -> f64 {
    match load {
        Some(Load::Road(road)) => {
            let slope = f64::from(road.grade.0) / 100.0 + f64::from(road.rolling_resistance);
            let wind = 0.5 * f64::from(road.wind_resistance) * wheel * wheel;
            (80.0 * 9.806_65 * slope + wind).max(0.0) * wheel
        }
        Some(Load::Power(watts)) => watts.as_f64(),
        Some(Load::Level(_)) | None => 0.0,
    }
}

struct Seen {
    /// The most by which one order rises over the one before, both at the wheel's speed then.
    step: f64,
    /// The most by which the load rises within a second and a little.
    second: f64,
    orders: usize,
    trace: String,
}

fn look(sim: &SimTransport, begun: tokio::time::Instant, from: f64) -> Seen {
    let loads = sim.loads();
    let at = |held: &coach_devices::transport::sim::Held| {
        held.at.saturating_duration_since(begun).as_secs_f64()
    };
    let (mut step, mut second, mut trace) = (0.0_f64, 0.0_f64, String::new());
    for (index, held) in loads.iter().enumerate() {
        if at(held) < from {
            continue;
        }
        let wheel = held.wheel.max(6.0);
        let now = watts(held.load, wheel);
        let rise = |before: Option<Load>| now - watts(before, wheel);
        let last = index.checked_sub(1).and_then(|last| loads[last].load);
        step = step.max(rise(last));
        for (earlier, before) in loads[..index].iter().enumerate().rev() {
            second = second.max(rise(before.load));
            // The one that held when that second began counts, too.
            if at(held) - at(&loads[earlier]) > 1.05 {
                break;
            }
        }
        trace += &format!(
            "  {:6.2} s  {:6.0} W at {:4.1} m/s, {:+5.0}\n",
            at(held),
            now,
            held.wheel,
            rise(last)
        );
    }
    Seen {
        step,
        second,
        orders: loads.iter().filter(|held| at(held) >= from).count(),
        trace,
    }
}

type Script = fn(&App, &SimTransport, u32);

/// Rides with what `script` does at each half second from the moment on at which somebody is held.
fn ride(choice: RideChoice, gears: bool, effort: f64, held: Held, script: Script) -> Seen {
    let (shared, world) = (threads(2), threads(1));
    let root = tempfile::tempdir().unwrap();
    let mut sim = {
        let _there = world.enter();
        SimTransport::new(3)
    };
    if gears {
        sim = sim.with_one_gear();
    }
    sim.set_effort(effort);
    let rides = RideThread::start().unwrap();
    let app = {
        let _inside = shared.enter();
        let mut options = common::options(&root, &sim, common::clock(common::TODAY));
        options.devices =
            DeviceSource::Other(Arc::new(Elsewhere(sim.clone(), world.handle().clone())));
        options.rides = Some(rides.handle().clone());
        App::attach(options).unwrap()
    };
    let begun = shared.block_on(async {
        for value in [ProfileValue::Ftp(250), ProfileValue::Weight(70.0)] {
            app.set_figure(value, None).await.unwrap();
        }
        app.set_setting(VIRTUAL_GEARS.spec.key, SettingValue::Bool(gears))
            .await
            .unwrap();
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
        app.choose(choice).await.unwrap();
        app.start_ride().await.unwrap();
        while sim.load().is_none() {
            tokio::time::sleep(secs(0.01)).await;
        }
        tokio::time::Instant::now()
    });
    std::thread::sleep(secs(14.0));
    let hold = |runtime: &Handle, count: usize, seconds: f64| {
        for _ in 0..count {
            // On the thread itself, as a call that blocks in a task.
            runtime.spawn(async move { std::thread::sleep(secs(seconds)) });
        }
    };
    match held {
        Held::Nobody => {}
        Held::Ride(seconds) => hold(rides.handle(), 1, seconds),
        Held::Others(seconds) => hold(shared.handle(), 2, seconds),
    }
    let from = Instant::now();
    for half in 0..28 {
        script(&app, &sim, half);
        let next = secs(f64::from(half + 1) / 2.0);
        std::thread::sleep(next.saturating_sub(from.elapsed()));
    }
    let seen = look(&sim, begun, 13.5);
    app.act(RideAction::Save);
    shared.block_on(app.close());
    shared.shutdown_timeout(secs(5.0));
    drop(rides);
    seen
}

/// The most that may come with one order.
#[derive(Clone, Copy)]
enum Most {
    /// 60 W and a little for how they are measured.
    Bound,
    /// Two seconds of it, at two percent a second.
    RoadsPace,
    /// What it is without being held.
    AsNeverHeld,
}

fn compare(
    name: &str,
    most: Most,
    choice: impl Fn() -> RideChoice + Sync,
    gears: bool,
    effort: f64,
    script: Script,
) {
    let ways = [
        Held::Nobody,
        Held::Ride(2.0),
        Held::Ride(5.0),
        Held::Others(5.0),
    ];
    let choice = &choice;
    let all: Vec<Seen> = std::thread::scope(|scope| {
        let rides =
            ways.map(|held| scope.spawn(move || ride(choice(), gears, effort, held, script)));
        rides.into_iter().map(|ride| ride.join().unwrap()).collect()
    });
    for (held, seen) in ways.iter().zip(&all) {
        println!(
            "{name} | {held:?} | step {:.0} W | in a second {:.0} W | {} orders",
            seen.step, seen.second, seen.orders
        );
        if std::env::var_os("COACH_SHOW_ORDERS").is_some() {
            println!("{}", seen.trace);
        }
    }
    for (held, seen) in ways.iter().zip(&all).skip(1) {
        let limit = match most {
            Most::Bound => 66.0,
            // Four percent, at 45 km/h of the wheel.
            Most::RoadsPace => 0.04 * 80.0 * 9.806_65 * 12.5,
            Most::AsNeverHeld => 1.1 * all[0].step,
        };
        assert!(seen.step <= limit, "{name}, {held:?}:\n{}", seen.trace);
    }
}

fn harder(app: &App, steps: i16) {
    app.act(RideAction::Harder(steps));
}

#[test]
fn a_harder_slope_and_harder_gears_with_virtual_gears() {
    let script: Script = |app, _, half| match half {
        1 => harder(app, 60),
        3 => (0..6).for_each(|_| app.act(RideAction::Shift { by: 1 })),
        _ => {}
    };
    compare(
        "virtual gears",
        Most::Bound,
        || RideChoice::Slope(1.0),
        true,
        230.0,
        script,
    );
}

#[test]
fn legs_that_rest_and_push_while_the_ride_stands_still_with_virtual_gears() {
    let script: Script = |app, sim, half| match half {
        0 => harder(app, 50),
        1 => sim.set_cadence(0.0),
        6 => {
            sim.set_effort(330.0);
            sim.set_cadence(88.0);
        }
        _ => {}
    };
    compare(
        "rest, virtual gears",
        Most::Bound,
        || RideChoice::Slope(2.0),
        true,
        200.0,
        script,
    );
}

#[test]
fn a_harder_slope_and_a_rest_with_real_gears() {
    let script: Script = |app, sim, half| match half {
        1 => harder(app, 60),
        3 => sim.set_cadence(0.0),
        7 => sim.set_cadence(90.0),
        _ => {}
    };
    let only_harder: Script = |app, _, half| {
        if half == 1 {
            harder(app, 60);
        }
    };
    let slope = || RideChoice::Slope(1.0);
    compare(
        "real gears, no rest",
        Most::RoadsPace,
        slope,
        false,
        230.0,
        only_harder,
    );
    compare(
        "real gears",
        Most::RoadsPace,
        || RideChoice::Slope(1.0),
        false,
        230.0,
        script,
    );
}

#[test]
fn a_step_of_a_workout_that_comes_while_the_ride_stands_still() {
    let script: Script = |_, sim, half| match half {
        2 => sim.set_cadence(0.0),
        6 => sim.set_cadence(80.0),
        _ => {}
    };
    let workout = || {
        let workout = Workout::new("Steps")
            .step(Step::new(secs(16.0), Target::percent(40.0)))
            .step(Step::new(secs(60.0), Target::percent(110.0)));
        RideChoice::Given(Box::new(workout))
    };
    compare(
        "a workout",
        Most::AsNeverHeld,
        workout,
        false,
        200.0,
        script,
    );
}

#[test]
fn a_pause_and_a_resume_asked_while_the_ride_stands_still() {
    let script: Script = |app, _, half| match half {
        1 => harder(app, 60),
        2 => app.act(RideAction::Pause),
        5 => app.act(RideAction::Resume),
        _ => {}
    };
    compare(
        "pause, virtual gears",
        Most::Bound,
        || RideChoice::Slope(1.0),
        true,
        230.0,
        script,
    );
    compare(
        "pause, real gears",
        Most::RoadsPace,
        || RideChoice::Slope(1.0),
        false,
        230.0,
        script,
    );
}
