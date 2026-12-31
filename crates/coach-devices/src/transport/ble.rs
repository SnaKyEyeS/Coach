//! Bluetooth Low Energy through `btleplug`. The only module that knows it.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use async_trait::async_trait;
use btleplug::api::{
    BDAddr, Central, CentralEvent, CentralState, CharPropFlags, Manager as _, Peripheral as _,
    ScanFilter, ValueNotification, WriteType,
};
use btleplug::platform::{Adapter, Manager, Peripheral};
use futures::{Stream, StreamExt};
use tokio::runtime::Handle;
use tokio::sync::{mpsc, watch};
use tokio::task::{JoinHandle, spawn_blocking};

use super::{
    Characteristic, CharacteristicId, Connection, DeviceId, Discovery, LinkState, Notifications,
    Properties, Scan, Service, Transport, TransportError, WriteKind, first_name,
};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(20);
const DISCOVERY_TIMEOUT: Duration = Duration::from_secs(20);
const OPERATION_TIMEOUT: Duration = Duration::from_secs(10);
/// How long to scan for a peripheral the stack no longer remembers.
const REDISCOVERY_TIMEOUT: Duration = Duration::from_secs(10);
const SCAN_POLL: Duration = Duration::from_millis(500);
/// After so many polls in a row that fail there is nothing to scan with any more.
const SCAN_FAILURES: u32 = 10;
/// Backup for a missed disconnection event.
const LINK_POLL: Duration = Duration::from_secs(2);
/// How often in a row the link must be found down. A query that fails or takes long
/// says little: the bus may be busy, and the device keeps talking.
const LINK_DOWN: u32 = 2;

