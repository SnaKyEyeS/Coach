//! Standard profiles: what to listen to and how to turn it into readings.
//!
//! A [`ProfileDriver`] handles one characteristic. A vendor-specific adapter is
//! one more driver, listed in [`DeviceOptions`](crate::device::DeviceOptions):
//! its [`connect`](ProfileDriver::connect) hook may write an unlock command,
//! start a stream, or poll. Drivers are built anew at each connection, so none
//! carries state (such as a cadence baseline) across a gap.

use std::collections::HashMap;
use std::mem::{Discriminant, discriminant};
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use coach_core::codec::CodecError;
use coach_core::codec::cadence::CadenceTracker;
use coach_core::codec::cycling_power::CyclingPowerMeasurement;
use coach_core::codec::environmental::Temperature;
use coach_core::codec::ftms::IndoorBikeData;
use coach_core::codec::heart_rate::HeartRateMeasurement;
use coach_core::gatt::{characteristic as ch, service as svc};
use coach_core::sample::{Capability, Reading};
use coach_core::units::Instant;
use tokio::sync::{Notify, mpsc};

use crate::button::ButtonChange;
use crate::shared::Shared;
use crate::transport::{
    CharacteristicId, Connection, Discovery, Notifications, Service, TransportError, uuid16,
};
use crate::vendors;

/// How often a characteristic that cannot notify is read.
pub const POLL_PERIOD: Duration = Duration::from_secs(10);

/// What a payload tells.
#[derive(Debug, Clone, PartialEq)]
pub enum Heard {
    /// A measured value.
    Reading(Reading),
    /// A button was pressed or let go.
    Button(ButtonChange),
    /// The charge of the battery in percent, where it comes with the rest.
    Battery(u8),
    /// Its maker has locked it, or unlocked it: told when it changes.
    Locked(bool),
}

fn measured(readings: Vec<Reading>) -> Vec<Heard> {
    readings.into_iter().map(Heard::Reading).collect()
}

/// Turns what one characteristic says into readings.
#[async_trait]
pub trait ProfileDriver: Send + Sync {
    /// The characteristic concerned.
    fn characteristic(&self) -> CharacteristicId;

    /// What the profile can report.
    fn capabilities(&self) -> &'static [Capability];

    /// The capabilities the device is expected to report all the time, and
    /// whose silence is therefore worth telling. Others are watched only once
    /// they have reported.
    fn expected(&self) -> &'static [Capability] {
        self.capabilities()
    }

    /// Whether it says something all the time, so that silence means trouble.
    fn is_talkative(&self) -> bool {
        true
    }

    /// How often payloads are expected.
    fn interval(&self) -> Duration {
        Duration::from_secs(1)
    }

    /// Called before [`connect`](Self::connect), for a device that works together with
    /// others: `shared` holds what their drivers have in common, `wake` has this device
    /// tried at once when it has no link. By default, does nothing.
    fn join(&mut self, _shared: &Shared, _wake: &Arc<Notify>) {}

    /// Sets the device up and returns the payloads to decode. By default,
    /// subscribes to the characteristic.
    ///
    /// # Errors
    ///
    /// If the profile cannot be used over this connection.
    async fn connect(
        &mut self,
        connection: &Arc<dyn Connection>,
    ) -> Result<Notifications, TransportError> {
        connection.subscribe(self.characteristic()).await
    }

    /// Decodes a payload received at `at`.
    ///
    /// # Errors
    ///
    /// If the payload is malformed.
    fn decode(&mut self, payload: &[u8], at: Instant) -> Result<Vec<Heard>, CodecError>;
}

/// Builds a driver if a peripheral's services call for it.
pub type DriverFactory = fn(&[Service]) -> Option<Box<dyn ProfileDriver>>;

/// The standard drivers and those of the vendors, the preferred first: when two
/// report the same quantity (a trainer usually offers both Fitness Machine and
/// Cycling Power), the earlier one wins.
#[must_use]
pub fn standard_drivers() -> Vec<DriverFactory> {
    let standard: [DriverFactory; 4] = [indoor_bike, cycling_power, heart_rate, temperature];
    [&standard[..], &vendors::DRIVERS].concat()
}

