//! What a trainer is told by a ride that starts as soon as its devices are chosen. The
//! orders are those of before a device was written down in the command that chooses it
//! (issue 144): when the store is written decides nothing of a ride.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::fmt::Write;
use std::time::Duration;

use coach_app_core::prepare::RideChoice;
use coach_app_core::ride::RideAction;
use coach_core::model::DeviceRole;
use coach_core::workout::{Step, Target, Workout};
use coach_devices::transport::sim::TRAINER;
use common::Bench;

/// The simulated legs turn from the start. What is told after this, about when the ride is
/// ended here, may fall on either side of a second.
const COMPARED: Duration = Duration::from_secs(60);

/// The devices of a ride with their roles, and every write to the trainer in its first
/// minute: after how many milliseconds of pedalling, and the bytes.
async fn orders_of(ride: RideChoice) -> String {
    let bench = Bench::new();
    bench.set_rider(190).await;
    let app = &bench.app;
    app.choose(ride).await.unwrap();
    app.search_devices();
    let mut devices = app.devices();
    let around = devices.until(|state| state.nearby.len() == 3).await;
    for near in around.unwrap().nearby.iter() {
        app.remember_device(&*near.address).await.unwrap();
    }
    let ready = app.preparation().until(|state| state.can_start).await;
    assert!(ready.is_some());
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
    assert_eq!(told, std::fs::read_to_string(path).unwrap());
}
