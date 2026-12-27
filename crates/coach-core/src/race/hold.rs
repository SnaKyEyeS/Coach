//! Holding a wheel, for the rider on the trainer.
//!
//! On the road one stays behind another without thinking about it: a little less on the
//! pedals, a finger on the brakes. On a trainer there is neither brake nor anything to see
//! the gap by, so the app does it for him. His power stays his own business: he holds the
//! wheel if he gives what it takes or somewhat more, passes if he gives clearly more, and
//! loses it if he gives clearly less.
//!
//! Clearly more is what makes him faster than the other *out in the wind*. In a fast bunch a
//! wheel takes 140 W and the wind beside it 230: with 200 W he would come out, stall, and be
//! gone; so he stays where he is, and the brakes take the rest.
//!
//! **There is no free energy in it.** What is taken off his speed goes into a small account,
//! and what is added comes out of it. The account starts empty, is never below zero and
//! holds [`MOST_KEPT`] at most. What was taken is measured on the bicycle itself, as the
//! difference to its speed without it, so no error of a formula can fill the account.
//!
//! The app also chooses his line, for he cannot steer. That goes for the front of a bunch
//! too: when he has done his turn there he eases off, and that is the sign to take him aside
//! and let the others by, as every rider does; at their end there is a wheel for him. Where
//! somebody would be beside him he gets the nearest line on which nobody is, if there is one, and
//! else he goes through.
//!
//! **While it is neutral**, behind a lead car, it is the same, up to the car. Who gives clearly more goes
//! past; it has to be clearly more than the easy pace takes, too. At the front the app takes him right
//! behind the car, where he is held as behind a wheel. Who gives too much for the wheel that he is on
//! and too little to go past is held there, and the brakes take all of it, for nobody is in a hurry.
//!
//! **Behind a wheel** is in its line and with a gap ([`is_behind`]), and that one condition is for
//! everything: only there is he pushed and braked, is he [`Stance::Holding`], and is he told of the
//! wheel and of what it takes. Where the app takes him out of its line, or he comes beside it, the
//! help ends and he rides as his legs take him, sheltered or not: nobody beside him ever brakes
//! him. He still follows that wheel, and is brought back behind it as soon as there is room.
//!
//! **Whom he follows** is the best wheel within reach ([`Sight::free_wheel`]), unless he has been
//! sitting behind one for [`SETTLED`]: then it is that one ([`Sight::sits_behind`]). Whoever is
//! behind somebody rides as that one does, whatever would be better further on.

use serde::{Deserialize, Serialize};

use super::bot::Moment;
use super::drive::Wheel;
use super::lane::Lane;
use super::lead_car::ASIDE_M;
use super::shelter::Place;
use super::sight::{Seen, Sight, Wheels, is_behind};

/// The most that the account holds, in joules: a second and a half of riding.
pub(super) const MOST_KEPT: f64 = 300.0;

/// The gap that is held, in metres.
const GAP: f64 = 0.8;
/// Holding begins within this gap, in metres, or a little earlier when he comes fast ...
const BEGINS_WITHIN: f64 = 2.5;
/// ... with so much less speed for every second, in m/s; but not if he is faster than the
/// wheel by more than this, in m/s.
const COMING_IN: f64 = 0.4;
const FASTEST_IN: f64 = 2.5;
/// It ends beyond this gap, in metres.
const ENDS_BEYOND: f64 = 4.0;
/// He is lined up behind a wheel within this gap, in metres.
const LINED_UP_WITHIN: f64 = 15.0;

/// The most that is taken off, in newtons, and added, in watts.
const MOST_BRAKING: f64 = 60.0;
const MOST_PUSH: f64 = 200.0;
/// While it is neutral they take off whatever is too much. No more than two good brakes can, in newtons.
const MOST_WHILE_NEUTRAL: f64 = 400.0;

