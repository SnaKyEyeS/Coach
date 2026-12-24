//! One rider behind one wheel, second by second.
#![allow(clippy::unwrap_used)]

use core::time::Duration;

use proptest::prelude::*;

use super::*;
use crate::course::Course;
use crate::physics::{RidingParameters, VirtualBike};
use crate::race::drive::Rolling;
use crate::race::groups::Groups;
use crate::race::road::Road;
use crate::race::shelter::{BICYCLE_LENGTH, Place, shelter};
use crate::race::sight::{Seen, Sight};
use crate::units::{GradePercent, Metres, MetresPerSecond, Watts};

const STEP_S: f64 = 0.1;
/// The wheel's speed.
const SPEED: f64 = 10.0;
/// What 10 m/s take alone, and at the gap that is held: 0.32 of the drag saved.
const ALONE_W: f64 = 233.0;
const BEHIND_W: f64 = 169.0;

/// A rider behind a wheel that goes on at 10 m/s on a level road.
struct Pair {
    hold: Hold,
    bike: VirtualBike,
    aside_m: f64,
    wheel_m: f64,
    wheel_speed: f64,
    /// What it gains, in m/s every second.
    wheel_gaining: f64,
    seconds: f64,
    pushed_j: f64,
    taken_j: f64,
    road: Road,
}

impl Pair {
    /// So many metres behind it, as fast as it is.
    fn new(gap_m: f64) -> Self {
        let course = Course::from_gradients(&[(Metres(1e5), GradePercent(0.0))]).unwrap();
        let parameters = RidingParameters::default();
        let zero = Metres(0.0);
        Self {
            hold: Hold::new(0.0),
            bike: VirtualBike::moving(parameters, MetresPerSecond(SPEED as f32), zero, zero),
            aside_m: 0.0,
            wheel_m: gap_m + BICYCLE_LENGTH,
            wheel_speed: SPEED,
            wheel_gaining: 0.0,
            seconds: 0.0,
            pushed_j: 0.0,
            taken_j: 0.0,
            road: Road::new(course, 1e5),
        }
    }

    fn gap(&self) -> f64 {
        self.wheel_m - self.bike.distance().0 - BICYCLE_LENGTH
    }

    fn step(&mut self, power: f64) {
        let state = self.bike.state();
        let seen = |along_m, aside_m, speed| Seen {
            place: Place { along_m, aside_m },
            speed,
            gaining: 0.0,
            falls_back: false,
            comes_through: false,
            attacks: false,
            stands: false,
            is_home: false,
        };
        let me = seen(state.distance_m, self.aside_m, state.speed_mps);
        let mut riders = [me, seen(self.wheel_m, 0.0, self.wheel_speed)];
        riders[1].gaining = self.wheel_gaining;
        let order = if self.wheel_m > state.distance_m {
            [1, 0]
        } else {
            [0, 1]
        };
        let groups = Groups::new(&order, &riders);
        let shelter = shelter(me.place, &[riders[1].place]);
        let parameters = *self.bike.parameters();
        let help = self.hold.decide(
            &Moment {
                sight: Sight {
                    me: 0,
                    riders: &riders,
                    groups: &groups,
                },
                road: &self.road,
                rolling: Rolling {
                    parameters: &parameters,
                    speed: state.speed_mps,
                    gradient: GradePercent(0.0),
                    shelter,
                },
                now_s: self.seconds,
            },
            power,
            STEP_S,
        );
        let ride = |bike: &VirtualBike, braking_n: f64| {
            let mut bike = bike.clone();
            let power = Watts((power + help.push_w) as i16);
            let step = Duration::from_millis(100);
            bike.advance_sheltered(power, GradePercent(0.0), shelter, braking_n, step);
            bike
        };
        let motion = |bike: &VirtualBike| 0.5 * 81.4 * bike.state().speed_mps.powi(2);
        let free = ride(&self.bike, 0.0);
        self.bike = ride(&self.bike, help.braking_n);
        let taken_j = motion(&free) - motion(&self.bike);
        self.hold.book(help.push_w * STEP_S, taken_j);
        self.pushed_j += help.push_w * STEP_S;
        self.taken_j += taken_j;
        self.aside_m += (help.line_m - self.aside_m).clamp(-0.08, 0.08);
        self.wheel_speed += self.wheel_gaining * STEP_S;
        self.wheel_m += self.wheel_speed * STEP_S;
        self.seconds += STEP_S;
    }

    /// Rides at what `power` says at each tenth of a second; tells every gap.
    fn ride(&mut self, seconds: u32, power: impl Fn(u32) -> f64) -> Vec<f64> {
        (0..seconds * 10)
            .map(|step| {
                self.step(power(step));
                self.gap()
            })
            .collect()
    }
}

/// 10 % up and down, a new number every tenth of a second.
fn noisy(watts: f64) -> impl Fn(u32) -> f64 {
    move |step| {
        let hash = step.wrapping_mul(2_654_435_761) >> 16;
        watts * (0.9 + 0.2 * f64::from(hash % 1000) / 1000.0)
    }
}

fn within(gaps: &[f64], low: f64, high: f64) -> bool {
    gaps.iter().all(|gap| (low..high).contains(gap))
}

#[test]
fn about_the_power_of_the_wheel_holds_it() {
    for power in [BEHIND_W + 7.0, 180.0, 200.0, 225.0] {
        let mut pair = Pair::new(1.0);
        pair.ride(20, |_| power);
        let gaps = pair.ride(300, |_| power);
        assert!(within(&gaps, 0.5, 1.6), "{power} W: {:?}", gaps.last());
        assert_eq!(pair.hold.stance(), Stance::Holding);
    }
}

