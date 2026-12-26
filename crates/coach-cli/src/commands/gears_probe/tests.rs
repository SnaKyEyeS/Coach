//! The trial against the simulated trainer, with a person who is a script.

#![allow(clippy::unwrap_used, clippy::panic)]

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use coach_devices::transport::DeviceId;
use coach_devices::transport::sim::{OwnGears, PEDALS_ADDRESS, TRAINER, TRAINER_ADDRESS};
use coach_devices::transport::sim::{PEDALS, SimTransport};
use coach_devices::zwift::trainer::{Command, Masses, Ratio};
use serde_json::Value;
use tokio::sync::{mpsc, watch};

use super::bench::Bench;
use super::log::Log;
use super::trial::{Options, PEDAL, Person, STOP, Trial};
use super::{Variation, judge, may_judge, may_start, pedal_as_told};

mod judging;
mod leaving;
mod look;
mod rest;

/// What the script does about a line that is shown.
type React = Box<dyn FnMut(&str, &SimTransport, &watch::Sender<bool>) -> Option<&'static str>>;

/// What the simulated person does with his legs.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Legs {
    /// He pedals and stops as he is told.
    AsTold,
    /// He pedals from the first time he is told to, and never stops again.
    NeverStop,
    /// He pedals before anything was said, and never stops.
    NeverRest,
    /// Told to stop he does, some time later, and starts again by himself, for a while, at
    /// moments of no pattern.
    Restless(u64),
}

/// The legs at each line that is shown.
struct Pedaller {
    legs: Legs,
    /// The last thing he was told; what he does by himself ends with it.
    told: Arc<AtomicU64>,
}

impl Pedaller {
    fn follow(&mut self, sim: &SimTransport, line: &str) {
        let is_stop = line.trim_start().starts_with(STOP);
        if !is_stop && !line.trim_start().starts_with(PEDAL) {
            return;
        }
        let told = self.told.fetch_add(1, Ordering::Relaxed) + 1;
        match self.legs {
            Legs::AsTold => pedal_as_told(sim, line),
            Legs::NeverStop | Legs::NeverRest if is_stop => {}
            Legs::Restless(seed) if is_stop => {
                let (sim, last) = (sim.clone(), Arc::clone(&self.told));
                let mut chance = Chance(seed.wrapping_mul(7_919).wrapping_add(told));
                tokio::spawn(async move {
                    for (rpm, least, most) in [
                        (0.0, 0, 3_000),
                        (judge::CADENCE, 1_000, 12_000),
                        (0.0, 100, 5_000),
                        (judge::CADENCE, 1_000, 12_000),
                        (0.0, 100, 5_000),
                    ] {
                        let wait = Duration::from_millis(chance.between(least, most));
                        tokio::time::sleep(wait).await;
                        if last.load(Ordering::Relaxed) != told {
                            return;
                        }
                        sim.set_cadence(rpm);
                    }
                });
            }
            _ => sim.set_cadence(judge::CADENCE),
        }
    }
}

/// Numbers of no pattern, the same each time.
struct Chance(u64);

impl Chance {
    /// Evenly from 0 to 1.
    fn share(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 40) as f64 / f64::from(1 << 24)
    }

    fn between(&mut self, least: u64, most: u64) -> u64 {
        least + (self.share() * (most - least) as f64) as u64
    }

    /// Roughly normal, with this spread.
    fn spread(&mut self, by: f64) -> f64 {
        ((0..12).map(|_| self.share()).sum::<f64>() - 6.0) * by
    }
}

struct Script {
    behaviour: Option<OwnGears>,
    meter: bool,
    variation: Option<Variation>,
    legs: Legs,
    gear: u32,
    teeth: Option<(u16, u16)>,
    react: React,
}

/// Presses Enter wherever it is asked, and says that the gears had no effect.
fn agreeable(line: &str) -> Option<&'static str> {
    if line.contains("type n if the gears had no effect") {
        Some("n")
    } else if line.contains("Enter") {
        Some("")
    } else {
        None
    }
}

