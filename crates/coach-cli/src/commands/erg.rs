//! `coach erg`: hold a power, then give the trainer back.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use coach_core::sample::SourceId;
use coach_core::units::Watts;
use coach_devices::clock::SessionClock;
use coach_devices::control::{ControlError, ControlSettings, TrainerControl};
use coach_devices::device::{Device, DeviceEvent, DeviceOptions, Notice};
use coach_devices::transport::Transport;
use tokio::sync::mpsc;
use tokio::time::MissedTickBehavior;

use super::monitor::{Latest, message};
use super::{
    Capture, capture, describe_release, find_one, guarded, last_word, open_log, record, say,
    time_limit,
};
use crate::Result;
use crate::interrupt::Interrupt;

/// What to hold, and for how long.
#[derive(Clone, Copy)]
pub(crate) struct Order {
    pub(crate) watts: i16,
    /// Until Ctrl-C, without a limit.
    pub(crate) seconds: Option<u64>,
    /// How long to watch the trainer after its release.
    pub(crate) after: u64,
}

pub(crate) async fn run(
    transport: Arc<dyn Transport>,
    selector: &str,
    order: Order,
    control: ControlSettings,
    log: Option<PathBuf>,
    interrupt: &mut Interrupt,
) -> Result<()> {
    let Some(target) = find_one(&*transport, selector, interrupt).await? else {
        return Ok(());
    };
    let name = target.name.unwrap_or_else(|| target.id.to_string());
    let file = open_log(log.as_deref())?;
    let id = target.id.0.clone();
    let mut capture = capture(file, [(id.clone(), name.clone())])?;
    let clock = SessionClock::start();
    let (events, mut incoming) = mpsc::unbounded_channel();
    let options = DeviceOptions {
        control,
        ..DeviceOptions::new(SourceId(0), clock.clone())
    };
    let device = Device::open(transport, target.id, options, events).await?;
    let result = match device.trainer() {
        Some(trainer) => {
            interrupt.set_holds_trainer(true);
            let held = guarded(hold(
                &device,
                &*trainer,
                Watts(order.watts),
                &clock,
                &mut incoming,
                (capture.as_mut(), &id),
                order.seconds,
                interrupt,
            ))
            .await
            .flatten();
            // Release whatever happened above, before any printing.
            let released = trainer.release().await;
            interrupt.set_holds_trainer(false);
            match (released, held) {
                (Ok(released), held) => {
                    last_word(describe_release(released));
                    let limit = Some(order.after).filter(|&after| after > 0 && held.is_ok());
                    if limit.is_some() {
                        say("the resistance should be gone now: is it?")?;
                        let log = (capture.as_mut(), id.as_str());
                        watch(&clock, &mut incoming, log, limit, interrupt).await?;
                    }
                    held
                }
                (Err(error), Ok(())) => {
                    Err(format!("could not release the trainer: {error}").into())
                }
                (Err(error), Err(held)) => {
                    Err(format!("{held}; and the trainer could not be released: {error}").into())
                }
            }
        }
        None => Err(format!("{name} offers no standard (FTMS) trainer control").into()),
    };
    device.close().await;
    // The release and the last answers belong in the capture too.
    while let Ok(event) = incoming.try_recv() {
        record(capture.as_mut(), &id, &event)?;
    }
    result
}

#[allow(clippy::too_many_arguments)]
async fn hold(
    device: &Device,
    trainer: &dyn TrainerControl,
    watts: Watts,
    clock: &SessionClock,
    incoming: &mut mpsc::UnboundedReceiver<DeviceEvent>,
    log: (Option<&mut Capture>, &str),
    seconds: Option<u64>,
    interrupt: &mut Interrupt,
) -> Result<()> {
    if let Some(range) = device.power_range() {
        say(format_args!(
            "trainer accepts {} to {} W in steps of {} W",
            range.minimum.0, range.maximum.0, range.increment
        ))?;
        if watts < range.minimum || watts > range.maximum {
            return Err(format!("{} W is outside the trainer's range", watts.0).into());
        }
    }
    trainer.request_control().await?;
    // Some machines want a started session, others have no such notion or
    // answer "failed" when already started.
    match trainer.start().await {
        Ok(()) | Err(ControlError::OperationFailed | ControlError::NotSupported) => {}
        Err(error) => return Err(error.into()),
    }
    trainer.set_target_power(watts).await?;
    say(format_args!(
        "target set to {} W (Ctrl-C to release)",
        watts.0
    ))?;
    watch(clock, incoming, log, seconds, interrupt).await
}

/// Shows and captures what the trainer says, for so long or until interrupted.
async fn watch(
    clock: &SessionClock,
    incoming: &mut mpsc::UnboundedReceiver<DeviceEvent>,
    (mut capture, id): (Option<&mut Capture>, &str),
    seconds: Option<u64>,
    interrupt: &mut Interrupt,
) -> Result<()> {
    let mut latest = Latest::default();
    let mut tick = tokio::time::interval(Duration::from_secs(1));
    tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let limit = time_limit(seconds);
    tokio::pin!(limit);
    while !interrupt.requested() {
        tokio::select! {
            () = interrupt.wait() => break,
            () = &mut limit => break,
            Some(event) = incoming.recv() => {
                record(capture.as_deref_mut(), id, &event)?;
                match event {
                    DeviceEvent::Sample(sample) => latest.take(sample.at, &sample.reading),
                    DeviceEvent::Notice { notice, .. } if notice != Notice::Connected => {
                        say(format_args!("! {}", message(&notice)))?;
                    }
                    _ => {}
                }
            }
            _ = tick.tick() => {
                let now = clock.now();
                say(format_args!("{:>5} s | {}", now.0 / 1000, latest.line(now)))?;
            }
        }
    }
    Ok(())
}
