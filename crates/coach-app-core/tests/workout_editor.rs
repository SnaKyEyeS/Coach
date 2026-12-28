//! A workout made and changed by hand: every command of the editor, what it refuses, and
//! that the library hears of nothing until it is saved.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use coach_app_core::command::Command;
use coach_core::model::{PlannedSession, Source};
use coach_core::workout::{Step, Target, Workout};
use common::{Bench, TODAY};
use serde_json::{Value, json};
use std::time::Duration;

async fn send(bench: &Bench, command: Value) -> Result<(), String> {
    let command: Command = serde_json::from_value(command).unwrap();
    let done = bench.app.dispatch(command).await;
    done.map(|_| ()).map_err(|error| error.to_string())
}

async fn open(bench: &Bench, of: Value) {
    send(bench, json!({"open_workout_editor": {"of": of}}))
        .await
        .unwrap();
}

async fn change(bench: &Bench, change: Value) {
    send(bench, json!({"change_workout_draft": {"change": change}}))
        .await
        .unwrap();
}

async fn refused(bench: &Bench, change: Value) -> String {
    send(bench, json!({"change_workout_draft": {"change": change}}))
        .await
        .unwrap_err()
}

async fn step(bench: &Bench, id: u64, what: Value) {
    change(bench, json!({"step": {"id": id, "change": what}})).await;
}

fn area(bench: &Bench, name: &str) -> Value {
    let area = serde_json::from_value(json!(name)).expect("there is no such area");
    let snapshot = serde_json::to_value(bench.app.snapshot(area)).unwrap();
    snapshot["state"][name].clone()
}

fn editor(bench: &Bench) -> Value {
    area(bench, "workout_editor")["editor"].clone()
}

fn rows(bench: &Bench) -> Vec<Value> {
    editor(bench)["rows"].as_array().unwrap().clone()
}

/// The list in words: "10 min 50 → 70 %".
fn told(bench: &Bench) -> Vec<String> {
    rows(bench)
        .iter()
        .map(|row| {
            format!(
                "{}{} {}",
                "  ".repeat(row["depth"].as_u64().unwrap() as usize),
                row["length_text"].as_str().unwrap(),
                row["target_text"].as_str().unwrap()
            )
        })
        .collect()
}

fn id_of(bench: &Bench, row: usize) -> u64 {
    rows(bench)[row]["id"].as_u64().unwrap()
}

fn chosen(bench: &Bench) -> Value {
    editor(bench)["chosen"].clone()
}

fn minutes(minutes: u64, target: Target, cue: &str) -> Step {
    Step::new(Duration::from_secs(minutes * 60), target).with_cue(cue)
}

fn sweet() -> Workout {
    let mut workout = Workout::new("Sweet spot")
        .step(minutes(12, Target::percent_ramp(50.0, 70.0), "Warm-up"))
        .repeat(
            3,
            &[
                minutes(10, Target::percent_range(87.0, 92.0), "Sweet spot"),
                minutes(5, Target::percent(55.0), "Easy"),
            ],
        )
        .step(minutes(8, Target::percent_ramp(60.0, 45.0), "Cool-down"));
    workout.description = "Hard but steady.".into();
    workout.tags = vec!["sweet spot".into()];
    workout
}

/// An app with an FTP and this workout in its library.
async fn with(workout: &Workout) -> (Bench, String) {
    let bench = Bench::new();
    bench.set_rider(210).await;
    let file = bench.root.path().join("w.json");
    std::fs::write(&file, workout.to_json()).unwrap();
    bench.app.import_file(file).await.unwrap();
    let library = bench.app.library().latest();
    let card = library
        .workouts
        .iter()
        .find(|card| card.name == workout.name)
        .unwrap();
    let id = card.id.to_string();
    (bench, id)
}

fn library(bench: &Bench) -> Value {
    area(bench, "library")["workouts"].clone()
}

async fn stored(bench: &Bench, name: &str) -> (Workout, Source, u32) {
    let id = bench
        .app
        .library()
        .latest()
        .workouts
        .iter()
        .find(|card| card.name == name)
        .unwrap_or_else(|| panic!("no workout {name}"))
        .id;
    let stored = bench.app.library_workout(id).await.unwrap();
    (stored.data.workout, stored.source, stored.revision)
}