impl Default for Script {
    fn default() -> Self {
        Self {
            behaviour: Some(OwnGears::Obeys),
            meter: true,
            variation: None,
            legs: Legs::AsTold,
            gear: 30_000,
            teeth: None,
            react: Box::new(|line, _, _| agreeable(line)),
        }
    }
}

struct Run {
    result: Result<(), String>,
    shown: Vec<String>,
    writes: Vec<Vec<u8>>,
    /// What FTMS control was told.
    control: Vec<Vec<u8>>,
    log: String,
    sim: SimTransport,
}

impl Run {
    fn entries(&self, kind: &str) -> Vec<Value> {
        self.log
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap())
            .filter(|value| value["kind"] == kind)
            .collect()
    }

    fn verdict(&self, step: &str) -> String {
        let verdicts = self.entries("verdict");
        let found = verdicts.iter().rev().find(|v| v["step"] == step);
        found.map_or_else(String::new, |v| v["verdict"].as_str().unwrap().to_owned())
    }

    fn says(&self, text: &str) -> bool {
        self.shown.iter().any(|line| line.contains(text))
    }

    /// The gear ratios written, in order.
    fn ratios(&self) -> Vec<f64> {
        let ratio = |bytes: &Vec<u8>| match Command::parse(bytes) {
            Some(Command::Gear { ratio, .. }) => ratio.map(Ratio::value),
            _ => None,
        };
        self.writes.iter().filter_map(ratio).collect()
    }

    /// The neutral gear was told last, and the trainer released.
    fn assert_left(&self) {
        assert_eq!(self.ratios().last(), Some(&3.0), "{:#?}", self.shown);
        assert_eq!(self.control.last().unwrap(), &[0x11, 0, 0, 0, 0, 0, 0]);
        assert!(self.says("Releasing the trainer"));
    }
}

async fn run(script: Script) -> Run {
    let sim = SimTransport::new(1);
    let sim = match script.behaviour {
        Some(behaviour) => sim.with_own_gears(behaviour),
        None => sim,
    };
    let is_turning = script.legs == Legs::NeverRest;
    sim.set_cadence(if is_turning { judge::CADENCE } else { 0.0 });
    sim.set_trainer_gear(script.gear);
    let file = tempfile::NamedTempFile::new().unwrap();
    let meter = script.meter.then(|| DeviceId(PEDALS_ADDRESS.to_owned()));
    let (bench, incoming) = Bench::new(
        Arc::new(sim.clone()),
        DeviceId(TRAINER_ADDRESS.to_owned()),
        meter,
    );
    let (keys, pressed) = mpsc::unbounded_channel();
    let (stop, stopped) = watch::channel(false);
    let shown = Rc::new(RefCell::new(Vec::new()));
    let person = Person {
        say: Box::new({
            let shown = Rc::clone(&shown);
            let sim = sim.clone();
            let mut react = script.react;
            let mut pedaller = Pedaller {
                legs: script.legs,
                told: Arc::default(),
            };
            move |line| {
                shown.borrow_mut().push(line.to_owned());
                pedaller.follow(&sim, line);
                if let Some(key) = react(line, &sim, &stop) {
                    keys.send(key.to_owned()).unwrap();
                }
            }
        }),
        keys: pressed,
        stop: stopped,
    };
    let options = Options {
        variation: script.variation,
        teeth: script.teeth,
        masses: Masses::new(8.0, 75.0).unwrap(),
        forget_typeahead: false,
    };
    let log = Log::new(file.reopen().unwrap(), true);
    let result = Trial::new(bench, incoming, log, person, options)
        .run()
        .await;
    let shown = shown.borrow().clone();
    Run {
        result,
        shown,
        writes: sim.vendor_writes(),
        control: sim.control_writes(TRAINER),
        log: std::fs::read_to_string(file.path()).unwrap(),
        sim,
    }
}

