//! Devices, profiles, trainer control and supervision on the simulator.

#![allow(clippy::unwrap_used, clippy::panic, clippy::expect_used)]

use std::sync::Arc;
use std::time::Duration;

use coach_core::codec::ftms::{ResultCode, SimulationParameters};
use coach_core::gatt::characteristic as ch;
use coach_core::sample::{Capability, Reading, SourceId};
use coach_core::units::{GradePercent, Watts};
use coach_devices::clock::SessionClock;
use coach_devices::control::{
    ControlError, Load, RELEASE_ANSWERED_WITHIN, ReleaseStep, Released, ResistanceLevel,
    SETTING_ANSWERED_WITHIN,
};
use coach_devices::device::{Device, DeviceEvent, DeviceOptions, Direction, Notice};
use coach_devices::select::find;
use coach_devices::transport::sim::{
    HEART_RATE, PEDALS, PEDALS_ADDRESS, SimTransport, TRAINER, TRAINER_ADDRESS,
};
use coach_devices::transport::{DeviceId, Transport, TransportError};
use tokio::sync::mpsc;

struct Bench {
    sim: SimTransport,
    device: Device,
    events: mpsc::UnboundedReceiver<DeviceEvent>,
}

async fn open(sim: &SimTransport, name: &str) -> (Device, mpsc::UnboundedReceiver<DeviceEvent>) {
    open_with(sim, name, |_| {}).await
}

async fn open_with(
    sim: &SimTransport,
    name: &str,
    change: impl FnOnce(&mut DeviceOptions),
) -> (Device, mpsc::UnboundedReceiver<DeviceEvent>) {
    let transport: Arc<dyn Transport> = Arc::new(sim.clone());
    let scan = transport.scan().await.unwrap();
    let found = find(scan, &[name.to_owned()], Duration::from_secs(5))
        .await
        .unwrap();
    let (sender, events) = mpsc::unbounded_channel();
    let mut options = DeviceOptions::new(SourceId(7), SessionClock::start());
    // These tests spell out the ladder from the standard's own way downwards,
    // whatever the default order is; the default has its own test.
    options.control.release_order = vec![
        ReleaseStep::Reset,
        ReleaseStep::Stop,
        ReleaseStep::LowestPower,
        ReleaseStep::LevelRoad,
    ];
    change(&mut options);
    let device = Device::open(transport, found[0].id.clone(), options, sender)
        .await
        .unwrap();
    (device, events)
}

async fn bench(name: &str) -> Bench {
    let sim = SimTransport::new(1);
    let (device, events) = open(&sim, name).await;
    Bench {
        sim,
        device,
        events,
    }
}

/// Lets simulated time pass and returns what happened.
async fn run(events: &mut mpsc::UnboundedReceiver<DeviceEvent>, seconds: u64) -> Vec<DeviceEvent> {
    tokio::time::sleep(Duration::from_secs(seconds)).await;
    std::iter::from_fn(|| events.try_recv().ok()).collect()
}

fn readings(events: &[DeviceEvent]) -> Vec<Reading> {
    events
        .iter()
        .filter_map(|e| match e {
            DeviceEvent::Sample(sample) => Some(sample.reading.clone()),
            _ => None,
        })
        .collect()
}

fn notices(events: &[DeviceEvent]) -> Vec<Notice> {
    events
        .iter()
        .filter_map(|e| match e {
            DeviceEvent::Notice { notice, .. } => Some(notice.clone()),
            _ => None,
        })
        .collect()
}

fn powers(events: &[DeviceEvent]) -> Vec<i16> {
    readings(events)
        .into_iter()
        .filter_map(|r| match r {
            Reading::Power(w) => Some(w.0),
            _ => None,
        })
        .collect()
}

fn cadences(events: &[DeviceEvent]) -> Vec<f32> {
    readings(events)
        .into_iter()
        .filter_map(|r| match r {
            Reading::Cadence(c) => Some(c.0),
            _ => None,
        })
        .collect()
}

#[tokio::test(start_paused = true)]
async fn trainer_reports_one_power_stream_and_offers_control() {
    let mut b = bench(TRAINER).await;
    assert!(
        b.device
            .capabilities()
            .contains(&Capability::TrainerControl)
    );
    assert_eq!(b.device.power_range().unwrap().maximum, Watts(1800));
    let events = run(&mut b.events, 10).await;
    // Both Indoor Bike Data and Cycling Power arrive raw; one is used.
    let raw = events
        .iter()
        .filter(|e| matches!(e, DeviceEvent::Raw { .. }))
        .count();
    let count = powers(&events).len();
    assert!((9..=12).contains(&count), "{count}");
    assert!(raw >= 2 * count - 1, "{raw}");
    assert!(
        readings(&events)
            .iter()
            .any(|r| matches!(r, Reading::Speed(_)))
    );
}

#[tokio::test(start_paused = true)]
async fn pedals_report_power_balance_cadence_and_temperature() {
    let mut b = bench(PEDALS).await;
    assert!(b.device.trainer().is_none());
    let events = run(&mut b.events, 10).await;
    let all = readings(&events);
    assert!(
        all.iter()
            .any(|r| matches!(r, Reading::Balance(b) if (48.0..52.0).contains(&b.percent)))
    );
    assert!(
        all.iter()
            .any(|r| matches!(r, Reading::Temperature(t) if (21.0..22.0).contains(&t.0)))
    );
    let cadence = cadences(&events);
    assert!(cadence.len() > 5);
    assert!(
        cadence.iter().all(|c| (85.0..91.0).contains(c)),
        "{cadence:?}"
    );
}

#[tokio::test(start_paused = true)]
async fn strap_reports_rate_and_intervals() {
    let mut b = bench(HEART_RATE).await;
    let all = readings(&run(&mut b.events, 3).await);
    assert!(
        all.iter()
            .any(|r| matches!(r, Reading::HeartRate(h) if h.0 > 100))
    );
    assert!(all.iter().any(|r| matches!(r, Reading::RrIntervals(_))));
}

#[tokio::test(start_paused = true)]
async fn same_seed_same_ride() {
    let mut first = bench(PEDALS).await;
    let a = powers(&run(&mut first.events, 8).await);
    let mut second = bench(PEDALS).await;
    let b = powers(&run(&mut second.events, 8).await);
    assert!(!a.is_empty());
    assert_eq!(a, b);
}

#[tokio::test(start_paused = true)]
async fn erg_target_is_approached_with_a_lag() {
    let mut b = bench(TRAINER).await;
    let trainer = b.device.trainer().unwrap();
    run(&mut b.events, 2).await;
    trainer.set_target_power(Watts(250)).await.unwrap();
    let early = powers(&run(&mut b.events, 1).await);
    assert!(early.iter().all(|&p| p < 240), "{early:?}");
    run(&mut b.events, 15).await;
    let late = powers(&run(&mut b.events, 3).await);
    assert!(late.iter().all(|p| (245..=255).contains(p)), "{late:?}");
    // Control is requested before the first command, once.
    assert_eq!(
        b.sim.control_writes(TRAINER),
        [vec![0x00], vec![0x05, 0xFA, 0x00]]
    );
}