/// Sends what the button that saves would send.
async fn press_save(bench: &Bench) {
    let command = editor(bench)["save"]["command"].clone();
    send(bench, command).await.unwrap();
}

async fn save(bench: &Bench) -> Result<(), String> {
    send(bench, json!("save_workout_draft")).await
}

#[tokio::test(start_paused = true)]
async fn a_new_workout_is_empty_and_cannot_be_kept() {
    let bench = Bench::new();
    assert_eq!(editor(&bench), Value::Null);
    open(&bench, json!("new")).await;
    let view = editor(&bench);
    assert_eq!(view["rows"], json!([]));
    assert_eq!(view["chosen"], Value::Null);
    assert_eq!(view["is_changed"], false);
    // Nothing has been entered wrong: one quiet line.
    assert_eq!(view["save"]["refused_text"], "Needs a name and a step");
    assert_eq!(view["is_incomplete"], true);
    assert_eq!(view["list_problem_text"], Value::Null);
    assert_eq!(view["head_problem_text"], Value::Null);
    assert_eq!(view["is_name_wrong"], false);
    assert_eq!(view["empty_text"], "No steps yet");
    assert_eq!(view["facts_text"], "");
    assert_eq!(view["cancel"]["confirm_text"], Value::Null);
    assert_eq!(view["shape"]["ticks"].as_array().unwrap().len(), 9);
    assert_eq!(save(&bench).await.unwrap_err(), "Needs a name and a step");
    change(&bench, json!({"name": "Mine"})).await;
    assert_eq!(editor(&bench)["save"]["refused_text"], "Needs a step");
    assert!(editor(&bench)["cancel"]["confirm_text"].is_string());
}

#[tokio::test(start_paused = true)]
async fn the_presets_go_after_the_chosen_step_and_are_saved_by_hand() {
    let bench = Bench::new();
    bench.set_rider(210).await;
    open(&bench, json!("new")).await;
    change(&bench, json!({"name": " Mine "})).await;
    for preset in [
        "warm_up",
        "steady",
        "ramp",
        "intervals",
        "cool_down",
        "free_ride",
    ] {
        change(&bench, json!({"add": preset})).await;
    }
    assert_eq!(
        told(&bench),
        [
            "10 min 50 → 70 %",
            "10 min 65 %",
            "5 min 60 → 90 %",
            "4 × repeat · 28 min in all",
            "  4 min 105 %",
            "  3 min 55 %",
            "10 min 60 → 45 %",
            "10 min Free ride",
        ]
    );
    // The last added is chosen.
    assert_eq!(chosen(&bench)["title_text"], "Step 7");
    assert_eq!(
        editor(&bench)["facts_text"]
            .as_str()
            .unwrap()
            .split(" · ")
            .next(),
        Some("1 h 13")
    );
    assert!(editor(&bench)["save"]["refused_text"].is_null());
    save(&bench).await.unwrap();
    assert_eq!(editor(&bench), Value::Null);
    let (workout, source, _) = stored(&bench, "Mine").await;
    assert_eq!(source, Source::User);
    assert_eq!(workout.duration(), Duration::from_secs(73 * 60));
}

