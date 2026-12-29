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
//! # What is measured when
//!
//! Three sensors tell, each at moments of its own and as often as it likes, and none of the moment at which it is
//! heard. So every reading is kept with its own time, and nothing hangs on when an order is worked out or on how many
//! readings there are:
//!
//! - *A speed* is that of the wheel up to [`LATE_MS`] before.
//! - *A power* is a mean: of the time since the reading before, or, of pedals that count whole turns, of the last turn
//!   that has ended. It is told up to a reading after its end. How long a reading is, a second ([`READING_MS`]) or more, the meter
//!   shows by how often it tells, and one is missing when it is nearer to two of these times than to one. How it was spread over that time nobody knows: over a
//!   second it is taken to be even, and as high as the higher of two readings; over a longer turn up to twice the mean may
//!   have been given in a part of it. The first is an approximation, the second a bound for legs that push evenly.
//! - *A cadence* says how long that turn was, and how fast the wheel is at least at that moment.
//!
//! A gain of speed between two moments is held against the most that he can have given between them, wherever in these
//! limits the sensors are. Too much energy makes the wheel seem heavier, a gain that is too large lighter.
//! **Lighter than it is costs time**: a load that comes later. **Heavier is what it was before anything was
//! learned**: what is learned can only make a wheel lighter than the usual one ([`Flywheel::lighter`]). It is no harm of its
//! own, but the good of knowing it is lost.
//!
//! So a stretch teaches only if all that he gave in it has been told:
//!
//! - *Pedals that count whole turns say nothing during the first turn*, and tell of it when it has ended, as they do of every
//!   turn that is longer than the time between two readings. A gain of speed while they say 0 W, or the same turn again,
//!   counts only with the next turn that they tell (`flywheel/given.rs`), and one that he never finished is told to nobody:
//!   it teaches nothing. That a meter counts turns shows when it says 0 W while the wheel gains speed. (Of several turns
//!   between two readings only the last is told. That is taken for what he gave in all of that time, an approximation.)
//! - *What was given while a reading was missing counts for no stretch that spans it.* One that begins or ends within some two
//!   seconds of the gap can hold some of it all the same, if a sensor is late: open, see [`given`].
//! - *A single wrong reading does not count*: a gain is from the most that was told in the second before to the least
//!   in the second after, however many readings that is, and at least two on either side.
//! - *A speed that cannot be true teaches nothing*: one that the wheel cannot have by the energy that went into it, any of a
//!   trainer that was caught telling such speeds ([`crate::rise::Wheel::may_teach`]), and one that is slower than his legs
//!   were at every moment that it can be of. That is not what the ride asks of a speed before it believes it: there a light
//!   wheel that slows down after his first turns is held against the cadence of a reading before.
//! - *The meter shows too little, or the trainer tells too much speed.* Then the wheel seems lighter than it
//!   is, and nothing here can tell. The other way round it seems heavier.
//!
//! A trainer that tells no speed, or one that stands still, teaches nothing.
//!
//! # What earlier rides have shown
//!
//! On the lightest wheels a ride may show nothing, or only late. So what the last rides on the same trainer have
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

mod given;

use crate::rise::HARDEST_GEAR;
use crate::trainer::{LIGHTEST_FLYWHEEL, TrainerFigures};
use crate::units::{Instant, MetresPerSecond, Rpm, Watts};

use given::{Given, Power, Rhythm};

/// A trainer may tell its speed so late, in milliseconds.
const LATE_MS: u64 = 2000;
/// A power is a mean over a second, for power meters tell once a second, and it is told up to as long after that. So there
/// is no saying what was given in less: a shorter stretch counts for one of this length. With a meter that tells more seldom
/// it is longer (`flywheel/given.rs`). And a speed has to last for a second.
const READING_MS: u64 = 1000;
/// In such steps the one is moved against the other.
const SHIFT_MS: u64 = 250;
/// The longest stretch that is looked at. In a longer one the brake takes most of what he gives.
const STRETCH_MS: u64 = 8000;
/// Longest time between two readings that belong together.
const GAP_MS: u64 = 2500;
/// The longest turn of the cranks that is one: when none has ended for so long a cadence is told as 0
/// ([`crate::codec`]), and the first one after a rest counts the rest as well.
const LONGEST_TURN_MS: u64 = 3000;
/// So long it is waited until all that he gave is told: such a turn, and a reading after it.
const WAITS_MS: u64 = LONGEST_TURN_MS + GAP_MS;
/// So much is kept: a stretch, the time by which the speed may be late before it, and the wait after it.
const KEPT_MS: u64 = STRETCH_MS + LATE_MS + WAITS_MS;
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

