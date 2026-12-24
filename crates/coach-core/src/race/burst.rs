//! Whether the rider on the trainer attacks. A bot is known to when it makes up its mind; he
//! shows it by his power only.

use serde::{Deserialize, Serialize};

/// It is one if his power of the last seconds is this many times that of the last minute,
/// and so many watts more.
const TIMES: f64 = 1.6;
const MORE_W: f64 = 80.0;
/// It is over when it is only this many times that.
const STILL_TIMES: f64 = 1.15;
/// The last seconds and the last minute, in seconds.
const QUICK_S: f64 = 2.0;
const STEADY_S: f64 = 60.0;
/// The start of a race is none.
const NOT_BEFORE_S: f64 = 60.0;

/// His power, quickly and slowly.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Burst {
    quick_w: f64,
    steady_w: f64,
    seconds: f64,
    is_on: bool,
}

impl Burst {
    /// He gives `power_w` for `step_s` seconds.
    pub(super) fn ride(&mut self, power_w: f64, step_s: f64) {
        self.seconds += step_s;
        self.quick_w += (power_w - self.quick_w) * (step_s / QUICK_S);
        // The mean of all there is, until there is a minute of it.
        self.steady_w += (power_w - self.steady_w) * (step_s / STEADY_S.min(self.seconds));
        self.is_on = self.seconds > NOT_BEFORE_S
            && if self.is_on {
                self.quick_w > STILL_TIMES * self.steady_w
            } else {
                self.quick_w > (TIMES * self.steady_w).max(self.steady_w + MORE_W)
            };
    }

    /// Whether these are powers that somebody gives: as they are read from a file.
    pub(super) fn is_sound(&self, now_s: f64) -> bool {
        let is_power = |watts: f64| (0.0..=f64::from(i16::MAX)).contains(&watts);
        is_power(self.quick_w) && is_power(self.steady_w) && (self.seconds - now_s).abs() < 1.0
    }

    pub(super) fn is_on(&self) -> bool {
        self.is_on
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Rides on, and tells for how many seconds it was an attack.
    fn attacks(burst: &mut Burst, seconds: u32, power: impl Fn(u32) -> f64) -> f64 {
        let on = (0..seconds * 10).filter(|step| {
            burst.ride(power(*step), 0.1);
            burst.is_on()
        });
        on.count() as f64 / 10.0
    }

    #[test]
    fn the_start_and_uneven_pedalling_are_none() {
        let mut burst = Burst::default();
        let uneven = |step: u32| match step % 300 {
            0..10 => 0.0,
            step if step % 20 < 10 => 220.0,
            _ => 180.0,
        };
        assert_eq!(attacks(&mut burst, 600, uneven), 0.0);
    }

    #[test]
    fn going_hard_is_one_until_it_is_the_usual() {
        let mut burst = Burst::default();
        attacks(&mut burst, 300, |_| 200.0);
        let long = attacks(&mut burst, 20, |_| 400.0);
        assert!((17.0..=20.0).contains(&long), "{long}");
        let after = attacks(&mut burst, 60, |_| 200.0);
        assert!(after < 4.0, "{after}");
    }
}