#[tokio::test(start_paused = true)]
async fn what_is_opened_is_drawn_and_saved_unchanged_is_the_same() {
    let (bench, id) = with(&sweet()).await;
    open(&bench, json!({"edit": id})).await;
    let view = editor(&bench);
    assert_eq!(view["name"], "Sweet spot");
    let facts = view["facts_text"].as_str().unwrap();
    assert!(facts.starts_with("1 h 05 · estimated load "), "{facts}");
    assert!(
        view["sentence_text"]
            .as_str()
            .unwrap()
            .contains("3 × 10 min")
    );
    assert_eq!(view["shape"]["blocks"].as_array().unwrap().len(), 8);
    assert_eq!(view["shape"]["brackets"][0]["text"], "3 ×");
    let ticks: Vec<&str> = view["shape"]["ticks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tick| tick["text"].as_str().unwrap())
        .collect();
    assert_eq!(
        ticks,
        ["0 min", "10", "20", "30", "40", "50", "60", "70", "80 min"]
    );
    assert_eq!(view["is_changed"], false);
    assert_eq!(rows(&bench)[2]["closes"], 0);
    assert_eq!(rows(&bench)[3]["closes"], 1);
    // The first row is chosen.
    assert_eq!(chosen(&bench)["title_text"], "Step 1");
    save(&bench).await.unwrap();
    assert_eq!(
        stored(&bench, "Sweet spot").await,
        (sweet(), Source::Import, 1)
    );
}

#[tokio::test(start_paused = true)]
async fn the_fields_of_a_step_change_it_and_say_the_other_unit() {
    let (bench, id) = with(&sweet()).await;
    open(&bench, json!({"edit": id})).await;
    let work = id_of(&bench, 2);
    change(&bench, json!({"choose": work})).await;
    let shown = chosen(&bench);
    assert_eq!(shown["title_text"], "Step 2");
    assert_eq!(shown["about_text"], "in all 3 repeats");
    let fields = &shown["step"];
    assert_eq!(fields["minutes"]["value_text"], "10");
    assert_eq!(fields["seconds"]["value_text"], "00");
    assert_eq!(fields["other_text"], "183–193 W at FTP 210 W");
    step(&bench, work, json!({"minutes": 12})).await;
    step(&bench, work, json!({"seconds": 90})).await;
    assert_eq!(told(&bench)[2], "  13 min 30 s 87–92 %");
    step(&bench, work, json!({"value": {"index": 0, "value": 90}})).await;
    step(&bench, work, json!({"value": {"index": 1, "value": 95}})).await;
    step(&bench, work, json!({"unit": "watts"})).await;
    assert_eq!(told(&bench)[2], "  13 min 30 s 189–200 W");
    assert_eq!(chosen(&bench)["step"]["other_text"], "90–95 % of FTP 210 W");
    step(&bench, work, json!({"unit": "percent_ftp"})).await;
    step(&bench, work, json!({"kind": "steady"})).await;
    assert_eq!(told(&bench)[2], "  13 min 30 s 93 %");
    step(&bench, work, json!({"kind": "free_ride"})).await;
    assert_eq!(chosen(&bench)["step"]["values"], json!([]));
    assert_eq!(chosen(&bench)["step"]["units"], json!([]));
    step(&bench, work, json!({"kind": "ramp"})).await;
    step(&bench, work, json!("add_cadence")).await;
    assert_eq!(rows(&bench)[2]["cadence_text"], "85–95 rpm");
    step(&bench, work, json!({"cadence": {"index": 0, "rpm": 90}})).await;
    assert_eq!(rows(&bench)[2]["cadence_text"], "90–95 rpm");
    step(&bench, work, json!("remove_cadence")).await;
    assert_eq!(rows(&bench)[2]["cadence_text"], Value::Null);
    step(&bench, work, json!({"cue": "  Go  "})).await;
    assert_eq!(rows(&bench)[2]["cue"], "Go");
    change(&bench, json!({"description": "Easy now."})).await;
    change(&bench, json!({"add_tag": "new"})).await;
    change(&bench, json!({"add_tag": "new"})).await;
    change(&bench, json!({"add_tag": " "})).await;
    change(&bench, json!({"remove_tag": 0})).await;
    change(&bench, json!({"remove_tag": 9})).await;
    assert_eq!(editor(&bench)["tags"], json!(["new"]));
    assert_eq!(editor(&bench)["description"], "Easy now.");
    assert_eq!(editor(&bench)["is_changed"], true);
}

#[tokio::test(start_paused = true)]
async fn what_the_format_does_not_allow_is_said_at_its_field_and_not_saved() {
    let (bench, id) = with(&sweet()).await;
    open(&bench, json!({"edit": id})).await;
    let easy = id_of(&bench, 3);
    change(&bench, json!({"choose": easy})).await;
    step(&bench, easy, json!({"minutes": 0})).await;
    step(&bench, easy, json!({"value": {"index": 0, "value": 250}})).await;
    let fields = chosen(&bench)["step"].clone();
    assert_eq!(
        fields["length_problem_text"],
        "Lasts 0 s, outside 1 s to 6 h."
    );
    assert_eq!(
        fields["target_problem_text"],
        "Asks for 250 % of FTP, above the cap of 200 %."
    );
    let view = editor(&bench);
    assert_eq!(
        view["save"]["refused_text"],
        "2 things to put right in step 3"
    );
    assert_eq!(view["shape"]["marks"][0]["text"], "a step of 0 s");
    let row = &rows(&bench)[3];
    assert_eq!(
        (
            &row["is_length_wrong"],
            &row["is_target_wrong"],
            &row["is_wrong"]
        ),
        (&json!(true), &json!(true), &json!(true))
    );
    assert_eq!(view["facts_text"], "50 min");
    assert_eq!(
        save(&bench).await.unwrap_err(),
        "2 things to put right in step 3"
    );
    assert_eq!(stored(&bench, "Sweet spot").await.2, 1);
    // One thing is said whole.
    step(&bench, easy, json!({"minutes": 5})).await;
    assert_eq!(
        editor(&bench)["save"]["refused_text"],
        "Step 3: asks for 250 % of FTP, above the cap of 200 %"
    );
    step(&bench, easy, json!({"value": {"index": 0, "value": 55}})).await;
    assert!(editor(&bench)["save"]["refused_text"].is_null());
    // A repeat of nothing, and a range the wrong way round.
    let repeat = id_of(&bench, 1);
    change(&bench, json!({"times": {"id": repeat, "times": 0}})).await;
    change(&bench, json!({"choose": repeat})).await;
    assert_eq!(
        chosen(&bench)["repeat"]["problem_text"],
        "Must be at least 1."
    );
    change(&bench, json!({"times": {"id": repeat, "times": 2}})).await;
    let work = id_of(&bench, 2);
    step(&bench, work, json!({"value": {"index": 0, "value": 99}})).await;
    change(&bench, json!({"choose": work})).await;
    assert_eq!(
        chosen(&bench)["step"]["target_problem_text"],
        "Has a range from 99 down to 92."
    );
    // A name that was taken out is missing, not wrong; one too long is wrong.
    step(&bench, work, json!({"value": {"index": 0, "value": 87}})).await;
    change(&bench, json!({"name": ""})).await;
    assert_eq!(editor(&bench)["is_name_wrong"], false);
    assert_eq!(editor(&bench)["save"]["refused_text"], "Needs a name");
    assert!(save(&bench).await.is_err());
    change(&bench, json!({"name": "x".repeat(201)})).await;
    assert_eq!(editor(&bench)["is_name_wrong"], true);
    assert_eq!(editor(&bench)["is_incomplete"], false);
}

#[tokio::test(start_paused = true)]
async fn steps_are_removed_copied_grouped_and_carried() {
    let (bench, id) = with(&sweet()).await;
    open(&bench, json!({"edit": id})).await;
    let [warm, repeat, work, easy, cool] = [0, 1, 2, 3, 4].map(|row| id_of(&bench, row));
    change(&bench, json!({"duplicate": warm})).await;
    assert_eq!(told(&bench)[1], "12 min 50 → 70 %");
    assert_eq!(chosen(&bench)["title_text"], "Step 2");
    let copy = id_of(&bench, 1);
    change(&bench, json!({"remove": copy})).await;
    change(&bench, json!({"group": warm})).await;
    assert_eq!(told(&bench)[0], "2 × repeat · 24 min in all");
    let group = id_of(&bench, 0);
    change(&bench, json!({"ungroup": group})).await;
    assert_eq!(told(&bench)[0], "12 min 50 → 70 %");
    assert_eq!(
        refused(&bench, json!({"group": work})).await,
        "a repeat is not made inside another"
    );
    assert_eq!(
        refused(
            &bench,
            json!({"add_into": {"repeat": repeat, "preset": "intervals"}})
        )
        .await,
        "a repeat is not made inside another"
    );
    change(
        &bench,
        json!({"add_into": {"repeat": repeat, "preset": "free_ride"}}),
    )
    .await;
    assert_eq!(told(&bench)[4], "  10 min Free ride");
    let free = id_of(&bench, 4);
    change(&bench, json!({"remove": free})).await;
    change(
        &bench,
        json!({"carry": {"id": easy, "before": work, "into": null}}),
    )
    .await;
    assert_eq!(told(&bench)[2], "  5 min 55 %");
    change(&bench, json!({"nudge": {"id": easy, "down": true}})).await;
    assert_eq!(told(&bench)[2], "  10 min 87–92 %");
    assert_eq!(
        refused(
            &bench,
            json!({"carry": {"id": repeat, "before": work, "into": null}})
        )
        .await,
        "it cannot go there"
    );
    change(
        &bench,
        json!({"carry": {"id": cool, "before": warm, "into": null}}),
    )
    .await;
    assert_eq!(told(&bench)[0], "8 min 60 → 45 %");
    for gone in [
        json!({"remove": 99}),
        json!({"duplicate": 99}),
        json!({"ungroup": work}),
        json!({"times": {"id": work, "times": 2}}),
        json!({"step": {"id": repeat, "change": {"cue": "x"}}}),
    ] {
        assert!(!refused(&bench, gone.clone()).await.is_empty(), "{gone}");
    }
    // Choosing what is not there chooses nothing.
    change(&bench, json!({"choose": 99})).await;
    assert_eq!(chosen(&bench), Value::Null);
}

#[tokio::test(start_paused = true)]
async fn a_nested_repeat_is_shown_and_kept_through_an_edit() {
    let inner = coach_core::workout::Repeat {
        times: 3,
        steps: vec![minutes(1, Target::percent(120.0), "Hard").into()],
    };
    let workout = Workout::new("Nested").nest(
        2,
        vec![
            inner.into(),
            minutes(4, Target::percent(55.0), "Off").into(),
        ],
    );
    let (bench, id) = with(&workout).await;
    open(&bench, json!({"edit": id})).await;
    assert_eq!(
        told(&bench),
        [
            "2 × repeat · 14 min in all",
            "  3 × repeat · 6 min in all",
            "    1 min 120 %",
            "  4 min 55 %",
        ]
    );
    assert_eq!(rows(&bench)[2]["closes"], 1);
    assert_eq!(
        editor(&bench)["shape"]["brackets"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    let hard = id_of(&bench, 2);
    change(&bench, json!({"choose": hard})).await;
    assert_eq!(chosen(&bench)["about_text"], "in all 6 repeats");
    step(&bench, hard, json!({"value": {"index": 0, "value": 130}})).await;
    save(&bench).await.unwrap();
    let mut wanted = workout;
    let coach_core::workout::Node::Repeat(outer) = &mut wanted.steps[0] else {
        panic!()
    };
    let coach_core::workout::Node::Repeat(inner) = &mut outer.steps[0] else {
        panic!()
    };
    let coach_core::workout::Node::Step(step) = &mut inner.steps[0] else {
        panic!()
    };
    step.target = Target::percent(130.0);
    assert_eq!(stored(&bench, "Nested").await, (wanted, Source::Import, 2));
}

#[tokio::test(start_paused = true)]
async fn a_draft_touches_nothing_until_saved_and_cancel_leaves_nothing() {
    let (bench, id) = with(&sweet()).await;
    let before = library(&bench);
    for of in [json!({"edit": id}), json!({"duplicate": id}), json!("new")] {
        open(&bench, of).await;
        change(&bench, json!({"name": "Other"})).await;
        change(&bench, json!({"add": "steady"})).await;
        assert_eq!(library(&bench), before);
        send(&bench, json!("close_workout_editor")).await.unwrap();
        assert_eq!(editor(&bench), Value::Null);
        assert_eq!(library(&bench), before);
    }
    assert_eq!(
        save(&bench).await.unwrap_err(),
        "no workout is being edited"
    );
    assert_eq!(
        refused(&bench, json!({"name": "x"})).await,
        "no workout is being edited"
    );
    let gone = "00000000-0000-7000-8000-000000000000";
    assert!(
        send(
            &bench,
            json!({"open_workout_editor": {"of": {"edit": gone}}})
        )
        .await
        .is_err()
    );
}

#[tokio::test(start_paused = true)]
async fn a_duplicate_is_a_workout_of_its_own() {
    let (bench, id) = with(&sweet()).await;
    open(&bench, json!({"duplicate": id})).await;
    assert_eq!(editor(&bench)["name"], "Sweet spot (copy)");
    assert_eq!(editor(&bench)["is_changed"], false);
    save(&bench).await.unwrap();
    let mut copy = sweet();
    copy.name = "Sweet spot (copy)".into();
    assert_eq!(
        stored(&bench, "Sweet spot (copy)").await,
        (copy, Source::User, 1)
    );
    assert_eq!(
        stored(&bench, "Sweet spot").await,
        (sweet(), Source::Import, 1)
    );
}

#[tokio::test(start_paused = true)]
async fn what_was_changed_meanwhile_is_not_written_over() {
    let (bench, id) = with(&sweet()).await;
    open(&bench, json!({"edit": id})).await;
    change(&bench, json!({"name": "Mine"})).await;
    // Somebody else, by another way, meanwhile.
    bench
        .app
        .store()
        .write(|writer| {
            let id = id.parse().unwrap();
            writer.edit::<coach_core::model::LibraryWorkout>(id, |data| {
                data.workout.description = "Theirs".into();
            })?;
            Ok(())
        })
        .unwrap();
    assert!(save(&bench).await.is_err());
    // The draft is still there, and can be kept as a copy.
    let view = editor(&bench);
    assert_eq!(view["name"], "Mine");
    assert_eq!(
        view["overtaken_text"],
        "This workout was changed meanwhile."
    );
    assert_eq!(view["save"]["label"], "Save as a copy");
    press_save(&bench).await;
    assert_eq!(editor(&bench), Value::Null);
    let mut mine = sweet();
    mine.name = "Mine".into();
    assert_eq!(stored(&bench, "Mine").await, (mine, Source::User, 1));
    assert_eq!(stored(&bench, "Sweet spot").await.0.description, "Theirs");
}

#[tokio::test(start_paused = true)]
async fn what_was_deleted_meanwhile_is_kept_as_a_copy() {
    let (bench, id) = with(&sweet()).await;
    open(&bench, json!({"edit": id})).await;
    change(&bench, json!({"add_tag": "new"})).await;
    send(&bench, json!({"delete_workout": {"id": id}}))
        .await
        .unwrap();
    assert!(save(&bench).await.is_err());
    assert_eq!(
        editor(&bench)["overtaken_text"],
        "This workout was deleted meanwhile."
    );
    press_save(&bench).await;
    let (workout, source, _) = stored(&bench, "Sweet spot (copy)").await;
    assert_eq!(source, Source::User);
    assert_eq!(workout.tags, ["sweet spot", "new"]);
}

#[tokio::test(start_paused = true)]
async fn a_range_made_of_one_value_opens_around_it_and_one_of_equal_ends_is_one_figure() {
    let (bench, id) = with(&sweet()).await;
    open(&bench, json!({"edit": id})).await;
    let easy = id_of(&bench, 3);
    change(&bench, json!({"choose": easy})).await;
    step(&bench, easy, json!({"kind": "range"})).await;
    assert_eq!(told(&bench)[3], "  5 min 52–58 %");
    step(&bench, easy, json!({"kind": "steady"})).await;
    step(&bench, easy, json!({"kind": "ramp"})).await;
    assert_eq!(told(&bench)[3], "  5 min 45 → 65 %");
    step(&bench, easy, json!({"unit": "watts"})).await;
    step(&bench, easy, json!({"kind": "steady"})).await;
    step(&bench, easy, json!({"kind": "range"})).await;
    assert_eq!(told(&bench)[3], "  5 min 111–121 W");
    // Typed in by hand, equal ends are taken and listed as one figure.
    step(&bench, easy, json!({"value": {"index": 1, "value": 111}})).await;
    assert_eq!(told(&bench)[3], "  5 min 111 W");
    assert!(editor(&bench)["save"]["refused_text"].is_null());
}

#[tokio::test(start_paused = true)]
async fn a_session_keeps_the_workout_it_was_planned_with() {
    let (bench, id) = with(&sweet()).await;
    let session: coach_core::model::Id<PlannedSession> = bench
        .app
        .schedule(id.parse().unwrap(), TODAY)
        .await
        .unwrap();
    open(&bench, json!({"edit": id})).await;
    change(&bench, json!({"add": "steady"})).await;
    save(&bench).await.unwrap();
    let planned = bench.app.planned_session(session).await.unwrap();
    assert_eq!(planned.data.workout.unwrap().workout, sweet());
}

#[tokio::test(start_paused = true)]
async fn an_edge_is_pulled_to_a_length_that_snaps_and_says_itself() {
    let (bench, id) = with(&sweet()).await;
    open(&bench, json!({"edit": id})).await;
    // The second sweet spot: after the warm-up, the first and its rest. The axis is 80 min.
    let share = |minutes: f64| minutes / 80.0;
    change(
        &bench,
        json!({"drag_start": {"block": 3, "edge": "length"}}),
    )
    .await;
    assert_eq!(chosen(&bench)["title_text"], "Step 2");
    // It moves by two minutes for each of the two times ridden so far: 37 + 4 = 41.
    change(&bench, json!({"drag": share(41.1)})).await;
    assert_eq!(told(&bench)[2], "  12 min 87–92 %");
    assert_eq!(editor(&bench)["drag"]["text"], "12 min  (+2 min, in all 3)");
    // The axis stands still while the edge is held.
    assert_eq!(
        editor(&bench)["shape"]["ticks"].as_array().unwrap().len(),
        9
    );
    change(&bench, json!({"drag_end": {"keep": true}})).await;
    assert_eq!(editor(&bench)["drag"], Value::Null);
    assert_eq!(told(&bench)[2], "  12 min 87–92 %");
    // Let go without keeping, it is as before.
    change(
        &bench,
        json!({"drag_start": {"block": 0, "edge": "length"}}),
    )
    .await;
    change(&bench, json!({"drag": 0.01})).await;
    assert_eq!(told(&bench)[0], "1 min 50 → 70 %");
    change(&bench, json!({"drag_end": {"keep": false}})).await;
    assert_eq!(told(&bench)[0], "12 min 50 → 70 %");
    assert_eq!(
        refused(&bench, json!({"drag": 0.5})).await,
        "no edge is held"
    );
    assert_eq!(
        refused(
            &bench,
            json!({"drag_start": {"block": 99, "edge": "length"}})
        )
        .await,
        "that block is not there any more"
    );
}

#[tokio::test(start_paused = true)]
async fn an_edge_is_pulled_to_a_target_in_whole_per_cent() {
    let (bench, id) = with(&sweet()).await;
    open(&bench, json!({"edit": id})).await;
    let top = editor(&bench)["shape"]["ftp_height"].as_f64().unwrap();
    // A share of the plot for this per cent of FTP.
    let at = |percent: f64| percent / 100.0 * top;
    change(
        &bench,
        json!({"drag_start": {"block": 1, "edge": "target"}}),
    )
    .await;
    change(&bench, json!({"drag": at(92.6)})).await;
    assert_eq!(told(&bench)[2], "  10 min 90–95 %");
    assert_eq!(editor(&bench)["drag"]["text"], "90–95 %  ·  189–200 W");
    // Above the cap it stops there, the range as wide as it was.
    change(&bench, json!({"drag": 9.0})).await;
    assert_eq!(told(&bench)[2], "  10 min 195–200 %");
    change(&bench, json!({"drag_end": {"keep": false}})).await;
    // A ramp by its corners, and a free ride not at all.
    change(&bench, json!({"drag_start": {"block": 0, "edge": "to"}})).await;
    change(&bench, json!({"drag": at(80.0)})).await;
    assert_eq!(told(&bench)[0], "12 min 50 → 80 %");
    change(&bench, json!({"drag_start": {"block": 0, "edge": "from"}})).await;
    change(&bench, json!({"drag": at(40.0)})).await;
    assert_eq!(told(&bench)[0], "12 min 40 → 80 %");
    assert_eq!(
        refused(&bench, json!({"drag_start": {"block": 1, "edge": "from"}})).await,
        "it has no such edge"
    );
    let warm = id_of(&bench, 0);
    step(&bench, warm, json!({"kind": "free_ride"})).await;
    assert_eq!(
        refused(
            &bench,
            json!({"drag_start": {"block": 0, "edge": "target"}})
        )
        .await,
        "it has no such edge"
    );
}

#[tokio::test(start_paused = true)]
async fn without_an_ftp_the_unit_stays_and_the_shape_is_drawn() {
    let bench = Bench::new();
    open(&bench, json!("new")).await;
    change(&bench, json!({"add": "steady"})).await;
    let steady = id_of(&bench, 0);
    assert_eq!(chosen(&bench)["step"]["other_text"], Value::Null);
    let why = &chosen(&bench)["step"]["units"][1]["refused_text"];
    assert!(why.as_str().unwrap().contains("Set your FTP"));
    assert!(
        refused(
            &bench,
            json!({"step": {"id": steady, "change": {"unit": "watts"}}})
        )
        .await
        .contains("Set your FTP")
    );
    assert_eq!(
        editor(&bench)["shape"]["blocks"].as_array().unwrap().len(),
        1
    );
    // With one, the watts follow at once.
    bench.set_rider(200).await;
    assert_eq!(chosen(&bench)["step"]["other_text"], "130 W at FTP 200 W");
}
