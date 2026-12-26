//! What the measured power says of a gear, asked of people who are made up: the judge and the
//! stop rules by themselves.

use super::super::judge::{Guard, Verdict, Window, judge};
use super::*;
use coach_devices::zwift::trainer::estimated_power;

// The stop rules.

/// The most power that the stop rules let pass for good at 60 rpm.
fn passes(baseline: f64, ratio: f64, cadence: f64) -> f64 {
    let is_stopped = |watts: f64| {
        let mut guard = Guard::new(83.0);
        guard.neutral = 3.0;
        guard.measured_at_neutral(baseline, 60.0);
        guard.set(ratio);
        guard.start(Duration::ZERO);
        guard.hold();
        guard.cadence(cadence).unwrap();
        (0..10).any(|second| guard.power(watts, Duration::from_secs(second)).is_err())
    };
    (0..400)
        .map(f64::from)
        .take_while(|&w| !is_stopped(w))
        .last()
        .unwrap()
}

/// What the rules are worth. The rule of "half above" is the narrower one only while neutral
/// brakes about as it should, the legs turn at 60 and the gear is no more than 1.1 of neutral.
#[test]
fn what_the_stop_rules_let_pass_is_known() {
    // Baseline in the neutral gear, the step's gear, cadence: the most that passes.
    for (baseline, ratio, cadence, most) in [
        (85.0, 2.1, 60.0, 127.0),
        (85.0, 3.3, 60.0, 162.0),
        (85.0, 3.5, 60.0, 189.0),
        (85.0, 3.3, 66.0, 200.0),
        (128.0, 2.1, 60.0, 190.0),
        (128.0, 3.3, 60.0, 200.0),
        (190.0, 3.3, 60.0, 200.0),
    ] {
        let passes = passes(baseline, ratio, cadence);
        let case = (baseline, ratio, cadence);
        assert!((passes - most).abs() < 2.0, "{case:?}: {passes}");
    }
}

#[test]
fn getting_up_to_speed_is_not_taken_for_a_heavy_gear() {
    // 180 W while the wheel is brought up to speed: more than twice what neutral takes.
    let mut guard = Guard::new(83.0);
    guard.neutral = 3.0;
    guard.measured_at_neutral(85.0, 60.0);
    guard.set(2.1);
    guard.start(Duration::ZERO);
    for second in 0..12 {
        assert_eq!(guard.power(180.0, Duration::from_secs(second)), Ok(()));
    }
    // 200 W is too much at any time but after he was told to stop.
    assert!(guard.power(201.0, Duration::from_secs(12)).is_err());
    guard.rest();
    assert_eq!(guard.power(500.0, Duration::from_secs(13)), Ok(()));
    assert_eq!(guard.silence(Duration::from_secs(100)), Ok(()));
}

// The judge, with a scatter in watts, and a cadence of its own in each stretch (`wander`), to
// which the legs may add while the gear is set.

/// A stretch of a second-by-second ride: the power follows the cube of the cadence, as air
/// does, with a scatter from turn to turn.
fn stretch(chance: &mut Chance, seconds: usize, at_60: f64, cadence: f64, scatter: f64) -> Window {
    let mut window = Window::default();
    for _ in 0..seconds {
        let rpm = cadence + chance.spread(1.0);
        window.cadence.push(rpm);
        window
            .power
            .push(at_60 * (rpm / 60.0).powi(3) + chance.spread(scatter));
    }
    window
}

/// How many of a thousand trials of a step end in this verdict. Each person has a cadence
/// of his own in each stretch, `wander` rpm around 60; `legs` is what he adds to it, unaware,
/// while the gear is set.
fn count(
    at_60: f64,
    with_it: f64,
    expected: f64,
    wander: f64,
    legs: f64,
    scatter: f64,
    wanted: Verdict,
) -> usize {
    let mut chance = Chance(7);
    let road = |rpm: f64| estimated_power(3.0, rpm, 83.0, 0.0);
    (0..1000)
        .filter(|_| {
            let mut cadence = || 60.0 + chance.spread(wander);
            let (before, during, after) = (cadence(), cadence() + legs, cadence());
            let before = stretch(&mut chance, 8, at_60, before, scatter);
            let during = stretch(&mut chance, 25, with_it, during, scatter);
            let after = stretch(&mut chance, 25, at_60, after, scatter);
            judge(&before, &during, &after, expected, &road).verdict == wanted
        })
        .count()
}

