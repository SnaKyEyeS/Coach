use proptest::prelude::*;

use super::*;
use crate::problem::from_json;

/// The example of the module's documentation.
fn documented() -> String {
    include_str!("../json.rs")
        .lines()
        .skip_while(|line| *line != "//! ```json")
        .skip(1)
        .take_while(|line| *line != "//! ```")
        .map(|line| line.trim_start_matches("//!"))
        .collect()
}

fn problems(json: &str) -> Vec<String> {
    match Workout::from_json(json) {
        Ok(_) => Vec::new(),
        Err(problems) => problems.all().iter().map(ToString::to_string).collect(),
    }
}

#[test]
fn the_documented_example_reads_as_described() -> Result<(), Problems> {
    let workout = Workout::from_json(&documented())?;
    let minutes = |minutes: u64| Duration::from_secs(minutes * 60);
    let mut expected = Workout::new("Sweet spot 3 × 10")
        .step(Step::new(minutes(10), Target::percent_ramp(45.0, 70.0)).with_cue("Warm-up"))
        .repeat(
            3,
            &[
                Step::new(minutes(10), Target::percent_range(87.0, 92.0)).with_cue("Sweet spot"),
                Step::new(minutes(5), Target::percent(50.0)).with_cue("Easy"),
            ],
        )
        .step(
            Step::new(minutes(1), Target::watts(250.0))
                .with_cadence(CadenceTarget::between(60.0, 70.0)),
        )
        .step(Step::new(minutes(5), Target::FreeRide));
    expected.description = "Hard but steady.".to_owned();
    expected.tags = vec!["sweet spot".to_owned()];
    assert_eq!(workout, expected);

    // And it is written as documented, but for the order of nothing.
    let value = |text: &str| serde_json::from_str::<Value>(text).ok();
    assert_eq!(value(&workout.to_json()), value(&documented()));
    Ok(())
}

#[test]
fn a_part_of_something_else_carries_no_version() {
    let workout = Workout::new("w").step(Step::new(Duration::from_millis(1500), Target::FreeRide));
    assert_eq!(
        serde_json::to_string(&workout).ok().as_deref(),
        Some(r#"{"name":"w","steps":[{"duration_s":1.5,"target":{"type":"free_ride"}}]}"#)
    );
}

#[test]
fn every_mistake_in_the_shape_is_reported_with_its_place() {
    let found = problems(
        r#"{"format": "zwo", "version": 2, "nam": "x", "tags": "a", "steps": [
            {"duration_s": "10m", "target": {"type": "steady", "value": 50}},
            {"repeat": 2.5, "steps": [
                {"duration": 60, "target": {"type": "range", "low": 80, "high": null, "unit": "%"}},
                {"duration_s": -1, "target": {"type": "zone"}, "cadence_rpm": 90},
                7
            ], "cue": "x"},
            {"duration_s": 60, "target": 50},
            {"duration_s": 60, "target": {"type": "free_ride", "value": 5}, "cue": null}
        ]}"#,
    );
    // Unknown fields come first in each object, then the known ones in order.
    assert_eq!(
        found,
        [
            "nam: is not a known field (format, version, name, description, tags, steps)",
            "format: must be \"coach-workout\", not \"zwo\"",
            "version: must be 1, not 2: a newer app is needed to read it",
            "name: is missing",
            "tags: must be a list, not a text",
            "steps[0].duration_s: must be a number, not a text",
            "steps[0].target.unit: is missing",
            "steps[1].cue: is not a known field (repeat, steps)",
            "steps[1].repeat: must be a whole number, not 2.5",
            "steps[1].steps[0].duration: is not a known field (duration_s, target, cue, cadence_rpm)",
            "steps[1].steps[0].duration_s: is missing",
            "steps[1].steps[0].target.unit: must be percent_ftp or watts, not \"%\"",
            "steps[1].steps[0].target.high: is missing",
            "steps[1].steps[1].duration_s: must be a number of seconds, not -1",
            "steps[1].steps[1].target.type: must be steady, range, ramp or free_ride",
            "steps[1].steps[1].cadence_rpm: must be an object, not a number",
            "steps[1].steps[2]: must be an object, not a number",
            "steps[2].target: must be an object, not a number",
            "steps[3].target.value: is not a known field (type)",
        ]
    );
    assert!(problems("[]")[0].contains("must be an object, not a list"));
    assert_eq!(problems("{").len(), 1);
}

