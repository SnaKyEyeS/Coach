//! The simulated rider sets off whenever he starts (issue 115): every test of a trainer's load is ridden by him.

#![allow(clippy::unwrap_used, clippy::panic)]

use std::time::Duration;

use coach_core::gears::sim::RoadPlantConfig;
use coach_devices::transport::sim::{PEDALS, SimTransport};
use coach_devices::transport::{Connection, Transport};

async fn millis(millis: u64) {
    tokio::time::sleep(Duration::from_millis(millis)).await;
}

/// He rests on a trainer with one gear whose wheel stands. The pedals are connected: the simulation goes on whenever they
/// tell something, which is every second from now on, and whenever a test looks at it.
async fn at_a_standstill() -> (SimTransport, Box<dyn Connection>) {
    let sim = SimTransport::new(1).with_one_gear();
    sim.set_plant(RoadPlantConfig::default());
    let mut scan = sim.scan().await.unwrap();
    let pedals = loop {
        let found = scan.recv().await.unwrap();
        if found.name.as_deref() == Some(PEDALS) {
            break sim.connect(&found.id).await.unwrap();
        }
    };
    sim.set_cadence(0.0);
    millis(120_000).await;
    assert_eq!(sim.wheel_speed().0, 0.0);
    (sim, pedals)
}

/// Whether he pedals and the wheel turns, some seconds after he started.
fn is_off(sim: &SimTransport) -> bool {
    let (power, cadence) = sim.legs();
    power > 0.0 && cadence > 40.0 && sim.wheel_speed().0 > 4.0
}

/// At each 5 ms of the sensors' second, and so of every step of the simulation.
#[tokio::test(start_paused = true)]
async fn he_sets_off_at_any_moment_of_the_sensors_second() {
    let mut stands = Vec::new();
    for at in (0..1000).step_by(5) {
        let (sim, _pedals) = at_a_standstill().await;
        millis(at).await;
        sim.set_cadence(85.0);
        // Until some full second, at which nothing but the pedals looks.
        millis(10_000 - at).await;
        if !is_off(&sim) {
            stands.push(at);
        }
    }
    assert!(
        stands.is_empty(),
        "started at these ms he stands: {stands:?}"
    );
}

/// Looked at some ms after he started, and then every 10 ms, less than a step apart.
#[tokio::test(start_paused = true)]
async fn he_sets_off_whenever_he_is_looked_at() {
    let mut stands = Vec::new();
    for after in 1..=50 {
        let (sim, _pedals) = at_a_standstill().await;
        millis(300).await;
        sim.set_cadence(85.0);
        millis(after).await;
        for _ in 0..1000 {
            let _ = sim.legs();
            millis(10).await;
        }
        if !is_off(&sim) {
            stands.push(after);
        }
    }
    assert!(
        stands.is_empty(),
        "looked at after these ms he stands: {stands:?}"
    );
}
