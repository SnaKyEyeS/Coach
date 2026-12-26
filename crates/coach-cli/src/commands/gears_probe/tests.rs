//! The trial against the simulated trainer, with a person who is a script.

#![allow(clippy::unwrap_used, clippy::panic)]

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use coach_devices::transport::DeviceId;
use coach_devices::transport::sim::{OwnGears, PEDALS_ADDRESS, TRAINER, TRAINER_ADDRESS};
use coach_devices::transport::sim::{PEDALS, SimTransport};
use coach_devices::zwift::trainer::{Command, Masses, Ratio, Road};
use serde_json::Value;
use tokio::sync::{mpsc, watch};

use super::bench::Bench;
use super::log::Log;
use super::trial::{Options, Person, Trial};
use super::{Variation, judge, may_start};

mod review;
mod second;
mod third;

/// What the script does about a line that is shown.
type React = Box<dyn FnMut(&str, &SimTransport, &watch::Sender<bool>) -> Option<&'static str>>;

struct Script {
    behaviour: Option<OwnGears>,
    meter: bool,
    variation: Option<Variation>,
    incline_check: bool,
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
            incline_check: false,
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

    /// A gear no harder than neutral and a level road were told last, and the trainer released.
    fn assert_left(&self) {
        let last_ratio = self.ratios().last().copied();
        // No harder than neutral, and no harder than it had.
        assert!(last_ratio.is_some_and(|r| r <= 3.0), "{:?}", self.shown);
        let level = Command::Road(Road::LEVEL).encode();
        let mut roads = self.writes.iter().filter(|w| w.starts_with(&[0x04, 0x22]));
        assert_eq!(roads.next_back(), Some(&level));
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
    sim.set_cadence(judge::CADENCE);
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
            move |line| {
                shown.borrow_mut().push(line.to_owned());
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
        incline_check: script.incline_check,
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

/// The line of the first write of a gear 0.7 times the neutral one.
const EASIER: &str = "the gear ratio 2.100";
/// Of one 1.1 times as hard.
const HARDER: &str = "the gear ratio 3.300";

#[tokio::test(start_paused = true)]
async fn a_trainer_that_obeys_is_tried_easier_first_and_then_harder() {
    let run = run(Script {
        incline_check: true,
        ..Script::default()
    })
    .await;
    assert_eq!(run.result, Ok(()), "{:#?}", run.shown);
    for step in ["5", "6a", "6b"] {
        assert_eq!(run.verdict(step), "the power followed the gear", "{step}");
    }
    assert_eq!(run.verdict("8 (+1 %)"), "the power followed the road");
    assert_eq!(run.verdict("8 (-1 %)"), "the power followed the road");
    let ratios = run.ratios();
    let first = |wanted: f64| ratios.iter().position(|r| (r - wanted).abs() < 1e-6);
    assert!(first(2.1).unwrap() < first(3.3).unwrap(), "{ratios:?}");
    // 1.25 times 3 is above what is ever written.
    assert!(
        ratios.iter().all(|r| (0.75..=3.5).contains(r)),
        "{ratios:?}"
    );
    assert!(first(3.5).is_some());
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
        incline_check: true,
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
    for variation in [Variation::A, Variation::B, Variation::C, Variation::D] {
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
        let roads = run
            .writes
            .iter()
            .filter(|w| w.starts_with(&[0x04, 0x22]))
            .count();
        let tail = run.writes.iter().any(|w| w.ends_with(&[b'n', 2, 1]));
        let log_level = run.writes.iter().any(|w| *w == Command::LogLevel.encode());
        assert_eq!(tail && log_level, variation == Variation::A);
        assert_eq!(roads > 60, variation == Variation::C, "{roads}");
        assert!(run.ratios().iter().all(|&r| r <= 3.0));
    }
    let plain = run(Script {
        behaviour: Some(OwnGears::Ignores),
        ..Script::default()
    })
    .await;
    assert!(
        plain
            .entries("begin")
            .iter()
            .all(|e| e["step"] != "7" && e["step"] != "8")
    );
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
    assert!(error.contains("unplug"), "{error}");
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
        react: at(EASIER, |sim| sim.set_cadence(30.0)),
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
        react: at(EASIER, |sim| sim.mute(PEDALS, true)),
        ..Script::default()
    })
    .await;
    let error = run.result.clone().unwrap_err();
    assert!(error.contains("no power was heard"), "{error}");
    run.assert_left();
}

#[tokio::test(start_paused = true)]
async fn a_lost_link_of_the_meter_ends_it() {
    let run = run(Script {
        react: at(EASIER, |sim| sim.drop_link(PEDALS)),
        ..Script::default()
    })
    .await;
    let error = run.result.clone().unwrap_err();
    assert!(error.contains("power meter was lost"), "{error}");
    run.assert_left();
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
    // The neutral gear drops the link again, so it cannot be said to have arrived.
    assert!(error.contains("COULD NOT BE TOLD"), "{error}");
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
    assert!(error.contains("does not read back"), "{error}");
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
