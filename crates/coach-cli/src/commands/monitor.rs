//! `coach monitor`: live values once a second, and captures.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use coach_core::gatt::service as svc;
use coach_core::sample::{BalanceReference, PowerBalance};
use coach_core::units::Instant;
use coach_devices::device::{DeviceEvent, Notice};
use coach_devices::hub::{DeviceHub, HubOptions, Readings, Timed};
use coach_devices::select::{find, scan_for};
use coach_devices::transport::{Discovery, Scan, Transport};
use tokio::time::MissedTickBehavior;

use super::devices::{Recording, connect, state};
use super::{FIND_TIMEOUT, last_word, open_log, say, time_limit, unless_interrupted};
use crate::Result;
use crate::interrupt::Interrupt;

/// A value older than this is no longer shown.
const STALE_MS: u64 = 3500;

/// What a device has measured so far, `-` for what is stale.
fn line(readings: &Readings, now: Instant) -> String {
    fn field<T>(
        value: &Option<Timed<T>>,
        now: Instant,
        show: impl Fn(&T) -> String,
    ) -> Option<String> {
        value.as_ref().map(|timed| {
            if now.millis_since(timed.at) > STALE_MS {
                "-".to_owned()
            } else {
                show(&timed.value)
            }
        })
    }
    let fields: Vec<String> = [
        field(&readings.power, now, |w| format!("{} W", w.0)),
        field(&readings.balance, now, |&b| balance(b)),
        field(&readings.cadence, now, |c| format!("{:.0} rpm", c.0)),
        field(&readings.heart_rate, now, |h| format!("{} bpm", h.0)),
        field(&readings.speed, now, |s| format!("{:.1} km/h", s.0 * 3.6)),
        field(&readings.temperature, now, |t| format!("{:.1} °C", t.0)),
    ]
    .into_iter()
    .flatten()
    .collect();
    if fields.is_empty() {
        "no data".to_owned()
    } else {
        fields.join("  ")
    }
}

fn balance(balance: PowerBalance) -> String {
    let leg = match balance.reference {
        BalanceReference::Left => "L",
        BalanceReference::Right => "R",
        BalanceReference::Unknown => "balance (leg unknown)",
    };
    format!("{leg} {:.1} %", balance.percent)
}

/// Every heart-rate, power or trainer device heard.
async fn discover(scan: Scan) -> Result<Vec<Discovery>> {
    let mut found = scan_for(scan, Duration::from_secs(8), |_| None).await;
    found.retain(|device| device.rssi.is_some() && is_wanted(device));
    if found.is_empty() {
        return Err("no sensor or trainer found (run `coach scan`)".into());
    }
    Ok(found)
}

fn is_wanted(device: &Discovery) -> bool {
    [svc::HEART_RATE, svc::CYCLING_POWER, svc::FITNESS_MACHINE]
        .into_iter()
        .any(|service| device.advertises(service))
}

pub(crate) async fn run(
    transport: Arc<dyn Transport>,
    selectors: &[String],
    log: Option<PathBuf>,
    seconds: Option<u64>,
    interrupt: &mut Interrupt,
) -> Result<()> {
    say("looking for devices...")?;
    let hub = DeviceHub::new(transport, HubOptions::default());
    let search = async {
        let scan = hub.scan().await?;
        if selectors.is_empty() {
            discover(scan).await
        } else {
            Ok(find(scan, selectors, FIND_TIMEOUT).await?)
        }
    };
    let Some(targets) = unless_interrupted(search, interrupt).await else {
        return Ok(());
    };
    let mut targets = targets?;
    // Two selectors may name the same device.
    targets.sort_by(|a, b| a.id.cmp(&b.id));
    targets.dedup_by(|a, b| a.id == b.id);

    let recording = Recording::start(&hub, open_log(log.as_deref())?, &targets)?;
    let result = match unless_interrupted(connect(&hub, &targets), interrupt).await {
        Some(Ok(_)) => show(&hub, seconds, interrupt).await,
        Some(Err(error)) => Err(error),
        None => Ok(()),
    };
    if let Some(count) = recording.finish(hub).await {
        last_word(format_args!("{count} records logged"));
    }
    result
}

async fn show(hub: &DeviceHub, seconds: Option<u64>, interrupt: &mut Interrupt) -> Result<()> {
    let mut events = hub.listen();
    for device in hub.states().borrow().iter() {
        say(format_args!(
            "connected: {} [{}] {:?}",
            device.known.name, device.known.address, device.known.capabilities
        ))?;
    }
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

/// One line with what every device measures.
pub(crate) fn print_values(hub: &DeviceHub) -> std::io::Result<()> {
    let now = hub.clock().now();
    let columns: Vec<String> = hub
        .states()
        .borrow()
        .iter()
        .map(|device| format!("{}: {}", device.known.name, line(&device.readings, now)))
        .collect();
    say(format_args!(
        "{:>5} s | {}",
        now.0 / 1000,
        columns.join(" | ")
    ))
}

/// Says what is worth a line of its own.
pub(crate) fn tell(hub: &DeviceHub, event: &DeviceEvent) -> Result<()> {
    let name = || state(hub, event.source()).map(|device| device.known.name);
    match event {
        DeviceEvent::Battery { percent, .. } => {
            say(format_args!("{}: battery {percent} %", name()?))?;
        }
        DeviceEvent::Button { change, .. } => {
            let what = if change.is_pressed {
                "pressed"
            } else {
                "let go"
            };
            let shift = change.shift().map_or_else(String::new, |shift| {
                format!(": shift {shift:?}").to_lowercase()
            });
            say(format_args!(
                "{}: {:?} {what}{shift}",
                name()?,
                change.button
            ))?;
        }
        DeviceEvent::Notice { notice, .. } if *notice != Notice::Connected => {
            say(format_args!("! {}: {}", name()?, message(notice)))?;
        }
        _ => {}
    }
    Ok(())
}

/// A state change in words.
fn message(notice: &Notice) -> String {
    match notice {
        Notice::Connected => "connected".to_owned(),
        Notice::Reconnected => "reconnected".to_owned(),
        Notice::Lost => "connection lost, reconnecting".to_owned(),
        Notice::Silent => "nothing received for too long".to_owned(),
        Notice::Mute => "it connects but says nothing; tried less and less often".to_owned(),
        Notice::Stale(capability) => format!("no {capability:?} data any more"),
        Notice::Resumed(capability) => format!("{capability:?} data is back"),
        Notice::ControlUnavailable(error) => {
            format!("resistance cannot be controlled: {error}; connecting again")
        }
        Notice::Unavailable {
            characteristic,
            error,
        } => format!(
            "cannot listen to {}: {error}",
            crate::describe::characteristic(characteristic.characteristic)
        ),
        Notice::ReconnectFailed { attempt, error } => {
            format!("reconnection {attempt} failed: {error}")
        }
        Notice::Locked(true) => "locked by its maker: it tells of no button".to_owned(),
        Notice::Locked(false) => "unlocked by its maker".to_owned(),
        Notice::ControlLost => "the trainer took control away".to_owned(),
        Notice::ControlRestored => "control restored".to_owned(),
        Notice::Released(step) => format!("released ({})", step.name()),
        Notice::ControlNotRestored(error) => format!("control not restored: {error}"),
        Notice::Malformed {
            characteristic,
            error,
        } => format!(
            "bad data on {}: {error}",
            crate::describe::characteristic(characteristic.characteristic)
        ),
    }
}
