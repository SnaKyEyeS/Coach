//! Drafting: how much of the air drag a rider feels among others.
//!
//! [`drag_share`] looks at where the others are and puts four things together:
//!
//! 1. **The wheels ahead.** Each rider ahead saves what [`BEHIND_ONE`] says for the gap,
//!    times what [`KEPT_ASIDE`] says for riding beside the line. They do not add up in
//!    full: the one that shelters most counts whole, the second a half, the third a
//!    third, and so on. That alone gives the known values along a line of riders.
//! 2. **The riders level with him**, who cost a little ([`BESIDE`]).
//! 3. **The riders behind**: one right behind helps the one in front a little
//!    ([`PUSH`]), a bunch behind helps more ([`BUNCH_BEHIND`]).
//! 4. **The bunch around him.** With riders ahead on both sides one is shut in, and the
//!    drag that is left is halved ([`SHUT_IN`]). The side with fewer of them counts: at
//!    the edge of a bunch, and in a line, this does nothing.
//!
//! Every part of it is made of straight lines between known points, so that nothing
//! jumps when riders move: a trainer follows the result.
//!
//! # Where the numbers come from
//!
//! They are chosen (2026-12-24), on the cautious side of measurements that disagree
//! widely:
//! - behind one rider, and by place in a line: Blocken et al. 2018 (a line of nine),
//!   Blocken et al. 2013 and Spoelstra 2020 (pairs), Barry et al. 2015 (four riders);
//!   close behind at most the 35 % saved of Kyle 1979;
//! - offset to the side, riding level, and the gain of the one in front: Barry et al.
//!   2014, "The effect of spatial position on the aerodynamic interactions between
//!   cyclists", Procedia Engineering 72, 774-779, a pair in a wind tunnel;
//! - in a bunch: Blocken et al. 2018 (121 riders), and well above what they found, for a
//!   bunch here has 21 at most.
//!
//! Constants marked "fitted" were not measured by anybody: they are set so that a made-up
//! bunch of 20 comes out as wanted.

use serde::{Deserialize, Serialize};

use super::curve::{Curve, value_at};
use crate::physics::RidingParameters;
use crate::units::{GradePercent, MetresPerSecond};

/// Length of a bicycle in metres, from the front of one wheel to the back of the other. A
/// round number for a road bicycle.
pub const BICYCLE_LENGTH: f64 = 1.7;

/// Share of the drag felt behind a single rider, by the gap between the wheels in metres.
const BEHIND_ONE: Curve = &[
    (0.5, 0.65),
    (1.0, 0.70),
    (2.0, 0.75),
    (3.0, 0.80),
    (5.0, 0.85),
    (10.0, 0.93),
    (20.0, 1.0),
];
/// Share of that saving which is kept, by the offset to the side in metres.
const KEPT_ASIDE: Curve = &[
    (0.0, 1.0),
    (0.1, 0.88),
    (0.2, 0.63),
    (0.3, 0.38),
    (0.5, 0.18),
    (1.0, 0.0),
];
/// The most that the wheels ahead save together. A line of 21 riders comes close to it.
/// Fitted.
const MOST_AHEAD: f64 = 0.50;

/// Drag added by a rider who is level, by the distance to him in metres. Nearer than 0.5 m
/// two riders would touch; it goes to nothing there, so that one who is ridden through is
/// no wall.
const BESIDE: Curve = &[
    (0.0, 0.0),
    (0.5, 0.07),
    (0.75, 0.04),
    (1.0, 0.01),
    (1.5, 0.0),
];
/// How much of that is left, by how far he is ahead or behind in metres.
const BESIDE_ALONG: Curve = &[(0.0, 1.0), (0.75, 0.0)];
/// The most drag that is added: one rider on either side, 0.5 m away.
const MOST_BESIDE: f64 = 0.14;

/// What riders right behind save the one in front.
const PUSH: f64 = 0.02;
/// How much of it is there, by the gap in metres.
const PUSH_BY_GAP: Curve = &[(0.5, 1.0), (2.0, 0.0)];
/// The same by the offset to the side in metres, which hardly matters until there is
/// nobody behind any more. Fitted.
const PUSH_ASIDE: Curve = &[(1.0, 1.0), (2.0, 0.0)];

