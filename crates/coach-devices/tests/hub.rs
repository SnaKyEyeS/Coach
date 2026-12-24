//! The device hub on simulated devices and on a capture, in simulated time.

#![allow(clippy::unwrap_used, clippy::panic, clippy::expect_used)]

use std::sync::Arc;
use std::time::Duration;

use coach_core::sample::{Capability, SourceId};
use coach_core::units::Watts;
use coach_devices::capture::{CaptureWriter, CapturedDevice, read};
use coach_devices::control::{ControlError, Load, ReleaseStep, Released};
use coach_devices::device::{DeviceEvent, Notice};
use coach_devices::hub::{
    DeviceHub, DeviceRole, DeviceState, HubError, HubOptions, KnownDevice, LeaseState, Link,
    Listener, found,
};
use coach_devices::transport::replay::ReplayTransport;
use coach_devices::transport::sim::{HEART_RATE, PEDALS, SimTransport, TRAINER};
use coach_devices::transport::{Discovery, Transport};

const ALL: [&str; 3] = [TRAINER, PEDALS, HEART_RATE];

struct Bench {
    sim: SimTransport,
    hub: DeviceHub,
}

async fn seconds(seconds: u64) {
    tokio::time::sleep(Duration::from_secs(seconds)).await;
}

async fn millis(millis: u64) {
    tokio::time::sleep(Duration::from_millis(millis)).await;
}

/// The three devices around, by a scan of the hub.
async fn discover(hub: &DeviceHub) -> Vec<Discovery> {
    let mut scan = hub.scan().await.unwrap();
    let mut found = Vec::new();
    while found.len() < 3 {
        found.push(scan.recv().await.unwrap());
    }
    found
}

fn state(hub: &DeviceHub, name: &str) -> DeviceState {
    let states = hub.states();
    let state = states
        .borrow()
        .iter()
        .find(|s| s.known.name == name)
        .cloned();
    state.unwrap()
}

impl Bench {
    fn empty() -> Self {
        let sim = SimTransport::new(1);
        let hub = DeviceHub::new(Arc::new(sim.clone()), HubOptions::default());
        Self { sim, hub }
    }

    /// With the three devices known, connected or trying.
    async fn new() -> Self {
        let bench = Self::empty();
        bench.remember_all().await;
        bench
    }

    async fn remember_all(&self) {
        for discovery in discover(&self.hub).await {
            self.hub.remember(found(&discovery));
        }
        millis(100).await;
    }

    fn state(&self, name: &str) -> DeviceState {
        state(&self.hub, name)
    }

    fn source(&self, name: &str) -> SourceId {
        self.state(name).source
    }
}

fn drain(listener: &mut Listener) -> Vec<DeviceEvent> {
    std::iter::from_fn(|| listener.try_recv().ok()).collect()
}

fn notices(events: &[DeviceEvent]) -> Vec<(SourceId, Notice)> {
    events
        .iter()
        .filter_map(|event| match event {
            DeviceEvent::Notice { source, notice, .. } => Some((*source, notice.clone())),
            _ => None,
        })
        .collect()
}

// ---- Finding and remembering -----------------------------------------------------

#[tokio::test(start_paused = true)]
async fn what_a_scan_finds_is_connected_and_shown() {
    let bench = Bench::empty();
    assert!(bench.hub.states().borrow().is_empty());
    bench.remember_all().await;
    seconds(3).await;
    for name in ALL {
        let state = bench.state(name);
        assert_eq!(state.link, Link::Connected, "{name}");
        assert_eq!(state.lease, LeaseState::Free);
        assert!(state.known.last_seen.is_some());
        assert!(bench.sim.is_connected(name));
    }
    let trainer = bench.state(TRAINER);
    assert!(trainer.can(Capability::TrainerControl));
    assert_eq!(trainer.power_range.unwrap().maximum, Watts(1800));
    assert!(trainer.readings.power.is_some());
    assert_eq!(bench.state(PEDALS).known.battery_percent, Some(87));
    assert!(bench.state(HEART_RATE).readings.heart_rate.is_some());
}

