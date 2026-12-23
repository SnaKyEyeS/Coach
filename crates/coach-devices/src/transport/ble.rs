//! Bluetooth Low Energy through `btleplug`. The only module that knows it.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use async_trait::async_trait;
use btleplug::api::{
    BDAddr, Central, CentralEvent, CentralState, CharPropFlags, Manager as _, Peripheral as _,
    ScanFilter, ValueNotification, WriteType,
};
use btleplug::platform::{Adapter, Manager, Peripheral};
use futures::{Stream, StreamExt};
use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;

use super::{
    Characteristic, CharacteristicId, Connection, DeviceId, Discovery, LinkState, Notifications,
    Properties, Scan, Service, Transport, TransportError, WriteKind,
};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(20);
const DISCOVERY_TIMEOUT: Duration = Duration::from_secs(20);
const OPERATION_TIMEOUT: Duration = Duration::from_secs(10);
/// How long to scan for a peripheral the stack no longer remembers.
const REDISCOVERY_TIMEOUT: Duration = Duration::from_secs(10);
const SCAN_POLL: Duration = Duration::from_millis(500);
/// Backup for a missed disconnection event.
const LINK_POLL: Duration = Duration::from_secs(2);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn translate(error: btleplug::Error) -> TransportError {
    use btleplug::Error as E;
    let text = error.to_string();
    let lower = text.to_lowercase();
    match error {
        E::PermissionDenied => {
            TransportError::AdapterUnavailable("permission denied by the system".into())
        }
        E::NoAdapterAvailable => TransportError::AdapterUnavailable("no adapter".into()),
        E::NotConnected => TransportError::NotConnected,
        E::NotSupported(what) => TransportError::NotSupported(what),
        E::TimedOut(_) => TransportError::Timeout("Bluetooth operation"),
        _ if lower.contains("inprogress")
            || lower.contains("in progress")
            || lower.contains("busy") =>
        {
            TransportError::Busy(text)
        }
        _ if lower.contains("notready") || lower.contains("resource not ready") => {
            TransportError::AdapterUnavailable(
                "the adapter is not ready (try `bluetoothctl power on`)".into(),
            )
        }
        _ => TransportError::Backend(text),
    }
}

async fn bounded<T>(
    what: &'static str,
    operation: impl Future<Output = btleplug::Result<T>>,
) -> Result<T, TransportError> {
    tokio::time::timeout(OPERATION_TIMEOUT, operation)
        .await
        .map_err(|_| TransportError::Timeout(what))?
        .map_err(translate)
}

/// The address where the platform gives one, else the platform's own id.
fn device_id(peripheral: &Peripheral) -> DeviceId {
    let address = peripheral.address();
    if address == BDAddr::default() {
        DeviceId(peripheral.id().to_string())
    } else {
        DeviceId(address.to_string())
    }
}

/// The system's Bluetooth adapter.
pub struct BleTransport {
    adapter: Adapter,
    /// Scans in progress: discovery stops when the last one ends.
    scans: Arc<tokio::sync::Mutex<usize>>,
}

impl BleTransport {
    /// Opens the first adapter.
    ///
    /// # Errors
    ///
    /// If the Bluetooth service cannot be reached, there is no adapter, or it
    /// is powered off.
    pub async fn new() -> Result<Self, TransportError> {
        let unavailable = |e: btleplug::Error| {
            TransportError::AdapterUnavailable(format!(
                "cannot reach the system's Bluetooth service ({e}); is bluetoothd running?"
            ))
        };
        let manager = Manager::new().await.map_err(unavailable)?;
        let adapter = manager
            .adapters()
            .await
            .map_err(unavailable)?
            .into_iter()
            .next()
            .ok_or_else(|| TransportError::AdapterUnavailable("no adapter found".into()))?;
        let transport = Self {
            adapter,
            scans: Arc::default(),
        };
        transport.check_powered().await?;
        Ok(transport)
    }

    async fn check_powered(&self) -> Result<(), TransportError> {
        match bounded("adapter state", self.adapter.adapter_state()).await? {
            CentralState::PoweredOff => Err(TransportError::AdapterUnavailable(
                "the adapter is off (try `bluetoothctl power on`)".into(),
            )),
            _ => Ok(()),
        }
    }

    async fn known(&self, id: &DeviceId) -> Result<Option<Peripheral>, TransportError> {
        let peripherals = bounded("list devices", self.adapter.peripherals()).await?;
        Ok(peripherals.into_iter().find(|p| device_id(p) == *id))
    }

