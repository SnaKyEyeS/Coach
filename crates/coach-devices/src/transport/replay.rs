//! Devices played back from a [capture](crate::capture): what real devices said
//! goes through the drivers, the supervisor and the hub as if they were there.
//!
//! The recording runs on tokio's clock from the first connection on, for all its
//! devices together, and does not wait: who connects late has missed the
//! beginning. Links drop and come back when they did. A trainer answers
//! "success" to every command, since what is asked now is not what was asked
//! then; its readings stay those of the recording.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use async_trait::async_trait;
use coach_core::codec::ftms::{ControlPointResponse, ResultCode};
use coach_core::gatt::{characteristic as ch, service as svc};
use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;
use tokio::time::Instant;

use super::{
    Characteristic, CharacteristicId, Connection, DeviceId, Discovery, LinkState, Notifications,
    Properties, Scan, Service, Transport, TransportError, WriteKind,
};
use crate::capture::{CaptureSession, Kind, Record};

/// Something a device did by itself.
#[derive(Debug, Clone)]
struct Push {
    at: Duration,
    what: Pushed,
}

#[derive(Debug, Clone)]
enum Pushed {
    Value(CharacteristicId, Vec<u8>),
    Lost,
    Back,
}

/// One recorded device.
#[derive(Debug, Default)]
struct Tape {
    name: Option<String>,
    characteristics: BTreeMap<CharacteristicId, Properties>,
    /// The first value read of each characteristic.
    values: BTreeMap<CharacteristicId, Vec<u8>>,
    pushes: Vec<Push>,
}

fn control_point() -> CharacteristicId {
    CharacteristicId::standard(svc::FITNESS_MACHINE, ch::FITNESS_MACHINE_CONTROL_POINT)
}

impl Tape {
    fn take(&mut self, record: &Record, at: Duration) {
        let id = record
            .service
            .zip(record.characteristic)
            .map(|(service, characteristic)| CharacteristicId {
                service,
                characteristic,
            });
        let traffic = id.zip(record.payload());
        let what = match (record.kind, traffic) {
            (Kind::Lost, _) => Pushed::Lost,
            (Kind::Reconnected, _) => Pushed::Back,
            (Kind::Connected, _) | (_, None) => return,
            (Kind::Read, Some((id, value))) => {
                self.characteristics.entry(id).or_default().read = true;
                self.values.entry(id).or_insert(value);
                return;
            }
            (Kind::Write, Some((id, _))) => {
                self.characteristics.entry(id).or_default().write = true;
                return;
            }
            (kind @ (Kind::Notification | Kind::Indication), Some((id, value))) => {
                let properties = self.characteristics.entry(id).or_default();
                properties.notify |= kind == Kind::Notification;
                properties.indicate |= kind == Kind::Indication;
                if id == control_point() {
                    // An answer to somebody else.
                    return;
                }
                Pushed::Value(id, value)
            }
        };
        self.pushes.push(Push { at, what });
    }

    /// A trainer that nobody commanded shows no control point in a capture; it
    /// has one all the same.
    fn assume_control_point(&mut self) {
        let id = control_point();
        if self
            .characteristics
            .keys()
            .any(|known| known.service == id.service)
        {
            let properties = self.characteristics.entry(id).or_default();
            properties.write = true;
            properties.indicate = true;
        }
    }

    fn services(&self) -> Vec<Service> {
        let mut services: Vec<Service> = Vec::new();
        for (&id, &properties) in &self.characteristics {
            let characteristic = Characteristic {
                uuid: id.characteristic,
                properties,
            };
            match services.iter_mut().find(|s| s.uuid == id.service) {
                Some(service) => service.characteristics.push(characteristic),
                None => services.push(Service {
                    uuid: id.service,
                    characteristics: vec![characteristic],
                }),
            }
        }
        services
    }

    /// Whether it was within reach at that moment.
    fn is_there(&self, at: Duration) -> bool {
        let last = self
            .pushes
            .iter()
            .rfind(|push| push.at <= at && matches!(push.what, Pushed::Lost | Pushed::Back));
        !matches!(
            last,
            Some(Push {
                what: Pushed::Lost,
                ..
            })
        )
    }
}

/// A recording played back. Clones share it.
#[derive(Clone)]
pub struct ReplayTransport {
    tapes: Arc<BTreeMap<DeviceId, Arc<Tape>>>,
    /// When the recording began to run.
    started: Arc<Mutex<Option<Instant>>>,
}

impl ReplayTransport {
    /// The devices of one session of a capture.
    #[must_use]
    pub fn new(session: &CaptureSession) -> Self {
        let mut tapes: BTreeMap<DeviceId, Tape> = session
            .header
            .devices
            .iter()
            .map(|device| {
                let tape = Tape {
                    name: Some(device.name.clone()).filter(|name| !name.is_empty()),
                    ..Tape::default()
                };
                (DeviceId(device.id.clone()), tape)
            })
            .collect();
        let origin = session.records.first().map_or(0, |record| record.t_ms);
        for record in &session.records {
            let at = Duration::from_millis(record.t_ms.saturating_sub(origin));
            tapes
                .entry(DeviceId(record.device.clone()))
                .or_default()
                .take(record, at);
        }
        for tape in tapes.values_mut() {
            tape.assume_control_point();
        }
        Self {
            tapes: Arc::new(
                tapes
                    .into_iter()
                    .map(|(id, tape)| (id, Arc::new(tape)))
                    .collect(),
            ),
            started: Arc::default(),
        }
    }

