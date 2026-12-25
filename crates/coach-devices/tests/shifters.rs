//! Shifters on the simulator: from the first word to a press, through sleep and lock.

#![allow(clippy::unwrap_used, clippy::panic, clippy::expect_used)]

use std::sync::Arc;
use std::time::Duration;

use coach_core::sample::{Capability, SourceId};
use coach_devices::button::{Button, Shift};
use coach_devices::device::{DeviceEvent, Notice};
use coach_devices::hub::{DeviceHub, HubOptions, Link, Listener, found};
use coach_devices::profile::is_usable;
use coach_devices::transport::sim::{CLICK, CLICK_LEFT, CLICK_RIGHT, SimTransport};
use coach_devices::transport::{Discovery, Transport};
use coach_devices::zwift::{self, Model};

const TAP: Duration = Duration::from_millis(120);

struct Bench {
    sim: SimTransport,
    hub: DeviceHub,
    source: SourceId,
    events: Listener,
}

async fn discover(sim: &SimTransport, name: &str) -> Discovery {
    let mut scan = sim.scan().await.unwrap();
    loop {
        let found = scan.recv().await.unwrap();
        if found.name.as_deref() == Some(name) {
            return found;
        }
    }
}

async fn wait(seconds: u64) {
    tokio::time::sleep(Duration::from_secs(seconds)).await;
}

/// A hub with one shifter, just connected.
async fn bench(name: &str) -> Bench {
    let sim = SimTransport::new(1).with_shifters();
    let hub = DeviceHub::new(Arc::new(sim.clone()), HubOptions::default());
    let source = hub.remember(found(&discover(&sim, name).await));
    wait(1).await;
    let events = hub.listen();
    Bench {
        sim,
        hub,
        source,
        events,
    }
}

impl Bench {
    async fn tap(&self, name: &str, button: Button) {
        self.sim.press(name, button, true);
        tokio::time::sleep(TAP).await;
        self.sim.press(name, button, false);
        tokio::time::sleep(TAP).await;
    }

    fn drain(&mut self) -> Vec<DeviceEvent> {
        std::iter::from_fn(|| self.events.try_recv().ok()).collect()
    }

    fn shifts(&mut self) -> Vec<Shift> {
        let events = self.drain();
        let shift = |event: &DeviceEvent| match event {
            DeviceEvent::Button { change, .. } => change.shift(),
            _ => None,
        };
        events.iter().filter_map(shift).collect()
    }

    fn notices(&mut self) -> Vec<Notice> {
        let events = self.drain();
        let notice = |event: DeviceEvent| match event {
            DeviceEvent::Notice { notice, .. } => Some(notice),
            _ => None,
        };
        events.into_iter().filter_map(notice).collect()
    }

    fn link(&self) -> Link {
        self.hub.states().borrow()[0].link
    }
}

#[tokio::test(start_paused = true)]
async fn a_scan_tells_the_kinds_apart() {
    let sim = SimTransport::new(1).with_shifters();
    for (name, model) in [
        (CLICK, Model::Click),
        (CLICK_RIGHT, Model::V2Right),
        (CLICK_LEFT, Model::V2Left),
    ] {
        let discovery = discover(&sim, name).await;
        assert_eq!(zwift::model(&discovery), Some(model));
        assert!(is_usable(&discovery));
        assert_eq!(found(&discovery).name, model.name());
    }
}

#[tokio::test(start_paused = true)]
async fn presses_shift_once_each() {
    let mut bench = bench(CLICK).await;
    let device = bench.hub.states().borrow()[0].clone();
    assert_eq!(device.source, bench.source);
    assert_eq!(device.known.capabilities, [Capability::Buttons]);
    assert_eq!(bench.sim.control_writes(CLICK), [b"RideOn"]);
    bench.tap(CLICK, Button::Plus).await;
    bench.tap(CLICK, Button::Plus).await;
    bench.tap(CLICK, Button::Minus).await;
    assert_eq!(bench.shifts(), [Shift::Up, Shift::Up, Shift::Down]);
}

#[tokio::test(start_paused = true)]
async fn the_right_pod_alone_shifts_both_ways() {
    let mut bench = bench(CLICK_RIGHT).await;
    bench.tap(CLICK_RIGHT, Button::Plus).await;
    bench.tap(CLICK_RIGHT, Button::B).await;
    bench.tap(CLICK_RIGHT, Button::Y).await;
    assert_eq!(bench.shifts(), [Shift::Up, Shift::Down]);
}

#[tokio::test(start_paused = true)]
async fn silence_is_no_fault_of_a_click() {
    let mut bench = bench(CLICK).await;
    bench.sim.mute(CLICK, true);
    wait(600).await;
    assert_eq!(bench.notices(), [Notice::Connected]);
    bench.sim.mute(CLICK, false);
    bench.tap(CLICK, Button::Plus).await;
    assert_eq!(bench.shifts(), [Shift::Up]);
}

/// Without the restart it would be asleep after a minute, and a press would do nothing
/// but wake it.
#[tokio::test(start_paused = true)]
async fn the_right_pod_is_kept_awake() {
    let mut bench = bench(CLICK_RIGHT).await;
    wait(40).await;
    bench.tap(CLICK_RIGHT, Button::Plus).await;
    wait(40).await;
    // The press has put it off.
    assert_eq!(bench.sim.connections(CLICK_RIGHT), 1);
    wait(600).await;
    let restarts = bench.sim.control_writes(CLICK_RIGHT);
    let restarts = restarts.iter().filter(|data| **data == [0x18]).count();
    assert!((9..=12).contains(&restarts), "{restarts}");
    assert!(!bench.notices().contains(&Notice::Mute));
    wait(5).await;
    assert_eq!(bench.link(), Link::Connected);
    bench.tap(CLICK_RIGHT, Button::Plus).await;
    assert_eq!(bench.shifts(), [Shift::Up]);
}

