//! Automatic shifting.
//!
//! It goes by the cadence of the legs, so it does not depend on how well the trainer
//! follows. A shift does not change that cadence at
//! once: the flywheel and the rider need some seconds. Therefore what the last shifts
//! have still to bring is counted in, or it would shift again and again meanwhile.
//!
//! It shifts by one gear when the cadence is further from the preferred one than half
//! a step of the gears plus a margin. After the shift the cadence is then within the
//! margins on the other side, so on a constant road there is no way back: it cannot
//! hunt.
//!
//! What it knows besides makes it wait or hurry, and never shifts by itself: where the
//! road steepens, now or in the next seconds, it shifts down earlier and does not shift
//! up; just before the road eases it does not shift down. In a surge of power it leaves
//! the gear alone unless the legs spin out or slow down. While the legs still speed up,
//! as at a standing start, it does not shift down.

use crate::units::{GradePercent, Instant, Rpm, Watts};

/// How soon it shifts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Eagerness {
    /// Seldom: the cadence may wander further.
    Calm,
    /// In between.
    #[default]
    Normal,
    /// Soon: the cadence is kept closely.
    Eager,
}

impl Eagerness {
    /// The margin, as a ratio of cadences: 7, 4 and 2 rpm at 85.
    fn margin(self) -> f64 {
        match self {
            Self::Calm => 0.08,
            Self::Normal => 0.05,
            Self::Eager => 0.03,
        }
    }

    /// How long the cadence must have been too high, and the least time from one shift to
    /// one up; down it takes less than half of either.
    fn patience(self) -> (u64, u64) {
        match self {
            Self::Calm => (3000, 6000),
            Self::Normal => (2000, 4000),
            Self::Eager => (1000, 3000),
        }
    }
}

/// The margin where the road steepens: a gear is left before it is too hard.
const MARGIN_STEEPENING: f64 = 0.02;
/// How long the cadence must have been too low, and the least time from one shift to one
/// down.
const LOW_FOR_MS: u64 = 1000;
const DOWN_AFTER_MS: u64 = 1000;
/// How long a gear the rider chose is left alone.
const RIDER_HOLD_MS: u64 = 10_000;
/// Unless the legs get as slow as this: then for less long.
const STALLING: f32 = 60.0;
const STALLING_HOLD_MS: u64 = 3000;
/// Time constant with which the cadence follows a shift.
const SETTLING_MS: f64 = 6000.0;
/// The part of it that counts while the legs still slow down.
const SLOWING_SHARE: f64 = 0.4;
/// The road steepens if it is so much steeper than so long ago.
const STEEPER: f32 = 0.5;
const STEEPER_THAN_MS: u64 = 5000;
/// Or if it will be so much steeper in the next seconds.
const STEEPER_AHEAD: f32 = 1.5;

/// So much more than the average of the last seconds is a surge.
const SURGE: f64 = 1.3;
const SURGE_OVER_MS: u64 = 20_000;
/// In one, a cadence this much over the preferred one is spinning out.
const SPINNING: f64 = 1.25;

/// Which way to shift.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Way {
    Up,
    Down,
}

/// What it decides from.
#[derive(Debug, Clone, Copy)]
pub(super) struct Circumstances {
    /// Of legs that push; none while coasting.
    pub(super) cadence: Option<Rpm>,
    pub(super) is_slowing: bool,
    pub(super) is_speeding_up: bool,
    pub(super) grade: GradePercent,
    /// Of the road in the next seconds, if it is known.
    pub(super) ahead: Option<GradePercent>,
    /// Natural logarithm of the ratio of the next gear to this one, if there is one it
    /// may shift to. Positive, both ways.
    pub(super) step_up: Option<f64>,
    pub(super) step_down: Option<f64>,
}

#[derive(Debug, Clone)]
pub(super) struct Automatic {
    preferred: f64,
    eagerness: Eagerness,
    /// Since when a shift is wanted, and which way.
    wanted: Option<(Way, Instant)>,
    shifted_at: Option<Instant>,
    /// By the rider.
    is_held: bool,
    /// Logarithm of the change of cadence that the shifts before `shifted_at` had still
    /// to bring then.
    owed: f64,
    grades: Vec<(GradePercent, Instant)>,
    powers: Vec<(Watts, Instant)>,
}

impl Automatic {
    pub(super) fn new(preferred: Rpm, eagerness: Eagerness) -> Self {
        Self {
            preferred: f64::from(preferred.0).max(1.0),
            eagerness,
            wanted: None,
            shifted_at: None,
            is_held: false,
            owed: 0.0,
            grades: Vec::new(),
            powers: Vec::new(),
        }
    }