/// Clearly more is this share more than what the wheel takes, and this share more than what
/// its speed takes in the wind ...
const MORE: f64 = 0.20;
const MORE_IN_THE_WIND: f64 = 0.06;
/// ... clearly less is this share less than what the wheel takes ...
const LESS: f64 = 0.25;
/// ... and either is at least so many watts: down a hill a wheel takes nearly none.
const AT_LEAST_W: f64 = 40.0;
/// It has to last so long, in seconds, for him to pass, and to let go: a dropout of a
/// second does not lose a wheel.
const TO_PASS: f64 = 1.2;
const TO_LET_GO: f64 = 2.5;
/// More power than the wheel takes means passing only this near behind it, in metres.
const THERE_WITHIN: f64 = 1.6;
/// ... unless it is this many times what the wheel's speed takes in the wind.
const SPRINTING: f64 = 1.7;
/// With more than so many times what it needs to pass, that time is the shorter, down to a
/// quarter of it.
const PLAINLY_MORE: f64 = 2.0;
/// Who passes goes on until he gives less than this share of what it takes in the wind, for
/// [`TO_PASS`]. Below 1 + [`MORE_IN_THE_WIND`], so that it does not go back and forth.
const STILL_MORE: f64 = 0.96;

/// Who gives this share less than his speed takes at the front, and than he usually gives,
/// for so many seconds, wants to go back.
const EASED: f64 = 0.20;
const TO_FALL_BACK: f64 = 1.5;
/// A wheel is his again when he is so near behind it, in metres.
const BACK_WITHIN: f64 = 1.5;

/// Who has been sitting behind somebody for so long, in seconds, follows him. Not at once: he, or
/// the other, may only be on the way across to another line.
const SETTLED: f64 = 1.0;

/// Over how long his power is smoothed, in seconds.
const SMOOTHED_OVER: f64 = 0.6;
/// Over how long it is taken together to know what he usually gives, in seconds.
const USUAL_OVER: f64 = 40.0;
/// [`SMOOTHED_OVER`] for what the wheel takes.
const NEED_SMOOTHED_OVER: f64 = 1.5;

/// Where he is slower than the wheel by now, for whatever reason, the number he reads brings him up
/// to its speed in so many seconds.
const CAUGHT_UP_IN: f64 = 3.0;
/// The parts of the number that are for gaining and losing speed are taken together over so many
/// seconds, as they are what makes it jump: a wheel pedals and freewheels by turns. Up and down
/// alike, or the number would be another than what it takes.
const TOLD_OVER: f64 = 4.0;
/// But over no more than this share of the race so far: at its start what it takes comes from
/// nothing in a second, and who is told so late loses the row ahead.
const TOLD_SHARE: f64 = 0.5;
/// Two wheels go together if their speeds differ by less than this, in m/s, as in a bunch.
const TOGETHER: f64 = 1.0;

/// What the rider on the trainer does about the wheel ahead.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stance {
    /// He rides by himself.
    Free,
    /// He is kept on a wheel.
    Holding,
    /// He goes past.
    Passing,
    /// He was at the front, has eased off, and lets the others by.
    FallingBack,
}

/// How much more than what is needed is clearly more, in watts.
pub(super) fn clearly_more(need_w: f64) -> f64 {
    (MORE * need_w).max(AT_LEAST_W)
}

/// The state of it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Hold {
    stance: Stance,
    /// The one he follows, whether he is behind it or on his way there ...
    wheel: Option<usize>,
    /// ... and whether he is behind it: see [`is_behind`].
    is_behind: bool,
    /// The one he sits behind, whether he follows him or not, and for how long, in seconds.
    sits: Option<(usize, f64)>,
    kept_j: f64,
    /// All that was ever added, and taken off, since the start.
    pushed_j: f64,
    braked_j: f64,
    power_w: f64,
    /// The same over a longer time.
    usual_w: f64,
    /// What the wheel takes, and what its speed takes in the wind.
    need_w: f64,
    wind_w: f64,
    /// What it takes to do just as the wheel does, faster or slower.
    takes_w: f64,
    /// The same as he is told it; none while he follows nobody.
    told: Option<Told>,
    /// For how long he has given clearly more, and clearly less, in seconds.
    more_s: f64,
    less_s: f64,
    line_m: f64,
}

/// What it takes to do as the wheel does, in its parts: at one moment, or as he is told it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Told {
    /// To keep his own speed in the air that he has there and on this gradient, in watts, ...
    steady_w: f64,
    /// ... for what the wheel gains in speed, below 0 for what it loses, ...
    gaining_w: f64,
    /// ... and to come up to its speed where he is slower.
    lacking_w: f64,
    /// How fast that wheel is, in m/s.
    wheel_speed: f64,
}

