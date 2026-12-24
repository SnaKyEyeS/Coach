//! The last seconds and minutes of the ride, for display.

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Duration;

use coach_core::units::{Instant, Watts};

use crate::snapshot::{HistorySample, RiddenSecond, StepPosition};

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
    /// The power of the whole workout so far, in the order of the workout.
    ridden: Vec<RiddenSecond>,
    /// Replaced likewise.
    shared_ridden: Arc<[RiddenSecond]>,
}

impl History {
    pub(super) fn new(window: Duration) -> Self {
        Self {
            window,
            samples: VecDeque::new(),
            shared: Arc::from([]),
            ridden: Vec::new(),
            shared_ridden: Arc::from([]),
        }
    }

    /// Whether another second of ride time has passed since the last sample.
    pub(super) fn is_due(&self, timer: Duration) -> bool {
        let last = self.samples.back().map_or(0, |sample| sample.at.as_secs());
        timer.as_secs() > last
    }

    /// Adds the second that has just passed, and where in the workout it was.
    pub(super) fn push(&mut self, sample: HistorySample, position: Option<StepPosition>) {
        if let Some(position) = position {
            self.ride(sample.power, position);
        }
        self.samples.push_back(sample);
        let oldest = sample.at.saturating_sub(self.window);
        while self.samples.front().is_some_and(|s| s.at < oldest) {
            self.samples.pop_front();
        }
        self.shared = self.samples.iter().copied().collect();
    }

    /// Whoever goes back rides that part again: what was there, and what comes after it,
    /// is no longer what he has done of the workout.
    fn ride(&mut self, power: Option<Watts>, position: StepPosition) {
        let second = RiddenSecond {
            step: position.index,
            // The middle of the second.
            at: position.elapsed.saturating_sub(Duration::from_millis(500)),
            power,
        };
        let is_before = |known: &RiddenSecond| (known.step, known.at) < (second.step, second.at);
        let kept = self.ridden.partition_point(is_before);
        self.ridden.truncate(kept);
        self.ridden.push(second);
        self.shared_ridden = self.ridden.as_slice().into();
    }

    pub(super) fn ridden(&self) -> Arc<[RiddenSecond]> {
        Arc::clone(&self.shared_ridden)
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

    fn sample(at: Duration, power: Option<Watts>) -> HistorySample {
        HistorySample {
            at,
            power,
            target: None,
            heart_rate: None,
        }
    }

    #[test]
    fn a_part_that_is_ridden_again_counts_as_it_was_ridden_last() {
        let mut history = History::new(Duration::from_secs(2));
        let mut second = 0;
        let mut ride = |step: usize, from: u64, to: u64, watts: i16| {
            for at in from..=to {
                second += 1;
                let position = StepPosition {
                    index: step,
                    elapsed: Duration::from_secs(at),
                    remaining: Duration::ZERO,
                };
                let sample = sample(Duration::from_secs(second), Some(Watts(watts)));
                history.push(sample, Some(position));
            }
            let told = history.ridden();
            told.iter()
                .map(|s| (s.step, s.power.map(|watts| watts.0)))
                .collect::<Vec<_>>()
        };
        ride(0, 1, 3, 100);
        // Skipped into the next, and back to the first.
        ride(1, 1, 2, 150);
        let told = ride(0, 1, 2, 200);
        assert_eq!(told, [(0, Some(200)), (0, Some(200))]);
        // On again. What was skipped is not there.
        let told = ride(2, 1, 1, 250);
        assert_eq!(told, [(0, Some(200)), (0, Some(200)), (2, Some(250))]);
    }

    #[test]
    fn history_is_limited_and_only_replaced_when_it_grows() {
        let mut history = History::new(Duration::from_secs(3));
        for second in 1..=6 {
            let at = Duration::from_secs(second);
            assert!(history.is_due(at));
            history.push(sample(at, None), None);
            assert!(!history.is_due(at + Duration::from_millis(900)));
        }
        let seconds: Vec<u64> = history.shared().iter().map(|s| s.at.as_secs()).collect();
        assert_eq!(seconds, [3, 4, 5, 6]);
        assert!(Arc::ptr_eq(&history.shared(), &history.shared()));
    }
}
