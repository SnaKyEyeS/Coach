//! One rider behind one wheel, second by second: what he holds, passes and loses. That none of
//! it gives him energy is tested on whole races.
#![allow(clippy::unwrap_used)]

use core::time::Duration;

use super::*;
use crate::course::Course;
use crate::physics::{RidingParameters, VirtualBike};
use crate::race::drive::Rolling;
use crate::race::groups::Groups;
use crate::race::lane::Lane;
use crate::race::road::Road;
use crate::race::shelter::{BICYCLE_LENGTH, Place, shelter};
use crate::race::sight::{Seen, Sight};
use crate::units::{GradePercent, Metres, MetresPerSecond, Watts};

impl Hold {
    /// The push and the brake as they were decided before the app looked for a line where nobody
    /// is (until 2026-12-25): by the wheel and by his power, whoever is beside him. What is done
    /// now is held against it, on whole races, in the tests of [`race`](crate::race::race).
    pub(in crate::race) fn forces_by_the_wheel_alone(
        &mut self,
        at: &Moment<'_>,
        power_w: f64,
        step_s: f64,
    ) -> (f64, f64) {
        let within = if self.stance == Stance::FallingBack {
            BACK_WITHIN
        } else {
            LINED_UP_WITHIN
        };
        let before = self.wheel;
        self.wheel = at.sight.free_wheel(Wheels::All, within, before);
        let is_new = self.wheel != before;
        let wheel = self
            .wheel
            .map(|index| at.sight.wheel(&at.sight.riders[index]));
        self.compare(at, power_w, wheel, is_new, step_s);
        self.stance = match wheel {
            Some(wheel) => self.behind(at.rolling.speed, &wheel),
            None => self.in_front(at),
        };
        match (self.stance, wheel) {
            (Stance::Holding, Some(wheel)) => self.forces(at, power_w, &wheel, step_s),
            _ => (0.0, 0.0),
        }
    }
}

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
                    lane: Lane::of(6.0),
                    slowest_mps: 0.0,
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

/// The line that is taken for one with this stance at 100 m and this far from the middle, all at
/// 10 m/s, with these others: how far ahead of him, and their lines.
fn line_among(stance: Stance, aside_m: f64, width_m: f64, others: &[(f64, f64)]) -> f64 {
    let course = Course::from_gradients(&[(Metres(1e5), GradePercent(0.0))]).unwrap();
    let road = Road::new(course, 1e5);
    let parameters = RidingParameters::default();
    let all = core::iter::once((0.0, aside_m)).chain(others.iter().copied());
    let riders: Vec<_> = all
        .map(|(ahead, aside_m)| Seen {
            place: Place {
                along_m: 100.0 + ahead,
                aside_m,
            },
            speed: SPEED,
            gaining: 0.0,
            falls_back: false,
            comes_through: false,
            attacks: false,
            stands: false,
            is_home: false,
        })
        .collect();
    let mut order: Vec<_> = (0..riders.len()).collect();
    let along = |index: usize| riders[index].place.along_m;
    order.sort_by(|a, b| along(*b).total_cmp(&along(*a)));
    let groups = Groups::new(&order, &riders);
    let mut hold = Hold::new(aside_m);
    hold.stance = stance;
    let at = Moment {
        sight: Sight {
            me: 0,
            riders: &riders,
            groups: &groups,
            lane: Lane::of(width_m),
            slowest_mps: 0.0,
        },
        road: &road,
        rolling: Rolling {
            parameters: &parameters,
            speed: SPEED,
            gradient: GradePercent(0.0),
            shelter: 0.0,
        },
        now_s: 60.0,
    };
    let help = hold.decide(&at, 180.0, STEP_S);
    assert_eq!(hold.stance(), stance);
    help.line_m
}

/// Back beside the bunch, where a bot goes back too: beside that one, and through him only where
/// there is no free line at all.
#[test]
fn he_goes_back_beside_the_bunch_where_nobody_does() {
    let back =
        |width_m, others: &[(f64, f64)]| line_among(Stance::FallingBack, 1.0, width_m, others);
    let bunch = [(-0.4, 0.5), (-0.2, -0.5), (-2.8, 0.5), (-2.6, -0.5)];
    assert_eq!(back(6.0, &bunch), 1.6);
    let with_a_bot = |aside_m| [&bunch[..], &[(0.4, aside_m)]].concat();
    // Between him and the bunch on a road, and on a lane between its two lines.
    let line = back(6.0, &with_a_bot(1.6));
    assert!((line - 1.1).abs() < 1e-9, "{line}");
    assert_eq!(back(3.0, &with_a_bot(1.25)), 0.0);
    let full = [&with_a_bot(1.25)[..], &[(0.1, 0.0)], &[(0.3, -1.1)]].concat();
    assert_eq!(back(3.0, &full), 1.25);
}

/// Up to a wheel, or on it, where a bot already is that is not quite in its line.
#[test]
fn he_is_not_brought_onto_a_wheel_whose_place_is_taken() {
    for width_m in [6.0, 3.0] {
        let (free, holding) = ((4.5, -0.5), (2.6, -0.5));
        for (stance, wheel) in [(Stance::Free, free), (Stance::Holding, holding)] {
            let line = |others: &[(f64, f64)]| line_among(stance, 0.4, width_m, others);
            assert_eq!(line(&[wheel]), -0.5);
            let beside = line(&[wheel, (0.3, -0.1)]);
            assert!((beside - 0.4).abs() < 1e-9, "{stance:?}: {beside}");
        }
    }
}

/// He comes near it because he is to: it is not somebody to be taken aside for.
#[test]
fn he_goes_straight_up_to_the_wheel_he_follows() {
    let mut pair = Pair::new(3.0);
    let zero = Metres(0.0);
    let parameters = RidingParameters::default();
    pair.bike = VirtualBike::moving(parameters, MetresPerSecond(12.0), zero, zero);
    pair.aside_m = 2.0;
    for _ in 0..30 {
        pair.step(180.0);
        assert_eq!(pair.hold.line_m, 0.0, "{} m", pair.gap());
    }
    assert!((0.1..1.5).contains(&pair.gap()), "{} m", pair.gap());
}