#[test]
fn every_value_that_cannot_be_ridden_is_reported_with_its_place() {
    let step = |fields: &str| format!(r#"{{"duration_s": 60, "target": {{{fields}}}}}"#);
    let json = format!(
        r#"{{"name": "", "tags": [""], "steps": [
            {}, {}, {}, {{"repeat": 0, "steps": []}},
            {{"repeat": 2, "steps": [
                {{"duration_s": 0, "target": {{"type": "free_ride"}}, "cadence_rpm": {{"low": 90, "high": 80}}}}
            ]}}
        ]}}"#,
        step(r#""type": "steady", "value": 250, "unit": "percent_ftp""#),
        step(r#""type": "steady", "value": 1300, "unit": "watts""#),
        step(r#""type": "range", "low": 90, "high": 80, "unit": "percent_ftp""#),
    );
    assert_eq!(
        problems(&json),
        [
            "name: must not be empty",
            "tags[0]: must have 1 to 50 characters",
            "steps[0].target: asks for 250 % of FTP, above the cap of 200 %",
            "steps[1].target: asks for more than 1200 W",
            "steps[2].target: has a range from 90 down to 80",
            "steps[3].repeat: must be at least 1",
            "steps[3].steps: must not be empty",
            "steps[4].steps[0].duration_s: lasts 0 s, outside 1 to 21600 s",
            "steps[4].steps[0].cadence_rpm: has an invalid cadence",
        ]
    );
    assert_eq!(
        problems(r#"{"name": "w", "steps": []}"#),
        ["steps: the workout has no steps"]
    );
    let long = r#"{"name": "w", "steps": [{"repeat": 3000, "steps": [
        {"duration_s": 3600, "target": {"type": "free_ride"}}]}]}"#;
    assert_eq!(
        problems(long),
        [
            "steps: the workout has 3000 steps, more than the 2000 allowed",
            "steps: the workout lasts longer than 12 h",
        ]
    );
}

#[test]
fn a_mistake_inside_something_else_keeps_its_place() {
    #[derive(Debug, serde::Deserialize)]
    struct Shelf {
        workouts: Vec<Workout>,
    }
    impl Validate for Shelf {
        fn check(&self, _: &mut Report) {
            assert!(!self.workouts.is_empty());
        }
    }
    let json = r#"{"workouts": [{"name": "w", "steps": [{"duration_s": 60}]}]}"#;
    assert_eq!(
        from_json::<Shelf>(json)
            .map(|_| ())
            .map_err(|e| e.to_string().replace(" at line 1 column 59", "")),
        Err("workouts[0]: steps[0].target: is missing".to_owned())
    );
}

/// Steps that pass every check, in the precision that is kept.
fn steps() -> impl Strategy<Value = Step> {
    let power = || {
        prop_oneof![
            (0_u32..=200).prop_map(f64::from),
            0.0..=200.0_f64,
            Just(66.7)
        ]
    };
    let unit = prop_oneof![Just(PowerUnit::PercentFtp), Just(PowerUnit::Watts)];
    let target = (0..4, power(), power(), unit).prop_map(|(kind, a, b, unit)| match kind {
        0 => Target::Steady { value: a, unit },
        1 => Target::Range {
            low: a.min(b),
            high: a.max(b),
            unit,
        },
        2 => Target::Ramp {
            from: a,
            to: b,
            unit,
        },
        _ => Target::FreeRide,
    });
    let cadence = proptest::option::of((1.0_f32..120.0, 0.0_f32..40.0));
    let duration = prop_oneof![(1_u64..300).prop_map(|s| s * 1000), 1000_u64..300_000];
    (duration, target, ".{0,20}", cadence).prop_map(|(millis, target, cue, cadence)| Step {
        cadence: cadence.map(|(low, more)| CadenceTarget::between(low, low + more)),
        ..Step::new(Duration::from_millis(millis), target).with_cue(cue)
    })
}

/// Whole trees, repeats up to two deep.
pub(crate) fn workouts() -> impl Strategy<Value = Workout> {
    let node = steps()
        .prop_map(Node::Step)
        .prop_recursive(2, 12, 3, |inner| {
            (1_u32..5, proptest::collection::vec(inner, 1..4))
                .prop_map(|(times, steps)| Repeat { times, steps }.into())
        });
    let tags = proptest::collection::vec("[a-z][a-z ]{0,8}", 0..3);
    (
        "[^\\s].{0,30}",
        ".{0,60}",
        tags,
        proptest::collection::vec(node, 1..6),
    )
        .prop_map(|(name, description, tags, steps)| Workout {
            name,
            description,
            tags,
            steps,
        })
}

proptest! {
    #[test]
    fn what_is_written_reads_back_the_same(workout in workouts()) {
        let json = workout.to_json();
        let read: Result<Workout, _> = serde_json::from_str(&json);
        prop_assert_eq!(read.map_err(|e| e.to_string()), Ok(workout.clone()), "{}", json);
        // Also by way of a parsed value, as it travels through an MCP call.
        let value = serde_json::to_value(&workout).map_err(|e| TestCaseError::fail(e.to_string()))?;
        let read: Result<Workout, _> = serde_json::from_value(value);
        prop_assert_eq!(read.map_err(|e| e.to_string()), Ok(workout));
    }

    #[test]
    fn a_valid_workout_can_be_ridden_as_long_as_planned(workout in workouts()) {
        prop_assume!(workout.validate().is_ok());
        let resolved = workout.resolve(Watts(200), &Limits::default());
        prop_assert!(resolved.is_ok(), "{:?}", resolved);
        if let Ok(resolved) = resolved {
            prop_assert_eq!(resolved.duration(), workout.duration());
            prop_assert_eq!(resolved.steps().len(), workout.step_count());
        }
    }

    #[test]
    fn nothing_makes_the_reader_panic(text in ".{0,200}") {
        let _ = Workout::from_json(&text);
    }
}