const ADAPTER_OFF: &str = "it is switched off; switch it on in the settings of the computer";
const NOT_ALLOWED: &str = if cfg!(target_os = "macos") {
    "Coach may not use it yet: allow it in System Settings, Privacy & Security, Bluetooth"
} else {
    "the system does not allow Coach to use it"
};
const NO_ADAPTER: &str = "no Bluetooth adapter found";

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn translate(error: btleplug::Error) -> TransportError {
    use btleplug::Error as E;
    let text = error.to_string();
    let lower = text.to_lowercase();
    match error {
        E::PermissionDenied => TransportError::AdapterUnavailable(NOT_ALLOWED.into()),
        E::NoAdapterAvailable => TransportError::AdapterUnavailable(NO_ADAPTER.into()),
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
            TransportError::AdapterUnavailable(ADAPTER_OFF.into())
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

/// Waits until the system's message bus answers, however long that takes: the connection to its
/// Bluetooth service is made only then.
///
/// libdbus makes that connection under a lock of the whole process, and takes the same lock
/// where another connection that has ended is let go of, which is on the thread of the devices.
/// So a bus that is silent would hold that thread as well. A connection of our own to its
/// address needs no such lock. Why it cannot be had, if it cannot, the usual way tells.
///
/// This stands in for the cure, which is the library's: to make its connection by the bus's
/// address, without that lock. Until then a bus that answers here and is slow or silent a
/// moment later still holds that thread while the real connection is made
/// (`docs/load-safety.md`, "Open").
#[cfg(target_os = "linux")]
fn wait_for_service() {
    /// Where it is if nobody says otherwise, as for libdbus.
    const USUAL: &str = "unix:path=/run/dbus/system_bus_socket";
    let named = std::env::var("DBUS_SYSTEM_BUS_ADDRESS");
    let address = named.as_deref().unwrap_or(USUAL);
    if let Ok(mut bus) = dbus::channel::Channel::open_private(address) {
        let _ = bus.register();
    }
}

#[cfg(not(target_os = "linux"))]
fn wait_for_service() {}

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
        let unavailable = |e: btleplug::Error| match e {
            btleplug::Error::PermissionDenied => translate(e),
            _ => TransportError::AdapterUnavailable(
                "it is not answering; if this lasts, restart the computer".into(),
            ),
        };
        // Connecting to the system's service blocks its thread, for as long as that service is
        // silent, and this is called on the one that tells the trainer what to do; in a ride,
        // too, after a fault of the adapter. So it is done on a thread that may wait. What is
        // connected lives in this runtime all the same, whose context that thread has.
        let connecting = spawn_blocking(|| {
            wait_for_service();
            Handle::current().block_on(Manager::new())
        });
        let manager = connecting
            .await
            .map_err(|error| TransportError::Backend(error.to_string()))?
            .map_err(unavailable)?;
        let adapter = manager
            .adapters()
            .await
            .map_err(unavailable)?
            .into_iter()
            .next()
            .ok_or_else(|| TransportError::AdapterUnavailable(NO_ADAPTER.into()))?;
        let transport = Self {
            adapter,
            scans: Arc::default(),
        };
        transport.check_powered().await?;
        Ok(transport)
    }

    async fn check_powered(&self) -> Result<(), TransportError> {
        match bounded("adapter state", self.adapter.adapter_state()).await? {
            CentralState::PoweredOff => Err(TransportError::AdapterUnavailable(ADAPTER_OFF.into())),
            // What macOS says as long as the user has not agreed. Scans would find nothing.
            CentralState::Unknown if cfg!(target_os = "macos") => {
                Err(TransportError::AdapterUnavailable(NOT_ALLOWED.into()))
            }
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
        name: first_name([properties.advertisement_name, properties.local_name]),
        rssi: properties.rssi,
        services: properties.services,
        maker_data: properties.manufacturer_data.into_iter().collect(),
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
            let mut failures = 0;
            while failures < SCAN_FAILURES {
                tokio::select! {
                    () = sender.closed() => break,
                    _ = poll.tick() => {}
                }
                let Ok(peripherals) = bounded("list devices", adapter.peripherals()).await else {
                    failures += 1;
                    continue;
                };
                failures = 0;
                for peripheral in peripherals {
                    let Some(discovery) = describe(&peripheral).await else {
                        continue;
                    };
                    // Signal strength alone changing is not news.
                    let news = reported.get(&discovery.id).is_none_or(|previous| {
                        previous.name != discovery.name
                            || previous.services != discovery.services
                            || previous.maker_data != discovery.maker_data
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
    /// As last heard; the system remembers it for a device it knows.
    maker_data: BTreeMap<u16, Vec<u8>>,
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
        let advertised = bounded("properties", peripheral.properties()).await;
        let maker_data = match advertised {
            Ok(Some(properties)) => properties.manufacturer_data.into_iter().collect(),
            // Nothing that a connection has to fail for.
            Ok(None) | Err(_) => BTreeMap::new(),
        };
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
            maker_data,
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

/// Returns once the link was found down several times in a row.
async fn found_down<F: Future<Output = bool>>(mut is_up: impl FnMut() -> F) {
    let mut poll = tokio::time::interval(LINK_POLL);
    poll.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut down = 0;
    while down < LINK_DOWN {
        poll.tick().await;
        down = if is_up().await { 0 } else { down + 1 };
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
    // Beside the notifications: a slow answer must not hold them up.
    let mut found_down = std::pin::pin!(found_down(|| {
        let peripheral = peripheral.clone();
        async move {
            let is_connected = bounded("link state", peripheral.is_connected()).await;
            matches!(is_connected, Ok(true))
        }
    }));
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
            () = &mut found_down => break,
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

    fn maker_data(&self, company: u16) -> Option<Vec<u8>> {
        self.maker_data.get(&company).cloned()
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

#[cfg(test)]
mod tests {
    use super::*;

    /// When a link that answers like this is given up; the last answer goes on.
    async fn given_up_after(answers: &[(bool, u64)]) -> Option<Duration> {
        let started = tokio::time::Instant::now();
        let mut asked = 0;
        let found_down = found_down(|| {
            let (is_up, takes_s) = answers[asked.min(answers.len() - 1)];
            asked += 1;
            async move {
                tokio::time::sleep(Duration::from_secs(takes_s)).await;
                is_up
            }
        });
        let limit = Duration::from_secs(600);
        let ended = tokio::time::timeout(limit, found_down).await;
        ended.ok().map(|()| started.elapsed())
    }

    #[tokio::test(start_paused = true)]
    async fn one_answer_does_not_make_a_lost_link() {
        let (up, down, slow) = ((true, 0), (false, 0), (false, 10));
        assert_eq!(given_up_after(&[up]).await, None);
        assert_eq!(given_up_after(&[up, down, up, slow, up]).await, None);
        let lost = given_up_after(&[up, down]).await;
        assert_eq!(lost, Some(Duration::from_secs(4)));
    }

    #[test]
    fn what_is_wrong_is_said_without_commands() {
        for error in [ADAPTER_OFF, NO_ADAPTER] {
            assert!(!error.contains('`') && !error.contains("ctl"), "{error}");
        }
    }
}