#[tokio::test(start_paused = true)]
async fn every_command_and_result_code() {
    let b = bench(TRAINER).await;
    let trainer = b.device.trainer().unwrap();
    trainer.request_control().await.unwrap();
    trainer.start().await.unwrap();
    trainer
        .set_simulation(SimulationParameters::default())
        .await
        .unwrap();
    trainer.pause().await.unwrap();
    trainer.stop().await.unwrap();
    for (result, error) in [
        (ResultCode::NotSupported, ControlError::NotSupported),
        (ResultCode::InvalidParameter, ControlError::InvalidParameter),
        (ResultCode::Reserved(9), ControlError::UnknownResult(9)),
    ] {
        b.sim.answer_next(TRAINER, result);
        assert_eq!(trainer.set_target_power(Watts(100)).await, Err(error));
    }
    assert_eq!(
        trainer.set_target_power(Watts(5000)).await,
        Err(ControlError::InvalidParameter)
    );
    trainer.release().await.unwrap();
    assert_eq!(b.sim.control_writes(TRAINER).last(), Some(&vec![0x01]));
}

/// A trainer that refuses a setting for the want of control has been taken, whether it says so or
/// not: that is told, and control is asked for at once.
#[tokio::test(start_paused = true)]
async fn refused_control_is_requested_again() {
    let mut b = bench(TRAINER).await;
    let trainer = b.device.trainer().unwrap();
    trainer.set_target_power(Watts(100)).await.unwrap();
    b.sim.answer_next(TRAINER, ResultCode::ControlNotPermitted);
    let kept = trainer.set_target_power(Watts(120)).await;
    assert_eq!(kept, Err(ControlError::Taken));
    let seen = notices(&run(&mut b.events, 1).await);
    assert!(
        seen.ends_with(&[Notice::ControlLost, Notice::ControlRestored]),
        "{seen:?}"
    );
    let writes = b.sim.control_writes(TRAINER);
    let set = vec![0x05, 120, 0];
    assert_eq!(&writes[2..], [set.clone(), vec![0x00], set]);
}