/// How much a rider counts as part of the bunch around another, by the gap in metres.
/// Fitted.
const BUNCH_BY_GAP: Curve = &[(5.0, 1.0), (10.0, 0.0)];
/// The same by the offset to the side in metres: one in the same line does not. Fitted.
const BUNCH_ASIDE: Curve = &[(0.2, 0.0), (0.4, 1.0), (2.0, 1.0), (3.0, 0.0)];
/// What a whole bunch behind saves the one in front, besides [`PUSH`]. Fitted to 0.90 at
/// the front of a bunch.
const BUNCH_BEHIND: f64 = 0.12;
/// So many riders behind are a whole bunch. Fitted.
const BUNCH_BEHIND_OF: f64 = 8.0;
/// What being shut in takes off the drag that is left, at most. Fitted to 0.35 inside a
/// bunch; at the back of it that gives 0.35 too, where 0.30 was wanted.
const SHUT_IN: f64 = 0.50;
/// So many riders ahead on either side shut one in fully. Fitted.
const SHUT_IN_BY: f64 = 2.0;

/// The least that [`drag_share`] can give.
pub const LEAST_SHARE: f64 = (1.0 - MOST_AHEAD - PUSH - BUNCH_BEHIND) * (1.0 - SHUT_IN);
/// The most that it can give: with a rider on either side.
pub const MOST_SHARE: f64 = 1.0 + MOST_BESIDE;

/// Where a rider is on the road: the foremost point of his bicycle.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Place {
    /// Distance along the road since the start, every lap counted.
    pub along_m: f64,
    /// How far he is to the right of the middle of the road; negative to the left.
    pub aside_m: f64,
}

impl Place {
    fn is_finite(self) -> bool {
        self.along_m.is_finite() && self.aside_m.is_finite()
    }
}

/// Share of the air drag that the rider at `me` feels among `others`: 1 alone, and from
/// [`LEAST_SHARE`] to [`MOST_SHARE`].
///
/// The order of `others` does not matter, not even to the last bit. The rider himself
/// may be among them: one at the very same place does nothing. Places that are not
/// finite numbers are passed over.
#[must_use]
pub fn drag_share(me: Place, others: &[Place]) -> f64 {
    if !me.is_finite() {
        return 1.0;
    }
    let mut others: Vec<Place> = others.iter().copied().filter(|p| p.is_finite()).collect();
    // Sums of floats depend on the order.
    others.sort_unstable_by(|a, b| {
        let along = a.along_m.total_cmp(&b.along_m);
        along.then(a.aside_m.total_cmp(&b.aside_m))
    });

    let mut savings = Vec::with_capacity(others.len());
    let (mut beside, mut push, mut behind) = (0.0, 0.0, 0.0);
    let (mut left, mut right) = (0.0, 0.0);
    for other in others {
        let ahead = other.along_m - me.along_m;
        let to_the_right = other.aside_m - me.aside_m;
        let (along, aside) = (ahead.abs(), to_the_right.abs());
        let gap = along - BICYCLE_LENGTH;
        // Level with one another nobody shelters anybody; it comes as one falls behind.
        let clear = (along / BICYCLE_LENGTH).min(1.0);
        let in_bunch = clear * value_at(BUNCH_BY_GAP, gap) * value_at(BUNCH_ASIDE, aside);

        beside += value_at(BESIDE, aside) * value_at(BESIDE_ALONG, along);
        if ahead > 0.0 {
            let saving = 1.0 - value_at(BEHIND_ONE, gap);
            savings.push(clear * saving * value_at(KEPT_ASIDE, aside));
            if to_the_right > 0.0 {
                right += in_bunch;
            } else {
                left += in_bunch;
            }
        } else {
            push += clear * value_at(PUSH_BY_GAP, gap) * value_at(PUSH_ASIDE, aside);
            behind += in_bunch;
        }
    }

    savings.sort_unstable_by(|a, b| b.total_cmp(a));
    let ahead: f64 = (1_u32..)
        .zip(savings)
        .map(|(rank, saving)| saving / f64::from(rank))
        .sum();
    let felt = 1.0 + beside.min(MOST_BESIDE)
        - ahead.min(MOST_AHEAD)
        - PUSH * push.min(1.0)
        - BUNCH_BEHIND * (behind / BUNCH_BEHIND_OF).min(1.0);
    let shut_in = (left.min(right) / SHUT_IN_BY).min(1.0);
    felt * (1.0 - SHUT_IN * shut_in)
}

/// How much lower a gradient the shelter is worth: the force saved, over the weight.
///
/// A trainer that simulates a road knows nothing of the other riders. Told a gradient
/// lower by this much, it brakes less by the force that the shelter saves. Below 0 where
/// the others cost force; 0 for a share that is not a number.
#[must_use]
pub fn gradient_saved(
    drag_share: f64,
    speed: MetresPerSecond,
    parameters: &RidingParameters,
) -> GradePercent {
    let saved = (1.0 - drag_share).clamp(-1.0, 1.0);
    let percent = saved * parameters.air_drag_per_weight(speed) * 100.0;
    GradePercent(if percent.is_finite() {
        percent as f32
    } else {
        0.0
    })
}

#[cfg(test)]
mod tests;
