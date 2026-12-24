//! How fast a load may rise against the legs. One rule, for a road in virtual gears and for
//! the wind with real ones.
//!
//! What the legs meet is a power: so many watts at once, so many more a second, nothing while
//! they slow down. A trainer makes forces, and a force is worth its power at the speed of the
//! trainer's wheel, whoever or whatever turns it. As long as the cranks drive the wheel their
//! cadence tells that speed. When they rest, or turn more slowly than the wheel runs on, only
//! the trainer knows it, and the wind that it is told then waits for the legs' first turn.
//! [`Air`] keeps account of that wind.

use crate::units::{Instant, Rpm};

/// Most power by which a load rises at once, in watts.
pub const AT_ONCE: f64 = 60.0;
/// How fast it rises after that, in watts per second.
pub const A_SECOND: f64 = 60.0;

/// The speed of the trainer's wheel below which a power says nothing about a force, in
/// m/s: 48 rpm on a KICKR CORE 2 with a Zwift Cog.
const SLOW: f64 = 6.0;

/// A power, as a force at this speed of the wheel: at low speed not more than at a moderate
/// one.
#[must_use]
pub fn as_force(watts: f64, speed: f64) -> f64 {
    watts / speed.max(SLOW)
}

/// Watts by which a load may rise: earned with time, spent by rising.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rise {
    at_once: f64,
    a_second: f64,
    allowance: f64,
}

impl Default for Rise {
    fn default() -> Self {
        Self::new(AT_ONCE, A_SECOND)
    }
}

impl Rise {
    /// Nothing is earned yet.
    #[must_use]
    pub fn new(at_once: f64, a_second: f64) -> Self {
        Self {
            at_once,
            a_second,
            allowance: 0.0,
        }
    }

    /// Time has passed.
    pub fn earn(&mut self, millis: u64) {
        let earned = self.a_second * millis as f64 / 1000.0;
        self.allowance = (self.allowance + earned).min(self.at_once);
    }

    /// It begins again from nothing.
    pub fn forfeit(&mut self) {
        self.allowance = 0.0;
    }

    /// The force by which the load may rise now, at this speed of the wheel.
    #[must_use]
    pub fn force(&self, speed: f64) -> f64 {
        as_force(self.allowance, speed)
    }

    /// The load has risen by this force.
    pub fn spend(&mut self, force: f64, speed: f64) {
        self.allowance = (self.allowance - force.max(0.0) * speed.max(SLOW)).max(0.0);
    }
}

/// How long a reading counts.
pub const LIFETIME_MS: u64 = 4000;
/// A rider this much slower than a moment ago slows down: the load does not rise.
const SLOWING: f32 = 4.0;
/// That moment.
const RECENT_MS: u64 = 3000;

/// The cadence of the last seconds.
#[derive(Debug, Clone, Default)]
pub struct Legs {
    /// The latest last.
    readings: Vec<(Rpm, Instant)>,
}

impl Legs {
    /// A reading.
    pub fn turn(&mut self, rpm: Rpm, at: Instant) {
        self.readings.push((rpm, at));
        self.readings
            .retain(|&(_, taken)| at.millis_since(taken) <= RECENT_MS);
    }

    /// The cadence, if it is known.
    #[must_use]
    pub fn cadence(&self, now: Instant) -> Option<Rpm> {
        self.readings
            .last()
            .filter(|(rpm, at)| now.millis_since(*at) <= LIFETIME_MS && rpm.0.is_finite())
            .map(|&(rpm, _)| rpm)
    }

    /// Change of the cadence from its highest and its lowest in the last seconds.
    /// None if it is not known any more.
    fn change(&self, now: Instant) -> (f32, f32) {
        let Some(latest) = self.cadence(now) else {
            return (0.0, 0.0);
        };
        self.readings
            .iter()
            .fold((0.0, 0.0), |(down, up), &(rpm, _)| {
                let change = latest.0 - rpm.0;
                (change.min(down), change.max(up))
            })
    }

    /// Whether they slow down.
    #[must_use]
    pub fn are_slowing(&self, now: Instant) -> bool {
        self.change(now).0 <= -SLOWING
    }

    /// Whether they speed up.
    #[must_use]
    pub fn are_speeding_up(&self, now: Instant) -> bool {
        self.change(now).1 >= SLOWING
    }
}

/// How much of the wind the trainer has been given. The unit is up to whoever keeps the
/// account, as long as it is the same all the time.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Air {
    /// None as long as nothing was given.
    given: Option<f64>,
    /// How much when the trainer last took it.
    taken: Option<f64>,
}

