//! Building blocks on series with one value per second.

use std::collections::VecDeque;

/// Turns the irregular samples of one quantity into one value per second. See
/// the [module documentation](super) for the rule.
#[derive(Debug, Clone)]
pub(super) struct Channel {
    hold_seconds: u32,
    open: Mean,
    last: Option<f64>,
    held: u32,
}

impl Channel {
    pub(super) fn new(hold_seconds: u32) -> Self {
        Self {
            hold_seconds,
            open: Mean::default(),
            last: None,
            held: 0,
        }
    }

    /// Adds a sample to the second in progress.
    pub(super) fn push(&mut self, value: f64) {
        self.open.push(value);
    }

    /// Ends the second in progress and returns its value; `None` is a gap.
    pub(super) fn close_second(&mut self) -> Option<f64> {
        if let Some(value) = core::mem::take(&mut self.open).value() {
            self.last = Some(value);
            self.held = 0;
        } else if self.held < self.hold_seconds {
            self.held += 1;
        } else {
            self.last = None;
        }
        self.last
    }

    /// Stops holding the last value. Samples of the second in progress stay.
    pub(super) fn forget(&mut self) {
        self.last = None;
    }
}

/// Arithmetic mean of everything pushed.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Mean {
    sum: f64,
    count: u64,
}

impl Mean {
    pub(super) fn push(&mut self, value: f64) {
        self.sum += value;
        self.count += 1;
    }

    pub(super) fn value(self) -> Option<f64> {
        (self.count > 0).then(|| self.sum / self.count as f64)
    }

    pub(super) fn sum(self) -> f64 {
        self.sum
    }

    pub(super) fn count(self) -> u64 {
        self.count
    }
}

/// Lowest and highest value pushed.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Extremes(Option<(f64, f64)>);

impl Extremes {
    pub(super) fn push(&mut self, value: f64) {
        self.0 = Some(self.0.map_or((value, value), |(low, high)| {
            (low.min(value), high.max(value))
        }));
    }

    pub(super) fn lowest(self) -> Option<f64> {
        self.0.map(|(low, _)| low)
    }

    pub(super) fn highest(self) -> Option<f64> {
        self.0.map(|(_, high)| high)
    }
}

/// The last `length` seconds of a series.
#[derive(Debug, Clone)]
pub(super) struct Rolling {
    length: usize,
    values: VecDeque<Option<f64>>,
}

impl Rolling {
    pub(super) fn new(length: usize) -> Self {
        Self {
            length,
            values: VecDeque::with_capacity(length + 1),
        }
    }

    pub(super) fn push(&mut self, value: Option<f64>) {
        self.values.push_back(value);
        if self.values.len() > self.length {
            self.values.pop_front();
        }
    }

    pub(super) fn is_full(&self) -> bool {
        self.values.len() == self.length
    }

    /// Mean of the values present, over fewer seconds at the start or around a
    /// gap; `None` if there are none.
    pub(super) fn mean(&self) -> Option<f64> {
        // Summed anew each time: a running sum would collect rounding errors
        // over hours, and the windows are short.
        let mut mean = Mean::default();
        self.values
            .iter()
            .flatten()
            .for_each(|&value| mean.push(value));
        mean.value()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_is_the_average_of_its_samples() {
        let mut channel = Channel::new(0);
        channel.push(100.0);
        channel.push(200.0);
        assert_eq!(channel.close_second(), Some(150.0));
        assert_eq!(channel.close_second(), None);
    }

    #[test]
    fn a_missing_second_is_held_then_becomes_a_gap() {
        let mut channel = Channel::new(2);
        assert_eq!(channel.close_second(), None);
        channel.push(100.0);
        let seconds: Vec<_> = (0..5).map(|_| channel.close_second()).collect();
        assert_eq!(seconds, [Some(100.0), Some(100.0), Some(100.0), None, None]);
        // The allowance is per interruption.
        channel.push(50.0);
        let seconds: Vec<_> = (0..4).map(|_| channel.close_second()).collect();
        assert_eq!(seconds, [Some(50.0), Some(50.0), Some(50.0), None]);
    }

    #[test]
    fn a_rolling_mean_skips_gaps() {
        let mut rolling = Rolling::new(3);
        assert_eq!(rolling.mean(), None);
        rolling.push(Some(10.0));
        rolling.push(None);
        rolling.push(Some(20.0));
        assert_eq!(rolling.mean(), Some(15.0));
        rolling.push(Some(30.0));
        assert_eq!(rolling.mean(), Some(25.0));
        assert!(rolling.is_full());
        for _ in 0..3 {
            rolling.push(None);
        }
        assert_eq!(rolling.mean(), None);
    }
}
