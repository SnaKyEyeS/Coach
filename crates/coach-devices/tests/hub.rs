//! The device hub on simulated devices and on a capture, in simulated time.

#![allow(clippy::unwrap_used, clippy::panic, clippy::expect_used)]

use std::fs;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use coach_core::gatt::characteristic as ch;
use coach_core::sample::{Capability, SourceId};
use coach_core::units::Watts;
use coach_devices::capture::{CaptureWriter, CapturedDevice, read};
use coach_devices::control::{ControlError, Load, ReleaseStep, Released};
use coach_devices::device::{DeviceEvent, Notice};
use coach_devices::hub::{
    Debts, DeviceHub, DeviceRole, DeviceState, HubError, HubOptions, KnownDevice, LeaseState, Link,
    Listener, found,
};
use coach_devices::transport::replay::ReplayTransport;
use coach_devices::transport::sim::{HEART_RATE, PEDALS, SimTransport, TRAINER, TRAINER_ADDRESS};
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

#[tokio::test(start_paused = true)]
async fn a_trainer_is_connected_with_its_control_or_not_at_all() {
    let bench = Bench::empty();
    bench
        .sim
        .fail_subscriptions(TRAINER, ch::FITNESS_MACHINE_CONTROL_POINT, 2);
    let mut listener = bench.hub.listen();
    bench.remember_all().await;
    // Refused: it is no power meter meanwhile, and says why it is not there.
    let state = bench.state(TRAINER);
    assert_eq!((state.link, state.failures), (Link::Connecting, 1));
    assert_eq!(state.known.capabilities, []);
    let why = state.error.unwrap().to_string();
    assert!(why.contains("its resistance cannot be controlled"), "{why}");
    let refused = notices(&drain(&mut listener));
    assert!(
        refused.iter().any(
            |(source, n)| *source == state.source && matches!(n, Notice::ControlUnavailable(_))
        ),
        "{refused:?}"
    );
    // Tried again after 1 s and 2 s more.
    seconds(4).await;
    let state = bench.state(TRAINER);
    assert_eq!((state.link, state.failures), (Link::Connected, 0));
    assert!(state.can(Capability::TrainerControl));
    assert!(bench.hub.lease(state.source).await.is_ok());

    // For good: it never passes for anything else.
    let bench = Bench::empty();
    bench
        .sim
        .fail_subscription(TRAINER, ch::FITNESS_MACHINE_CONTROL_POINT);
    bench.remember_all().await;
    seconds(300).await;
    let state = bench.state(TRAINER);
    assert_eq!(
        (state.link, state.known.capabilities),
        (Link::Connecting, vec![])
    );
    assert!(state.failures > 10);
}

// ---- Losing and letting go -------------------------------------------------------

#[tokio::test(start_paused = true)]
async fn a_scan_that_hears_a_lost_device_brings_it_back_at_once() {
    let bench = Bench::new().await;
    // Nothing is remembered of having been heard while it was connected.
    let scan = bench.hub.scan().await.unwrap();
    millis(100).await;
    drop(scan);
    bench.sim.fail_connects(PEDALS, 1000);
    bench.sim.drop_link(PEDALS);
    millis(500).await;
    assert_eq!(bench.state(PEDALS).failures, 0);
    // Long gone: tried every 30 s only.
    seconds(300).await;
    assert!(bench.state(PEDALS).failures > 5);
    bench.sim.fail_connects(PEDALS, 1);
    let _scan = bench.hub.scan().await.unwrap();
    millis(100).await;
    // Even if the first attempt fails, the next follows soon.
    seconds(3).await;
    assert_eq!(bench.state(PEDALS).link, Link::Connected);
}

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

/// A hub that keeps what is owed in a file, as each run of the app does.
fn hub_with_debts(sim: &SimTransport, file: &std::path::Path) -> DeviceHub {
    let options = HubOptions {
        debts: Arc::new(Debts::kept_in(file)),
        ..HubOptions::default()
    };
    DeviceHub::new(Arc::new(sim.clone()), options)
}

/// Waits, in real time, for what is written beside everything else.
async fn until_owed(file: &std::path::Path, trainers: usize) {
    for _ in 0..1000 {
        if Debts::kept_in(file).all().len() == trainers {
            return;
        }
        millis(1).await;
        std::thread::sleep(Duration::from_millis(1));
    }
    panic!("{:?}", Debts::kept_in(file).all());
}

