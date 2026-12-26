//! What the second independent look found (2026-12-26), at the repaired trial: above all what
//! the way out may do to a person who pedals on.

use std::cell::{Cell, RefCell};
use std::time::Duration;

use super::super::judge::{Verdict, Window, judge};
use super::*;
use coach_devices::zwift::trainer::estimated_power;

/// The way out as the trainer and the legs had it.
struct WayOut {
    run: Run,
    /// The gear that had reached the trainer when it began.
    from: f64,
    /// And those that reached it on the way out.
    told: Vec<f64>,
    /// What the legs gave then, in watts, at the cadence that they keep.
    legs: f64,
    /// The most that they gave from then until five seconds after the end.
    most: f64,
    lasted: Duration,
}

impl WayOut {
    fn most_told(&self) -> f64 {
        self.told.iter().copied().fold(0.0, f64::max)
    }
}

/// Runs the script and watches its way out. The person pedals on all the while.
async fn way_out(script: Script) -> WayOut {
    let start = tokio::time::Instant::now();
    let begun = Rc::new(Cell::new(None));
    let most = Rc::new(Cell::new(0.0_f64));
    let mut react = script.react;
    let run = run(Script {
        react: Box::new({
            let (begun, most) = (Rc::clone(&begun), Rc::clone(&most));
            move |line, sim, stop| {
                if line == "Leaving." && begun.get().is_none() {
                    begun.set(Some((
                        sim.vendor_writes().len(),
                        sim.legs().0,
                        start.elapsed(),
                    )));
                }
                if begun.get().is_some() {
                    most.set(most.get().max(sim.legs().0));
                }
                react(line, sim, stop)
            }
        }),
        ..script
    })
    .await;
    let (writes, legs, at) = begun.get().unwrap();
    let lasted = start.elapsed() - at;
    let before = run.writes[..writes].iter();
    let ratio = |bytes: &Vec<u8>| match Command::parse(bytes) {
        Some(Command::Gear { ratio, .. }) => ratio.map(Ratio::value),
        _ => None,
    };
    let from = before.filter_map(ratio).next_back().unwrap();
    let told = run.writes[writes..].iter().filter_map(ratio).collect();
    tokio::time::sleep(Duration::from_secs(5)).await;
    let most = most.get().max(run.sim.legs().0);
    WayOut {
        run,
        from,
        told,
        legs,
        most,
        lasted,
    }
}

/// Does this once at the first read-back of the first easier gear.
fn in_the_easier_gear(mut act: impl FnMut(&SimTransport, &watch::Sender<bool>) + 'static) -> React {
    let mut is_done = false;
    Box::new(move |line, sim, stop| {
        if !is_done && line.contains("reads back 2.1000") {
            is_done = true;
            act(sim, stop);
        }
        agreeable(line)
    })
}

// The way out.

#[tokio::test(start_paused = true)]
#[ignore = "open: the way out climbs to neutral after a stop, also blind and at 80 rpm"]
async fn a_stop_in_an_easier_gear_is_not_answered_with_harder_ones() {
    let stops: [(&str, React); 4] = [
        (
            "80 rpm: too fast for a gear in a step",
            in_the_easier_gear(|sim, _| sim.set_cadence(80.0)),
        ),
        (
            "the power meter is silent",
            in_the_easier_gear(|sim, _| sim.mute(PEDALS, true)),
        ),
        (
            "the power meter is gone",
            in_the_easier_gear(|sim, _| sim.drop_link(PEDALS)),
        ),
        (
            "Ctrl-C",
            in_the_easier_gear(|_, stop| {
                stop.send_replace(true);
            }),
        ),
    ];
    let mut climbs = Vec::new();
    for (when, react) in stops {
        let out = way_out(Script {
            react,
            ..Script::default()
        })
        .await;
        assert!(out.run.result.is_err(), "{when}");
        if out.most_told() > out.from + 1e-6 {
            climbs.push(when);
        }
    }
    assert!(climbs.is_empty(), "{climbs:?}");
}

