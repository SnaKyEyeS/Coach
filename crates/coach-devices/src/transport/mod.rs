//! What Coach needs from a way of reaching devices, in GATT terms: peripherals
//! with services and characteristics that can be read, written and subscribed.

mod ble;
pub mod replay;
pub mod sim;

use std::collections::BTreeMap;
use std::fmt;

use async_trait::async_trait;
use tokio::sync::{mpsc, watch};
use uuid::Uuid;

pub use ble::BleTransport;

/// The Bluetooth base UUID, under which 16-bit assigned numbers live.
const BASE_UUID: u128 = 0x0000_0000_0000_1000_8000_0080_5F9B_34FB;

/// The 128-bit form of a 16-bit assigned number.
#[must_use]
pub fn uuid16(short: u16) -> Uuid {
    Uuid::from_u128(BASE_UUID | (u128::from(short) << 96))
}

/// The 16-bit assigned number of a UUID, if it is one.
#[must_use]
pub fn short_uuid(uuid: Uuid) -> Option<u16> {
    let value = uuid.as_u128();
    let short = (value >> 96) as u16;
    (uuid16(short) == uuid).then_some(short)
}

/// Identifies a peripheral for one transport (on Linux, its Bluetooth
/// address).
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DeviceId(pub String);

impl fmt::Display for DeviceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// A peripheral seen by a scan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Discovery {
    /// Its identifier.
    pub id: DeviceId,
    /// Its advertised name, if any. Never a blank one: every transport gives what it hears
    /// through [`first_name`].
    pub name: Option<String>,
    /// Signal strength in dBm, if it was just heard.
    pub rssi: Option<i16>,
    /// Advertised service UUIDs.
    pub services: Vec<Uuid>,
    /// What makers add of their own, by the number assigned to each.
    pub maker_data: BTreeMap<u16, Vec<u8>>,
}

impl Discovery {
    /// Whether it advertises the service with this assigned number.
    #[must_use]
    pub fn advertises(&self, service: u16) -> bool {
        self.services.contains(&uuid16(service))
    }

    /// Its name, or its id if it has none.
    #[must_use]
    pub fn label(&self) -> &str {
        self.name.as_deref().unwrap_or(&self.id.0)
    }
}

/// The first of the names that a device gives itself in which there is something to read. A
/// blank one is no name: whoever asks for a name then sees a device without one.
fn first_name(names: impl IntoIterator<Item = Option<String>>) -> Option<String> {
    let mut names = names.into_iter().flatten();
    names.find(|name| !name.trim().is_empty())
}

/// What can be done with a characteristic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Properties {
    /// Readable.
    pub read: bool,
    /// Writable with response.
    pub write: bool,
    /// Writable without response.
    pub write_without_response: bool,
    /// Sends notifications.
    pub notify: bool,
    /// Sends indications.
    pub indicate: bool,
}

impl Properties {
    /// Whether it can be subscribed to.
    #[must_use]
    pub fn can_subscribe(&self) -> bool {
        self.notify || self.indicate
    }

    /// The names of the set properties.
    #[must_use]
    pub fn names(&self) -> Vec<&'static str> {
        [
            (self.read, "read"),
            (self.write, "write"),
            (self.write_without_response, "write-without-response"),
            (self.notify, "notify"),
            (self.indicate, "indicate"),
        ]
        .into_iter()
        .filter_map(|(set, name)| set.then_some(name))
        .collect()
    }
}

/// A characteristic of a connected peripheral.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Characteristic {
    /// Its UUID.
    pub uuid: Uuid,
    /// Its properties.
    pub properties: Properties,
}

/// A service of a connected peripheral.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Service {
    /// Its UUID.
    pub uuid: Uuid,
    /// Its characteristics.
    pub characteristics: Vec<Characteristic>,
}

/// Addresses one characteristic: the same characteristic UUID may appear in
/// several services.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CharacteristicId {
    /// The service.
    pub service: Uuid,
    /// The characteristic.
    pub characteristic: Uuid,
}

impl CharacteristicId {
    /// From two assigned numbers.
    #[must_use]
    pub fn standard(service: u16, characteristic: u16) -> Self {
        Self {
            service: uuid16(service),
            characteristic: uuid16(characteristic),
        }
    }

