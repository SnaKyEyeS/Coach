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
//! else he goes through. It never costs him any speed but that of another shelter: what is pushed
//! and braked goes by the wheel and by his power, whatever his line.

use serde::{Deserialize, Serialize};

use super::bot::Moment;
use super::drive::Wheel;
use super::lane::Lane;
use super::sight::{Sight, Wheels};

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

/// Over how long his power is smoothed, in seconds.
const SMOOTHED_OVER: f64 = 0.6;
/// Over how long it is taken together to know what he usually gives, in seconds.
const USUAL_OVER: f64 = 40.0;
/// [`SMOOTHED_OVER`] for what the wheel takes.
const NEED_SMOOTHED_OVER: f64 = 1.5;

/// The part of the number he reads that is for gaining and losing speed rises over so many
/// seconds, and falls over so many. Slowly, as it is what makes the number jump; but sooner up
/// than down: who is told too late that his wheel speeds up loses it, and a few watts too many
/// cost him little. Of 300 simulated riders who rode 4 km by the number alone, among 8 bots,
/// 279 were with the first at the end; 249 with a number that is hardly smoothed, and 155 with
/// 5 s both ways.
const TOLD_UP_OVER: f64 = 3.0;
const TOLD_DOWN_OVER: f64 = 10.0;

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

