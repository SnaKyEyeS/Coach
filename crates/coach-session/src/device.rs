//! What the ride knows of each device.

use std::sync::Arc;
use std::time::Duration;

use coach_core::codec::ftms::SupportedPowerRange;
use coach_core::sample::{Capability, Reading, Sample, SourceId};
use coach_core::units::{Bpm, Celsius, Instant, Rpm, Watts};
use coach_devices::hub::DeviceState;

use crate::snapshot::LinkState;

/// A device as it was when the ride was set up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceInfo {
    /// The number its samples carry.
    pub source: SourceId,
    /// The transport's identifier.
    pub id: String,
    /// Its name.
    pub name: String,
    /// What to call it next to its power, e.g. "Pedals". Without one a trainer is
    /// "Trainer" and any other meter "Power meter".
    pub label: Option<String>,
    /// What it can do.
    pub capabilities: Vec<Capability>,
    /// The powers it accepts, if it is a trainer that says so.
    pub power_range: Option<SupportedPowerRange>,
}

impl DeviceInfo {
    /// A device without label or power range.
    #[must_use]
    pub fn new(
        source: SourceId,
        id: impl Into<String>,
        name: impl Into<String>,
        capabilities: &[Capability],
    ) -> Self {
        Self {
            source,
            id: id.into(),
            name: name.into(),
            label: None,
            capabilities: capabilities.to_vec(),
            power_range: None,
        }
    }

    /// What the hub knows of a device.
    #[must_use]
    pub fn of(state: &DeviceState) -> Self {
        let known = &state.known;
        Self {
            label: known.label.clone(),
            power_range: state.power_range,
            ..Self::new(
                state.source,
                known.address.clone(),
                known.name.clone(),
                &known.capabilities,
            )
        }
    }

    /// Whether it can do this.
    #[must_use]
    pub fn can(&self, capability: Capability) -> bool {
        self.capabilities.contains(&capability)
    }
}

/// A value older than this is not shown or used any more.
pub(crate) const LIFETIME: Duration = Duration::from_secs(4);

/// The last value received of a quantity.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Latest<T>(Option<(T, Instant)>);

impl<T> Default for Latest<T> {
    fn default() -> Self {
        Self(None)
    }
}

impl<T: Copy> Latest<T> {
    fn set(&mut self, value: T, at: Instant) {
        self.0 = Some((value, at));
    }

    /// The value, unless it is too old.
    pub(crate) fn at(self, now: Instant) -> Option<T> {
        self.within(now, LIFETIME)
    }

    fn within(self, now: Instant, lifetime: Duration) -> Option<T> {
        self.0
            .filter(|&(_, at)| elapsed(at, now) <= lifetime)
            .map(|(value, _)| value)
    }
}

/// Time from one session time to another; zero if they are the other way round.
pub(crate) fn elapsed(from: Instant, to: Instant) -> Duration {
    Duration::from_millis(to.millis_since(from))
}

/// Values received less often than the others stay valid for longer.
const SLOW_LIFETIME: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Link {
    Connecting,
    Up,
    /// Since then.
    Lost(Instant),
}

/// A device during the ride.
#[derive(Debug, Clone)]
pub(crate) struct Device {
    pub(crate) info: DeviceInfo,
    pub(crate) name: Arc<str>,
    pub(crate) label: Arc<str>,
    link: Link,
    /// It connects but says nothing: for the ride as good as lost, but not to be shown
    /// so.
    is_mute: bool,
    /// Quantities that have stopped arriving although the link is up.
    stale: Vec<Capability>,
    pub(crate) battery: Option<u8>,
    pub(crate) power: Latest<Watts>,
    /// Last sign of life of the power, or when the ride was set up.
    power_seen: Option<Instant>,
    pub(crate) cadence: Latest<Rpm>,
    /// Whether it ever reported a cadence above zero. Some trainers have the
    /// field but no sensor behind it, and always say zero.
    pub(crate) counts_cadence: bool,
    pub(crate) heart_rate: Latest<Bpm>,
    temperature: Latest<Celsius>,
}

