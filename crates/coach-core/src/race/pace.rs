//! How the person's pace is to the lead car's while the field rolls out: whether the field waits for him,
//! or he is held behind it, or neither.
//!
//! There is no power that he ought to give: the car goes at a pace, waits where a gap opens, and whoever
//! gives more is held. So nothing is told here of watts. What is told is **what the race does about
//! him**, as one number from 0 to 1, made of three things that it knows:
//!
//! - **The gap ahead of him**, to the next one or to the car. From [`CLOSE_M`] on he
//!   falls off, and it takes the number from the middle to the lower end of [`ON_PACE`] at
//!   [`LARGE`](super::roll_out::LARGE), which is where the car begins to go slower for him.
//! - **How much slower the car goes for him** than it would by itself. That takes it from there to 0:
//!   at half of its pace, or where it stands and waits.
//! - **What the brakes take of his power**, which are put on for him behind a wheel and behind the car.
//!   That takes it from the middle to the upper end, where they take as much as makes "clearly more" of a
//!   power wherever a wheel is held ([`hold`](super::hold)). Beyond that it goes only right behind the
//!   car, and to 1 at [`FAR_MORE`] times as much: on a wheel he may still go past, and is not held behind
//!   the car. Only his power counts: who rolls against the brakes down a hill without pedalling gives
//!   nothing too much.
//!
//! In the middle of [`ON_PACE`] he sits close behind somebody and the brakes have nothing to do.
//!
//! **It is steadied twice.** A wheel is held by small pushes and brakes in turn, and the car waits for a
//! tenth of a second here and there: the number is smoothed over [`SMOOTHED_OVER`]. And the word for it
//! ([`PaceState`]) changes a little beyond the ends of the band, and back only a little within.

use serde::{Deserialize, Serialize};

use super::hold;
use super::race::STEP_S;
use super::roll_out::LARGE;

/// The part of the number in which he is on the pace.
pub const ON_PACE: (f64, f64) = (0.3, 0.7);
/// Its middle: neither too little nor too much.
const MIDDLE: f64 = 0.5;

/// Up to this gap, in metres, he sits close behind.
pub(super) const CLOSE_M: f64 = 1.0;
/// The field is this share slower for him: then the number is 0.
const MUCH_SLOWER: f64 = 0.5;
/// So many times what is "clearly more" is taken by the brakes: then it is 1.
const FAR_MORE: f64 = 5.0;

/// Over how long the number is smoothed, in seconds.
const SMOOTHED_OVER: f64 = 2.0;
/// The word changes so far beyond an end of the band ...
const BEYOND: f64 = 0.02;
/// ... and back so far within. More where the field waits: a long one takes up the pace again in waves
/// of some ten seconds, and he is close to the next and off again with them.
const WITHIN_LOW: f64 = 0.08;
const WITHIN_HIGH: f64 = 0.04;

/// What the race does about his pace.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PaceState {
    /// The field goes slower for him, or stands: he gives less than the pace takes.
    FieldWaits,
    /// Neither.
    OnPace,
    /// He is right behind the car, gives more than that takes, and is held there.
    Held,
}

/// What it is made of in one step.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Signs {
    /// From whoever is ahead of him, or from the car, in metres.
    pub(super) gap_m: f64,
    /// By which share the car goes slower for him: 0 if it does not, 1 where it stands.
    pub(super) slower: f64,
    /// His power, how much of it the brakes take, and how much those that keep him off the car, in
    /// watts.
    pub(super) power_w: f64,
    pub(super) taken_w: f64,
    pub(super) by_the_car_w: f64,
}

/// It from one step to the next.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Pace {
    value: f64,
    state: PaceState,
}

impl Signs {
    /// The number as it is at this moment.
    fn value(&self) -> f64 {
        let (low, high) = ON_PACE;
        let falls_off = ((self.gap_m - CLOSE_M) / (LARGE - CLOSE_M)).clamp(0.0, 1.0);
        let waits = (self.slower / MUCH_SLOWER).clamp(0.0, 1.0);
        let more = |taken_w: f64| taken_w / hold::clearly_more(self.power_w - taken_w);
        let far_more = ((more(self.by_the_car_w) - 1.0) / (FAR_MORE - 1.0)).clamp(0.0, 1.0);
        let value = MIDDLE - (MIDDLE - low) * falls_off - low * waits
            + (high - MIDDLE) * more(self.taken_w).clamp(0.0, 1.0)
            + (1.0 - high) * far_more;
        value.clamp(0.0, 1.0)
    }
}

