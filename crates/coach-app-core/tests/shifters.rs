//! A pod of shifters from the search on the devices page into a ride.

#![allow(clippy::unwrap_used, clippy::panic, clippy::expect_used)]

mod common;

use std::time::Duration;

use coach_app_core::devices::Connection;
use coach_app_core::prepare::RideChoice;
use coach_app_core::ride::RideAction;
use coach_core::sample::Capability;
use coach_core::workout::{Step, Target, Workout};
use coach_devices::button::{Button, Shift};
use coach_devices::control::Load;
use coach_devices::device::DeviceEvent;
use coach_devices::transport::sim::{CLICK_LEFT, CLICK_RIGHT, SimTransport};
use common::{Bench, TODAY, clock, open};

const POD: &str = "Zwift Click, right (+)";

/// An app that has found and remembered the trainer, the pedals, the strap and the right
/// pod.
async fn with_pod() -> Bench {
    let root = tempfile::tempdir().unwrap();
    let sim = SimTransport::new(3).with_shifters();
    let app = open(&root, &sim, clock(TODAY));
    let bench = Bench { app, sim, root };
    bench.set_rider(190).await;

    bench.app.search_devices().await.unwrap();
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
    bench.app.stop_search().await.unwrap();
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
    bench
}

#[tokio::test(start_paused = true)]
async fn a_pod_is_found_remembered_and_heard_in_a_ride() {
    let bench = with_pod().await;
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

impl Bench {
    /// The rider holds a button of the pod for so long.
    async fn press(&self, button: Button, held: Duration) {
        self.sim.press(CLICK_RIGHT, button, true);
        tokio::time::sleep(held).await;
        self.sim.press(CLICK_RIGHT, button, false);
        tokio::time::sleep(Duration::from_secs(1)).await;
    }

    fn gear(&self) -> Option<usize> {
        self.live().gears?.index
    }
}

#[tokio::test(start_paused = true)]
async fn the_pod_shifts_the_gears_and_leaves_a_workout_alone() {
    let bench = with_pod().await;
    let tap = Duration::from_millis(100);
    bench.app.choose(RideChoice::Free).await.unwrap();
    bench.app.start_ride().await.unwrap();
    bench.ride_for(Duration::from_secs(10)).await;
    let first = bench.gear().unwrap();
    bench.press(Button::Plus, tap).await;
    assert_eq!(bench.gear(), Some(first + 1));
    bench.press(Button::Plus, Duration::from_secs(4)).await;
    assert_eq!(bench.gear(), Some(first + 2));
    bench.press(Button::B, tap).await;
    assert_eq!(bench.gear(), Some(first + 1));
    bench.press(Button::Y, tap).await;
    assert_eq!(bench.gear(), Some(first + 1));
    bench.app.act(RideAction::Save);
    bench.end().await;
    bench.app.leave_ride();

    let steady =
        Workout::new("Steady").step(Step::new(Duration::from_secs(600), Target::percent(80.0)));
    let ride = RideChoice::Given(Box::new(steady));
    bench.app.choose(ride).await.unwrap();
    bench.app.start_ride().await.unwrap();
    bench.ride_for(Duration::from_secs(30)).await;
    let held = bench.sim.load();
    assert!(matches!(held, Some(Load::Power(_))), "{held:?}");
    for _ in 0..5 {
        bench.press(Button::Plus, tap).await;
        let load = bench.sim.load();
        assert!(matches!(load, Some(Load::Power(_))), "{load:?}");
    }
    let live = bench.live();
    assert_eq!((live.gears, live.alerts.len()), (None, 0));
    bench.app.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_pod_that_zwift_has_locked_says_so() {
    let bench = with_pod().await;
    let app = &bench.app;
    app.search_devices().await.unwrap();
    let mut devices = app.devices();
    let is_left = |name: &str| name.starts_with("Zwift Click, left");
    let found = devices.until(|state| state.nearby.iter().any(|near| is_left(&near.name)));
    let found = found.await.unwrap();
    let left = found
        .nearby
        .iter()
        .find(|near| is_left(&near.name))
        .unwrap();
    app.remember_device(&*left.address).await.unwrap();
    app.stop_search().await.unwrap();
    let card = || {
        let state = app.devices().latest();
        let mut cards = state.remembered.iter();
        cards.find(|card| is_left(&card.name)).unwrap().clone()
    };
    tokio::time::sleep(Duration::from_secs(20)).await;
    assert_eq!(card().problem_text, None);
    tokio::time::sleep(Duration::from_secs(60)).await;
    let why = card().problem_text.unwrap();
    assert!(why.starts_with("Locked by Zwift"), "{why}");
    assert_eq!(card().connection, Connection::Connected);
    // Connected anew after Zwift has unlocked it.
    bench.sim.unlock(CLICK_LEFT);
    bench.sim.drop_link(CLICK_LEFT);
    tokio::time::sleep(Duration::from_secs(120)).await;
    assert_eq!(card().problem_text, None);
    app.close().await;
}