#[test]
fn an_easier_gear_that_is_ignored_is_hardly_ever_said_to_be_followed() {
    // This verdict lets a harder gear be written.
    for wander in [0.5, 1.0, 2.0, 3.0] {
        for legs in [0.0, -2.0, -4.0, -5.0] {
            let count = count(85.0, 85.0, -0.57, wander, legs, 5.0, Verdict::Followed);
            assert!(count <= 80, "{wander} {legs}: {count} of 1000");
        }
    }
}

#[test]
fn a_harder_gear_that_is_ignored_is_hardly_ever_said_to_be_followed() {
    for (expected, step) in [(0.27, "6a"), (0.48, "6b")] {
        let count = count(85.0, 85.0, expected, 1.0, 3.0, 5.0, Verdict::Followed);
        assert!(count <= 40, "{step}: {count} of 1000");
    }
}

#[test]
fn an_easier_gear_that_is_obeyed_is_mostly_seen_by_ordinary_legs() {
    let count = count(85.0, 36.0, -0.57, 1.0, 0.0, 8.0, Verdict::Followed);
    assert!(count >= 700, "{count} of 1000");
}

/// The steps of the trial: what neutral takes, what the step takes, the share between them.
const STEPS: [(f64, f64, f64); 3] = [
    (85.0, 36.0, -0.57),
    (85.0, 108.0, 0.27),
    (85.0, 126.0, 0.48),
];

#[test]
fn a_trainer_that_ignores_the_gear_is_not_said_to_follow_it_when_the_cadence_drifts() {
    for (at_60, _, expected) in STEPS {
        for scatter in [5.0, 8.0, 12.0] {
            for wander in [0.5, 1.0, 2.0, 3.0] {
                for legs in [-5.0, -3.0, 0.0, 3.0, 5.0] {
                    let followed = count(
                        at_60,
                        at_60,
                        expected,
                        wander,
                        legs,
                        scatter,
                        Verdict::Followed,
                    );
                    assert!(
                        followed <= 3,
                        "{expected} {scatter} {wander} {legs}: {followed}"
                    );
                }
            }
        }
    }
}

#[test]
fn a_trainer_that_obeys_is_mostly_seen_to_by_ordinary_legs() {
    for (at_60, with_it, expected) in STEPS {
        for scatter in [2.0, 5.0, 8.0] {
            let followed = count(
                at_60,
                with_it,
                expected,
                1.0,
                0.0,
                scatter,
                Verdict::Followed,
            );
            assert!(followed >= 990, "{expected} {scatter}: {followed}");
        }
    }
}

#[test]
fn a_real_effect_is_never_called_nothing() {
    for (at_60, with_it, expected) in STEPS {
        for scatter in [2.0, 8.0, 20.0] {
            for wander in [1.0, 2.0] {
                let verdict = Verdict::Unchanged;
                let nothing = count(at_60, with_it, expected, wander, 0.0, scatter, verdict);
                assert_eq!(nothing, 0, "{expected} {scatter} {wander}");
            }
        }
    }
}

// With a flywheel, and with a person's pedalling.

/// A person on a trainer that ignores the gear: the brake follows the turning as a road does,
/// and what he gives beyond it goes into the flywheel or comes out of it.
fn on_a_flywheel(at_60: f64, inertia: f64, pushes: impl Fn(usize) -> f64) -> [Window; 3] {
    let brake = |rpm: f64| {
        at_60 * estimated_power(3.0, rpm, 83.0, 0.0) / estimated_power(3.0, 60.0, 83.0, 0.0)
    };
    let mut rpm = 60.0_f64;
    let mut stretches = [10, 35, 40].map(|seconds| (seconds, Window::default()));
    let mut second = 0;
    for (seconds, window) in &mut stretches {
        for _ in 0..*seconds {
            // He steers the cadence back to 60, as he sees it, on top of what he does unaware.
            let power = brake(60.0) * pushes(second) + 2.0 * (60.0 - rpm);
            let speed = rpm / 60.0 * 3.0 * 2.1;
            let energy = 0.5 * inertia * speed * speed + power - brake(rpm);
            rpm = (2.0 * energy / inertia).sqrt() / 2.1 / 3.0 * 60.0;
            window.power.push(power);
            window.cadence.push(rpm);
            second += 1;
        }
    }
    stretches.map(|(_, mut window)| {
        let settle = if window.power.len() == 10 { 2 } else { 5 };
        window.power.drain(..settle);
        window.cadence.drain(..settle);
        window
    })
}

