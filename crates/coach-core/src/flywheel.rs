//! What the flywheel of a trainer weighs, learned from how its wheel answers the legs.
//!
//! Nobody tells it: not the trainer, and not the rider, who does not know it either. But a wheel that
//! gains speed has taken its energy from somewhere, and only the legs give any: a brake takes, and never
//! pushes. So a wheel that went from `v` to `w` while he gave `E` joules weighs no more than
//!
//! ```text
//! m (w² − v²) / 2 ≤ E        m ≤ 2 E / (w² − v²)
//! ```
//!
//! felt as a mass at the speed of the wheel. That is a bound and no estimate, and what makes it worth
//! having is what it does *not* need: not how much the brake takes, which may be out of tune by a third, not
//! the real gear, which may not be learned yet, and not what the trainer was told, which it may have lost.
//! Where the brake takes little, as when he pushes again after a rest, it is close: on simulated trainers
//! 1.2 times the true mass on the usual ones, up to 2.5 times on a wheel so light that it gains all of its speed
//! between two readings.
//!
//! Four things can be wrong with it, and each is looked after or harmless:
//!
//! - *The two sensors are apart.* The speed may be told up to [`LATE_MS`] late, and the power up to
//!   [`EARLY_MS`]: what counts is the most that he gave in any stretch of the same length in between.
//! - *The meter is behind while he begins*: pedals that measure whole turns say 0 W until the first one has ended.
//!   While a wheel gains speed and nobody is said to push it, what he gives is not known.
//! - *A reading is wrong*, a zero in the middle of a ride or a peak. What the ride does not believe is not told
//!   here ([`crate::rise::Wheel::stands_the_test`]), and a single one does not count: a gain goes from the higher
//!   of two readings to the lower of two.
//! - *The meter shows too little, or the trainer tells too much speed.* Then the wheel seems lighter than it
//!   is. That costs time and is no blow, for what is made of a light wheel is a load that comes later.
//!
//! The other way round, a meter that shows too much or a speed told too low, it seems heavier. Then it is
//! taken for what it was taken for before anything was learned: **what is learned can only make a wheel
//! lighter than that** ([`Flywheel::lighter`]).
//!
//! A trainer that tells no speed, or one that stands still, teaches nothing.
//!
//! # What earlier rides have shown
//!
//! On the lightest wheels a ride often shows nothing, or only late. So what the last rides on the same trainer have
//! shown counts from the first second on ([`TrainerFigures::shown_flywheel`]). It is kept apart from what this ride
//! shows, for it may be of another wheel: a trainer whose setting was changed, a sensor that was off that day.
//!
//! - *The wheel is lighter than remembered*: until this ride shows less an order asks for less than with nothing
//!   remembered, only not for as much less as it could. From then on it is as if nothing were.
//! - *It is heavier than remembered*: then every load comes later than it need, for the whole ride. The ride cannot find
//!   out: what it shows is at most so much, and a heavy wheel and a start against a strong brake look alike. Only what the
//!   brake really takes would tell them apart, and that is what must not be relied on here.
//!
//! In both cases an order is held to the one that there would be in that moment with this ride's own knowledge alone
//! (`gears/mod.rs`): a wrong memory makes none larger. What is remembered is the least of what the last
//! [`REMEMBERED_RIDES`] rides that showed anything have shown: a wrong one is forgotten after as many rides. That
//! is why a ride also tells of a wheel that is *not* light.

use crate::trainer::{LIGHTEST_FLYWHEEL, TrainerFigures};
use crate::units::{Instant, MetresPerSecond, Watts};