impl Air {
    /// Gives all of it: something else bounds the load.
    pub fn give(&mut self, wanted: f64) -> f64 {
        self.given = Some(wanted);
        wanted
    }

    /// Gives no more than there was; less at once.
    pub fn hold(&mut self, wanted: f64) -> f64 {
        self.give(self.given.map_or(wanted, |given| given.min(wanted)))
    }

    /// Gives as much more as the load may rise, and spends it. `force` is what all that is
    /// wanted makes at this speed of the trainer's wheel.
    pub fn grow(&mut self, wanted: f64, force: f64, speed: f64, rise: &mut Rise) -> f64 {
        let held = self.hold(wanted);
        if held >= wanted {
            return held;
        }
        let owed = force * (wanted - held) / wanted;
        let more = owed.min(rise.force(speed));
        rise.spend(more, speed);
        self.give(if more < owed {
            held + (wanted - held) * more / owed
        } else {
            wanted
        })
    }

    /// The trainer has what it was given.
    pub fn was_taken(&mut self) {
        self.taken = self.given;
    }

    /// It has not, or nobody knows: it goes on from the lesser of the two.
    pub fn was_lost(&mut self) {
        if let Some(taken) = self.taken {
            self.hold(taken);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rise_is_so_much_at_once_and_so_much_a_second() {
        let mut rise = Rise::default();
        assert_eq!(rise.force(10.0).to_bits(), 0);
        rise.earn(500);
        assert!((rise.force(10.0) - 3.0).abs() < 1e-12);
        rise.earn(10_000);
        assert!((rise.force(10.0) - 6.0).abs() < 1e-12);
        // At low speed not more than at a moderate one.
        assert!((rise.force(1.0) - 10.0).abs() < 1e-12);
        rise.spend(4.0, 10.0);
        assert!((rise.force(10.0) - 2.0).abs() < 1e-12);
        // Less load earns nothing.
        rise.spend(-4.0, 10.0);
        assert!((rise.force(10.0) - 2.0).abs() < 1e-12);
        rise.forfeit();
        assert_eq!(rise.force(10.0).to_bits(), 0);
    }

    #[test]
    fn the_air_comes_as_fast_as_the_load_may_rise_and_goes_at_once() {
        let mut air = Air::default();
        let mut rise = Rise::default();
        // The first is no rise: there was nothing before.
        assert!((air.grow(0.5, 10.0, 10.0, &mut rise) - 0.5).abs() < 1e-12);
        assert!((air.grow(1.0, 20.0, 10.0, &mut rise) - 0.5).abs() < 1e-12);
        rise.earn(1000);
        // 60 W are 6 N of the 10 that are owed.
        assert!((air.grow(1.0, 20.0, 10.0, &mut rise) - 0.8).abs() < 1e-12);
        assert_eq!(rise.force(10.0).to_bits(), 0);
        assert!((air.hold(1.0) - 0.8).abs() < 1e-12);
        assert!((air.grow(0.3, 6.0, 10.0, &mut rise) - 0.3).abs() < 1e-12);
        // Where the wheel stands the wind is nothing.
        assert!((air.grow(1.0, 0.0, 0.0, &mut rise) - 1.0).abs() < 1e-12);
    }

    #[test]
    fn legs_that_nobody_tells_of_do_not_slow_down_for_good() {
        let mut legs = Legs::default();
        for (second, rpm) in [(0, 90.0), (1, 86.0), (2, 82.0)] {
            legs.turn(Rpm(rpm), Instant(second * 1000));
        }
        assert!(legs.are_slowing(Instant(2500)) && !legs.are_speeding_up(Instant(2500)));
        assert_eq!(legs.cadence(Instant(2500)), Some(Rpm(82.0)));
        // The sensor is silent.
        assert!(!legs.are_slowing(Instant(6500)));
        assert_eq!(legs.cadence(Instant(6500)), None);
        legs.turn(Rpm(70.0), Instant(7000));
        legs.turn(Rpm(75.0), Instant(8000));
        assert!(!legs.are_slowing(Instant(8000)) && legs.are_speeding_up(Instant(8000)));
    }

    #[test]
    fn what_the_trainer_did_not_take_was_not_given() {
        let mut air = Air::default();
        air.give(0.4);
        air.was_taken();
        air.give(0.9);
        air.was_lost();
        assert!((air.hold(1.0) - 0.4).abs() < 1e-12);
        air.give(0.2);
        air.was_lost();
        assert!((air.hold(1.0) - 0.2).abs() < 1e-12);
    }
}
