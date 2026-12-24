//! How fast a load may rise against the legs. One rule, for a road in virtual gears and for
//! the wind with real ones.
//!
//! What the legs meet is a power: so many watts at once, so many more a second, nothing while
//! they slow down or rest. A trainer makes forces, and a force is worth its power at the speed
//! of the trainer's wheel, whoever or whatever turns it.
//!
//! | | Virtual gears | Real gears |
//! |---|---|---|
//! | The speed | The cadence tells it as long as the cranks drive the wheel, whose one gear is known. Else as with real gears | What the trainer tells of its wheel, or what the rider's power and the trainer's road have made of it, if that is more ([`Wheel`]) |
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

/// Mass of the flywheel of a KICKR CORE 2 with a Zwift Cog while it simulates a road, as felt
/// at the speed of its wheel, in kg: fitted to the first two rides with gears (2026-12-24; 56 to
/// 69 kg), where ERG mode had shown 24 to 27.
pub const FLYWHEEL: f64 = 62.0;
/// The least force of a trainer's brake, in newtons, whatever road it has: a KICKR CORE 2 told
/// a road without any resistance took 90 to 110 W at 90 to 96 rpm.
const LEAST_FORCE: f64 = 8.0;
/// Faster than this no wheel is taken to turn, in m/s.
const FASTEST: f64 = 25.0;
/// In such steps it is reckoned on, in seconds.
const STEP: f64 = 0.1;

/// Between which speeds a wheel is that is reckoned on from its energy, in m/s. What it had
/// before that is not known: it may have stood, or have been as fast as the power holds it. The
/// longer it is reckoned on, the less that matters, and the two come together.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Reckoned {
    /// It is at least this fast.
    pub least: f64,
    /// And at most this.
    pub most: f64,
}

/// What is known of the trainer's wheel: what the trainer tells, and what follows from the
/// energy that goes in and out.
///
/// Whether a trainer tells a wrong speed cannot be seen from the speed: a steady one is steady,
/// too. But the rider's power goes into the wheel, the road that the trainer has takes it out
/// again, and what is left over speeds the wheel up, no faster than its mass allows. A wheel
/// that is reckoned on like that needs nobody to tell its speed. When the rider pushes harder it
/// gains speed as the real one does, and not at once what he would come to in the end.
///
/// It is as good as what goes into it: the mass of the flywheel is that of one trainer, and the
/// trainer's brake may be off by some percent.
#[derive(Debug, Clone)]
pub struct Wheel {
    told: Recent,
    flywheel: f64,
    /// As it is reckoned to be, and when.
    reckoned: Option<(Reckoned, Instant)>,
}

impl Wheel {
    /// One with a flywheel of this mass, as felt at its speed.
    #[must_use]
    pub fn new(flywheel: f64) -> Self {
        Self {
            told: Recent::default(),
            flywheel: flywheel.max(1.0),
            reckoned: None,
        }
    }

    /// The speed that the trainer tells.
    pub fn turn(&mut self, speed: MetresPerSecond, at: Instant) {
        self.told.tell(speed.0, at);
    }

    /// Goes on to this moment with the rider's power, none if it is not known, against the
    /// force that the trainer's road makes at a speed. A road may go down, but a trainer does
    /// not push.
    pub fn roll(&mut self, power: Option<Watts>, road: impl Fn(f64) -> f64, now: Instant) {
        let Some(power) = power else {
            self.reckoned = None;
            return;
        };
        let power = power.as_f64().max(0.0);
        let force = |speed: f64| road(speed).max(LEAST_FORCE);
        let before = self
            .reckoned
            .filter(|(_, at)| now.millis_since(*at) <= LIFETIME_MS);
        let begin = || Reckoned {
            least: 0.0,
            most: speed_in_the_end(power, force),
        };
        let (mut wheel, at) = before.unwrap_or_else(|| (begin(), now));
        let passed = now.millis_since(at) as f64 / 1000.0;
        let steps = (passed / STEP).ceil();
        for _ in 0..steps as u32 {
            for speed in [&mut wheel.least, &mut wheel.most] {
                let gain = (power / speed.max(1.0) - force(*speed)) / self.flywheel;
                *speed = (*speed + gain * passed / steps).clamp(0.0, FASTEST);
            }
        }
        self.reckoned = Some((wheel, now));
    }

    /// The speed the trainer told, if that is not long ago.
    #[must_use]
    pub fn told(&self, now: Instant) -> Option<f64> {
        self.told.now(now).map(f64::from)
    }

    /// As it is reckoned to be, if the power is known.
    #[must_use]
    pub fn reckoned(&self) -> Option<Reckoned> {
        self.reckoned.map(|(wheel, _)| wheel)
    }