/// A script that does something at the first line holding a text, and else agrees.
fn at(text: &'static str, mut act: impl FnMut(&SimTransport) + 'static) -> React {
    let mut done = false;
    Box::new(move |line, sim, _| {
        if !done && line.contains(text) {
            done = true;
            act(sim);
        }
        agreeable(line)
    })
}

/// Does something while he pedals in a gear, once: at so manyeth a line of what is measured.
/// The first two or three come every second, the others every two.
fn pedalling(
    gear: &'static str,
    number: u32,
    mut act: impl FnMut(&SimTransport, &watch::Sender<bool>) + 'static,
) -> React {
    // The lines since he began, once the gear is there.
    let (mut is_set, mut lines) = (false, None);
    Box::new(move |line, sim, stop| {
        is_set |= line.contains(gear);
        if is_set && line.starts_with(PEDAL) && lines.is_none() {
            lines = Some(0);
        }
        if let Some(count) = &mut lines
            && line.starts_with("    ")
        {
            *count += 1;
            if *count == number {
                act(sim, stop);
            }
        }
        agreeable(line)
    })
}

/// The line of the first write of a gear 0.7 times the neutral one.
const EASIER: &str = "the gear ratio 2.100";
/// Of one 1.1 times as hard.
const HARDER: &str = "the gear ratio 3.300";

#[tokio::test(start_paused = true)]
async fn a_trainer_that_obeys_is_tried_easier_first_and_then_harder() {
    let run = run(Script::default()).await;
    assert_eq!(run.result, Ok(()), "{:#?}", run.shown);
    for step in ["5", "6a", "6b"] {
        assert_eq!(run.verdict(step), "the power followed the gear", "{step}");
    }
    // Another gear and neutral before anything is measured, and each gear in one write. 1.25
    // times 3 is above what is ever written.
    assert_eq!(run.ratios(), [2.85, 3.0, 2.1, 3.0, 3.3, 3.0, 3.5, 3.0, 3.0]);
    run.assert_left();
    let stored = run.entries("stored");
    assert_eq!(stored.len(), 2);
    assert_eq!(stored[0]["ratio"], 30_000);
}

#[tokio::test(start_paused = true)]
async fn ftms_is_written_only_on_the_way_out() {
    let run = run(Script::default()).await;
    // Control asked for, then the level road of the release.
    assert_eq!(run.control, [vec![0x00], vec![0x11, 0, 0, 0, 0, 0, 0]]);
}

#[tokio::test(start_paused = true)]
async fn a_trainer_that_ignores_the_gear_never_meets_a_harder_one() {
    let run = run(Script {
        behaviour: Some(OwnGears::Ignores),
        ..Script::default()
    })
    .await;
    assert_eq!(run.result, Ok(()), "{:#?}", run.shown);
    assert_eq!(
        run.verdict("5"),
        "the trainer took the ratio and nothing changed"
    );
    assert!(run.ratios().iter().all(|&r| r <= 3.0));
    assert!(run.entries("begin").iter().all(|e| e["step"] != "6a"));
    assert!(run.says("proves nothing"));
    run.assert_left();
}

#[tokio::test(start_paused = true)]
async fn each_variation_is_tried_only_when_asked_for_and_writes_what_it_says() {
    for variation in [Variation::A, Variation::B, Variation::D] {
        let run = run(Script {
            behaviour: Some(OwnGears::Ignores),
            variation: Some(variation),
            ..Script::default()
        })
        .await;
        assert_eq!(run.result, Ok(()), "{variation:?} {:#?}", run.shown);
        assert_eq!(
            run.verdict("7"),
            "the trainer took the ratio and nothing changed"
        );
        // One in step 3, once more after the trainer was switched off, or before each gear.
        let roads = run.writes.iter().filter(|w| w.starts_with(&[0x04, 0x22]));
        let expected = if variation == Variation::D { 1 } else { 2 };
        assert_eq!(
            roads.count(),
            expected + usize::from(variation == Variation::B)
        );
        let tail = run.writes.iter().any(|w| w.ends_with(&[b'n', 2, 1]));
        let log_level = run.writes.iter().any(|w| *w == Command::LogLevel.encode());
        assert_eq!(tail && log_level, variation == Variation::A);
        assert!(run.ratios().iter().all(|&r| r <= 3.0));
    }
    let plain = run(Script {
        behaviour: Some(OwnGears::Ignores),
        ..Script::default()
    })
    .await;
    assert!(plain.entries("begin").iter().all(|e| e["step"] != "7"));
}