impl Told {
    /// A step further, in which it takes `now`, taken together over `over_s` seconds.
    ///
    /// Behind another wheel (`is_new`) what the last one gained counts on if the two go together,
    /// for a bunch gains and loses its speed as one; who rides away takes it along. If they do not,
    /// or there was none, it begins with what the new one gains, but not with what it loses:
    /// somebody who rolls past him and slows down is still faster than he. What he lacked to the
    /// speed of the last one is nothing to the next, and begins at nothing.
    fn next(before: Option<Self>, now: Self, is_new: bool, over_s: f64, step_s: f64) -> Self {
        let goes_on =
            |before: &Self| !is_new || (before.wheel_speed - now.wheel_speed).abs() < TOGETHER;
        let mut before = before.filter(goes_on).unwrap_or(Self {
            gaining_w: now.gaining_w.max(0.0),
            lacking_w: 0.0,
            ..now
        });
        if is_new {
            before.lacking_w = 0.0;
        }
        let step =
            |told: f64, now: f64, over_s: f64| told + (now - told) * (step_s / over_s).min(1.0);
        Self {
            steady_w: step(before.steady_w, now.steady_w, SMOOTHED_OVER),
            gaining_w: step(before.gaining_w, now.gaining_w, over_s),
            lacking_w: step(before.lacking_w, now.lacking_w, over_s),
            wheel_speed: now.wheel_speed,
        }
    }

    fn watts(&self) -> f64 {
        (self.steady_w + self.gaining_w + self.lacking_w).max(0.0)
    }

    /// Whether it may be so, with no power above `most_w`.
    fn is_sound(&self, most_w: f64) -> bool {
        // Faster than anything on wheels.
        const FASTEST: f64 = 1000.0;
        (0.0..=most_w).contains(&self.steady_w)
            && self.gaining_w.abs() <= most_w
            && (0.0..=most_w).contains(&self.lacking_w)
            && (0.0..=FASTEST).contains(&self.wheel_speed)
    }
}

/// What is done for him in a step.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Help {
    /// Added to his power, in whole watts.
    pub(super) push_w: f64,
    pub(super) braking_n: f64,
    pub(super) line_m: f64,
}

/// Counts up while something is so, and down while it is not.
fn count(seconds: f64, is_so: bool, step_s: f64) -> f64 {
    if is_so {
        (seconds + step_s).min(10.0)
    } else {
        (seconds - 2.0 * step_s).max(0.0)
    }
}

impl Hold {
    pub(super) fn new(line_m: f64) -> Self {
        Self {
            stance: Stance::Free,
            wheel: None,
            is_behind: false,
            sits: None,
            kept_j: 0.0,
            pushed_j: 0.0,
            braked_j: 0.0,
            power_w: 0.0,
            usual_w: 0.0,
            need_w: 0.0,
            wind_w: 0.0,
            takes_w: 0.0,
            told: None,
            more_s: 0.0,
            less_s: 0.0,
            line_m,
        }
    }

    pub(super) fn stance(&self) -> Stance {
        self.stance
    }

    /// Whether this may be the state of it among so many riders: as it is read from a file.
    pub(super) fn is_sound(&self, riders: usize, lane: Lane) -> bool {
        // More than any power: also what it would take to follow somebody who takes off.
        const MOST: f64 = 1e6;
        // And more work than any race has.
        const MOST_J: f64 = 1e12;
        let powers = [
            self.power_w,
            self.usual_w,
            self.need_w,
            self.wind_w,
            self.takes_w,
        ];
        self.wheel.is_none_or(|wheel| wheel < riders)
            && (self.is_behind || self.stance != Stance::Holding)
            && (self.wheel.is_some() || !self.is_behind)
            && self
                .sits
                .is_none_or(|(wheel, seconds)| wheel < riders && (0.0..=SETTLED).contains(&seconds))
            && (0.0..=MOST_KEPT).contains(&self.kept_j)
            && [self.pushed_j, self.braked_j]
                .iter()
                .all(|work| (0.0..=MOST_J).contains(work))
            && powers.iter().all(|watts| (0.0..=MOST).contains(watts))
            && self.told.is_none_or(|told| told.is_sound(MOST))
            && [self.more_s, self.less_s]
                .iter()
                .all(|seconds| (0.0..=10.0).contains(seconds))
            && lane.has(self.line_m)
    }

    /// Whether he rides without a wheel to follow, or goes past one. On his way to a wheel, or
    /// beside it for a moment, he goes with it.
    pub(super) fn is_in_the_wind(&self) -> bool {
        self.wheel.is_none() || self.stance == Stance::Passing
    }

