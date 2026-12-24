//! A few seconds of steady riding, averaged.

use core::f64::consts::TAU;

use super::calibration::Reading;
use crate::units::Instant;

#[derive(Debug, Clone, Copy, Default)]
struct Average {
    sum: f64,
    count: u32,
}

impl Average {
    fn push(&mut self, value: f64) {
        self.sum += value;
        self.count += 1;
    }

    fn value(self) -> Option<f64> {
        (self.count > 0).then(|| self.sum / f64::from(self.count))
    }
}

/// Samples being collected for a comparison.
#[derive(Debug, Clone, Copy)]
pub(super) struct Window {
    pub(super) started_at: Instant,
    /// Whose cadence it has. Two meters differ by some rpm, which would look like
    /// a change of speed.
    pub(super) cadence_from: Option<CadenceFrom>,
    reference: Average,
    trainer: Average,
    /// Samples of the reference without any power.
    idle: u32,
    cadence: Option<Cadence>,
}

/// The meter that cadence is read from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CadenceFrom {
    Reference,
    Trainer,
}

/// The cadence during a window, in rpm.
#[derive(Debug, Clone, Copy)]
struct Cadence {
    first: f32,
    last: f32,
    low: f32,
    high: f32,
}

impl Window {
    /// A window that starts now, at this cadence if it is known.
    pub(super) fn starting(at: Instant, cadence: Option<(CadenceFrom, f32)>) -> Self {
        let mut window = Self {
            started_at: at,
            cadence_from: cadence.map(|(from, _)| from),
            reference: Average::default(),
            trainer: Average::default(),
            idle: 0,
            cadence: None,
        };
        if let Some((_, rpm)) = cadence {
            window.cadence(rpm);
        }
        window
    }

    pub(super) fn reference(&mut self, watts: f64) {
        self.reference.push(watts);
        self.idle += u32::from(watts <= 0.0);
    }

    pub(super) fn trainer(&mut self, watts: f64) {
        self.trainer.push(watts);
    }

    pub(super) fn cadence(&mut self, rpm: f32) {
        let before = self.cadence.unwrap_or(Cadence {
            first: rpm,
            last: rpm,
            low: rpm,
            high: rpm,
        });
        self.cadence = Some(Cadence {
            last: rpm,
            low: before.low.min(rpm),
            high: before.high.max(rpm),
            ..before
        });
    }

    /// Reference power, if at least `min` samples arrived.
    pub(super) fn reference_average(&self, min: u32) -> Option<f64> {
        self.reference
            .value()
            .filter(|_| self.reference.count >= min)
    }

    pub(super) fn trainer_average(&self) -> Option<f64> {
        self.trainer.value()
    }

    /// How far cadence has moved; zero if none is known.
    pub(super) fn cadence_range(&self) -> f32 {
        self.cadence
            .map_or(0.0, |cadence| cadence.high - cadence.low)
    }

    /// The cadence at its beginning and at its end, in rpm.
    pub(super) fn cadence_change(&self) -> Option<(f64, f64)> {
        self.cadence
            .map(|cadence| (f64::from(cadence.first), f64::from(cadence.last)))
    }

    /// Whether the rider stopped pedalling for a part of it: power that comes and
    /// goes says nothing about the meters. No power at all is another matter, as
    /// cadence shows that the cranks turn.
    pub(super) fn is_interrupted(&self) -> bool {
        self.idle > 0 && self.idle < self.reference.count
    }

    /// The average power, until `end`, that went into speeding the cranks up, for
    /// an inertia of 1 kg·m²: the change of half the square of their speed.
    /// Zero if no cadence is known.
    pub(super) fn kinetic_power(&self, end: Instant) -> f64 {
        let seconds = end.millis_since(self.started_at) as f64 / 1000.0;
        let energy = |rpm: f32| (f64::from(rpm) * TAU / 60.0).powi(2) / 2.0;
        self.cadence
            .filter(|_| seconds > 0.0)
            .map(|cadence| (energy(cadence.last) - energy(cadence.first)) / seconds)
            .filter(|power| power.is_finite())
            .unwrap_or(0.0)
    }
}

/// What was asked for, what the trainer was told and what the meters read, over
/// the same few seconds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Comparison {
    pub(super) target: f64,
    pub(super) command: f64,
    pub(super) reference: f64,
    /// Power that went into speeding the cranks up, for an inertia of 1 kg·m².
    pub(super) kinetic: f64,
    /// For the record only.
    pub(super) trainer: Option<f64>,
}

impl Comparison {
    /// What the learner needs of it.
    pub(super) fn reading(self) -> Reading {
        Reading {
            command: self.command,
            reference: self.reference,
            kinetic: self.kinetic,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn averages_need_enough_samples() {
        let mut window = Window::starting(Instant(0), None);
        assert_eq!(window.reference_average(0), None);
        window.reference(100.0);
        window.reference(110.0);
        assert_eq!(window.reference_average(2), Some(105.0));
        assert_eq!(window.reference_average(3), None);
        assert_eq!(window.trainer_average(), None);
    }

    #[test]
    fn cadence_is_unsteady_by_its_range() {
        let mut window = Window::starting(Instant(0), None);
        assert_eq!(window.cadence_range(), 0.0);
        for rpm in [85.0, 88.0, 84.0] {
            window.cadence(rpm);
        }
        assert_eq!(window.cadence_range(), 4.0);
    }

    #[test]
    fn speeding_up_takes_power_and_slowing_down_gives_it_back() {
        // From 80 to 90 rpm, 8.38 to 9.42 rad/s, in 5 s.
        let mut window = Window::starting(Instant(1000), Some((CadenceFrom::Reference, 80.0)));
        assert_eq!(window.kinetic_power(Instant(6000)), 0.0);
        window.cadence(90.0);
        assert!((window.kinetic_power(Instant(6000)) - 1.864).abs() < 1e-3);
        window.cadence(70.0);
        assert!(window.kinetic_power(Instant(6000)) < 0.0);
        assert_eq!(window.kinetic_power(Instant(1000)), 0.0);
    }

    #[test]
    fn a_window_is_interrupted_by_some_samples_without_power_not_by_all() {
        let mut window = Window::starting(Instant(0), None);
        window.reference(0.0);
        assert!(!window.is_interrupted());
        window.reference(80.0);
        assert!(window.is_interrupted());
    }
}