    /// The peripheral, scanning for it if the stack has forgotten it.
    async fn peripheral(&self, id: &DeviceId) -> Result<Peripheral, TransportError> {
        if let Some(peripheral) = self.known(id).await? {
            return Ok(peripheral);
        }
        let mut scan = self.scan().await?;
        let found = tokio::time::timeout(REDISCOVERY_TIMEOUT, async {
            while let Some(discovery) = scan.recv().await {
                if discovery.id == *id {
                    return true;
                }
            }
            false
        })
        .await
        .unwrap_or(false);
        let peripheral = if found { self.known(id).await? } else { None };
        peripheral.ok_or_else(|| TransportError::DeviceNotFound(id.clone()))
    }
}

async fn describe(peripheral: &Peripheral) -> Option<Discovery> {
    let properties = peripheral.properties().await.ok().flatten()?;
    Some(Discovery {
        id: device_id(peripheral),
        name: properties.advertisement_name.or(properties.local_name),
        rssi: properties.rssi,
        services: properties.services,
    })
}

#[async_trait]
impl Transport for BleTransport {
    async fn scan(&self) -> Result<Scan, TransportError> {
        self.check_powered().await?;
        {
            let mut scans = self.scans.lock().await;
            if *scans == 0 {
                bounded("start scan", self.adapter.start_scan(ScanFilter::default())).await?;
            }
            *scans += 1;
        }
        let (sender, receiver) = mpsc::unbounded_channel();
        let adapter = self.adapter.clone();
        let scans = Arc::clone(&self.scans);
        tokio::spawn(async move {
            let mut reported: HashMap<DeviceId, Discovery> = HashMap::new();
            let mut poll = tokio::time::interval(SCAN_POLL);
            loop {
                tokio::select! {
                    () = sender.closed() => break,
                    _ = poll.tick() => {}
                }
                let Ok(peripherals) = adapter.peripherals().await else {
                    continue;
                };
                for peripheral in peripherals {
                    let Some(discovery) = describe(&peripheral).await else {
                        continue;
                    };
                    // Signal strength alone changing is not news.
                    let news = reported.get(&discovery.id).is_none_or(|previous| {
                        previous.name != discovery.name
                            || previous.services != discovery.services
                            || previous.rssi.is_some() != discovery.rssi.is_some()
                    });
                    if news {
                        reported.insert(discovery.id.clone(), discovery.clone());
                        if sender.send(discovery).is_err() {
                            break;
                        }
                    }
                }
            }
            let mut scans = scans.lock().await;
            *scans = scans.saturating_sub(1);
            if *scans == 0 {
                // Fails only if discovery already stopped.
                let _ = adapter.stop_scan().await;
            }
        });
        Ok(receiver)
    }

    async fn connect(&self, id: &DeviceId) -> Result<Box<dyn Connection>, TransportError> {
        self.check_powered().await?;
        let peripheral = self.peripheral(id).await?;
        // Subscribe to events first, so that a loss right after connecting is
        // not missed.
        let events = bounded("adapter events", self.adapter.events()).await?;
        peripheral
            .connect_with_timeout(CONNECT_TIMEOUT)
            .await
            .map_err(|e| match translate(e) {
                TransportError::Backend(text) => TransportError::ConnectionFailed(text),
                TransportError::Timeout(_) => {
                    TransportError::ConnectionFailed("no answer from the device".into())
                }
                other => other,
            })?;
        // The caller may give up during service discovery: the link must not
        // outlive the attempt.
        let mut abandoned = DisconnectOnDrop(Some(peripheral.clone()));
        let established = BleConnection::establish(peripheral.clone(), events).await;
        abandoned.0 = None;
        match established {
            Ok(connection) => Ok(Box::new(connection)),
            Err(error) => {
                let _ = peripheral.disconnect().await;
                Err(error)
            }
        }
    }
}

/// Disconnects the peripheral it still holds when dropped.
struct DisconnectOnDrop(Option<Peripheral>);

impl Drop for DisconnectOnDrop {
    fn drop(&mut self) {
        if let (Some(peripheral), Ok(runtime)) =
            (self.0.take(), tokio::runtime::Handle::try_current())
        {
            runtime.spawn(async move {
                // Nobody is left to tell about a failure.
                let _ = peripheral.disconnect().await;
            });
        }
    }
}

/// Where each characteristic's notifications go. `None` once the link is down.
type Routes = Arc<Mutex<Option<HashMap<CharacteristicId, mpsc::UnboundedSender<Vec<u8>>>>>>;

struct BleConnection {
    peripheral: Peripheral,
    routes: Routes,
    link: Arc<watch::Sender<bool>>,
    dispatcher: JoinHandle<()>,
}