#[tokio::test(start_paused = true)]
#[ignore = "open: blind on the way out, it climbs to 247 or 555 W on a trainer that is wrong"]
async fn legs_that_go_on_after_a_blind_stop_meet_no_more_than_before_it() {
    // It follows from the second ratio on, so that step 4 said nothing of neutral.
    let mut most = Vec::new();
    for factor in [1.0, 1.35, 1.5, 2.0] {
        let out = way_out(Script {
            behaviour: Some(OwnGears::ObeysFromTheSecond),
            react: in_the_easier_gear(move |sim, _| {
                sim.set_own_gear_factor(factor);
                sim.mute(PEDALS, true);
            }),
            ..Script::default()
        })
        .await;
        // What the gear takes that he had when it stopped.
        let had = estimated_power(out.from * factor, 60.0, 83.0, 0.0);
        most.push((factor, had, out.most));
    }
    assert!(
        most.iter().all(|(_, had, most)| *most <= 1.05 * had),
        "{most:?}"
    );
}

#[tokio::test(start_paused = true)]
#[ignore = "open: the untried easiest gear is told where an easier one was the load"]
async fn a_trainer_for_which_easier_is_harder_is_not_left_in_the_easiest_gear() {
    // The first ratio, neutral, was measured for a minute and was right.
    let out = way_out(Script {
        behaviour: Some(OwnGears::Inverts),
        ..Script::default()
    })
    .await;
    assert!(out.run.result.as_ref().unwrap_err().contains("over 200 W"));
    assert_eq!(out.told.last(), Some(&3.0));
}

#[tokio::test(start_paused = true)]
async fn after_a_blow_in_a_harder_gear_the_way_out_only_goes_down() {
    // The legs come down slowly: over 200 W are still heard when neutral is set again.
    for lag in [1, 3, 6] {
        let out = way_out(Script {
            react: at(HARDER, move |sim| {
                sim.set_harder_gear_gain(5.0);
                sim.set_own_gear_lag(Duration::from_secs(lag));
            }),
            ..Script::default()
        })
        .await;
        let mut gears = vec![out.from];
        gears.extend(&out.told);
        assert!(gears.is_sorted_by(|a, b| a >= b), "{gears:?}");
        assert!(out.most <= out.legs + 5.0);
    }
}

#[tokio::test(start_paused = true)]
#[ignore = "open: neutral, measured and right, is called too much for what lingers of a slope"]
async fn what_lingers_of_a_blow_is_not_said_of_neutral() {
    let run = run(Script {
        incline_check: true,
        react: at("Step 8", |sim| sim.set_own_slope_factor(10.0)),
        ..Script::default()
    })
    .await;
    let error = run.result.unwrap_err();
    assert!(error.contains("over 200 W"), "{error}");
    assert!(!error.contains("the easiest gear"), "{error}");
}

#[tokio::test(start_paused = true)]
async fn the_way_out_ends_within_three_minutes_whatever_the_link_does() {
    // As long as a second Ctrl-C is ignored.
    for case in [
        "it comes and goes",
        "nothing arrives",
        "it never comes back",
    ] {
        let out = way_out(Script {
            react: Box::new({
                let (mut is_easier, mut is_leaving) = (false, false);
                move |line, sim, stop| {
                    if !is_easier && line.contains("reads back 2.1000") {
                        is_easier = true;
                        stop.send_replace(true);
                    }
                    if line == "Leaving." {
                        is_leaving = true;
                        match case {
                            "it comes and goes" => {
                                sim.delay_connects(TRAINER, Duration::from_secs(19));
                            }
                            "nothing arrives" => {
                                sim.lose_vendor_writes(u32::MAX);
                                sim.silence_control(TRAINER, true);
                            }
                            _ => {
                                sim.delay_connects(TRAINER, Duration::from_secs(3600));
                                sim.drop_link(TRAINER);
                            }
                        }
                    }
                    if is_leaving && case == "it comes and goes" && line.contains("Writing to") {
                        sim.drop_link(TRAINER);
                    }
                    agreeable(line)
                }
            }),
            ..Script::default()
        })
        .await;
        assert!(
            out.lasted < Duration::from_secs(180),
            "{case}: {:?}",
            out.lasted
        );
        let error = out.run.result.unwrap_err();
        assert!(error.contains("COULD NOT BE TOLD"), "{case}: {error}");
        assert!(error.starts_with("STOP PEDALLING"), "{case}: {error}");
    }
}