#[tokio::test(start_paused = true)]
async fn uneven_pedalling_gives_no_verdict_and_no_harder_gear() {
    let mut turns = 0;
    let run = run(Script {
        react: Box::new(move |line, sim, _| {
            if line.contains(" rpm") && line.starts_with("    ") {
                turns += 1;
                sim.set_cadence(if turns % 8 < 4 { 52.0 } else { 74.0 });
            }
            agreeable(line)
        }),
        ..Script::default()
    })
    .await;
    assert!(
        run.verdict("5").is_empty() || run.verdict("5").starts_with("cannot tell"),
        "{}",
        run.verdict("5")
    );
    assert!(run.ratios().iter().all(|&r| r <= 3.0));
}

#[tokio::test(start_paused = true)]
async fn one_step_waits_for_one_key_and_nothing_is_written_before_the_first() {
    let run = run(Script {
        react: Box::new(|line, sim, _| {
            if line.contains("Enter") {
                assert!(sim.vendor_writes().is_empty());
                return Some("q");
            }
            None
        }),
        ..Script::default()
    })
    .await;
    assert_eq!(run.result, Ok(()));
    assert!(run.writes.is_empty() && run.control.is_empty());
    assert!(run.says("Nothing had been written"));
}

#[tokio::test(start_paused = true)]
async fn every_write_is_announced_with_its_bytes_before_it_is_made() {
    let mut announced = 0;
    let run = run(Script {
        react: Box::new(move |line, sim, _| {
            if line.contains("Writing to the trainer") {
                assert_eq!(sim.vendor_writes().len(), announced, "{line}");
                announced += 1;
            }
            agreeable(line)
        }),
        ..Script::default()
    })
    .await;
    let lines = run
        .shown
        .iter()
        .filter(|l| l.contains("Writing to the trainer"));
    assert_eq!(lines.count(), run.writes.len());
    assert!(
        run.says("the gear ratio 3.000 [04 2a 04 10 b0 ea 01]"),
        "{:#?}",
        run.shown
    );
}

#[tokio::test(start_paused = true)]
async fn too_much_power_ends_it_and_leaves() {
    // A harder gear that brakes five times as much as it should: over 200 W.
    let run = run(Script {
        react: at(HARDER, |sim| sim.set_harder_gear_gain(5.0)),
        ..Script::default()
    })
    .await;
    let error = run.result.clone().unwrap_err();
    assert!(error.contains("over 200 W"), "{error}");
    assert!(run.says("Stop pedalling."));
    run.assert_left();
}

#[tokio::test(start_paused = true)]
async fn half_more_than_the_step_should_take_for_three_seconds_ends_it() {
    // 1.8 times what it should: under 200 W, and more than half above.
    let run = run(Script {
        react: at(HARDER, |sim| sim.set_harder_gear_gain(1.65)),
        ..Script::default()
    })
    .await;
    let error = run.result.clone().unwrap_err();
    assert!(error.contains("more than half above"), "{error}");
    run.assert_left();
}

#[tokio::test(start_paused = true)]
async fn legs_that_are_stopped_end_it() {
    let run = run(Script {
        react: pedalling(EASIER, 8, |sim, _| sim.set_cadence(30.0)),
        ..Script::default()
    })
    .await;
    let error = run.result.clone().unwrap_err();
    assert!(error.contains("cadence fell"), "{error}");
    run.assert_left();
}

