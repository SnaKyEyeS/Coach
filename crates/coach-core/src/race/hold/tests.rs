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
    /// The wheel's line.
    wheel_aside_m: f64,
    wheel_speed: f64,
    /// What it gains, in m/s every second.
    wheel_gaining: f64,
    seconds: f64,
    road: Road,
    /// What was done for him in the last step.
    help: Help,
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
            wheel_aside_m: 0.0,
            wheel_speed: SPEED,
            wheel_gaining: 0.0,
            seconds: 0.0,
            road: Road::new(course, 1e5),
            help: Help {
                push_w: 0.0,
                braking_n: 0.0,
                line_m: 0.0,
            },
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
        let mut riders = [me, seen(self.wheel_m, self.wheel_aside_m, self.wheel_speed)];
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
                car: None,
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
        self.help = help;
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

/// What is done for one who is at 100 m and this far from the middle, all at 10 m/s, with these
/// others: how far ahead of him, and their lines.
fn among(hold: &mut Hold, aside_m: f64, width_m: f64, others: &[(f64, f64)]) -> Help {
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
        car: None,
    };
    // More than 10 m/s take: what is too much, the brakes have to take.
    hold.decide(&at, 240.0, STEP_S)
}

/// The line that is taken for one with this stance; if he holds a wheel, it is the first of the
/// others.
fn line_among(stance: Stance, aside_m: f64, width_m: f64, others: &[(f64, f64)]) -> f64 {
    let mut hold = Hold::new(aside_m);
    hold.stance = stance;
    if stance == Stance::Holding {
        (hold.wheel, hold.is_behind) = (Some(1), true);
    }
    let help = among(&mut hold, aside_m, width_m, others);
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

/// Up to a wheel where a bot already is that is not quite in its line.
#[test]
fn he_is_not_brought_onto_a_wheel_whose_place_is_taken() {
    for width_m in [6.0, 3.0] {
        let line = |others: &[(f64, f64)]| line_among(Stance::Free, 0.4, width_m, others);
        let wheel = (4.5, -0.5);
        assert_eq!(line(&[wheel]), -0.5);
        let beside = line(&[wheel, (0.3, -0.1)]);
        assert!((beside - 0.4).abs() < 1e-9, "{beside}");
    }
}

/// On a wheel, with a bot beside him that is a little too near: he makes room and holds it still.
#[test]
fn he_makes_room_behind_his_wheel() {
    for width_m in [6.0, 3.0] {
        let line = |others: &[(f64, f64)]| line_among(Stance::Holding, -0.3, width_m, others);
        assert_eq!(line(&[(2.6, -0.5)]), -0.5);
        let aside = line(&[(2.6, -0.5), (0.3, -0.05)]);
        assert!((aside + 0.55).abs() < 1e-9, "{aside}");
    }
}

/// He comes near it because he is to: it is not somebody to be taken aside for.
#[test]
fn he_goes_straight_up_to_the_wheel_he_follows() {
    let mut pair = Pair::new(6.0);
    let zero = Metres(0.0);
    let parameters = RidingParameters::default();
    pair.bike = VirtualBike::moving(parameters, MetresPerSecond(12.0), zero, zero);
    pair.aside_m = 2.0;
    for _ in 0..60 {
        pair.step(180.0);
        assert_eq!(pair.hold.line_m, 0.0, "{} m", pair.gap());
    }
    assert!((0.1..1.5).contains(&pair.gap()), "{} m", pair.gap());
    assert_eq!(pair.hold.stance(), Stance::Holding);
}

/// Fast and from the side, he is level with it before he is in its line. Nobody has brakes for
/// him there: he goes by, and has the wheel again when it comes past him.
#[test]
fn who_comes_beside_it_is_not_held_there() {
    let mut pair = Pair::new(2.0);
    let zero = Metres(0.0);
    let parameters = RidingParameters::default();
    pair.bike = VirtualBike::moving(parameters, MetresPerSecond(12.5), zero, zero);
    pair.aside_m = 2.0;
    for _ in 0..30 {
        pair.step(180.0);
        assert_eq!((pair.help.push_w, pair.help.braking_n), (0.0, 0.0));
        assert_ne!(pair.hold.stance(), Stance::Holding);
    }
    assert!(pair.gap() < 0.0, "{} m", pair.gap());
}

/// The edges of the one condition, on whatever side he leaves it: at once there is no push and
/// no brake, he holds nothing and is told of no wheel. But it is still the one he follows.
#[test]
fn beside_his_wheel_he_does_not_hold_it() {
    // Taken out of its line, and run up to it.
    for (aside_m, wheel_m) in [(0.4, 2.5), (-0.4, 2.5), (0.0, 1.75), (0.0, 1.2)] {
        let mut hold = Hold::new(0.0);
        let help = among(&mut hold, 0.0, 6.0, &[(2.5, 0.0)]);
        assert_eq!((hold.stance(), hold.wheel()), (Stance::Holding, Some(1)));
        assert!(help.braking_n > 0.0);
        let help = among(&mut hold, aside_m, 6.0, &[(wheel_m, 0.0)]);
        assert_eq!((hold.stance(), hold.wheel()), (Stance::Free, None));
        assert_eq!((help.push_w, help.braking_n), (0.0, 0.0));
        assert_eq!(hold.wheel, Some(1));
        // With a gap he is taken back into its line.
        if aside_m != 0.0 {
            assert_eq!(help.line_m, 0.0);
            among(&mut hold, aside_m / 2.0, 6.0, &[(2.5, 0.0)]);
            assert_eq!((hold.stance(), hold.wheel()), (Stance::Holding, Some(1)));
        }
    }
}

/// Another one gets in between him and his wheel: that one is his wheel from now on, held at once
/// if he is behind it, and followed into its line if not.
#[test]
fn he_holds_the_one_who_gets_in_between() {
    for (aside_m, stance) in [(0.1, Stance::Holding), (0.32, Stance::Free)] {
        let mut hold = Hold::new(0.0);
        among(&mut hold, 0.0, 6.0, &[(4.0, 0.0), (0.0, 1.5)]);
        assert_eq!((hold.stance(), hold.wheel()), (Stance::Holding, Some(1)));
        let help = among(&mut hold, 0.0, 6.0, &[(4.6, 0.0), (2.2, aside_m)]);
        assert_eq!((hold.stance(), hold.wheel), (stance, Some(2)), "{aside_m}");
        assert_eq!(help.line_m, aside_m);
        assert_eq!(help.braking_n > 0.0, stance == Stance::Holding);
    }
}

/// A few centimetres there and back, on either edge, end it once or begin it once.
#[test]
fn a_few_centimetres_do_not_make_him_hold_and_let_go() {
    // His line and the gap, in turn; whether he holds the wheel at first, and in the end.
    let cases = [
        ([(0.33, 0.8), (0.37, 0.8)], true, false),
        ([(0.23, 0.8), (0.33, 0.8)], false, true),
        ([(0.0, 0.05), (0.0, 0.25)], true, false),
        ([(0.0, 0.15), (0.0, 0.35)], false, true),
        ([(0.30, 0.8), (0.34, 0.2)], true, true),
        ([(0.27, 0.8), (0.33, 0.2)], false, false),
    ];
    for (places, before, after) in cases {
        let mut hold = Hold::new(0.0);
        if before {
            among(&mut hold, 0.0, 6.0, &[(2.5, 0.0)]);
        }
        let (mut changes, mut was) = (0, before);
        for step in 0..200 {
            let (aside_m, gap_m) = places[step % 2];
            among(&mut hold, aside_m, 6.0, &[(gap_m + BICYCLE_LENGTH, 0.0)]);
            let holds = hold.stance() == Stance::Holding;
            assert_eq!(holds, hold.wheel().is_some());
            changes += usize::from(holds != was);
            was = holds;
        }
        assert_eq!(was, after, "{places:?}");
        assert_eq!(changes, usize::from(before != after), "{places:?}");
    }
}

/// A wheel that sways, or goes over to the other line of the bunch, takes him along.
#[test]
fn he_stays_on_a_wheel_that_changes_its_line() {
    let mut pair = Pair::new(1.0);
    pair.ride(10, |_| 180.0);
    for step in 0..1200_u32 {
        let wanted =
            if step % 200 < 100 { 1.0 } else { 0.0 } + if step % 14 < 7 { 0.1 } else { -0.1 };
        pair.wheel_aside_m += (wanted - pair.wheel_aside_m).clamp(-0.08, 0.08);
        pair.step(180.0);
        assert_eq!(pair.hold.stance(), Stance::Holding, "{step}");
        assert!((0.3..1.6).contains(&pair.gap()), "{step}: {}", pair.gap());
    }
}

/// The others see an attack in his power only while he follows nobody or goes past: on his way to
/// a wheel, or beside it for a moment, he goes with it.
#[test]
fn beside_the_wheel_he_follows_he_is_not_in_the_wind() {
    let mut hold = Hold::new(0.0);
    assert!(hold.is_in_the_wind());
    among(&mut hold, 0.0, 6.0, &[(2.5, 0.0)]);
    assert!(!hold.is_in_the_wind());
    // Beside it: he holds nothing, and follows it still.
    among(&mut hold, 0.4, 6.0, &[(2.5, 0.0)]);
    assert_eq!((hold.stance(), hold.wheel()), (Stance::Free, None));
    assert!(!hold.is_in_the_wind());
    hold.stance = Stance::Passing;
    assert!(hold.is_in_the_wind());
}

/// What no race can come to is not read from a file: held, and not behind it; behind nobody.
#[test]
fn a_wheel_that_is_held_from_beside_it_is_no_sound_state() {
    let lane = Lane::of(6.0);
    let mut hold = Hold::new(0.0);
    among(&mut hold, 0.0, 6.0, &[(2.5, 0.0)]);
    assert!(hold.is_sound(2, lane));
    let beside = Hold {
        is_behind: false,
        ..hold.clone()
    };
    assert!(!beside.is_sound(2, lane));
    let nobody = Hold {
        stance: Stance::Free,
        wheel: None,
        ..hold
    };
    assert!(!nobody.is_sound(2, lane));
    // Nor behind somebody who is not there, or for longer than counts.
    for (sits, is_sound) in [
        ((1, 0.5), true),
        ((2, 0.5), false),
        ((1, -0.1), false),
        ((1, 60.0), false),
    ] {
        let hold = Hold {
            sits: Some(sits),
            ..Hold::new(0.0)
        };
        assert_eq!(hold.is_sound(2, lane), is_sound, "{sits:?}");
    }
    // Nor is he told what nobody can take.
    let told = Told {
        steady_w: 160.0,
        gaining_w: -90.0,
        lacking_w: 50.0,
        wheel_speed: SPEED,
    };
    for (told, is_sound) in [
        (told, true),
        (
            Told {
                steady_w: -1.0,
                ..told
            },
            false,
        ),
        (
            Told {
                gaining_w: 1e7,
                ..told
            },
            false,
        ),
        (
            Told {
                gaining_w: -1e7,
                ..told
            },
            false,
        ),
        (
            Told {
                lacking_w: -1.0,
                ..told
            },
            false,
        ),
        (
            Told {
                lacking_w: 1e7,
                ..told
            },
            false,
        ),
        (
            Told {
                wheel_speed: -1.0,
                ..told
            },
            false,
        ),
        (
            Told {
                wheel_speed: 1e4,
                ..told
            },
            false,
        ),
    ] {
        let hold = Hold {
            told: Some(told),
            ..Hold::new(0.0)
        };
        assert_eq!(hold.is_sound(2, lane), is_sound, "{told:?}");
    }
}

/// What he is told while he follows a wheel, in watts, step by step for so many seconds: the wheel
/// gains what `gaining` says for its speed, and he gives what he reads.
fn told_by_the_way(pair: &mut Pair, seconds: u32, gaining: impl Fn(f64) -> f64) -> Vec<f64> {
    (0..seconds * 10)
        .map(|_| {
            pair.wheel_gaining = gaining(pair.wheel_speed);
            let power = pair.hold.told_w();
            pair.step(power);
            pair.hold.told_w()
        })
        .collect()
}

/// From a standstill the wheel puts 150 W into its motion, 154 W at the pedals. Behind it he needs
/// as much, and besides 3.14 N for the tyres and 0.13 kg/m of air: at 1, 2, 4, 8 and 12 s it rides
/// at 1.92, 2.72, 3.84, 5.43 and 6.65 m/s, which takes 161, 165, 173, 192 and 215 W.
#[test]
fn at_the_start_he_is_told_what_it_takes_to_speed_up_with_the_wheel() {
    let mut pair = Pair::new(0.8);
    let zero = Metres(0.0);
    pair.bike = VirtualBike::moving(
        RidingParameters::default(),
        MetresPerSecond(0.0),
        zero,
        zero,
    );
    pair.wheel_speed = 0.0;
    let gaining = |speed: f64| ((speed * speed + 2.0 * 15.0 / 81.4).sqrt() - speed) / STEP_S;
    let told = told_by_the_way(&mut pair, 12, gaining);
    for (second, takes_w) in [(1, 161.0), (2, 165.0), (4, 173.0), (8, 192.0), (12, 215.0)] {
        let told_w = told[second * 10 - 1];
        assert!(
            (told_w / takes_w - 1.0).abs() < 0.15,
            "{second} s: {told_w} W, and it takes {takes_w} W"
        );
    }
    // Who gives just that is still there.
    assert!((0.1..3.0).contains(&pair.gap()), "{} m", pair.gap());
    assert_eq!(pair.hold.stance(), Stance::Holding);
}

/// A wheel that takes 83 W more than its 169, and one that takes 83 W less: he is told the one as
/// soon as the other, most of it after 6 s, and not all at once.
#[test]
fn he_is_told_of_less_as_soon_as_of_more() {
    let after = |tenths: u32, gaining_w: f64| {
        let steady = Told {
            steady_w: BEHIND_W,
            gaining_w: 0.0,
            lacking_w: 0.0,
            wheel_speed: SPEED,
        };
        let now = Told {
            gaining_w,
            ..steady
        };
        let told = (0..tenths).fold(steady, |told, _| {
            Told::next(Some(told), now, false, TOLD_OVER, STEP_S)
        });
        told.watts() - BEHIND_W
    };
    for tenths in [10, 30, 60] {
        let (more, less) = (after(tenths, 83.0), after(tenths, -83.0));
        assert!((more + less).abs() < 1e-9, "{more} {less}");
    }
    assert!((15.0..35.0).contains(&after(10, 83.0)));
    assert!((60.0..80.0).contains(&after(60, 83.0)));
}

/// Whoever stays slower than his wheel, with nothing in the account, needs what brings him up to
/// its speed: from 9.6 to 10 m/s 327 J, in 3 s 109 W more than the 152 W of his own speed. With
/// 300 J in it the push does nearly all of that. He is told of it over some seconds.
#[test]
fn who_is_slower_than_his_wheel_is_told_what_brings_him_back() {
    for (kept_j, takes_w) in [(0.0, 261.0), (300.0, 161.0)] {
        let mut pair = Pair::new(0.8);
        let zero = Metres(0.0);
        let parameters = RidingParameters::default();
        let mut told = Vec::new();
        for _ in 0..200 {
            // As if something held him back all the time.
            pair.bike = VirtualBike::moving(parameters, MetresPerSecond(9.6), zero, zero);
            pair.wheel_m = 0.8 + BICYCLE_LENGTH;
            pair.hold.kept_j = kept_j;
            pair.step(BEHIND_W);
            told.push(pair.hold.told_w());
        }
        let last = told[199];
        assert!((last - takes_w).abs() < 8.0, "{kept_j} J: {last} W");
        // Never by a leap, and most of it after 6 s.
        assert!(told.windows(11).all(|w| (w[10] - w[0]).abs() < 30.0));
        assert!((last - told[60]).abs() < 30.0, "{} W", told[60]);
        assert_eq!(pair.hold.stance(), Stance::Holding);
    }
}

/// And to come up to it is not to pass: at the start, where everybody gives more than his speed
/// takes, he stays behind.
#[test]
fn who_gives_what_brings_him_back_does_not_pass() {
    let mut pair = Pair::new(1.0);
    let zero = Metres(0.0);
    pair.bike = VirtualBike::moving(
        RidingParameters::default(),
        MetresPerSecond(8.5),
        zero,
        zero,
    );
    // 400 W more than the wheel takes, and it is 1.5 m/s faster.
    for _ in 0..13 {
        pair.step(BEHIND_W + 400.0);
        assert_ne!(pair.hold.stance(), Stance::Passing, "{} s", pair.seconds);
    }
}

/// Behind a wheel that brakes from 10 to 7.2 m/s there is nothing to pedal for, and nothing less
/// than nothing. When it rides on at 7.2 m/s, that takes 74 W.
#[test]
fn a_wheel_that_brakes_takes_nothing_and_then_what_its_speed_takes() {
    let mut pair = Pair::new(0.8);
    let before = *told_by_the_way(&mut pair, 20, |_| 0.0).last().unwrap();
    assert!((before - BEHIND_W).abs() < 10.0, "{before} W");
    let braking = told_by_the_way(&mut pair, 4, |_| -0.7);
    let after = told_by_the_way(&mut pair, 10, |_| 0.0);
    assert!(braking.iter().chain(&after).all(|told_w| *told_w >= 0.0));
    let least = *braking.last().unwrap();
    assert!(least < 50.0, "{least} W");
    let last = *after.last().unwrap();
    // The speed is told sooner than the changes of it, so together they may come to less.
    let slowing = Told {
        steady_w: 60.0,
        gaining_w: -150.0,
        lacking_w: 0.0,
        wheel_speed: 7.2,
    };
    assert_eq!(slowing.watts(), 0.0);
    assert!((last - 74.0).abs() < 8.0, "{last} W");
}

/// With one just beside him who is nearer to the wheel ahead than he is, and a free wheel further
/// on: that is the best one within reach, but he sits behind the first one.
const BESIDE_ME_AND_FURTHER_ON: [(f64, f64); 3] = [(2.5, 0.0), (0.2, 0.34), (3.9, -1.0)];

/// Whoever sits behind somebody follows that one, whom the app would choose or not: after a second,
/// and then he holds him and is told of him.
#[test]
fn he_follows_the_one_he_is_behind() {
    let mut hold = Hold::new(0.0);
    let mut waited = 0;
    while hold.wheel() != Some(1) && waited < 50 {
        among(&mut hold, 0.0, 6.0, &BESIDE_ME_AND_FURTHER_ON);
        waited += 1;
    }
    assert!((8..=12).contains(&waited), "{waited} tenths of a second");
    for _ in 0..300 {
        let help = among(&mut hold, 0.0, 6.0, &BESIDE_ME_AND_FURTHER_ON);
        assert_eq!((hold.stance(), hold.wheel()), (Stance::Holding, Some(1)));
        assert!(help.braking_n > 0.0 && hold.told_w() > 0.0);
    }
}

/// On his way across to a wheel he comes by behind somebody else, and is not caught there.
#[test]
fn who_only_crosses_behind_somebody_goes_on_to_his_wheel() {
    let mut hold = Hold::new(-1.0);
    for step in 0..30 {
        // From 1 m left of the one he passes behind to 1 m right of him.
        let aside_m = -1.0 + 0.08 * f64::from(step);
        let others = [(2.5, 0.0), (aside_m.signum() * 0.2, 0.34), (3.0, 1.4)];
        // Another one sits on that wheel already.
        among(&mut hold, aside_m, 6.0, &others);
        assert_ne!(hold.wheel, Some(1), "{aside_m:.2} m");
    }
    assert_eq!(hold.wheel, Some(3));
}

/// Between two who ride side by side, half in the line of either, now one of them nearer and now
/// the other: he stays with the first.
#[test]
fn he_does_not_go_back_and_forth_between_two_wheels() {
    // For how many tenths of a second each is the nearer one.
    for each in [1, 4, 15, 40] {
        let mut hold = Hold::new(0.0);
        let (mut changes, mut before) = (0, None);
        for step in 0..1200 {
            let sways = if step / each % 2 == 0 { 0.3 } else { -0.3 };
            let others = [
                (2.6 - sways, -0.25 + sways / 30.0),
                (2.6 + sways, 0.25 + sways / 30.0),
            ];
            among(&mut hold, 0.0, 6.0, &others);
            changes += usize::from(hold.wheel != before);
            before = hold.wheel;
        }
        assert_eq!(changes, 1, "{each}");
    }
}

/// Nor is it a wheel further on when he drops back a little from the one he is behind.
#[test]
fn a_little_gap_does_not_make_him_change_his_wheel() {
    let mut hold = Hold::new(0.0);
    for step in 0..600 {
        // Around the 2.5 m within which the place behind a wheel is somebody's.
        let gap_m = if step < 20 || step % 30 < 15 {
            2.3
        } else {
            2.9
        };
        let others = [
            (gap_m + BICYCLE_LENGTH, 0.0),
            (0.6, 0.34),
            (gap_m + 2.5, -0.8),
        ];
        among(&mut hold, 0.0, 6.0, &others);
        if step > 12 {
            assert_eq!(hold.wheel, Some(1), "{step}");
        }
    }
}

/// The second after which he follows the one he sits behind is counted for each of them alone:
/// somebody else in that place for most of it does not count.
#[test]
fn the_time_behind_one_does_not_count_for_the_next() {
    let mut hold = Hold::new(0.0);
    for _ in 0..9 {
        assert_eq!(hold.settled(Some(1), STEP_S), None);
    }
    for _ in 0..9 {
        assert_eq!(hold.settled(Some(2), STEP_S), None);
    }
    let after: Vec<_> = (0..3).map(|_| hold.settled(Some(2), STEP_S)).collect();
    assert_eq!(after.last(), Some(&Some(2)));
}

/// One who has followed somebody else until now, late in a race, and comes behind a wheel that
/// goes on at 10 m/s, as fast as he is: what he is told there in its first second, in watts.
fn told_behind_the_next(gaining_w: f64, lacking_w: f64, wheel_speed: f64) -> Vec<f64> {
    let mut hold = Hold {
        wheel: Some(2),
        kept_j: 300.0,
        told: Some(Told {
            steady_w: ALONE_W,
            gaining_w,
            lacking_w,
            wheel_speed,
        }),
        ..Hold::new(0.0)
    };
    (0..10)
        .map(|_| {
            among(&mut hold, 0.0, 6.0, &[(2.5, 0.0)]);
            assert_eq!(hold.wheel, Some(1));
            hold.told_w()
        })
        .collect()
}

/// A bunch eases together: with another wheel in it the number goes on from where it was.
#[test]
fn another_wheel_of_a_bunch_that_eases_does_not_begin_the_number_anew() {
    for wheel_speed in [SPEED, SPEED - 0.5, SPEED + 0.5] {
        let told = told_behind_the_next(-90.0, 0.0, wheel_speed);
        assert!(told[0] < 170.0, "{wheel_speed} m/s: {} W", told[0]);
    }
}

/// Who lets the others by follows none of them before he is within 1.5 m, however long he has
/// been behind it.
#[test]
fn who_falls_back_sits_behind_nobody_further_off() {
    let mut hold = Hold {
        stance: Stance::FallingBack,
        ..Hold::new(0.0)
    };
    for step in 0..12 {
        among(&mut hold, 0.0, 6.0, &[(3.9, 0.0), (-3.0, 0.0)]);
        assert_eq!(hold.wheel, None, "{step}");
    }
}

/// What he lacked to the speed of one who rode away is not what the next wheel takes, nor is what
/// that one gained as it went. Behind the next, as fast as he is, he reads what its speed takes.
#[test]
fn what_he_lacked_to_one_who_rode_away_is_not_asked_for_behind_the_next() {
    for (gaining_w, lacking_w, wheel_speed) in [
        (0.0, 800.0, SPEED),
        (0.0, 800.0, 13.0),
        (600.0, 300.0, 13.0),
        (-600.0, 0.0, 7.0),
    ] {
        let told = told_behind_the_next(gaining_w, lacking_w, wheel_speed);
        assert!(
            told.iter().all(|watts| (150.0..250.0).contains(watts)),
            "{gaining_w} {lacking_w} {wheel_speed}: {told:?}"
        );
    }
}

/// Somebody 1.7 m/s faster rolls past him into his line, late in a race, and slows down to his
/// speed in 5 s, as they do who take the front: he is told what comes of it and never by a leap,
/// and does not read 600 W for a moment.
#[test]
fn he_is_not_told_to_leap_after_one_who_rolls_past_and_slows_down() {
    let mut pair = Pair::new(0.5);
    pair.seconds = 300.0;
    pair.wheel_speed = SPEED + 1.7;
    let told = told_by_the_way(
        &mut pair,
        8,
        |speed| if speed > SPEED { -0.34 } else { 0.0 },
    );
    // Neither too much nor nothing at all: 169 W is what it takes in the end.
    let sound = |watts: &f64| (100.0..350.0).contains(watts);
    assert!(told.iter().all(sound), "{told:?}");
    let fastest = told.windows(11).map(|w| (w[10] - w[0]).abs());
    let fastest = fastest.fold(0.0, f64::max);
    assert!(fastest < 80.0, "{fastest} W in a second");
    assert!((-0.1..5.0).contains(&pair.gap()), "{} m", pair.gap());
}
