//! What a rider's legs still give: the two limits of [`reserve`](super::reserve) kept
//! together, over a race.

use core::time::Duration;

use serde::{Deserialize, Serialize};

use super::reserve::{BestPowers, Reserve};
use crate::units::Watts;

/// The legs of one rider.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Legs {
    reserve: Reserve,
    best: BestPowers,
    /// Whatever is above critical power.
    effort: Effort,
    /// A sprint within it: above the best of a minute. Without this one, a rider who has
    /// gone fairly hard for half a minute could sprint for too long after it, since the
    /// mean over all of it is still low.
    sprint: Effort,
}

impl Legs {
    /// Fresh ones.
    #[must_use]
    pub fn new(reserve: Reserve, best: BestPowers) -> Self {
        Self {
            effort: Effort::above(reserve.fresh_power_w()),
            sprint: Effort::above(best.over(Duration::from_secs(60))),
            reserve,
            best,
        }
    }

    /// Whether these are legs that somebody may have: as they are read from a file.
    pub(super) fn is_sound(&self) -> bool {
        self.reserve.is_sound()
            && self.best.is_sound()
            && self.effort.is_sound(self.reserve.fresh_power_w())
            && self
                .sprint
                .is_sound(self.best.over(Duration::from_secs(60)))
    }

    /// Whether these are the legs of the same rider, however tired.
    pub(super) fn are_those_of(&self, fresh: &Self) -> bool {
        self.best == fresh.best && self.reserve.is_that_of(&fresh.reserve)
    }

    /// The highest power that they give for `duration` from now on, in watts. They have
    /// nothing after it.
    #[must_use]
    pub fn most(&self, duration: Duration) -> f64 {
        let seconds = duration.as_secs_f64();
        [self.effort, self.sprint]
            .iter()
            .map(|effort| effort.most(&self.best, seconds))
            .fold(self.best.over(Duration::ZERO), f64::min)
            .min(self.reserve.most_over(duration))
            .max(0.0)
    }

    /// Rides for `duration` at the power wanted, or at the most they give if that is less.
    /// What comes out is in whole watts, never more than was wanted, and just that is spent.
    pub fn ride(&mut self, wanted_w: f64, duration: Duration) -> Watts {
        // In this order NaN becomes 0.
        let power = wanted_w.max(0.0).min(self.most(duration)).floor();
        let watts = Watts(power as i16);
        self.reserve.ride(watts.as_f64(), duration);
        let seconds = duration.as_secs_f64();
        self.effort.ride(watts.as_f64(), seconds);
        self.sprint.ride(watts.as_f64(), seconds);
        watts
    }

    /// What can be held without spending any of the reserve, in watts.
    #[must_use]
    pub fn critical_power_w(&self) -> f64 {
        self.reserve.critical_power_w()
    }

    /// What can be spent of the reserve until so much of it is left, from 0 to 1; in joules.
    #[must_use]
    pub fn spare_j(&self, left: f64) -> f64 {
        (self.reserve.left_j() - left * self.reserve.full_j()).max(0.0)
    }

    /// How much of the reserve is left, from 0 to 1.
    #[must_use]
    pub fn freshness(&self) -> f64 {
        if self.reserve.full_j() > 0.0 {
            self.reserve.left_j() / self.reserve.full_j()
        } else {
            0.0
        }
    }
}

/// How long an effort has lasted, and what it has taken. It begins when the power goes
/// above a mark, and it is over when its mean has come down to that mark.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Effort {
    mark_w: f64,
    seconds: f64,
    work_j: f64,
}

impl Effort {
    fn above(mark_w: f64) -> Self {
        Self {
            mark_w,
            seconds: 0.0,
            work_j: 0.0,
        }
    }

    /// Whether it may have come out of [`ride`](Self::ride) with this mark.
    fn is_sound(&self, mark_w: f64) -> bool {
        // Longer than any race.
        const LONGEST: f64 = 1e7;
        self.mark_w == mark_w
            && (0.0..=LONGEST).contains(&self.seconds)
            && (0.0..=LONGEST * f64::from(i16::MAX)).contains(&self.work_j)
            && self.work_j >= mark_w * self.seconds
    }

    /// The power for so many seconds more with which its mean is the best there is for so
    /// long an effort.
    fn most(&self, best: &BestPowers, seconds: f64) -> f64 {
        if seconds <= 0.0 {
            return f64::MAX;
        }
        let whole = self.seconds + seconds;
        let length = Duration::try_from_secs_f64(whole).unwrap_or(Duration::MAX);
        (best.over(length) * whole - self.work_j) / seconds
    }

