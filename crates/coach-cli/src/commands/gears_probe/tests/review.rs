//! What the independent review before the first trial found (2026-12-26), and the cures of
//! it.

use std::time::Duration;

use futures::FutureExt;

use super::super::judge::{Guard, Setting, Verdict, Window, judge};
use super::super::may_judge;
use coach_devices::zwift::trainer::estimated_power;

use super::*;

/// The beginning of the first step with a harder gear.
const STEP_6A: &str = "Step 6a";
/// 50 teeth on 14, times 10 000: more than is ever written.
const FIFTY_ON_14: u32 = 35_714;

impl Run {
    /// Writes to the vendor's service with their times, in milliseconds.
    fn timed_writes(&self) -> Vec<(u64, Command)> {
        let command = |entry: &Value| {
            let bytes = coach_devices::capture::from_hex(entry["data"].as_str()?).unwrap();
            Some((entry["t_ms"].as_u64()?, Command::parse(&bytes)?))
        };
        self.entries("bytes")
            .iter()
            .filter(|entry| entry["direction"] == "write")
            .filter_map(command)
            .collect()
    }

    /// When this gear was first written, if it was.
    fn first_told(&self, wanted: f64) -> Option<u64> {
        self.timed_writes().into_iter().find_map(|(at, command)| {
            let Command::Gear { ratio, .. } = command else {
                return None;
            };
            (ratio? == Ratio::new(wanted)?).then_some(at)
        })
    }

    /// What the power meter said.
    fn powers(&self) -> Vec<f64> {
        self.entries("sample")
            .iter()
            .filter(|e| e["device"] == "power-meter")
            .map(|e| e["power"].as_f64().unwrap())
            .collect()
    }

    /// The most by which the power rose within three seconds.
    fn largest_rise(&self) -> f64 {
        let powers = self.powers();
        let rises = powers.windows(4).map(|w| w[3] - w[0]);
        rises.fold(0.0, f64::max)
    }

    fn time_of(&self, kind: &str) -> u64 {
        self.entries(kind)[0]["t_ms"].as_u64().unwrap()
    }

    /// The trainer was given all of the way out, or the person was told that it was not.
    fn assert_left_or_told(&self, when: &str) {
        let told = match &self.result {
            Err(error) => error.contains("COULD NOT BE TOLD") && error.contains("unplug"),
            Ok(()) => false,
        };
        if self.writes.is_empty() || told {
            return;
        }
        let ratios = self.ratios();
        assert!(
            ratios.last().is_none_or(|&r| (r - 3.0).abs() < 1e-9),
            "{when}: {ratios:?}"
        );
        let mut roads = self.writes.iter().filter(|w| w.starts_with(&[0x04, 0x22]));
        let level = Command::Road(Road::LEVEL).encode();
        assert!(roads.next_back().is_none_or(|w| *w == level), "{when}");
        let release = [0x11, 0, 0, 0, 0, 0, 0];
        assert_eq!(self.control.last().unwrap(), &release, "{when}");
    }
}

/// Does this at the line with this number, and else agrees.
fn at_line(
    number: usize,
    mut act: impl FnMut(&SimTransport, &watch::Sender<bool>) + 'static,
) -> React {
    let mut count = 0;
    Box::new(move |line, sim, stop| {
        count += 1;
        if count == number {
            act(sim, stop);
        }
        agreeable(line)
    })
}

/// How many lines a whole trial shows.
async fn lines_of_a_trial() -> usize {
    run(Script {
        incline_check: true,
        ..Script::default()
    })
    .await
    .shown
    .len()
}

// The way out.

#[tokio::test(start_paused = true)]
async fn ctrl_c_at_any_moment_leaves_with_the_neutral_gear_a_level_road_and_the_release() {
    for number in (1..=lines_of_a_trial().await).step_by(3) {
        let run = run(Script {
            incline_check: true,
            react: at_line(number, |_, stop| {
                stop.send_replace(true);
            }),
            ..Script::default()
        })
        .await;
        run.assert_left_or_told(&format!("Ctrl-C at line {number}"));
        // The last few lines are after the last thing to wait for.
        assert!(
            run.result.is_err() || number + 4 > run.shown.len(),
            "{number}"
        );
    }
}

