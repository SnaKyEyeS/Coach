//! What the hub knows of each device.

use coach_core::codec::ftms::SupportedPowerRange;
use coach_core::model::Device as KnownDevice;
use coach_core::sample::{Capability, PowerBalance, Reading, Sample, SourceId};
use coach_core::units::{Bpm, Celsius, Instant, MetresPerSecond, Rpm, Watts};
use jiff::Timestamp;

use crate::event::{DeviceEvent, Notice};
use crate::profile::capability_of;
use crate::transport::TransportError;

/// The link to a device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Link {
    /// Left alone, by request.
    Off,
    /// Not connected yet; tried again and again.
    Connecting,
    /// Connected.
    Connected,
    /// It connects but gives no reading; tried again now and then.
    Mute,
    /// The link dropped; it is being remade.
    Lost,
}

/// Who has the control of a trainer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LeaseState {
    /// Nobody.
    Free,
    /// The holder of a [`ControlLease`](super::ControlLease).
    Held,
    /// Given back; the trainer is being released.
    Releasing,
}

/// A value and when it was received.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Timed<T> {
    /// The value.
    pub value: T,
    /// When, on the hub's clock.
    pub at: Instant,
}

/// The last value of everything a device measures; nothing after the link was
/// lost. How old a value may be to be shown is up to the display.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Readings {
    /// Power.
    pub power: Option<Timed<Watts>>,
    /// Left/right split.
    pub balance: Option<Timed<PowerBalance>>,
    /// Cadence.
    pub cadence: Option<Timed<Rpm>>,
    /// Heart rate.
    pub heart_rate: Option<Timed<Bpm>>,
    /// Speed, of a trainer's flywheel.
    pub speed: Option<Timed<MetresPerSecond>>,
    /// Temperature.
    pub temperature: Option<Timed<Celsius>>,
}

impl Readings {
    fn take(&mut self, sample: &Sample) {
        fn timed<T>(value: T, at: Instant) -> Option<Timed<T>> {
            Some(Timed { value, at })
        }
        let at = sample.at;
        match sample.reading {
            Reading::Power(watts) => self.power = timed(watts, at),
            Reading::Balance(balance) => self.balance = timed(balance, at),
            Reading::Cadence(rpm) => self.cadence = timed(rpm, at),
            Reading::HeartRate(bpm) => self.heart_rate = timed(bpm, at),
            Reading::Speed(speed) => self.speed = timed(speed, at),
            Reading::Temperature(celsius) => self.temperature = timed(celsius, at),
            Reading::RrIntervals(_) => {}
        }
    }
}

/// A device of the hub at one moment.
#[derive(Debug, Clone, PartialEq)]
pub struct DeviceState {
    /// The number its events carry, the same for as long as the hub lives.
    pub source: SourceId,
    /// What is worth keeping of it.
    pub known: KnownDevice,
    /// Whether the hub keeps it connected.
    pub is_wanted: bool,
    /// The link now.
    pub link: Link,
    /// Connection attempts that failed in a row.
    pub failures: u32,
    /// Why the last one failed.
    pub error: Option<TransportError>,
    /// Quantities that do not arrive although the device connects.
    pub stale: Vec<Capability>,
    /// Whether its maker has locked it, as it says itself: it is connected and gives nothing.
    pub is_locked: bool,
    /// What it measured last.
    pub readings: Readings,
    /// The powers it accepts, if it is a trainer that says so.
    pub power_range: Option<SupportedPowerRange>,
    /// Who controls it, if it is a trainer.
    pub lease: LeaseState,
}

impl DeviceState {
    pub(super) fn new(source: SourceId, known: KnownDevice) -> Self {
        Self {
            source,
            known,
            is_wanted: true,
            link: Link::Connecting,
            failures: 0,
            error: None,
            stale: Vec::new(),
            is_locked: false,
            readings: Readings::default(),
            power_range: None,
            lease: LeaseState::Free,
        }
    }

    /// Whether it can do this, as far as is known.
    #[must_use]
    pub fn can(&self, capability: Capability) -> bool {
        self.known.capabilities.contains(&capability)
    }

