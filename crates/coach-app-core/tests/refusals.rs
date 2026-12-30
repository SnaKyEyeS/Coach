//! What a rider reads of a refused command is a plain sentence.
//!
//! A sweep over commands a rider can get refused: none of the texts holds a path of a
//! check, a name of the program or a library's words. It covers the commands below, not
//! every error the app can have: those of devices, the disk and intervals.icu are built
//! from their kinds in the tests of `plain`.

#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use coach_app_core::command::{Command, Failure};
use common::Bench;
use serde_json::{Value, json};

/// A sentence, without a check's path, a name of the program or `::`.
fn assert_plain(text: &str) {
    let first = text.chars().next().unwrap_or('a');
    assert!(
        !first.is_lowercase() || text.starts_with("intervals.icu"),
        "not a sentence: {text}"
    );
    assert!(!text.contains("::") && !text.contains('!'), "{text}");
    for word in text.split_whitespace() {
        let before = word.strip_suffix(':');
        assert!(
            !before.is_some_and(|word| word.contains(['_', '[', ']'])),
            "{text}"
        );
    }
}

async fn refused(bench: &Bench, command: Value) -> String {
    let command: Command = serde_json::from_value(command).unwrap();
    let told = format!("{command:?}");
    let error = bench.app.dispatch(command).await.err();
    let error = error.unwrap_or_else(|| panic!("not refused: {told}"));
    Failure::from(&error).message
}

#[tokio::test]
async fn files_that_are_refused_are_told_plainly() {
    let bench = Bench::new();
    let folder = bench.root.path();
    let files = [
        ("nothing.json", "{"),
        ("other.json", r#"{"a_field": 1}"#),
        (
            "plan.json",
            r#"{"format": "coach-plan", "version": 2, "weeks": 0}"#,
        ),
        (
            "workout.json",
            r#"{"format": "coach-workout", "version": 1, "name": "w",
                "steps": [{"duration_s": -1, "target": {"type": "x"}}]}"#,
        ),
        ("old.json", r#"{"format": "coach-plan", "version": 1}"#),
        (
            "road.gpx",
            "<gpx><trk><trkseg><trkpt lat=\"x\"/></trkseg></trk></gpx>",
        ),
        (
            "bad.zwo",
            "<workout_file><workout><Nothing/></workout></workout_file>",
        ),
        (
            "bad.erg",
            "[COURSE HEADER]\n[END COURSE HEADER]\n[COURSE DATA]\n1 x\n",
        ),
        ("bad.fit", "\x0e\x10\x00\x00\x00\x00\x00\x00.FIT\x00\x00"),
        ("noise.bin", "noise"),
    ];
    for (name, content) in files {
        let path = folder.join(name);
        std::fs::write(&path, content).unwrap();
        let said = refused(&bench, json!({"import_file": {"path": path}})).await;
        // Where it begins with the file's name, that is written as it is.
        let rest = said.strip_prefix(name);
        assert_plain(&rest.map_or_else(|| said.clone(), |rest| format!("A file{rest}")));
        assert!(!said.contains(folder.to_str().unwrap()), "{said}");
    }
    let gone = folder.join("gone.gpx");
    let said = refused(&bench, json!({"import_file": {"path": gone}})).await;
    assert_eq!(said, "gone.gpx cannot be used: it is not there.");
}

#[tokio::test]
async fn values_that_are_refused_are_told_plainly() {
    let bench = Bench::new();
    let long = "a".repeat(20_000);
    let id = "01890000-0000-7000-8000-000000000000";
    for command in [
        json!({"create_plan": {"name": long, "weeks": 4, "goal": "", "goal_date": ""}}),
        json!({"create_plan": {"name": "p", "weeks": 0, "goal": "", "goal_date": ""}}),
        json!({"create_plan": {"name": "p", "weeks": 4, "goal": long, "goal_date": ""}}),
        json!({"set_setting": {"key": "no.such_setting", "value": true}}),
        json!({"set_setting": {"key": "coach.model", "value": 5}}),
        json!({"set_figure": {"value": {"weight_kg": -1.0}, "from": null}}),
        json!({"set_figure": {"value": {"ftp_w": 1}, "from": null}}),
        json!({"rename_plan": {"id": id, "name": "n"}}),
        json!({"delete_workout": {"id": id}}),
        json!({"accept": {"id": id}}),
        json!({"undo": {"id": id}}),
        json!({"open_ride": {"id": id}}),
        json!({"connect_intervals": {"athlete_id": "", "api_key": ""}}),
        json!({"override_ride": {"overrides": {"ftp_w": -5, "shelter": []}}}),
    ] {
        let parsed: Command = serde_json::from_value(command).unwrap();
        // Some may be taken: then nothing is told.
        if let Err(error) = bench.app.dispatch(parsed).await {
            assert_plain(&Failure::from(&error).message);
        }
    }
    let long_name = json!({"create_plan": {"name": long, "weeks": 4, "goal": "", "goal_date": ""}});
    assert_eq!(
        refused(&bench, long_name).await,
        "The plan's name is too long."
    );
}
