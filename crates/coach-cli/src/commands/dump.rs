//! `coach dump`: everything a device exposes, in a form to paste back.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use coach_core::sample::SourceId;
use coach_devices::capture::to_hex;
use coach_devices::clock::SessionClock;
use coach_devices::device::{DeviceEvent, Notice, Reporter};
use coach_devices::record::recorded;
use coach_devices::transport::{CharacteristicId, Connection, Discovery, Transport};
use tokio::sync::mpsc;
use tokio::time::{Instant, timeout_at};

use super::{Capture, capture, find_one, open_log, record, say};
use crate::interrupt::Interrupt;
use crate::{Result, describe};

/// Notifications printed per characteristic.
const SHOWN_PER_CHARACTERISTIC: u32 = 5;

pub(crate) async fn run(
    transport: &dyn Transport,
    selector: &str,
    listen: u64,
    log: Option<PathBuf>,
    interrupt: &mut Interrupt,
) -> Result<()> {
    let Some(device) = find_one(transport.scan().await?, selector, interrupt).await? else {
        return Ok(());
    };
    say(format_args!(
        "device {} \"{}\"",
        device.id,
        device.name.as_deref().unwrap_or("")
    ))?;
    for &uuid in &device.services {
        say(format_args!("advertises {}", describe::service(uuid)))?;
    }
    if interrupt.requested() {
        return Ok(());
    }
    let mut log = Log::open(log.as_deref(), &device)?;
    let connected = transport.connect(&device.id).await?;
    let connection: Arc<dyn Connection> = match &log.reporter {
        Some(reporter) => {
            reporter.notice(Notice::Connected);
            recorded(connected, reporter.clone())
        }
        None => Arc::from(connected),
    };
    let result = inspect(&*connection, listen, &mut log, interrupt).await;
    if let Some(reporter) = &log.reporter
        && !*connection.link().borrow()
    {
        reporter.notice(Notice::Lost);
    }
    let disconnected = connection.disconnect().await;
    log.drain()?;
    result?;
    Ok(disconnected?)
}

/// The capture of a dump, if one was asked for.
struct Log {
    device: String,
    capture: Option<Capture>,
    reporter: Option<Reporter>,
    events: mpsc::UnboundedReceiver<DeviceEvent>,
}

impl Log {
    fn open(path: Option<&Path>, device: &Discovery) -> Result<Self> {
        let id = device.id.0.clone();
        let name = device.name.clone().unwrap_or_default();
        let capture = capture(open_log(path)?, [(id.clone(), name)])?;
        let (sender, events) = mpsc::unbounded_channel();
        let reporter = capture
            .is_some()
            .then(|| Reporter::new(SourceId(0), SessionClock::start(), sender));
        Ok(Self {
            device: id,
            capture,
            reporter,
            events,
        })
    }

    /// Writes what has happened so far.
    fn drain(&mut self) -> Result<()> {
        while let Ok(event) = self.events.try_recv() {
            record(self.capture.as_mut(), &self.device, &event)?;
        }
        Ok(())
    }
}

async fn inspect(
    connection: &dyn Connection,
    listen: u64,
    log: &mut Log,
    interrupt: &mut Interrupt,
) -> Result<()> {
    let mut subscribable = Vec::new();
    for service in connection.services() {
        say(format_args!(
            "\nservice {}",
            describe::service(service.uuid)
        ))?;
        for characteristic in &service.characteristics {
            let id = CharacteristicId {
                service: service.uuid,
                characteristic: characteristic.uuid,
            };
            say(format_args!(
                "  {}  [{}]",
                describe::characteristic(characteristic.uuid),
                characteristic.properties.names().join(", ")
            ))?;
            if characteristic.properties.can_subscribe() {
                subscribable.push(id);
            }
            if characteristic.properties.read && !interrupt.requested() {
                match connection.read(id).await {
                    Ok(data) => print_value("    read  ", id, &data)?,
                    Err(error) => say(format_args!("    read failed: {error}"))?,
                }
            }
        }
    }
    if listen > 0 && !subscribable.is_empty() && !interrupt.requested() {
        listen_to(connection, &subscribable, listen, log, interrupt).await?;
    }
    Ok(())
}

fn print_value(prefix: &str, id: CharacteristicId, data: &[u8]) -> std::io::Result<()> {
    say(format_args!("{prefix}hex {}", to_hex(data)))?;
    match describe::value(id.characteristic, data) {
        Some(decoded) => say(format_args!("{prefix}    = {decoded}")),
        None => Ok(()),
    }
}

async fn listen_to(
    connection: &dyn Connection,
    ids: &[CharacteristicId],
    seconds: u64,
    log: &mut Log,
    interrupt: &mut Interrupt,
) -> Result<()> {
    say(format_args!(
        "\nlistening for {seconds} s (turn the cranks, wear the strap)..."
    ))?;
    let (queue, mut incoming) = mpsc::unbounded_channel();
    for &id in ids {
        match connection.subscribe(id).await {
            Ok(mut notifications) => {
                let queue = queue.clone();
                tokio::spawn(async move {
                    while let Some(data) = notifications.recv().await {
                        if queue.send((id, data)).is_err() {
                            break;
                        }
                    }
                });
            }
            Err(error) => say(format_args!(
                "  cannot subscribe to {}: {error}",
                describe::characteristic(id.characteristic)
            ))?,
        }
    }
    drop(queue);
    let end = Instant::now() + Duration::from_secs(seconds);
    let mut counts: HashMap<CharacteristicId, u32> = HashMap::new();
    loop {
        let next = tokio::select! {
            next = timeout_at(end, incoming.recv()) => next,
            () = interrupt.wait() => break,
        };
        let Ok(Some((id, data))) = next else { break };
        log.drain()?;
        let count = counts.entry(id).or_default();
        *count += 1;
        if *count <= SHOWN_PER_CHARACTERISTIC {
            say(format_args!(
                "  {}",
                describe::characteristic(id.characteristic)
            ))?;
            print_value("    ", id, &data)?;
        }
    }
    say("\nnotifications received:")?;
    for &id in ids {
        say(format_args!(
            "  {}: {}",
            describe::characteristic(id.characteristic),
            counts.get(&id).copied().unwrap_or(0)
        ))?;
    }
    if !*connection.link().borrow() {
        return Err("the device disconnected while listening".into());
    }
    Ok(())
}