    /// The wheel that he is behind, at whatever distance: the one he holds, if he holds one.
    pub(super) fn wheel(&self) -> Option<usize> {
        self.wheel.filter(|_| self.is_behind)
    }

    /// Looks where he is now. Who is not behind his wheel any more holds it no longer; it is still
    /// the one he follows, and he comes back to it if he can.
    ///
    /// Once at the start of a step, to know what to do, and once at its end, so that nothing is
    /// told of a wheel that was true a tenth of a second ago.
    pub(super) fn look(&mut self, me: Place, place: impl Fn(usize) -> Option<Place>) {
        let wheel = self.wheel.and_then(place);
        self.is_behind = wheel.is_some_and(|wheel| is_behind(me, wheel, self.is_behind));
        if self.stance == Stance::Holding && !self.is_behind {
            self.stance = Stance::Free;
        }
    }

    /// What it takes to stay on that wheel, in watts, for him to read and for the estimate of his
    /// time: to keep his speed, to come to that of the wheel and to gain and lose as it does, and
    /// smoother than what the holding goes by. Never below 0: behind a wheel that brakes his legs
    /// have nothing to do, and the brakes do the rest.
    pub(super) fn told_w(&self) -> f64 {
        self.told.map_or(0.0, |told| told.watts())
    }

    /// What is in the account, in joules.
    pub(super) fn kept_j(&self) -> f64 {
        self.kept_j
    }

    /// All that was added to his work since the start, and all that the brakes took, in joules.
    pub(super) fn done_j(&self) -> (f64, f64) {
        (self.pushed_j, self.braked_j)
    }

    /// What to do in a step of `step_s` seconds in which he gives `power_w`.
    pub(super) fn decide(&mut self, at: &Moment<'_>, power_w: f64, step_s: f64) -> Help {
        let sight = &at.sight;
        let before = self.wheel;
        let within = if self.stance == Stance::FallingBack {
            BACK_WITHIN
        } else {
            LINED_UP_WITHIN
        };
        self.wheel = self
            .settled(sight.sits_behind(within, before), step_s)
            .or_else(|| sight.free_wheel(Wheels::All, within, before));
        let is_new = self.wheel != before;
        self.is_behind &= !is_new;
        self.look(sight.mine().place, |index| {
            sight.riders.get(index).map(|seen| seen.place)
        });
        let followed = self.wheel.and_then(|index| sight.riders.get(index));
        let wheel = followed.map(|seen| sight.wheel(seen));
        self.compare(at, power_w, wheel, is_new, step_s);
        self.stance = match &wheel {
            Some(wheel) => self.with_a_wheel(at.rolling.speed, wheel),
            None => self.in_front(at),
        };

        self.line_m = self.line(sight, followed, at.car.is_some());
        let (push_w, braking_n) = match (self.stance, wheel) {
            (Stance::Holding, Some(wheel)) => self.forces(at, power_w, &wheel, step_s),
            _ => (0.0, 0.0),
        };
        Help {
            push_w,
            braking_n,
            line_m: self.line_m,
        }
    }

    /// The one whom he follows because he sits behind him: at once if he followed him before, and
    /// any other after a while.
    fn settled(&mut self, sits: Option<usize>, step_s: f64) -> Option<usize> {
        self.sits = sits.map(|wheel| {
            let since = self.sits.filter(|(before, _)| *before == wheel);
            let seconds = since.map_or(0.0, |(_, seconds)| seconds);
            (wheel, (seconds + step_s).min(SETTLED))
        });
        let (wheel, seconds) = self.sits?;
        (self.wheel == Some(wheel) || seconds >= SETTLED).then_some(wheel)
    }