    fn start(&self) -> Instant {
        *lock(&self.started).get_or_insert_with(Instant::now)
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[async_trait]
impl Transport for ReplayTransport {
    async fn scan(&self) -> Result<Scan, TransportError> {
        let (sender, receiver) = mpsc::unbounded_channel();
        for (id, tape) in &*self.tapes {
            // The receiver is right here.
            let _ = sender.send(Discovery {
                id: id.clone(),
                name: tape.name.clone(),
                rssi: Some(-55),
                services: tape.services().iter().map(|s| s.uuid).collect(),
                maker_data: BTreeMap::new(),
            });
        }
        // A real scan lasts until the caller gives up.
        tokio::spawn(async move { sender.closed().await });
        Ok(receiver)
    }

    async fn connect(&self, id: &DeviceId) -> Result<Box<dyn Connection>, TransportError> {
        let missing = || TransportError::DeviceNotFound(id.clone());
        let tape = self.tapes.get(id).ok_or_else(missing)?;
        let started = self.start();
        if !tape.is_there(started.elapsed()) {
            return Err(missing());
        }
        let link = Arc::new(watch::Sender::new(true));
        let subscribers = Subscribers::default();
        let player = tokio::spawn(play(
            Arc::clone(tape),
            started,
            Arc::clone(&subscribers),
            Arc::clone(&link),
        ));
        Ok(Box::new(ReplayConnection {
            tape: Arc::clone(tape),
            subscribers,
            link,
            player,
        }))
    }
}

type Subscribers = Arc<Mutex<BTreeMap<CharacteristicId, mpsc::UnboundedSender<Vec<u8>>>>>;

/// Plays one device from now until its link drops.
async fn play(
    tape: Arc<Tape>,
    started: Instant,
    subscribers: Subscribers,
    link: Arc<watch::Sender<bool>>,
) {
    let now = started.elapsed();
    for push in tape.pushes.iter().filter(|push| push.at > now) {
        tokio::time::sleep_until(started + push.at).await;
        match &push.what {
            Pushed::Value(id, value) => {
                if let Some(subscriber) = lock(&subscribers).get(id) {
                    // Gone is fine.
                    let _ = subscriber.send(value.clone());
                }
            }
            Pushed::Lost => {
                close(&subscribers, &link);
                return;
            }
            Pushed::Back => {}
        }
    }
}

fn close(subscribers: &Subscribers, link: &watch::Sender<bool>) {
    lock(subscribers).clear();
    link.send_replace(false);
}

struct ReplayConnection {
    tape: Arc<Tape>,
    subscribers: Subscribers,
    link: Arc<watch::Sender<bool>>,
    player: JoinHandle<()>,
}

impl ReplayConnection {
    fn properties(&self, id: CharacteristicId) -> Result<Properties, TransportError> {
        if !*self.link.borrow() {
            return Err(TransportError::NotConnected);
        }
        self.tape.characteristics.get(&id).copied().ok_or_else(|| {
            TransportError::NotSupported(format!("no characteristic {}", id.characteristic))
        })
    }
}

#[async_trait]
impl Connection for ReplayConnection {
    fn services(&self) -> Vec<Service> {
        self.tape.services()
    }

    async fn read(&self, id: CharacteristicId) -> Result<Vec<u8>, TransportError> {
        self.properties(id)?;
        let value = self.tape.values.get(&id).cloned();
        value.ok_or_else(|| TransportError::NotSupported("not readable".into()))
    }

    async fn write(
        &self,
        id: CharacteristicId,
        data: &[u8],
        _kind: WriteKind,
    ) -> Result<(), TransportError> {
        if !self.properties(id)?.write {
            return Err(TransportError::NotSupported("not writable".into()));
        }
        if id == control_point()
            && let (Some(&request), Some(subscriber)) =
                (data.first(), lock(&self.subscribers).get(&id))
        {
            let answer = ControlPointResponse {
                request,
                result: ResultCode::Success,
                parameter: Vec::new(),
            };
            let _ = subscriber.send(answer.encode());
        }
        Ok(())
    }

    async fn subscribe(&self, id: CharacteristicId) -> Result<Notifications, TransportError> {
        if !self.properties(id)?.can_subscribe() {
            return Err(TransportError::NotSupported("cannot subscribe".into()));
        }
        let (sender, receiver) = mpsc::unbounded_channel();
        lock(&self.subscribers).insert(id, sender);
        Ok(receiver)
    }

    async fn disconnect(&self) -> Result<(), TransportError> {
        self.player.abort();
        close(&self.subscribers, &self.link);
        Ok(())
    }

    fn link(&self) -> LinkState {
        self.link.subscribe()
    }
}

impl Drop for ReplayConnection {
    fn drop(&mut self) {
        self.player.abort();
    }
}