#[test]
fn nobody_unlocks_the_harder_gears_by_expecting_an_easier_one() {
    let road = |rpm: f64| estimated_power(3.0, rpm, 83.0, 0.0);
    let mut least = 0.0_f64;
    for inertia in [10.0, 40.0, 83.0] {
        for share in (0..=20).map(|i| 1.0 - f64::from(i) * 0.05) {
            // He pushes less while he believes in an easier gear; and warms up all along.
            for warming in [0.0, 0.002] {
                let [before, during, after] = on_a_flywheel(85.0, inertia, |second| {
                    let warm = 1.0 + warming * second as f64;
                    warm * if (10..45).contains(&second) {
                        share
                    } else {
                        1.0
                    }
                });
                let judged = judge(&before, &during, &after, -0.57, &road);
                assert_ne!(judged.verdict, Verdict::Followed, "{inertia} {share}");
                least = least.min(judged.change.map_or(0.0, |c| c.0));
            }
        }
    }
    // 0.28 is asked for.
    assert!(least > -0.25, "{least}");
}

/// How many of a thousand people get this verdict from a trainer that obeys. The cadence
/// wanders by `wander` rpm, each second much like the last; the power scatters by `scatter` of
/// itself and 4 W; and `drift` rpm are added while the gear is set.
fn seen(with_it: f64, expected: f64, wander: f64, scatter: f64, drift: f64) -> usize {
    let mut chance = Chance(11);
    let road = |rpm: f64| estimated_power(3.0, rpm, 83.0, 0.0);
    let mut stretch = |seconds: usize, at_60: f64, cadence: f64| {
        let mut window = Window::default();
        let (mut off, keep) = (wander * chance.spread(1.0), 0.8_f64);
        for _ in 0..seconds {
            off = keep * off + (1.0 - keep * keep).sqrt() * wander * chance.spread(1.0);
            let rpm = cadence + off;
            window.cadence.push(rpm);
            let scatter = (scatter * at_60).hypot(4.0) * chance.spread(1.0);
            window.power.push(at_60 * road(rpm) / road(60.0) + scatter);
        }
        window
    };
    (0..1000)
        .filter(|_| {
            let before = stretch(8, 85.0, 60.0);
            let during = stretch(25, with_it, 60.0 + drift);
            let after = stretch(25, 85.0, 60.0);
            judge(&before, &during, &after, expected, &road).verdict == Verdict::Followed
        })
        .count()
}

/// An assumption of what a person on a trainer is like: the cadence within 1.5 to 3 rpm
/// (standard deviation), 8 to 12 % of scatter in the power of a second.
#[test]
fn an_easier_gear_that_is_obeyed_is_seen_with_a_persons_pedalling() {
    for (wander, scatter) in [(1.5, 0.08), (2.0, 0.10), (3.0, 0.12)] {
        for (step, with_it, expected) in
            [("5", 36.0, -0.57), ("6a", 108.0, 0.27), ("6b", 126.0, 0.48)]
        {
            let counts = [0.0, 4.0].map(|drift| {
                let drift = -drift * f64::signum(expected);
                seen(with_it, expected, wander, scatter, drift)
            });
            // Legs that turn 4 rpm faster in an easier gear, or slower in a harder one, are told
            // "cannot tell" about every other time.
            let least = if wander < 3.0 { 900 } else { 700 };
            assert!(
                counts[0] >= least && counts[1] >= 300,
                "step {step}, {wander} rpm, {scatter}: {counts:?} of 1000"
            );
        }
    }
}