/// A reading that has a time.
trait Told: Copy {
    fn at(&self) -> Instant;
}

/// A speed that the trainer has told of its wheel, in m/s.
#[derive(Debug, Clone, Copy)]
struct Speed {
    speed: f64,
    /// The energy says that it is about that of the wheel, whatever the legs do.
    is_borne_out: bool,
    at: Instant,
}

/// A cadence: how long a turn of the cranks was, in milliseconds, 0 of legs that rest; and the least speed of a wheel that
/// they turn.
#[derive(Debug, Clone, Copy)]
struct Turn {
    long: u64,
    slowest: f64,
    at: Instant,
}

impl Told for Speed {
    fn at(&self) -> Instant {
        self.at
    }
}
impl Told for Turn {
    fn at(&self) -> Instant {
        self.at
    }
}

/// One more reading, and those before it that it still belongs to.
fn tell<T: Told>(readings: &mut Vec<T>, reading: T) {
    let at = reading.at();
    if readings
        .last()
        .is_some_and(|last| at.millis_since(last.at()) > GAP_MS)
    {
        readings.clear();
    }
    readings.push(reading);
    readings.retain(|one| at.millis_since(one.at()) <= KEPT_MS);
}

/// The flywheel of one trainer, during one ride.
#[derive(Debug, Clone)]
pub struct Flywheel {
    /// What it is taken for as long as nothing speaks against it, in kg.
    assumed: f64,
    /// Lighter than this none is: it was not his legs that drove such a wheel.
    impossible: f64,
    /// The last readings of each sensor, the latest last.
    speeds: Vec<Speed>,
    powers: Vec<Power>,
    turns: Vec<Turn>,
    /// How often the meter tells.
    rhythm: Rhythm,
    /// The meter has said 0 W while the wheel gained speed: it tells of a turn when it has ended.
    counts_turns: bool,
    /// The last speed that has been looked at as the end of a gain.
    learned_until: Option<Instant>,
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
            speeds: Vec::new(),
            powers: Vec::new(),
            turns: Vec::new(),
            rhythm: Rhythm::default(),
            counts_turns: false,
            learned_until: None,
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

    // ---- What is told ----------------------------------------------------------------

    /// The speed that the trainer tells of its wheel, if the wheel can have it; and whether the energy that went into it
    /// says that it is about that.
    pub fn turn(&mut self, speed: MetresPerSecond, is_borne_out: bool, at: Instant) {
        let speed = speed.0.into();
        tell(
            &mut self.speeds,
            Speed {
                speed,
                is_borne_out,
                at,
            },
        );
    }

    /// The cadence, and the least speed of a wheel, in m/s, that is turned with it.
    pub fn pedal(&mut self, cadence: Rpm, slowest: f64, at: Instant) {
        let turns = f64::from(cadence.0);
        let long = if turns > 0.0 {
            ((60_000.0 / turns) as u64).min(LONGEST_TURN_MS)
        } else {
            0
        };
        tell(&mut self.turns, Turn { long, slowest, at });
    }

    /// The power that the meter tells.
    pub fn push(&mut self, power: Watts, at: Instant) {
        let watts = power.as_f64().max(0.0);
        self.rhythm.tells(at);
        tell(&mut self.powers, Power { watts, at });
    }

    // ---- What follows ----------------------------------------------------------------