/// A trainer may tell its speed so late, in milliseconds.
const LATE_MS: i64 = 2000;
/// And a power meter its power: it is an average over a second or a turn.
const EARLY_MS: i64 = 1000;
/// In such steps the one is moved against the other.
const SHIFT_MS: usize = 250;
/// The longest stretch that is looked at. In a longer one the brake takes most of what he gives.
const STRETCH_MS: u64 = 8000;
/// So much is kept: a stretch, and as much around it as the sensors may be apart.
const KEPT_MS: u64 = 12_000;
/// Longest time between two readings, or two calls, that belong together.
const GAP_MS: u64 = 2500;
/// A told speed may be off by so many m/s.
const OFF: f64 = 0.1;
/// Least gain that is worth looking at, in joules for each kg: from a standstill to 4 m/s.
const LEAST_GAIN: f64 = 8.0;
/// So many times as light as the bound the wheel may be in truth. On simulated wheels it was 1.2 times after the
/// first rests, and up to 2.5 times in the first seconds of a ride.
const LOOSE: f64 = 2.0;

/// So many rides back it is looked what a trainer's flywheel has shown. More would find the best start of more rides,
/// and keep a wrong one longer: it costs time for so many rides.
pub const REMEMBERED_RIDES: usize = 5;

/// Whether a ride can have shown that a flywheel weighs so many kg at most. No ride tells of less than half of the lightest
/// that one is thought to be: a line in a journal that does is damaged.
#[must_use]
pub fn can_be_shown(most: f64) -> bool {
    most.is_finite() && most >= LIGHTEST_FLYWHEEL / LOOSE
}

/// The most that a flywheel can weigh, in kg, by what each of the last rides on it has shown, the latest first. Rides
/// that have shown nothing are not in it: they say nothing, and neither does what no wheel can weigh.
#[must_use]
pub fn remembered(shown: impl IntoIterator<Item = f64>) -> Option<f64> {
    let shown = shown.into_iter().filter(|most| can_be_shown(*most));
    shown.take(REMEMBERED_RIDES).min_by(f64::total_cmp)
}

/// The flywheel of one trainer, during one ride.
#[derive(Debug, Clone)]
pub struct Flywheel {
    /// What it is taken for as long as nothing speaks against it, in kg.
    assumed: f64,
    /// Lighter than this none is: it was not his legs that drove such a wheel.
    impossible: f64,
    /// The last speeds told, in m/s, the latest last.
    told: Vec<(f64, Instant)>,
    /// What he can have given by then, in joules, since somewhere before.
    given: Vec<(f64, Instant)>,
    /// The watts of the last call.
    gives: f64,
    /// The most that it can weigh, by the best stretch of this ride so far.
    most: Option<f64>,
    /// The same by earlier rides.
    remembered: Option<f64>,
}

impl Flywheel {
    /// That of such a trainer, of which this ride has shown nothing yet.
    #[must_use]
    pub fn new(trainer: &TrainerFigures) -> Self {
        Self {
            assumed: trainer.flywheel,
            impossible: trainer.lightest_flywheel / LOOSE,
            remembered: trainer.shown_flywheel,
            told: Vec::new(),
            given: Vec::new(),
            gives: 0.0,
            most: None,
        }
    }

    /// One that has shown to weigh so much at most.
    #[cfg(test)]
    pub(crate) fn shown(trainer: &TrainerFigures, most: f64) -> Self {
        Self {
            most: Some(most),
            ..Self::new(trainer)
        }
    }

    /// With this in memory in place of what there was.
    #[cfg(test)]
    pub(crate) fn remember(&mut self, most: Option<f64>) {
        self.remembered = most;
    }

    /// The most that it can weigh, in kg, by what it has shown in this ride; none if it has shown nothing.
    #[must_use]
    pub fn at_most(&self) -> Option<f64> {
        self.most
    }

    /// The least that it is to be taken for, in kg, if it has shown in this ride that it is lighter than the usual one.
    /// None as long as the usual figure can be true, and then nothing is to be done that is not done for the trainer that was
    /// measured.
    ///
    /// **It is good for one thing: how fast the wheel can be until the next order**, so that this one asks for less. It is
    /// a bound from one side, so nothing may be made of it that could make an order larger. Twice something was: that a
    /// light wheel stands sooner, so that its zeros are true. Then the load was there with the first turns after a stop,
    /// and how fast those are nobody knows.
    #[must_use]
    pub fn lighter(&self) -> Option<f64> {
        self.lighter_by(self.most)
    }