#[tokio::test(start_paused = true)]
async fn a_message_that_does_not_decode_ends_it() {
    for garbled in [&[0x03, 0x08][..], &[0x19, 0x10, 0x50]] {
        let run = run(Script {
            react: at(EASIER, move |sim| sim.send_vendor_event(garbled)),
            ..Script::default()
        })
        .await;
        let error = run.result.clone().unwrap_err();
        assert!(error.contains("did not decode"), "{error}");
        run.assert_left();
    }
}

#[tokio::test(start_paused = true)]
async fn a_silent_power_meter_ends_it() {
    let run = run(Script {
        react: pedalling(EASIER, 8, |sim, _| sim.mute(PEDALS, true)),
        ..Script::default()
    })
    .await;
    let error = run.result.clone().unwrap_err();
    assert!(error.contains("no power was heard"), "{error}");
    // That he rests is not known any more: nothing is written, and he is told what to do.
    assert_eq!(run.ratios().last(), Some(&2.1));
    assert!(run.control.is_empty());
    assert!(error.contains("COULD NOT BE TOLD"), "{error}");
    assert!(
        error.ends_with("Stop pedalling, then pull the trainer's plug."),
        "{error}"
    );
}

#[tokio::test(start_paused = true)]
async fn a_lost_link_of_the_meter_ends_it() {
    let run = run(Script {
        react: pedalling(EASIER, 8, |sim, _| sim.drop_link(PEDALS)),
        ..Script::default()
    })
    .await;
    let error = run.result.clone().unwrap_err();
    assert!(error.contains("power meter was lost"), "{error}");
    // That he rests is not known any more: nothing is written, and he is told what to do.
    assert_eq!(run.ratios().last(), Some(&2.1));
    assert!(run.control.is_empty());
    assert!(error.contains("COULD NOT BE TOLD"), "{error}");
    assert!(
        error.ends_with("Stop pedalling, then pull the trainer's plug."),
        "{error}"
    );
}

#[tokio::test(start_paused = true)]
async fn a_trainer_that_drops_the_link_is_connected_again_to_be_released() {
    let run = run(Script {
        behaviour: Some(OwnGears::Drops),
        ..Script::default()
    })
    .await;
    let error = run.result.clone().unwrap_err();
    assert!(error.contains("link to the trainer was lost"), "{error}");
    // It is not told one more gear: none was found right.
    assert!(error.contains("no gear was found right"), "{error}");
    assert_eq!(run.control.last().unwrap(), &[0x11, 0, 0, 0, 0, 0, 0]);
    assert!(run.sim.connections(TRAINER) >= 2);
}

#[tokio::test(start_paused = true)]
async fn ctrl_c_leaves_as_every_stop_does() {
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
    let error = run.result.clone().unwrap_err();
    assert!(error.contains("you asked for it"), "{error}");
    run.assert_left();
}

#[tokio::test(start_paused = true)]
async fn a_trainer_that_falls_silent_after_the_hello_ends_at_the_read_back() {
    let run = run(Script {
        behaviour: Some(OwnGears::FallsSilent),
        // It says no gear of its own, so the person does.
        teeth: Some((42, 14)),
        ..Script::default()
    })
    .await;
    let error = run.result.clone().unwrap_err();
    assert!(error.contains("not read back"), "{error}");
    assert_eq!(run.control.last().unwrap(), &[0x11, 0, 0, 0, 0, 0, 0]);
}

#[tokio::test(start_paused = true)]
async fn without_the_service_nothing_is_written() {
    let run = run(Script {
        behaviour: None,
        ..Script::default()
    })
    .await;
    assert_eq!(run.result, Ok(()));
    assert!(run.says("does not offer the service"));
    assert!(run.writes.is_empty() && run.control.is_empty());
}

#[tokio::test(start_paused = true)]
async fn without_a_meter_the_trainers_own_figures_judge() {
    let run = run(Script {
        meter: false,
        ..Script::default()
    })
    .await;
    assert_eq!(run.result, Ok(()), "{:#?}", run.shown);
    assert_eq!(run.verdict("5"), "the power followed the gear");
}