    /// What it is there for and does not give, although it connects. A silent
    /// thermometer is no reason to alarm anybody.
    #[must_use]
    pub fn missing(&self) -> Option<Capability> {
        let counts = |capability: &&Capability| **capability != Capability::Temperature;
        let mut mute = match self.link {
            Link::Mute => self.known.capabilities.iter(),
            _ => [].iter(),
        };
        self.stale
            .iter()
            .find(counts)
            .or_else(|| mute.find(counts))
            .copied()
    }

    /// Notes what it offers now. What it offered another time stays: it is still
    /// that device. Only the heart rate that a trainer relays has to be heard anew.
    pub(super) fn offers(&mut self, capabilities: &[Capability]) {
        if capabilities.contains(&Capability::TrainerControl) {
            let known = &mut self.known.capabilities;
            known.retain(|&capability| capability != Capability::HeartRate);
        }
        for &capability in capabilities {
            if !self.can(capability) {
                self.known.capabilities.push(capability);
            }
        }
    }

    /// It gave a sign of life.
    pub(super) fn is_alive(&mut self) {
        self.known.last_seen = Some(Timestamp::now());
    }

    /// Takes note of an event. Returns whether anything shown has changed.
    pub(super) fn take(&mut self, event: &DeviceEvent) -> bool {
        match event {
            DeviceEvent::Raw { .. } | DeviceEvent::Button { .. } => return false,
            DeviceEvent::Sample(sample) => {
                self.is_alive();
                self.readings.take(sample);
                // What is only relayed is not offered before it is heard.
                let capability = capability_of(&sample.reading);
                if !self.can(capability) {
                    self.known.capabilities.push(capability);
                }
            }
            DeviceEvent::Battery { percent, .. } => self.known.battery_percent = Some(*percent),
            DeviceEvent::Notice { notice, .. } => match notice {
                Notice::Connected | Notice::Reconnected => {
                    self.is_alive();
                    self.link = Link::Connected;
                    self.failures = 0;
                    self.error = None;
                    self.stale.clear();
                }
                Notice::Locked(is_locked) => self.is_locked = *is_locked,
                Notice::Lost => self.lost(),
                Notice::Mute => {
                    // What is stale stays: it is what is missing.
                    let stale = std::mem::take(&mut self.stale);
                    self.lost();
                    if self.is_wanted {
                        self.link = Link::Mute;
                        self.stale = stale;
                    }
                    self.failures = 0;
                    self.error = None;
                }
                Notice::ReconnectFailed { attempt, error } => {
                    if self.link == Link::Mute {
                        self.lost();
                    }
                    self.failures = *attempt;
                    self.error = Some(error.clone());
                }
                Notice::Stale(capability) => {
                    if !self.stale.contains(capability) {
                        self.stale.push(*capability);
                    }
                }
                Notice::Resumed(capability) => self.stale.retain(|stale| stale != capability),
                Notice::Silent
                | Notice::Unavailable { .. }
                | Notice::ControlUnavailable(_)
                | Notice::ControlLost
                | Notice::ControlRestored
                | Notice::Released(_)
                | Notice::ControlNotRestored(_)
                | Notice::Malformed { .. } => return false,
            },
        }
        true
    }

    /// There is no link any more.
    pub(super) fn lost(&mut self) {
        self.link = if self.is_wanted {
            Link::Lost
        } else {
            Link::Off
        };
        self.stale.clear();
        self.is_locked = false;
        self.readings = Readings::default();
    }

    /// The present state, told as the events that would have led to it.
    pub(super) fn as_events(&self, at: Instant) -> Vec<DeviceEvent> {
        let source = self.source;
        let notice = |notice| DeviceEvent::Notice { source, at, notice };
        match self.link {
            Link::Connected => {}
            Link::Mute => return vec![notice(Notice::Mute)],
            Link::Off | Link::Connecting | Link::Lost => return vec![notice(Notice::Lost)],
        }
        let battery = self
            .known
            .battery_percent
            .map(|percent| DeviceEvent::Battery {
                source,
                at,
                percent,
            });
        let stale = self.stale.iter().map(|&stale| notice(Notice::Stale(stale)));
        [notice(Notice::Connected)]
            .into_iter()
            .chain(battery)
            .chain(stale)
            .collect()
    }
}
