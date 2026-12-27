//! What there is to see of a race: numbers for screens and for the ride, nothing kept.

use core::time::Duration;

use super::{HUMAN, Race, front_to_back};
use crate::race::groups::Groups;
use crate::race::hold::Stance;
use crate::race::lead_car::LENGTH_M;
use crate::race::pace::PaceState;
use crate::race::result::{Ranked, RiderId, ranking};
use crate::race::shelter::{BICYCLE_LENGTH, Place};
use crate::units::{GradePercent, Metres, MetresPerSecond, Watts};

/// A rider as others see him, in numbers.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RiderView {
    /// His place in the race, his distance, and his time once he has finished.
    pub ranked: Ranked,
    /// Where he is on the road.
    pub place: Place,
    /// His speed in m/s.
    pub speed: f64,
    /// His power.
    pub power: Watts,
    /// The share of the air drag that the others save him; below 0 level with another.
    pub shelter: f64,
    /// His group, counted from the front of the race; none once he has finished.
    pub group: Option<usize>,
    /// How far behind the first of the race he is: in metres, 0 once he has finished, ...
    pub gap_m: f64,
    /// ... and in seconds.
    pub gap_s: f64,
}

/// What the ride needs to know about the human.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HumanView {
    /// Where he is on the course, in metres from its beginning, every lap counted: what the
    /// gradient, the ranking and the finish go by.
    pub along_m: f64,
    /// How far he has ridden, in metres: from his own place at the start, which may be some
    /// metres along the course.
    pub ridden_m: f64,
    /// His speed.
    pub speed: MetresPerSecond,
    /// How far he has climbed since his start.
    pub climbed: Metres,
    /// The gradient of the road where he is.
    pub gradient: GradePercent,
    /// The share of the air drag that the others save him; below 0 level with another.
    pub shelter: f64,
    /// Whether he is kept on a wheel, or goes past.
    pub stance: Stance,
    /// The wheel that he is behind, in its line and with a gap: he holds it, or is lined up behind
    /// it. None while he is beside it or on his way to it.
    pub wheel: Option<WheelView>,
    /// What the account of holding a wheel has in it, in joules.
    pub kept_j: f64,
    /// What was added to his work since the start to hold a wheel, in joules ...
    pub pushed_j: f64,
    /// ... and what the brakes took off his motion.
    pub braked_j: f64,
}

/// The neutral roll-out before the race, while it lasts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RollOutView {
    /// How far the first of the field still have to go to kilometre zero, in metres.
    pub left_m: f64,
    /// The field stands and waits for the human, who does not pedal.
    pub waits: bool,
    /// How the human is to the pace.
    pub pace: PaceView,
}

/// Where the human is between "the field waits for him" and "held behind the car", from 0 to 1. On the
/// pace is [`ON_PACE`](crate::race::pace::ON_PACE); how it is made is in [`pace`](crate::race::pace).
/// It is for him to read: the ride makes no order of it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PaceView {
    /// The number.
    pub value: f64,
    /// What it means. It changes a little beyond an end of the band and back a little within, so that
    /// it does not go back and forth.
    pub state: PaceState,
}

/// The lead car of a neutral roll-out: from the grid on, and after the flag until it is out of
/// sight.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LeadCarView {
    /// Where its rear is.
    pub rear: Place,
    /// How long it is, in metres.
    pub length_m: f64,
    /// How far its rear is ahead of the human's front wheel, in metres along the road.
    pub ahead_m: f64,
    /// Its speed in m/s.
    pub speed: f64,
    /// Whether the flag has dropped and it drives away.
    pub is_leaving: bool,
}

/// The wheel that the human rides behind.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WheelView {
    /// Whose it is.
    pub rider: RiderId,
    /// How far ahead it is, in metres.
    pub gap_m: f64,
    /// What it takes to stay there, in watts, smooth enough to read: to keep his speed in his
    /// air, gaining and losing as the wheel does, and to come up to its speed for one who has
    /// become slower. For him to read; the [`estimate`](crate::race::estimate::estimate) of his
    /// time rides by it too. The ride makes no order of it.
    pub power_w: f64,
}

impl Race {
    /// The neutral roll-out, until the flag drops; none in a race without one.
    #[must_use]
    pub fn roll_out(&self) -> Option<RollOutView> {
        let car = self.state.neutral()?;
        Some(RollOutView {
            left_m: car.left_m(self.state.riders.len()),
            waits: car.stands_for_him(),
            pace: PaceView {
                value: car.pace().value(),
                state: car.pace().state(),
            },
        })
    }

