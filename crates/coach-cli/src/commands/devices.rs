//! What the commands do with the device hub: connecting what was found, and
//! writing a capture.

use std::fs::File;
use std::time::Duration;

use coach_core::sample::SourceId;
use coach_devices::hub::{DeviceHub, DeviceState, Link, found};
use coach_devices::transport::Discovery;
use tokio::task::JoinHandle;

use super::{capture, last_word, record, say};
use crate::Result;

/// How often a connection is tried: one that fails often works the next time.
const ATTEMPTS: u32 = 3;

/// The device with this number, which the hub has.
pub(crate) fn state(hub: &DeviceHub, source: SourceId) -> Result<DeviceState> {
    let states = hub.states();
    let state = states.borrow().iter().find(|s| s.source == source).cloned();
    state.ok_or_else(|| "the device is gone".into())
}

/// Gives devices to the hub and waits until they are connected, one after the
/// other: adapters do not like to be asked for several at once.
pub(crate) async fn connect(hub: &DeviceHub, devices: &[Discovery]) -> Result<Vec<SourceId>> {
    let mut connected = Vec::new();
    for discovery in devices {
        let name = discovery.label();
        say(format_args!("connecting to {name}..."))?;
        let source = hub.remember(found(discovery));
        let mut states = hub.states();
        let mut failures = 0;
        loop {
            let state = state(hub, source)?;
            if state.link == Link::Connected {
                break;
            }
            if let Some(error) = state.error.filter(|_| state.failures > failures) {
                failures = state.failures;
                if failures >= ATTEMPTS {
                    return Err(format!("{name}: {error}").into());
                }
                say(format_args!("  {error}; trying again"))?;
            }
            states.changed().await?;
        }
        connected.push(source);
    }
    Ok(connected)
}

/// A capture being written while the hub lives.
pub(crate) struct Recording {
    task: Option<JoinHandle<u64>>,
}

impl Recording {
    /// Starts to write all that the hub's devices say and are told. To be called
    /// before they are connected, so that the beginning is not missed.
    pub(crate) fn start(
        hub: &DeviceHub,
        file: Option<File>,
        devices: &[Discovery],
    ) -> Result<Self> {
        let names = devices
            .iter()
            .map(|d| (d.id.0.clone(), d.name.clone().unwrap_or_default()));
        let Some(mut writer) = capture(file, names)? else {
            return Ok(Self { task: None });
        };
        let mut events = hub.listen();
        let states = hub.states();
        let task = tokio::spawn(async move {
            let mut count = 0;
            while let Some(event) = events.recv().await {
                let id = {
                    let states = states.borrow();
                    let mut states = states.iter();
                    let state = states.find(|state| state.source == event.source());
                    state.map(|state| state.known.address.clone())
                };
                let Some(id) = id else { continue };
                match record(Some(&mut writer), &id, &event) {
                    Ok(written) => count += u64::from(written),
                    Err(error) => {
                        // What the devices are used for matters more.
                        last_word(error);
                        break;
                    }
                }
            }
            count
        });
        Ok(Self { task: Some(task) })
    }

    /// Disconnects everything and waits until the last word is written: the
    /// release belongs in the capture. Returns the number of records.
    pub(crate) async fn finish(self, hub: DeviceHub) -> Option<u64> {
        hub.close().await;
        // The events end with the hub.
        drop(hub);
        match self.task {
            Some(task) => {
                // One that hangs is not worth waiting for: the devices are free.
                let task = tokio::time::timeout(Duration::from_secs(5), task).await;
                task.ok().and_then(std::result::Result::ok)
            }
            None => None,
        }
    }
}
