//! The two devices of a trial and what is heard from them.

use std::sync::Arc;
use std::time::Duration;

use coach_core::codec::device_information::parse_string;
use coach_core::gatt::{characteristic as ch, service as svc};
use coach_devices::control::{ControlSettings, FtmsControl, GattControl};
use coach_devices::record::recorded;
use coach_devices::transport::{
    CharacteristicId, Connection, DeviceId, Notifications, Transport, TransportError,
};
use coach_devices::zwift::trainer::{self, TrainerService};
use serde_json::json;
use tokio::sync::mpsc;

use super::log::{Log, POWER_METER, TRAINER};

/// How long one attempt to connect may take.
const CONNECT: Duration = Duration::from_secs(20);
/// How often it is tried.
const ATTEMPTS: u32 = 3;

/// Where a payload came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Stream {
    /// The vendor's events and answers.
    Vendor,
    /// The trainer's indoor bike data.
    Bike,
    /// The trainer's cycling power.
    TrainerPower,
    /// The power meter.
    Meter,
}

pub(super) struct Bench {
    transport: Arc<dyn Transport>,
    trainer_id: DeviceId,
    meter_id: Option<DeviceId>,
    trainer: Option<Arc<dyn Connection>>,
    meter: Option<Arc<dyn Connection>>,
    /// The standard control of the trainer, only ever used to release it.
    pub(super) ftms: Arc<FtmsControl>,
    pub(super) service: Option<TrainerService>,
    /// Of the trainer's firmware, if it says.
    pub(super) firmware: Option<String>,
    /// Whether the vendor's notifications are listened to on this connection.
    has_session: bool,
    heard: mpsc::UnboundedSender<(Stream, Vec<u8>)>,
}

fn forward(stream: Stream, mut from: Notifications, to: mpsc::UnboundedSender<(Stream, Vec<u8>)>) {
    tokio::spawn(async move {
        while let Some(payload) = from.recv().await {
            if to.send((stream, payload)).is_err() {
                break;
            }
        }
    });
}

fn is_up(connection: Option<&Arc<dyn Connection>>) -> bool {
    connection.is_some_and(|c| *c.link().borrow())
}

impl Bench {
    pub(super) fn new(
        transport: Arc<dyn Transport>,
        trainer: DeviceId,
        meter: Option<DeviceId>,
    ) -> (Self, mpsc::UnboundedReceiver<(Stream, Vec<u8>)>) {
        let (heard, incoming) = mpsc::unbounded_channel();
        let bench = Self {
            transport,
            trainer_id: trainer,
            meter_id: meter,
            trainer: None,
            meter: None,
            ftms: Arc::new(FtmsControl::new(ControlSettings::default())),
            service: None,
            firmware: None,
            has_session: false,
            heard,
        };
        (bench, incoming)
    }

    /// An error in words, without the address it may hold.
    pub(super) fn plain(&self, error: impl std::fmt::Display) -> String {
        let mut text = error.to_string().replace(&self.trainer_id.0, "the trainer");
        if let Some(meter) = &self.meter_id {
            text = text.replace(&meter.0, "the power meter");
        }
        text
    }

    pub(super) fn has_meter(&self) -> bool {
        self.meter_id.is_some()
    }

    pub(super) fn trainer_is_up(&self) -> bool {
        is_up(self.trainer.as_ref())
    }

    /// Whether a meter that was asked for has no link.
    pub(super) fn meter_is_lost(&self) -> bool {
        self.has_meter() && !is_up(self.meter.as_ref())
    }

    async fn open(&self, id: &DeviceId, log: &Log) -> Result<Arc<dyn Connection>, TransportError> {
        let role = if *id == self.trainer_id {
            TRAINER
        } else {
            POWER_METER
        };
        let connection = tokio::time::timeout(CONNECT, self.transport.connect(id))
            .await
            .map_err(|_| TransportError::Timeout("connecting"))??;
        Ok(recorded(connection, log.reporter(role)))
    }

    async fn listen(
        &self,
        connection: &Arc<dyn Connection>,
        service: u16,
        characteristic: u16,
        stream: Stream,
    ) -> Result<bool, TransportError> {
        let services = connection.services();
        let Some(id) = CharacteristicId::find(&services, service, characteristic) else {
            return Ok(false);
        };
        forward(stream, connection.subscribe(id).await?, self.heard.clone());
        Ok(true)
    }