#[tokio::test(start_paused = true)]
async fn records_survive_a_restart() {
    let bench = Bench::new().await;
    for (role, name) in [
        (DeviceRole::Trainer, TRAINER),
        (DeviceRole::PowerReference, PEDALS),
        (DeviceRole::Cadence, PEDALS),
        (DeviceRole::HeartRate, HEART_RATE),
    ] {
        bench.hub.assign(role, Some(bench.source(name))).unwrap();
    }
    seconds(2).await;
    bench.hub.close().await;
    let kept: Vec<KnownDevice> = bench.hub.known();
    assert_eq!(
        kept[1].roles,
        [DeviceRole::PowerReference, DeviceRole::Cadence]
    );
    for name in ALL {
        assert!(!bench.sim.is_connected(name), "{name}");
    }

    // The next run of the app, with one device asleep.
    bench.sim.fail_connects(PEDALS, 3);
    let hub = DeviceHub::new(Arc::new(bench.sim.clone()), HubOptions::default());
    for device in kept.clone() {
        hub.remember(device);
    }
    millis(100).await;
    assert_eq!(state(&hub, TRAINER).link, Link::Connected);
    let pedals = state(&hub, PEDALS);
    assert_eq!((pedals.link, pedals.failures), (Link::Connecting, 1));
    assert!(pedals.error.is_some());
    // Known before it is there.
    assert_eq!(pedals.known, kept[1]);
    seconds(10).await;
    let pedals = state(&hub, PEDALS);
    assert_eq!((pedals.link, pedals.failures), (Link::Connected, 0));
}

#[tokio::test(start_paused = true)]
async fn a_role_belongs_to_one_device_that_can_fill_it() {
    let bench = Bench::new().await;
    let (trainer, pedals) = (bench.source(TRAINER), bench.source(PEDALS));
    let role = DeviceRole::PowerReference;
    bench.hub.assign(role, Some(trainer)).unwrap();
    bench.hub.assign(role, Some(pedals)).unwrap();
    assert!(!bench.state(TRAINER).known.roles.contains(&role));
    assert_eq!(bench.state(PEDALS).known.roles, [role]);
    let strap = Some(bench.source(HEART_RATE));
    assert_eq!(bench.hub.assign(role, strap), Err(HubError::Incapable));
    let unknown = Some(SourceId(99));
    assert_eq!(bench.hub.assign(role, unknown), Err(HubError::Unknown));
    assert_eq!(bench.state(PEDALS).known.roles, [role]);
    // Also when it comes with a record.
    let mut record = bench.state(TRAINER).known;
    record.roles = vec![role];
    assert_eq!(bench.hub.remember(record), trainer);
    assert_eq!(bench.state(PEDALS).known.roles, []);
    bench.hub.assign(role, None).unwrap();
    assert_eq!(bench.state(TRAINER).known.roles, []);
}

#[tokio::test(start_paused = true)]
async fn an_absent_device_is_tried_less_and_less_and_at_once_when_heard() {
    let bench = Bench::empty();
    bench.sim.fail_connects(HEART_RATE, 1000);
    bench.remember_all().await;
    seconds(300).await;
    let failures = bench.state(HEART_RATE).failures;
    // After 1, 2, 4, 8 and 16 s, then every 30 s.
    assert!((12..=17).contains(&failures), "{failures}");
    bench.sim.fail_connects(HEART_RATE, 0);
    let _scan = bench.hub.scan().await.unwrap();
    millis(100).await;
    assert_eq!(bench.state(HEART_RATE).link, Link::Connected);
}

// ---- Losing and letting go -------------------------------------------------------

#[tokio::test(start_paused = true)]
async fn a_lost_device_comes_back_by_itself() {
    let bench = Bench::new().await;
    seconds(3).await;
    let source = bench.source(PEDALS);
    bench.sim.fail_connects(PEDALS, 2);
    bench.sim.drop_link(PEDALS);
    millis(1100).await;
    let state = bench.state(PEDALS);
    assert_eq!((state.link, state.failures), (Link::Lost, 1));
    // What it said last no longer holds; what it is does.
    assert_eq!(state.readings.power, None);
    assert_eq!(state.known.battery_percent, Some(87));
    seconds(10).await;
    let state = bench.state(PEDALS);
    assert_eq!((state.link, state.failures), (Link::Connected, 0));
    assert_eq!(state.source, source);
    assert!(state.readings.power.is_some());
}

