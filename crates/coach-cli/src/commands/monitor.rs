//! `coach monitor`: live values once a second, and captures.

use std::fs::File;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use coach_core::gatt::service as svc;
use coach_core::sample::{BalanceReference, PowerBalance, Reading, SourceId};
use coach_core::units::Instant;
use coach_devices::clock::SessionClock;
use coach_devices::device::{Device, DeviceEvent, DeviceOptions, Notice};
use coach_devices::select::{find, scan_for};
use coach_devices::transport::{Discovery, Transport, uuid16};
use tokio::sync::mpsc;
use tokio::time::MissedTickBehavior;

use super::{
    Capture, FIND_TIMEOUT, capture, close_all, last_word, open_log, record, say, time_limit,
    unless_interrupted,
};
use crate::Result;
use crate::interrupt::Interrupt;

/// A value older than this is no longer shown.
const STALE_MS: u64 = 3500;

/// The last value of each quantity of one device.
#[derive(Default)]
pub(crate) struct Latest {
    power: Option<(Instant, i16)>,
    balance: Option<(Instant, PowerBalance)>,
    cadence: Option<(Instant, f32)>,
    heart_rate: Option<(Instant, u16)>,
    speed: Option<(Instant, f32)>,
    temperature: Option<(Instant, f32)>,
}

impl Latest {
    pub(crate) fn take(&mut self, at: Instant, reading: &Reading) {
        match *reading {
            Reading::Power(w) => self.power = Some((at, w.0)),
            Reading::Balance(b) => self.balance = Some((at, b)),
            Reading::Cadence(c) => self.cadence = Some((at, c.0)),
            Reading::HeartRate(h) => self.heart_rate = Some((at, h.0)),
            Reading::Speed(s) => self.speed = Some((at, s.0)),
            Reading::Temperature(t) => self.temperature = Some((at, t.0)),
            Reading::RrIntervals(_) => {}
        }
    }