    /// The line that is taken for him, now that his stance is known: the only place where one is
    /// chosen. His shelter depends on it, and whether he is behind a wheel; nothing else does.
    ///
    /// First where he belongs, on a wheel or beside the bunch or wherever the road is open; then
    /// the nearest line to that on which nobody is beside him, nor will be when he gets there.
    /// If there is none he goes where he belongs, through whoever is there.
    fn line(&self, sight: &Sight<'_>, followed: Option<&Seen>, is_neutral: bool) -> f64 {
        let mine = sight.mine();
        // Who stands is ridden around, and is not to dance in front of the others.
        if mine.speed < 1.0 {
            return mine.place.aside_m;
        }
        let behind = followed.filter(|wheel| match self.stance {
            Stance::Holding => true,
            // Up to it or back to it for its shelter, unless he comes too fast for it or is
            // beside it by now.
            Stance::Free => sight.wheel(wheel).gap_m > 0.0 && mine.speed - wheel.speed < FASTEST_IN,
            Stance::Passing | Stance::FallingBack => false,
        });
        let behind = behind.map(|wheel| wheel.place.aside_m);
        let belongs = behind.unwrap_or_else(|| match self.stance {
            Stance::FallingBack => sight.lane.beside_the_bunch(mine.place.aside_m),
            // Nobody but the car: right behind it.
            Stance::Free if followed.is_none() && is_neutral => ASIDE_M,
            // Nobody to ride behind: where the first of a bunch rides, if that is free.
            Stance::Free if followed.is_none() && sight.in_the_way(sight.file(None)).is_none() => {
                sight.file(None)
            }
            _ => sight.open_line(mine.speed + 0.5, self.line_m),
        });
        let follows = behind.and(self.wheel);
        sight
            .clear_line(belongs, self.line_m, follows)
            .unwrap_or(belongs)
    }

    /// His power against what the wheel takes, which is another one now if it `is_new`.
    /// Without a wheel, against what his own speed takes.
    fn compare(
        &mut self,
        at: &Moment<'_>,
        power_w: f64,
        wheel: Option<Wheel>,
        is_new: bool,
        step_s: f64,
    ) {
        self.power_w += (power_w - self.power_w) * (step_s / SMOOTHED_OVER).min(1.0);
        self.usual_w += (power_w - self.usual_w) * (step_s / USUAL_OVER).min(1.0);
        if is_new {
            (self.more_s, self.less_s) = (0.0, 0.0);
        }
        let rolling = &at.rolling;
        let Some(wheel) = wheel else {
            self.told = None;
            let parameters = rolling.parameters;
            // At the front one is in the wind, but not behind a car.
            let shelter = at.car.map_or(0.0, |_| rolling.shelter);
            let takes = parameters.power_at(rolling.speed, rolling.gradient, shelter, 0.0);
            let less = (EASED * takes).max(AT_LEAST_W);
            self.more_s = count(self.more_s, self.power_w > takes, step_s);
            // Too little for this speed, and less than he has been giving: he eases off.
            let eases = self.power_w < takes - less && self.power_w < (1.0 - EASED) * self.usual_w;
            self.less_s = count(self.less_s, eases, step_s);
            return;
        };
        let power_at = |speed: f64, shelter: f64, gaining: f64| {
            let parameters = rolling.parameters;
            let power = parameters.power_at(speed, rolling.gradient, shelter, gaining);
            power.max(0.0)
        };
        let need = |shelter: f64, gaining: f64| power_at(wheel.speed, shelter, gaining);
        let smooth = if is_new {
            1.0
        } else {
            (step_s / NEED_SMOOTHED_OVER).min(1.0)
        };
        // With what it takes to speed up along with the wheel, as after the start; but one that
        // slows down for a moment is no reason to pass. Whoever stops pedalling behind it then
        // does just what it takes.
        let gaining = wheel.gaining.max(0.0);
        self.need_w += (need(rolling.shelter, gaining) - self.need_w) * smooth;
        self.wind_w += (need(0.0, gaining) - self.wind_w) * smooth;
        self.takes_w += (need(rolling.shelter, wheel.gaining) - self.takes_w) * smooth;
        // If he is slower than it, the push brings him back as far as the account goes, and the
        // rest is for his legs. Without this no wheel would be held by the number: whatever he
        // once gave too little or too late would be missing for good.
        let lacking_w = (rolling.work_to(wheel.speed) - self.kept_j).max(0.0) / CAUGHT_UP_IN;
        let now = Told {
            // The air takes what it takes at his speed, not at that of the wheel: they are one
            // behind a wheel that he holds, and it is his own that does not jump.
            steady_w: power_at(rolling.speed, rolling.shelter, 0.0),
            gaining_w: need(rolling.shelter, wheel.gaining) - need(rolling.shelter, 0.0),
            lacking_w,
            wheel_speed: wheel.speed,
        };
        let over_s = TOLD_OVER.min(TOLD_SHARE * (at.now_s + step_s));
        self.told = Some(Told::next(self.told, now, is_new, over_s, step_s));
        // Behind a lead car it is slow at first, and nobody goes past for what is easy at its pace.
        let more_than_easy = at
            .car
            .map_or(0.0, |car| car.easy_w() + clearly_more(car.easy_w()));
        let enough = if self.stance == Stance::Passing {
            (STILL_MORE * self.wind_w.max(more_than_easy)).max(self.need_w + AT_LEAST_W / 4.0)
        } else {
            (self.need_w + clearly_more(self.need_w))
                .max((1.0 + MORE_IN_THE_WIND) * self.wind_w)
                .max(more_than_easy)
        };
        let less = (LESS * self.takes_w).max(AT_LEAST_W);
        // Who sprints is not to wait.
        let times = (self.power_w - self.need_w) / (enough - self.need_w).max(1.0);
        let faster = (times / PLAINLY_MORE).clamp(1.0, 4.0);
        // Further away he is only closing the gap, unless he sprints.
        let is_there = self.stance == Stance::Passing
            || wheel.gap_m < THERE_WITHIN
            || self.power_w > SPRINTING * self.wind_w;
        // And what only brings him up to its speed takes him past nobody.
        let is_more = is_there && self.power_w > enough + lacking_w;
        self.more_s = count(self.more_s, is_more, step_s * faster);
        self.less_s = count(self.less_s, self.power_w < self.takes_w - less, step_s);
    }

