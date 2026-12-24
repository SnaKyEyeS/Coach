//! `coach erg`: hold a power, then give the trainer back.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use coach_core::sample::SourceId;
use coach_core::units::Watts;
use coach_devices::control::{ControlError, ControlSettings, TrainerControl};
use coach_devices::hub::{DeviceHub, HubError, HubOptions};
use coach_devices::transport::Transport;
use tokio::time::MissedTickBehavior;

use super::devices::{Recording, connect};
use super::monitor::{print_values, tell};
use super::{
    describe_release, find_one, guarded, last_word, open_log, say, time_limit, unless_interrupted,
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
    let hub = DeviceHub::new(
        transport,
        HubOptions {
            control,
            ..HubOptions::default()
        },
    );
    let Some(target) = find_one(hub.scan().await?, selector, interrupt).await? else {
        return Ok(());
    };
    let targets = [target];
    let recording = Recording::start(&hub, open_log(log.as_deref())?, &targets)?;
    let result = match unless_interrupted(connect(&hub, &targets), interrupt).await {
        Some(Ok(sources)) => match sources.first() {
            Some(&source) => command(&hub, source, targets[0].label(), order, interrupt).await,
            None => Ok(()),
        },
        Some(Err(error)) => Err(error),
        None => Ok(()),
    };
    recording.finish(hub).await;
    result
}

/// Takes the trainer, holds the power and gives it back.
async fn command(
    hub: &DeviceHub,
    source: SourceId,
    name: &str,
    order: Order,
    interrupt: &mut Interrupt,
) -> Result<()> {
    let lease = hub.lease(source).await.map_err(|error| match error {
        HubError::NotATrainer => format!("{name} offers no standard (FTMS) trainer control"),
        error => format!("{name}: {error}"),
    })?;
    interrupt.set_holds_trainer(true);
    let held = guarded(hold(hub, lease.control(), order, interrupt))
        .await
        .flatten();
    // Release whatever happened above, before any printing.
    let released = lease.release().await;
    interrupt.set_holds_trainer(false);
    match (released, held) {
        (Ok(released), held) => {
            last_word(describe_release(released));
            if order.after > 0 && held.is_ok() {
                say("the resistance should be gone now: is it?")?;
                watch(hub, Some(order.after), interrupt).await?;
            }
            held
        }
        (Err(error), Ok(())) => Err(format!("could not release the trainer: {error}").into()),
        (Err(error), Err(held)) => {
            Err(format!("{held}; and the trainer could not be released: {error}").into())
        }
    }
}

async fn hold(
    hub: &DeviceHub,
    trainer: &dyn TrainerControl,
    order: Order,
    interrupt: &mut Interrupt,
) -> Result<()> {
    let watts = Watts(order.watts);
    if let Some(range) = trainer.power_range() {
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
    watch(hub, order.seconds, interrupt).await
}

/// Shows what the trainer says, for so long or until interrupted.
async fn watch(hub: &DeviceHub, seconds: Option<u64>, interrupt: &mut Interrupt) -> Result<()> {
    let mut events = hub.listen();
    let mut tick = tokio::time::interval(Duration::from_secs(1));
    tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let limit = time_limit(seconds);
    tokio::pin!(limit);
    while !interrupt.requested() {
        tokio::select! {
            () = interrupt.wait() => break,
            () = &mut limit => break,
            Some(event) = events.recv() => tell(hub, &event)?,
            _ = tick.tick() => print_values(hub)?,
        }
    }
    Ok(())
}