    /// The same by earlier rides, whatever this one has shown. **Whoever makes something of it holds it to what he would
    /// make of [`Flywheel::lighter`]**: it may be of another wheel.
    #[must_use]
    pub fn lighter_as_remembered(&self) -> Option<f64> {
        self.lighter_by(self.remembered.filter(|most| *most >= self.impossible))
    }

    fn lighter_by(&self, most: Option<f64>) -> Option<f64> {
        let most = most.filter(|most| *most < self.assumed);
        most.map(|most| most / LOOSE)
    }

    /// The speed that the trainer tells of its wheel, if that is believed.
    pub fn turn(&mut self, speed: MetresPerSecond, at: Instant) {
        if is_gap(&self.told, at) {
            self.told.clear();
        }
        self.told.push((speed.0.into(), at));
        forget(&mut self.told, at);
    }

    /// The power that he gives now; none if nobody knows. Since the last call he has given no more than the
    /// higher of the two: a meter may tell the average of a second or that of a moment, and he may have stopped
    /// in between.
    pub fn push(&mut self, power: Option<Watts>, now: Instant) {
        let power = power.filter(|power| power.0 > 0 || !self.gains());
        if power.is_none() || is_gap(&self.given, now) {
            self.given.clear();
        }
        let Some(power) = power else {
            return;
        };
        let gave = core::mem::replace(&mut self.gives, power.as_f64().max(0.0));
        let given = self.given.last().map_or(0.0, |&(before, at)| {
            before + self.gives.max(gave) * now.millis_since(at) as f64 / 1000.0
        });
        self.given.push((given, now));
        forget(&mut self.given, now);
        self.learn(now);
    }

    /// Whether the last speed told is surely higher than the one before. No wheel is faster for nothing: if he is
    /// not said to give anything his meter is behind, as pedals are that measure whole turns and say 0 W until
    /// the first one has ended.
    fn gains(&self) -> bool {
        let last = self.told.last_chunk::<2>();
        last.is_some_and(|[(before, _), (speed, _)]| speed - before > 2.0 * OFF)
    }

    /// Looks at the last speed for which it is known what he gave until a moment after it.
    fn learn(&mut self, now: Instant) {
        let [earlier @ .., (to, until), (after, _)] = self.told.as_slice() else {
            return;
        };
        if now.millis_since(*until) < EARLY_MS as u64 {
            return;
        }
        let to = to.min(*after);
        let known_since = self.given.first().map_or(now, |(_, at)| *at);
        let stretches = earlier.windows(2).filter_map(|two| {
            let (from, since) = (two[0].0.max(two[1].0), two[1].1);
            let is_near = until.millis_since(since) <= STRETCH_MS
                && known_since.millis_since(since) <= EARLY_MS as u64;
            let gained = (to.powi(2) - from.powi(2)) / 2.0 - OFF * (to + from);
            (is_near && gained >= LEAST_GAIN).then(|| self.gave(since, *until) / gained)
        });
        self.most = stretches
            .chain(self.most)
            .filter(|most| *most >= self.impossible)
            .min_by(f64::total_cmp);
    }

    /// The most that he can have given to the wheel between two speeds, in joules, however far the two
    /// sensors are apart.
    fn gave(&self, since: Instant, until: Instant) -> f64 {
        let shifts = (-LATE_MS..=EARLY_MS).step_by(SHIFT_MS);
        let gave = shifts.map(|shift| {
            self.given_by(until.0 as i64 + shift) - self.given_by(since.0 as i64 + shift)
        });
        gave.fold(0.0, f64::max)
    }