#[tokio::test(start_paused = true)]
#[ignore = "open: only a line that is q and nothing else leaves"]
async fn a_q_typed_in_haste_leaves_as_well() {
    for typed in ["qq", "quit", "q q"] {
        let is_typed = Rc::new(Cell::new(false));
        let run = run(Script {
            react: Box::new({
                let is_typed = Rc::clone(&is_typed);
                move |line, _, _| {
                    if line.contains("reads back 2.1000") && !is_typed.replace(true) {
                        return Some(typed);
                    }
                    agreeable(line)
                }
            }),
            ..Script::default()
        })
        .await;
        assert!(run.says("Left at your word"), "{typed}");
    }
}

// What is taken for right.

#[tokio::test(start_paused = true)]
#[ignore = "open: step 4 is done although nobody pedalled in the half minute that it measures"]
async fn a_neutral_gear_in_which_the_legs_gave_up_is_not_taken_for_a_light_road() {
    let run = run(Script {
        react: Box::new({
            let mut seconds = None;
            move |line, sim, _| {
                if line.contains("Step 4") {
                    seconds = Some(0);
                }
                if let Some(count) = &mut seconds
                    && line.starts_with("    ")
                {
                    *count += 2;
                    if *count == 24 {
                        sim.set_cadence(0.0);
                    }
                }
                agreeable(line)
            }
        }),
        ..Script::default()
    })
    .await;
    let done = run.entries("done");
    assert!(done.iter().all(|entry| entry["step"] != "4"), "{done:?}");
    // Nor for a trainer that is wrong.
    let error = run.result.unwrap_err();
    assert!(!error.contains("reckons with another gear"), "{error}");
}

#[tokio::test(start_paused = true)]
#[ignore = "open: the slope comes in one step: 1 % read as 10 % is 600 W"]
async fn a_slope_of_which_the_scale_is_wrong_does_not_come_all_at_once() {
    let mut rises = Vec::new();
    for factor in [1.0, 2.0, 5.0, 10.0] {
        let run = run(Script {
            incline_check: true,
            react: at("Step 8", move |sim| sim.set_own_slope_factor(factor)),
            ..Script::default()
        })
        .await;
        let powers: Vec<f64> = run
            .entries("sample")
            .iter()
            .filter(|e| e["device"] == "power-meter")
            .map(|e| e["power"].as_f64().unwrap())
            .collect();
        let rise = powers.windows(4).map(|w| w[3] - w[0]).fold(0.0, f64::max);
        rises.push((factor, rise));
    }
    assert!(rises.iter().all(|(_, rise)| *rise <= 160.0), "{rises:?}");
}

// The variations.

/// Pedals unevenly in step 5, so that it says nothing, and evenly in step 7.
fn uneven_until_step_7() -> React {
    let mut is_uneven = true;
    let mut turns = 0;
    Box::new(move |line, sim, _| {
        if line.contains("Step 7") {
            is_uneven = false;
            sim.set_cadence(judge::CADENCE);
        }
        if is_uneven && line.starts_with("    ") {
            turns += 1;
            sim.set_cadence(if turns % 8 < 4 { 52.0 } else { 69.0 });
        }
        agreeable(line)
    })
}

#[tokio::test(start_paused = true)]
async fn no_variation_writes_a_harder_gear_even_if_it_is_seen_to_work() {
    for variation in [Variation::A, Variation::B, Variation::C, Variation::D] {
        for behaviour in [OwnGears::Obeys, OwnGears::ObeysFromTheSecond] {
            let run = run(Script {
                behaviour: Some(behaviour),
                variation: Some(variation),
                incline_check: true,
                react: uneven_until_step_7(),
                ..Script::default()
            })
            .await;
            assert_eq!(run.result, Ok(()), "{variation:?} {:#?}", run.shown);
            assert_eq!(run.verdict("7"), "the power followed the gear");
            assert!(run.ratios().iter().all(|&r| r <= 3.0), "{variation:?}");
            run.assert_left();
            // After every hello a level road and the masses come before the first gear.
            let commands: Vec<Command> = run
                .writes
                .iter()
                .filter_map(|w| Command::parse(w))
                .collect();
            let first = |wanted: fn(&Command) -> bool| commands.iter().position(wanted).unwrap();
            let road = first(|c| matches!(c, Command::Road(_)));
            let masses = first(|c| matches!(c, Command::Gear { ratio: None, .. }));
            let gear = first(|c| matches!(c, Command::Gear { ratio: Some(_), .. }));
            assert!(road < masses && masses < gear, "{commands:?}");
        }
    }
}