#[tokio::test(start_paused = true)]
async fn a_link_lost_at_any_moment_leaves_all_the_same_once_it_is_back() {
    for number in (2..=lines_of_a_trial().await).step_by(3) {
        let run = run(Script {
            incline_check: true,
            react: at_line(number, |sim, _| sim.drop_link(TRAINER)),
            ..Script::default()
        })
        .await;
        run.assert_left_or_told(&format!("the link lost at line {number}"));
    }
}

#[tokio::test(start_paused = true)]
async fn a_defect_in_the_program_at_any_moment_leaves_as_every_stop_does() {
    // Up to the way out: a defect there is another test.
    for number in (1..=120).step_by(7) {
        let run = run(Script {
            react: at_line(number, |_, _| panic!("asked for by a test")),
            ..Script::default()
        })
        .await;
        let error = run.result.clone().unwrap_err();
        assert!(error.contains("a defect in the program"), "{error}");
        run.assert_left_or_told(&format!("a defect at line {number}"));
    }
}

#[tokio::test(start_paused = true)]
async fn a_defect_on_the_way_out_still_says_to_unplug_the_trainer() {
    let mut is_done = false;
    let script = Script {
        react: Box::new(move |line, _, stop| {
            if line.contains(HARDER) {
                stop.send_replace(true);
            }
            if line == "Leaving." && !std::mem::replace(&mut is_done, true) {
                panic!("asked for by a test");
            }
            agreeable(line)
        }),
        ..Script::default()
    };
    let ended = std::panic::AssertUnwindSafe(run(script))
        .catch_unwind()
        .await;
    let run = ended.unwrap_or_else(|_| panic!("the program ended with the harder gear set"));
    assert!(run.result.unwrap_err().contains("unplug"));
}

#[tokio::test(start_paused = true)]
async fn a_link_that_is_gone_with_a_harder_gear_set_is_said_at_once_with_what_to_do() {
    let started = tokio::time::Instant::now();
    let lost = std::rc::Rc::new(std::cell::Cell::new(None));
    let said = std::rc::Rc::new(std::cell::Cell::new(None));
    let run = run(Script {
        react: Box::new({
            let (lost, said) = (Rc::clone(&lost), Rc::clone(&said));
            let mut is_harder = false;
            move |line, sim, _| {
                is_harder |= line.contains(HARDER);
                if is_harder && lost.get().is_none() && line.contains("reads back") {
                    lost.set(Some(started.elapsed()));
                    // It does not come back: out of reach, or taken by another app.
                    sim.delay_connects(TRAINER, Duration::from_secs(60));
                    sim.drop_link(TRAINER);
                }
                if lost.get().is_some() && said.get().is_none() && line.contains("nplug") {
                    said.set(Some(started.elapsed()));
                }
                agreeable(line)
            }
        }),
        ..Script::default()
    })
    .await;
    assert!(run.result.unwrap_err().contains("COULD NOT BE TOLD"));
    let after = said.get().unwrap() - lost.get().unwrap();
    assert!(after < Duration::from_secs(5), "after {after:?}");
}

#[tokio::test(start_paused = true)]
async fn the_neutral_gear_and_the_level_road_are_told_before_the_release() {
    let run = run(Script {
        react: Box::new(|line, _, stop| {
            if line.contains(HARDER) {
                stop.send_replace(true);
            }
            agreeable(line)
        }),
        ..Script::default()
    })
    .await;
    let written: Vec<String> = run
        .entries("bytes")
        .iter()
        .filter(|e| e["direction"] == "write")
        .map(|e| e["data"].as_str().unwrap().to_owned())
        .collect();
    let last = |start: &str| written.iter().rposition(|w| w.starts_with(start)).unwrap();
    assert!(last("042a") < last("0422"), "{written:?}");
    assert!(last("0422") < last("11"), "{written:?}");
}

