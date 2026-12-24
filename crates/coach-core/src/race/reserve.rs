//! How long a rider can go hard: critical power and the reserve above it, W′.
//!
//! Up to his critical power a rider goes on for as long as a race lasts. Above it he
//! spends a reserve of energy; below it the reserve fills again, fast when it is empty
//! and slowly when it is nearly full. This is the differential model of W′ (Skiba et al.
//! 2015, doi 10.1007/s00421-014-3050-3) with a slower refilling:
//!
//! ```text
//! P ≥ CP:  dW/dt = -(P - CP)
//! P < CP:  dW/dt = (W′ - W) / τ,  τ = 288 s + 0.79 W′ / (CP - P)
//! ```
//!
//! The model by itself has τ = W′ / (CP - P), and that refills much faster than riders on
//! bicycles did in 2012: the same paper compares the two in its figure 1, and the line
//! through it is the τ used here. How fast the reserve fills again is contested. The values
//! of 2012 belong to another form of the model (the integral one), and elite riders are
//! reported to recover faster; the slow side is taken so that a bot is never fresher than a
//! person. At constant power both equations are solved exactly, so it does not matter how
//! time is cut into steps.
//!
//! # Tiring
//!
//! Both numbers come down in a long race. By the work that a rider has done since the start,
//! in kJ for every kg of his body ([`RESERVE_KEPT`], [`POWER_KEPT`]): the reserve holds 80 %
//! after 15 kJ/kg and 70 % after 25, and critical power stays until 15 and is 92 % after 25.
//! From Clark et al. 2018 and 2019 as told by Evans, Chorley and Highton 2025, Eur J
//! Sport Sci 25:e70039, doi 10.1002/ejsc.70039, and its own finding: after two hours of heavy
//! riding critical power is about 8 % lower, and after 40 and 80 minutes it is not; the reserve
//! is 20 to 30 % smaller. That two hours are 25 kJ/kg is our own estimate. Nothing was measured
//! beyond, so both stay there: it is not carried on.
//!
//! The reserve alone would let a fresh rider spend all of it in a second.
//! [`BestPowers`] says what the legs give for so long an effort. The two are separate
//! limits and both have to be kept: neither follows from the other.

use core::time::Duration;

use serde::{Deserialize, Serialize};

use super::curve::{Curve, value_at};

/// The part of τ that does not depend on the power, in seconds. Skiba et al. 2015, figure
/// 1: 288 s, with 235 to 350 as its confidence interval.
const REFILL_BASE_S: f64 = 288.0;
/// The share of W′ / (CP - P) in τ. The same figure: 0.79, with 0.59 to 1.26.
const REFILL_SHARE: f64 = 0.79;

/// How much of a fresh reserve a rider still has, by the work he has done in kJ/kg.
const RESERVE_KEPT: Curve = &[(0.0, 1.0), (15.0, 0.80), (25.0, 0.70)];
/// The same for critical power.
const POWER_KEPT: Curve = &[(15.0, 1.0), (25.0, 0.92)];

/// Nobody has more than this, in watts and in joules: beyond it a saved race is damaged. A bot
/// of 200 kg with 8 W/kg stays below.
const MOST_POWER: f64 = 10_000.0;
const MOST_RESERVE: f64 = 200_000.0;
/// Nobody does more work in a race, in joules.
const MOST_WORK: f64 = 1e10;
/// Nobody weighs less or more, in kg.
const BODIES: core::ops::RangeInclusive<f64> = 30.0..=200.0;

/// A finite value of at least 0; 0 for anything else.
fn sane(value: f64) -> f64 {
    if value.is_finite() {
        value.max(0.0)
    } else {
        0.0
    }
}

/// The reserve of a rider, as it is now.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reserve {
    /// Critical power and W′ of the fresh rider.
    fresh_power_w: f64,
    fresh_full_j: f64,
    left_j: f64,
    /// The body mass of one who tires; without it he does not.
    mass_kg: Option<f64>,
    /// What he has done since the start.
    done_j: f64,
}