#[tokio::test(start_paused = true)]
async fn the_log_holds_the_bytes_and_no_address_or_serial_number() {
    let run = run(Script::default()).await;
    assert_eq!(run.entries("start")[0]["format"], "coach-gears-probe");
    assert!(run.entries("start")[0]["tool"].is_string());
    assert_eq!(run.entries("firmware")[0]["revision"], "1.0");
    let bytes = run.entries("bytes");
    for direction in ["write", "notification", "indication", "read"] {
        assert!(
            bytes.iter().any(|b| b["direction"] == direction),
            "{direction}"
        );
    }
    assert!(bytes.iter().any(|b| b["device"] == "power-meter"));
    for kind in [
        "begin", "done", "verdict", "sample", "message", "stored", "end",
    ] {
        assert!(!run.entries(kind).is_empty(), "{kind}");
    }
    let times: Vec<u64> = run
        .entries("sample")
        .iter()
        .map(|e| e["t_ms"].as_u64().unwrap())
        .collect();
    assert!(times.is_sorted());
    assert!(!run.log.contains("SIM:") && !run.log.contains("SIM "));
    // "SIM-SERIAL" in the hexadecimal of the general information.
    assert!(!run.log.contains("53494d2d53455249414c"));
    assert!(bytes.iter().any(|b| b["redacted"] == true));
}

#[tokio::test(start_paused = true)]
async fn a_gear_the_trainer_does_not_say_is_asked_of_the_person() {
    let run = run(Script {
        gear: 0,
        ..Script::default()
    })
    .await;
    let error = run.result.unwrap_err();
    assert!(error.contains("--chainring"), "{error}");
    assert!(run.writes.iter().all(|w| !w.starts_with(&[0x04])));
}

#[test]
fn a_real_trial_starts_only_at_the_persons_word() {
    assert!(may_start(false, false).is_err());
    assert!(may_start(false, true).is_ok());
    assert!(may_start(true, false).is_ok());
}

#[tokio::test(start_paused = true)]
async fn the_persons_teeth_give_the_neutral_gear_when_the_trainer_says_none() {
    let run = run(Script {
        gear: 0,
        teeth: Some((52, 14)),
        ..Script::default()
    })
    .await;
    // 3.71 is more than is ever written.
    assert!(run.says("the neutral gear is 3.5000"), "{:#?}", run.shown);
    assert!(run.ratios().iter().all(|&r| r <= 3.5));
}

#[tokio::test(start_paused = true)]
async fn each_step_waits_for_its_own_key() {
    let mut prompts = 0;
    let run = run(Script {
        react: Box::new(move |line, _, _| {
            line.contains("Enter").then(|| {
                prompts += 1;
                if prompts == 1 { "" } else { "q" }
            })
        }),
        ..Script::default()
    })
    .await;
    assert_eq!(run.writes, [Command::Hello { with_tail: false }.encode()]);
    assert_eq!(run.control.last().unwrap(), &[0x11, 0, 0, 0, 0, 0, 0]);
}

// What a step says.

#[tokio::test(start_paused = true)]
async fn a_gear_that_is_too_heavy_to_turn_is_a_finding_and_ends_only_its_step() {
    // 30 rpm is all he can do in the easier gear, which is a harder one, or in the first of the
    // harder ones.
    for (gear, step) in [(EASIER, "5"), (HARDER, "6a")] {
        let mut is_set = false;
        let run = run(Script {
            react: Box::new(move |line, sim, _| {
                if line.contains("Writing to") {
                    is_set = line.contains(gear) || (is_set && line.contains("request"));
                }
                if is_set && line.starts_with(PEDAL) {
                    sim.set_cadence(30.0);
                }
                agreeable(line)
            }),
            ..Script::default()
        })
        .await;
        assert_eq!(run.result, Ok(()), "{:#?}", run.shown);
        assert!(run.verdict(step).contains("too heavy to turn"), "{step}");
        let found = &run.entries("not-up-to-speed")[0];
        assert_eq!(found["fastest_rpm"].as_f64().unwrap().round(), 30.0);
        // Nothing harder comes after it.
        let hardest = run.ratios().into_iter().fold(0.0, f64::max);
        assert!(hardest <= if step == "5" { 3.0 } else { 3.3 }, "{hardest}");
        run.assert_left();
    }
}