#[tokio::test(start_paused = true)]
async fn a_neutral_gear_that_is_lost_on_the_way_out_is_said() {
    // The writes need no response: nothing but the read-back can tell.
    let mut is_harder = false;
    let run = run(Script {
        react: Box::new(move |line, sim, stop| {
            is_harder |= line.contains(HARDER);
            if is_harder && line.contains("reads back") {
                stop.send_replace(true);
            }
            if line == "Leaving." {
                sim.lose_vendor_writes(u32::MAX);
            }
            agreeable(line)
        }),
        ..Script::default()
    })
    .await;
    let error = run.result.clone().unwrap_err();
    assert!(
        error.contains("COULD NOT BE TOLD") && error.contains("unplug"),
        "{error}"
    );
    assert!(run.says("the neutral gear was NOT read back"));
}

#[tokio::test(start_paused = true)]
async fn a_neutral_gear_that_is_lost_on_the_way_out_is_told_again() {
    let mut is_harder = false;
    let run = run(Script {
        react: Box::new(move |line, sim, stop| {
            is_harder |= line.contains(HARDER);
            if is_harder && line.contains("reads back") {
                stop.send_replace(true);
            }
            if line == "Leaving." {
                sim.lose_vendor_writes(1);
            }
            agreeable(line)
        }),
        ..Script::default()
    })
    .await;
    run.assert_left();
}

#[tokio::test(start_paused = true)]
async fn a_neutral_gear_that_does_not_arrive_after_a_harder_one_is_noticed() {
    let mut is_harder = false;
    let run = run(Script {
        react: Box::new(move |line, sim, _| {
            is_harder |= line.contains(HARDER);
            if is_harder && line.contains("the gear ratio 3.000") {
                is_harder = false;
                sim.lose_vendor_writes(1);
            }
            agreeable(line)
        }),
        ..Script::default()
    })
    .await;
    // Seen before the next step, whatever is then done about it.
    let line = |text: &str| run.shown.iter().position(|l| l.contains(text));
    let next = line("Step 6b").unwrap_or(run.shown.len());
    let mut between = run.shown[line(HARDER).unwrap()..next].iter();
    let is_noticed = |l: &String| l.contains("reads back 3.0000") || l.contains("Stopped");
    assert!(between.any(is_noticed), "{:#?}", run.shown);
}

// What the legs may meet.

#[tokio::test(start_paused = true)]
async fn a_neutral_gear_that_is_too_hard_is_not_what_the_way_out_leaves() {
    // The trainer reckons with twice the gear that it is told: 510 W at 60 rpm.
    let run = run(Script {
        react: at("Step 1", |sim| sim.set_own_gear_factor(2.0)),
        ..Script::default()
    })
    .await;
    assert!(run.result.as_ref().unwrap_err().contains("over 200 W"));
    tokio::time::sleep(Duration::from_secs(5)).await;
    let (watts, _) = run.sim.legs();
    assert!(watts < 200.0, "{watts:.0} W at 60 rpm after leaving");
}

#[tokio::test(start_paused = true)]
async fn no_gear_is_tried_when_neutral_is_far_from_a_light_level_road() {
    // 190 W at 60 rpm where the model says 85.
    let run = run(Script {
        react: at("Step 1", |sim| sim.set_own_gear_factor(1.35)),
        ..Script::default()
    })
    .await;
    assert!(
        run.first_told(3.3).is_none(),
        "{:.0} W",
        run.powers().into_iter().fold(0.0, f64::max)
    );
}

#[tokio::test(start_paused = true)]
async fn the_way_back_to_neutral_does_not_come_all_at_once() {
    // A trainer that follows only from the second ratio on, and believes in another real gear:
    // the first ride at neutral says nothing of what neutral will be.
    let run = run(Script {
        behaviour: Some(OwnGears::ObeysFromTheSecond),
        gear: FIFTY_ON_14,
        react: at("Step 1", |sim| sim.set_own_gear_factor(1.5)),
        ..Script::default()
    })
    .await;
    let (rise, most) = (
        run.largest_rise(),
        run.powers()[20..].iter().copied().fold(0.0, f64::max),
    );
    assert!(
        rise < 100.0,
        "{rise:.0} W within three seconds, up to {most:.0} W"
    );
}