impl Reserve {
    /// A full reserve of `full_j` joules above a critical power. What is not a finite
    /// number above 0 counts as 0.
    #[must_use]
    pub fn new(critical_power_w: f64, full_j: f64) -> Self {
        let full_j = sane(full_j);
        Self {
            fresh_power_w: sane(critical_power_w),
            fresh_full_j: full_j,
            left_j: full_j,
            mass_kg: None,
            done_j: 0.0,
        }
    }

    /// The same for a rider of this body mass who tires with the work that he does. One whose
    /// mass is no mass does not.
    #[must_use]
    pub fn tiring(self, mass_kg: f64) -> Self {
        Self {
            mass_kg: Some(mass_kg).filter(|mass_kg| BODIES.contains(mass_kg)),
            ..self
        }
    }

    /// How much is left of a fresh rider's number after the work done so far.
    fn kept(&self, by_work: Curve) -> f64 {
        self.mass_kg.map_or(1.0, |mass_kg| {
            value_at(by_work, self.done_j / 1000.0 / mass_kg)
        })
    }

    /// Whether this is a reserve that a rider may have: as it is read from a file.
    pub(super) fn is_sound(&self) -> bool {
        (0.0..=MOST_POWER).contains(&self.fresh_power_w)
            && (0.0..=MOST_RESERVE).contains(&self.fresh_full_j)
            && self.mass_kg.is_none_or(|mass_kg| BODIES.contains(&mass_kg))
            && (0.0..=MOST_WORK).contains(&self.done_j)
            && (0.0..=self.full_j()).contains(&self.left_j)
    }

    /// Whether this is the reserve of the same rider, however much is left of it.
    pub(super) fn is_that_of(&self, fresh: &Self) -> bool {
        self.fresh_power_w == fresh.fresh_power_w && self.fresh_full_j == fresh.fresh_full_j
    }

    /// The power that can be held without spending any of it, in watts, as tired as he is now.
    #[must_use]
    pub fn critical_power_w(&self) -> f64 {
        self.fresh_power_w * self.kept(POWER_KEPT)
    }

    /// The same when he was fresh.
    pub(super) fn fresh_power_w(&self) -> f64 {
        self.fresh_power_w
    }

    /// What it holds when full, in joules, as tired as he is now.
    #[must_use]
    pub fn full_j(&self) -> f64 {
        self.fresh_full_j * self.kept(RESERVE_KEPT)
    }

    /// What is left of it, in joules: from 0 to [`full_j`](Self::full_j).
    #[must_use]
    pub fn left_j(&self) -> f64 {
        self.left_j
    }

    /// The highest power that can be held for `duration`, in watts: it leaves the reserve
    /// empty. For no time at all there is no limit, and the answer is [`f64::MAX`].
    #[must_use]
    pub fn most_over(&self, duration: Duration) -> f64 {
        if duration.is_zero() {
            return f64::MAX;
        }
        self.critical_power_w() + self.left_j / duration.as_secs_f64()
    }

    /// Rides at `power_w` for `duration`, and tells the mean power that was really held.
    ///
    /// They differ if the reserve runs out on the way: from there on the rider holds his
    /// critical power, which over the whole step comes to [`most_over`](Self::most_over).
    /// A power below 0, or that is not a number, counts as 0.
    pub fn ride(&mut self, power_w: f64, duration: Duration) -> f64 {
        // In this order NaN becomes 0.
        let held = power_w.max(0.0).min(self.most_over(duration));
        if duration.is_zero() {
            return held;
        }
        let seconds = duration.as_secs_f64();
        let (above, full_j) = (held - self.critical_power_w(), self.full_j());
        let left = if above >= 0.0 {
            self.left_j - above * seconds
        } else if full_j > 0.0 {
            let missing = full_j - self.left_j;
            let tau = REFILL_BASE_S + REFILL_SHARE * full_j / -above;
            full_j - missing * (-seconds / tau).exp()
        } else {
            0.0
        };
        self.done_j += held * seconds;
        // For rounding: what is held never spends more than there is. And as he tires, what is
        // left is never more than what it holds by now.
        self.left_j = left.max(0.0).min(self.full_j());
        held
    }
}

