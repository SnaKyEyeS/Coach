//! Gathering the devices of a ride.

use std::sync::Arc;

use coach_core::sample::{Capability, SourceId};
use coach_devices::clock::SessionClock;
use coach_devices::control::ControlSettings;
use coach_devices::device::{Device, DeviceEvent, DeviceOptions, Events, LiveDevice};
use coach_devices::transport::{Discovery, Transport, TransportError};
use tokio::sync::mpsc;

use crate::device::DeviceInfo;

/// A device in use, with what identifies it.
pub struct ConnectedDevice {
    /// The device.
    pub device: Box<dyn LiveDevice>,
    /// The transport's identifier.
    pub id: String,
    /// Its name.
    pub name: String,
    /// What to call it next to its power; see [`DeviceInfo::label`].
    pub label: Option<String>,
}

impl ConnectedDevice {
    /// What the ride needs to know of it.
    #[must_use]
    pub fn info(&self) -> DeviceInfo {
        DeviceInfo {
            label: self.label.clone(),
            power_range: self
                .device
                .trainer()
                .and_then(|trainer| trainer.power_range()),
            ..DeviceInfo::new(
                self.device.source(),
                self.id.clone(),
                self.name.clone(),
                self.device.capabilities(),
            )
        }
    }
}

/// Connects devices one by one, all on one clock and one stream of events.
/// Dropping it disconnects them.
pub struct Connector {
    transport: Arc<dyn Transport>,
    clock: SessionClock,
    control: ControlSettings,
    events: Events,
    incoming: mpsc::UnboundedReceiver<DeviceEvent>,
    devices: Vec<ConnectedDevice>,
}

/// Connected devices and what they say.
pub struct Gathered {
    /// The devices.
    pub devices: Vec<ConnectedDevice>,
    /// Their events, from the first connection on.
    pub events: mpsc::UnboundedReceiver<DeviceEvent>,
    /// The clock that stamps the events.
    pub clock: SessionClock,
}

impl Connector {
    /// Starts the session clock.
    #[must_use]
    pub fn new(transport: Arc<dyn Transport>) -> Self {
        let (events, incoming) = mpsc::unbounded_channel();
        Self {
            transport,
            clock: SessionClock::start(),
            control: ControlSettings::default(),
            events,
            incoming,
            devices: Vec::new(),
        }
    }

    /// Changes how trainers are commanded, for the devices connected from now on.
    #[must_use]
    pub fn with_control(mut self, control: ControlSettings) -> Self {
        self.control = control;
        self
    }

    /// Connects a peripheral.
    ///
    /// # Errors
    /// If it cannot be connected.
    pub async fn connect(
        &mut self,
        discovery: &Discovery,
    ) -> Result<&ConnectedDevice, TransportError> {
        let number = u32::try_from(self.devices.len()).unwrap_or(u32::MAX);
        let device = Device::open(
            Arc::clone(&self.transport),
            discovery.id.clone(),
            DeviceOptions {
                control: self.control.clone(),
                ..DeviceOptions::new(SourceId(number), self.clock.clone())
            },
            self.events.clone(),
        )
        .await?;
        let index = self.devices.len();
        self.devices.push(ConnectedDevice {
            device: Box::new(device),
            id: discovery.id.0.clone(),
            name: discovery.label().to_owned(),
            label: None,
        });
        Ok(&self.devices[index])
    }

    /// The devices connected so far.
    #[must_use]
    pub fn devices(&self) -> &[ConnectedDevice] {
        &self.devices
    }

    /// Whether any device so far can do this.
    #[must_use]
    pub fn has(&self, capability: Capability) -> bool {
        self.devices
            .iter()
            .any(|connected| connected.device.capabilities().contains(&capability))
    }

    /// The devices, for a session.
    #[must_use]
    pub fn finish(self) -> Gathered {
        Gathered {
            devices: self.devices,
            events: self.incoming,
            clock: self.clock,
        }
    }

    /// Disconnects everything and waits until it is done.
    pub async fn close(self) {
        crate::rig::close_all(self.devices).await;
    }
}
