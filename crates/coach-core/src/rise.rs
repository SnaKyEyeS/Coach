//! How fast a load may rise against the legs. One rule, for a road in virtual gears and for
//! the wind with real ones.
//!
//! The road keeps the road's own pace. The bound takes everything that meets legs which rested,
//! were let go or lost their load: a start, a resume, a trainer or a meter that is back, a
//! shelter that goes, a shift, and a slope that changed while they rested. And what it holds
//! back stays owed until it was given: no pause, no shift and no new step brings it at once. Only
//! that the trainer holds nothing any more makes a new beginning, and then all of it is owed.
//! (In virtual gears a slope into which somebody pedals comes under the bound as well.)
//!
//! What the legs meet is a power: so many watts at once, so many more a second, nothing while
//! they slow down or rest. A trainer makes forces, and a force is worth its power at the speed
//! of the trainer's wheel, whoever or whatever turns it.
//!
//! | | Virtual gears | Real gears |
//! |---|---|---|
//! | The speed | The cadence tells it as long as the cranks drive the wheel, whose one gear is known. Else as with real gears | What the trainer tells of its wheel. If that cannot be true or is missing, what the rider's power and the trainer's road have made of it ([`Wheel`]) |
//! | They slow down: nothing more, but for a slope that is owed with real gears, for a climb always slows them | The cadence falls ([`Legs::are_slowing`]): there is one gear, so the wheel does as well | The wheel does ([`Wheel::is_slowing`]). The cadence falls with every harder gear, without anybody slowing down. Only where the trainer tells no speed it is all there is |
//! | They rest or have let go | The power is 0, or the cadence, whichever is told first ([`Legs::are_resting`]). Or they turn more slowly than the wheel, or nobody tells how fast: then the bound holds at the wheel's speed as well as at theirs | The same, or they give far less than the wheel's road takes: their cadence says nothing, for the gear is not known ([`Legs::push_against`]) |
//!
//! While the cranks do not drive the wheel nobody feels the wind that the trainer is told, and
//! it would be there in one blow at the next turn. With real gears [`Air`] keeps account of it; in
//! virtual ones a load is worked out for every speed that the wheel may have (`gears/shape.rs`).
//!
//! Every sensor can be late, silent or wrong, and an order unanswered. Then what was last known goes
//! on from there, on the side on which the load comes too slowly and not too fast. All of it is put
//! to the test through the real layers by `coach-session/tests/legs`: a new way in which the load
//! might come at once belongs there first.

use crate::trainer::TrainerFigures;
use crate::units::{Instant, MetresPerSecond, Rpm, Watts};

/// Most power by which a load rises at once, in watts.
pub const AT_ONCE: f64 = 60.0;
/// How fast it rises after that, in watts per second.
pub const A_SECOND: f64 = 60.0;