#[tokio::test(start_paused = true)]
async fn what_is_owed_to_a_trainer_outlives_the_app() {
    let root = tempfile::tempdir().unwrap();
    let file = root.path().join("debts.json");
    let sim = SimTransport::new(1);
    let bench = Bench {
        hub: hub_with_debts(&sim, &file),
        sim,
    };
    bench.remember_all().await;
    let trainer = bench.source(TRAINER);
    let lease = bench.hub.lease(trainer).await.unwrap();
    // Written before anything is asked of the trainer.
    assert_eq!(bench.sim.control_writes(TRAINER), [[0u8; 0]; 0]);
    assert_eq!(Debts::kept_in(&file).all()[0].name, TRAINER);
    lease.control().hold(Load::Power(Watts(200))).await.unwrap();
    // The link is gone at the end, and so is the app soon after.
    bench.sim.fail_connects(TRAINER, 1000);
    bench.sim.drop_link(TRAINER);
    assert!(lease.release().await.is_err());
    assert!(bench.hub.debts().has(TRAINER_ADDRESS));
    let Bench { sim, hub } = bench;
    hub.close().await;
    sim.fail_connects(TRAINER, 0);

    // The next run knows. A lease makes up for it although nothing is commanded.
    let next = hub_with_debts(&sim, &file);
    let bench = Bench { sim, hub: next };
    assert_eq!(bench.hub.debts().all().len(), 1);
    bench.remember_all().await;
    assert!(bench.sim.load().is_some());
    let trainer = bench.source(TRAINER);
    let lease = bench.hub.lease(trainer).await.unwrap();
    let released = lease.release().await;
    assert_eq!(released, Ok(Released::By(ReleaseStep::LevelRoad)));
    assert_eq!(bench.sim.load(), None);
    until_owed(&file, 0).await;
    // Paid: nothing is sent for nothing.
    let lease = bench.hub.lease(trainer).await.unwrap();
    assert_eq!(lease.release().await, Ok(Released::NotHeld));
}