    /// Connects the trainer and sets up all but the vendor's side: nothing is written to
    /// it.
    pub(super) async fn connect_trainer(&mut self, log: &mut Log) -> Result<(), String> {
        self.has_session = false;
        self.ftms.detach().await;
        let id = self.trainer_id.clone();
        let connection = self.open(&id, log).await.map_err(|e| self.plain(e))?;
        self.service = trainer::find(&connection.services());
        let services = connection.services();
        if let Some(id) =
            CharacteristicId::find(&services, svc::DEVICE_INFORMATION, ch::FIRMWARE_REVISION)
            && let Ok(data) = connection.read(id).await
        {
            let revision = parse_string(&data);
            log.entry("firmware", json!({"revision": revision}));
            self.firmware = Some(revision);
        }
        if CharacteristicId::find(
            &services,
            svc::FITNESS_MACHINE,
            ch::FITNESS_MACHINE_CONTROL_POINT,
        )
        .is_none()
        {
            return Err("it has no standard (FTMS) control to release it by".to_owned());
        }
        Arc::clone(&self.ftms)
            .attach(Arc::clone(&connection), log.reporter(TRAINER))
            .await
            .map_err(|e| self.plain(e))?;
        for (service, characteristic, stream) in [
            (svc::FITNESS_MACHINE, ch::INDOOR_BIKE_DATA, Stream::Bike),
            (
                svc::CYCLING_POWER,
                ch::CYCLING_POWER_MEASUREMENT,
                Stream::TrainerPower,
            ),
        ] {
            self.listen(&connection, service, characteristic, stream)
                .await
                .map_err(|e| self.plain(e))?;
        }
        self.trainer = Some(connection);
        Ok(())
    }

    pub(super) async fn connect_meter(&mut self, log: &mut Log) -> Result<(), String> {
        let Some(id) = self.meter_id.clone() else {
            return Ok(());
        };
        let connection = self.open(&id, log).await.map_err(|e| self.plain(e))?;
        let has_power = self
            .listen(
                &connection,
                svc::CYCLING_POWER,
                ch::CYCLING_POWER_MEASUREMENT,
                Stream::Meter,
            )
            .await
            .map_err(|e| self.plain(e))?;
        if !has_power {
            return Err("the power meter measures no cycling power".to_owned());
        }
        self.meter = Some(connection);
        Ok(())
    }

    /// Connects the trainer again, a few times if need be.
    pub(super) async fn reconnect(&mut self, log: &mut Log) -> Result<(), String> {
        if let Some(connection) = self.trainer.take() {
            // Already gone is as good.
            let _ = connection.disconnect().await;
        }
        let mut attempt = 1;
        loop {
            match self.connect_trainer(log).await {
                Ok(()) => return Ok(()),
                Err(error) if attempt == ATTEMPTS => return Err(error),
                Err(_) => tokio::time::sleep(Duration::from_secs(2)).await,
            }
            attempt += 1;
        }
    }

    /// Listens to the vendor's notifications, once on each connection. This is the first
    /// thing that the vendor's service is asked for.
    pub(super) async fn open_session(&mut self) -> Result<(), String> {
        if self.has_session {
            return Ok(());
        }
        let (Some(connection), Some(service)) = (&self.trainer, self.service) else {
            return Err("there is no connection to the trainer".to_owned());
        };
        for id in [service.events, service.answers] {
            let from = connection.subscribe(id).await.map_err(|e| self.plain(e))?;
            forward(Stream::Vendor, from, self.heard.clone());
        }
        self.has_session = true;
        Ok(())
    }

    /// Writes to the vendor's service.
    pub(super) async fn write(&self, data: &[u8]) -> Result<(), String> {
        let (Some(connection), Some(service)) = (&self.trainer, self.service) else {
            return Err("there is no connection to the trainer".to_owned());
        };
        connection
            .write(service.commands, data, service.write_kind)
            .await
            .map_err(|e| self.plain(e))
    }

    pub(super) async fn disconnect(&mut self) {
        self.ftms.detach().await;
        for connection in [self.trainer.take(), self.meter.take()]
            .into_iter()
            .flatten()
        {
            // Already gone is as good.
            let _ = connection.disconnect().await;
        }
    }
}