    /// Looks at every speed as the end of a gain, once, as soon as all is told that he can have given until then. When it is
    /// called makes no difference to what is learned.
    pub fn learn(&mut self) {
        let speeds = self.speeds.iter().copied();
        let speeds: Vec<Speed> = speeds.filter(|told| self.can_be(*told)).collect();
        let lightest = self.impossible;
        let gains = |since: Instant, until: Instant| gains(&speeds, lightest, since, until);
        self.counts_turns |= self.powers.windows(2).any(|two| {
            let is_silent = two.iter().all(|power| power.watts <= 0.0);
            is_silent && gains(two[0].at, two[1].at)
        });
        let given = Given::new(&self.powers, &self.rhythm, |at| self.turn_told(at));
        for (n, end) in speeds.iter().enumerate().skip(1) {
            if self.learned_until.is_some_and(|until| end.at <= until) {
                continue;
            }
            // What is known of his power is so to a second later, and so is what was told of the speed in it.
            let has_lasted = speeds.len() > n + 1;
            let Some(known) = given.known(end.at, gains).filter(|_| has_lasted) else {
                let waits = self.powers.last().map(|last| last.at.millis_since(end.at));
                if waits.is_some_and(|waits| waits > WAITS_MS) {
                    self.learned_until = Some(end.at);
                    continue;
                }
                // Nor is it for the next ones.
                break;
            };
            self.learned_until = Some(end.at);
            let to = after(&speeds, n).fold(end.speed, f64::min);
            let begins = speeds[..n].iter().enumerate().skip(1);
            let stretches = begins.filter_map(|(first, begin)| {
                let from = before(&speeds, first).fold(begin.speed, f64::max);
                let is_near =
                    end.at.millis_since(begin.at) <= STRETCH_MS && known.is_since(begin.at);
                let gained = (to.powi(2) - from.powi(2)) / 2.0 - OFF * (to + from);
                (is_near && gained >= LEAST_GAIN).then(|| known.gave(begin.at, end.at) / gained)
            });
            self.most = stretches
                .chain(self.most)
                .filter(|most| *most >= self.impossible)
                .min_by(f64::total_cmp);
        }
    }

    /// Whether a speed can be true by his legs: it is that of the wheel at some moment up to [`LATE_MS`] before, and with a
    /// freewheel no wheel is slower than legs that turn. How fast they turned at that moment is known from the
    /// readings on both sides of it; where nobody told of them yet it is not, and nothing speaks against the speed.
    fn can_be(&self, told: Speed) -> bool {
        let since = Instant(told.at.0.saturating_sub(LATE_MS));
        let turns = self.turns.as_slice();
        let first = turns.iter().rposition(|turn| turn.at <= since);
        let first = first.filter(|first| since.millis_since(turns[*first].at) <= GAP_MS);
        let last = turns.iter().position(|turn| turn.at >= told.at);
        let is_slower = first.is_some_and(|first| {
            let of_then = &turns[first..=last.unwrap_or(turns.len() - 1)];
            of_then.iter().all(|turn| told.speed < turn.slowest)
        });
        told.is_borne_out || !is_slower
    }

    /// How long the turn was of which the meter tells at that moment, in milliseconds; 0 if it does not count turns, or nobody
    /// knows. The first cadence after a rest counts the rest as well. But in no turn that drives a wheel does it go further
    /// than [`HARDEST_GEAR`], and how far it went the trainer has told.
    fn turn_told(&self, at: Instant) -> u64 {
        let turn = self.turns.iter().rev().find(|turn| turn.at <= at);
        let turn = turn.filter(|turn| self.counts_turns && at.millis_since(turn.at) <= GAP_MS);
        let long = turn.map_or(0, |turn| turn.long);
        let told = self.speeds.iter().rev().skip_while(|told| told.at > at);
        let (mut way, mut since) = (0.0, at);
        for told in told {
            // As fast as it was told last until then.
            let lasted = since.millis_since(told.at) as f64;
            if way + told.speed * lasted / 1000.0 >= HARDEST_GEAR {
                let missing = (HARDEST_GEAR - way) / told.speed * 1000.0;
                return long.min(at.millis_since(since) + missing as u64);
            }
            way += told.speed * lasted / 1000.0;
            since = told.at;
        }
        long
    }
}

