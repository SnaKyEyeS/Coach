//! What a device tells the rest of the app, whatever it is connected through.

use coach_core::sample::{Capability, Sample, SourceId};
use coach_core::units::Instant;
use tokio::sync::mpsc;

use crate::button::ButtonChange;
use crate::clock::SessionClock;
use crate::control::{NotRestored, ReleaseStep};
use crate::transport::{CharacteristicId, TransportError};

/// Changes in a device's state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notice {
    /// Connected and listening.
    Connected,
    /// Connected again after a loss.
    Reconnected,
    /// The link dropped, or was given up.
    Lost,
    /// Nothing at all has arrived for too long; the link will be remade.
    Silent,
    /// It connects, but gave no reading for as long as the link was up. It is tried
    /// again less and less often, and nothing more is told of that until it says
    /// something ([`Reconnected`](Self::Reconnected)) or is not even there any more
    /// ([`ReconnectFailed`](Self::ReconnectFailed)).
    Mute,
    /// The link is up but a quantity has stopped arriving.
    Stale(Capability),
    /// A stale quantity arrives again.
    Resumed(Capability),
    /// A reconnection attempt failed; another will follow.
    ReconnectFailed {
        /// Attempts so far.
        attempt: u32,
        /// Why.
        error: TransportError,
    },
    /// Something optional could not be set up; the device is used without it.
    Unavailable {
        /// What could not be listened to.
        characteristic: CharacteristicId,
        /// Why.
        error: TransportError,
    },
    /// The control of a trainer could not be set up. The connection is given up and
    /// made again: a trainer is not used as if it were only a power meter.
    ControlUnavailable(TransportError),
    /// Its maker has locked it, as it says itself, and it gives nothing any more although it
    /// is connected; or has unlocked it.
    Locked(bool),
    /// The trainer took control away.
    ControlLost,
    /// Control and settings were put back.
    ControlRestored,
    /// A release that could not be told before was made up for.
    Released(ReleaseStep),
    /// Putting them back failed, or making up for the release; it will be tried again
    /// unless the trainer rejects the setting itself.
    ControlNotRestored(NotRestored),
    /// A notification could not be decoded.
    Malformed {
        /// Where it came from.
        characteristic: CharacteristicId,
        /// What is wrong.
        error: String,
    },
}

/// How bytes crossed the link.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// Pushed by the device, unacknowledged.
    Notification,
    /// Pushed by the device, acknowledged.
    Indication,
    /// Read from the device.
    Read,
    /// Written to the device.
    Write,
}

/// What a device produces.
#[derive(Debug, Clone, PartialEq)]
pub enum DeviceEvent {
    /// Bytes on a GATT link, for captures. A device reached otherwise emits
    /// none.
    Raw {
        /// Device.
        source: SourceId,
        /// When.
        at: Instant,
        /// Which way.
        direction: Direction,
        /// Characteristic.
        characteristic: CharacteristicId,
        /// Bytes.
        payload: Vec<u8>,
    },
    /// A decoded value.
    Sample(Sample),
    /// A change of state.
    Notice {
        /// Device.
        source: SourceId,
        /// When.
        at: Instant,
        /// What.
        notice: Notice,
    },
    /// The charge of the device's battery.
    Battery {
        /// Device.
        source: SourceId,
        /// When.
        at: Instant,
        /// Percent.
        percent: u8,
    },
    /// A button was pressed or let go.
    Button {
        /// Device.
        source: SourceId,
        /// When.
        at: Instant,
        /// Which, and which way.
        change: ButtonChange,
    },
}

impl DeviceEvent {
    /// The device it comes from.
    #[must_use]
    pub fn source(&self) -> SourceId {
        match self {
            Self::Raw { source, .. }
            | Self::Notice { source, .. }
            | Self::Battery { source, .. }
            | Self::Button { source, .. } => *source,
            Self::Sample(sample) => sample.source,
        }
    }
}

/// Where events go.
pub type Events = mpsc::UnboundedSender<DeviceEvent>;

/// Stamps events with one device's source and the session clock.
#[derive(Debug, Clone)]
pub struct Reporter {
    source: SourceId,
    clock: SessionClock,
    events: Events,
}

impl Reporter {
    /// For the device with this number.
    #[must_use]
    pub fn new(source: SourceId, clock: SessionClock, events: Events) -> Self {
        Self {
            source,
            clock,
            events,
        }
    }

    /// The time now.
    #[must_use]
    pub fn now(&self) -> Instant {
        self.clock.now()
    }

    fn send(&self, event: DeviceEvent) {
        // Nobody listening is not an error.
        let _ = self.events.send(event);
    }

    /// Reports a change of state.
    pub fn notice(&self, notice: Notice) {
        self.send(DeviceEvent::Notice {
            source: self.source,
            at: self.now(),
            notice,
        });
    }

    /// Reports the charge of the battery.
    pub fn battery(&self, percent: u8) {
        self.send(DeviceEvent::Battery {
            source: self.source,
            at: self.now(),
            percent,
        });
    }

    /// Reports a button that was pressed or let go at `at`.
    pub fn button(&self, at: Instant, change: ButtonChange) {
        self.send(DeviceEvent::Button {
            source: self.source,
            at,
            change,
        });
    }

    /// Reports bytes that crossed the link.
    pub fn raw(&self, direction: Direction, characteristic: CharacteristicId, payload: &[u8]) {
        self.send(DeviceEvent::Raw {
            source: self.source,
            at: self.now(),
            direction,
            characteristic,
            payload: payload.to_vec(),
        });
    }

    /// Reports a decoded value received at `at`.
    pub fn sample(&self, at: Instant, reading: coach_core::sample::Reading) {
        self.send(DeviceEvent::Sample(Sample {
            source: self.source,
            at,
            reading,
        }));
    }
}