    /// The quantities the device has reported so far, `-` for stale ones.
    pub(crate) fn line(&self, now: Instant) -> String {
        fn field<T>(
            value: Option<(Instant, T)>,
            now: Instant,
            show: impl Fn(T) -> String,
        ) -> Option<String> {
            value.map(|(at, v)| {
                if now.millis_since(at) > STALE_MS {
                    "-".to_owned()
                } else {
                    show(v)
                }
            })
        }
        let fields: Vec<String> = [
            field(self.power, now, |v| format!("{v} W")),
            field(self.balance, now, balance),
            field(self.cadence, now, |v| format!("{v:.0} rpm")),
            field(self.heart_rate, now, |v| format!("{v} bpm")),
            field(self.speed, now, |v| format!("{:.1} km/h", v * 3.6)),
            field(self.temperature, now, |v| format!("{v:.1} °C")),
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
}

fn balance(balance: PowerBalance) -> String {
    let leg = match balance.reference {
        BalanceReference::Left => "L",
        BalanceReference::Right => "R",
        BalanceReference::Unknown => "balance (leg unknown)",
    };
    format!("{leg} {:.1} %", balance.percent)
}

struct Watched {
    name: String,
    id: String,
    latest: Latest,
}

/// Every heart-rate, power or trainer device heard.
async fn discover(transport: &dyn Transport) -> Result<Vec<Discovery>> {
    let wanted = [svc::HEART_RATE, svc::CYCLING_POWER, svc::FITNESS_MACHINE].map(uuid16);
    let mut found = scan_for(transport, Duration::from_secs(8), |_| None).await?;
    found.retain(|d| d.rssi.is_some() && d.services.iter().any(|s| wanted.contains(s)));
    if found.is_empty() {
        return Err("no sensor or trainer found (run `coach scan`)".into());
    }
    Ok(found)
}

pub(crate) async fn run(
    transport: Arc<dyn Transport>,
    selectors: &[String],
    log: Option<PathBuf>,
    seconds: Option<u64>,
    interrupt: &mut Interrupt,
) -> Result<()> {
    say("looking for devices...")?;
    let search = async {
        if selectors.is_empty() {
            discover(&*transport).await
        } else {
            Ok(find(&*transport, selectors, FIND_TIMEOUT).await?)
        }
    };
    let Some(targets) = unless_interrupted(search, interrupt).await else {
        return Ok(());
    };
    let mut targets = targets?;
    // Two selectors may name the same device.
    targets.sort_by(|a, b| a.id.cmp(&b.id));
    targets.dedup_by(|a, b| a.id == b.id);

    let file = open_log(log.as_deref())?;

    let clock = SessionClock::start();
    let (events, mut incoming) = mpsc::unbounded_channel();
    let mut devices = Vec::new();
    let mut watched = Vec::new();
    let mut failure = None;
    for (source, target) in (0..).zip(targets) {
        if interrupt.requested() {
            break;
        }
        let name = target.name.unwrap_or_else(|| target.id.to_string());
        let options = DeviceOptions::new(SourceId(source), clock.clone());
        match Device::open(
            Arc::clone(&transport),
            target.id.clone(),
            options,
            events.clone(),
        )
        .await
        {
            Ok(device) => {
                devices.push(device);
                watched.push(Watched {
                    name,
                    id: target.id.0,
                    latest: Latest::default(),
                });
            }
            Err(error) => {
                failure = Some(format!("{name}: {error}"));
                break;
            }
        }
    }

    let result = match failure {
        Some(failure) => Err(failure.into()),
        None => {
            show(
                &devices,
                &mut watched,
                file,
                &clock,
                &mut incoming,
                seconds,
                interrupt,
            )
            .await
        }
    };
    close_all(devices).await;
    result
}

async fn show(
    devices: &[Device],
    watched: &mut [Watched],
    file: Option<File>,
    clock: &SessionClock,
    incoming: &mut mpsc::UnboundedReceiver<DeviceEvent>,
    seconds: Option<u64>,
    interrupt: &mut Interrupt,
) -> Result<()> {
    for (device, watched) in devices.iter().zip(watched.iter()) {
        say(format_args!(
            "connected: {} [{}] {:?}",
            watched.name,
            watched.id,
            device.capabilities()
        ))?;
    }
    let mut capture = capture(file, watched.iter().map(|w| (w.id.clone(), w.name.clone())))?;

    let mut tick = tokio::time::interval(Duration::from_secs(1));
    tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let limit = time_limit(seconds);
    tokio::pin!(limit);
    let mut recorded = 0u64;
    while !interrupt.requested() {
        tokio::select! {
            () = interrupt.wait() => break,
            () = &mut limit => break,
            Some(event) = incoming.recv() => {
                recorded += u64::from(handle(event, watched, capture.as_mut())?);
            }
            _ = tick.tick() => print_values(watched, clock.now())?,
        }
    }
    // What arrived before the stop still belongs in the capture.
    while let Ok(event) = incoming.try_recv() {
        recorded += u64::from(handle(event, watched, capture.as_mut())?);
    }
    if capture.is_some() {
        last_word(format_args!("{recorded} records logged"));
    }
    Ok(())
}

fn print_values(watched: &[Watched], now: Instant) -> std::io::Result<()> {
    let columns: Vec<String> = watched
        .iter()
        .map(|w| format!("{}: {}", w.name, w.latest.line(now)))
        .collect();
    say(format_args!(
        "{:>5} s | {}",
        now.0 / 1000,
        columns.join(" | ")
    ))
}

/// Returns whether something was written to the capture.
fn handle(
    event: DeviceEvent,
    watched: &mut [Watched],
    capture: Option<&mut Capture>,
) -> Result<bool> {
    let index = |source: SourceId| usize::try_from(source.0).unwrap_or(usize::MAX);
    let Some(w) = watched.get_mut(index(event.source())) else {
        return Ok(false);
    };
    let written = record(capture, &w.id, &event)?;
    match event {
        DeviceEvent::Raw { .. } => {}
        DeviceEvent::Sample(sample) => w.latest.take(sample.at, &sample.reading),
        DeviceEvent::Battery { percent, .. } => {
            say(format_args!("{}: battery {percent} %", w.name))?;
        }
        DeviceEvent::Notice { notice, .. } => {
            if notice != Notice::Connected {
                say(format_args!("! {}: {}", w.name, message(&notice)))?;
            }
        }
    }
    Ok(written)
}

/// A state change in words.
pub(crate) fn message(notice: &Notice) -> String {
    match notice {
        Notice::Connected => "connected".to_owned(),
        Notice::Reconnected => "reconnected".to_owned(),
        Notice::Lost => "connection lost, reconnecting".to_owned(),
        Notice::Silent => "nothing received for too long".to_owned(),
        Notice::Stale(capability) => format!("no {capability:?} data any more"),
        Notice::Resumed(capability) => format!("{capability:?} data is back"),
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
