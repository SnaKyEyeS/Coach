//! Drafting: how much of the air drag the others save a rider.
//!
//! [`shelter`] looks at where they are and puts four things together:
//!
//! 1. **The wheels ahead.** Each rider ahead saves what [`BEHIND_ONE`] says for the gap,
//!    times what [`KEPT_ASIDE`] says for riding beside the line. They do not add up in
//!    full: the one that shelters most counts whole, the second a half, the third a
//!    third, and so on. That alone gives the known values along a line of riders.
//! 2. **The riders level with him**, who cost a little ([`BESIDE`]): as much as the one of
//!    them who costs most. What several cost together was not measured by anybody.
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
use crate::physics::LEAST_SHELTER;

/// Length of a bicycle in metres, from the front of one wheel to the back of the other. A
/// round number for a road bicycle.
pub const BICYCLE_LENGTH: f64 = 1.7;

/// Share of the drag saved behind a single rider, by the gap between the wheels in metres.
const BEHIND_ONE: Curve = &[
    (0.5, 0.35),
    (1.0, 0.30),
    (2.0, 0.25),
    (3.0, 0.20),
    (5.0, 0.15),
    (10.0, 0.07),
    (20.0, 0.0),
];
/// The most that a single rider ahead saves: right on his wheel.
pub const MOST_BEHIND_ONE: f64 = BEHIND_ONE[0].1;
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
    (0.5, -LEAST_SHELTER),
    (0.75, 0.04),
    (1.0, 0.01),
    (1.5, 0.0),
];
/// How much of that is left, by how far he is ahead or behind in metres.
const BESIDE_ALONG: Curve = &[(0.0, 1.0), (0.75, 0.0)];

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
/// What a whole bunch behind saves the one in front, besides [`PUSH`]. Fitted to 0.10 saved
/// at the front of a bunch.
const BUNCH_BEHIND: f64 = 0.12;
/// So many riders behind are a whole bunch. Fitted.
const BUNCH_BEHIND_OF: f64 = 8.0;
/// What being shut in takes off the drag that is left, at most. Fitted to 0.65 saved
/// inside a bunch; at the back of it that gives 0.65 too, where 0.70 was wanted.
const SHUT_IN: f64 = 0.50;
/// So many riders ahead on either side shut one in fully. Fitted.
const SHUT_IN_BY: f64 = 2.0;

/// The most that [`shelter`] can give. The least is [`LEAST_SHELTER`].
pub const MOST_FOUND: f64 = 1.0 - (1.0 - MOST_AHEAD - PUSH - BUNCH_BEHIND) * (1.0 - SHUT_IN);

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

/// Share of the air drag that `others` save the rider at `me`: 0 alone, 0.35 close behind a
/// wheel, below 0 level with another, and from [`LEAST_SHELTER`] to [`MOST_FOUND`].
///
/// The order of `others` does not matter, not even to the last bit. The rider himself
/// may be among them: one at the very same place does nothing. Places that are not
/// finite numbers are passed over.
#[must_use]
pub fn shelter(me: Place, others: &[Place]) -> f64 {
    if !me.is_finite() {
        return 0.0;
    }
    let mut others: Vec<Place> = others.iter().copied().filter(|p| p.is_finite()).collect();
    put_in_order(&mut others);
    shelter_among(me, others.into_iter())
}

/// So much of what the curve says at `x`. Of nothing it is nothing, and the curve is not asked:
/// most riders are too far away for most of the curves.
fn times(share: f64, curve: Curve, x: f64) -> f64 {
    if share > 0.0 {
        share * value_at(curve, x)
    } else {
        0.0
    }
}

/// From the back to the front. Sums of floats depend on the order.
pub(super) fn put_in_order(places: &mut [Place]) {
    places.sort_unstable_by(|a, b| {
        let along = a.along_m.total_cmp(&b.along_m);
        along.then(a.aside_m.total_cmp(&b.aside_m))
    });
}

/// The same as [`shelter`] for whoever asks for many riders: all places are finite, and `others`
/// come as [`put_in_order`] puts them.
pub(super) fn shelter_among(me: Place, others: impl Iterator<Item = Place>) -> f64 {
    let mut savings = Vec::with_capacity(others.size_hint().1.unwrap_or(0));
    let (mut beside, mut push, mut behind) = (0.0, 0.0, 0.0);
    let (mut left, mut right) = (0.0, 0.0);
    for other in others {
        let ahead = other.along_m - me.along_m;
        let to_the_right = other.aside_m - me.aside_m;
        let (along, aside) = (ahead.abs(), to_the_right.abs());
        let gap = along - BICYCLE_LENGTH;
        // Level with one another nobody shelters anybody; it comes as one falls behind.
        let clear = (along / BICYCLE_LENGTH).min(1.0);
        let in_bunch = times(clear * value_at(BUNCH_BY_GAP, gap), BUNCH_ASIDE, aside);

        let costs = times(value_at(BESIDE_ALONG, along), BESIDE, aside);
        beside = costs.max(beside);
        if ahead > 0.0 {
            let saving = value_at(BEHIND_ONE, gap);
            savings.push(times(clear * saving, KEPT_ASIDE, aside));
            if to_the_right > 0.0 {
                right += in_bunch;
            } else {
                left += in_bunch;
            }
        } else {
            push += times(clear * value_at(PUSH_BY_GAP, gap), PUSH_ASIDE, aside);
            behind += in_bunch;
        }
    }

    savings.sort_unstable_by(|a, b| b.total_cmp(a));
    let ahead: f64 = (1_u32..)
        .zip(savings)
        .map(|(rank, saving)| saving / f64::from(rank))
        .sum();
    let saved = ahead.min(MOST_AHEAD)
        + PUSH * push.min(1.0)
        + BUNCH_BEHIND * (behind / BUNCH_BEHIND_OF).min(1.0)
        - beside;
    let shut_in = (left.min(right) / SHUT_IN_BY).min(1.0);
    // Of what is left.
    saved + (1.0 - saved) * SHUT_IN * shut_in
}

#[cfg(test)]
mod tests;