/// The state of it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Hold {
    stance: Stance,
    wheel: Option<usize>,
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
    /// The same as he is told it: at a steady speed, and besides for the changes of it.
    told_w: Option<(f64, f64)>,
    /// For how long he has given clearly more, and clearly less, in seconds.
    more_s: f64,
    less_s: f64,
    line_m: f64,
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
            kept_j: 0.0,
            pushed_j: 0.0,
            braked_j: 0.0,
            power_w: 0.0,
            usual_w: 0.0,
            need_w: 0.0,
            wind_w: 0.0,
            takes_w: 0.0,
            told_w: None,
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
            self.told_w(),
        ];
        self.wheel.is_none_or(|wheel| wheel < riders)
            && (0.0..=MOST_KEPT).contains(&self.kept_j)
            && [self.pushed_j, self.braked_j]
                .iter()
                .all(|work| (0.0..=MOST_J).contains(work))
            && powers.iter().all(|watts| (0.0..=MOST).contains(watts))
            && [self.more_s, self.less_s]
                .iter()
                .all(|seconds| (0.0..=10.0).contains(seconds))
            && lane.has(self.line_m)
    }

    /// Whether he rides without a wheel, or goes past one.
    pub(super) fn is_in_the_wind(&self) -> bool {
        self.wheel.is_none() || self.stance == Stance::Passing
    }

    /// The wheel he holds, or is lined up behind.
    pub(super) fn wheel(&self) -> Option<usize> {
        self.wheel
    }

    /// What it takes to stay on that wheel, in watts, for him to read: with what it gains and
    /// loses in speed, and smoother than what the holding goes by.
    pub(super) fn told_w(&self) -> f64 {
        let (steady_w, changing_w) = self.told_w.unwrap_or((0.0, 0.0));
        (steady_w + changing_w).max(0.0)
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
        self.wheel = sight.free_wheel(Wheels::All, within, before);
        let is_new = self.wheel != before;
        let wheel = self
            .wheel
            .and_then(|index| sight.riders.get(index))
            .map(|seen| (sight.wheel(seen), seen.place.aside_m));
        self.compare(at, power_w, wheel.map(|(wheel, _)| wheel), is_new, step_s);
        self.stance = match wheel {
            Some((wheel, _)) => self.behind(at.rolling.speed, &wheel),
            None => self.in_front(at),
        };

        self.line_m = self.line(sight, wheel);
        let (push_w, braking_n) = match (self.stance, wheel) {
            (Stance::Holding, Some((wheel, _))) => self.forces(at, power_w, &wheel, step_s),
            _ => (0.0, 0.0),
        };
        Help {
            push_w,
            braking_n,
            line_m: self.line_m,
        }
    }

    /// The line that is taken for him, now that his stance is known: the only place where one is
    /// chosen, and it changes nothing but his line and with it his shelter.
    ///
    /// First where he belongs, on a wheel or beside the bunch or wherever the road is open; then
    /// the nearest line to that on which nobody is beside him, nor will be when he gets there.
    /// If there is none he goes where he belongs, through whoever is there.
    fn line(&self, sight: &Sight<'_>, wheel: Option<(Wheel, f64)>) -> f64 {
        let mine = sight.mine();
        // Who stands is ridden around, and is not to dance in front of the others.
        if mine.speed < 1.0 {
            return mine.place.aside_m;
        }
        let behind = match (self.stance, wheel) {
            (Stance::Holding, Some((_, line_m))) => Some(line_m),
            // Up to a wheel for its shelter, unless he comes too fast for it.
            (Stance::Free, Some((wheel, line_m)))
                if wheel.gap_m > GAP && mine.speed - wheel.speed < FASTEST_IN =>
            {
                Some(line_m)
            }
            _ => None,
        };
        let belongs = behind.unwrap_or_else(|| match self.stance {
            Stance::FallingBack => sight.lane.beside_the_bunch(mine.place.aside_m),
            // Nobody to ride behind: where the first of a bunch rides, if that is free.
            Stance::Free if wheel.is_none() && sight.in_the_way(sight.file(None)).is_none() => {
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
            self.told_w = None;
            let parameters = rolling.parameters;
            let takes = parameters.power_at(rolling.speed, rolling.gradient, 0.0, 0.0);
            let less = (EASED * takes).max(AT_LEAST_W);
            self.more_s = count(self.more_s, self.power_w > takes, step_s);
            // Too little for this speed, and less than he has been giving: he eases off.
            let eases = self.power_w < takes - less && self.power_w < (1.0 - EASED) * self.usual_w;
            self.less_s = count(self.less_s, eases, step_s);
            return;
        };
        let need = |shelter: f64, gaining: f64| {
            let parameters = rolling.parameters;
            let power = parameters.power_at(wheel.speed, rolling.gradient, shelter, gaining);
            power.max(0.0)
        };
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
        // What makes the number jump is mostly the wheel's own ups and downs in speed. So these
        // are told slowly, and the rest at once: he is not to read of a gap too late.
        let steady_w = need(rolling.shelter, 0.0);
        let changing_w = need(rolling.shelter, wheel.gaining) - steady_w;
        let (told_steady_w, told_changing_w) = self.told_w.unwrap_or((steady_w, changing_w));
        let told_over = if changing_w > told_changing_w {
            TOLD_UP_OVER
        } else {
            TOLD_DOWN_OVER
        };
        let step =
            |told: f64, now: f64, over_s: f64| told + (now - told) * (step_s / over_s).min(1.0);
        self.told_w = Some((
            step(told_steady_w, steady_w, SMOOTHED_OVER),
            step(told_changing_w, changing_w, told_over),
        ));
        let enough = if self.stance == Stance::Passing {
            (STILL_MORE * self.wind_w).max(self.need_w + AT_LEAST_W / 4.0)
        } else {
            let more = (MORE * self.need_w).max(AT_LEAST_W);
            (self.need_w + more).max((1.0 + MORE_IN_THE_WIND) * self.wind_w)
        };
        let less = (LESS * self.takes_w).max(AT_LEAST_W);
        // Who sprints is not to wait.
        let times = (self.power_w - self.need_w) / (enough - self.need_w).max(1.0);
        let faster = (times / PLAINLY_MORE).clamp(1.0, 4.0);
        // Further away he is only closing the gap, unless he sprints.
        let is_there = self.stance == Stance::Passing
            || wheel.gap_m < THERE_WITHIN
            || self.power_w > SPRINTING * self.wind_w;
        let is_more = is_there && self.power_w > enough;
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

    /// With a wheel ahead.
    fn behind(&mut self, speed: f64, wheel: &Wheel) -> Stance {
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
            Stance::Holding if wheel.gap_m < ENDS_BEYOND => Stance::Holding,
            _ if (0.0..within).contains(&wheel.gap_m) && faster < FASTEST_IN => Stance::Holding,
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
            // Less and less, the surer it is that he wants to pass.
            let most = MOST_BRAKING * (1.0 - self.more_s / TO_PASS).max(0.0);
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