#[tokio::test(start_paused = true)]
async fn a_device_can_be_let_go_taken_back_and_forgotten() {
    let bench = Bench::new().await;
    let source = bench.source(HEART_RATE);
    let mut listener = bench.hub.listen();
    bench.hub.disconnect(source).unwrap();
    seconds(60).await;
    assert_eq!(bench.state(HEART_RATE).link, Link::Off);
    assert!(!bench.sim.is_connected(HEART_RATE));
    assert_eq!(
        notices(&drain(&mut listener)).last(),
        Some(&(source, Notice::Lost))
    );
    bench.hub.connect(source).unwrap();
    millis(100).await;
    // Off and on in one go: the second waits for the first.
    bench.hub.disconnect(source).unwrap();
    bench.hub.connect(source).unwrap();
    millis(100).await;
    assert_eq!(bench.state(HEART_RATE).link, Link::Connected);
    assert_eq!(bench.state(HEART_RATE).failures, 0);

    bench.hub.forget(source).unwrap();
    seconds(1).await;
    assert!(!bench.sim.is_connected(HEART_RATE));
    assert_eq!(bench.hub.known().len(), 2);
    assert_eq!(bench.hub.connect(source), Err(HubError::Unknown));
    assert_eq!(bench.hub.forget(source), Err(HubError::Unknown));
}

#[tokio::test(start_paused = true)]
async fn letting_go_gives_up_a_connection_attempt() {
    let bench = Bench::empty();
    bench.sim.delay_connects(TRAINER, Duration::from_secs(20));
    bench.remember_all().await;
    seconds(5).await;
    bench.hub.disconnect(bench.source(TRAINER)).unwrap();
    seconds(60).await;
    assert_eq!(bench.state(TRAINER).link, Link::Off);
    assert!(!bench.sim.is_connected(TRAINER));
}

// ---- Listening -------------------------------------------------------------------

#[tokio::test(start_paused = true)]
async fn every_listener_gets_everything_from_the_present_state_on() {
    let bench = Bench::new().await;
    let mut early = bench.hub.listen();
    let gone = bench.hub.listen();
    seconds(3).await;
    drop(gone);
    bench.sim.fail_connects(HEART_RATE, 1000);
    bench.sim.drop_link(HEART_RATE);
    millis(100).await;
    drain(&mut early);
    let mut late = bench.hub.listen();
    // The one who comes late first hears how things are.
    let greeting = drain(&mut late);
    assert_eq!(
        notices(&greeting),
        [
            (bench.source(TRAINER), Notice::Connected),
            (bench.source(PEDALS), Notice::Connected),
            (bench.source(HEART_RATE), Notice::Lost),
        ]
    );
    let pedals = bench.source(PEDALS);
    assert!(greeting.iter().any(|event| matches!(
        event,
        DeviceEvent::Battery { source, percent: 87, .. } if *source == pedals
    )));
    seconds(5).await;
    let (early, late) = (drain(&mut early), drain(&mut late));
    assert!(early.len() > 20);
    assert_eq!(early, late);
}

#[tokio::test(start_paused = true)]
async fn listeners_end_with_the_hub() {
    let Bench { sim, hub } = Bench::new().await;
    let mut listener = hub.listen();
    let states = hub.states();
    drop(hub);
    while listener.recv().await.is_some() {}
    for name in ALL {
        assert!(!sim.is_connected(name), "{name}");
    }
    assert!(states.borrow().iter().all(|state| state.link == Link::Off));
}

// ---- The trainer's control -------------------------------------------------------