    /// Without a wheel ahead: at the front, or on the way back from there.
    fn in_front(&self, at: &Moment<'_>) -> Stance {
        let has_others = at.sight.behind() > 0;
        let is_back = self.stance == Stance::FallingBack && self.more_s < TO_PASS;
        if has_others && (is_back || self.less_s >= TO_FALL_BACK) {
            Stance::FallingBack
        } else {
            Stance::Free
        }
    }

    /// With a wheel to follow. He holds it only where he is behind it: beside it he is free, or
    /// goes past.
    fn with_a_wheel(&mut self, speed: f64, wheel: &Wheel) -> Stance {
        let faster = speed - wheel.speed;
        let within = BEGINS_WITHIN + faster.max(0.0).powi(2) / (2.0 * COMING_IN);
        match self.stance {
            Stance::Passing if self.more_s > 0.0 => Stance::Passing,
            _ if self.more_s >= TO_PASS => {
                // To the full, so that it takes as long to be over.
                self.more_s = TO_PASS;
                Stance::Passing
            }
            _ if self.less_s >= TO_LET_GO => Stance::Free,
            // By `look` he is behind it.
            Stance::Holding if wheel.gap_m < ENDS_BEYOND => Stance::Holding,
            _ if self.is_behind && wheel.gap_m < within && faster < FASTEST_IN => Stance::Holding,
            // Still beside it.
            Stance::FallingBack if wheel.gap_m <= 0.0 => Stance::FallingBack,
            _ => Stance::Free,
        }
    }

    /// The push and the brake that keep the gap, as far as they may.
    fn forces(&self, at: &Moment<'_>, power_w: f64, wheel: &Wheel, step_s: f64) -> (f64, f64) {
        let rolling = &at.rolling;
        let speed = rolling.speed;
        let gain = wheel.follow(speed, GAP, 1.0);
        let parameters = rolling.parameters;
        let (gradient, shelter) = (rolling.gradient, rolling.shelter);
        let missing = parameters.power_at(speed, gradient, shelter, gain) - power_w;
        if missing > 0.0 {
            let push = missing.min(MOST_PUSH).min(self.kept_j / step_s);
            (push.floor(), 0.0)
        } else {
            let braking = -missing * parameters.efficiency / speed.max(1.0);
            let most = if at.car.is_some() {
                MOST_WHILE_NEUTRAL
            } else {
                // Less and less, the surer it is that he wants to pass.
                MOST_BRAKING * (1.0 - self.more_s / TO_PASS).max(0.0)
            };
            (0.0, braking.min(most))
        }
    }

    /// Books what was done: the push came out of the account, and what the brakes took goes
    /// into it.
    pub(super) fn book(&mut self, pushed_j: f64, taken_j: f64) {
        let taken_j = taken_j.max(0.0);
        self.kept_j = (self.kept_j - pushed_j + taken_j).clamp(0.0, MOST_KEPT);
        self.pushed_j += pushed_j;
        self.braked_j += taken_j;
    }
}

#[cfg(test)]
mod tests;