#[test]
fn uneven_pedalling_holds_it_too() {
    let mut pair = Pair::new(1.0);
    let noisy = noisy(185.0);
    let mut changes = 0;
    pair.ride(1, |_| 180.0);
    let mut before = Stance::Holding;
    for step in 0..6000 {
        // Nothing for a second in every forty.
        let power = if step % 400 >= 390 { 0.0 } else { noisy(step) };
        pair.step(power);
        changes += usize::from(pair.hold.stance() != before);
        before = pair.hold.stance();
        assert!((0.3..2.5).contains(&pair.gap()), "{step}: {}", pair.gap());
    }
    assert_eq!(changes, 0);
}

#[test]
fn clearly_more_power_passes_after_a_moment() {
    let mut pair = Pair::new(1.0);
    pair.ride(30, |_| 180.0);
    let begun = pair.seconds;
    while pair.hold.stance() != Stance::Passing && pair.seconds < begun + 10.0 {
        pair.step(350.0);
    }
    let waited = pair.seconds - begun;
    assert!((1.2..2.2).contains(&waited), "{waited}");
    pair.ride(20, |_| 350.0);
    assert!(pair.gap() < -2.0 * BICYCLE_LENGTH, "{}", pair.gap());
    // A single hard second is not enough.
    let mut pair = Pair::new(1.0);
    pair.ride(30, |_| 180.0);
    let gaps = pair.ride(30, |step| if step < 8 { 350.0 } else { 180.0 });
    assert!(within(&gaps, 0.3, 1.6));
}

#[test]
fn what_would_not_do_in_the_wind_does_not_leave_the_wheel() {
    // Well above what the wheel takes, and below what its speed takes alone.
    let mut pair = Pair::new(1.0);
    let gaps = pair.ride(120, |_| ALONE_W - 5.0);
    assert!(within(&gaps, 0.5, 1.6), "{gaps:.2?}");
    assert_eq!(pair.hold.kept_j(), MOST_KEPT);
}

#[test]
fn clearly_less_power_lets_it_go() {
    let mut pair = Pair::new(1.0);
    pair.ride(30, |_| 200.0);
    // The account pays for a while, and then the gap opens for good.
    pair.ride(40, |_| 110.0);
    assert!(pair.gap() > 8.0, "{}", pair.gap());
    assert_eq!(pair.hold.stance(), Stance::Free);
}

/// A little less than it takes is carried for as long as the account lasts, and no longer.
#[test]
fn a_little_less_loses_it_too_in_the_end() {
    let mut pair = Pair::new(1.0);
    pair.ride(30, |_| 200.0);
    pair.ride(300, |_| 145.0);
    assert!(pair.gap() > 20.0, "{}", pair.gap());
    assert!(pair.pushed_j <= pair.taken_j);
}

/// On the edge between passing and not, he does one of them, and not both in turn.
#[test]
fn on_the_edge_it_does_not_go_back_and_forth() {
    for power in [235, 245, 250, 255, 265, 280] {
        let mut pair = Pair::new(1.0);
        let noisy = noisy(f64::from(power));
        let mut changes = 0;
        let mut before = Stance::Free;
        for step in 0..1200 {
            pair.step(noisy(step));
            changes += usize::from(pair.hold.stance() != before);
            before = pair.hold.stance();
        }
        assert!(changes <= 4, "{power} W: {changes}");
    }
}

proptest! {
    /// Rule 4: what is added was taken before, whatever he does.
    #[test]
    fn it_gives_nothing_that_it_did_not_take(
        gap in 0.0_f64..5.0,
        powers in prop::collection::vec(
            (prop_oneof![100.0_f64..300.0, Just(0.0), 0.0_f64..2000.0], 1_u32..80), 1..30
        ),
    ) {
        let mut pair = Pair::new(gap);
        for (power, steps) in powers {
            for _ in 0..steps {
                pair.step(power.floor());
                prop_assert!(pair.taken_j >= 0.0);
                prop_assert!(pair.pushed_j <= pair.taken_j + 1e-6);
                prop_assert!((0.0..=MOST_KEPT).contains(&pair.hold.kept_j()));
                prop_assert!(pair.bike.state().speed_mps.is_finite());
            }
        }
    }
}

#[test]
fn who_sprints_does_not_wait() {
    let mut pair = Pair::new(1.0);
    pair.ride(30, |_| 180.0);
    let begun = pair.seconds;
    while pair.hold.stance() != Stance::Passing && pair.seconds < begun + 5.0 {
        pair.step(850.0);
    }
    let waited = pair.seconds - begun;
    assert!(waited < 0.8, "{waited}");
}

#[test]
fn going_hard_to_close_a_gap_is_not_passing() {
    let mut pair = Pair::new(8.0);
    let mut seen = Vec::new();
    while pair.gap() > THERE_WITHIN && pair.seconds < 60.0 {
        pair.step(320.0);
        seen.push(pair.hold.stance());
    }
    assert!(pair.seconds < 30.0, "{}", pair.seconds);
    assert!(!seen.contains(&Stance::Passing));
}

/// A bunch that eases off without braking slows down as he does who stops pedalling, and he
/// needs no power to stay.
#[test]
fn behind_a_wheel_that_slows_down_he_freewheels() {
    for seconds in [5, 20] {
        let mut pair = Pair::new(1.0);
        pair.ride(20, |_| 180.0);
        // It loses 0.2 m/s every second, as much as he does in its shelter.
        pair.wheel_gaining = -0.2;
        pair.ride(seconds, |_| 0.0);
        assert!(
            (0.0..3.0).contains(&pair.gap()),
            "{seconds} s: {}",
            pair.gap()
        );
        assert_eq!(pair.hold.stance(), Stance::Holding, "{seconds} s");
    }
}
