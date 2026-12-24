//! How fast a load may rise against the legs. One rule, for a road in virtual gears and for
//! the wind with real ones.
//!
//! What the legs meet is a power: so many watts at once, so many more a second, nothing while
//! they slow down or rest. A trainer makes forces, and a force is worth its power at the speed
//! of the trainer's wheel, whoever or whatever turns it.
//!
//! | | Virtual gears | Real gears |
//! |---|---|---|
//! | The speed | The cadence tells it as long as the cranks drive the wheel, whose one gear is known. Else as with real gears | What the trainer tells of its wheel, and not less than its road and the rider's power make it ([`speed_held`]) |
//! | They slow down | The cadence falls ([`Legs::are_slowing`]): there is one gear, so the wheel does as well | The wheel does ([`Wheel::is_slowing`]). The cadence falls with every harder gear, without anybody slowing down. Only where the trainer tells no speed it is all there is |
//! | They rest | The power is 0, or the cadence, whichever is told first ([`Legs::are_resting`]) | The same |
//!
//! While the cranks do not drive the wheel nobody feels the wind that the trainer is told, and
//! it would be there in one blow at the next turn. [`Air`] keeps account of it.

use crate::units::{Instant, MetresPerSecond, Rpm, Watts};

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
const LIFETIME_MS: u64 = 4000;
/// Legs this much slower than a moment ago slow down: the load does not rise.
const LEGS_SLOWING: f32 = 4.0;
/// The same of the trainer's wheel, in m/s: what it does in a gear like that of a KICKR CORE 2
/// with a Zwift Cog when the legs do.
const WHEEL_SLOWING: f32 = 0.5;
/// That moment.
const RECENT_MS: u64 = 3000;

/// The last seconds of something that turns.
#[derive(Debug, Clone, Default)]
struct Recent {
    /// The latest last.
    readings: Vec<(f32, Instant)>,
}

impl Recent {
    fn tell(&mut self, value: f32, at: Instant) {
        self.readings.push((value, at));
        self.readings
            .retain(|&(_, taken)| at.millis_since(taken) <= RECENT_MS);
    }

    fn now(&self, now: Instant) -> Option<f32> {
        self.readings
            .last()
            .filter(|(value, at)| now.millis_since(*at) <= LIFETIME_MS && value.is_finite())
            .map(|&(value, _)| value)
    }

    /// Change from the highest and from the lowest in the last seconds; none if it is not
    /// known any more.
    fn change(&self, now: Instant) -> (f32, f32) {
        let Some(latest) = self.now(now) else {
            return (0.0, 0.0);
        };
        self.readings
            .iter()
            .fold((0.0, 0.0), |(down, up), &(value, _)| {
                let change = latest - value;
                (change.min(down), change.max(up))
            })
    }
}

/// What is known of the rider's legs.
#[derive(Debug, Clone, Default)]
pub struct Legs {
    turning: Recent,
    power: Option<(Watts, Instant)>,
}

impl Legs {
    /// The cadence that counts.
    pub fn turn(&mut self, rpm: Rpm, at: Instant) {
        self.turning.tell(rpm.0, at);
    }

    /// The power that counts, whichever meter it is from.
    pub fn push(&mut self, watts: Watts, at: Instant) {
        self.power = Some((watts, at));
    }

    /// The cadence, if it is known.
    #[must_use]
    pub fn cadence(&self, now: Instant) -> Option<Rpm> {
        self.turning.now(now).map(Rpm)
    }

    /// The power, if it is known.
    #[must_use]
    pub fn power(&self, now: Instant) -> Option<Watts> {
        self.power
            .filter(|(_, at)| now.millis_since(*at) <= LIFETIME_MS)
            .map(|(watts, _)| watts)
    }

    /// Whether they rest. A sensor may go on telling the last cadence for some seconds; the
    /// power is 0 by then.
    #[must_use]
    pub fn are_resting(&self, now: Instant) -> bool {
        self.power(now).is_some_and(|watts| watts.0 <= 0)
            || self.cadence(now).is_some_and(|rpm| rpm.0 <= 0.0)
    }

    /// Whether they slow down.
    #[must_use]
    pub fn are_slowing(&self, now: Instant) -> bool {
        self.turning.change(now).0 <= -LEGS_SLOWING
    }

    /// Whether they speed up.
    #[must_use]
    pub fn are_speeding_up(&self, now: Instant) -> bool {
        self.turning.change(now).1 >= LEGS_SLOWING
    }
}

/// What is known of the trainer's wheel.
#[derive(Debug, Clone, Default)]
pub struct Wheel {
    told: Recent,
    held: Recent,
}

impl Wheel {
    /// The speed that the trainer tells.
    pub fn turn(&mut self, speed: MetresPerSecond, at: Instant) {
        self.told.tell(speed.0, at);
    }

    /// The speed the trainer told, if that is not long ago.
    #[must_use]
    pub fn told(&self, now: Instant) -> Option<f64> {
        self.told.now(now).map(f64::from)
    }

