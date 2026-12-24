//! What devices report, independent of brand and of transport.
//!
//! A device offers one or more [`Capability`]s. Everything it reports reaches
//! the rest of the app as a [`Sample`]: a [`Reading`] stamped with its source
//! and its receive time.

use serde::{Deserialize, Serialize};

use crate::units::{Bpm, Celsius, Instant, LeftBalancePercent, MetresPerSecond, Rpm, Watts};

/// Something a device can do. Roles (which power source is the reference, which
/// trainer is controlled) are assigned by capability, never by brand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Capability {
    /// Reports power.
    Power,
    /// Reports cadence.
    Cadence,
    /// Reports heart rate.
    HeartRate,
    /// Reports speed.
    Speed,
    /// Reports temperature.
    Temperature,
    /// Accepts resistance commands (target power, simulated gradient).
    TrainerControl,
    /// Has buttons to press while riding, to change gear for one.
    Buttons,
}

/// Identifies one connected device for the length of a session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SourceId(pub u32);

/// Which leg a power balance refers to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BalanceReference {
    /// The sensor does not say.
    Unknown,
    /// The value is the left leg's share.
    Left,
    /// The value is the right leg's share.
    Right,
}

/// How the power splits between the legs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PowerBalance {
    /// Share of the reference leg, in percent.
    pub percent: f32,
    /// Which leg that is.
    pub reference: BalanceReference,
}

impl PowerBalance {
    /// The left leg's share, unless the reference leg is unknown.
    #[must_use]
    pub fn left(&self) -> Option<LeftBalancePercent> {
        match self.reference {
            BalanceReference::Left => Some(LeftBalancePercent(self.percent)),
            BalanceReference::Right => Some(LeftBalancePercent(100.0 - self.percent)),
            BalanceReference::Unknown => None,
        }
    }
}

/// One measured value.
#[derive(Debug, Clone, PartialEq)]
pub enum Reading {
    /// Instantaneous power.
    Power(Watts),
    /// Left/right split of the power.
    Balance(PowerBalance),
    /// Cadence.
    Cadence(Rpm),
    /// Heart rate.
    HeartRate(Bpm),
    /// Beat-to-beat intervals in milliseconds, oldest first.
    RrIntervals(Vec<f32>),
    /// Speed as reported by the device (a trainer's virtual wheel speed).
    Speed(MetresPerSecond),
    /// Temperature.
    Temperature(Celsius),
}

/// A [`Reading`] with where and when it came from.
#[derive(Debug, Clone, PartialEq)]
pub struct Sample {
    /// The device that produced it.
    pub source: SourceId,
    /// When it was received, on the session clock.
    pub at: Instant,
    /// The value.
    pub reading: Reading,
}
