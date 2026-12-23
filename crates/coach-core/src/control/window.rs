//! A few seconds of steady riding, averaged.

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
    reference: Average,
    trainer: Average,
    cadence: Option<(f32, f32)>,
}

impl Window {
    pub(super) fn starting(at: Instant) -> Self {
        Self {
            started_at: at,
            reference: Average::default(),
            trainer: Average::default(),
            cadence: None,
        }
    }

    pub(super) fn reference(&mut self, watts: f64) {
        self.reference.push(watts);
    }

    pub(super) fn trainer(&mut self, watts: f64) {
        self.trainer.push(watts);
    }

    pub(super) fn cadence(&mut self, rpm: f32) {
        let (low, high) = self.cadence.unwrap_or((rpm, rpm));
        self.cadence = Some((low.min(rpm), high.max(rpm)));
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
        self.cadence.map_or(0.0, |(low, high)| high - low)
    }
}

/// What was asked for, what the trainer was told and what the meters read, over
/// the same few seconds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Comparison {
    pub(super) target: f64,
    pub(super) command: f64,
    pub(super) reference: f64,
    /// For the record only.
    pub(super) trainer: Option<f64>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn averages_need_enough_samples() {
        let mut window = Window::starting(Instant(0));
        assert_eq!(window.reference_average(0), None);
        window.reference(100.0);
        window.reference(110.0);
        assert_eq!(window.reference_average(2), Some(105.0));
        assert_eq!(window.reference_average(3), None);
        assert_eq!(window.trainer_average(), None);
    }

    #[test]
    fn cadence_is_unsteady_by_its_range() {
        let mut window = Window::starting(Instant(0));
        assert_eq!(window.cadence_range(), 0.0);
        for rpm in [85.0, 88.0, 84.0] {
            window.cadence(rpm);
        }
        assert_eq!(window.cadence_range(), 4.0);
    }
}