#[tokio::test(start_paused = true)]
async fn a_release_made_up_for_settles_what_was_owed() {
    let root = tempfile::tempdir().unwrap();
    let file = root.path().join("debts.json");
    let sim = SimTransport::new(1);
    let bench = Bench {
        hub: hub_with_debts(&sim, &file),
        sim,
    };
    bench.remember_all().await;
    let lease = bench.hub.lease(bench.source(TRAINER)).await.unwrap();
    lease.control().hold(Load::Power(Watts(200))).await.unwrap();
    bench.sim.fail_connects(TRAINER, 1000);
    bench.sim.drop_link(TRAINER);
    assert!(lease.release().await.is_err());
    until_owed(&file, 1).await;
    bench.sim.fail_connects(TRAINER, 0);
    seconds(40).await;
    assert_eq!(bench.sim.load(), None);
    until_owed(&file, 0).await;
    assert!(!bench.hub.debts().has(TRAINER_ADDRESS));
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

// ---- Devices that connect and say nothing ------------------------------------------

/// What was told of one device.
fn told(listener: &mut Listener, of: SourceId) -> Vec<Notice> {
    let notices = notices(&drain(listener)).into_iter();
    notices
        .filter_map(|(source, notice)| (source == of).then_some(notice))
        .collect()
}

/// The owner's first ride: the strap waited for a pairing nobody accepted, and was
/// lost and found every 20 s for the whole of it.
#[tokio::test(start_paused = true)]
async fn a_strap_that_waits_to_be_paired_is_not_lost_and_found_all_the_time() {
    let bench = Bench::empty();
    bench
        .sim
        .require_pairing(HEART_RATE, Duration::from_secs(17));
    let mut listener = bench.hub.listen();
    bench.remember_all().await;
    seconds(515).await;
    let told = told(&mut listener, bench.source(HEART_RATE));
    let flaps = told
        .iter()
        .filter(|notice| matches!(notice, Notice::Lost | Notice::Reconnected));
    assert_eq!(flaps.count(), 0, "{told:?}");
    let connections = bench.sim.connections(HEART_RATE);
    assert!((3..=7).contains(&connections), "{connections}");
}

#[tokio::test(start_paused = true)]
async fn a_mute_device_is_told_once_until_it_speaks() {
    let bench = Bench::empty();
    bench
        .sim
        .require_pairing(HEART_RATE, Duration::from_secs(17));
    let mut listener = bench.hub.listen();
    bench.remember_all().await;
    let source = bench.source(HEART_RATE);
    seconds(515).await;
    let heart_rate = Capability::HeartRate;
    assert_eq!(
        told(&mut listener, source),
        [Notice::Connected, Notice::Stale(heart_rate), Notice::Mute]
    );
    let state = bench.state(HEART_RATE);
    assert_eq!(
        (state.link, state.missing()),
        (Link::Mute, Some(heart_rate))
    );
    // Whoever comes late hears the same.
    assert_eq!(told(&mut bench.hub.listen(), source), [Notice::Mute]);

    // Out of reach is another matter.
    bench.sim.fail_connects(HEART_RATE, 1);
    let mut states = bench.hub.states();
    for link in [Link::Lost, Link::Mute] {
        let is_so = |states: &Arc<[DeviceState]>| {
            let mut states = states.iter();
            states.any(|state| state.source == source && state.link == link)
        };
        let reached = states.wait_for(is_so);
        let reached = tokio::time::timeout(Duration::from_secs(200), reached).await;
        assert!(reached.is_ok(), "{link:?}");
    }

    bench.sim.pair(HEART_RATE);
    drain(&mut listener);
    seconds(125).await;
    let state = bench.state(HEART_RATE);
    assert_eq!((state.link, state.missing()), (Link::Connected, None));
    assert!(state.readings.heart_rate.is_some());
    assert_eq!(told(&mut listener, source), [Notice::Reconnected]);
    // It is a device like any other again.
    bench.sim.drop_link(HEART_RATE);
    seconds(3).await;
    assert_eq!(
        told(&mut listener, source),
        [Notice::Lost, Notice::Reconnected]
    );
}

/// Dry electrodes or an empty battery in the middle of a ride.
#[tokio::test(start_paused = true)]
async fn a_strap_that_worked_and_falls_silent_is_told_once_and_comes_back() {
    let bench = Bench::new().await;
    seconds(60).await;
    let source = bench.source(HEART_RATE);
    let mut listener = bench.hub.listen();
    drain(&mut listener);
    bench.sim.mute(HEART_RATE, true);
    seconds(7).await;
    let stale = Notice::Stale(Capability::HeartRate);
    assert_eq!(told(&mut listener, source), [stale]);
    seconds(600).await;
    assert_eq!(
        told(&mut listener, source),
        [Notice::Silent, Notice::Lost, Notice::Mute]
    );
    bench.sim.mute(HEART_RATE, false);
    // It is wanted back sooner than one that never said anything.
    seconds(35).await;
    assert_eq!(told(&mut listener, source), [Notice::Reconnected]);
    assert!(bench.state(HEART_RATE).readings.heart_rate.is_some());
}

#[tokio::test(start_paused = true)]
async fn a_mute_device_is_tried_at_once_when_the_rider_waits_for_it() {
    let bench = Bench::empty();
    bench
        .sim
        .require_pairing(HEART_RATE, Duration::from_secs(17));
    bench.remember_all().await;
    seconds(400).await;
    assert!(!bench.sim.is_connected(HEART_RATE));
    bench.hub.try_now();
    millis(100).await;
    assert!(bench.sim.is_connected(HEART_RATE));
}

#[tokio::test(start_paused = true)]
async fn a_scan_tries_a_mute_device_at_once() {
    let bench = Bench::empty();
    bench
        .sim
        .require_pairing(HEART_RATE, Duration::from_secs(17));
    bench.remember_all().await;
    // Between two attempts.
    seconds(400).await;
    assert!(!bench.sim.is_connected(HEART_RATE));
    bench.sim.pair(HEART_RATE);
    let _scan = bench.hub.scan().await.unwrap();
    seconds(2).await;
    assert_eq!(bench.state(HEART_RATE).link, Link::Connected);
}

#[tokio::test(start_paused = true)]
async fn a_trainer_gives_the_heart_rate_only_once_it_relays_one() {
    let bench = Bench::new().await;
    seconds(60).await;
    let trainer = bench.state(TRAINER);
    assert!(!trainer.can(Capability::HeartRate));
    assert_eq!(trainer.stale, []);
    bench.sim.relay_heart_rate(TRAINER, Some(131));
    seconds(3).await;
    let trainer = bench.state(TRAINER);
    assert!(trainer.can(Capability::HeartRate));
    assert!(trainer.readings.heart_rate.is_some());
    // The strap was taken off: no fault of the trainer.
    bench.sim.relay_heart_rate(TRAINER, None);
    seconds(60).await;
    assert_eq!(bench.state(TRAINER).stale, []);
}

/// What goes to the log, and the list that writes to it.
fn with_log(file: &std::path::Path) -> (Arc<Mutex<Vec<String>>>, Arc<Debts>) {
    let said = Arc::new(Mutex::new(Vec::new()));
    let lines = Arc::clone(&said);
    let log = move |line: &str| lines.lock().unwrap().push(line.to_owned());
    (said, Arc::new(Debts::told_in(file, log)))
}

#[test]
fn a_list_that_cannot_be_read_is_kept_aside_and_told() {
    let root = tempfile::tempdir().unwrap();
    let file = root.path().join("debts.json");
    for (content, kept) in [("[{", "debts.unreadable"), ("]", "debts.unreadable-2")] {
        fs::write(&file, content).unwrap();
        let (said, debts) = with_log(&file);
        assert!(debts.all().is_empty());
        assert_eq!(fs::read_to_string(root.path().join(kept)).unwrap(), content);
        assert!(!file.exists());
        let said = said.lock().unwrap().join("\n");
        assert!(
            said.contains("cannot be read") && said.contains(kept),
            "{said}"
        );
    }
    // None is not one that cannot be read.
    let (said, _) = with_log(&file);
    assert!(said.lock().unwrap().is_empty());
}

#[tokio::test(start_paused = true)]
async fn a_list_that_cannot_be_written_is_told() {
    let root = tempfile::tempdir().unwrap();
    let file = root.path().join("debts.json");
    // Where it is written first, before it takes the file's place.
    fs::create_dir(file.with_extension("tmp")).unwrap();
    let (said, debts) = with_log(&file);
    let sim = SimTransport::new(1);
    let options = HubOptions {
        debts,
        ..HubOptions::default()
    };
    let bench = Bench {
        hub: DeviceHub::new(Arc::new(sim.clone()), options),
        sim,
    };
    bench.remember_all().await;
    let _lease = bench.hub.lease(bench.source(TRAINER)).await.unwrap();
    let said = said.lock().unwrap().join("\n");
    assert!(said.contains("cannot be written"), "{said}");
}