    pub(super) fn power(&mut self, watts: Watts, at: Instant) {
        self.powers
            .retain(|&(_, taken)| at.millis_since(taken) <= SURGE_OVER_MS);
        self.powers.push((watts, at));
    }

    /// Whether the last three readings are far above the average of the seconds before.
    fn is_surging(&self) -> bool {
        const NOW: usize = 3;
        let average = |powers: &[(Watts, Instant)]| {
            powers.iter().map(|(watts, _)| watts.as_f64()).sum::<f64>() / powers.len() as f64
        };
        let Some(split) = self.powers.len().checked_sub(NOW).filter(|&at| at >= NOW) else {
            return false;
        };
        let (before, now) = self.powers.split_at(split);
        average(now) > average(before) * SURGE
    }

    /// The gear was changed, which will bring the cadence to `ratio` times what it is.
    pub(super) fn shifted(&mut self, ratio: f64, by_rider: bool, now: Instant) {
        self.owed = self.owed_at(now) + ratio.ln();
        self.shifted_at = Some(now);
        self.is_held = by_rider;
        if by_rider {
            self.wanted = None;
        }
    }

    fn owed_at(&self, now: Instant) -> f64 {
        self.shifted_at.map_or(0.0, |at| {
            self.owed * (-(now.millis_since(at) as f64) / SETTLING_MS).exp()
        })
    }

    /// Whether to shift now, and which way: by one gear.
    pub(super) fn decide(&mut self, on: &Circumstances, now: Instant) -> Option<Way> {
        let ahead = on.ahead.map_or(0.0, |ahead| ahead.0 - on.grade.0);
        let is_steepening = self.is_steepening(on.grade, now) || ahead >= STEEPER_AHEAD;
        let cadence = on.cadence.filter(|rpm| rpm.0 > 0.0);
        let way = cadence.and_then(|cadence| self.way(on, cadence, is_steepening, ahead, now));
        let (Some(way), Some(cadence)) = (way, cadence) else {
            self.wanted = None;
            return None;
        };
        let since = match self.wanted {
            Some((wanted, since)) if wanted == way => since,
            _ => {
                self.wanted = Some((way, now));
                now
            }
        };
        let (lasts, after) = match way {
            Way::Down => (LOW_FOR_MS, DOWN_AFTER_MS),
            Way::Up => self.eagerness.patience(),
        };
        let after = match self.is_held {
            true if way == Way::Down && cadence.0 < STALLING => STALLING_HOLD_MS,
            true => RIDER_HOLD_MS,
            false => after,
        };
        let is_rested = self
            .shifted_at
            .is_none_or(|at| now.millis_since(at) >= after);
        (is_rested && now.millis_since(since) >= lasts).then_some(way)
    }

    /// Which way the cadence calls for, if that is not better left alone.
    fn way(
        &self,
        on: &Circumstances,
        cadence: Rpm,
        is_steepening: bool,
        ahead: f32,
        now: Instant,
    ) -> Option<Way> {
        let ratio = f64::from(cadence.0) / self.preferred;
        let owed = self.owed_at(now);
        let off = ratio.ln() + owed;
        // Legs that slow down in spite of easier gears will not get all that those promise.
        let off_low = if on.is_slowing && owed > 0.0 {
            ratio.ln() + owed * SLOWING_SHARE
        } else {
            off
        };
        let margin = self.eagerness.margin();
        let low = if is_steepening {
            margin.min(MARGIN_STEEPENING)
        } else {
            margin
        };
        let is_surging = self.is_surging();
        if on.step_down.is_some_and(|step| off_low < -step / 2.0 - low) {
            let is_easing = ahead <= -STEEPER_AHEAD && cadence.0 >= STALLING;
            let is_left = on.is_speeding_up || is_easing || (is_surging && !on.is_slowing);
            (!is_left).then_some(Way::Down)
        } else if on.step_up.is_some_and(|step| off > step / 2.0 + margin) {
            let is_left = on.is_slowing || is_steepening || (is_surging && ratio < SPINNING);
            (!is_left).then_some(Way::Up)
        } else {
            None
        }
    }

    fn is_steepening(&mut self, grade: GradePercent, now: Instant) -> bool {
        self.grades
            .retain(|&(_, at)| now.millis_since(at) <= STEEPER_THAN_MS);
        self.grades.push((grade, now));
        let least = self.grades.iter().map(|(grade, _)| grade.0);
        grade.0 - least.fold(f32::INFINITY, f32::min) >= STEEPER
    }
}