    fn ride(&mut self, power_w: f64, seconds: f64) {
        self.seconds += seconds;
        self.work_j += power_w * seconds;
        if self.work_j <= self.mark_w * self.seconds {
            *self = Self::above(self.mark_w);
        }
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    const STEP: Duration = Duration::from_millis(100);

    /// FTP 250 W: critical power 260 W, 16 kJ, and the bests of an all-rounder.
    fn legs() -> Legs {
        let best = BestPowers::new(1075.0, 525.0, 295.0);
        Legs::new(Reserve::new(260.0, 16_000.0), best)
    }

    /// The mean of the most they give over so many seconds.
    fn all_out(legs: &mut Legs, seconds: u32) -> f64 {
        let steps = seconds * 10;
        let sum: f64 = (0..steps).map(|_| legs.ride(f64::MAX, STEP).as_f64()).sum();
        sum / f64::from(steps)
    }

    #[test]
    fn all_out_they_give_the_best_powers_and_no_more() {
        for (seconds, watts) in [(5, 1075.0), (60, 525.0)] {
            let mean = all_out(&mut legs(), seconds);
            assert!((watts - 1.0..=watts).contains(&mean), "{seconds} s: {mean}");
        }
        // Over five minutes 35 W above critical power are 10.5 of the 16 kJ.
        let mut legs = legs();
        assert!((legs.most(Duration::from_secs(300)) - 295.0).abs() < 1e-9);
        assert!(all_out(&mut legs, 300) <= 295.0);
        // Over twenty it is the reserve: 16 000 J / 1200 s.
        let twenty = Duration::from_secs(1200);
        assert!((self::legs().most(twenty) - 273.333).abs() < 1e-3);
    }

    #[test]
    fn a_sprint_after_a_hard_minute_is_a_short_one() {
        let mut legs = legs();
        for _ in 0..300 {
            legs.ride(375.0, STEP);
        }
        // 16 s as if fresh: 1075 - 550 · ln(16 / 5) / ln 12 = 817.6 W.
        let mean = all_out(&mut legs, 16);
        assert!(mean <= 818.0, "{mean}");
        assert!(mean > 600.0, "{mean}");
    }

    #[test]
    fn an_effort_is_over_when_its_mean_is_low_again() {
        let mut legs = legs();
        all_out(&mut legs, 20);
        assert!(legs.most(STEP) < 900.0);
        for _ in 0..1200 {
            legs.ride(150.0, STEP);
        }
        assert_eq!(legs.effort, Effort::above(260.0));
        assert_eq!(legs.most(STEP), 1075.0);
        // The reserve is not full by then.
        assert!(legs.freshness() < 0.8);
    }

    proptest! {
        /// Whatever is asked: whole watts, not more than the reserve and the bests allow,
        /// and what they said they had left is what they have.
        #[test]
        fn never_more_than_there_is(
            asked in proptest::collection::vec(
                (prop_oneof![0.0_f64..1500.0, proptest::num::f64::ANY], 1_u32..300), 1..30
            ),
        ) {
            let mut legs = legs();
            let mut check = Reserve::new(260.0, 16_000.0);
            let mut five_seconds = std::collections::VecDeque::new();
            for (power, steps) in asked {
                for _ in 0..steps {
                    let most = legs.most(STEP);
                    let held = legs.ride(power, STEP).as_f64();
                    prop_assert!(held <= most && held >= 0.0);
                    prop_assert!(held <= power.max(0.0));
                    prop_assert_eq!(check.ride(held, STEP), held);
                    prop_assert_eq!(check, legs.reserve);
                    five_seconds.push_back(held);
                    if five_seconds.len() > 50 {
                        five_seconds.pop_front();
                    }
                    prop_assert!(five_seconds.iter().sum::<f64>() <= 1075.0 * 50.0 + 1e-6);
                }
            }
        }
    }

    #[test]
    fn tired_legs_are_still_those_of_the_same_rider() {
        let best = BestPowers::new(1075.0, 525.0, 295.0);
        let fresh = Legs::new(Reserve::new(260.0, 16_000.0).tiring(50.0), best);
        let mut legs = fresh.clone();
        for _ in 0..7000 {
            legs.ride(220.0, Duration::from_secs(1));
        }
        assert!(
            legs.critical_power_w() < 240.0,
            "{}",
            legs.critical_power_w()
        );
        assert!(legs.is_sound() && legs.are_those_of(&fresh));
    }

    #[test]
    fn legs_that_make_no_sense_give_nothing() {
        let best = BestPowers::new(f64::NAN, f64::NAN, f64::NAN);
        let mut legs = Legs::new(Reserve::new(f64::NAN, f64::NAN), best);
        for wanted in [0.0, 300.0, f64::NAN, f64::INFINITY] {
            assert_eq!(legs.ride(wanted, STEP), Watts(0));
        }
        assert_eq!(legs.freshness(), 0.0);
    }
}