#[tokio::test(start_paused = true)]
async fn a_stretch_at_another_cadence_is_pedalled_again() {
    let mut turns = 0;
    let run = run(Script {
        react: Box::new(move |line, sim, _| {
            if line.starts_with(PEDAL) {
                turns += 1;
                // The first at neutral: 75 rpm, some 150 W.
                sim.set_cadence(if turns == 1 { 75.0 } else { judge::CADENCE });
            }
            agreeable(line)
        }),
        ..Script::default()
    })
    .await;
    assert_eq!(run.result, Ok(()), "{:#?}", run.shown);
    assert!(run.says("that was 75 rpm and says nothing of the gear"));
    assert_eq!(run.verdict("5"), "the power followed the gear");
}

#[tokio::test(start_paused = true)]
async fn a_neutral_gear_in_which_nobody_pedals_or_the_legs_give_up_is_not_measured() {
    for (line, said) in [(1, "nobody pedalled"), (10, "the cadence fell")] {
        let run = run(Script {
            react: pedalling("Step 4", line, |sim, _| sim.set_cadence(0.0)),
            ..Script::default()
        })
        .await;
        let error = run.result.clone().unwrap_err();
        assert!(error.contains(said), "{error}");
        let done = run.entries("done");
        assert!(done.iter().all(|entry| entry["step"] != "4"), "{done:?}");
        assert!(!error.contains("reckons with another gear"), "{error}");
    }
}

#[tokio::test(start_paused = true)]
async fn who_takes_ten_seconds_to_get_up_to_speed_can_do_all_of_it() {
    let mut since = 0.0;
    let run = run(Script {
        react: Box::new(move |line, sim, _| {
            if line.starts_with(PEDAL) {
                since = 0.0;
                sim.set_cadence(5.0);
            }
            if line.starts_with("    ") {
                since += 1.0;
                sim.set_cadence(f64::min(5.0 + 5.5 * since, judge::CADENCE));
            }
            agreeable(line)
        }),
        ..Script::default()
    })
    .await;
    assert_eq!(run.result, Ok(()), "{:#?}", run.shown);
    for step in ["5", "6a", "6b"] {
        assert_eq!(run.verdict(step), "the power followed the gear", "{step}");
    }
}