#[tokio::test(start_paused = true)]
async fn failed_and_unanswered_writes_are_sent_again() {
    let b = bench(TRAINER).await;
    let trainer = b.device.trainer().unwrap();
    trainer.request_control().await.unwrap();
    b.sim.fail_writes(TRAINER, 2);
    trainer.set_target_power(Watts(100)).await.unwrap();
    b.sim.ignore_writes(TRAINER, 1);
    trainer.set_target_power(Watts(110)).await.unwrap();
    b.sim.answer_next(TRAINER, ResultCode::OperationFailed);
    trainer.set_target_power(Watts(120)).await.unwrap();
    let writes = b.sim.control_writes(TRAINER);
    assert_eq!(writes.len(), 1 + 1 + 2 + 2, "{writes:?}");
    // Answers slower than the timeout are matched by the next attempt.
    b.sim.delay_responses(TRAINER, Duration::from_secs(6));
    trainer.set_target_power(Watts(130)).await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_command_that_kept_failing_is_applied_later() {
    let mut b = bench(TRAINER).await;
    let trainer = b.device.trainer().unwrap();
    trainer.request_control().await.unwrap();
    b.sim.fail_writes(TRAINER, 4);
    assert!(trainer.set_target_power(Watts(140)).await.is_err());
    let seen = notices(&run(&mut b.events, 10).await);
    assert!(seen.contains(&Notice::ControlRestored), "{seen:?}");
    assert_eq!(
        b.sim.control_writes(TRAINER).last(),
        Some(&vec![0x05, 140, 0])
    );
}

#[tokio::test(start_paused = true)]
async fn restoration_is_retried_until_it_works() {
    let mut b = bench(TRAINER).await;
    let trainer = b.device.trainer().unwrap();
    trainer.set_target_power(Watts(150)).await.unwrap();
    b.sim.refuse_control(TRAINER, 3);
    b.sim.drop_link(TRAINER);
    let seen = notices(&run(&mut b.events, 40).await);
    let failures = seen
        .iter()
        .filter(|n| matches!(n, Notice::ControlNotRestored(_)))
        .count();
    assert_eq!(failures, 3, "{seen:?}");
    assert_eq!(seen.last(), Some(&Notice::ControlRestored), "{seen:?}");
    assert_eq!(
        b.sim.control_writes(TRAINER).last(),
        Some(&vec![0x05, 150, 0])
    );
}

/// A machine that has started already says that it cannot start. That does not keep its load
/// from being put back, at the first attempt.
#[tokio::test(start_paused = true)]
async fn a_start_that_is_refused_does_not_keep_the_load_from_being_put_back() {
    let mut b = bench(TRAINER).await;
    let trainer = b.device.trainer().unwrap();
    trainer.request_control().await.unwrap();
    trainer.start().await.unwrap();
    trainer.set_target_power(Watts(150)).await.unwrap();
    b.sim
        .always_answer(TRAINER, 0x07, ResultCode::OperationFailed);
    let before = b.sim.control_writes(TRAINER).len();
    b.sim.drop_link(TRAINER);
    let seen = notices(&run(&mut b.events, 20).await);
    assert!(seen.contains(&Notice::ControlRestored), "{seen:?}");
    let is_failure = |notice: &Notice| matches!(notice, Notice::ControlNotRestored(_));
    assert!(!seen.iter().any(is_failure), "{seen:?}");
    let writes = &b.sim.control_writes(TRAINER)[before..];
    assert_eq!(writes.first(), Some(&vec![0x00]), "{writes:?}");
    assert_eq!(writes.last(), Some(&vec![0x05, 150, 0]), "{writes:?}");
}

#[tokio::test(start_paused = true)]
async fn release_without_control_asks_for_it_then_resets() {
    let mut b = bench(TRAINER).await;
    let trainer = b.device.trainer().unwrap();
    trainer.set_target_power(Watts(150)).await.unwrap();
    b.sim.refuse_control(TRAINER, 1000);
    b.sim.drop_link(TRAINER);
    run(&mut b.events, 3).await;
    assert_eq!(trainer.release().await, Err(ControlError::Taken));
    b.sim.refuse_control(TRAINER, 0);
    // As soon as the control asks again.
    let seen = notices(&run(&mut b.events, 10).await);
    assert!(matches!(seen.last(), Some(Notice::Released(_))), "{seen:?}");
    let writes = b.sim.control_writes(TRAINER);
    assert_eq!(&writes[writes.len() - 2..], [vec![0x00], vec![0x01]]);
    let count = writes.len();
    run(&mut b.events, 60).await;
    assert_eq!(b.sim.control_writes(TRAINER).len(), count);
}

#[tokio::test(start_paused = true)]
async fn a_pause_survives_a_reconnection() {
    let mut b = bench(TRAINER).await;
    let trainer = b.device.trainer().unwrap();
    trainer.start().await.unwrap();
    trainer.set_target_power(Watts(200)).await.unwrap();
    trainer.pause().await.unwrap();
    let before = b.sim.control_writes(TRAINER).len();
    trainer.set_target_power(Watts(210)).await.unwrap();
    assert_eq!(b.sim.control_writes(TRAINER).len(), before);

    b.sim.drop_link(TRAINER);
    run(&mut b.events, 10).await;
    assert_eq!(&b.sim.control_writes(TRAINER)[before..], [vec![0x00]]);

    trainer.start().await.unwrap();
    assert_eq!(
        &b.sim.control_writes(TRAINER)[before + 1..],
        [vec![0x07], vec![0x05, 210, 0]]
    );
}

#[tokio::test(start_paused = true)]
async fn an_optional_subscription_that_fails_is_left_out() {
    let sim = SimTransport::new(1);
    sim.fail_subscription(PEDALS, ch::TEMPERATURE);
    let (device, mut events) = open(&sim, PEDALS).await;
    assert!(!device.capabilities().contains(&Capability::Temperature));
    let seen = run(&mut events, 3).await;
    assert!(
        notices(&seen)
            .iter()
            .any(|n| matches!(n, Notice::Unavailable { .. }))
    );
    assert!(!powers(&seen).is_empty());
}

/// Opens a device by its address; for one that may refuse.
async fn try_open(
    sim: &SimTransport,
    address: &str,
    change: impl FnOnce(&mut DeviceOptions),
) -> (
    Result<Device, TransportError>,
    mpsc::UnboundedReceiver<DeviceEvent>,
) {
    let (sender, events) = mpsc::unbounded_channel();
    let mut options = DeviceOptions::new(SourceId(0), SessionClock::start());
    change(&mut options);
    let transport: Arc<dyn Transport> = Arc::new(sim.clone());
    let device = Device::open(transport, DeviceId(address.to_owned()), options, sender).await;
    (device, events)
}

#[tokio::test(start_paused = true)]
async fn a_trainer_whose_control_fails_is_no_connection() {
    let sim = SimTransport::new(1);
    sim.fail_subscriptions(TRAINER, ch::FITNESS_MACHINE_CONTROL_POINT, 1);
    let (device, mut events) = try_open(&sim, TRAINER_ADDRESS, |_| {}).await;
    assert!(matches!(device, Err(TransportError::ControlUnavailable(_))));
    // Said, and nothing is left behind.
    let said = notices(&run(&mut events, 1).await);
    assert!(
        matches!(said[..], [Notice::ControlUnavailable(_)]),
        "{said:?}"
    );
    assert!(!sim.is_connected(TRAINER));
    let (device, _events) = try_open(&sim, TRAINER_ADDRESS, |_| {}).await;
    assert!(device.unwrap().trainer().is_some());
}

#[tokio::test(start_paused = true)]
async fn a_known_trainer_is_not_taken_for_less() {
    // Whatever does not offer control stands for a trainer whose services were read
    // in part.
    let sim = SimTransport::new(1);
    let (device, _events) = try_open(&sim, PEDALS_ADDRESS, |o| o.is_trainer = true).await;
    assert!(matches!(device, Err(TransportError::ControlUnavailable(_))));
}

#[tokio::test(start_paused = true)]
async fn a_power_meter_without_its_power_is_no_connection() {
    let sim = SimTransport::new(1);
    sim.fail_subscriptions(PEDALS, ch::CYCLING_POWER_MEASUREMENT, 1);
    // Its temperature alone would do for "something usable".
    let (device, _events) = try_open(&sim, PEDALS_ADDRESS, |_| {}).await;
    assert!(device.is_err());
    let (device, _events) = try_open(&sim, PEDALS_ADDRESS, |_| {}).await;
    assert!(device.unwrap().capabilities().contains(&Capability::Power));
    // A trainer has its power twice.
    sim.fail_subscription(TRAINER, ch::CYCLING_POWER_MEASUREMENT);
    let (device, _events) = try_open(&sim, TRAINER_ADDRESS, |_| {}).await;
    assert!(device.is_ok());
}

#[tokio::test(start_paused = true)]
async fn a_release_is_sent_after_a_request_that_was_refused_or_lost() {
    for trouble in [
        (|sim: &SimTransport| sim.refuse_control(TRAINER, 1)) as fn(&SimTransport),
        |sim| sim.ignore_writes(TRAINER, 100),
    ] {
        let b = bench(TRAINER).await;
        trouble(&b.sim);
        let trainer = b.device.trainer().unwrap();
        assert!(trainer.request_control().await.is_err());
        b.sim.ignore_writes(TRAINER, 0);
        assert_eq!(
            trainer.release().await,
            Ok(Released::By(ReleaseStep::Reset))
        );
        assert_eq!(trainer.release().await, Ok(Released::NotHeld));
    }
}

#[tokio::test(start_paused = true)]
async fn a_trainer_without_status_is_still_controlled() {
    let sim = SimTransport::new(1);
    sim.fail_subscription(TRAINER, ch::FITNESS_MACHINE_STATUS);
    let (device, _events) = open(&sim, TRAINER).await;
    let trainer = device.trainer().unwrap();
    trainer.set_target_power(Watts(100)).await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_device_with_nothing_usable_does_not_open() {
    let sim = SimTransport::new(1);
    sim.fail_subscription(HEART_RATE, ch::HEART_RATE_MEASUREMENT);
    let transport: Arc<dyn Transport> = Arc::new(sim.clone());
    let found = find(
        sim.scan().await.unwrap(),
        &[HEART_RATE.to_owned()],
        Duration::from_secs(5),
    )
    .await
    .unwrap();
    let (sender, _events) = mpsc::unbounded_channel();
    let options = DeviceOptions::new(SourceId(0), SessionClock::start());
    assert!(
        Device::open(transport, found[0].id.clone(), options, sender)
            .await
            .is_err()
    );
    assert!(!sim.is_connected(HEART_RATE));
}

#[tokio::test(start_paused = true)]
async fn closing_gives_up_a_connection_attempt() {
    let mut b = bench(TRAINER).await;
    b.sim.delay_connects(TRAINER, Duration::from_secs(20));
    b.sim.drop_link(TRAINER);
    run(&mut b.events, 3).await;
    let started = tokio::time::Instant::now();
    b.device.close().await;
    assert!(started.elapsed() < Duration::from_secs(2));
    tokio::time::sleep(Duration::from_secs(30)).await;
    assert!(!b.sim.is_connected(TRAINER));
}

#[tokio::test(start_paused = true)]
async fn healthy_devices_raise_no_alarm() {
    for name in [TRAINER, PEDALS, HEART_RATE] {
        let mut b = bench(name).await;
        let seen = notices(&run(&mut b.events, 60).await);
        assert_eq!(seen, [Notice::Connected], "{name}");
    }
}

#[tokio::test(start_paused = true)]
async fn silence_is_reported_and_then_reconnected() {
    let mut b = bench(PEDALS).await;
    run(&mut b.events, 3).await;
    b.sim.mute(PEDALS, true);
    let seen = notices(&run(&mut b.events, 10).await);
    assert!(seen.contains(&Notice::Stale(Capability::Power)), "{seen:?}");
    assert!(seen.contains(&Notice::Stale(Capability::Temperature)));
    assert!(!seen.contains(&Notice::Lost));
    b.sim.mute(PEDALS, false);
    let seen = notices(&run(&mut b.events, 3).await);
    assert!(
        seen.contains(&Notice::Resumed(Capability::Power)),
        "{seen:?}"
    );

    b.sim.mute(PEDALS, true);
    let seen = notices(&run(&mut b.events, 40).await);
    for notice in [Notice::Silent, Notice::Lost] {
        assert!(seen.contains(&notice), "{notice:?}: {seen:?}");
    }
    // The new link is no news before it brings something.
    assert!(!seen.contains(&Notice::Reconnected), "{seen:?}");
    b.sim.mute(PEDALS, false);
    let seen = notices(&run(&mut b.events, 3).await);
    assert_eq!(seen, [Notice::Reconnected]);
}

/// The device looks once a second, so it is told within the second after.
#[tokio::test(start_paused = true)]
async fn a_quantity_is_stale_after_five_seconds() {
    let mut b = bench(PEDALS).await;
    let mut events = run(&mut b.events, 3).await;
    b.sim.mute(PEDALS, true);
    events.extend(run(&mut b.events, 10).await);
    let heard = events.iter().rev().find_map(|event| match event {
        DeviceEvent::Sample(sample) if matches!(sample.reading, Reading::Power(_)) => {
            Some(sample.at)
        }
        _ => None,
    });
    let told = events.iter().find_map(|event| match event {
        DeviceEvent::Notice {
            at,
            notice: Notice::Stale(Capability::Power),
            ..
        } => Some(*at),
        _ => None,
    });
    let silent = told.unwrap().millis_since(heard.unwrap());
    assert!((5001..=6000).contains(&silent), "{silent} ms");
}

#[tokio::test(start_paused = true)]
async fn a_read_only_temperature_is_polled() {
    let sim = SimTransport::new(1);
    sim.make_temperature_read_only(PEDALS);
    let (device, mut events) = open(&sim, PEDALS).await;
    assert!(device.capabilities().contains(&Capability::Temperature));
    let seen = run(&mut events, 35).await;
    let temperatures = readings(&seen)
        .iter()
        .filter(|r| matches!(r, Reading::Temperature(t) if (t.0 - 18.5).abs() < 0.01))
        .count();
    assert_eq!(temperatures, 4);
    assert_eq!(notices(&seen), [Notice::Connected]);
}

#[tokio::test(start_paused = true)]
async fn all_traffic_is_reported_for_captures() {
    let mut b = bench(TRAINER).await;
    let trainer = b.device.trainer().unwrap();
    trainer.set_target_power(Watts(100)).await.unwrap();
    let events = run(&mut b.events, 2).await;
    for direction in [
        Direction::Read,
        Direction::Write,
        Direction::Indication,
        Direction::Notification,
    ] {
        assert!(
            events
                .iter()
                .any(|e| matches!(e, DeviceEvent::Raw { direction: d, .. } if *d == direction)),
            "{direction:?}"
        );
    }
}

#[tokio::test(start_paused = true)]
async fn lost_permission_is_taken_back_with_the_target() {
    let mut b = bench(TRAINER).await;
    let trainer = b.device.trainer().unwrap();
    trainer.set_target_power(Watts(180)).await.unwrap();
    b.sim.revoke_control(TRAINER);
    let seen = notices(&run(&mut b.events, 1).await);
    assert!(seen.contains(&Notice::ControlLost), "{seen:?}");
    assert!(seen.contains(&Notice::ControlRestored), "{seen:?}");
    let writes = b.sim.control_writes(TRAINER);
    assert_eq!(&writes[2..], [vec![0x00], vec![0x05, 180, 0]]);

    // Lost again at once: no tug of war, but it is taken back a little later.
    b.sim.revoke_control(TRAINER);
    run(&mut b.events, 1).await;
    assert_eq!(b.sim.control_writes(TRAINER).len(), 4);
    let seen = notices(&run(&mut b.events, 5).await);
    assert!(seen.contains(&Notice::ControlRestored), "{seen:?}");
    assert_eq!(b.sim.control_writes(TRAINER).len(), 6);
}

#[tokio::test(start_paused = true)]
async fn an_unanswered_command_times_out() {
    let b = bench(TRAINER).await;
    let trainer = b.device.trainer().unwrap();
    trainer.request_control().await.unwrap();
    b.sim.silence_control(TRAINER, true);
    assert_eq!(
        trainer.set_target_power(Watts(100)).await,
        Err(ControlError::Timeout)
    );
    b.sim.silence_control(TRAINER, false);
    trainer.set_target_power(Watts(100)).await.unwrap();
}

/// A trainer that takes its time is told one thing after the other, and never what is out of
/// date by the time it is asked again.
#[tokio::test(start_paused = true)]
async fn of_the_settings_that_wait_only_the_newest_is_sent() {
    let b = bench(TRAINER).await;
    let trainer = b.device.trainer().unwrap();
    trainer.set_target_power(Watts(90)).await.unwrap();
    b.sim.delay_responses(TRAINER, Duration::from_millis(1700));
    let set = |watts| trainer.set_target_power(Watts(watts));
    let (first, second, third, last) = tokio::join!(set(100), set(110), set(120), set(130));
    assert_eq!((first, last), (Ok(()), Ok(())));
    let overtaken = Err(ControlError::Overtaken);
    assert_eq!((second, third), (overtaken.clone(), overtaken));
    let writes = b.sim.control_writes(TRAINER);
    assert_eq!(
        &writes[1..],
        [vec![0x05, 90, 0], vec![0x05, 100, 0], vec![0x05, 130, 0]]
    );
}

#[tokio::test(start_paused = true)]
async fn a_setting_that_is_refused_does_not_take_a_newer_one_with_it() {
    let b = bench(TRAINER).await;
    let trainer = b.device.trainer().unwrap();
    trainer.set_target_power(Watts(90)).await.unwrap();
    b.sim.answer_next(TRAINER, ResultCode::InvalidParameter);
    let set = |watts| trainer.set_target_power(Watts(watts));
    let (refused, newer) = tokio::join!(set(2000), set(130));
    assert_eq!(refused, Err(ControlError::InvalidParameter));
    assert_eq!(newer, Ok(()));
    assert_eq!(b.sim.load(), Some(Load::Power(Watts(130))));
}

/// The same value again is another setting: that the first is refused is no reason to give up
/// the second.
#[tokio::test(start_paused = true)]
async fn the_same_setting_again_is_not_refused_with_the_first() {
    let b = bench(TRAINER).await;
    let trainer = b.device.trainer().unwrap();
    trainer.set_target_power(Watts(90)).await.unwrap();
    b.sim.delay_responses(TRAINER, Duration::from_millis(1700));
    b.sim.answer_next(TRAINER, ResultCode::InvalidParameter);
    let set = |watts| trainer.set_target_power(Watts(watts));
    let (refused, between, again) = tokio::join!(set(200), set(200), set(200));
    assert_eq!(refused, Err(ControlError::InvalidParameter));
    // Of those that wait the newest, also if they are the same.
    assert_eq!((between, again), (Err(ControlError::Overtaken), Ok(())));
    assert_eq!(b.sim.load(), Some(Load::Power(Watts(200))));
}

/// After a refusal the last setting counts that the trainer took, and not one that waited and
/// was never sent. The same if the refusal comes when a connection is back.
#[tokio::test(start_paused = true)]
async fn after_a_refusal_the_last_setting_that_was_taken_counts() {
    let mut b = bench(TRAINER).await;
    let trainer = b.device.trainer().unwrap();
    trainer.set_target_power(Watts(90)).await.unwrap();
    b.sim.delay_responses(TRAINER, Duration::from_millis(400));
    let refuse = async {
        // While the first is under way.
        tokio::time::sleep(Duration::from_millis(100)).await;
        b.sim.answer_next(TRAINER, ResultCode::InvalidParameter);
    };
    let set = |watts| trainer.set_target_power(Watts(watts));
    let (taken, waited, refused, ()) = tokio::join!(set(100), set(300), set(110), refuse);
    assert_eq!(taken, Ok(()));
    assert_eq!(waited, Err(ControlError::Overtaken));
    assert_eq!(refused, Err(ControlError::InvalidParameter));
    b.sim.drop_link(TRAINER);
    run(&mut b.events, 20).await;
    let last = || b.sim.control_writes(TRAINER).last().cloned();
    assert_eq!(last(), Some(vec![0x05, 100, 0]));

    b.sim.fail_connects(TRAINER, 1);
    b.sim.drop_link(TRAINER);
    run(&mut b.events, 1).await;
    assert_eq!(set(3000).await, Err(ControlError::NotConnected));
    b.sim.answer_next(TRAINER, ResultCode::InvalidParameter);
    let seen = notices(&run(&mut b.events, 20).await);
    let is_told = |notice: &Notice| matches!(notice, Notice::ControlNotRestored(_));
    assert!(seen.iter().any(is_told), "{seen:?}");
    assert_eq!(last(), Some(vec![0x05, 100, 0]));
}

/// How long a silent trainer is waited for follows from what the control tries: a setting four
/// times, a release after half a second of grace with three requests for control and the four
/// steps of the ladder.
#[test]
fn the_time_to_wait_is_that_of_what_is_tried() {
    let attempt = Duration::from_millis(5500);
    assert_eq!(SETTING_ANSWERED_WITHIN, attempt * 4);
    let ladder = Duration::from_secs(5) * 4;
    let grace = Duration::from_millis(500);
    assert_eq!(RELEASE_ANSWERED_WITHIN, grace + attempt * 3 + ladder);
}

/// What is put back on a new connection counts as taken, too; and a setting that was taken once
/// and is refused now is not wanted for ever.
#[tokio::test(start_paused = true)]
async fn what_a_restoration_finds_is_noted() {
    let mut b = bench(TRAINER).await;
    let trainer = b.device.trainer().unwrap();
    let last = || b.sim.control_writes(TRAINER).last().cloned();
    trainer.set_target_power(Watts(100)).await.unwrap();
    // Asked for while nobody was there.
    b.sim.fail_connects(TRAINER, 1);
    b.sim.drop_link(TRAINER);
    run(&mut b.events, 1).await;
    let missed = trainer.set_target_power(Watts(150)).await;
    assert_eq!(missed, Err(ControlError::NotConnected));
    run(&mut b.events, 20).await;
    assert_eq!(last(), Some(vec![0x05, 150, 0]));

    b.sim.answer_next(TRAINER, ResultCode::InvalidParameter);
    let refused = trainer.set_target_power(Watts(3000)).await;
    assert_eq!(refused, Err(ControlError::InvalidParameter));
    b.sim.drop_link(TRAINER);
    run(&mut b.events, 20).await;
    assert_eq!(last(), Some(vec![0x05, 150, 0]));

    b.sim.drop_link(TRAINER);
    b.sim.answer_next(TRAINER, ResultCode::InvalidParameter);
    run(&mut b.events, 20).await;
    let writes = b.sim.control_writes(TRAINER).len();
    b.sim.drop_link(TRAINER);
    run(&mut b.events, 20).await;
    let again = b.sim.control_writes(TRAINER);
    assert_eq!(again[writes..], [vec![0x00]], "only control is asked for");
}

/// What counted before the load was taken off does not come back with a later refusal.
#[tokio::test(start_paused = true)]
async fn a_refusal_does_not_bring_back_what_was_before_a_release() {
    let mut b = bench(TRAINER).await;
    let trainer = b.device.trainer().unwrap();
    for is_released in [true, false] {
        trainer.set_target_power(Watts(180)).await.unwrap();
        if is_released {
            trainer.release().await.unwrap();
        } else {
            // One is still under way.
            let set = trainer.set_target_power(Watts(170));
            let (set, stopped) = tokio::join!(set, trainer.stop());
            assert_eq!((set, stopped), (Ok(()), Ok(())));
        }
        trainer.request_control().await.unwrap();
        b.sim.answer_next(TRAINER, ResultCode::InvalidParameter);
        let refused = trainer.set_target_power(Watts(3000)).await;
        assert_eq!(refused, Err(ControlError::InvalidParameter));
        b.sim.drop_link(TRAINER);
        run(&mut b.events, 20).await;
        let writes = b.sim.control_writes(TRAINER);
        assert_eq!(writes.last(), Some(&vec![0x00]), "{is_released} {writes:?}");
    }
}

/// In a pause nothing goes out that loads the rider, also not what waited when it began. The
/// newest is there when it is over.
#[tokio::test(start_paused = true)]
async fn what_waits_when_a_pause_begins_is_held_back() {
    let b = bench(TRAINER).await;
    let trainer = b.device.trainer().unwrap();
    trainer.start().await.unwrap();
    trainer.set_target_power(Watts(90)).await.unwrap();
    b.sim.delay_responses(TRAINER, Duration::from_millis(1700));
    let set = |watts| trainer.set_target_power(Watts(watts));
    let pause = async {
        tokio::time::sleep(Duration::from_millis(100)).await;
        trainer.pause().await
    };
    let (first, waiting, paused) = tokio::join!(set(100), set(250), pause);
    assert_eq!((first, paused), (Ok(()), Ok(())));
    assert_eq!(waiting, Err(ControlError::Overtaken));
    let is_250 = |write: &Vec<u8>| *write == [0x05, 250, 0];
    assert!(!b.sim.control_writes(TRAINER).iter().any(is_250));
    // What is chosen while the ride goes on again is not undone by what was held back.
    let (resumed, newer) = tokio::join!(trainer.start(), set(120));
    assert_eq!((resumed, newer), (Ok(()), Ok(())));
    assert_eq!(b.sim.load(), Some(Load::Power(Watts(120))));
}

/// That control was taken away counts until it is back, and no longer: after that a setting
/// that is taken settles a failure before it, and nothing is sent twice.
#[tokio::test(start_paused = true)]
async fn a_loss_of_control_that_is_over_leaves_nothing_behind() {
    for how in ["given back", "released", "another connection"] {
        let mut b = bench(TRAINER).await;
        let trainer = b.device.trainer().unwrap();
        trainer.set_target_power(Watts(180)).await.unwrap();
        b.sim.revoke_control(TRAINER);
        if how == "given back" {
            run(&mut b.events, 1).await;
        } else {
            // Told, and not yet put back: that waits after the first time.
            run(&mut b.events, 1).await;
            b.sim.revoke_control(TRAINER);
            run(&mut b.events, 1).await;
        }
        match how {
            // Now, or as soon as it is asked for again.
            "released" => drop(trainer.release().await),
            "another connection" => b.sim.drop_link(TRAINER),
            _ => {}
        }
        run(&mut b.events, 30).await;
        trainer.set_target_power(Watts(190)).await.unwrap();
        // One that fails, and one that is taken before the control tries again by itself.
        b.sim.answer_next(TRAINER, ResultCode::ControlNotPermitted);
        b.sim.refuse_control(TRAINER, 1);
        let failed = trainer.set_target_power(Watts(200)).await;
        assert_eq!(failed, Err(ControlError::Taken), "{how}");
        let kept = trainer.set_target_power(Watts(210)).await;
        assert_eq!(kept, Err(ControlError::Taken), "{how}");
        run(&mut b.events, 10).await;
        assert_eq!(b.sim.load(), Some(Load::Power(Watts(210))), "{how}");
        let writes = b.sim.control_writes(TRAINER).len();
        let seen = notices(&run(&mut b.events, 30).await);
        assert_eq!(
            b.sim.control_writes(TRAINER).len(),
            writes,
            "{how} {seen:?}"
        );
    }
}

/// Taken away again while it was being put back: that is another loss, and its end is told, too.
#[tokio::test(start_paused = true)]
async fn control_lost_twice_is_told_to_be_back_after_the_second() {
    let mut b = bench(TRAINER).await;
    let trainer = b.device.trainer().unwrap();
    trainer.set_target_power(Watts(180)).await.unwrap();
    b.sim.delay_responses(TRAINER, Duration::from_millis(500));
    b.sim.revoke_control(TRAINER);
    // The request is answered, the setting under way.
    tokio::time::sleep(Duration::from_millis(700)).await;
    b.sim.revoke_control(TRAINER);
    run(&mut b.events, 1).await;
    let kept = trainer.set_target_power(Watts(190)).await;
    assert_eq!(kept, Err(ControlError::Taken));
    let seen = notices(&run(&mut b.events, 10).await);
    assert!(seen.contains(&Notice::ControlRestored), "{seen:?}");
    assert_eq!(b.sim.load(), Some(Load::Power(Watts(190))));
}

/// While another app has the trainer a setting is kept and not sent: when control is asked for
/// again is up to the control alone, and what it puts back then is the newest.
#[tokio::test(start_paused = true)]
async fn a_setting_waits_while_the_trainer_is_taken() {
    let mut b = bench(TRAINER).await;
    let trainer = b.device.trainer().unwrap();
    trainer.set_target_power(Watts(180)).await.unwrap();
    // The second time within seconds it is not taken back at once.
    for _ in 0..2 {
        b.sim.revoke_control(TRAINER);
        run(&mut b.events, 1).await;
    }
    let writes = b.sim.control_writes(TRAINER).len();
    for watts in [100, 50] {
        let kept = trainer.set_target_power(Watts(watts)).await;
        assert_eq!(kept, Err(ControlError::Taken));
    }
    assert_eq!(b.sim.control_writes(TRAINER).len(), writes);
    let seen = notices(&run(&mut b.events, 6).await);
    assert!(seen.contains(&Notice::ControlRestored), "{seen:?}");
    assert_eq!(b.sim.load(), Some(Load::Power(Watts(50))));
}

/// Whatever Coach wants of a trainer that another app has, on the link where it was taken or on a
/// new one, and also if it wants to let go of it: it asks at the control's pace.
#[tokio::test(start_paused = true)]
async fn control_is_asked_for_at_one_pace_whoever_wants_it() {
    for has_new_link in [false, true] {
        for wants_release in [false, true] {
            let mut b = bench(TRAINER).await;
            let trainer = b.device.trainer().unwrap();
            trainer.set_target_power(Watts(180)).await.unwrap();
            b.sim.refuse_control(TRAINER, u32::MAX);
            b.sim.revoke_control(TRAINER);
            if has_new_link {
                b.sim.drop_link(TRAINER);
                run(&mut b.events, 3).await;
            }
            let from = b.sim.asked_for_control(TRAINER).len();
            for second in 0..60 {
                let wanted = if wants_release {
                    trainer.release().await.map(|_| ())
                } else {
                    trainer.set_target_power(Watts(100 + second)).await
                };
                assert_eq!(wanted, Err(ControlError::Taken));
                run(&mut b.events, 1).await;
            }
            let asked = b.sim.asked_for_control(TRAINER);
            let of = format!("new link {has_new_link}, release {wants_release}");
            assert!((2..=13).contains(&(asked.len() - from)), "{of}: {asked:?}");
            for pair in asked[from..].windows(2) {
                let apart = pair[1] - pair[0];
                assert!(apart >= Duration::from_secs(5), "{of}: {apart:?}");
            }
        }
    }
}

/// Another app takes the trainer while nothing is wanted of it, so nobody asks for it back. What is
/// wanted after that is kept, and asked for.
#[tokio::test(start_paused = true)]
async fn what_is_wanted_after_the_trainer_was_taken_is_put_back() {
    for what in ["a setting", "a start", "a setting after a release"] {
        let mut b = bench(TRAINER).await;
        let trainer = b.device.trainer().unwrap();
        let is_released = what == "a setting after a release";
        if is_released {
            trainer.set_target_power(Watts(180)).await.unwrap();
        }
        b.sim.refuse_control(TRAINER, u32::MAX);
        b.sim.revoke_control(TRAINER);
        run(&mut b.events, 1).await;
        if is_released {
            let refused = trainer.release().await;
            assert_eq!(refused, Err(ControlError::Taken));
        }
        let (kept, wanted) = if what == "a start" {
            (trainer.start().await, vec![0x07])
        } else {
            let kept = trainer.set_target_power(Watts(100)).await;
            (kept, vec![0x05, 100, 0])
        };
        assert_eq!(kept, Err(ControlError::Taken), "{what}");
        b.sim.refuse_control(TRAINER, 0);
        let seen = notices(&run(&mut b.events, 40).await);
        assert!(seen.contains(&Notice::ControlRestored), "{what}: {seen:?}");
        let last = b.sim.control_writes(TRAINER).pop();
        assert_eq!(last, Some(wanted), "{what}");
    }
}

/// The link was lost after another app had taken the trainer. On the new one nobody has it, as far
/// as is known: what is wanted then is sent, and not kept.
#[tokio::test(start_paused = true)]
async fn a_new_connection_is_not_taken() {
    let mut b = bench(TRAINER).await;
    let trainer = b.device.trainer().unwrap();
    b.sim.revoke_control(TRAINER);
    run(&mut b.events, 1).await;
    b.sim.drop_link(TRAINER);
    let seen = notices(&run(&mut b.events, 10).await);
    assert!(seen.contains(&Notice::Reconnected), "{seen:?}");
    assert_eq!(trainer.set_target_power(Watts(100)).await, Ok(()));
}

/// A setting is under way when another app takes the trainer, which refuses it. It is not forced
/// on it: it is kept, and what is put back is the newest.
#[tokio::test(start_paused = true)]
async fn a_setting_that_a_take_over_refuses_is_kept() {
    let mut b = bench(TRAINER).await;
    let trainer = b.device.trainer().unwrap();
    trainer.set_target_power(Watts(180)).await.unwrap();
    let before = b.sim.control_writes(TRAINER).len();
    b.sim.delay_responses(TRAINER, Duration::from_millis(500));
    b.sim.take_control_silently(TRAINER);
    let told = async {
        tokio::time::sleep(Duration::from_millis(100)).await;
        b.sim.revoke_control(TRAINER);
        trainer.set_target_power(Watts(50)).await
    };
    let (under_way, light) = tokio::join!(trainer.set_target_power(Watts(190)), told);
    assert_eq!(under_way, Err(ControlError::Taken));
    assert!(matches!(light, Ok(()) | Err(ControlError::Taken)));
    run(&mut b.events, 10).await;
    let writes = b.sim.control_writes(TRAINER).split_off(before);
    let is_190 = |write: &&Vec<u8>| **write == [0x05, 190, 0];
    assert_eq!(writes.iter().filter(is_190).count(), 1, "{writes:?}");
    assert_eq!(b.sim.load(), Some(Load::Power(Watts(50))));
}

/// An app that takes the trainer without the trainer saying so: a setting that is refused asks for
/// control once, and not again with every setting that follows.
#[tokio::test(start_paused = true)]
async fn two_apps_do_not_fight_faster_than_the_control_asks() {
    for says_so in [true, false] {
        let mut b = bench(TRAINER).await;
        let trainer = b.device.trainer().unwrap();
        trainer.set_target_power(Watts(180)).await.unwrap();
        let before = b.sim.control_writes(TRAINER).len();
        for second in 0..40 {
            if says_so {
                b.sim.revoke_control(TRAINER);
            } else {
                b.sim.take_control_silently(TRAINER);
            }
            let _ = trainer.set_target_power(Watts(180 + second)).await;
            run(&mut b.events, 1).await;
        }
        let writes = b.sim.control_writes(TRAINER);
        let asked = writes[before..].iter().filter(|write| write[..] == [0x00]);
        let asked = asked.count();
        assert!(
            (5..=11).contains(&asked),
            "{asked} times in 40 s, says so {says_so}"
        );
    }
}

#[tokio::test(start_paused = true)]
async fn a_dropped_link_is_retried_and_control_restored() {
    let mut b = bench(TRAINER).await;
    let trainer = b.device.trainer().unwrap();
    trainer.set_target_power(Watts(200)).await.unwrap();
    run(&mut b.events, 3).await;

    b.sim.fail_connects(TRAINER, 2);
    b.sim.drop_link(TRAINER);
    let seen = notices(&run(&mut b.events, 1).await);
    assert!(seen.contains(&Notice::Lost), "{seen:?}");
    assert_eq!(
        trainer.set_target_power(Watts(220)).await,
        Err(ControlError::NotConnected)
    );

    let events = run(&mut b.events, 20).await;
    let seen = notices(&events);
    let failures = seen
        .iter()
        .filter(|n| matches!(n, Notice::ReconnectFailed { .. }))
        .count();
    assert_eq!(failures, 2, "{seen:?}");
    assert!(seen.contains(&Notice::Reconnected));
    assert!(seen.contains(&Notice::ControlRestored));
    assert!(!powers(&events).is_empty());
    // The target chosen during the outage is the one restored.
    assert_eq!(
        b.sim.control_writes(TRAINER).last(),
        Some(&vec![0x05, 220, 0])
    );
}

#[tokio::test(start_paused = true)]
async fn cadence_starts_afresh_after_a_reconnection() {
    let mut b = bench(PEDALS).await;
    run(&mut b.events, 5).await;
    b.sim.drop_link(PEDALS);
    let events = run(&mut b.events, 10).await;
    let cadence = cadences(&events);
    assert!(!cadence.is_empty());
    assert!(
        cadence.iter().all(|c| (85.0..91.0).contains(c)),
        "{cadence:?}"
    );
    // One fewer cadence than power: the first report is only a baseline.
    assert_eq!(cadence.len() + 1, powers(&events).len());
}

#[tokio::test(start_paused = true)]
async fn a_released_trainer_is_not_taken_back() {
    let mut b = bench(TRAINER).await;
    let trainer = b.device.trainer().unwrap();
    trainer.set_target_power(Watts(200)).await.unwrap();
    trainer.release().await.unwrap();
    let writes = b.sim.control_writes(TRAINER).len();
    b.sim.drop_link(TRAINER);
    let seen = notices(&run(&mut b.events, 5).await);
    assert!(seen.contains(&Notice::Reconnected), "{seen:?}");
    assert_eq!(b.sim.control_writes(TRAINER).len(), writes);
}

#[tokio::test(start_paused = true)]
async fn releasing_during_an_outage_says_so() {
    let mut b = bench(TRAINER).await;
    let trainer = b.device.trainer().unwrap();
    trainer.set_target_power(Watts(200)).await.unwrap();
    b.sim.fail_connects(TRAINER, 100);
    b.sim.drop_link(TRAINER);
    run(&mut b.events, 1).await;
    assert_eq!(trainer.release().await, Err(ControlError::NotConnected));
    // The trainer may still hold the target: it is told as soon as it is back.
    b.sim.fail_connects(TRAINER, 0);
    let before = b.sim.control_writes(TRAINER).len();
    let seen = notices(&run(&mut b.events, 10).await);
    assert!(
        seen.contains(&Notice::Released(ReleaseStep::Reset)),
        "{seen:?}"
    );
    assert_eq!(
        &b.sim.control_writes(TRAINER)[before..],
        [vec![0x00], vec![0x01]]
    );
    // Told once is enough.
    assert_eq!(trainer.release().await, Ok(Released::NotHeld));
    assert_eq!(b.sim.control_writes(TRAINER).len(), before + 2);
}

#[tokio::test(start_paused = true)]
async fn the_battery_is_reported_where_there_is_one() {
    for (name, expected) in [(PEDALS, Some(87)), (TRAINER, None)] {
        let mut b = bench(name).await;
        let level = run(&mut b.events, 3)
            .await
            .iter()
            .find_map(|event| match event {
                DeviceEvent::Battery { percent, .. } => Some(*percent),
                _ => None,
            });
        assert_eq!(level, expected, "{name}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_rider_who_stops_reads_zero_everywhere() {
    let mut b = bench(PEDALS).await;
    run(&mut b.events, 5).await;
    b.sim.set_cadence(0.0);
    let seen = run(&mut b.events, 6).await;
    assert_eq!(cadences(&seen).last(), Some(&0.0));
    assert!(powers(&seen).iter().skip(1).all(|p| p.abs() <= 4));
    b.sim.set_cadence(90.0);
    let seen = run(&mut b.events, 5).await;
    assert!(cadences(&seen).last().is_some_and(|c| *c > 80.0));
}

#[tokio::test(start_paused = true)]
async fn losing_the_link_fails_the_command_in_flight() {
    let b = bench(TRAINER).await;
    let trainer = b.device.trainer().unwrap();
    trainer.request_control().await.unwrap();
    b.sim.silence_control(TRAINER, true);
    let (result, ()) = tokio::join!(trainer.set_target_power(Watts(100)), async {
        tokio::time::sleep(Duration::from_millis(100)).await;
        b.sim.drop_link(TRAINER);
    });
    assert_eq!(result, Err(ControlError::NotConnected));
}

#[tokio::test(start_paused = true)]
async fn closing_disconnects_and_a_held_device_is_busy() {
    let sim = SimTransport::new(1);
    let (device, _events) = open(&sim, TRAINER).await;
    assert!(sim.is_connected(TRAINER));
    let found = find(
        sim.scan().await.unwrap(),
        &[TRAINER.to_owned()],
        Duration::from_secs(5),
    )
    .await
    .unwrap();
    assert!(matches!(
        sim.connect(&found[0].id).await,
        Err(TransportError::Busy(_))
    ));
    device.close().await;
    assert!(!sim.is_connected(TRAINER));
}

#[tokio::test(start_paused = true)]
async fn closing_during_an_outage_returns() {
    let mut b = bench(TRAINER).await;
    b.sim.fail_connects(TRAINER, 100);
    b.sim.drop_link(TRAINER);
    run(&mut b.events, 40).await;
    b.device.close().await;
}

// ---- Release ---------------------------------------------------------------------

const RESET: u8 = 0x01;
const SET_POWER: u8 = 0x05;
const STOP: u8 = 0x08;
const SIMULATE: u8 = 0x11;

#[tokio::test(start_paused = true)]
async fn a_release_goes_down_the_ladder_until_a_step_is_accepted() {
    let refused = ResultCode::NotSupported;
    let cases: [(&[u8], Result<Released, ControlError>); 5] = [
        (&[], Ok(Released::By(ReleaseStep::Reset))),
        (&[RESET], Ok(Released::By(ReleaseStep::Stop))),
        (&[RESET, STOP], Ok(Released::By(ReleaseStep::LowestPower))),
        (
            &[RESET, STOP, SET_POWER],
            Ok(Released::By(ReleaseStep::LevelRoad)),
        ),
        (
            &[RESET, STOP, SET_POWER, SIMULATE],
            Err(ControlError::NotSupported),
        ),
    ];
    for (refusals, expected) in cases {
        let b = bench(TRAINER).await;
        let trainer = b.device.trainer().unwrap();
        trainer.set_target_power(Watts(200)).await.unwrap();
        for &op_code in refusals {
            b.sim.always_answer(TRAINER, op_code, refused);
        }
        assert_eq!(trainer.release().await, expected, "{refusals:?}");
        let held = expected.is_err().then_some(Load::Power(Watts(200)));
        // The simulated trainer takes the lowest power, 0 W, for a target.
        let is_free = [None, Some(Load::Power(Watts(0)))].contains(&b.sim.load());
        assert!(if held.is_some() {
            b.sim.load() == held
        } else {
            is_free
        });
        // Refused for good is still owed.
        assert_eq!(trainer.release().await.is_err(), expected.is_err());
    }
}

#[tokio::test(start_paused = true)]
async fn the_ladder_can_be_put_in_another_order() {
    let sim = SimTransport::new(1);
    let (device, _events) = open_with(&sim, TRAINER, |options| {
        options.control.release_order = vec![ReleaseStep::LevelRoad, ReleaseStep::Reset];
    })
    .await;
    // Says yes to a reset, and keeps its load.
    sim.always_answer(TRAINER, RESET, ResultCode::Success);
    let trainer = device.trainer().unwrap();
    trainer.set_target_power(Watts(200)).await.unwrap();
    assert_eq!(
        trainer.release().await,
        Ok(Released::By(ReleaseStep::LevelRoad))
    );
    assert_eq!(sim.load(), None);
}

#[tokio::test(start_paused = true)]
async fn a_release_does_not_wait_for_an_answer_that_was_lost() {
    let b = bench(TRAINER).await;
    let trainer = b.device.trainer().unwrap();
    trainer.set_target_power(Watts(150)).await.unwrap();
    b.sim.ignore_writes(TRAINER, 1);
    let command = {
        let trainer = Arc::clone(&trainer);
        tokio::spawn(async move { trainer.set_target_power(Watts(220)).await })
    };
    tokio::time::sleep(Duration::from_millis(100)).await;
    let started = tokio::time::Instant::now();
    trainer.release().await.unwrap();
    assert!(started.elapsed() < Duration::from_secs(1));
    assert_eq!(command.await.unwrap(), Err(ControlError::Overtaken));
    assert_eq!(b.sim.load(), None);
}

/// Every target power written after the first `from` writes.
fn targets(sim: &SimTransport, from: usize) -> Vec<Vec<u8>> {
    sim.control_writes(TRAINER)[from..]
        .iter()
        .filter(|write| write[0] == SET_POWER)
        .cloned()
        .collect()
}

#[tokio::test(start_paused = true)]
async fn only_what_is_still_wanted_is_restored() {
    // Changed while the link is down, and while the trainer that is back takes
    // its time to give control.
    for delay in [300, 2500] {
        for release in [false, true] {
            let mut b = bench(TRAINER).await;
            let trainer = b.device.trainer().unwrap();
            trainer.start().await.unwrap();
            trainer.set_target_power(Watts(214)).await.unwrap();
            b.sim.delay_responses(TRAINER, Duration::from_secs(3));
            let before = b.sim.control_writes(TRAINER).len();
            b.sim.drop_link(TRAINER);
            tokio::time::sleep(Duration::from_millis(delay)).await;
            if release {
                let _ = trainer.release().await;
            } else {
                let _ = trainer.set_target_power(Watts(92)).await;
            }
            run(&mut b.events, 40).await;
            let wanted: Vec<Vec<u8>> = targets(&b.sim, before);
            if release {
                assert_eq!(wanted, Vec::<Vec<u8>>::new(), "after {delay} ms");
                assert_eq!(b.sim.load(), None);
            } else {
                assert!(wanted.iter().all(|w| w[1] == 92), "{delay} ms: {wanted:?}");
                assert_eq!(b.sim.load(), Some(Load::Power(Watts(92))));
            }
        }
    }
}

#[tokio::test(start_paused = true)]
async fn a_setting_made_during_a_release_is_kept_for_a_reconnection() {
    let mut b = bench(TRAINER).await;
    let trainer = b.device.trainer().unwrap();
    trainer.set_target_power(Watts(150)).await.unwrap();
    b.sim.delay_responses(TRAINER, Duration::from_secs(1));
    let (released, set) = tokio::join!(trainer.release(), async {
        tokio::time::sleep(Duration::from_millis(500)).await;
        trainer.set_target_power(Watts(160)).await
    });
    released.unwrap();
    set.unwrap();
    b.sim.drop_link(TRAINER);
    run(&mut b.events, 20).await;
    assert_eq!(b.sim.load(), Some(Load::Power(Watts(160))));
    assert_eq!(targets(&b.sim, 0).last(), Some(&vec![SET_POWER, 160, 0]));
}

#[test]
fn the_default_release_starts_with_the_level_road_and_ends_with_reset() {
    // A KICKR CORE 2 answers "success" to a reset and keeps its load, so the
    // step that can be accepted without effect must be the last resort.
    assert_eq!(
        ReleaseStep::DEFAULT_ORDER.first(),
        Some(&ReleaseStep::LevelRoad)
    );
    assert_eq!(ReleaseStep::DEFAULT_ORDER.last(), Some(&ReleaseStep::Reset));
}

// ---- Loads other than a power ------------------------------------------------------

const SET_LEVEL: u8 = 0x04;

fn slope(percent: f32) -> SimulationParameters {
    SimulationParameters {
        grade: GradePercent(percent),
        rolling_resistance: 0.004,
        wind_resistance: 0.39,
        ..SimulationParameters::default()
    }
}

#[tokio::test(start_paused = true)]
async fn every_kind_of_load_is_held_and_released() {
    let level = Load::Level(ResistanceLevel::percent(40.0));
    for (load, op_code) in [
        (Load::Power(Watts(180)), SET_POWER),
        (Load::Road(slope(4.0)), SIMULATE),
        // A flat road is a load too, unlike the level road of a release.
        (Load::Road(slope(0.0)), SIMULATE),
        (level, SET_LEVEL),
    ] {
        let mut b = bench(TRAINER).await;
        let trainer = b.device.trainer().unwrap();
        trainer.hold(load).await.unwrap();
        assert_eq!(b.sim.load(), Some(load));
        assert_eq!(b.sim.control_writes(TRAINER)[1][0], op_code);
        // Put back like a power after an outage.
        b.sim.drop_link(TRAINER);
        run(&mut b.events, 5).await;
        assert_eq!(b.sim.load(), Some(load));
        assert_eq!(b.sim.control_writes(TRAINER).len(), 4, "{load:?}");
        trainer.release().await.unwrap();
        assert_eq!(b.sim.load(), None);
    }
}

#[tokio::test(start_paused = true)]
async fn the_last_load_asked_for_counts() {
    let mut b = bench(TRAINER).await;
    let trainer = b.device.trainer().unwrap();
    trainer.hold(Load::Power(Watts(180))).await.unwrap();
    b.sim.fail_connects(TRAINER, 1);
    b.sim.drop_link(TRAINER);
    run(&mut b.events, 1).await;
    assert_eq!(
        trainer.hold(Load::Road(slope(3.0))).await,
        Err(ControlError::NotConnected)
    );
    run(&mut b.events, 10).await;
    assert_eq!(b.sim.load(), Some(Load::Road(slope(3.0))));
    assert_eq!(targets(&b.sim, 2), Vec::<Vec<u8>>::new());
}