/// The speeds that were told in the second before this one, one at least.
fn before(speeds: &[Speed], n: usize) -> impl Iterator<Item = f64> {
    let at = speeds[n].at;
    let earlier = speeds[..n].iter().rev().enumerate();
    let earlier = earlier
        .take_while(move |(more, told)| *more == 0 || at.millis_since(told.at) <= READING_MS);
    earlier.map(|(_, told)| told.speed)
}

/// And in the second after it.
fn after(speeds: &[Speed], n: usize) -> impl Iterator<Item = f64> {
    let at = speeds[n].at;
    let later = speeds[n + 1..].iter().enumerate();
    let later =
        later.take_while(move |(more, told)| *more == 0 || told.at.millis_since(at) <= READING_MS);
    later.map(|(_, told)| told.speed)
}

/// Whether the wheel has surely become faster by a speed that was told after `since` and no later than `until`, and by so
/// much that a mean over a second would say so even of the lightest one: a watt at least. None does for nothing: if he is
/// not said to give anything then, his meter is behind.
fn gains(speeds: &[Speed], lightest: f64, since: Instant, until: Instant) -> bool {
    let told = speeds.iter().enumerate().skip(1);
    let mut told = told.filter(|(_, told)| told.at > since && told.at <= until);
    told.any(|(n, told)| {
        let from = before(speeds, n).fold(f64::INFINITY, f64::min);
        let joules = lightest * (told.speed.powi(2) - from.powi(2)) / 2.0;
        told.speed - from > 2.0 * OFF && joules >= 1.0
    })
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
                flywheel.turn(MetresPerSecond(speed as f32), false, at);
            }
            flywheel.push(Watts(watts), at);
            flywheel.learn();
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

    /// He sets a wheel of 5 kg off, and an order comes a moment after the readings, or most of a second: a clock of its own
    /// decides that when the ride is opened. What is learned is the same.
    #[test]
    fn a_start_teaches_whenever_the_orders_come_after_the_readings() {
        for after in [0, 50, 100, 300, 600, 999] {
            let mut flywheel = Flywheel::new(&TrainerFigures::default());
            let starts = [(0.0, 0), (0.0, 0), (1.3, 0), (7.95, 180), (7.7, 37)];
            for (second, (speed, watts)) in (1..).zip(starts) {
                let at = Instant(second * 1000);
                // An order of just before the readings of this second.
                if after >= 500 {
                    flywheel.learn();
                }
                flywheel.turn(MetresPerSecond(speed), false, at);
                flywheel.push(Watts(watts), at);
                if after < 500 {
                    flywheel.learn();
                }
            }
            flywheel.learn();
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
            silent.turn(MetresPerSecond(speed.unwrap_or(0.0) as f32), false, at);
            if second % 3 != 2 {
                silent.push(Watts(watts), at);
            }
            silent.learn();
        }
        assert!(
            silent.at_most().is_none_or(|most| Some(most) >= known),
            "{silent:?}"
        );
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

    // ---- Sensors at moments of their own ---------------------------------------------

    /// When a sensor tells, in hundredths of a second: every so many, the first time after so many.
    #[derive(Debug, Clone, Copy)]
    struct Tells {
        every: u64,
        first: u64,
    }

    impl Tells {
        fn now(self, tick: u64) -> bool {
            tick >= self.first && (tick - self.first).is_multiple_of(self.every)
        }
    }

    /// He pushes a wheel that stands with so many newtons at most, and so many watts.
    #[derive(Debug, Clone, Copy)]
    struct Rides {
        mass: f64,
        /// Seconds until he begins, for how long he pushes with how many watts, and with how many from then on.
        begins: f64,
        first: (f64, f64),
        then: f64,
        ends: f64,
    }

    /// What is told of that in 20 seconds: a brake of 6 N, 7.5 m a turn; a meter that tells the mean since its last reading, or
    /// of the last turn that has ended in the two seconds before. Learned from after every reading that `asks` picks.
    fn told_of(
        rides: Rides,
        (speeds, powers): (Tells, Tells),
        counts_turns: bool,
        asks: impl Fn(u64) -> bool,
    ) -> Flywheel {
        let mut flywheel = Flywheel::new(&TrainerFigures::default());
        let (mut speed, mut given) = (0.0_f64, 0.0);
        let (mut way, mut in_turn, mut turned) = (0.0, 0.0, 0.0);
        let mut last: Option<(f64, f64, f64)> = None;
        for tick in 0..2000_u64 {
            let time = tick as f64 / 100.0;
            let since = time - rides.begins;
            let watts = if since < 0.0 || time > rides.ends {
                0.0
            } else if since < rides.first.0 {
                rides.first.1
            } else {
                rides.then
            };
            let push = (watts / speed.max(0.1)).min(100.0);
            speed = (speed + (push - 6.0) / rides.mass * 0.01).max(0.0);
            given += push * speed * 0.01;
            if watts > 0.0 {
                way += speed * 0.01;
                in_turn += push * speed * 0.01;
                turned += 0.01;
            }
            if way >= 7.5 {
                last = Some((in_turn / turned, turned, time));
                (way, in_turn, turned) = (0.0, 0.0, 0.0);
            }
            let at = Instant(tick * 10);
            if speeds.now(tick) {
                flywheel.turn(MetresPerSecond(speed as f32), false, at);
            }
            if powers.now(tick) {
                let (watts, rpm) = if counts_turns {
                    let of_now = last.filter(|(.., ended)| time - ended < 2.0);
                    of_now.map_or((0.0, 0.0), |(watts, long, _)| (watts, 60.0 / long))
                } else {
                    let mean = given / (powers.every as f64 / 100.0);
                    given = 0.0;
                    (mean, if watts > 0.0 { speed * 8.0 } else { 0.0 })
                };
                flywheel.push(Watts::rounded(watts), at);
                flywheel.pedal(Rpm(rpm as f32), 0.0, at);
            }
            if asks(tick) {
                flywheel.learn();
            }
        }
        flywheel
    }

    const START: Rides = Rides {
        mass: 10.0,
        begins: 3.35,
        first: (0.0, 0.0),
        then: 250.0,
        ends: 20.0,
    };

    fn moments(every: u64) -> impl Iterator<Item = Tells> {
        (0..every)
            .step_by(every as usize / 5)
            .map(move |first| Tells { every, first })
    }

    /// A start teaches whatever the rate of the two sensors is and at whatever moments they tell, and no wheel seems
    /// lighter than it is.
    #[test]
    fn a_start_teaches_at_every_rate_and_every_moment() {
        for mass in [5.0, 10.0, 20.0, 62.0] {
            for (speeds, powers) in [(100, 100), (50, 100), (25, 100), (100, 25), (25, 25)] {
                for counts_turns in [false, true] {
                    for sensors in moments(speeds)
                        .flat_map(|speeds| moments(powers).map(move |powers| (speeds, powers)))
                    {
                        let rides = Rides { mass, ..START };
                        let flywheel =
                            told_of(rides, sensors, counts_turns, |tick| tick % 100 == 7);
                        let found = flywheel.at_most().unwrap_or(f64::INFINITY);
                        let of =
                            format!("{mass} kg, {sensors:?}, turns {counts_turns}: {found:.1}");
                        assert!(found >= mass, "{of}");
                        assert!(found < 3.5 * mass || mass > 20.0, "{of}");
                    }
                }
            }
        }
    }

    /// What is learned of the same readings is the same, whenever it is asked for: with every reading, or once a second
    /// at any moment of it.
    #[test]
    fn when_an_order_is_worked_out_makes_no_difference() {
        for counts_turns in [false, true] {
            for speeds in moments(25).chain(moments(100)) {
                let sensors = (
                    speeds,
                    Tells {
                        every: 100,
                        first: 60,
                    },
                );
                let found = |asks: &dyn Fn(u64) -> bool| {
                    let flywheel = told_of(START, sensors, counts_turns, asks);
                    flywheel.at_most().map(f64::to_bits)
                };
                let always = found(&|_| true);
                assert!(always.is_some());
                for moment in (0..100).step_by(9) {
                    let once = found(&|tick| tick % 100 == moment);
                    assert_eq!(once, always, "{sensors:?}, {moment}");
                }
            }
        }
    }

    /// He stamps in his first turn and goes on softly. Pedals that count whole turns say 0 W until it has ended, and then what
    /// it was: a wheel of 62 kg that has gained its speed by then is none of 30.
    #[test]
    fn a_stamp_in_a_turn_that_is_told_when_it_has_ended_counts() {
        for long in [0.6, 1.0, 1.5, 2.5] {
            for speeds in moments(25).chain(moments(100)) {
                for powers in moments(100) {
                    let rides = Rides {
                        mass: 62.0,
                        first: (long, 900.0),
                        then: 90.0,
                        ..START
                    };
                    let found = told_of(rides, (speeds, powers), true, |tick| tick % 100 == 7);
                    let found = found.at_most();
                    let of = format!("{long} s, {speeds:?}, {powers:?}: {found:?}");
                    assert!(found.is_none_or(|most| most >= 62.0), "{of}");
                }
            }
        }
    }

    /// A turn that he does not end is told to nobody, the first or the one after it, and what the wheel has gained in it says
    /// nothing. (The pedals tell of the turn before for two seconds more.)
    #[test]
    fn a_turn_that_never_ends_teaches_nothing() {
        for ends in (55..90).map(|tenths| f64::from(tenths) / 10.0) {
            for speeds in moments(25).chain(moments(100)) {
                for powers in moments(100) {
                    let rides = Rides {
                        mass: 62.0,
                        then: 380.0,
                        ends,
                        ..START
                    };
                    let found = told_of(rides, (speeds, powers), true, |tick| tick % 100 == 7);
                    let found = found.at_most();
                    let of = format!("{ends} s, {speeds:?}, {powers:?}: {found:?}");
                    assert!(found.is_none_or(|most| most >= 62.0), "{of}");
                }
            }
        }
    }

    /// He turns the cranks once, stamps, and stops before they have come round again. When the pedals tell of the first turn the
    /// wheel has its speed from the second one, of which they never tell: it is none of 28 kg.
    #[test]
    fn a_stamp_after_the_last_turn_that_was_told_teaches_nothing() {
        let mut flywheel = Flywheel::new(&TrainerFigures::default());
        let speeds = [0.0, 0.0, 0.0, 0.8, 1.6, 2.4, 5.4, 5.4, 5.3, 5.2, 5.1, 5.0];
        for (second, speed) in (1..).zip(speeds) {
            let at = Instant(second * 1000);
            let (watts, rpm) = if matches!(second, 7 | 8) {
                (100, 20.0)
            } else {
                (0, 0.0)
            };
            flywheel.turn(MetresPerSecond(speed), false, at);
            flywheel.push(Watts(watts), at);
            flywheel.pedal(Rpm(rpm), 0.0, at);
            flywheel.learn();
        }
        assert_eq!(flywheel.at_most(), None);
    }

    /// A reading of the meter is missing: what he gave meanwhile is known to nobody, and may have been a stamp.
    #[test]
    fn what_was_given_while_a_reading_is_missing_teaches_nothing() {
        let sped = |missing: bool| {
            let mut flywheel = Flywheel::new(&TrainerFigures::default());
            let speeds = [6.0, 6.0, 6.0, 8.0, 8.0, 8.0, 8.0];
            for (second, speed) in (1..).zip(speeds) {
                let at = Instant(second * 1000);
                flywheel.turn(MetresPerSecond(speed), false, at);
                if !(missing && second == 4) {
                    flywheel.push(Watts(90), at);
                }
                flywheel.learn();
            }
            flywheel.at_most()
        };
        assert!(sped(false).is_some());
        assert_eq!(sped(true), None);
    }

    /// The same with a meter of which other readings are lost, too, every third or the first ones of the ride: that gaps are
    /// many makes none of them usual.
    #[test]
    fn a_meter_that_often_misses_a_reading_is_not_believed_to_tell_of_all() {
        let shown = |is_lost: &dyn Fn(u64) -> bool| {
            let mut flywheel = Flywheel::new(&TrainerFigures::default());
            for second in 1..=60 {
                let at = Instant(second * 1000);
                let speed = if second < 31 { 6.0 } else { 8.0 };
                flywheel.turn(MetresPerSecond(speed), false, at);
                if !is_lost(second) {
                    flywheel.push(Watts(90), at);
                }
                flywheel.learn();
            }
            flywheel.at_most()
        };
        // He stamps in the 31st second, and that reading is lost.
        assert!(shown(&|_| false).is_some());
        assert_eq!(shown(&|second| second % 3 == 1), None);
        assert_eq!(shown(&|second| second < 29 || second == 31), None);
        assert_eq!(
            shown(&|second| second % 2 == 1 && !(3..=6).contains(&(second % 12))),
            None
        );
    }

    /// A meter that tells every 1.6 or 2 s tells of all that he gives, and a start teaches with it what it does with one that
    /// tells once a second: no wheel is lighter than it is, and a light one is found out.
    #[test]
    fn a_meter_that_tells_seldom_teaches_what_a_start_shows() {
        for mass in [5.0, 10.0, 20.0, 62.0] {
            for powers in [160, 200] {
                for counts_turns in [false, true] {
                    for sensors in moments(100)
                        .flat_map(|speeds| moments(powers).map(move |powers| (speeds, powers)))
                    {
                        let rides = Rides {
                            mass,
                            begins: 8.35,
                            ..START
                        };
                        let flywheel =
                            told_of(rides, sensors, counts_turns, |tick| tick % 100 == 7);
                        let found = flywheel.at_most().unwrap_or(f64::INFINITY);
                        let of =
                            format!("{mass} kg, {sensors:?}, turns {counts_turns}: {found:.1}");
                        assert!(found >= mass, "{of}");
                        assert!(found < 3.5 * mass || mass > 20.0, "{of}");
                    }
                }
            }
        }
    }

    /// A speed is that of the wheel up to two seconds before, and his legs may have been slower then, or a moment later. It
    /// is refused only if they were faster all the time.
    #[test]
    fn a_speed_is_held_against_the_legs_of_its_own_moment() {
        let shown = |slowest: [f64; 7]| {
            let mut flywheel = Flywheel::new(&TrainerFigures::default());
            let ride = [
                (0.0, 0),
                (0.0, 0),
                (6.0, 150),
                (5.0, 120),
                (5.0, 60),
                (5.0, 60),
                (5.0, 60),
            ];
            for ((second, (speed, watts)), slowest) in (1..).zip(ride).zip(slowest) {
                let at = Instant(second * 1000);
                flywheel.turn(MetresPerSecond(speed), false, at);
                flywheel.pedal(Rpm(if slowest > 0.0 { 80.0 } else { 0.0 }), slowest, at);
                flywheel.push(Watts(watts), at);
                flywheel.learn();
            }
            flywheel.at_most()
        };
        // They slow down with the wheel, which is told in the same second.
        assert!(shown([0.0, 0.0, 5.5, 4.5, 4.5, 4.5, 4.5]).is_some());
        // A trainer that stands still at a speed at which they cannot turn.
        assert_eq!(shown([7.0; 7]), None);
    }

    /// What is learned from these readings, one a second: a speed, his watts, and his cadence.
    fn learned_with_cadence(flywheel: &mut Flywheel, from: u64, ride: &[(f32, i16, f32)]) {
        for (second, &(speed, watts, rpm)) in (from..).zip(ride) {
            let at = Instant(second * 1000);
            flywheel.turn(MetresPerSecond(speed), false, at);
            flywheel.push(Watts(watts), at);
            flywheel.pedal(Rpm(rpm), 0.0, at);
            flywheel.learn();
        }
    }

    /// Four speeds a second and one power: a stamp of half a second is all in one reading, and nobody knows where in it. In the
    /// half second in which a wheel of 62 kg gained its speed he gave nearly all of that and not the half.
    #[test]
    fn what_was_given_in_less_than_a_second_may_be_all_of_a_reading() {
        let mut flywheel = Flywheel::new(&TrainerFigures::default());
        for quarter in 1..=48_u64 {
            let at = Instant(quarter * 250);
            let speed = [5.0, 6.0, 6.9][quarter.saturating_sub(21).min(2) as usize];
            flywheel.turn(MetresPerSecond(speed), false, at);
            if quarter.is_multiple_of(4) {
                let watts = if quarter == 24 { 700 } else { 60 };
                flywheel.push(Watts(watts), at);
            }
            flywheel.learn();
        }
        let found = flywheel.at_most();
        assert!(found.is_some_and(|most| most >= 62.0), "{found:?}");
    }

    /// The first cadence after a rest is of the turn and the rest together. But a wheel of 10 m/s has gone the way of the hardest
    /// gear in 1.2 s, so the turn that the pedals tell of was no longer.
    #[test]
    fn a_turn_after_a_rest_is_no_longer_than_the_wheel_took_for_it() {
        let mut flywheel = Flywheel::new(&TrainerFigures::default());
        // They count whole turns: the wheel is set off, and they say nothing.
        learned_with_cadence(
            &mut flywheel,
            1,
            &[(0.0, 0, 0.0), (0.0, 0, 0.0), (3.0, 0, 0.0)],
        );
        assert!(flywheel.counts_turns);
        let ride = [
            (10.0, 0, 0.0),
            (10.0, 0, 0.0),
            (10.0, 0, 0.0),
            (11.5, 200, 20.0),
            (11.5, 200, 90.0),
            (11.5, 150, 90.0),
            (11.5, 150, 90.0),
        ];
        learned_with_cadence(&mut flywheel, 100, &ride);
        let found = flywheel.at_most();
        assert!(found.is_some_and(|most| most < 26.0), "{found:?}");
    }

    /// He has rested for twenty seconds and turns the cranks once, softly, in three. The cadence that the pedals tell then is of the
    /// rest as well, and the wheel stood, so its way says nothing. But no turn is taken to be longer than three seconds: what he gave
    /// in it are 300 J and not 2,300.
    #[test]
    fn a_first_turn_after_a_rest_is_no_longer_than_a_turn_can_be() {
        let mut flywheel = Flywheel::new(&TrainerFigures::default());
        learned_with_cadence(&mut flywheel, 1, &[(0.0, 0, 0.0); 20]);
        let ride = [
            (2.0, 0, 0.0),
            (4.0, 0, 0.0),
            (6.0, 100, 60.0 / 23.0),
            (6.0, 20, 60.0),
            (6.0, 20, 60.0),
            (6.0, 20, 60.0),
        ];
        learned_with_cadence(&mut flywheel, 21, &ride);
        let found = flywheel.at_most();
        assert!(
            found.is_some_and(|most| (17.0..25.0).contains(&most)),
            "{found:?}"
        );
    }

    /// He begins just before a reading: the wheel has 0.4 m/s and the meter says 0 W, for that has cost him less than a watt
    /// on average. It is no meter that counts turns for that.
    #[test]
    fn a_first_moment_of_a_start_makes_no_meter_one_that_counts_turns() {
        let mut flywheel = Flywheel::new(&TrainerFigures::default());
        let ride = [
            (0.0, 0, 0.0),
            (0.0, 0, 0.0),
            (0.4, 0, 3.0),
            (6.3, 220, 50.0),
            (9.2, 270, 74.0),
            (10.2, 130, 82.0),
            (10.2, 90, 82.0),
        ];
        learned_with_cadence(&mut flywheel, 1, &ride);
        assert!(!flywheel.counts_turns);
        assert!(flywheel.at_most().is_some_and(|most| most < 14.0));
    }
}