#[tokio::test(start_paused = true)]
async fn one_holder_at_a_time() {
    let bench = Bench::new().await;
    let source = bench.source(TRAINER);
    let lease = bench.hub.lease(source).await.unwrap();
    assert_eq!(lease.source(), source);
    assert_eq!(bench.state(TRAINER).lease, LeaseState::Held);
    assert_eq!(bench.hub.lease(source).await.err(), Some(HubError::InUse));
    assert_eq!(bench.hub.disconnect(source), Err(HubError::InUse));
    assert_eq!(bench.hub.forget(source), Err(HubError::InUse));
    lease.control().hold(Load::Power(Watts(150))).await.unwrap();
    assert_eq!(
        lease.release().await,
        Ok(Released::By(ReleaseStep::LevelRoad))
    );
    assert_eq!(bench.state(TRAINER).lease, LeaseState::Free);
    assert!(bench.hub.lease(source).await.is_ok());
}

#[tokio::test(start_paused = true)]
async fn only_a_connected_trainer_can_be_had() {
    let bench = Bench::new().await;
    let lease = async |source| bench.hub.lease(source).await.err();
    let (trainer, pedals) = (bench.source(TRAINER), bench.source(PEDALS));
    assert_eq!(lease(pedals).await, Some(HubError::NotATrainer));
    assert_eq!(lease(SourceId(99)).await, Some(HubError::Unknown));
    bench.sim.fail_connects(TRAINER, 1000);
    bench.sim.drop_link(TRAINER);
    millis(100).await;
    assert_eq!(lease(trainer).await, Some(HubError::NotConnected));
}

#[tokio::test(start_paused = true)]
async fn however_a_lease_ends_the_trainer_is_released_and_stays_connected() {
    for case in ["dropped", "cancelled", "panicked"] {
        let bench = Bench::new().await;
        let source = bench.source(TRAINER);
        let lease = bench.hub.lease(source).await.unwrap();
        let holder = tokio::spawn(async move {
            lease.control().hold(Load::Power(Watts(200))).await.unwrap();
            seconds(5).await;
            match case {
                "dropped" => {}
                "panicked" => panic!("asked for by the test"),
                _ => std::future::pending().await,
            }
        });
        seconds(2).await;
        assert_eq!(bench.sim.load(), Some(Load::Power(Watts(200))), "{case}");
        if case == "cancelled" {
            seconds(4).await;
            holder.abort();
        }
        let _ = holder.await;
        // The next one waits for the end of the release, not longer.
        let lease = bench.hub.lease(source).await.unwrap();
        assert_eq!(bench.sim.load(), None, "{case}");
        assert!(bench.sim.is_connected(TRAINER), "{case}");
        assert_eq!(bench.state(TRAINER).link, Link::Connected);
        lease.control().hold(Load::Power(Watts(90))).await.unwrap();
        assert_eq!(bench.sim.load(), Some(Load::Power(Watts(90))));
    }
}

#[tokio::test(start_paused = true)]
async fn a_release_during_an_outage_is_made_up_for() {
    let bench = Bench::new().await;
    let source = bench.source(TRAINER);
    let lease = bench.hub.lease(source).await.unwrap();
    lease.control().hold(Load::Power(Watts(200))).await.unwrap();
    bench.sim.fail_connects(TRAINER, 1000);
    bench.sim.drop_link(TRAINER);
    let started = tokio::time::Instant::now();
    assert_eq!(lease.release().await, Err(ControlError::NotConnected));
    assert!(started.elapsed() < Duration::from_secs(30));
    // Still loaded: the simulated trainer keeps its target, as a real one may.
    assert_eq!(bench.sim.load(), Some(Load::Power(Watts(200))));
    bench.sim.fail_connects(TRAINER, 0);
    seconds(40).await;
    assert_eq!(bench.state(TRAINER).link, Link::Connected);
    assert_eq!(bench.sim.load(), None);
}