    /// The characteristic with these assigned numbers among `services`.
    #[must_use]
    pub fn find(services: &[Service], service: u16, characteristic: u16) -> Option<Self> {
        let wanted = Self::standard(service, characteristic);
        services
            .iter()
            .filter(|s| s.uuid == wanted.service)
            .flat_map(|s| &s.characteristics)
            .any(|c| c.uuid == wanted.characteristic)
            .then_some(wanted)
    }
}

/// How to write.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WriteKind {
    /// The peripheral acknowledges.
    WithResponse,
    /// No acknowledgement.
    WithoutResponse,
}

/// Why a transport operation failed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TransportError {
    /// There is no usable Bluetooth adapter.
    #[error("Bluetooth is not available: {0}")]
    AdapterUnavailable(String),
    /// The peripheral is a trainer, and its control cannot be set up.
    #[error("the trainer is there, but its resistance cannot be controlled yet: {0}")]
    ControlUnavailable(Box<TransportError>),
    /// The peripheral cannot be found.
    #[error(
        "device {0} not found (is it awake, in range, and not connected to another app or device?)"
    )]
    DeviceNotFound(DeviceId),
    /// Something else holds the peripheral or the adapter.
    #[error("device busy: {0} (close other apps using it: phone, head unit, Zwift, Wahoo app)")]
    Busy(String),
    /// Connecting failed.
    #[error(
        "connection failed: {0} (if another app or device holds the sensor, disconnect it there)"
    )]
    ConnectionFailed(String),
    /// The link is down.
    #[error("not connected")]
    NotConnected,
    /// The characteristic is missing or does not allow the operation.
    #[error("not supported: {0}")]
    NotSupported(String),
    /// No answer in time.
    #[error("timed out: {0}")]
    Timeout(&'static str),
    /// Anything else the underlying stack reports, in its own words.
    #[error("Bluetooth error: {0}")]
    Backend(String),
}

/// Discovered peripherals. A peripheral may be reported again when what is
/// known about it changes. Dropping the receiver stops the scan.
pub type Scan = mpsc::UnboundedReceiver<Discovery>;

/// Payloads of one subscribed characteristic. Ends when the link is lost.
pub type Notifications = mpsc::UnboundedReceiver<Vec<u8>>;

/// `true` while connected.
pub type LinkState = watch::Receiver<bool>;

/// A way of finding and connecting peripherals.
#[async_trait]
pub trait Transport: Send + Sync {
    /// Starts scanning.
    async fn scan(&self) -> Result<Scan, TransportError>;

    /// Connects and discovers services.
    async fn connect(&self, id: &DeviceId) -> Result<Box<dyn Connection>, TransportError>;
}

/// A connected peripheral.
#[async_trait]
pub trait Connection: Send + Sync {
    /// All services and characteristics.
    fn services(&self) -> Vec<Service>;

    /// What this maker's own data in the advertisement was, if that is known.
    fn maker_data(&self, _company: u16) -> Option<Vec<u8>> {
        None
    }

    /// Reads a characteristic.
    async fn read(&self, id: CharacteristicId) -> Result<Vec<u8>, TransportError>;

    /// Writes a characteristic.
    async fn write(
        &self,
        id: CharacteristicId,
        data: &[u8],
        kind: WriteKind,
    ) -> Result<(), TransportError>;

    /// Enables notifications or indications. Everything received after this
    /// returns is delivered.
    async fn subscribe(&self, id: CharacteristicId) -> Result<Notifications, TransportError>;

    /// Closes the link.
    async fn disconnect(&self) -> Result<(), TransportError>;

    /// The state of the link, to learn of its loss.
    fn link(&self) -> LinkState;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn assigned_numbers_round_trip() {
        let uuid = uuid16(0x2A37);
        assert_eq!(uuid.to_string(), "00002a37-0000-1000-8000-00805f9b34fb");
        assert_eq!(short_uuid(uuid), Some(0x2A37));
        let vendor = Uuid::from_u128(0xA026_E005_0A7D_4AB3_97FA_F150_0F9F_EB8B);
        assert_eq!(short_uuid(vendor), None);
    }

    #[test]
    fn a_blank_name_is_no_name() {
        let of = |names: [Option<&str>; 2]| first_name(names.map(|name| name.map(str::to_owned)));
        assert_eq!(of([Some(""), None]), None);
        assert_eq!(of([Some("  "), Some("")]), None);
        assert_eq!(of([Some(" "), Some("Strap")]).as_deref(), Some("Strap"));
        // What there is to read is left as it is.
        assert_eq!(of([Some("A "), Some("B")]).as_deref(), Some("A "));
    }
}