#[tokio::test(start_paused = true)]
async fn on_a_trainer_that_does_as_it_is_told_no_order_brings_more_than_eighty_watts() {
    // On 50 by 14 no harder gear is tried: less comes than on 42 by 14.
    for (gear, incline_check, least) in [(30_000, true, 30.0), (FIFTY_ON_14, true, 30.0)] {
        let run = run(Script {
            gear,
            incline_check,
            ..Script::default()
        })
        .await;
        assert_eq!(run.result, Ok(()));
        let rise = run.largest_rise();
        assert!((least..=85.0).contains(&rise), "{gear}: {rise:.0} W");
    }
}

#[tokio::test(start_paused = true)]
async fn no_harder_gear_is_written_while_the_power_is_not_heard() {
    let mut is_harder = false;
    let run = run(Script {
        react: Box::new(move |line, sim, _| {
            is_harder |= line.contains(STEP_6A);
            if is_harder && line.contains("first 10 s as it is") {
                sim.mute(PEDALS, true);
            }
            agreeable(line)
        }),
        ..Script::default()
    })
    .await;
    assert_eq!(run.first_told(3.3), None);
}

#[tokio::test(start_paused = true)]
async fn no_harder_gear_is_written_to_legs_that_turn_much_faster_than_asked() {
    let run = run(Script {
        react: at(STEP_6A, |sim| sim.set_cadence(78.0)),
        ..Script::default()
    })
    .await;
    assert_eq!(run.first_told(3.3), None);
}

#[tokio::test(start_paused = true)]
async fn a_q_typed_while_a_gear_is_set_leaves_at_once() {
    let typed = Rc::new(std::cell::Cell::new(false));
    let run = run(Script {
        react: Box::new({
            let mut is_harder = false;
            move |line, _, _| {
                is_harder |= line.contains(HARDER);
                if is_harder && line.contains("reads back") && !typed.replace(true) {
                    return Some("q");
                }
                agreeable(line)
            }
        }),
        ..Script::default()
    })
    .await;
    let after = run.time_of("stop") - run.first_told(3.3).unwrap();
    assert!(after < 2_000, "left after {after} ms");
}

