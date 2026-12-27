//! Gaps in time: how long after the first of the race a rider comes by the same place.

use serde::{Deserialize, Serialize};

/// Between two places where the time is noted, in metres.
const APART_M: f64 = 50.0;

/// When the first rider came by: at the start, and every so many metres.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct FirstBy {
    /// Where the first row stood. The places before it count as passed at the start.
    start_m: f64,
    times_s: Vec<f64>,
    /// How far the first has come, and when that was.
    last_m: f64,
    last_s: f64,
}

impl FirstBy {
    /// `start_m` is where the first row stands.
    pub(super) fn new(start_m: f64) -> Self {
        Self {
            start_m,
            // Every place before it that is noted.
            times_s: vec![0.0; (start_m / APART_M).floor() as usize + 1],
            last_m: start_m,
            last_s: 0.0,
        }
    }

    /// Whether this may be how a race of so many metres went until `now_s`: as it is read from a
    /// file.
    pub(super) fn is_sound(&self, start_m: f64, finish_m: f64, now_s: f64) -> bool {
        let passed = (self.last_m / APART_M).floor() + 1.0;
        self.start_m == start_m
            && (start_m..=finish_m).contains(&self.last_m)
            && self.times_s.first() == Some(&0.0)
            && self.times_s.len() as f64 == passed
            && self.times_s.is_sorted()
            && self.times_s.last().is_some_and(|last| *last <= self.last_s)
            && self.last_s <= now_s
    }

    /// The first of the race is there now. Going back does not count.
    pub(super) fn reach(&mut self, along_m: f64, time_s: f64) {
        if along_m <= self.last_m || !along_m.is_finite() {
            return;
        }
        loop {
            let next_m = self.times_s.len() as f64 * APART_M;
            if next_m > along_m {
                break;
            }
            let share = (next_m - self.last_m) / (along_m - self.last_m);
            self.times_s
                .push(self.last_s + (time_s - self.last_s) * share);
        }
        (self.last_m, self.last_s) = (along_m, time_s);
    }

    /// When the first one came by this place, in seconds since the start. Where he
    /// started or before it that is 0.
    pub(super) fn at(&self, along_m: f64) -> f64 {
        if along_m >= self.last_m {
            return self.last_s;
        }
        let place = (along_m / APART_M).max(0.0);
        let index = place.floor() as usize;
        let from = self.times_s.get(index).copied().unwrap_or(self.last_s);
        let from_m = (index as f64 * APART_M).max(self.start_m);
        let (to, to_m) = match self.times_s.get(index + 1) {
            Some(to) => (*to, (index + 1) as f64 * APART_M),
            None => (self.last_s, self.last_m),
        };
        from + (to - from) * ((along_m - from_m) / (to_m - from_m)).clamp(0.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_time_at_every_place() {
        let mut first = FirstBy::new(0.0);
        for step in 1..=50 {
            first.reach(f64::from(step) * 10.0, f64::from(step));
        }
        // And twice as fast.
        for step in 1..=50 {
            first.reach(500.0 + f64::from(step) * 20.0, 50.0 + f64::from(step));
        }
        for (along, time) in [
            (0.0, 0.0),
            (123.0, 12.3),
            (500.0, 50.0),
            (640.0, 57.0),
            (1495.0, 99.75),
            (1500.0, 100.0),
            (2000.0, 100.0),
        ] {
            assert!(
                (first.at(along) - time).abs() < 1e-9,
                "{along}: {}",
                first.at(along)
            );
        }
    }

    #[test]
    fn who_starts_behind_the_first_row_loses_no_time_before_it() {
        let mut first = FirstBy::new(20.0);
        first.reach(30.0, 1.0);
        for (along, time) in [(0.0, 0.0), (20.0, 0.0), (25.0, 0.5), (30.0, 1.0)] {
            assert_eq!(first.at(along), time, "{along}");
        }
        first.reach(80.0, 6.0);
        for (along, time) in [(10.0, 0.0), (35.0, 1.5), (50.0, 3.0), (80.0, 6.0)] {
            assert!((first.at(along) - time).abs() < 1e-9, "{along}");
        }
    }

    #[test]
    fn a_long_jump_fills_what_is_between() {
        let mut first = FirstBy::new(0.0);
        first.reach(400.0, 40.0);
        assert!((first.at(275.0) - 27.5).abs() < 1e-9);
        first.reach(f64::NAN, 50.0);
        first.reach(10.0, 60.0);
        assert_eq!(first.at(400.0), 40.0);
    }
}