impl Device {
    pub(crate) fn new(info: DeviceInfo) -> Self {
        let is_trainer = info.can(Capability::TrainerControl);
        let label =
            info.label
                .as_deref()
                .unwrap_or(if is_trainer { "Trainer" } else { "Power meter" });
        Self {
            name: info.name.as_str().into(),
            label: label.into(),
            info,
            link: Link::Connecting,
            is_mute: false,
            stale: Vec::new(),
            battery: None,
            power: Latest::default(),
            power_seen: None,
            cadence: Latest::default(),
            counts_cadence: false,
            heart_rate: Latest::default(),
            temperature: Latest::default(),
        }
    }

    pub(crate) fn take(&mut self, sample: &Sample) {
        self.link = Link::Up;
        self.is_mute = false;
        let at = sample.at;
        match sample.reading {
            Reading::Power(watts) => {
                self.power.set(watts, at);
                self.power_seen = Some(at);
            }
            Reading::Cadence(rpm) => {
                self.counts_cadence |= rpm.0 > 0.0;
                self.cadence.set(rpm, at);
            }
            Reading::HeartRate(bpm) => {
                // A trainer that relays a strap is known by its first value.
                if !self.info.can(Capability::HeartRate) {
                    self.info.capabilities.push(Capability::HeartRate);
                }
                self.heart_rate.set(bpm, at);
            }
            Reading::Temperature(celsius) => self.temperature.set(celsius, at),
            // A trainer's speed is that of its flywheel: only the journal has it.
            Reading::Speed(_) | Reading::Balance(_) | Reading::RrIntervals(_) => {}
        }
    }

    pub(crate) fn connected(&mut self) {
        self.link = Link::Up;
        self.is_mute = false;
        self.stale.clear();
    }

    /// The link dropped: what it last said no longer holds.
    pub(crate) fn lost(&mut self, at: Instant) {
        if !self.is_lost() {
            self.link = Link::Lost(at);
        }
        self.is_mute = false;
        self.stale.clear();
        self.power = Latest::default();
        self.cadence = Latest::default();
        self.heart_rate = Latest::default();
        self.temperature = Latest::default();
    }

    /// It connects, but gives no reading.
    pub(crate) fn mute(&mut self, at: Instant) {
        self.lost(at);
        self.is_mute = true;
    }

    /// It cannot even be connected.
    pub(crate) fn unreachable(&mut self) {
        self.is_mute = false;
    }

    pub(crate) fn stale(&mut self, capability: Capability) {
        if !self.stale.contains(&capability) {
            self.stale.push(capability);
        }
    }

    pub(crate) fn resumed(&mut self, capability: Capability) {
        self.stale.retain(|&stale| stale != capability);
    }

    pub(crate) fn is_lost(&self) -> bool {
        matches!(self.link, Link::Lost(_))
    }

    /// How long the link has been down; `None` if it is not.
    pub(crate) fn lost_for(&self, now: Instant) -> Option<Duration> {
        match self.link {
            Link::Lost(since) => Some(elapsed(since, now)),
            Link::Connecting | Link::Up => None,
        }
    }

    /// Whether its power can be relied on. One not heard yet is given until
    /// `limit` after `since`.
    pub(crate) fn has_power(&self, now: Instant, since: Instant, limit: Duration) -> bool {
        self.info.can(Capability::Power)
            && !self.is_lost()
            && elapsed(self.power_seen.unwrap_or(since), now) <= limit
    }

    /// Whether this quantity has stopped arriving.
    pub(crate) fn lacks(&self, capability: Capability) -> bool {
        self.is_lost() || self.stale.contains(&capability)
    }

    pub(crate) fn temperature(&self, now: Instant) -> Option<Celsius> {
        self.temperature.within(now, SLOW_LIFETIME)
    }

    pub(crate) fn link_state(&self) -> LinkState {
        // A silent thermometer is no reason to alarm the rider.
        let is_silent = self
            .stale
            .iter()
            .any(|&stale| stale != Capability::Temperature);
        match self.link {
            Link::Connecting => LinkState::Connecting,
            Link::Lost(_) if self.is_mute => LinkState::Silent,
            Link::Lost(_) => LinkState::Lost,
            Link::Up if is_silent => LinkState::Silent,
            Link::Up => LinkState::Connected,
        }
    }
}