/// Services that a device worth connecting to advertises: those the standard
/// drivers and controls use.
const ADVERTISED: [u16; 4] = [
    svc::FITNESS_MACHINE,
    svc::CYCLING_POWER,
    svc::HEART_RATE,
    svc::ENVIRONMENTAL_SENSING,
];

/// Whether a peripheral advertises a service that Coach can use.
#[must_use]
pub fn is_usable(discovery: &Discovery) -> bool {
    ADVERTISED.iter().any(|&short| discovery.advertises(short))
        || vendors::name(discovery).is_some()
}

struct IndoorBike(CharacteristicId);

fn indoor_bike(services: &[Service]) -> Option<Box<dyn ProfileDriver>> {
    CharacteristicId::find(services, svc::FITNESS_MACHINE, ch::INDOOR_BIKE_DATA)
        .map(|id| Box::new(IndoorBike(id)) as _)
}

#[async_trait]
impl ProfileDriver for IndoorBike {
    fn characteristic(&self) -> CharacteristicId {
        self.0
    }

    fn capabilities(&self) -> &'static [Capability] {
        &[
            Capability::Power,
            Capability::Cadence,
            Capability::Speed,
            Capability::HeartRate,
        ]
    }

    fn expected(&self) -> &'static [Capability] {
        // Heart rate only if a strap is paired with the trainer.
        &[Capability::Power]
    }

    fn decode(&mut self, payload: &[u8], _at: Instant) -> Result<Vec<Heard>, CodecError> {
        Ok(measured(IndoorBikeData::parse(payload)?.readings()))
    }
}

struct CyclingPower {
    id: CharacteristicId,
    cadence: CadenceTracker,
}

fn cycling_power(services: &[Service]) -> Option<Box<dyn ProfileDriver>> {
    CharacteristicId::find(services, svc::CYCLING_POWER, ch::CYCLING_POWER_MEASUREMENT).map(|id| {
        Box::new(CyclingPower {
            id,
            cadence: CadenceTracker::default(),
        }) as _
    })
}

#[async_trait]
impl ProfileDriver for CyclingPower {
    fn characteristic(&self) -> CharacteristicId {
        self.id
    }

    fn capabilities(&self) -> &'static [Capability] {
        &[Capability::Power, Capability::Cadence]
    }

    fn expected(&self) -> &'static [Capability] {
        // Crank data is optional in the standard.
        &[Capability::Power]
    }

    fn decode(&mut self, payload: &[u8], at: Instant) -> Result<Vec<Heard>, CodecError> {
        let measurement = CyclingPowerMeasurement::parse(payload)?;
        let mut readings = measurement.readings();
        if let Some(crank) = measurement.crank {
            readings.extend(self.cadence.update(crank, at).map(Reading::Cadence));
        }
        Ok(measured(readings))
    }
}

struct HeartRate(CharacteristicId);

fn heart_rate(services: &[Service]) -> Option<Box<dyn ProfileDriver>> {
    CharacteristicId::find(services, svc::HEART_RATE, ch::HEART_RATE_MEASUREMENT)
        .map(|id| Box::new(HeartRate(id)) as _)
}

#[async_trait]
impl ProfileDriver for HeartRate {
    fn characteristic(&self) -> CharacteristicId {
        self.0
    }

    fn capabilities(&self) -> &'static [Capability] {
        &[Capability::HeartRate]
    }

    fn decode(&mut self, payload: &[u8], _at: Instant) -> Result<Vec<Heard>, CodecError> {
        Ok(measured(HeartRateMeasurement::parse(payload)?.readings()))
    }
}

struct Thermometer {
    id: CharacteristicId,
    /// Read periodically: the characteristic cannot notify.
    polled: bool,
}

