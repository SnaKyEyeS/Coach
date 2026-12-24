//! A pod of shifters from the search on the devices page into a ride.

#![allow(clippy::unwrap_used, clippy::panic, clippy::expect_used)]

mod common;

use std::time::Duration;

use coach_app_core::devices::Connection;
use coach_app_core::prepare::RideChoice;
use coach_core::sample::Capability;
use coach_devices::button::{Button, Shift};
use coach_devices::device::DeviceEvent;
use coach_devices::transport::sim::{CLICK_RIGHT, SimTransport};
use common::{Bench, TODAY, clock, open};

const POD: &str = "Zwift Click, right (+)";

#[tokio::test(start_paused = true)]
async fn a_pod_is_found_remembered_and_heard_in_a_ride() {
    let root = tempfile::tempdir().unwrap();
    let sim = SimTransport::new(3).with_shifters();
    let app = open(&root, &sim, clock(TODAY));
    let bench = Bench { app, sim, root };
    bench.set_rider(190).await;

    bench.app.search_devices();
    let mut devices = bench.app.devices();
    let found = devices.until(|state| state.nearby.len() == 6).await;
    let nearby = found.unwrap().nearby.to_vec();
    let pod = nearby.iter().find(|near| near.name == POD).unwrap();
    assert_eq!(pod.kind_text, "Shifter");
    assert_eq!(pod.offers.len(), 1);
    // The trainer, the pedals and the strap, and the pod.
    let trio = nearby.iter().filter(|near| near.name.starts_with("SIM"));
    for near in trio.chain([pod]) {
        bench.app.remember_device(&*near.address).await.unwrap();
    }
    bench.app.stop_search();
    let connected = devices
        .until(|state| {
            let mut cards = state.remembered.iter();
            state.remembered.len() == 4 && cards.all(|c| c.connection == Connection::Connected)
        })
        .await;
    let cards = connected.unwrap().remembered.to_vec();
    let card = cards.iter().find(|card| card.name == POD).unwrap();
    assert_eq!(card.kind_text, "Shifter");
    assert_eq!(card.used_as_text, "Shifts gears");
    assert!(card.use_offers.is_empty());

    bench.app.choose(RideChoice::Free).await.unwrap();
    bench.app.start_ride().await.unwrap();
    // Long enough for the pod to be restarted meanwhile: no matter for the ride.
    bench.ride_for(Duration::from_secs(150)).await;
    let live = bench.app.live_ride().latest();
    assert_eq!(live.ride.as_ref().unwrap().alerts.len(), 0);

    let mut heard = bench.app.hub().listen();
    tokio::time::sleep(Duration::from_secs(10)).await;
    bench.sim.press(CLICK_RIGHT, Button::Plus, true);
    tokio::time::sleep(Duration::from_millis(100)).await;
    bench.sim.press(CLICK_RIGHT, Button::Plus, false);
    tokio::time::sleep(Duration::from_secs(1)).await;
    let events = std::iter::from_fn(|| heard.try_recv().ok());
    let shifts: Vec<Shift> = events
        .filter_map(|event| match event {
            DeviceEvent::Button { change, .. } => change.shift(),
            _ => None,
        })
        .collect();
    assert_eq!(shifts, [Shift::Up]);
    let known = bench.app.hub().known();
    let pod = known.iter().find(|device| device.name == POD).unwrap();
    assert_eq!(pod.capabilities, [Capability::Buttons]);
    bench.app.close().await;
}