    /// What he had given by that moment. Of the time before anything was known of it he is taken to have given
    /// as much as he ever did since: too much makes the wheel seem heavier, which is what it is taken for
    /// anyway.
    fn given_by(&self, millis: i64) -> f64 {
        let at = |(given, at): &(f64, Instant)| (*given, at.0 as i64);
        let rate = |two: &[(f64, Instant)]| {
            let ((before, since), (given, until)) = (at(&two[0]), at(&two[1]));
            (given - before) / (until - since).max(1) as f64
        };
        let Some((first, begins)) = self.given.first().map(at) else {
            return 0.0;
        };
        if millis <= begins {
            let most = self.given.windows(2).map(rate).fold(0.0, f64::max);
            return first - most * (begins - millis) as f64;
        }
        let within = self.given.windows(2).find(|two| at(&two[1]).1 >= millis);
        let last = self.given.last().map_or(first, |(given, _)| *given);
        within.map_or(last, |two| {
            let (before, since) = at(&two[0]);
            before + rate(two) * (millis - since) as f64
        })
    }
}

fn is_gap(known: &[(f64, Instant)], now: Instant) -> bool {
    let last = known.last();
    last.is_some_and(|(_, at)| now.millis_since(*at) > GAP_MS)
}

fn forget(known: &mut Vec<(f64, Instant)>, now: Instant) {
    known.retain(|(_, at)| now.millis_since(*at) <= KEPT_MS);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What is learned from these readings, one a second: his watts, and the speed that is told, if one is.
    fn learned(ride: &[(i16, Option<f64>)]) -> Flywheel {
        let mut flywheel = Flywheel::new(&TrainerFigures::default());
        for (second, &(watts, speed)) in (1..).zip(ride) {
            let at = Instant(second * 1000);
            if let Some(speed) = speed {
                flywheel.turn(MetresPerSecond(speed as f32), at);
            }
            flywheel.push(Some(Watts(watts)), at);
        }
        flywheel
    }

    /// He stands for three seconds and then gives 200 W to a wheel of so many kg, with a brake that takes
    /// so many newtons.
    fn sets_off(mass: f64, brake: f64, seconds: u32) -> Vec<(i16, Option<f64>)> {
        let mut speed: f64 = 0.0;
        let rest = (0..3).map(|_| (0, Some(0.0)));
        let rides = (0..seconds).map(|_| {
            for _ in 0..100 {
                speed += (200.0 / speed.max(1.0) - brake) / mass * 0.01;
            }
            (200, Some(speed))
        });
        rest.chain(rides.collect::<Vec<_>>()).collect()
    }

    /// The wheel weighs no more than what was put into it allows, and it is close on any that was slower than
    /// the readings.
    #[test]
    fn what_he_gives_says_what_the_wheel_weighs_at_most() {
        for (mass, most) in [(5.0, 14.0), (10.0, 14.0), (20.0, 28.0), (40.0, 55.0)] {
            for brake in [0.0, 6.0, 12.0] {
                let flywheel = learned(&sets_off(mass, brake, 8));
                let found = flywheel.at_most().unwrap_or(f64::NAN);
                let of = format!("{mass} kg, {brake} N: {found}");
                assert!((mass..most).contains(&found), "{of}");
                assert_eq!(flywheel.lighter(), Some(found / LOOSE), "{of}");
            }
        }
    }

    /// Pedals say 0 W in his first turn while the wheel is told to move, so what he gave counts from the next order on.
    /// The gain began a second before that, and the orders come a moment after the readings: a second and a tenth.
    /// Nothing of it counts then, and the next gain may be minutes away. A wheel of 5 kg.
    #[test]
    #[ignore = "open (issue 91): it shows nothing as soon as an order comes a moment after its readings"]
    fn a_start_teaches_whenever_the_orders_come_after_the_readings() {
        for after in [0, 50, 100, 300] {
            let mut flywheel = Flywheel::new(&TrainerFigures::default());
            let starts = [(0.0, 0), (0.0, 0), (1.3, 0), (7.95, 180), (7.7, 37)];
            for (second, (speed, watts)) in (1..).zip(starts) {
                flywheel.turn(MetresPerSecond(speed), Instant(second * 1000));
                flywheel.push(Some(Watts(watts)), Instant(second * 1000 + after));
            }
            let found = flywheel.at_most();
            assert!(
                found.is_some_and(|most| (5.0..9.0).contains(&most)),
                "{after} ms: {found:?}"
            );
        }
    }

    /// One that weighs as much as the usual one, or more, stays the usual one: nothing is done that was not
    /// done before.
    #[test]
    fn a_wheel_that_is_not_lighter_is_the_usual_one() {
        for mass in [62.0, 90.0, 150.0] {
            let flywheel = learned(&sets_off(mass, 6.0, 30));
            assert!(flywheel.at_most().is_some_and(|most| most > mass), "{mass}");
            assert_eq!(flywheel.lighter(), None, "{mass}");
        }
    }

    /// The trainer tells its speed one or two seconds late, or the meter its power one: it is no lighter for
    /// that than it is.
    #[test]
    fn two_sensors_that_are_apart_make_no_wheel_lighter() {
        for (speeds_late, powers_late) in [(1, 0), (2, 0), (0, 1)] {
            for mass in [5.0, 10.0, 20.0, 62.0] {
                let ride = sets_off(mass, 6.0, 20);
                let speeds = core::iter::repeat_n(Some(0.0), speeds_late);
                let speeds = speeds.chain(ride.iter().map(|now| now.1));
                let powers = core::iter::repeat_n(0, powers_late);
                let powers = powers.chain(ride.iter().map(|now| now.0));
                let told: Vec<_> = powers.zip(speeds).collect();
                let found = learned(&told).at_most().unwrap_or(f64::NAN);
                let of = format!("{mass} kg, {speeds_late} and {powers_late} s late: {found}");
                assert!(found >= mass && found < 3.0 * mass, "{of}");
            }
        }
    }

    /// Nobody pushes, or the wheel does not go faster: a wheel that stands, one that runs out, one at an even
    /// speed, a trainer that says the same whatever it does, and one that says nothing.
    #[test]
    fn nothing_is_learned_where_no_speed_is_gained() {
        let runs_out = (0..30).map(|second| (0, Some((12.0 - f64::from(second)).max(0.0))));
        let rides: [Vec<(i16, Option<f64>)>; 5] = [
            vec![(0, Some(0.0)); 30],
            runs_out.collect(),
            vec![(200, Some(9.0)); 30],
            vec![(400, Some(0.0)); 30],
            vec![(200, None); 30],
        ];
        for ride in rides {
            let flywheel = learned(&ride);
            assert_eq!(flywheel.at_most(), None, "{ride:?}");
        }
        // Something else has set the wheel off: another person, or a trainer that drives it down a hill.
        for watts in [0, 3] {
            let driven = (0..10).map(|second| (watts, Some(f64::from(second))));
            assert_eq!(learned(&driven.collect::<Vec<_>>()).at_most(), None);
        }
    }

    /// One reading that is wrong makes nothing of a wheel of 62 kg that goes at an even speed.
    #[test]
    fn one_wrong_speed_teaches_nothing() {
        for wrong in [0.0, 3.0, 14.0, 25.0] {
            let mut ride = vec![(200, Some(9.0)); 30];
            ride[15] = (200, Some(wrong));
            assert_eq!(learned(&ride).at_most(), None, "{wrong} m/s");
        }
    }

    /// Where nobody knew what he gave he is taken to have given as much as ever, which makes the wheel no
    /// lighter. A stretch with a hole in the speeds does not count.
    #[test]
    fn what_is_not_known_teaches_nothing() {
        let ride = sets_off(10.0, 6.0, 5);
        let known = learned(&ride).at_most();
        let mut silent = Flywheel::new(&TrainerFigures::default());
        for (second, &(watts, speed)) in (1..).zip(&ride) {
            let at = Instant(second * 1000);
            silent.turn(MetresPerSecond(speed.unwrap_or(0.0) as f32), at);
            silent.push((second % 3 != 2).then_some(Watts(watts)), at);
        }
        assert!(silent.at_most() > known, "{silent:?}");
        let mut hole = ride;
        for now in &mut hole[2..6] {
            now.1 = None;
        }
        assert_eq!(learned(&hole).at_most(), None);
    }

    /// A meter that tells the power of the moment says little when he has just stopped, though he gave as much as
    /// ever until then: that second counts with what he gave before.
    #[test]
    fn a_last_second_that_seems_soft_makes_no_wheel_lighter() {
        for mass in [20.0, 62.0] {
            for soft in 5..12 {
                let mut ride = sets_off(mass, 0.0, 12);
                // The wheel stays as fast as it is.
                let stays = ride[soft].1;
                ride[soft].0 = 10;
                for now in &mut ride[soft + 1..] {
                    *now = (10, stays);
                }
                let found = learned(&ride).at_most();
                let of = format!("{mass} kg, second {soft}: {found:?}");
                assert!(found.is_none_or(|most| most >= mass), "{of}");
            }
        }
    }

    /// Pedals that measure whole turns say 0 W until the first one has ended, and he has given a second or three by
    /// then. A wheel of 62 kg is no lighter for that, and a light one is found out all the same.
    #[test]
    fn a_first_turn_that_nobody_told_of_makes_no_wheel_lighter() {
        for mass in [10.0, 20.0, 62.0, 150.0] {
            for late in 1..=3 {
                let mut ride = sets_off(mass, 6.0, 20);
                for now in &mut ride[3..3 + late] {
                    now.0 = 0;
                }
                // He rests and goes on.
                let again = ride.clone();
                ride.extend(vec![(0, Some(0.0)); 4]);
                ride.extend(again);
                let found = learned(&ride).at_most();
                let of = format!("{mass} kg, {late} s: {found:?}");
                assert!(found.is_none_or(|most| most >= mass), "{of}");
                assert!(
                    mass > 20.0 || late > 1 || found.is_some_and(|most| most < 2.5 * mass),
                    "{of}"
                );
            }
        }
    }

    /// A meter that shows half of what he gives makes the wheel seem half as heavy, which only means a later
    /// load; one that shows twice as much makes it no heavier than it was taken for.
    #[test]
    fn a_wrong_meter_is_on_the_side_of_a_lighter_wheel() {
        let shows = |times: f64| {
            let ride = sets_off(62.0, 6.0, 20);
            let shown = ride.iter().map(|now| {
                let watts = Watts::rounded(times * f64::from(now.0));
                (watts.0, now.1)
            });
            learned(&shown.collect::<Vec<_>>())
        };
        let lighter = shows(0.5).lighter();
        assert!(
            lighter.is_some_and(|kg| (15.0..25.0).contains(&kg)),
            "{lighter:?}"
        );
        assert_eq!(shows(2.0).lighter(), None);
    }

    /// What the last rides have shown counts, the least of them: one that was wrong is forgotten after as many that were
    /// not, whichever way it was wrong.
    #[test]
    fn the_least_of_the_last_rides_is_remembered() {
        assert_eq!(remembered([]), None);
        assert_eq!(remembered([12.0, 9.0, 30.0]), Some(9.0));
        assert_eq!(remembered([80.0, 75.0, 90.0, 77.0, 9.0]), Some(9.0));
        assert_eq!(remembered([88.0, 80.0, 75.0, 90.0, 77.0, 9.0]), Some(75.0));
    }

    /// What no wheel can weigh is no bound but a damaged line: it is not the least, nor one of the five.
    #[test]
    fn what_no_wheel_can_weigh_is_not_remembered() {
        for damaged in [0.0, -3.0, 2.4, f64::NAN, f64::NEG_INFINITY, f64::INFINITY] {
            let shown = [12.0, damaged, 80.0, 75.0, 90.0, 11.0, 9.0];
            assert_eq!(remembered(shown), Some(11.0), "{damaged}");
            assert_eq!(remembered([damaged]), None, "{damaged}");
        }
        // The least that a ride can show is one.
        assert_eq!(remembered([80.0, 2.5]), Some(2.5));
    }

    /// What was learned stays when nothing new is.
    #[test]
    fn a_later_stretch_only_ever_adds() {
        let mut ride = sets_off(10.0, 0.0, 6);
        let first = learned(&ride).at_most();
        ride.extend(vec![(150, Some(9.0)); 60]);
        assert_eq!(learned(&ride).at_most(), first);
        assert!(first.is_some());
    }
}