#[tokio::test(start_paused = true)]
#[ignore = "open: variation a gives 10 s from the plug to 60 rpm, where 15 are asked for"]
async fn somebody_who_gets_up_to_speed_as_he_was_told_can_do_variation_a() {
    let run = run(Script {
        behaviour: Some(OwnGears::Ignores),
        variation: Some(Variation::A),
        react: Box::new({
            // The seconds since he began to pedal again.
            let mut seconds: Option<f64> = None;
            move |line, sim, _| {
                if line.contains("Switch the trainer off and on again") {
                    sim.set_cadence(0.0);
                    seconds.get_or_insert(0.0);
                }
                if let Some(since) = &mut seconds
                    && line.starts_with("    ")
                {
                    *since += 2.0;
                    sim.set_cadence((4.0 * *since).min(judge::CADENCE));
                }
                agreeable(line)
            }
        }),
        ..Script::default()
    })
    .await;
    assert_eq!(
        run.verdict("7"),
        "the trainer took the ratio and nothing changed",
        "{:#?}",
        run.shown
    );
}

#[tokio::test(start_paused = true)]
#[ignore = "open: after a variation c that was not tried the road is told every second for good"]
async fn a_variation_that_was_not_tried_writes_nothing_more() {
    let trainer: Rc<RefCell<Option<(SimTransport, usize)>>> = Rc::default();
    let run = run(Script {
        behaviour: Some(OwnGears::Ignores),
        variation: Some(Variation::C),
        react: Box::new({
            let trainer = Rc::clone(&trainer);
            move |line, sim, _| {
                if line.contains("Step 7: variation") {
                    sim.set_cadence(80.0);
                }
                if line.contains("Step 7: not tried") {
                    *trainer.borrow_mut() = Some((sim.clone(), sim.vendor_writes().len()));
                }
                // At the next prompt he does not press a key.
                trainer
                    .borrow()
                    .is_none()
                    .then(|| agreeable(line))
                    .flatten()
            }
        }),
        ..Script::default()
    });
    assert!(
        tokio::time::timeout(Duration::from_secs(600), run)
            .await
            .is_err()
    );
    let (sim, before) = trainer.borrow_mut().take().unwrap();
    assert_eq!(sim.vendor_writes().len() - before, 0);
}

// The judge.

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

/// Numbers of no pattern, roughly normal, the same each time.
struct Chance(u64);

impl Chance {
    fn next(&mut self) -> f64 {
        let mut one = || {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (self.0 >> 40) as f64 / f64::from(1 << 23) - 1.0
        };
        (0..12).map(|_| one()).sum::<f64>() / 2.0
    }
}

/// How many of a thousand people get this verdict from a trainer that obeys. The cadence
/// wanders by `wander` rpm, each second much like the last; the power scatters by `scatter` of
/// itself and 4 W; and `drift` rpm are added while the gear is set.
fn seen(with_it: f64, expected: f64, wander: f64, scatter: f64, drift: f64) -> usize {
    let mut chance = Chance(11);
    let road = |rpm: f64| estimated_power(3.0, rpm, 83.0, 0.0);
    let mut stretch = |seconds: usize, at_60: f64, cadence: f64| {
        let mut window = Window::default();
        let (mut off, keep) = (wander * chance.next(), 0.8_f64);
        for _ in 0..seconds {
            off = keep * off + (1.0 - keep * keep).sqrt() * wander * chance.next();
            let rpm = cadence + off;
            window.cadence.push(rpm);
            let scatter = (scatter * at_60).hypot(4.0) * chance.next();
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