impl BleConnection {
    async fn establish(
        peripheral: Peripheral,
        events: impl Stream<Item = CentralEvent> + Send + Unpin + 'static,
    ) -> Result<Self, TransportError> {
        tokio::time::timeout(DISCOVERY_TIMEOUT, peripheral.discover_services())
            .await
            .map_err(|_| TransportError::Timeout("service discovery"))?
            .map_err(translate)?;
        let notifications = bounded("notifications", peripheral.notifications()).await?;
        let routes: Routes = Arc::new(Mutex::new(Some(HashMap::new())));
        let link = Arc::new(watch::Sender::new(true));
        let dispatcher = tokio::spawn(dispatch(
            peripheral.clone(),
            notifications,
            events,
            Arc::clone(&routes),
            Arc::clone(&link),
        ));
        Ok(Self {
            peripheral,
            routes,
            link,
            dispatcher,
        })
    }

    fn characteristic(
        &self,
        id: CharacteristicId,
    ) -> Result<btleplug::api::Characteristic, TransportError> {
        if !*self.link.borrow() {
            return Err(TransportError::NotConnected);
        }
        self.peripheral
            .characteristics()
            .into_iter()
            .find(|c| c.service_uuid == id.service && c.uuid == id.characteristic)
            .ok_or_else(|| {
                TransportError::NotSupported(format!("no characteristic {}", id.characteristic))
            })
    }

    fn close(&self) {
        *lock(&self.routes) = None;
        self.link.send_replace(false);
    }
}

/// Routes notifications until the link is lost.
async fn dispatch(
    peripheral: Peripheral,
    mut notifications: impl Stream<Item = ValueNotification> + Unpin,
    mut events: impl Stream<Item = CentralEvent> + Unpin,
    routes: Routes,
    link: Arc<watch::Sender<bool>>,
) {
    let id = peripheral.id();
    let mut poll = tokio::time::interval(LINK_POLL);
    loop {
        tokio::select! {
            // Deliver what has arrived before acting on a disconnection.
            biased;
            notification = notifications.next() => {
                let Some(notification) = notification else { break };
                let key = CharacteristicId {
                    service: notification.service_uuid,
                    characteristic: notification.uuid,
                };
                if let Some(sender) = lock(&routes).as_ref().and_then(|r| r.get(&key)) {
                    // A dropped receiver means nobody is interested any more.
                    let _ = sender.send(notification.value);
                }
            }
            event = events.next() => match event {
                Some(CentralEvent::DeviceDisconnected(lost)) if lost == id => break,
                Some(_) => {}
                None => break,
            },
            _ = poll.tick() => {
                let connected = bounded("link state", peripheral.is_connected()).await;
                if !matches!(connected, Ok(true)) {
                    break;
                }
            }
        }
    }
    *lock(&routes) = None;
    link.send_replace(false);
}

fn properties(flags: CharPropFlags) -> Properties {
    Properties {
        read: flags.contains(CharPropFlags::READ),
        write: flags.contains(CharPropFlags::WRITE),
        write_without_response: flags.contains(CharPropFlags::WRITE_WITHOUT_RESPONSE),
        notify: flags.contains(CharPropFlags::NOTIFY),
        indicate: flags.contains(CharPropFlags::INDICATE),
    }
}

#[async_trait]
impl Connection for BleConnection {
    fn services(&self) -> Vec<Service> {
        self.peripheral
            .services()
            .into_iter()
            .map(|service| Service {
                uuid: service.uuid,
                characteristics: service
                    .characteristics
                    .into_iter()
                    .map(|c| Characteristic {
                        uuid: c.uuid,
                        properties: properties(c.properties),
                    })
                    .collect(),
            })
            .collect()
    }

    async fn read(&self, id: CharacteristicId) -> Result<Vec<u8>, TransportError> {
        let characteristic = self.characteristic(id)?;
        bounded("read", self.peripheral.read(&characteristic)).await
    }

    async fn write(
        &self,
        id: CharacteristicId,
        data: &[u8],
        kind: WriteKind,
    ) -> Result<(), TransportError> {
        let characteristic = self.characteristic(id)?;
        let kind = match kind {
            WriteKind::WithResponse => WriteType::WithResponse,
            WriteKind::WithoutResponse => WriteType::WithoutResponse,
        };
        bounded("write", self.peripheral.write(&characteristic, data, kind)).await
    }

    async fn subscribe(&self, id: CharacteristicId) -> Result<Notifications, TransportError> {
        let characteristic = self.characteristic(id)?;
        let (sender, receiver) = mpsc::unbounded_channel();
        lock(&self.routes)
            .as_mut()
            .ok_or(TransportError::NotConnected)?
            .insert(id, sender);
        bounded("subscribe", self.peripheral.subscribe(&characteristic)).await?;
        Ok(receiver)
    }

    async fn disconnect(&self) -> Result<(), TransportError> {
        self.close();
        self.dispatcher.abort();
        bounded("disconnect", self.peripheral.disconnect()).await
    }

    fn link(&self) -> LinkState {
        self.link.subscribe()
    }
}

impl Drop for BleConnection {
    fn drop(&mut self) {
        self.dispatcher.abort();
    }
}