impl Pace {
    /// On the grid everybody waits for him.
    pub(super) fn on_the_grid() -> Self {
        Self {
            value: 0.0,
            state: PaceState::FieldWaits,
        }
    }

    pub(super) fn value(&self) -> f64 {
        self.value
    }

    pub(super) fn state(&self) -> PaceState {
        self.state
    }

    pub(super) fn is_sound(&self) -> bool {
        (0.0..=1.0).contains(&self.value)
    }

    /// A step further.
    pub(super) fn next(self, signs: &Signs) -> Self {
        let step = STEP_S / SMOOTHED_OVER;
        let value = (self.value + (signs.value() - self.value) * step).clamp(0.0, 1.0);
        let (low, high) = ON_PACE;
        let state = match self.state {
            PaceState::FieldWaits if value < low + WITHIN_LOW => PaceState::FieldWaits,
            PaceState::Held if value > high - WITHIN_HIGH => PaceState::Held,
            _ if value < low - BEYOND => PaceState::FieldWaits,
            _ if value > high + BEYOND => PaceState::Held,
            _ => PaceState::OnPace,
        };
        Self { value, state }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLOSE: Signs = Signs {
        gap_m: 0.8,
        slower: 0.0,
        power_w: 100.0,
        taken_w: 0.0,
        by_the_car_w: 0.0,
    };

    #[test]
    fn the_number_says_what_the_race_does_about_him() {
        let value = |signs: Signs| (signs.value() * 1000.0).round() / 1000.0;
        assert_eq!(value(CLOSE), 0.5);
        let gap = |gap_m| value(Signs { gap_m, ..CLOSE });
        // Beside somebody, falling off, and where the car begins to wait.
        assert_eq!([-1.0, 1.5, 2.0, 9.0].map(gap), [0.5, 0.4, 0.3, 0.3]);
        let slower = |slower| {
            value(Signs {
                gap_m: 2.0,
                slower,
                ..CLOSE
            })
        };
        assert_eq!([0.1, 0.5, 1.0].map(slower), [0.24, 0.0, 0.0]);
        // With 100 W that are needed 40 more are clearly more, and with 300 W 60.
        let gives = |power_w, needed: f64| {
            value(Signs {
                power_w,
                taken_w: power_w - needed,
                by_the_car_w: power_w - needed,
                ..CLOSE
            })
        };
        assert_eq!(gives(120.0, 100.0), 0.6);
        assert_eq!(gives(140.0, 100.0), 0.7);
        assert_eq!(gives(360.0, 300.0), 0.7);
        assert_eq!(gives(300.0, 100.0), 1.0);
        assert_eq!(gives(1200.0, 100.0), 1.0);
        // Behind a wheel that takes 100 W he may go past.
        let on_a_wheel = Signs {
            power_w: 300.0,
            taken_w: 200.0,
            ..CLOSE
        };
        assert_eq!(value(on_a_wheel), 0.7);
    }

    #[test]
    fn the_word_does_not_go_back_and_forth_at_an_end_of_the_band() {
        let mut pace = Pace::on_the_grid();
        let mut words = vec![pace.state()];
        let mut ride = |signs: &dyn Fn(u32) -> Signs| {
            for tenth in 0..600 {
                pace = pace.next(&signs(tenth));
                if words.last() != Some(&pace.state()) {
                    words.push(pace.state());
                }
            }
        };
        ride(&|_| CLOSE);
        let behind_the_car = |power_w: f64, taken_w: f64| Signs {
            power_w,
            taken_w,
            by_the_car_w: taken_w,
            ..CLOSE
        };
        // About what is clearly more, up and down by 15 W; brakes that are on for every other half a
        // second; and much more, and less again.
        ride(&|tenth| {
            let taken_w = 40.0 + 15.0 * f64::from(tenth).sin();
            behind_the_car(100.0 + taken_w, taken_w)
        });
        ride(&|tenth| behind_the_car(200.0, if tenth / 5 % 2 == 0 { 0.0 } else { 120.0 }));
        ride(&|_| behind_the_car(200.0, 100.0));
        ride(&|_| behind_the_car(110.0, 10.0));
        ride(&|tenth| Signs {
            gap_m: 2.0 + 0.5 * (f64::from(tenth) / 7.0).sin(),
            slower: 0.04,
            ..CLOSE
        });
        ride(&|_| Signs {
            gap_m: 2.0,
            slower: 0.2,
            ..CLOSE
        });
        use PaceState::{FieldWaits, Held, OnPace};
        assert_eq!(words, [FieldWaits, OnPace, Held, OnPace, FieldWaits]);
    }
}