    /// The speed to work with: the one told, and not less than it must be by the rider's power
    /// and the road that the trainer has, `held`. Whether a trainer tells a wrong speed cannot
    /// be seen from the speed: a steady one is steady, too. But one that is 0, or too low for
    /// the power that goes into the wheel, would make every force look cheap. What was held a
    /// moment ago counts, for the wheel is heavy. None if there is neither.
    pub fn speed(&mut self, held: Option<f64>, now: Instant) -> Option<f64> {
        if let Some(held) = held {
            self.held.tell(held as f32, now);
        }
        let held = self.held.now(now).map(|_| {
            let speeds = self.held.readings.iter().map(|&(speed, _)| speed);
            f64::from(speeds.fold(0.0, f32::max))
        });
        match (self.told(now), held) {
            (Some(told), Some(held)) => Some(told.max(held)),
            (told, held) => told.or(held),
        }
    }

    /// Whether it slows down; none if the trainer does not tell.
    #[must_use]
    pub fn is_slowing(&self, now: Instant) -> Option<bool> {
        self.told.now(now)?;
        Some(self.told.change(now).0 <= -WHEEL_SLOWING)
    }
}

/// Faster than this no wheel is taken to turn, in m/s.
const FASTEST: f64 = 25.0;

/// The speed at which this force, one that grows with it, takes so many watts.
#[must_use]
pub fn speed_held(power: Watts, force: impl Fn(f64) -> f64) -> f64 {
    let (mut low, mut high) = (0.0, FASTEST);
    // To a millimetre a second.
    for _ in 0..15 {
        let middle = f64::midpoint(low, high);
        if force(middle) * middle > power.as_f64() {
            high = middle;
        } else {
            low = middle;
        }
    }
    low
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
    /// How much that is; none as long as nothing was.
    #[must_use]
    pub fn given(&self) -> Option<f64> {
        self.given
    }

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
    fn legs_rest_when_the_power_or_the_cadence_says_so_first() {
        let mut legs = Legs::default();
        legs.turn(Rpm(85.0), Instant(0));
        assert!(!legs.are_resting(Instant(500)));
        legs.push(Watts(180), Instant(500));
        assert!(!legs.are_resting(Instant(500)));
        // The cadence is still told.
        legs.push(Watts(0), Instant(1000));
        legs.turn(Rpm(85.0), Instant(1000));
        assert!(legs.are_resting(Instant(1000)));
        // A meter that has fallen silent says nothing.
        legs.turn(Rpm(85.0), Instant(5500));
        assert!(!legs.are_resting(Instant(5500)));
        legs.push(Watts(120), Instant(6000));
        legs.turn(Rpm(0.0), Instant(6000));
        assert!(legs.are_resting(Instant(6000)));
    }

    #[test]
    fn a_wheel_is_not_slower_than_its_road_and_the_power_make_it() {
        // 200 W against 10 N and the wind.
        let held = speed_held(Watts(200), |speed| 10.0 + 0.1 * speed * speed);
        assert!(
            (held * (10.0 + 0.1 * held * held) - 200.0).abs() < 1.0,
            "{held}"
        );
        assert!(speed_held(Watts(200), |_| 0.0) > FASTEST * 0.99);

        let mut wheel = Wheel::default();
        assert_eq!(wheel.speed(None, Instant(0)), None);
        assert!(
            wheel
                .speed(Some(9.0), Instant(0))
                .is_some_and(|speed| speed > 8.9)
        );
        // It says 0, or stands at too little.
        wheel.turn(MetresPerSecond(0.0), Instant(500));
        assert!(
            wheel
                .speed(Some(9.0), Instant(500))
                .is_some_and(|speed| speed > 8.9)
        );
        // Heavier now: it does not stop at once.
        assert!(
            wheel
                .speed(Some(6.0), Instant(1000))
                .is_some_and(|speed| speed > 8.9)
        );
        assert!(
            wheel
                .speed(Some(6.0), Instant(4000))
                .is_some_and(|speed| speed < 6.1)
        );
        wheel.turn(MetresPerSecond(12.0), Instant(4000));
        assert!(
            wheel
                .speed(Some(6.0), Instant(4500))
                .is_some_and(|speed| speed > 11.9)
        );
        // What was told long ago is not known any more.
        assert!(
            wheel
                .speed(Some(6.0), Instant(8500))
                .is_some_and(|speed| speed < 6.1)
        );
        assert_eq!(wheel.speed(None, Instant(20_000)), None);
    }

    #[test]
    fn a_wheel_slows_down_by_its_own_speed() {
        let mut wheel = Wheel::default();
        assert_eq!(wheel.is_slowing(Instant(0)), None);
        for (second, speed) in [(0, 11.0), (1, 10.9), (2, 10.8)] {
            wheel.turn(MetresPerSecond(speed), Instant(second * 1000));
        }
        assert_eq!(wheel.is_slowing(Instant(2000)), Some(false));
        wheel.turn(MetresPerSecond(10.4), Instant(3000));
        assert_eq!(wheel.is_slowing(Instant(3000)), Some(true));
        assert_eq!(wheel.is_slowing(Instant(8000)), None);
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