/// The speed of the trainer's wheel below which a power says nothing about a force, in
/// m/s: 48 rpm on a KICKR CORE 2 with a Zwift Cog.
pub const SLOW: f64 = 6.0;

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
    /// By how much the load rises with what the trainer was told and has not answered to.
    under_way: f64,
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
            under_way: 0.0,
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

    /// The load has risen by so many watts.
    pub fn spend(&mut self, watts: f64) {
        let spent = watts.max(0.0);
        self.allowance = (self.allowance - spent).max(0.0);
        self.under_way += spent;
    }

    /// The trainer has answered: what was under way is there, or never will be.
    pub fn is_answered(&mut self) {
        self.under_way = 0.0;
    }

    /// The force by which the load rises with what is under way, at the speed that the wheel has
    /// by now.
    #[must_use]
    pub fn under_way(&self, speed: f64) -> f64 {
        as_force(self.under_way, speed)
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
        self.at_most(LIFETIME_MS, now)
    }

    /// The last reading, if it is no older than that.
    fn at_most(&self, millis: u64, now: Instant) -> Option<f32> {
        self.readings
            .last()
            .filter(|(value, at)| now.millis_since(*at) <= millis && value.is_finite())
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

impl Recent {
    /// By how much it changes from the last reading until an order is there that is worked out now, if
    /// it goes on as between the last two, and each was told so late. None if one of them is all there is: it
    /// says nothing of how it changes.
    fn goes_on(&self, late: u64, now: Instant) -> Option<f64> {
        let &(latest, at) = self.readings.last()?;
        let age = now.millis_since(at);
        if age > LIFETIME_MS {
            return None;
        }
        let &(value, then) = self.readings.iter().rev().nth(1)?;
        let gained = f64::from(latest - value) / at.millis_since(then).max(1) as f64;
        Some(gained * (late + age + AHEAD_MS) as f64)
    }
}

/// So long after the last reading an order is there at the latest, on top of what has passed since.
const AHEAD_MS: u64 = 500;

/// So long legs have to rest to have rested: from then on what the road did meanwhile comes to
/// them as any other load does that they did not have, and not at the road's own pace.
///
/// Sensors tell once a second. One reading of nothing is no rest: it may be a wrong one, or a
/// turn left out, and in a second the road brings no more than legs that pedal get anyway. Two
/// in a row are, as soon as half a second more has passed. Three seconds always are one.
const RESTED_MS: u64 = 1500;
/// What somebody gave in so long a time says what he may give when he pushes again.
const USUALLY_MS: u64 = 300_000;
/// When nobody has told anything of them for so long, two readings running, they may as well rest.
const SILENT_MS: u64 = 2500;

/// Legs drive the wheel if they give at least this share of what its road takes at its speed. A
/// freewheel that runs ahead of them leaves them the few watts of the drivetrain, whatever their
/// cadence; who eases off gives less than the road takes, too, but not so much less.
const DRIVES: f64 = 0.25;
/// And who gives so many watts drives it in any case.
pub(crate) const DRIVES_WITH: f64 = 50.0;
/// Who gives less than so many watts only turns the cranks along, and may push again at any moment.
const WORKS_WITH: f64 = 25.0;
/// Who begins again may turn so many times as fast as he has turned lately, at most: nothing holds him yet.
const OVERSHOOTS: f32 = 1.1;

/// Whether legs that give this power drive a wheel whose road takes so many watts.
#[must_use]
pub fn drives(power: Watts, road: f64) -> bool {
    power.0 > 0 && power.as_f64() >= (DRIVES * road).min(DRIVES_WITH)
}

/// What is known of the rider's legs.
#[derive(Debug, Clone, Default)]
pub struct Legs {
    turning: Recent,
    power: Option<(Watts, Instant)>,
    /// With that power they do not drive the wheel.
    is_idle: bool,
    /// Since when they push so hard that they drive it, whatever it takes.
    pushing: Option<Instant>,
    /// Since when they do more than turn along.
    working: Option<Instant>,
    /// When anything was last told of them.
    heard: Option<Instant>,
    /// Since when they rest.
    still: Option<Instant>,
    /// When they were last known to have rested for [`RESTED_MS`].
    rested: Option<Instant>,
    /// Since when they have not rested, and when they last did or stopped to push.
    awake: Option<Instant>,
    let_go: Option<Instant>,
    /// What they gave in the last five minutes when they had pushed for some seconds.
    gave: Vec<(Watts, Instant)>,
    /// And how fast they turned.
    turned: Vec<(f32, Instant)>,
}

impl Legs {
    /// The cadence that counts.
    pub fn turn(&mut self, rpm: Rpm, at: Instant) {
        self.turning.tell(rpm.0, at);
        self.turned.push((rpm.0, at));
        self.turned
            .retain(|(_, then)| at.millis_since(*then) <= USUALLY_MS);
        self.look(at);
    }

    /// The power that counts, whichever meter it is from.
    pub fn push(&mut self, watts: Watts, at: Instant) {
        self.push_against(watts, 0.0, at);
    }

    /// The same where it is known how many watts the wheel's road takes: with far less than that
    /// they do not drive it.
    pub fn push_against(&mut self, watts: Watts, road: f64, at: Instant) {
        // What he did while nobody told of it is not known.
        let is_gap = self
            .power
            .is_some_and(|(_, before)| at.millis_since(before) > FRESH_MS);
        let pushes = watts.as_f64() >= DRIVES_WITH;
        if (is_gap || !pushes) && self.pushing.take().is_some() {
            self.let_go = Some(at);
        }
        if pushes {
            self.pushing.get_or_insert(at);
        }
        self.working = if watts.as_f64() < WORKS_WITH {
            None
        } else {
            self.working.filter(|_| !is_gap).or(Some(at))
        };
        self.power = Some((watts, at));
        if self.have_pushed(at) {
            self.gave.push((watts, at));
            self.gave
                .retain(|(_, then)| at.millis_since(*then) <= USUALLY_MS);
        }
        self.is_idle = !drives(watts, road);
        self.look(at);
    }

    /// Keeps account of how long they rest.
    fn look(&mut self, at: Instant) {
        let before = self.heard.replace(at).unwrap_or(at);
        if self.are_resting(at) {
            if self.awake.take().is_some() {
                self.let_go = Some(at);
            }
            // Where readings are missing in between they may have stopped right after the last one.
            let is_gap = at.millis_since(before) > FRESH_MS;
            let since = *self.still.get_or_insert(if is_gap { before } else { at });
            if at.millis_since(since) >= RESTED_MS {
                self.rested = Some(at);
            }
        } else {
            self.still = None;
            self.awake.get_or_insert(at);
            if at.millis_since(before) >= SILENT_MS {
                // They turn now. What they did in the meantime nobody knows.
                self.rested = Some(at);
                (self.awake, self.let_go) = (Some(at), Some(at));
            }
        }
    }

    /// Whether they have rested, for a second at least, at any time since `before`, or may have:
    /// nobody tells. It is up to what they do and not to the state of the ride: nobody has to have
    /// paused it.
    #[must_use]
    pub fn have_rested(&self, before: Instant, now: Instant) -> bool {
        let long = |since: Instant| now.millis_since(since) >= RESTED_MS;
        let is_silent = self
            .heard
            .is_none_or(|at| now.millis_since(at) >= SILENT_MS);
        is_silent || self.rested.is_some_and(|at| at >= before) || self.still.is_some_and(long)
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

    /// Whether they rest, or turn without driving the wheel, which is the same to it. A sensor
    /// may go on telling the last cadence for some seconds; the power is 0 by then.
    #[must_use]
    pub fn are_resting(&self, now: Instant) -> bool {
        (self.is_idle && self.power(now).is_some())
            || self.cadence(now).is_some_and(|rpm| rpm.0 <= 0.0)
    }

    /// Whether they slow down.
    #[must_use]
    pub fn are_slowing(&self, now: Instant) -> bool {
        self.turning.change(now).0 <= -LEGS_SLOWING
    }

    /// Whether they have pushed for some seconds: against a freewheel nobody can, so they have come
    /// up to the wheel, and the sensors have told of it.
    #[must_use]
    pub fn have_pushed(&self, now: Instant) -> bool {
        let since = self.pushing.filter(|_| self.power(now).is_some());
        since.is_some_and(|since| now.millis_since(since) >= RECENT_MS)
    }

    /// The watts that they may give by the time that an order is there. Who rests or only turns along, or has
    /// only just begun to push again, is on his way to what he gives when he rides, and the first reading of
    /// it is an average with the rest. That is taken for the most that he gave in the last five minutes: he may
    /// have eased off before he let go, or have rolled down a long hill.
    #[must_use]
    pub fn may_give(&self, now: Instant) -> f64 {
        let gives = self.power(now).map_or(0.0, Watts::as_f64);
        let since = self.working.filter(|_| self.power(now).is_some());
        if since.is_some_and(|since| now.millis_since(since) >= RECENT_MS) {
            return gives;
        }
        let gave = self.gave.iter().map(|(watts, _)| watts.as_f64());
        gave.fold(gives, f64::max)
    }

    /// The cadence that they may have by the time of the next order, if they rest, only turn along or have only just
    /// begun to push: a little more than the fastest of the last five minutes, and than a usual one in any case.
    ///
    /// Before they push nothing holds them, and no bound on the energy says how fast the wheel is a second later. It
    /// hangs on how light the wheel is and on what he gives in his first turns, and of both only the wrong side is
    /// known: the wheel weighs *at most* so much, and the first second of a start is told as an average with the rest.
    /// But whatever the wheel, no legs take it further than they turn.
    #[must_use]
    pub fn may_turn(&self, usual: Rpm, now: Instant) -> Option<Rpm> {
        if self.have_pushed(now) {
            return None;
        }
        // A single reading may be wrong.
        let turned = self.turned.windows(2).map(|two| two[0].0.min(two[1].0));
        let fastest = turned.fold(usual.0, f32::max);
        Some(Rpm(fastest * OVERSHOOTS))
    }

    /// Whether they did at that moment what they do now: push, only turn along, or rest.
    fn did_the_same(&self, then: Instant, now: Instant) -> bool {
        let since = self
            .pushing
            .max(self.awake)
            .or(self.let_go.filter(|_| self.are_resting(now)));
        since.is_some_and(|since| since <= then)
    }

    /// Whether they have set a wheel off that stood, and not let go of it since. That it moves was first told at
    /// `off`, up to so many milliseconds late, and of the legs by their next reading.
    fn have_set_off(&self, off: Instant, late: u64) -> bool {
        let is_one_drive = self.let_go.is_none_or(|gone| gone.0 + late < off.0);
        let sets_off = self.awake.filter(|awake| awake.0 <= off.0 + FRESH_MS);
        is_one_drive && sets_off.is_some()
    }

    /// The cadence, if it is of now: the next reading is not overdue. An older one says how they
    /// turned, and nothing about whether they still keep up with the wheel.
    #[must_use]
    pub fn cadence_now(&self, now: Instant) -> Option<Rpm> {
        self.turning.at_most(FRESH_MS, now).map(Rpm)
    }

    /// Whether they turn at one cadence, and have for some seconds.
    #[must_use]
    pub fn are_steady(&self, now: Instant) -> bool {
        self.cadence_now(now).is_some()
            && self.turning.readings.len() >= 3
            && !self.are_slowing(now)
            && !self.are_speeding_up(now)
    }

    /// By how many rpm they will be faster than at the last reading, or slower, by the time that an
    /// order is there.
    #[must_use]
    pub fn go_on(&self, now: Instant) -> f64 {
        self.turning.goes_on(0, now).unwrap_or(0.0)
    }

    /// Whether they speed up.
    #[must_use]
    pub fn are_speeding_up(&self, now: Instant) -> bool {
        self.turning.change(now).1 >= LEGS_SLOWING
    }
}

/// Of the wheel of somebody who rides on the flat, in m/s: 36 km/h. It is taken for that where
/// nothing is known.
pub const USUAL_SPEED: f64 = 10.0;
/// Faster than this no wheel is taken to turn, in m/s.
const FASTEST: f64 = 25.0;
/// In such steps it is reckoned on, in seconds.
const STEP: f64 = 0.1;
/// A reading is of now as long as the next one is not overdue. After that a wheel is reckoned on
/// from it.
const FRESH_MS: u64 = 1500;
/// So long a trainer has to tell the same speed that cannot be, to be caught: over four readings.
const STUCK_MS: u64 = 2500;
/// The brake of a trainer that was let go, or that has nothing to do, takes so many newtons at most by itself:
/// twice what the measured one does. How soon its wheel stops hangs on that.
const DRAGS: f64 = 16.0;
/// A told speed may be off by so many m/s from one reading to the next.
const TOLD_OFF: f64 = 0.1;
/// The next order comes so long after this one, in milliseconds: as long the wheel may gain speed under it.
const NEXT_MS: u64 = 1000;
/// The least way that any bicycle goes in a turn of the cranks, in metres: 28 × 34 or so.
pub const EASIEST_GEAR: f64 = 1.7;
/// A wheel that has at least this speed, in m/s, puts to the test what is told of it.
const TESTED: f64 = 3.0;
/// Once a wheel is reckoned to within so many times a speed, one that is no further off than that
/// agrees with it. On the flat a trainer that brakes for its true speed has to be out of tune by
/// more than twice to disagree.
const AGREES: f64 = 1.3;

/// So many times the force of its road a trainer may make, and still be one that is only out of
/// tune.
///
/// By as much a speed that it tells may be below the one that is reckoned, and still be
/// believed. At equal power a wheel is slower by just that where the force is the same at any
/// speed, on a steep road. On the flat, where it is the wind, it is slower by the cube root only,
/// 1.17: what is left there, 1.6 in speed being 4 in power, is for a power meter that reads too
/// much, for a while or for a moment, which the reckoned wheel cannot tell from a rider.
///
/// The same number says how slow a wheel can be at all ([`Reckoned::slowest`]), and a speed that is
/// believed counts for no less.
///
/// The price: a trainer that brakes for its true speed and tells down to 0.63 of it is believed.
/// The wind of a lost wheel then raises the load by some 230 W within a second, where the bound
/// means some 110, and by 315 when the rider has just surged by 320 W, for the slowest wheel
/// takes its time to follow. One that also brakes by the speed it tells, as with a wrong wheel
/// size, makes little of that. No trainer that does the former is known; what is known to happen
/// is a speed that stands still, is 0, or is not told.
pub const MOST_OFF: f64 = 1.6;

/// Between which speeds a wheel is that is reckoned on from its energy, in m/s. What it had
/// before that is not known: it may have stood, or have been as fast as the power holds it. The
/// longer it is reckoned on, the less that matters, and the two come together.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Reckoned {
    /// It is at least this fast.
    pub least: f64,
    /// And at most this.
    pub most: f64,
    /// No trainer that is only out of tune is slower than this, in any gear and on any slope:
    /// against [`MOST_OFF`] times the force of its road, with the heaviest flywheel while it
    /// gains speed and the lightest while it loses some. A trainer with more friction of its own
    /// than `least_force` times that can be, downhill.
    pub slowest: f64,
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
/// It is as good as what goes into it, a power and [`TrainerFigures`] that may be wrong, and it
/// never looks at the speed told: that is what makes it a judge. A trainer that tells its speed
/// knows it far better. So the speed told counts as long as it can be true, and the reckoned one
/// where it cannot or is not there. It is not drawn towards the speed told either, however
/// slowly: a trainer that told half its speed from the start would draw it down to where it is
/// believed.
///
/// What is known of a wheel does not vanish when nobody tells anything any more: it ages. The last
/// speed that was known goes on from there ([`Wheel::knows`]), with the rider's power while that
/// is told and with his last one after it, for he may push on; the least that the wheel can have
/// goes on without any. So a radio link that drops for some seconds does not make a fast wheel one
/// of which nothing is known.
///
/// And a trainer that was caught telling a speed that cannot be is not believed again before it has
/// told one that was put to the test: one that tells 0 for good would else be right whenever the
/// legs have rested for a while.
///
/// There is one thing that it takes from the speed told: how a wheel runs out when nobody pushes it
/// ([`Wheel::runs_out`]). How long it does hangs on its flywheel and on what its brake takes by itself, and
/// neither is known; but a speed that was believed and falls as that of a wheel does, second by second, is one.
///
/// What is not known of the flywheel counts only where the last speed goes on without a reading, and where
/// a speed that is believed is lifted ([`Reckoned::slowest`]). The two others are reckoned with the usual
/// one, also where a lighter one was learned ([`crate::flywheel`]): that says how fast a wheel can be until
/// the next order, and is no judge of what it is learned from. As a judge the slowest wheel would refuse a
/// true speed less often, which happens for seconds where a steep
/// road begins and was not seen to delay the wind; but it would believe a trainer that tells
/// half its speed as soon as the rider surges. And with the fastest wheel in place of a speed
/// that is not told, a rider who surges would get the wind of a lost wheel one to three seconds
/// later on every such trainer, to spare the lightest some 35 W.
#[derive(Debug, Clone)]
pub struct Wheel {
    told: Recent,
    trainer: TrainerFigures,
    /// As it is reckoned to be, and when.
    reckoned: Option<(Reckoned, Instant)>,
    /// The last speed that was known, and the most that can have become of it since, up to then.
    known: Option<(f64, Instant)>,
    /// The rider's last power.
    power: Option<Watts>,
    /// The trainer has told a speed that cannot be, and none since that has been put to the test.
    is_wrong: bool,
    /// The last speed that it told cannot be.
    is_refused: bool,
    /// Since when it has told that same speed.
    stuck_since: Option<Instant>,
    /// The trainer has told a speed above zero: some may have the field and nothing to fill it.
    counts: bool,
    /// When it first told one since it stood.
    set_off: Option<Instant>,
    /// The force of the road that it had, in newtons, at the speeds that were told.
    braked: Recent,
}

impl Wheel {
    /// That of such a trainer.
    #[must_use]
    pub fn new(trainer: TrainerFigures) -> Self {
        Self {
            told: Recent::default(),
            trainer,
            reckoned: None,
            known: None,
            power: None,
            is_wrong: false,
            is_refused: false,
            stuck_since: None,
            counts: false,
            set_off: None,
            braked: Recent::default(),
        }
    }

    /// The speed that the trainer tells, and the least that it can be by the legs: with a freewheel
    /// no wheel is slower than legs that turn. That does not hold against a speed that the energy
    /// bears out.
    pub fn turn(&mut self, speed: MetresPerSecond, legs: f64, at: Instant) {
        self.counts |= speed.0 > 0.0;
        if !self.counts {
            // A wheel that has never turned, or a trainer that would say so of any.
            return;
        }
        // One that has been slower since has run out: that is no start any more.
        let before = self.told.readings.last().map(|&(speed, _)| speed);
        self.set_off = match before.filter(|before| *before > 0.0) {
            _ if speed.0 <= 0.0 => None,
            None => Some(at),
            Some(before) => self.set_off.filter(|_| speed.0 >= before),
        };
        let is_stuck = self.told.at_most(LIFETIME_MS, at) == Some(speed.0);
        self.told.tell(speed.0, at);
        let speed = f64::from(speed.0);
        let is_borne_out = self.agrees(speed);
        self.is_refused = !self.can_have(speed) || (speed < legs && !is_borne_out);
        if self.is_refused {
            // Nor is what it told before. For good only if it goes on saying the same: a true speed is
            // refused for some seconds now and then, where a steep road begins, but it moves. And a wheel
            // that has stood says so until its next reading, while the legs that turn it are heard first.
            let since = *self.stuck_since.get_or_insert(at);
            if is_stuck {
                self.is_wrong |= at.millis_since(since) >= STUCK_MS;
            } else {
                self.stuck_since = Some(at);
            }
            self.known = None;
        } else {
            self.stuck_since = None;
            if is_borne_out {
                self.is_wrong = false;
            }
        }
        if self.stands_the_test(speed) {
            self.known = Some((speed, at));
        }
    }

    /// Whether the speed that the trainer tells now is that of a wheel that runs out, with legs that rest: it is
    /// less than the last one that was believed, by no more than a brake takes off a flywheel of so many kg.
    /// To be asked before [`Self::turn`] is told of it.
    ///
    /// Then it is known how fast the wheel is at least, and that is not reckoned any longer: with the usual
    /// flywheel one that is lighter would still run when it stands, or one whose brake takes more by itself
    /// than is thought. Its zeros would be lies, and nothing would be believed for a minute. A speed that
    /// falls to nothing at once is still one, and one that stays as it is while nobody pushes.
    pub fn runs_out(&mut self, speed: MetresPerSecond, flywheel: f64, at: Instant) -> bool {
        let Some(&(before, then)) = self.told.readings.last() else {
            return false;
        };
        let since = at.millis_since(then);
        let is_slower = speed.0 < before || speed.0 <= 0.0;
        if since > LIFETIME_MS || !is_slower || !self.stands_the_test(before.into()) {
            return false;
        }
        // The brake may still have the road from before he rested.
        let braked = self.braked.readings.iter().map(|&(force, _)| force);
        let force = (MOST_OFF * f64::from(braked.fold(0.0, f32::max))).max(DRAGS);
        let most = force / flywheel.max(1.0) * since as f64 / 1000.0 + TOLD_OFF;
        if f64::from(before - speed.0) > most {
            return false;
        }
        if let Some((wheel, _)) = &mut self.reckoned {
            wheel.least = wheel.least.min(speed.0.into());
        }
        true
    }

    /// The legs drive it, so that their cadence tells its speed as well as the trainer could.
    pub fn is_driven_at(&mut self, speed: f64, at: Instant) {
        self.known = Some((speed, at));
    }

    /// Goes on to this moment with the rider's power, none if it is not known, against the
    /// force that the trainer's road makes at a speed. A road may go down, but a trainer does
    /// not push.
    pub fn roll(&mut self, power: Option<Watts>, road: impl Fn(f64) -> f64, now: Instant) {
        let least_power = power.map_or(0.0, |watts| watts.as_f64().max(0.0));
        let told = self.told.readings.last().map_or(0.0, |&(speed, _)| speed);
        self.braked.tell(road(told.into()) as f32, now);
        self.power = power.or(self.power);
        // He may be giving what he gave last, if that is not told any more.
        let Some(power) = self.power else {
            return;
        };
        let power = power.as_f64().max(0.0);
        let force = |speed: f64| road(speed).max(self.trainer.least_force);
        let go_on = |speed: &mut f64, pushed: f64, flywheel: f64, seconds: f64| {
            *speed = (*speed + pushed / flywheel.max(1.0) * seconds).clamp(0.0, FASTEST);
        };
        let pushed = |power: f64, speed: f64, force: f64| power / speed.max(1.0) - force;
        // As fast as it can be, where there will be no reading to put it right.
        let fastest = |speed: &mut f64, seconds: f64| {
            let pushed = pushed(power, *speed, force(*speed));
            let flywheel = if pushed > 0.0 {
                self.trainer.lightest_flywheel
            } else {
                self.trainer.heaviest_flywheel
            };
            go_on(speed, pushed, flywheel, seconds);
        };
        let is_told = self.counts && !self.is_wrong;
        if let Some((speed, at)) = &mut self.known {
            let (steps, step) = in_steps(now.millis_since(*at));
            for _ in 0..steps {
                fastest(speed, step);
            }
            *at = now.max(*at);
        }
        let before = self
            .reckoned
            .filter(|(_, at)| now.millis_since(*at) <= LIFETIME_MS);
        if before.is_none() && power <= 0.0 {
            // Legs that rest say nothing of a wheel of which nothing was known: it may stand,
            // or run on fast.
            self.reckoned = None;
            return;
        }
        let begin = || Reckoned {
            least: 0.0,
            // What he gives now can be less than what brought it to its speed.
            most: speed_in_the_end(power, force).max(USUAL_SPEED),
            slowest: 0.0,
        };
        let (mut wheel, at) = before.unwrap_or_else(|| (begin(), now));
        let (steps, step) = in_steps(now.millis_since(at));
        for _ in 0..steps {
            let least = wheel.least;
            let pushed_least = pushed(least_power, least, force(least));
            go_on(&mut wheel.least, pushed_least, self.trainer.flywheel, step);
            if is_told {
                let pushed = pushed(power, wheel.most, force(wheel.most));
                go_on(&mut wheel.most, pushed, self.trainer.flywheel, step);
            } else {
                fastest(&mut wheel.most, step);
            }
            let slowest = wheel.slowest;
            let pushed = pushed(least_power, slowest, MOST_OFF * force(slowest));
            let flywheel = if pushed > 0.0 {
                self.trainer.heaviest_flywheel
            } else {
                self.trainer.lightest_flywheel
            };
            go_on(&mut wheel.slowest, pushed, flywheel, step);
        }
        self.reckoned = Some((wheel, now));
    }

    /// The speed the trainer told, if that is not long ago.
    #[must_use]
    pub fn told(&self, now: Instant) -> Option<f64> {
        self.told.now(now).map(f64::from)
    }

    /// The same, if it is of now: the next reading is not overdue.
    #[must_use]
    pub fn told_now(&self, now: Instant) -> Option<f64> {
        self.told.at_most(FRESH_MS, now).map(f64::from)
    }

    /// Whether it is reckoned on from a moment ago. If not it begins anew, and how fast it can be
    /// at most hangs on the road that it is rolled against first.
    #[must_use]
    pub fn goes_on(&self, now: Instant) -> bool {
        self.reckoned
            .is_some_and(|(_, at)| now.millis_since(at) <= LIFETIME_MS)
    }

    /// As it is reckoned to be, if the power has ever been known.
    #[must_use]
    pub fn reckoned(&self) -> Option<Reckoned> {
        self.reckoned.map(|(wheel, _)| wheel)
    }

    /// Whether the wheel can have this speed, by the energy that went into it. As long as no
    /// power has been known any can be true.
    #[must_use]
    pub fn can_have(&self, speed: f64) -> bool {
        self.reckoned()
            .is_none_or(|wheel| speed * MOST_OFF >= wheel.least)
    }

    /// Whether a speed is surely about that of the wheel: the energy tells it well, having gone in
    /// and out for so long that it no longer matters how fast the wheel was before.
    #[must_use]
    pub fn agrees(&self, speed: f64) -> bool {
        self.reckoned().is_some_and(|wheel| {
            let is_known = wheel.least >= TESTED && wheel.most <= AGREES * wheel.least;
            is_known && speed * AGREES >= wheel.least && speed <= AGREES * wheel.most
        })
    }

    /// Whether what the trainer tells is to be believed: the wheel can have this speed, and the
    /// trainer was not caught telling a wrong one.
    #[must_use]
    pub fn stands_the_test(&self, speed: f64) -> bool {
        !self.is_wrong && !self.is_refused && self.can_have(speed)
    }

    /// The speed that the trainer has just told, if that can be true.
    #[must_use]
    pub fn believed(&self, now: Instant) -> Option<f64> {
        self.told_now(now)
            .filter(|&told| self.stands_the_test(told))
    }

    /// The most that the last speed that was known can have become since.
    #[must_use]
    pub fn knows(&self) -> Option<f64> {
        self.known.map(|(speed, _)| speed)
    }

    /// The speed to work with: the one told if that can be true, or what has become of the last
    /// one that was known, but no less than the slowest that a wheel can be; else the most that it
    /// is reckoned to have. One that is too low would make every force look cheap. None if there
    /// is nothing of all that.
    #[must_use]
    pub fn speed(&self, now: Instant) -> Option<f64> {
        let known = self.believed(now).or(self.knows());
        match (known, self.reckoned()) {
            (Some(known), Some(wheel)) => Some(known.max(wheel.slowest)),
            (known, wheel) => known.or(wheel.map(|wheel| wheel.most)),
        }
    }

    /// Whether it stands. Only the trainer can say that: a wheel that is reckoned to stand may be
    /// one whose brake has less friction than is thought.
    #[must_use]
    pub fn stands(&self, now: Instant) -> bool {
        self.believed(now).is_some_and(|speed| speed <= 0.0)
    }

    /// By how much it will be faster than at the last reading, or slower, by the time that an order
    /// is there, if it tells its speed so many milliseconds late; none if the trainer does not tell, or
    /// has told only one speed yet. In a start that one can be far behind, and then it is just what a gear says
    /// that is too easy.
    #[must_use]
    pub fn turns_on(&self, late: u64, now: Instant) -> Option<f64> {
        self.believed(now)?;
        self.told.goes_on(late, now)
    }

    /// By how much it can have become faster than `speed` until the next order, with these watts against the
    /// force that it has: as fast as the last reading was, on a flywheel of so many kg. The order that is
    /// worked out now holds it back as well, but nobody knows how soon.
    #[must_use]
    pub fn can_gain(
        &self,
        speed: f64,
        watts: f64,
        force: impl Fn(f64) -> f64,
        flywheel: f64,
        now: Instant,
    ) -> f64 {
        let last = self.told.readings.last();
        let age = last.map_or(0, |(_, at)| now.millis_since(*at).min(FRESH_MS));
        let (steps, step) = in_steps(age + NEXT_MS);
        let mut faster = speed;
        for _ in 0..steps {
            let pushed = watts / faster.max(1.0) - force(faster).max(self.trainer.least_force);
            faster = (faster + pushed / flywheel.max(1.0) * step).clamp(speed, FASTEST.max(speed));
        }
        faster - speed
    }

    /// Whether the last two speeds that were told, so many milliseconds late, are of what the legs do now. Else
    /// they say nothing of how it goes on: it ran out, and when they push again a light one is twice as fast
    /// within a second. In a start from a standstill they are from its first speed on, though the pedals may tell
    /// of the first turn a moment later than the trainer.
    #[must_use]
    pub(crate) fn is_one_drive(&self, legs: &Legs, late: u64, now: Instant) -> bool {
        let mut told = self.told.readings.iter().rev();
        let (Some(&(last, _)), Some(&(before, at))) = (told.next(), told.next()) else {
            return false;
        };
        let is_start =
            last >= before && self.set_off.is_some_and(|off| legs.have_set_off(off, late));
        is_start || legs.did_the_same(Instant(at.0.saturating_sub(late)), now)
    }

    /// Whether it slows down; none if the trainer does not tell.
    #[must_use]
    pub fn is_slowing(&self, now: Instant) -> Option<bool> {
        self.told.now(now)?;
        Some(self.told.change(now).0 <= -WHEEL_SLOWING)
    }
}

/// So much time in small steps: how many, and of how many seconds.
fn in_steps(millis: u64) -> (u32, f64) {
    let passed = millis as f64 / 1000.0;
    let steps = (passed / STEP).ceil();
    (steps as u32, passed / steps.max(1.0))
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
    given: f64,
    /// How much when the trainer last took it.
    taken: f64,
}

impl Air {
    /// How much that is.
    #[must_use]
    pub fn given(&self) -> f64 {
        self.given
    }

    /// The trainer holds nothing any more: all of it has to be given again.
    pub fn let_go(&mut self) {
        *self = Self::default();
    }

    /// Gives all of it: something else bounds the load.
    pub fn give(&mut self, wanted: f64) -> f64 {
        self.given = wanted;
        wanted
    }

    /// Gives no more than there was; less at once.
    pub fn hold(&mut self, wanted: f64) -> f64 {
        self.give(self.given.min(wanted))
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
        rise.spend(more * speed.max(SLOW));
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
        self.hold(self.taken);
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
        rise.spend(40.0);
        assert!((rise.force(10.0) - 2.0).abs() < 1e-12);
        // Less load earns nothing.
        rise.spend(-40.0);
        assert!((rise.force(10.0) - 2.0).abs() < 1e-12);
        rise.forfeit();
        assert_eq!(rise.force(10.0).to_bits(), 0);
    }

    /// What is known of how a wheel goes on, second by second, for his watts and rpm and the speed that is told
    /// then; if it may be told so late.
    fn goes_on(ride: &[(i16, f32, f32)], late: u64) -> Vec<Option<f64>> {
        let (mut legs, mut wheel) = (Legs::default(), Wheel::new(TrainerFigures::default()));
        let seconds = (1..).zip(ride).map(|(second, &(watts, rpm, speed))| {
            // The trainer is heard a moment before the pedals.
            wheel.turn(MetresPerSecond(speed), 0.0, Instant(second * 1000 - 50));
            legs.turn(Rpm(rpm), Instant(second * 1000));
            legs.push(Watts(watts), Instant(second * 1000));
            let gains = wheel.turns_on(late, Instant(second * 1000 + 100));
            gains.filter(|_| wheel.is_one_drive(&legs, late, Instant(second * 1000 + 100)))
        });
        seconds.collect()
    }

    /// From a standstill two speeds say how it goes on, also if the pedals tell of the first turn only after the
    /// second.
    #[test]
    fn two_speeds_of_a_start_say_how_it_goes_on() {
        for late in [0, 1000] {
            for first in [(0, 0.0, 2.0), (180, 30.0, 2.0)] {
                let ride = [(0, 0.0, 0.0), first, (200, 60.0, 5.0), (200, 75.0, 7.0)];
                let found = goes_on(&ride, late);
                assert_eq!(found[..2], [None, None], "{first:?}");
                assert!(found[2].is_some_and(|gains| gains > 1.5), "{found:?}");
                assert!(found[3].is_some_and(|gains| gains > 1.0), "{found:?}");
            }
        }
    }

    /// He lets go of it and pushes again: that it ran out is no sign that it goes on doing so. Two speeds from
    /// under these legs have to be there first, and one more if they may be a second old.
    #[test]
    fn a_wheel_that_ran_out_does_not_say_how_it_goes_off() {
        let push = |speed| (200, 80.0, speed);
        for between in [(0, 0.0), (10, 40.0)] {
            let rest = |speed| (between.0, between.1, speed);
            let ride = [
                push(2.0),
                push(8.0),
                push(9.0),
                rest(9.0),
                rest(7.0),
                rest(5.0),
                push(6.0),
                push(9.0),
                push(10.0),
                push(10.5),
                push(10.6),
            ];
            for (late, silent) in [(0, 6..8), (1000, 6..9)] {
                let found = goes_on(&ride, late);
                assert!(found[2].is_some(), "{found:?}");
                // He has let go for so long that this is what the two are of.
                assert!(found[5].is_none_or(|gains| gains < 0.0), "{found:?}");
                for second in 6..ride.len() {
                    let is_silent = silent.contains(&second);
                    assert_eq!(found[second].is_none(), is_silent, "{second}, {found:?}");
                }
            }
        }
    }

    /// Nobody has told anything of soft legs for some seconds: what a wheel did meanwhile may be without them.
    #[test]
    fn a_silence_is_no_drive() {
        for silent in [0, 5] {
            let (mut legs, mut wheel) = (Legs::default(), Wheel::new(TrainerFigures::default()));
            for second in 1..=12 {
                wheel.turn(MetresPerSecond(8.0), 0.0, Instant(second * 1000 - 50));
                if !(12 - silent..12).contains(&second) {
                    legs.turn(Rpm(60.0), Instant(second * 1000));
                    legs.push(Watts(30), Instant(second * 1000));
                }
            }
            assert_eq!(
                wheel.is_one_drive(&legs, 0, Instant(12_100)),
                silent == 0,
                "{silent} s"
            );
        }
    }

    #[test]
    fn the_air_comes_as_fast_as_the_load_may_rise_and_goes_at_once() {
        let mut air = Air::default();
        let mut rise = Rise::default();
        // The first is a rise, too: before it there was nothing.
        assert!(air.grow(0.5, 10.0, 10.0, &mut rise).abs() < 1e-12);
        air.give(0.5);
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

    /// Whoever is not heard of may as well rest: what the road does then is not taken at the road's
    /// own pace. One reading that is missing is no silence.
    #[test]
    fn legs_that_nobody_tells_of_may_have_rested() {
        let mut legs = Legs::default();
        assert!(legs.have_rested(Instant(0), Instant(0)));
        for second in 0..5 {
            legs.turn(Rpm(85.0), Instant(second * 1000));
            legs.push(Watts(200), Instant(second * 1000));
            assert!(!legs.have_rested(Instant(0), Instant(second * 1000)));
        }
        assert!(!legs.have_rested(Instant(4000), Instant(6000)));
        assert!(legs.have_rested(Instant(4000), Instant(6500)));
    }

    /// With 50 W and more they have come up to the wheel after some seconds, whatever it does.
    #[test]
    fn who_pushes_for_some_seconds_drives_the_wheel() {
        let mut legs = Legs::default();
        for (second, watts) in [(0, 20), (1, 230), (2, 230), (3, 230)] {
            legs.push(Watts(watts), Instant(second * 1000));
            assert!(!legs.have_pushed(Instant(second * 1000)));
        }
        legs.push(Watts(230), Instant(4000));
        assert!(legs.have_pushed(Instant(4000)));
        // What he did while nobody told of it is not known.
        legs.push(Watts(230), Instant(12_000));
        assert!(!legs.have_pushed(Instant(12_000)));
        for second in 13..=15 {
            legs.push(Watts(230), Instant(second * 1000));
        }
        assert!(legs.have_pushed(Instant(15_000)));
        legs.push(Watts(49), Instant(16_000));
        assert!(!legs.have_pushed(Instant(16_000)));
    }

    /// What is under way was allowed in watts: at a faster wheel it is less force.
    #[test]
    fn what_is_under_way_is_worth_so_many_watts() {
        let mut rise = Rise::default();
        rise.earn(1000);
        rise.spend(40.0);
        assert!((rise.under_way(10.0) - 4.0).abs() < 1e-12);
        assert!((rise.under_way(16.0) - 2.5).abs() < 1e-12);
        rise.is_answered();
        assert_eq!(rise.under_way(10.0).to_bits(), 0);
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

    /// With a flywheel of 60 kg.
    fn heavy() -> TrainerFigures {
        TrainerFigures {
            flywheel: 60.0,
            ..TrainerFigures::default()
        }
    }

    /// 10 N and the wind.
    fn road(speed: f64) -> f64 {
        10.0 + 0.1 * speed * speed
    }

    #[test]
    fn a_wheel_is_reckoned_from_the_energy_that_goes_in_and_out() {
        let power = |speed: f64| Watts::rounded(road(speed) * speed);
        let mut wheel = Wheel::new(heavy());
        assert_eq!(wheel.speed(Instant(0)), None);
        // One that a trainer tells of: another is reckoned on as the fastest that it can be.
        wheel.turn(MetresPerSecond(11.0), 0.0, Instant(0));
        // It begins where the power holds it, and stays there.
        let reckoned = |wheel: &Wheel| wheel.reckoned().map_or(f64::NAN, |wheel| wheel.most);
        let least = |wheel: &Wheel| wheel.reckoned().map_or(f64::NAN, |wheel| wheel.least);
        for second in 0..20 {
            wheel.roll(Some(power(11.0)), road, Instant(second * 1000));
            assert!(
                (reckoned(&wheel) - 11.0).abs() < 0.05,
                "{}",
                reckoned(&wheel)
            );
            // Or it stood, which matters less and less.
            assert!(second > 0 || least(&wheel) < 0.1);
            assert!(second < 19 || least(&wheel) > 7.0, "{}", least(&wheel));
        }
        // 200 W more are 200 J in a second, for a wheel that has 3630: 0.3 m/s, not the 14 m/s
        // that they would come to.
        let more = Watts(power(11.0).0 + 200);
        wheel.roll(Some(more), road, Instant(20_000));
        assert!(
            (reckoned(&wheel) - 11.3).abs() < 0.05,
            "{}",
            reckoned(&wheel)
        );
        // Without power it slows down, and does not stop at once.
        for second in 21..24 {
            wheel.roll(Some(Watts(0)), road, Instant(second * 1000));
        }
        assert!(
            (10.0..10.5).contains(&reckoned(&wheel)),
            "{}",
            reckoned(&wheel)
        );
        // Nobody knows the power any more: he may give what he gave, or nothing.
        let (most_before, least_before) = (reckoned(&wheel), least(&wheel));
        wheel.roll(Some(power(11.0)), road, Instant(24_000));
        wheel.roll(None, road, Instant(27_000));
        assert!(reckoned(&wheel) > most_before && least(&wheel) < least_before);
    }

    /// The trainer and the meters fall silent: the wheel is as fast as it can have become since, on
    /// any trainer, and not one of which nothing is known.
    #[test]
    fn what_is_known_of_a_wheel_ages() {
        for power in [0, 250, 500] {
            let mut wheel = Wheel::new(TrainerFigures::default());
            let mut real = [5.0, 20.0, 62.0, 150.0].map(|flywheel| {
                let mut speed: f64 = 14.0;
                move || {
                    for _ in 0..100 {
                        let pushed = f64::from(power) / speed - road(speed);
                        speed += pushed / flywheel * 0.01;
                    }
                    speed
                }
            });
            for second in 0..10 {
                let now = Instant(second * 1000);
                wheel.roll(Some(Watts(power)), road, now);
                wheel.turn(MetresPerSecond(14.0), 90.0 / 60.0 * EASIEST_GEAR, now);
            }
            for second in 10..20 {
                let now = Instant(second * 1000);
                wheel.roll(None, road, now);
                if second == 10 {
                    // The last reading is of a second ago.
                    assert_eq!(wheel.speed(now), Some(14.0));
                }
                let fastest = real.iter_mut().map(|speed| speed()).fold(0.0, f64::max);
                let said = wheel.speed(now).unwrap_or(0.0);
                assert!(
                    second == 10 || (said > fastest - 0.3 && said < fastest + 0.8),
                    "{said} for {fastest} m/s, {power} W, second {second}"
                );
            }
        }
    }

    /// A trainer that tells 0 whatever its wheel does, or stands still at 2 m/s: it is caught while
    /// the legs push, and when they rest and any speed could be true it is not believed again.
    #[test]
    fn a_trainer_that_was_caught_is_not_believed_when_the_legs_rest() {
        for stuck in [0.0, 2.0] {
            let mut wheel = Wheel::new(TrainerFigures::default());
            let tell = |wheel: &mut Wheel, second: u64, watts: i16, speed: f32| {
                let now = Instant(second * 1000);
                wheel.roll(Some(Watts(watts)), road, now);
                wheel.turn(MetresPerSecond(speed), 0.0, now);
                now
            };
            tell(&mut wheel, 0, 0, 1.0);
            for second in 1..60 {
                tell(&mut wheel, second, 220, stuck);
            }
            for second in 60..80 {
                let now = tell(&mut wheel, second, 0, stuck);
                let said = wheel.speed(now).unwrap_or(0.0);
                assert!(said > 7.0 && !wheel.stands(now), "{said} m/s, told {stuck}");
            }
            // It tells one that can be true while there is something to test it by.
            for second in 80..110 {
                tell(&mut wheel, second, 220, 10.0);
            }
            assert_eq!(wheel.speed(Instant(109_000)), Some(10.0));
        }
    }

    /// Legs that turn are no faster than the wheel, in no gear.
    #[test]
    fn a_wheel_is_not_slower_than_the_legs() {
        let mut wheel = Wheel::new(TrainerFigures::default());
        for second in 0..4 {
            wheel.turn(
                MetresPerSecond(1.0),
                85.0 / 60.0 * EASIEST_GEAR,
                Instant(second * 1000),
            );
            assert_eq!(wheel.speed(Instant(second * 1000)), None);
        }
        wheel.turn(
            MetresPerSecond(3.0),
            20.0 / 60.0 * EASIEST_GEAR,
            Instant(4000),
        );
        assert_eq!(
            wheel.speed(Instant(4000)),
            None,
            "once caught it has to pass a test"
        );
        let mut slow = Wheel::new(TrainerFigures::default());
        slow.turn(MetresPerSecond(1.0), 20.0 / 60.0 * EASIEST_GEAR, Instant(0));
        assert_eq!(slow.speed(Instant(0)), Some(1.0));
    }

    /// A wheel that stood says so for a reading or two while the legs that turn it are heard already.
    /// That is no lie: as soon as it tells a speed it is believed. One that goes on saying it is caught.
    #[test]
    fn a_wheel_that_has_stood_is_believed_again() {
        let legs = 40.0 / 60.0 * EASIEST_GEAR;
        for zeros in 1..=4 {
            let mut wheel = Wheel::new(TrainerFigures::default());
            let mut tell = |second: u64, speed: f32, legs: f64| {
                wheel.turn(MetresPerSecond(speed), legs, Instant(second * 1000));
                (wheel.speed(Instant(second * 1000)), wheel.is_wrong)
            };
            tell(0, 8.0, 0.0);
            assert_eq!(tell(1, 0.0, 0.0), (Some(0.0), false));
            for second in 0..zeros {
                let (speed, is_wrong) = tell(2 + second, 0.0, legs);
                assert_eq!((speed, is_wrong), (None, second == 3), "{second}");
            }
            let (speed, _) = tell(2 + zeros, 3.0, legs);
            assert_eq!(speed, (zeros < 4).then_some(3.0), "{zeros}");
        }
    }

    /// He rides at 9 m/s, and rests from second 60 on, while the trainer lets go. The wheel weighs so much, and its
    /// brake takes so many newtons by itself. When it has stood for some seconds: whether that is known, and whether
    /// the trainer is still believed.
    fn stops(weighs: f64, taken_for: f64, drags: f64, tells: impl Fn(f64) -> f64) -> (bool, bool) {
        let mut wheel = Wheel::new(TrainerFigures::default());
        let (mut speed, mut stood): (f64, u32) = (9.0, 0);
        for second in 0..200 {
            let now = Instant(second * 1000);
            let rests = second >= 60;
            let power = if rests { 0.0 } else { road(speed) * speed };
            let has = |speed: f64| if rests { 0.0 } else { road(speed) };
            wheel.roll(Some(Watts::rounded(power)), has, now);
            if rests {
                speed = (speed - drags / weighs).max(0.0);
            }
            let told = MetresPerSecond(tells(speed) as f32);
            if rests {
                wheel.runs_out(told, taken_for, now);
            }
            wheel.turn(told, 0.0, now);
            stood += u32::from(speed <= 0.0);
            if stood == 5 {
                return (wheel.stands(now), !wheel.is_wrong);
            }
        }
        (false, false)
    }

    /// A light wheel stands long before one of 62 kg would, and so does one of 62 kg whose brake takes 14 N by
    /// itself. That is no lie, if it is known how light it is.
    #[test]
    fn a_wheel_that_has_run_out_stands() {
        for (weighs, taken_for) in [(5.0, 6.0), (10.0, 6.0), (20.0, 13.0), (62.0, 62.0)] {
            for drags in [6.0, 14.0] {
                let found = stops(weighs, taken_for, drags, |speed| speed);
                assert_eq!(found, (true, true), "{weighs} kg, {drags} N");
            }
        }
        // As long as it is taken for the usual one its zeros cannot be.
        assert_eq!(stops(5.0, 62.0, 6.0, |speed| speed), (false, false));
    }

    /// A trainer that says 0 as soon as nobody pushes, or that goes on saying what it said, has not told how its
    /// wheel ran out.
    #[test]
    fn a_speed_that_falls_at_once_or_stays_is_not_that_of_a_wheel_that_runs_out() {
        let mut wheel = Wheel::new(TrainerFigures::default());
        for second in 0..60 {
            let now = Instant(second * 1000);
            wheel.roll(Some(Watts::rounded(road(9.0) * 9.0)), road, now);
            wheel.turn(MetresPerSecond(9.0), 0.0, now);
        }
        let now = Instant(60_000);
        for (told, taken_for, is_so) in [
            (8.8, 62.0, true),
            (9.0, 62.0, false),
            (9.2, 62.0, false),
            // It has had 18 N until now, and may brake by 1.6 times that.
            (8.5, 62.0, true),
            (8.3, 62.0, false),
            (8.3, 20.0, true),
            (0.0, 62.0, false),
            (0.0, 6.0, false),
        ] {
            let found = wheel
                .clone()
                .runs_out(MetresPerSecond(told), taken_for, now);
            assert_eq!(found, is_so, "{told} m/s, {taken_for} kg");
        }
        // Nor is one that was not believed before.
        wheel.turn(MetresPerSecond(0.0), 0.0, now);
        assert!(!wheel.runs_out(MetresPerSecond(0.0), 6.0, Instant(61_000)));
    }

    /// Until the next order a wheel goes as fast as his watts and its weight make it, and no slower than it is.
    #[test]
    fn a_light_wheel_gains_more_until_the_next_order() {
        let mut wheel = Wheel::new(TrainerFigures::default());
        wheel.turn(MetresPerSecond(5.0), 0.0, Instant(1000));
        let gains = |watts: f64, flywheel: f64| {
            wheel.can_gain(5.0, watts, |_| 10.0, flywheel, Instant(1500))
        };
        for flywheel in [5.0, 10.0, 62.0] {
            // The same in very small steps, for a second and a half.
            let mut speed: f64 = 5.0;
            for _ in 0..15_000 {
                speed += (250.0 / speed - 10.0) / flywheel * 1e-4;
            }
            let found = gains(250.0, flywheel);
            assert!(
                (found - (speed - 5.0)).abs() < 0.3,
                "{flywheel} kg: {found}"
            );
        }
        assert!(gains(0.0, 5.0).abs() < 1e-12 && gains(40.0, 5.0).abs() < 1e-12);
    }

    /// Who has let go and pushes again may soon give what he gave: the first reading says less. After some
    /// seconds what is told counts.
    #[test]
    fn who_pushes_again_may_give_what_he_gave() {
        let mut legs = Legs::default();
        let mut gives = |second: u64, watts: i16| {
            legs.push(Watts(watts), Instant(second * 1000));
            legs.may_give(Instant(second * 1000 + 100))
        };
        // Nothing is known of him yet.
        assert_eq!(gives(0, 120).to_bits(), 120.0_f64.to_bits());
        for second in 1..10 {
            gives(second, 260);
        }
        assert_eq!(gives(10, 0).to_bits(), 260.0_f64.to_bits());
        assert_eq!(gives(11, 90).to_bits(), 260.0_f64.to_bits());
        assert_eq!(gives(12, 400).to_bits(), 400.0_f64.to_bits());
        for second in 13..18 {
            gives(second, 150);
        }
        assert_eq!(gives(18, 60).to_bits(), 60.0_f64.to_bits());
        // Who only turns along for some seconds may push at any moment.
        for second in 19..30 {
            gives(second, 10);
        }
        assert_eq!(gives(30, 10).to_bits(), 260.0_f64.to_bits());
        // He had eased off before he rested, also for two minutes; after more than five it is what he gives.
        assert_eq!(gives(31, 0).to_bits(), 260.0_f64.to_bits());
        for (from, to, gave) in [(32, 140, 260.0_f64), (141, 460, 60.0)] {
            for second in from..to {
                gives(second, 60);
            }
            assert_eq!(gives(to, 0).to_bits(), gave.to_bits());
        }
    }

    /// Who begins again may have the wheel at any cadence that he had lately, and a little beyond, until he has
    /// worked for some seconds. One wrong reading is no cadence that he had.
    #[test]
    fn who_begins_again_may_turn_as_fast_as_he_did() {
        let usual = Rpm(85.0);
        let mut legs = Legs::default();
        let mut turns = |second: u64, watts: i16, rpm: f32| {
            let at = Instant(second * 1000);
            legs.turn(Rpm(rpm), at);
            legs.push(Watts(watts), at);
            let found = legs.may_turn(usual, Instant(second * 1000 + 100));
            found.map(|rpm| rpm.0.round())
        };
        // Nothing is known of him yet.
        assert_eq!(turns(0, 0, 0.0), Some(94.0));
        assert_eq!(turns(1, 120, 60.0), Some(94.0));
        assert_eq!(turns(2, 200, 100.0), Some(94.0));
        assert_eq!(turns(3, 200, 100.0), Some(110.0));
        assert_eq!(turns(4, 200, 100.0), None);
        assert_eq!(turns(5, 200, 220.0), None);
        assert_eq!(turns(6, 200, 90.0), None);
        // He rests, turns along, and has just begun.
        for (second, watts, rpm) in [(7, 0, 0.0), (8, 10, 70.0), (9, 90, 14.0), (10, 90, 90.0)] {
            assert_eq!(turns(second, watts, rpm), Some(110.0), "{second}");
        }
        turns(11, 90, 90.0);
        assert_eq!(turns(12, 90, 90.0), None);
        // After more than five minutes it is what he has turned with since.
        for second in 13..330 {
            turns(second, 90, 80.0);
        }
        assert_eq!(turns(330, 0, 0.0), Some(94.0));
    }

    /// A trainer that has never told a speed above zero has not told that its wheel stands.
    #[test]
    fn a_zero_counts_only_from_a_trainer_that_tells_speeds() {
        let mut wheel = Wheel::new(TrainerFigures::default());
        wheel.turn(MetresPerSecond(0.0), 0.0, Instant(0));
        assert!(!wheel.stands(Instant(0)));
        assert_eq!(wheel.speed(Instant(0)), None);
        wheel.turn(MetresPerSecond(4.0), 0.0, Instant(1000));
        wheel.turn(MetresPerSecond(0.0), 0.0, Instant(2000));
        assert!(wheel.stands(Instant(2000)));
    }

    #[test]
    fn a_descent_does_not_push_the_wheel() {
        let mut wheel = Wheel::new(heavy());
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
    fn a_speed_that_is_told_counts_if_it_can_be_true() {
        let power = Some(Watts::rounded(road(9.0) * 9.0));
        let mut wheel = Wheel::new(heavy());
        for second in 0..600 {
            wheel.roll(power, road, Instant(second * 1000));
        }
        let mut speed_if_told = |told: f32| {
            wheel.turn(MetresPerSecond(told), 0.0, Instant(599_000));
            wheel.speed(Instant(599_000)).unwrap_or(f64::NAN)
        };
        // Reckoned are 9 m/s, and 6.9 against 1.6 times the force. What is told counts down to
        // there; below that these count, and below 9 / 1.6 it is not believed at all.
        for told in [7.1, 9.0, 12.0, 20.0] {
            assert!(
                (speed_if_told(told) - f64::from(told)).abs() < 1e-6,
                "{told}"
            );
        }
        let slowest = speed_if_told(5.75);
        assert!((road(slowest) * slowest * 1.6 / (road(9.0) * 9.0) - 1.0).abs() < 0.02);
        assert!((speed_if_told(6.5) - slowest).abs() < 1e-6);
        for told in [0.0, 2.0, 4.0, 5.4] {
            assert!((speed_if_told(told) - 9.0).abs() < 0.1, "{told}");
        }
        // What was told long ago is not known any more.
        assert!(
            wheel
                .speed(Instant(604_000))
                .is_some_and(|speed| (speed - 9.0).abs() < 0.1)
        );
        // And after so long without being reckoned on it begins anew, with his last power.
        wheel.roll(None, road, Instant(604_000));
        assert_eq!(wheel.speed(Instant(604_000)), Some(USUAL_SPEED));
        // Then any speed can be true.
        wheel.turn(MetresPerSecond(2.0), 0.0, Instant(604_000));
        assert_eq!(wheel.speed(Instant(604_000)), Some(2.0));
    }

    /// While it gains speed the slowest wheel is one with the heaviest flywheel, while it loses
    /// some one with the lightest, both against 1.6 times the force.
    #[test]
    fn the_slowest_wheel_has_what_makes_it_slowest() {
        let slowest = |wheel: &Wheel| wheel.reckoned().map_or(f64::NAN, |wheel| wheel.slowest);
        let trainer = TrainerFigures {
            lightest_flywheel: 20.0,
            ..TrainerFigures::default()
        };
        let heaviest = TrainerFigures {
            flywheel: trainer.heaviest_flywheel,
            least_force: trainer.least_force * MOST_OFF,
            ..trainer
        };
        let (mut wheel, mut heavy) = (Wheel::new(trainer), Wheel::new(heaviest));
        for second in 0..20 {
            let (power, now) = (Some(Watts(400)), Instant(second * 1000));
            wheel.roll(power, road, now);
            heavy.roll(power, |speed| MOST_OFF * road(speed), now);
        }
        let gained = heavy.reckoned().map_or(f64::NAN, |wheel| wheel.least);
        assert!(gained > 5.0, "{gained}");
        assert!((slowest(&wheel) - gained).abs() < 1e-9);
        // Then nobody pushes, against 16 N: 0.8 m/s less in every second.
        for second in 0..=4 {
            wheel.roll(Some(Watts(0)), |_| 10.0, Instant(19_000 + second * 1000));
        }
        let lost = gained - slowest(&wheel);
        let expected = 4.0 * 16.0 / trainer.lightest_flywheel;
        assert!((lost - expected).abs() < 0.01, "{lost} {expected}");
    }

    /// Of a wheel of which nothing was known, little power says little, and none nothing: it may
    /// run on from before. And that it stands only the trainer can say.
    #[test]
    fn legs_that_give_little_do_not_make_a_wheel_slow() {
        let mut wheel = Wheel::new(heavy());
        for second in 0..3 {
            wheel.roll(Some(Watts(0)), road, Instant(second * 1000));
            assert_eq!(wheel.reckoned(), None);
        }
        assert!(!wheel.stands(Instant(2000)));
        wheel.roll(Some(Watts(30)), road, Instant(3000));
        assert_eq!(wheel.reckoned().map(|wheel| wheel.most), Some(USUAL_SPEED));
        // Known, it is reckoned on while they rest, until it stands: by the reckoning.
        for second in 4..200 {
            wheel.roll(Some(Watts(0)), road, Instant(second * 1000));
        }
        assert_eq!(wheel.speed(Instant(199_000)), Some(0.0));
        assert!(!wheel.stands(Instant(199_000)));
        wheel.turn(MetresPerSecond(0.4), 0.0, Instant(198_000));
        wheel.turn(MetresPerSecond(0.0), 0.0, Instant(199_000));
        assert!(wheel.stands(Instant(199_000)));
    }

    /// Who eases off still drives the wheel; the few watts of a drivetrain do not.
    #[test]
    fn legs_drive_the_wheel_with_a_part_of_what_its_road_takes() {
        for (power, road, drive) in [
            (0, 0.0, false),
            (4, 0.0, true),
            (4, 130.0, false),
            (20, 130.0, false),
            (40, 130.0, true),
            (45, 400.0, false),
            (55, 400.0, true),
        ] {
            assert_eq!(drives(Watts(power), road), drive, "{power} W of {road}");
        }
    }

    /// What it was before nobody knew the power says nothing of now.
    #[test]
    fn a_wheel_that_was_left_alone_is_reckoned_anew() {
        let power = Some(Watts(150));
        let mut wheel = Wheel::new(heavy());
        for second in 0..60 {
            wheel.roll(power, road, Instant(second * 1000));
        }
        assert!(!wheel.can_have(3.0));
        wheel.roll(power, road, Instant(120_000));
        assert!(wheel.reckoned().is_some_and(|wheel| wheel.least < 0.1));
        assert!(wheel.can_have(3.0));
    }

    /// Decisions may be seconds apart: what comes out is the same as if they were not.
    #[test]
    fn a_wheel_is_reckoned_on_in_small_steps() {
        let least = |apart: u64| {
            let mut wheel = Wheel::new(heavy());
            for at in (0..=6000).step_by(apart as usize) {
                wheel.roll(Some(Watts(500)), road, Instant(at));
            }
            wheel.reckoned().map_or(f64::NAN, |wheel| wheel.least)
        };
        assert!((least(3000) - least(100)).abs() < 0.01);
    }

    /// Nobody rides faster on a trainer than on the road.
    #[test]
    fn no_power_takes_a_wheel_beyond_what_is_possible() {
        let mut wheel = Wheel::new(heavy());
        for second in 0..120 {
            wheel.roll(Some(Watts(2000)), |_| 0.0, Instant(second * 1000));
        }
        let wheel = wheel.reckoned();
        assert_eq!(
            wheel.map(|wheel| (wheel.least, wheel.most)),
            Some((25.0, 25.0))
        );
    }

    #[test]
    fn a_wheel_slows_down_by_its_own_speed() {
        let mut wheel = Wheel::new(TrainerFigures::default());
        assert_eq!(wheel.is_slowing(Instant(0)), None);
        for (second, speed) in [(0, 11.0), (1, 10.9), (2, 10.8)] {
            wheel.turn(MetresPerSecond(speed), 0.0, Instant(second * 1000));
        }
        assert_eq!(wheel.is_slowing(Instant(2000)), Some(false));
        wheel.turn(MetresPerSecond(10.4), 0.0, Instant(3000));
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
