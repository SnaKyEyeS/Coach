//! The speed of the trainer's wheel, as a measure of what goes into its flywheel.
//!
//! A trainer measures the speed of its flywheel far better than pedals measure the
//! cadence: on the first two rides on a KICKR CORE 2 some 40 % less scatter was left once
//! the flywheel's part was taken out. And the flywheel is on the wheel's side of the gears:
//! by its speed the inertia is the same in every gear.

use core::f64::consts::TAU;
use core::time::Duration;
use std::collections::VecDeque;

use crate::units::{Instant, MetresPerSecond};

/// How long speeds are kept: a comparison of 5 s and the lag, with room.
const KEPT: Duration = Duration::from_secs(20);
/// A speed further from the moment asked for than this does not stand for it.
const NEAR: Duration = Duration::from_millis(1500);
/// Metres that the wheel goes in a turn of the cranks, taken for turning its speed into
/// one of the cranks. Any figure would do: it only sets the unit of the inertia, so that
/// one starting assumption serves for speeds and for cadences. This one is a middle gear.
const DEVELOPMENT: f64 = 7.5;
/// Evidence, as a sum of squares of relative changes of cadence, for judging whether the
/// speed goes with it: one change by 5 %, or several smaller ones.
const TELLING: f64 = 0.0025;
/// Share of the evidence that survives a comparison: some minutes.
const MEMORY: f64 = 0.98;

/// The speeds of the last seconds, oldest first, and whether they are to be believed.
#[derive(Debug, Clone, Default)]
pub(super) struct Wheel {
    speeds: VecDeque<(Instant, f64)>,
    /// How much the cadence changed, and the speed with it, in squares and products of
    /// relative changes.
    spread: f64,
    together: f64,
}

impl Wheel {
    pub(super) fn push(&mut self, speed: MetresPerSecond, at: Instant) {
        let speed = f64::from(speed.0);
        if !speed.is_finite() || speed < 0.0 {
            return;
        }
        self.speeds.push_back((at, speed));
        while self
            .speeds
            .front()
            .is_some_and(|&(first, _)| Duration::from_millis(at.millis_since(first)) > KEPT)
        {
            self.speeds.pop_front();
        }
    }

    /// The speed at a moment, in m/s, between the two readings around it.
    fn at(&self, at: Instant) -> Option<f64> {
        let near = |other: Instant| {
            let apart = at.millis_since(other).max(other.millis_since(at));
            Duration::from_millis(apart) <= NEAR
        };
        let after = self.speeds.partition_point(|&(other, _)| other <= at);
        let before = after
            .checked_sub(1)
            .and_then(|index| self.speeds.get(index));
        let before = before.copied().filter(|&(other, _)| near(other));
        let after = self
            .speeds
            .get(after)
            .copied()
            .filter(|&(other, _)| near(other));
        match (before, after) {
            (Some((from, low)), Some((to, high))) => {
                let share = at.millis_since(from) as f64 / to.millis_since(from).max(1) as f64;
                Some(low + (high - low) * share)
            }
            (Some((_, speed)), None) | (None, Some((_, speed))) => Some(speed),
            (None, None) => None,
        }
    }

    /// The average power between two moments that went into speeding the wheel up, for an
    /// inertia of 1 kg·m² at the cranks in a gear of [`DEVELOPMENT`]. `None` if the
    /// trainer reports no speed, or one that has nothing to do with the legs.
    pub(super) fn kinetic_power(&self, from: Instant, to: Instant) -> Option<f64> {
        let seconds = to.millis_since(from) as f64 / 1000.0;
        if !self.goes_with_the_legs() || seconds <= 0.0 {
            return None;
        }
        let energy = |speed: f64| (speed * TAU / DEVELOPMENT).powi(2) / 2.0;
        Some((energy(self.at(to)?) - energy(self.at(from)?)) / seconds)
    }

    /// Compares the speed with the cadence over a few seconds of steady riding. Some
    /// trainers report the speed of an imagined bicycle, which follows from the power.
    pub(super) fn compare(&mut self, from: Instant, to: Instant, cadence: (f64, f64)) {
        let (Some(slow), Some(fast)) = (self.at(from), self.at(to)) else {
            return;
        };
        let legs = (cadence.1 / cadence.0).ln();
        let wheel = (fast / slow).ln();
        if legs.is_finite() && wheel.is_finite() {
            self.spread = MEMORY * self.spread + legs * legs;
            self.together = MEMORY * self.together + legs * wheel;
        }
    }

    fn goes_with_the_legs(&self) -> bool {
        self.spread < TELLING || self.together > self.spread / 2.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wheel(speeds: &[f32]) -> Wheel {
        let mut wheel = Wheel::default();
        for (second, &speed) in speeds.iter().enumerate() {
            wheel.push(MetresPerSecond(speed), Instant(1000 * second as u64));
        }
        wheel
    }

    #[test]
    fn a_speed_is_read_between_two_readings() {
        let wheel = wheel(&[10.0, 11.0, 13.0]);
        assert_eq!(wheel.at(Instant(1000)), Some(11.0));
        assert_eq!(wheel.at(Instant(1500)), Some(12.0));
        // Shortly after the last one it still holds, later it does not.
        assert_eq!(wheel.at(Instant(3000)), Some(13.0));
        assert_eq!(wheel.at(Instant(4000)), None);
        assert_eq!(Wheel::default().at(Instant(0)), None);
    }

    #[test]
    fn speeding_the_wheel_up_takes_power() {
        // From 10 to 12 m/s in 4 s: 38 kg·m² at the cranks are 27 kg at the wheel.
        let wheel = wheel(&[10.0, 10.5, 11.0, 11.5, 12.0]);
        let power = wheel
            .kinetic_power(Instant(0), Instant(4000))
            .unwrap_or_default();
        assert!((38.5 * power - 27.0 * 22.0 / 4.0).abs() < 1.0, "{power}");
        assert_eq!(wheel.kinetic_power(Instant(0), Instant(9000)), None);
    }

    #[test]
    fn a_speed_that_has_nothing_to_do_with_the_legs_is_not_used() {
        let mut real = wheel(&[10.0, 10.0, 10.0, 10.0, 10.0, 10.6]);
        let mut imagined = wheel(&[10.0; 6]);
        let (from, to) = (Instant(0), Instant(5000));
        for wheel in [&mut real, &mut imagined] {
            assert!(wheel.kinetic_power(from, to).is_some());
            wheel.compare(from, to, (85.0, 90.1));
        }
        assert!(real.kinetic_power(from, to).is_some());
        assert_eq!(imagined.kinetic_power(from, to), None);
        // Nor is it used again while the legs are steady.
        imagined.compare(from, to, (85.0, 85.0));
        assert_eq!(imagined.kinetic_power(from, to), None);
    }

    #[test]
    fn nonsense_is_left_out() {
        let mut wheel = wheel(&[10.0, f32::NAN, -3.0]);
        assert_eq!(wheel.speeds.len(), 1);
        wheel.compare(Instant(0), Instant(0), (0.0, 0.0));
        assert!(wheel.goes_with_the_legs());
    }
}