/// The best mean powers of a rider who is fresh, for efforts so short that the reserve is
/// not what limits them.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BestPowers {
    five_seconds_w: f64,
    one_minute_w: f64,
    five_minutes_w: f64,
}

impl BestPowers {
    /// From the best over 5 s, 1 min and 5 min, in watts. One that is higher than that of a
    /// shorter effort is lowered to it; what is not a finite number above 0 counts as 0.
    #[must_use]
    pub fn new(five_seconds_w: f64, one_minute_w: f64, five_minutes_w: f64) -> Self {
        let five_seconds_w = sane(five_seconds_w);
        let one_minute_w = sane(one_minute_w).min(five_seconds_w);
        Self {
            five_seconds_w,
            one_minute_w,
            five_minutes_w: sane(five_minutes_w).min(one_minute_w),
        }
    }

    /// Whether these are powers that a rider may have, and in order.
    pub(super) fn is_sound(&self) -> bool {
        self.five_seconds_w <= MOST_POWER
            && self.five_minutes_w >= 0.0
            && self.one_minute_w <= self.five_seconds_w
            && self.five_minutes_w <= self.one_minute_w
    }

    /// The most this rider can hold for an effort of this length, in watts.
    ///
    /// Between the known efforts it falls evenly with the logarithm of the time. Shorter
    /// than 5 s it stays as at 5 s, which is on the low side. Longer than 5 min it stays as
    /// at 5 min: from there on the [`Reserve`] is what limits.
    #[must_use]
    pub fn over(&self, effort: Duration) -> f64 {
        let seconds = effort.as_secs_f64();
        let between = |(start, from): (f64, f64), (end, to): (f64, f64)| {
            from + (to - from) * (seconds / start).ln() / (end / start).ln()
        };
        let shortest = (5.0, self.five_seconds_w);
        let middle = (60.0, self.one_minute_w);
        let longest = (300.0, self.five_minutes_w);
        if seconds <= shortest.0 {
            shortest.1
        } else if seconds <= middle.0 {
            between(shortest, middle)
        } else if seconds <= longest.0 {
            between(middle, longest)
        } else {
            longest.1
        }
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    const fn seconds(seconds: u64) -> Duration {
        Duration::from_secs(seconds)
    }

    fn assert_close(found: f64, expected: f64) {
        assert!((found - expected).abs() < 1e-6, "{found}, not {expected}");
    }

    /// Critical power 250 W, 16 kJ.
    fn trained() -> Reserve {
        Reserve::new(250.0, 16_000.0)
    }

    /// The same with so many joules spent.
    fn after_spending(joules: f64) -> Reserve {
        let mut reserve = trained();
        reserve.ride(250.0 + joules, seconds(1));
        reserve
    }

    #[test]
    fn spending_is_what_is_above_critical_power() {
        let mut reserve = trained();
        assert_eq!(reserve.ride(350.0, seconds(60)), 350.0);
        assert_close(reserve.left_j(), 10_000.0);
        // At critical power nothing changes.
        assert_eq!(reserve.ride(250.0, seconds(3600)), 250.0);
        assert_close(reserve.left_j(), 10_000.0);
    }

    #[test]
    fn it_fills_again_as_the_closed_form_says() {
        let mut reserve = after_spending(16_000.0);
        assert_eq!(reserve.left_j(), 0.0);
        // 100 W below: τ = 288 s + 0.79 · 160 s = 414.4 s. After one τ 1 - 1/e of it is
        // back, after two 1 - 1/e².
        for share in [0.632_120_558_8, 0.864_664_716_8] {
            reserve.ride(150.0, Duration::from_millis(414_400));
            assert!((reserve.left_j() / 16_000.0 - share).abs() < 1e-9);
        }
    }

    #[test]
    fn a_rider_who_runs_empty_goes_on_at_critical_power() {
        // 200 W above for 80 s, then 20 s at 250 W: 450 · 0.8 + 250 · 0.2 = 410 W.
        let mut reserve = trained();
        assert_close(reserve.most_over(seconds(100)), 410.0);
        assert_close(reserve.ride(450.0, seconds(100)), 410.0);
        assert_eq!(reserve.left_j(), 0.0);
        assert_eq!(reserve.most_over(seconds(100)), 250.0);
        assert_eq!(reserve.ride(1000.0, seconds(1)), 250.0);
    }

    #[test]
    fn no_time_changes_nothing() {
        let mut reserve = after_spending(4500.0);
        let before = reserve;
        for power in [0.0, 250.0, 2000.0, f64::INFINITY, f64::NAN] {
            assert!(reserve.ride(power, Duration::ZERO).is_finite());
            assert_eq!(reserve, before);
        }
    }

    #[test]
    fn a_reserve_that_makes_no_sense_is_empty_and_stays_so() {
        for (critical, full) in [
            (f64::NAN, f64::NAN),
            (-1.0, -1.0),
            (250.0, f64::INFINITY),
            (250.0, 0.0),
        ] {
            let mut reserve = Reserve::new(critical, full);
            for power in [0.0, 500.0, f64::NAN, f64::INFINITY] {
                let held = reserve.ride(power, seconds(1));
                assert!((0.0..=250.0).contains(&held), "{held}");
                assert_eq!(reserve.left_j(), 0.0);
            }
        }
    }

    /// A rider of 70 kg with 250 W and 16 kJ, after so many kJ/kg at 200 W.
    fn after_work(kj_per_kg: f64) -> Reserve {
        let mut reserve = trained().tiring(70.0);
        reserve.ride(
            200.0,
            Duration::from_secs_f64(kj_per_kg * 70.0 * 1000.0 / 200.0),
        );
        reserve
    }

    #[test]
    fn work_makes_the_reserve_smaller_and_then_critical_power_too() {
        for (kj_per_kg, power, full) in [
            (0.0, 250.0, 16_000.0),
            // 0.2 · 3 / 15 = 4 % less, as after some 10 km.
            (3.0, 250.0, 15_360.0),
            (15.0, 250.0, 12_800.0),
            (20.0, 240.0, 12_000.0),
            (25.0, 230.0, 11_200.0),
            // Not carried on.
            (60.0, 230.0, 11_200.0),
        ] {
            let reserve = after_work(kj_per_kg);
            assert_close(reserve.critical_power_w(), power);
            assert_close(reserve.full_j(), full);
            assert!(reserve.left_j() <= reserve.full_j());
        }
        // Who has no mass does not tire.
        for mass_kg in [f64::NAN, 0.0, f64::INFINITY] {
            let mut reserve = trained().tiring(mass_kg);
            reserve.ride(200.0, seconds(20_000));
            assert_eq!(
                reserve,
                Reserve {
                    done_j: reserve.done_j,
                    ..trained()
                }
            );
        }
    }

    #[test]
    fn best_powers_are_the_known_ones_and_between_them() {
        // An all-rounder with an FTP of 250 W: 4.3, 2.1 and 1.18 times that.
        let best = BestPowers::new(1075.0, 525.0, 295.0);
        for (effort, watts) in [
            (0, 1075.0),
            (5, 1075.0),
            (60, 525.0),
            (300, 295.0),
            (3600, 295.0),
        ] {
            assert_close(best.over(seconds(effort)), watts);
        }
        // Half way on the scale of logarithms: √(5 · 60) and √(60 · 300) seconds.
        let half_way = |a: f64, b: f64| best.over(Duration::from_secs_f64((a * b).sqrt()));
        assert_close(half_way(5.0, 60.0), 800.0);
        assert_close(half_way(60.0, 300.0), 410.0);
    }

    proptest! {
        #[test]
        fn never_below_zero_and_never_above_full(
            critical in 0.0_f64..500.0,
            full in 0.0_f64..30_000.0,
            steps in proptest::collection::vec(
                (prop_oneof![0.0_f64..2000.0, proptest::num::f64::ANY], 0_u64..600_000), 1..50
            ),
        ) {
            let mut reserve = Reserve::new(critical, full);
            for (power, millis) in steps {
                let duration = Duration::from_millis(millis);
                let most = reserve.most_over(duration);
                let held = reserve.ride(power, duration);
                prop_assert!((0.0..=most).contains(&held));
                prop_assert!((0.0..=full).contains(&reserve.left_j()));
            }
        }

        /// Tiring takes energy away and never gives any: what is spent above critical power is
        /// never more than what there was and what came back below it.
        #[test]
        fn energy_never_appears_from_tiring(
            powers in proptest::collection::vec(0.0_f64..600.0, 1..60),
        ) {
            let mut tiring = trained().tiring(50.0);
            for power in powers {
                let before = tiring;
                let held = tiring.ride(power, seconds(300));
                let above = held - before.critical_power_w();
                prop_assert!(tiring.left_j() <= tiring.full_j());
                prop_assert!(tiring.full_j() <= before.full_j());
                prop_assert!(tiring.critical_power_w() <= before.critical_power_w());
                if above >= 0.0 {
                    prop_assert!(tiring.left_j() <= before.left_j() - above * 300.0 + 1e-6);
                }
            }
        }

        #[test]
        fn splitting_a_step_changes_nothing(
            spent in 0.0_f64..16_000.0,
            power in 0.0_f64..1500.0,
            millis in 2_u32..600_000,
            parts in 2_u32..50,
        ) {
            let mut whole = after_spending(spent);
            let mut split = whole;
            let duration = Duration::from_millis(millis.into());
            let part = duration / parts;
            let rest = duration - part * (parts - 1);
            let work = whole.ride(power, duration) * duration.as_secs_f64();
            let mut work_split = split.ride(power, rest) * rest.as_secs_f64();
            for _ in 1..parts {
                work_split += split.ride(power, part) * part.as_secs_f64();
            }
            prop_assert!((whole.left_j() - split.left_j()).abs() < 1e-6);
            prop_assert!((work - work_split).abs() < 1e-5);
        }

        #[test]
        fn the_most_that_can_be_held_leaves_it_empty(
            spent in 0.0_f64..16_000.0,
            millis in 1_u64..600_000,
        ) {
            let mut reserve = after_spending(spent);
            let duration = Duration::from_millis(millis);
            let most = reserve.most_over(duration);
            prop_assert_eq!(reserve.ride(most, duration), most);
            prop_assert!(reserve.left_j() < 1e-6);
        }

        #[test]
        fn a_longer_effort_is_never_harder(
            powers in (0.0_f64..2000.0, 0.0_f64..2000.0, 0.0_f64..2000.0),
            (one, other) in (0_u64..400_000, 0_u64..400_000),
        ) {
            let best = BestPowers::new(powers.0, powers.1, powers.2);
            let over = |millis| best.over(Duration::from_millis(millis));
            let (short, long) = (over(one.min(other)), over(one.max(other)));
            prop_assert!(long <= short + 1e-9 && long >= 0.0);
        }

        #[test]
        fn read_back_it_is_the_same(spent in 0.0_f64..16_000.0) {
            let reserve = after_spending(spent);
            let json = serde_json::to_string(&reserve).unwrap_or_default();
            prop_assert_eq!(serde_json::from_str::<Reserve>(&json).ok(), Some(reserve));
        }
    }

    #[test]
    fn best_powers_that_make_no_sense_are_put_in_order() {
        assert_eq!(
            BestPowers::new(500.0, 800.0, f64::NAN),
            BestPowers::new(500.0, 500.0, 0.0)
        );
        assert_eq!(
            BestPowers::new(f64::INFINITY, 1.0, 1.0).over(seconds(9)),
            0.0
        );
    }
}