    /// The lead car, as long as it is there; never in a race without a roll-out.
    #[must_use]
    pub fn lead_car(&self) -> Option<LeadCarView> {
        let car = self.state.roll_out.as_ref()?.car()?;
        Some(LeadCarView {
            rear: car.rear,
            length_m: LENGTH_M,
            ahead_m: car.rear.along_m - self.state.riders[HUMAN].place().along_m,
            speed: car.speed,
            is_leaving: car.is_leaving,
        })
    }

    /// Where the race begins, in metres from the beginning of the course: 0, but after a roll-out on
    /// a road that is no loop.
    #[must_use]
    pub fn start_m(&self) -> f64 {
        self.state
            .roll_out
            .as_ref()
            .map_or(0.0, |car| car.start_m())
    }

    /// When the race began, as [`elapsed`](Self::elapsed) counts it: when the flag dropped, or at
    /// once without a roll-out. None before.
    #[must_use]
    pub fn began(&self) -> Option<Duration> {
        let has_begun = self.state.neutral().is_none();
        has_begun.then(|| Duration::from_millis(self.state.start_step().saturating_mul(100)))
    }

    /// The order of the race as it is now, the first one first; once it is over, the result.
    #[must_use]
    pub fn ranking(&self) -> Vec<Ranked> {
        let riders = self.state.riders.iter().enumerate();
        ranking(riders.map(|(index, rider)| {
            let distance_m = rider.bike.distance().0;
            (RiderId::at(index), rider.finished_s, distance_m)
        }))
    }

    /// Every rider, in the order of [`ranking`](Self::ranking).
    #[must_use]
    pub fn riders(&self) -> Vec<RiderView> {
        let state = &self.state;
        let seen = state.seen();
        let groups = Groups::new(&front_to_back(&seen), &seen);
        let ranking = self.ranking();
        let first = ranking.first().copied();
        let now_s = state.now_s();
        let view = |ranked: Ranked| {
            let index = ranked.rider.index();
            let rider = state.riders.get(index)?;
            let first_time_s = first.and_then(|first| first.time_s);
            let first_m = first.map_or(0.0, |first| first.distance_m);
            let (gap_m, gap_s) = match (rider.finished_s, first_time_s) {
                (Some(time_s), Some(first_s)) => (0.0, time_s - first_s),
                _ => {
                    let front_m = first_time_s.map_or(first_m, |_| state.finish_m);
                    let since = now_s - state.first_by.at(ranked.distance_m);
                    (front_m - ranked.distance_m, since)
                }
            };
            Some(RiderView {
                ranked,
                place: rider.place(),
                speed: rider.bike.state().speed_mps,
                power: Watts(rider.power_w),
                shelter: rider.shelter,
                group: groups.of(index),
                gap_m: gap_m.max(0.0),
                gap_s: gap_s.max(0.0),
            })
        };
        ranking.into_iter().filter_map(view).collect()
    }

    /// The groups on the road, the foremost first, and the foremost rider of each first.
    /// Who has finished is in none.
    #[must_use]
    pub fn groups(&self) -> Vec<Vec<RiderId>> {
        let seen = self.state.seen();
        let groups = Groups::new(&front_to_back(&seen), &seen);
        let riders = |group: &Vec<usize>| group.iter().map(|index| RiderId::at(*index)).collect();
        groups.all().iter().map(riders).collect()
    }

    /// The human, for the ride and its trainer.
    #[must_use]
    pub fn human(&self) -> HumanView {
        let hold = &self.state.hold;
        let rider = &self.state.riders[HUMAN];
        let along_m = rider.bike.distance().0;
        let ahead = hold.wheel().and_then(|index| {
            let wheel = self.state.riders.get(index)?;
            Some(WheelView {
                rider: RiderId::at(index),
                gap_m: wheel.bike.distance().0 - along_m - BICYCLE_LENGTH,
                power_w: hold.told_w(),
            })
        });
        let (pushed_j, braked_j) = hold.done_j();
        HumanView {
            along_m,
            ridden_m: along_m - self.state.human_start_m,
            speed: rider.bike.speed(),
            climbed: rider.bike.climbed(),
            gradient: self.road.gradient(along_m),
            shelter: rider.shelter,
            stance: hold.stance(),
            wheel: ahead,
            kept_j: hold.kept_j(),
            pushed_j,
            braked_j,
        }
    }
}
