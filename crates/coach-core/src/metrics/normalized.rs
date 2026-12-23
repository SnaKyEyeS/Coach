//! Normalized power.

use super::series::{Mean, Rolling};

/// Length of the rolling average, in seconds.
const WINDOW: usize = 30;

/// Normalized power as defined by A. Coggan (H. Allen, A. Coggan, *Training
/// and Racing with a Power Meter*): the 30 s rolling average of power, starting
/// once 30 s are available; its values to the fourth power, averaged; the
/// fourth root of that. It weighs hard efforts more, as the body does.
///
/// Gaps are not part of the published definition. Here they are cut out, the
/// series continuing with the next known second.
#[derive(Debug, Clone)]
pub(super) struct NormalizedPower {
    window: Rolling,
    fourth_powers: Mean,
}

impl NormalizedPower {
    pub(super) fn new() -> Self {
        Self {
            window: Rolling::new(WINDOW),
            fourth_powers: Mean::default(),
        }
    }

    /// Adds a second of known power.
    pub(super) fn push(&mut self, watts: f64) {
        self.window.push(Some(watts));
        if self.window.is_full()
            && let Some(mean) = self.window.mean()
        {
            self.fourth_powers.push(mean.powi(4));
        }
    }

    /// In watts; `None` before 30 s of power.
    pub(super) fn value(&self) -> Option<f64> {
        self.fourth_powers.value().map(|mean| mean.powf(0.25))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn normalized(series: impl IntoIterator<Item = f64>) -> Option<f64> {
        let mut normalized = NormalizedPower::new();
        series.into_iter().for_each(|watts| normalized.push(watts));
        normalized.value()
    }

    #[test]
    fn needs_thirty_seconds() {
        assert_eq!(normalized([200.0; 29]), None);
        assert_eq!(normalized([200.0; 30]).map(f64::round), Some(200.0));
    }

    #[test]
    fn matches_a_series_worked_out_by_hand() {
        // 30 s at 0 W then 30 s at 300 W: the rolling averages are 10 k for k
        // from 0 to 30. The sum of k⁴ is 31 · 61 · 2789, so the mean of their
        // fourth powers is 61 · 2789 · 10⁴ and its fourth root 203.09.
        let series = [0.0; 30].into_iter().chain([300.0; 30]);
        let expected = (61.0 * 2789.0 * 1e4_f64).powf(0.25);
        assert!((expected - 203.09).abs() < 0.01);
        assert!(normalized(series).is_some_and(|value| (value - expected).abs() < 1e-9));
    }
}