#[tokio::test(start_paused = true)]
async fn the_hub_does_not_end_under_a_lease() {
    let Bench { sim, hub } = Bench::new().await;
    let source = state(&hub, TRAINER).source;
    let lease = hub.lease(source).await.unwrap();
    lease.control().hold(Load::Power(Watts(200))).await.unwrap();
    drop(hub);
    seconds(5).await;
    // The others are gone; the trainer is still held, by its holder.
    assert!(!sim.is_connected(PEDALS));
    assert!(sim.is_connected(TRAINER));
    assert_eq!(sim.load(), Some(Load::Power(Watts(200))));
    drop(lease);
    seconds(1).await;
    assert_eq!(sim.load(), None);
    assert!(!sim.is_connected(TRAINER));
}

#[tokio::test(start_paused = true)]
async fn closing_waits_for_a_release_under_way() {
    let bench = Bench::new().await;
    let trainer = bench.source(TRAINER);
    let lease = bench.hub.lease(trainer).await.unwrap();
    lease.control().hold(Load::Power(Watts(200))).await.unwrap();
    bench.sim.delay_responses(TRAINER, Duration::from_secs(2));
    drop(lease);
    bench.hub.close().await;
    assert_eq!(bench.sim.load(), None);
    assert!(!bench.sim.is_connected(TRAINER));
    // Closed is closed.
    let refused = bench.hub.lease(trainer).await.err();
    assert_eq!(refused, Some(HubError::NotConnected));
    bench.hub.connect(trainer).unwrap();
    seconds(5).await;
    assert!(!bench.sim.is_connected(TRAINER));
}

// ---- Capture replay --------------------------------------------------------------

/// Records the simulated devices for a while, with one link lost on the way.
async fn recording() -> Vec<u8> {
    let bench = Bench::empty();
    let mut listener = bench.hub.listen();
    bench.remember_all().await;
    seconds(10).await;
    bench.sim.fail_connects(PEDALS, 2);
    bench.sim.drop_link(PEDALS);
    seconds(20).await;
    let devices = bench.hub.known();
    let header = devices
        .iter()
        .map(|device| CapturedDevice {
            id: device.address.clone(),
            name: device.name.clone(),
        })
        .collect();
    let mut file = Vec::new();
    let mut writer = CaptureWriter::new(&mut file, header).unwrap();
    for event in drain(&mut listener) {
        let index = event.source().0 as usize;
        writer.event(&devices[index].address, &event).unwrap();
    }
    file
}

#[tokio::test(start_paused = true)]
async fn a_capture_is_played_back_through_the_hub() {
    let file = recording().await;
    let capture = read(file.as_slice()).unwrap();
    let transport: Arc<dyn Transport> = Arc::new(ReplayTransport::new(&capture.sessions[0]));
    let hub = DeviceHub::new(transport, HubOptions::default());
    let mut listener = hub.listen();
    for discovery in discover(&hub).await {
        hub.remember(found(&discovery));
    }
    seconds(5).await;
    for name in ALL {
        assert_eq!(state(&hub, name).link, Link::Connected, "{name}");
    }
    assert!(state(&hub, PEDALS).readings.power.is_some());
    assert_eq!(state(&hub, PEDALS).known.battery_percent, Some(87));
    // A trainer can be commanded, which changes nothing in what it says.
    let lease = hub.lease(state(&hub, TRAINER).source).await.unwrap();
    lease.control().hold(Load::Power(Watts(300))).await.unwrap();
    assert_eq!(
        lease.release().await,
        Ok(Released::By(ReleaseStep::LevelRoad))
    );
    let power = state(&hub, TRAINER).readings.power.unwrap().value;
    assert!(power < Watts(200));
    // The link drops where it did, and comes back.
    seconds(20).await;
    let pedals = state(&hub, PEDALS).source;
    let links: Vec<Notice> = notices(&drain(&mut listener))
        .into_iter()
        .filter(|(source, _)| *source == pedals)
        .map(|(_, notice)| notice)
        .filter(|notice| {
            matches!(
                notice,
                Notice::Connected | Notice::Lost | Notice::Reconnected
            )
        })
        .collect();
    assert_eq!(
        links,
        [Notice::Connected, Notice::Lost, Notice::Reconnected]
    );
    hub.close().await;
}