    /// The speed to work with: the one told, or the most that it is reckoned to have if that is
    /// more. One that is too low would make every force look cheap. None if there is neither.
    #[must_use]
    pub fn speed(&self, now: Instant) -> Option<f64> {
        match (self.told(now), self.reckoned()) {
            (Some(told), Some(reckoned)) => Some(told.max(reckoned.most)),
            (told, reckoned) => told.or(reckoned.map(|wheel| wheel.most)),
        }
    }

    /// Whether it slows down; none if the trainer does not tell.
    #[must_use]
    pub fn is_slowing(&self, now: Instant) -> Option<bool> {
        self.told.now(now)?;
        Some(self.told.change(now).0 <= -WHEEL_SLOWING)
    }
}

/// The speed at which this force, one that grows with it, takes so many watts.
fn speed_in_the_end(power: f64, force: impl Fn(f64) -> f64) -> f64 {
    let (mut low, mut high) = (0.0, FASTEST);
    // To a millimetre a second.
    for _ in 0..15 {
        let middle = f64::midpoint(low, high);
        if force(middle) * middle > power {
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

    /// 10 N and the wind.
    fn road(speed: f64) -> f64 {
        10.0 + 0.1 * speed * speed
    }

    #[test]
    fn a_wheel_is_reckoned_from_the_energy_that_goes_in_and_out() {
        let power = |speed: f64| Watts::rounded(road(speed) * speed);
        let mut wheel = Wheel::new(60.0);
        assert_eq!(wheel.speed(Instant(0)), None);
        // It begins where the power holds it, and stays there.
        let reckoned = |wheel: &Wheel| wheel.reckoned().map_or(f64::NAN, |wheel| wheel.most);
        let least = |wheel: &Wheel| wheel.reckoned().map_or(f64::NAN, |wheel| wheel.least);
        for second in 0..20 {
            wheel.roll(Some(power(9.0)), road, Instant(second * 1000));
            assert!(
                (reckoned(&wheel) - 9.0).abs() < 0.05,
                "{}",
                reckoned(&wheel)
            );
            // Or it stood, which matters less and less.
            assert!(second > 0 || least(&wheel) < 0.1);
            assert!(second < 19 || least(&wheel) > 7.0, "{}", least(&wheel));
        }
        // 200 W more are 200 J in a second, for a wheel that has 2430: 0.36 m/s, not the 13 m/s
        // that they would come to.
        let more = Watts(power(9.0).0 + 200);
        wheel.roll(Some(more), road, Instant(20_000));
        assert!(
            (reckoned(&wheel) - 9.36).abs() < 0.05,
            "{}",
            reckoned(&wheel)
        );
        // Without power it slows down, and does not stop at once.
        for second in 21..24 {
            wheel.roll(Some(Watts(0)), road, Instant(second * 1000));
        }
        assert!(
            (8.3..8.7).contains(&reckoned(&wheel)),
            "{}",
            reckoned(&wheel)
        );
        // Nobody knows the power any more.
        wheel.roll(None, road, Instant(25_000));
        assert_eq!(wheel.reckoned(), None);
    }

    #[test]
    fn a_descent_does_not_push_the_wheel() {
        let mut wheel = Wheel::new(60.0);
        for second in 0..60 {
            wheel.roll(
                Some(Watts(80)),
                |speed| 0.05 * speed * speed - 40.0,
                Instant(second * 1000),
            );
        }
        // 80 W against the least that a brake takes.
        assert!(
            wheel
                .reckoned()
                .is_some_and(|wheel| (wheel.most - 10.0).abs() < 0.1)
        );
    }

    #[test]
    fn the_larger_of_the_two_speeds_counts() {
        let mut wheel = Wheel::new(60.0);
        let power = Some(Watts::rounded(road(9.0) * 9.0));
        // It tells 0, or stands at too little.
        for (at, told) in [(0, 0.0), (1000, 2.0)] {
            wheel.turn(MetresPerSecond(told), Instant(at));
            wheel.roll(power, road, Instant(at));
            assert!(wheel.speed(Instant(at)).is_some_and(|speed| speed > 8.9));
        }
        wheel.turn(MetresPerSecond(12.0), Instant(2000));
        wheel.roll(power, road, Instant(2000));
        assert!(wheel.speed(Instant(2000)).is_some_and(|speed| speed > 11.9));
        // What was told long ago is not known any more.
        for second in 3..8 {
            wheel.roll(power, road, Instant(second * 1000));
        }
        assert!(wheel.speed(Instant(7000)).is_some_and(|speed| speed < 9.1));
        wheel.roll(None, road, Instant(8000));
        assert_eq!(wheel.speed(Instant(8000)), None);
    }

    #[test]
    fn a_wheel_slows_down_by_its_own_speed() {
        let mut wheel = Wheel::new(FLYWHEEL);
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
