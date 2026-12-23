//! The last seconds and minutes of the ride, for display.

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Duration;

use coach_core::units::{Instant, Watts};

use crate::snapshot::HistorySample;

/// Length of the average shown as the rider's power.
const AVERAGE_MS: u64 = 3000;
/// A value older than this is not the present one.
const LATEST_MS: u64 = 4000;

/// The last seconds of the reference power, the timer running or not.
#[derive(Debug, Clone, Default)]
pub(super) struct Recent(VecDeque<(Instant, Watts)>);

impl Recent {
    pub(super) fn push(&mut self, watts: Watts, at: Instant) {
        self.0.push_back((at, watts));
        while let Some(&(oldest, _)) = self.0.front()
            && at.millis_since(oldest) > LATEST_MS
        {
            self.0.pop_front();
        }
    }

    pub(super) fn clear(&mut self) {
        self.0.clear();
    }

    /// The last value, unless it is too old.
    pub(super) fn latest(&self, now: Instant) -> Option<Watts> {
        self.0
            .back()
            .filter(|(at, _)| now.millis_since(*at) <= LATEST_MS)
            .map(|&(_, watts)| watts)
    }

    /// The mean of the last 3 s.
    pub(super) fn average(&self, now: Instant) -> Option<Watts> {
        let values: Vec<f64> = self
            .0
            .iter()
            .filter(|(at, _)| now.millis_since(*at) < AVERAGE_MS)
            .map(|(_, watts)| watts.as_f64())
            .collect();
        (!values.is_empty())
            .then(|| Watts::rounded(values.iter().sum::<f64>() / values.len() as f64))
    }
}

/// One sample per second of ride time, over a window.
#[derive(Debug, Clone)]
pub(super) struct History {
    window: Duration,
    samples: VecDeque<HistorySample>,
    /// What snapshots carry, replaced only when there is something new, so that
    /// a display can tell by the pointer.
    shared: Arc<[HistorySample]>,
}

impl History {
    pub(super) fn new(window: Duration) -> Self {
        Self {
            window,
            samples: VecDeque::new(),
            shared: Arc::from([]),
        }
    }

    /// Whether another second of ride time has passed since the last sample.
    pub(super) fn is_due(&self, timer: Duration) -> bool {
        let last = self.samples.back().map_or(0, |sample| sample.at.as_secs());
        timer.as_secs() > last
    }

    pub(super) fn push(&mut self, sample: HistorySample) {
        self.samples.push_back(sample);
        let oldest = sample.at.saturating_sub(self.window);
        while self.samples.front().is_some_and(|s| s.at < oldest) {
            self.samples.pop_front();
        }
        self.shared = self.samples.iter().copied().collect();
    }

    pub(super) fn shared(&self) -> Arc<[HistorySample]> {
        Arc::clone(&self.shared)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_average_covers_three_seconds() {
        let mut recent = Recent::default();
        for (second, watts) in [(1, 100), (2, 200), (3, 210), (4, 220)] {
            recent.push(Watts(watts), Instant(second * 1000));
        }
        let now = Instant(4500);
        assert_eq!(recent.average(now), Some(Watts(210)));
        assert_eq!(recent.latest(now), Some(Watts(220)));
        assert_eq!(recent.average(Instant(7500)), None);
        assert_eq!(recent.latest(Instant(9000)), None);
    }

    #[test]
    fn history_is_limited_and_only_replaced_when_it_grows() {
        let mut history = History::new(Duration::from_secs(3));
        for second in 1..=6 {
            let at = Duration::from_secs(second);
            assert!(history.is_due(at));
            history.push(HistorySample {
                at,
                power: None,
                target: None,
                heart_rate: None,
            });
            assert!(!history.is_due(at + Duration::from_millis(900)));
        }
        let seconds: Vec<u64> = history.shared().iter().map(|s| s.at.as_secs()).collect();
        assert_eq!(seconds, [3, 4, 5, 6]);
        assert!(Arc::ptr_eq(&history.shared(), &history.shared()));
    }
}
