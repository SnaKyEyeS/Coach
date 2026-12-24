//! Fitness, fatigue and form: what a series of daily loads adds up to.

/// Days over which fitness averages the load.
pub const FITNESS_DAYS: f64 = 42.0;
/// Days over which fatigue does.
pub const FATIGUE_DAYS: f64 = 7.0;

/// Where a rider stands at the end of a day.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Fitness {
    /// Long-term average of the daily load ("CTL").
    pub fitness: f64,
    /// Short-term average of the daily load ("ATL").
    pub fatigue: f64,
}

impl Fitness {
    /// Fitness less fatigue ("TSB"), both of the same day.
    #[must_use]
    pub fn form(self) -> f64 {
        self.fitness - self.fatigue
    }

    /// Where the rider stands a day later, after a day of this load.
    ///
    /// The averages are exponentially weighted: each day keeps the share
    /// `exp(−1 / days)` of what was and takes the rest from its load. 42 and 7 days
    /// are the usual constants (`TrainingPeaks`, "A Coach's Guide to ATL, CTL & TSB").
    ///
    /// Two ways of writing it are about. This one, with the form of the same day, is
    /// that of intervals.icu according to a user of its forum, who found his own
    /// figures to agree with its API once he used it (thread 5788, posts of 2022,
    /// read on 2026-12-24; not a statement of its developer). The other blends in
    /// `1 / days` of the load, 1.2 % more for fitness and 7 % for fatigue, and
    /// `TrainingPeaks` subtracts the averages of the day before (its help page
    /// 204071764, "Form (TSB)").
    #[must_use]
    pub fn after(self, load: f64) -> Self {
        let blend = |average: f64, days: f64| {
            let kept = (-1.0 / days).exp();
            average * kept + load * (1.0 - kept)
        };
        Self {
            fitness: blend(self.fitness, FITNESS_DAYS),
            fatigue: blend(self.fatigue, FATIGUE_DAYS),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-3
    }

    #[test]
    fn a_day_is_as_worked_out_by_hand() {
        // exp(−1/42) = 0.976472, exp(−1/7) = 0.866878.
        let first = Fitness::default().after(100.0);
        assert!(close(first.fitness, 2.3528), "{first:?}");
        assert!(close(first.fatigue, 13.3122), "{first:?}");
        assert!(close(first.form(), -10.9594));
        // A day of rest keeps the shares: 2.3528 × 0.976472, 13.3122 × 0.866878.
        let second = first.after(0.0);
        assert!(close(second.fitness, 2.2975), "{second:?}");
        assert!(close(second.fatigue, 11.5401), "{second:?}");
    }

    #[test]
    fn a_steady_load_is_where_both_end() {
        let state = (0..1000).fold(Fitness::default(), |state, _| state.after(50.0));
        assert!(close(state.fitness, 50.0) && close(state.form(), 0.0));
        // After its number of days an average has come 1 − 1/e of the way.
        let state = (0..42).fold(Fitness::default(), |state, _| state.after(100.0));
        assert!(close(state.fitness, 63.2121), "{state:?}");
    }
}