#[tokio::test(start_paused = true)]
async fn no_gear_is_tried_when_neutral_is_far_from_a_light_level_road() {
    // 190 W at 60 rpm where the model says 85: the first time, or once it follows.
    for behaviour in [OwnGears::Obeys, OwnGears::ObeysFromTheSecond] {
        let run = run(Script {
            behaviour: Some(behaviour),
            react: at("Step 1", |sim| sim.set_own_gear_factor(1.35)),
            ..Script::default()
        })
        .await;
        let error = run.result.clone().unwrap_err();
        assert!(error.contains("reckons with another gear"), "{error}");
        assert_eq!(run.ratios(), [2.85, 3.0]);
    }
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

#[tokio::test(start_paused = true)]
async fn a_gear_that_was_lost_is_told_again_and_the_trial_goes_on() {
    for gear in [EASIER, "the gear ratio 3.000"] {
        let run = run(Script {
            react: at(gear, |sim| sim.lose_vendor_writes(1)),
            ..Script::default()
        })
        .await;
        assert!(run.says("it is told again"), "{:#?}", run.shown);
        assert_eq!(run.result, Ok(()), "{:#?}", run.shown);
        assert_eq!(run.verdict("5"), "the power followed the gear");
        run.assert_left();
    }
}

#[tokio::test(start_paused = true)]
async fn no_variation_writes_a_harder_gear_even_if_it_is_seen_to_work() {
    for variation in [Variation::A, Variation::B, Variation::D] {
        let mut is_uneven = true;
        let mut lines = 0;
        let run = run(Script {
            variation: Some(variation),
            // Uneven in step 5, so that it says nothing, and even in step 7.
            react: Box::new(move |line, sim, _| {
                is_uneven &= !line.contains("Step 7");
                if is_uneven && line.starts_with("    ") {
                    lines += 1;
                    sim.set_cadence(if lines % 16 < 8 { 53.0 } else { 67.0 });
                }
                agreeable(line)
            }),
            ..Script::default()
        })
        .await;
        assert_eq!(run.result, Ok(()), "{variation:?} {:#?}", run.shown);
        assert_eq!(run.verdict("7"), "the power followed the gear");
        assert!(run.ratios().iter().all(|&r| r <= 3.0), "{variation:?}");
        run.assert_left();
    }
}

#[tokio::test(start_paused = true)]
async fn on_a_large_chainring_no_harder_gear_is_tried_or_judged_and_it_is_said_before() {
    // 50 on 14.
    let run = run(Script {
        gear: 35_714,
        teeth: Some((50, 14)),
        ..Script::default()
    })
    .await;
    assert!(run.says("There is no harder gear to try"));
    assert!(run.says("passes 200 W at about"));
    assert_eq!(run.verdict("5"), "the power followed the gear");
    for step in ["6a", "6b"] {
        assert_eq!(run.verdict(step), "", "{step}");
    }
    assert!(run.ratios().iter().all(|&r| r <= 3.5));
}

// What it says before, and writes down.

#[tokio::test(start_paused = true)]
async fn the_person_is_told_what_to_do_before_step_one() {
    for meter in [true, false] {
        let run = run(Script {
            meter,
            ..Script::default()
        })
        .await;
        let line = |text: &str| run.shown.iter().position(|l| l.contains(text));
        for text in ["Feet still until it says", "pull the trainer's plug"] {
            assert!(line(text).unwrap() < line("Step 1:").unwrap(), "{text}");
        }
        assert_eq!(run.says("WITHOUT A POWER METER"), !meter);
        assert_eq!(run.says("which is weaker"), !meter);
    }
}

#[test]
fn a_real_trainer_is_judged_by_its_own_figures_only_when_that_is_asked_for() {
    assert!(may_judge(false, false, false).is_err());
    assert!(may_judge(false, true, false).is_ok());
    assert!(may_judge(false, false, true).is_ok());
    assert!(may_judge(true, false, false).is_ok());
}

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
    let times = |entries: Vec<Value>| -> Vec<u64> {
        let time = |e: &Value| e["t_ms"].as_u64().unwrap();
        entries.iter().map(time).collect()
    };
    let is_write = |e: &Value| e["direction"] == "write";
    let writes: Vec<Value> = run.entries("bytes").into_iter().filter(is_write).collect();
    let told: Vec<Vec<u8>> = writes
        .iter()
        .map(|e| coach_devices::capture::from_hex(e["data"].as_str().unwrap()).unwrap())
        .collect();
    let sent = run.sim.written(TRAINER);
    assert!(told.iter().eq(sent.iter().map(|w| &w.data)));
    let of_meter = |e: &Value| e["device"] == "power-meter";
    let samples = run.entries("sample").into_iter().filter(of_meter).collect();
    let samples = times(samples);
    assert!(samples.windows(2).all(|w| w[1] - w[0] <= 1_100) || samples.is_empty());
    let neutral = run.entries("neutral");
    assert!(neutral[0]["ratio"] == 3.0 && neutral[0]["from"].is_string());
    let start = &run.entries("start")[0];
    assert!(start["unix_s"].is_u64() && start["utc"].as_str().unwrap().ends_with('Z'));
}