/// Zwift's lock is left as it is: nothing is sent to get round it.
#[tokio::test(start_paused = true)]
async fn the_left_pod_falls_silent_when_it_is_locked() {
    let mut bench = bench(CLICK_LEFT).await;
    let is_locked = |bench: &Bench| bench.hub.states().borrow()[0].is_locked;
    bench.tap(CLICK_LEFT, Button::Minus).await;
    assert_eq!(bench.shifts(), [Shift::Down]);
    assert!(!is_locked(&bench));
    wait(120).await;
    // It says so itself.
    assert!(is_locked(&bench));
    bench.tap(CLICK_LEFT, Button::Minus).await;
    assert_eq!(bench.shifts(), []);
    assert_eq!(bench.link(), Link::Connected);
    let written = bench.sim.control_writes(CLICK_LEFT);
    assert_eq!(written, [b"RideOn".to_vec(), vec![0xFF, 0x04, 0x00]]);
    // Of a link that is gone nothing is known.
    bench.sim.drop_link(CLICK_LEFT);
    wait(1).await;
    assert!(!is_locked(&bench));
}

/// Both pods of a v2 in one hub, the left one unlocked by Zwift or not.
async fn pair(is_unlocked: bool) -> Bench {
    let bench = bench(CLICK_RIGHT).await;
    if is_unlocked {
        bench.sim.unlock(CLICK_LEFT);
    }
    let left = discover(&bench.sim, CLICK_LEFT).await;
    bench.hub.remember(found(&left));
    wait(1).await;
    bench
}

fn restarts(sim: &SimTransport) -> usize {
    let written = sim.control_writes(CLICK_RIGHT);
    written.iter().filter(|data| **data == [0x18]).count()
}

/// The owner's first try (2026-12-24): the right pod was restarted every minute, and
/// what he pressed meanwhile was lost.
#[tokio::test(start_paused = true)]
async fn a_pair_is_never_restarted_and_counts_each_press_once() {
    let mut bench = pair(true).await;
    for _ in 0..10 {
        wait(120).await;
        bench.tap(CLICK_RIGHT, Button::Plus).await;
        bench.tap(CLICK_LEFT, Button::Minus).await;
        bench.tap(CLICK_RIGHT, Button::B).await;
        assert_eq!(bench.shifts(), [Shift::Up, Shift::Down, Shift::Down]);
    }
    assert_eq!(restarts(&bench.sim), 0);
    assert_eq!(bench.sim.connections(CLICK_RIGHT), 1);
}

/// Through the time it connects again: no press lost, none counted twice.
#[tokio::test(start_paused = true)]
async fn the_left_pod_stands_in_while_the_right_one_has_no_link() {
    let mut bench = pair(true).await;
    bench
        .sim
        .delay_connects(CLICK_RIGHT, Duration::from_secs(3));
    bench.sim.drop_link(CLICK_RIGHT);
    tokio::time::sleep(TAP).await;
    for _ in 0..40 {
        bench.tap(CLICK_RIGHT, Button::Plus).await;
    }
    wait(1).await;
    assert_eq!(bench.shifts(), [Shift::Up; 40]);
    assert_eq!(bench.sim.connections(CLICK_RIGHT), 2);
}

#[tokio::test(start_paused = true)]
async fn a_right_pod_that_sleeps_all_the_same_is_fetched_by_a_press() {
    let mut bench = pair(true).await;
    bench.sim.make_sleepy(CLICK_RIGHT);
    wait(600).await;
    assert!(!bench.sim.is_connected(CLICK_RIGHT));
    bench.tap(CLICK_RIGHT, Button::Plus).await;
    assert_eq!(bench.shifts(), [Shift::Up]);
    wait(2).await;
    assert!(bench.sim.is_connected(CLICK_RIGHT));
    bench.tap(CLICK_RIGHT, Button::Plus).await;
    assert_eq!(bench.shifts(), [Shift::Up]);
}

/// It keeps its link and says nothing: one press shows that, and is lost.
#[tokio::test(start_paused = true)]
async fn a_deaf_right_pod_is_connected_anew() {
    let mut bench = pair(true).await;
    bench.sim.mute(CLICK_RIGHT, true);
    bench.tap(CLICK_RIGHT, Button::Plus).await;
    wait(3).await;
    assert_eq!(bench.shifts(), []);
    bench.sim.mute(CLICK_RIGHT, false);
    wait(3).await;
    assert_eq!(bench.sim.connections(CLICK_RIGHT), 2);
    assert_eq!(restarts(&bench.sim), 0);
    bench.tap(CLICK_RIGHT, Button::Plus).await;
    assert_eq!(bench.shifts(), [Shift::Up]);
}

#[tokio::test(start_paused = true)]
async fn a_locked_left_pod_does_not_hold_the_right_one_up() {
    let mut bench = pair(false).await;
    wait(300).await;
    bench.tap(CLICK_RIGHT, Button::Plus).await;
    bench.tap(CLICK_RIGHT, Button::B).await;
    assert_eq!(bench.shifts(), [Shift::Up, Shift::Down]);
    assert_eq!(restarts(&bench.sim), 0);
    // Without the left pod it has to be kept awake again.
    let left = bench.hub.states().borrow()[1].source;
    bench.hub.forget(left).unwrap();
    wait(300).await;
    assert!(restarts(&bench.sim) >= 4);
}
