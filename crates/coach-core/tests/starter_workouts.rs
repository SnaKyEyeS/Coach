//! The workouts that come with the app (`examples/workouts/`): each is what was asked of
//! it, block for block, in per cent of FTP.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::path::Path;
use std::time::Duration;

use coach_core::problem::Validate as _;
use coach_core::units::Watts;
use coach_core::workout::{Limits, Node, PowerUnit, Target, Workout};

const FOLDER: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/workouts");

/// File, name, tags, minutes, and the blocks as [`blocks`] writes them: seconds and per
/// cent of FTP, "~" a ramp and "to" a range.
const STARTERS: [(&str, &str, &[&str], u64, &str); 6] = [
    (
        "1-recovery-spin.json",
        "Recovery spin",
        &["recovery"],
        30,
        "1800 55",
    ),
    (
        "2-endurance-1h.json",
        "Endurance, 1 h",
        &["endurance"],
        60,
        "600 50~65, 2700 68, 300 55",
    ),
    (
        "3-endurance-with-tempo.json",
        "Endurance with tempo",
        &["endurance", "tempo"],
        75,
        "600 50~70, 3x(600 80, 300 65), 900 68, 300 55",
    ),
    (
        "4-sweet-spot-3x10.json",
        "Sweet spot 3 × 10",
        &["sweet spot"],
        60,
        "600 50~75, 180 55, 3x(600 90, 300 55), 120 50to55",
    ),
    (
        "5-threshold-2x15.json",
        "Threshold 2 × 15",
        &["threshold"],
        65,
        "600 50~75, 2x(60 100, 120 55), 2x(900 98, 420 55), 300 50to55",
    ),
    (
        "6-vo2-max-5x3.json",
        "VO2 max 5 × 3",
        &["vo2 max"],
        55,
        "600 50~75, 2x(60 105, 120 55), 180 55, 5x(180 115, 180 50), 360 50to55",
    ),
];

fn blocks(nodes: &[Node]) -> String {
    let ftp = |unit: PowerUnit| assert_eq!(unit, PowerUnit::PercentFtp, "suits any rider");
    let written: Vec<String> = nodes
        .iter()
        .map(|node| match node {
            Node::Repeat(repeat) => format!("{}x({})", repeat.times, blocks(&repeat.steps)),
            Node::Step(step) => {
                let target = match step.target {
                    Target::Steady { value, unit } => {
                        ftp(unit);
                        value.to_string()
                    }
                    Target::Ramp { from, to, unit } => {
                        ftp(unit);
                        format!("{from}~{to}")
                    }
                    Target::Range { low, high, unit } => {
                        ftp(unit);
                        format!("{low}to{high}")
                    }
                    Target::FreeRide => "free".to_owned(),
                };
                assert!(step.cue.is_some(), "a cue for each step");
                format!("{} {target}", step.duration.as_secs())
            }
        })
        .collect();
    written.join(", ")
}

#[test]
fn the_folder_holds_the_six_and_nothing_else() {
    let mut files: Vec<String> = fs::read_dir(FOLDER)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    files.sort();
    let expected: Vec<&str> = STARTERS.iter().map(|starter| starter.0).collect();
    assert_eq!(files, expected);
}

#[test]
fn each_is_what_was_asked_of_it() {
    for (file, name, tags, minutes, expected) in STARTERS {
        let text = fs::read_to_string(Path::new(FOLDER).join(file)).unwrap();
        let workout = Workout::from_json(&text).unwrap_or_else(|problems| {
            panic!("{file}: {problems}");
        });
        workout.validate().unwrap();
        assert_eq!(workout.name, name);
        assert_eq!(workout.tags, tags, "{name}");
        assert!(
            !workout.description.is_empty() && !workout.description.contains('\n'),
            "{name}"
        );
        assert_eq!(blocks(&workout.steps), expected, "{name}");
        let resolved = workout.resolve(Watts(200), &Limits::default()).unwrap();
        let total = resolved.duration();
        assert_eq!(total, Duration::from_secs(minutes * 60), "{name}");
    }
}
