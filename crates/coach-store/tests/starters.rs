//! The library's one turn for the workouts that come with the app.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use coach_core::model::{LibraryWorkout, Record, Source};
use coach_core::workout::Workout;
use coach_store::{DataDir, Store};

fn workout(name: &str) -> Workout {
    Workout::from_json(&format!(
        r#"{{"name": "{name}", "steps": [{{"duration_s": 60, "target": {{"type": "free_ride"}}}}]}}"#
    ))
    .unwrap()
}

fn settle(store: &Store, starters: &[Workout]) -> usize {
    store
        .write(|writer| writer.settle_starters(starters))
        .unwrap()
}

fn library(store: &Store) -> Vec<Record<LibraryWorkout>> {
    store.read(|reader| reader.all()).unwrap()
}

fn is_settled(store: &Store) -> bool {
    store.read(|reader| reader.are_starters_settled()).unwrap()
}

#[test]
fn a_library_is_given_them_once() {
    let root = tempfile::tempdir().unwrap();
    let store = Store::open(DataDir::at(root.path())).unwrap();
    // With nothing to give its turn is still to come.
    assert_eq!(settle(&store, &[]), 0);
    assert!(!is_settled(&store));

    assert_eq!(settle(&store, &[workout("a"), workout("b")]), 2);
    let given = library(&store);
    assert!(given.iter().all(|record| record.source == Source::App));
    for record in &given {
        store.write(|writer| writer.delete(record.id)).unwrap();
    }
    drop(store);
    let store = Store::open(DataDir::at(root.path())).unwrap();
    assert_eq!(settle(&store, &[workout("a")]), 0);
    assert_eq!(library(&store), []);
    // The mark is none of the settings.
    let settings = store.read(|reader| reader.settings()).unwrap();
    assert!(settings.iter().all(|setting| !setting.is_set));
}

#[test]
fn those_whose_name_is_taken_are_left_out() {
    let root = tempfile::tempdir().unwrap();
    let store = Store::open(DataDir::at(root.path())).unwrap();
    let own = LibraryWorkout {
        code: None,
        plan: None,
        workout: workout("a"),
    };
    let own = store
        .write(|writer| writer.insert(Source::User, own))
        .unwrap();
    assert_eq!(settle(&store, &[workout("a"), workout("b")]), 1);
    assert!(is_settled(&store));
    let held = library(&store);
    assert_eq!(held[0], own);
    assert_eq!(held[1].data.workout.name, "b");
    assert_eq!(held.len(), 2);
}

/// With every name taken the turn has been had all the same.
#[test]
fn a_library_that_has_them_all_by_name_has_had_its_turn() {
    let root = tempfile::tempdir().unwrap();
    let store = Store::open(DataDir::at(root.path())).unwrap();
    let own = LibraryWorkout {
        code: None,
        plan: None,
        workout: workout("a"),
    };
    store
        .write(|writer| writer.insert(Source::User, own))
        .unwrap();
    assert_eq!(settle(&store, &[workout("a")]), 0);
    assert!(is_settled(&store));
}