/// Temperature is looked for in any service: Environmental Sensing is the
/// standard home, but some sensors put it elsewhere. One that notifies is
/// preferred to one that can only be read.
fn temperature(services: &[Service]) -> Option<Box<dyn ProfileDriver>> {
    let uuid = uuid16(ch::TEMPERATURE);
    let find = |polled: bool| {
        services.iter().find_map(|service| {
            service
                .characteristics
                .iter()
                .find(|c| {
                    c.uuid == uuid
                        && if polled {
                            c.properties.read
                        } else {
                            c.properties.can_subscribe()
                        }
                })
                .map(|c| Thermometer {
                    id: CharacteristicId {
                        service: service.uuid,
                        characteristic: c.uuid,
                    },
                    polled,
                })
        })
    };
    find(false)
        .or_else(|| find(true))
        .map(|driver| Box::new(driver) as _)
}

/// Reads a characteristic periodically until the link drops or nobody listens.
fn poll(connection: Arc<dyn Connection>, id: CharacteristicId) -> Notifications {
    let (sender, receiver) = mpsc::unbounded_channel();
    tokio::spawn(async move {
        loop {
            match connection.read(id).await {
                Ok(data) => {
                    if sender.send(data).is_err() {
                        break;
                    }
                }
                Err(TransportError::NotConnected) => break,
                // Tried again next time; lasting silence is noticed elsewhere.
                Err(_) => {}
            }
            tokio::select! {
                () = sender.closed() => break,
                () = tokio::time::sleep(POLL_PERIOD) => {}
            }
        }
    });
    receiver
}

#[async_trait]
impl ProfileDriver for Thermometer {
    fn characteristic(&self) -> CharacteristicId {
        self.id
    }

    fn capabilities(&self) -> &'static [Capability] {
        &[Capability::Temperature]
    }

    fn interval(&self) -> Duration {
        if self.polled {
            POLL_PERIOD
        } else {
            Duration::from_secs(1)
        }
    }

    async fn connect(
        &mut self,
        connection: &Arc<dyn Connection>,
    ) -> Result<Notifications, TransportError> {
        if self.polled {
            Ok(poll(Arc::clone(connection), self.id))
        } else {
            connection.subscribe(self.id).await
        }
    }

    fn decode(&mut self, payload: &[u8], _at: Instant) -> Result<Vec<Heard>, CodecError> {
        Ok(measured(Temperature::parse(payload)?.readings()))
    }
}

/// The capability a reading belongs to.
pub(crate) fn capability_of(reading: &Reading) -> Capability {
    match reading {
        Reading::Power(_) | Reading::Balance(_) => Capability::Power,
        Reading::Cadence(_) => Capability::Cadence,
        Reading::HeartRate(_) | Reading::RrIntervals(_) => Capability::HeartRate,
        Reading::Speed(_) => Capability::Speed,
        Reading::Temperature(_) => Capability::Temperature,
    }
}

/// How long a preferred driver silences the others for a quantity.
const PREFERENCE_MS: u64 = 3000;

/// Lets one driver at a time provide each quantity of a device.
#[derive(Debug, Default)]
pub(crate) struct Arbiter {
    owners: HashMap<Discriminant<Reading>, (usize, Instant)>,
}

impl Arbiter {
    /// Whether a reading from the driver of this rank (0 is preferred) passes.
    pub(crate) fn admit(&mut self, rank: usize, reading: &Reading, at: Instant) -> bool {
        let key = discriminant(reading);
        let admitted = self
            .owners
            .get(&key)
            .is_none_or(|&(owner, seen)| rank <= owner || at.millis_since(seen) > PREFERENCE_MS);
        if admitted {
            self.owners.insert(key, (rank, at));
        }
        admitted
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use coach_core::units::Watts;

    #[test]
    fn preferred_driver_wins_while_it_reports() {
        let mut arbiter = Arbiter::default();
        let power = Reading::Power(Watts(1));
        assert!(arbiter.admit(1, &power, Instant(0)));
        assert!(arbiter.admit(0, &power, Instant(100)));
        assert!(!arbiter.admit(1, &power, Instant(200)));
        assert!(arbiter.admit(1, &power, Instant(5000)));
    }
}
