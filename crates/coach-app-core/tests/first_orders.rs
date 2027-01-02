//! What a trainer is told by a ride that starts as soon as its devices are chosen. The
//! orders are those of before a device was written down in the command that chooses it
//! (issue 144): when the store is written decides nothing of a ride.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::fmt::Write;
use std::time::Duration;

use coach_app_core::App;
use coach_app_core::command::Command;
use coach_app_core::ftp_test::FtpProtocol;
use coach_app_core::prepare::{Place, RideChoice};
use coach_app_core::ride::RideAction;
use coach_core::model::DeviceRole;
use coach_core::workout::{Step, Target, Workout};
use coach_devices::hub::{DeviceState, Link};
use coach_devices::transport::sim::{SimTransport, TRAINER};
use common::{Bench, make_worlds};

/// The simulated legs turn from the start. What is told after this, about when the ride is
/// ended here, may fall on either side of a second.
const COMPARED: Duration = Duration::from_secs(60);

/// The devices of a ride with their roles, and every write to the trainer in its first
/// minute: after how many milliseconds of pedalling, and the bytes.
async fn orders_of(ride: RideChoice) -> String {
    orders_in(Bench::new(), ride, None).await
}

/// Waits until the three devices are connected, each with its role, as the hub has it.
///
/// The orders are stamped from when the simulated legs began, and tokio's clock here moves
/// on whenever everything waits: what is waited for before a ride must be there the moment
/// it is true. The hub's states are. What the app shows of the devices follows by a job,
/// a moment later.
async fn connected(app: &App) {
    let mut states = app.hub().states();
    let there = states.wait_for(|states| {
        let is_ready =
            |state: &DeviceState| state.link == Link::Connected && !state.known.roles.is_empty();
        states.len() == 3 && states.iter().all(is_ready)
    });
    there.await.unwrap();
}

/// Searches, and remembers what is found.
async fn remember_around(app: &App) {
    app.search_devices().await.unwrap();
    let mut devices = app.devices();
    let around = devices.until(|state| state.nearby.len() == 3).await;
    for near in around.unwrap().nearby.iter() {
        app.remember_device(&*near.address).await.unwrap();
    }
}

async fn orders_in(bench: Bench, ride: RideChoice, place: Option<Place>) -> String {
    bench.set_rider(190).await;
    let app = &bench.app;
    app.choose(ride).await.unwrap();
    if let Some(place) = place {
        app.choose_place(place).await.unwrap();
    }
    remember_around(app).await;
    connected(app).await;
    app.start_ride().await.unwrap();
    bench.ride_for(COMPARED).await;
    let mut told = String::new();
    for device in app.hub().known() {
        let roles: &[DeviceRole] = &device.roles;
        writeln!(told, "{} {roles:?}", device.name).unwrap();
    }
    let written = bench.sim.written(TRAINER);
    for order in written.iter().filter(|w| w.turning_for < COMPARED) {
        let bytes = order.data.iter().map(|byte| format!("{byte:02x}"));
        let bytes: String = bytes.collect();
        writeln!(told, "{} {bytes}", order.turning_for.as_millis()).unwrap();
    }
    app.act(RideAction::Save);
    bench.end().await;
    app.close().await;
    told
}

#[tokio::test(start_paused = true)]
async fn a_ride_right_after_its_devices_are_chosen_gives_the_orders_it_gave() {
    let workout = Workout::new("Steps")
        .step(Step::new(Duration::from_secs(30), Target::percent(60.0)))
        .step(Step::new(Duration::from_secs(120), Target::percent(90.0)));
    let mut told = String::new();
    for (name, ride) in [
        ("A workout", RideChoice::Given(Box::new(workout))),
        ("A slope", RideChoice::Slope(3.0)),
        ("A free ride", RideChoice::Free),
    ] {
        writeln!(told, "{name}\n{}", orders_of(ride).await).unwrap();
    }
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden/first_orders.txt");
    // By a name of its own: these are not made again with the examples of the wire. They
    // change only if a trainer is to be told something else.
    if std::env::var_os("COACH_WRITE_FIRST_ORDERS").is_some() {
        std::fs::write(path, &told).unwrap();
    }
    assert_eq!(
        told,
        std::fs::read_to_string(path).unwrap(),
        "a trainer is told something else; only if it is meant to be: \
         `COACH_WRITE_FIRST_ORDERS=1 cargo test -p coach-app-core --test first_orders`"
    );
}