/// The most power that the stop rules let pass for good at 60 rpm.
fn passes(baseline: f64, ratio: f64, incline: f64, cadence: f64) -> f64 {
    let is_stopped = |watts: f64| {
        let mut guard = Guard::new(83.0);
        guard.neutral = 3.0;
        guard.measured_at_neutral(baseline, 60.0);
        guard.set(Setting { ratio, incline }, Duration::ZERO);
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
    // Baseline in the neutral gear, the step's gear and slope, cadence: the most that passes.
    for (baseline, ratio, incline, cadence, most) in [
        (85.0, 2.1, 0.0, 60.0, 127.0),
        (85.0, 3.3, 0.0, 60.0, 162.0),
        (85.0, 3.5, 0.0, 60.0, 189.0),
        (85.0, 3.0, 1.0, 60.0, 200.0),
        (85.0, 3.3, 0.0, 66.0, 200.0),
        (128.0, 2.1, 0.0, 60.0, 190.0),
        (128.0, 3.3, 0.0, 60.0, 200.0),
        (190.0, 3.3, 0.0, 60.0, 200.0),
    ] {
        let passes = passes(baseline, ratio, incline, cadence);
        let case = (baseline, ratio, incline, cadence);
        assert!((passes - most).abs() < 2.0, "{case:?}: {passes}");
    }
}

// What it says.

#[tokio::test(start_paused = true)]
async fn a_harder_gear_that_is_none_is_not_said_to_have_done_nothing() {
    let run = run(Script {
        gear: FIFTY_ON_14,
        ..Script::default()
    })
    .await;
    assert_eq!(run.verdict("5"), "the power followed the gear");
    for step in ["6a", "6b"] {
        assert!(!run.verdict(step).contains("nothing changed"), "{step}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_slope_that_brakes_twice_as_much_is_told_from_the_right_one() {
    let mut said = Vec::new();
    for factor in [1.0, 2.0] {
        let run = run(Script {
            incline_check: true,
            react: at("Step 1", move |sim| sim.set_own_slope_factor(factor)),
            ..Script::default()
        })
        .await;
        said.push(run.verdict("8 (+1 %)"));
    }
    assert_ne!(said[0], said[1]);
}

#[tokio::test(start_paused = true)]
async fn a_slope_with_the_wrong_sign_ends_it_and_is_not_said_to_be_followed() {
    let run = run(Script {
        incline_check: true,
        react: at("Step 1", |sim| sim.set_own_slope_factor(-1.0)),
        ..Script::default()
    })
    .await;
    // Down is up: more than half above what 1 % down should take.
    let error = run.result.clone().unwrap_err();
    assert!(error.contains("more than half above"), "{error}");
    assert!(!run.says("the power followed the road"));
    run.assert_left();
}

#[tokio::test(start_paused = true)]
async fn a_trainer_that_takes_ten_seconds_to_follow_is_still_seen_to_follow() {
    for seconds in [2, 5, 10] {
        let run = run(Script {
            react: at("Step 1", move |sim| {
                sim.set_own_gear_lag(Duration::from_secs(seconds));
            }),
            ..Script::default()
        })
        .await;
        for step in ["5", "6a", "6b"] {
            assert_eq!(
                run.verdict(step),
                "the power followed the gear",
                "{seconds} s, {step}"
            );
        }
    }
}

/// Numbers of no pattern, the same each time, evenly from -1 to 1.
struct Chance(u64);

impl Chance {
    fn next(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 40) as f64 / f64::from(1 << 23) - 1.0
    }

    /// Roughly normal, with this spread.
    fn spread(&mut self, by: f64) -> f64 {
        (0..12).map(|_| self.next()).sum::<f64>() / 2.0 * by
    }
}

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

// What it hears, and writes down.

#[tokio::test(start_paused = true)]
async fn a_message_that_was_heard_all_along_does_not_end_the_first_gear() {
    let run = run(Script {
        react: at("Step 1", |sim| {
            sim.set_vendor_chatter(Some(&[0x19, 0x10, 0x50]))
        }),
        ..Script::default()
    })
    .await;
    assert_eq!(
        run.verdict("5"),
        "the power followed the gear",
        "{:?}",
        run.result
    );
}

#[tokio::test(start_paused = true)]
async fn the_log_alone_tells_every_order_with_its_time_and_the_power_of_every_second() {
    let run = run(Script::default()).await;
    let writes = run.timed_writes();
    assert_eq!(writes.len(), run.writes.len());
    assert!(
        writes
            .iter()
            .zip(&run.writes)
            .all(|(told, sent)| told.1.encode() == *sent)
    );
    let samples = run.entries("sample");
    let times: Vec<u64> = samples
        .iter()
        .filter(|e| e["device"] == "power-meter")
        .map(|e| e["t_ms"].as_u64().unwrap())
        .collect();
    let harder = run.first_told(3.3).unwrap();
    let within = times
        .iter()
        .filter(|t| (harder..harder + 30_000).contains(t));
    assert!((29..=31).contains(&within.count()));
}

#[tokio::test(start_paused = true)]
async fn the_log_alone_tells_what_was_taken_for_neutral_and_why() {
    let run = run(Script::default()).await;
    let neutral = run.entries("neutral");
    assert!(
        neutral
            .iter()
            .any(|e| e["ratio"] == 3.0 && e["from"].is_string())
    );
    assert!(run.entries("start")[0]["unix_s"].is_u64());
    let utc = run.entries("start")[0]["utc"].as_str().unwrap().to_owned();
    assert!(utc.ends_with('Z') && utc.contains('T'), "{utc}");
}

// The judge, with the review's synthetic noise: scatter in watts, and a cadence of its own in
// each stretch (`wander`), to which the legs may add while the gear is set.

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

// The cures, further.

/// No ratio that reaches the trainer is more than a tenth of neutral above the one that
/// reached it before. A lost write never reaches it, so this holds against the trainer's
/// side, not against what the tool meant to send.
fn assert_climbs_in_tenths(run: &Run, when: &str) {
    let ratios = run.ratios();
    // The first is the neutral gear.
    let tenth = 0.1 * ratios.first().copied().unwrap_or_default();
    for pair in ratios.windows(2) {
        assert!(pair[1] - pair[0] <= tenth + 2e-4, "{when}: {ratios:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn no_write_of_the_trial_raises_the_ratio_by_more_than_a_tenth_of_neutral() {
    let behaviours = [
        OwnGears::Obeys,
        OwnGears::Ignores,
        OwnGears::FallsSilent,
        OwnGears::Drops,
        OwnGears::ObeysFromTheSecond,
    ];
    let variations = [None, Some(Variation::A), Some(Variation::C)];
    for behaviour in behaviours {
        for gear in [30_000, FIFTY_ON_14] {
            for variation in variations {
                let run = run(Script {
                    behaviour: Some(behaviour),
                    gear,
                    variation,
                    incline_check: true,
                    ..Script::default()
                })
                .await;
                assert_climbs_in_tenths(&run, &format!("{behaviour:?} {gear} {variation:?}"));
            }
        }
    }
    let lines = lines_of_a_trial().await;
    for number in (1..=lines).step_by(3) {
        // Writes lost from this line on: the climbs, their retries and the way out.
        for lost in [1, 2, 4, u32::MAX] {
            let run = run(Script {
                react: at_line(number, move |sim, _| sim.lose_vendor_writes(lost)),
                ..Script::default()
            })
            .await;
            assert_climbs_in_tenths(&run, &format!("{lost} lost at line {number}"));
        }
        // And the way out from wherever Ctrl-C or a lost link finds it, with two lost.
        for is_link in [false, true] {
            let run = run(Script {
                react: at_line(number, move |sim, stop| {
                    if is_link {
                        sim.drop_link(TRAINER);
                    } else {
                        stop.send_replace(true);
                        sim.lose_vendor_writes(2);
                    }
                }),
                ..Script::default()
            })
            .await;
            assert_climbs_in_tenths(&run, &format!("stopped at line {number}, {is_link}"));
        }
    }
}

#[tokio::test(start_paused = true)]
async fn the_way_out_from_an_easier_gear_climbs_to_neutral_in_tenths() {
    let run = run(Script {
        react: Box::new(|line, _, stop| {
            if line.contains(EASIER) {
                stop.send_replace(true);
            }
            agreeable(line)
        }),
        ..Script::default()
    })
    .await;
    let ratios = run.ratios();
    let from = ratios.iter().position(|&r| (r - 2.1).abs() < 1e-6).unwrap();
    assert_eq!(ratios[from..], [2.1, 2.4, 2.7, 3.0]);
    run.assert_left();
}

#[tokio::test(start_paused = true)]
async fn after_too_much_at_neutral_the_easiest_gear_is_left() {
    let run = run(Script {
        react: at("Step 1", |sim| sim.set_own_gear_factor(1.35)),
        ..Script::default()
    })
    .await;
    let error = run.result.clone().unwrap_err();
    assert!(error.contains("reckons with another gear"), "{error}");
    assert_eq!(run.ratios().last(), Some(&0.75), "{:#?}", run.shown);
}

#[tokio::test(start_paused = true)]
async fn no_gear_on_the_way_back_is_written_while_the_cadence_is_off() {
    let run = run(Script {
        react: at(EASIER, |sim| sim.set_cadence(80.0)),
        ..Script::default()
    })
    .await;
    let error = run.result.clone().unwrap_err();
    assert!(error.contains("no gear could be written"), "{error}");
    // Nothing between the easier gear and the stop; the way out then climbs.
    let stopped = run.time_of("stop");
    let between = run.first_told(2.4).unwrap();
    assert!(between >= stopped, "{between} {stopped}");
    run.assert_left();
}

#[tokio::test(start_paused = true)]
async fn a_cadence_that_comes_back_lets_the_way_back_go_on() {
    let run = run(Script {
        react: Box::new(move |line, sim, _| {
            if line.contains(EASIER) {
                sim.set_cadence(80.0);
            }
            if line.contains("waiting before the next gear") {
                sim.set_cadence(judge::CADENCE);
            }
            agreeable(line)
        }),
        ..Script::default()
    })
    .await;
    assert!(run.says("waiting before the next gear"));
    assert_eq!(run.result, Ok(()), "{:#?}", run.shown);
}

#[tokio::test(start_paused = true)]
async fn a_neutral_gear_that_was_lost_after_a_step_is_told_again_and_the_trial_goes_on() {
    let mut is_easier = false;
    let run = run(Script {
        react: Box::new(move |line, sim, _| {
            is_easier |= line.contains(EASIER);
            if is_easier && line.contains("the gear ratio 3.000") {
                is_easier = false;
                sim.lose_vendor_writes(1);
            }
            agreeable(line)
        }),
        ..Script::default()
    })
    .await;
    assert!(run.says("it is told again"), "{:#?}", run.shown);
    assert_eq!(run.result, Ok(()), "{:#?}", run.shown);
    assert_eq!(run.verdict("5"), "the power followed the gear");
    run.assert_left();
}

#[tokio::test(start_paused = true)]
async fn the_plug_is_said_before_step_one_and_first_at_a_failure() {
    let run = run(Script {
        react: at(EASIER, |sim| sim.mute(PEDALS, true)),
        ..Script::default()
    })
    .await;
    let line = |text: &str| run.shown.iter().position(|l| l.contains(text)).unwrap();
    let plug = "STOP PEDALLING, then pull the trainer's plug";
    assert!(line(plug) < line("Step 1:"));
    let failure = line("Stopped:");
    assert!(run.shown[failure - 1].contains(plug), "{:#?}", run.shown);
    assert!(run.result.clone().unwrap_err().starts_with(plug));
}

#[tokio::test(start_paused = true)]
async fn on_a_large_chainring_no_harder_gear_is_tried_or_judged_and_it_is_said_before() {
    let run = run(Script {
        gear: FIFTY_ON_14,
        teeth: Some((50, 14)),
        incline_check: true,
        ..Script::default()
    })
    .await;
    assert!(
        run.says("There is no harder gear to try"),
        "{:#?}",
        run.shown
    );
    assert!(run.says("--incline-check is best left out"));
    assert!(run.says("passes 200 W at about"));
    for step in ["6a", "6b"] {
        assert_eq!(run.verdict(step), "", "{step}");
    }
    assert!(run.ratios().iter().all(|&r| r <= 3.5));
}

#[tokio::test(start_paused = true)]
async fn without_a_meter_the_person_is_told_what_that_costs() {
    let run = run(Script {
        meter: false,
        ..Script::default()
    })
    .await;
    assert!(run.says("WITHOUT A POWER METER"));
}

#[test]
fn a_real_trainer_is_judged_by_its_own_figures_only_when_that_is_asked_for() {
    assert!(may_judge(false, false, false).is_err());
    assert!(may_judge(false, true, false).is_ok());
    assert!(may_judge(false, false, true).is_ok());
    assert!(may_judge(true, false, false).is_ok());
}

#[tokio::test(start_paused = true)]
async fn the_slope_check_says_how_far_the_change_is_from_the_models() {
    let run = run(Script {
        incline_check: true,
        react: at("Step 1", |sim| sim.set_own_slope_factor(2.0)),
        ..Script::default()
    })
    .await;
    let said = run.verdict("8 (+1 %)");
    assert!(said.contains("times as much as the model says"), "{said}");
    assert!(run.says("at equal cadence"));
    let times = run.entries("verdict");
    let up = times.iter().find(|v| v["step"] == "8 (+1 %)").unwrap();
    let share = up["change"].as_f64().unwrap() / up["expected_change"].as_f64().unwrap();
    assert!((1.6..2.4).contains(&share), "{share}");
}