/// How long the ramp is compared: its warm-up, and seven of its minutes.
const RAMP_COMPARED: Duration = Duration::from_secs(720);

/// Every write to the trainer from here on, of those told before the legs had turned for
/// so long: after how many milliseconds of pedalling, and the bytes.
fn written_within(bench: &Bench, from: usize, within: Duration) -> String {
    let written = bench.sim.written(TRAINER);
    let mut told = String::new();
    for order in written.iter().skip(from).filter(|w| w.turning_for < within) {
        let bytes = order.data.iter().map(|byte| format!("{byte:02x}"));
        let bytes: String = bytes.collect();
        writeln!(told, "{} {bytes}", order.turning_for.as_millis()).unwrap();
    }
    told
}

/// A ramp test of a rider who has no FTP: what a trainer is told does not depend on what
/// is made of the ride afterwards. Ridden through, and taken up again after a crash.
#[tokio::test(start_paused = true)]
async fn a_ramp_without_an_ftp_gives_the_orders_it_gave() {
    let bench = Bench::new();
    let app = &bench.app;
    remember_around(app).await;
    app.stop_search().await.unwrap();
    connected(app).await;
    app.choose(RideChoice::FtpTest(FtpProtocol::Ramp))
        .await
        .unwrap();
    app.start_ride().await.unwrap();
    bench.ride_for(RAMP_COMPARED).await;
    let mut told = format!(
        "Ridden\n{}",
        written_within(&bench, 0, RAMP_COMPARED - Duration::from_secs(5))
    );

    let root = bench.crashed();
    let sim = SimTransport::new(3);
    let app = common::open(&root, &sim, common::clock(common::TODAY));
    let again = Bench { app, sim, root };
    let mut launched = again.app.launched();
    let ready = launched.until(|state| {
        let ride = state.unfinished.first();
        ride.is_some_and(|ride| ride.carrying_on.is_some())
    });
    let directory = ready.await.unwrap().unfinished[0].directory.clone();
    connected(&again.app).await;
    let carry_on = serde_json::json!({"carry_on": {"directory": directory, "from": "same_second"}});
    let carry_on: Command = serde_json::from_value(carry_on).unwrap();
    again.app.dispatch(carry_on).await.map(|_| ()).unwrap();
    again
        .ride_for(RAMP_COMPARED + Duration::from_secs(60))
        .await;
    writeln!(
        told,
        "Taken up again\n{}",
        written_within(&again, 0, Duration::from_secs(40))
    )
    .unwrap();
    again.app.act(RideAction::Save);
    again.end().await;
    again.app.close().await;

    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/golden/ramp_without_ftp_orders.txt"
    );
    if std::env::var_os("COACH_WRITE_FIRST_ORDERS").is_some() {
        std::fs::write(path, &told).unwrap();
    }
    assert_eq!(
        told,
        std::fs::read_to_string(path).unwrap(),
        "a trainer is told something else; only if it is meant to be: \
         `COACH_WRITE_FIRST_ORDERS=1 cargo test -p coach-app-core --test first_orders`"
    );
}

/// A free ride and a race in a world, from their start: what a trainer is told does not
/// depend on when the start is asked for, which the interface does once the world is
/// built.
#[tokio::test(start_paused = true)]
async fn a_free_ride_and_a_race_in_a_world_give_the_orders_they_gave() {
    let mut told = String::new();
    for (name, ride) in [
        ("A free ride", RideChoice::Free),
        ("A race", RideChoice::Race),
    ] {
        let bench = Bench::with(|root, options| {
            let worlds = root.path().join("worlds");
            make_worlds(&worlds);
            options.worlds = Some(worlds);
        });
        let place = Place::World("round_hill".to_owned());
        writeln!(
            told,
            "{name}\n{}",
            orders_in(bench, ride, Some(place)).await
        )
        .unwrap();
    }
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/golden/world_start_orders.txt"
    );
    if std::env::var_os("COACH_WRITE_FIRST_ORDERS").is_some() {
        std::fs::write(path, &told).unwrap();
    }
    assert_eq!(
        told,
        std::fs::read_to_string(path).unwrap(),
        "a trainer is told something else; only if it is meant to be: \
         `COACH_WRITE_FIRST_ORDERS=1 cargo test -p coach-app-core --test first_orders`"
    );
}
